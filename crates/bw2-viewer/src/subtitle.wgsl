// Riquadro sullo schermo, in coordinate da -1 a 1: x, y in basso a sinistra, larghezza, altezza.
struct Place { rect: vec4<f32> };
@group(0) @binding(0) var<uniform> place: Place;
@group(0) @binding(1) var ink: texture_2d<f32>;
struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2(f32(i & 1u), f32(i >> 1u));
    var o: Out;
    o.clip = vec4(place.rect.xy + uv * place.rect.zw, 1.0, 1.0);
    o.uv = vec2(uv.x, 1.0 - uv.y);
    return o;
}
// La texture ha già la misura dei pixel sullo schermo: niente filtri. Bianco con ombra nera.
@fragment fn fs(i: Out) -> @location(0) vec4<f32> {
    let at = vec2<i32>(i.uv * vec2<f32>(textureDimensions(ink)));
    let white = textureLoad(ink, at, 0).r;
    let edge = vec2<i32>(textureDimensions(ink)) - 1;
    let shadow = textureLoad(ink, clamp(at - 2, vec2(0), edge), 0).r * 0.85;
    let alpha = white + shadow * (1.0 - white);
    return vec4(vec3(white / max(alpha, 0.001)), alpha);
}
