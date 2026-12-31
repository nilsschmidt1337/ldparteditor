//! What the shaders are told, in the form they need.

use std::marker::PhantomData;

use bytemuck::{Pod, Zeroable};
use mesh::{Bounds, Placement, Vector};
use wgpu::{BufferUsages, ShaderStages};

use crate::gpu::Chip;
use crate::scene::{Look, Pattern, StrokeColour, StrokeRule, StrokeStyle, View};
use crate::surface::{Decal, Projection};
use crate::{Camera, Frame};

/// The nearest and farthest depth of the scene.
const DEPTH_RANGE: [f64; 2] = [0.02, 0.98];

/// Values of one kind for a shader, one of which is chosen for each draw.
pub struct Uniforms<V> {
    buffer: wgpu::Buffer,
    kind: PhantomData<V>,
}

impl<V: Pod> Uniforms<V> {
    /// How far the values are apart, which every graphics chip accepts.
    const SPACING: usize = size_of::<V>().next_multiple_of(256);
    const SIZE: Option<wgpu::BufferSize> = wgpu::BufferSize::new(size_of::<V>() as u64);

    pub const ENTRY: wgpu::BindGroupLayoutEntry = wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: ShaderStages::VERTEX_FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: true,
            min_binding_size: Self::SIZE,
        },
        count: None,
    };

    pub fn new(chip: &Chip, values: &[V]) -> Self {
        let mut bytes = vec![0; values.len().max(1) * Self::SPACING];
        for (at, value) in values.iter().enumerate() {
            bytes[at * Self::SPACING..][..size_of::<V>()].copy_from_slice(bytemuck::bytes_of(value));
        }
        Self { buffer: chip.filled(&bytes, BufferUsages::UNIFORM), kind: PhantomData }
    }

    pub fn resource(&self) -> wgpu::BindingResource<'_> {
        wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.buffer, offset: 0, size: Self::SIZE })
    }

    /// What chooses the value at this place.
    pub const fn offset(at: usize) -> u32 {
        (at * Self::SPACING) as u32
    }
}

fn row(direction: Vector<f64>, offset: f64) -> [f32; 4] {
    let [x, y, z] = direction.0;
    [x, y, z, offset].map(|value| value as f32)
}

/// `Frame` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct FrameValues {
    axes: [[f32; 4]; 3],
    corner: [f32; 2],
    half_size: [f32; 2],
    mode: u32,
    flags: u32,
    depth: f32,
    seen: u32,
    colours: [[f32; 4]; 5],
    lights: [[f32; 4]; 3],
    bends: [f32; 4],
    seen_from: [[f32; 4]; Look::MEMORY],
}

impl FrameValues {
    /// `bounds` is the box around everything that is seen, unless that is nothing.
    pub fn new(view: &View, camera: Camera, bounds: Option<Bounds>) -> Self {
        let area = view.frame.area;
        let look = &view.look;
        let [right, up, away] = camera.orientation.0;
        let (middle, depth) =
            bounds.map_or((camera.centre, 0.0), |bounds| (bounds.middle(), away.map(f64::abs).dot(bounds.size())));
        // Something flat has a place, but no depth.
        let depth = if depth > 0.0 { depth } else { 2.0 };
        let near = away.dot(middle) - depth / 2.0;
        let level = |direction: Vector<f64>, size: f64| {
            let scale = camera.scale * 2.0 / size;
            row(direction * scale, -direction.dot(camera.centre) * scale)
        };
        let [first, last] = DEPTH_RANGE;
        let depth_scale = (last - first) / depth;
        let mut seen_from = [[0.0; 4]; Look::MEMORY];
        for (room, direction) in seen_from.iter_mut().zip(&look.seen_from) {
            *room = row(direction.real(), 0.0);
        }
        let shows_marks = if look.faces == crate::FaceMode::Real { 0.0 } else { 1.0 };
        Self {
            axes: [
                level(right, area.width),
                level(up, area.height),
                row(away * depth_scale, first - near * depth_scale),
            ],
            corner: [area.x as f32, area.y as f32],
            half_size: [area.width as f32 / 2.0, area.height as f32 / 2.0],
            mode: look.faces as u32,
            flags: u32::from(look.lit) | u32::from(look.smooth) << 1,
            depth: (camera.scale / depth_scale) as f32,
            seen: look.seen_from.len().min(Look::MEMORY) as u32,
            colours: [look.front, look.back, look.unknown, look.held, look.preview]
                .map(|[red, green, blue]| [red, green, blue, shows_marks]),
            lights: look.lights.map(|[red, green, blue]| [red, green, blue, 0.0]),
            bends: [look.bends[0], look.bends[1], 0.0, 0.0],
            seen_from,
        }
    }
}

/// `Style` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct StyleValues {
    colours: [[f32; 4]; 3],
    width: f32,
    covered: f32,
    source: u32,
    is_ruled: u32,
}

impl StyleValues {
    /// `most` is the largest width in pixels that leaves the picture readable.
    pub fn new(style: &StrokeStyle, density: f32, most: f32) -> Self {
        let (colours, source) = match style.colour {
            StrokeColour::Own => ([[0.0; 4]; 3], 0),
            StrokeColour::Fixed(colour) => ([colour; 3], 1),
            StrokeColour::RandomShapes => ([[0.0; 4]; 3], 2),
            StrokeColour::RandomInstances => ([[0.0; 4]; 3], 3),
            StrokeColour::Memory(colours) => (colours.map(|[red, green, blue]| [red, green, blue, 1.0]), 4),
        };
        let is_ruled = u32::from(style.rule == StrokeRule::Controls);
        Self { colours, width: (style.width * density).min(most), covered: style.covered, source, is_ruled }
    }
}

/// `Decal` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
pub struct DecalValues {
    rows: [[f32; 4]; 3],
    angles: [f32; 2],
    method: u32,
    flags: u32,
}

impl DecalValues {
    pub fn new(decal: &Decal, placement: &Placement<f32>) -> Self {
        let (method, angles) = match decal.projection {
            Projection::Planar => (1, [0.0; 2]),
            Projection::Cylindrical { angle } => (2, [angle, 0.0]),
            Projection::Spherical { across, along } => (3, [across, along]),
        };
        let gloss = decal.gloss.as_ref().map_or(0, |gloss| if gloss.is_opaque() { 2 } else { 1 });
        Self {
            rows: std::array::from_fn(|at| row(placement.matrix[at].real(), placement.offset[at].into())),
            angles: angles.map(f32::to_radians),
            method,
            flags: u32::from(decal.is_material) | gloss << 1,
        }
    }
}

/// `Pattern` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct PatternValues {
    axes: [[f32; 4]; 2],
    colour: [f32; 4],
    shadow: [f32; 4],
    step: f32,
    circles: f32,
    fade: f32,
    width: f32,
    softness: f32,
    strength: f32,
    strong: u32,
    unused: u32,
}

impl PatternValues {
    /// Nothing if the pattern is seen from its edge.
    pub fn new(pattern: &Pattern, density: f32, Frame { camera, area }: Frame) -> Option<Self> {
        let [right, up, away] = camera.orientation.0;
        let normal = pattern.axes[0].cross(pattern.axes[1]);
        let slope = normal.dot(away);
        if slope.abs() < 0.02 {
            return None;
        }
        // Where the line of sight through a pixel meets the pattern, as a function of the pixel.
        let axes = pattern.axes.map(|axis| {
            let along = |step: Vector| axis.dot(step - away * (normal.dot(step) / slope));
            let (across, down) = (along(right) / camera.scale, -along(up) / camera.scale);
            let middle = along(camera.centre - pattern.origin);
            let [x, y] = [area.x + area.width / 2.0, area.y + area.height / 2.0];
            [across, down, middle - across * x - down * y, 0.0].map(|value| value as f32)
        });
        let (range, softness, strength) =
            pattern.shadow.map_or(([[0.0; 2]; 2], 1.0, 0.0), |shadow| (shadow.range, shadow.softness, shadow.strength));
        let [[left, right], [low, high]] = range;
        Some(Self {
            axes,
            colour: pattern.colour,
            shadow: [left, low, right, high].map(|value| value as f32),
            step: pattern.step as f32,
            circles: pattern.circles as f32,
            fade: pattern.fade.unwrap_or(0.0) as f32,
            width: density,
            softness: softness as f32,
            strength,
            strong: pattern.strong,
            unused: 0,
        })
    }
}
