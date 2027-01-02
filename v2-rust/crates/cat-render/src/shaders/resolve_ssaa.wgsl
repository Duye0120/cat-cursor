// =============================================================================
// CatCursor 2.0 Pass 2: Ultra-light 2x2 Box Downsample (4x SSAA Resolve)
// Reads 2x intermediate Rgba8Unorm premultiplied buffer via exact textureLoad
// and outputs strict premultiplied RGBA/BGRA with rgb <= a.
// =============================================================================

@group(0) @binding(0) var src_tex: texture_2d<f32>;

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> @builtin(position) vec4<f32> {
    let x = f32((vid << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vid & 2u) * 2.0 - 1.0;
    return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_resolve(@builtin(position) frag_coord: vec4<f32>) -> @location(0) vec4<f32> {
    let base = vec2<i32>(i32(frag_coord.x) * 2, i32(frag_coord.y) * 2);
    let dims = vec2<i32>(textureDimensions(src_tex, 0));
    let max_c = max(dims - vec2<i32>(1, 1), vec2<i32>(0, 0));

    let c0 = textureLoad(src_tex, clamp(base, vec2<i32>(0, 0), max_c), 0);
    let c1 = textureLoad(src_tex, clamp(base + vec2<i32>(1, 0), vec2<i32>(0, 0), max_c), 0);
    let c2 = textureLoad(src_tex, clamp(base + vec2<i32>(0, 1), vec2<i32>(0, 0), max_c), 0);
    let c3 = textureLoad(src_tex, clamp(base + vec2<i32>(1, 1), vec2<i32>(0, 0), max_c), 0);

    let avg = (c0 + c1 + c2 + c3) * 0.25;
    let a = clamp(avg.a, 0.0, 1.0);
    let rgb = clamp(avg.rgb, vec3<f32>(0.0), vec3<f32>(a));
    return vec4<f32>(rgb, a);
}
