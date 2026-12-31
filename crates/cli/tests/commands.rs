//! The program as somebody uses it: started with words, answering in JSON, working on files.

use std::error::Error;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use serde_json::Value;

type Outcome = Result<(), Box<dyn Error>>;

/// A program that ends with the test, also if that fails.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        // It may have ended by itself.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A folder that is gone after the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!("part-editor-{name}-{}", std::process::id()));
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    /// With a small library, a project and settings.
    fn with_files(name: &str) -> std::io::Result<Self> {
        let folder = Self::new(name)?;
        for (path, text) in [
            (
                "library/LDConfig.ldr",
                "0 LDraw.org Configuration File\n0 !COLOUR Red CODE 4 VALUE #C91A09 EDGE #333333\n",
            ),
            ("library/p/box.dat", "0 Box\n0 !LDRAW_ORG Primitive UPDATE 2025-02\n4 16 0 0 0 1 0 0 1 1 0 0 1 0\n"),
            (
                "library/parts/brick.dat",
                "0 Brick  2 x  4\n0 !LDRAW_ORG Part UPDATE 2026-01\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat\n",
            ),
            (
                "project/parts/own.dat",
                "0 Own\n0 Name: own.dat\n0 !LDRAW_ORG Unofficial_Part\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\piece.dat\n4 16 0 0 0 1 0 0 1 1 0 0 1 0\n",
            ),
            ("project/parts/s/piece.dat", "0 ~Piece\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat\n"),
            ("unofficial/parts/other.dat", "0 Other\n"),
            ("settings.json", r#"{"author":{"name":"Ann Example","user":"annex"}}"#),
        ] {
            folder.write(path, text)?;
        }
        Ok(folder)
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) -> std::io::Result<()> {
        let path = self.0.join(path);
        path.parent().map_or(Ok(()), fs::create_dir_all)?;
        fs::write(path, content)
    }

    fn text(&self, path: &str) -> std::io::Result<String> {
        fs::read_to_string(self.0.join(path))
    }

    fn has(&self, path: &str) -> bool {
        self.0.join(path).exists()
    }

    /// The program with the places of this folder.
    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cli"));
        command.current_dir(&self.0).env_remove("LDRAWDIR");
        command.args("--library library --project project --unofficial unofficial --settings settings.json".split(' '));
        command
    }

    fn answer(&self, words: &str) -> Result<Result<Value, String>, Box<dyn Error>> {
        let answer = self.command().args(words.split(' ').map(|word| word.replace('_', " "))).output()?;
        let value: Value = serde_json::from_slice(&answer.stdout)?;
        let error = value["error"].as_str().map(str::to_owned);
        assert_eq!(answer.status.success(), error.is_none(), "{value}");
        Ok(error.map_or(Ok(value), Err))
    }

    /// What it says to words separated by spaces, with `_` for a space in one.
    fn ask(&self, words: &str) -> Result<Value, Box<dyn Error>> {
        Ok(self.answer(words)??)
    }

    fn refusal(&self, words: &str) -> Result<String, Box<dyn Error>> {
        Ok(self.answer(words)?.err().ok_or("it did it")?)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_part_is_made_changed_renamed_and_copied() -> Outcome {
    let folder = Folder::with_files("make")?;
    let made = folder.ask("run new kind=part name=lamp title=Lamp_with_Cord")?;
    assert_eq!(made["files"], serde_json::json!(["parts/lamp.dat"]));
    let text = folder.text("project/parts/lamp.dat")?;
    assert!(text.starts_with("0 Lamp with Cord\r\n0 Name: lamp.dat\r\n0 Author: Ann Example [annex]\r\n"), "{text}");
    assert!(folder.refusal("run new kind=part name=brick title=x")?.contains("brick.dat"));

    folder.ask("run rename parts/lamp.dat kind=subpart name=cord.dat")?;
    assert!(!folder.has("project/parts/lamp.dat"));
    assert!(folder.text("project/parts/s/cord.dat")?.contains("0 Name: s\\cord.dat"));

    folder.ask("run subfile parts/own.dat --lines 5 name=owns01 cut=true")?;
    assert!(folder.text("project/parts/own.dat")?.contains("s\\owns01.dat"));
    assert!(folder.text("project/parts/s/owns01.dat")?.contains("4 16 0 0 0 1 0 0 1 1 0 0 1 0"));

    let copied = folder.ask("run copy-to-unofficial parts/own.dat with=needed")?;
    assert_eq!(copied["files"].as_array().map(Vec::len), Some(3), "{copied}");
    folder.write("unofficial/parts/own.dat", "0 Somebody else's\n")?;
    let refused = folder.refusal("run copy-to-unofficial parts/own.dat with=nothing")?;
    assert!(refused.contains("parts/own.dat"), "{refused}");
    assert_eq!(folder.text("unofficial/parts/own.dat")?, "0 Somebody else's\n");
    folder.ask("run copy-to-unofficial parts/own.dat with=nothing --replace")?;
    assert_eq!(folder.text("unofficial/parts/own.dat")?, folder.text("project/parts/own.dat")?);
    Ok(())
}

#[test]
fn an_archive_has_everything_that_is_not_released() -> Outcome {
    let folder = Folder::with_files("archive")?;
    let picture =
        "0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 face.png\n0 !TEXMAP END\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 gone.dat\n";
    folder.write("project/parts/own.dat", format!("{}{picture}", folder.text("project/parts/own.dat")?))?;
    folder.write("project/parts/textures/face.png", b"picture")?;
    let answer = folder.ask("run export parts/own.dat --out own.zip")?;
    assert_eq!(answer["missing"], serde_json::json!({ "gone.dat": "own.dat" }));
    let archive = fs::read(folder.0.join("own.zip"))?;
    let entries = store::entries(&archive, 10_000)?;
    let paths: Vec<&str> = entries.iter().map(|entry| &*entry.path).collect();
    assert_eq!(paths, ["parts/own.dat", "parts/s/piece.dat", "parts/textures/face.png"]);
    Ok(())
}

#[test]
fn an_stl_file_becomes_a_part() -> Outcome {
    let folder = Folder::with_files("stl")?;
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../editor/tests/files/text.stl"), folder.0.join("shape.stl"))?;
    folder.ask("run import shape.stl")?;
    assert!(folder.text("shape.dat")?.contains("\r\n3 16 "));
    // In a folder of the project it becomes a part of that, whatever the folder is called.
    fs::create_dir_all(folder.0.join("project/scans"))?;
    fs::copy(folder.0.join("shape.stl"), folder.0.join("project/scans/Shape.STL"))?;
    folder.ask("run import project/scans/Shape.STL")?;
    assert!(folder.text("project/parts/Shape.dat")?.contains("0 Name: Shape.dat"));
    Ok(())
}

#[test]
fn settings_are_shown_changed_and_taken_over() -> Outcome {
    let folder = Folder::with_files("settings")?;
    let value = |settings: &Value, name: &str| {
        settings.as_array()?.iter().find(|known| known["name"] == name)?["usual"].as_str().map(str::to_owned)
    };
    assert_eq!(value(&folder.ask("settings")?, "user").as_deref(), Some("annex"));
    folder.ask("settings theme=dark autosave=5")?;
    let changed = folder.ask("settings")?;
    assert_eq!([value(&changed, "theme"), value(&changed, "autosave")], [Some("dark".into()), Some("5".into())]);
    assert!(folder.refusal("settings autosave=11")?.contains("from 0 to 10"));
    assert_eq!(folder.refusal("run theme")?, "Only the page can do theme");
    let original = Path::new(env!("CARGO_MANIFEST_DIR")).join("../editor/tests/files/original/settings.gz");
    fs::copy(original, folder.0.join("settings.gz"))?;
    let taken = folder.ask("settings --from settings.gz")?;
    assert_eq!(value(&taken["settings"], "theme").as_deref(), Some("dracula"));
    // A name with a mistake in it doesn't put everything back to what is usual.
    folder.refusal("settings --from missing.json")?;
    assert_eq!(value(&folder.ask("settings")?, "theme").as_deref(), Some("dracula"));
    Ok(())
}

#[test]
fn a_shortcut_is_followed_from_where_it_is() -> Outcome {
    let folder = Folder::with_files("shortcut")?;
    let link = |target: &str| {
        let mut bytes = vec![0_u8; 0x4C];
        (bytes[0], bytes[20]) = (0x4C, 1 << 7 | 1 << 3);
        bytes.extend((target.encode_utf16().count() as u16).to_le_bytes());
        bytes.extend(target.encode_utf16().flat_map(u16::to_le_bytes));
        bytes
    };
    folder.write("links/own.lnk", link("..\\project\\parts\\own.dat"))?;
    folder.write("links/itself.lnk", link("itself.lnk"))?;
    folder.ask("run save-as links/own.lnk name=second")?;
    assert!(folder.text("project/parts/second.dat")?.starts_with("0 Own"));
    let itself = folder.command().args(["run", "save", "links/itself.lnk"]).output()?;
    assert!(itself.status.code().is_some(), "it never ends: {itself:?}");
    Ok(())
}

#[test]
fn a_name_says_where_something_goes_and_replaces_nothing() -> Outcome {
    let folder = Folder::with_files("names")?;
    let answer = folder.ask("run save-as parts/own.dat name=given.zip")?;
    assert_eq!(answer["files"], serde_json::json!(["given.zip"]));
    assert!(folder.has("given.zip"));
    folder.ask("run new-project name=Wheels")?;
    assert!(folder.has("Wheels/parts/s"));
    assert!(folder.refusal("run new-project name=Wheels")?.contains("Wheels"));
    Ok(())
}

#[test]
fn files_beside_a_part_are_found_as_in_a_library() -> Outcome {
    let folder = Folder::with_files("beside")?;
    let check = |path: &str| {
        let words = ["check", path, "--library", "library"];
        let answer = Command::new(env!("CARGO_BIN_EXE_cli")).current_dir(&folder.0).args(words).output()?;
        Ok::<_, Box<dyn Error>>(String::from_utf8(answer.stdout)?)
    };
    for path in ["project/parts/own.dat", "project/parts/s/piece.dat"] {
        assert!(!check(path)?.contains("neither in the project"), "{path}");
    }
    folder.write("project/parts/own.dat", "0 Own\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 s\\gone.dat\n")?;
    assert!(check("project/parts/own.dat")?.contains("neither in the project"));
    Ok(())
}

#[test]
fn a_pack_says_the_same_as_its_library() -> Outcome {
    let folder = Folder::with_files("pack")?;
    let packs = folder.ask("pack packs")?;
    assert_eq!(packs["packs"][0]["release"], "2026-01");
    let again = folder.ask("pack again")?;
    assert_eq!(packs, again, "the same library gives the same pack");
    let found = folder.ask("find brick 2 x 4 --library packs")?;
    assert_eq!(found[0]["file"], "parts/brick.dat");
    // Folders have no list of titles, but are found as well.
    assert_eq!(folder.ask("find brick 2 x 4")?[0], found[0]);
    // The files beside a part would be found without any library.
    fs::copy(folder.0.join("library/parts/brick.dat"), folder.0.join("brick.dat"))?;
    let read = |library: &str| {
        let words = ["run", "export", "brick.dat", "--out", "brick.zip", "--library", library];
        let answer = Command::new(env!("CARGO_BIN_EXE_cli")).current_dir(&folder.0).args(words).output()?;
        Ok::<_, Box<dyn Error>>((answer.status.success(), fs::read(folder.0.join("brick.zip"))?))
    };
    assert_eq!(read("packs")?, read("library")?);
    Ok(())
}

/// proves: TXT-043 TXT-044
#[test]
fn a_picture_goes_into_a_part_and_out_again() -> Outcome {
    let folder = Folder::with_files("picture")?;
    let picture = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../web/assets/icon-192.png"))?;
    fs::write(folder.0.join("a.png"), &picture)?;
    folder.ask("run embed-picture project/parts/own.dat --picture a.png")?;
    let text = folder.text("project/parts/own.dat")?;
    let at = text.lines().position(|line| line == "0 !DATA a.png").ok_or("it isn't in the part")? + 1;
    let taking = format!("run save-embedded-pictures project/parts/own.dat --lines {at}");
    assert_eq!(folder.refusal(&taking)?, "./a.png exists, see --replace");
    assert_eq!(folder.ask(&format!("{taking} --out taken"))?["files"][0], "taken/a.png");
    assert_eq!(fs::read(folder.0.join("taken/a.png"))?, picture);
    Ok(())
}

/// The system ends the program in the middle of writing, as the file may not become larger than 4 KB.
///
/// proves: INT-314
#[cfg(unix)]
#[test]
fn a_program_that_dies_while_it_writes_leaves_the_old_file() -> Outcome {
    let folder = Folder::with_files("die")?;
    let line = "4 16 0 0 0 1 0 0 1 1 0 0 1 0\r\n";
    let old = format!("0 Large\r\n0 Name: large.dat\r\n{}", line.repeat(2000));
    folder.write("project/parts/large.dat", &old)?;
    let limited = "ulimit -c 0; ulimit -f 4; exec \"$0\" \"$@\"";
    let program = env!("CARGO_BIN_EXE_cli");
    let words = "--library library --project project run rename parts/large.dat kind=part name=heavy.dat".split(' ');
    let ended = Command::new("bash").args(["-c", limited, program]).args(words).current_dir(&folder.0).output()?;
    assert!(!ended.status.success(), "it must not get through");
    assert_eq!(folder.text("project/parts/large.dat")?, old);
    assert!(!folder.has("project/parts/heavy.dat"));
    folder.ask("run rename parts/large.dat kind=part name=heavy.dat")?;
    assert!(folder.text("project/parts/heavy.dat")?.ends_with(&line.repeat(2000)));
    assert!(!folder.has("project/parts/large.dat"));
    Ok(())
}

#[test]
fn the_server_gives_out_its_folder_and_nothing_else() -> Outcome {
    let folder = Folder::with_files("serve")?;
    folder.write("page/index.html", "<title>Hello</title>")?;
    folder.write("page/a b.dat", "0 a")?;
    let mut server = Running(folder.command().args(["serve", "page"]).stdout(Stdio::piped()).spawn()?);
    let mut first = String::new();
    BufReader::new(server.0.stdout.take().ok_or("no answer")?).read_line(&mut first)?;
    let first: Value = serde_json::from_str(&first)?;
    let address = first["address"].as_str().ok_or("no address")?;
    let host = address.trim_start_matches("http://").trim_end_matches('/').to_owned();
    let get = |method: &str, target: &str| -> Result<String, Box<dyn Error>> {
        let mut stream = TcpStream::connect(&host)?;
        write!(stream, "{method} {target} HTTP/1.1\r\nHost: {host}\r\n\r\n")?;
        stream.shutdown(std::net::Shutdown::Write)?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer)?;
        Ok(answer)
    };
    assert!(get("GET", "/")?.ends_with("\r\n\r\n<title>Hello</title>"));
    assert!(get("GET", "/a%20b.dat?x")?.ends_with("\r\n\r\n0 a"));
    assert!(get("HEAD", "/")?.ends_with("\r\n\r\n"));
    for target in
        ["/../settings.json", "/%2e%2e/settings.json", "//etc/passwd", "/..%5csettings.json", "/missing", "/%"]
    {
        assert!(get("GET", target)?.starts_with("HTTP/1.1 404"), "{target}");
    }
    assert!(get("POST", "/")?.starts_with("HTTP/1.1 405"));
    // A page elsewhere may give this computer a name of its own, but can't read with it.
    let foreign = get("GET", "/ HTTP/1.1\r\nHost: elsewhere.example\r\nX:")?;
    assert!(foreign.starts_with("HTTP/1.1 403") && !foreign.contains("Hello"), "{foreign}");
    Ok(())
}

const FAULTY: &str = "0 Faulty\n0 Name: a.dat\n2 4 0 0 0 1 0 0\n2 7 0 0 0 5 0 0\n";

#[test]
fn files_of_the_library_are_never_changed() -> Outcome {
    let folder = Folder::with_files("library")?;
    folder.write("library/parts/a.dat", FAULTY)?;
    folder.write("own/b.dat", FAULTY)?;
    for words in ["fix library/parts/a.dat", "fix library/parts/a.dat EdgeColour"] {
        assert!(folder.refusal(words)?.contains("can't be changed"), "{words}");
    }
    assert_eq!(folder.text("library/parts/a.dat")?, FAULTY);
    let answer = folder.ask("fix own/b.dat EdgeColour MissingFile")?;
    assert!(answer["changed"] == true && answer["fixed"] == 1, "{answer}");
    assert!(folder.text("own/b.dat")?.contains("2 24 0 0 0 1 0 0"));
    // A version of its own goes into the project, and the library stays as it is.
    folder.ask("run save-as library/parts/a.dat name=a")?;
    assert_eq!(folder.text("library/parts/a.dat")?, FAULTY);
    assert!(folder.text("project/parts/a.dat")?.starts_with("0 Faulty"));
    Ok(())
}

#[test]
fn everything_is_answered() -> Outcome {
    let folder = Folder::with_files("answers")?;
    folder.write("own/b.dat", FAULTY)?;
    #[cfg(unix)]
    std::os::unix::fs::symlink("..", folder.0.join("own/around"))?;
    let answer = folder.ask("check own")?;
    assert!(answer["parts"] == 1 && answer["problems"].as_array().is_some_and(|all| !all.is_empty()), "{answer}");
    for words in [
        "run fix-all own/b.dat colour=4",
        "picture own/b.dat b.png --size 1e9",
        "picture own/b.dat b.png --size NaN",
        "check gone",
    ] {
        folder.refusal(words)?;
    }
    assert_eq!(folder.text("own/b.dat")?, FAULTY);
    Ok(())
}
