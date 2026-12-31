// What covers a whole picture or a whole view.

struct Pattern {
    // How far a pixel is along the two directions of the pattern: times its place, plus z.
    across: vec4f,
    along: vec4f,
    colour: vec4f,
    // The lowest and the highest place of the shadow.
    shadow: vec4f,
    step: f32,
    circles: f32,
    // Zero for patterns that don't fade.
    fade: f32,
    width: f32,
    softness: f32,
    strength: f32,
    strong: u32,
}

@group(0) @binding(0) var<uniform> pattern: Pattern;
@group(0) @binding(0) var picture: texture_2d<f32>;

@vertex
fn whole_vertex(@builtin(vertex_index) at: u32) -> @builtin(position) vec4f {
    // One triangle that is larger than the picture.
    return vec4f(f32(at & 1u) * 4.0 - 1.0, f32(at >> 1u) * 4.0 - 1.0, 0.5, 1.0);
}

@fragment
fn whole_picture(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureLoad(picture, vec2i(at.xy), 0);
}

@fragment
fn left_eye(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let colour = textureLoad(picture, vec2i(at.xy), 0);
    // Its brightness, as a red part would be black for the other eye.
    return vec4f(dot(colour.rgb, vec3f(0.3, 0.59, 0.11)), 0.0, 0.0, colour.a);
}

@fragment
fn right_eye(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let colour = textureLoad(picture, vec2i(at.xy), 0);
    return vec4f(0.0, colour.gba);
}

fn stroke_cover(distance: f32, width: f32) -> f32 {
    return clamp(width * 0.5 + 0.5 - distance, 0.0, 1.0) * min(width, 1.0);
}

fn line_cover(at: f32, way: vec2f) -> f32 {
    let number = round(at / pattern.step);
    let pixels = pattern.step / length(way);
    var width = pattern.width;
    var room = pixels;
    if pattern.strong != 0u && i32(number) % i32(pattern.strong) == 0 {
        width *= 2.0;
        room *= f32(pattern.strong);
    }
    // Lines close together would become a grey surface.
    return stroke_cover(abs(at / pattern.step - number) * pixels, width) * smoothstep(2.0, 8.0, room);
}

@fragment
fn pattern_colour(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = vec3f(position.xy, 1.0);
    let at = vec2f(dot(pattern.across.xyz, pixel), dot(pattern.along.xyz, pixel));
    var cover = max(line_cover(at.x, pattern.across.xy), line_cover(at.y, pattern.along.xy));
    if pattern.circles > 0.0 {
        let inside = (fract(at / pattern.step) - 0.5) * pattern.step;
        let away = max(length(inside), 1e-4);
        let growth = length(inside.x * pattern.across.xy + inside.y * pattern.along.xy) / away;
        let pixels = pattern.step / max(length(pattern.across.xy), length(pattern.along.xy));
        cover = max(cover, stroke_cover(abs(away - pattern.circles) / growth, pattern.width) * smoothstep(4.0, 12.0, pixels));
    }
    cover *= pattern.colour.a;
    if pattern.fade > 0.0 { cover *= 1.0 - smoothstep(pattern.fade * 0.25, pattern.fade, length(at)); }
    var shadow = 0.0;
    if pattern.strength > 0.0 {
        let beyond = max(max(pattern.shadow.xy - at, at - pattern.shadow.zw), vec2f(0.0)) / pattern.softness;
        shadow = pattern.strength * exp(-dot(beyond, beyond));
    }
    return vec4f(pattern.colour.rgb * cover, cover + shadow * (1.0 - cover));
}
