struct Globals { view_proj: mat4x4<f32>, eye: vec4<f32>, water: vec4<f32> };
@group(0) @binding(0) var<uniform> g: Globals;

const SUN = vec3<f32>(0.48, 0.72, 0.50);
const DEEP = vec3<f32>(0.02, 0.10, 0.15);
const SKY = vec3<f32>(0.42, 0.60, 0.78);

struct Out { @builtin(position) clip: vec4<f32>, @location(0) world: vec3<f32>,
             @location(1) normal: vec3<f32>, @location(2) colour: vec3<f32> };

fn fog(c: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let d = distance(world, g.eye.xyz);
    return mix(SKY, c, exp(-d * 0.00005));
}

@vertex fn terrain_vs(@location(0) p: vec3<f32>, @location(1) n: vec4<f32>, @location(2) c: vec4<f32>) -> Out {
    var o: Out;
    o.clip = g.view_proj * vec4(p, 1.0);
    o.world = p; o.normal = n.xyz; o.colour = pow(c.rgb, vec3(2.2));
    return o;
}
@fragment fn terrain_fs(i: Out) -> @location(0) vec4<f32> {
    // Quota zero = fuori dall'isola: li' si vede il fondo marino uniforme.
    if (i.world.y < 0.05) { discard; }
    let n = normalize(i.normal);
    let light = vec3(1.9, 1.75, 1.5) * max(dot(n, normalize(SUN)), 0.0) + vec3(0.5, 0.58, 0.7) * (0.6 + 0.4 * n.y);
    let depth = max(g.water.x - i.world.y, 0.0);
    return vec4(fog(mix(DEEP, i.colour * light, exp(-depth * 0.09)), i.world), 1.0);
}

// Istanza 0: superficie. Istanza 1: fondo marino.
@vertex fn water_vs(@builtin(vertex_index) i: u32, @builtin(instance_index) n: u32) -> Out {
    let uv = vec2(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    let p = vec3(g.water.y * 0.5 + uv.x * 40000.0, select(g.water.x, -1.0, n == 1u), g.water.z * 0.5 + uv.y * 40000.0);
    var o: Out;
    o.clip = g.view_proj * vec4(p, 1.0);
    o.world = p; o.normal = vec3(0.0, 1.0, 0.0); o.colour = DEEP;
    return o;
}
@fragment fn water_fs(i: Out) -> @location(0) vec4<f32> {
    let v = normalize(g.eye.xyz - i.world);
    let f = 0.04 + 0.96 * pow(1.0 - max(v.y, 0.0), 5.0);
    return vec4(fog(mix(i.colour, SKY, f), i.world), mix(0.45, 1.0, f));
}
@fragment fn seabed_fs(i: Out) -> @location(0) vec4<f32> {
    return vec4(fog(i.colour, i.world), 1.0);
}
