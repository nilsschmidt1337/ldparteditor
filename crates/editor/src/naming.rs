/// How well names fit what somebody types to find something, the best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    /// It is called just so.
    Same,
    /// A name begins so.
    Beginning,
    /// Every typed word begins a word of the names.
    Words,
    /// Every typed word is somewhere in the names.
    Inside,
}

/// How well something fits, and which of its names is the first that does so. Nothing if a typed word is in none of
/// them. Capital letters make no difference.
pub fn fit(typed: &str, names: &[&str]) -> Option<(Fit, usize)> {
    let typed = typed.trim().to_lowercase();
    let names: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
    let first = |is_so: &dyn Fn(&str) -> bool| names.iter().position(|name| is_so(name));
    if let Some(at) = first(&|name| name == typed) {
        return Some((Fit::Same, at));
    }
    if let Some(at) = first(&|name| name.starts_with(&typed)) {
        return Some((Fit::Beginning, at));
    }
    let all = |has: &dyn Fn(&str, &str) -> bool| {
        typed.split_whitespace().all(|word| names.iter().any(|name| has(name, word)))
    };
    let begins =
        |name: &str, word: &str| name.match_indices(word).any(|(at, _)| !name[..at].ends_with(char::is_alphanumeric));
    if all(&begins) {
        return Some((Fit::Words, 0));
    }
    all(&|name, word| name.contains(word)).then_some((Fit::Inside, 0))
}
