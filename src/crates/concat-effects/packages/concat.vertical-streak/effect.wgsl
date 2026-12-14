struct Params { amount: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0,1.0,progress);
    let delta = vec2<f32>(0.0, 1.0)*params.amount*0.00025*p*(1.0-p);
    var acc = vec4<f32>(0.0);
    for (var i = 0; i < 13; i++) {
        let q = clamp(uv+delta*(f32(i)-6.0),vec2<f32>(0.0),vec2<f32>(1.0));
        acc += mix(from_at(q),to_at(q),p);
    }
    return acc/13.0;
}
