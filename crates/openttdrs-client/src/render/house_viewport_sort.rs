//! Puente incremental de composición global para parents con bounds exactos.
//!
//! El renderer 2D conservaba sólo una profundidad por fila diagonal, de modo
//! que edificios y fundaciones con cajas que se solapan nunca llegaban juntos
//! a `ViewportSortParentSprites`. Esta capa mantiene sus cajas OpenTTD, orden
//! de inserción lógico y slots Bevy originales para volver a asignarlos según
//! el sorter. Otras familias se incorporan cuando ya tengan el mismo contrato
//! de parent y children; no se inventa geometría desde el atlas.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::Path;

use bevy::asset::{AssetEvent, AssetId};
use bevy::color::ColorToComponents;
use bevy::ecs::change_detection::{DetectChanges, Mut};
use bevy::ecs::entity::{EntityHashMap, EntityHashSet};
use bevy::ecs::message::{MessageCursor, Messages};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::window::PrimaryWindow;
use serde_json::json;

use crate::iso::{HEIGHT_PX, ISO_HW, ISO_QH};
use crate::render::viewport::{TileViewportBounds, ortho_visible_tile_bounds};
#[cfg(test)]
use crate::render::viewport_sort::depths_in_viewport_sort_order;
use crate::render::viewport_sort::{
    ParentSprite, ParentSpriteBounds, depths_in_viewport_sort_order_from_order,
    viewport_sort_parent_sprites,
};
use crate::render::{MapPreviewCamera, PrimaryGameCamera};
use crate::state::SimWorld;

fn parent_excluded_from_clean_map_capture(
    parent: &ViewportSortableParent,
    clean_capture: bool,
) -> bool {
    clean_capture && parent.sprite_id == crate::render::vehicles::VEHICLE_SORT_SPRITE_ID
}

/// `SPR_EMPTY_BOUNDING_BOX` de OpenTTD.
///
/// No tiene imagen: entra en `ViewportSortParentSprites` sólo para separar
/// prismas de infraestructura (en particular puentes y túneles) antes de que
/// se dibujen sus vecinos. Mantener el ID explícito permite que el puente entre
/// en el mismo sorter de runtime sin inventar un sprite Bevy transparente.
pub(crate) const EMPTY_BOUNDING_BOX_SPRITE_ID: u32 = 6_139;

/// Parent con bounds exactos que participa en el sort de la vista cargada.
///
/// `source_depth` no se recalcula después de ordenar: es el slot Bevy que la
/// parent tenía al generarse y permite repetir el sort de forma idempotente
/// tras recargar o recortar chunks.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct ViewportSortableParent {
    pub(crate) sprite_id: u32,
    pub(crate) bounds: ParentSpriteBounds,
    pub(crate) insertion_key: u64,
    pub(crate) source_depth: f32,
}

/// Child visual que debe conservar el delta de profundidad de su parent.
///
/// Lo usan el ascensor de Large Office y el suelo de una casa con fundación,
/// que `OpenTTD` agrega mediante `AddChildSpriteScreen`. Al mover el parent
/// entre slots, ambos deben acompañarlo incluso cuando el ascensor actualiza
/// su posición vertical en cada frame.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct ViewportSortableChild {
    pub(crate) parent: Entity,
    pub(crate) source_depth: f32,
}

/// Metadatos de un `AddCombinedSprite` que puede convertirse en parent si el
/// primer sprite del bloque queda fuera del recorte de la banda actual.
///
/// OpenTTD no descarta el bloque completo en ese caso: `AddSortableSpriteToDraw`
/// deja que el primer sprite no recortado asuma el parent del `SpriteCombine`.
/// Bevy conserva la relación child→parent original, por lo que el sorter usa
/// esta sonda para materializar sólo esa promoción cuando hace falta.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct ViewportSortablePromotableChild {
    pub(crate) sprite_id: u32,
    pub(crate) bounds: ParentSpriteBounds,
    pub(crate) insertion_key: u64,
    pub(crate) combine_ordinal: u8,
}

/// Child de un `SpriteCombine` que puede necesitar un parent propio cuando
/// su imagen atraviesa una banda de `ViewportDoDraw` que el parent original
/// no alcanza. Se mantiene separado de los metadatos de promoción: árboles y
/// otros combines necesitan promoción por clipping, pero no esta separación
/// de render global.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ViewportSortableSegmentedChild;

/// Estado completo de un parent o child segmentado antes de aplicar el
/// clipping local.
///
/// El `Sprite` y la posición X/Y/escala no se pueden recuperar desde el
/// rectángulo ya recortado en el siguiente paneo. Guardarlos junto al
/// producer permite volver a la imagen original y calcular de nuevo la
/// intersección con las bandas de la nueva cámara; el Z se toma siempre del
/// transform vivo porque el sorter lo reasigna en cada pasada.
#[derive(Component, Clone, Debug)]
pub(crate) struct ViewportSortableSegmentedSource {
    pub(crate) sprite: Sprite,
    pub(crate) transform: Transform,
}

/// Copia recortada de un parent o child que OpenTTD ordena sólo dentro de una
/// banda.
///
/// La fuente original conserva el PNG completo y la entidad se recorta al
/// tramo que sí cubre la llamada local de `ViewportDoDraw`. Esta copia aporta
/// únicamente el tramo que la llamada local habría ordenado; mantenerla como
/// una entidad efímera evita mover globalmente la parte del sprite que
/// pertenece a otra banda.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ViewportSortableSegmentProxy {
    source_child: Entity,
    band: i64,
}

/// Límite superior de la secuencia de children de cada parent ordenado.
///
/// `ViewportDrawParentSprites` emite un parent y todos sus children como un
/// bloque atómico antes del parent siguiente. Reusar sin más el delta Z local
/// del child funciona sólo mientras el hueco entre dos slots Bevy sea mayor
/// que ese delta. Tras ordenar un mapa real, dos parents consecutivos pueden
/// quedar separados por un micro-slot menor y un child terminaba por encima
/// del edificio siguiente. Esta caché reserva el intervalo exacto hasta el
/// siguiente parent del stream de OpenTTD.
#[derive(Resource, Default)]
pub(crate) struct ViewportSortableChildDepthWindows {
    next_parent_depth: EntityHashMap<f32>,
    /// Children promovidos a parents locales de una banda nativa. No deben
    /// volver a entrar en la ventana del parent ECS original durante el sync.
    independent_children: EntityHashSet,
    /// Sonda de tests para distinguir el fast path de una ejecución real del sorter.
    #[cfg(test)]
    pub(crate) sort_runs: usize,
}

/// ViewportDoDraw appends all vehicles after the full landscape scan.
/// Keep the tile bits available for culling and source reconstruction.
pub(crate) const VEHICLE_INSERTION_PASS: u64 = 1 << 63;

/// Clave de inserción de `ViewportAddLandscape`: fila `x + y`, luego `x`
/// descendente y finalmente el ordinal del parent dentro de su tesela.
///
/// El ordinal conserva, por ejemplo, `DrawFoundation` antes del edificio de
/// una casa. No se usa el orden de entidades ECS para desempatar parents.
pub(crate) const fn viewport_insertion_key(tx: u32, ty: u32, local_ordinal: u8) -> u64 {
    ((tx as u64 + ty as u64) << 40) | ((u32::MAX - tx) as u64) << 8 | local_ordinal as u64
}

/// `DrawPillarColumn` emite cada columna de arriba hacia abajo. El productor
/// de puentes reserva 80/81 para las columnas delantera/trasera, pero todos
/// sus segmentos comparten ese ordinal. Recuperar la secuencia desde la caja
/// nativa evita que una reconstrucción del chunk la cambie por los IDs ECS.
fn bridge_pillar_insertion_tie(parent: &ViewportSortableParent) -> i64 {
    let bounds = parent.bounds;
    let x_extent = i64::from(bounds.xmax) - i64::from(bounds.xmin);
    let y_extent = i64::from(bounds.ymax) - i64::from(bounds.ymin);
    let z_extent = i64::from(bounds.zmax) - i64::from(bounds.zmin);
    if matches!(parent.insertion_key & 255, 80 | 81)
        && z_extent == 5
        && matches!((x_extent, y_extent), (15, 1) | (1, 15))
    {
        -i64::from(bounds.zmax)
    } else {
        0
    }
}

/// Recupera la tesela que emitió un parent desde la clave de inserción.
///
/// `ViewportAddLandscape` entrega parents al sorter desde el draw-proc de la
/// tesela, no desde la intersección posterior de su caja. El valor queda
/// codificado en [`viewport_insertion_key`] para que el culling no necesite
/// inferir un productor desde bounds que pueden cubrir varias teselas.
#[must_use]
const fn viewport_parent_source_tile(insertion_key: u64) -> Option<(u32, u32)> {
    let row = ((insertion_key & !VEHICLE_INSERTION_PASS) >> 40) as u32;
    let inverted_tx = ((insertion_key >> 8) & u32::MAX as u64) as u32;
    let tx = u32::MAX - inverted_tx;
    if tx > row {
        return None;
    }
    Some((tx, row - tx))
}

/// Límite vertical de un edificio que `ViewportAddLandscape` usa al decidir
/// si una tesela situada debajo del framebuffer aún puede dibujar en él.
const VIEWPORT_SORT_MAX_BUILDING_HEIGHT_PX: f32 = 200.0;

/// `construction.max_bridge_height` por defecto de OpenTTD. El estado Rust
/// todavía no expone esa preferencia de construcción, por lo que éste es el
/// mismo límite conservador que ve un save normal al calcular el alcance del
/// compositor.
const VIEWPORT_SORT_MAX_BRIDGE_HEIGHT_LEVELS: f32 = 12.0;

/// Dos columnas/filas adicionales que `ViewportAddLandscape` recorre antes
/// de decidir la visibilidad concreta de la tesela.
const VIEWPORT_SORT_EDGE_TILES: i64 = 2;

/// Margen de producers alrededor del rectángulo visual geométrico.
///
/// `ViewportAddLandscape` llega a considerar edificios de hasta 200 px por
/// encima de la tesela; doce filas de 16 px más el solape interno de dos
/// filas de `ortho_visible_tile_bounds` cubren ese máximo sin volver a incluir
/// el rectángulo de prefetch de 18 teselas usado sólo para materializar chunks.
const VIEWPORT_SORT_BUILDING_MARGIN_TILES: u32 = 11;

/// El culling preciso se validó contra el raster nativo hasta `Out8x`.
const VIEWPORT_SORT_PRECISE_MAX_ORTHO_SCALE: f32 = 8.0;

/// El proveedor PNG de OpenTTD reserva 64 KiB por lote de scanlines y limita
/// el lote a 16..128 líneas: `Clamp(65536 / width, 16, 128)`. La altura de
/// banda debe seguir el ancho real de la captura, porque `ViewportDoDraw`
/// ordena cada lote por separado. El valor se expresa en píxeles de salida a
/// escala Normal y luego se convierte a unidades de mundo.
const VIEWPORT_SORT_SCREEN_BUFFER_BYTES: f32 = 65_536.0;
const VIEWPORT_SORT_MIN_BAND_LINES: f32 = 16.0;
const VIEWPORT_SORT_MAX_BAND_LINES: f32 = 128.0;

#[must_use]
fn native_viewport_sort_band_height_px(window_width: f32) -> f32 {
    if !window_width.is_finite() || window_width <= 0.0 {
        return VIEWPORT_SORT_MAX_BAND_LINES;
    }
    (VIEWPORT_SORT_SCREEN_BUFFER_BYTES / window_width)
        .floor()
        .clamp(VIEWPORT_SORT_MIN_BAND_LINES, VIEWPORT_SORT_MAX_BAND_LINES)
}

#[must_use]
fn precise_sort_scope_enabled(ortho_scale: f32) -> bool {
    ortho_scale <= VIEWPORT_SORT_PRECISE_MAX_ORTHO_SCALE
}

/// Ventana de producers expresada en las coordenadas diagonales que usa
/// `ViewportAddLandscape`: `row = x + y`, `column = y - x`.
///
/// Un AABB de `(x, y)` contiene dos triángulos que no proyectan dentro de la
/// pantalla. Ordenarlos junto con la banda visible modifica el resultado de
/// `ViewportSortParentSprites`, aunque nunca puedan llegar al framebuffer.
/// Mantener aquí el rectángulo en `(row, column)` reproduce el barrido del
/// viewport nativo sin confundirlo con el AABB de prefetch de chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DiagonalViewportSortScope {
    row_min: i64,
    row_max: i64,
    column_min: i64,
    column_max: i64,
    screen_left: i64,
    screen_right: i64,
    screen_bottom: i64,
    screen_top: i64,
    band_height: i64,
}

/// Alcances del último pase de sorter.
///
/// Se guardan juntos porque ambos describen una misma vista: el AABB conserva
/// el contrato histórico y la banda diagonal sólo lo refina cuando aplica.
/// Un único estado evita ejecutar el sort dos veces al cambiar cualquiera de
/// los dos límites.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ViewportSortScopeState {
    scope: Option<TileViewportBounds>,
    precise_scope: Option<DiagonalViewportSortScope>,
}

/// Entradas ECS que describen una única vista de mundo para el sorter.
///
/// Mantener cámara, ventana y simulación juntas evita que el sistema de sort
/// mezcle dos vistas distintas y conserva su firma como un sistema pequeño.
#[derive(SystemParam)]
pub(crate) struct ViewportSortScopeInputs<'w, 's> {
    sim: Option<Res<'w, SimWorld>>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<
        'w,
        's,
        (&'static Transform, &'static Projection),
        (
            With<PrimaryGameCamera>,
            Without<MapPreviewCamera>,
            Without<ViewportSortableParent>,
            Without<ViewportSortablePromotableChild>,
        ),
    >,
}

/// Rectángulo de píxeles que Bevy compone para un parent no vacío.
///
/// `AddSortableSpriteToDraw` decide si entrega un parent al sorter con el
/// rectángulo del PNG (`x_offs`, `y_offs`, ancho y alto), no con su prisma 3D.
/// Mantener la misma representación aquí evita convertir un desajuste del
/// ancla del sprite en un margen arbitrario de viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SpriteScreenBounds {
    left: f32,
    right: f32,
    bottom: f32,
    top: f32,
}

/// Tamaño compuesto de un [`Sprite`] antes de aplicar su `Transform`.
///
/// Coincide con el tamaño que usa el renderer de Bevy: `custom_size` tiene
/// prioridad, un recorte usa su rectángulo y un atlas usa la entrada resuelta.
/// Cuando el asset aún no está disponible se devuelve `None` para conservar el
/// fallback geométrico de bounds; un sprite sin tamaño aún no puede aportar
/// píxeles al framebuffer.
pub(super) fn sprite_render_size(
    sprite: &Sprite,
    images: Option<&Assets<Image>>,
    texture_atlases: Option<&Assets<TextureAtlasLayout>>,
) -> Option<Vec2> {
    if let Some(size) = sprite.custom_size {
        return Some(size);
    }
    if let Some(rect) = sprite.rect {
        return Some(rect.size());
    }
    if let Some(atlas) = sprite.texture_atlas.as_ref() {
        return texture_atlases
            .and_then(|layouts| atlas.texture_rect(layouts))
            .map(|rect| rect.as_rect().size());
    }
    images
        .and_then(|images| images.get(&sprite.image))
        .map(|image| image.size().as_vec2())
}

/// AABB de la geometría que Bevy va a rasterizar para un sprite.
///
/// Los parents del mapa son normalmente ejes-alineados, pero transformar los
/// cuatro vértices conserva la semántica correcta si una familia añade escala
/// o rotación. El `Anchor` forma parte de la malla real de Bevy y no se puede
/// suponer que siempre sea el centro.
fn sprite_screen_bounds(
    sprite: &Sprite,
    anchor: &Anchor,
    transform: &Transform,
    images: Option<&Assets<Image>>,
    texture_atlases: Option<&Assets<TextureAtlasLayout>>,
) -> Option<SpriteScreenBounds> {
    let size = sprite_render_size(sprite, images, texture_atlases)?;
    if !size.is_finite() || size.x <= 0.0 || size.y <= 0.0 {
        return None;
    }

    let center = -anchor.as_vec() * size;
    let half = size * 0.5;
    let mut left = f32::INFINITY;
    let mut right = f32::NEG_INFINITY;
    let mut bottom = f32::INFINITY;
    let mut top = f32::NEG_INFINITY;
    for local in [
        Vec2::new(center.x - half.x, center.y - half.y),
        Vec2::new(center.x - half.x, center.y + half.y),
        Vec2::new(center.x + half.x, center.y - half.y),
        Vec2::new(center.x + half.x, center.y + half.y),
    ] {
        let point = transform.transform_point(local.extend(0.0));
        left = left.min(point.x);
        right = right.max(point.x);
        bottom = bottom.min(point.y);
        top = top.max(point.y);
    }
    Some(SpriteScreenBounds {
        left,
        right,
        bottom,
        top,
    })
}

/// Recorta un sprite eje-alineado al tramo vertical de una banda nativa.
///
/// `ViewportDoDraw` recorta cada llamada contra su propio `dpi` antes de
/// ordenar parents. Un `Sprite` Bevy no tiene una tijera por entidad, pero un
/// rectángulo de textura y un desplazamiento de `Transform` representan el
/// mismo resultado para los sprites del atlas del mapa: la parte superior e
/// inferior conservan exactamente la posición del PNG original. El helper no
/// intenta aproximar rotaciones, flips ni geometrías sin tamaño de textura;
/// esos casos quedan en el camino histórico hasta que tengan un contrato de
/// clipping propio.
fn clip_sprite_to_band(
    sprite: &Sprite,
    anchor: &Anchor,
    transform: &Transform,
    band_bottom: f32,
    band_top: f32,
    images: Option<&Assets<Image>>,
    texture_atlases: Option<&Assets<TextureAtlasLayout>>,
) -> Option<(Sprite, Transform)> {
    if transform.rotation != Quat::IDENTITY
        || transform.scale.x <= 0.0
        || transform.scale.y <= 0.0
        || !transform.scale.is_finite()
        || sprite.flip_x
        || sprite.flip_y
    {
        return None;
    }

    let render_size = sprite_render_size(sprite, images, texture_atlases)?;
    if !render_size.is_finite() || render_size.x <= 0.0 || render_size.y <= 0.0 {
        return None;
    }

    let source_rect = if let Some(rect) = sprite.rect {
        rect
    } else if let Some(atlas) = sprite.texture_atlas.as_ref() {
        let rect = texture_atlases
            .and_then(|layouts| atlas.texture_rect(layouts))?
            .as_rect();
        Rect::from_corners(Vec2::ZERO, rect.size())
    } else {
        let size = images
            .and_then(|images| images.get(&sprite.image))
            .map(Image::size_f32)?;
        Rect::from_corners(Vec2::ZERO, size)
    };
    let source_size = source_rect.size();
    if !source_size.is_finite() || source_size.x <= 0.0 || source_size.y <= 0.0 {
        return None;
    }

    let full = sprite_screen_bounds(sprite, anchor, transform, images, texture_atlases)?;
    let clipped_bottom = full.bottom.max(band_bottom);
    let clipped_top = full.top.min(band_top);
    if clipped_top <= clipped_bottom {
        return None;
    }

    // With no rotation, local Y grows upward while the texture rect grows
    // downward. Convert the world-space band intersection back to the local
    // sprite and then to the source rectangle's top-down coordinates.
    let anchor_y = anchor.as_vec().y;
    let local_top = -anchor_y * render_size.y + render_size.y * 0.5;
    let local_bottom = -anchor_y * render_size.y - render_size.y * 0.5;
    let crop_local_top = ((clipped_top - transform.translation.y) / transform.scale.y)
        .clamp(local_bottom, local_top);
    let crop_local_bottom = ((clipped_bottom - transform.translation.y) / transform.scale.y)
        .clamp(local_bottom, local_top);
    if crop_local_top <= crop_local_bottom {
        return None;
    }

    let source_y_min =
        source_rect.min.y + (local_top - crop_local_top) / render_size.y * source_size.y;
    let source_y_max =
        source_rect.min.y + (local_top - crop_local_bottom) / render_size.y * source_size.y;
    let source_y_min = source_y_min.clamp(source_rect.min.y, source_rect.max.y);
    let source_y_max = source_y_max.clamp(source_rect.min.y, source_rect.max.y);
    if source_y_max <= source_y_min {
        return None;
    }

    let crop_render_height = (crop_local_top - crop_local_bottom).abs();
    let crop_source = Rect::new(
        source_rect.min.x,
        source_y_min,
        source_rect.max.x,
        source_y_max,
    );
    let mut clipped_sprite = sprite.clone();
    clipped_sprite.rect = Some(crop_source);
    // A custom size is a render-space size, while `rect` is in texture
    // pixels. Preserve the original scale ratio when the producer supplied
    // one; atlas sprites without custom size naturally use the crop size.
    if sprite.custom_size.is_some() {
        clipped_sprite.custom_size = Some(Vec2::new(render_size.x, crop_render_height));
    } else {
        clipped_sprite.custom_size = None;
    }

    let crop_local_center = (crop_local_top + crop_local_bottom) * 0.5;
    let clipped_center = -anchor_y * crop_render_height;
    let mut clipped_transform = *transform;
    clipped_transform.translation.y += (crop_local_center - clipped_center) * transform.scale.y;
    Some((clipped_sprite, clipped_transform))
}

impl DiagonalViewportSortScope {
    fn from_camera(
        camera_world: Vec2,
        ortho_scale: f32,
        window_width: f32,
        window_height: f32,
    ) -> Self {
        let half_width = window_width * 0.5 * ortho_scale;
        let half_height = window_height * 0.5 * ortho_scale;
        let left = camera_world.x - half_width;
        let right = camera_world.x + half_width;
        // Bevy crece hacia arriba; `ViewportAddLandscape` crece hacia abajo.
        let top = camera_world.y + half_height;
        let bottom = camera_world.y - half_height;

        // C++ divide enteros con truncamiento hacia cero. Usar `floor` aquí
        // ampliaba silenciosamente la banda negativa de columnas y volvía a
        // introducir producers de los triángulos externos del AABB.
        let column_min = (left / ISO_HW).trunc() as i64 - VIEWPORT_SORT_EDGE_TILES;
        let column_max = (right / ISO_HW).trunc() as i64 + VIEWPORT_SORT_EDGE_TILES;
        let row_min = (-top / ISO_QH).trunc() as i64 - VIEWPORT_SORT_EDGE_TILES;

        // `min_visible_height < MAX_TILE_EXTENT_TOP + bridge_height`: una
        // tesela al sur de la pantalla puede aportar un edificio alto o la
        // cubierta de un puente. El margen sólo crece en esa dirección; no
        // debe ensanchar ambas coordenadas como hacía el antiguo AABB.
        let lower_overhang = VIEWPORT_SORT_MAX_BUILDING_HEIGHT_PX
            + VIEWPORT_SORT_MAX_BRIDGE_HEIGHT_LEVELS * HEIGHT_PX;
        let row_max = ((-bottom + lower_overhang) / ISO_QH).ceil() as i64 - 1;

        Self {
            row_min,
            row_max,
            column_min,
            column_max,
            // Las cajas del sorter se expresan en píxeles enteros de mundo.
            // Redondear hacia fuera evita descartar un parent por una fracción
            // de pixel mientras la cámara se mueve.
            screen_left: left.floor() as i64,
            screen_right: right.ceil() as i64,
            screen_bottom: bottom.floor() as i64,
            screen_top: top.ceil() as i64,
            band_height: (native_viewport_sort_band_height_px(window_width) * ortho_scale)
                .round()
                .max(1.0) as i64,
        }
    }

    #[must_use]
    fn contains_source_tile(self, tx: u32, ty: u32) -> bool {
        let tx = i64::from(tx);
        let ty = i64::from(ty);
        let row = tx + ty;
        let column = ty - tx;
        self.row_min <= row
            && row <= self.row_max
            && self.column_min <= column
            && column <= self.column_max
    }

    /// El sort nativo sólo recibe un parent si el draw-proc de su tesela lo
    /// entrega al viewport. La banda diagonal recupera ese recorrido, pero el
    /// renderer retiene chunks de prefetch con producers cuya caja 3D ya no
    /// puede alcanzar el framebuffer. Dejarlos en la lista reasigna slots de
    /// profundidad a sprites visibles aunque OpenTTD nunca los rasterice.
    ///
    /// Las fórmulas son `RemapCoords` en la escala del cliente Rust:
    /// `x = 2 * (y - x)`, `y = -x - y + z`. Los máximos de
    /// [`ParentSpriteBounds`] son inclusivos, mientras que el clipping nativo
    /// proyecta el extremo `origin + extent` y deja un píxel de margen en los
    /// lados derecho/inferior. Los extremos se reconstruyen aquí para no
    /// perder un `SPR_EMPTY_BOUNDING_BOX` justo en el borde. OpenTTD admite
    /// extents cero (`max < min`), que conservamos como un extremo igual al
    /// origen.
    #[must_use]
    fn parent_bounds_reach_viewport(self, bounds: ParentSpriteBounds) -> bool {
        let screen = self.parent_bounds_screen_bounds(bounds);
        screen.left < self.screen_right as f32
            && screen.right > self.screen_left as f32
            && screen.bottom < self.screen_top as f32
            && screen.top > self.screen_bottom as f32
    }

    /// Rectángulo de pantalla de un `SPR_EMPTY_BOUNDING_BOX`.
    ///
    /// OpenTTD no consulta un PNG para estas entradas: proyecta los extremos
    /// exclusivos de la caja 3D y agrega un píxel a los lados derecho e
    /// inferior antes de recortar contra `dpi`. Conservar el mismo rectángulo
    /// permite saber en qué lote de scanlines participa un separador invisible
    /// sin tratarlo como presente en toda la captura.
    #[must_use]
    fn parent_bounds_screen_bounds(self, bounds: ParentSpriteBounds) -> SpriteScreenBounds {
        let xmin = i64::from(bounds.xmin.min(bounds.xmax));
        let xmax = i64::from(bounds.xmin.max(bounds.xmax));
        let ymin = i64::from(bounds.ymin.min(bounds.ymax));
        let ymax = i64::from(bounds.ymin.max(bounds.ymax));
        let zmin = i64::from(bounds.zmin.min(bounds.zmax));
        let zmax = i64::from(bounds.zmin.max(bounds.zmax));

        let x_end = if bounds.xmax < bounds.xmin {
            xmin
        } else {
            xmax + 1
        };
        let y_end = if bounds.ymax < bounds.ymin {
            ymin
        } else {
            ymax + 1
        };
        let z_end = if bounds.zmax < bounds.zmin {
            zmin
        } else {
            zmax + 1
        };

        let projected_left = 2 * (ymin - x_end);
        let projected_right = 2 * (y_end - xmin) + 1;
        let projected_bottom = -x_end - y_end + zmin - 1;
        let projected_top = -xmin - ymin + z_end;
        SpriteScreenBounds {
            left: projected_left as f32,
            right: projected_right as f32,
            bottom: projected_bottom as f32,
            top: projected_top as f32,
        }
    }

    #[must_use]
    fn parent_source_reaches_viewport(
        self,
        parent: &ViewportSortableParent,
        scope: Option<TileViewportBounds>,
    ) -> bool {
        let Some(scope) = scope else {
            return true;
        };
        let Some((tx, ty)) = viewport_parent_source_tile(parent.insertion_key) else {
            return false;
        };
        scope.tx0 <= tx
            && tx < scope.tx1
            && scope.ty0 <= ty
            && ty < scope.ty1
            && self.contains_source_tile(tx, ty)
    }

    /// Reproduce el test de clipping de `AddSortableSpriteToDraw` para un PNG
    /// real. Sus rectángulos son semiabiertos: si sólo tocan el borde no se
    /// agrega ningún parent al sorter nativo.
    #[must_use]
    fn sprite_reaches_viewport(self, sprite: SpriteScreenBounds) -> bool {
        sprite.left < self.screen_right as f32
            && sprite.right > self.screen_left as f32
            && sprite.bottom < self.screen_top as f32
            && sprite.top > self.screen_bottom as f32
    }

    /// Rango semiabierto de bandas nativas que toca el AABB de un sprite.
    ///
    /// Las bandas avanzan hacia abajo mientras el mundo Bevy usa Y positivo
    /// hacia arriba. `ceil` en el extremo inferior conserva el clipping
    /// estricto de OpenTTD: tocar exactamente la siguiente frontera no agrega
    /// un píxel a la banda anterior.
    #[must_use]
    fn sprite_band_range(self, sprite: SpriteScreenBounds) -> (i64, i64) {
        let band_height = self.band_height as f32;
        let first = ((self.screen_top as f32 - sprite.top) / band_height).floor() as i64;
        let end = ((self.screen_top as f32 - sprite.bottom) / band_height).ceil() as i64;
        (first, end.max(first + 1))
    }

    #[must_use]
    fn child_only_visible_bands(
        self,
        parent_range: Option<(i64, i64)>,
        child: SpriteScreenBounds,
    ) -> Vec<i64> {
        let Some((parent_start, parent_end)) = parent_range else {
            return Vec::new();
        };
        let (child_start, child_end) = self.sprite_band_range(child);
        let band_height = self.band_height.max(1);
        let visible_height = (self.screen_top - self.screen_bottom).max(0);
        let visible_band_end = (visible_height + band_height - 1) / band_height;
        (0..visible_band_end)
            .filter(|band| {
                child_start <= *band
                    && *band < child_end
                    && !(parent_start <= *band && *band < parent_end)
            })
            .collect()
    }

    #[must_use]
    fn visible_sprite_bands(self, sprite: SpriteScreenBounds) -> Vec<i64> {
        let (start, end) = self.sprite_band_range(sprite);
        let band_height = self.band_height.max(1);
        let visible_height = (self.screen_top - self.screen_bottom).max(0);
        let visible_end = (visible_height + band_height - 1) / band_height;
        (start.max(0)..end.min(visible_end)).collect()
    }

    #[must_use]
    fn band_screen_bounds(self, band: i64) -> (f32, f32) {
        let top = self.screen_top as f32 - band as f32 * self.band_height as f32;
        (top - self.band_height as f32, top)
    }
}

/// Productores que OpenTTD puede entregar al sorter para la vista actual.
fn viewport_sort_scope(
    sim: Option<&SimWorld>,
    windows: &Query<&Window, With<PrimaryWindow>>,
    cameras: &Query<
        (&Transform, &Projection),
        (
            With<PrimaryGameCamera>,
            Without<MapPreviewCamera>,
            Without<ViewportSortableParent>,
            Without<ViewportSortablePromotableChild>,
        ),
    >,
) -> Option<TileViewportBounds> {
    // Sin mundo simulado el sorter puro conserva el stream completo. La
    // existencia del recurso, no sus dimensiones, es el contrato del pase de
    // mundo activo.
    let sim = sim?;
    let Ok((transform, projection)) = cameras.single() else {
        return None;
    };
    let Projection::Orthographic(orthographic) = projection else {
        return None;
    };
    let (width, height) = windows
        .iter()
        .next()
        .map(|window| (window.width(), window.height()))
        .unwrap_or((1280.0, 720.0));
    let (map_width, map_height) = sim.state.map.dimensions();
    Some(ortho_visible_tile_bounds(
        transform.translation.truncate(),
        orthographic.scale,
        width,
        height,
        map_width,
        map_height,
        VIEWPORT_SORT_BUILDING_MARGIN_TILES,
    ))
}

/// Refina el AABB histórico sólo en los zooms donde el raster verificó el
/// alcance diagonal de `ViewportAddLandscape`.
fn viewport_precise_sort_scope(
    sim: Option<&SimWorld>,
    windows: &Query<&Window, With<PrimaryWindow>>,
    cameras: &Query<
        (&Transform, &Projection),
        (
            With<PrimaryGameCamera>,
            Without<MapPreviewCamera>,
            Without<ViewportSortableParent>,
            Without<ViewportSortablePromotableChild>,
        ),
    >,
) -> Option<DiagonalViewportSortScope> {
    sim?;
    let Ok((transform, projection)) = cameras.single() else {
        return None;
    };
    let Projection::Orthographic(orthographic) = projection else {
        return None;
    };
    if !precise_sort_scope_enabled(orthographic.scale) {
        return None;
    }
    let (width, height) = windows
        .iter()
        .next()
        .map(|window| (window.width(), window.height()))
        .unwrap_or((1280.0, 720.0));
    Some(DiagonalViewportSortScope::from_camera(
        transform.translation.truncate(),
        orthographic.scale,
        width,
        height,
    ))
}

fn parent_is_in_viewport_sort_scope(
    parent: &ViewportSortableParent,
    sprite_bounds: Option<SpriteScreenBounds>,
    scope: Option<TileViewportBounds>,
    precise_scope: Option<DiagonalViewportSortScope>,
) -> bool {
    let Some(scope) = scope else {
        // Las pruebas del sorter puro y los contextos sin cámara continúan
        // representando el stream completo, como el C++ cuando el draw-proc
        // recibe explícitamente todos los producers.
        return true;
    };
    let source_in_scope = match precise_scope {
        Some(precise_scope) => precise_scope.parent_source_reaches_viewport(parent, Some(scope)),
        None => {
            let Some((tx, ty)) = viewport_parent_source_tile(parent.insertion_key) else {
                return false;
            };
            scope.tx0 <= tx && tx < scope.tx1 && scope.ty0 <= ty && ty < scope.ty1
        }
    };
    if !source_in_scope {
        return false;
    }
    let Some(precise_scope) = precise_scope else {
        return true;
    };
    if parent.sprite_id == EMPTY_BOUNDING_BOX_SPRITE_ID {
        precise_scope.parent_bounds_reach_viewport(parent.bounds)
    } else {
        sprite_bounds.map_or_else(
            || precise_scope.parent_bounds_reach_viewport(parent.bounds),
            |sprite| precise_scope.sprite_reaches_viewport(sprite),
        )
    }
}

#[derive(Clone, Copy, Debug)]
struct ViewportParentSortState {
    included: bool,
    can_promote_child: bool,
    screen_band_range: Option<(i64, i64)>,
}

impl ViewportParentSortState {
    fn can_promote_child(self) -> bool {
        self.can_promote_child
    }
}

fn child_promotion_is_before(
    candidate: &ViewportSortablePromotableChild,
    entity: Entity,
    current: &(u8, u64),
) -> bool {
    (candidate.combine_ordinal, entity.to_bits()) < *current
}

fn child_promotion_parent(
    child: &ViewportSortablePromotableChild,
    source_depth: f32,
) -> ViewportSortableParent {
    ViewportSortableParent {
        sprite_id: child.sprite_id,
        bounds: child.bounds,
        insertion_key: child.insertion_key,
        source_depth,
    }
}

#[derive(Clone, Copy, Debug)]
struct ViewportPromotionCandidate {
    original_parent: Entity,
    child_entity: Entity,
    combine_ordinal: u8,
    entity_bits: u64,
    promoted_parent: ViewportSortableParent,
    current_depth: f32,
}

struct ViewportSegmentProxyCandidate {
    candidate: ViewportPromotionCandidate,
    band: i64,
    sprite: Sprite,
    anchor: Anchor,
    transform: Transform,
    chunk: Option<crate::render::MapTileChunk>,
}

fn segment_proxy_insertion_order(
    left: &ViewportSegmentProxyCandidate,
    right: &ViewportSegmentProxyCandidate,
) -> std::cmp::Ordering {
    left.candidate
        .promoted_parent
        .insertion_key
        .cmp(&right.candidate.promoted_parent.insertion_key)
        .then_with(|| left.band.cmp(&right.band))
        .then_with(|| {
            left.candidate
                .combine_ordinal
                .cmp(&right.candidate.combine_ordinal)
        })
        .then_with(|| {
            bridge_pillar_insertion_tie(&left.candidate.promoted_parent).cmp(
                &bridge_pillar_insertion_tie(&right.candidate.promoted_parent),
            )
        })
        .then_with(|| left.candidate.entity_bits.cmp(&right.candidate.entity_bits))
}

fn transforms_have_same_bits(left: &Transform, right: &Transform) -> bool {
    left.translation.to_array().map(f32::to_bits) == right.translation.to_array().map(f32::to_bits)
        && left.rotation.to_array().map(f32::to_bits) == right.rotation.to_array().map(f32::to_bits)
        && left.scale.to_array().map(f32::to_bits) == right.scale.to_array().map(f32::to_bits)
}

fn colors_have_same_bits(left: Color, right: Color) -> bool {
    let components = |color: Color| {
        let values = match color {
            Color::Srgba(value) => value.to_f32_array(),
            Color::LinearRgba(value) => value.to_f32_array(),
            Color::Hsla(value) => value.to_f32_array(),
            Color::Hsva(value) => value.to_f32_array(),
            Color::Hwba(value) => value.to_f32_array(),
            Color::Laba(value) => value.to_f32_array(),
            Color::Lcha(value) => value.to_f32_array(),
            Color::Oklaba(value) => value.to_f32_array(),
            Color::Oklcha(value) => value.to_f32_array(),
            Color::Okhsla(value) => value.to_f32_array(),
            Color::Okhsva(value) => value.to_f32_array(),
            Color::Okhwba(value) => value.to_f32_array(),
            Color::Xyza(value) => value.to_f32_array(),
        };
        values.map(f32::to_bits)
    };
    std::mem::discriminant(&left) == std::mem::discriminant(&right)
        && components(left) == components(right)
}

/// Avoid false Sprite changes for ordinary map images. Slice modes retain
/// their existing refresh path until their float parameters are also covered.
fn segment_proxy_sprite_matches(left: &Sprite, right: &Sprite) -> bool {
    let image_mode_matches = match (&left.image_mode, &right.image_mode) {
        (SpriteImageMode::Auto, SpriteImageMode::Auto) => true,
        (SpriteImageMode::Scale(left), SpriteImageMode::Scale(right)) => left == right,
        _ => false,
    };
    let size_bits = |size: Option<Vec2>| size.map(|value| value.to_array().map(f32::to_bits));
    let rect_bits = |rect: Option<Rect>| {
        rect.map(|value| {
            [
                value.min.x.to_bits(),
                value.min.y.to_bits(),
                value.max.x.to_bits(),
                value.max.y.to_bits(),
            ]
        })
    };
    image_mode_matches
        && left.image == right.image
        && left.texture_atlas == right.texture_atlas
        && colors_have_same_bits(left.color, right.color)
        && left.flip_x == right.flip_x
        && left.flip_y == right.flip_y
        && size_bits(left.custom_size) == size_bits(right.custom_size)
        && rect_bits(left.rect) == rect_bits(right.rect)
}

/// Fila de diagnóstico para una copia que se ordena dentro de una banda
/// nativa, pero que no participa del sorter global.
///
/// El proxy conserva el parent lógico de `SpriteCombine` y el mismo bounds del
/// sprite promovido; sólo cambia el contexto de orden (`band` y la profundidad
/// local). Esta separación permite comparar la composición efectiva con el
/// stream de OpenTTD sin hacer pasar la copia efímera por un parent global.
#[derive(Clone, Copy, Debug)]
struct ViewportSegmentProxyTrace {
    band: i64,
    band_ordinal: usize,
    source_child: Entity,
    original_parent: Entity,
    parent: ViewportSortableParent,
    source_depth: f32,
    sorted_depth: f32,
}

const VIEWPORT_SEGMENT_PROXY_EDGE_STEP: f32 = 0.000_001;

fn assign_segment_proxy_depths(
    pending: &[usize],
    lower: Option<f32>,
    upper: Option<f32>,
    depths: &mut [f32],
) {
    if pending.is_empty() {
        return;
    }
    let count = pending.len() as f32;
    for (index, &proxy_index) in pending.iter().enumerate() {
        let offset = index as f32 + 1.0;
        depths[proxy_index] = match (lower, upper) {
            (Some(lower), Some(upper)) if (upper - lower).abs() > f32::EPSILON => {
                lower + (upper - lower) * offset / (count + 1.0)
            }
            (Some(lower), Some(_)) => lower + VIEWPORT_SEGMENT_PROXY_EDGE_STEP * offset,
            (Some(lower), None) => lower + VIEWPORT_SEGMENT_PROXY_EDGE_STEP * offset,
            (None, Some(upper)) => {
                upper - VIEWPORT_SEGMENT_PROXY_EDGE_STEP * (count - index as f32)
            }
            (None, None) => VIEWPORT_SEGMENT_PROXY_EDGE_STEP * offset,
        };
    }
}

/// Local band parents also end a global parent's child draw block. Otherwise
/// both the child and the proxy interpolate into the same depth slot and ECS
/// allocation order decides which opaque pixels survive.
fn restrict_child_windows_before_segment_proxies(
    parents: &[(Entity, ViewportSortableParent, f32)],
    proxy_depths: &mut [f32],
    windows: &mut EntityHashMap<f32>,
) {
    proxy_depths.sort_unstable_by(f32::total_cmp);
    for &(entity, _, depth) in parents {
        let index = proxy_depths.partition_point(|&proxy_depth| proxy_depth <= depth);
        if let Some(&limit) = proxy_depths.get(index) {
            windows
                .entry(entity)
                .and_modify(|upper| *upper = upper.min(limit))
                .or_insert(limit);
        }
    }
}

/// Asigna a los proxies de una banda entre los slots de sus parents normales.
///
/// El sorter nativo se ejecuta una vez por banda. Los parents normales ya
/// tienen un orden global que no presenta inversiones entre bandas, así que
/// basta con mantener sus slots y ordenar cada conjunto local junto con sus
/// proxies. No incluir los proxies en la lista global evita que siete copias
/// efímeras consuman slots y desplacen a todo el mapa.
fn segment_proxy_depths_for_band(
    band: i64,
    candidates: &[ViewportSegmentProxyCandidate],
    global_sorted_parents: &[(Entity, ViewportSortableParent, f32)],
    parent_states: &EntityHashMap<ViewportParentSortState>,
) -> Vec<f32> {
    // El sorter nativo recibe los parents en el barrido de
    // `ViewportAddLandscape`, no en el orden ya resultante del sorter global.
    // Esto sólo se nota cuando dos cajas no se solapan: el algoritmo conserva
    // entonces el orden de inserción. Los proxies se crean después del pase
    // global, así que agregarlos al final cambia el desempate entre teselas.
    // La clave recupera la misma fila diagonal, ordinal local y ordinal del
    // child que dio origen a la promoción.
    let mut entries: Vec<(Option<usize>, ParentSprite, Option<f32>, u64, u8, i64, u64)> =
        Vec::new();
    for (global_index, &(entity, parent, depth)) in global_sorted_parents.iter().enumerate() {
        let reaches_band = parent_states
            .get(&entity)
            .map(|state| {
                state.included
                    && state
                        .screen_band_range
                        .is_some_and(|(start, end)| start <= band && band < end)
            })
            .unwrap_or(true);
        if !reaches_band {
            continue;
        }
        let sprite = if parent.sprite_id == EMPTY_BOUNDING_BOX_SPRITE_ID {
            ParentSprite::empty_bounding_box(entity.to_bits(), parent.bounds)
        } else {
            ParentSprite::sprite(entity.to_bits(), parent.sprite_id, parent.bounds)
        };
        entries.push((
            None,
            sprite,
            Some(depth),
            parent.insertion_key,
            (parent.insertion_key & u64::from(u8::MAX)) as u8,
            bridge_pillar_insertion_tie(&parent),
            global_index as u64,
        ));
    }
    for (index, candidate) in candidates.iter().enumerate() {
        entries.push((
            Some(index),
            ParentSprite::sprite(
                candidate.candidate.child_entity.to_bits(),
                candidate.candidate.promoted_parent.sprite_id,
                candidate.candidate.promoted_parent.bounds,
            ),
            None,
            candidate.candidate.promoted_parent.insertion_key,
            candidate.candidate.combine_ordinal,
            bridge_pillar_insertion_tie(&candidate.candidate.promoted_parent),
            candidate.candidate.entity_bits,
        ));
    }

    entries.sort_unstable_by_key(
        |(_, _, _, insertion_key, ordinal, pillar_tie, tie_breaker)| {
            (*insertion_key, *ordinal, *pillar_tie, *tie_breaker)
        },
    );

    let parents: Vec<_> = entries
        .iter()
        .map(|(_, parent, _, _, _, _, _)| parent.clone())
        .collect();
    let order = viewport_sort_parent_sprites(&parents);
    let mut depths = vec![0.0; candidates.len()];
    let mut pending = Vec::new();
    let mut lower = None;
    for index in order {
        if let Some(proxy_index) = entries[index].0 {
            pending.push(proxy_index);
            continue;
        }
        let upper = entries[index].2;
        assign_segment_proxy_depths(&pending, lower, upper, &mut depths);
        pending.clear();
        lower = upper;
    }
    assign_segment_proxy_depths(&pending, lower, None, &mut depths);
    depths
}

/// IDs de assets cuyo tamaño o contenido cambió desde el último pase.
///
/// `Assets<T>` se marca como cambiado también cuando otro sistema toma un
/// `ResMut` para actualizar su bookkeeping. El sorter sólo necesita
/// invalidarse cuando el evento afecta a una textura o layout que realmente
/// usa uno de sus parents.
fn changed_asset_ids<A: bevy::asset::Asset>(
    messages: Option<&Messages<AssetEvent<A>>>,
    cursor: &mut MessageCursor<AssetEvent<A>>,
) -> std::collections::HashSet<AssetId<A>> {
    let Some(messages) = messages else {
        return std::collections::HashSet::new();
    };
    cursor
        .read(messages)
        .map(|event| match event {
            AssetEvent::Added { id }
            | AssetEvent::Modified { id }
            | AssetEvent::Removed { id }
            | AssetEvent::Unused { id }
            | AssetEvent::LoadedWithDependencies { id } => *id,
        })
        .collect()
}

/// Micro-slot estable dentro de una fila diagonal.
///
/// Bevy necesita Z distintos para aplicar un intercambio de parents que
/// originalmente compartían la misma fila. El rango queda por debajo de una
/// fila siguiente (`0.01`) y se normaliza por el ancho del mapa para no
/// agrandarse en mundos grandes.
pub(crate) fn viewport_source_depth(base_depth: f32, tx: u32, map_width: u32) -> f32 {
    const ROW_FRACTION: f32 = 0.005;
    let max_column = map_width.saturating_sub(1);
    if max_column == 0 {
        return base_depth;
    }
    let rank = max_column.saturating_sub(tx).min(max_column);
    base_depth + rank as f32 / max_column as f32 * ROW_FRACTION
}

/// Escribe el orden efectivo del sorter Rust cuando se pide explícitamente.
///
/// El stream es diagnóstico: a diferencia de `world-draw`, refleja las
/// entidades que llegaron al compositor Bevy, su orden de inserción nativo y
/// la reasignación final de slots. Permite contrastar una captura raster con
/// el `ViewportDoDraw` real de OpenTTD sin inferir el orden desde un PNG.
#[allow(clippy::too_many_arguments)]
fn export_viewport_sort_trace(
    input: &[(Entity, ViewportSortableParent, f32)],
    order: &[usize],
    sorted_depths: &[f32],
    scope: Option<TileViewportBounds>,
    precise_scope: Option<DiagonalViewportSortScope>,
    parent_states: &EntityHashMap<ViewportParentSortState>,
    local_proxies: &[ViewportSegmentProxyTrace],
    last_signature: &mut Option<u64>,
) {
    let Some(path) = std::env::var_os("OPENTTDRS_VIEWPORT_SORT_TRACE_OUT") else {
        return;
    };
    let path = Path::new(&path);
    let signature = viewport_sort_trace_signature(
        input,
        order,
        sorted_depths,
        scope,
        precise_scope,
        parent_states,
        local_proxies,
        path,
    );
    if *last_signature == Some(signature) {
        return;
    }
    let parents: Vec<_> = order
        .iter()
        .enumerate()
        .map(|(final_ordinal, &input_index)| {
            let (entity, parent, input_depth) = input[input_index];
            let screen_band_range = parent_states
                .get(&entity)
                .and_then(|state| state.screen_band_range);
            json!({
                "final_ordinal": final_ordinal,
                "input_index": input_index,
                "entity": entity.to_bits(),
                "sprite_id": parent.sprite_id,
                "insertion_key": parent.insertion_key,
                "source_depth": parent.source_depth,
                "input_depth": input_depth,
                "sorted_depth": sorted_depths[input_index],
                "screen_band_range": screen_band_range.map(|(start, end)| json!({
                    "start": start,
                    "end": end,
                })),
                "world_bounds": {
                    "xmin": parent.bounds.xmin,
                    "ymin": parent.bounds.ymin,
                    "zmin": parent.bounds.zmin,
                    "xmax": parent.bounds.xmax,
                    "ymax": parent.bounds.ymax,
                    "zmax": parent.bounds.zmax,
                },
            })
        })
        .collect();
    let local_proxies: Vec<_> = local_proxies
        .iter()
        .map(|proxy| {
            let parent = proxy.parent;
            json!({
                "band": proxy.band,
                "band_ordinal": proxy.band_ordinal,
                "source_child": proxy.source_child.to_bits(),
                "original_parent": proxy.original_parent.to_bits(),
                "sprite_id": parent.sprite_id,
                "insertion_key": parent.insertion_key,
                "source_depth": proxy.source_depth,
                "sorted_depth": proxy.sorted_depth,
                "world_bounds": {
                    "xmin": parent.bounds.xmin,
                    "ymin": parent.bounds.ymin,
                    "zmin": parent.bounds.zmin,
                    "xmax": parent.bounds.xmax,
                    "ymax": parent.bounds.ymax,
                    "zmax": parent.bounds.zmax,
                },
            })
        })
        .collect();
    let document = json!({
        "contract": "openttdrs-viewport-sort",
        "schema_version": 1,
        "stage": "post_viewport_sprite_sorter",
        "scope": scope.map(|scope| json!({
            "tx0": scope.tx0,
            "ty0": scope.ty0,
            "tx1": scope.tx1,
            "ty1": scope.ty1,
        })),
        "precise_scope": precise_scope.map(|scope| json!({
            "row_min": scope.row_min,
            "row_max": scope.row_max,
            "column_min": scope.column_min,
            "column_max": scope.column_max,
            "screen_left": scope.screen_left,
            "screen_right": scope.screen_right,
            "screen_bottom": scope.screen_bottom,
            "screen_top": scope.screen_top,
            "band_height": scope.band_height,
        })),
        "parents_before_sort": input.len(),
        "parents": parents,
        "local_proxies": local_proxies,
    });
    match serde_json::to_vec(&document)
        .and_then(|bytes| std::fs::write(path, bytes).map_err(serde_json::Error::io))
    {
        Ok(()) => *last_signature = Some(signature),
        Err(error) => warn!(
            "No se pudo escribir OPENTTDRS_VIEWPORT_SORT_TRACE_OUT={}: {error}",
            path.display()
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn viewport_sort_trace_signature(
    input: &[(Entity, ViewportSortableParent, f32)],
    order: &[usize],
    sorted_depths: &[f32],
    scope: Option<TileViewportBounds>,
    precise_scope: Option<DiagonalViewportSortScope>,
    parent_states: &EntityHashMap<ViewportParentSortState>,
    local_proxies: &[ViewportSegmentProxyTrace],
    path: &Path,
) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut hasher);
    input.len().hash(&mut hasher);
    for (entity, parent, input_depth) in input {
        entity.to_bits().hash(&mut hasher);
        parent.sprite_id.hash(&mut hasher);
        parent.bounds.xmin.hash(&mut hasher);
        parent.bounds.ymin.hash(&mut hasher);
        parent.bounds.zmin.hash(&mut hasher);
        parent.bounds.xmax.hash(&mut hasher);
        parent.bounds.ymax.hash(&mut hasher);
        parent.bounds.zmax.hash(&mut hasher);
        parent.insertion_key.hash(&mut hasher);
        parent.source_depth.to_bits().hash(&mut hasher);
        input_depth.to_bits().hash(&mut hasher);
        match parent_states.get(entity) {
            Some(state) => {
                1_u8.hash(&mut hasher);
                state.included.hash(&mut hasher);
                state.can_promote_child.hash(&mut hasher);
                state.screen_band_range.hash(&mut hasher);
            }
            None => 0_u8.hash(&mut hasher),
        }
    }
    order.hash(&mut hasher);
    sorted_depths.len().hash(&mut hasher);
    for depth in sorted_depths {
        depth.to_bits().hash(&mut hasher);
    }
    match scope {
        Some(scope) => {
            1_u8.hash(&mut hasher);
            scope.tx0.hash(&mut hasher);
            scope.ty0.hash(&mut hasher);
            scope.tx1.hash(&mut hasher);
            scope.ty1.hash(&mut hasher);
        }
        None => 0_u8.hash(&mut hasher),
    }
    match precise_scope {
        Some(scope) => {
            1_u8.hash(&mut hasher);
            scope.row_min.hash(&mut hasher);
            scope.row_max.hash(&mut hasher);
            scope.column_min.hash(&mut hasher);
            scope.column_max.hash(&mut hasher);
            scope.screen_left.hash(&mut hasher);
            scope.screen_right.hash(&mut hasher);
            scope.screen_bottom.hash(&mut hasher);
            scope.screen_top.hash(&mut hasher);
            scope.band_height.hash(&mut hasher);
        }
        None => 0_u8.hash(&mut hasher),
    }
    local_proxies.len().hash(&mut hasher);
    for proxy in local_proxies {
        proxy.band.hash(&mut hasher);
        proxy.band_ordinal.hash(&mut hasher);
        proxy.source_child.to_bits().hash(&mut hasher);
        proxy.original_parent.to_bits().hash(&mut hasher);
        proxy.parent.sprite_id.hash(&mut hasher);
        proxy.parent.insertion_key.hash(&mut hasher);
        proxy.parent.bounds.xmin.hash(&mut hasher);
        proxy.parent.bounds.ymin.hash(&mut hasher);
        proxy.parent.bounds.zmin.hash(&mut hasher);
        proxy.parent.bounds.xmax.hash(&mut hasher);
        proxy.parent.bounds.ymax.hash(&mut hasher);
        proxy.parent.bounds.zmax.hash(&mut hasher);
        proxy.source_depth.to_bits().hash(&mut hasher);
        proxy.sorted_depth.to_bits().hash(&mut hasher);
    }
    hasher.finish()
}

// Commands are applied in this order, which also determines entity recycling
// and dense-table swaps. A fresh HashMap seed must not choose that order.
fn retired_segment_proxies_in_order(
    proxies: HashMap<(Entity, i64), Entity>,
) -> impl Iterator<Item = Entity> {
    let mut retired: Vec<_> = proxies.into_iter().collect();
    retired.sort_unstable_by_key(|&((source, band), _)| (band, source.to_bits()));
    retired.into_iter().map(|(_, entity)| entity)
}

/// Aplica el ordenador de OpenTTD a los parents del viewport actual.
///
/// La lista nativa es local a cada `ViewportDoDraw`. El renderer puede retener
/// chunks de prefetch fuera de la cámara, pero esos producers no pueden ocupar
/// slots del pase visible. El coste se paga durante un remap, una modificación
/// de parent, un cambio de visibilidad o un desplazamiento de viewport; nunca
/// por frame estable.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sort_viewport_sortable_parents(
    mut commands: Commands,
    mut parents: Query<
        (
            Entity,
            Ref<ViewportSortableParent>,
            Option<Mut<Visibility>>,
            &mut Transform,
            Option<(Ref<Sprite>, Ref<Anchor>)>,
            Option<&crate::render::MapTileChunk>,
            Option<Ref<ViewportSortableSegmentedSource>>,
        ),
        Without<ViewportSortableSegmentProxy>,
    >,
    mut segment_proxies: Query<
        (
            Entity,
            Mut<ViewportSortableSegmentProxy>,
            Mut<ViewportSortableParent>,
            Mut<Visibility>,
            Mut<Transform>,
            Mut<Sprite>,
            Mut<Anchor>,
            Option<&crate::render::MapTileChunk>,
        ),
        With<ViewportSortableSegmentProxy>,
    >,
    mut promotable_children: Query<
        (
            Entity,
            Ref<ViewportSortableChild>,
            Ref<ViewportSortablePromotableChild>,
            Option<Ref<ViewportSortableSegmentedChild>>,
            Option<Mut<Visibility>>,
            &mut Transform,
            Option<(Mut<Sprite>, Mut<Anchor>)>,
            Option<&crate::render::MapTileChunk>,
            Option<&ViewportSortableSegmentedSource>,
        ),
        (
            With<ViewportSortablePromotableChild>,
            Without<ViewportSortableParent>,
        ),
    >,
    mut removed: RemovedComponents<ViewportSortableParent>,
    mut child_depth_windows: ResMut<ViewportSortableChildDepthWindows>,
    viewport: ViewportSortScopeInputs,
    image_events: Option<Res<Messages<AssetEvent<Image>>>>,
    atlas_events: Option<Res<Messages<AssetEvent<TextureAtlasLayout>>>>,
    mut image_event_cursor: Local<MessageCursor<AssetEvent<Image>>>,
    mut atlas_event_cursor: Local<MessageCursor<AssetEvent<TextureAtlasLayout>>>,
    images: Option<Res<Assets<Image>>>,
    texture_atlases: Option<Res<Assets<TextureAtlasLayout>>>,
    mut previous_scope: Local<Option<ViewportSortScopeState>>,
    mut previous_trace_signature: Local<Option<u64>>,
) {
    let _measurement = crate::performance::measure(crate::performance::Phase::Sort);
    let scope = viewport_sort_scope(
        viewport.sim.as_deref(),
        &viewport.windows,
        &viewport.cameras,
    );
    let precise_scope = viewport_precise_sort_scope(
        viewport.sim.as_deref(),
        &viewport.windows,
        &viewport.cameras,
    );
    let scope_state = ViewportSortScopeState {
        scope,
        precise_scope,
    };
    let scope_changed = previous_scope.as_ref() != Some(&scope_state);
    *previous_scope = Some(scope_state);

    // La geometría precisa depende de que Bevy haya materializado la imagen o
    // el layout del atlas. Esa carga no modifica `Sprite` ni `Anchor`, pero sí
    // puede convertir un fallback de bounds 3D en el rectángulo real del PNG;
    // sin esta invalidación un parent grande podía quedarse fuera del viewport
    // en el borde durante toda su vida. No usamos `Res::is_changed` aquí:
    // otros sistemas toman `ResMut<Assets<Image>>` para actualizar caches sin
    // cambiar el rectángulo que el sorter debe considerar.
    let changed_image_ids = changed_asset_ids(image_events.as_deref(), &mut image_event_cursor);
    let changed_atlas_ids = changed_asset_ids(atlas_events.as_deref(), &mut atlas_event_cursor);
    let asset_geometry_changed = (!changed_image_ids.is_empty() || !changed_atlas_ids.is_empty())
        && parents.iter_mut().any(|(_, _, _, _, sprite, _, _)| {
            let Some((sprite, _)) = sprite else {
                return false;
            };
            changed_image_ids.contains(&sprite.image.id())
                || sprite
                    .texture_atlas
                    .as_ref()
                    .is_some_and(|atlas| changed_atlas_ids.contains(&atlas.layout.id()))
        });
    let mut needs_sort = scope_changed || asset_geometry_changed || removed.read().next().is_some();
    for (_, parent, visibility, _, sprite, _, segmented_source) in &mut parents {
        needs_sort |= parent.is_added()
            || parent.is_changed()
            || visibility.as_ref().is_some_and(DetectChanges::is_changed)
            || segmented_source
                .as_ref()
                .is_some_and(DetectChanges::is_changed)
            || sprite
                .as_ref()
                .is_some_and(|(sprite, anchor)| sprite.is_changed() || anchor.is_changed());
    }
    for (_, child, promotable, segmented, visibility, _, sprite, _, segmented_source) in
        &mut promotable_children
    {
        needs_sort |= child.is_added()
            || child.is_changed()
            || promotable.is_added()
            || promotable.is_changed()
            || segmented.as_ref().is_some_and(DetectChanges::is_added)
            || visibility.as_ref().is_some_and(DetectChanges::is_changed)
            || (segmented_source.is_none()
                && sprite
                    .as_ref()
                    .is_some_and(|(sprite, anchor)| sprite.is_changed() || anchor.is_changed()));
    }
    // Los proxies se crean con Commands al final de una pasada. Su primer
    // tick debe disparar una segunda pasada para recibir el slot final, pero
    // sus cambios de sprite/depth posteriores los produce este mismo sistema
    // y no deben convertir el fast path estable en un bucle infinito.
    for (_, proxy, _, _, _, _, _, _) in &mut segment_proxies {
        needs_sort |= proxy.is_added();
    }
    if !needs_sort {
        return;
    }

    let mut existing_segment_proxies = HashMap::new();
    for (entity, proxy, _, _, _, _, _, _) in &mut segment_proxies {
        existing_segment_proxies.insert((proxy.source_child, proxy.band), entity);
    }

    // Una fuente segmentada puede haber quedado recortada por la pasada
    // anterior. Restaurarla antes de calcular bounds hace que el siguiente
    // paneo o cambio de escala vuelva a partir siempre del PNG completo; el Z
    // vivo se conserva porque el sorter y la animación lo actualizan fuera de
    // esta caché.
    if precise_scope.is_none() {
        for (_, _, _, segmented, mut visibility, mut transform, sprite, _, segmented_source) in
            &mut promotable_children
        {
            if segmented.is_none() {
                continue;
            }
            let Some(source) = segmented_source else {
                continue;
            };
            let Some((mut sprite, _)) = sprite else {
                continue;
            };
            let live_z = transform.translation.z;
            let mut source_transform = source.transform;
            source_transform.translation.z = live_z;
            *sprite = source.sprite.clone();
            *transform = source_transform;
            if let Some(mut visibility) = visibility.take() {
                *visibility = Visibility::Inherited;
            }
        }
    }

    // `ViewportDoDraw` omite los vehículos antes de ordenar los parents cuando
    // el exportador de OpenTTD prepara un raster limpio. Ocultarlos después de
    // este sistema no alcanza: aunque no rastericen, todavía pueden reservar
    // slots y cambiar la profundidad de edificios e infraestructura. El
    // identificador reservado es compartido por cuerpos y unidades de
    // consist; en una partida normal el stream permanece sin cambios.
    let clean_capture = crate::bevy_app::static_map_capture_requested();
    let mut input = Vec::new();
    let mut parent_states = EntityHashMap::new();
    for (entity, parent, mut visibility, transform, sprite, _chunk, segmented_source) in
        &mut parents
    {
        let parent = *parent;
        let current_visible = visibility
            .as_ref()
            .is_none_or(|visibility| **visibility != Visibility::Hidden);
        let source_sprite = segmented_source
            .as_ref()
            .map(|source| &source.sprite)
            .or_else(|| sprite.as_ref().map(|(sprite, _)| &**sprite));
        let source_transform = segmented_source
            .as_ref()
            .map(|source| &source.transform)
            .unwrap_or(&*transform);
        let sprite_bounds = precise_scope.and_then(|_| {
            source_sprite.and_then(|source_sprite| {
                let anchor = sprite.as_ref().map(|(_, anchor)| &**anchor)?;
                sprite_screen_bounds(
                    source_sprite,
                    anchor,
                    source_transform,
                    images.as_deref(),
                    texture_atlases.as_deref(),
                )
            })
        });
        let screen_band_range = precise_scope.map(|precise_scope| {
            sprite_bounds.map_or_else(
                || {
                    precise_scope
                        .sprite_band_range(precise_scope.parent_bounds_screen_bounds(parent.bounds))
                },
                |sprite| precise_scope.sprite_band_range(sprite),
            )
        });
        let segment_parent = segmented_source.is_some()
            && precise_scope.is_some()
            && sprite_bounds.is_some_and(|sprite| {
                parent_is_in_viewport_sort_scope(&parent, Some(sprite), scope, precise_scope)
            });
        if let Some(visibility) = visibility.as_mut() {
            if segment_parent {
                if **visibility != Visibility::Hidden {
                    **visibility = Visibility::Hidden;
                }
            } else if segmented_source.is_some() && **visibility == Visibility::Hidden {
                **visibility = Visibility::Inherited;
            }
        }
        // Un parent con fuente completa puede seguir oculto del frame anterior
        // mientras cambia la escala. La visibilidad ECS se restaura arriba;
        // tratarlo como visible en esta misma pasada evita perder un frame al
        // volver del compositor segmentado al global.
        let visible = if segmented_source.is_some() {
            true
        } else {
            current_visible
        };
        let in_scope = !parent_excluded_from_clean_map_capture(&parent, clean_capture)
            && visible
            && !segment_parent
            && parent_is_in_viewport_sort_scope(&parent, sprite_bounds, scope, precise_scope);
        let can_promote_child = precise_scope.is_some_and(|precise_scope| {
            !parent_excluded_from_clean_map_capture(&parent, clean_capture)
                && visible
                && sprite_bounds
                    .is_some_and(|sprite| !precise_scope.sprite_reaches_viewport(sprite))
                && precise_scope.parent_source_reaches_viewport(&parent, scope)
        });
        parent_states.insert(
            entity,
            ViewportParentSortState {
                included: in_scope,
                can_promote_child,
                screen_band_range,
            },
        );
        if !in_scope {
            continue;
        }
        input.push((entity, parent, transform.translation.z));
    }

    // Un parent normal de OpenTTD puede aparecer en más de un
    // `ViewportDoDraw` cuando su PNG cruza una frontera horizontal. En Bevy
    // una sola entidad global no puede tener dos profundidades locales sin
    // mover también los píxeles de la otra banda; los parents que publican
    // una fuente completa se representan con una copia recortada por banda.
    let mut segment_parent_candidates = Vec::new();
    if let Some(precise_scope) = precise_scope {
        for (entity, parent, _visibility, transform, sprite, chunk, segmented_source) in
            &mut parents
        {
            let Some(source) = segmented_source else {
                continue;
            };
            let Some((_, anchor)) = sprite.as_ref() else {
                continue;
            };
            let source_bounds = sprite_screen_bounds(
                &source.sprite,
                anchor,
                &source.transform,
                images.as_deref(),
                texture_atlases.as_deref(),
            );
            let Some(source_bounds) = source_bounds else {
                continue;
            };
            if parent_excluded_from_clean_map_capture(&parent, clean_capture)
                || !parent_is_in_viewport_sort_scope(
                    &parent,
                    Some(source_bounds),
                    scope,
                    Some(precise_scope),
                )
            {
                continue;
            }
            let candidate = ViewportPromotionCandidate {
                original_parent: entity,
                child_entity: entity,
                combine_ordinal: (parent.insertion_key & u64::from(u8::MAX)) as u8,
                entity_bits: entity.to_bits(),
                promoted_parent: *parent,
                current_depth: transform.translation.z,
            };
            for band in precise_scope.visible_sprite_bands(source_bounds) {
                let (band_bottom, band_top) = precise_scope.band_screen_bounds(band);
                let Some((clipped_sprite, clipped_transform)) = clip_sprite_to_band(
                    &source.sprite,
                    anchor,
                    &source.transform,
                    band_bottom,
                    band_top,
                    images.as_deref(),
                    texture_atlases.as_deref(),
                ) else {
                    continue;
                };
                segment_parent_candidates.push(ViewportSegmentProxyCandidate {
                    candidate,
                    band,
                    sprite: clipped_sprite,
                    anchor: **anchor,
                    transform: clipped_transform,
                    chunk: chunk.copied(),
                });
            }
        }
    }

    // En un `SpriteCombine`, el primer sprite que alcanza una banda que el
    // parent no cubre se vuelve parent local de esa llamada nativa. Un mismo
    // bloque puede necesitar más de una promoción si sus children agregan
    // bandas distintas; los candidates se deduplican por entidad al final.
    // Cada child sigue apuntando al parent ECS original para conservar el
    // bloque completo; la sincronización habitual mantiene unidos los que no
    // fueron promovidos.
    child_depth_windows.independent_children.clear();
    let mut promotion_by_parent: HashMap<Entity, ViewportPromotionCandidate> = HashMap::new();
    let mut promotion_by_parent_band: HashMap<(Entity, i64), ViewportSegmentProxyCandidate> =
        HashMap::new();
    if let Some(precise_scope) = precise_scope {
        for (
            entity,
            child,
            promotable,
            segmented,
            mut visibility,
            mut transform,
            sprite,
            chunk,
            segmented_source,
        ) in &mut promotable_children
        {
            let Some(parent_state) = parent_states.get(&child.parent).copied() else {
                continue;
            };
            let Some((mut child_sprite, child_anchor)) = sprite else {
                continue;
            };
            let child_transform = *transform;
            let source = match (segmented.as_ref(), segmented_source) {
                (Some(_), Some(source)) => Some(source),
                _ => None,
            };
            let source_backed_segment = source.is_some();
            let (full_sprite, full_transform) = if let Some(source) = source {
                let mut source_transform = source.transform;
                source_transform.translation.z = child_transform.translation.z;
                (source.sprite.clone(), source_transform)
            } else {
                ((*child_sprite).clone(), child_transform)
            };
            if source_backed_segment {
                *child_sprite = full_sprite.clone();
                *transform = full_transform;
            }
            let Some(child_sprite_bounds) = sprite_screen_bounds(
                &full_sprite,
                &child_anchor,
                &full_transform,
                images.as_deref(),
                texture_atlases.as_deref(),
            ) else {
                continue;
            };
            let child_only_bands = if segmented.is_some() {
                precise_scope
                    .child_only_visible_bands(parent_state.screen_band_range, child_sprite_bounds)
            } else {
                Vec::new()
            };
            let hidden = visibility
                .as_ref()
                .is_some_and(|visibility| **visibility == Visibility::Hidden);
            if (parent_state.included && segmented.is_none())
                || (!parent_state.included && !parent_state.can_promote_child())
                || (hidden && !source_backed_segment)
            {
                continue;
            }
            if hidden
                && source_backed_segment
                && let Some(mut visibility) = visibility.take()
            {
                *visibility = Visibility::Inherited;
            }
            if !parent_is_in_viewport_sort_scope(
                &child_promotion_parent(&promotable, full_transform.translation.z),
                Some(child_sprite_bounds),
                scope,
                Some(precise_scope),
            ) {
                continue;
            }
            let candidate_rank = (promotable.combine_ordinal, entity.to_bits());
            let candidate = ViewportPromotionCandidate {
                original_parent: child.parent,
                child_entity: entity,
                combine_ordinal: candidate_rank.0,
                entity_bits: candidate_rank.1,
                promoted_parent: child_promotion_parent(&promotable, full_transform.translation.z),
                current_depth: full_transform.translation.z,
            };
            let source_segment_clips: Option<(
                Option<(Sprite, Transform)>,
                Vec<(Sprite, Transform)>,
            )> = if parent_state.included && source_backed_segment {
                parent_state
                    .screen_band_range
                    .and_then(|(parent_start, parent_end)| {
                        let band_height = precise_scope.band_height as f32;
                        let parent_top =
                            precise_scope.screen_top as f32 - parent_start as f32 * band_height;
                        let parent_bottom =
                            precise_scope.screen_top as f32 - parent_end as f32 * band_height;
                        let base_clip = if child_sprite_bounds.bottom < parent_top
                            && child_sprite_bounds.top > parent_bottom
                        {
                            clip_sprite_to_band(
                                &full_sprite,
                                &child_anchor,
                                &full_transform,
                                parent_bottom,
                                parent_top,
                                images.as_deref(),
                                texture_atlases.as_deref(),
                            )
                            .map(Some)
                        } else {
                            Some(None)
                        };
                        let band_clips = child_only_bands
                            .iter()
                            .copied()
                            .map(|band| {
                                let (band_bottom, band_top) =
                                    precise_scope.band_screen_bounds(band);
                                clip_sprite_to_band(
                                    &full_sprite,
                                    &child_anchor,
                                    &full_transform,
                                    band_bottom,
                                    band_top,
                                    images.as_deref(),
                                    texture_atlases.as_deref(),
                                )
                            })
                            .collect::<Option<Vec<_>>>();
                        base_clip.zip(band_clips)
                    })
            } else {
                None
            };
            let used_segmented_clipping =
                if let Some((base_clip, band_clips)) = source_segment_clips {
                    if let Some((base_sprite, base_transform)) = base_clip {
                        *child_sprite = base_sprite;
                        *transform = base_transform;
                        if let Some(visibility) = visibility.as_mut() {
                            **visibility = Visibility::Inherited;
                        }
                    } else {
                        *child_sprite = full_sprite.clone();
                        *transform = full_transform;
                        if let Some(visibility) = visibility.as_mut() {
                            **visibility = Visibility::Hidden;
                        }
                    }
                    for (band, (clipped_sprite, clipped_transform)) in
                        child_only_bands.iter().copied().zip(band_clips)
                    {
                        let replace = promotion_by_parent_band
                            .get(&(child.parent, band))
                            .is_none_or(|current| {
                                child_promotion_is_before(
                                    &promotable,
                                    entity,
                                    &(
                                        current.candidate.combine_ordinal,
                                        current.candidate.entity_bits,
                                    ),
                                )
                            });
                        if replace {
                            promotion_by_parent_band.insert(
                                (child.parent, band),
                                ViewportSegmentProxyCandidate {
                                    candidate,
                                    band,
                                    sprite: clipped_sprite,
                                    anchor: *child_anchor,
                                    transform: clipped_transform,
                                    chunk: chunk.copied(),
                                },
                            );
                        }
                    }
                    true
                } else {
                    false
                };
            if !used_segmented_clipping
                && (!parent_state.included || segmented.is_none() || !child_only_bands.is_empty())
            {
                let replace = promotion_by_parent
                    .get(&child.parent)
                    .is_none_or(|current| {
                        child_promotion_is_before(
                            &promotable,
                            entity,
                            &(current.combine_ordinal, current.entity_bits),
                        )
                    });
                if replace {
                    promotion_by_parent.insert(child.parent, candidate);
                }
            }
        }
    }
    let promoted_candidates: HashMap<Entity, ViewportPromotionCandidate> = promotion_by_parent
        .into_values()
        .map(|candidate| (candidate.child_entity, candidate))
        .collect();
    let mut promoted_candidates: Vec<_> = promoted_candidates.into_values().collect();
    promoted_candidates.sort_unstable_by(|left, right| {
        left.promoted_parent
            .insertion_key
            .cmp(&right.promoted_parent.insertion_key)
            .then_with(|| left.combine_ordinal.cmp(&right.combine_ordinal))
            .then_with(|| left.entity_bits.cmp(&right.entity_bits))
    });
    let mut promoted_origins = Vec::new();
    for candidate in promoted_candidates {
        promoted_origins.push((candidate.child_entity, candidate.original_parent));
        child_depth_windows
            .independent_children
            .insert(candidate.child_entity);
        input.push((
            candidate.child_entity,
            candidate.promoted_parent,
            candidate.current_depth,
        ));
    }

    // Una promoción segmentada necesita conservar el child completo para las
    // demás bandas. Reutilizar su entidad y cambiarle el Z movería también
    // esos píxeles; en su lugar se mantiene el child original y se materializa
    // una copia recortada por banda. Las copias existentes se actualizan en el
    // mismo pase, mientras que las nuevas entran al sorter en el tick
    // siguiente cuando Bevy aplica el `CommandQueue`.
    let mut segment_proxy_candidates = segment_parent_candidates;
    segment_proxy_candidates.extend(promotion_by_parent_band.into_values());
    segment_proxy_candidates.sort_unstable_by(segment_proxy_insertion_order);

    #[cfg(test)]
    {
        child_depth_windows.sort_runs += 1;
    }

    // La caché sólo es válida para el conjunto actual de parents. Limpiarla
    // también al quedar uno (o ninguno) evita que un child de un chunk
    // descargado conserve el límite de una escena anterior.
    child_depth_windows.next_parent_depth.clear();
    // A source represented entirely by local draw-band proxies has no global
    // slot, but still contributes visible sprites to each native band.
    if input.is_empty() && segment_proxy_candidates.is_empty() {
        for proxy_entity in retired_segment_proxies_in_order(existing_segment_proxies) {
            if let Ok((_, _, _, mut visibility, _, _, _, _)) = segment_proxies.get_mut(proxy_entity)
            {
                visibility.set_if_neq(Visibility::Hidden);
            }
            commands.entity(proxy_entity).despawn();
        }
        return;
    }

    // El query ECS no ofrece un orden contractual. Recuperar el barrido
    // diagonal de `ViewportAddLandscape` es necesario tanto para desempates
    // del C++ como para que dos ejecuciones del mismo save sean idénticas.
    input.sort_unstable_by_key(|(_, parent, _)| {
        (parent.insertion_key, bridge_pillar_insertion_tie(parent))
    });
    let sprite_parents: Vec<_> = input
        .iter()
        .map(|(entity, parent, _)| {
            if parent.sprite_id == EMPTY_BOUNDING_BOX_SPRITE_ID {
                ParentSprite::empty_bounding_box(entity.to_bits(), parent.bounds)
            } else {
                ParentSprite::sprite(entity.to_bits(), parent.sprite_id, parent.bounds)
            }
        })
        .collect();
    let source_depths: Vec<_> = input
        .iter()
        .map(|(_, parent, _)| parent.source_depth)
        .collect();
    let order = viewport_sort_parent_sprites(&sprite_parents);
    let sorted_depths = depths_in_viewport_sort_order_from_order(&order, &source_depths);
    let global_sorted_parents: Vec<_> = order
        .iter()
        .map(|&index| (input[index].0, input[index].1, sorted_depths[index]))
        .collect();

    // En el stream final, cada parent reserva el espacio hasta el siguiente.
    // El último no tiene techo y conserva el delta histórico de sus children.
    for pair in order.windows(2) {
        let parent_index = pair[0];
        let next_parent_index = pair[1];
        child_depth_windows
            .next_parent_depth
            .insert(input[parent_index].0, sorted_depths[next_parent_index]);
    }

    // `sync_viewport_sortable_children` indexes its windows by the original
    // ECS parent. Alias the promoted child slot there and move the invisible
    // original parent to the same slot so all children preserve their block.
    // A vector keeps the choice deterministic when one block contributes
    // multiple promoted children.
    for &(promoted_entity, original_parent) in &promoted_origins {
        let Some(promoted_index) = input
            .iter()
            .position(|(entity, _, _)| *entity == promoted_entity)
        else {
            continue;
        };
        if let Some(next_parent_depth) = child_depth_windows
            .next_parent_depth
            .get(&promoted_entity)
            .copied()
        {
            child_depth_windows
                .next_parent_depth
                .insert(original_parent, next_parent_depth);
        }
        if let Ok((_, _, _, mut transform, _, _, _)) = parents.get_mut(original_parent)
            && transform.translation.z.to_bits() != sorted_depths[promoted_index].to_bits()
        {
            transform.translation.z = sorted_depths[promoted_index];
        }
    }

    for ((entity, _, current_depth), &sorted_depth) in input.iter().zip(&sorted_depths) {
        if (current_depth - sorted_depth).abs() > f32::EPSILON {
            if let Ok((_, _, _, mut transform, _, _, _)) = parents.get_mut(*entity) {
                transform.translation.z = sorted_depth;
            } else if let Ok((_, _, _, _, _, mut transform, _, _, _)) =
                promotable_children.get_mut(*entity)
            {
                transform.translation.z = sorted_depth;
            }
        }
    }

    // Los proxies no entran en el sort global: cada copia sólo existe en una
    // banda y debe ocupar un hueco entre los parents que esa banda realmente
    // recibe. Reusar los slots globales aquí desplazaría el Z de todo el mapa
    // cada vez que aparece un combine segmentado.
    let mut candidates_by_band: HashMap<i64, Vec<ViewportSegmentProxyCandidate>> = HashMap::new();
    for candidate in segment_proxy_candidates {
        candidates_by_band
            .entry(candidate.band)
            .or_default()
            .push(candidate);
    }
    let mut bands: Vec<_> = candidates_by_band.keys().copied().collect();
    bands.sort_unstable();
    let mut local_proxy_trace = Vec::new();
    let mut local_proxy_depths = Vec::new();
    for band in bands {
        let Some(candidates) = candidates_by_band.remove(&band) else {
            continue;
        };
        let proxy_depths = segment_proxy_depths_for_band(
            band,
            &candidates,
            &global_sorted_parents,
            &parent_states,
        );
        local_proxy_depths.extend_from_slice(&proxy_depths);
        for (index, proxy_candidate) in candidates.into_iter().enumerate() {
            local_proxy_trace.push(ViewportSegmentProxyTrace {
                band,
                band_ordinal: index,
                source_child: proxy_candidate.candidate.child_entity,
                original_parent: proxy_candidate.candidate.original_parent,
                parent: proxy_candidate.candidate.promoted_parent,
                source_depth: proxy_candidate.candidate.current_depth,
                sorted_depth: proxy_depths[index],
            });
            let candidate = proxy_candidate.candidate;
            let key = (candidate.child_entity, proxy_candidate.band);
            let mut proxy_transform = proxy_candidate.transform;
            proxy_transform.translation.z = proxy_depths[index];
            if let Some(proxy_entity) = existing_segment_proxies.remove(&key)
                && let Ok((
                    _,
                    mut proxy,
                    mut parent,
                    mut visibility,
                    mut transform,
                    mut sprite,
                    mut anchor,
                    _,
                )) = segment_proxies.get_mut(proxy_entity)
            {
                proxy.set_if_neq(ViewportSortableSegmentProxy {
                    source_child: candidate.child_entity,
                    band: proxy_candidate.band,
                });
                parent.set_if_neq(candidate.promoted_parent);
                visibility.set_if_neq(Visibility::Inherited);
                if !transforms_have_same_bits(&transform, &proxy_transform) {
                    *transform = proxy_transform;
                }
                if !segment_proxy_sprite_matches(&sprite, &proxy_candidate.sprite) {
                    *sprite = proxy_candidate.sprite;
                }
                if anchor.0.to_array().map(f32::to_bits)
                    != proxy_candidate.anchor.0.to_array().map(f32::to_bits)
                {
                    *anchor = proxy_candidate.anchor;
                }
            } else {
                let mut entity = commands.spawn((
                    crate::render::MapVisualLayer,
                    proxy_candidate.sprite,
                    proxy_candidate.anchor,
                    proxy_transform,
                    candidate.promoted_parent,
                    ViewportSortableSegmentProxy {
                        source_child: candidate.child_entity,
                        band: proxy_candidate.band,
                    },
                    Visibility::Inherited,
                ));
                if let Some(chunk) = proxy_candidate.chunk {
                    entity.insert(chunk);
                }
            }
        }
    }
    restrict_child_windows_before_segment_proxies(
        &global_sorted_parents,
        &mut local_proxy_depths,
        &mut child_depth_windows.next_parent_depth,
    );
    // Keep the same ceiling for the invisible source of a promoted child.
    for (promoted_entity, original_parent) in promoted_origins {
        if let Some(&limit) = child_depth_windows.next_parent_depth.get(&promoted_entity) {
            child_depth_windows
                .next_parent_depth
                .insert(original_parent, limit);
        }
    }
    export_viewport_sort_trace(
        &input,
        &order,
        &sorted_depths,
        scope,
        precise_scope,
        &parent_states,
        &local_proxy_trace,
        &mut previous_trace_signature,
    );
    for proxy_entity in retired_segment_proxies_in_order(existing_segment_proxies) {
        // Only retired proxies need hiding before deferred despawn. Reused
        // proxies keep their final visibility without a temporary dirty flag.
        if let Ok((_, _, _, mut visibility, _, _, _, _)) = segment_proxies.get_mut(proxy_entity) {
            visibility.set_if_neq(Visibility::Hidden);
        }
        commands.entity(proxy_entity).despawn();
    }
}

/// Membership and native child insertion ranks are stable until a child is
/// added, removed, reparented, or promoted. Parent poses/windows remain live.
#[derive(Default)]
pub(crate) struct ViewportChildGroups {
    by_child: EntityHashMap<(Entity, f32, Option<u8>)>,
    by_parent: EntityHashMap<Vec<(Entity, f32, Option<u8>)>>,
    /// Dense ECS indices avoid a hash lookup for every child without metadata.
    /// Keep the full entity so a reused index cannot inherit an old ordinal.
    ordinal_entities: Vec<Option<Entity>>,
    independent: EntityHashSet,
    initialized: bool,
}

impl ViewportChildGroups {
    fn has_cached_ordinal(&self, entity: Entity) -> bool {
        self.ordinal_entities
            .get(entity.index_u32() as usize)
            .is_some_and(|&cached| cached == Some(entity))
    }

    fn set_cached_ordinal(&mut self, entity: Entity, present: bool) {
        let index = entity.index_u32() as usize;
        if present {
            if self.ordinal_entities.len() <= index {
                self.ordinal_entities.resize(index + 1, None);
            }
            self.ordinal_entities[index] = Some(entity);
        } else if let Some(slot) = self.ordinal_entities.get_mut(index)
            && *slot == Some(entity)
        {
            *slot = None;
        }
    }

    fn remove_from_group(&mut self, entity: Entity, parent: Entity) {
        if let Some(group) = self.by_parent.get_mut(&parent) {
            group.retain(|&(child, _, _)| child != entity);
            if group.is_empty() {
                self.by_parent.remove(&parent);
            }
        }
    }

    fn refresh<'a>(
        &mut self,
        children: impl Iterator<
            Item = (
                Entity,
                Ref<'a, ViewportSortableChild>,
                Option<Ref<'a, ViewportSortablePromotableChild>>,
            ),
        >,
        removed: impl Iterator<Item = Entity>,
        independent: &EntityHashSet,
        live_count: usize,
        is_live: impl Fn(Entity) -> bool,
    ) -> usize {
        let mut dirty_parents = EntityHashSet::default();
        for entity in removed {
            if let Some((parent, _, _)) = self.by_child.remove(&entity) {
                self.set_cached_ordinal(entity, false);
                self.remove_from_group(entity, parent);
                dirty_parents.insert(parent);
            }
        }
        // Promotion changes are independent of the child component's change tick.
        if self.independent != *independent {
            let changed: Vec<_> = self
                .independent
                .symmetric_difference(independent)
                .copied()
                .collect();
            for entity in changed {
                if let Some(&(parent, depth, ordinal)) = self.by_child.get(&entity) {
                    self.remove_from_group(entity, parent);
                    if !independent.contains(&entity) {
                        self.by_parent
                            .entry(parent)
                            .or_default()
                            .push((entity, depth, ordinal));
                    }
                    dirty_parents.insert(parent);
                }
            }
            self.independent.clone_from(independent);
        }
        for (entity, child, promotable) in children {
            let ordinal_changed = promotable.as_ref().map_or_else(
                || self.has_cached_ordinal(entity),
                DetectChanges::is_changed,
            );
            if self.initialized && !child.is_changed() && !ordinal_changed {
                continue;
            }
            let ordinal = promotable.map(|child| child.combine_ordinal);
            self.set_cached_ordinal(entity, ordinal.is_some());
            if let Some((old_parent, _, _)) = self
                .by_child
                .insert(entity, (child.parent, child.source_depth, ordinal))
            {
                self.remove_from_group(entity, old_parent);
                dirty_parents.insert(old_parent);
            }
            if !independent.contains(&entity) {
                self.by_parent.entry(child.parent).or_default().push((
                    entity,
                    child.source_depth,
                    ordinal,
                ));
            }
            dirty_parents.insert(child.parent);
        }
        // RemovedComponents messages can expire while InGame is not running.
        // New additions are already in by_child, so even replacement by the
        // same number of entities exposes a stale entry as a count mismatch.
        if self.by_child.len() != live_count {
            let stale: Vec<_> = self
                .by_child
                .keys()
                .copied()
                .filter(|&entity| !is_live(entity))
                .collect();
            for entity in stale {
                if let Some((parent, _, _)) = self.by_child.remove(&entity) {
                    self.set_cached_ordinal(entity, false);
                    self.remove_from_group(entity, parent);
                    dirty_parents.insert(parent);
                }
            }
        }
        for parent in &dirty_parents {
            if let Some(group) = self.by_parent.get_mut(parent) {
                group.sort_unstable_by(
                    |(left_entity, left_depth, left_ordinal),
                     (right_entity, right_depth, right_ordinal)| {
                        left_depth
                            .total_cmp(right_depth)
                            // Combine emission is explicit; equal source Z must
                            // not replace it with the allocation order of ECS.
                            .then_with(|| left_ordinal.cmp(right_ordinal))
                            .then_with(|| left_entity.to_bits().cmp(&right_entity.to_bits()))
                    },
                );
            }
        }
        self.initialized = true;
        dirty_parents.len()
    }
}

/// Actualiza los children tras la animación de elevadores y el sort de padres.
///
/// Cada conjunto de children ocupa el intervalo entre su parent y el siguiente
/// parent del sorter. De este modo un sprite de suelo con transparencias no
/// puede cubrir el edificio que OpenTTD dibuja inmediatamente después.
pub(crate) fn sync_viewport_sortable_children(
    parents: Query<
        (Entity, &ViewportSortableParent, &Transform),
        (With<ViewportSortableParent>, Without<ViewportSortableChild>),
    >,
    children: Query<
        (
            Entity,
            Ref<ViewportSortableChild>,
            Option<Ref<ViewportSortablePromotableChild>>,
        ),
        With<ViewportSortableChild>,
    >,
    mut child_transforms: Query<&mut Transform, With<ViewportSortableChild>>,
    child_depth_windows: Res<ViewportSortableChildDepthWindows>,
    mut removed: RemovedComponents<ViewportSortableChild>,
    mut groups: Local<ViewportChildGroups>,
) {
    let _measurement = crate::performance::measure(crate::performance::Phase::Children);
    groups.refresh(
        children.iter(),
        removed.read(),
        &child_depth_windows.independent_children,
        children.count(),
        |entity| children.contains(entity),
    );
    for (parent_entity, children) in &groups.by_parent {
        let Ok((_, parent, parent_transform)) = parents.get(*parent_entity) else {
            continue;
        };
        // Ranks retain AddChildSpriteScreen order; only affected groups re-sort.
        let child_count = children.len();
        let next_parent_depth = child_depth_windows
            .next_parent_depth
            .get(parent_entity)
            .copied();

        for (rank, (entity, source_depth, _)) in children.iter().copied().enumerate() {
            let historical_depth =
                source_depth + (parent_transform.translation.z - parent.source_depth);
            let depth = child_depth_in_parent_interval(
                parent_transform.translation.z,
                next_parent_depth,
                rank,
                child_count,
            )
            .unwrap_or(historical_depth);
            if let Ok(mut transform) = child_transforms.get_mut(entity)
                && (transform.translation.z - depth).abs() > f32::EPSILON
            {
                transform.translation.z = depth;
            }
        }
    }
}

/// Devuelve un micro-slot para un child dentro del bloque de su parent.
///
/// `None` conserva el desplazamiento histórico cuando el parent es el último
/// de la vista o el formato `f32` no deja un valor representable entre ambos
/// slots. En el caso normal todos los children quedan estrictamente entre los
/// dos parents, como en el stream C++.
fn child_depth_in_parent_interval(
    parent_depth: f32,
    next_parent_depth: Option<f32>,
    rank: usize,
    child_count: usize,
) -> Option<f32> {
    let next_parent_depth = next_parent_depth?;
    if parent_depth.partial_cmp(&next_parent_depth) != Some(std::cmp::Ordering::Less)
        || child_count == 0
    {
        return None;
    }
    let fraction = (rank + 1) as f32 / (child_count + 1) as f32;
    let depth = parent_depth + (next_parent_depth - parent_depth) * fraction;
    (parent_depth < depth && depth < next_parent_depth).then_some(depth)
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use bevy::window::PrimaryWindow;
    use openttdrs_core::{GameState, TileCoord, ship_depot_footprint};

    use crate::render::viewport_sort::tile_seq_parent_bounds;
    use crate::sprites::{ship_depot_layers, ship_depot_seq_extent};

    fn viewport_scope_test_world(map_width: u32, map_height: u32) -> World {
        let mut world = World::new();
        world.init_resource::<ViewportSortableChildDepthWindows>();
        world.insert_resource(SimWorld {
            state: GameState::new(map_width, map_height),
            loaded_file: false,
            ottdmap_extras: None,
        });
        world.spawn((Window::default(), PrimaryWindow));
        world.spawn((
            PrimaryGameCamera,
            Transform::from_xyz(0.0, 0.0, 999.0),
            Projection::Orthographic(OrthographicProjection {
                scale: 1.0,
                ..OrthographicProjection::default_2d()
            }),
        ));
        world
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn segment_proxy_retirement_keeps_stable_band_source_order() {
        #[derive(Resource, Default)]
        struct Retired(Vec<Entity>);

        for keep_ordinary_parent in [false, true] {
            for _ in 0..8 {
                let mut world = viewport_scope_test_world(128, 128);
                world.init_resource::<Retired>();
                let sources: Vec<_> = (0..3).map(|_| world.spawn_empty().id()).collect();
                let mut expected = Vec::new();
                // Creation order differs from draw-band order. Neither that
                // order nor a fresh HashMap seed may choose the retirement order.
                for band in [8, 1, 6, 3, 9, 0, 7, 2, 5, 4] {
                    for &source in sources.iter().rev() {
                        let entity = world
                            .spawn((
                                ViewportSortableSegmentProxy {
                                    source_child: source,
                                    band,
                                },
                                ViewportSortableParent {
                                    sprite_id: 5473,
                                    bounds: ParentSpriteBounds::new(0, 0, 0, 15, 15, 31),
                                    insertion_key: viewport_insertion_key(5, 5, 0),
                                    source_depth: 2.0,
                                },
                                Sprite::sized(Vec2::ONE),
                                Transform::from_xyz(0.0, 0.0, 2.0),
                                Anchor::CENTER,
                                Visibility::Inherited,
                            ))
                            .id();
                        expected.push(((band, source.to_bits()), entity));
                    }
                }
                if keep_ordinary_parent {
                    world.spawn((
                        ViewportSortableParent {
                            sprite_id: 1422,
                            bounds: ParentSpriteBounds::new(0, 0, 0, 15, 15, 31),
                            insertion_key: viewport_insertion_key(4, 4, 0),
                            source_depth: 3.0,
                        },
                        Sprite::sized(Vec2::ONE),
                        Transform::from_xyz(0.0, 0.0, 3.0),
                    ));
                }
                expected.sort_unstable_by_key(|&(key, _)| key);
                let expected: Vec<_> = expected.into_iter().map(|(_, entity)| entity).collect();
                let mut schedule = Schedule::default();
                schedule.add_systems(
                    (
                        sort_viewport_sortable_parents,
                        |mut removed: RemovedComponents<ViewportSortableSegmentProxy>,
                         mut retired: ResMut<Retired>| {
                            retired.0.extend(removed.read());
                        },
                    )
                        .chain(),
                );
                schedule.run(&mut world);
                assert_eq!(world.resource::<Retired>().0, expected);
                assert_eq!(
                    world
                        .query::<&ViewportSortableSegmentProxy>()
                        .iter(&world)
                        .count(),
                    0
                );
                // No retirement is replayed in an unchanged scene.
                schedule.run(&mut world);
                assert_eq!(world.resource::<Retired>().0, expected);
            }
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn standalone_segmented_parent_keeps_all_visible_draw_bands() {
        let mut world = viewport_scope_test_world(128, 128);
        let sprite = Sprite {
            custom_size: Some(Vec2::new(100.0, 300.0)),
            rect: Some(Rect::from_corners(Vec2::ZERO, Vec2::new(100.0, 300.0))),
            ..Default::default()
        };
        let transform = Transform::from_xyz(0.0, 0.0, 2.0);
        let source = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 5473,
                    bounds: ParentSpriteBounds::new(0, 0, 0, 15, 15, 31),
                    insertion_key: viewport_insertion_key(5, 5, 0),
                    source_depth: 2.0,
                },
                ViewportSortableSegmentedSource {
                    sprite: sprite.clone(),
                    transform,
                },
                sprite,
                transform,
                Anchor::CENTER,
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(sort_viewport_sortable_parents);
        schedule.run(&mut world);
        schedule.run(&mut world);
        let mut proxies = world.query_filtered::<(
            &ViewportSortableSegmentProxy,
            &Sprite,
            &Anchor,
            &Transform,
            &Visibility,
        ), With<ViewportSortableSegmentProxy>>();
        let mut window = world.query::<&Window>();
        let window = window.single(&world).unwrap();
        let scope = DiagonalViewportSortScope::from_camera(
            Vec2::ZERO,
            1.0,
            window.width(),
            window.height(),
        );
        let source_bounds = SpriteScreenBounds {
            left: -50.0,
            right: 50.0,
            bottom: -150.0,
            top: 150.0,
        };
        let expected_bands = scope.visible_sprite_bands(source_bounds);
        let mut actual_bands: Vec<_> = proxies.iter(&world).map(|(proxy, ..)| proxy.band).collect();
        actual_bands.sort_unstable();
        assert_eq!(actual_bands, expected_bands);
        assert_eq!(world.get::<Visibility>(source), Some(&Visibility::Hidden));
        let mut covered_rows = [0_u8; 300];
        for (proxy, sprite, anchor, transform, visibility) in proxies.iter(&world) {
            assert_eq!(proxy.source_child, source);
            assert_eq!(*visibility, Visibility::Inherited);
            let bounds = sprite_screen_bounds(sprite, anchor, transform, None, None).unwrap();
            assert_eq!(bounds.left, source_bounds.left);
            assert_eq!(bounds.right, source_bounds.right);
            for (row, count) in covered_rows.iter_mut().enumerate() {
                let center = source_bounds.bottom + row as f32 + 0.5;
                *count += u8::from(bounds.bottom <= center && center < bounds.top);
            }
        }
        assert_eq!(covered_rows, [1; 300], "each source row must draw once");

        let mut cameras = world.query_filtered::<&mut Transform, With<PrimaryGameCamera>>();
        cameras.single_mut(&mut world).unwrap().translation.x = 3_000.0;
        schedule.run(&mut world);
        assert_eq!(proxies.iter(&world).count(), 0);
        cameras.single_mut(&mut world).unwrap().translation.x = 0.0;
        schedule.run(&mut world);
        schedule.run(&mut world);
        assert_eq!(proxies.iter(&world).count(), expected_bands.len());
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn repeated_segment_sort_keeps_pose_flags_and_repairs_external_changes() {
        let mut world = viewport_scope_test_world(128, 128);
        let ordinary = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 1422,
                    bounds: ParentSpriteBounds::new(0, 0, 0, 15, 15, 31),
                    insertion_key: viewport_insertion_key(4, 4, 0),
                    source_depth: 3.0,
                },
                Sprite::sized(Vec2::ONE),
                Transform::from_xyz(200.0, 200.0, 3.0),
            ))
            .id();
        let sprite = Sprite {
            custom_size: Some(Vec2::new(100.0, 300.0)),
            rect: Some(Rect::from_corners(Vec2::ZERO, Vec2::new(100.0, 300.0))),
            ..Default::default()
        };
        let transform = Transform::from_xyz(-0.0, 0.0, 2.0);
        let source = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 5473,
                    bounds: ParentSpriteBounds::new(0, 0, 0, 15, 15, 31),
                    insertion_key: viewport_insertion_key(5, 5, 0),
                    source_depth: 2.0,
                },
                ViewportSortableSegmentedSource {
                    sprite: sprite.clone(),
                    transform,
                },
                sprite,
                transform,
                Anchor::CENTER,
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(sort_viewport_sortable_parents);
        schedule.run(&mut world);
        schedule.run(&mut world);
        let mut proxies = world.query_filtered::<
            (Entity, &Transform, &Anchor, &Visibility),
            With<ViewportSortableSegmentProxy>,
        >();
        let expected: Vec<_> = proxies
            .iter(&world)
            .map(|(entity, transform, anchor, visibility)| {
                (entity, *transform, *anchor, *visibility)
            })
            .collect();
        assert!(expected.len() > 1, "source must span native draw bands");
        let expected_sprites: EntityHashMap<_> = expected
            .iter()
            .map(|(entity, ..)| (*entity, world.get::<Sprite>(*entity).unwrap().clone()))
            .collect();
        world.clear_trackers();
        world
            .entity_mut(source)
            .get_mut::<ViewportSortableParent>()
            .unwrap()
            .set_changed();
        schedule.run(&mut world);
        for (entity, transform, anchor, visibility) in &expected {
            let current = world.entity(*entity);
            assert!(transforms_have_same_bits(
                current.get::<Transform>().unwrap(),
                transform
            ));
            assert_eq!(
                current
                    .get::<Anchor>()
                    .unwrap()
                    .0
                    .to_array()
                    .map(f32::to_bits),
                anchor.0.to_array().map(f32::to_bits)
            );
            assert_eq!(current.get::<Visibility>().unwrap(), visibility);
            assert!(segment_proxy_sprite_matches(
                current.get::<Sprite>().unwrap(),
                &expected_sprites[entity]
            ));
        }
        assert_eq!(
            world
                .query_filtered::<(), (
                    With<ViewportSortableSegmentProxy>,
                    Or<(
                        Changed<Transform>,
                        Changed<Anchor>,
                        Changed<Visibility>,
                        Changed<Sprite>,
                    )>,
                )>()
                .iter(&world)
                .count(),
            0,
            "unchanged proxies must not dirty propagation, visibility or bounds"
        );

        let (entity, expected_transform, expected_anchor, expected_visibility) = expected[0];
        world.clear_trackers();
        {
            let mut proxy = world.entity_mut(entity);
            proxy.get_mut::<Transform>().unwrap().scale = Vec3::splat(4.0);
            proxy.get_mut::<Anchor>().unwrap().0.x = -0.0;
            *proxy.get_mut::<Visibility>().unwrap() = Visibility::Hidden;
            let mut sprite = proxy.get_mut::<Sprite>().unwrap();
            sprite.color = Color::linear_rgba(-0.0, 0.0, 0.0, 0.0);
            sprite.flip_x = true;
            sprite.flip_y = true;
            sprite.custom_size = None;
            sprite.rect = None;
            sprite.texture_atlas = Some(TextureAtlas::default());
            sprite.image_mode = SpriteImageMode::Scale(bevy::sprite::SpriteScalingMode::FitEnd);
        }
        world
            .entity_mut(source)
            .get_mut::<ViewportSortableParent>()
            .unwrap()
            .set_changed();
        schedule.run(&mut world);
        let current = world.entity(entity);
        assert!(transforms_have_same_bits(
            current.get::<Transform>().unwrap(),
            &expected_transform
        ));
        assert_eq!(
            current
                .get::<Anchor>()
                .unwrap()
                .0
                .to_array()
                .map(f32::to_bits),
            expected_anchor.0.to_array().map(f32::to_bits)
        );
        assert_eq!(current.get::<Visibility>().unwrap(), &expected_visibility);
        assert!(segment_proxy_sprite_matches(
            current.get::<Sprite>().unwrap(),
            &expected_sprites[&entity]
        ));

        world.clear_trackers();
        world
            .entity_mut(source)
            .get_mut::<ViewportSortableSegmentedSource>()
            .unwrap()
            .transform
            .translation
            .x = 3_000.0;
        world
            .entity_mut(source)
            .get_mut::<Transform>()
            .unwrap()
            .translation
            .x = 3_000.0;
        schedule.set_apply_final_deferred(false);
        schedule.run(&mut world);
        assert_eq!(proxies.iter(&world).count(), expected.len());
        assert!(
            proxies
                .iter(&world)
                .all(|(_, _, _, visibility)| *visibility == Visibility::Hidden)
        );
        schedule.apply_deferred(&mut world);
        assert_eq!(proxies.iter(&world).count(), 0);

        // Recreate the bands, then exercise the empty-input early return.
        world
            .entity_mut(source)
            .get_mut::<ViewportSortableSegmentedSource>()
            .unwrap()
            .transform = transform;
        *world.entity_mut(source).get_mut::<Transform>().unwrap() = transform;
        schedule.set_apply_final_deferred(true);
        schedule.run(&mut world);
        schedule.run(&mut world);
        assert_eq!(proxies.iter(&world).count(), expected.len());
        world.clear_trackers();
        world.despawn(source);
        world.despawn(ordinary);
        schedule.set_apply_final_deferred(false);
        schedule.run(&mut world);
        assert_eq!(proxies.iter(&world).count(), expected.len());
        assert!(
            proxies
                .iter(&world)
                .all(|(_, _, _, visibility)| *visibility == Visibility::Hidden)
        );
        schedule.apply_deferred(&mut world);
        assert_eq!(
            proxies.iter(&world).count(),
            0,
            "retired proxies must leave"
        );
    }

    #[test]
    fn proxy_sprite_comparison_preserves_raw_color_components() {
        use bevy::color::{Hsla, Hsva, Hwba, Laba, Lcha, LinearRgba, Oklaba, Oklcha, Srgba, Xyza};

        let constructors: [fn([f32; 4]) -> Color; 10] = [
            |values| Srgba::from_f32_array(values).into(),
            |values| LinearRgba::from_f32_array(values).into(),
            |values| Hsla::from_f32_array(values).into(),
            |values| Hsva::from_f32_array(values).into(),
            |values| Hwba::from_f32_array(values).into(),
            |values| Laba::from_f32_array(values).into(),
            |values| Lcha::from_f32_array(values).into(),
            |values| Oklaba::from_f32_array(values).into(),
            |values| Oklcha::from_f32_array(values).into(),
            |values| Xyza::from_f32_array(values).into(),
        ];
        for construct in constructors {
            let color = construct([0.0; 4]);
            assert!(colors_have_same_bits(color, color));
            for component in 0..4 {
                for value in [-0.0, 0.5, f32::from_bits(0x7fc0_0001)] {
                    let mut values = [0.0; 4];
                    values[component] = value;
                    let changed = construct(values);
                    assert!(!colors_have_same_bits(color, changed));
                    assert!(colors_have_same_bits(changed, changed));
                }
            }
        }
        assert!(!colors_have_same_bits(
            Color::srgba(0.0, 0.0, 0.0, 0.0),
            Color::linear_rgba(0.0, 0.0, 0.0, 0.0),
        ));
    }

    #[test]
    fn proxy_sprite_comparison_detects_every_image_field_and_preserves_slice_refresh() {
        use bevy::sprite::SpriteScalingMode;

        let images = Assets::<Image>::default();
        let layouts = Assets::<TextureAtlasLayout>::default();
        let image = images.reserve_handle();
        let other_image = images.reserve_handle();
        let layout = layouts.reserve_handle();
        let other_layout = layouts.reserve_handle();
        let original = Sprite {
            image,
            texture_atlas: Some(TextureAtlas {
                layout: layout.clone(),
                index: 0,
            }),
            color: Color::srgba(-0.0, 0.5, 0.75, 1.0),
            custom_size: Some(Vec2::new(-0.0, 20.0)),
            rect: Some(Rect::new(-0.0, 0.0, 10.0, 20.0)),
            ..Default::default()
        };
        assert!(segment_proxy_sprite_matches(&original, &original.clone()));
        let mut changed = vec![original.clone(); 13];
        changed[0].image = other_image;
        changed[1].texture_atlas = None;
        changed[2].texture_atlas = Some(TextureAtlas {
            layout: other_layout,
            index: 0,
        });
        changed[3].texture_atlas = Some(TextureAtlas { layout, index: 1 });
        changed[4].color = Color::srgba(0.0, 0.5, 0.75, 1.0);
        changed[5].flip_x = true;
        changed[6].flip_y = true;
        changed[7].custom_size = None;
        changed[8].custom_size = Some(Vec2::new(0.0, 20.0));
        changed[9].rect = None;
        changed[10].rect = Some(Rect::new(0.0, 0.0, 10.0, 20.0));
        changed[11].rect = Some(Rect::new(-0.0, 0.0, 11.0, 20.0));
        changed[12].image_mode = SpriteImageMode::Scale(SpriteScalingMode::FitEnd);
        for sprite in changed {
            assert!(!segment_proxy_sprite_matches(&original, &sprite));
        }
        for scaling in [
            SpriteScalingMode::FillCenter,
            SpriteScalingMode::FillStart,
            SpriteScalingMode::FillEnd,
            SpriteScalingMode::FitCenter,
            SpriteScalingMode::FitStart,
            SpriteScalingMode::FitEnd,
        ] {
            let scaled = Sprite {
                image_mode: SpriteImageMode::Scale(scaling),
                ..original.clone()
            };
            assert!(segment_proxy_sprite_matches(&scaled, &scaled.clone()));
        }
        for image_mode in [
            SpriteImageMode::Sliced(Default::default()),
            SpriteImageMode::Tiled {
                tile_x: true,
                tile_y: false,
                stretch_value: 1.5,
            },
        ] {
            let sliced = Sprite {
                image_mode,
                ..original.clone()
            };
            assert!(!segment_proxy_sprite_matches(&sliced, &sliced.clone()));
        }
    }

    #[test]
    fn sortable_parents_keep_the_viewport_sorter_order() {
        // Dos edificios que se solapan: el segundo aparece primero después
        // del mismo fast path que usa `ViewportSortParentSprites` en C++.
        let parents = [
            ParentSprite::sprite(1, 1422, ParentSpriteBounds::new(16, 16, 0, 30, 30, 60)),
            ParentSprite::sprite(2, 1423, ParentSpriteBounds::new(0, 0, 0, 20, 20, 60)),
        ];
        assert_eq!(
            depths_in_viewport_sort_order(&parents, &[1.0, 1.000_5]),
            vec![1.000_5, 1.0]
        );
    }

    #[test]
    fn insertion_key_keeps_tile_scan_and_local_draw_order() {
        // En una misma fila diagonal OpenTTD visita primero la mayor X; en
        // una tesela, la fundación queda antes del edificio que la cubre.
        assert!(viewport_insertion_key(8, 2, 0) < viewport_insertion_key(7, 3, 0));
        assert!(viewport_insertion_key(7, 3, 0) < viewport_insertion_key(7, 3, 2));
        assert!(viewport_insertion_key(7, 3, 2) < viewport_insertion_key(6, 4, 0));
    }

    #[test]
    fn vehicle_pass_follows_neighbouring_foundations_but_keeps_source_tile() {
        let key = super::VEHICLE_INSERTION_PASS | super::viewport_insertion_key(181, 29, 9);
        assert!(key > super::viewport_insertion_key(182, 29, 0));
        assert_eq!(super::viewport_parent_source_tile(key), Some((181, 29)));
    }

    #[test]
    fn insertion_key_recovers_the_parent_source_tile() {
        assert_eq!(
            viewport_parent_source_tile(viewport_insertion_key(73, 41, 7)),
            Some((73, 41))
        );
        assert_eq!(viewport_parent_source_tile(0), None);
    }

    #[test]
    fn native_viewport_sort_band_matches_png_scanline_batches() {
        assert_eq!(native_viewport_sort_band_height_px(800.0), 81.0);
        assert_eq!(native_viewport_sort_band_height_px(1_280.0), 51.0);
        assert_eq!(native_viewport_sort_band_height_px(384.0), 128.0);
        assert_eq!(native_viewport_sort_band_height_px(8_192.0), 16.0);
        assert_eq!(native_viewport_sort_band_height_px(0.0), 128.0);
        assert_eq!(native_viewport_sort_band_height_px(f32::NAN), 128.0);
    }

    #[test]
    fn clean_map_capture_excludes_only_vehicle_sort_parents() {
        let vehicle = ViewportSortableParent {
            sprite_id: crate::render::vehicles::VEHICLE_SORT_SPRITE_ID,
            bounds: ParentSpriteBounds::new(0, 0, 0, 1, 1, 1),
            insertion_key: 0,
            source_depth: 1.0,
        };
        let building = ViewportSortableParent {
            sprite_id: 1422,
            ..vehicle
        };

        assert!(parent_excluded_from_clean_map_capture(&vehicle, true));
        assert!(!parent_excluded_from_clean_map_capture(&vehicle, false));
        assert!(!parent_excluded_from_clean_map_capture(&building, true));
    }

    #[test]
    fn viewport_scope_follows_the_native_diagonal_draw_band() {
        assert!(precise_sort_scope_enabled(0.25));
        assert!(precise_sort_scope_enabled(1.0));
        assert!(precise_sort_scope_enabled(2.0));
        assert!(precise_sort_scope_enabled(4.0));
        assert!(precise_sort_scope_enabled(8.0));

        // Centro de la captura Kale (189,126) sobre terreno plano, a 384×320
        // y escala 1. El alcance no es el cuadrado x=181..197,
        // y=118..134: OpenTTD recorre el rectángulo equivalente en
        // row/column, dejando fuera sus dos triángulos.
        let scope = DiagonalViewportSortScope::from_camera(
            Vec2::new(-2_016.0, -5_040.0),
            1.0,
            384.0,
            320.0,
        );
        assert_eq!(
            scope,
            DiagonalViewportSortScope {
                row_min: 303,
                row_max: 343,
                column_min: -71,
                column_max: -55,
                screen_left: -2_208,
                screen_right: -1_824,
                screen_bottom: -5_200,
                screen_top: -4_880,
                band_height: 128,
            }
        );

        assert!(scope.contains_source_tile(189, 126));
        assert!(scope.contains_source_tile(200, 143)); // edificio/puente alto al borde sur.
        assert!(
            !scope.contains_source_tile(181, 134),
            "la esquina del AABB no llega al framebuffer"
        );
        assert!(
            !scope.contains_source_tile(201, 143),
            "no ampliar indefinidamente la banda sur"
        );

        let visible = ParentSpriteBounds::new(3_024, 2_016, 8, 3_039, 2_031, 47);
        assert!(scope.parent_bounds_reach_viewport(visible));
        let distant_south = ParentSpriteBounds::new(3_360, 2_128, 8, 3_375, 2_143, 23);
        assert!(
            !scope.parent_bounds_reach_viewport(distant_south),
            "un producer retenido bajo el viewport no debe alterar slots visibles"
        );

        // `SPR_EMPTY_BOUNDING_BOX` proyecta el extremo exclusivo de su caja
        // (`origin + extent`), no sólo el máximo inclusivo almacenado en el
        // parent. Con una caja 1×1×1, la cara derecha puede entrar en la
        // primera columna visible aunque `2 * (ymax - xmin)` todavía quede
        // fuera. El caso también cubre el fallback 3D antes de materializar
        // un PNG de un parent.
        let edge_scope = DiagonalViewportSortScope {
            row_min: i64::MIN,
            row_max: i64::MAX,
            column_min: i64::MIN,
            column_max: i64::MAX,
            screen_left: 1,
            screen_right: 3,
            screen_bottom: 0,
            screen_top: 3,
            band_height: 128,
        };
        assert!(edge_scope.parent_bounds_reach_viewport(ParentSpriteBounds::new(0, 0, 0, 0, 0, 0)));

        let touching_scope = DiagonalViewportSortScope {
            screen_left: 3,
            ..edge_scope
        };
        assert!(
            !touching_scope.parent_bounds_reach_viewport(ParentSpriteBounds::new(0, 0, 0, 0, 0, 0))
        );

        let empty_bounds = ParentSpriteBounds::new(1_280, 672, 15, 1_295, 687, 15);
        let empty_band_scope = DiagonalViewportSortScope {
            screen_top: -1_676,
            screen_bottom: -4_076,
            band_height: 324,
            ..edge_scope
        };
        assert_eq!(
            empty_band_scope
                .sprite_band_range(empty_band_scope.parent_bounds_screen_bounds(empty_bounds)),
            (0, 1)
        );

        let parent = SpriteScreenBounds {
            left: 0.0,
            right: 16.0,
            bottom: -250.0,
            top: -205.0,
        };
        let child = SpriteScreenBounds {
            bottom: -300.0,
            ..parent
        };
        let band_scope = DiagonalViewportSortScope {
            screen_top: 0,
            band_height: 51,
            ..scope
        };
        assert_eq!(band_scope.sprite_band_range(parent), (4, 5));
        assert_eq!(band_scope.sprite_band_range(child), (4, 6));
        assert_eq!(
            band_scope.child_only_visible_bands(Some((4, 5)), child),
            vec![5]
        );

        let visible_band_scope = DiagonalViewportSortScope {
            screen_top: 0,
            screen_bottom: -720,
            band_height: 51,
            ..scope
        };
        let child_above_and_below = SpriteScreenBounds {
            bottom: -190.0,
            top: -60.0,
            ..parent
        };
        assert_eq!(
            visible_band_scope.child_only_visible_bands(Some((2, 3)), child_above_and_below),
            vec![1, 3]
        );
        assert_eq!(
            visible_band_scope.visible_sprite_bands(child_above_and_below),
            vec![1, 2, 3]
        );
        let child_only_above_viewport = SpriteScreenBounds {
            bottom: -45.0,
            top: 5.0,
            ..parent
        };
        assert_eq!(
            visible_band_scope.child_only_visible_bands(Some((0, 1)), child_only_above_viewport),
            Vec::<i64>::new()
        );
        assert_eq!(
            visible_band_scope.visible_sprite_bands(child_only_above_viewport),
            vec![0]
        );

        // `AddSortableSpriteToDraw` recorta contra el rectángulo del PNG, no
        // contra el prisma del parent. Un píxel dentro del borde izquierdo se
        // conserva aunque su caja 3D ya no alcance la vista; el ejemplo es la
        // capa Maglev 1241 de Kale (204,120).
        let native_left_edge = SpriteScreenBounds {
            left: -2_211.0,
            right: -2_207.0,
            bottom: -5_000.0,
            top: -4_984.0,
        };
        assert!(
            scope.sprite_reaches_viewport(native_left_edge),
            "un PNG que entra un píxel debe reservar un slot nativo"
        );
        let outside_native_edge = SpriteScreenBounds {
            left: -2_212.0,
            right: -2_208.0,
            bottom: -5_000.0,
            top: -4_984.0,
        };
        assert!(
            !scope.sprite_reaches_viewport(outside_native_edge),
            "un PNG que sólo toca el borde no debe reservar un slot"
        );
    }

    #[test]
    fn combined_child_promotion_preserves_native_bounds_and_draw_order() {
        let bounds = ParentSpriteBounds::new(2_720, 1_968, 12, 2_735, 1_983, 59);
        let first_visible_child = ViewportSortablePromotableChild {
            sprite_id: 1_649,
            bounds,
            insertion_key: viewport_insertion_key(170, 123, 1),
            combine_ordinal: 1,
        };
        let later_child = ViewportSortablePromotableChild {
            combine_ordinal: 2,
            ..first_visible_child
        };

        assert!(child_promotion_is_before(
            &first_visible_child,
            Entity::PLACEHOLDER,
            &(2, u64::MAX),
        ));
        assert!(!child_promotion_is_before(
            &later_child,
            Entity::PLACEHOLDER,
            &(1, 0),
        ));
        assert_eq!(
            child_promotion_parent(&first_visible_child, 3.25),
            ViewportSortableParent {
                sprite_id: 1_649,
                bounds,
                insertion_key: first_visible_child.insertion_key,
                source_depth: 3.25,
            }
        );
    }

    fn scope_around_parent_bounds(bounds: ParentSpriteBounds) -> DiagonalViewportSortScope {
        let xmin = i64::from(bounds.xmin.min(bounds.xmax));
        let xmax = i64::from(bounds.xmin.max(bounds.xmax));
        let ymin = i64::from(bounds.ymin.min(bounds.ymax));
        let ymax = i64::from(bounds.ymin.max(bounds.ymax));
        let zmin = i64::from(bounds.zmin.min(bounds.zmax));
        let x_end = xmax + 1;
        let y_end = ymax + 1;
        let z_end = i64::from(bounds.zmin.max(bounds.zmax)) + 1;
        let projected_left = 2 * (ymin - x_end);
        let projected_right = 2 * (y_end - xmin) + 1;
        let projected_bottom = -x_end - y_end + zmin - 1;
        let projected_top = -xmin - ymin + z_end;
        let width = (projected_right - projected_left + 2) as f32;
        let height = (projected_top - projected_bottom + 2) as f32;
        DiagonalViewportSortScope::from_camera(
            Vec2::new(
                (projected_left + projected_right) as f32 * 0.5,
                (projected_bottom + projected_top) as f32 * 0.5,
            ),
            1.0,
            width,
            height,
        )
    }

    #[test]
    fn ship_depot_bounds_keep_all_layers_when_the_footprint_touches_map_edges() {
        // Cada caso deja una de las dos teselas exactamente en el borde del
        // mapa 16×16. El viewport se centra en la caja proyectada de cada
        // capa, por lo que un falso `-1` o una extensión truncada la dejaría
        // fuera justo en el caso que más fácilmente se pierde por clipping.
        let cases = [
            (TileCoord::new(14, 4), 0u8), // extremo este
            (TileCoord::new(4, 1), 1u8),  // extremo norte
            (TileCoord::new(1, 4), 2u8),  // extremo oeste
            (TileCoord::new(4, 14), 3u8), // extremo sur
        ];
        let mut layer_count = 0;
        let mut edge_layer_count = 0;

        for (origin, dir) in cases {
            let [origin, other] = ship_depot_footprint(origin, dir);
            assert!(origin.x < 16 && origin.y < 16);
            assert!(other.x < 16 && other.y < 16);
            let axis_y = dir & 1 != 0;
            let origin_south = matches!(dir & 3, 1 | 2);
            let (extent_x, extent_y) = ship_depot_seq_extent(axis_y);

            for (coord, part_south) in [(origin, origin_south), (other, !origin_south)] {
                for layer in ship_depot_layers(axis_y, part_south) {
                    let bounds = tile_seq_parent_bounds(
                        coord.x,
                        coord.y,
                        0,
                        layer.dx as i32,
                        layer.dy as i32,
                        0,
                        extent_x,
                        extent_y,
                        20,
                    );
                    let reaches_map_edge = match dir {
                        0 => coord.x == 15 && bounds.xmax == 16 * 16 - 1,
                        1 => coord.y == 0 && bounds.ymin == 0,
                        2 => coord.x == 0 && bounds.xmin == 0,
                        3 => coord.y == 15 && bounds.ymax == 16 * 16 - 1,
                        _ => unreachable!(),
                    };
                    if reaches_map_edge {
                        edge_layer_count += 1;
                    }
                    assert!(
                        scope_around_parent_bounds(bounds).parent_bounds_reach_viewport(bounds),
                        "la capa {} del depósito dir={} no alcanza el viewport",
                        layer.sprite_index,
                        dir
                    );
                    layer_count += 1;
                }
            }
        }

        assert_eq!(layer_count, 12);
        assert_eq!(edge_layer_count, 6);
    }

    #[test]
    fn sprite_screen_bounds_follow_the_bevy_anchor_and_scale() {
        let sprite = Sprite::sized(Vec2::new(8.0, 4.0));
        let mut transform = Transform::from_xyz(10.0, 20.0, 0.0);
        transform.scale = Vec3::new(2.0, 3.0, 1.0);

        assert_eq!(
            sprite_screen_bounds(&sprite, &Anchor::TOP_LEFT, &transform, None, None),
            Some(SpriteScreenBounds {
                left: 10.0,
                right: 26.0,
                bottom: 8.0,
                top: 20.0,
            })
        );
    }

    #[test]
    fn sprite_screen_bounds_follow_rect_anchor_and_rotation() {
        let sprite = Sprite {
            rect: Some(Rect::new(0.0, 0.0, 8.0, 4.0)),
            ..default()
        };
        let mut transform = Transform::from_xyz(10.0, 20.0, 0.0);
        transform.rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);

        assert_eq!(
            sprite_screen_bounds(&sprite, &Anchor::CENTER, &transform, None, None),
            Some(SpriteScreenBounds {
                left: 8.0,
                right: 12.0,
                bottom: 16.0,
                top: 24.0,
            })
        );
    }

    #[test]
    fn clip_sprite_to_band_keeps_the_original_screen_footprint() {
        let sprite = Sprite {
            rect: Some(Rect::new(0.0, 0.0, 32.0, 64.0)),
            ..default()
        };
        let transform = Transform::from_xyz(100.0, 100.0, 2.0);
        let (clipped, clipped_transform) = clip_sprite_to_band(
            &sprite,
            &Anchor::CENTER,
            &transform,
            80.0,
            120.0,
            None,
            None,
        )
        .expect("la banda cruza el sprite");

        assert_eq!(clipped.rect, Some(Rect::new(0.0, 12.0, 32.0, 52.0)));
        assert_eq!(clipped_transform.translation, Vec3::new(100.0, 100.0, 2.0));
        assert_eq!(
            sprite_screen_bounds(&clipped, &Anchor::CENTER, &clipped_transform, None, None,),
            Some(SpriteScreenBounds {
                left: 84.0,
                right: 116.0,
                bottom: 80.0,
                top: 120.0,
            })
        );
    }

    #[test]
    fn clip_sprite_to_band_respects_non_center_anchor() {
        let sprite = Sprite {
            rect: Some(Rect::new(0.0, 0.0, 16.0, 32.0)),
            ..default()
        };
        let transform = Transform::from_xyz(20.0, 30.0, 0.0);
        let (clipped, clipped_transform) = clip_sprite_to_band(
            &sprite,
            &Anchor::TOP_LEFT,
            &transform,
            6.0,
            22.0,
            None,
            None,
        )
        .expect("la banda cruza el sprite anclado arriba");

        assert_eq!(clipped.rect, Some(Rect::new(0.0, 8.0, 16.0, 24.0)));
        assert_eq!(clipped_transform.translation, Vec3::new(20.0, 22.0, 0.0));
        assert_eq!(
            sprite_screen_bounds(&clipped, &Anchor::TOP_LEFT, &clipped_transform, None, None,)
                .map(|bounds| (bounds.bottom, bounds.top)),
            Some((6.0, 22.0))
        );
    }

    #[test]
    fn clip_sprite_to_band_defers_unsupported_transform_modes() {
        let sprite = Sprite {
            rect: Some(Rect::new(0.0, 0.0, 8.0, 8.0)),
            flip_x: true,
            ..default()
        };
        assert!(
            clip_sprite_to_band(
                &sprite,
                &Anchor::CENTER,
                &Transform::default(),
                -2.0,
                2.0,
                None,
                None,
            )
            .is_none()
        );
    }

    #[test]
    fn segment_proxy_depths_are_interpolated_between_existing_slots() {
        let mut depths = [0.0; 2];
        assign_segment_proxy_depths(&[0, 1], Some(3.0), Some(4.0), &mut depths);
        assert!(3.0 < depths[0] && depths[0] < depths[1] && depths[1] < 4.0);

        assign_segment_proxy_depths(&[0], Some(4.0), None, &mut depths);
        assert_eq!(depths[0], 4.0 + VIEWPORT_SEGMENT_PROXY_EDGE_STEP);
    }

    fn native_bridge_pillar_parents() -> Vec<ViewportSortableParent> {
        include_str!("../../tests/fixtures/native_bridge_pillar_column_openttd.csv")
            .lines()
            .skip(1)
            .map(|row| {
                let fields: Vec<i32> = row
                    .split(',')
                    .map(|value| value.parse().expect("integer from native pillar oracle"))
                    .collect();
                ViewportSortableParent {
                    sprite_id: fields[0] as u32,
                    bounds: ParentSpriteBounds::new(
                        fields[1], fields[2], fields[3], fields[4], fields[5], fields[6],
                    ),
                    insertion_key: viewport_insertion_key(124, 149, 80),
                    source_depth: 2.0,
                }
            })
            .collect()
    }

    fn bridge_pillar_proxy(
        parent: ViewportSortableParent,
        allocation_rank: usize,
    ) -> ViewportSegmentProxyCandidate {
        let entity = Entity::from_bits(allocation_rank as u64 + 1);
        ViewportSegmentProxyCandidate {
            candidate: ViewportPromotionCandidate {
                original_parent: entity,
                child_entity: entity,
                combine_ordinal: (parent.insertion_key & 255) as u8,
                entity_bits: entity.to_bits(),
                promoted_parent: parent,
                current_depth: 2.0,
            },
            band: 0,
            sprite: Sprite::default(),
            anchor: Anchor::CENTER,
            transform: Transform::default(),
            chunk: None,
        }
    }

    #[test]
    fn bridge_pillar_insertion_matches_native_column_after_entity_reallocation() {
        for column in native_bridge_pillar_parents().chunks(3) {
            for ordinal in [80, 81] {
                for allocation in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
                    let mut proxies: Vec<_> = column
                        .iter()
                        .enumerate()
                        .map(|(index, parent)| {
                            let mut parent = *parent;
                            parent.insertion_key = viewport_insertion_key(124, 149, ordinal);
                            bridge_pillar_proxy(parent, allocation[index])
                        })
                        .collect();
                    proxies.sort_unstable_by(segment_proxy_insertion_order);
                    assert_eq!(
                        proxies
                            .iter()
                            .map(|proxy| proxy.candidate.promoted_parent.bounds)
                            .collect::<Vec<_>>(),
                        column
                            .iter()
                            .map(|parent| parent.bounds)
                            .collect::<Vec<_>>(),
                        "native DrawPillarColumn emission must survive allocation {allocation:?}",
                    );
                }
            }
        }
    }

    #[test]
    fn bridge_pillar_tie_preserves_other_producers_and_identical_boxes() {
        let parent = native_bridge_pillar_parents()[0];
        for ordinal in [0, 32, 48, 64, 79, 82, 255] {
            let mut other = parent;
            other.insertion_key = viewport_insertion_key(124, 149, ordinal);
            assert_eq!(bridge_pillar_insertion_tie(&other), 0);
        }
        for bounds in [
            ParentSpriteBounds::new(0, 0, 0, 15, 15, 5),
            ParentSpriteBounds::new(0, 0, 0, 15, 1, 6),
            ParentSpriteBounds::new(0, 0, 0, 15, 0, 5),
        ] {
            assert_eq!(
                bridge_pillar_insertion_tie(&ViewportSortableParent { bounds, ..parent }),
                0
            );
        }
        let first = bridge_pillar_proxy(parent, 0);
        let second = bridge_pillar_proxy(parent, 1);
        assert!(segment_proxy_insertion_order(&first, &second).is_lt());
    }

    #[test]
    fn bridge_pillar_local_depths_survive_entity_reallocation() {
        for column in native_bridge_pillar_parents().chunks(3) {
            let mut expected = None;
            for allocation in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
                let proxies: Vec<_> = column
                    .iter()
                    .enumerate()
                    .map(|(index, parent)| bridge_pillar_proxy(*parent, allocation[index]))
                    .collect();
                let depths = segment_proxy_depths_for_band(0, &proxies, &[], &EntityHashMap::new());
                let bits: Vec<_> = depths.iter().map(|depth| depth.to_bits()).collect();
                if let Some(expected) = &expected {
                    assert_eq!(&bits, expected, "allocation {allocation:?}");
                } else {
                    let native_parents: Vec<_> = column
                        .iter()
                        .enumerate()
                        .map(|(index, parent)| {
                            ParentSprite::sprite(index as u64, parent.sprite_id, parent.bounds)
                        })
                        .collect();
                    let native_order = viewport_sort_parent_sprites(&native_parents);
                    assert!(
                        native_order
                            .windows(2)
                            .all(|pair| depths[pair[0]] < depths[pair[1]])
                    );
                    expected = Some(bits);
                }
            }
        }
    }

    #[test]
    fn segment_proxy_sort_uses_native_insertion_order_for_disjoint_entries() {
        let low_entity = Entity::from_bits(1);
        let proxy_entity = Entity::from_bits(2);
        let high_entity = Entity::from_bits(3);
        let low_parent = ViewportSortableParent {
            sprite_id: 1,
            bounds: ParentSpriteBounds::new(0, 0, 0, 0, 0, 0),
            insertion_key: 10,
            source_depth: 1.0,
        };
        let high_parent = ViewportSortableParent {
            sprite_id: 2,
            bounds: ParentSpriteBounds::new(10, 10, 10, 10, 10, 10),
            insertion_key: 30,
            source_depth: 3.0,
        };
        let proxy_parent = ViewportSortableParent {
            sprite_id: 3,
            bounds: ParentSpriteBounds::new(5, 5, 5, 5, 5, 5),
            insertion_key: 20,
            source_depth: 2.0,
        };
        let state = ViewportParentSortState {
            included: true,
            can_promote_child: false,
            screen_band_range: Some((0, 1)),
        };
        let parent_states = EntityHashMap::from_iter([(low_entity, state), (high_entity, state)]);
        let candidate = ViewportSegmentProxyCandidate {
            candidate: ViewportPromotionCandidate {
                original_parent: low_entity,
                child_entity: proxy_entity,
                combine_ordinal: 1,
                entity_bits: proxy_entity.to_bits(),
                promoted_parent: proxy_parent,
                current_depth: 2.0,
            },
            band: 0,
            sprite: Sprite::default(),
            anchor: Anchor::CENTER,
            transform: Transform::default(),
            chunk: None,
        };

        // `global_sorted_parents` llega en el orden final del pase global;
        // debe reordenarse por la clave de inserción antes del sorter local.
        let depths = segment_proxy_depths_for_band(
            0,
            &[candidate],
            &[
                (high_entity, high_parent, 3.0),
                (low_entity, low_parent, 1.0),
            ],
            &parent_states,
        );
        assert_eq!(depths, vec![2.0]);
    }

    #[test]
    fn viewport_sort_trace_signature_tracks_local_proxy_changes() {
        let mut world = World::new();
        let entity = world.spawn_empty().id();
        let parent = ViewportSortableParent {
            sprite_id: 1_422,
            bounds: ParentSpriteBounds::new(0, 0, 0, 15, 15, 15),
            insertion_key: 7,
            source_depth: 1.0,
        };
        let input = [(entity, parent, 1.0)];
        let order = [0];
        let sorted_depths = [1.0];
        let parent_states = EntityHashMap::new();
        let path = std::path::Path::new("/tmp/viewport-sort-signature-test.json");
        let without_proxy = viewport_sort_trace_signature(
            &input,
            &order,
            &sorted_depths,
            None,
            None,
            &parent_states,
            &[],
            path,
        );
        let same_without_proxy = viewport_sort_trace_signature(
            &input,
            &order,
            &sorted_depths,
            None,
            None,
            &parent_states,
            &[],
            path,
        );
        let proxy = ViewportSegmentProxyTrace {
            band: 1,
            band_ordinal: 0,
            source_child: entity,
            original_parent: entity,
            parent,
            source_depth: 1.0,
            sorted_depth: 1.000_001,
        };
        let with_proxy = viewport_sort_trace_signature(
            &input,
            &order,
            &sorted_depths,
            None,
            None,
            &parent_states,
            &[proxy],
            path,
        );

        assert_eq!(without_proxy, same_without_proxy);
        assert_ne!(without_proxy, with_proxy);
    }

    #[test]
    #[allow(clippy::unwrap_used)] // Fixture creada dentro del mismo World.
    fn changing_parent_sprite_geometry_requests_a_new_sort() {
        let mut world = World::new();
        world.init_resource::<ViewportSortableChildDepthWindows>();
        let parent = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 1422,
                    bounds: ParentSpriteBounds::new(0, 0, 0, 15, 15, 15),
                    insertion_key: 0,
                    source_depth: 1.0,
                },
                Transform::from_xyz(0.0, 0.0, 1.0),
                Sprite::sized(Vec2::new(16.0, 16.0)),
                Anchor::CENTER,
            ))
            .id();

        let mut schedule = Schedule::default();
        schedule.add_systems(sort_viewport_sortable_parents);
        schedule.run(&mut world);
        schedule.run(&mut world);
        assert_eq!(
            world
                .resource::<ViewportSortableChildDepthWindows>()
                .sort_runs,
            1,
            "un parent sin cambios visuales no debe reordenarse"
        );

        world
            .entity_mut(parent)
            .get_mut::<Sprite>()
            .unwrap()
            .custom_size = Some(Vec2::new(32.0, 16.0));
        schedule.run(&mut world);

        assert_eq!(
            world
                .resource::<ViewportSortableChildDepthWindows>()
                .sort_runs,
            2,
            "un cambio en la geometría pintada debe reevaluar el scope"
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)] // Fixture creada dentro del mismo World.
    fn loading_parent_texture_invalidates_precise_viewport_sort() {
        let mut world = viewport_scope_test_world(128, 128);
        world.insert_resource(Assets::<Image>::default());
        world.init_resource::<Messages<AssetEvent<Image>>>();
        let image_handle = world.resource::<Assets<Image>>().reserve_handle();

        // El prisma TILE_SEQ está deliberadamente lejos de la cámara, pero el
        // PNG se ubica dentro de ella. Antes de que llegue la textura, el
        // parent debe usar el fallback 3D y quedar fuera; el parent estático
        // mantiene una segunda entrada para observar que el primero vuelve al
        // stream cuando el asset pasa a estar disponible.
        let late_parent = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 4072,
                    bounds: ParentSpriteBounds::new(10_000, 10_000, 0, 10_000, 10_000, 19),
                    insertion_key: viewport_insertion_key(5, 5, 0),
                    source_depth: 1.0,
                },
                Transform::from_xyz(0.0, 0.0, 1.0),
                Sprite::from_image(image_handle.clone()),
                Anchor::CENTER,
            ))
            .id();
        world.spawn((
            ViewportSortableParent {
                sprite_id: 4073,
                bounds: ParentSpriteBounds::new(10_000, 10_000, 0, 10_000, 10_000, 19),
                insertion_key: viewport_insertion_key(5, 5, 1),
                source_depth: 1.000_5,
            },
            Transform::from_xyz(0.0, 0.0, 1.000_5),
            Sprite::sized(Vec2::splat(1.0)),
            Anchor::CENTER,
        ));

        let mut schedule = Schedule::default();
        schedule.add_systems(sort_viewport_sortable_parents);
        schedule.run(&mut world);
        schedule.run(&mut world);
        assert_eq!(
            world
                .resource::<ViewportSortableChildDepthWindows>()
                .sort_runs,
            1,
            "un asset sin cambios no debe repetir el sort"
        );

        world
            .resource_mut::<Assets<Image>>()
            .insert(image_handle.id(), Image::default_uninit())
            .unwrap();
        world.write_message(AssetEvent::Added {
            id: image_handle.id(),
        });
        schedule.run(&mut world);

        let windows = world.resource::<ViewportSortableChildDepthWindows>();
        assert_eq!(
            windows.sort_runs, 2,
            "la carga del PNG debe invalidar el sort"
        );
        assert!(
            windows.next_parent_depth.contains_key(&late_parent),
            "el parent antes omitido debe entrar al stream cuando su textura ya tiene tamaño"
        );

        world
            .resource_mut::<Assets<Image>>()
            .remove(image_handle.id());
        world.write_message(AssetEvent::Removed {
            id: image_handle.id(),
        });
        schedule.run(&mut world);

        let windows = world.resource::<ViewportSortableChildDepthWindows>();
        assert_eq!(
            windows.sort_runs, 3,
            "la descarga del PNG debe invalidar el sort"
        );
        assert!(
            !windows.next_parent_depth.contains_key(&late_parent),
            "el parent debe volver al fallback cuando su textura fue descargada"
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)] // Fixture creada dentro del mismo World.
    fn loading_parent_atlas_layout_invalidates_precise_viewport_sort() {
        let mut world = viewport_scope_test_world(128, 128);
        world.insert_resource(Assets::<Image>::default());
        world.insert_resource(Assets::<TextureAtlasLayout>::default());
        world.init_resource::<Messages<AssetEvent<TextureAtlasLayout>>>();
        let image_handle = world.resource::<Assets<Image>>().reserve_handle();
        let layout_handle = world
            .resource::<Assets<TextureAtlasLayout>>()
            .reserve_handle();

        // La entrada atlas todavía no tiene layout materializado. Su bounds
        // 3D queda fuera de la banda visible y sólo debe entrar cuando Bevy
        // conoce el rectángulo que realmente va a rasterizar.
        let late_parent = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 4072,
                    bounds: ParentSpriteBounds::new(10_000, 10_000, 0, 10_000, 10_000, 19),
                    insertion_key: viewport_insertion_key(5, 5, 0),
                    source_depth: 1.0,
                },
                Transform::from_xyz(0.0, 0.0, 1.0),
                Sprite {
                    image: image_handle,
                    texture_atlas: Some(TextureAtlas {
                        layout: layout_handle.clone(),
                        index: 0,
                    }),
                    ..default()
                },
                Anchor::CENTER,
            ))
            .id();
        world.spawn((
            ViewportSortableParent {
                sprite_id: 4073,
                bounds: ParentSpriteBounds::new(10_000, 10_000, 0, 10_000, 10_000, 19),
                insertion_key: viewport_insertion_key(5, 5, 1),
                source_depth: 1.000_5,
            },
            Transform::from_xyz(0.0, 0.0, 1.000_5),
            Sprite::sized(Vec2::splat(1.0)),
            Anchor::CENTER,
        ));

        let mut schedule = Schedule::default();
        schedule.add_systems(sort_viewport_sortable_parents);
        schedule.run(&mut world);
        schedule.run(&mut world);
        assert_eq!(
            world
                .resource::<ViewportSortableChildDepthWindows>()
                .sort_runs,
            1,
            "un layout ausente no debe repetir el sort"
        );

        let mut layout = TextureAtlasLayout::new_empty(UVec2::new(64, 32));
        layout.add_texture(URect::new(0, 0, 32, 16));
        world
            .resource_mut::<Assets<TextureAtlasLayout>>()
            .insert(layout_handle.id(), layout)
            .unwrap();
        world.write_message(AssetEvent::Added {
            id: layout_handle.id(),
        });
        schedule.run(&mut world);

        let windows = world.resource::<ViewportSortableChildDepthWindows>();
        assert_eq!(
            windows.sort_runs, 2,
            "la carga del layout debe invalidar el sort"
        );
        assert!(
            windows.next_parent_depth.contains_key(&late_parent),
            "el parent atlas antes omitido debe entrar al stream al materializarse su layout"
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)] // Fixtures creados arriba dentro del mismo World.
    fn runtime_sort_moves_parent_and_screen_child_together() {
        let mut world = World::new();
        world.init_resource::<ViewportSortableChildDepthWindows>();
        let first = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 1422,
                    bounds: ParentSpriteBounds::new(16, 16, 0, 30, 30, 60),
                    insertion_key: 0,
                    source_depth: 1.0,
                },
                Transform::from_xyz(0.0, 0.0, 1.0),
            ))
            .id();
        let second = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 1423,
                    bounds: ParentSpriteBounds::new(0, 0, 0, 20, 20, 60),
                    insertion_key: 1,
                    source_depth: 1.000_5,
                },
                Transform::from_xyz(0.0, 0.0, 1.000_5),
            ))
            .id();
        let child = world
            .spawn((
                ViewportSortableChild {
                    parent: first,
                    source_depth: 1.000_05,
                },
                Transform::from_xyz(0.0, 0.0, 1.000_05),
            ))
            .id();

        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                sort_viewport_sortable_parents,
                sync_viewport_sortable_children,
            )
                .chain(),
        );
        schedule.run(&mut world);

        let first_depth = world
            .entity(first)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        let second_depth = world
            .entity(second)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        let child_depth = world
            .entity(child)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        assert!((first_depth - 1.000_5).abs() < 1e-6);
        assert!((second_depth - 1.0).abs() < 1e-6);
        assert!((child_depth - 1.000_55).abs() < 1e-6);
    }

    #[test]
    #[allow(clippy::unwrap_used)] // Fixtures creados arriba dentro del mismo World.
    fn runtime_sort_uses_the_camera_scope_and_reacts_to_pan() {
        let mut world = viewport_scope_test_world(128, 128);
        // `local` se solapa con un producer lejano. En el sorter global
        // antiguo, el producer de (100,100) lo intercambiaba aunque no pudiera
        // llegar al framebuffer de la cámara situada en (0,0).
        let local = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 1422,
                    bounds: ParentSpriteBounds::new(16, 16, 0, 30, 30, 60),
                    insertion_key: viewport_insertion_key(5, 5, 0),
                    source_depth: 1.0,
                },
                Transform::from_xyz(0.0, 0.0, 1.0),
            ))
            .id();
        let remote_first = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 1422,
                    bounds: ParentSpriteBounds::new(1_616, 1_616, 0, 1_630, 1_630, 60),
                    insertion_key: viewport_insertion_key(100, 100, 0),
                    source_depth: 2.0,
                },
                Transform::from_xyz(0.0, 0.0, 2.0),
            ))
            .id();
        let remote_second = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 1423,
                    bounds: ParentSpriteBounds::new(1_616, 1_600, 0, 1_636, 1_620, 60),
                    insertion_key: viewport_insertion_key(101, 100, 0),
                    source_depth: 2.000_5,
                },
                Transform::from_xyz(0.0, 0.0, 2.000_5),
            ))
            .id();

        let mut schedule = Schedule::default();
        schedule.add_systems(sort_viewport_sortable_parents);
        schedule.run(&mut world);

        assert!(
            (world
                .entity(local)
                .get::<Transform>()
                .unwrap()
                .translation
                .z
                - 1.0)
                .abs()
                < 1e-6,
            "un parent fuera de cámara no puede cambiar la profundidad local"
        );
        assert!(
            (world
                .entity(remote_first)
                .get::<Transform>()
                .unwrap()
                .translation
                .z
                - 2.0)
                .abs()
                < 1e-6,
            "el scope inicial no incluye los producers remotos"
        );

        // Al panear, ningún `ViewportSortableParent` cambió. El cambio de
        // scope debe disparar una nueva ordenación y ahora sí intercambiar los
        // dos producers que entraron en el viewport.
        let target = crate::iso::iso(100, 100);
        let mut camera_query = world.query_filtered::<&mut Transform, With<PrimaryGameCamera>>();
        camera_query.single_mut(&mut world).unwrap().translation =
            Vec3::new(target.x, target.y, 999.0);
        schedule.run(&mut world);

        assert!(
            (world
                .entity(remote_first)
                .get::<Transform>()
                .unwrap()
                .translation
                .z
                - 2.000_5)
                .abs()
                < 1e-6,
            "el paneo debe recalcular la secuencia de parents recién visibles"
        );
        assert!(
            (world
                .entity(remote_second)
                .get::<Transform>()
                .unwrap()
                .translation
                .z
                - 2.0)
                .abs()
                < 1e-6
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)] // Fixtures creados arriba dentro del mismo World.
    fn runtime_sort_skips_a_parent_hidden_from_the_draw_pass() {
        let mut world = World::new();
        world.init_resource::<ViewportSortableChildDepthWindows>();
        let visible = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 1422,
                    bounds: ParentSpriteBounds::new(16, 16, 0, 30, 30, 60),
                    insertion_key: 0,
                    source_depth: 1.0,
                },
                Transform::from_xyz(0.0, 0.0, 1.0),
            ))
            .id();
        world.spawn((
            ViewportSortableParent {
                sprite_id: 1423,
                bounds: ParentSpriteBounds::new(0, 0, 0, 20, 20, 60),
                insertion_key: 1,
                source_depth: 1.000_5,
            },
            Transform::from_xyz(0.0, 0.0, 1.000_5),
            Visibility::Hidden,
        ));

        let mut schedule = Schedule::default();
        schedule.add_systems(sort_viewport_sortable_parents);
        schedule.run(&mut world);

        assert!(
            (world
                .entity(visible)
                .get::<Transform>()
                .unwrap()
                .translation
                .z
                - 1.0)
                .abs()
                < 1e-6,
            "un sprite oculto no puede reservar un slot en el sorter"
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)] // Fixtures creados arriba dentro del mismo World.
    fn runtime_empty_bounding_box_consumes_a_sort_slot_without_a_sprite() {
        let mut world = World::new();
        world.init_resource::<ViewportSortableChildDepthWindows>();
        let visible = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 1422,
                    bounds: ParentSpriteBounds::new(4, 4, 4, 6, 6, 6),
                    insertion_key: 0,
                    source_depth: 1.0,
                },
                Transform::from_xyz(0.0, 0.0, 1.0),
            ))
            .id();
        // En producción esta entidad sólo tiene Transform + el parent: no se
        // rasteriza, pero la caja debe mover el slot de profundidad del sprite
        // visible igual que `SPR_EMPTY_BOUNDING_BOX` en OpenTTD.
        let empty = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: EMPTY_BOUNDING_BOX_SPRITE_ID,
                    bounds: ParentSpriteBounds::new(0, 0, 0, 2, 2, 2),
                    insertion_key: 1,
                    source_depth: 1.000_5,
                },
                Transform::from_xyz(0.0, 0.0, 1.000_5),
            ))
            .id();

        let mut schedule = Schedule::default();
        schedule.add_systems(sort_viewport_sortable_parents);
        schedule.run(&mut world);

        let visible_depth = world
            .entity(visible)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        let empty_depth = world
            .entity(empty)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        assert!((visible_depth - 1.000_5).abs() < 1e-6);
        assert!((empty_depth - 1.0).abs() < 1e-6);
    }

    #[test]
    #[allow(clippy::unwrap_used)] // Fixtures creados arriba dentro del mismo World.
    fn runtime_children_stay_before_the_next_sorted_parent() {
        let mut world = World::new();
        world.init_resource::<ViewportSortableChildDepthWindows>();

        // El parent de la fundación se pinta antes del edificio. En un mapa
        // real los slots globales contiguos pueden estar mucho más cerca que
        // el delta local del suelo (0.00014): el cálculo histórico lo ponía
        // por delante de `building` y dejaba visible su transparencia negra.
        let foundation = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 5473,
                    bounds: ParentSpriteBounds::new(0, 0, 0, 15, 15, 15),
                    insertion_key: 0,
                    source_depth: 1.0,
                },
                Transform::from_xyz(0.0, 0.0, 1.0),
            ))
            .id();
        let building = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 1432,
                    bounds: ParentSpriteBounds::new(0, 0, 16, 15, 15, 31),
                    insertion_key: 1,
                    source_depth: 1.000_05,
                },
                Transform::from_xyz(0.0, 0.0, 1.000_05),
            ))
            .id();
        let ground = world
            .spawn((
                ViewportSortableChild {
                    parent: foundation,
                    source_depth: 1.000_14,
                },
                Transform::from_xyz(0.0, 0.0, 1.000_14),
            ))
            .id();

        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                sort_viewport_sortable_parents,
                sync_viewport_sortable_children,
            )
                .chain(),
        );
        schedule.run(&mut world);

        let foundation_depth = world
            .entity(foundation)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        let ground_depth = world
            .entity(ground)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        let building_depth = world
            .entity(building)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        assert!(
            foundation_depth < ground_depth && ground_depth < building_depth,
            "el child debe quedar dentro de la secuencia foundation → ground → building; got {foundation_depth}, {ground_depth}, {building_depth}"
        );
    }

    #[test]
    fn kale_foundation_ground_stays_before_segmented_bridge_head() {
        // Native Kale tile (204,112): DrawFoundation(5423), its ground child
        // (3981), then the maglev head (4372). The head is a local draw-band
        // proxy, so it must also terminate the foundation's child interval.
        let mut world = viewport_scope_test_world(256, 256);
        world
            .query_filtered::<&mut Window, With<PrimaryWindow>>()
            .single_mut(&mut world)
            .expect("window")
            .resolution
            .set(800.0, 600.0);
        world
            .query_filtered::<&mut Transform, With<PrimaryGameCamera>>()
            .single_mut(&mut world)
            .expect("camera")
            .translation = Vec3::new(-2784.0, -5144.0, 999.0);
        let sprite = |w, h| Sprite {
            rect: Some(Rect::new(0.0, 0.0, w, h)),
            ..default()
        };
        let foundation = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 5423,
                    bounds: ParentSpriteBounds::new(3264, 1792, 8, 3279, 1807, 14),
                    insertion_key: viewport_insertion_key(204, 112, 0),
                    source_depth: 3.161_34,
                },
                sprite(64.0, 32.0),
                Anchor::CENTER,
                Transform::from_xyz(-2943.0, -5055.0, 3.161_34),
            ))
            .id();
        let ground = world
            .spawn((
                ViewportSortableChild {
                    parent: foundation,
                    source_depth: 3.161_16,
                },
                sprite(64.0, 31.0),
                Anchor::CENTER,
                Transform::from_xyz(-2943.0, -5055.5, 3.161_16),
            ))
            .id();
        let head_sprite = sprite(48.0, 34.0);
        let head_transform = Transform::from_xyz(-2943.0, -5051.0, 3.160_28);
        let head = world
            .spawn((
                ViewportSortableParent {
                    sprite_id: 4372,
                    bounds: ParentSpriteBounds::new(3264, 1792, 16, 3279, 1807, 15),
                    insertion_key: viewport_insertion_key(204, 112, 32),
                    source_depth: 3.160_28,
                },
                ViewportSortableSegmentedSource {
                    sprite: head_sprite.clone(),
                    transform: head_transform,
                },
                head_sprite,
                Anchor::CENTER,
                head_transform,
                Visibility::Inherited,
            ))
            .id();
        world.spawn((
            ViewportSortableParent {
                sprite_id: 1302,
                bounds: ParentSpriteBounds::new(3265, 1808, 16, 3265, 1823, 19),
                insertion_key: viewport_insertion_key(204, 113, 48),
                source_depth: 3.171_16,
            },
            sprite(34.0, 21.0),
            Anchor::CENTER,
            Transform::from_xyz(-2913.0, -5070.0, 3.171_16),
        ));
        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                sort_viewport_sortable_parents,
                sync_viewport_sortable_children,
            )
                .chain(),
        );
        for _ in 0..3 {
            schedule.run(&mut world);
            let foundation_z = world
                .get::<Transform>(foundation)
                .expect("foundation")
                .translation
                .z;
            let ground_z = world
                .get::<Transform>(ground)
                .expect("ground")
                .translation
                .z;
            let proxies: Vec<_> = world
                .query::<(&ViewportSortableSegmentProxy, &Transform)>()
                .iter(&world)
                .filter(|(proxy, _)| proxy.source_child == head)
                .map(|(_, transform)| transform.translation.z)
                .collect();
            assert!(
                !proxies.is_empty(),
                "head must have visible draw-band proxies"
            );
            assert!(
                foundation_z < ground_z && proxies.iter().all(|&z| ground_z < z),
                "native foundation -> ground -> head order broken: {foundation_z}, {ground_z}, {proxies:?}"
            );
        }
    }

    #[test]
    fn interleaved_child_groups_preserve_parent_windows_and_unowned_poses() {
        let mut world = World::new();
        world.init_resource::<ViewportSortableChildDepthWindows>();
        let mut spawn_parent = |source_depth, depth| {
            world
                .spawn((
                    ViewportSortableParent {
                        sprite_id: 1432,
                        bounds: ParentSpriteBounds::new(0, 0, 0, 15, 15, 15),
                        insertion_key: 0,
                        source_depth,
                    },
                    Transform::from_xyz(0.0, 0.0, depth),
                ))
                .id()
        };
        let first = spawn_parent(1.0, 3.0);
        let last = spawn_parent(2.0, 4.0);
        let mut spawn_child = |parent, source_depth, x, z| {
            world
                .spawn((
                    ViewportSortableChild {
                        parent,
                        source_depth,
                    },
                    Transform::from_xyz(x, -x, z),
                ))
                .id()
        };
        let high = spawn_child(first, 1.000_15, 10.0, 10.0);
        let fallback = spawn_child(last, 2.000_2, 20.0, 20.0);
        let low = spawn_child(first, 1.000_05, 30.0, 30.0);
        let independent = spawn_child(first, 1.000_3, 40.0, 40.0);
        let orphan = spawn_child(Entity::PLACEHOLDER, 0.0, 50.0, 50.0);
        world
            .resource_mut::<ViewportSortableChildDepthWindows>()
            .independent_children
            .insert(independent);
        let mut schedule = Schedule::default();
        schedule.add_systems(sync_viewport_sortable_children);
        for parent_depth in [3.0, 3.5] {
            world
                .get_mut::<Transform>(first)
                .expect("fixture pose")
                .translation
                .z = parent_depth;
            let upper = parent_depth + 0.000_006;
            world
                .resource_mut::<ViewportSortableChildDepthWindows>()
                .next_parent_depth
                .insert(first, upper);
            schedule.run(&mut world);
            let low_depth = world
                .get::<Transform>(low)
                .expect("fixture pose")
                .translation
                .z;
            let high_depth = world
                .get::<Transform>(high)
                .expect("fixture pose")
                .translation
                .z;
            assert!(parent_depth < low_depth && low_depth < high_depth && high_depth < upper);
            assert_eq!(
                world
                    .get::<Transform>(fallback)
                    .expect("fixture pose")
                    .translation
                    .z
                    .to_bits(),
                (2.000_2_f32 + (4.0 - 2.0)).to_bits()
            );
            for (entity, x) in [
                (high, 10.0_f32),
                (fallback, 20.0),
                (low, 30.0),
                (independent, 40.0),
                (orphan, 50.0),
            ] {
                let pose = world.get::<Transform>(entity).expect("fixture pose");
                assert_eq!(pose.translation.x.to_bits(), x.to_bits());
                assert_eq!(pose.translation.y.to_bits(), (-x).to_bits());
            }
            assert_eq!(
                world
                    .get::<Transform>(independent)
                    .expect("fixture pose")
                    .translation
                    .z,
                40.0
            );
            assert_eq!(
                world
                    .get::<Transform>(orphan)
                    .expect("fixture pose")
                    .translation
                    .z,
                50.0
            );
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn cached_child_groups_match_full_scan_across_mutations() {
        use bevy::ecs::system::SystemState;
        use std::collections::BTreeMap;

        let mut world = World::new();
        let parents: Vec<_> = (0..16).map(|_| world.spawn_empty().id()).collect();
        let mut entities: Vec<_> = (0..64)
            .map(|id| {
                world
                    .spawn(ViewportSortableChild {
                        parent: parents[id % parents.len()],
                        source_depth: 1.0 + id as f32 / 1024.0,
                    })
                    .id()
            })
            .collect();
        let mut params = SystemState::<(
            Query<(Entity, Ref<ViewportSortableChild>)>,
            RemovedComponents<ViewportSortableChild>,
        )>::new(&mut world);
        let mut cache = ViewportChildGroups::default();
        let mut independent = EntityHashSet::default();
        let mut parked = None;
        for phase in 0..97 {
            let slot = phase % entities.len();
            let entity = entities[slot];
            if phase > 0 {
                match phase % 8 {
                    0 => {}
                    1 => {
                        let depths = [
                            0.0,
                            -0.0,
                            f32::from_bits(0x7fc0_0001),
                            f32::from_bits(0xffc0_0002),
                            1.000_05,
                            1.000_15,
                        ];
                        world
                            .get_mut::<ViewportSortableChild>(entity)
                            .unwrap()
                            .source_depth = depths[(phase / 8) % depths.len()];
                    }
                    2 => {
                        world
                            .get_mut::<ViewportSortableChild>(entity)
                            .unwrap()
                            .parent = if phase % 3 == 0 {
                            Entity::PLACEHOLDER
                        } else {
                            parents[(phase / 8) % parents.len()]
                        };
                    }
                    3 => {
                        world.despawn(entity);
                        entities[slot] = world
                            .spawn(ViewportSortableChild {
                                parent: parents[(phase / 8) % parents.len()],
                                source_depth: phase as f32 / 100.0,
                            })
                            .id();
                    }
                    4 => {
                        world.entity_mut(entity).remove::<ViewportSortableChild>();
                        parked = Some(entity);
                    }
                    5 => {
                        world
                            .entity_mut(parked.take().unwrap())
                            .insert(ViewportSortableChild {
                                parent: parents[(phase / 8) % parents.len()],
                                source_depth: 1.000_1,
                            });
                    }
                    6 => {
                        independent.insert(entity);
                    }
                    7 => {
                        independent.clear();
                    }
                    _ => unreachable!(),
                }
            }
            {
                let (query, mut removed) = params.get_mut(&mut world).unwrap();
                let dirty = cache.refresh(
                    query.iter().map(|(entity, child)| (entity, child, None)),
                    removed.read(),
                    &independent,
                    query.count(),
                    |entity| query.contains(entity),
                );
                if phase > 0 && phase % 8 == 0 {
                    assert_eq!(dirty, 0, "stable frame must reuse every group");
                }
                let mut reference: EntityHashMap<Vec<(Entity, f32)>> = EntityHashMap::default();
                let mut reference_children = BTreeMap::new();
                for (entity, child) in &query {
                    reference_children.insert(
                        entity.to_bits(),
                        (child.parent.to_bits(), child.source_depth.to_bits()),
                    );
                    if !independent.contains(&entity) {
                        reference
                            .entry(child.parent)
                            .or_default()
                            .push((entity, child.source_depth));
                    }
                }
                for group in reference.values_mut() {
                    group.sort_unstable_by(|(le, ld), (re, rd)| {
                        ld.total_cmp(rd)
                            .then_with(|| le.to_bits().cmp(&re.to_bits()))
                    });
                }
                let canonical =
                    |groups: &EntityHashMap<Vec<(Entity, f32)>>| -> BTreeMap<u64, Vec<(u64, u32)>> {
                        groups
                            .iter()
                            .map(|(parent, group)| {
                                (
                                    parent.to_bits(),
                                    group
                                        .iter()
                                        .map(|&(entity, depth)| (entity.to_bits(), depth.to_bits()))
                                        .collect(),
                                )
                            })
                            .collect()
                    };
                assert_eq!(
                    canonical(
                        &cache
                            .by_parent
                            .iter()
                            .map(|(parent, children)| (
                                *parent,
                                children
                                    .iter()
                                    .map(|&(entity, depth, _)| (entity, depth))
                                    .collect()
                            ))
                            .collect()
                    ),
                    canonical(&reference),
                    "phase {phase}"
                );
                let actual_children: BTreeMap<_, _> = cache
                    .by_child
                    .iter()
                    .map(|(entity, &(parent, depth, ordinal))| {
                        assert_eq!(ordinal, None);
                        (entity.to_bits(), (parent.to_bits(), depth.to_bits()))
                    })
                    .collect();
                assert_eq!(
                    actual_children, reference_children,
                    "all cached source bits, phase {phase}"
                );
            }
            params.apply(&mut world);
            world.clear_trackers();
        }
        {
            let (query, mut removed) = params.get_mut(&mut world).unwrap();
            assert_eq!(
                cache.refresh(
                    query.iter().map(|(entity, child)| (entity, child, None)),
                    removed.read(),
                    &independent,
                    query.count(),
                    |entity| query.contains(entity)
                ),
                0
            );
        }
        // Simulate a stopped render system: two updates expire removals before
        // it resumes. Replacement keeps the live count unchanged.
        let stale = entities[0];
        world.despawn(stale);
        world.clear_trackers();
        world.clear_trackers();
        let replacement = world
            .spawn(ViewportSortableChild {
                parent: parents[0],
                source_depth: -0.0,
            })
            .id();
        {
            let (query, mut removed) = params.get_mut(&mut world).unwrap();
            let removals: Vec<_> = removed.read().collect();
            assert!(removals.is_empty(), "the removal message really expired");
            cache.refresh(
                query.iter().map(|(entity, child)| (entity, child, None)),
                removals.into_iter(),
                &independent,
                query.count(),
                |entity| query.contains(entity),
            );
            assert!(!cache.by_child.contains_key(&stale));
            assert!(cache.by_child.contains_key(&replacement));
            assert_eq!(cache.by_child.len(), query.count());
        }
        // Expiration with no replacement must also remove an entire last group.
        world.despawn(replacement);
        world.clear_trackers();
        world.clear_trackers();
        let (query, mut removed) = params.get_mut(&mut world).unwrap();
        assert!(removed.read().next().is_none());
        cache.refresh(
            query.iter().map(|(entity, child)| (entity, child, None)),
            std::iter::empty(),
            &independent,
            query.count(),
            |entity| query.contains(entity),
        );
        assert!(!cache.by_child.contains_key(&replacement));
        assert_eq!(cache.by_child.len(), query.count());
    }

    #[test]
    fn equal_depth_tree_children_keep_native_combine_order_after_reallocation() {
        let native: Vec<(u8, u32)> =
            include_str!("../../tests/fixtures/native_tree_combine_order_openttd.csv")
                .lines()
                .skip(1)
                .map(|row| {
                    let mut fields = row.split(',');
                    (
                        fields
                            .next()
                            .expect("draw order")
                            .parse()
                            .expect("native ordinal"),
                        fields
                            .next()
                            .expect("sprite")
                            .parse()
                            .expect("native sprite"),
                    )
                })
                .collect();
        assert_eq!(native.len(), 4);
        for allocation in [[1, 2, 3], [3, 2, 1]] {
            let mut world = World::new();
            world.init_resource::<ViewportSortableChildDepthWindows>();
            let bounds = ParentSpriteBounds::new(2144, 1536, 12, 2159, 1551, 59);
            let parent_depth = f32::from_bits(1075011764);
            let upper = f32::from_bits(1075011806);
            let parent = world
                .spawn((
                    ViewportSortableParent {
                        sprite_id: native[0].1,
                        bounds,
                        insertion_key: viewport_insertion_key(134, 96, 1),
                        source_depth: f32::from_bits(1075013842),
                    },
                    Transform::from_xyz(0.0, 0.0, parent_depth),
                ))
                .id();
            world
                .resource_mut::<ViewportSortableChildDepthWindows>()
                .next_parent_depth
                .insert(parent, upper);
            let mut children = [Entity::PLACEHOLDER; 3];
            for ordinal in allocation {
                let source_depth = f32::from_bits(1075003893 + u32::from(ordinal == 3));
                children[usize::from(ordinal - 1)] = world
                    .spawn((
                        ViewportSortableChild {
                            parent,
                            source_depth,
                        },
                        ViewportSortablePromotableChild {
                            sprite_id: native[usize::from(ordinal)].1,
                            bounds,
                            insertion_key: viewport_insertion_key(134, 96, 1),
                            combine_ordinal: ordinal,
                        },
                        Transform::from_xyz(f32::from(ordinal), 0.0, source_depth),
                    ))
                    .id();
            }
            let mut schedule = Schedule::default();
            schedule.add_systems(sync_viewport_sortable_children);
            schedule.run(&mut world);
            let depths: Vec<_> = children
                .iter()
                .map(|&child| {
                    world
                        .get::<Transform>(child)
                        .expect("child pose")
                        .translation
                        .z
                })
                .collect();
            assert!(
                depths.windows(2).all(|pair| pair[0] < pair[1]),
                "native DrawTile_Trees sequence changed for allocation {allocation:?}: {depths:?}"
            );
            assert!(parent_depth < depths[0] && depths[2] < upper);
        }
    }

    #[test]
    fn cached_child_groups_track_combine_ordinal_changes_and_removal() {
        use bevy::ecs::system::SystemState;

        let mut world = World::new();
        let parent = world.spawn_empty().id();
        let metadata = |ordinal| ViewportSortablePromotableChild {
            sprite_id: 1586,
            bounds: ParentSpriteBounds::new(0, 0, 0, 15, 15, 47),
            insertion_key: viewport_insertion_key(0, 0, 1),
            combine_ordinal: ordinal,
        };
        let first = world
            .spawn((
                ViewportSortableChild {
                    parent,
                    source_depth: 1.0,
                },
                metadata(1),
            ))
            .id();
        let second = world
            .spawn((
                ViewportSortableChild {
                    parent,
                    source_depth: 1.0,
                },
                metadata(2),
            ))
            .id();
        let mut params = SystemState::<(
            Query<(
                Entity,
                Ref<ViewportSortableChild>,
                Option<Ref<ViewportSortablePromotableChild>>,
            )>,
            RemovedComponents<ViewportSortableChild>,
        )>::new(&mut world);
        let mut cache = ViewportChildGroups::default();
        let mut refresh = |world: &mut World, cache: &mut ViewportChildGroups| {
            let (query, mut removed) = params.get_mut(world).expect("child query");
            let dirty = cache.refresh(
                query.iter(),
                removed.read(),
                &EntityHashSet::default(),
                query.count(),
                |entity| query.contains(entity),
            );
            params.apply(world);
            world.clear_trackers();
            dirty
        };
        let order = |cache: &ViewportChildGroups| {
            cache.by_parent[&parent]
                .iter()
                .map(|&(entity, _, _)| entity)
                .collect::<Vec<_>>()
        };
        assert_eq!(refresh(&mut world, &mut cache), 1);
        assert_eq!(order(&cache), vec![first, second]);
        assert_eq!(refresh(&mut world, &mut cache), 0);
        world
            .get_mut::<ViewportSortablePromotableChild>(second)
            .expect("combine metadata")
            .combine_ordinal = 0;
        assert_eq!(refresh(&mut world, &mut cache), 1);
        assert_eq!(order(&cache), vec![second, first]);
        world
            .entity_mut(second)
            .remove::<ViewportSortablePromotableChild>();
        assert_eq!(refresh(&mut world, &mut cache), 1);
        assert_eq!(cache.by_child[&second].2, None);
        assert_eq!(refresh(&mut world, &mut cache), 0);
        world.entity_mut(second).insert(metadata(3));
        assert_eq!(refresh(&mut world, &mut cache), 1);
        assert_eq!(order(&cache), vec![first, second]);

        // An expired removal is repaired after additions. Clearing the old
        // generation must not clear the replacement's ordinal presence.
        let replacement = world
            .despawn_no_free(second)
            .expect("replacement generation");
        world.clear_trackers();
        world.clear_trackers();
        world
            .spawn_at(
                replacement,
                (
                    ViewportSortableChild {
                        parent,
                        source_depth: 1.0,
                    },
                    metadata(0),
                ),
            )
            .expect("spawn the same index with its new generation");
        assert_eq!(replacement.index(), second.index());
        assert_ne!(replacement, second);
        assert_eq!(refresh(&mut world, &mut cache), 1);
        assert_eq!(order(&cache), vec![replacement, first]);
        assert!(!cache.by_child.contains_key(&second));
        world
            .entity_mut(replacement)
            .remove::<ViewportSortablePromotableChild>();
        assert_eq!(refresh(&mut world, &mut cache), 1);
        assert_eq!(cache.by_child[&replacement].2, None);
        assert_eq!(refresh(&mut world, &mut cache), 0);
    }

    #[test]
    fn child_depth_uses_only_representable_parent_intervals() {
        assert_eq!(child_depth_in_parent_interval(2.0, None, 0, 1), None);
        assert_eq!(child_depth_in_parent_interval(2.0, Some(2.0), 0, 1), None);
        assert_eq!(child_depth_in_parent_interval(2.0, Some(1.0), 0, 1), None);
        let (Some(first), Some(second)) = (
            child_depth_in_parent_interval(1.0, Some(1.000_1), 0, 2),
            child_depth_in_parent_interval(1.0, Some(1.000_1), 1, 2),
        ) else {
            panic!("un intervalo finito debe admitir slots de child");
        };
        assert!(1.0 < first && first < second && second < 1.000_1);
    }
}
