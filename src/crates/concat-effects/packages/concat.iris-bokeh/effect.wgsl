struct Params { radius: f32, shine: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let r = params.radius * frame.size.y / 1080.0;
    var sum = vec4<f32>(c.rgb * c.a, c.a);
    var total = 1.0;
    // Golden angle sequence covers a disc without a square kernel.
    for (var i = 0; i < 24; i++) {
        let angle = f32(i) * 2.399963;
        let delta = vec2<f32>(cos(angle), sin(angle)) * sqrt((f32(i)+0.5)/24.0);
        let t = sample(clamp(uv + delta*r/frame.size, vec2<f32>(0.0), vec2<f32>(1.0)));
        let w = 1.0 + params.shine*0.08*smoothstep(0.55,1.0,max(t.r,max(t.g,t.b))) * t.a;
        sum += w * vec4<f32>(t.rgb*t.a,t.a);
        total += w;
    }
    return vec4<f32>(sum.rgb/max(sum.a,0.00001), sum.a/total);
}
