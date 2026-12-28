// Rettangoli sullo schermo: riquadro da -1 a 1 (angolo in alto a sinistra), ritaglio e tinta.
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var smooth_edges: sampler;
struct In { @location(0) rect: vec4<f32>, @location(1) uv: vec4<f32>, @location(2) tint: vec4<f32> };
struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>, @location(1) tint: vec4<f32> };

@vertex fn vs(@builtin(vertex_index) i: u32, in: In) -> Out {
    let k = vec2(f32(i & 1u), f32(i >> 1u));
    var o: Out;
    o.clip = vec4(in.rect.xy + k * in.rect.zw, 1.0, 1.0);
    o.uv = in.uv.xy + k * in.uv.zw;
    o.tint = in.tint;
    return o;
}
@fragment fn fs(i: Out) -> @location(0) vec4<f32> {
    return textureSampleLevel(image, smooth_edges, i.uv, 0.0) * i.tint;
}
