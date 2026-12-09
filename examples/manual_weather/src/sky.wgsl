fn shade(input: EffectInput) -> vec4<f32> {
    let warmth = effect_param(input, 0u).x;
    let glow = effect_param(input, 1u).x;
    let rain = effect_param(input, 2u).x;
    let uv = input.uv;
    let t = input.time;

    let top = mix(vec3<f32>(0.04, 0.10, 0.23), vec3<f32>(0.10, 0.24, 0.45), warmth);
    let bottom = mix(vec3<f32>(0.16, 0.28, 0.44), vec3<f32>(0.55, 0.62, 0.70), warmth);
    var color = mix(bottom, top, smoothstep(0.0, 1.0, uv.y));

    let sun = vec2<f32>(0.78, 0.72);
    let distance_to_sun = distance(uv, sun);
    color += vec3<f32>(1.0, 0.74, 0.42) * exp(-distance_to_sun * distance_to_sun * 16.0) * glow * 0.4;

    let cloud = 0.5 + 0.5 * sin(uv.x * 7.0 + t * 0.04) * cos(uv.y * 5.0 - t * 0.03);
    color += vec3<f32>(0.06, 0.07, 0.09) * cloud * (1.0 - uv.y);

    let hills = 0.17 + 0.05 * sin(uv.x * 6.0) + 0.02 * sin(uv.x * 15.0 + 1.0);
    let land = smoothstep(hills, hills + 0.012, uv.y);
    color = mix(color, vec3<f32>(0.05, 0.13, 0.17), land * 0.82);

    let streak = fract(uv.y * 26.0 + t * 0.4 + sin(uv.x * 37.0) * 0.12);
    let drops = step(0.93, streak) * rain * (1.0 - land * 0.6);
    color = mix(color, vec3<f32>(0.68, 0.82, 1.0), drops * 0.3);

    return vec4<f32>(color, input.coverage * input.opacity * 0.32);
}
