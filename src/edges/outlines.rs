use bevy::{
    material::descriptor::BindGroupLayoutDescriptor,
    prelude::*,
    render::{
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_resource::{
            binding_types::uniform_buffer, BindGroup, BindGroupEntries, BindGroupLayoutEntries,
            PipelineCache, ShaderStages, ShaderType,
        },
        renderer::RenderDevice,
        uniform::{ComponentUniforms, DynamicUniformIndex, UniformComponentPlugin},
        Render, RenderApp,
        RenderSystems::PrepareBindGroups,
    },
};

use crate::edges::PixelEdgesThreshold;

pub(super) fn plugin(app: &mut App) {
    app.add_plugins((
        ExtractComponentPlugin::<PixelOutlines>::default(),
        UniformComponentPlugin::<PixelOutlines>::default(),
    ));

    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app.init_resource::<PixelOutlinesBindGroupLayout>();
        render_app.add_systems(
            Render,
            prepare_pixel_outlines_bind_groups.in_set(PrepareBindGroups),
        );
    }
}

#[derive(Component, Clone, Copy, ExtractComponent, ShaderType)]
#[require(PixelEdgesThreshold)]
#[extract_app(RenderApp)]
#[extract_component_sync_target((Self, PixelOutlinesBindGroup))]
pub struct PixelOutlines {
    pub darken: f32,
}
impl Default for PixelOutlines {
    fn default() -> Self {
        Self { darken: 0.5 }
    }
}

#[derive(Resource)]
pub(super) struct PixelOutlinesBindGroupLayout(pub BindGroupLayoutDescriptor);
impl Default for PixelOutlinesBindGroupLayout {
    fn default() -> Self {
        Self(BindGroupLayoutDescriptor::new(
            "pixel_outlines_layout",
            &BindGroupLayoutEntries::single(
                ShaderStages::FRAGMENT,
                uniform_buffer::<PixelOutlines>(true),
            ),
        ))
    }
}

// Lives on the pixel camera's render-world entity.
#[derive(Component)]
pub struct PixelOutlinesBindGroup {
    pub(super) bind_group: BindGroup,
    pub(super) uniform_index: u32,
}

fn prepare_pixel_outlines_bind_groups(
    mut commands: Commands,
    pixel_outlines_uniforms: Res<ComponentUniforms<PixelOutlines>>,
    render_device: Res<RenderDevice>,
    pixel_outlines_layout: Res<PixelOutlinesBindGroupLayout>,
    pipeline_cache: Res<PipelineCache>,
    pixel_outlines_cameras: Query<
        (Entity, &DynamicUniformIndex<PixelOutlines>),
        With<PixelOutlines>,
    >,
) {
    let Some(pixel_outlines_uniforms_binding) = pixel_outlines_uniforms.uniforms().binding() else {
        return;
    };
    for (entity, uniform_index) in pixel_outlines_cameras.iter() {
        let bind_group = render_device.create_bind_group(
            "pixel_outlines_bind_group",
            &pipeline_cache.get_bind_group_layout(&pixel_outlines_layout.0),
            &BindGroupEntries::single(pixel_outlines_uniforms_binding.clone()),
        );
        commands.entity(entity).insert(PixelOutlinesBindGroup {
            bind_group,
            uniform_index: uniform_index.index(),
        });
    }
}
