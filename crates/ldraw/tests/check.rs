//! What is found in parts, compared with what the original program finds.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test may stop")]

use std::collections::BTreeSet;
use std::sync::Arc;

use ldraw::{
    Author, Change, Checks, Detail, Document, Edit, FileKey, Issue, IssueKind, Layer, Library, Limits, Palette,
    Severity, Subject, fix,
};

/// Codes of the original for what it finds without its header, copies and hints.
fn code(issue: &Issue, document: &Document) -> Option<String> {
    let line = document.position(issue.line?)? + 1;
    let codes: Vec<&str> = issue.kind.formerly().split(' ').collect();
    let code = match issue.detail {
        Detail::Axis(axis) => codes[axis],
        _ => codes[0],
    };
    // The original doesn't look for what has no code.
    let is_recorded = !code.is_empty()
        && issue.kind.severity() != Severity::Hint
        && !matches!(
            issue.kind,
            IssueKind::Copy | IssueKind::InvertsNothing | IssueKind::InvertsFlat | IssueKind::NeverSeen
        );
    is_recorded.then(|| format!("{line} {code}"))
}

/// proves: FMT-087 FMT-005f FMT-073 FMT-015a TXT-205 TXT-206 TXT-207 TXT-209 TXT-211 TXT-212 TXT-225 TXT-203 FMT-008a
#[test]
#[ignore = "needs oracle/setup"]
fn finds_what_the_original_finds() {
    let mut library = oracle::library();
    let palette = Arc::new(oracle::palette());
    let author = Author::default();
    let mut all = Vec::new();
    for job in oracle::jobs("problems") {
        oracle::add_neighbours(&mut library, &job);
        let document = job.part();
        oracle::load(&mut library, &document);
        let loaded = Arc::new(std::mem::take(&mut library));
        let subject = Subject {
            document: &document,
            name: "",
            file: None,
            library: &loaded,
            palette: &palette,
            limits: Limits::default(),
            author: &author,
        };
        let issues = Checks::default().follow(&subject);
        library = Arc::into_inner(loaded).unwrap_or_default();
        let ours: BTreeSet<String> = issues.iter().filter_map(|issue| code(issue, &document)).collect();
        let result = job.result();
        let theirs = result.lines().map(|line| {
            let mut words = line.split(['\t', '[', ']']);
            format!("{} {}", words.next().unwrap(), words.nth(2).unwrap())
        });
        let theirs: BTreeSet<String> = theirs.collect();
        let only_ours = ours.difference(&theirs).map(|line| format!("only ours: {line}"));
        let only_theirs = theirs.difference(&ours).map(|line| format!("only theirs: {line}"));
        let different = job.unexpected(only_ours.chain(only_theirs).collect());
        all.extend(different.iter().map(|line| format!("{}\t{line}", job.name)));
    }
    assert!(all.is_empty(), "{:#?}", all);
}

/// Everything a part is judged by, with a few files to refer to.
struct Bench {
    library: Arc<Library>,
    palette: Arc<Palette>,
    author: Author,
    limits: Limits,
}

/// One red point.
const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x02\0\0\0\x90wS\xde\0\0\0\x0c\
    IDATx\x9cc\xf8\xcf\xc0\0\0\x03\x01\x01\0\xc9\xfe\x92\xef\0\0\0\0IEND\xaeB`\x82";

const HEADER: &str = "0 Title\n0 Name: a.dat\n0 Author: Me [me]\n0 !LDRAW_ORG Unofficial_Part
0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt\n\n0 BFC CERTIFY CCW\n";

impl Bench {
    fn new() -> Self {
        let mut library = Library::default();
        for (name, text) in [
            ("parts/box.dat", "0 Box\n4 16 0 0 0 1 0 0 1 1 0 0 1 0\n4 16 0 0 1 1 0 1 1 1 1 0 1 1"),
            ("parts/flat.dat", "0 Flat\n4 16 0 0 0 1 0 0 1 0 1 0 0 1"),
            ("parts/empty.dat", "0 Empty"),
            ("parts/line.dat", "0 Line\n2 24 0 0 0 1 0 0"),
            ("parts/uses-old.dat", "0 Uses\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 old.dat"),
            ("parts/old.dat", "0 ~Moved to older\n1 16 1 0 0 0 0 1 0 1 0 -1 0 0 older.dat"),
            ("parts/older.dat", "0 ~Moved to box\n1 4 0 2 0 1 0 0 0 1 0 0 0 1 box.dat"),
            ("parts/lacks.dat", "0 Lacks\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 lacking.dat"),
            ("parts/lacking.dat", "0 Lacks\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 gone.dat"),
            ("parts/ring.dat", "0 Ring\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 ring2.dat"),
            ("parts/ring2.dat", "0 Ring\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 ring.dat"),
        ] {
            library.insert(FileKey::new(Layer::Official, name), Document::parse(text));
        }
        for (name, bytes) in [("a.png", PICTURE), ("broken.png", b"\x89PNG")] {
            library.fill(FileKey::new(Layer::Project, name), bytes);
        }
        let colour = |name, code, value| format!("0 !COLOUR {name} CODE {code} VALUE #{value} EDGE #000000\n");
        let colours = [
            colour("Black", 0, "000000"),
            colour("Blue", 1, "0000FF"),
            colour("Red", 4, "FF0000"),
            colour("Main_Colour", 16, "7F7F7F"),
            colour("Edge_Colour", 24, "7F7F7F"),
        ];
        Self {
            library: Arc::new(library),
            palette: Arc::new(Palette::read(&colours.concat())),
            author: Author { name: "Ann".into(), user: "ann1".into(), licence: String::new() },
            limits: Limits::default(),
        }
    }

    fn subject<'a>(&'a self, document: &'a Document) -> Subject<'a> {
        Subject {
            document,
            name: "a.dat",
            file: None,
            library: &self.library,
            palette: &self.palette,
            limits: self.limits,
            author: &self.author,
        }
    }

    fn issues(&self, document: &Document) -> Vec<Issue> {
        Checks::default().follow(&self.subject(document)).to_vec()
    }

    /// The kinds of issues in the lines behind a header without mistakes.
    fn kinds(&self, body: &str) -> Vec<IssueKind> {
        let document = Document::parse(&format!("{HEADER}{body}"));
        self.issues(&document).iter().map(|issue| issue.kind).collect()
    }

    fn fixed(&self, text: &str, is_wanted: impl Fn(&Issue) -> bool) -> String {
        let document = Document::parse(text);
        let mut issues = self.issues(&document);
        issues.retain(is_wanted);
        document.apply(&fix(&self.subject(&document), &issues)).unwrap().document.text()
    }

    /// Lines after all their issues are fixed. None of these may be left if it has a fix.
    fn repaired(&self, body: &str) -> String {
        let text = self.fixed(&format!("{HEADER}{body}"), |_| true);
        let (old, left) = (self.kinds(body), self.issues(&Document::parse(&text)));
        let is_left = |issue: &Issue| old.contains(&issue.kind) && issue.kind.repair().words().is_some();
        assert!(!left.iter().any(is_left), "{body}: {left:?}");
        let body = text.strip_prefix(HEADER.trim_end()).unwrap_or_else(|| panic!("the header changed: {text}"));
        body.trim_start().to_owned()
    }
}

/// Lines, their issues, and what is left after the repair.
#[rustfmt::skip]
const LINES: &[(&str, &[IssueKind], &str)] = {
    use IssueKind::*;
    &[
        // TXT-223: lines that aren't any.
        ("hello", &[NoLineType], ""),
        ("7 16", &[UnknownLineType], "7 16"),
        // FMT-005j: missing and superfluous values.
        ("1", &[WordCount], "1 16 0 0 0 1 0 0 0 1 0 0 0 1 subfile.dat"),
        ("2 24 0 0 0 1 0", &[WordCount], "2 24 0 0 0 1 0 0"),
        ("3 16 0 0 0 1 0 0 0 1 0 7", &[WordCount], "3 16 0 0 0 1 0 0 0 1 0"),
        // TXT-231
        ("2 24 0 0 0 1 0 x", &[Number], "2 24 0 0 0 1 0 x"),
        ("3 red 0 0 0 1 0 0 0 1 0", &[Colour], "3 red 0 0 0 1 0 0 0 1 0"),
        // TXT-219: strokes in names.
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 1 s/none.dat", &[Slash, MissingFile], ""),
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 1 none.dat", &[MissingFile], ""),
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 1 ring.dat", &[Circular], ""),
        // FMT-005g: a zero counts however it is written.
        ("1 16 0 0 0 1 0 0 0 0.0 0 0 0 1 box.dat", &[Flattened], "1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat"),
        // FMT-073a: through two files, with the place and the colour of the way.
        ("1 16 5 0 0 1 0 0 0 1 0 0 0 1 old.dat", &[Moved], "1 4 6 2 0 0 0 1 0 1 0 -1 0 0 box.dat"),
        ("1 1 5 0 0 1 0 0 0 1 0 0 0 1 empty.dat", &[EmptyFile], "1 1 5 0 0 1 0 0 0 1 0 0 0 1 empty.dat"),
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 1 BOX.dat", &[UpperCase], "1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat"),
        ("1 16 0 0 0 2 0 0 0 -5 0 0 0 2 flat.dat", &[StretchedFlat], "1 16 0 0 0 2 0 0 0 -1 0 0 0 2 flat.dat"),

        ("1 16 0 0 0 2 0 0 0 5 0 0 0 3 line.dat", &[StretchedFlat; 2], "1 16 0 0 0 2 0 0 0 1 0 0 0 1 line.dat"),
        // Only the file itself counts, not one in it.
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 1 uses-old.dat", &[], "1 16 0 0 0 1 0 0 0 1 0 0 0 1 uses-old.dat"),
        ("1 24 0 0 0 1 0 0 0 1 0 0 0 1 box.dat", &[FaceColour], "1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat"),
        // TXT-224 TXT-216
        ("2 24 1 1 1 1 1 1", &[SamePoints], ""),
        ("3 16 0 8 0 1e400 8 0 0 8 1e400", &[TooFar], "3 16 0 8 0 1e400 8 0 0 8 1e400"),
        ("3 16 0 0 0 0 0 0 0 1 0", &[SamePoints, CornersInLine], ""),
        ("3 16 0 0 0 1 0 0 2 0 0", &[CornersInLine], ""),
        // TXT-220 FMT-086a
        ("5 24 0 0 0 1 0 0 0 1 0 0 1 0", &[SameControls], "2 24 0 0 0 1 0 0"),
        ("5 24 0 0 0 1 0 0 0 1 0 0 -1 0", &[NeverSeen], ""),
        // TXT-229 TXT-228 TXT-218 TXT-225 TXT-227 TXT-206
        ("4 16 0 0 0 0 0 0 1 1 0 0 1 0", &[SameCorners], "3 16 0 0 0 1 1 0 0 1 0"),
        ("4 16 0 0 0 1 1 0 1 0 0 0 1 0", &[Crossed], "4 16 0 0 0 1 0 0 1 1 0 0 1 0"),
        ("4 16 0 0 0 4 0 0 1 1 0 0 4 0", &[Concave],
            "3 16 0 0 0 4 0 0 1 1 0\n3 16 1 1 0 0 4 0 0 0 0"),
        ("4 16 0 0 0 1 0 0 1 1 1 0 1 0", &[Bent],
            "3 16 0 0 0 1 0 0 1 1 1\n3 16 1 1 1 0 1 0 0 0 0\n5 24 1 1 1 0 0 0 1 0 0 0 1 0"),
        ("4 16 0 0 0 1 0 0 2 0 0 0 1 0", &[FlatCorner], "3 16 2 0 0 0 1 0 0 0 0"),
        ("4 16 0 0 0 9 0 0 9 9 .3 0 9 0", &[SlightlyBent],
            "3 16 9 0 0 9 9 .3 0 9 0\n3 16 0 9 0 0 0 0 9 0 0\n5 24 0 9 0 9 0 0 9 9 .3 0 0 0"),
        // TXT-222: turned inside out.
        ("0 BFC INVERTNEXT\n0 // no", &[InvertsNothing], "0 // no"),
        ("0 BFC INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 flat.dat", &[InvertsFlat],
            "1 16 0 0 0 1 0 0 0 -1 0 0 0 1 flat.dat"),
        ("0 !TEXMAP START PLANAR 0 0", &[Texture], "0 !TEXMAP START PLANAR 0 0"),
        ("0 !DATA", &[UnnamedPicture], "0 !DATA"),
        ("0 !TEXMAP NEXT PLANAR 0 0 0 1 0 0 0 1 0 broken.png GLOSSMAP none.png\n3 16 0 0 0 1 0 0 0 1 0",
            &[MissingPicture, BrokenPicture],
            "0 !TEXMAP NEXT PLANAR 0 0 0 1 0 0 0 1 0 broken.png GLOSSMAP none.png\n3 16 0 0 0 1 0 0 0 1 0"),
        ("0 !LPE PNG 0 0 0 0 0 0 1 1 none.png\n0 !LPE PNG 0 0 0 0 0 0 1 1 C:\\x\\a.png",
            &[MissingPicture, OwnCommand, OwnCommand], ""),
        // TXT-200 TXT-201 FMT-043 TXT-212
        ("0 // Inlined: a.dat", &[InliningTrace], ""),
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 1 box 2.dat", &[MissingFile, NameWithSpace], ""),
        ("0 !LPE TODO Round it", &[OwnCommand, ToDo], ""),
        ("0 !LPE VERTEX 1 2 3", &[OwnCommand, OwnPoint], ""),
        // TXT-208: constants, also inside others, and until the name gets a new value.
        ("0 !LPE CONST a = 2\n0 !LPE CONST b = a*2\n2 24 a -a 0 b 0 0", &[Constant, Constant], "2 24 2 -2 0 4 0 0"),
        // TXT-203 TXT-204 TXT-207
        ("0 BFC CERTIFY INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat", &[CertifiesClipping],
            "0 BFC INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat"),
        ("0 BFC CERTIFY CLIP", &[CertifiesClipping], "0 BFC CLIP"),
        // FMT-015a TXT-199 TXT-196 TXT-197 TXT-198
        ("3 260 0 0 0 1 0 0 0 1 0", &[MixedColour], "3 0x27F0000 0 0 0 1 0 0 0 1 0"),
        ("2 24 1e2 0 0 1 0 1E-1", &[Exponent], "2 24 100 0 0 1 0 .1"),
        ("0 / a note", &[CommentStroke], "0 // a note"),
        ("2 0 1 0 0 1 0 1", &[EdgeColour], "2 24 1 0 0 1 0 1"),
        ("3 24 0 0 0 1 0 0 0 1 0", &[FaceColour], "3 16 0 0 0 1 0 0 0 1 0"),
        ("0 !LPE CSG_CUBOID a 16 0 0 0 1 0 0 0 1 0 0 0 1\n0 !LPE CSG_COMPILE a",
            &[OwnCommand, OwnCommand, UnfinishedSolid], ""),
        ("0 !LPE CSG_CUBOID a red 0 0 0 1 0 0 0 1 0 0 0 1\n0 !LPE CSG_UNIOM a a b",
            &[Colour, OwnCommand, Command, OwnCommand], ""),
        ("0 !LPE CSG_QUAD a 4 0 0 0 1 0 0 0 1 0 0 0 1\n0 !LPE CSG_UNION a none b\n0 !LPE CSG_COMPILE b",
            &[OwnCommand, UnknownSolid, OwnCommand, OwnCommand, UnfinishedSolid], ""),
        // FMT-086 TXT-238: what draws the same, in any turn but not in the other direction.
        ("2 24 0 0 0 1 0 0\n2 4 1 0 0 0 0 0", &[Copy, EdgeColour], "2 24 0 0 0 1 0 0"),
        ("3 16 0 0 0 1 0 0 0 1 0\n3 16 1 0 0 0 1 0 0 0 0\n3 16 0 1 0 1 0 0 0 0 0", &[Copy],
            "3 16 0 0 0 1 0 0 0 1 0\n3 16 0 1 0 1 0 0 0 0 0"),
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat\n1 4 0 0 0 1.0 0 0 0 1 0 0 0 1 box.dat", &[Copy],
            "1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat"),
        ("0 !TEXMAP FALLBACK\n0 // same\n0 !TEXMAP FALLBACK", &[Unbegun, Unbegun, Copy], "0 // same"),
        // A picture for several lines ends somewhere, and nothing else can be ended.
        ("0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 a.png\n3 16 0 0 0 1 0 0 0 1 0", &[Unended],
            "0 !TEXMAP START PLANAR 0 0 0 1 0 0 0 1 0 a.png\n3 16 0 0 0 1 0 0 0 1 0\n0 !TEXMAP END"),
        ("0 !TEXMAP START PLANAR 0 0\n0 !TEXMAP END", &[Texture], "0 !TEXMAP START PLANAR 0 0\n0 !TEXMAP END"),
        // Pictures inside of a part are official.
        ("0 !DATA a\n0 !: aGVsbG8=", &[], "0 !DATA a\n0 !: aGVsbG8="),
        // What a file lacks, the part lacks too.
        ("1 16 0 0 0 1 0 0 0 1 0 0 0 1 lacks.dat", &[MissingInside], "1 16 0 0 0 1 0 0 0 1 0 0 0 1 lacks.dat"),
        // What was only for a line goes with it, so that it doesn't change the next one.
        ("0 BFC INVERTNEXT\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 none.dat\n1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat",
            &[MissingFile], "1 16 0 0 0 1 0 0 0 1 0 0 0 1 box.dat"),
        ("0 !TEXMAP NEXT PLANAR 0 0 0 1 0 0 0 1 0 a.png\n0 BFC INVERTNEXT\n3 16 0 0 0 1 0 0 0 1 0", &[InvertsNothing],
            "0 !TEXMAP NEXT PLANAR 0 0 0 1 0 0 0 1 0 a.png\n3 16 0 0 0 1 0 0 0 1 0"),
        // A reference with tabs, which has an issue of its own.
        ("0 BFC INVERTNEXT\n1\t16 0 0 0 1 0 0 0 1 0 0 0 1 s/none.dat", &[Slash, MissingFile], ""),
        // Two corners that are the same for the check are so for the repair.
        ("4 16 0 0 0 0.00005 0 0 10 10 0 0 10 0", &[SameCorners], "3 16 .00005 0 0 10 10 0 0 10 0"),
    ]
};

/// proves: TXT-223 FMT-005j TXT-231 TXT-219 FMT-005d FMT-005f FMT-005g FMT-073 FMT-073a FMT-087 TXT-211 TXT-209
/// proves: TXT-224 TXT-216 TXT-220 FMT-086a TXT-229 TXT-228 TXT-218 TXT-225 TXT-227 TXT-206 FMT-008a FMT-029a TXT-221
/// proves: TXT-200 TXT-201 FMT-043 TXT-212 TXT-208 TXT-203 TXT-204 FMT-015a TXT-199 TXT-196 TXT-197 TXT-198 FMT-083a
/// proves: FMT-086 TXT-238 INT-365 TXT-205
#[test]
fn finds_and_repairs_every_kind() {
    let bench = Bench::new();
    let mut wrong = Vec::new();
    for (line, kinds, repaired) in LINES {
        let found = (bench.kinds(line), bench.repaired(line));
        if (&*found.0, &*found.1) != (kinds, repaired) {
            wrong.push((line, found));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    let body = |kind: &IssueKind| kind.severity() != Severity::Hint || kind.formerly().starts_with("HC");
    for kind in IssueKind::ALL.iter().filter(|kind| body(kind) && **kind != IssueKind::Clockwise) {
        assert!(LINES.iter().any(|(_, kinds, _)| kinds.contains(kind)), "{kind:?} has no example");
    }
}

/// proves: TXT-088 TXT-089
#[test]
fn repairs_only_what_is_asked_for() {
    let bench = Bench::new();
    let bent = "4 16 0 0 0 1 0 0 1 1 1 0 1 0";
    let text = format!("{HEADER}2 4 0 0 0 1 0 0\n{bent}\n2 4 5 0 0 1 0 0\n0 !LPE CONST a = 1");
    let one = bench.fixed(&text, |issue| issue.kind == IssueKind::Bent);
    assert_eq!(one.lines().count(), text.lines().count() + 2);
    assert!(one.contains("2 4 0 0 0 1 0 0") && one.contains("CONST"));
    let same = bench.fixed(&text, |issue| issue.kind == IssueKind::EdgeColour);
    assert_eq!(same, text.replace("2 4 ", "2 24 "));
    // A constant in solids, but not where the name is one of a body; and in lines that name something unknown.
    let used = "0 !LPE CSG_EPSILON q\n0 !LPE CSG_UNION a q out\n2 24 q p 0 0 0 0";
    let written = bench.fixed(&format!("0 !LPE CONST q = 8\n{used}"), |issue| issue.kind == IssueKind::Constant);
    assert_eq!(written, used.replace("EPSILON q", "EPSILON 8").replace("24 q", "24 8"));
    // The direction of the corners isn't lost with what doesn't belong there.
    let certified = bench.fixed("0 A\n0 BFC CERTIFY CLIP CW", |issue| issue.kind == IssueKind::CertifiesClipping);
    assert_eq!(certified, "0 A\n0 BFC CERTIFY CW");
    // "Fix all" keeps what only its author may throw away.
    let safe = bench.fixed(&text, |issue| matches!(issue.kind.repair(), ldraw::Repair::Safe(_)));
    assert!(safe.contains("0 !LPE CONST a = 1") && !safe.contains(bent) && !safe.contains("2 4 "));
}

/// Files that use each other often or in a long chain are judged at once and without an end.
///
/// proves: FMT-073
#[test]
fn judges_files_in_files() {
    const PLACE: &str = "1 16 0 0 0 1 0 0 0 1 0 0 0 1";
    let kinds = |files: &[String]| {
        let mut bench = Bench::new();
        let library = Arc::get_mut(&mut bench.library).unwrap();
        for (at, text) in files.iter().enumerate() {
            library.insert(FileKey::new(Layer::Beside, &format!("f{at}.dat")), Document::parse(text));
        }
        bench.kinds(&format!("{PLACE} f0.dat"))
    };
    let chain = |last: usize| (0..=last).map(|at| format!("0 F\n{PLACE} f{}.dat", at + 1));
    let shape = "0 F\n4 16 0 0 0 1 0 0 1 1 0 0 1 0".to_owned();
    // The last two use each other.
    assert_eq!(kinds(&chain(20).chain([format!("{PLACE} f20.dat")]).collect::<Vec<_>>()), [IssueKind::Circular]);
    assert_eq!(kinds(&chain(20).chain([shape.clone()]).collect::<Vec<_>>()), []);
    // One shape in 4^30 places.
    let often = chain(29).map(|text| text.clone() + &text[3..].repeat(3)).chain([shape]).collect::<Vec<_>>();
    assert_eq!(kinds(&often), [IssueKind::StretchedFlat; 0]);
}

/// proves: FMT-085
#[test]
fn limits_decide_what_is_bent() {
    let mut bench = Bench::new();
    let quad = "4 16 0 0 0 9 0 0 9 9 .3 0 9 0";
    assert_eq!(bench.kinds(quad), [IssueKind::SlightlyBent]);
    bench.limits = Limits { warning: 5.0, error: 10.0 };
    assert_eq!(bench.kinds(quad), []);
    bench.limits = Limits { warning: 0.5, error: 1.0 };
    assert_eq!(bench.kinds(quad), [IssueKind::Bent]);
}

/// After any change, the checks that follow it say the same as new ones.
///
/// proves: TXT-025
#[test]
fn follows_changes() {
    let bench = Bench::new();
    let mut checks = Checks::default();
    let mut document = Document::parse(HEADER);
    let mut random = 7_u64;
    for step in 0..600 {
        random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let pick = |count: usize| (random >> 33) as usize % count.max(1);
        let line = document.line_at(pick(document.len())).map(|line| line.id());
        let texts = || LINES[pick(LINES.len())].0.lines().map(str::to_owned).collect::<Vec<_>>();
        let change = match (step % 3, line) {
            (0, Some(line)) => Change::Insert(ldraw::Place::After(line), texts()),
            (1, Some(line)) => Change::Replace(line, texts().swap_remove(0)),
            (_, Some(line)) if document.len() > 12 => Change::Remove(line),
            _ => Change::Insert(ldraw::Place::End, texts()),
        };
        document = document.apply(&std::iter::once(change).collect::<Edit>()).unwrap().document;
        assert_eq!(*checks.follow(&bench.subject(&document)), bench.issues(&document), "step {step}");
    }
}

/// Headers, what is found in them, and the header after the repair.
#[rustfmt::skip]
const HEADERS: &[(&str, &[IssueKind], &str)] = {
    use IssueKind::*;
    &[
        ("", &[Missing; 6], "0 Title
0 Name: a.dat
0 Author: Ann [ann1]
0 !LDRAW_ORG Unofficial_Part
0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt

0 BFC CERTIFY CCW"),
        // Wrong lines of every kind.
        ("0 Side
0 Name: s\\3001s01.txt
0 Author: Ann[ann1]
0 !LDRAW_ORG Unofficial_Thing
0 !LICENSE Free
0 BFC CERTIFY CCW", &[Invalid; 4], "0 Side
0 Name: a.dat
0 Author: Ann [ann1]
0 !LDRAW_ORG Unofficial_Part
0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt
0 BFC CERTIFY CCW"),
        // The line that is right stays, wherever it is.
        ("0 Side
0 Name: a.dat
0 Author:
0 Author: Ann
0 !LDRAW_ORG Unofficial_Part
0 !LICENSE Marked with CC0 1.0 : see CAreadme.txt
0 !LICENSE Free
0 BFC CERTIFY CCW", &[Double, Double], "0 Side
0 Name: a.dat
0 Author: Ann
0 !LDRAW_ORG Unofficial_Part
0 !LICENSE Marked with CC0 1.0 : see CAreadme.txt
0 BFC CERTIFY CCW"),
        // The name of the file counts, wherever it is.
        ("0 Side
0 Name: 8\\b.dat
0 Author: Ann
0 !LDRAW_ORG Unofficial_8_Primitive
0 !LICENSE Marked with CC0 1.0 : see CAreadme.txt
0 BFC NOCERTIFY", &[NameUnlikeFile], "0 Side
0 Name: 8\\a.dat
0 Author: Ann
0 !LDRAW_ORG Unofficial_8_Primitive
0 !LICENSE Marked with CC0 1.0 : see CAreadme.txt
0 BFC NOCERTIFY"),
        // Kind, name and title of a subpart have to agree, and an unofficial file has no release.
        ("0 ~~Side
0 Name: s\\a.dat
0 Author: Ann
0 !LDRAW_ORG Part Flexible_Section UPDATE 2024-01
0 !LICENSE Marked with CC0 1.0 : see CAreadme.txt
0 BFC NOCERTIFY", &[NameUnlikeKind, NotUnofficial, KindUnlikeName], "0 ~~Side
0 Name: s\\a.dat
0 Author: Ann
0 !LDRAW_ORG Unofficial_Subpart Flexible_Section
0 !LICENSE Marked with CC0 1.0 : see CAreadme.txt
0 BFC NOCERTIFY"),
        ("0 ~~Side
0 Name: s\\a.dat
0 Author: Ann
0 !LDRAW_ORG Unofficial_Subpart
0 !LICENSE Not redistributable : see NonCAreadme.txt
0 BFC NOCERTIFY", &[Tilde], "0 ~Side
0 Name: s\\a.dat
0 Author: Ann
0 !LDRAW_ORG Unofficial_Subpart
0 !LICENSE Not redistributable : see NonCAreadme.txt
0 BFC NOCERTIFY"),
        // Lines in any order, twice, and split.
        ("0 Side
0 Author: Ann
0 Name: a.dat
0 !LDRAW_ORG Unofficial_Part UPDATE 2024-01
0 !KEYWORDS one
0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt
0 !HELP Turn it
0 BFC CERTIFY CCW
0 !CATEGORY Brick
0 !CATEGORY Plate
0 !KEYWORDS two
0 !HISTORY 2024-01-01 [Ann] Second
0 !HISTORY 2020-01-01 {Ann} First
0 Something
0 !CMDLINE -c4
0 // {x", &[Misplaced, ReleasedUnofficial, Misplaced, Misplaced, Misplaced, Misplaced, Double, Split, HistoryOrder, StrayLine, Misplaced],
"0 Side
0 Name: a.dat
0 Author: Ann
0 !LDRAW_ORG Unofficial_Part
0 !LICENSE Licensed under CC BY 4.0 : see CAreadme.txt

0 !HELP Turn it

0 BFC CERTIFY CCW

0 !CATEGORY Brick
0 !KEYWORDS one
0 !KEYWORDS two
0 !CMDLINE -c4

0 !HISTORY 2020-01-01 {Ann} First
0 !HISTORY 2024-01-01 [Ann] Second

0 // Something
0 // {x"),
    ]
};

/// proves: FMT-072 FMT-074 FMT-075 FMT-076 FMT-076a FMT-077 FMT-078 FMT-079 FMT-080 FMT-081 FMT-082 FMT-083
/// proves: TXT-174 TXT-175 TXT-192 TXT-195
#[test]
fn repairs_headers() {
    let bench = Bench::new();
    let mut wrong = Vec::new();
    for (header, kinds, repaired) in HEADERS {
        let found = bench.issues(&Document::parse(header)).iter().map(|issue| issue.kind).collect::<Vec<_>>();
        let fixed = bench.fixed(header, |_| true).replace('\r', "");
        let body = "\n4 16 0 0 0 1 0 0 1 1 0 0 1 0";
        // An empty line may come before the first shape.
        let twice = bench.fixed(&format!("{header}{body}"), |_| true).replace("\n\n4", "\n4");
        if (&*found, fixed.trim_end()) != (kinds, repaired) || twice != format!("{repaired}{body}") {
            wrong.push(format!("{found:?}\n{fixed}\n---\n{twice}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n======\n"));
}
