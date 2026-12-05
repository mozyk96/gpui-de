// Pointer-controlled color grade for the second pass in the material example.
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
    let local = uv * effect.resolution.xy - effect.bounds.xy;
    let size = effect.bounds.zw;
    let pointer = effect.pointer.xy;
    let inside = all(pointer >= vec2<f32>(0.0)) && all(pointer < size);
    let center = select(size * 0.5, pointer, inside);
    let distance = length((local - center) / min(size.x, size.y));
    let focus = 1.0 - smoothstep(0.18, 0.84, distance);
    let amount = clamp(effect.params_a.y, 0.0, 1.0);
    let luma = dot(background.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let faded = luma * vec3<f32>(0.72, 0.81, 1.0);
    return vec4<f32>(mix(background.rgb, faded, (1.0 - focus) * amount), background.a);
}
