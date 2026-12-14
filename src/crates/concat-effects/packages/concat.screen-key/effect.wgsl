struct Params { threshold: f32, softness: f32, blue: f32, spill: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let useBlue = params.blue > 0.5;
    let rgb = select(c.rgb,c.rbg,useBlue);
    let excess = max(0.0,rgb.g-max(rgb.r,rgb.b));
    let matte = smoothstep(params.threshold*0.01,(params.threshold+params.softness)*0.01,excess);
    let clean = rgb-vec3<f32>(0.0,excess*params.spill*0.01,0.0);
    return vec4<f32>(select(clean,clean.rbg,useBlue),c.a*(1.0-matte));
}
