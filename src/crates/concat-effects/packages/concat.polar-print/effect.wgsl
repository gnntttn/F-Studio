struct Params { amount: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let weight = 1.0-smoothstep(0.25,1.0,max(c.r,max(c.g,c.b)));
    let tint = vec3<f32>(0.75, 1.04, 1.22);
    return vec4<f32>(mix(c.rgb,c.rgb*tint,weight*params.amount*0.01),c.a);
}
