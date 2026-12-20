//! Pass 2D para reproducir `PALETTE_TO_TRANSPARENT` sobre el framebuffer.
//!
//! El blitter 8bpp de OpenTTD no mezcla un color fijo: busca el color que ya
//! está en destino y lo reemplaza por su entrada correspondiente de la tabla
//! de transparencia. La máscara se renderiza en una cámara separada para que
//! el pass pueda conservar el mapa debajo y aplicar la misma transformación
//! dependiente del destino.

use bevy::asset::RenderAssetUsages;
use bevy::camera::{RenderTarget, visibility::RenderLayers};
use bevy::core_pipeline::{
    Core2dSystems, FullscreenShader, schedule::Core2d as Core2dSchedule, tonemapping::tonemapping,
};
use bevy::ecs::entity::{EntityHashMap, EntityHashSet};
use bevy::prelude::*;
use bevy::render::camera::ExtractedCamera;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    AddressMode, BindGroup, BindGroupEntries, BindGroupLayoutDescriptor, BindGroupLayoutEntries,
    CachedRenderPipelineId, Canonical, ColorTargetState, ColorWrites, FilterMode, FragmentState,
    MipmapFilterMode, Operations, PipelineCache, RenderPassColorAttachment, RenderPassDescriptor,
    RenderPipeline, RenderPipelineDescriptor, Sampler, SamplerBindingType, SamplerDescriptor,
    ShaderStages, Specializer, SpecializerKey, TextureFormat, TextureSampleType, TextureViewId,
    Variants, binding_types::sampler, binding_types::texture_2d,
};
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::texture::GpuImage;
use bevy::render::view::{ExtractedView, ViewTarget};
use bevy::render::{ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::shader::Shader;
use bevy::sprite::{Anchor, SpriteAlphaMode};
use bevy::window::PrimaryWindow;
use openttdrs_core::newgrf_sprites::{
    PALETTE_LOOKUP_TEXTURE_HEIGHT, PALETTE_LOOKUP_TEXTURE_WIDTH, palette_to_transparent_lut_rgba8,
};

use crate::render::{MapDynamicVisual, MapTileChunk, MapVisualLayer};

mod draw_order_trace;
mod sprite_trace;
pub(crate) use sprite_trace::MapSpriteTraceRequest;
#[cfg(test)]
mod projected_depth_tests;

/// Capa reservada para la máscara del vidrio. Las entidades sin `RenderLayers`
/// siguen perteneciendo a la capa 0, que es la cámara principal.
pub(crate) const RAIL_GLASS_RENDER_LAYER: usize = 1;

/// Capa del pase auxiliar que sólo calcula qué píxeles del vidrio quedan
/// delante de los sprites opacos del mapa.
const RAIL_GLASS_OCCLUSION_RENDER_LAYER: usize = 2;

const RAIL_GLASS_SHADER_PATH: &str = "assets/shaders/rail_glass_post_process.wesl";

/// Marca la cámara principal cuyo framebuffer necesita el pass de vidrio.
#[derive(Component, Clone, Copy, Default, ExtractComponent)]
#[extract_app(RenderApp)]
pub(crate) struct RailGlassPostProcessSettings;

#[derive(Component)]
struct RailGlassMaskCamera;

#[derive(Component)]
struct RailGlassOcclusionCamera;

/// Identifica el `Sprite` de mapa que representa una cubierta de vidrio.
///
/// El sprite conserva su backend original para que la cobertura final siga
/// coincidiendo con el atlas. El pase auxiliar crea un proxy con depth test.
#[derive(Component, Clone, Copy)]
pub(crate) struct RailGlassMaskSource;

#[derive(Component, Clone, Copy)]
pub(crate) struct RailGlassMaskProxy {
    pub(crate) source: Entity,
}

struct CachedMaskProxy {
    entity: Entity,
    seen: bool,
    is_glass: Option<bool>,
}

/// Only this system creates mask proxies. Keep their association across frames;
/// entity generations and a live query check also cover chunk remaps/despawns.
#[derive(Default)]
struct RailGlassMaskProxyCache {
    initialized: bool,
    by_source: EntityHashMap<CachedMaskProxy>,
}

type ChangedMaskProxyFilter = (
    With<RailGlassMaskProxy>,
    Or<(
        Changed<Sprite>,
        Changed<Anchor>,
        Changed<Transform>,
        Changed<Visibility>,
        Changed<MapTileChunk>,
    )>,
);

type MaskProxyData = (
    Entity,
    &'static RailGlassMaskProxy,
    &'static mut Sprite,
    &'static mut Anchor,
    &'static mut Transform,
    &'static mut Visibility,
    Option<&'static mut MapTileChunk>,
);

/// Handles compartidos entre el mundo principal y el render world.
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
struct RailGlassPostProcessAssets {
    active: bool,
    mask: Handle<Image>,
    visibility: Handle<Image>,
    lut: Handle<Image>,
}

pub(crate) struct RailGlassCompositorPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct RailGlassProxySync;

impl Plugin for RailGlassCompositorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            ExtractComponentPlugin::<RailGlassPostProcessSettings>::default(),
            ExtractResourcePlugin::<RailGlassPostProcessAssets>::default(),
        ))
        .init_resource::<GlassArea>()
        .add_systems(Startup, setup_rail_glass_targets)
        .add_systems(
            Update,
            (
                update_glass_visibility,
                sync_rail_glass_mask_proxies.run_if(glass_is_active),
                sync_rail_glass_mask_camera,
            )
                .chain()
                .after(crate::bevy_app::UpdateSet::RenderRefresh)
                .in_set(RailGlassProxySync),
        );

        if std::env::var_os("OPENTTDRS_MAP_SPRITE_TRACE_OUT").is_some() {
            app.add_systems(
                PostUpdate,
                sprite_trace::export_requested_sprite_trace
                    .after(bevy::transform::TransformSystems::Propagate)
                    .after(bevy::camera::visibility::VisibilitySystems::MarkNewlyHiddenEntitiesInvisible),
            );
        }

        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };

        if std::env::var_os("OPENTTDRS_MAP_SPRITE_TRACE_MASK_ORDER").is_some() {
            render_app
                .init_resource::<draw_order_trace::PendingDrawOrderRequests>()
                .add_systems(ExtractSchedule, draw_order_trace::extract_requests)
                .add_systems(
                    Render,
                    draw_order_trace::export_requested_draw_order
                        .after(RenderSystems::PrepareBindGroups)
                        .before(RenderSystems::Render),
                );
        }

        render_app
            .add_systems(RenderStartup, init_rail_glass_pipeline)
            .add_systems(
                Render,
                prepare_rail_glass_pipelines.in_set(RenderSystems::Prepare),
            )
            .add_systems(
                Core2dSchedule,
                apply_rail_glass_post_process
                    .in_set(Core2dSystems::PostProcess)
                    .before(tonemapping),
            );
    }
}

fn mask_sprite_from_source(source: &Sprite, is_glass: bool) -> Sprite {
    Sprite {
        image: source.image.clone(),
        texture_atlas: source.texture_atlas.clone(),
        color: if is_glass {
            // Rojo = fragmento de vidrio que ganó el depth test.
            Color::srgb(1.0, 0.0, 0.0)
        } else {
            // Los oclusores sólo escriben profundidad.
            Color::srgb(0.0, 0.0, 0.0)
        },
        flip_x: source.flip_x,
        flip_y: source.flip_y,
        custom_size: source.custom_size,
        rect: source.rect,
        image_mode: source.image_mode.clone(),
        alpha_mode: SpriteAlphaMode::Mask(0.5),
    }
}

fn mask_sprite_matches_source(mask: &Sprite, source: &Sprite, is_glass: bool) -> bool {
    mask.image == source.image
        && mask.texture_atlas == source.texture_atlas
        && mask.color
            == if is_glass {
                Color::srgb(1.0, 0.0, 0.0)
            } else {
                Color::srgb(0.0, 0.0, 0.0)
            }
        && mask.flip_x == source.flip_x
        && mask.flip_y == source.flip_y
        && mask.custom_size == source.custom_size
        && mask.rect == source.rect
        && mask.image_mode == source.image_mode
        && mask.alpha_mode == SpriteAlphaMode::Mask(0.5)
}

/// Duplica los sprites de mapa en una cámara auxiliar con depth test.
///
/// El resultado de este pase no se usa como cobertura: sólo indica si el
/// vidrio ganó frente a un sprite normal. La cobertura continúa viniendo de
/// la cámara original `Sprite`, que conserva exactamente el muestreo del atlas.
#[allow(clippy::too_many_arguments)] // sistemas ECS y recursos de atlas opcionales
fn sync_rail_glass_mask_proxies(
    mut commands: Commands,
    mut cache: Local<RailGlassMaskProxyCache>,
    area: Option<Res<GlassArea>>,
    images: Option<Res<Assets<Image>>>,
    layouts: Option<Res<Assets<TextureAtlasLayout>>>,
    sources: Query<
        (
            Entity,
            Ref<Sprite>,
            Ref<Anchor>,
            Ref<Transform>,
            Ref<Visibility>,
            Option<Ref<MapTileChunk>>,
            Option<&RailGlassMaskSource>,
        ),
        (
            Or<(With<MapVisualLayer>, With<MapDynamicVisual>)>,
            Without<RailGlassMaskProxy>,
        ),
    >,
    mut proxy_queries: ParamSet<(Query<Entity, ChangedMaskProxyFilter>, Query<MaskProxyData>)>,
    mut changed_proxies: Local<EntityHashSet>,
) {
    let _measurement = crate::performance::measure(crate::performance::Phase::Glass);
    let area = area.as_ref().and_then(|a| a.0);
    changed_proxies.clear();
    changed_proxies.extend(proxy_queries.p0().iter());
    let mut proxies = proxy_queries.p1();
    if !cache.initialized {
        for (entity, proxy, ..) in &mut proxies {
            cache.by_source.insert(
                proxy.source,
                CachedMaskProxy {
                    entity,
                    seen: false,
                    is_glass: None,
                },
            );
        }
        cache.initialized = true;
    }

    for (
        source_entity,
        source_sprite,
        source_anchor,
        source_transform,
        source_visibility,
        source_chunk,
        glass_source,
    ) in &sources
    {
        // Sólo las geometrías que cubren algún píxel de vidrio pueden
        // ocluirlo. El área usa coordenadas del mapa, no de la ventana.
        if let Some(area) = area
            && let Some(size) = super::house_viewport_sort::sprite_render_size(
                &source_sprite,
                images.as_deref(),
                layouts.as_deref(),
            )
            && !glass_intersects_view(
                area.half_size(),
                source_transform.translation.truncate() - area.center(),
                size,
                &source_transform,
                *source_anchor,
            )
        {
            continue;
        }
        // Stable sources still participate in liveness and keep their proxy.
        // A changed-proxy scan catches external edits without fetching every
        // mutable component tuple. The live query check also repairs despawns
        // or removal of a required proxy component.
        if let Some(cached) = cache.by_source.get_mut(&source_entity)
            && cached.is_glass == Some(glass_source.is_some())
            && !source_sprite.is_changed()
            && !source_anchor.is_changed()
            && !source_transform.is_changed()
            && !source_visibility.is_changed()
            && !source_chunk.as_ref().is_some_and(DetectChanges::is_changed)
            && !changed_proxies.contains(&cached.entity)
            && proxies.contains(cached.entity)
        {
            cached.seen = true;
            continue;
        }
        if let Some(cached) = cache.by_source.get_mut(&source_entity)
            && let Ok((
                _,
                _,
                mut proxy_sprite,
                mut proxy_anchor,
                mut proxy_transform,
                mut proxy_visibility,
                proxy_chunk,
            )) = proxies.get_mut(cached.entity)
        {
            cached.seen = true;
            let is_glass = glass_source.is_some();
            let initialize = cached.is_glass.is_none();
            // Compare the borrowed fields before cloning handles/atlas/mode.
            // Proxy change ticks detect external edits. Remember classification
            // separately: removing the glass marker does not change the Sprite.
            if (source_sprite.is_changed()
                || proxy_sprite.is_changed()
                || cached.is_glass != Some(is_glass))
                && !mask_sprite_matches_source(&proxy_sprite, &source_sprite, is_glass)
            {
                *proxy_sprite = mask_sprite_from_source(&source_sprite, is_glass);
            }
            cached.is_glass = Some(is_glass);
            if (initialize || source_anchor.is_changed() || proxy_anchor.is_changed())
                && *proxy_anchor != *source_anchor
            {
                *proxy_anchor = *source_anchor;
            }
            if (initialize || source_transform.is_changed() || proxy_transform.is_changed())
                && *proxy_transform != *source_transform
            {
                *proxy_transform = *source_transform;
            }
            if (initialize || source_visibility.is_changed() || proxy_visibility.is_changed())
                && *proxy_visibility != *source_visibility
            {
                *proxy_visibility = *source_visibility;
            }
            if let (Some(source_chunk), Some(mut proxy_chunk)) = (source_chunk, proxy_chunk)
                && (initialize || source_chunk.is_changed() || proxy_chunk.is_changed())
                && *proxy_chunk != *source_chunk
            {
                *proxy_chunk = *source_chunk;
            }
            continue;
        }

        let proxy_entity = commands
            .spawn((
                RailGlassMaskProxy {
                    source: source_entity,
                },
                MapVisualLayer,
                mask_sprite_from_source(&source_sprite, glass_source.is_some()),
                *source_anchor,
                *source_transform,
                *source_visibility,
                RenderLayers::layer(RAIL_GLASS_OCCLUSION_RENDER_LAYER),
            ))
            .id();
        if let Some(source_chunk) = source_chunk {
            commands.entity(proxy_entity).insert(*source_chunk);
        }
        cache.by_source.insert(
            source_entity,
            CachedMaskProxy {
                entity: proxy_entity,
                seen: true,
                is_glass: Some(glass_source.is_some()),
            },
        );
    }

    cache.by_source.retain(|_, cached| {
        let live = cached.seen;
        cached.seen = false;
        if !live && proxies.contains(cached.entity) {
            commands.entity(cached.entity).despawn();
        }
        live
    });
}

fn setup_rail_glass_targets(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    windows: Query<&Window, With<PrimaryWindow>>,
) {
    let Some(window) = windows.iter().next() else {
        // Headless tests do not have a render target and do not materialize
        // the world camera, so there is nothing to configure here.
        return;
    };
    let (width, height) = physical_window_size(window);
    let mask = images.add(Image::new_target_texture(
        width,
        height,
        TextureFormat::Rgba8Unorm,
        None,
    ));
    let visibility = images.add(Image::new_target_texture(
        width,
        height,
        TextureFormat::Rgba8Unorm,
        None,
    ));
    let lut = images.add(Image::new(
        bevy::render::render_resource::Extent3d {
            width: PALETTE_LOOKUP_TEXTURE_WIDTH,
            height: PALETTE_LOOKUP_TEXTURE_HEIGHT,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        palette_to_transparent_lut_rgba8(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    ));
    commands.insert_resource(RailGlassPostProcessAssets {
        active: false,
        mask: mask.clone(),
        visibility: visibility.clone(),
        lut,
    });
    commands.spawn((
        Camera2d,
        Msaa::Off,
        RailGlassMaskCamera,
        Camera {
            order: -100,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::srgba(0.0, 0.0, 0.0, 0.0)),
            ..default()
        },
        RenderTarget::from(mask),
        RenderLayers::layer(RAIL_GLASS_RENDER_LAYER),
        Transform::default(),
        Projection::Orthographic(OrthographicProjection::default_2d()),
    ));
    commands.spawn((
        Camera2d,
        Msaa::Off,
        RailGlassOcclusionCamera,
        Camera {
            order: -101,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::srgba(0.0, 0.0, 0.0, 0.0)),
            ..default()
        },
        RenderTarget::from(visibility),
        RenderLayers::layer(RAIL_GLASS_OCCLUSION_RENDER_LAYER),
        Transform::default(),
        Projection::Orthographic(OrthographicProjection::default_2d()),
    ));
}

fn physical_window_size(window: &Window) -> (u32, u32) {
    (
        window.physical_width().max(1),
        window.physical_height().max(1),
    )
}

// Sólo el vidrio puede cambiar la imagen final. Si ninguna cubierta toca
// la vista, evitar ambas pasadas y la copia de oclusores. El sistema de
// proxies conserva su último tick de ejecución para resincronizar al volver.
fn glass_is_active(targets: Option<Res<RailGlassPostProcessAssets>>) -> bool {
    targets.is_some_and(|t| t.active)
}

fn glass_intersects_view(
    half: Vec2,
    offset: Vec2,
    size: Vec2,
    transform: &Transform,
    anchor: Anchor,
) -> bool {
    // Envolvente conservadora para cualquier rotación y ancla. Dos píxeles
    // de tolerancia ya están incluidos en el semiancho de la vista.
    let radius =
        ((anchor.as_vec().abs() + Vec2::splat(0.5)) * size * transform.scale.truncate()).length();
    !offset.abs().cmpgt(half + radius).any()
}

/// Área de oclusión en coordenadas del mundo. Un recurso ausente o sin
/// límites conserva todos los proxies para pruebas, atlas pendientes y trazas.
#[derive(Resource, Default)]
struct GlassArea(Option<Rect>);

#[allow(clippy::too_many_arguments)]
fn update_glass_visibility(
    targets: Option<ResMut<RailGlassPostProcessAssets>>,
    mut area: ResMut<GlassArea>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Transform, &Projection), With<crate::render::PrimaryGameCamera>>,
    glass: Query<(&Sprite, &Transform, &Anchor, &Visibility), With<RailGlassMaskSource>>,
    images: Res<Assets<Image>>,
    layouts: Res<Assets<TextureAtlasLayout>>,
    mut trace: Local<Option<bool>>,
) {
    let Some(mut targets) = targets else { return };
    area.0 = None;
    if !*trace.get_or_insert_with(|| std::env::var_os("OPENTTDRS_MAP_SPRITE_TRACE_OUT").is_some())
        && let (Ok(window), Ok((camera, Projection::Orthographic(projection)))) =
            (windows.single(), cameras.single())
    {
        let half = (window.size() * 0.5 + Vec2::splat(2.0)) * projection.scale;
        let mut bounds: Option<Rect> = None;
        for (sprite, transform, anchor, visibility) in &glass {
            if *visibility == Visibility::Hidden {
                continue;
            }
            let Some(size) = super::house_viewport_sort::sprite_render_size(
                sprite,
                Some(&images),
                Some(&layouts),
            ) else {
                targets.active = true;
                return;
            };
            let pos = transform.translation.truncate();
            if glass_intersects_view(
                half,
                pos - camera.translation.truncate(),
                size,
                transform,
                *anchor,
            ) {
                let radius = ((anchor.as_vec().abs() + Vec2::splat(0.5))
                    * size
                    * transform.scale.truncate())
                .length();
                let roof =
                    Rect::from_center_half_size(pos, Vec2::splat(radius + projection.scale * 2.0));
                bounds = Some(bounds.map_or(roof, |b| b.union(roof)));
            }
        }
        if targets.active != bounds.is_some() {
            targets.active = bounds.is_some();
        }
        area.0 = bounds;
    } else if !targets.active {
        targets.active = true;
    }
}

fn sync_rail_glass_mask_camera(
    targets: Option<Res<RailGlassPostProcessAssets>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    proxies: Query<(&Transform, &Visibility), (With<RailGlassMaskProxy>, Without<Camera>)>,
    mut cameras: ParamSet<(
        Query<(&Transform, &Projection), With<crate::render::PrimaryGameCamera>>,
        Query<(&mut Camera, &mut Transform, &mut Projection), With<RailGlassMaskCamera>>,
        Query<(&mut Camera, &mut Transform, &mut Projection), With<RailGlassOcclusionCamera>>,
    )>,
) {
    let Ok((primary_transform, primary_projection)) = cameras
        .p0()
        .single()
        .map(|(transform, projection)| (*transform, projection.clone()))
    else {
        return;
    };

    let Some(targets) = targets.filter(|t| t.active) else {
        if let Ok((mut mask_camera, ..)) = cameras.p1().single_mut() {
            mask_camera.is_active = false;
        }
        if let Ok((mut occlusion_camera, ..)) = cameras.p2().single_mut() {
            occlusion_camera.is_active = false;
        }
        return;
    };
    if let Some(window) = windows.iter().next() {
        let (width, height) = physical_window_size(window);
        for handle in [&targets.mask, &targets.visibility] {
            if images
                .get(handle)
                .is_some_and(|i| (i.width(), i.height()) != (width, height))
                && let Some(mut target) = images.get_mut(handle)
            {
                *target = Image::new_target_texture(width, height, TextureFormat::Rgba8Unorm, None);
            }
        }
    }

    {
        let mut mask_query = cameras.p1();
        let Ok((mut mask_camera, mut mask_transform, mut mask_projection)) =
            mask_query.single_mut()
        else {
            return;
        };
        mask_camera.is_active = true;
        *mask_transform = primary_transform;
        *mask_projection = primary_projection.clone();
    }
    {
        let mut occlusion_query = cameras.p2();
        let Ok((mut occlusion_camera, mut occlusion_transform, mut occlusion_projection)) =
            occlusion_query.single_mut()
        else {
            return;
        };
        occlusion_camera.is_active = true;
        *occlusion_transform = primary_transform;
        *occlusion_projection = primary_projection;
        fit_occlusion_depth(
            &mut occlusion_transform,
            &mut occlusion_projection,
            proxies
                .iter()
                .filter(|(_, visibility)| **visibility != Visibility::Hidden)
                .map(|(transform, _)| transform.translation.z),
        );
    }
}

/// Mask parents and children can be only a few float steps apart. The main
/// camera's large depth range and translation collapse them to the same GPU
/// depth, making alpha-mask batching determine which one wins. Keep X/Y and
/// zoom unchanged while fitting this auxiliary camera to the mask geometry.
fn fit_occlusion_depth(
    transform: &mut Transform,
    projection: &mut Projection,
    depths: impl Iterator<Item = f32>,
) {
    let Projection::Orthographic(projection) = projection else {
        return;
    };
    let (min, max) = depths
        .filter(|depth| depth.is_finite())
        .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), z| {
            (min.min(z), max.max(z))
        });
    if min.is_finite() && max.is_finite() {
        transform.translation.z = max + 1.0;
        projection.near = 0.0;
        projection.far = max - min + 2.0;
    }
}

#[derive(Resource)]
struct RailGlassPostProcessPipeline {
    layout: BindGroupLayoutDescriptor,
    sampler: Sampler,
    variants: Variants<RenderPipeline, RailGlassPipelineSpecializer>,
}

struct RailGlassPipelineSpecializer;

#[derive(PartialEq, Eq, Hash, Clone, Copy, SpecializerKey)]
struct RailGlassPipelineKey {
    target_format: TextureFormat,
}

impl Specializer<RenderPipeline> for RailGlassPipelineSpecializer {
    type Key = RailGlassPipelineKey;

    fn specialize(
        &self,
        key: Self::Key,
        descriptor: &mut RenderPipelineDescriptor,
    ) -> Result<Canonical<Self::Key>, BevyError> {
        let fragment = descriptor.fragment_mut()?;
        fragment.set_target(
            0,
            ColorTargetState {
                format: key.target_format,
                blend: None,
                write_mask: ColorWrites::ALL,
            },
        );
        Ok(key)
    }
}

fn init_rail_glass_pipeline(
    mut commands: Commands,
    render_device: Res<RenderDevice>,
    asset_server: Res<AssetServer>,
    fullscreen_shader: Res<FullscreenShader>,
) {
    let layout = BindGroupLayoutDescriptor::new(
        "rail_glass_post_process_bind_group_layout",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::FRAGMENT,
            (
                texture_2d(TextureSampleType::Float { filterable: false }),
                sampler(SamplerBindingType::NonFiltering),
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(TextureSampleType::Float { filterable: false }),
                texture_2d(TextureSampleType::Float { filterable: false }),
            ),
        ),
    );
    let sampler = render_device.create_sampler(&SamplerDescriptor {
        address_mode_u: AddressMode::ClampToEdge,
        address_mode_v: AddressMode::ClampToEdge,
        address_mode_w: AddressMode::ClampToEdge,
        mag_filter: FilterMode::Nearest,
        min_filter: FilterMode::Nearest,
        mipmap_filter: MipmapFilterMode::Nearest,
        ..default()
    });
    let shader = asset_server.load::<Shader>(RAIL_GLASS_SHADER_PATH);
    let descriptor = RenderPipelineDescriptor {
        label: Some("rail_glass_post_process_pipeline".into()),
        layout: vec![layout.clone()],
        vertex: fullscreen_shader.to_vertex_state(),
        fragment: Some(FragmentState {
            shader,
            targets: vec![Some(ColorTargetState {
                format: TextureFormat::Rgba8UnormSrgb,
                blend: None,
                write_mask: ColorWrites::ALL,
            })],
            ..default()
        }),
        ..default()
    };
    commands.insert_resource(RailGlassPostProcessPipeline {
        layout,
        sampler,
        variants: Variants::new(RailGlassPipelineSpecializer, descriptor),
    });
}

#[derive(Component)]
struct RailGlassPostProcessPipelineId(CachedRenderPipelineId);

fn prepare_rail_glass_pipelines(
    mut commands: Commands,
    pipeline_cache: Res<PipelineCache>,
    mut pipeline: ResMut<RailGlassPostProcessPipeline>,
    views: Query<
        (
            Entity,
            &ExtractedView,
            Option<&RailGlassPostProcessSettings>,
        ),
        With<ExtractedCamera>,
    >,
) -> Result<(), BevyError> {
    for (entity, view, settings) in &views {
        if settings.is_none() {
            continue;
        }
        let pipeline_id = pipeline.variants.specialize(
            &pipeline_cache,
            RailGlassPipelineKey {
                target_format: view.target_format,
            },
        )?;
        commands
            .entity(entity)
            .insert(RailGlassPostProcessPipelineId(pipeline_id));
    }
    Ok(())
}

#[derive(Default)]
struct RailGlassBindGroupCache {
    key: Option<(TextureViewId, TextureViewId, TextureViewId, TextureViewId)>,
    bind_group: Option<BindGroup>,
}

#[allow(clippy::too_many_arguments)] // sistema de render ECS: bind group y pass requieren recursos separados
fn apply_rail_glass_post_process(
    view: ViewQuery<
        (&ViewTarget, &RailGlassPostProcessPipelineId),
        With<RailGlassPostProcessSettings>,
    >,
    assets: Option<Res<RailGlassPostProcessAssets>>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    pipeline: Option<Res<RailGlassPostProcessPipeline>>,
    pipeline_cache: Res<PipelineCache>,
    render_device: Res<RenderDevice>,
    mut cache: Local<RailGlassBindGroupCache>,
    mut ctx: RenderContext,
) {
    let Some(assets) = assets.filter(|t| t.active) else {
        return;
    };
    let Some(pipeline_resource) = pipeline else {
        return;
    };
    let (view_target, pipeline_id) = view.into_inner();
    let Some(render_pipeline) = pipeline_cache.get_render_pipeline(pipeline_id.0) else {
        return;
    };
    let Some(mask) = gpu_images.get(&assets.mask) else {
        return;
    };
    let Some(visibility) = gpu_images.get(&assets.visibility) else {
        return;
    };
    let Some(lut) = gpu_images.get(&assets.lut) else {
        return;
    };

    let post_process = view_target.post_process_write();
    let key = (
        post_process.source.id(),
        mask.texture_view.id(),
        visibility.texture_view.id(),
        lut.texture_view.id(),
    );
    if cache.key != Some(key) {
        cache.bind_group = Some(render_device.create_bind_group(
            "rail_glass_post_process_bind_group",
            &pipeline_cache.get_bind_group_layout(&pipeline_resource.layout),
            &BindGroupEntries::sequential((
                post_process.source,
                &pipeline_resource.sampler,
                &mask.texture_view,
                &visibility.texture_view,
                &lut.texture_view,
            )),
        ));
        cache.key = Some(key);
    }
    let Some(bind_group) = cache.bind_group.as_ref() else {
        return;
    };

    let pass_descriptor = RenderPassDescriptor {
        label: Some("rail_glass_post_process_pass"),
        color_attachments: &[Some(RenderPassColorAttachment {
            view: post_process.destination,
            depth_slice: None,
            resolve_target: None,
            ops: Operations::default(),
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    };
    let mut render_pass = ctx.command_encoder().begin_render_pass(&pass_descriptor);
    render_pass.set_pipeline(render_pipeline);
    render_pass.set_bind_group(0, bind_group, &[]);
    render_pass.draw(0..3, 0..1);
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::{BTreeMap, HashMap};

    use super::*;

    #[test]
    fn glass_culling_preserves_cover_at_the_edge_even_with_an_offset_anchor() {
        let half = Vec2::new(320., 240.);
        let size = Vec2::new(72., 16.);
        let transform = Transform::default();
        assert!(glass_intersects_view(
            half,
            Vec2::new(390., 0.),
            size,
            &transform,
            Anchor::CENTER_RIGHT
        ));
        assert!(!glass_intersects_view(
            half,
            Vec2::new(430., 0.),
            size,
            &transform,
            Anchor::CENTER_RIGHT
        ));
    }

    #[test]
    fn fitted_mask_depth_preserves_xy_zoom_and_distinguishes_close_surfaces() {
        use bevy::camera::CameraProjection;

        let mut transform = Transform::from_xyz(120.0, -80.0, 999.9);
        let mut projection = Projection::Orthographic(OrthographicProjection {
            scale: 8.0,
            ..OrthographicProjection::default_2d()
        });
        let parent = 1.031;
        let child = parent + 0.000_005;
        fit_occlusion_depth(&mut transform, &mut projection, [parent, child].into_iter());
        let Projection::Orthographic(projection) = projection else {
            unreachable!();
        };
        assert_eq!(transform.translation.truncate(), Vec2::new(120.0, -80.0));
        assert_eq!(projection.scale, 8.0);
        assert_eq!(projection.near, 0.0);
        let clip_from_world = projection.get_clip_from_view() * transform.to_matrix().inverse();
        let parent_depth = (clip_from_world * Vec4::new(120.0, -80.0, parent, 1.0)).z;
        let child_depth = (clip_from_world * Vec4::new(120.0, -80.0, child, 1.0)).z;
        assert!(child_depth > parent_depth);
        for z in [parent, child] {
            let distance = transform.translation.z - z;
            assert!(distance > projection.near && distance < projection.far);
        }
    }

    #[test]
    fn empty_or_invalid_mask_depths_keep_the_primary_projection() {
        let original_transform = Transform::from_xyz(1.0, 2.0, 999.9);
        let original_projection = Projection::Orthographic(OrthographicProjection::default_2d());
        for depths in [vec![], vec![f32::NAN, f32::INFINITY]] {
            let mut transform = original_transform;
            let mut projection = original_projection.clone();
            fit_occlusion_depth(&mut transform, &mut projection, depths.into_iter());
            assert_eq!(transform, original_transform);
            let Projection::Orthographic(projection) = projection else {
                unreachable!();
            };
            let Projection::Orthographic(original) = &original_projection else {
                unreachable!();
            };
            assert_eq!(projection.near, original.near);
            assert_eq!(projection.far, original.far);
        }
    }

    #[derive(Component)]
    struct SourceId(u32);

    #[derive(Debug, PartialEq)]
    struct MaskState {
        sprite: Sprite,
        anchor: Anchor,
        transform: Transform,
        visibility: Visibility,
        chunk: Option<MapTileChunk>,
        layers: RenderLayers,
    }

    fn spawn_source(world: &mut World, id: u32, image: &Handle<Image>) {
        let mut source = world.spawn((
            SourceId(id),
            MapVisualLayer,
            Sprite::from_image(image.clone()),
            Anchor::CENTER,
            Transform::from_xyz(id as f32, 7.0, 3.0),
            Visibility::Inherited,
        ));
        if id.is_multiple_of(2) {
            source.insert(MapTileChunk { cx: id / 2, cy: 3 });
        }
        if id.is_multiple_of(3) {
            source.insert(RailGlassMaskSource);
        }
        if id.is_multiple_of(4) {
            source.insert(MapDynamicVisual);
        }
    }

    fn mutate_sources(world: &mut World, phase: u32, images: &[Handle<Image>; 2]) {
        let sources: Vec<_> = world
            .query::<(Entity, &SourceId)>()
            .iter(world)
            .map(|(entity, id)| (entity, id.0))
            .collect();
        for (entity, id) in sources {
            match phase % 16 {
                0 => {
                    let mut sprite = world.get_mut::<Sprite>(entity).unwrap();
                    sprite.flip_x = !sprite.flip_x;
                    sprite.flip_y = id.is_multiple_of(2);
                    sprite.color = Color::srgba(0.2, 0.3, 0.4, 0.5);
                }
                1 => {
                    let mut sprite = world.get_mut::<Sprite>(entity).unwrap();
                    sprite.custom_size = Some(Vec2::new(10.0 + id as f32, 13.0));
                    sprite.rect = Some(Rect::new(1.0, 2.0, 8.0, 9.0));
                }
                2 => {
                    world.entity_mut(entity).insert((
                        Anchor(Vec2::new(0.3, -0.2)),
                        Transform::from_xyz(id as f32 + phase as f32, 11.0, -2.0),
                    ));
                }
                3 => {
                    if world.get::<RailGlassMaskSource>(entity).is_some() {
                        world.entity_mut(entity).remove::<RailGlassMaskSource>();
                    } else {
                        world.entity_mut(entity).insert(RailGlassMaskSource);
                    }
                }
                4 => {
                    world.entity_mut(entity).insert(if id.is_multiple_of(2) {
                        Visibility::Hidden
                    } else {
                        Visibility::Visible
                    });
                }
                5 => {
                    world.entity_mut(entity).remove::<MapTileChunk>();
                }
                6 => {
                    world
                        .entity_mut(entity)
                        .insert(MapTileChunk { cx: phase, cy: id });
                }
                7 => {
                    let mut sprite = world.get_mut::<Sprite>(entity).unwrap();
                    sprite.image = images[1].clone();
                    sprite.texture_atlas = Some(TextureAtlas {
                        layout: Handle::default(),
                        index: id as usize,
                    });
                }
                8 => {
                    world.get_mut::<Sprite>(entity).unwrap().image_mode = SpriteImageMode::Tiled {
                        tile_x: true,
                        tile_y: id.is_multiple_of(2),
                        stretch_value: 1.5,
                    };
                }
                9 => {
                    world.entity_mut(entity).remove::<MapVisualLayer>();
                }
                10 => {
                    world.entity_mut(entity).insert(MapVisualLayer);
                }
                11 => {
                    let proxy = world
                        .query::<(Entity, &RailGlassMaskProxy)>()
                        .iter(world)
                        .find(|(_, proxy)| proxy.source == entity)
                        .map(|(proxy_entity, _)| proxy_entity);
                    if let Some(proxy) = proxy {
                        world.despawn(proxy);
                    }
                }
                12 => {
                    world.entity_mut(entity).remove::<Sprite>();
                }
                13 => {
                    world
                        .entity_mut(entity)
                        .insert(Sprite::from_image(images[0].clone()));
                }
                14 => {
                    world.despawn(entity);
                    spawn_source(world, id, &images[0]);
                }
                _ => {}
            }
        }
    }

    fn mask_states(world: &mut World) -> BTreeMap<u32, MaskState> {
        let mut query = world.query::<(
            &RailGlassMaskProxy,
            &Sprite,
            &Anchor,
            &Transform,
            &Visibility,
            Option<&MapTileChunk>,
            &RenderLayers,
        )>();
        let mut result = BTreeMap::new();
        for (proxy, sprite, anchor, transform, visibility, chunk, layers) in query.iter(world) {
            let id = world
                .get::<SourceId>(proxy.source)
                .expect("no mask may outlive its source")
                .0;
            assert!(
                result
                    .insert(
                        id,
                        MaskState {
                            sprite: sprite.clone(),
                            anchor: *anchor,
                            transform: *transform,
                            visibility: *visibility,
                            chunk: chunk.copied(),
                            layers: layers.clone(),
                        }
                    )
                    .is_none(),
                "one mask per source"
            );
        }
        result
    }

    #[test]
    fn persistent_masks_match_legacy_across_source_and_proxy_lifecycles() {
        let mut assets = Assets::<Image>::default();
        let images = [assets.add(Image::default()), assets.add(Image::default())];
        let mut legacy = App::new();
        legacy.add_systems(Update, sync_legacy);
        let mut cached = App::new();
        cached.add_systems(Update, sync_rail_glass_mask_proxies);
        for app in [&mut legacy, &mut cached] {
            for id in 0..64 {
                spawn_source(app.world_mut(), id, &images[0]);
            }
            app.update();
        }
        assert_eq!(
            mask_states(legacy.world_mut()),
            mask_states(cached.world_mut())
        );
        for phase in 0..48 {
            for app in [&mut legacy, &mut cached] {
                mutate_sources(app.world_mut(), phase, &images);
                app.update();
            }
            assert_eq!(
                mask_states(legacy.world_mut()),
                mask_states(cached.world_mut()),
                "phase {phase}"
            );
        }
        assert_eq!(mask_states(cached.world_mut()).len(), 64);
    }

    #[test]
    fn persistent_masks_preserve_liveness_when_a_source_index_is_reused() {
        let mut assets = Assets::<Image>::default();
        let images = [assets.add(Image::default()), assets.add(Image::default())];
        let mut legacy = App::new();
        legacy.add_systems(Update, sync_legacy);
        let mut cached = App::new();
        cached.add_systems(Update, sync_rail_glass_mask_proxies);
        for app in [&mut legacy, &mut cached] {
            spawn_source(app.world_mut(), 0, &images[0]);
            app.update();
            app.update();
            let source = app
                .world_mut()
                .query_filtered::<Entity, With<SourceId>>()
                .single(app.world())
                .unwrap();
            // Both associations coexist until cleanup. The old source must
            // neither reuse the replacement's link nor clear it during retain.
            let replacement = app.world_mut().despawn_no_free(source).unwrap();
            assert_eq!(source.index_u32(), replacement.index_u32());
            assert_ne!(source, replacement);
            app.world_mut()
                .spawn_at(
                    replacement,
                    (
                        SourceId(1),
                        MapVisualLayer,
                        Sprite::from_image(images[1].clone()),
                        Anchor::TOP_LEFT,
                        Transform::from_xyz(19.0, 23.0, 29.0),
                        Visibility::Visible,
                    ),
                )
                .unwrap();
            app.update();
            app.update();
        }
        assert_eq!(
            mask_states(legacy.world_mut()),
            mask_states(cached.world_mut())
        );
        assert_eq!(mask_states(cached.world_mut()).len(), 1);
        // Removal is detected from current query membership, including when
        // component-removal messages have already expired before this system.
        for app in [&mut legacy, &mut cached] {
            let source = app
                .world_mut()
                .query_filtered::<Entity, With<SourceId>>()
                .single(app.world())
                .unwrap();
            app.world_mut()
                .entity_mut(source)
                .remove::<MapVisualLayer>();
            for _ in 0..4 {
                app.world_mut().clear_trackers();
            }
            app.update();
        }
        assert!(mask_states(cached.world_mut()).is_empty());
        assert_eq!(
            mask_states(legacy.world_mut()),
            mask_states(cached.world_mut())
        );
        for app in [&mut legacy, &mut cached] {
            let source = app
                .world_mut()
                .query_filtered::<Entity, With<SourceId>>()
                .single(app.world())
                .unwrap();
            app.world_mut().entity_mut(source).insert(MapVisualLayer);
            app.update();
            app.update();
        }
        assert_eq!(
            mask_states(legacy.world_mut()),
            mask_states(cached.world_mut())
        );
        assert_eq!(mask_states(cached.world_mut()).len(), 1);
    }

    #[test]
    fn cached_masks_repair_external_edits_without_source_changes() {
        let mut app = App::new();
        app.add_systems(Update, sync_rail_glass_mask_proxies);
        spawn_source(app.world_mut(), 0, &Handle::default());
        let source = app
            .world_mut()
            .query_filtered::<Entity, With<SourceId>>()
            .single(app.world())
            .unwrap();
        // Seed an existing mask to cover initialization as well as recovery.
        app.world_mut().spawn((
            RailGlassMaskProxy { source },
            MapVisualLayer,
            Sprite::default(),
            MapTileChunk { cx: 0, cy: 3 },
            RenderLayers::layer(RAIL_GLASS_OCCLUSION_RENDER_LAYER),
        ));
        app.update();
        let expected = mask_states(app.world_mut());
        let proxy = app
            .world_mut()
            .query_filtered::<Entity, With<RailGlassMaskProxy>>()
            .single(app.world())
            .unwrap();
        {
            let mut mask = app.world_mut().get_mut::<Sprite>(proxy).unwrap();
            mask.color = Color::WHITE;
            mask.alpha_mode = SpriteAlphaMode::Blend;
            mask.flip_x = true;
        }
        app.world_mut().entity_mut(proxy).insert((
            Anchor::TOP_LEFT,
            Transform::from_xyz(999.0, 888.0, 777.0),
            Visibility::Hidden,
            MapTileChunk { cx: 999, cy: 888 },
        ));
        app.update();
        assert_eq!(mask_states(app.world_mut()), expected);
        // An unchanged frame must not mark the mesh/pose changed for extraction.
        app.update();
        let count = app
            .world_mut()
            .query_filtered::<Entity, (
                With<RailGlassMaskProxy>,
                Or<(
                    Changed<Sprite>,
                    Changed<Anchor>,
                    Changed<Transform>,
                    Changed<Visibility>,
                )>,
            )>()
            .iter(app.world())
            .count();
        assert_eq!(count, 0);
    }

    #[test]
    fn cached_masks_repair_each_proxy_field_without_source_changes() {
        let mut app = App::new();
        app.add_systems(Update, sync_rail_glass_mask_proxies);
        spawn_source(app.world_mut(), 0, &Handle::default());
        app.update();
        app.update();
        let expected = mask_states(app.world_mut());
        let proxy = app
            .world_mut()
            .query_filtered::<Entity, With<RailGlassMaskProxy>>()
            .single(app.world())
            .unwrap();
        for field in 0..5 {
            match field {
                0 => {
                    *app.world_mut().get_mut::<MapTileChunk>(proxy).unwrap() =
                        MapTileChunk { cx: 99, cy: 88 };
                }
                1 => {
                    app.world_mut().get_mut::<Sprite>(proxy).unwrap().flip_y = true;
                }
                2 => {
                    *app.world_mut().get_mut::<Anchor>(proxy).unwrap() = Anchor::TOP_LEFT;
                }
                3 => {
                    *app.world_mut().get_mut::<Transform>(proxy).unwrap() =
                        Transform::from_xyz(999.0, 888.0, 777.0);
                }
                _ => {
                    *app.world_mut().get_mut::<Visibility>(proxy).unwrap() = Visibility::Hidden;
                }
            }
            app.update();
            assert_eq!(mask_states(app.world_mut()), expected, "field {field}");
            app.update();
        }
    }

    fn sync_legacy(
        mut commands: Commands,
        sources: Query<
            (
                Entity,
                &Sprite,
                &Anchor,
                &Transform,
                &Visibility,
                Option<&MapTileChunk>,
                Option<&RailGlassMaskSource>,
            ),
            (
                Or<(With<MapVisualLayer>, With<MapDynamicVisual>)>,
                Without<RailGlassMaskProxy>,
            ),
        >,
        mut proxies: Query<(
            Entity,
            &RailGlassMaskProxy,
            &mut Sprite,
            &mut Anchor,
            &mut Transform,
            &mut Visibility,
            Option<&mut MapTileChunk>,
        )>,
    ) {
        let _measurement = crate::performance::measure(crate::performance::Phase::Glass);
        let mut proxies_by_source = HashMap::with_capacity(proxies.iter().len());
        for (proxy_entity, proxy, _sprite, _anchor, _transform, _visibility, _chunk) in &mut proxies
        {
            proxies_by_source.insert(proxy.source, proxy_entity);
        }

        let mut live_sources = HashMap::with_capacity(sources.iter().len());
        for (
            source_entity,
            source_sprite,
            source_anchor,
            source_transform,
            source_visibility,
            source_chunk,
            glass_source,
        ) in &sources
        {
            live_sources.insert(source_entity, ());
            let mask_sprite = mask_sprite_from_source(source_sprite, glass_source.is_some());

            if let Some(&proxy_entity) = proxies_by_source.get(&source_entity) {
                let Ok((
                    _,
                    _,
                    mut proxy_sprite,
                    mut proxy_anchor,
                    mut proxy_transform,
                    mut proxy_visibility,
                    proxy_chunk,
                )) = proxies.get_mut(proxy_entity)
                else {
                    continue;
                };
                if *proxy_sprite != mask_sprite {
                    *proxy_sprite = mask_sprite;
                }
                if *proxy_anchor != *source_anchor {
                    *proxy_anchor = *source_anchor;
                }
                if *proxy_transform != *source_transform {
                    *proxy_transform = *source_transform;
                }
                if *proxy_visibility != *source_visibility {
                    *proxy_visibility = *source_visibility;
                }
                if let (Some(source_chunk), Some(mut proxy_chunk)) = (source_chunk, proxy_chunk)
                    && *proxy_chunk != *source_chunk
                {
                    *proxy_chunk = *source_chunk;
                }
                continue;
            }

            let proxy_entity = commands
                .spawn((
                    RailGlassMaskProxy {
                        source: source_entity,
                    },
                    MapVisualLayer,
                    mask_sprite,
                    *source_anchor,
                    *source_transform,
                    *source_visibility,
                    RenderLayers::layer(RAIL_GLASS_OCCLUSION_RENDER_LAYER),
                ))
                .id();
            if let Some(source_chunk) = source_chunk {
                commands.entity(proxy_entity).insert(*source_chunk);
            }
        }

        for (source_entity, proxy_entity) in proxies_by_source {
            if !live_sources.contains_key(&source_entity) {
                commands.entity(proxy_entity).despawn();
            }
        }
    }
}
