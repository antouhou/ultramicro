@group(0) @binding(0) var source: texture_2d<f32>;

@vertex
fn fullscreen(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let corners = array(vec2f(-1, -1), vec2f(3, -1), vec2f(-1, 3));
    return vec4f(corners[i], 0, 1);
}

@fragment
fn premultiply(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let pixel = textureLoad(source, vec2i(pos.xy), 0);
    return vec4f(pixel.rgb * pixel.a, pixel.a);
}

@fragment
fn copy_base(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    return textureLoad(source, vec2i(pos.xy), 0);
}

// Include the edges of odd-sized images in the box filter.
@fragment
fn downsample(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let size = textureDimensions(source);
    let scale = vec2f(size) / vec2f(max(size / 2u, vec2u(1)));
    let lo = floor(pos.xy) * scale;
    let hi = min((floor(pos.xy) + 1.0) * scale, vec2f(size));
    var sum = vec4f(0);
    for (var y = i32(lo.y); y < i32(ceil(hi.y)); y++) {
        for (var x = i32(lo.x); x < i32(ceil(hi.x)); x++) {
            let p = vec2f(f32(x), f32(y));
            let weight = min(hi, p + 1.0) - max(lo, p);
            sum += textureLoad(source, vec2i(x, y), 0) * weight.x * weight.y;
        }
    }
    return sum / (scale.x * scale.y);
}
