//! Plugin, recursos y SystemParams para world render.

use std::collections::HashSet;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::bevy_app::UpdateSet;
use crate::camera::MapShotCameraState;
use crate::render::{
    MapTileChunk, TileViewportBounds, chunk_tile_bounds, chunks_in_bounds,
    large_map_viewport_cull_enabled, sort_viewport_sortable_parents,
    sync_viewport_sortable_children,
};
use crate::state::ClientScreen;

use super::remap::apply_remap_map_visuals;
use super::tile_spawn::setup;
use super::viewport::sync_map_tile_spawn_viewport;

/// Keep the same map entities across the native Out2x/Out4x cutoff.
pub(super) fn sync_roadside_visibility(
    camera: Query<&Projection, With<crate::render::PrimaryGameCamera>>,
    mut details: Query<&mut Visibility, With<crate::render::tiles::RoadsideDetail>>,
) {
    let Ok(Projection::Orthographic(projection)) = camera.single() else {
        return;
    };
    let wanted = if super::remap::full_detail_enabled_at_zoom(true, projection.scale) {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut visibility in &mut details {
        visibility.set_if_neq(wanted);
    }
}

const LABEL_LOD_ZOOM: f32 = 4.0;
/// OpenTTD usa `FS_SMALL` desde Out4x. La fuente Bevy es la misma familia,
/// por lo que este factor reproduce su altura sin rasterizar otra textura.
const SMALL_LABEL_SCALE: f32 = 0.70;
/// El PNG de agua de OpenGFX mide 64×31, pero su rombo lógico ocupa 64×32.
/// A `Out2x` y posteriores, reducir directamente la caja de 31 filas deja
/// medios píxeles sin cubrir entre vecinos y aparece el framebuffer negro.
const FLAT_WATER_RASTER_FOOTPRINT: Vec2 = Vec2::new(64.0, 32.0);
const WATER_SEAM_FIX_ZOOM: f32 = 2.0;

/// Evita recorrer todas las teselas de agua cada frame: sólo se reaplica al
/// cruzar el umbral de zoom o a sprites de agua que acaba de materializar el
/// remapeo incremental.
#[derive(Resource, Default)]
struct FlatWaterRasterFootprintState {
    zoomed_out: Option<bool>,
}

#[must_use]
fn flat_water_raster_footprint(camera_scale: f32) -> Option<Vec2> {
    (camera_scale >= WATER_SEAM_FIX_ZOOM).then_some(FLAT_WATER_RASTER_FOOTPRINT)
}

/// Emula el footprint entero que conserva el blitter 8bpp de OpenTTD al
/// alejar: no cambia el PNG ni el zoom normal, pero asegura que dos rombos
/// vecinos siguen compartiendo un píxel tras la reducción ortográfica.
fn sync_flat_water_raster_footprint(
    cam_q: Query<
        &Projection,
        (
            With<crate::render::PrimaryGameCamera>,
            Without<crate::render::MapPreviewCamera>,
        ),
    >,
    mut state: ResMut<FlatWaterRasterFootprintState>,
    mut water: ParamSet<(
        Query<(&crate::render::WaterTile, &mut Sprite)>,
        Query<(&crate::render::WaterTile, &mut Sprite), Added<crate::render::WaterTile>>,
    )>,
) {
    let scale = cam_q
        .single()
        .ok()
        .and_then(|projection| match projection {
            Projection::Orthographic(orthographic) => Some(orthographic.scale),
            _ => None,
        })
        .unwrap_or(1.0);
    let custom_size = flat_water_raster_footprint(scale);
    let zoomed_out = custom_size.is_some();

    if state.zoomed_out != Some(zoomed_out) {
        state.zoomed_out = Some(zoomed_out);
        for (water, mut sprite) in &mut water.p0() {
            if water.is_palette_animated() {
                sprite.custom_size = custom_size;
            }
        }
    } else {
        for (water, mut sprite) in &mut water.p1() {
            if water.is_palette_animated() {
                sprite.custom_size = custom_size;
            }
        }
    }
}

/// Redondeo de posición estable para el atlas nativo de zoom.
///
/// La cuantización depende del nivel y de la fase del clamp: Out2x en borde
/// conserva el redondeo hacia abajo del recorte nativo, mientras Out4x usa
/// redondeo hacia arriba. Los recortes de textura usan su tamaño visible;
/// los tamaños explícitos quedan fuera porque ya expresan una huella lógica.
/// Out8x ya agrupa la raíz en bloques de ocho y aplicar una regla global
/// empeora escenas interiores. Es una corrección exclusiva de capturas de
/// mapa hasta disponer de una matriz de fase completa.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NativeMapSpritePositionRounding {
    Floor,
    Ceil,
}

fn native_map_sprite_position_rounding(
    capture_requested: bool,
    scale: f32,
    clamped: bool,
) -> Option<NativeMapSpritePositionRounding> {
    match crate::sprites::company_palette::native_zoom_factor_for(capture_requested, Some(scale)) {
        Some(2) if clamped => Some(NativeMapSpritePositionRounding::Floor),
        Some(4) => Some(NativeMapSpritePositionRounding::Ceil),
        _ => None,
    }
}

#[must_use]
fn native_map_sprite_visible_size(sprite: &Sprite, atlas_rect: Rect) -> Vec2 {
    sprite
        .rect
        .map_or_else(|| atlas_rect.size(), |rect| rect.size())
}

/// Las imágenes directas sólo tienen una regla probada para el `Floor` de
/// Out2x clamped; extenderlas al `Ceil` de Out4x altera la huella nativa.
#[must_use]
fn native_map_direct_sprite_source_size(
    sprite: &Sprite,
    rounding: NativeMapSpritePositionRounding,
    image_size: Option<Vec2>,
) -> Option<Vec2> {
    if rounding != NativeMapSpritePositionRounding::Floor {
        return None;
    }
    sprite.rect.map(|rect| rect.size()).or(image_size)
}

/// The native blitter emits ceil(size / scale) samples, including a partial
/// final block. Centre the unscaled quad on that integer pixel footprint so
/// its last row/column still covers the last sample centre (12 / 8 -> 2).
fn vehicle_raster_center(source_size: Vec2, scale: f32) -> Vec2 {
    (source_size / scale).ceil() * scale * 0.5
}

fn sync_native_map_sprite_position(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    camera_state: Res<MapShotCameraState>,
    images: Res<Assets<Image>>,
    layouts: Res<Assets<TextureAtlasLayout>>,
    mut pending: Local<bevy::ecs::entity::EntityHashSet>,
    mut queries: ParamSet<(
        Query<
            (&Transform, &Projection),
            (
                With<crate::render::PrimaryGameCamera>,
                Without<crate::render::MapPreviewCamera>,
            ),
        >,
        Query<
            (
                Entity,
                Ref<Sprite>,
                &mut Transform,
                &Anchor,
                Has<crate::render::ViewportSortableSegmentedSource>,
                Has<crate::render::house_viewport_sort::ViewportSortableSegmentProxy>,
                Has<crate::render::vehicles::TrainBody>,
            ),
            With<crate::render::MapVisualLayer>,
        >,
    )>,
) {
    let capture_requested = crate::sprites::company_palette::native_zoom_capture_requested();
    if !capture_requested {
        return;
    }
    let (camera, scale) = {
        let camera_q = queries.p0();
        let Ok((camera, Projection::Orthographic(projection))) = camera_q.single() else {
            return;
        };
        (camera.translation.truncate(), projection.scale)
    };
    let Some((window_width, window_height)) = windows
        .iter()
        .next()
        .map(|window| (window.width(), window.height()))
    else {
        return;
    };
    if !scale.is_finite() || !matches!(scale.round() as i32, 2 | 4 | 8) {
        return;
    }
    let ordinary_rounding =
        native_map_sprite_position_rounding(capture_requested, scale, camera_state.clamped);
    let mut sprites = queries.p1();
    for (entity, sprite, mut transform, anchor, source, proxy, vehicle) in &mut sprites {
        let segmented = source || proxy;
        // A vehicle is repositioned from the simulation every frame. Apply
        // UnScaleByZoom to its final top left, after the NFO and bounds offsets.
        let ordinary_rounding = if vehicle {
            Some(NativeMapSpritePositionRounding::Ceil)
        } else {
            ordinary_rounding
        };
        // GfxBlitter applies UnScaleByZoom (ceil) after the sprite offset.
        // A draw-band proxy restores its source pose when clipped again;
        // round that final pose, including Out8x, rather than only its spawn.
        let Some(rounding) = ordinary_rounding.or_else(|| {
            (segmented && scale == 8.0).then_some(NativeMapSpritePositionRounding::Ceil)
        }) else {
            continue;
        };
        if !sprite.is_added()
            && !pending.contains(&entity)
            && !((segmented || vehicle) && transform.is_changed())
        {
            continue;
        }
        if sprite.custom_size.is_some()
            || *anchor != Anchor::CENTER
            || transform.rotation != Quat::IDENTITY
            || transform.scale != Vec3::ONE
        {
            pending.remove(&entity);
            continue;
        }
        let source_size = if let Some(atlas) = sprite.texture_atlas.as_ref() {
            let Some(rect) = atlas.texture_rect(&layouts) else {
                pending.insert(entity);
                continue;
            };
            native_map_sprite_visible_size(&sprite, rect.as_rect())
        } else {
            if rounding != NativeMapSpritePositionRounding::Floor && !segmented && !vehicle {
                pending.remove(&entity);
                continue;
            }
            let image_size = images
                .get(&sprite.image)
                .map(|image| image.size().as_vec2());
            let Some(source_size) = (if segmented || vehicle {
                sprite.rect.map(|rect| rect.size()).or(image_size)
            } else {
                native_map_direct_sprite_source_size(&sprite, rounding, image_size)
            }) else {
                pending.insert(entity);
                continue;
            };
            source_size
        };
        let current_left = transform.translation.x - source_size.x * 0.5;
        let current_top = transform.translation.y + source_size.y * 0.5;
        // ViewportDoDraw masks left/top to whole zoom blocks before blitting.
        // Recover that native origin before quantizing a restored band pose;
        // the capture camera's sample-centre bias is not part of the mask.
        let (native_left, native_top) = if segmented && camera_state.clamped && scale >= 4.0 {
            let native_camera = camera - crate::camera::map_shot_edge_screen_bias(true, scale);
            (
                ((native_camera.x - window_width * 0.5 * scale) / scale).floor() * scale,
                ((native_camera.y + window_height * 0.5 * scale) / scale).ceil() * scale,
            )
        } else {
            (
                camera.x - window_width * 0.5 * scale,
                camera.y + window_height * 0.5 * scale,
            )
        };
        let screen_left = match rounding {
            NativeMapSpritePositionRounding::Floor => {
                ((current_left - camera.x) / scale + window_width * 0.5).floor()
            }
            NativeMapSpritePositionRounding::Ceil => ((current_left - native_left) / scale).ceil(),
        };
        let screen_top = match rounding {
            NativeMapSpritePositionRounding::Floor => {
                (window_height * 0.5 - (current_top - camera.y) / scale).floor()
            }
            NativeMapSpritePositionRounding::Ceil => ((native_top - current_top) / scale).ceil(),
        };
        let world_left = camera.x + (screen_left - window_width * 0.5) * scale;
        let world_top = camera.y + (window_height * 0.5 - screen_top) * scale;
        let half = if vehicle {
            vehicle_raster_center(source_size, scale)
        } else {
            source_size * 0.5
        };
        transform.translation.x = world_left + half.x;
        transform.translation.y = world_top - half.y;
        pending.remove(&entity);
    }
    // Membership catches expired removal messages and full entity identities
    // keep a recycled index from inheriting an old source's pending attempt.
    pending.retain(|entity| sprites.contains(*entity));
}

#[must_use]
fn label_visual_scale(camera_scale: f32, overview: bool) -> f32 {
    camera_scale * if overview { SMALL_LABEL_SCALE } else { 1.0 }
}

/// Mantiene los carteles legibles al alejar la cámara.
///
/// Los dos nodos de cada cartel (fondo y texto) comparten `MapLabelLod`, de
/// modo que el fondo y el texto cambian de variante juntos. La escala compensa
/// el `OrthographicProjection`: el tamaño en pantalla deja de caer a un píxel
/// cuando el mapa entra en vista general.
pub(crate) fn sync_map_label_lod(
    cam_q: Query<
        &Projection,
        (
            With<crate::render::PrimaryGameCamera>,
            Without<crate::render::MapPreviewCamera>,
        ),
    >,
    mut labels: Query<(
        Entity,
        &crate::render::MapLabelLod,
        &mut Transform,
        &mut Visibility,
        Option<&mut Text2d>,
        Option<&crate::render::MapLabelText>,
        Option<&mut Sprite>,
    )>,
) {
    let scale = cam_q
        .single()
        .ok()
        .and_then(|projection| match projection {
            Projection::Orthographic(orthographic) => Some(orthographic.scale),
            _ => None,
        })
        .unwrap_or(1.0)
        .max(1.0);
    let overview = scale >= LABEL_LOD_ZOOM;

    for (_, lod, mut transform, mut visibility, text, text_meta, sprite) in &mut labels {
        // OpenTTD no elimina carteles por colisión: en Out4x/Out8x todos los
        // signos dentro del rectángulo de viewport se agregan al pase de
        // texto y pueden superponerse (visible en mapas densos). Restaurar la
        // visibilidad también corrige el retorno desde una captura anterior.
        *visibility = Visibility::Visible;
        let visual_scale = label_visual_scale(scale, overview);
        let base_size = if overview { lod.small_size } else { lod.size };
        transform.scale = Vec3::splat(visual_scale);
        if let Some(mut sprite) = sprite {
            sprite.custom_size = Some(base_size);
        }
        if let (Some(mut text), Some(meta)) = (text, text_meta) {
            let value = if overview { &meta.small } else { &meta.normal };
            if text.0 != *value {
                text.0.clone_from(value);
            }
        }
    }
}

/// Queries de etiquetas del mapa (agrupadas para no superar el límite de params Bevy).
#[derive(SystemParam)]
pub(crate) struct MapLabelEntities<'w, 's> {
    pub towns: Query<'w, 's, Entity, With<crate::render::town_labels::TownLabel>>,
    pub stations: Query<'w, 's, Entity, With<crate::render::station_labels::StationLabel>>,
    pub signs: Query<'w, 's, Entity, With<crate::render::sign_labels::SignLabel>>,
    pub spatial_index: ResMut<'w, crate::render::MapLabelSpatialIndex>,
}

/// Agrupa cachés NewGRF in-world para no superar el límite de 16 `SystemParam`.
#[derive(SystemParam)]
pub(crate) struct NewGrfMapSpriteCaches<'w> {
    pub road: ResMut<'w, crate::render::NewGrfRoadSpriteCache>,
    pub station: ResMut<'w, crate::render::NewGrfStationSpriteCache>,
    pub shore: ResMut<'w, crate::render::NewGrfShoreSpriteCache>,
    pub catenary: ResMut<'w, crate::render::NewGrfCatenarySpriteCache>,
    pub signal: ResMut<'w, crate::render::NewGrfSignalSpriteCache>,
    pub industry: ResMut<'w, crate::render::NewGrfIndustrySpriteCache>,
    pub house: ResMut<'w, crate::render::NewGrfHouseSpriteCache>,
    pub object: ResMut<'w, crate::render::NewGrfObjectSpriteCache>,
    pub action5: ResMut<'w, crate::render::NewGrfAction5SpriteCache>,
}

/// Prioridad de una petición de redibujo pendiente.
///
/// Varias fuentes pueden encolar trabajo durante el mismo frame. La prioridad
/// sólo puede subir: una actualización incremental posterior nunca debe
/// convertir una carga, un cambio de representación o una preferencia visual
/// ya pendiente en un remapeo parcial.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum RemapRequestPriority {
    #[default]
    None,
    Incremental,
    Full,
}

/// Petición consumida por [`super::remap::apply_remap_map_visuals`].
pub(super) struct RemapMapVisualsRequest {
    pub(super) sync_camera: bool,
    pub(super) full: bool,
    pub(super) refresh_chunks: HashSet<(u32, u32)>,
    pub(super) labels_dirty: bool,
}

/// Petición de redibujo del mapa. `sync_camera`: solo tras F9 / cambio de tamaño.
#[derive(Resource, Default)]
pub(crate) struct RemapMapVisualsPending {
    priority: RemapRequestPriority,
    /// Small secondary viewport, independent of the distance to the main one.
    pub(super) paper_chunks: HashSet<(u32, u32)>,
    sync_camera: bool,
    /// Chunks a regenerar in-place (construcción dentro del viewport ya cargado).
    refresh_chunks: HashSet<(u32, u32)>,
    /// Las etiquetas de pueblos, estaciones o carteles deben recalcularse aunque
    /// el conjunto de chunks visibles no cambie.
    ///
    /// Las etiquetas viven fuera de los chunks. No se marca para cambios de
    /// señales o reservas: esos cambios pueden ocurrir cada tick y no alteran
    /// ninguna etiqueta.
    labels_dirty: bool,
}

impl RemapMapVisualsPending {
    pub(crate) fn set_news_view(&mut self, center: Option<Vec2>, size: Vec2, (mw, mh): (u32, u32)) {
        if center.is_none() && self.paper_chunks.is_empty() {
            return;
        }
        let chunks = center
            .filter(|_| large_map_viewport_cull_enabled(mw, mh))
            .map(|pos| {
                let bounds = crate::render::viewport::ortho_visible_tile_bounds(
                    pos, 1.0, size.x, size.y, mw, mh, 4,
                );
                chunks_in_bounds(bounds)
            })
            .unwrap_or_default();
        if self.paper_chunks != chunks {
            self.paper_chunks = chunks;
            self.request_incremental();
        }
    }

    /// Encola trabajo incremental sin degradar una petición completa existente.
    pub(crate) fn request_incremental(&mut self) {
        self.priority = self.priority.max(RemapRequestPriority::Incremental);
    }

    /// Encola una reconstrucción completa.
    pub(crate) fn request_full(&mut self) {
        self.priority = RemapRequestPriority::Full;
    }

    /// Encola una reconstrucción completa y restablece la cámara tras una carga.
    pub(crate) fn request_full_and_sync_camera(&mut self) {
        self.request_full();
        self.sync_camera = true;
    }

    /// Marca las etiquetas externas a los chunks para su resincronización.
    pub(crate) fn mark_labels_dirty(&mut self) {
        self.labels_dirty = true;
    }

    pub(crate) fn extend_refresh_chunks(&mut self, tiles: &[(i32, i32)]) {
        for &(tx, ty) in tiles {
            if tx >= 0 && ty >= 0 {
                let ch = MapTileChunk::from_tile(tx as u32, ty as u32);
                self.refresh_chunks.insert((ch.cx, ch.cy));
            }
        }
    }

    #[must_use]
    pub(crate) fn is_pending(&self) -> bool {
        self.priority != RemapRequestPriority::None
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_full(&self) -> bool {
        self.priority == RemapRequestPriority::Full
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn sync_camera_requested(&self) -> bool {
        self.sync_camera
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn labels_dirty_requested(&self) -> bool {
        self.labels_dirty
    }

    /// Extrae la petición sólo una vez que el renderer dispone de todos sus
    /// recursos. Así una espera de assets no pierde ni baja la prioridad.
    pub(super) fn take_request(&mut self) -> Option<RemapMapVisualsRequest> {
        let priority = std::mem::take(&mut self.priority);
        if priority == RemapRequestPriority::None {
            return None;
        }
        Some(RemapMapVisualsRequest {
            sync_camera: std::mem::take(&mut self.sync_camera),
            full: priority == RemapRequestPriority::Full,
            refresh_chunks: std::mem::take(&mut self.refresh_chunks),
            labels_dirty: std::mem::take(&mut self.labels_dirty),
        })
    }
}

/// Marca redibujo tras construcción/sim: en mapas con culling refresca solo los chunks tocados.
pub(crate) fn request_map_visual_remap(
    pending: &mut RemapMapVisualsPending,
    mw: u32,
    mh: u32,
    tiles: &[(i32, i32)],
) {
    if large_map_viewport_cull_enabled(mw, mh) {
        pending.request_incremental();
        pending.extend_refresh_chunks(tiles);
    } else {
        pending.request_full();
    }
}

/// Igual que [`request_map_visual_remap`], pero para una modificación que puede
/// crear, eliminar o renombrar una etiqueta del mapa.
pub(crate) fn request_map_visual_remap_with_labels(
    pending: &mut RemapMapVisualsPending,
    mw: u32,
    mh: u32,
    tiles: &[(i32, i32)],
) {
    request_map_visual_remap(pending, mw, mh, tiles);
    pending.mark_labels_dirty();
}

/// Bloques 16×16 ya instanciados (solo mapas con culling por viewport).
///
/// `chunks` contiene únicamente bloques completos. Una carga inicial puede
/// dibujar un rectángulo cuyo borde corta chunks; esos se guardan en
/// `partial_chunks` y se completan antes de que el renderer los trate como
/// reutilizables en un paneo posterior.
#[derive(Resource, Default)]
pub(crate) struct LoadedMapTileChunks {
    pub chunks: HashSet<(u32, u32)>,
    pub partial_chunks: HashSet<(u32, u32)>,
}

/// Cambios de entidades necesarios para llevar un viewport a chunks completos.
pub(crate) struct IncrementalChunkRemapPlan {
    pub(crate) to_remove: HashSet<(u32, u32)>,
    pub(crate) to_add: HashSet<(u32, u32)>,
    pub(crate) to_despawn: HashSet<(u32, u32)>,
}

impl LoadedMapTileChunks {
    #[must_use]
    pub(crate) fn from_spawn_bounds(bounds: TileViewportBounds, mw: u32, mh: u32) -> Self {
        let mut loaded = Self::default();
        loaded.set_spawn_bounds(bounds, mw, mh);
        loaded
    }

    pub(crate) fn set_spawn_bounds(&mut self, bounds: TileViewportBounds, mw: u32, mh: u32) {
        self.chunks.clear();
        self.partial_chunks.clear();
        for (cx, cy) in chunks_in_bounds(bounds) {
            if bounds.contains(chunk_tile_bounds(cx, cy, mw, mh)) {
                self.chunks.insert((cx, cy));
            } else {
                self.partial_chunks.insert((cx, cy));
            }
        }
    }

    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.chunks.is_empty() && self.partial_chunks.is_empty()
    }

    #[must_use]
    pub(crate) fn all_chunks(&self) -> HashSet<(u32, u32)> {
        self.chunks.union(&self.partial_chunks).copied().collect()
    }

    #[must_use]
    pub(crate) fn plan_incremental_remap(
        &self,
        needed: &HashSet<(u32, u32)>,
        refresh_chunks: &HashSet<(u32, u32)>,
    ) -> IncrementalChunkRemapPlan {
        let known = self.all_chunks();
        let to_remove: HashSet<_> = known.difference(needed).copied().collect();
        // Un parcial cuenta como ausente: se despawnea su fracción antigua y
        // se genera el bloque 16×16 completo en esta pasada.
        let to_add: HashSet<_> = needed.difference(&self.chunks).copied().collect();
        let to_upgrade = self
            .partial_chunks
            .intersection(needed)
            .copied()
            .collect::<HashSet<_>>();
        let mut to_despawn = to_remove.clone();
        to_despawn.extend(to_upgrade);
        to_despawn.extend(refresh_chunks.iter().copied());
        IncrementalChunkRemapPlan {
            to_remove,
            to_add,
            to_despawn,
        }
    }
}

/// Rectángulo de teselas para las que se generaron sprites (`MapVisualLayer`).
#[derive(Resource)]
pub(crate) struct MapTileSpawnViewport {
    pub(crate) bounds: TileViewportBounds,
    /// Último `OrthographicProjection::scale` usado para `bounds` (detectar zoom).
    pub(crate) last_ortho_scale: f32,
    /// Representación materializada del viewport: `None` es detalle y `Some`
    /// es el stride del overview (`Out4x`/`Out8x`). Cuando cambia, no alcanza
    /// con refrescar chunks: hay que reemplazar los sprites agregados por los
    /// detallados (o viceversa).
    pub(crate) last_overview_stride: Option<u32>,
}

impl Default for MapTileSpawnViewport {
    fn default() -> Self {
        Self {
            bounds: TileViewportBounds::full(1, 1),
            last_ortho_scale: 1.0,
            last_overview_stride: None,
        }
    }
}

pub(crate) struct WorldRenderPlugin;

impl Plugin for WorldRenderPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RemapMapVisualsPending>()
            .init_resource::<MapTileSpawnViewport>()
            .init_resource::<MapShotCameraState>()
            .init_resource::<FlatWaterRasterFootprintState>()
            .init_resource::<crate::render::ViewportSortableChildDepthWindows>()
            .init_resource::<crate::render::MapLabelSpatialIndex>()
            .init_resource::<LoadedMapTileChunks>()
            .init_resource::<crate::render::NewGrfRoadSpriteCache>()
            .init_resource::<crate::render::NewGrfStationSpriteCache>()
            .init_resource::<crate::render::NewGrfShoreSpriteCache>()
            .init_resource::<crate::render::NewGrfCatenarySpriteCache>()
            .init_resource::<crate::render::NewGrfSignalSpriteCache>()
            .init_resource::<crate::render::NewGrfIndustrySpriteCache>()
            .init_resource::<crate::render::NewGrfHouseSpriteCache>()
            .init_resource::<crate::render::NewGrfObjectSpriteCache>()
            .init_resource::<crate::render::NewGrfAction5SpriteCache>()
            .add_systems(OnEnter(ClientScreen::InGame), setup)
            .add_systems(
                Update,
                (
                    sync_map_tile_spawn_viewport,
                    super::remap::sync_company_colored_sprites,
                    apply_remap_map_visuals,
                    sync_roadside_visibility,
                    sort_viewport_sortable_parents,
                    sync_viewport_sortable_children,
                    sync_native_map_sprite_position,
                    sync_flat_water_raster_footprint,
                    sync_map_label_lod,
                )
                    .chain()
                    .in_set(UpdateSet::RenderRefresh)
                    .after(crate::camera::move_camera)
                    .run_if(in_state(ClientScreen::InGame)),
            );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::{OrthographicProjection, Projection, Rect, Sprite, Vec2, World};

    use super::{
        FLAT_WATER_RASTER_FOOTPRINT, FlatWaterRasterFootprintState, LoadedMapTileChunks,
        RemapMapVisualsPending, flat_water_raster_footprint, sync_flat_water_raster_footprint,
    };
    use crate::render::{TileViewportBounds, chunks_in_bounds};

    #[test]
    fn news_view_needs_only_the_local_chunks_until_closed() {
        let mut pending = RemapMapVisualsPending::default();
        let size = Vec2::new(426.0, 70.0);
        let position = Some(Vec2::new(0.0, -8192.0));
        pending.set_news_view(position, size, (512, 512));
        assert!((1..=9).contains(&pending.paper_chunks.len()));
        assert!(pending.take_request().is_some_and(|request| !request.full));
        pending.set_news_view(position, size, (512, 512));
        assert!(!pending.is_pending());
        pending.set_news_view(None, size, (512, 512));
        assert!(pending.paper_chunks.is_empty());
        assert!(pending.take_request().is_some_and(|request| !request.full));
        pending.set_news_view(position, size, (64, 64));
        assert!(!pending.is_pending());
    }

    #[test]
    fn remap_requests_are_monotonic_and_keep_all_pending_work() {
        let mut pending = RemapMapVisualsPending::default();
        assert!(!pending.is_pending());

        pending.request_incremental();
        pending.extend_refresh_chunks(&[(1, 2)]);
        pending.mark_labels_dirty();
        pending.request_full_and_sync_camera();
        // El helper real de simulación pide incremental en mapas con culling;
        // no puede rebajar una carga completa que ya está pendiente.
        super::request_map_visual_remap(&mut pending, 256, 256, &[(17, 2)]);

        assert!(pending.is_pending());
        assert!(pending.is_full());
        assert!(pending.sync_camera_requested());
        assert!(pending.labels_dirty_requested());

        let Some(request) = pending.take_request() else {
            panic!("petición acumulada");
        };
        assert!(request.full);
        assert!(request.sync_camera);
        assert!(request.labels_dirty);
        assert_eq!(request.refresh_chunks.len(), 2);
        assert!(request.refresh_chunks.contains(&(0, 0)));
        assert!(request.refresh_chunks.contains(&(1, 0)));
        assert!(!pending.is_pending(), "consumir restablece sólo esta cola");
        assert!(!pending.sync_camera_requested());
        assert!(!pending.labels_dirty_requested());
    }

    #[test]
    fn small_label_scale_matches_out_levels() {
        assert_eq!(super::label_visual_scale(2.0, false), 2.0);
        assert!((super::label_visual_scale(8.0, true) - 5.6).abs() < f32::EPSILON);
    }

    #[test]
    fn iron_ore_wagon_retains_partial_last_row_and_column() {
        let size = Vec2::new(29., 12.);
        for (scale, width, height) in [(1., 29., 12.), (2., 15., 6.), (4., 8., 3.), (8., 4., 2.)] {
            let center = super::vehicle_raster_center(size, scale);
            assert_eq!(center * (2. / scale), Vec2::new(width, height));
            let first = center - Vec2::splat(scale * 0.5);
            assert!(first.cmplt(size * 0.5).all());
        }
    }

    #[test]
    fn native_map_position_rounding_is_capture_scoped_to_zoom_and_clamp() {
        assert_eq!(
            super::native_map_sprite_position_rounding(false, 4.0, false),
            None
        );
        assert_eq!(
            super::native_map_sprite_position_rounding(true, 1.0, false),
            None
        );
        assert_eq!(
            super::native_map_sprite_position_rounding(true, 2.0, false),
            None
        );
        assert_eq!(
            super::native_map_sprite_position_rounding(true, 2.0, true),
            Some(super::NativeMapSpritePositionRounding::Floor)
        );
        assert_eq!(
            super::native_map_sprite_position_rounding(true, 4.0, false),
            Some(super::NativeMapSpritePositionRounding::Ceil)
        );
        assert_eq!(
            super::native_map_sprite_position_rounding(true, 8.0, true),
            None
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn native_position_rounding_retries_a_late_atlas_layout() {
        use bevy::prelude::{
            App, Assets, Image, TextureAtlas, TextureAtlasLayout, Transform, UVec2, Vec3, Window,
        };
        use bevy::sprite::Anchor;
        use bevy::window::PrimaryWindow;

        const PROBE: &str = "OPENTTDRS_TEST_LATE_NATIVE_POSITION";
        if std::env::var_os(PROBE).is_none() {
            let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
                .args(["--exact", "render::world::plugin::tests::native_position_rounding_retries_a_late_atlas_layout", "--nocapture"])
                .env(PROBE, "1")
                .env("OPENTTDRS_MAP_SHOT", "late-layout-test")
                .env("OPENTTDRS_MAP_SHOT_NATIVE_ZOOM", "1")
                .output()
                .expect("isolated native capture test");
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }

        let mut app = App::new();
        app.insert_resource(Assets::<Image>::default());
        app.insert_resource(Assets::<TextureAtlasLayout>::default());
        app.insert_resource(crate::camera::MapShotCameraState::default());
        app.add_systems(
            bevy::prelude::Update,
            super::sync_native_map_sprite_position,
        );
        app.world_mut().spawn((
            Window {
                resolution: (1280, 720).into(),
                ..Window::default()
            },
            PrimaryWindow,
        ));
        let camera = app
            .world_mut()
            .spawn((
                crate::render::PrimaryGameCamera,
                Transform::default(),
                Projection::Orthographic(OrthographicProjection {
                    scale: 4.0,
                    ..OrthographicProjection::default_2d()
                }),
            ))
            .id();
        let layout = app
            .world()
            .resource::<Assets<TextureAtlasLayout>>()
            .reserve_handle();
        let initial = Transform::from_xyz(0.5, 0.5, 7.0);
        let source = app
            .world_mut()
            .spawn((
                crate::render::MapVisualLayer,
                Sprite {
                    texture_atlas: Some(TextureAtlas {
                        layout: layout.clone(),
                        index: 0,
                    }),
                    ..Sprite::default()
                },
                initial,
                Anchor::CENTER,
            ))
            .id();
        app.update();
        assert_eq!(
            *app.world().get::<Transform>(source).expect("source"),
            initial
        );
        app.world_mut()
            .resource_mut::<Assets<TextureAtlasLayout>>()
            .insert(
                layout.id(),
                TextureAtlasLayout::from_grid(UVec2::splat(8), 1, 1, None, None),
            )
            .expect("late layout");
        app.update();
        let expected = Transform::from_translation(Vec3::new(4.0, 0.0, 7.0));
        assert_eq!(
            *app.world().get::<Transform>(source).expect("source"),
            expected,
            "layout arrival must retry the skipped Added<Sprite> source"
        );
        // Once rounded, a stable source must not be snapped again when the
        // camera moves or the atlas is replaced.
        app.world_mut()
            .get_mut::<Transform>(camera)
            .expect("camera")
            .translation
            .x = 0.75;
        app.world_mut()
            .resource_mut::<Assets<TextureAtlasLayout>>()
            .insert(
                layout.id(),
                TextureAtlasLayout::from_grid(UVec2::splat(12), 1, 1, None, None),
            )
            .expect("replacement layout");
        app.update();
        assert_eq!(
            *app.world().get::<Transform>(source).expect("source"),
            expected
        );

        *app.world_mut()
            .get_mut::<Transform>(camera)
            .expect("camera") = Transform::default();
        *app.world_mut()
            .get_mut::<Projection>(camera)
            .expect("projection") = Projection::Orthographic(OrthographicProjection {
            scale: 2.0,
            ..OrthographicProjection::default_2d()
        });
        app.world_mut()
            .resource_mut::<crate::camera::MapShotCameraState>()
            .clamped = true;
        let image = app.world().resource::<Assets<Image>>().reserve_handle();
        let direct = app
            .world_mut()
            .spawn((
                crate::render::MapVisualLayer,
                Sprite::from_image(image.clone()),
                initial,
                Anchor::CENTER,
            ))
            .id();
        app.update();
        assert_eq!(
            *app.world().get::<Transform>(direct).expect("direct source"),
            initial
        );
        let loaded_image = Image::default();
        assert_eq!(loaded_image.size(), UVec2::ONE);
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .insert(image.id(), loaded_image)
            .expect("late image");
        app.update();
        assert_eq!(
            app.world()
                .get::<Transform>(direct)
                .expect("direct source")
                .translation,
            Vec3::new(0.5, 1.5, 7.0)
        );

        let missing = app.world().resource::<Assets<Image>>().reserve_handle();
        let retired = app
            .world_mut()
            .spawn((
                crate::render::MapVisualLayer,
                Sprite::from_image(missing),
                initial,
                Anchor::CENTER,
            ))
            .id();
        app.update();
        app.world_mut().despawn(retired);
        for _ in 0..4 {
            app.world_mut().clear_trackers();
        }
        app.update();
        app.update();
        assert_eq!(
            app.world()
                .get::<Transform>(direct)
                .expect("stable direct source")
                .translation,
            Vec3::new(0.5, 1.5, 7.0)
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn native_segmented_position_rounding_survives_recropping() {
        use bevy::prelude::{App, Assets, TextureAtlas, TextureAtlasLayout, Transform, UVec2};
        use bevy::sprite::Anchor;
        use bevy::window::PrimaryWindow;
        const PROBE: &str = "OPENTTDRS_TEST_SEGMENT_NATIVE_POSITION";
        if std::env::var_os(PROBE).is_none() {
            let output = std::process::Command::new(std::env::current_exe().expect("test binary"))
                .args(["--exact", "render::world::plugin::tests::native_segmented_position_rounding_survives_recropping", "--nocapture"])
                .env(PROBE, "1")
                .env("OPENTTDRS_MAP_SHOT", "segment-position-test")
                .env("OPENTTDRS_MAP_SHOT_NATIVE_ZOOM", "1")
                .output()
                .expect("isolated native capture test");
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        for (scale, expected_xy, clamped_camera, expected_clamped_xy) in [
            (
                4.0,
                Vec2::new(-2940.0, -5053.0),
                Vec2::new(-2710.0, -2876.0),
                Vec2::new(-2622.0, -2153.5),
            ),
            (
                8.0,
                Vec2::new(-2936.0, -5057.0),
                Vec2::new(-716.0, -3870.0),
                Vec2::new(-2620.0, -2155.5),
            ),
        ] {
            let mut app = App::new();
            app.init_resource::<Assets<bevy::prelude::Image>>();
            app.init_resource::<Assets<TextureAtlasLayout>>();
            app.init_resource::<crate::camera::MapShotCameraState>();
            app.add_systems(
                bevy::prelude::Update,
                super::sync_native_map_sprite_position,
            );
            app.world_mut().spawn((
                bevy::prelude::Window {
                    resolution: (800, 600).into(),
                    ..Default::default()
                },
                PrimaryWindow,
            ));
            let camera_entity = app
                .world_mut()
                .spawn((
                    crate::render::PrimaryGameCamera,
                    Transform::from_xyz(-2784.0, -5144.0, 999.9),
                    Projection::Orthographic(OrthographicProjection {
                        scale,
                        ..OrthographicProjection::default_2d()
                    }),
                ))
                .id();
            let layout = app
                .world_mut()
                .resource_mut::<Assets<TextureAtlasLayout>>()
                .add(TextureAtlasLayout::from_grid(
                    UVec2::new(48, 34),
                    1,
                    1,
                    None,
                    None,
                ));
            let sprite = Sprite {
                texture_atlas: Some(TextureAtlas { layout, index: 0 }),
                ..Default::default()
            };
            // Actual Kale head 4372: xrel=-23, yrel=-6, size 48x34,
            // origin iso(204,112) with post-foundation z=16. GfxBlitter's
            // UnScaleByZoom rounds the resulting top/left upward.
            let raw = Transform::from_xyz(-2943.0, -5051.0, 3.161_36);
            let entity = app
                .world_mut()
                .spawn((
                    crate::render::MapVisualLayer,
                    crate::render::ViewportSortableSegmentedSource {
                        sprite: sprite.clone(),
                        transform: raw,
                    },
                    sprite,
                    Anchor::CENTER,
                    raw,
                ))
                .id();
            for _ in 0..3 {
                *app.world_mut()
                    .get_mut::<Transform>(entity)
                    .expect("recropped pose") = raw;
                app.update();
                assert_eq!(
                    app.world()
                        .get::<Transform>(entity)
                        .expect("rounded pose")
                        .translation,
                    expected_xy.extend(raw.translation.z),
                    "native rounding must survive the next recrop at scale {scale}"
                );
            }
            app.world_mut()
                .resource_mut::<crate::camera::MapShotCameraState>()
                .clamped = true;
            app.world_mut()
                .get_mut::<Transform>(camera_entity)
                .expect("clamped camera")
                .translation = clamped_camera.extend(999.9);
            // Native Kale head 2440 at (108,26), z=0, NFO size 48x27.
            // The recorded edge cameras imply native masked origins
            // (-4308,-1676) / (-3912,-1472), then blitter left/top
            // (416,116) / (159,84). The two axes have different phases.
            app.world_mut()
                .get_mut::<Sprite>(entity)
                .expect("head sprite")
                .rect = Some(Rect::new(0.0, 0.0, 48.0, 27.0));
            let raw = Transform::from_xyz(-2623.0, -2151.5, 1.343_4);
            for _ in 0..3 {
                *app.world_mut()
                    .get_mut::<Transform>(entity)
                    .expect("clamped pose") = raw;
                app.update();
                assert_eq!(
                    app.world()
                        .get::<Transform>(entity)
                        .expect("clamped pose")
                        .translation,
                    expected_clamped_xy.extend(raw.translation.z),
                    "native viewport masking must precede ceil at scale {scale}"
                );
            }
        }
    }

    #[test]
    fn native_map_visible_size_follows_a_texture_crop() {
        let sprite = Sprite {
            rect: Some(Rect::new(3.0, 5.0, 19.0, 22.0)),
            ..Sprite::default()
        };
        assert_eq!(
            super::native_map_sprite_visible_size(&sprite, Rect::new(0.0, 0.0, 64.0, 31.0)),
            Vec2::new(16.0, 17.0)
        );
        assert_eq!(
            super::native_map_sprite_visible_size(
                &Sprite::default(),
                Rect::new(0.0, 0.0, 64.0, 31.0)
            ),
            Vec2::new(64.0, 31.0)
        );
    }

    #[test]
    fn native_map_direct_sprite_size_is_only_used_for_floor_capture() {
        let cropped = Sprite {
            rect: Some(Rect::new(3.0, 5.0, 19.0, 22.0)),
            ..Sprite::default()
        };
        assert_eq!(
            super::native_map_direct_sprite_source_size(
                &cropped,
                super::NativeMapSpritePositionRounding::Floor,
                Some(Vec2::new(64.0, 31.0)),
            ),
            Some(Vec2::new(16.0, 17.0))
        );
        assert_eq!(
            super::native_map_direct_sprite_source_size(
                &Sprite::default(),
                super::NativeMapSpritePositionRounding::Floor,
                Some(Vec2::new(64.0, 31.0)),
            ),
            Some(Vec2::new(64.0, 31.0))
        );
        assert_eq!(
            super::native_map_direct_sprite_source_size(
                &Sprite::default(),
                super::NativeMapSpritePositionRounding::Ceil,
                Some(Vec2::new(64.0, 31.0)),
            ),
            None
        );
    }

    #[test]
    fn flat_water_uses_the_full_logical_footprint_only_at_out_zooms() {
        for scale in [0.25, 0.5, 1.0] {
            assert_eq!(
                flat_water_raster_footprint(scale),
                None,
                "In4x/In2x/Normal conservan los 64×31 PNG nativos"
            );
        }
        for scale in [2.0, 4.0, 8.0] {
            assert_eq!(
                flat_water_raster_footprint(scale),
                Some(FLAT_WATER_RASTER_FOOTPRINT),
                "Out2x/Out4x/Out8x cierran la huella de agua a 64×32"
            );
        }
    }

    #[test]
    fn flat_water_footprint_tracks_zoom_and_newly_spawned_tiles() {
        let mut world = World::new();
        world.insert_resource(FlatWaterRasterFootprintState::default());
        let camera = world
            .spawn((
                crate::render::PrimaryGameCamera,
                Projection::Orthographic(OrthographicProjection {
                    scale: 2.0,
                    ..OrthographicProjection::default_2d()
                }),
            ))
            .id();
        let animated = world
            .spawn((crate::render::WaterTile::ANIMATED, Sprite::default()))
            .id();
        let static_water = world
            .spawn((
                crate::render::WaterTile::STATIC,
                Sprite {
                    custom_size: Some(Vec2::new(9.0, 9.0)),
                    ..Default::default()
                },
            ))
            .id();

        assert!(
            world
                .run_system_once(sync_flat_water_raster_footprint)
                .is_ok(),
            "sync a Out2x"
        );
        assert_eq!(
            world
                .get::<Sprite>(animated)
                .and_then(|sprite| sprite.custom_size),
            Some(FLAT_WATER_RASTER_FOOTPRINT)
        );
        assert_eq!(
            world
                .get::<Sprite>(static_water)
                .and_then(|sprite| sprite.custom_size),
            Some(Vec2::new(9.0, 9.0)),
            "una esclusa estática no adopta la geometría de agua animada"
        );

        let late = world
            .spawn((crate::render::WaterTile::ANIMATED, Sprite::default()))
            .id();
        assert!(
            world
                .run_system_once(sync_flat_water_raster_footprint)
                .is_ok(),
            "sync incremental a Out2x"
        );
        assert_eq!(
            world
                .get::<Sprite>(late)
                .and_then(|sprite| sprite.custom_size),
            Some(FLAT_WATER_RASTER_FOOTPRINT),
            "un chunk materializado tras el zoom debe conservar la huella"
        );

        let Some(mut projection) = world.get_mut::<Projection>(camera) else {
            panic!("cámara ortográfica");
        };
        let Projection::Orthographic(projection) = &mut *projection else {
            panic!("cámara ortográfica");
        };
        projection.scale = 1.0;
        assert!(
            world
                .run_system_once(sync_flat_water_raster_footprint)
                .is_ok(),
            "sync de vuelta a Normal"
        );
        for entity in [animated, late] {
            assert_eq!(
                world
                    .get::<Sprite>(entity)
                    .and_then(|sprite| sprite.custom_size),
                None,
                "Normal restaura la geometría exacta del PNG"
            );
        }
    }

    #[test]
    fn partial_boundary_chunks_are_not_marked_reusable() {
        let bounds = TileViewportBounds {
            tx0: 3,
            ty0: 16,
            tx1: 35,
            ty1: 34,
        };
        let loaded = LoadedMapTileChunks::from_spawn_bounds(bounds, 256, 256);

        // Sólo el bloque central 16×16 fue materializado por completo.
        assert_eq!(loaded.chunks.len(), 1);
        assert!(loaded.chunks.contains(&(1, 1)));
        assert_eq!(loaded.partial_chunks.len(), 5);
        assert!(loaded.partial_chunks.contains(&(0, 1)));
        assert!(loaded.partial_chunks.contains(&(2, 2)));
        assert_eq!(loaded.all_chunks().len(), 6);
        assert!(!loaded.is_empty());
    }

    #[test]
    fn incremental_plan_upgrades_a_partial_chunk_before_reuse() {
        let loaded = LoadedMapTileChunks::from_spawn_bounds(
            TileViewportBounds {
                tx0: 3,
                ty0: 16,
                tx1: 35,
                ty1: 34,
            },
            256,
            256,
        );
        let needed = chunks_in_bounds(TileViewportBounds {
            tx0: 0,
            ty0: 16,
            tx1: 48,
            ty1: 48,
        });
        let plan = loaded.plan_incremental_remap(&needed, &HashSet::new());

        // (0,1) ya tenía sprites para x=3..15, pero no para x=0..2.
        // Debe reemplazarse por el chunk completo, no tratarse como cargado.
        assert!(loaded.partial_chunks.contains(&(0, 1)));
        assert!(plan.to_add.contains(&(0, 1)));
        assert!(plan.to_despawn.contains(&(0, 1)));
        assert!(!plan.to_remove.contains(&(0, 1)));
    }
}
