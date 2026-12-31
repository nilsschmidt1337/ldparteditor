use decimal::Decimal;

/// How much larger than wanted a stack of primitives may get.
const DEVIATION: f64 = 0.001;
/// How exact radii and deviations are.
const STEP: f64 = 1e-8;
/// Places of the numbers in references.
pub const PLACES: i32 = 8;
/// The smallest scale of a primitive.
const LEAST_SCALE: f64 = 0.1;
/// The most primitives in a stack.
const MOST: usize = 46;
/// How many primitives at the end of a stack are looked up instead of tried.
const ENDING: usize = 3;
/// How many sizes and endings one search looks at. Only few sizes and radii that are very far apart need more. Then a
/// stack can stay unfound, or isn't the best one.
const VISITS: usize = 30_000_000;

/// Primitives inside each other, whose radii follow without a gap.
pub struct Stack {
    /// The size and the scale of every primitive, from the inside to the outside. Each one goes from its scale times
    /// its size to its scale times one more than its size.
    pub pieces: Vec<(u32, f64)>,
    /// How much larger than wanted the last radius is.
    pub deviation: f64,
}

/// The stack from one radius to a larger one with the fewest primitives of these sizes, which go up. Of those it is the
/// one with the smallest deviation, and of those the one with the shortest numbers.
///
/// A primitive of size `r` makes the radius `1 + 1/r` times larger, wherever it is in the stack. So the order makes no
/// difference to the last radius, and the scales are largest when the sizes go up.
pub fn stack(sizes: &[u32], from: f64, to: f64) -> Option<Stack> {
    let mut search = Search { sizes, endings: Vec::new(), from, to, visits: 0, best: None };
    for count in 1..=MOST {
        if count <= ENDING {
            search.endings = endings(sizes, count);
        }
        search.extend(&mut Vec::new(), from, count);
        if search.best.is_some() || search.visits > VISITS {
            break;
        }
    }
    search.best.map(|(_, stack)| stack)
}

/// How many times larger a primitive makes the radius.
fn factor(size: u32) -> f64 {
    1.0 + f64::from(size).recip()
}

/// All groups of so many sizes that go up, with how many times larger they make the radius. The smallest one is first.
fn endings(sizes: &[u32], count: usize) -> Vec<(f64, Vec<u32>)> {
    let mut groups = vec![(1.0, Vec::new())];
    for _ in 0..count {
        let longer = groups.iter().flat_map(|(factors, group)| {
            let next = sizes.iter().filter(|size| group.last().is_none_or(|last| *size >= last));
            next.map(move |size| (factors * factor(*size), [&group[..], &[*size]].concat()))
        });
        groups = longer.collect();
    }
    groups.sort_by(|(a, _), (b, _)| a.total_cmp(b));
    groups
}

struct Search<'a> {
    sizes: &'a [u32],
    endings: Vec<(f64, Vec<u32>)>,
    from: f64,
    to: f64,
    visits: usize,
    /// The deviation in steps and the length of the numbers, which have to be as small as possible, with the stack.
    best: Option<((u64, usize), Stack)>,
}

impl Search<'_> {
    /// The largest radius that isn't worse than what was found.
    fn reach(&self) -> f64 {
        self.to + self.best.as_ref().map_or(DEVIATION, |((steps, _), _)| *steps as f64 * STEP) + STEP / 2.0
    }

    /// Tries all stacks that begin with these sizes, which lead to a radius, and have so many more.
    fn extend(&mut self, start: &mut Vec<u32>, radius: f64, more: usize) {
        let first = start.last().copied().unwrap_or(0);
        if more <= ENDING {
            let least = self.endings.partition_point(|(factors, _)| radius * factors < self.to - STEP / 2.0);
            for at in least..self.endings.len() {
                let (factors, ending) = &self.endings[at];
                self.visits += 1;
                if radius * factors > self.reach() {
                    break;
                }
                if ending[0] >= first {
                    self.weigh([&start[..], ending].concat());
                }
            }
            return;
        }
        let (sizes, others) = (self.sizes, more as i32 - 1);
        for size in sizes.iter().copied().filter(|size| *size >= first) {
            self.visits += 1;
            let next = radius * factor(size);
            // The other ones aren't smaller, so they grow less and get smaller scales.
            let is_far = next * factor(size).powi(others) < self.to - STEP;
            if is_far || radius / f64::from(size) < LEAST_SCALE - STEP || self.visits > VISITS {
                break;
            }
            if sizes.last().is_some_and(|largest| next * factor(*largest).powi(others) <= self.reach()) {
                start.push(size);
                self.extend(start, next, more - 1);
                start.pop();
            }
        }
    }

    /// Keeps the stack of these sizes if it is possible and better than the best one.
    fn weigh(&mut self, sizes: Vec<u32>) {
        let mut radius = self.from;
        let pieces = sizes.into_iter().map(|size| {
            let scale = radius / f64::from(size);
            radius += scale;
            (size, scale)
        });
        let pieces: Vec<_> = pieces.collect();
        let deviation = (radius - self.to).max(0.0);
        if pieces.iter().any(|(_, scale)| *scale < LEAST_SCALE - STEP) || deviation > DEVIATION + STEP {
            return;
        }
        let length = |scale: f64| Decimal::from_f64(scale).round_places(PLACES).stripped().to_string().len();
        let rank = ((deviation / STEP).round() as u64, pieces.iter().map(|(_, scale)| length(*scale)).sum());
        if self.best.as_ref().is_none_or(|(best, _)| rank < *best) {
            self.best = Some((rank, Stack { pieces, deviation }));
        }
    }
}
