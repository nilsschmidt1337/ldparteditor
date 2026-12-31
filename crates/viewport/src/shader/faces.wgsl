struct Decal {
    // From the coordinates of the model to those of the picture.
    x: vec4f,
    y: vec4f,
    z: vec4f,
    // How much of the way around the picture covers, in radians.
    angles: vec2f,
    method: u32,
    flags: u32,
}

@group(1) @binding(0) var<uniform> decal: Decal;
@group(1) @binding(1) var decal_picture: texture_2d<f32>;
@group(1) @binding(2) var decal_gloss: texture_2d<f32>;
@group(1) @binding(3) var decal_sampler: sampler;

const RANDOM_SHAPES = 1u;
const RANDOM_INSTANCES = 2u;
const SIDES = 3u;
const MARKED_BACK = 4u;
const FRONT_ONLY = 5u;
const FLATNESS = 6u;
const BULGES = 7u;
const REAL = 8u;

const PLANAR = 1u;
const CYLINDRICAL = 2u;
const DECAL_MATERIAL = 1u;
// The opacity or the brightness of a second picture says how much it shines.
const DECAL_GLOSS = 2u;
const DECAL_BRIGHT_GLOSS = 4u;

const SUN = vec3f(-0.420758, 0.621119, -0.661191);

const CHROME = 1u;
const PEARL = 2u;
const RUBBER = 3u;
const MATTE = 4u;
const METAL = 5u;
const GLITTER = 6u;
const SPECKLE = 7u;

// How much of the colour of the mark is on what is held.
const TINT = 0.15;

struct FacePoint {
    @builtin(position) position: vec4f,
    @location(0) normal: vec3f,
    // Whether light uses other directions than the surface itself has. Taken inside the face: a pixel that the face
    // covers only partly would otherwise get a direction from beyond its edge, which shines on chrome.
    @location(1) @interpolate(perspective, centroid) light_normal: vec3f,
    @location(2) @interpolate(flat) colour: vec4f,
    @location(3) @interpolate(flat) flags: u32,
    // Where it is in the scene, with its depth in w.
    @location(4) place: vec4f,
    @location(5) on_picture: vec3f,
    @location(6) @interpolate(flat) finish: vec2u,
    // From 0 for blue to 1 for red.
    @location(7) heat: f32,
}

fn seen_direction(instance: Instance, normal: vec3f) -> vec3f {
    // The cofactors keep a normal at right angles to its surface, however the matrix shears, and
    // follow the direction in which its corners go around it.
    let x = instance.x.xyz;
    let y = instance.y.xyz;
    let z = instance.z.xyz;
    var world = vec3f(dot(cross(y, z), normal), dot(cross(z, x), normal), dot(cross(x, y), normal));
    if (instance.flags.x & INVERTED) != 0u { world = -world; }
    let seen = vec3f(
        dot(normalize(frame.right.xyz), world),
        dot(normalize(frame.up.xyz), world),
        dot(normalize(frame.away.xyz), world),
    );
    // Small files are used at any size, so that the length can be too small or too large for the way to a pixel.
    return seen / max(length(seen), 1e-30);
}

// How bad a bend is, from 0 to 1. Between the two limits it starts in the middle.
fn bend_heat(bend: f32) -> f32 {
    if bend >= frame.bends.y { return 1.0; }
    if bend < frame.bends.x { return 0.0; }
    let width = max(frame.bends.y - frame.bends.x, 1e-4);
    return min((bend - frame.bends.x) / width / 2.7 + 0.5, 1.0);
}

@vertex
fn face_vertex(
    @location(0) position: vec3f,
    @location(1) normal: vec3f,
    @location(2) smooth_normal: vec3f,
    @location(3) colour: vec4f,
    @location(4) flags: vec2u,
    @location(5) shape: vec2f,
    @location(6) finish: vec2u,
    instance: Instance,
) -> FacePoint {
    var out: FacePoint;
    let place = placed(instance, position);
    let at = projected(place);
    out.position = vec4f(at, 1.0);
    out.place = vec4f(place, at.z);
    out.normal = seen_direction(instance, normal);
    out.light_normal = out.normal;
    if (frame.flags & SMOOTH) != 0u { out.light_normal = seen_direction(instance, smooth_normal); }
    out.colour = ink(flags.x, colour, instance);
    if frame.mode == RANDOM_SHAPES { out.colour = vec4f(random_shape(flags.y, instance), out.colour.a); }
    if frame.mode == RANDOM_INSTANCES { out.colour = vec4f(random_instance(flags.y, instance), out.colour.a); }
    out.finish = select(finish, instance.finish, (flags.x & MAIN_INK) != 0u);
    let clipped = flags.x & instance.flags.x & CLIPPED;
    out.flags = (flags.x & (KNOWN | MAIN_INK)) | clipped | ((flags.x | instance.flags.x) & (MARKED | PREVIEW));
    out.heat = shape.y;
    if frame.mode == FLATNESS { out.heat = bend_heat(shape.x); }
    let model_point = vec4f(position, 1.0);
    out.on_picture = vec3f(dot(decal.x, model_point), dot(decal.y, model_point), dot(decal.z, model_point));
    return out;
}

fn heat_colour(heat: f32) -> vec3f {
    if heat < 0.5 { return vec3f(0.0, heat * 2.0, 1.0 - heat * 2.0); }
    return vec3f(heat * 2.0 - 1.0, 2.0 - heat * 2.0, 0.0);
}

// The picture here, with colours multiplied by their opacity, and how much it shines or -1 if it doesn't say.
struct Print {
    colour: vec4f,
    gloss: f32,
}

// `right` and `down` are how `at` changes to the next pixel. They choose the size of the picture, without a seam where
// it closes around a tube.
fn print_at(at: vec3f, right: vec3f, down: vec3f) -> Print {
    var out = Print(vec4f(0.0), -1.0);
    if decal.method == 0u || ((decal.flags & DECAL_MATERIAL) != 0u && frame.mode != REAL) { return out; }
    var uv = clamp(at.xy, vec2f(0.0), vec2f(1.0));
    var way_right = right.xy;
    var way_down = down.xy;
    if decal.method != PLANAR {
        let around = max(dot(at.xz, at.xz), 1e-12);
        let turn = vec2f(at.z, -at.x) / around / decal.angles.x;
        uv.x = 0.5 + atan2(at.x, at.z) / decal.angles.x;
        way_right.x = dot(turn, right.xz);
        way_down.x = dot(turn, down.xz);
        uv.y = 1.0 - uv.y;
        if decal.method != CYLINDRICAL {
            let size = sqrt(around + at.y * at.y);
            let height = clamp(at.y / size, -1.0, 1.0);
            uv.y = 0.5 - asin(height) / decal.angles.y;
            let rise = 1.0 / (max(sqrt(1.0 - height * height), 1e-3) * size * decal.angles.y);
            way_right.y = (right.y - height * dot(at, right) / size) * rise;
            way_down.y = (down.y - height * dot(at, down) / size) * rise;
        }
        if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { return out; }
    }
    out.colour = textureSampleGrad(decal_picture, decal_sampler, uv, way_right, way_down);
    if (decal.flags & (DECAL_GLOSS | DECAL_BRIGHT_GLOSS)) != 0u {
        let gloss = textureSampleGrad(decal_gloss, decal_sampler, uv, way_right, way_down);
        out.gloss = select(dot(gloss.rgb, vec3f(0.3, 0.59, 0.11)), gloss.a, (decal.flags & DECAL_GLOSS) != 0u);
    }
    return out;
}

// Balls of another colour that fill a part of the space and are cut by the surface: whether one is here in x, and a
// random number for it in y. `pixel` is how large a pixel is.
fn grain_at(place: vec3f, finish: vec2u, pixel: f32) -> vec2f {
    let parts = unpack4x8unorm(finish.y);
    let fraction = max(parts.y, 0.01);
    let widths = parts.zw * 16.0;
    let mean = max((widths.x + widths.y) * 0.25, 0.01);
    let room = mean * pow(4.19 / fraction, 1.0 / 3.0);
    let near = floor(place / room - 0.5);
    var found = vec2f(0.0);
    for (var corner = 0; corner < 8; corner++) {
        let cell = near + vec3f(vec3i(corner & 1, (corner >> 1) & 1, corner >> 2));
        let at = vec3u(vec3i(cell) + 32768);
        let seed = scattered(at.x ^ scattered(at.y ^ scattered(at.z)));
        let random = unpack4x8unorm(seed);
        let middle = (cell + 0.25 + 0.5 * random.xyz) * room;
        if distance(place, middle) < 0.5 * mix(widths.x, widths.y, random.w) {
            found = vec2f(1.0, fract(random.x * 7.0 + random.y * 13.0));
        }
    }
    // Grains smaller than a pixel would flicker; there only their share of the surface is seen.
    return mix(found, vec2f(fraction, 0.5), clamp(pixel / mean - 0.5, 0.0, 1.0));
}

fn material(colour: vec3f, normal: vec3f, in: FacePoint, pixel: f32, gloss: f32) -> vec3f {
    let kind = in.finish.y & 255u;
    let half_way = normalize(SUN + vec3f(0.0, 0.0, -1.0));
    let diffuse = max(dot(normal, SUN), 0.0) * frame.lights[0].rgb;
    let glance = max(dot(normal, half_way), 0.0);
    // What a mirror would show: a bright sky over a dark ground, with a soft lamp.
    let mirrored = reflect(vec3f(0.0, 0.0, 1.0), normal);
    let sky = smoothstep(-0.08, 0.12, mirrored.y) * (0.75 + 0.25 * mirrored.y);
    let beside = max(dot(normal, normalize(vec3f(0.7, 0.1, -0.5))), 0.0) * frame.lights[1].rgb;
    let light = 0.62 + 0.46 * diffuse + 0.22 * beside;
    var base = mix(colour, vec3f(1.0), 0.05) * light;
    var shine = 0.18 * pow(glance, 36.0);
    switch kind {
        case CHROME: {
            base = colour * (0.22 + 0.95 * sky);
            shine = 0.75 * pow(glance, 90.0);
        }
        case PEARL: {
            let rim = 1.0 - abs(normal.z);
            let other = mix(colour, colour.brg, 0.14) + 0.12;
            base = mix(colour * (0.82 + 0.5 * pow(glance, 5.0)), other * light, smoothstep(0.1, 0.9, rim));
            shine = 0.22 * pow(glance, 18.0);
        }
        case RUBBER: {
            base = colour * (0.72 + 0.34 * diffuse);
            shine = 0.0;
        }
        case MATTE: {
            base = colour * (0.55 + 0.55 * diffuse);
            shine = 0.3 * pow(glance, 7.0);
        }
        case METAL: {
            base = colour * (0.45 + 0.4 * diffuse + 0.35 * sky);
            shine = 0.55 * pow(glance, 28.0);
        }
        case GLITTER: {
            let grain = grain_at(in.place.xyz, in.finish, pixel);
            let spark = unpack4x8unorm(in.finish.x).rgb * (0.55 + 0.9 * grain.y);
            base = mix(base, spark, grain.x);
        }
        case SPECKLE: {
            let grain = grain_at(in.place.xyz, in.finish, pixel);
            base = mix(base, unpack4x8unorm(in.finish.x).rgb * light, grain.x);
        }
        default: {}
    }
    if gloss >= 0.0 { shine = gloss * 0.9 * pow(glance, 24.0); }
    return base + shine * frame.lights[2].rgb * mix(vec3f(1.0), colour, select(0.0, 0.4, kind == CHROME || kind == METAL));
}

fn face_colour(in: FacePoint) -> vec4f {
    let right = dpdx(in.on_picture);
    let down = dpdy(in.on_picture);
    let pixel = length(dpdx(in.place.xyz)) + length(dpdy(in.place.xyz));
    let is_front = in.normal.z < 0.0;
    // Light comes from the side of the eye.
    var normal = normalize(in.light_normal);
    if !is_front { normal = -normal; }
    let known = (in.flags & KNOWN) != 0u;
    let clipped = (in.flags & CLIPPED) != 0u;
    if frame.mode == FRONT_ONLY && !is_front && clipped && in.colour.a == 1.0 { discard; }

    var colour = in.colour.rgb;
    if frame.mode == SIDES || frame.mode == MARKED_BACK {
        // Where backs are meant to be seen, there is nothing to warn about.
        if !known { colour = frame.unknown.rgb; }
        else if clipped && !is_front { colour = frame.back.rgb; }
        else if clipped && frame.mode == SIDES { colour = frame.front.rgb; }
    }
    if frame.mode == FLATNESS || frame.mode == BULGES { colour = heat_colour(in.heat); }

    let print = print_at(in.on_picture, right, down);
    colour = colour * (1.0 - print.colour.a) + print.colour.rgb;
    var opacity = mix(in.colour.a, 1.0, print.colour.a);
    let is_material = decal.method == 0u || (decal.flags & DECAL_MATERIAL) != 0u;
    let is_lit = (frame.flags & LIT) != 0u && is_material;
    let is_marked = (in.flags & MARKED) != 0u && frame.held.a > 0.0;
    let is_preview = is_marked && (in.flags & PREVIEW) != 0u;
    if is_preview && is_material {
        var light = 1.02;
        if is_lit { light = 0.82 + 0.2 * max(dot(normal, SUN), 0.0); }
        // Before it exists, what has a colour of its own shows a little of it, such as letters on their background.
        let marked = mix(frame.preview.rgb, colour, select(0.5, 0.0, (in.flags & MAIN_INK) != 0u));
        return vec4f(marked * light, max(opacity, 0.8));
    }
    if is_lit {
        var plain = in;
        if frame.mode != REAL { plain.finish = vec2u(0u); }
        colour = material(colour, normal, plain, pixel, print.gloss);
    }
    // What is held keeps its own colour under a tint.
    if is_marked && !is_preview { colour = mix(colour, frame.held.rgb, TINT); }
    return vec4f(clamp(colour, vec3f(0.0), vec3f(1.0)), opacity);
}

fn is_clear(colour: vec4f) -> bool { return colour.a < 0.998; }

fn tilt_of(in: FacePoint) -> vec2f { return vec2f(dpdx(in.place.w), dpdy(in.place.w)) * frame.depth; }

// Whether a surface lies behind the nearest one before it that was drawn already.
fn is_next(in: FacePoint, tilt: vec2f) -> bool {
    let texel = sheet_at(near_sheet, vec2i(in.position.xy));
    if texel.x == 0u { return false; }
    let before = bitcast<f32>(texel.x);
    if before < EYE { return true; }
    // Neighbours in a bent surface meet at the border of this pixel. They are the same surface.
    let turn = abs(tilt - unpacked_tilt(texel.y));
    return in.place.w > before + (0.1 + 0.75 * (turn.x + turn.y)) / frame.depth + SAME_DEPTH;
}

@fragment
fn solid_face(in: FacePoint) -> @location(0) vec4f {
    let colour = face_colour(in);
    if is_clear(colour) { discard; }
    return vec4f(colour.rgb, 1.0);
}

@fragment
fn clear_face(in: FacePoint) -> @location(0) vec4f {
    let tilt = tilt_of(in);
    let colour = face_colour(in);
    if !is_clear(colour) || !is_next(in, tilt) { discard; }
    return vec4f(colour.rgb * colour.a, colour.a);
}

@fragment
fn solid_sheet(in: FacePoint) -> @location(0) vec2u {
    let tilt = tilt_of(in);
    if is_clear(face_colour(in)) { discard; }
    return vec2u(bitcast<u32>(in.place.w), packed_tilt(tilt));
}

@fragment
fn clear_sheet(in: FacePoint) -> @location(0) vec2u {
    let tilt = tilt_of(in);
    if !is_clear(face_colour(in)) || !is_next(in, tilt) { discard; }
    return vec2u(bitcast<u32>(in.place.w), packed_tilt(tilt));
}
