struct Lens {
    bounds: vec4<f32>,
    optics: vec4<f32>,
    tint: vec4<f32>,
    surface: vec4<f32>,
    material: vec4<f32>,
    light: vec4<f32>,
    extras: vec4<f32>,
    crop: vec4<f32>,
}

@group(0) @binding(0) var backdrop: texture_2d<f32>;
@group(0) @binding(1) var backdrop_sampler: sampler;
@group(0) @binding(2) var<uniform> lens: Lens;
@group(0) @binding(3) var frosted_backdrop: texture_2d<f32>;

fn to_premultiplied(color: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(color.rgb * color.a, color.a);
}

fn straight_rgb(color: vec4<f32>) -> vec3<f32> {
    return color.rgb / max(color.a, 1.0e-6);
}

fn original_at(uv: vec2<f32>) -> vec4<f32> {
    if lens.surface.w != 0.0 {
        return textureSampleLevel(backdrop, backdrop_sampler, uv, 0.0);
    }
    // Preview textures are straight RGBA. Premultiply before interpolation so
    // hidden RGB from transparent texels cannot color a softened edge.
    let max_pixel = vec2<i32>(lens.surface.xy) - vec2<i32>(1);
    let p = clamp(uv * lens.surface.xy - 0.5, vec2<f32>(0.0), vec2<f32>(max_pixel));
    let low = vec2<i32>(floor(p));
    let high = min(low + 1, max_pixel);
    let blend = fract(p);
    let a = to_premultiplied(textureLoad(backdrop, low, 0));
    let b = to_premultiplied(textureLoad(backdrop, vec2<i32>(high.x, low.y), 0));
    let c = to_premultiplied(textureLoad(backdrop, vec2<i32>(low.x, high.y), 0));
    let d = to_premultiplied(textureLoad(backdrop, high, 0));
    return mix(mix(a, b, blend.x), mix(c, d, blend.x), blend.y);
}

fn glass_at(uv: vec2<f32>) -> vec4<f32> {
    if lens.optics.y > 0.0 {
        return textureSampleLevel(frosted_backdrop, backdrop_sampler,
                                  cropped_uv(uv, textureDimensions(frosted_backdrop)), 0.0);
    }
    return original_at(uv);
}

fn cropped_uv(uv: vec2<f32>, extent: vec2<u32>) -> vec2<f32> {
    let local = uv * lens.surface.xy - lens.crop.xy;
    return clamp(local, vec2<f32>(0.5), lens.crop.zw - 0.5) / vec2<f32>(extent);
}

fn blur_sample(uv: vec2<f32>, first: bool) -> vec4<f32> {
    if first {
        return original_at(uv);
    }
    return textureSampleLevel(backdrop, backdrop_sampler, cropped_uv(uv, textureDimensions(backdrop)), 0.0);
}

fn blur_axis(uv: vec2<f32>, axis: vec2<f32>, first: bool) -> vec4<f32> {
    let radius = lens.optics.y;
    let pairs = u32(clamp(ceil(radius), 1.0, 24.0));
    let step = axis * radius / (f32(pairs) * lens.surface.xy);
    var color = blur_sample(uv, first);
    var total = 1.0;
    for (var i = 1u; i <= pairs; i += 1u) {
        let offset = step * f32(i);
        let t = f32(i) / f32(pairs);
        let weight = exp(-4.5 * t * t);
        color += weight * (blur_sample(uv + offset, first) + blur_sample(uv - offset, first));
        total += 2.0 * weight;
    }
    return color / total;
}

@fragment fn blur_horizontal(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = (position.xy + lens.crop.xy) / lens.surface.xy;
    return blur_axis(uv, vec2<f32>(1.0, 0.0), true);
}

@fragment fn blur_vertical(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = (position.xy + lens.crop.xy) / lens.surface.xy;
    return blur_axis(uv, vec2<f32>(0.0, 1.0), false);
}

fn linear_to_srgb(color: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(color, vec3<f32>(1.0 / 2.4)) - 0.055,
                  12.92 * color, color <= vec3<f32>(0.0031308));
}

fn over(foreground: vec3<f32>, alpha: f32, background: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(foreground * alpha, alpha) + background * (1.0 - alpha);
}

fn shade(uv: vec2<f32>, inherited: bool) -> vec4<f32> {
    let resolution = lens.surface.xy;
    let half_size = lens.bounds.zw * 0.5;
    let local = uv * resolution - lens.bounds.xy - half_size;
    let radius = min(lens.optics.x, min(half_size.x, half_size.y));
    let q = abs(local) - half_size + radius;
    let corner = max(q, vec2<f32>(0.0));
    let corner_length = length(corner);
    let depth = radius - corner_length - min(max(q.x, q.y), 0.0);
    let coverage = clamp(depth + 0.5, 0.0, 1.0);
    let original = original_at(uv);
    if coverage <= 0.0 {
        return select(original, vec4<f32>(0.0), inherited);
    }

    var normal = select(vec2<f32>(0.0, sign(local.y)),
                        vec2<f32>(sign(local.x), 0.0), q.x > q.y);
    if corner_length > 0.0 {
        normal = corner / corner_length * sign(local);
    }
    let width = min(lens.material.y, max(1.0, min(half_size.x, half_size.y) * 0.75));
    let bevel = 1.0 - smoothstep(0.0, width, depth);
    let thickness = lens.material.x;

    // Thin-lens approximation: compare incident and transmitted angles on a
    // rounded shoulder. Below the bevel the pane is flat (zero displacement).
    let incident = 0.94 * bevel;
    let transmitted = incident / 1.48;
    let bend = sin(asin(incident) - asin(transmitted)) / 0.5093651;
    let displacement = normal * bend * lens.optics.z * (0.55 + thickness * 0.45);
    let position = uv - displacement / resolution;
    let sampled = glass_at(position);
    var rgb = straight_rgb(sampled);
    let dispersion = lens.material.z * bevel;
    if dispersion > 0.0 {
        let fringe = normal * (7.0 * dispersion) / resolution;
        rgb.r = mix(rgb.r, straight_rgb(glass_at(position + fringe)).r, dispersion);
        rgb.b = mix(rgb.b, straight_rgb(glass_at(position - fringe)).b, dispersion);
    }

    let luma = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    rgb = mix(vec3<f32>(luma), rgb, lens.material.w);
    rgb = clamp((rgb - 0.5) * lens.extras.y + 0.5 + lens.extras.z,
                vec3<f32>(0.0), vec3<f32>(1.0));

    var tint = lens.tint.rgb;
    if lens.surface.z != 0.0 {
        tint = linear_to_srgb(tint);
    }
    tint = mix(tint, tint * (0.52 + luma * 0.48), lens.extras.w);

    let direction = lens.light.xy / max(length(lens.light.xy), 1.0e-6);
    let facing = dot(normal, direction);
    let edge = exp(-max(depth, 0.0) / 1.35);
    let glint = pow(max(facing, 0.0), 12.0) * pow(bevel, 6.0) * lens.light.z;
    let rim = lens.optics.w * edge * (0.20 + 0.80 * max(facing, 0.0));
    let shadow = max(-facing, 0.0) * bevel * lens.light.w;
    let attenuation = (1.0 - thickness * bevel * 0.11) * (1.0 - shadow * 0.58);
    let material = over(tint, lens.tint.a, vec4<f32>(rgb * sampled.a, sampled.a));
    let lit = over(vec3<f32>(1.0), clamp(rim + glint, 0.0, 0.94),
                   vec4<f32>(material.rgb * attenuation, material.a));

    // Static device-pixel grain is part of the pane, even with a clear tint.
    let pixel = vec2<u32>(floor(uv * resolution));
    var seed = (pixel.x * 1597334677u) ^ (pixel.y * 3812015801u);
    seed = (seed ^ (seed >> 16u)) * 2246822519u;
    seed = (seed ^ (seed >> 13u)) * 3266489917u;
    let noise = f32((seed ^ (seed >> 16u)) & 255u) / 255.0 - 0.5;
    let grain = vec3<f32>(noise * lens.extras.x * 0.12 * lit.a);
    let result = vec4<f32>(clamp(lit.rgb + grain, vec3<f32>(0.0), vec3<f32>(lit.a)), lit.a);
    return select(mix(original, result, coverage), result * coverage, inherited);
}

@fragment fn liquid_glass(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let color = shade(uv, false);
    if color.a == 0.0 {
        let original = textureSampleLevel(backdrop, backdrop_sampler, uv, 0.0);
        return vec4<f32>(original.rgb, 0.0);
    }
    return vec4<f32>(straight_rgb(color), color.a);
}

@fragment fn scene_liquid_glass(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return shade(uv, false);
}

@fragment fn grouped_liquid_glass(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return shade(uv, true);
}
