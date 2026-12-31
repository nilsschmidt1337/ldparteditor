use std::cmp::Ordering;

use super::{FileKey, Kind, Library, Pattern};

/// Basic forms that belong together, and what stands for them in a picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Category {
    /// Its name, with those above it in front.
    pub path: Vec<String>,
    /// The name of the file whose picture it has.
    pub picture: String,
    /// Its files in their order.
    pub files: Vec<FileKey>,
}

/// Bricks that are offered beside the basic forms, as most parts begin with one.
const BRICKS: &str = "3001 3002 3003 3005 3004 3622 3010 3009 2356 2456 3024 3023b 3623 3710 78329 3666 3022 3021 \
    3020 3795 11212 3031 3032 3958 3070b 3069b 63864 2431 6636 3068b 26603 87079 69729 6934 10202";

/// The categories as the original program defines them, in the same form as its file `primitive_rules.txt`.
const RULES: &str = include_str!("categories.txt");

/// All basic forms of a library and some bricks by category. What fits nowhere comes last, in a category without a
/// name. Files whose title starts with `~` are for other files only and left out.
pub fn primitive_categories(library: &Library) -> Vec<Category> {
    let rules: Vec<Rules> = RULES.lines().filter_map(Rules::read).collect();
    let mut found: Vec<Vec<Named>> = vec![Vec::new(); rules.len() + 1];
    let is_brick = |path: &str| {
        let name = path.strip_prefix("parts/").and_then(|name| name.strip_suffix(".dat"));
        name.is_some_and(|name| BRICKS.split_whitespace().any(|brick| brick == name))
    };
    let is_form = |file: &&FileKey| Kind::of_path(&file.path).is_some_and(Kind::is_primitive) || is_brick(&file.path);
    let mut names = std::collections::HashSet::new();
    // The first layer that has a name is the one that others get.
    for file in library.files().filter(is_form).filter(|file| names.insert(file.path.clone())) {
        let title = library.title(file).unwrap_or_default();
        if title.starts_with('~') {
            continue;
        }
        let name = reference_name(&file.path);
        let at = rules.iter().position(|rules| rules.fit(&name, title)).unwrap_or(rules.len());
        found[at].push(Named { name, title: title.to_owned(), file: file.clone() });
    }
    let mut result = Vec::new();
    let rest = Rules { path: Vec::new(), picture: String::new(), tests: Vec::new(), order: Order::Title };
    for (rules, mut files) in rules.into_iter().chain([rest]).zip(found) {
        files.sort_by(|a, b| rules.order.compare(a, b));
        let files = files.into_iter().map(|named| named.file).collect();
        result.push(Category { path: rules.path, picture: rules.picture, files });
    }
    result
}

/// How a line of a part names a file of a library.
pub fn reference_name(path: &str) -> String {
    let folders = ["parts/", "p/"];
    let name = folders.iter().find_map(|folder| path.strip_prefix(folder)).unwrap_or(path);
    name.replace('/', "\\")
}

#[derive(Clone)]
struct Named {
    name: String,
    title: String,
    file: FileKey,
}

/// What a line of the file says about a category.
struct Rules {
    path: Vec<String>,
    picture: String,
    tests: Vec<Test>,
    order: Order,
}

struct Test {
    /// Whether the one before must be true as well.
    and: bool,
    not: bool,
    of_name: bool,
    how: How,
    text: String,
}

#[derive(Clone, Copy)]
enum How {
    Starts,
    Ends,
    Contains,
    Matches,
}

#[derive(Clone, Copy)]
enum Order {
    Title,
    NameWithoutNumbers,
    Fraction,
    LastNumber,
}

impl Rules {
    fn read(line: &str) -> Option<Self> {
        let line = line.trim();
        let (path, rest) = line.split_once(';').filter(|_| !line.starts_with('%'))?;
        let path = path.split('|').map(|name| name.trim().replace('_', " ").trim().to_owned()).collect();
        let mut rules = Self { path, picture: String::new(), tests: Vec::new(), order: Order::Title };
        for rule in rest.split(';').map(|rule| rule.split_whitespace().collect::<Vec<_>>().join(" ")) {
            if let Some(name) = rule.strip_prefix("Title ") {
                name.trim_matches('"').clone_into(&mut rules.picture);
            } else if let Some(order) = rule.strip_prefix("Order by ") {
                rules.order = match order {
                    "fraction" => Order::Fraction,
                    "last number" => Order::LastNumber,
                    _ => Order::NameWithoutNumbers,
                };
            } else {
                rules.tests.extend(Test::read(&rule.replace('_', " ")));
            }
        }
        Some(rules)
    }

    /// Whether one of the groups that `OR` separates is true as a whole.
    fn fit(&self, name: &str, title: &str) -> bool {
        let mut groups = self.tests.chunk_by(|_, next| next.and);
        groups.any(|group| group.iter().all(|test| test.fits(name, title)))
    }
}

impl Test {
    fn read(rule: &str) -> Option<Self> {
        let after = |rule: &str, word: &str| rule.strip_prefix(word).map(str::to_owned);
        let mut rest = rule.to_owned();
        let mut take = |word: &str| match after(&rest, word) {
            Some(shorter) => {
                rest = shorter;
                true
            }
            None => false,
        };
        let and = take("AND ");
        take("OR ");
        let not = take("NOT ");
        let of_name = take("Filename ");
        let (how, text) = rest.split_once('"')?;
        let how = match how.trim().to_ascii_lowercase().as_str() {
            "starts with" => How::Starts,
            "ends with" => How::Ends,
            "contains" => How::Contains,
            "matches" => How::Matches,
            _ => return None,
        };
        Some(Self { and, not, of_name, how, text: text.trim_end_matches('"').to_owned() })
    }

    fn fits(&self, name: &str, title: &str) -> bool {
        let subject = if self.of_name { name } else { title };
        let fits = match self.how {
            How::Starts => subject.starts_with(&self.text),
            How::Ends => subject.ends_with(&self.text),
            How::Contains => subject.contains(&self.text),
            // The whole text has to fit.
            How::Matches => Pattern::new(&format!("^({})$", self.text.replace(' ', "\\s")))
                .is_some_and(|pattern| pattern.finds(subject)),
        };
        fits != self.not
    }
}

impl Order {
    fn compare(self, a: &Named, b: &Named) -> Ordering {
        let title = |named: &Named| (named.title.to_lowercase(), named.name.clone());
        let order = match self {
            Self::Title => Ordering::Equal,
            Self::NameWithoutNumbers => {
                let key = |named: &Named| named.name.replace(|c: char| c.is_ascii_digit() || c == '-', "");
                key(a).to_lowercase().cmp(&key(b).to_lowercase())
            }
            // The largest part of a circle comes first.
            Self::Fraction => match (fraction(&a.name), fraction(&b.name)) {
                (Some((a, form)), Some((b, other))) => form.cmp(other).then(b.total_cmp(&a)),
                (a, b) => b.is_some().cmp(&a.is_some()),
            },
            Self::LastNumber => last_number(&a.name).cmp(&last_number(&b.name)),
        };
        order.then_with(|| title(a).cmp(&title(b)))
    }
}

/// The part of a circle and what follows, for example 0.25 and `disc.dat` for `1-4disc.dat`.
fn fraction(name: &str) -> Option<(f32, &str)> {
    let name = name.strip_prefix("48\\").unwrap_or(name);
    let (upper, rest) = name.split_once('-')?;
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    let (lower, form) = rest.split_at(end);
    Some((upper.parse::<f32>().ok()? / lower.parse::<f32>().ok()?, form))
}

fn last_number(name: &str) -> u64 {
    let name = name.strip_suffix(".dat").unwrap_or(name);
    let digits = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    name[digits..].parse().unwrap_or_default()
}
