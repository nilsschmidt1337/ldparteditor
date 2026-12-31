struct Style {
    // Three for `MEMORY`, else one.
    colours: array<vec4f, 3>,
    width: f32,
    // How much is left behind surfaces.
    covered: f32,
    source: u32,
    // Whether the controls decide.
    is_ruled: u32,
}

@group(1) @binding(0) var<uniform> style: Style;

const FIXED = 1u;
const STROKE_RANDOM_SHAPES = 2u;
const STROKE_RANDOM_INSTANCES = 3u;
const MEMORY = 4u;

struct StrokePoint {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) colour: vec4f,
    // Pixels along the stroke from its near end, and across from its middle.
    @location(1) at: vec2f,
    @location(2) @interpolate(flat) length: f32,
    // Its ends in the picture: pixels and depth.
    @location(3) @interpolate(flat) start: vec3f,
    @location(4) @interpolate(flat) end: vec3f,
}

// Whether a stroke along `way` with these controls is the fold that somebody sees, who sees the controls this far
// `beside` it. `is_shown` in pick.rs does the same.
fn is_shown(beside: vec2f, way: vec3f, c: vec3f, d: vec3f) -> bool {
    // Seen from the edge of both surfaces, they only end here if they fold back.
    if all(abs(beside) < vec2f(1e-3)) { return dot(cross(way, c), cross(way, d)) >= 0.0; }
    return beside.x * beside.y >= -1e-6;
}

fn is_seen_from(direction: vec3f, way: vec3f, c: vec3f, d: vec3f) -> bool {
    let across = normalize(cross(way, direction));
    return is_shown(vec2f(dot(c, across), dot(d, across)), way, c, d);
}

@vertex
fn stroke_vertex(
    @location(0) start: vec3f,
    @location(1) end: vec3f,
    @location(2) control_a: vec3f,
    @location(3) control_b: vec3f,
    @location(4) colour: vec4f,
    @location(5) flags: vec2u,
    instance: Instance,
) -> StrokePoint {
    let start_placed = placed(instance, start);
    let end_placed = placed(instance, end);
    let in_picture = vec3f(frame.half_size.x, -frame.half_size.y, 1.0);
    let middle = vec3f(frame.corner + frame.half_size, 0.0);
    let a = projected(start_placed) * in_picture + middle;
    let b = projected(end_placed) * in_picture + middle;
    let way = b.xy - a.xy;
    let length = length(way);
    var along = vec2f(1.0, 0.0);
    if length > 1e-4 { along = way / length; }
    let across = vec2f(-along.y, along.x);

    var out: StrokePoint;
    out.colour = ink(flags.x, colour, instance);
    if style.source == FIXED { out.colour = style.colours[0]; }
    if style.source == STROKE_RANDOM_SHAPES { out.colour = vec4f(random_shape(flags.y, instance), 1.0); }
    if style.source == STROKE_RANDOM_INSTANCES { out.colour = vec4f(random_instance(flags.y, instance), 1.0); }
    if (flags.x & CONDITIONAL) != 0u {
        let way = end_placed - start_placed;
        let c = placed(instance, control_a) - start_placed;
        let d = placed(instance, control_b) - start_placed;
        // On the screen, as that stays exact for the smallest strokes.
        let in_c = (projected(c + start_placed) * in_picture + middle).xy - a.xy;
        let in_d = (projected(d + start_placed) * in_picture + middle).xy - a.xy;
        let is_seen = is_shown(vec2f(dot(in_c, across), dot(in_d, across)), way, c, d);
        if style.is_ruled != 0u && !is_seen {
            out.position = vec4f(2.0, 2.0, 2.0, 1.0);
            return out;
        }
        if style.source == MEMORY {
            var memory = 2;
            for (var at = 0u; at < frame.seen; at++) {
                let direction = frame.seen_from[at].xyz;
                if is_seen_from(direction, way, c, d) {
                    memory = 1;
                    break;
                }
            }
            out.colour = style.colours[select(memory, 0, is_seen)];
        }
    }
    let is_far = (flags.x & FAR_END) != 0u;
    // One more pixel around for a soft border.
    let reach = style.width * 0.5 + 1.0;
    let side = select(-reach, reach, (flags.x & OTHER_SIDE) != 0u);
    let beyond = select(-reach, reach, is_far);
    let corner = select(a, b, is_far).xy + along * beyond + across * side;
    let at = (corner - middle.xy) / in_picture.xy;
    out.position = vec4f(at, 0.5, 1.0);
    out.at = vec2f(select(0.0, length, is_far) + beyond, side);
    out.length = length;
    out.start = a;
    out.end = b;
    return out;
}

// Whether no surface hides a point of the picture. The surfaces next to it are followed up to the point itself, so that
// a stroke on a surface is never cut, however steep that is, and always hidden behind one.
fn is_free(sheet: texture_2d<u32>, at: vec3f) -> bool {
    let first = vec2i(frame.corner);
    let last = vec2i(frame.corner + 2.0 * frame.half_size) - 1;
    let pixel = vec2i(floor(at.xy - 0.5));
    for (var step = 0; step < 4; step++) {
        let neighbour = clamp(pixel + vec2i(step & 1, step >> 1), first, last);
        let texel = sheet_at(sheet, neighbour);
        if texel.x == 0u { return true; }
        let way = at.xy - vec2f(neighbour) - 0.5;
        let depth = bitcast<f32>(texel.x);
        if depth < EYE { return false; }
        if at.z <= depth + (0.75 + dot(unpacked_tilt(texel.y), way)) / frame.depth + SAME_DEPTH { return true; }
    }
    return false;
}

@fragment
fn stroke_colour(in: StrokePoint) -> @location(0) vec4f {
    // The distance to the stroke, whose ends are round.
    let beside = vec2f(max(max(-in.at.x, in.at.x - in.length), 0.0), in.at.y);
    let cover = stroke_cover(length(beside), style.width);
    var alpha = in.colour.a * cover;
    if alpha < 0.004 { discard; }
    let axis = mix(in.start, in.end, clamp(in.at.x / max(in.length, 1e-4), 0.0, 1.0));
    let is_seen = style.covered >= 1.0 || is_free(far_sheet, axis);
    if style.covered == 0.0 {
        // What is free before the nearer surface was drawn there.
        if !is_seen || is_free(near_sheet, axis) { discard; }
    } else if !is_seen {
        alpha *= style.covered;
    }
    return vec4f(in.colour.rgb * alpha, alpha);
}
