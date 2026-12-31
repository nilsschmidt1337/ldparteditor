//! The ways of drawing, and what each of them reads.

use wgpu::{
    BindGroup, BindGroupLayout, BindingResource, BindingType, BlendComponent, BlendFactor, BlendOperation, BlendState,
    ColorWrites, CompareFunction, RenderPipeline, ShaderStages, TextureFormat, TextureSampleType, TextureView,
    TextureViewDimension, VertexBufferLayout,
};

use crate::gpu::{Chip, FaceVertex, InstanceVertex, StrokeVertex};
use crate::values::{DecalValues, FrameValues, PatternValues, StyleValues, Uniforms};

/// How many points each pixel of a surface is made of, for soft borders.
pub const SAMPLES: u32 = 4;
pub const DEPTH: TextureFormat = TextureFormat::Depth24Plus;
/// The depth and the tilt of a surface. Pictures of whole numbers can be read back exactly on every graphics chip.
pub const SHEET: TextureFormat = TextureFormat::Rg32Uint;

const SHADER: &str = concat!(
    include_str!("shader/common.wgsl"),
    include_str!("shader/faces.wgsl"),
    include_str!("shader/strokes.wgsl"),
    include_str!("shader/whole.wgsl"),
);

/// Puts new colours below those that are there, whose opacity counts first.
const BELOW: BlendComponent = BlendComponent {
    src_factor: BlendFactor::OneMinusDstAlpha,
    dst_factor: BlendFactor::One,
    operation: BlendOperation::Add,
};
/// Keeps the larger values.
const BOTH: BlendComponent =
    BlendComponent { src_factor: BlendFactor::One, dst_factor: BlendFactor::One, operation: BlendOperation::Max };

pub struct Pipelines {
    pub frame: BindGroupLayout,
    pub style: BindGroupLayout,
    pub decal: BindGroupLayout,
    pub sheets: BindGroupLayout,
    pub pattern: BindGroupLayout,
    pub picture: BindGroupLayout,
    /// The colours of solid surfaces.
    pub solid: RenderPipeline,
    /// Solid surfaces that only hide what is behind them.
    pub hiding: RenderPipeline,
    /// The colours of transparent surfaces that come next.
    pub clear: RenderPipeline,
    /// Where solid surfaces are.
    pub solid_sheet: RenderPipeline,
    /// Where the next transparent surfaces are.
    pub clear_sheet: RenderPipeline,
    /// Strokes without controls, and those with them.
    pub strokes: [RenderPipeline; 2],
    /// A flat pattern, below what is there.
    pub patterns: RenderPipeline,
    /// A finished picture, below what is there.
    pub below: RenderPipeline,
    /// A finished picture as it is, for the left eye only, and for the right eye together with the left one.
    pub shown: [RenderPipeline; 3],
}

/// What sets one way of drawing apart.
#[derive(Clone)]
struct Plan<'a> {
    entries: [&'a str; 2],
    reads: &'a [&'a BindGroupLayout],
    corners: Option<VertexBufferLayout<'static>>,
    samples: u32,
    has_depth: bool,
    format: TextureFormat,
    blend: Option<BlendState>,
    writes: ColorWrites,
}

impl Pipelines {
    pub fn new(chip: &Chip, format: TextureFormat) -> Self {
        let source = wgpu::ShaderSource::Wgsl(SHADER.into());
        let shader = chip.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source });
        let texture = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Texture { sample_type, view_dimension: TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let colours = |binding| texture(binding, TextureSampleType::Float { filterable: true });
        let numbers = |binding| texture(binding, TextureSampleType::Uint);
        let sampler = wgpu::BindGroupLayoutEntry {
            binding: 3,
            visibility: ShaderStages::FRAGMENT,
            ty: BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| {
            chip.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries })
        };
        let frame = layout(&[Uniforms::<FrameValues>::ENTRY]);
        let style = layout(&[Uniforms::<StyleValues>::ENTRY]);
        let decal = layout(&[Uniforms::<DecalValues>::ENTRY, colours(1), colours(2), sampler]);
        let sheets = layout(&[numbers(0), numbers(1)]);
        let pattern = layout(&[Uniforms::<PatternValues>::ENTRY]);
        let picture = layout(&[colours(0)]);

        let of_faces = Plan {
            entries: ["face_vertex", "solid_face"],
            reads: &[&frame, &decal, &sheets],
            corners: Some(FaceVertex::LAYOUT),
            samples: SAMPLES,
            has_depth: true,
            format,
            blend: None,
            writes: ColorWrites::ALL,
        };
        let faces =
            |entry, writes| Plan { entries: ["face_vertex", entry], writes, ..of_faces.clone() }.build(chip, &shader);
        let sheet = |entry| {
            let plan = Plan { entries: ["face_vertex", entry], samples: 1, format: SHEET, ..of_faces.clone() };
            plan.build(chip, &shader)
        };
        let below = Some(BlendState { color: BELOW, alpha: BELOW });
        let of_strokes = Plan {
            entries: ["stroke_vertex", "stroke_colour"],
            reads: &[&frame, &style, &sheets],
            corners: Some(StrokeVertex::LAYOUT),
            samples: 1,
            has_depth: false,
            blend: below,
            ..of_faces.clone()
        };
        let whole = |entry, reads, blend| {
            let plan = Plan { entries: ["whole_vertex", entry], reads, corners: None, blend, ..of_strokes.clone() };
            plan.build(chip, &shader)
        };
        Self {
            solid: faces("solid_face", ColorWrites::ALL),
            hiding: faces("solid_face", ColorWrites::empty()),
            clear: faces("clear_face", ColorWrites::ALL),
            solid_sheet: sheet("solid_sheet"),
            clear_sheet: sheet("clear_sheet"),
            strokes: [StrokeVertex::PLAIN_LAYOUT, StrokeVertex::LAYOUT]
                .map(|corners| Plan { corners: Some(corners), ..of_strokes.clone() }.build(chip, &shader)),
            patterns: whole("pattern_colour", &[&pattern], below),
            below: whole("whole_picture", &[&picture], below),
            shown: [
                whole("whole_picture", &[&picture], None),
                whole("left_eye", &[&picture], None),
                whole("right_eye", &[&picture], Some(BlendState { color: BOTH, alpha: BOTH })),
            ],
            frame,
            style,
            decal,
            sheets,
            pattern,
            picture,
        }
    }
}

impl Plan<'_> {
    fn build(&self, chip: &Chip, shader: &wgpu::ShaderModule) -> RenderPipeline {
        let reads: Vec<_> = self.reads.iter().map(|layout| Some(*layout)).collect();
        let layout = chip.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            bind_group_layouts: &reads,
            ..Default::default()
        });
        let buffers = self.corners.clone().map(|corners| [Some(corners), Some(InstanceVertex::LAYOUT)]);
        chip.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(self.entries[1]),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some(self.entries[0]),
                compilation_options: Default::default(),
                buffers: buffers.as_ref().map_or(&[], |buffers| buffers),
            },
            primitive: Default::default(),
            depth_stencil: self.has_depth.then(|| wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: self.samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some(self.entries[1]),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: self.blend,
                    write_mask: self.writes,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

/// What a way of drawing reads, in the order of its layout.
pub fn group(chip: &Chip, layout: &BindGroupLayout, resources: Vec<BindingResource<'_>>) -> BindGroup {
    let entries: Vec<_> =
        (0..).zip(resources).map(|(binding, resource)| wgpu::BindGroupEntry { binding, resource }).collect();
    chip.device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
}

/// Reads pictures only.
pub fn pictures<const N: usize>(chip: &Chip, layout: &BindGroupLayout, views: [&TextureView; N]) -> BindGroup {
    group(chip, layout, views.map(BindingResource::TextureView).into())
}
