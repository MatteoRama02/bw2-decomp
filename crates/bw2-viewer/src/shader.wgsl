struct Globals { view_proj: mat4x4<f32>, eye: vec4<f32>, water: vec4<f32>, fade: vec4<f32> };
@group(0) @binding(0) var<uniform> g: Globals;

const SUN = vec3<f32>(0.48, 0.72, 0.50);
const DEEP = vec3<f32>(0.02, 0.10, 0.15);
const SKY = vec3<f32>(0.42, 0.60, 0.78);

struct Layer { u: vec4<f32>, v: vec4<f32> };
@group(1) @binding(0) var<uniform> layers: array<Layer, 8>;
@group(1) @binding(1) var ground_sampler: sampler;
@group(1) @binding(2) var maps: texture_2d_array<f32>;
@group(1) @binding(3) var detail0: texture_2d<f32>;
@group(1) @binding(4) var detail1: texture_2d<f32>;
@group(1) @binding(5) var detail2: texture_2d<f32>;
@group(1) @binding(6) var detail3: texture_2d<f32>;
@group(1) @binding(7) var detail4: texture_2d<f32>;
@group(1) @binding(8) var detail5: texture_2d<f32>;
@group(1) @binding(9) var detail6: texture_2d<f32>;
@group(1) @binding(10) var detail7: texture_2d<f32>;

// Un livello: colore della mappa per il dettaglio, diviso per la sua media cosi' da non cambiare la tinta.
fn blend(under: vec3<f32>, i: u32, detail: texture_2d<f32>, p: vec3<f32>) -> vec3<f32> {
    let uv = vec2(dot(layers[i].u, vec4(p, 1.0)), dot(layers[i].v, vec4(p, 1.0)));
    let map = textureSample(maps, ground_sampler, p.xz / g.water.yz, i);
    let d = textureSample(detail, ground_sampler, uv);
    let mean = textureSampleLevel(detail, ground_sampler, uv, 16.0).rgb;
    let colour = map.rgb * d.rgb / max(mean, vec3(0.02));
    return mix(under, colour, select(map.a * d.a, 1.0, i == 0u));
}
fn ground(p: vec3<f32>) -> vec3<f32> {
    let n = u32(g.water.w);
    var c = vec3(0.2);
    if (n > 0u) { c = blend(c, 0u, detail0, p); }
    if (n > 1u) { c = blend(c, 1u, detail1, p); }
    if (n > 2u) { c = blend(c, 2u, detail2, p); }
    if (n > 3u) { c = blend(c, 3u, detail3, p); }
    if (n > 4u) { c = blend(c, 4u, detail4, p); }
    if (n > 5u) { c = blend(c, 5u, detail5, p); }
    if (n > 6u) { c = blend(c, 6u, detail6, p); }
    if (n > 7u) { c = blend(c, 7u, detail7, p); }
    return c;
}

struct Out { @builtin(position) clip: vec4<f32>, @location(0) world: vec3<f32>,
             @location(1) normal: vec3<f32>, @location(2) colour: vec3<f32> };

fn fog(c: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let d = distance(world, g.eye.xyz);
    return mix(SKY, c, exp(-d * 0.0001));
}

@vertex fn terrain_vs(@location(0) p: vec3<f32>, @location(1) n: vec4<f32>) -> Out {
    var o: Out;
    o.clip = g.view_proj * vec4(p, 1.0);
    o.world = p; o.normal = n.xyz; o.colour = DEEP;
    return o;
}
@fragment fn terrain_fs(i: Out) -> @location(0) vec4<f32> {
    // Quota zero = fuori dall'isola: li' si vede il fondo marino uniforme.
    if (i.world.y < 0.05) { discard; }
    let n = normalize(i.normal);
    let light = vec3(1.9, 1.75, 1.5) * max(dot(n, normalize(SUN)), 0.0) + vec3(0.5, 0.58, 0.7) * (0.6 + 0.4 * n.y);
    let depth = max(g.water.x - i.world.y, 0.0);
    return vec4(fog(mix(DEEP, ground(i.world) * light, exp(-depth * 0.18)), i.world), 1.0);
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

// Sopra a tutto: dissolvenza e bande da film (fade.a e l'altezza delle bande in eye.w).
@vertex fn overlay_vs(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
    var o: Out;
    o.clip = vec4(uv, 1.0, 1.0);
    o.world = vec3(uv, 0.0); o.normal = vec3(0.0); o.colour = vec3(0.0);
    return o;
}
@fragment fn overlay_fs(i: Out) -> @location(0) vec4<f32> {
    if (abs(i.world.y) > 1.0 - g.eye.w) { return vec4(0.0, 0.0, 0.0, 1.0); }
    return g.fade;
}
