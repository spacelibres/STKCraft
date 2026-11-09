// Camera-relative positions arrive in infinite reverse-Z clip coordinates.
struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) direction: vec3<f32>,
    @location(3) normal: vec3<f32>,
    @location(4) sun_direction: vec3<f32>,
    @location(5) view_direction: vec3<f32>,
    @location(6) material: vec2<f32>,
}

@group(0) @binding(0) var surface: texture_2d<f32>;
@group(0) @binding(1) var spherical_sampler: sampler;

@vertex
fn vertex_main(@location(0) clip: vec4<f32>, @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>, @location(3) direction: vec3<f32>,
    @location(4) normal: vec3<f32>, @location(5) sun_direction: vec3<f32>,
    @location(6) view_direction: vec3<f32>, @location(7) material: vec2<f32>) -> VertexOut {
    var out: VertexOut;
    out.clip = clip;
    out.uv = uv;
    out.color = color;
    out.direction = direction;
    out.normal = normal;
    out.sun_direction = sun_direction;
    out.view_direction = view_direction;
    out.material = material;
    return out;
}

fn srgb_to_linear(value: vec3<f32>) -> vec3<f32> {
    return select(value / 12.92, pow((value + 0.055) / 1.055, vec3<f32>(2.4)), value > vec3<f32>(0.04045));
}

fn linear_to_srgb(value: vec3<f32>) -> vec3<f32> {
    let nonnegative = max(value, vec3<f32>(0.0));
    return select(nonnegative * 12.92, 1.055 * pow(nonnegative, vec3<f32>(1.0 / 2.4)) - 0.055, nonnegative > vec3<f32>(0.0031308));
}

// Dielectric Cook-Torrance/GGX approximation. Parameters and illumination
// intensity are illustrative, not measured surface reflectance or solar power.
fn dielectric_pbr(base: vec3<f32>, normal: vec3<f32>, light: vec3<f32>, view: vec3<f32>, roughness: f32) -> vec3<f32> {
    let ambient = base * 0.015;
    if length(normal) < 0.00001 || length(light) < 0.00001 || length(view) < 0.00001 {
        return ambient;
    }
    let n = normalize(normal);
    let l = normalize(light);
    let v = normalize(view);
    let nl = max(dot(n, l), 0.0);
    let nv = max(dot(n, v), 0.0);
    if nl <= 0.0 || nv <= 0.0 || length(l + v) < 0.00001 {
        return ambient;
    }
    let h = normalize(l + v);
    let nh = max(dot(n, h), 0.0);
    let vh = max(dot(v, h), 0.0);
    let r = clamp(roughness, 0.05, 1.0);
    let alpha = r * r;
    let alpha2 = alpha * alpha;
    let denominator = nh * nh * (alpha2 - 1.0) + 1.0;
    let distribution = alpha2 / (3.14159265359 * denominator * denominator);
    let k = (r + 1.0) * (r + 1.0) / 8.0;
    let visibility = (nl / (nl * (1.0 - k) + k)) * (nv / (nv * (1.0 - k) + k));
    let fresnel = 0.04 + 0.96 * pow(1.0 - vh, 5.0);
    let specular = distribution * visibility * fresnel / max(4.0 * nl * nv, 0.00001);
    let diffuse = base * ((1.0 - fresnel) / 3.14159265359);
    return ambient + (diffuse + vec3<f32>(specular)) * (3.14159265359 * nl);
}

@fragment
fn fragment_main(in: VertexOut) -> @location(0) vec4<f32> {
    if in.color.a < 0.0 {
        let ray = normalize(in.direction);
        let uv = vec2<f32>(0.5 + atan2(ray.y, ray.x) / 6.28318530718,
            0.5 - asin(clamp(ray.z, -1.0, 1.0)) / 3.14159265359);
        let sky = textureSampleLevel(surface, spherical_sampler, uv, 0.0).rgb * srgb_to_linear(in.color.rgb);
        return vec4<f32>(linear_to_srgb(sky), 1.0);
    }
    let sample = textureSampleLevel(surface, spherical_sampler, in.uv, 0.0);
    if in.material.y > 0.5 {
        let base = sample.rgb * srgb_to_linear(in.color.rgb);
        let reflected = dielectric_pbr(base, in.normal, in.sun_direction, in.view_direction, in.material.x);
        return vec4<f32>(linear_to_srgb(reflected), sample.a * in.color.a);
    }
    return vec4<f32>(linear_to_srgb(sample.rgb * srgb_to_linear(in.color.rgb)), sample.a * in.color.a);
}
