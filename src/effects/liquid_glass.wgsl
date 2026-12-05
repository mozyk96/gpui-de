struct Lens {
    bounds: vec4<f32>,
    optics: vec4<f32>,
    tint: vec4<f32>,
    surface: vec4<f32>,
    material: vec4<f32>,
    light: vec4<f32>,
    extras: vec4<f32>,
}

@group(0) @binding(0) var backdrop: texture_2d<f32>;
@group(0) @binding(1) var backdrop_sampler: sampler;
@group(0) @binding(2) var<uniform> lens: Lens;

fn tap(uv: vec2<f32>) -> vec4<f32> {
    return textureSampleLevel(backdrop, backdrop_sampler, uv, 0.0);
}

fn hash(p: vec2<f32>) -> f32 {
    return fract(sin(dot(p, vec2<f32>(127.1, 311.7))) * 43758.5453);
}

fn linear_to_srgb(color: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(color, vec3<f32>(1.0 / 2.4)) - 0.055,
                  12.92 * color, color <= vec3<f32>(0.0031308));
}

// A small gaussian kernel with a wider second ring. It smooths the backdrop
// without flattening large color fields into a single averaged value.
fn softened(uv: vec2<f32>, radius: vec2<f32>) -> vec4<f32> {
    let near = radius;
    let far = radius * 2.0;
    var color = tap(uv) * 0.22;
    color += (tap(uv + vec2<f32>(near.x, 0.0)) + tap(uv - vec2<f32>(near.x, 0.0))) * 0.11;
    color += (tap(uv + vec2<f32>(0.0, near.y)) + tap(uv - vec2<f32>(0.0, near.y))) * 0.11;
    let diagonal = near * 0.70710678;
    color += (tap(uv + diagonal) + tap(uv - diagonal)) * 0.05;
    color += (tap(uv + vec2<f32>(diagonal.x, -diagonal.y))
        + tap(uv + vec2<f32>(-diagonal.x, diagonal.y))) * 0.05;
    color += (tap(uv + vec2<f32>(far.x, 0.0)) + tap(uv - vec2<f32>(far.x, 0.0))) * 0.035;
    color += (tap(uv + vec2<f32>(0.0, far.y)) + tap(uv - vec2<f32>(0.0, far.y))) * 0.035;
    return color;
}

fn lens_color(uv: vec2<f32>, premultiplied: bool) -> vec4<f32> {
    let original = tap(uv);
    let resolution = lens.surface.xy;
    let half_size = lens.bounds.zw * 0.5;
    let center = lens.bounds.xy + half_size;
    let local = uv * resolution - center;
    let radius = min(lens.optics.x, min(half_size.x, half_size.y));

    // Signed distance and outward normal of a rounded rectangle.
    let q = abs(local) - half_size + radius;
    let corner = max(q, vec2<f32>(0.0));
    let corner_length = length(corner);
    let distance = corner_length + min(max(q.x, q.y), 0.0) - radius;
    let coverage = clamp(0.5 - distance, 0.0, 1.0);
    if coverage <= 0.0 {
        return original;
    }
    var normal = select(vec2<f32>(0.0, sign(local.y)),
                        vec2<f32>(sign(local.x), 0.0), q.x > q.y);
    if corner_length > 0.0 {
        normal = corner / corner_length * sign(local);
    }
    normal = normal / max(length(normal), 1.0e-6);

    // Keep the curved band proportional on very small components instead of
    // letting it cover the whole pane.
    let edge_limit = max(2.0, min(half_size.x, half_size.y));
    let edge_width = clamp(lens.material.y, 1.0, edge_limit);
    let rim = exp(min(distance, 0.0) / edge_width);
    let thickness = clamp(lens.material.x, 0.0, 2.0);

    // Refraction increases with glass thickness. The displacement is strongest
    // in a narrow band along the rim and vanishes toward the center.
    let bend = lens.optics.z * rim * (0.55 + 0.45 * thickness) / resolution;
    let refracted = uv - normal * bend;

    var color: vec4<f32>;
    if lens.optics.y > 0.0 {
        color = softened(refracted, lens.optics.y / resolution);
    } else {
        color = tap(refracted);
    }

    // Chromatic dispersion: red and blue separate at the curved edge.
    let dispersion = clamp(lens.material.z, 0.0, 1.0);
    if dispersion > 0.0 {
        let shift = normal * rim * dispersion * 7.0 / resolution;
        let spread = min(1.0, dispersion * rim);
        color = vec4<f32>(
            mix(color.r, tap(refracted + shift).r, spread),
            color.g,
            mix(color.b, tap(refracted - shift).b, spread),
            color.a,
        );
    }

    // The side wall of a thick material darkens and saturates the rim.
    let wall = smoothstep(0.0, 1.0, rim) * thickness;

    // Backdrop color grading. Scan the backdrop luminance before tinting so
    // the material can adapt to bright and dark content.
    let luma = dot(color.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let saturation = max(lens.material.w, 0.0);
    var rgb = mix(vec3<f32>(luma), color.rgb, saturation);
    rgb = (rgb - 0.5) * max(lens.extras.y, 0.0) + 0.5 + lens.extras.z;
    rgb = max(rgb, vec3<f32>(0.0));

    var tint = lens.tint.rgb;
    if lens.surface.z != 0.0 {
        tint = linear_to_srgb(tint);
    }
    let adaptive = clamp(lens.extras.w, 0.0, 1.0);
    if adaptive > 0.0 {
        let adjustment = clamp((0.5 - luma) * 2.0, -1.0, 1.0) * adaptive * 0.35;
        tint = clamp(tint + vec3<f32>(adjustment), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    // A broad light plus a tight specular glint reads as a polished, rounded
    // edge rather than a flat translucent rectangle.
    let light_dir = lens.light.xy / max(length(lens.light.xy), 1.0e-6);
    let ndl = dot(normal, light_dir);
    let broad = max(ndl, 0.0);
    let specular = (pow(broad, 48.0) + pow(broad, 4.0) * 0.12) * lens.light.z * rim;
    let inner_shadow = max(-ndl, 0.0) * lens.light.w * rim * (0.45 + 0.35 * thickness);

    rgb *= 1.0 - wall * 0.18 * (1.0 - tint);
    rgb *= 1.0 - clamp(inner_shadow, 0.0, 1.0) * 0.6;

    let frost = clamp(lens.extras.x, 0.0, 1.0);
    if frost > 0.0 {
        let noise = hash(uv * resolution + vec2<f32>(lens.surface.w * 37.0, 0.0)) - 0.5;
        tint = clamp(tint + vec3<f32>(noise * frost * 0.045), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    // Tint and rim light form a translucent layer over the sampled backdrop.
    // Keep their alpha so the lens remains visible over transparent pixels,
    // such as a transparent layer-shell surface.
    let highlight = clamp(rim * (lens.optics.w * broad * 0.8 + specular), 0.0, 1.0);
    let tint_alpha = lens.tint.a;
    let lens_alpha = clamp(tint_alpha + highlight + wall * 0.06, 0.0, 1.0);
    let lens_premultiplied =
        tint * tint_alpha * (1.0 - highlight) + vec3<f32>(1.0) * highlight;

    if premultiplied {
        let composited = vec4<f32>(
            min(rgb, vec3<f32>(color.a)) * (1.0 - lens_alpha) + lens_premultiplied,
            color.a + lens_alpha * (1.0 - color.a),
        );
        return mix(original, composited, coverage);
    }

    let backdrop_premultiplied = rgb * color.a;
    let out = vec4<f32>(
        backdrop_premultiplied * (1.0 - lens_alpha) + lens_premultiplied,
        color.a + lens_alpha * (1.0 - color.a),
    );
    let straight = out.rgb / max(out.a, 1.0e-6);
    return mix(original, vec4<f32>(straight, out.a), coverage);
}

@fragment fn liquid_glass(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return lens_color(uv, false);
}

@fragment fn scene_liquid_glass(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    return lens_color(uv, true);
}
