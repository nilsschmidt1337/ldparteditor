use mesh::{Bounds, Vector};

/// A place in the picture, and what is there.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ray {
    pub x: f64,
    pub y: f64,
    /// Only what is nearer than this counts.
    pub depth: f64,
    /// The instance and the face that were found.
    pub face: Option<(u32, u32)>,
    /// Which place it goes to.
    pub number: u32,
}

/// Many rays, sorted into the cells of a grid on the screen, to find those near a surface without looking at all.
pub(super) struct Rays {
    rays: Vec<Ray>,
    /// Where they are. It reaches to the eye.
    extent: Bounds,
    /// How many cells there are across and down.
    side: usize,
    /// How many cells a pixel takes across and down.
    scale: [f64; 2],
    /// Where the rays of each cell begin, row by row, and where the last ones end.
    starts: Vec<u32>,
}

/// How many cells there are at most across and down.
const FINEST: f64 = 512.0;

impl Rays {
    /// Rays to places of the picture, each with how far it goes. Nothing if there are none.
    pub fn new(places: &[Vector]) -> Option<Self> {
        let Bounds { mut low, high } = Bounds::around(places.iter().copied())?;
        low[2] = f64::NEG_INFINITY;
        let side = (2.0 * places.len() as f64).sqrt().ceil().min(FINEST) as usize;
        let scale = [0, 1].map(|axis| side as f64 / (high[axis] - low[axis]).max(f64::MIN_POSITIVE));
        let mut grid =
            Self { rays: Vec::new(), extent: Bounds { low, high }, side, scale, starts: vec![0; side * side + 1] };
        let cells: Vec<usize> =
            places.iter().map(|place| grid.cell(0, place[0]) + side * grid.cell(1, place[1])).collect();
        cells.iter().for_each(|cell| grid.starts[cell + 1] += 1);
        for at in 0..side * side {
            grid.starts[at + 1] += grid.starts[at];
        }
        let mut next = grid.starts.clone();
        grid.rays = vec![Ray { x: 0.0, y: 0.0, depth: 0.0, face: None, number: 0 }; places.len()];
        for ((number, Vector([x, y, depth])), cell) in places.iter().enumerate().zip(cells) {
            grid.rays[next[cell] as usize] = Ray { x: *x, y: *y, depth: *depth, face: None, number: number as u32 };
            next[cell] += 1;
        }
        Some(grid)
    }

    /// The column that all of them are in.
    pub const fn extent(&self) -> Bounds {
        self.extent
    }

    /// The row or column of cells for a position across or down.
    fn cell(&self, axis: usize, at: f64) -> usize {
        (((at - self.extent.low[axis]) * self.scale[axis]) as usize).min(self.side - 1)
    }

    /// Goes through the rays that may hit a surface with these corners.
    pub fn each_near(&mut self, corners: &[Vector; 4], mut visit: impl FnMut(&mut Ray)) {
        let Some(Bounds { low, high }) = Bounds::around(*corners) else { return };
        let [a, b, c, _] = *corners;
        let normal = (b - a).cross(c - a);
        // How deep the surface goes down and across, and how deep it begins at least. Seen from its edge, only at least.
        let across = [normal[0], normal[1]].map(|slope| if normal[2] == 0.0 { 0.0 } else { -slope / normal[2] });
        let depth = |at: Vector| at[2] - at[0] * across[0] - at[1] * across[1];
        let nearest = corners.iter().map(|corner| depth(*corner)).fold(f64::INFINITY, f64::min);
        let [left, right] = [low[0], high[0]].map(|at| self.cell(0, at));
        for row in self.cell(1, low[1])..=self.cell(1, high[1]) {
            let [start, end] = [left, right + 1].map(|column| self.starts[row * self.side + column] as usize);
            for ray in &mut self.rays[start..end] {
                // All at once, as nobody can guess the answers.
                let is_near = (ray.depth - ray.x * across[0] - ray.y * across[1] > nearest)
                    & (ray.x >= low[0])
                    & (ray.x <= high[0])
                    & (ray.y >= low[1])
                    & (ray.y <= high[1]);
                if is_near {
                    visit(ray);
                }
            }
        }
    }

    /// All of them, in any order.
    pub fn all(self) -> Vec<Ray> {
        self.rays
    }
}
