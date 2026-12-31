//! The part editor on the command line: the same commands as on the page, for files, scripts and agents.

mod desk;
mod disk;
mod pack;
mod serve;

use std::collections::BTreeSet;
use std::io::Write;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use desk::{Desk, read_settings, write};
use editor::{PREFERENCES, Preference, Request as Asked, Stage, Theme, Viewing, commands};
use ldraw::{Document, IssueKind, Kind, Layer, Library, LineId, flatten_lines};
use serde_json::{Value, json};
use tools::{Field, Selection, Setup, Tool};
use viewport::{Area, Camera, Frame, Renderer, Shot};

const HELP: &str = "\
Usage:
  cli help                                 this
  cli commands                             all commands and their settings, as JSON
  cli run COMMAND [PART] [NAME=VALUE]...   does something with a part and writes what it changed
  cli check PATH...                        what is wrong with parts, or with all parts in folders
  cli fix PART [KIND]...                   repairs these kinds of problems, or all that need no decision
  cli find WORDS...                        files whose name or title has all words
  cli picture PART PICTURE.png             draws a part
  cli settings [NAME=VALUE]...             shows the stored settings, or changes them
  cli pack FOLDER                          makes packs of the libraries, as the page needs them
  cli serve [FOLDER]                       gives the page out to this computer (dist)
Options:
  --library PLACE      the LDraw library (else the folder in the variable LDRAWDIR)
  --unofficial PLACE   parts that wait for their release
                       A library is a folder, a folder with packs, or for `pack` also a ZIP archive.
  --project FOLDER     the project, in which new files are made
  --settings FILE      stored settings, for example the name for headers (part-editor/settings.json where this
                       computer keeps settings); `settings --from FILE` reads others, also the original program's
  --font FILE          a font for the tool text; its name is that of the file without the ending
  --picture FILE       the picture for the command embed-picture
  --lines LINES        what is selected before: 3,7-9 are lines, and 12#0 is the first shape that comes with line 12
  --out FILE           write the shown part, archive or settings here instead, or pictures into this folder
  --replace            files with other content may be replaced
  --size PIXELS        width and height of the picture (1024)
  --view YAW,PITCH     from where the part is seen, in degrees (30,25)
  --faces STYLE        how surfaces look: own, random, sides, marked-back, fronts, flatness, bulges, wireframe,
                       random-subparts or real (own)
  --edges STYLE        which edges are drawn: as-seen, all, edges, conditional, black or none (as-seen)
  --theme THEME        light or dark, for the background it is shown on (light)
  --toggle COMMANDS    commands that show or hide something, such as show-points,show-floor. Axes, rulers and numbers
                       are written over a view by the page and never in the picture
  --port NUMBER        where `serve` listens (any free one)";

/// Pixels that a picture can be wide and high; every graphics chip can draw these.
const SIZES: RangeInclusive<u32> = 1..=8192;

type Failure = Box<dyn std::error::Error>;

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args_os().skip(1).map(|word| word.to_string_lossy().into_owned()).collect();
    let answer = pollster::block_on(answer(&words));
    let is_done = answer.is_ok();
    let answer = answer.unwrap_or_else(|error| json!({ "error": error.to_string() }));
    // Whoever asked may have heard enough.
    let _ = writeln!(std::io::stdout(), "{answer}");
    if is_done { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

/// What was asked for: words and options.
struct Request<'a> {
    words: Vec<&'a str>,
    options: Vec<(&'a str, &'a str)>,
}

impl<'a> Request<'a> {
    fn read(given: &'a [String]) -> Result<Self, Failure> {
        const WITH_VALUE: [&str; 16] = [
            "font",
            "picture",
            "library",
            "unofficial",
            "project",
            "settings",
            "from",
            "lines",
            "out",
            "size",
            "view",
            "port",
            "faces",
            "edges",
            "theme",
            "toggle",
        ];
        let mut request = Self { words: Vec::new(), options: Vec::new() };
        let mut given = given.iter().map(String::as_str);
        while let Some(word) = given.next() {
            match word.strip_prefix("--") {
                Some("replace") => request.options.push(("replace", "")),
                Some(name) if WITH_VALUE.contains(&name) => {
                    request.options.push((name, given.next().ok_or(format!("--{name} needs a value"))?));
                }
                Some(name) => return Err(format!("There is no option --{name}\n{HELP}").into()),
                None => request.words.push(word),
            }
        }
        Ok(request)
    }

    fn option(&self, name: &str) -> Option<&'a str> {
        self.options.iter().find(|(known, _)| *known == name).map(|(_, value)| *value)
    }

    fn out(&self) -> Option<&'a Path> {
        self.option("out").map(Path::new)
    }

    /// Where settings are stored.
    fn settings(&self) -> Result<PathBuf, Failure> {
        let home = || Some(std::env::home_dir()?.join(".config"));
        let folder = || std::env::var_os("XDG_CONFIG_HOME").or_else(|| std::env::var_os("APPDATA")).map(PathBuf::from);
        let usual = || Some(folder().or_else(home)?.join("part-editor/settings.json"));
        Ok(self.option("settings").map(PathBuf::from).or_else(usual).ok_or("Name a file: --settings FILE")?)
    }
}

async fn answer(words: &[String]) -> Result<Value, Failure> {
    let request = Request::read(words)?;
    match &request.words[..] {
        ["help"] => Ok(json!({ "help": HELP.lines().collect::<Vec<_>>() })),
        ["commands"] => Ok(list()),
        ["run", command, words @ ..] => run(&request, command, words).await,
        ["check", first, rest @ ..] => check(&request, &[&[*first], rest].concat()).await,
        ["fix", part, kinds @ ..] => fix(&request, part, kinds).await,
        ["find", words @ ..] => find(&request, &words.join(" ")).await,
        ["picture", part, picture] => draw(&request, Path::new(part), Path::new(picture)).await,
        ["settings", changes @ ..] => settings(&request, changes).await,
        ["pack", folder] => {
            let layers = [(Layer::Official, "library"), (Layer::Unofficial, "unofficial")];
            let sources: Vec<_> =
                layers.iter().filter_map(|(layer, name)| Some((*layer, request.option(name)?))).collect();
            if sources.is_empty() {
                return Err("Say where the library is: --library PLACE".into());
            }
            pack::make(Path::new(folder), &sources).await
        }
        ["serve", folder @ ..] => {
            let port = request.option("port").unwrap_or("0").parse()?;
            serve::serve(Path::new(folder.first().unwrap_or(&"dist")), port)?;
            Ok(Value::Null)
        }
        _ => Err(HELP.into()),
    }
}

fn list() -> Value {
    let (editor, viewing) = (editor::Editor::new(), Viewing::default());
    commands()
        .map(|command| {
            let usual = command.usual_setup(&editor, &viewing);
            let fields: Vec<Value> = command.fields().iter().map(|field| describe(field, &usual[field.id])).collect();
            let about = Tool::named(command.id).map_or("", |tool| tool.about);
            json!({ "command": command.id, "title": command.title, "formerly": command.formerly, "about": about,
                "keys": command.keys, "settings": fields })
        })
        .collect()
}

fn describe(field: &Field, usual: &str) -> Value {
    let values = match field.kind {
        tools::Kind::Number { least, most, .. } => json!([least.to_string(), most.to_string()]),
        tools::Kind::Whole { least, most } => json!([least, most]),
        tools::Kind::Point(_) => json!("X Y Z"),
        tools::Kind::Axes => json!("some of XYZ"),
        tools::Kind::Frame => json!("where the origin is, then where x, y and z point to: 12 numbers"),
        tools::Kind::View => json!("where right, down and away are: 9 numbers"),
        tools::Kind::Segment => json!("the two ends of a line: 6 numbers, or nothing"),
        tools::Kind::Colour => json!("a colour code or 0x2RRGGBB"),
        tools::Kind::Colours => json!("colour codes or 0x2RRGGBB with spaces between them"),
        tools::Kind::Switch => json!(["false", "true"]),
        tools::Kind::Choice(choices) => choices.iter().map(|choice| choice.id).collect(),
        tools::Kind::Suggested(choices) => {
            json!({ "text": choices.iter().map(|choice| choice.id).collect::<Vec<_>>() })
        }
        tools::Kind::Font => json!("the name of a font"),
        tools::Kind::Text => Value::Null,
    };
    json!({ "name": field.id, "title": field.label, "help": field.help, "usual": usual, "values": values })
}

/// Splits `NAME=VALUE`.
fn read_setup(words: &[&str]) -> Result<Setup, Failure> {
    let pair = |word: &&str| {
        let (name, value) = word.split_once('=').ok_or(format!("{word} is not NAME=VALUE"))?;
        Ok((name.to_owned(), value.to_owned()))
    };
    words.iter().map(pair).collect()
}

async fn run(request: &Request<'_>, command: &str, words: &[&str]) -> Result<Value, Failure> {
    let (part, words) = match words {
        [part, rest @ ..] if !part.contains('=') || Path::new(part).is_file() => (Some(*part), rest),
        words => (None, words),
    };
    let mut desk = Desk::new(request).await?;
    if let Some(part) = part {
        desk.open(Path::new(part)).await?;
    }
    if let (Some(lines), Some(part)) = (request.option("lines"), desk.editor.part()) {
        let selection = read_selection(part.document(), desk.editor.library(), lines);
        desk.editor.select(selection.ok_or("--lines needs lines of the part, like 3,7-9,12#0")?)?;
    }
    if let Some(font) = request.option("font").map(Path::new) {
        let name = font.file_stem().unwrap_or_default().to_string_lossy();
        desk.editor.add_font(&name, std::fs::read(font)?)?;
    }
    let mut viewing = Viewing::default();
    let mut done = desk.editor.run_with(&mut viewing, command, &read_setup(words)?)?;
    let mut output = tools::Output::default();
    if let Some(job) = desk.editor.job() {
        desk.editor.answer(job.run(&|_| {}))?;
        output = desk.editor.apply_tool()?.output;
    }
    let mut out = request.out();
    let mut written = Vec::new();
    match &done.request {
        None | Some(Asked::Save(_)) => {}
        // Saving under a new name was asked for with everything it needs, and opening has happened.
        Some(Asked::Open) if part.is_some() => {}
        Some(Asked::Export { name, .. }) => {
            let part = desk.editor.part().ok_or("Name a part")?;
            let archive = desk.shelves.archive(desk.editor.library(), part.home(), part.document()).await;
            let to = out.take().or(name.as_deref().map(Path::new)).ok_or("Name the archive: --out FILE.zip")?;
            write(to, &archive.content).await?;
            return Ok(json!({ "files": [to], "missing": archive.missing }));
        }
        Some(Asked::EmbedPicture) => {
            let picture = Path::new(request.option("picture").ok_or("Name the picture: --picture FILE.png")?);
            let name = picture.file_name().unwrap_or_default().to_string_lossy();
            done.message = desk.editor.embed_picture(&mut viewing, &name, &std::fs::read(picture)?)?.message;
        }
        Some(Asked::SavePictures(pictures)) => {
            let folder = request.out().unwrap_or(Path::new("."));
            for (name, content) in pictures {
                let file = folder.join(name);
                if file.exists() && request.option("replace").is_none() {
                    return Err(format!("{} exists, see --replace", file.display()).into());
                }
                write(&file, content).await?;
                written.push(file.to_string_lossy().into_owned());
            }
            return Ok(json!({ "files": written }));
        }
        Some(Asked::CopyToUnofficial(_, with)) => {
            let part = desk.editor.part().ok_or("Name a part")?;
            let files = desk.shelves.copies(desk.editor.library(), part.home(), part.document(), *with).await;
            let replaced: Vec<&str> = desk.shelves.replaced(&files).await.iter().map(|home| &*home.path).collect();
            if !replaced.is_empty() && request.option("replace").is_none() {
                return Err(format!("These exist with other content, see --replace: {}", replaced.join(", ")).into());
            }
            for (home, content) in files {
                desk.shelves.write(&home, &content).await?;
                written.push(home.path);
            }
        }
        Some(Asked::NewProject(name)) => {
            let project = free(name.into())?;
            for folder in Kind::ALL.map(Kind::folder).into_iter().chain(["parts/textures"]) {
                std::fs::create_dir_all(project.join(folder))?;
            }
            return Ok(json!({ "project": project }));
        }
        Some(Asked::RenameProject(name)) => {
            let project = desk.project.ok_or("Name the folder of the project: --project FOLDER")?;
            let to = free(project.with_file_name(name))?;
            std::fs::rename(&project, &to)?;
            return Ok(json!({ "project": to }));
        }
        Some(asked) => {
            if !desk.settings.answer(asked)? {
                return Err(format!("Only the page can do {command}").into());
            }
            return keep(request, &desk.settings).await;
        }
    }
    let (changed, files) = desk.finish(out).await?;
    written.extend(files);
    let selected = desk.editor.part().map(|part| {
        let points: Vec<_> = part.selection().points.values().map(tools::SettingValue::write).collect();
        json!({ "lines": write_selection(part.document(), part.selection()), "points": points })
    });
    let counts: Vec<_> = output.counts.iter().map(ToString::to_string).collect();
    Ok(json!({ "changed": changed, "message": done.message, "result": counts, "text": output.text, "file": output.file,
        "files": written, "selected": selected }))
}

/// A path that nobody has yet.
fn free(path: PathBuf) -> Result<PathBuf, Failure> {
    if path.exists() { Err(format!("There is another {}", path.display()).into()) } else { Ok(path) }
}

/// All parts at some places, by folder. Folders that are only linked have to be named themselves.
fn parts_at(paths: &[&str]) -> Result<BTreeSet<PathBuf>, Failure> {
    let mut found = BTreeSet::new();
    let mut open: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
    while let Some(path) = open.pop() {
        if !path.is_dir() {
            found.insert(path);
            continue;
        }
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let path = entry.path();
            // Links to folders may lead in circles.
            let is_part = || path.extension().is_some_and(|end| end.eq_ignore_ascii_case("dat")) && !path.is_dir();
            if entry.file_type()?.is_dir() || is_part() {
                open.push(path);
            }
        }
    }
    Ok(found)
}

/// What is wrong with parts.
async fn check(request: &Request<'_>, paths: &[&str]) -> Result<Value, Failure> {
    let mut desk = Desk::with_library(request).await?;
    let mut problems = Vec::new();
    let paths = parts_at(paths)?;
    for path in &paths {
        let id = desk.open(path).await?;
        let Some(part) = desk.editor.part() else { continue };
        problems.extend(desk.editor.issues().iter().map(|issue| {
            json!({ "file": path, "line": issue.line.and_then(|line| part.document().position(line)).map(|at| at + 1),
                "severity": issue.kind.severity(), "kind": issue.kind, "problem": issue.words(part.document()),
                "fix": issue.kind.repair().words() })
        }));
        desk.editor.close(id);
    }
    Ok(json!({ "parts": paths.len(), "problems": problems }))
}

/// Repairs some kinds of problems of a part, or all that need no decision.
async fn fix(request: &Request<'_>, part: &str, kinds: &[&str]) -> Result<Value, Failure> {
    if kinds.is_empty() {
        return run(request, "fix-all", &[part]).await;
    }
    let known =
        |kind: &&str| serde_json::from_value(json!(kind)).map_err(|_| format!("There is no kind of problem {kind}"));
    let kinds: Vec<IssueKind> = kinds.iter().map(known).collect::<Result<_, _>>()?;
    let mut desk = Desk::with_library(request).await?;
    desk.open(Path::new(part)).await?;
    let mut issues = desk.editor.issues().to_vec();
    issues.retain(|issue| kinds.contains(&issue.kind));
    let fixed = desk.editor.fix(&issues)?;
    let left = desk.editor.issues().len();
    let (changed, files) = desk.finish(request.out()).await?;
    Ok(json!({ "changed": changed, "fixed": fixed, "left": left, "files": files }))
}

async fn find(request: &Request<'_>, words: &str) -> Result<Value, Failure> {
    let mut desk = Desk::new(request).await?;
    let titles = desk.shelves.titles(desk.editor.library().untitled().cloned()).await;
    desk.editor.update_library(|library| titles.into_iter().for_each(|(file, title)| library.list_titled(file, title)));
    let found = desk.editor.library().search(words);
    let file = |(file, title): &(&ldraw::FileKey, &str)| json!({ "file": file.path, "title": title, "in": file.layer });
    Ok(found.iter().map(file).collect())
}

/// The lines, and single shapes that come with them, that something like `3,7-9,12#0` means. Nothing if the part doesn't
/// have them all.
fn read_selection(document: &Document, library: &Library, text: &str) -> Option<Selection> {
    let position = |number: &str| number.parse::<usize>().ok()?.checked_sub(1);
    let mut selection = Selection::default();
    for word in text.split(',') {
        let mut next = Selection::default();
        if let Some((number, place)) = word.split_once('#') {
            let line = document.line_at(position(number)?)?.id();
            let place = Some(place.parse().ok()?);
            let shapes = flatten_lines(document, None, library, &|other| other == line).shapes;
            next.inside.insert((line, shapes.iter().find(|placed| placed.inside == place)?.inside?));
        } else {
            let (first, last) = word.split_once('-').unwrap_or((word, word));
            let (first, last) = (position(first)?, position(last)?);
            next.lines = (first..=last).map(|at| Some(document.line_at(at)?.id())).collect::<Option<_>>()?;
            next.lines.first()?;
        }
        selection.add(next);
    }
    Some(selection)
}

/// Selected lines and shapes, as [`read_selection`] reads them.
fn write_selection(document: &Document, selection: &Selection) -> String {
    let number = |line: &LineId| document.position(*line).map(|at| at + 1);
    let mut lines: Vec<usize> = selection.lines.iter().filter_map(number).collect();
    lines.sort_unstable();
    let ranges = lines.chunk_by(|a, b| a + 1 == *b).map(|range| match range {
        [first, .., last] => format!("{first}-{last}"),
        _ => range.iter().map(ToString::to_string).collect(),
    });
    let inside = selection.inside.iter().filter_map(|(line, place)| Some(format!("{}#{place}", number(line)?)));
    ranges.chain(inside).collect::<Vec<_>>().join(",")
}

/// Shows or changes what is stored.
async fn settings(request: &Request<'_>, changes: &[&str]) -> Result<Value, Failure> {
    // Only the own ones may not be there yet.
    let from = request.option("from").map(std::fs::canonicalize).transpose()?;
    let is_other = from.is_some();
    let mut settings = read_settings(&from.map_or_else(|| request.settings(), Ok)?)?;
    for (name, value) in read_setup(changes)? {
        Preference::named(&name)?.write(&mut settings, &value)?;
    }
    if !changes.is_empty() || is_other || request.out().is_some() {
        return keep(request, &settings).await;
    }
    Ok(show(&settings))
}

fn show(settings: &editor::Settings) -> Value {
    PREFERENCES.iter().map(|preference| describe(&preference.field, &preference.read(settings))).collect()
}

async fn keep(request: &Request<'_>, settings: &editor::Settings) -> Result<Value, Failure> {
    let to = request.out().map(PathBuf::from).unwrap_or(request.settings()?);
    write(&to, settings.write().as_bytes()).await?;
    Ok(json!({ "files": [to], "settings": show(settings) }))
}

async fn draw(request: &Request<'_>, path: &Path, picture: &Path) -> Result<Value, Failure> {
    let mut desk = Desk::new(request).await?;
    desk.open(path).await?;
    let pixels: u32 = request.option("size").unwrap_or("1024").parse()?;
    if !SIZES.contains(&pixels) {
        return Err(format!("--size goes from {} to {}", SIZES.start(), SIZES.end()).into());
    }
    let size = f64::from(pixels);
    let (yaw, pitch) = request.option("view").unwrap_or("30,25").split_once(',').ok_or("--view needs YAW,PITCH")?;
    let mut stage = Stage::default();
    let mut viewing = Viewing::default();
    for (kind, commands) in [("faces", "faces"), ("edges", "lines")] {
        let Some(style) = request.option(kind) else { continue };
        let command = format!("{commands}-{style}");
        desk.editor.run(&mut viewing, &command).map_err(|_| format!("There is no --{kind} {style}\n{HELP}"))?;
    }
    let theme = match request.option("theme") {
        None | Some("light") => Theme::LIGHT,
        Some("dark") => Theme::DARK,
        Some(other) => return Err(format!("There is no theme {other}").into()),
    };
    for command in request.option("toggle").into_iter().flat_map(|commands| commands.split(',')) {
        desk.editor.run(&mut viewing, command)?;
    }
    let mut asked = BTreeSet::new();
    loop {
        let missing: BTreeSet<_> = stage.refresh(&desk.editor, &viewing).difference(&asked).cloned().collect();
        if missing.is_empty() {
            break;
        }
        asked.extend(missing.iter().cloned());
        desk.fetch(missing).await;
    }
    let camera = stage.fitting(Camera::turned(yaw.parse()?, pitch.parse()?), [size; 2], &[]);
    let area = Area { width: size, height: size, ..Area::default() };
    let view = stage.view(Frame { camera, area }, viewing.active, &viewing, &theme);
    let shot = Shot { scene: stage.scene(), view: &view };
    let drawn = Renderer::new().await?.picture([pixels; 2], &[shot]).await;
    let drawn = drawn.ok_or_else(|| format!("The graphics chip can't make a picture of {pixels} pixels"))?;

    let mut encoder = png::Encoder::new(std::fs::File::create(picture)?, drawn.width, drawn.height);
    encoder.set_color(png::ColorType::Rgba);
    let pixels: Vec<u8> = drawn.straight().collect();
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(json!({ "picture": picture, "width": drawn.width, "height": drawn.height }))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test may stop")]
mod tests {
    use ldraw::{FileKey, Layer};

    use super::*;

    #[test]
    fn a_selection_is_read_only_if_the_part_has_all_of_it() {
        let mut library = Library::default();
        library.insert(FileKey::new(Layer::Beside, "two.dat"), Document::parse("2 24 0 0 0 1 0 0\n2 24 0 0 0 2 0 0"));
        let line = "2 24 0 0 0 1 0 0";
        let document = Document::parse(&format!("{line}\n1 4 0 0 0 1 0 0 0 1 0 0 0 1 two.dat\n{line}"));
        let read = |text: &str| Some(write_selection(&document, &read_selection(&document, &library, text)?));
        for (text, same) in [("3", "3"), ("1-3", "1-3"), ("2#1,1", "1,2#1"), ("2,2#0", "2"), ("2#0,1-2", "1-2")] {
            assert_eq!(read(text).as_deref(), Some(same), "{text}");
        }
        for text in ["", "0", "4", "3-1", "1-4", "1-99999999999", "2#2", "1#0", "a", "1,"] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
