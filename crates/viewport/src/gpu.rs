//! How models lie in the memory of the graphics chip.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, Weak};

use bytemuck::{Pod, Zeroable};
use mesh::{Bounds, Vector};
use wgpu::{
    BufferUsages, TextureFormat, TextureUsages, VertexAttribute, VertexBufferLayout, VertexStepMode, vertex_attr_array,
};

use crate::scene::{Face, Ink, Instance, Layer, Mark, Model, Side, Stroke, Tag};
use crate::surface::{Finish, Grain, Image};

const EDGE_INK: u32 = 1 << 0;
const MAIN_INK: u32 = 1 << 1;
const KNOWN: u32 = 1 << 2;
const CLIPPED: u32 = 1 << 3;
const MARKED: u32 = 1 << 4;
const INVERTED: u32 = 1 << 5;
const FAR_END: u32 = 1 << 6;
const OTHER_SIDE: u32 = 1 << 7;
const CONDITIONAL: u32 = 1 << 8;
const PREVIEW: u32 = 1 << 9;

/// One corner of a surface.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FaceVertex {
    position: [f32; 3],
    normal: [f32; 3],
    smooth_normal: [f32; 3],
    colour: [u8; 4],
    /// Flags, and the start of its random colour.
    flags: [u32; 2],
    /// How much the surface is bent, and how much it bulges here.
    shape: [f32; 2],
    finish: [u32; 2],
}

impl FaceVertex {
    const ATTRIBUTES: [VertexAttribute; 7] = vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 2 => Float32x3, 3 => Unorm8x4, 4 => Uint32x2, 5 => Float32x2, 6 => Uint32x2
    ];
    pub const LAYOUT: VertexBufferLayout<'static> = layout::<Self>(VertexStepMode::Vertex, &Self::ATTRIBUTES);

    fn of(face: &Face) -> [Self; 4] {
        let (colour, ink) = split(face.ink);
        let side = match face.side {
            Side::Unknown => 0,
            Side::Known { clipped: false } => KNOWN,
            Side::Known { clipped: true } => KNOWN | CLIPPED,
        };
        let flags = [ink | side | marked(face.mark), seed(face.tag)];
        // The way to a pixel has little room for the size of a normal.
        let normal = face.normal().unit().unwrap_or_default();
        let normals = face.normals.unwrap_or([normal; 4]);
        let (bend, finish) = (face.bend(), packed(face.finish));
        std::array::from_fn(|at| Self {
            position: face.corners[at].0,
            normal: normal.0,
            smooth_normal: normals[at].0,
            colour,
            flags,
            shape: [bend, face.bulges[at]],
            finish,
        })
    }
}

/// One corner of a stroke, which is a rectangle on the screen.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct StrokeVertex {
    ends: [[f32; 3]; 2],
    colour: [u8; 4],
    flags: [u32; 2],
    /// Last, so that strokes without them can be sent without this.
    controls: [[f32; 3]; 2],
}

impl StrokeVertex {
    const ATTRIBUTES: [VertexAttribute; 6] = vertex_attr_array![
        0 => Float32x3, 1 => Float32x3, 4 => Unorm8x4, 5 => Uint32x2, 2 => Float32x3, 3 => Float32x3
    ];
    pub const LAYOUT: VertexBufferLayout<'static> = layout::<Self>(VertexStepMode::Vertex, &Self::ATTRIBUTES);

    /// The size without controls.
    const PLAIN: usize = std::mem::offset_of!(Self, controls);
    /// Without controls. Nobody looks at them then, and the ends stand in for them.
    const PLAIN_ATTRIBUTES: [VertexAttribute; 6] = {
        let [start, end, colour, flags, a, b] = Self::ATTRIBUTES;
        let [a, b] = [VertexAttribute { offset: start.offset, ..a }, VertexAttribute { offset: end.offset, ..b }];
        [start, end, colour, flags, a, b]
    };
    pub const PLAIN_LAYOUT: VertexBufferLayout<'static> = VertexBufferLayout {
        array_stride: Self::PLAIN as u64,
        ..layout::<Self>(VertexStepMode::Vertex, &Self::PLAIN_ATTRIBUTES)
    };

    fn of(stroke: &Stroke) -> [Self; 4] {
        let (colour, ink) = split(stroke.ink);
        let conditional = if stroke.controls.is_some() { CONDITIONAL } else { 0 };
        let controls = stroke.controls.unwrap_or(stroke.ends).map(|point: Vector<f32>| point.0);
        let ends = stroke.ends.map(|point| point.0);
        [0, OTHER_SIDE, FAR_END | OTHER_SIDE, FAR_END].map(|corner| Self {
            ends,
            controls,
            colour,
            flags: [ink | conditional | corner, seed(stroke.tag)],
        })
    }
}

/// One use of a model.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct InstanceVertex {
    rows: [[f32; 4]; 3],
    main: [u8; 4],
    edge: [u8; 4],
    flags: [u32; 2],
    finish: [u32; 2],
}

impl InstanceVertex {
    const ATTRIBUTES: [VertexAttribute; 7] = vertex_attr_array![
        8 => Float32x4, 9 => Float32x4, 10 => Float32x4, 11 => Unorm8x4, 12 => Unorm8x4, 13 => Uint32x2, 14 => Uint32x2
    ];
    pub const LAYOUT: VertexBufferLayout<'static> = layout::<Self>(VertexStepMode::Instance, &Self::ATTRIBUTES);
}

impl From<&Instance> for InstanceVertex {
    fn from(instance: &Instance) -> Self {
        let row = |at: usize| {
            let [x, y, z] = instance.placement.matrix[at].0;
            [x, y, z, instance.placement.offset[at]]
        };
        let inverted = if instance.inverted { INVERTED } else { 0 };
        let clipped = if instance.clipped { CLIPPED } else { 0 };
        let flags = [inverted | clipped | marked(instance.mark), instance.tag.map_or(0, seed)];
        let finish = packed(instance.finish);
        Self { rows: [row(0), row(1), row(2)], main: instance.main, edge: instance.edge, flags, finish }
    }
}

/// The start of a random colour, never 0.
fn seed(tag: Tag) -> u32 {
    (tag.0 as u32 ^ (tag.0 >> 32) as u32).wrapping_add(1).max(1)
}

/// A finish as the shader takes it apart: the colour of its grain, then kind, fraction, smallest and largest width.
fn packed(finish: Finish) -> [u32; 2] {
    let grain = |kind: u32, grain: Grain| {
        let part = |value: f32, most: f32| (value / most * 255.0).round() as u8;
        let [red, green, blue] = grain.colour;
        let parts = [part(grain.fraction, 1.0), part(grain.smallest, 16.0), part(grain.largest, 16.0)];
        let [fraction, smallest, largest] = parts;
        [u32::from_le_bytes([red, green, blue, 255]), kind | u32::from_le_bytes([0, fraction, smallest, largest])]
    };
    match finish {
        Finish::Plain => [0, 0],
        Finish::Chrome => [0, 1],
        Finish::Pearl => [0, 2],
        Finish::Rubber => [0, 3],
        Finish::Matte => [0, 4],
        Finish::Metal => [0, 5],
        Finish::Glitter(with) => grain(6, with),
        Finish::Speckle(with) => grain(7, with),
    }
}

const fn layout<T>(step_mode: VertexStepMode, attributes: &[VertexAttribute]) -> VertexBufferLayout<'_> {
    VertexBufferLayout { array_stride: size_of::<T>() as u64, step_mode, attributes }
}

fn split(ink: Ink) -> ([u8; 4], u32) {
    match ink {
        Ink::Main => ([0; 4], MAIN_INK),
        Ink::Edge => ([0; 4], EDGE_INK),
        Ink::Fixed(colour) => (colour, 0),
    }
}

fn marked(mark: Mark) -> u32 {
    match mark {
        Mark::None => 0,
        Mark::Held => MARKED,
        Mark::Preview => MARKED | PREVIEW,
    }
}

/// Rectangles in the buffer of a model: four corners each, in the order of [`corner_indices`].
pub struct Rectangles {
    /// Where they are in it.
    pub place: Range<u64>,
    pub count: u32,
    /// Whether they are strokes with controls.
    pub has_controls: bool,
}

impl Rectangles {
    /// Puts something at the end of what will be sent.
    fn new(bytes: &mut Vec<u8>, count: usize, has_controls: bool, add: impl FnOnce(&mut Vec<u8>)) -> Option<Self> {
        let start = bytes.len() as u64;
        add(bytes);
        (count > 0).then_some(Self { place: start..bytes.len() as u64, count: count as u32, has_controls })
    }

    fn of_faces(bytes: &mut Vec<u8>, faces: &[Face]) -> Option<Self> {
        Self::new(bytes, faces.len(), false, |bytes| {
            faces.iter().for_each(|face| bytes.extend_from_slice(bytemuck::bytes_of(&FaceVertex::of(face))));
        })
    }

    fn of_strokes(bytes: &mut Vec<u8>, strokes: &[Stroke]) -> Option<Self> {
        let has_controls = strokes.iter().any(|stroke| stroke.controls.is_some());
        let size = if has_controls { size_of::<StrokeVertex>() } else { StrokeVertex::PLAIN };
        Self::new(bytes, strokes.len(), has_controls, |bytes| {
            let corners = strokes.iter().flat_map(StrokeVertex::of);
            corners.for_each(|corner| bytes.extend_from_slice(&bytemuck::bytes_of(&corner)[..size]));
        })
    }
}

/// A model in the memory of the graphics chip.
pub struct Uploaded {
    /// All of its rectangles, as sending one large thing is quicker than many small ones.
    pub buffer: wgpu::Buffer,
    pub faces: Option<Rectangles>,
    pub strokes: [Option<Rectangles>; Layer::COUNT],
    /// The box around everything, unless it is empty.
    pub bounds: Option<Bounds<f32>>,
    /// The inks of its surfaces: the most transparent one with a colour of its own, and those that uses give one.
    inks: Vec<Ink>,
    /// How long the strokes of each layer are together, and how many dots it has.
    pub lengths: [(f32, u32); Layer::COUNT],
}

impl Uploaded {
    pub fn new(chip: &Chip, model: &Model) -> Self {
        let mut bytes = Vec::new();
        let faces = Rectangles::of_faces(&mut bytes, &model.faces);
        let strokes = model.strokes.each_ref().map(|strokes| Rectangles::of_strokes(&mut bytes, strokes));
        let corners = model.faces.iter().flat_map(|face| face.corners);
        let ends = model.strokes.iter().flatten().flat_map(|stroke| stroke.ends);
        let inks = || model.faces.iter().map(|face| face.ink);
        let own = inks().filter_map(|ink| if let Ink::Fixed(colour) = ink { Some(colour) } else { None });
        let own = own.min_by_key(|[.., opacity]| *opacity).map(Ink::Fixed);
        let others = [Ink::Main, Ink::Edge].into_iter().filter(|ink| inks().any(|other| other == *ink));
        let lengths = model.strokes.each_ref().map(|strokes| {
            let of = |stroke: &Stroke| (stroke.ends[1] - stroke.ends[0]).length();
            strokes.iter().map(of).fold((0.0, 0), |(sum, dots), length| (sum + length, dots + u32::from(length == 0.0)))
        });
        Self {
            buffer: chip.filled(&bytes, BufferUsages::VERTEX),
            faces,
            strokes,
            bounds: Bounds::around(corners.chain(ends)),
            inks: own.into_iter().chain(others).collect(),
            lengths,
        }
    }

    /// The lowest opacity that a surface has in this use.
    pub fn opacity(&self, instance: &Instance) -> u8 {
        self.inks.iter().map(|ink| instance.colour(*ink)[3]).min().unwrap_or(u8::MAX)
    }

    /// The number of rectangles in the largest group.
    pub fn largest(&self) -> u32 {
        let strokes = self.strokes.iter().flatten().map(|group| group.count);
        strokes.chain(self.faces.as_ref().map(|group| group.count)).max().unwrap_or(0)
    }
}

/// Two triangles for each of this many rectangles.
pub fn corner_indices(count: u32) -> Vec<u32> {
    (0..count).flat_map(|at| [0, 1, 2, 0, 2, 3].map(|corner| at * 4 + corner)).collect()
}

/// What the graphics chip has got. It keeps everything as long as somebody holds what it was made from.
pub struct Stock<T, U> {
    /// By address, which the Weak keeps taken.
    kept: HashMap<usize, (Weak<T>, Arc<U>)>,
}

impl<T, U> Default for Stock<T, U> {
    fn default() -> Self {
        Self { kept: HashMap::new() }
    }
}

impl<T, U> Stock<T, U> {
    /// Forgets what nobody holds anymore.
    pub fn sweep(&mut self) {
        self.kept.retain(|_, (from, _)| from.strong_count() > 0);
    }

    /// What was made from this, made now if it is new.
    pub fn of(&mut self, from: &Arc<T>, make: impl FnOnce(&T) -> U) -> Arc<U> {
        self.kept.entry(address(from)).or_insert_with(|| (Arc::downgrade(from), Arc::new(make(from)))).1.clone()
    }
}

pub fn address<T>(of: &Arc<T>) -> usize {
    Arc::as_ptr(of).addr()
}

/// The graphics chip and the way to give it work.
pub struct Chip {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
}

impl Chip {
    /// A new buffer with this content. It goes through the queue, as mapping memory fails if the chip is lost.
    pub fn filled(&self, bytes: &[u8], usage: BufferUsages) -> wgpu::Buffer {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: bytes.len() as u64,
            usage: usage | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&buffer, 0, bytes);
        buffer
    }

    /// An empty picture that can be drawn into and read.
    pub fn canvas(&self, [width, height]: [u32; 2], samples: u32, format: TextureFormat) -> wgpu::Texture {
        let read = if samples == 1 { TextureUsages::TEXTURE_BINDING } else { TextureUsages::empty() };
        self.texture([width, height], [samples, 1], format, TextureUsages::RENDER_ATTACHMENT | read)
    }

    pub fn texture(
        &self,
        [width, height]: [u32; 2],
        [samples, levels]: [u32; 2],
        format: TextureFormat,
        usage: TextureUsages,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    /// An image in all sizes from its own to a single pixel. It gets smaller if the chip can't take it as it is.
    pub fn image(&self, image: &Image) -> wgpu::TextureView {
        let most = self.device.limits().max_texture_dimension_2d;
        let sizes = std::iter::successors(Some(image.mixable()), Image::halved);
        let sizes: Vec<Image> = sizes.skip_while(|image| image.size().iter().any(|size| *size > most)).collect();
        let largest = sizes.first().map_or([1, 1], Image::size);
        let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
        let texture = self.texture(largest, [1, sizes.len() as u32], TextureFormat::Rgba8Unorm, usage);
        for (level, image) in sizes.iter().enumerate() {
            let place = wgpu::TexelCopyTextureInfo { mip_level: level as u32, ..texture.as_image_copy() };
            self.fill(place, image.size(), image.pixels());
        }
        texture.create_view(&Default::default())
    }

    /// Fills a part of a picture with rows of pixels.
    pub fn fill(&self, place: wgpu::TexelCopyTextureInfo<'_>, [width, height]: [u32; 2], pixels: &[u8]) {
        let bytes_per_row = Some(pixels.len() as u32 / height);
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row, rows_per_image: None };
        let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        self.queue.write_texture(place, pixels, layout, size);
    }
}
