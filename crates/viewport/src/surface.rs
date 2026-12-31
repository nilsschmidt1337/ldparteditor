use std::sync::Arc;

/// What a surface is made of. Only [`FaceMode::Real`](crate::FaceMode::Real) shows it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Finish {
    /// Shiny plastic.
    #[default]
    Plain,
    /// A mirror.
    Chrome,
    /// Changes its tone with the direction.
    Pearl,
    /// Hardly shiny.
    Rubber,
    /// Brushed metal.
    Matte,
    /// Polished metal.
    Metal,
    /// Flakes that sparkle.
    Glitter(Grain),
    /// Dots.
    Speckle(Grain),
}

/// Flakes or dots of another colour, as large as balls that are cut by the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grain {
    /// Their colour.
    pub colour: [u8; 3],
    /// How much of the surface they cover, from 0 to 1.
    pub fraction: f32,
    /// The smallest width.
    pub smallest: f32,
    /// The largest width.
    pub largest: f32,
}

/// Pixels to put on surfaces: rows from the top, red, green, blue and opacity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
    is_opaque: bool,
}

impl Image {
    /// An image with this size, or nothing if the pixels don't fill it. The colours don't depend on the opacity.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        let (whole, rest) = pixels.as_chunks::<4>();
        let is_full = rest.is_empty() && whole.len() as u64 == u64::from(width) * u64::from(height);
        let is_opaque = whole.iter().all(|[.., opacity]| *opacity == 255);
        (width > 0 && height > 0 && is_full).then_some(Self { width, height, pixels, is_opaque })
    }

    /// The width and the height.
    pub const fn size(&self) -> [u32; 2] {
        [self.width, self.height]
    }

    /// Red, green, blue and opacity of all pixels.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Whether nothing of it is transparent.
    pub const fn is_opaque(&self) -> bool {
        self.is_opaque
    }

    /// The same with colours multiplied by their opacity, so that neighbours can be mixed.
    pub(crate) fn mixable(&self) -> Self {
        let pixels = self.pixels.as_chunks::<4>().0.iter().flat_map(|[colours @ .., opacity]| {
            let [red, green, blue] = colours.map(|colour| (u16::from(colour) * u16::from(*opacity) / 255) as u8);
            [red, green, blue, *opacity]
        });
        Self { pixels: pixels.collect(), ..*self }
    }

    /// The same at half the size, or nothing for a single pixel.
    pub(crate) fn halved(&self) -> Option<Self> {
        if self.width.max(self.height) == 1 {
            return None;
        }
        let [width, height] = self.size().map(|size| (size / 2).max(1));
        let pixels = (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).flat_map(|(x, y)| {
            let around = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(right, down)| {
                let [x, y] = [(x * 2 + right).min(self.width - 1), (y * 2 + down).min(self.height - 1)];
                (y as usize * self.width as usize + x as usize) * 4
            });
            let mean = |part| (around.iter().map(|at| u32::from(self.pixels[at + part])).sum::<u32>() + 2) / 4;
            [0, 1, 2, 3].map(|part| mean(part) as u8)
        });
        Some(Self { width, height, pixels: pixels.collect(), ..*self })
    }
}

/// A picture on surfaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Decal {
    /// The picture. Where it is transparent, the surface is seen.
    pub picture: Arc<Image>,
    /// Where the surface shines: by its opacity if it has any, else by its brightness.
    pub gloss: Option<Arc<Image>>,
    /// How it comes onto the surface.
    pub projection: Projection,
    /// Whether it belongs to what the surface is made of. Then light falls on it, and only
    /// [`FaceMode::Real`](crate::FaceMode::Real) shows it. Other pictures are always seen as they are.
    pub is_material: bool,
}

/// From where a picture is projected. The coordinates are those of the picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Projection {
    /// From the front. x goes from 0 on the left to 1 on the right, y from 0 at the top to 1 at the bottom. The border
    /// goes on beyond.
    Planar,
    /// From the axis x = z = 0. y goes from 0 at the bottom to 1 at the top, and its border goes on beyond. z points to
    /// the middle and x to the right.
    Cylindrical {
        /// How much of the way around it covers, in degrees.
        angle: f32,
    },
    /// From the origin. z points to the middle, x to the right and y to the top.
    Spherical {
        /// How much of the way around it covers, in degrees.
        across: f32,
        /// How much of the way from the bottom to the top it covers, in degrees.
        along: f32,
    },
}
