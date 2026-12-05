import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;
import bevy_render::view::{
    View,
    depth_ndc_to_view_z,
    direction_world_to_view,
    frag_coord_to_ndc,
    frag_coord_to_uv,
    position_ndc_to_view
};
@if(PALETTE)
import package::palette::palette::nearest_palette_color;

struct PixelEdgesThreshold {
    threshold: f32,
}
@group(0) @binding(0)
var source_texture: texture_2d<f32>;
@group(0) @binding(1)
var depth_texture: texture_2d<f32>;
@group(0) @binding(2)
var<uniform> view: View;
@group(0) @binding(3)
var depth_sampler: sampler;
@group(0) @binding(4)
var<uniform> edges_threshold: PixelEdgesThreshold;

struct PixelCreases {
    lighten: f32,
    crease_threshold: f32,
}
@if(CREASES)
@group(1) @binding(0)
var<uniform> creases_settings: PixelCreases;
@if(CREASES)
@group(1) @binding(1)
var normal_texture: texture_2d<f32>;

struct PixelOutlines {
    darken: f32,
}
@if(OUTLINES)
@group(2) @binding(0)
var<uniform> outlines_settings: PixelOutlines;

@if(PALETTE)
@group(3) @binding(0)
var oklab_palette_texture: texture_2d<f32>;

// Depth logic bugs out at infinite distance.
const EMPTY_RAW_DEPTH: f32 = 1e-6;
const SMALLEST_THRESHOLD: f32 = 1e-6;

fn frag_coord_to_raw_depth(frag_coord_xy: vec2<f32>) -> f32 {
    let raw_depth = textureSampleLevel(
            depth_texture,
            depth_sampler,
            frag_coord_to_uv(frag_coord_xy, view.viewport),
            0.0,
        ).x;
    return max(raw_depth, EMPTY_RAW_DEPTH);
}

fn raw_depth_to_camera_distance(raw_depth: f32) -> f32 {
    return -depth_ndc_to_view_z(raw_depth, view.clip_from_view, view.view_from_clip);
}

fn frag_coord_to_camera_distance(frag_coord: vec4<f32>) -> f32 {
    return raw_depth_to_camera_distance(frag_coord_to_raw_depth(frag_coord.xy));
}

fn frag_coord_to_view_position(frag_coord: vec4<f32>) -> vec3<f32> {
    return position_ndc_to_view(frag_coord_to_ndc(frag_coord, view.viewport), view.view_from_clip);
}

fn frag_coords_distance_at_depth(
    frag_coord_a: vec4<f32>,
    frag_coord_b: vec4<f32>,
    raw_depth: f32,
) -> f32 {
    return distance(
            frag_coord_to_view_position(vec4(frag_coord_a.xy, raw_depth, 0.0)),
            frag_coord_to_view_position(vec4(frag_coord_b.xy, raw_depth, 0.0)),
        );
}

fn frag_coord_clamped_to_image(frag_coord: vec4<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(depth_texture));
    return vec4(clamp(frag_coord.xy, vec2(0.5), size - 0.5), frag_coord.zw);
}

struct NeighborPair {
    neighbor_after: vec4<f32>,
    neighbor_before: vec4<f32>,
    camera_distance_after: f32,
    camera_distance_before: f32,
    // How far behind its neighbours this texel is. 1.0 or more is an edge.
    depth_strength: f32,
}

fn neighbor_pair_along(
    frag_coord: vec4<f32>,
    raw_depth: f32,
    camera_distance: f32,
    axis: vec2<f32>,
) -> NeighborPair {
    let offset = vec4(axis, 0.0, 0.0);
    let neighbor_after = frag_coord_clamped_to_image(frag_coord + offset);
    let neighbor_before = frag_coord_clamped_to_image(frag_coord - offset);
    let camera_distance_after = frag_coord_to_camera_distance(neighbor_after);
    let camera_distance_before = frag_coord_to_camera_distance(neighbor_before);

    let threshold = max(edges_threshold.threshold, SMALLEST_THRESHOLD);

    // Neighbour after and before make 2 texels, divide by 2 for single texel size
    let texel_size = frag_coords_distance_at_depth(neighbor_after, neighbor_before, raw_depth)
        / 2.0;

    // Factor in both neighbours to texel depth so steep slopes don't generate outlines.
    let distance_behind_neighbors = 2.0 * camera_distance - camera_distance_after
        - camera_distance_before;

    return NeighborPair(
            neighbor_after,
            neighbor_before,
            camera_distance_after,
            camera_distance_before,
            distance_behind_neighbors / (threshold * texel_size),
        );
}

@if(OUTLINES)
fn color_to_outline_color(color: vec4<f32>) -> vec4<f32> {
    return vec4(mix(color.rgb, vec3(0.0), outlines_settings.darken), color.a);
}

@if(OUTLINES)
fn closest_neighbor_frag_coord(horizontal: NeighborPair, vertical: NeighborPair) -> vec4<f32> {
    var closest_frag_coord = horizontal.neighbor_after;
    var closest_camera_distance = horizontal.camera_distance_after;
    if horizontal.camera_distance_before < closest_camera_distance {
        closest_frag_coord = horizontal.neighbor_before;
        closest_camera_distance = horizontal.camera_distance_before;
    }
    if vertical.camera_distance_after < closest_camera_distance {
        closest_frag_coord = vertical.neighbor_after;
        closest_camera_distance = vertical.camera_distance_after;
    }
    if vertical.camera_distance_before < closest_camera_distance {
        closest_frag_coord = vertical.neighbor_before;
    }
    return closest_frag_coord;
}

@if(OUTLINES)
fn is_outline(horizontal: NeighborPair, vertical: NeighborPair) -> bool {
    return max(horizontal.depth_strength, vertical.depth_strength) >= 1.0;
}

@if(OUTLINES)
fn neighbors_to_outline_color(horizontal: NeighborPair, vertical: NeighborPair) -> vec4<f32> {
    // Take the colour of the texel in front, not the one behind it.
    let closest_neighbor = closest_neighbor_frag_coord(horizontal, vertical);
    let color = textureLoad(source_texture, vec2<i32>(closest_neighbor.xy), 0);
    return color_to_outline_color(color);
}

@if(CREASES)
fn color_to_crease_color(color: vec4<f32>) -> vec4<f32> {
    return vec4(mix(color.rgb, vec3(1.0), creases_settings.lighten), color.a);
}

@if(CREASES)
fn frag_coord_to_view_normal(frag_coord: vec4<f32>) -> vec3<f32> {
    let world_normal = textureLoad(normal_texture, vec2<i32>(frag_coord.xy), 0).xyz * 2.0 - 1.0;
    return direction_world_to_view(world_normal, view.view_from_world);
}

@if(CREASES)
fn crease_bend(normal: vec3<f32>, neighbors: NeighborPair) -> f32 {
    if abs(neighbors.depth_strength) > 1.0 {
        return 0.0; // Different surface.
    }
    let normal_after = frag_coord_to_view_normal(neighbors.neighbor_after);
    let normal_before = frag_coord_to_view_normal(neighbors.neighbor_before);
    if normal.z < max(normal_after.z, normal_before.z) {
        // Thin creases by picking camera-facing neighbour
        return 0.0;
    }
    return 1.0 - min(dot(normal, normal_after), dot(normal, normal_before));
}

@if(CREASES)
fn is_crease(frag_coord: vec4<f32>, horizontal: NeighborPair, vertical: NeighborPair) -> bool {
    let normal = frag_coord_to_view_normal(frag_coord);
    let threshold = max(creases_settings.crease_threshold, SMALLEST_THRESHOLD);
    return max(crease_bend(normal, horizontal), crease_bend(normal, vertical)) >= threshold;
}

fn color_to_palette_color(color: vec4<f32>) -> vec4<f32> {
    @if(PALETTE) {
        return vec4(nearest_palette_color(color.rgb, oklab_palette_texture), color.a);
    }
    return color;
}

@fragment
fn fragment(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let frag_coord = in.position;
    let scene_color = textureLoad(source_texture, vec2<i32>(frag_coord.xy), 0);
    let raw_depth = frag_coord_to_raw_depth(frag_coord.xy);
    let camera_distance = raw_depth_to_camera_distance(raw_depth);

    let horizontal = neighbor_pair_along(frag_coord, raw_depth, camera_distance, vec2(1.0, 0.0));
    let vertical = neighbor_pair_along(frag_coord, raw_depth, camera_distance, vec2(0.0, 1.0));

    // Outlines take precedence over creases.
    @if(OUTLINES) {
        if is_outline(horizontal, vertical) {
            return color_to_palette_color(neighbors_to_outline_color(horizontal, vertical));
        }
    }
    @if(CREASES) {
        if is_crease(frag_coord, horizontal, vertical) {
            return color_to_palette_color(color_to_crease_color(scene_color));
        }
    }
    return scene_color;
}
