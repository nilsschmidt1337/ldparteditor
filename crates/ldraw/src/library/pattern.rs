use std::iter::Peekable;
use std::str::Chars;

/// What a search looks for: words that must all appear, in any order and in upper or lower case. Each word may be a
/// regular expression with `. [] () | * + ? ^ $` and `\d \w \s`.
#[derive(Clone, Debug, Default)]
pub struct Pattern {
    words: Vec<Word>,
}

#[derive(Clone, Debug)]
enum Word {
    Plain(String),
    Expression(Vec<Step>),
}

/// A step of an expression. The next one follows, and behind the last one everything has been found.
#[derive(Clone, Debug)]
enum Step {
    Any,
    OneOf {
        ranges: Vec<(char, char)>,
        not: bool,
    },
    Start,
    End,
    /// Where a word starts or ends.
    Edge,
    /// Goes on at both of these, counted from here.
    Go([isize; 2]),
}

/// Nothing that is repeated has more steps.
const MOST_STEPS: usize = 2_000;
/// How deep groups may be nested.
const DEEPEST: usize = 20;

impl Pattern {
    /// Reads what somebody typed. Nothing if it is no valid expression.
    pub fn new(text: &str) -> Option<Self> {
        let expression = |text: &str| {
            let mut rest = text.chars().peekable();
            let choice = choice(&mut rest, 0)?;
            rest.next().is_none().then_some(Word::Expression(choice))
        };
        let is_plain = |word: &str| !word.contains(['.', '[', '(', '|', '*', '+', '?', '^', '$', '\\', ')', ']', '{']);
        let word = |word: &str| {
            if is_plain(word) { Some(Word::Plain(word.to_lowercase())) } else { expression(word) }
        };
        let words = text.split_whitespace().map(word).collect::<Option<Vec<_>>>();
        // A space may also belong to an expression.
        Some(Self { words: words.or_else(|| Some(vec![expression(text)?]))? })
    }

    /// Takes every sign for itself.
    pub fn plain(text: &str) -> Self {
        Self { words: text.split_whitespace().map(|word| Word::Plain(word.to_lowercase())).collect() }
    }

    /// Whether everything fits, so that there is nothing to look for.
    pub const fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// Whether a text has all the words.
    pub fn finds(&self, text: &str) -> bool {
        if self.is_empty() {
            return true;
        }
        let text = text.to_lowercase();
        self.words.iter().all(|word| match word {
            Word::Plain(word) => text.contains(&**word),
            Word::Expression(steps) => occurs(steps, &text),
        })
    }
}

/// The steps up to the end of a group.
fn choice(rest: &mut Peekable<Chars<'_>>, depth: usize) -> Option<Vec<Step>> {
    let (mut steps, mut others) = (Vec::new(), None);
    while let Some(next) = rest.next_if(|next| *next != ')') {
        let one = |c: char| Step::OneOf { ranges: c.to_lowercase().map(|c| (c, c)).collect(), not: false };
        let item = match next {
            '|' => {
                others = Some(either(others, std::mem::take(&mut steps)));
                continue;
            }
            '.' => vec![Step::Any],
            '^' => vec![Step::Start],
            '$' => vec![Step::End],
            '(' if depth < DEEPEST => {
                if rest.next_if_eq(&'?').is_some() {
                    // Capitals never count and nothing remembers what a group found, so these change nothing.
                    match (rest.next()?, rest.next_if_eq(&')')) {
                        (':', None) => {}
                        ('i', Some(_)) => continue,
                        _ => return None,
                    }
                }
                let group = choice(rest, depth + 1)?;
                rest.next_if_eq(&')')?;
                group
            }
            '[' => vec![set(rest)?],
            '\\' => match rest.next()? {
                c @ ('d' | 'w' | 's' | 'D' | 'W' | 'S') => {
                    vec![Step::OneOf { ranges: class(c.to_ascii_lowercase()), not: c.is_ascii_uppercase() }]
                }
                'b' => vec![Step::Edge],
                c => vec![one(c)],
            },
            '(' | '*' | '+' | '?' => return None,
            c => vec![one(c)],
        };
        let (least, most) = match rest.next_if(|next| matches!(next, '*' | '+' | '?' | '{')) {
            Some('*') => (0, None),
            Some('+') => (1, None),
            Some('{') => count(rest)?,
            Some(_) => (0, Some(1)),
            None => (1, Some(1)),
        };
        if (least, most) != (1, Some(1)) {
            // To take as few as possible finds the same.
            rest.next_if_eq(&'?');
            if item.len().max(1).saturating_mul(least.max(most.unwrap_or(1))) > MOST_STEPS {
                return None;
            }
        }
        let length = item.len().cast_signed();
        for _ in 0..least {
            steps.extend_from_slice(&item);
        }
        for _ in least..most.unwrap_or(least + 1) {
            steps.push(Step::Go([1, length + if most.is_some() { 1 } else { 2 }]));
            steps.extend_from_slice(&item);
        }
        if most.is_none() {
            steps.push(Step::Go([-length - 1; 2]));
        }
    }
    Some(either(others, steps))
}

/// The steps for one or the other.
fn either(one: Option<Vec<Step>>, other: Vec<Step>) -> Vec<Step> {
    let Some(one) = one else { return other };
    let begin = Step::Go([1, one.len().cast_signed() + 2]);
    let end = Step::Go([other.len().cast_signed() + 1; 2]);
    [begin].into_iter().chain(one).chain([end]).chain(other).collect()
}

/// How often something is there, at least and at most: `2}`, `2,}` or `2,3}`.
fn count(rest: &mut Peekable<Chars<'_>>) -> Option<(usize, Option<usize>)> {
    let text: String = std::iter::from_fn(|| rest.next_if(|next| *next != '}')).collect();
    rest.next()?;
    let (least, most) = text.split_once(',').unwrap_or((&text, &text));
    let least: usize = least.parse().ok()?;
    let most: Option<usize> = if most.is_empty() { None } else { Some(most.parse().ok()?) };
    most.is_none_or(|most| least <= most).then_some((least, most))
}

fn class(name: char) -> Vec<(char, char)> {
    match name {
        'd' => vec![('0', '9')],
        's' => vec![(' ', ' '), ('\t', '\t')],
        _ => vec![('a', 'z'), ('0', '9'), ('_', '_')],
    }
}

fn set(rest: &mut Peekable<Chars<'_>>) -> Option<Step> {
    let not = rest.next_if_eq(&'^').is_some();
    let mut ranges = Vec::new();
    loop {
        let from = match rest.next()? {
            ']' if !ranges.is_empty() => return Some(Step::OneOf { ranges, not }),
            '\\' => match rest.next()? {
                c @ ('d' | 'w' | 's') => {
                    ranges.extend(class(c));
                    continue;
                }
                c => c,
            },
            c => c.to_ascii_lowercase(),
        };
        let mut to = from;
        if rest.peek() == Some(&'-') {
            rest.next();
            match rest.peek()? {
                ']' => ranges.push(('-', '-')),
                _ => to = rest.next()?.to_ascii_lowercase(),
            }
        }
        ranges.push((from, to));
    }
}

/// Whether the steps lead to their end from anywhere in a text. All ways are followed at once, sign by sign.
fn occurs(steps: &[Step], text: &str) -> bool {
    let (mut open, mut later) = (Vec::new(), Vec::new());
    let mut seen = vec![usize::MAX; steps.len()];
    let mut before = None;
    for (at, next) in text.chars().map(Some).chain([None]).enumerate() {
        std::mem::swap(&mut open, &mut later);
        open.push(0);
        while let Some(step) = open.pop() {
            let Some(what) = steps.get(step) else { return true };
            if std::mem::replace(&mut seen[step], at) == at {
                continue;
            }
            let is_word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            let (fits, takes) = match what {
                Step::Go(to) => {
                    open.extend(to.iter().filter_map(|to| step.checked_add_signed(*to)));
                    continue;
                }
                Step::Start => (before.is_none(), false),
                Step::End => (next.is_none(), false),
                Step::Edge => (is_word(before) != is_word(next), false),
                Step::OneOf { ranges, not } => {
                    (next.is_some_and(|c| ranges.iter().any(|(from, to)| (*from..=*to).contains(&c)) != *not), true)
                }
                Step::Any => (next.is_some(), true),
            };
            if fits {
                if takes { &mut later } else { &mut open }.push(step + 1);
            }
        }
        before = next;
    }
    false
}
