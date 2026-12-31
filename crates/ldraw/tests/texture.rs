//! Lines about pictures: texture lines, pictures inside of files, background pictures, and finding picture files.
#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use std::f64::consts::TAU;

use ldraw::{
    Backdrop, DataLimit, Document, Fault, FileKey, FoundPicture, Layer, Library, Meaning, Method, Outline, Picture,
    Projection, TextureLine, read_data, textured, write_data,
};
use oracle::Job;

const RED: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mP4z8AAAAMBAQD3A0FDAAAAAElFTkSuQmCC";
const GREEN: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mNg+M8AAAICAQBF9FLUAAAAAElFTkSuQmCC";
/// Two pixels with a grey value and an opacity.
const GREY: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNwaAAAAQMAwUeFlx0AAAAASUVORK5CYII=";

fn job(tool: &str, name: &str) -> Job {
    oracle::jobs(tool).into_iter().find(|job| job.name.starts_with(name)).unwrap()
}

/// Fails for every difference that isn't one of the listed fixes.
fn same(job: &Job, differences: Vec<String>) {
    let different = job.unexpected(differences);
    assert!(different.is_empty(), "{}: {different:#?}", job.name);
}

fn meaning(line: &str) -> Meaning {
    Document::parse(line).line_at(0).unwrap().meaning().clone()
}

fn texture(line: &str) -> TextureLine {
    let Meaning::Texture(texture) = meaning(line) else { panic!("{line} is no texture line") };
    *texture
}

fn projection(line: &str) -> Projection {
    let (TextureLine::Start(projection) | TextureLine::Next(projection)) = texture(line) else { panic!("{line}") };
    projection
}

/// proves: TXT-129 TXT-130 TXT-131 TXT-132 TXT-133 TXT-134 TXT-149
#[test]
fn lines_come_from_typed_values() {
    let points = [[0, 1, 2], [3, 4, 5], [6, 7, 8]].map(|point| mesh::Vector(point.map(decimal::Decimal::from)));
    let number = |text: &str| text.parse::<decimal::Decimal>().unwrap();
    let on = |method, picture: &str| Projection { method, points, picture: picture.into(), gloss: None };
    let cylinder = Method::Cylindrical { angle: number("90.5") };
    let sphere = Method::Spherical { across: number("360"), along: number("180") };
    let shiny = Projection { gloss: Some("shine.png".into()), ..on(Method::Planar, "a b.png") };
    for (line, text) in [
        (TextureLine::Start(on(Method::Planar, "a.png")), "0 !TEXMAP START PLANAR 0 1 2 3 4 5 6 7 8 a.png"),
        (TextureLine::Next(on(cylinder, "a.png")), "0 !TEXMAP NEXT CYLINDRICAL 0 1 2 3 4 5 6 7 8 90.5 a.png"),
        (TextureLine::Start(on(sphere, "a.png")), "0 !TEXMAP START SPHERICAL 0 1 2 3 4 5 6 7 8 360 180 a.png"),
        (TextureLine::Next(shiny), "0 !TEXMAP NEXT PLANAR 0 1 2 3 4 5 6 7 8 \"a b.png\" GLOSSMAP shine.png"),
        (TextureLine::Fallback, "0 !TEXMAP FALLBACK"),
        (TextureLine::End, "0 !TEXMAP END"),
    ] {
        assert_eq!(line.to_string(), text);
        assert_eq!(texture(text), line);
    }
    assert_eq!(textured(" 2 24 0 0 0 1 1 1 "), "0 !: 2 24 0 0 0 1 1 1");
    assert!(matches!(meaning("0 !: 2 24 0 0 0 1 1 1"), Meaning::Textured(_)));

    let backdrop = Backdrop {
        origin: points[0],
        angles: points[1],
        scale: [number("1.5"), number("-2")],
        path: "my pictures/a.png".into(),
    };
    let text = "0 !LPE PNG 0 1 2 3 4 5 1.5 -2 my pictures/a.png";
    assert_eq!(backdrop.to_string(), text);
    assert!(matches!(meaning(text), Meaning::Backdrop(read) if *read == backdrop));
}

/// proves: FMT-041
#[test]
fn pictures_are_found_where_the_original_looks() {
    let bytes = |text: &str| read_data(text, DataLimit::default()).unwrap();
    let mut library = Library::default();
    let red = |found: FoundPicture| match found {
        FoundPicture::Here(picture) => Some(picture.pixels[0] == 255),
        FoundPicture::NotLoaded(file) => panic!("{file:?}"),
        FoundPicture::Broken | FoundPicture::Missing => None,
    };
    assert_eq!(red(library.pictures.find("a.png")), None);
    // Every place is asked before those that already have the other picture.
    let places = [
        (Layer::Official, "parts/a.png"),
        (Layer::Official, "parts/textures/a.png"),
        (Layer::Official, "textures/a.png"),
        (Layer::Unofficial, "parts/textures/a.png"),
        (Layer::Project, "textures/a.png"),
        (Layer::Beside, "a.png"),
        (Layer::Beside, "textures/a.png"),
    ];
    for (count, (layer, path)) in places.into_iter().enumerate() {
        let is_red = count % 2 == 0;
        library.fill(FileKey::new(layer, path), &bytes(if is_red { RED } else { GREEN }));
        assert_eq!(red(library.pictures.find("A.png")), Some(is_red), "{path}");
    }
    assert_eq!(red(library.pictures.find(r"C:\Somewhere\else\a.png")), Some(true), "only the name is left of it");
    assert_eq!(red(library.pictures.find("b.png")), None);
    library.fill(FileKey::new(Layer::Beside, "textures/a.png"), b"no picture");
    assert_eq!(red(library.pictures.find("a.png")), None, "a broken file doesn't show another picture");

    library.list(FileKey::new(Layer::Official, "parts/textures/c.png"));
    let part = Document::parse("0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 c.png GLOSSMAP a.png");
    let wanted: Vec<_> = library.wanted_by(&part).into_iter().map(|file| file.path.to_string()).collect();
    assert_eq!(wanted, ["parts/textures/c.png"]);
    let own = format!("0 !DATA c.png\n0 !: {RED}\n{}", part.text());
    assert!(library.wanted_by(&Document::parse(&own)).is_empty(), "a picture in the part comes first");
}

/// proves: WRK-067 FMT-040a
#[test]
fn pictures_in_a_part_have_a_limit() {
    let limits = [0, 45, 46, 5_000_000].map(|kilobytes| DataLimit::from(kilobytes).kilobytes());
    assert_eq!(limits, [45, 45, 46, 1_024_000]);
    assert_eq!(DataLimit::default().kilobytes(), 45);
    let [usual, more] = [DataLimit::default(), DataLimit::from(46)];
    assert!(write_data("a", &[7; 45_000], usual).is_some());
    assert!(write_data("a", &[7; 45_001], usual).is_none() && write_data("a", &[7; 45_001], more).is_some());
    assert!(write_data("a", &[], usual).is_none());
    // What comes after the pixels counts, too.
    let mut long = read_data(RED, usual).unwrap();
    long.resize(45_000, 0);
    let text =
        |bytes: &[u8]| Outline::new(&Document::parse(&write_data("a", bytes, more).unwrap())).pictures["a"].clone();
    assert!(read_data(&text(&long), usual).is_some());
    long.resize(45_003, 0);
    assert!(read_data(&text(&long), usual).is_none() && read_data(&text(&long), more).is_some());

    let grey = Picture::read(&read_data(GREY, usual).unwrap()).unwrap();
    assert_eq!((grey.width, grey.height, &grey.pixels[..]), (1, 1, &[0x40, 0x40, 0x40, 0x80][..]));
}

/// proves: FMT-032a FMT-038 FMT-040b
#[test]
#[ignore = "needs oracle/setup"]
fn the_same_picture_lines_are_wrong() {
    let job = job("texture-problems", "views");
    let part = job.part();
    let result = job.result();
    let theirs = |number: usize, message: &str| {
        result.lines().any(|line| line.split('\t').next() == Some(&number.to_string()) && line.ends_with(message))
    };
    let mut different = Vec::new();
    for (line, number) in part.lines().zip(1..) {
        let ours = matches!(line.meaning(), Meaning::Faulty(Fault::Texture));
        if ours != theirs(number, "Invalid TEXMAP format") {
            different.push(format!("{} {}", if ours { "only ours:" } else { "only theirs:" }, line.text()));
        }
        let is_nameless = matches!(line.meaning(), Meaning::Faulty(Fault::Unnamed));
        assert_eq!(is_nameless, theirs(number, "2 of 3 arguments specified"), "{}", line.text());
    }
    same(&job, different);
}

/// proves: RND-089 RND-090 RND-091 FMT-038
#[test]
#[ignore = "needs oracle/setup"]
fn corners_get_the_same_places_in_a_picture() {
    let job = job("texture-places", "views");
    let part = job.part();
    let (mut now, mut different) = (None, Vec::new());
    for line in job.result().lines() {
        let words: Vec<&str> = line.split('\t').collect();
        let written = part.line_at(words[0].parse::<usize>().unwrap() - 1).unwrap();
        if words[1] == "picture" {
            let projection = projection(written.text());
            assert_eq!([&projection.picture, projection.gloss.as_deref().unwrap_or("null")], words[2..]);
            now = Some(projection);
            continue;
        }
        let projection = now.as_ref().unwrap();
        let Meaning::Shape(shape) = written.meaning() else { panic!("{line}") };
        let theirs: Vec<f64> = words[2..].iter().map(|word| word.parse().unwrap()).collect();
        for ((corner, theirs), number) in shape.points().iter().zip(theirs.as_chunks::<2>().0).zip(1..) {
            // As `print_at` in the shader for a picture that goes all the way around.
            let [x, y, z] = (projection.placement().unwrap() * corner.real()).0;
            let ours = match projection.method {
                Method::Planar => [x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)],
                Method::Cylindrical { .. } => [0.5 + x.atan2(z) / TAU, 1.0 - y],
                Method::Spherical { .. } => {
                    [0.5 + x.atan2(z) / TAU, 0.5 - (y / x.hypot(y).hypot(z)).asin() * 2.0 / TAU]
                }
            };
            // Pictures repeat, so whole numbers make no difference to the original.
            let is_same = |(ours, theirs): (f64, f64)| {
                let gap = ours - theirs;
                (gap - gap.round()).abs() < 1e-5 && (projection.method != Method::Planar || gap.abs() < 1e-5)
            };
            if !ours.into_iter().zip(*theirs).all(is_same) {
                different.push(format!("corner {number} of {}", written.text()));
            }
        }
    }
    same(&job, different);
}

/// proves: RND-094 TXT-044 FMT-040a
#[test]
#[ignore = "needs oracle/setup"]
fn pictures_in_a_part_are_read_in_the_same_way() {
    for job in oracle::jobs("pictures") {
        let pictures = Outline::new(&job.part()).pictures;
        let mut names = 0;
        for line in job.result().lines() {
            let (name, theirs) = line.split_once('\t').unwrap();
            let ours = read_data(&pictures[name], DataLimit::default());
            let theirs = if theirs.is_empty() { None } else { Some(theirs) };
            let written = ours.as_ref().map(|bytes| write_data("a", bytes, DataLimit::default()).unwrap());
            let written = written.map(|text| Outline::new(&Document::parse(&text)).pictures["a"].clone());
            assert_eq!(written.as_deref(), theirs, "{name}");
            assert!(ours.is_none_or(|bytes| Picture::read(&bytes).is_some()), "{name} can be shown");
            names += 1;
        }
        assert_eq!(names, pictures.len(), "{}", job.name);
    }
}

/// proves: TXT-043
#[test]
#[ignore = "needs oracle/setup"]
fn files_are_put_into_a_part_in_the_same_way() {
    for job in oracle::jobs("embed") {
        let name = job.input.file_name().unwrap().to_str().unwrap();
        let bytes = std::fs::read(&job.input).unwrap();
        assert_eq!(write_data(name, &bytes, DataLimit::default()).unwrap(), job.result(), "{}", job.name);
    }
}

#[test]
fn what_nobody_would_write_does_no_harm() {
    // As deep as a line can say it, which once needed a stack as deep.
    assert_eq!(meaning(&"0 !: ".repeat(10_000)), Meaning::Comment);
    // A piece of a picture that says it is longer than any memory.
    assert_eq!(read_data("iVBORw0KGgr/////SUhEUg==", DataLimit::default()), None);
    assert_eq!(write_data("a\n1 16", b"a", DataLimit::default()), None);

    // Few bytes for far too many grey pixels.
    let mut file = Vec::new();
    let [width, height] = [1 << 14, 1 << 13];
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_depth(png::BitDepth::One);
    encoder.write_header().unwrap().write_image_data(&vec![0; (width * height / 8) as usize]).unwrap();
    assert_eq!(Picture::read(&file), None);
}

/// proves: WRK-067
#[test]
fn a_picture_as_large_as_the_limit_can_be_read_again() {
    for limit in [45, 46, 47].map(DataLimit::from) {
        let mut bytes = read_data(RED, limit).unwrap();
        bytes.resize(limit.kilobytes() as usize * 1000, 0);
        let part = Document::parse(&write_data("a.png", &bytes, limit).unwrap());
        assert!(read_data(&Outline::new(&part).pictures["a.png"], limit).is_some(), "{limit:?}");
        bytes.push(0);
        assert_eq!(write_data("a.png", &bytes, limit), None);
    }
}

#[test]
fn a_picture_that_cant_be_loaded_is_missing() {
    let mut library = Library::default();
    let file = FileKey::new(Layer::Official, "parts/textures/a.png");
    library.list(file.clone());
    assert!(matches!(library.pictures.find("a.png"), FoundPicture::NotLoaded(_)));
    library.remove(&file);
    assert!(matches!(library.pictures.find("a.png"), FoundPicture::Missing));
}
