use crate::PIXEL_TEXTURE_FORMAT;
use bevy::{
    asset::{embedded_asset, load_embedded_asset, RenderAssetUsages},
    color::palettes::css::MAGENTA,
    core_pipeline::{tonemapping::tonemapping, Core3d, Core3dSystems, FullscreenShader},
    material::descriptor::{
        BindGroupLayoutDescriptor, CachedRenderPipelineId, FragmentState, RenderPipelineDescriptor,
    },
    prelude::*,
    render::{
        extract_component::{ExtractComponent, ExtractComponentPlugin},
        render_asset::RenderAssets,
        render_resource::{
            binding_types::texture_2d, BindGroup, BindGroupEntries, BindGroupLayoutEntries,
            Extent3d, PipelineCache, RenderPassColorAttachment, RenderPassDescriptor, ShaderStages,
            TextureDimension, TextureFormat, TextureSampleType,
        },
        renderer::{RenderContext, RenderDevice, ViewQuery},
        texture::GpuImage,
        view::ViewTarget,
        Render, RenderApp, RenderStartup,
        RenderSystems::PrepareBindGroups,
    },
};

pub(super) fn plugin(app: &mut App) {
    embedded_asset!(app, "palette.wesl");

    app.add_plugins(ExtractComponentPlugin::<PixelPaletteSnap>::default());
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app.init_resource::<PixelPaletteBindGroupLayout>();
        render_app.add_systems(
            Render,
            prepare_pixel_palette_bind_groups.in_set(PrepareBindGroups),
        );
        render_app
            .add_systems(RenderStartup, init_pixel_palette_pipeline)
            .add_systems(
                Core3d,
                pixel_palette_pass
                    .in_set(Core3dSystems::PostProcess)
                    .after(tonemapping),
            );
    }
}

#[derive(Resource)]
pub(crate) struct PixelPalettePipeline {
    source_layout: BindGroupLayoutDescriptor,
    pipeline_id: CachedRenderPipelineId,
}

fn init_pixel_palette_pipeline(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    fullscreen_shader: Res<FullscreenShader>,
    asset_server: Res<AssetServer>,
    pixel_palette_layout: Res<PixelPaletteBindGroupLayout>,
) {
    let source_layout = BindGroupLayoutDescriptor::new(
        "pixel_palette_source_layout",
        &BindGroupLayoutEntries::single(
            ShaderStages::FRAGMENT,
            texture_2d(TextureSampleType::Float { filterable: false }),
        ),
    );
    let pipeline_id = pipeline_cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("pixel_palette_pipeline".into()),
        layout: vec![source_layout.clone(), pixel_palette_layout.0.clone()],
        vertex: fullscreen_shader.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: load_embedded_asset!(asset_server.as_ref(), "palette.wesl"),
            targets: vec![Some(PIXEL_TEXTURE_FORMAT.into())],
            ..default()
        }),
        ..default()
    });
    commands.insert_resource(PixelPalettePipeline {
        source_layout,
        pipeline_id,
    });
}

pub(crate) fn pixel_palette_pass(
    view: ViewQuery<(&ViewTarget, &PixelPaletteBindGroup)>,
    pixel_palette_pipeline: Res<PixelPalettePipeline>,
    pipeline_cache: Res<PipelineCache>,
    render_device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let (view_target, pixel_palette_bind_group) = view.into_inner();
    let pipeline_id = pixel_palette_pipeline.pipeline_id;
    let Some(pipeline) = pipeline_cache.get_render_pipeline(pipeline_id) else {
        return;
    };
    let post_process = view_target.post_process_write();

    let mut pass = ctx
        .command_encoder()
        .begin_render_pass(&RenderPassDescriptor {
            label: Some("pixel_palette_pass"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: post_process.destination,
                depth_slice: None,
                resolve_target: None,
                ops: default(),
            })],
            ..default()
        });

    pass.set_pipeline(pipeline);

    let source_bind_group = render_device.create_bind_group(
        "pixel_palette_source_bind_group",
        &pipeline_cache.get_bind_group_layout(&pixel_palette_pipeline.source_layout),
        &BindGroupEntries::single(post_process.source),
    );
    pass.set_bind_group(0, &source_bind_group, &[]);

    pass.set_bind_group(1, &pixel_palette_bind_group.bind_group, &[]);
    pass.draw(0..3, 0..1);
}

#[derive(Component, Clone, ExtractComponent)]
#[extract_app(RenderApp)]
#[extract_component_sync_target((Self, PixelPaletteBindGroup))]
pub struct PixelPaletteSnap {
    /// oklab colours in the RGB channels, alpha ignored.
    pub oklab_palette: Handle<Image>,
}
impl PixelPaletteSnap {
    pub fn new(oklab_palette: Handle<Image>) -> Self {
        Self { oklab_palette }
    }
    pub fn from_colors(
        palette: impl IntoIterator<Item = impl Into<Oklaba>>,
        images: &mut Assets<Image>,
    ) -> Self {
        let mut oklab_colors: Vec<Vec4> = palette
            .into_iter()
            .map(|color| color.into().to_vec4())
            .collect();

        if oklab_colors.is_empty() {
            warn!("`PixelPaletteSnap` was created with no colors, using default magenta. Pass at least one color to `PixelPaletteSnap::from_colors`.");
            oklab_colors.push(Oklaba::from(MAGENTA).to_vec4());
        }

        let data = oklab_colors
            .iter()
            .flat_map(Vec4::to_array)
            .flat_map(f32::to_le_bytes)
            .collect();

        let image = Image::new(
            Extent3d {
                width: oklab_colors.len() as u32,
                height: 1,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba32Float,
            RenderAssetUsages::RENDER_WORLD,
        );

        Self::new(images.add(image))
    }
}

#[derive(Resource)]
pub(crate) struct PixelPaletteBindGroupLayout(pub BindGroupLayoutDescriptor);
impl Default for PixelPaletteBindGroupLayout {
    fn default() -> Self {
        Self(BindGroupLayoutDescriptor::new(
            "pixel_palette_layout",
            &BindGroupLayoutEntries::single(
                ShaderStages::FRAGMENT,
                texture_2d(TextureSampleType::Float { filterable: false }),
            ),
        ))
    }
}

// Lives on the pixel camera's render-world entity.
#[derive(Component)]
pub struct PixelPaletteBindGroup {
    pub(crate) bind_group: BindGroup,
}

fn prepare_pixel_palette_bind_groups(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    pixel_palette_layout: Res<PixelPaletteBindGroupLayout>,
    pipeline_cache: Res<PipelineCache>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    pixel_palette_cameras: Query<(Entity, &PixelPaletteSnap)>,
) {
    for (entity, palette_snap) in pixel_palette_cameras.iter() {
        let Some(palette_image) = gpu_images.get(&palette_snap.oklab_palette) else {
            continue;
        };
        let bind_group = render_device.create_bind_group(
            "pixel_palette_bind_group",
            &pipeline_cache.get_bind_group_layout(&pixel_palette_layout.0),
            &BindGroupEntries::single(&palette_image.texture_view),
        );
        commands
            .entity(entity)
            .insert(PixelPaletteBindGroup { bind_group });
    }
}
