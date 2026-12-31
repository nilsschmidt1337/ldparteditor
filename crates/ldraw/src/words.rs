use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::RangeInclusive;

use decimal::{Decimal, evaluate};

use crate::meaning::{Fault, Meaning, Point, ShapeKind};
use crate::solid::Solid;
use crate::{Colour, Document, Drawn, Line, LineId};

/// Changes words of a line and keeps the spaces between them. Words count from 0.
pub(crate) fn with_words(line: &str, change: impl Fn(usize, &str) -> Option<String>) -> String {
    let mut text = String::with_capacity(line.len());
    let mut rest = line;
    let mut at = 0;
    while let Some(start) = rest.find(|c: char| !c.is_ascii_whitespace()) {
        let end = rest[start..].find(|c: char| c.is_ascii_whitespace()).map_or(rest.len(), |end| start + end);
        text.push_str(&rest[..start]);
        text.push_str(&change(at, &rest[start..end]).unwrap_or_else(|| rest[start..end].to_owned()));
        rest = &rest[end..];
        at += 1;
    }
    text + rest
}

/// Which words of a line are numbers. The one in front of them is the colour, if there is one. Nothing for lines
/// without numbers.
pub(crate) fn numbers(line: &str) -> RangeInclusive<usize> {
    let words: Vec<&str> = line.split_ascii_whitespace().take(3).collect();
    let first = match words[..] {
        ["0", "!:", ..] => {
            let behind = numbers(line.split_once("!:").map_or("", |(_, behind)| behind));
            return behind.start().saturating_add(2)..=behind.end().saturating_add(2);
        }
        ["1", ..] => return 2..=13,
        ["2" | "3" | "4" | "5", ..] => Some(2),
        ["0", "!LPE", "VERTEX"] => Some(3),
        ["0", "!LPE", "DISTANCE" | "PROTRACTOR"] => Some(4),
        ["0", "!LPE", command] => command.strip_prefix("CSG_").and_then(Solid::first_number),
        _ => None,
    };
    first.unwrap_or(usize::MAX)..=usize::MAX - 1
}

/// The line with its numbers written without exponents.
pub(crate) fn without_exponents(line: &str) -> String {
    let numbers = numbers(line);
    with_words(line, |at, word| {
        let number = word.parse::<Decimal>().ok().filter(|_| numbers.contains(&at) && word.contains(['e', 'E']))?;
        Some(number.to_string())
    })
}

impl Line {
    /// Which of its words are numbers, counted from 0. The one in front of them is the colour, if there is one.
    pub fn numbers(&self) -> RangeInclusive<usize> {
        numbers(self.text())
    }

    /// What it says with something else in place of what it draws: behind `0 !:` if it stands there itself.
    pub fn with_drawn(&self, drawn: impl std::fmt::Display) -> String {
        let is_textured = matches!(self.meaning(), Meaning::Textured(_));
        if is_textured { format!("0 !: {drawn}") } else { drawn.to_string() }
    }

    /// What it says anywhere else, where names for numbers mean nothing.
    pub fn resolved(&self) -> Cow<'_, str> {
        let is_other = self.names_constants() && self.saying(self.text()).meaning() != self.meaning();
        let drawn = Drawn::of(self.meaning()).filter(|_| is_other);
        drawn.map_or(Cow::Borrowed(self.text()), |drawn| self.with_drawn(drawn).into())
    }

    /// Which point of its shape is written at a byte of the line.
    pub fn point_at(&self, column: usize) -> Option<usize> {
        let shape = self.meaning().shape()?;
        let (before, behind) = self.text().split_at_checked(column)?;
        let is_space = |c: char| c.is_ascii_whitespace();
        let is_in_word = !before.ends_with(is_space);
        if !is_in_word && !behind.starts_with(|c| !is_space(c)) {
            return None;
        }
        let word = before.split_ascii_whitespace().count().checked_sub(usize::from(is_in_word))?;
        let point = word.checked_sub(*numbers(self.text()).start())? / 3;
        (point < shape.points().len()).then_some(point)
    }

    /// The line with another place for one point of its shape. The rest stays as it is written.
    pub fn with_point(&self, point: usize, place: Point) -> String {
        let first = numbers(self.text()).start().saturating_add(3 * point);
        with_words(self.text(), |at, _| Some(place.0.get(at.checked_sub(first)?)?.to_string()))
    }

    /// The line with another colour, also behind `0 !:`. The rest stays as it is written. Nothing if it has none.
    pub fn with_colour(&self, colour: Colour) -> Option<String> {
        let has_colour = Drawn::of(self.meaning())
            .is_some_and(|drawn| !matches!(drawn, Drawn::Shape(shape) if shape.kind() == ShapeKind::Vertex));
        let place = has_colour.then(|| self.numbers().start() - 1)?;
        Some(with_words(self.text(), |at, _| (at == place).then(|| colour.to_string())))
    }
}

/// A line that can't be read with the results of its formulas instead of them, for example `1/2.0` or `sin(rad(30))`.
/// Nothing if there is nothing to work out.
pub fn calculated(document: &Document, line: LineId) -> Option<String> {
    let line = document.line(line)?;
    let is_open = match line.meaning() {
        Meaning::Faulty(fault) => *fault == Fault::Number || line.text().trim_start().starts_with('0'),
        meaning => *meaning == Meaning::Comment,
    };
    let numbers = is_open.then_some(numbers(line.text()))?;
    let mut constants: HashMap<&str, Decimal> = HashMap::new();
    for line in document.lines().take(document.position(line.id())?) {
        if let Meaning::Constant(constant) = line.meaning()
            && let Ok(value) = constant.value.parse()
        {
            constants.insert(&constant.name, value);
        }
    }
    let text = with_words(line.text(), |at, word| {
        let is_formula = numbers.contains(&at) && word.parse::<Decimal>().is_err();
        let value = is_formula.then(|| evaluate(word, &|name| constants.get(name).copied()).ok())??;
        Some(value.to_string())
    });
    (text != line.text()).then_some(text)
}
