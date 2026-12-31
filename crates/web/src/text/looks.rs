use std::ops::Range;

use ldraw::{IssueKind, Line, Severity};

/// Bytes of a line that look different, and the class for them.
pub type Looks = Vec<(Range<usize>, &'static str)>;

/// Where the words of a line are.
pub fn words(text: &str) -> Vec<Range<usize>> {
    let mut words: Vec<Range<usize>> = Vec::new();
    for (at, letter) in text.char_indices().filter(|(_, letter)| !letter.is_ascii_whitespace()) {
        let end = at + letter.len_utf8();
        match words.last_mut() {
            Some(word) if word.end == at => word.end = end,
            _ => words.push(at..end),
        }
    }
    words
}

/// The colours of a line by what its words mean.
pub fn by_meaning(text: &str, words: &[Range<usize>]) -> Looks {
    let word = |at: usize| words.get(at).map_or("", |word| &text[word.clone()]);
    // The points of a line look different in turns.
    let points = |from: usize| {
        let looks = ["token-point", "token-other-point"].into_iter().cycle();
        let points = words.get(from..words.len().min(from + 12)).unwrap_or_default().as_chunks::<3>().0;
        points.iter().zip(looks).map(|([first, _, last], look)| (first.start..last.end, look))
    };
    match (word(0), word(1)) {
        ("0", command) => {
            if !command.starts_with('!') && !matches!(command, "BFC" | "STEP" | "FILE" | "NOFILE" | "Name:" | "Author:")
            {
                return vec![(words[0].start..text.len(), "token-comment")];
            }
            let has_words = matches!(command, "BFC" | "!TEXMAP" | "!LPE" | "!COLOUR");
            let is_word = |at: usize| {
                let is_capital = |byte: u8| byte.is_ascii_uppercase() || byte == b'_';
                at == 1 || at > 1 && has_words && word(at).len() > 1 && word(at).bytes().all(is_capital)
            };
            let measures = command == "!LPE" && matches!(word(2), "DISTANCE" | "PROTRACTOR");
            let plain = words.iter().take(if measures { 3 } else { usize::MAX }).cloned().enumerate();
            let plain = plain.map(|(at, word)| (word, if is_word(at) { "token-word" } else { "token-comment" }));
            plain.chain(points(if measures { 4 } else { words.len() })).collect()
        }
        (kind @ ("1" | "2" | "3" | "4" | "5"), _) => {
            let first = (words[0].clone(), if kind == "4" { "token-quad" } else { "token-type" });
            let file = words.get(14).filter(|_| kind == "1").map(|name| (name.start..text.len(), "token-file"));
            std::iter::once(first).chain(points(2)).chain(file).collect()
        }
        _ => Vec::new(),
    }
}

/// The word for how bad something is, which is in its classes too.
pub const fn level(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Hint => "hint",
    }
}

/// What a problem is about: the whole line, its colour or its file.
pub fn about(kind: IssueKind, line: &Line, words: &[Range<usize>]) -> Option<Range<usize>> {
    use IssueKind as Kind;
    let first = match kind {
        Kind::Colour | Kind::EdgeColour | Kind::FaceColour | Kind::MixedColour => {
            return words.get(line.numbers().start() - 1).cloned();
        }
        Kind::Slash | Kind::MissingFile | Kind::Moved | Kind::NameWithSpace | Kind::UpperCase => 14,
        Kind::Circular | Kind::EmptyFile => 14,
        _ => 0,
    };
    Some(words.get(first)?.start..words.last()?.end)
}

/// Where a point of the shape in a line is written.
pub fn point(line: &Line, point: usize, words: &[Range<usize>]) -> Option<Range<usize>> {
    let first = line.numbers().start() + 3 * point;
    Some(words.get(first)?.start..words.get(first + 2)?.end)
}
