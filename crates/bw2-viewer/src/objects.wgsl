
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct ObjectOut { @builtin(position) clip: vec4<f32>, @location(0) world: vec3<f32>,
                   @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32> };

fn placed(p: vec3<f32>, n: vec3<f32>, uv: vec2<f32>, place: vec4<f32>, turn: vec2<f32>) -> ObjectOut {
    let r = mat3x3<f32>(vec3(turn.x, 0.0, turn.y), vec3(0.0, 1.0, 0.0), vec3(-turn.y, 0.0, turn.x));
    var o: ObjectOut;
    o.world = r * p * place.w + place.xyz;
    o.clip = g.view_proj * vec4(o.world, 1.0);
    o.normal = r * n;
    o.uv = uv;
    return o;
}

// Istanza: posizione e scala, poi coseno e seno della rotazione.
@vertex fn object_vs(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) uv: vec2<f32>,
                     @location(3) place: vec4<f32>, @location(4) turn: vec2<f32>) -> ObjectOut {
    return placed(p, n, uv, place, turn);
}

fn shade(c: vec3<f32>, normal: vec3<f32>, world: vec3<f32>) -> vec4<f32> {
    let n = normalize(normal);
    let light = vec3(1.5, 1.4, 1.2) * g.colour.rgb * max(dot(n, g.light.xyz), 0.0) + g.ambient.rgb * vec3(0.5, 0.56, 0.64) * (0.75 + 0.25 * n.y);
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

// Righe delle matrici delle ossa, tre per osso, di tutte le figure visibili.
@group(2) @binding(0) var<storage, read> bones: array<vec4<f32>>;

struct ActorOut { @builtin(position) clip: vec4<f32>, @location(0) world: vec3<f32>,
                  @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) mood: f32 };

@vertex fn actor_vs(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>, @location(2) uv: vec2<f32>,
                    @location(3) place: vec4<f32>, @location(4) turn: vec2<f32>,
                    @location(5) index: vec4<u32>, @location(6) weight: vec4<f32>, @location(7) base: u32, @location(8) mood: f32) -> ActorOut {
    var x = vec4(0.0); var y = vec4(0.0); var z = vec4(0.0);
    for (var i = 0u; i < 4u; i++) {
        let b = base + index[i] * 3u;
        x += bones[b] * weight[i]; y += bones[b + 1u] * weight[i]; z += bones[b + 2u] * weight[i];
    }
    let q = vec4(p, 1.0);
    let m = vec4(n, 0.0);
    var height = dot(y, q);
    // Un valore negativo è l'altezza a cui è arrivata una casa in costruzione.
    if (mood < 0.0) { height = min(height, -mood); }
    let o = placed(vec3(dot(x, q), height, dot(z, q)), vec3(dot(x, m), dot(y, m), dot(z, m)), uv, place, turn);
    return ActorOut(o.clip, o.world, o.normal, o.uv, mood);
}

// Pelle di una creatura che sta diventando buona o cattiva.
@group(3) @binding(0) var mood_image: texture_2d<f32>;
@group(3) @binding(1) var mood_sampler: sampler;
@fragment fn mood_fs(i: ActorOut) -> @location(0) vec4<f32> {
    let base = textureSample(image, image_sampler, i.uv);
    let mood = textureSample(mood_image, mood_sampler, i.uv).rgb;
    if (base.a < 0.4) { discard; }
    return shade(mix(base.rgb, mood, i.mood), i.normal, i.world);
}
