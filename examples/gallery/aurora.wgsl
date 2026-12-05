// Gallery demo effect. Edit this file while the Gallery runs to Hot Reload it.
// The binding contract is documented in glide_ui::effects::EFFECT_PRELUDE.

struct EffectInput {
    resolution: vec4<f32>,
    bounds: vec4<f32>,
    pointer: vec4<f32>,
    params_a: vec4<f32>,
    params_b: vec4<f32>,
}

@group(0) @binding(0) var backdrop: texture_2d<f32>;
@group(0) @binding(1) var backdrop_sampler: sampler;
@group(0) @binding(2) var<uniform> effect: EffectInput;

@fragment fn main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let background = textureSample(backdrop, backdrop_sampler, uv);
    let time = effect.resolution.w;
    let local = uv * effect.resolution.xy - effect.bounds.xy;
    let p = (local - effect.bounds.zw * 0.5) / max(effect.bounds.z, 1.0);

    let wave_a = 0.5 + 0.5 * sin(p.x * 4.2 + time * 0.8 + p.y * 2.1);
    let wave_b = 0.5 + 0.5 * sin(p.y * 5.4 - time * 0.6 + p.x * 1.6);
    let blue = vec3<f32>(0.16, 0.52, 0.98);
    let pink = vec3<f32>(0.96, 0.28, 0.74);
    let mint = vec3<f32>(0.22, 0.95, 0.68);
    let glow = mix(blue, pink, wave_a) * 0.65 + mint * wave_b * 0.35;

    let distance = length(p);
    let falloff = 1.0 - smoothstep(0.05, 0.60, distance);
    let intensity = clamp(falloff * effect.params_a.x, 0.0, 1.0);
    return vec4<f32>(mix(background.rgb, glow * background.a, intensity), background.a);
}
