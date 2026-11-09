// Camera-relative positions arrive in infinite reverse-Z clip coordinates.
struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) direction: vec3<f32>,
}

@group(0) @binding(0) var surface: texture_2d<f32>;
@group(0) @binding(1) var spherical_sampler: sampler;

@vertex
fn vertex_main(@location(0) clip: vec4<f32>, @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>, @location(3) direction: vec3<f32>) -> VertexOut {
    var out: VertexOut;
    out.clip = clip;
    out.uv = uv;
    out.color = color;
    out.direction = direction;
    return out;
}

@fragment
fn fragment_main(in: VertexOut) -> @location(0) vec4<f32> {
    if in.color.a < 0.0 {
        let ray = normalize(in.direction);
        let uv = vec2<f32>(0.5 + atan2(ray.y, ray.x) / 6.28318530718,
            0.5 - asin(clamp(ray.z, -1.0, 1.0)) / 3.14159265359);
        return vec4<f32>(textureSampleLevel(surface, spherical_sampler, uv, 0.0).rgb * in.color.rgb, 1.0);
    }
    return textureSampleLevel(surface, spherical_sampler, in.uv, 0.0) * in.color;
}
