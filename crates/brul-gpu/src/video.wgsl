struct VideoParamsUniform {
    row_r: vec4<f32>,
    row_g: vec4<f32>,
    row_b: vec4<f32>,
}

@group(1) @binding(0) var video_sampler: sampler;
@group(1) @binding(1) var video_y: texture_2d<f32>;
@group(1) @binding(2) var video_u: texture_2d<f32>;
@group(1) @binding(3) var video_v: texture_2d<f32>;
@group(1) @binding(4) var<uniform> video_params: VideoParamsUniform;

fn video_texel(coord: vec2<f32>, dims: vec2<u32>) -> vec2<i32> {
    let limit = vec2<f32>(dims) - vec2<f32>(1.0);
    return vec2<i32>(clamp(floor(coord * vec2<f32>(dims)), vec2<f32>(0.0), limit));
}

fn video_finish(in: QuadVaryings, y: f32, u: f32, v: f32) -> vec4<f32> {
    let sample = vec4<f32>(y, u, v, 1.0);
    let rgb = clamp(
        vec3<f32>(
            dot(video_params.row_r, sample),
            dot(video_params.row_g, sample),
            dot(video_params.row_b, sample),
        ),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    let alpha = in.tint.a * in.params.y * clip_coverage(in.position.xy, in.params.zw);
    if alpha <= 0.0 {
        discard;
    }
    return vec4<f32>(rgb * in.tint.rgb * alpha, alpha);
}

@fragment
fn fs_video_i420_linear(in: QuadVaryings) -> @location(0) vec4<f32> {
    let y = textureSampleLevel(video_y, video_sampler, in.uv, 0.0).r;
    let u = textureSampleLevel(video_u, video_sampler, in.uv, 0.0).r;
    let v = textureSampleLevel(video_v, video_sampler, in.uv, 0.0).r;
    return video_finish(in, y, u, v);
}

@fragment
fn fs_video_i420_nearest(in: QuadVaryings) -> @location(0) vec4<f32> {
    let y = textureLoad(video_y, video_texel(in.uv, textureDimensions(video_y)), 0).r;
    let u = textureLoad(video_u, video_texel(in.uv, textureDimensions(video_u)), 0).r;
    let v = textureLoad(video_v, video_texel(in.uv, textureDimensions(video_v)), 0).r;
    return video_finish(in, y, u, v);
}

@fragment
fn fs_video_nv12_linear(in: QuadVaryings) -> @location(0) vec4<f32> {
    let y = textureSampleLevel(video_y, video_sampler, in.uv, 0.0).r;
    let uv = textureSampleLevel(video_u, video_sampler, in.uv, 0.0).rg;
    return video_finish(in, y, uv.x, uv.y);
}

@fragment
fn fs_video_nv12_nearest(in: QuadVaryings) -> @location(0) vec4<f32> {
    let y = textureLoad(video_y, video_texel(in.uv, textureDimensions(video_y)), 0).r;
    let uv = textureLoad(video_u, video_texel(in.uv, textureDimensions(video_u)), 0).rg;
    return video_finish(in, y, uv.x, uv.y);
}
