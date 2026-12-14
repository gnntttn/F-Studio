struct Params { tl_x: f32, tl_y: f32, tr_x: f32, tr_y: f32, br_x: f32, br_y: f32, bl_x: f32, bl_y: f32 }

fn det2(a: vec2<f32>, b: vec2<f32>) -> f32 { return a.x*b.y - a.y*b.x; }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let a = vec2<f32>(params.tl_x,params.tl_y)*0.01;
    let b = vec2<f32>(1.0,0.0)+vec2<f32>(params.tr_x,params.tr_y)*0.01;
    let c = vec2<f32>(1.0)+vec2<f32>(params.br_x,params.br_y)*0.01;
    let d = vec2<f32>(0.0,1.0)+vec2<f32>(params.bl_x,params.bl_y)*0.01;
    // Solve the projective map backwards so each destination pixel is sampled once.
    let bend = a-b+c-d;
    let div = det2(b-c,d-c);
    let g = det2(bend,d-c)/div;
    let h = det2(b-c,bend)/div;
    let u = b-a+g*(b-uv);
    let v = d-a+h*(d-uv);
    let den = det2(u,v);
    if abs(den) < 0.00001 { return vec4<f32>(0.0); }
    let q = vec2<f32>(det2(uv-a,v),det2(u,uv-a))/den;
    if any(q < vec2<f32>(0.0)) || any(q > vec2<f32>(1.0)) { return vec4<f32>(0.0); }
    return sample(q);
}
