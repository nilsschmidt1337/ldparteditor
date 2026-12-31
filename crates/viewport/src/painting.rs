//! How a picture is put together, from the front to the back.
//!
//! 1. A *sheet* is made: which surface is nearest at each pixel, with its exact depth and its tilt.
//! 2. Strokes that no surface of the sheet hides are drawn. They ask for their own axis and not for each of their
//!    pixels, so that a surface never cuts a stroke that lies on it.
//! 3. If the sheet has transparent surfaces, their colours come below that, and it begins again with what is behind
//!    them. So every order is right, also of surfaces that go through each other.
//! 4. Solid surfaces and patterns come last.
//!
//! Everything is put below what is there already, which gives the same colours as the other way around.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use mesh::{Bounds, Matrix, Placement};
use wgpu::{
    BindGroup, BindingResource, BufferUsages, Color, CommandEncoder, IndexFormat, LoadOp, Operations, RenderPass,
    StoreOp, TextureFormat, TextureUsages, TextureView,
};

use crate::Shot;
use crate::gpu::{Chip, InstanceVertex, Stock, Uploaded, address, corner_indices};
use crate::pipelines::{DEPTH, Pipelines, SAMPLES, SHEET, group, pictures};
use crate::scene::{FaceMode, Instance, Layer, Mark, Model, View};
use crate::surface::Image;
use crate::values::{DecalValues, FrameValues, PatternValues, StyleValues, Uniforms};

/// How much of what is behind transparent surfaces may be missing.
const REST: f32 = 1.0 / 64.0;
/// The most transparent surfaces behind each other. Less than [`REST`] is missing up to an opacity of 0.3, as nearly all
/// colours have; behind more surfaces that are paler, only solid ones are seen.
const MOST_CLEAR: usize = 12;
/// How much of the picture strokes may cover. If there are more, they get thinner.
const CROWDED: f64 = 0.33;
/// The angle between the two eyes, in degrees.
const EYES_APART: f64 = 2.5;
const EMPTY: LoadOp<Color> = LoadOp::Clear(Color::TRANSPARENT);

/// Whatever is needed for every picture.
pub struct Drawing {
    pipelines: Pipelines,
    format: TextureFormat,
    corners: wgpu::Buffer,
    corner_room: u32,
    models: Stock<Model, Uploaded>,
    images: Stock<Image, TextureView>,
    sampler: wgpu::Sampler,
    /// Has no colour.
    blank: TextureView,
    /// The sheet of nothing, right before the eye.
    eye: TextureView,
    canvas: Option<Canvas>,
}

/// The pictures that are drawn into before the result is put together.
struct Canvas {
    size: [u32; 2],
    colour: TextureView,
    depth: TextureView,
    sheet_depth: TextureView,
    /// Solid surfaces, and all that is put together so far.
    solid: Target,
    result: Target,
    /// The last two sheets, by turns.
    sheets: [TextureView; 2],
    /// Transparent surfaces, if there were any so far.
    clear: Option<Target>,
}

/// A picture that is needed for the result.
struct Target {
    view: TextureView,
    read: BindGroup,
}

/// Neighbouring instances that can be drawn at once.
struct Batch<'a> {
    first: &'a Instance,
    model: Arc<Uploaded>,
    instances: Range<u32>,
    decal: Decal,
    /// The lowest opacity that any of the surfaces has.
    opacity: u8,
    /// The box around all of it, unless that is empty.
    bounds: Option<Bounds>,
    lengths: Lengths,
}

/// How long the strokes of each layer are together, and how many dots it has.
type Lengths = [(f64, f64); Layer::COUNT];

/// Which picture is on something: the place of its values, and what it reads.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Decal {
    values: usize,
    images: Images,
}

/// The addresses of a picture and of what says how it shines.
type Images = [Option<usize>; 2];

/// All instances on their way to the graphics chip.
struct Load<'a> {
    batches: Vec<Batch<'a>>,
    rows: Vec<InstanceVertex>,
    decals: Vec<DecalValues>,
    images: HashMap<Images, [TextureView; 2]>,
}

/// A view on its way into the picture, for one eye or both.
struct Seen<'a> {
    view: &'a View,
    /// The places of what it shows in the list of batches.
    batches: Vec<usize>,
    /// Its place among all frames.
    frame: usize,
    /// The place of its first style.
    styles: usize,
    /// The places of its patterns, and whether they are before everything.
    patterns: Vec<(usize, bool)>,
    /// Left side, top, width and height in whole pixels.
    area: [u32; 4],
    /// How it comes into the picture, see [`Pipelines::shown`].
    way: usize,
}

/// All that has to be sent for a picture, and how to choose from it.
struct Work<'a> {
    /// The width and the height of the picture.
    size: [u32; 2],
    batches: Vec<Batch<'a>>,
    /// What is put together at once: everything, and then what the other eye sees at the same places.
    rounds: [Vec<Seen<'a>>; 2],
    instances: wgpu::Buffer,
    frames: BindGroup,
    styles: BindGroup,
    patterns: BindGroup,
    decals: HashMap<Images, BindGroup>,
}

impl Drawing {
    pub fn new(chip: &Chip, format: TextureFormat) -> Self {
        let sampler = chip.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
        let eye = chip.texture([1, 1], [1, 1], SHEET, usage);
        chip.fill(eye.as_image_copy(), [1, 1], bytemuck::cast_slice(&[f32::MIN_POSITIVE, 0.0]));
        let corner_room = 1024;
        Self {
            pipelines: Pipelines::new(chip, format),
            format,
            corners: corner_buffer(chip, corner_room),
            corner_room,
            models: Stock::default(),
            images: Stock::default(),
            sampler,
            blank: chip.canvas([1, 1], 1, TextureFormat::Rgba8Unorm).create_view(&Default::default()),
            eye: eye.create_view(&Default::default()),
            canvas: None,
        }
    }

    pub fn draw(&mut self, chip: &Chip, target: &wgpu::Texture, shots: &[Shot<'_>]) {
        let size = [target.width(), target.height()];
        let work = self.prepare(chip, shots, size);
        let format = self.format;
        let canvas = match self.canvas.take().filter(|canvas| canvas.size == size) {
            Some(canvas) => self.canvas.insert(canvas),
            None => self.canvas.insert(Canvas::new(chip, &self.pipelines, format, size)),
        };
        if canvas.clear.is_none() && work.rounds.iter().any(|round| work.turns(round) > 0) {
            canvas.clear = Some(Target::new(chip, &self.pipelines, format, size));
        }
        let Some(canvas) = &self.canvas else { return };
        let target = target.create_view(&Default::default());
        let mut commands = chip.device.create_command_encoder(&Default::default());
        for (round, load) in work.rounds.iter().zip([EMPTY, LoadOp::Load]) {
            if load == EMPTY || !round.is_empty() {
                self.put_together(chip, &mut commands, canvas, &work, round);
                self.show(&mut begin(&mut commands, &target, None, None, load), canvas, round);
            }
        }
        chip.queue.submit([commands.finish()]);
    }

    /// Sends everything that is new, and the values for this picture.
    fn prepare<'a>(&mut self, chip: &Chip, shots: &[Shot<'a>], size: [u32; 2]) -> Work<'a> {
        self.models.sweep();
        self.images.sweep();
        let mut load = Load {
            batches: Vec::new(),
            rows: Vec::new(),
            decals: vec![DecalValues::default()],
            images: HashMap::from([([None; 2], [&self.blank; 2].map(TextureView::clone))]),
        };
        let mut scenes: Vec<(&crate::Scene, Range<usize>)> = Vec::new();
        let (mut frames, mut styles, mut patterns) = (Vec::new(), Vec::new(), Vec::new());
        let mut rounds = [Vec::new(), Vec::new()];
        for Shot { scene, view } in shots {
            let known = scenes.iter().find(|(known, _)| std::ptr::eq(*known, *scene)).map(|(_, batches)| batches);
            let shared = known.cloned().unwrap_or_else(|| {
                let batches = self.load(chip, &scene.instances, &mut load);
                scenes.push((scene, batches.clone()));
                batches
            });
            let own = self.load(chip, &view.own, &mut load);
            let Some(area) = visible(view, size) else { continue };
            let batches: Vec<_> = shared.chain(own).filter(|at| view.shows(load.batches[*at].first)).collect();
            let shown = || batches.iter().map(|at| &load.batches[*at]);
            let bounds = shown().filter_map(|batch| batch.bounds).reduce(Bounds::joined);
            let mut lengths = Lengths::default();
            shown().for_each(|batch| add(&mut lengths, batch.lengths));
            let eyes: &[(usize, usize, f64)] =
                if view.look.stereo { &[(0, 1, -0.5), (1, 2, 0.5)] } else { &[(0, 0, 0.0)] };
            for (round, way, aside) in eyes {
                let camera = view.frame.camera.orbited(EYES_APART * aside, 0.0);
                let first = styles.len();
                styles.extend(view.look.strokes.iter().map(|style| {
                    let most = bounds
                        .map_or(f32::INFINITY, |bounds| widest(lengths[style.layer as usize], bounds, camera.scale));
                    StyleValues::new(style, view.look.density, most)
                }));
                let frame = crate::Frame { camera, ..view.frame };
                let shown = view.look.patterns.iter().filter_map(|pattern| {
                    patterns.push(PatternValues::new(pattern, view.look.density, frame)?);
                    Some((patterns.len() - 1, pattern.is_before))
                });
                let patterns = shown.collect();
                let (batches, frame) = (batches.clone(), frames.len());
                frames.push(FrameValues::new(view, camera, bounds));
                rounds[*round].push(Seen { view, batches, frame, styles: first, patterns, area, way: *way });
            }
        }
        let (frames, styles) = (Uniforms::new(chip, &frames), Uniforms::new(chip, &styles));
        let (patterns, decals) = (Uniforms::new(chip, &patterns), Uniforms::new(chip, &load.decals));
        let layouts = &self.pipelines;
        let groups = load.images.into_iter().map(|(images, [picture, gloss])| {
            let [picture, gloss] = [&picture, &gloss].map(BindingResource::TextureView);
            let resources = vec![decals.resource(), picture, gloss, BindingResource::Sampler(&self.sampler)];
            (images, group(chip, &layouts.decal, resources))
        });
        Work {
            size,
            instances: chip.filled(bytemuck::cast_slice(&load.rows), BufferUsages::VERTEX),
            frames: group(chip, &layouts.frame, vec![frames.resource()]),
            styles: group(chip, &layouts.style, vec![styles.resource()]),
            patterns: group(chip, &layouts.pattern, vec![patterns.resource()]),
            decals: groups.collect(),
            batches: load.batches,
            rounds,
        }
    }

    /// Sends the new models and images of some instances and puts those together that can be drawn at once.
    fn load<'a>(&mut self, chip: &Chip, instances: &'a [Instance], load: &mut Load<'a>) -> Range<usize> {
        let mut order = Vec::with_capacity(instances.len());
        for instance in instances {
            let model = self.models.of(&instance.model, |model| Uploaded::new(chip, model));
            if model.largest() > self.corner_room {
                self.corner_room = model.largest().next_power_of_two();
                self.corners = corner_buffer(chip, self.corner_room);
            }
            let decal = instance.decal.as_ref().map_or(Decal { values: 0, images: [None; 2] }, |(decal, placement)| {
                load.decals.push(DecalValues::new(decal, placement));
                let images = [Some(address(&decal.picture)), decal.gloss.as_ref().map(address)];
                load.images.entry(images).or_insert_with(|| {
                    let mut view = |image| TextureView::clone(&self.images.of(image, |image| chip.image(image)));
                    [view(&decal.picture), decal.gloss.as_ref().map_or_else(|| self.blank.clone(), view)]
                });
                Decal { values: load.decals.len() - 1, images }
            });
            order.push((address(&instance.model), decal, instance, model));
        }
        order.sort_by_key(|(address, decal, instance, _)| (*address, *decal, instance.mark as u8));
        let start = load.batches.len();
        for together in order.chunk_by(|a, b| (a.0, a.1, a.2.mark, a.2.occasion) == (b.0, b.1, b.2.mark, b.2.occasion))
        {
            let (_, decal, first, model) = &together[0];
            let from = load.rows.len() as u32;
            let (mut opacity, mut bounds, mut lengths) = (u8::MAX, None, Lengths::default());
            for (_, _, instance, _) in together {
                load.rows.push(InstanceVertex::from(*instance));
                let placement: Placement = instance.placement.to();
                opacity = opacity.min(model.opacity(instance));
                let own = model.bounds.map(|own| own.to().placed(&placement));
                bounds = bounds.into_iter().chain(own).reduce(Bounds::joined);
                let size = mean_scale(placement.matrix);
                add(&mut lengths, model.lengths.map(|(length, dots)| (f64::from(length) * size, dots.into())));
            }
            let instances = from..load.rows.len() as u32;
            load.batches.push(Batch {
                first,
                model: model.clone(),
                instances,
                decal: *decal,
                opacity,
                bounds,
                lengths,
            });
        }
        start..load.batches.len()
    }

    /// Draws some views, see the top of this file.
    fn put_together(
        &self,
        chip: &Chip,
        commands: &mut CommandEncoder,
        canvas: &Canvas,
        work: &Work<'_>,
        round: &[Seen<'_>],
    ) {
        let ways = &self.pipelines;
        let turns = work.turns(round);
        for turn in 0..=turns {
            let is_last = turn == turns;
            let near = if turn == 0 { &self.eye } else { &canvas.sheets[(turn + 1) % 2] };
            let far = &canvas.sheets[turn % 2];
            let before = pictures(chip, &ways.sheets, [near, &self.eye]);
            let around = pictures(chip, &ways.sheets, [near, far]);

            let mut pass = begin(commands, far, None, Some(&canvas.sheet_depth), EMPTY);
            self.faces(&mut pass, work, round, &before, &ways.solid_sheet, false);
            let part = match &canvas.clear {
                Some(clear) if !is_last => {
                    self.faces(&mut pass, work, round, &before, &ways.clear_sheet, true);
                    clear
                }
                _ => &canvas.solid,
            };
            drop(pass);
            let mut pass = begin(commands, &canvas.colour, Some(&part.view), Some(&canvas.depth), EMPTY);
            if is_last {
                self.faces(&mut pass, work, round, &before, &ways.solid, false);
            } else {
                self.faces(&mut pass, work, round, &before, &ways.hiding, false);
                self.faces(&mut pass, work, round, &before, &ways.clear, true);
            }
            drop(pass);

            let load = if turn == 0 { EMPTY } else { LoadOp::Load };
            let mut pass = begin(commands, &canvas.result.view, None, None, load);
            each(&mut pass, canvas.size, round.iter(), |pass, seen| {
                self.patterns(pass, work, seen, turn == 0, true);
                self.strokes(pass, work, seen, &around, turn == 0);
                pass.set_pipeline(&ways.below);
                pass.set_bind_group(0, &part.read, &[]);
                pass.draw(0..3, 0..1);
                self.patterns(pass, work, seen, is_last, false);
            });
        }
    }

    /// Draws all surfaces in some way, or only those batches with transparent ones.
    fn faces(
        &self,
        pass: &mut RenderPass<'_>,
        work: &Work<'_>,
        round: &[Seen<'_>],
        sheets: &BindGroup,
        way: &wgpu::RenderPipeline,
        only_clear: bool,
    ) {
        pass.set_pipeline(way);
        pass.set_index_buffer(self.corners.slice(..), IndexFormat::Uint32);
        pass.set_vertex_buffer(1, work.instances.slice(..));
        pass.set_bind_group(2, sheets, &[]);
        let round = round.iter().filter(|seen| seen.view.look.faces != FaceMode::Hidden);
        each(pass, work.size, round, |pass, seen| {
            pass.set_bind_group(0, &work.frames, &[Uniforms::<FrameValues>::offset(seen.frame)]);
            for batch in work.seen_by(seen).filter(|batch| !only_clear || batch.opacity < u8::MAX) {
                let Some(faces) = &batch.model.faces else { continue };
                pass.set_bind_group(
                    1,
                    &work.decals[&batch.decal.images],
                    &[Uniforms::<DecalValues>::offset(batch.decal.values)],
                );
                pass.set_vertex_buffer(0, batch.model.buffer.slice(faces.place.clone()));
                pass.draw_indexed(0..faces.count * 6, 0, batch.instances.clone());
            }
        });
    }

    fn strokes(&self, pass: &mut RenderPass<'_>, work: &Work<'_>, seen: &Seen<'_>, sheets: &BindGroup, is_first: bool) {
        pass.set_index_buffer(self.corners.slice(..), IndexFormat::Uint32);
        pass.set_vertex_buffer(1, work.instances.slice(..));
        pass.set_bind_group(0, &work.frames, &[Uniforms::<FrameValues>::offset(seen.frame)]);
        pass.set_bind_group(2, sheets, &[]);
        // The highest layer is the one in front. What is also seen behind surfaces is always in front of them.
        let styles = seen.view.look.strokes.iter().enumerate().rev();
        for (at, style) in styles.filter(|(_, style)| (is_first || style.covered == 0.0) && style.width > 0.0) {
            pass.set_bind_group(1, &work.styles, &[Uniforms::<StyleValues>::offset(seen.styles + at)]);
            for batch in work.seen_by(seen).filter(|batch| !style.is_outline || batch.first.mark == Mark::Held) {
                let Some(strokes) = &batch.model.strokes[style.layer as usize] else { continue };
                pass.set_pipeline(&self.pipelines.strokes[usize::from(strokes.has_controls)]);
                pass.set_vertex_buffer(0, batch.model.buffer.slice(strokes.place.clone()));
                pass.draw_indexed(0..strokes.count * 6, 0, batch.instances.clone());
            }
        }
    }

    fn patterns(&self, pass: &mut RenderPass<'_>, work: &Work<'_>, seen: &Seen<'_>, is_turn: bool, is_before: bool) {
        for (at, _) in seen.patterns.iter().filter(|(_, before)| is_turn && *before == is_before) {
            pass.set_pipeline(&self.pipelines.patterns);
            pass.set_bind_group(0, &work.patterns, &[Uniforms::<PatternValues>::offset(*at)]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Brings the result to where it is wanted.
    fn show(&self, pass: &mut RenderPass<'_>, canvas: &Canvas, round: &[Seen<'_>]) {
        each(pass, canvas.size, round.iter(), |pass, seen| {
            pass.set_pipeline(&self.pipelines.shown[seen.way]);
            pass.set_bind_group(0, &canvas.result.read, &[]);
            pass.draw(0..3, 0..1);
        });
    }
}

impl<'a> Work<'a> {
    fn seen_by(&self, seen: &Seen<'_>) -> impl Iterator<Item = &Batch<'a>> {
        seen.batches.iter().map(|at| &self.batches[*at])
    }

    /// How often it has to begin again behind transparent surfaces.
    fn turns(&self, round: &[Seen<'_>]) -> usize {
        let has_faces = |seen: &&Seen<'_>| seen.view.look.faces != FaceMode::Hidden;
        let turns = round.iter().filter(has_faces).map(|seen| {
            let clear = self.seen_by(seen).filter(|batch| batch.opacity < u8::MAX);
            let (lowest, surfaces) = clear.fold((u8::MAX, 0), |(lowest, surfaces), batch| {
                (batch.opacity.min(lowest), surfaces + batch.first.model.faces.len() * batch.instances.len())
            });
            let left = 1.0 - f32::from(lowest.max(1)) / 255.0;
            ((REST.ln() / left.ln()).ceil() as usize).clamp(1, MOST_CLEAR).min(surfaces)
        });
        turns.max().unwrap_or(0)
    }
}

/// Draws some views, each into its own place in a picture of this size.
fn each<'s, 'v: 's>(
    pass: &mut RenderPass<'_>,
    [width, height]: [u32; 2],
    views: impl Iterator<Item = &'s Seen<'v>>,
    mut draw: impl FnMut(&mut RenderPass<'_>, &'s Seen<'v>),
) {
    for seen in views {
        let area = seen.view.frame.area;
        pass.set_viewport(area.x as f32, area.y as f32, area.width as f32, area.height as f32, 0.0, 1.0);
        let [x, y, width, height] = seen.area;
        pass.set_scissor_rect(x, y, width, height);
        draw(pass, seen);
    }
    // On WebGL2, wgpu copies only what is inside the last rectangle when it finishes a picture.
    pass.set_scissor_rect(0, 0, width, height);
}

fn add(sum: &mut Lengths, more: Lengths) {
    for ((length, dots), (more_length, more_dots)) in sum.iter_mut().zip(more) {
        *length += more_length;
        *dots += more_dots;
    }
}

/// The largest width with which strokes in a box leave the surfaces between them to be seen, by how large each of them
/// is in the picture. It is the same from every side, so that nothing gets paler while somebody only looks around.
fn widest((length, dots): (f64, f64), bounds: Bounds, scale: f64) -> f32 {
    let [x, y, z] = bounds.size().0;
    let room = CROWDED * (y * z).max(x * z).max(x * y) * scale * scale;
    // Where there is no room at all, there is nothing to be seen but strokes.
    if room <= 0.0 {
        return f32::INFINITY;
    }
    (room / (length * scale)).min((room / dots).sqrt()) as f32
}

/// How much larger things become on the whole.
fn mean_scale(matrix: Matrix) -> f64 {
    (matrix.0.iter().map(|row| row.dot(*row)).sum::<f64>() / 3.0).sqrt()
}

fn corner_buffer(chip: &Chip, count: u32) -> wgpu::Buffer {
    chip.filled(bytemuck::cast_slice(&corner_indices(count)), BufferUsages::INDEX)
}

fn begin<'a>(
    commands: &'a mut CommandEncoder,
    target: &TextureView,
    resolved: Option<&TextureView>,
    depth: Option<&TextureView>,
    load: LoadOp<Color>,
) -> RenderPass<'a> {
    let store = if resolved.is_some() { StoreOp::Discard } else { StoreOp::Store };
    commands.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: resolved,
            ops: Operations { load, store },
        })],
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(Operations { load: LoadOp::Clear(1.0), store: StoreOp::Discard }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

/// The part of a view that lies inside a picture of this size, in whole pixels.
fn visible(view: &View, size: [u32; 2]) -> Option<[u32; 4]> {
    let area = view.frame.area;
    let clamp = |value: f64, most: u32| (value.round().max(0.0) as u32).min(most);
    let (left, right) = (clamp(area.x, size[0]), clamp(area.x + area.width, size[0]));
    let (top, bottom) = (clamp(area.y, size[1]), clamp(area.y + area.height, size[1]));
    (left < right && top < bottom).then(|| [left, top, right - left, bottom - top])
}

impl Canvas {
    fn new(chip: &Chip, pipelines: &Pipelines, colour: TextureFormat, size: [u32; 2]) -> Self {
        let layer = |samples, format| chip.canvas(size, samples, format).create_view(&Default::default());
        Self {
            size,
            colour: layer(SAMPLES, colour),
            depth: layer(SAMPLES, DEPTH),
            sheet_depth: layer(1, DEPTH),
            solid: Target::new(chip, pipelines, colour, size),
            result: Target::new(chip, pipelines, colour, size),
            sheets: [layer(1, SHEET), layer(1, SHEET)],
            clear: None,
        }
    }
}

impl Target {
    fn new(chip: &Chip, pipelines: &Pipelines, format: TextureFormat, size: [u32; 2]) -> Self {
        let view = chip.canvas(size, 1, format).create_view(&Default::default());
        Self { read: pictures(chip, &pipelines.picture, [&view]), view }
    }
}
