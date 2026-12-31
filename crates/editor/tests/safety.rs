//! Nothing is lost, wherever a program stops.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::error::Error;

use decimal::Decimal;
use editor::{Editor, Home, PartId, Problem, Safety, Saved, Shelves, Step, Unsaved, Viewing, file_content};
use ldraw::{Document, Layer, Point};
use mesh::Placement;
use pollster::block_on;
use store::{Memory, Store, StoreError, all};

type Outcome = Result<(), Box<dyn Error>>;

/// A store whose program dies after a number of steps. The step it dies in happens or not, but never by half.
struct Dying {
    store: Memory,
    left: Cell<usize>,
    /// Whether the last step still happens.
    finishes: bool,
}

impl Dying {
    fn step<T>(&self, act: impl Future<Output = Result<T, StoreError>>) -> Result<T, StoreError> {
        let dead = || StoreError::Failed("dead".into());
        let left = self.left.get().checked_sub(1).ok_or_else(dead)?;
        self.left.set(left);
        if left == 0 {
            if self.finishes {
                block_on(act)?;
            }
            return Err(dead());
        }
        block_on(act)
    }
}

impl Store for Dying {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        self.step(self.store.list())
    }
    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        self.step(self.store.read(path))
    }
    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        self.step(self.store.write(path, content))
    }
    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        self.step(self.store.remove(path))
    }
}

/// Lets something happen again and again, dying one step later each time, until it gets to its end.
fn at_every_step(files: &[(&str, &str)], act: impl Fn(&Dying) -> bool, check: impl Fn(&Memory, usize)) {
    for finishes in [false, true] {
        for steps in 1.. {
            let store = Dying { store: files.iter().copied().collect(), left: Cell::new(steps), finishes };
            let is_done = act(&store);
            check(&store.store, steps);
            if is_done {
                break;
            }
            assert!(steps < 1000);
        }
    }
}

fn home(path: &str) -> Home {
    Home { layer: Layer::Project, path: path.into() }
}

fn edited(path: &str, old: &str, new: &str) -> Result<(Editor, PartId), Problem> {
    let mut editor = Editor::new();
    let part = editor.open_at(home(path), Document::parse(old));
    let lines: Vec<&str> = new.lines().collect();
    editor.write(&[(0..old.lines().count(), lines.clone())], Step::New)?;
    Ok((editor, part))
}

fn content(text: &str) -> Vec<u8> {
    file_content(&Document::parse(text))
}

/// proves: INT-314 INT-336 INT-337
#[test]
fn a_renamed_part_is_always_in_one_of_both_files() -> Outcome {
    let (old, new) = ("0 old\n2 24 0 0 0 1 0 0", "0 new\n2 24 0 0 0 5 0 0");
    let (mut editor, part) = edited("parts/a.dat", old, new)?;
    editor.rename(part, home("parts/b.dat"))?;
    let saving = editor.saving(part).ok_or("nothing to save")?;
    let act = |store: &Dying| block_on(saving.run(store)).is_ok();
    at_every_step(&[("parts/a.dat", old), ("parts/other.dat", "0")], act, |store, steps| {
        let read = |path| block_on(store.read(path)).ok();
        let (a, b) = (read("parts/a.dat"), read("parts/b.dat"));
        assert!(a == Some(old.into()) || b == Some(content(new)), "{steps}");
        assert!(b.is_none() || b == Some(content(new)));
        assert_eq!(read("parts/other.dat"), Some("0".into()));
    });
    editor.note_written(&saving);
    assert!(!editor.parts()[0].is_changed());
    // Doing it twice does no harm.
    let store: Memory = [("parts/b.dat", content(new))].into_iter().collect();
    assert!(matches!(block_on(saving.run(&store))?, Saved::Written));
    Ok(())
}

/// proves: INT-314a
#[test]
fn a_file_that_another_program_wrote_is_not_replaced_unasked() -> Outcome {
    let (editor, part) = edited("parts/a.dat", "0 old", "0 mine")?;
    let store: Memory = [("parts/a.dat", "0 theirs\r\n")].into_iter().collect();
    let saving = editor.saving(part).ok_or("nothing to save")?;
    let Saved::Changed(_, theirs) = block_on(saving.run(&store))? else { return Err("replaced".into()) };
    assert_eq!(block_on(store.read("parts/a.dat"))?, b"0 theirs\r\n");

    // One way: theirs, and undo brings back mine.
    let mut first = editor;
    first.replace_document(part, &theirs)?;
    first.note_saved(part, home("parts/a.dat"), theirs.clone());
    assert!(!first.parts()[0].is_changed());
    first.run(&mut Viewing::default(), "undo")?;
    assert_eq!(first.parts()[0].document().text(), "0 mine");

    // The other way: mine.
    assert!(matches!(block_on(saving.anyway([theirs]).run(&store))?, Saved::Written));
    assert_eq!(block_on(store.read("parts/a.dat"))?, content("0 mine"));

    // Other line ends are no change, and a new part doesn't take the place of a file either.
    let (editor, part) = edited("parts/a.dat", "0 old\r\n", "0 mine")?;
    let store: Memory = [("parts/a.dat", "0 old\n")].into_iter().collect();
    assert!(matches!(block_on(editor.saving(part).ok_or("nothing")?.run(&store))?, Saved::Written));
    let mut editor = Editor::new();
    let new = editor.create(home("parts/a.dat"), Document::parse("0 new"))?;
    assert!(matches!(block_on(editor.saving(new).ok_or("nothing")?.run(&store))?, Saved::Changed(..)));
    Ok(())
}

/// proves: INT-322 INT-314a
#[test]
fn an_unchanged_part_follows_its_file() -> Outcome {
    let mut editor = Editor::new();
    editor.open_at(home("parts/a.dat"), Document::parse("0 a\n0 b\n0 c\n0 d"));
    let lines: Vec<_> = editor.parts()[0].document().lines().map(|line| line.id()).collect();
    let seen = editor.filed();
    assert!(!editor.note_file(&seen[0], Some(&Document::parse("0 a\n0 b\n0 new\n0 c\n0 d\n")))?);
    let now = &editor.parts()[0];
    assert!(!now.is_changed());
    // Lines that say the same are the same ones, so that what is selected stays.
    let kept = lines.iter().filter(|line| now.document().position(**line).is_some()).count();
    assert_eq!((now.document().len(), kept), (6, 4));
    editor.write(&[(0..1, vec!["0 mine"])], Step::New)?;
    // What was read before the file changed says nothing about it now.
    assert!(!editor.note_file(&seen[0], None)?);
    assert!(!editor.parts()[0].is_new());
    let seen = editor.filed();
    assert!(editor.note_file(&seen[0], Some(&Document::parse("0 theirs")))?);
    assert_eq!(editor.parts()[0].document().text().lines().next(), Some("0 mine"));
    Ok(())
}

/// What was left behind.
fn found(store: &Memory) -> Vec<Unsaved> {
    let found = block_on(Safety::rescue(store, |_| false)).unwrap_or_default();
    found.into_iter().filter_map(|(_, part)| part).collect()
}

/// What parts say, by their names in the program.
type States = BTreeMap<PartId, String>;

/// proves: INT-330
#[test]
fn whatever_was_written_is_there_after_a_crash() -> Outcome {
    // Type, drag, undo, rename, add and take away lines, in two parts.
    let work = |store: &Dying| -> Result<States, [States; 2]> {
        let mut editor = Editor::new();
        let mut safety = Safety::new("me");
        let first = editor.open_at(home("parts/a.dat"), Document::parse("0 a\n0 b\n0 c"));
        let second = editor.open_at(home("p/b.dat"), Document::parse("0 x"));
        // What each part said the last time everything was kept.
        let mut kept = States::new();
        type Act<'a> = &'a dyn Fn(&mut Editor) -> Result<(), Problem>;
        let acts: [Act<'_>; 9] = [
            &|editor| {
                editor.show(first);
                editor.write(&[(1..2, vec!["0 bb", "0 new"])], Step::New)
            },
            &|editor| editor.write(&[(0..1, vec!["0 aa"])], Step::New),
            &|editor| {
                editor.show(second);
                editor.write(&[(0..1, vec!["0 y", "", "0 ü"])], Step::New)
            },
            &|editor| editor.run(&mut Viewing::default(), "undo").map(drop),
            &|editor| {
                editor.show(first);
                editor.rename(first, home("parts/s/c.dat")).map(drop)
            },
            &|editor| editor.write(&[(1..3, vec![])], Step::New),
            &|editor| editor.create(home("parts/new.dat"), Document::parse("0 empty")).map(drop),
            &|editor| editor.write(&[(0..1, vec!["0 full"])], Step::New),
            &|editor| editor.write(&[(1..1, vec!["0 more"])], Step::New),
        ];
        for act in acts {
            if act(&mut editor).is_err() {
                return Ok(States::new());
            }
            let now: States = editor
                .parts()
                .iter()
                .filter(|part| part.is_unsaved())
                .map(|part| (part.id(), format!("{} {:?}", part.home().path, part.document().text())))
                .collect();
            if block_on(safety.keep(&editor.unsaved(), store)).is_err() {
                // The program died in the middle: each part is as before or as now.
                return Err([kept, now]);
            }
            kept = now;
        }
        Ok(kept)
    };
    let rescued = |store: &Memory| -> Vec<String> {
        found(store).iter().map(|part| format!("{} {:?}", part.home().path, part.document.text())).collect()
    };
    for finishes in [false, true] {
        for steps in 1.. {
            let store = Dying { store: Memory::default(), left: Cell::new(steps), finishes };
            match work(&store) {
                Ok(kept) => {
                    assert_eq!(rescued(&store.store), kept.values().cloned().collect::<Vec<_>>());
                    assert_eq!(kept.len(), 2);
                    break;
                }
                Err([before, now]) => {
                    let found = rescued(&store.store);
                    let is_known = |state| before.values().chain(now.values()).any(|known| known == state);
                    assert!(found.iter().all(is_known), "{steps}: {found:?}");
                    for (part, old) in &before {
                        let new = now.get(part).unwrap_or(old);
                        let is_there = found.contains(old) || found.contains(new);
                        assert!(is_there || !now.contains_key(part), "{steps}: {old} is gone");
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn what_is_held_is_kept_once_it_is_let_go() -> Outcome {
    let (store, mut safety) = (Memory::default(), Safety::new("one"));
    let (mut editor, _) = edited("parts/a.dat", "0 a", "2 24 0 0 0 1 0 0")?;
    let mut keep = |editor: &Editor| {
        block_on(safety.keep(&editor.unsaved(), &store))?;
        Ok::<_, StoreError>((block_on(store.list())?.len(), found(&store)[0].document.text()))
    };
    let before = keep(&editor)?;
    let mut viewing = Viewing::default();
    editor.run(&mut viewing, "select-all")?;
    editor.grab(&viewing)?;
    for x in 1..=3 {
        editor.drag(&Placement::at(Point::new(x.into(), Decimal::ZERO, Decimal::ZERO)))?;
        assert_eq!(keep(&editor)?, before, "no step on the way is written");
    }
    editor.release();
    assert_eq!(keep(&editor)?, (before.0 + 1, "2 24 3 0 0 4 0 0".into()));
    Ok(())
}

#[test]
fn copies_of_saved_and_closed_parts_go_away() -> Outcome {
    let store = Memory::default();
    let mut safety = Safety::new("one");
    let (mut editor, part) = edited("parts/a.dat", "0 a", "0 b")?;
    block_on(safety.keep(&editor.unsaved(), &store))?;
    for at in 0..1000 {
        editor.write(&[(0..1, vec![&format!("0 {at}")])], Step::Same)?;
        block_on(safety.keep(&editor.unsaved(), &store))?;
    }
    // Old changes are put together now and then.
    assert!(block_on(store.list())?.len() <= 402);
    assert_eq!(found(&store)[0].document.text(), "0 999");
    // A window that still runs keeps its own.
    assert!(block_on(Safety::rescue(&store, |session| session == "one"))?.is_empty());

    // A damaged change ends the row, but what came before it counts.
    let last = block_on(store.list())?.pop().ok_or("no copy")?;
    let damaged: Memory = [(last, "[[0,")].into_iter().collect();
    let damaged = block_on(Safety::rescue(&damaged, |_| false))?;
    assert!(matches!(&damaged[..], [(_, None)]), "it is known, so that it can be thrown away");

    let saving = editor.saving(part).ok_or("nothing to save")?;
    editor.note_written(&saving);
    block_on(safety.keep(&editor.unsaved(), &store))?;
    assert!(block_on(store.list())?.is_empty());
    Ok(())
}

#[test]
fn every_part_that_was_left_behind_is_its_own_matter() -> Outcome {
    let store = Memory::default();
    for (session, project, old) in [("one", "Hinges", "0 a"), ("two", "Wheels", "0 b")] {
        let (mut editor, _) = edited("parts/new.dat", old, session)?;
        editor.project = project.into();
        editor.create(home("parts/other.dat"), Document::parse("0 other\n2 24 0 0 0 1 0 0"))?;
        block_on(Safety::new(session).keep(&editor.unsaved(), &store))?;
    }
    let left = block_on(Safety::rescue(&store, |_| false))?;
    let about = left.iter().filter_map(|(_, part)| Some((&*part.as_ref()?.project, part.as_ref()?.home().name())));
    let names = [("Hinges", "new.dat"), ("Hinges", "other.dat"), ("Wheels", "new.dat"), ("Wheels", "other.dat")];
    assert_eq!(about.collect::<Vec<_>>(), names);
    // One of them is thrown away, and the others stay.
    block_on(Safety::discard(&store, &left[1].0))?;
    assert_eq!(found(&store).len(), 3);
    Ok(())
}

/// A browser makes a file before it writes the first content, so an empty one can be left behind.
#[test]
fn a_change_that_was_never_written_ends_the_row() -> Outcome {
    struct Browser(Memory);
    impl Store for Browser {
        async fn list(&self) -> Result<Vec<String>, StoreError> {
            self.0.list().await
        }
        async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
            let content = self.0.read(path).await?;
            if content.is_empty() { Err(StoreError::Missing(path.into())) } else { Ok(content) }
        }
    }
    let store = Memory::default();
    let mut safety = Safety::new("one");
    let (mut editor, _) = edited("parts/a.dat", "0 a", "0 b")?;
    block_on(safety.keep(&editor.unsaved(), &store))?;
    editor.write(&[(0..1, vec!["0 c"])], Step::New)?;
    block_on(safety.keep(&editor.unsaved(), &store))?;
    block_on(store.write("one/1-0-2", b""))?;
    block_on(store.write("one/7-0-0", b""))?;
    let left = block_on(Safety::rescue(&Browser(store), |_| false))?;
    let texts: Vec<_> = left.iter().map(|(_, part)| part.as_ref().map(|part| part.document.text())).collect();
    assert_eq!(texts, [Some("0 c".to_owned()), None]);
    Ok(())
}

/// proves: INT-314 INT-314a
#[test]
fn a_renamed_part_leaves_a_file_that_somebody_else_wrote() -> Outcome {
    let (mut editor, part) = edited("parts/a.dat", "0 old", "0 mine")?;
    editor.rename(part, home("parts/b.dat"))?;
    let store: Memory = [("parts/a.dat", "0 theirs\r\n")].into_iter().collect();
    let saving = editor.saving(part).ok_or("nothing to save")?;
    let Saved::Changed(place, theirs) = block_on(saving.run(&store))? else { return Err("it is gone".into()) };
    assert_eq!((place, theirs.text()), (home("parts/a.dat"), "0 theirs\r\n".into()));
    assert_eq!(block_on(store.list())?, ["parts/a.dat"]);
    // Theirs: the part is that file again.
    editor.note_saved(part, home("parts/a.dat"), theirs.clone());
    editor.revert(part)?;
    let now = &editor.parts()[0];
    assert_eq!(
        (now.name(), now.is_changed(), now.document().text().lines().next()),
        ("a.dat", false, Some("0 theirs"))
    );
    // Mine: it goes to the new place.
    assert!(matches!(block_on(saving.anyway([theirs]).run(&store))?, Saved::Written));
    assert_eq!(block_on(store.list())?, ["parts/b.dat"]);
    Ok(())
}

/// What one program left behind and the next one found.
fn left_behind(editor: &Editor) -> Result<Unsaved, Box<dyn Error>> {
    let store = Memory::default();
    block_on(Safety::new("one").keep(&editor.unsaved(), &store))?;
    found(&store).pop().ok_or_else(|| "nothing was left".into())
}

/// proves: INT-314a INT-330
#[test]
fn a_part_that_is_brought_back_still_knows_what_its_file_said() -> Outcome {
    let (mut before, part) = edited("parts/a.dat", "0 old", "0 mine")?;
    before.rename(part, home("parts/b.dat"))?;
    let mut editor = Editor::new();
    let part = editor.bring_back(left_behind(&before)?)?;
    let now = editor.get(part).ok_or("no part")?;
    assert_eq!((now.document().text().as_str(), now.name(), now.is_unsaved()), ("0 mine", "b.dat", true));
    // Somebody else wrote the file meanwhile.
    let store: Memory = [("parts/a.dat", "0 theirs")].into_iter().collect();
    let saving = editor.saving(part).ok_or("nothing to save")?;
    assert!(matches!(block_on(saving.run(&store))?, Saved::Changed(..)));
    // Nobody did.
    let store: Memory = [("parts/a.dat", "0 old")].into_iter().collect();
    assert!(matches!(block_on(saving.run(&store))?, Saved::Written));
    assert_eq!(block_on(store.list())?, ["parts/b.dat"]);
    // One step back is what the file said.
    editor.run(&mut Viewing::default(), "undo")?;
    assert_eq!(editor.part().map(|part| part.document().text()), Some("0 old".into()));
    Ok(())
}

#[test]
fn two_versions_of_one_part_both_come_back() -> Outcome {
    let versions = ["0 one", "0 two", "0 three"].map(|text| left_behind(&edited("parts/a.dat", "0 old", text)?.0));
    let mut editor = Editor::new();
    for version in versions {
        editor.bring_back(version?)?;
    }
    let now = editor.parts().iter().map(|part| (part.name(), part.document().text(), part.is_new()));
    let expected = [("a.dat", "0 one", false), ("a-2.dat", "0 two", true), ("a-3.dat", "0 three", true)];
    assert_eq!(now.collect::<Vec<_>>(), expected.map(|(name, text, is_new)| (name, text.to_owned(), is_new)));
    Ok(())
}

/// A folder somewhere in a network, where every write takes a shorter time than the one before.
struct Slow {
    store: Memory,
    next: Cell<usize>,
}

impl Store for Slow {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        self.store.list().await
    }
    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        self.store.read(path).await
    }
    async fn write(&self, path: &str, content: &[u8]) -> Result<(), StoreError> {
        let mut left = self.next.replace(self.next.get().saturating_sub(5));
        std::future::poll_fn(|context| {
            context.waker().wake_by_ref();
            left = left.saturating_sub(1);
            if left == 0 { std::task::Poll::Ready(()) } else { std::task::Poll::Pending }
        })
        .await;
        self.store.write(path, content).await
    }
}

/// proves: INT-314
#[test]
fn a_slow_save_never_replaces_a_later_one() -> Outcome {
    let slow = Slow { store: [("parts/a.dat", "0 old")].into_iter().collect(), next: Cell::new(20) };
    let shelves = block_on(Shelves::with(Layer::Project, slow, true))?;
    let (mut editor, part) = edited("parts/a.dat", "0 old", "0 one")?;
    let one = editor.saving(part).ok_or("nothing to save")?;
    editor.write(&[(0..1, vec!["0 two"])], Step::New)?;
    let two = editor.saving(part).ok_or("nothing to save")?;
    let saved = block_on(all([shelves.save(&one), shelves.save(&two)]));
    // The later one sees what the earlier one wrote.
    assert!(
        matches!(&saved[..], [Ok(Saved::Written), Ok(Saved::Changed(_, there))] if there.text().starts_with("0 one"))
    );
    editor.note_written(&one);
    let two = editor.saving(part).ok_or("nothing to save")?;
    assert!(matches!(block_on(shelves.save(&two))?, Saved::Written));
    let file = home("parts/a.dat");
    block_on(all([shelves.write(&file, b"0 three"), shelves.write(&file, b"0 four")]));
    assert_eq!(block_on(shelves.read(&file.key()))?, b"0 four");
    Ok(())
}
