//! Draws a [`Scene`], finds what is under a point of the screen, and arranges and steers the views.
//!
//! It knows nothing of part files: whoever fills the Scene decides what is shown in which [`Layer`] and how the
//! [`Look`] draws it. [`Renderer`] needs WebGPU, WebGL2 or Vulkan; picking needs no graphics at all.

mod camera;
mod gpu;
mod layout;
mod painting;
mod pick;
mod pipelines;
mod renderer;
mod scene;
mod steering;
mod surface;
mod values;
mod viewpoint;

pub use camera::{Area, Camera, Frame};
pub use layout::{Direction, Divider, Layout, Split, ViewCount};
pub use pick::{Covering, Hit, HitKind, Trees};
pub use renderer::{Lost, Picture, Renderer, Screen, SetupError, Shot};
pub use scene::{
    Face, FaceMode, Ink, Instance, Layer, Look, Mark, Model, Occasion, Pattern, Scene, Shadow, Side, Stroke,
    StrokeColour, StrokeRule, StrokeStyle, Tag, View,
};
pub use steering::{Held, Steering, SteeringKind, USUAL_SCALE, between, border, steps_of, zoomed, zoomed_at};
pub use surface::{Decal, Finish, Grain, Image, Projection};
pub use viewpoint::Viewpoint;

/// A place of the screen that a [`Renderer`] can draw into.
pub use wgpu::SurfaceTarget;
