struct Frame {
    // Where right, up and away point, with the middle of the view in w. Scaled to half its size, and to a depth of 1.
    right: vec4f,
    up: vec4f,
    away: vec4f,
    // The top left corner of the view and half its size, in pixels.
    corner: vec2f,
    half_size: vec2f,
    mode: u32,
    flags: u32,
    // How many pixels a depth of 1 is.
    depth: f32,
    // How many directions there are in `seen_from`.
    seen: u32,
    front: vec4f,
    back: vec4f,
    unknown: vec4f,
    // Without opacity nothing is marked.
    held: vec4f,
    preview: vec4f,
    // From above, from the side, and where something shines.
    lights: array<vec4f, 3>,
    bends: vec4f,
    seen_from: array<vec4f, 96>,
}

@group(0) @binding(0) var<uniform> frame: Frame;

// The nearest surface at each pixel, before and behind which something is drawn: its depth, and how it tilts.
// Depth 0 is nothing. The texture for "right before the eye" has one pixel only.
@group(2) @binding(0) var near_sheet: texture_2d<u32>;
@group(2) @binding(1) var far_sheet: texture_2d<u32>;

const LIT = 1u;
const SMOOTH = 2u;

const EDGE_INK = 1u;
const MAIN_INK = 2u;
const KNOWN = 4u;
const CLIPPED = 8u;
const MARKED = 16u;
const INVERTED = 32u;
const FAR_END = 64u;
const OTHER_SIDE = 128u;
const CONDITIONAL = 256u;
const PREVIEW = 512u;

// Depths that differ less are the same, whatever the scale.
const SAME_DEPTH = 2e-6;
// Nearer than every surface.
const EYE = 0.001;

struct Instance {
    @location(8) x: vec4f,
    @location(9) y: vec4f,
    @location(10) z: vec4f,
    @location(11) main: vec4f,
    @location(12) edge: vec4f,
    // Flags, and the start of random colours.
    @location(13) flags: vec2u,
    @location(14) finish: vec2u,
}

fn placed(instance: Instance, point: vec3f) -> vec3f {
    let p = vec4f(point, 1.0);
    return vec3f(dot(instance.x, p), dot(instance.y, p), dot(instance.z, p));
}

fn projected(point: vec3f) -> vec3f {
    let p = vec4f(point, 1.0);
    return vec3f(dot(frame.right, p), dot(frame.up, p), dot(frame.away, p));
}

fn ink(flags: u32, own: vec4f, instance: Instance) -> vec4f {
    if (flags & MAIN_INK) != 0u { return instance.main; }
    if (flags & EDGE_INK) != 0u { return instance.edge; }
    return own;
}

fn scattered(seed: u32) -> u32 {
    var value = (seed ^ (seed >> 16u)) * 0x45d9f3bu;
    value = (value ^ (value >> 16u)) * 0x45d9f3bu;
    return value ^ (value >> 16u);
}

// A colour that is easy to tell from others. The same seed gives the same one.
fn random_colour(seed: u32) -> vec3f {
    let hue = f32(scattered(seed) % 360u) / 60.0;
    let k = (vec3f(5.0, 3.0, 1.0) + hue) % 6.0;
    return 0.78 - 0.42 * clamp(min(k, 4.0 - k), vec3f(0.0), vec3f(1.0));
}

fn random_shape(seed: u32, instance: Instance) -> vec3f { return random_colour(scattered(seed) ^ instance.flags.y); }

fn random_instance(seed: u32, instance: Instance) -> vec3f {
    if instance.flags.y != 0u { return random_colour(instance.flags.y); }
    return random_shape(seed, instance);
}

// A tilt is how many pixels deeper the next pixel is. Steep ones need no precision.
fn packed_tilt(tilt: vec2f) -> u32 { return pack2x16snorm(tilt / (1.0 + abs(tilt))); }

fn unpacked_tilt(value: u32) -> vec2f {
    let part = unpack2x16snorm(value);
    return part / max(1.0 - abs(part), vec2f(1e-4));
}

fn sheet_at(sheet: texture_2d<u32>, pixel: vec2i) -> vec2u {
    return textureLoad(sheet, min(pixel, vec2i(textureDimensions(sheet)) - 1), 0).xy;
}
