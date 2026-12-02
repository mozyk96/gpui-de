struct Lens {
    bounds: vec4<f32>,
    optics: vec4<f32>,
    tint: vec4<f32>,
    target_size: vec4<f32>,
}

@group(0) @binding(0) var backdrop: texture_2d<f32>;
@group(0) @binding(1) var backdrop_sampler: sampler;
@group(0) @binding(2) var<uniform> lens: Lens;

fn tap(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(backdrop, backdrop_sampler, uv, 0.0);
}

fn softened(uv: vec2<f32>, radius: vec2<f32>) -> vec4<f32> {
    let horizontal = vec2<f32>(radius.x, 0.0);
    let vertical = vec2<f32>(0.0, radius.y);
    var color = tap(uv) * 0.25;
    color += (tap(uv + horizontal) + tap(uv - horizontal)) * 0.125;
    color += (tap(uv + vertical) + tap(uv - vertical)) * 0.125;
    color += (tap(uv + horizontal + vertical) + tap(uv - horizontal + vertical)) * 0.0625;
    color += (tap(uv + horizontal - vertical) + tap(uv - horizontal - vertical)) * 0.0625;
    return color;
}

fn lens_color(uv: vec2<f32>, premultiplied: bool) -> vec4<f32> {
    let original = tap(uv);
    let half_size = lens.bounds.zw * 0.5;
    let center = lens.bounds.xy + half_size;
    let local = uv * lens.target_size.xy - center;
    let radius = min(lens.optics.x, min(half_size.x, half_size.y));

    // Signed distance and outward normal of a rounded rectangle.
    let q = abs(local) - half_size + radius;
    let corner = max(q, vec2<f32>(0.0));
    let corner_length = length(corner);
    let distance = corner_length + min(max(q.x, q.y), 0.0) - radius;
    let coverage = clamp(0.5 - distance, 0.0, 1.0);
    if coverage == 0.0 {
        return original;
    }
    var normal = select(vec2<f32>(0.0, sign(local.y)),
                        vec2<f32>(sign(local.x), 0.0), q.x > q.y);
    if corner_length > 0.0 {
        normal = corner / corner_length * sign(local);
    }

    let rim = exp(min(distance, 0.0) / max(4.0, radius * 0.4));
    let refracted_uv = uv - normal * rim * lens.optics.z / lens.target_size.xy;
    var color: vec4<f32>;
    if lens.optics.y > 0.0 {
        color = softened(refracted_uv, lens.optics.y / lens.target_size.xy);
    } else {
        color = tap(refracted_uv);
    }
    let rim_light = max(dot(normal, vec2<f32>(-0.6, -0.8)), 0.0);
    var tint = lens.tint.rgb;
    if lens.target_size.z != 0.0 {
        tint = select(1.055 * pow(tint, vec3<f32>(1.0 / 2.4)) - 0.055,
                      12.92 * tint, tint <= vec3<f32>(0.0031308));
    }

    // Tint and rim light form a translucent layer over the sampled backdrop.
    // Keep their alpha so the lens remains visible over transparent pixels,
    // such as a transparent layer-shell surface.
    let highlight = clamp(rim * rim_light * lens.optics.w, 0.0, 1.0);
    let tint_alpha = lens.tint.a;
    let lens_alpha = tint_alpha + highlight * (1.0 - tint_alpha);
    let lens_premultiplied =
        tint * tint_alpha * (1.0 - highlight) + vec3<f32>(1.0) * highlight;

    if premultiplied {
        let composited = vec4<f32>(
            color.rgb * (1.0 - lens_alpha) + lens_premultiplied,
            color.a + lens_alpha * (1.0 - color.a),
        );
        return mix(original, composited, coverage);
    }

    let backdrop_premultiplied = color.rgb * color.a;
    let out = vec4<f32>(
        backdrop_premultiplied * (1.0 - lens_alpha) + lens_premultiplied,
        color.a + lens_alpha * (1.0 - color.a),
    );
    let straight = select(vec3<f32>(0.0), out.rgb / out.a, out.a > 0.0);
    return mix(original, vec4<f32>(straight, out.a), coverage);
}

@fragment fn liquid_glass(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return lens_color(uv, false);
}

@fragment fn scene_liquid_glass(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return lens_color(uv, true);
}
