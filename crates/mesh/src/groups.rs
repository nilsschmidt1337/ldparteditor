/// Two things that are joined, by their numbers: the same in both directions.
pub fn pair(a: usize, b: usize) -> [usize; 2] {
    [a.min(b), a.max(b)]
}

/// Sorts things, by their numbers from 0, into groups: whatever is linked with each other, also through others.
pub fn groups<I: IntoIterator<Item = usize>>(count: usize, linked: impl Fn(usize) -> I) -> Vec<Vec<usize>> {
    let mut is_sorted = vec![false; count];
    let mut groups = Vec::new();
    for first in 0..count {
        if std::mem::replace(&mut is_sorted[first], true) {
            continue;
        }
        let mut group = vec![first];
        let mut at = 0;
        while let Some(thing) = group.get(at) {
            let new = linked(*thing).into_iter().filter(|other| !std::mem::replace(&mut is_sorted[*other], true));
            group.extend(new);
            at += 1;
        }
        groups.push(group);
    }
    groups
}
