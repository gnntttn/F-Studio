struct Params { cells: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let field = dot(abs(fract(uv*frame.size/(frame.size.y/params.cells))-vec2<f32>(0.5)),vec2<f32>(1.0));
    let threshold = mix(field,uv.x,0.4);
    let t = progress*1.08-0.04;
    return mix(from_at(uv),to_at(uv),smoothstep(threshold-0.025,threshold+0.025,t));
}
