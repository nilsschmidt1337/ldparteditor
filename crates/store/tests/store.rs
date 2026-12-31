//! Archives and packs give back what was put in, and nothing else.

use std::collections::BTreeSet;
use std::error::Error;

use store::{Entry, Memory, Packs, Store, StoreError, build, entries, zip};

type Outcome = Result<(), Box<dyn Error>>;

/// proves: INT-316
#[test]
fn an_archive_holds_what_was_put_in() -> Outcome {
    let files = [("parts/ä.dat".to_owned(), b"0 a\r\n".repeat(500)), ("p/48/b.dat".to_owned(), Vec::new())];
    let archive = zip(&files);
    assert!(archive.len() < 400);
    let read: Vec<(String, Vec<u8>)> = entries(&archive, 5_000)?
        .iter()
        .map(|entry| Ok((entry.path.clone(), entry.content()?)))
        .collect::<Result<_, StoreError>>()?;
    assert_eq!(read, files);
    // Every other program must read it too.
    let place = std::env::temp_dir().join(format!("part-editor-{}.zip", std::process::id()));
    std::fs::write(&place, &archive)?;
    let checked = std::process::Command::new("python3").args(["-I", "-m", "zipfile", "-t"]).arg(&place).output();
    std::fs::remove_file(&place)?;
    assert!(checked?.stdout.starts_with(b"Done testing"));
    Ok(())
}

#[test]
fn a_damaged_or_hostile_archive_does_no_harm() -> Outcome {
    let archive = zip(&[
        ("../evil.dat".into(), b"x".to_vec()),
        ("/root.dat".into(), b"x".to_vec()),
        ("good.dat".into(), b"fine".to_vec()),
    ]);
    let found = entries(&archive, 100)?;
    assert_eq!(found.iter().map(|entry| &*entry.path).collect::<Vec<_>>(), ["good.dat"]);
    // Nobody unpacks more than they want to.
    assert!(entries(&archive, 3).is_err());
    for length in 0..archive.len() {
        assert!(entries(&archive[..length], 100).is_err(), "{length}");
    }
    for at in 0..archive.len() {
        let mut damaged = archive.clone();
        damaged[at] ^= 0xFF;
        // It may be read or refused, but it always ends and never gives more than it says.
        for entry in entries(&damaged, usize::MAX).unwrap_or_default() {
            assert!(
                entry.content().is_err() || Entry::content(&entry).is_ok_and(|content| content.len() == entry.size())
            );
        }
    }
    Ok(())
}

/// A pack gives back every byte, and knows what needs what.
#[test]
fn a_pack_holds_a_whole_library() -> Outcome {
    let files = vec![
        ("LDConfig.ldr".to_owned(), b"0 colours".to_vec()),
        (
            "parts/Brick.dat".to_owned(),
            b"0 Brick\t2 x 4\r\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\half.dat\r\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 gone.dat"
                .to_vec(),
        ),
        ("parts/s/half.dat".to_owned(), b"0 ~Half\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat".to_vec()),
        ("p/box.dat".to_owned(), b"0 Box\r\n".repeat(20_000)),
    ];
    let built = build("2026-05", files.clone());
    let packed = |bytes: &[u8]| miniz_oxide::deflate::compress_to_vec(bytes, 9);
    let blocks = built.blocks.iter().enumerate().map(|(at, block)| (format!("x/{at}"), packed(block)));
    let store: Memory = blocks.chain([("x/index".to_owned(), packed(&built.index))]).collect();
    pollster::block_on(async {
        let packs = Packs::open(std::rc::Rc::new(store), "x").await?;
        assert_eq!(packs.list().await?.len(), 4);
        for (path, content) in &files {
            assert_eq!(&packs.read(&path.to_uppercase()).await?, content);
        }
        let pack = packs.pack();
        assert_eq!(pack.release, "2026-05");
        assert_eq!(pack.file("parts/brick.dat").map(|file| &*file.title), Some("Brick 2 x 4"));
        let needed: BTreeSet<&str> = pack.with_needed(["parts/brick.dat"]).iter().map(|file| &*file.path).collect();
        assert_eq!(needed, ["p/box.dat", "parts/Brick.dat", "parts/s/half.dat"].into());
        assert_eq!(pack.users("p/box.dat").map(|file| &*file.path).collect::<Vec<_>>(), ["parts/s/half.dat"]);
        assert!(packs.write("parts/brick.dat", b"").await.is_err());
        Ok(())
    })
}

/// Files that were kept on the device and got damaged there, and what they are where they come from.
struct Kept {
    here: Memory,
    there: Memory,
}

impl Store for Kept {
    async fn list(&self) -> Result<Vec<String>, StoreError> {
        self.there.list().await
    }
    async fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        match self.here.read(path).await {
            Err(StoreError::Missing(_)) => self.there.read(path).await,
            content => content,
        }
    }
    async fn remove(&self, path: &str) -> Result<(), StoreError> {
        self.here.remove(path).await
    }
}

#[test]
fn a_damaged_pack_is_fetched_again() -> Outcome {
    let built = build("2026-05", vec![("parts/a.dat".to_owned(), b"0 A".repeat(50))]);
    let packed = |bytes: &[u8]| miniz_oxide::deflate::compress_to_vec(bytes, 9);
    let whole = [("x/index", packed(&built.index)), ("x/0", packed(&built.blocks[0]))];
    for damaged in [b"no Deflate".to_vec(), packed(b"too short")] {
        let here = whole.iter().map(|(path, _)| (*path, damaged.clone())).collect();
        let kept = Kept { here, there: whole.iter().cloned().collect() };
        pollster::block_on(async {
            let packs = Packs::open(std::rc::Rc::new(kept), "x").await?;
            assert_eq!(packs.read("parts/a.dat").await?, b"0 A".repeat(50));
            Ok::<_, StoreError>(())
        })?;
        // It really is damaged there.
        let all: Memory = whole.iter().map(|(path, _)| (*path, damaged.clone())).collect();
        assert!(pollster::block_on(Packs::open(std::rc::Rc::new(all), "x")).is_err());
    }
    Ok(())
}
