struct Params { shadows: f32, mid: f32, lights: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let y = dot(c.rgb,vec3<f32>(0.2126,0.7152,0.0722));
    let s = mix(params.shadows,params.mid,smoothstep(0.015,0.18,y));
    let gain = mix(s,params.lights,smoothstep(0.18,0.85,y))*0.01;
    return vec4<f32>(max(c.rgb+(c.rgb-vec3<f32>(y))*gain,vec3<f32>(0.0)),c.a);
}
