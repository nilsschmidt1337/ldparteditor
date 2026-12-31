use serde::{Deserialize, Deserializer, Serialize};

use crate::Area;

/// How the views share the room they have.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Layout {
    /// One view, by its number.
    One(usize),
    /// Two halves with a divider between them.
    Split(Box<Split>),
}

/// Two halves of a [`Layout`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Split {
    /// How the halves lie.
    pub direction: Direction,
    /// How much of the room the first half has, from 0 to 1.
    #[serde(deserialize_with = "possible")]
    pub share: f64,
    /// The left or upper half, and the other one.
    pub halves: [Layout; 2],
}

/// How two halves lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// Side by side.
    Across,
    /// One above the other.
    Down,
}

/// A line between two halves that can be moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Divider {
    /// Which split it belongs to, for [`Layout::share`].
    pub split: usize,
    /// How the halves lie.
    pub direction: Direction,
    /// The share of the first half.
    pub share: f64,
    /// The room of both halves.
    pub room: Area,
}

impl Divider {
    /// The strip along the line that is this many pixels wide.
    pub fn strip(&self, width: f64) -> Area {
        let (room, before) = (self.room, (width / 2.0).floor());
        match self.direction {
            Direction::Across => Area { x: room.x + (room.width * self.share).round() - before, width, ..room },
            Direction::Down => Area { y: room.y + (room.height * self.share).round() - before, height: width, ..room },
        }
    }
}

/// The smallest and the largest part of the room that a half can have.
const SHARES: [f64; 2] = [0.1, 0.9];

fn possible<'de, D: Deserializer<'de>>(share: D) -> Result<f64, D::Error> {
    f64::deserialize(share).map(|share| share.clamp(SHARES[0], SHARES[1]))
}

impl Direction {
    const fn other(self) -> Self {
        match self {
            Self::Across => Self::Down,
            Self::Down => Self::Across,
        }
    }
}

impl Layout {
    fn halved(direction: Direction, halves: [Self; 2]) -> Self {
        Self::Split(Box::new(Split { direction, share: 0.5, halves }))
    }

    /// One, two or four views of the same size, in the order in which one reads.
    pub fn even(count: ViewCount) -> Self {
        let pair = |first| Self::halved(Direction::Across, [Self::One(first), Self::One(first + 1)]);
        match count {
            ViewCount::One => Self::One(0),
            ViewCount::Two => pair(0),
            ViewCount::Four => {
                let columns = [0, 1].map(|at| Self::halved(Direction::Down, [Self::One(at), Self::One(at + 2)]));
                Self::halved(Direction::Across, columns)
            }
        }
    }

    /// Where every view is in some room, by its number.
    pub fn areas(&self, room: Area) -> Vec<(usize, Area)> {
        match self {
            Self::One(eye) => vec![(*eye, room)],
            Self::Split(split) => {
                let [first, second] = split.rooms(room);
                let mut areas = split.halves[0].areas(first);
                areas.extend(split.halves[1].areas(second));
                areas
            }
        }
    }

    /// The lines between the views.
    pub fn dividers(&self, room: Area) -> Vec<Divider> {
        let mut found = Vec::new();
        self.find_dividers(room, &mut found);
        found
    }

    fn find_dividers(&self, room: Area, found: &mut Vec<Divider>) {
        if let Self::Split(split) = self {
            found.push(Divider { split: found.len(), direction: split.direction, share: split.share, room });
            for (half, room) in split.halves.iter().zip(split.rooms(room)) {
                half.find_dividers(room, found);
            }
        }
    }

    /// Gives the first half of a split another share of the room. Where four views lie two by two, the halves are split
    /// at the same place.
    pub fn share(&mut self, split: usize, share: f64) {
        let [least, most] = SHARES;
        self.set_share(split, &mut 0, share.clamp(least, most));
    }

    /// Whether this layout itself is the wanted split. `count` splits come before it.
    fn set_share(&mut self, wanted: usize, count: &mut usize, share: f64) -> bool {
        let Self::Split(split) = self else { return false };
        let is_this = *count == wanted;
        *count += 1;
        if is_this {
            split.share = share;
        }
        let is_half = split.halves.each_mut().map(|half| half.set_share(wanted, count, share)).contains(&true);
        if let [Self::Split(first), Self::Split(second)] = &mut split.halves
            && is_half
            && first.direction == second.direction
            && first.direction != split.direction
        {
            (first.share, second.share) = (share, share);
        }
        is_this
    }

    /// Puts another view beside or below one, each with half of its room.
    pub fn split(&mut self, eye: usize, direction: Direction, other: usize) {
        match self {
            Self::One(this) if *this == eye => {
                *self = Self::halved(direction, [Self::One(eye), Self::One(other)]);
            }
            Self::One(_) => {}
            Self::Split(split) => split.halves.iter_mut().for_each(|half| half.split(eye, direction, other)),
        }
    }

    /// Turns the split that a view shares with its neighbour by a quarter, clockwise.
    pub fn turn(&mut self, eye: usize) {
        let Self::Split(split) = self else { return };
        if split.halves.contains(&Self::One(eye)) {
            if split.direction == Direction::Down {
                split.halves.swap(0, 1);
                split.share = 1.0 - split.share;
            }
            split.direction = split.direction.other();
        } else {
            split.halves.iter_mut().for_each(|half| half.turn(eye));
        }
    }

    /// Without a view: its neighbour takes its room, and the views after it move up by one place. Nothing if it was the
    /// only one.
    pub fn without(self, eye: usize) -> Option<Self> {
        match self {
            Self::One(this) if this == eye => None,
            Self::One(this) => Some(Self::One(if this > eye { this - 1 } else { this })),
            Self::Split(split) => match split.halves.map(|half| half.without(eye)) {
                [Some(first), Some(second)] => {
                    let halves = [first, second];
                    Some(Self::Split(Box::new(Split { direction: split.direction, share: split.share, halves })))
                }
                [first, second] => first.or(second),
            },
        }
    }
}

/// How many views an even [`Layout`] has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewCount {
    /// One.
    One = 1,
    /// Two, side by side.
    Two = 2,
    /// Four, two by two.
    Four = 4,
}

impl Split {
    /// The room of each half.
    pub fn rooms(&self, room: Area) -> [Area; 2] {
        match self.direction {
            Direction::Across => {
                let width = (room.width * self.share).round();
                [Area { width, ..room }, Area { x: room.x + width, width: room.width - width, ..room }]
            }
            Direction::Down => {
                let height = (room.height * self.share).round();
                [Area { height, ..room }, Area { y: room.y + height, height: room.height - height, ..room }]
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Area = Area { x: 0.0, y: 0.0, width: 100.0, height: 50.0 };

    fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
        Area { x, y, width, height }
    }

    /// proves: RND-059
    #[test]
    fn a_split_gives_each_view_half_of_the_room() {
        let mut layout = Layout::One(0);
        layout.split(0, Direction::Across, 1);
        layout.split(1, Direction::Down, 2);
        let expected =
            [(0, area(0.0, 0.0, 50.0, 50.0)), (1, area(50.0, 0.0, 50.0, 25.0)), (2, area(50.0, 25.0, 50.0, 25.0))];
        assert_eq!(layout.areas(ROOM), expected);
    }

    /// proves: RND-059a
    #[test]
    fn two_by_two_views_keep_one_cross() {
        let mut layout = Layout::even(ViewCount::Four);
        let dividers = layout.dividers(ROOM);
        assert_eq!(dividers.len(), 3);
        layout.share(dividers[2].split, 0.2);
        let shares: Vec<_> = layout.dividers(ROOM).iter().map(|divider| divider.share).collect();
        assert_eq!(shares, [0.5, 0.2, 0.2]);
        layout.share(0, 0.7);
        let shares: Vec<_> = layout.dividers(ROOM).iter().map(|divider| divider.share).collect();
        assert_eq!(shares, [0.7, 0.2, 0.2]);
        layout.share(1, 5.0);
        assert_eq!(layout.dividers(ROOM)[1].share, 0.9, "no view can disappear");
    }

    /// proves: RND-060
    #[test]
    fn a_split_turns_clockwise() {
        let mut layout = Layout::One(0);
        layout.split(0, Direction::Down, 1);
        layout.share(0, 0.2);
        layout.turn(0);
        assert_eq!(layout.areas(ROOM), [(1, area(0.0, 0.0, 80.0, 50.0)), (0, area(80.0, 0.0, 20.0, 50.0))]);
        layout.turn(0);
        assert_eq!(layout.areas(ROOM), [(1, area(0.0, 0.0, 100.0, 40.0)), (0, area(0.0, 40.0, 100.0, 10.0))]);
        let mut only = Layout::One(0);
        only.turn(0);
        assert_eq!(only, Layout::One(0));
    }

    /// proves: RND-061
    #[test]
    fn the_neighbour_takes_the_room_of_a_closed_view() {
        let layout = Layout::even(ViewCount::Four);
        let left = layout.without(1).map(|layout| layout.areas(ROOM));
        let expected =
            [(0, area(0.0, 0.0, 50.0, 25.0)), (1, area(0.0, 25.0, 50.0, 25.0)), (2, area(50.0, 0.0, 50.0, 50.0))];
        assert_eq!(left.as_deref(), Some(&expected[..]));
        assert_eq!(Layout::One(0).without(0), None);
    }
}
