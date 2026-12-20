@group(0) @binding(0) var page: texture_2d<f32>;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var<uniform> rect: vec4<f32>;
struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@vertex fn vertex(@builtin(vertex_index) i:u32) -> Vertex {
    let uv = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let p = rect.xy + uv * rect.zw;
    return Vertex(vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0), uv);
}
@fragment fn fragment(v:Vertex) -> @location(0) vec4<f32> {
    return textureSample(page,linear_sampler,v.uv);
}
// The source carries encoded RGBA8 values. Undo the attachment conversion.
@fragment fn srgb(v:Vertex) -> @location(0) vec4<f32> {
    let c=textureSample(page,linear_sampler,v.uv).rgb;
    let rgb=select(pow((c+0.055)/1.055,vec3<f32>(2.4)),c/12.92,c<=vec3<f32>(0.04045));
    return vec4<f32>(rgb,1.0);
}

struct MeshVertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) shade: vec2<f32>,
};
@vertex fn project(@location(0) p:vec2<f32>, @location(1) uv:vec2<f32>, @location(2) shade:vec2<f32>) -> MeshVertex {
    return MeshVertex(vec4<f32>(p,0.0,1.0),uv,shade);
}
@fragment fn shade_mesh(v:MeshVertex) -> @location(0) vec4<f32> {
    let color=textureSample(page,linear_sampler,v.uv).rgb;
    return vec4<f32>(color*v.shade.x,1.0)*v.shade.y;
}
