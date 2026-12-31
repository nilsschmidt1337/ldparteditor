use std::fmt;
use std::sync::{Arc, Mutex};

use futures_channel::oneshot;
use thiserror::Error;
use wgpu::{BufferUsages, CurrentSurfaceTexture, TextureFormat, TextureUsages};

use crate::gpu::Chip;
use crate::painting::Drawing;
use crate::{Scene, View};

/// Why no graphics are available.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum SetupError {
    /// The browser or machine offers no graphics chip that can be used.
    #[error("no graphics chip can be used: {0}")]
    NoAdapter(String),
    /// There is one, but it refused to work.
    #[error("the graphics chip refused to work: {0}")]
    NoDevice(String),
    /// It can't draw into this place of the screen.
    #[error("can't draw into this place of the screen: {0}")]
    NoSurface(String),
}

/// A place on the screen to draw into.
pub struct Screen {
    surface: wgpu::Surface<'static>,
    settings: wgpu::SurfaceConfiguration,
    is_ready: bool,
}

/// A finished picture: rows from the top, four bytes per pixel, colours multiplied with their opacity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// Red, green, blue and opacity of all pixels.
    pub pixels: Vec<u8>,
}

impl Picture {
    /// The pixels with colours that are independent of their opacity, as picture files have them.
    pub fn straight(&self) -> impl Iterator<Item = u8> {
        self.pixels.as_chunks::<4>().0.iter().flat_map(|[colours @ .., opacity]| {
            let straight = |colour: u8| (u32::from(colour) * 255 / u32::from(*opacity).max(1)).min(255) as u8;
            let [red, green, blue] = colours.map(straight);
            [red, green, blue, *opacity]
        })
    }
}

/// Answers once the graphics chip has gone away, so that a new [`Renderer`] is needed. With WebGL only the canvas tells
/// that, by its events.
pub type Lost = oneshot::Receiver<()>;

/// A view and the scene that it shows.
#[derive(Clone, Copy, Debug)]
pub struct Shot<'a> {
    /// What there is to see. Shots of the same one share its content.
    pub scene: &'a Scene,
    /// How it is seen, and in which place of the picture.
    pub view: &'a View,
}

/// Draws scenes. It keeps every [`Model`](crate::Model) and [`Image`](crate::Image) on the graphics chip as long as
/// somebody holds it.
pub struct Renderer {
    chip: Chip,
    format: TextureFormat,
    drawing: Drawing,
}

impl Renderer {
    /// Gets a graphics chip ready to make pictures that are not shown on the screen.
    pub async fn new() -> Result<Self, SetupError> {
        Self::on(&adapter(&instance().await, None).await?, TextureFormat::Rgba8Unorm)
            .await
            .map(|(renderer, _)| renderer)
    }

    /// Gets a graphics chip ready to draw into a place of the screen, for example a canvas of a page.
    pub async fn for_screen(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
    ) -> Result<(Self, Screen, Lost), SetupError> {
        let instance = instance().await;
        let no_surface = |error: &dyn fmt::Display| SetupError::NoSurface(error.to_string());
        let surface = instance.create_surface(target).map_err(|error| no_surface(&error))?;
        let adapter = adapter(&instance, Some(&surface)).await?;
        let mut settings =
            surface.get_default_config(&adapter, 1, 1).ok_or_else(|| no_surface(&"no picture format fits"))?;
        let abilities = surface.get_capabilities(&adapter);
        // Colours are mixed as they are written in files, as every other part editor does.
        settings.format = settings.format.remove_srgb_suffix();
        if abilities.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            settings.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        }
        let (renderer, lost) = Self::on(&adapter, settings.format).await?;
        Ok((renderer, Screen { surface, settings, is_ready: false }, lost))
    }

    async fn on(adapter: &wgpu::Adapter, format: TextureFormat) -> Result<(Self, Lost), SetupError> {
        let info = adapter.get_info();
        tracing::debug!(name = info.name, backend = %info.backend, ?format, "using graphics chip");
        let most = adapter.limits();
        let limits = wgpu::Limits {
            max_buffer_size: most.max_buffer_size,
            ..wgpu::Limits::downlevel_webgl2_defaults().using_resolution(most)
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })
            .await
            .map_err(|error| SetupError::NoDevice(error.to_string()))?;
        let (lose, lost) = oneshot::channel();
        let lose = Mutex::new(Some(lose));
        device.set_device_lost_callback(move |reason, message| {
            tracing::debug!(?reason, message, "lost the graphics chip");
            if let Some(lose) = lose.lock().ok().and_then(|mut lose| lose.take()) {
                // Nobody may be waiting for it.
                let _ = lose.send(());
            }
        });

        // Something that is too large is missing in the picture. Without this, everything would end.
        device.on_uncaptured_error(Arc::new(|error| tracing::error!(%error, "something can't be drawn")));

        let chip = Chip { device, queue };
        let drawing = Drawing::new(&chip, format);
        Ok((Self { chip, format, drawing }, lost))
    }

    /// Draws some shots into a place of the screen with this size in pixels. Whatever no view covers stays
    /// transparent. Returns whether it is shown; if not, the place was not ready and the next try will do.
    pub fn show(&mut self, screen: &mut Screen, [width, height]: [u32; 2], shots: &[Shot<'_>]) -> bool {
        let most = self.chip.device.limits().max_texture_dimension_2d;
        let (width, height) = (width.clamp(1, most), height.clamp(1, most));
        if !screen.is_ready || [screen.settings.width, screen.settings.height] != [width, height] {
            (screen.settings.width, screen.settings.height) = (width, height);
            screen.surface.configure(&self.chip.device, &screen.settings);
            screen.is_ready = true;
        }
        let texture = match screen.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(texture) => texture,
            CurrentSurfaceTexture::Suboptimal(texture) => {
                screen.is_ready = false;
                texture
            }
            missing => {
                tracing::debug!(?missing, "the screen is not ready");
                screen.is_ready = false;
                return false;
            }
        };
        self.drawing.draw(&self.chip, &texture.texture, shots);
        self.chip.queue.present(texture);
        true
    }

    /// Makes a picture of this size in pixels without showing it. It is drawn at once, only reading it takes a while:
    /// on a page with WebGL2 until something else was drawn after it. Nothing comes back if the size is zero or too large for the graphics chip, or if that went away meanwhile.
    pub fn picture(&mut self, size: [u32; 2], shots: &[Shot<'_>]) -> impl Future<Output = Option<Picture>> + use<> {
        let drawn = self.drawn(size, shots);
        let (device, format) = (self.chip.device.clone(), self.format);
        async move {
            let (buffer, row) = drawn?;
            read(&device, &buffer, format, size, row).await
        }
    }

    /// Draws a picture into a buffer that can be read, and tells how many bytes a row of it has there.
    fn drawn(&mut self, [width, height]: [u32; 2], shots: &[Shot<'_>]) -> Option<(wgpu::Buffer, u32)> {
        if width.min(height) == 0 || width.max(height) > self.chip.device.limits().max_texture_dimension_2d {
            return None;
        }
        let usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC;
        let texture = self.chip.texture([width, height], [1, 1], self.format, usage);
        self.drawing.draw(&self.chip, &texture, shots);

        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.chip.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row) * u64::from(height),
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut commands = self.chip.device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
        commands.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout },
            texture.size(),
        );
        self.chip.queue.submit([commands.finish()]);
        Some((buffer, row))
    }
}

/// Reads a picture from a buffer as soon as the graphics chip is done with it.
async fn read(
    device: &wgpu::Device,
    buffer: &wgpu::Buffer,
    format: TextureFormat,
    [width, height]: [u32; 2],
    row: u32,
) -> Option<Picture> {
    let (done, ready) = oneshot::channel();
    buffer.map_async(wgpu::MapMode::Read, .., move |result| {
        // Whoever waited may have left.
        let _ = done.send(result);
    });
    // A page must not block. WebGPU tells by itself there, and WebGL2 when something else is drawn.
    let wait = if cfg!(target_arch = "wasm32") { wgpu::PollType::Poll } else { wgpu::PollType::wait_indefinitely() };
    device.poll(wait).ok()?;
    ready.await.ok()?.ok()?;
    let bytes = buffer.get_mapped_range(..).ok()?;
    let mut pixels: Vec<u8> =
        bytes.chunks_exact(row as usize).flat_map(|line| &line[..width as usize * 4]).copied().collect();
    if format == TextureFormat::Bgra8Unorm {
        pixels.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    }
    Some(Picture { width, height, pixels })
}

async fn instance() -> wgpu::Instance {
    wgpu::util::new_instance_with_webgpu_detection(wgpu::InstanceDescriptor::new_without_display_handle()).await
}

async fn adapter(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'static>>,
) -> Result<wgpu::Adapter, SetupError> {
    let wishes = wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: surface,
        ..Default::default()
    };
    instance.request_adapter(&wishes).await.map_err(|error| SetupError::NoAdapter(error.to_string()))
}
