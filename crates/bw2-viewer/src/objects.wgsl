
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct ObjectOut { @builtin(position) clip: vec4<f32>, @location(0) world: vec3<f32>,
                   @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32> };

// Istanza: posizione e scala, poi coseno e seno della rotazione.
@vertex fn object_vs(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) uv: vec2<f32>,
                     @location(3) place: vec4<f32>, @location(4) turn: vec2<f32>) -> ObjectOut {
    let r = mat3x3<f32>(vec3(turn.x, 0.0, turn.y), vec3(0.0, 1.0, 0.0), vec3(-turn.y, 0.0, turn.x));
    var o: ObjectOut;
    o.world = r * p * place.w + place.xyz;
    o.clip = g.view_proj * vec4(o.world, 1.0);
    o.normal = r * n;
    o.uv = uv;
    return o;
}

fn shade(c: vec3<f32>, normal: vec3<f32>, world: vec3<f32>) -> vec4<f32> {
    let n = normalize(normal);
    let light = vec3(1.5, 1.4, 1.2) * max(dot(n, normalize(SUN)), 0.0) + vec3(0.5, 0.56, 0.64) * (0.75 + 0.25 * n.y);
    return vec4(fog(c * light, world), 1.0);
}
@fragment fn object_fs(i: ObjectOut) -> @location(0) vec4<f32> {
    return shade(textureSample(image, image_sampler, i.uv).rgb, i.normal, i.world);
}
@fragment fn cutout_fs(i: ObjectOut) -> @location(0) vec4<f32> {
    let c = textureSample(image, image_sampler, i.uv);
    if (c.a < 0.4) { discard; }
    return shade(c.rgb, i.normal, i.world);
}
@fragment fn blend_fs(i: ObjectOut) -> @location(0) vec4<f32> {
    let c = textureSample(image, image_sampler, i.uv);
    return vec4(shade(c.rgb, i.normal, i.world).rgb, c.a);
}
