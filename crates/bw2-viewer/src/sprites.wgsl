struct Globals { view_proj: mat4x4<f32>, eye: vec4<f32>, water: vec4<f32>, fade: vec4<f32> };
@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;
struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32>,
             @location(1) colour: vec4<f32>, @location(2) @interpolate(flat) blend: f32 };

@vertex fn vs(@builtin(vertex_index) i: u32, @location(0) centre: vec4<f32>, @location(1) right: vec3<f32>,
              @location(2) up: vec3<f32>, @location(3) uv: vec4<f32>, @location(4) colour: vec4<f32>) -> Out {
    let c = vec2(f32(i & 1u), f32(i >> 1u));
    let p = centre.xyz + right * (c.x * 2.0 - 1.0) + up * (c.y * 2.0 - 1.0);
    var o: Out;
    o.clip = g.view_proj * vec4(p, 1.0);
    o.uv = uv.xy + vec2(c.x, 1.0 - c.y) * uv.zw;
    o.colour = colour;
    o.blend = centre.w;
    return o;
}
// Un solo tipo di fusione per tutti: 0 copre, 1 aggiunge luce, 2 toglie luce.
@fragment fn fs(i: Out) -> @location(0) vec4<f32> {
    let t = textureSample(image, image_sampler, i.uv);
    let rgb = t.rgb * i.colour.rgb;
    let a = t.a * i.colour.a;
    if (i.blend > 1.5) { return vec4(vec3(0.0), a * dot(rgb, vec3(0.3333))); }
    return vec4(rgb * a, select(a, 0.0, i.blend > 0.5));
}
