//! Two windows show the same parts.

use std::error::Error;

use editor::{Editor, Errand, Home, Mirror, Step, Viewing, Word};
use ldraw::{Document, Kind, Layer};
use tools::{Selection, Setup};

type Outcome = Result<(), Box<dyn Error>>;

const LINE: &str = "2 24 0 0 0 1 0 0";

struct Window {
    editor: Editor,
    mirror: Mirror,
}

impl Window {
    /// What goes to the other window, as text like in the page.
    fn tell(&mut self) -> Result<Vec<String>, serde_json::Error> {
        self.mirror.tell(&self.editor).iter().map(serde_json::to_string).collect()
    }

    fn hear(&mut self, words: Vec<String>) -> Result<Vec<Word>, serde_json::Error> {
        let mut left = Vec::new();
        for word in words {
            left.extend(self.mirror.hear(&mut self.editor, serde_json::from_str(&word)?));
        }
        Ok(left)
    }

    fn text(&self) -> String {
        self.editor.part().map(|part| part.document().text()).unwrap_or_default()
    }

    fn write(&mut self, at: usize, text: &str) -> Outcome {
        Ok(self.editor.write(&[(at..at, vec![text])], Step::New)?)
    }
}

fn windows() -> Result<[Window; 2], Box<dyn Error>> {
    let mut first = Window { editor: Editor::new(), mirror: Mirror::first() };
    let second = Window { editor: Editor::new(), mirror: Mirror::second() };
    let home = Home::new(Layer::Project, Kind::Part, "one.dat");
    first.editor.open_at(home, Document::read(format!("0 One\r\n{LINE}\r\n{LINE}").as_bytes()));
    Ok([first, second])
}

/// Lets both hear each other until nobody has anything to say.
fn talk(windows: &mut [Window; 2]) -> Outcome {
    for _ in 0..10 {
        let [first, second] = windows;
        let (one, two) = (first.tell()?, second.tell()?);
        if one.is_empty() && two.is_empty() {
            return Ok(());
        }
        second.hear(one)?;
        first.hear(two)?;
    }
    Err("they never stop".into())
}

fn select_line(window: &mut Window, at: usize) -> Outcome {
    let line = window.editor.part().and_then(|part| part.document().line_at(at)).map(|line| line.id());
    Ok(window.editor.select(Selection::of_lines(line))?)
}

fn selected(window: &Window) -> Vec<usize> {
    let part = window.editor.part().into_iter();
    part.flat_map(|part| part.selection().lines.iter().filter_map(|id| part.document().position(*id))).collect()
}

#[test]
fn both_windows_have_the_same_parts() -> Outcome {
    let mut both = windows()?;
    both[0].editor.project = "Hinges".into();
    talk(&mut both)?;
    assert_eq!(both[1].text(), both[0].text());
    assert_eq!(both[1].editor.project, "Hinges");
    both[0].editor.project = "Wheels".into();
    talk(&mut both)?;
    assert_eq!(both[1].editor.project, "Wheels");
    both[1].write(1, "0 // from the second")?;
    talk(&mut both)?;
    both[0].write(1, "0 // from the first")?;
    select_line(&mut both[0], 4)?;
    talk(&mut both)?;
    assert_eq!(both[0].text(), format!("0 One\r\n0 // from the first\r\n0 // from the second\r\n{LINE}\r\n{LINE}"));
    assert_eq!(both[1].text(), both[0].text());
    assert_eq!(selected(&both[1]), [4]);
    select_line(&mut both[1], 3)?;
    talk(&mut both)?;
    assert_eq!(selected(&both[0]), [3]);
    Ok(())
}

#[test]
fn the_first_window_has_the_past_and_the_files() -> Outcome {
    let mut both = windows()?;
    talk(&mut both)?;
    let mut viewing = Viewing::default();
    both[1].write(1, "0 // a")?;
    talk(&mut both)?;
    let part = both[1].editor.part().ok_or("no part")?;
    assert!(part.can_undo() && part.is_changed());
    both[0].editor.run(&mut viewing, "undo")?;
    talk(&mut both)?;
    let part = both[1].editor.part().ok_or("no part")?;
    assert!(!part.can_undo() && part.can_redo() && !part.is_changed());
    assert_eq!(both[1].text(), both[0].text());

    // Saved, renamed, opened, closed.
    both[0].write(1, "0 // b")?;
    talk(&mut both)?;
    let id = both[0].editor.part().ok_or("no part")?.id();
    let document = both[0].editor.part().ok_or("no part")?.document().clone();
    both[0].editor.note_saved(id, Home::new(Layer::Project, Kind::Part, "one.dat"), document);
    both[0].editor.create(Home::new(Layer::Project, Kind::Part, "two.dat"), Document::parse("0 Two"))?;
    talk(&mut both)?;
    let names = |window: &Window| -> Vec<(String, bool)> {
        window.editor.parts().iter().map(|part| (part.name().to_owned(), part.is_changed())).collect()
    };
    assert_eq!(names(&both[1]), [("one.dat".to_owned(), false), ("two.dat".to_owned(), true)]);
    assert_eq!(both[1].text(), "0 Two");
    both[0].editor.close(id);
    talk(&mut both)?;
    assert_eq!(names(&both[1]), names(&both[0]));

    let errand = Errand::Command(None, "save".into(), Setup::default());
    let left = both[0].hear(vec![serde_json::to_string(&Word::Please(errand))?])?;
    assert!(matches!(&left[..], [Word::Please(Errand::Command(None, command, _))] if command == "save"));
    Ok(())
}

#[test]
fn the_first_window_is_right_if_both_change_something_at_once() -> Outcome {
    let mut both = windows()?;
    talk(&mut both)?;
    both[0].write(0, "0 // first")?;
    both[1].write(3, "0 // second")?;
    both[1].write(3, "0 // second again")?;
    talk(&mut both)?;
    assert!(both[0].text().starts_with("0 // first") && !both[0].text().contains("second"));
    assert_eq!(both[1].text(), both[0].text());
    // They go on as before.
    both[1].write(0, "0 // later")?;
    talk(&mut both)?;
    assert!(both[0].text().starts_with("0 // later"));
    // A second window that begins again hears everything again.
    both[1] = Window { editor: Editor::new(), mirror: Mirror::second() };
    let [first, second] = &mut both;
    first.hear(vec![serde_json::to_string(&Word::Hello)?])?;
    second.hear(first.tell()?)?;
    assert_eq!(second.text(), first.text());
    Ok(())
}
