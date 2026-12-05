import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_render::color_operations::{linear_rgb_to_oklab, oklab_to_linear_rgb};

@group(0) @binding(0)
var source_texture: texture_2d<f32>;
@group(1) @binding(0)
var oklab_palette_texture: texture_2d<f32>;

fn nearest_palette_color(linear_rgb: vec3<f32>, oklab_palette: texture_2d<f32>) -> vec3<f32> {
    let oklab = linear_rgb_to_oklab(linear_rgb);

    var nearest = textureLoad(oklab_palette, vec2(0, 0), 0).xyz;
    var nearest_distance_squared = dot(oklab - nearest, oklab - nearest);

    let palette_size = textureDimensions(oklab_palette);
    for(var y = 0u; y < palette_size.y; y++) {
        for(var x = 0u; x < palette_size.x; x++) {
            let candidate = textureLoad(oklab_palette, vec2(x, y), 0).xyz;
            let distance_squared = dot(oklab - candidate, oklab - candidate);
            if distance_squared < nearest_distance_squared {
                nearest = candidate;
                nearest_distance_squared = distance_squared;
            }
        }
    }
    return oklab_to_linear_rgb(nearest);
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let source_color = textureLoad(source_texture, vec2<i32>(in.position.xy), 0);
    let palette_color = nearest_palette_color(source_color.rgb, oklab_palette_texture);
    return vec4<f32>(palette_color, source_color.a);
}
