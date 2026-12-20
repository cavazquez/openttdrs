//! Sistema de cámara: movimiento WASD con inercia, arrastre con botón derecho y zoom.

use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use openttdrs_core::map::slope::{partial_pixel_z, tile_slope_and_z};
use openttdrs_core::prelude::*;

use crate::bevy_app::UpdateSet;
use crate::iso::{HEIGHT_PX, ISO_QH, iso};
use crate::render::{
    MapPreviewCamera, PrimaryGameCamera, clamp_ortho_scale, large_map_viewport_cull_enabled,
};
use crate::state::{ClientScreen, SimWorld};
use crate::ui::{
    KeyboardCapture, PointerCapture, RightPointerGesture, update_right_pointer_gesture,
};

mod vehicle_follow;
pub(crate) use vehicle_follow::FollowVehicle;

/// Zoom con teclado (+/-): fracción de `scale` por segundo al mantener pulsado.
const ZOOM_KEY_RATE: f32 = 3.5;
/// Zoom con rueda: multiplicador por unidad de `scroll.delta.y`.
const ZOOM_WHEEL_SENS: f32 = 0.23;
/// Niveles discretos de `ZoomLevel` en OpenTTD, expresados como
/// [`OrthographicProjection::scale`].
///
/// OpenTTD define `In4x`, `In2x`, `Normal`, `Out2x`, `Out4x` y `Out8x`.
/// En nuestra cámara ortográfica la escala crece al alejarse, de modo que se
/// corresponden con 0.25, 0.5, 1, 2, 4 y 8 respectivamente.
const OPENTTD_FIXED_ORTHO_SCALES: [f32; 6] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0];
/// Velocidad de aceleración WASD (unidades/s²).
const WASD_ACCEL: f32 = 2000.0;
/// Factor de desaceleración por fricción (fracción de velocidad que se pierde por segundo).
/// 1.0 = para instantáneamente; valores menores (~10-15) dan inercia suave.
const WASD_FRICTION: f32 = 12.0;
/// Velocidad máxima WASD (unidades de mundo/s, relativa a scale=1).
const WASD_MAX_SPEED: f32 = 600.0;
/// Cota de un frame de presentación para no convertir una suspensión del SO en
/// un salto de cámara. Antes la cámara leía `Time<Virtual>`, cuyo máximo se
/// ajusta a un tick de OpenTTD; conservar una cota equivalente sólo afecta
/// pausas/stalls anómalos, no la velocidad de simulación.
const MAX_PRESENTATION_DELTA_SECS: f32 = 0.03;

/// Velocidad de la cámara (inercia WASD).
#[derive(Resource, Default)]
pub struct CameraVelocity(pub Vec2);

/// Política de zoom de la cámara principal.
///
/// El modo fijo es el valor inicial y sigue los niveles discretos de OpenTTD.
/// En `Out4x`/`Out8x` los viewports que caben en el presupuesto conservan sus
/// sprites detallados; sólo los recortes realmente grandes usan un resumen de
/// protección. El modo libre conserva el comportamiento continuo previo.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ZoomMode {
    Free,
    #[default]
    Fixed,
}

impl ZoomMode {
    #[must_use]
    pub(crate) const fn toggled(self) -> Self {
        match self {
            Self::Free => Self::Fixed,
            Self::Fixed => Self::Free,
        }
    }

    #[must_use]
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Free => "libre",
            Self::Fixed => "fijo OpenTTD",
        }
    }
}

/// Petición de salto de cámara (p. ej. clic en noticia); scroll suave ~300 ms.
#[derive(Resource, Default)]
pub struct CameraFocusRequest {
    pub target: Option<Vec2>,
    /// Destino activo del lerp (viewport.cpp `ClampSmoothScroll`).
    smooth_target: Option<Vec2>,
}

#[must_use]
pub fn tile_camera_world_pos(map: &Map, coord: TileCoord) -> Vec2 {
    let height = map.get(coord).map_or(0, |tile| tile.height);
    let pos = iso(coord.x, coord.y);
    // La cámara de OpenTTD se desplaza al centro geométrico del tile:
    // `TileX * 16 + 8`, `TileY * 16 + 8`. Su proyección equivale a media
    // altura lógica de 16 px. `TILE_HALF_H` (15,5 px) es, en cambio, el
    // ancla visual del sprite 8bpp de terreno; usarlo aquí corría la captura
    // limpia un píxel tras el redondeo. Mantener ambos conceptos separados
    // preserva el anclaje de sprites y alinea el viewport con OpenTTD.
    Vec2::new(pos.x, pos.y - ISO_QH + f32::from(height) * HEIGHT_PX)
}

const OPENTTD_TILE_SIZE: i32 = 16;
const OPENTTD_ZOOM_BASE: i32 = 4;

/// Convierte un punto virtual de OpenTTD al punto de mundo 3D que usa su
/// `InverseRemapCoords2`, conservando el redondeo entero del oráculo.
fn openttd_inverse_remap(point: IVec2) -> IVec2 {
    IVec2::new(
        (point.y * 2 - point.x) >> (2 + OPENTTD_ZOOM_BASE.ilog2()),
        (point.y * 2 + point.x) >> (2 + OPENTTD_ZOOM_BASE.ilog2()),
    )
}

/// Compensa la fase de pantalla que introduce el clamp del viewport.
/// Con `ScalingMode::WindowSize`, `capture_scale` son unidades de mundo por
/// píxel; el desplazamiento se activa sólo para capturas que tocaron el mapa.
/// Out2x/Out4x necesitan media pantalla. En Out8x la cuantización del recorte
/// y la del atlas nativo se encuentran en un límite de bloque, y la referencia
/// requiere un píxel completo para conservar el mismo origen raster.
pub(crate) fn map_shot_edge_screen_bias(clamped: bool, capture_scale: f32) -> Vec2 {
    if !clamped {
        return Vec2::ZERO;
    }
    if capture_scale >= 8.0 {
        let screen_pixel_world = capture_scale;
        return Vec2::new(-screen_pixel_world, screen_pixel_world);
    }
    let half_screen_pixel_world = capture_scale * 0.5;
    Vec2::new(-half_screen_pixel_world, half_screen_pixel_world)
}

/// Resultado geométrico de posicionar una captura focalizada.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MapShotCameraTarget {
    pub(crate) position: Vec2,
    pub(crate) clamped: bool,
}

/// Estado compartido entre el driver de captura y el remapeo de sprites.
///
/// Sólo vive durante la ejecución del perfil `OPENTTDRS_MAP_SHOT`; el juego
/// normal nunca consulta esta fase de raster.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub(crate) struct MapShotCameraState {
    pub(crate) clamped: bool,
}

/// Altura de superficie en píxeles de mundo para la iteración del clamp.
///
/// Es la contraparte de `GetSlopePixelZ` en la frontera de mapa que consulta
/// `InverseRemapCoords2`. Las coordenadas ya llegan acotadas al mapa, por lo
/// que no hace falta modelar las teselas virtuales del borde exterior.
fn openttd_slope_pixel_z(map: &Map, x: i32, y: i32) -> i32 {
    let (map_width, map_height) = map.dimensions();
    if map_width == 0 || map_height == 0 {
        return 0;
    }
    let max_tile_x = i32::try_from(map_width.saturating_sub(1)).unwrap_or(i32::MAX);
    let max_tile_y = i32::try_from(map_height.saturating_sub(1)).unwrap_or(i32::MAX);
    let tile_x = (x.div_euclid(OPENTTD_TILE_SIZE)).clamp(0, max_tile_x);
    let tile_y = (y.div_euclid(OPENTTD_TILE_SIZE)).clamp(0, max_tile_y);
    let sub_x = x.rem_euclid(OPENTTD_TILE_SIZE);
    let sub_y = y.rem_euclid(OPENTTD_TILE_SIZE);
    let Some((tileh, base_z)) = tile_slope_and_z(map, TileCoord::new(tile_x, tile_y)) else {
        return 0;
    };
    i32::from(base_z) * i32::from(openttdrs_core::map::slope::TILE_PIXEL_HEIGHT)
        + i32::from(partial_pixel_z(sub_x as f32, sub_y as f32, tileh))
}

fn inverse_terrain_point(
    map: &Map,
    shifted_center: IVec2,
    map_height_limit: u8,
    freeform_edges: bool,
) -> Option<(IVec2, bool)> {
    let (map_width, map_height) = map.dimensions();
    if map_width == 0 || map_height == 0 {
        return None;
    }
    let min_coord = if freeform_edges { OPENTTD_TILE_SIZE } else { 0 };
    let max_x = map_width
        .saturating_sub(1)
        .saturating_mul(OPENTTD_TILE_SIZE as u32)
        .saturating_sub(1)
        .min(i32::MAX as u32) as i32;
    let max_y = map_height
        .saturating_sub(1)
        .saturating_mul(OPENTTD_TILE_SIZE as u32)
        .saturating_sub(1)
        .min(i32::MAX as u32) as i32;
    let extra_tiles = (u32::from(map_height_limit) * 8).div_ceil(32);
    let extra_limit = extra_tiles
        .saturating_mul(OPENTTD_TILE_SIZE as u32)
        .min(i32::MAX as u32) as i32;

    let mut point = openttd_inverse_remap(shifted_center);
    let mut clamped = false;
    let old_point = point;
    point.x = point.x.clamp(-extra_limit, max_x);
    point.y = point.y.clamp(-extra_limit, max_y);
    clamped |= point != old_point;

    // Réplica literal de las tres pasadas de punto fijo de OpenTTD. El `z / 2`
    // es parte de la inversa isométrica, no una conversión de altura del cliente.
    let mut z = 0_i32;
    for _ in 0..5 {
        let sample_x = (point.x + z.max(4) - 4).clamp(min_coord, max_x);
        let sample_y = (point.y + z.max(4) - 4).clamp(min_coord, max_y);
        z = openttd_slope_pixel_z(map, sample_x, sample_y) / 2;
    }
    for margin in (1..=3).rev() {
        let sample_x = (point.x + z.max(margin) - margin).clamp(min_coord, max_x);
        let sample_y = (point.y + z.max(margin) - margin).clamp(min_coord, max_y);
        z = openttd_slope_pixel_z(map, sample_x, sample_y) / 2;
    }
    for _ in 0..5 {
        let sample_x = (point.x + z).clamp(min_coord, max_x);
        let sample_y = (point.y + z).clamp(min_coord, max_y);
        z = openttd_slope_pixel_z(map, sample_x, sample_y) / 2;
    }

    point += IVec2::splat(z);
    let old_point = point;
    point.x = point.x.clamp(min_coord, max_x);
    point.y = point.y.clamp(min_coord, max_y);
    clamped |= point != old_point;

    Some((point, clamped))
}

/// GetTileZoomCenterWindow first chooses a point in the old viewport,
/// then ScrollWindowTo projects that terrain point back to screen space.
fn zoom_terrain_center(sim: &SimWorld, center: Vec2) -> Vec2 {
    let state = &sim.state;
    let virtual_point = (center * Vec2::new(4.0, -4.0)).round().as_ivec2();
    let Some((point, _)) = inverse_terrain_point(
        &state.map,
        virtual_point,
        state.construction.effective_map_height_limit(),
        state.construction.freeform_edges,
    ) else {
        return center;
    };
    let z = openttd_slope_pixel_z(&state.map, point.x, point.y);
    Vec2::new(
        ((point.y - point.x) * 2) as f32,
        (z - point.y - point.x) as f32,
    )
}

/// Aplica el mismo clamp de mapa que OpenTTD antes de una captura focalizada.
///
/// OpenTTD centra primero el viewport normal y sólo después construye el
/// screenshot con el zoom solicitado. Cuando ambos tamaños difieren, vuelve a
/// validar el centro del viewport normal; en los bordes eso desplaza la región
/// capturada. `capture_scale` es la escala ortográfica de openttdrs (`2` =
/// `Out2x`).
#[must_use]
pub(crate) fn map_shot_camera_target(
    map: &Map,
    coord: TileCoord,
    window_width: f32,
    window_height: f32,
    capture_scale: f32,
    map_height_limit: u8,
    freeform_edges: bool,
) -> MapShotCameraTarget {
    let direct_target = tile_camera_world_pos(map, coord);
    if !capture_scale.is_finite() || capture_scale <= 0.0 {
        return MapShotCameraTarget {
            position: direct_target,
            clamped: false,
        };
    }

    let width = window_width.round().max(1.0) as i32;
    let height = window_height.round().max(1.0) as i32;
    let capture_zoom_factor = (capture_scale * OPENTTD_ZOOM_BASE as f32).round().max(1.0) as i32;
    let main_virtual_width = width * OPENTTD_ZOOM_BASE;
    let main_virtual_height = height * OPENTTD_ZOOM_BASE;
    let capture_virtual_width = width * capture_zoom_factor;
    let capture_virtual_height = height * capture_zoom_factor;
    let center_delta = IVec2::new(
        (main_virtual_width - capture_virtual_width) / 2,
        (main_virtual_height - capture_virtual_height) / 2,
    );

    // `iso` es `RemapCoords(16 * tx, 16 * ty) / 4` con Y invertido por Bevy.
    let requested_center = IVec2::new(
        (direct_target.x * OPENTTD_ZOOM_BASE as f32).round() as i32,
        (-direct_target.y * OPENTTD_ZOOM_BASE as f32).round() as i32,
    );
    let shifted_center = requested_center + center_delta;

    let Some((point, clamped)) =
        inverse_terrain_point(map, shifted_center, map_height_limit, freeform_edges)
    else {
        return MapShotCameraTarget {
            position: direct_target,
            clamped: false,
        };
    };
    let clamped_center = if clamped {
        let final_z = openttd_slope_pixel_z(map, point.x, point.y);
        IVec2::new(
            (point.y - point.x) * 2 * OPENTTD_ZOOM_BASE,
            (point.y + point.x - final_z) * OPENTTD_ZOOM_BASE,
        )
    } else {
        shifted_center
    };

    // El centro de la captura es el centro clamp-eado del viewport normal,
    // menos el desplazamiento que introdujo el viewport de captura.
    let capture_center = clamped_center - center_delta;
    let edge_screen_bias = map_shot_edge_screen_bias(clamped, capture_scale);
    MapShotCameraTarget {
        position: Vec2::new(
            capture_center.x as f32 / OPENTTD_ZOOM_BASE as f32 + edge_screen_bias.x,
            -(capture_center.y as f32) / OPENTTD_ZOOM_BASE as f32 + edge_screen_bias.y,
        ),
        clamped,
    }
}

#[cfg(test)]
#[must_use]
pub(crate) fn map_shot_camera_world_pos(
    map: &Map,
    coord: TileCoord,
    window_width: f32,
    window_height: f32,
    capture_scale: f32,
    map_height_limit: u8,
    freeform_edges: bool,
) -> Vec2 {
    map_shot_camera_target(
        map,
        coord,
        window_width,
        window_height,
        capture_scale,
        map_height_limit,
        freeform_edges,
    )
    .position
}

pub(crate) struct CameraControlPlugin;

impl Plugin for CameraControlPlugin {
    fn build(&self, app: &mut App) {
        vehicle_follow::install(app);
        app.init_resource::<CameraVelocity>()
            .init_resource::<RightPointerGesture>()
            .init_resource::<ZoomMode>()
            .init_resource::<CameraFocusRequest>()
            .init_resource::<MapShotCameraState>()
            .add_systems(
                Update,
                update_right_pointer_gesture
                    .before(UpdateSet::Input)
                    .run_if(in_state(ClientScreen::InGame)),
            )
            .add_systems(
                Update,
                (
                    apply_camera_focus_request,
                    move_camera.after(apply_camera_focus_request),
                )
                    .chain()
                    .in_set(UpdateSet::Camera)
                    .run_if(in_state(ClientScreen::InGame)),
            );
    }
}

/// Niveles de zoom fijo que siguen siendo seguros para el viewport actual.
fn available_fixed_zoom_levels(
    _window_width: f32,
    _window_height: f32,
    _large_map_cull: bool,
) -> &'static [f32] {
    // Out4x/Out8x siguen siendo seguros: los viewports dentro del presupuesto
    // conservan detalle y los que lo exceden usan el resumen de protección.
    // Por eso culling no los elimina de la secuencia fija.
    &OPENTTD_FIXED_ORTHO_SCALES
}

/// Ajusta una escala libre al nivel OpenTTD permitido más cercano.
#[must_use]
pub(crate) fn snap_fixed_ortho_scale(
    scale: f32,
    window_width: f32,
    window_height: f32,
    large_map_cull: bool,
) -> f32 {
    let target = scale.clamp(
        crate::render::MIN_ORTHO_SCALE,
        crate::render::ABSOLUTE_MAX_ORTHO_SCALE,
    );
    available_fixed_zoom_levels(window_width, window_height, large_map_cull)
        .iter()
        .copied()
        .min_by(|left, right| (left - target).abs().total_cmp(&(right - target).abs()))
        .unwrap_or(OPENTTD_FIXED_ORTHO_SCALES[0])
}

/// Aplica un paso de zoom respetando la política seleccionada.
///
/// En modo libre conserva los factores históricos de los botones/atajos. En
/// modo fijo avanza exactamente un nivel OpenTTD, incluyendo `Out8x`.
#[must_use]
pub(crate) fn zoom_step_scale(
    scale: f32,
    zoom_in: bool,
    mode: ZoomMode,
    window_width: f32,
    window_height: f32,
    large_map_cull: bool,
) -> f32 {
    if mode == ZoomMode::Free {
        let factor = if zoom_in { 0.85 } else { 1.15 };
        return clamp_ortho_scale(scale * factor, window_width, window_height, large_map_cull);
    }

    let levels = available_fixed_zoom_levels(window_width, window_height, large_map_cull);
    let snapped = snap_fixed_ortho_scale(scale, window_width, window_height, large_map_cull);
    let current = levels
        .iter()
        .position(|candidate| *candidate == snapped)
        .unwrap_or(0);
    let next = if zoom_in {
        current.saturating_sub(1)
    } else {
        (current + 1).min(levels.len() - 1)
    };
    levels[next]
}

fn apply_camera_focus_request(
    time: Res<Time<Real>>,
    mut request: ResMut<CameraFocusRequest>,
    mut cam_q: Query<&mut Transform, (With<PrimaryGameCamera>, Without<MapPreviewCamera>)>,
    mut vel: ResMut<CameraVelocity>,
) {
    if let Some(target) = request.target.take() {
        request.smooth_target = Some(target);
    }
    let Some(target) = request.smooth_target else {
        return;
    };
    let Ok(mut transform) = cam_q.single_mut() else {
        return;
    };
    let current = Vec2::new(transform.translation.x, transform.translation.y);
    let dt = presentation_delta_secs(&time);
    let lerp = (dt / 0.3).clamp(0.0, 1.0);
    let next = current.lerp(target, lerp);
    transform.translation.x = next.x;
    transform.translation.y = next.y;
    vel.0 = Vec2::ZERO;
    if next.distance_squared(target) < 4.0 {
        request.smooth_target = None;
    }
}

/// HandleKeyScrolling añade un destino cada 30 ms. ClampSmoothScroll
/// consume ese desplazamiento en cuartos de píxel de mundo.
#[derive(Default)]
pub(crate) struct ArrowScroll {
    elapsed: std::time::Duration,
    pending: Vec2,
}

impl ArrowScroll {
    fn advance(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        dt: std::time::Duration,
        scale: f32,
    ) -> Vec2 {
        let interval = std::time::Duration::from_millis(30);
        self.elapsed = self.elapsed.saturating_add(dt);
        if self.elapsed >= interval {
            self.elapsed = std::time::Duration::from_nanos(
                (self.elapsed.as_nanos() % interval.as_nanos()) as u64,
            );
            let axis =
                |a, b| f32::from(u8::from(keys.pressed(a))) - f32::from(u8::from(keys.pressed(b)));
            let x = axis(KeyCode::ArrowRight, KeyCode::ArrowLeft);
            let y = axis(KeyCode::ArrowUp, KeyCode::ArrowDown);
            let stride = if keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]) {
                100.0
            } else {
                20.0
            };
            self.pending += Vec2::new(x, if x == 0.0 { y } else { y * 0.5 }) * scale * stride * 4.0;
        }
        let major = self.pending.abs().max_element();
        if major == 0.0 {
            return Vec2::ZERO;
        }
        let elapsed_ms = dt.as_millis() as f64;
        let remain = (f64::from(major) * 0.75_f64.powf(elapsed_ms / 30.0)).trunc() as f32;
        let delta = (self.pending * (major - remain).max(1.0) / major).trunc();
        self.pending -= delta;
        delta * 0.25
    }
}

/// Mueve la cámara con WASD (con inercia), arrastre con botón derecho y rueda del ratón.
#[allow(clippy::too_many_arguments)] // firma dictada por el sistema ECS de Bevy
pub fn move_camera(
    time: Res<Time<Real>>,
    kbd: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>,
    sim: Res<SimWorld>,
    zoom_mode: Option<Res<ZoomMode>>,
    keyboard_capture: KeyboardCapture,
    pointer_capture: PointerCapture,
    right_gesture: Option<Res<RightPointerGesture>>,
    mut cam_q: Query<
        (&mut Transform, &mut Projection),
        (With<PrimaryGameCamera>, Without<MapPreviewCamera>),
    >,
    mut vel: ResMut<CameraVelocity>,
    mut arrows: Local<ArrowScroll>,
) {
    let Ok((mut transform, mut projection)) = cam_q.single_mut() else {
        return;
    };
    let Projection::Orthographic(ref mut proj) = *projection else {
        return;
    };
    let zoom_mode = zoom_mode.map_or(ZoomMode::Fixed, |mode| *mode);

    let (mw, mh) = sim.state.map.dimensions();
    let large_cull = large_map_viewport_cull_enabled(mw, mh);
    let (win_w, win_h) = windows
        .iter()
        .next()
        .map(|w| (w.width(), w.height()))
        .unwrap_or((1280.0, 720.0));

    let dt = presentation_delta_secs(&time);
    let keyboard_captured = keyboard_capture.active();
    let pointer_captured = pointer_capture.active();

    // Arrastre con botón derecho (inmediato, sin inercia)
    // The app always installs the classifier. The raw fallback supports
    // isolated camera consumers that do not install CameraControlPlugin.
    let pan_delta = right_gesture.map_or_else(
        || {
            if mouse.pressed(MouseButton::Right) {
                motion.delta
            } else {
                Vec2::ZERO
            }
        },
        |gesture| gesture.pan_delta,
    );
    if !pointer_captured && pan_delta != Vec2::ZERO {
        let s = proj.scale;
        transform.translation.x -= pan_delta.x * s;
        transform.translation.y += pan_delta.y * s;
        vel.0 = Vec2::ZERO;
    }

    if keyboard_captured || pan_delta != Vec2::ZERO {
        arrows.pending = Vec2::ZERO;
    } else {
        let step = arrows.advance(&kbd, time.delta(), proj.scale);
        transform.translation.x += step.x;
        transform.translation.y += step.y;
    }
    if keyboard_captured {
        // Al enfocar texto o abrir un modal, la velocidad acumulada no debe
        // seguir desplazando el mapa detrás de la UI.
        vel.0 = Vec2::ZERO;
    } else {
        // WASD: acumular dirección deseada
        let mut dir = Vec2::ZERO;
        if kbd.pressed(KeyCode::KeyW) {
            dir.y += 1.0;
        }
        let save_combo = kbd.pressed(KeyCode::ControlLeft) || kbd.pressed(KeyCode::ControlRight);
        if kbd.pressed(KeyCode::KeyS) && !save_combo {
            dir.y -= 1.0;
        }
        if kbd.pressed(KeyCode::KeyA) {
            dir.x -= 1.0;
        }
        if kbd.pressed(KeyCode::KeyD) {
            dir.x += 1.0;
        }

        let max_speed = WASD_MAX_SPEED * proj.scale;
        if dir != Vec2::ZERO {
            vel.0 += dir.normalize() * WASD_ACCEL * proj.scale * dt;
            if vel.0.length() > max_speed {
                vel.0 = vel.0.normalize() * max_speed;
            }
        }

        // Fricción: desacelera aunque no haya tecla presionada
        let friction = (1.0 - WASD_FRICTION * dt).max(0.0);
        vel.0 *= friction;
        if vel.0.length() < 0.5 {
            vel.0 = Vec2::ZERO;
        }

        transform.translation.x += vel.0.x * dt;
        transform.translation.y += vel.0.y * dt;
    }

    // Zoom con teclado. En modo libre se conserva el ajuste continuo; el
    // atajo configurable `+`/`-` se atiende también en `handle_zoom_hotkeys`.
    // En modo fijo ese atajo da un solo paso discreto allí; aquí solo se
    // mantienen los equivalentes del teclado numérico.
    if !keyboard_captured {
        if zoom_mode == ZoomMode::Free {
            let z = ZOOM_KEY_RATE * dt;
            if kbd.pressed(KeyCode::Equal) || kbd.pressed(KeyCode::NumpadAdd) {
                proj.scale = clamp_ortho_scale(proj.scale * (1.0 - z), win_w, win_h, large_cull);
            }
            if kbd.pressed(KeyCode::Minus) || kbd.pressed(KeyCode::NumpadSubtract) {
                proj.scale = clamp_ortho_scale(proj.scale * (1.0 + z), win_w, win_h, large_cull);
            }
        } else if kbd.just_pressed(KeyCode::NumpadAdd) {
            proj.scale = zoom_step_scale(proj.scale, true, zoom_mode, win_w, win_h, large_cull);
        } else if kbd.just_pressed(KeyCode::NumpadSubtract) {
            proj.scale = zoom_step_scale(proj.scale, false, zoom_mode, win_w, win_h, large_cull);
        }
    }

    // Zoom con rueda del ratón hacia la posición del cursor
    if !pointer_captured && scroll.delta.y.abs() > 0.0 {
        let Ok(window) = windows.single() else {
            return;
        };
        let Some(cursor_pos) = window.cursor_position() else {
            return;
        };

        let window_size = Vec2::new(window.width(), window.height());
        let cursor_offset = cursor_pos - window_size / 2.0;
        let cursor_offset_world = Vec2::new(cursor_offset.x, -cursor_offset.y);

        let world_pos = Vec2::new(transform.translation.x, transform.translation.y)
            + cursor_offset_world * proj.scale;

        let old_scale = proj.scale;
        let new_scale = if zoom_mode == ZoomMode::Free {
            clamp_ortho_scale(
                old_scale * (1.0 - scroll.delta.y * ZOOM_WHEEL_SENS),
                window.width(),
                window.height(),
                large_cull,
            )
        } else {
            // MainWindow::OnMouseWheel usa el signo del desplazamiento
            // acumulado. En X11 una muesca puede emitir dos eventos.
            zoom_step_scale(
                old_scale,
                scroll.delta.y > 0.0,
                zoom_mode,
                window.width(),
                window.height(),
                large_cull,
            )
        };
        proj.scale = new_scale;

        let new_cam_pos = if zoom_mode == ZoomMode::Fixed && new_scale != old_scale {
            arrows.pending = Vec2::ZERO;
            let offset = if new_scale < old_scale {
                (cursor_pos * 0.5).floor() + (window_size * 0.25).floor() - window_size * 0.5
            } else {
                -cursor_offset
            };
            let center =
                transform.translation.truncate() + offset * Vec2::new(old_scale, -old_scale);
            zoom_terrain_center(&sim, center)
        } else {
            world_pos - cursor_offset_world * new_scale
        };
        transform.translation.x = new_cam_pos.x;
        transform.translation.y = new_cam_pos.y;
    } else {
        // Mantener escala dentro del tope si cambió el tamaño de mapa / ventana.
        proj.scale = if zoom_mode == ZoomMode::Fixed {
            snap_fixed_ortho_scale(proj.scale, win_w, win_h, large_cull)
        } else {
            clamp_ortho_scale(proj.scale, win_w, win_h, large_cull)
        };
    }
}

/// El reloj de presentación no se pausa ni se escala junto con la simulación.
///
/// OpenTTD actualiza su viewport desde `steady_clock` en `UpdateWindows`, por
/// fuera del game tick. La cota conserva la protección previa ante un frame
/// extraordinariamente largo sin reintroducir dependencia de `Time<Virtual>`.
fn presentation_delta_secs(time: &Time<Real>) -> f32 {
    time.delta_secs().min(MAX_PRESENTATION_DELTA_SECS)
}

/// Valor para HUD / título: **aumento aparente** respecto a `orthographic_scale = 1`.
/// En Bevy, [`OrthographicProjection::scale`] alto cubre más mundo en pantalla (sensación de alejado);
/// su recíproco se comporta como un “×” de acercar en sentido coloquial (más grande = más cerca).
#[must_use]
pub(crate) fn zoom_display_magnification(orthographic_scale: f32) -> f32 {
    orthographic_scale.recip()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::time::Duration;

    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input_focus::InputFocus;
    use bevy::state::app::StatesPlugin;
    use bevy::text::EditableText;
    use bevy::window::{PrimaryWindow, WindowResolution};

    use crate::render::{RemapMapVisualsPending, VehicleIndex};
    use crate::settings::ClientPreferences;
    use crate::simulation::SimulationPlugin;
    use crate::state::{ClientScreen, SimRunState};
    use crate::ui::{EditorExitConfirmRoot, SimHudControls};

    /// Ejecuta los plugins de producción con los tres relojes que instala
    /// `TimePlugin`. El helper avanza `Virtual` usando la función real de
    /// Bevy, para poder probar pausa y multiplicadores sin convertir el
    /// reloj genérico en un doble artificial.
    fn camera_schedule_app() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins(StatesPlugin)
            .init_state::<ClientScreen>()
            .add_sub_state::<SimRunState>()
            .insert_resource(Time::<()>::default())
            .insert_resource(Time::<Real>::default())
            .insert_resource(Time::<Virtual>::default())
            .insert_resource(Time::<Fixed>::default())
            .insert_resource(ButtonInput::<KeyCode>::default())
            .insert_resource(ButtonInput::<MouseButton>::default())
            .insert_resource(AccumulatedMouseMotion::default())
            .insert_resource(AccumulatedMouseScroll::default())
            .insert_resource(SimWorld::default())
            .insert_resource(VehicleIndex::default())
            .insert_resource(RemapMapVisualsPending::default())
            .insert_resource(ClientPreferences::default())
            .insert_resource(SimHudControls::default())
            .add_plugins((SimulationPlugin, CameraControlPlugin));
        let camera = app
            .world_mut()
            .spawn((
                PrimaryGameCamera,
                Transform::default(),
                Projection::Orthographic(OrthographicProjection::default_2d()),
            ))
            .id();
        app.world_mut()
            .resource_mut::<NextState<ClientScreen>>()
            .set(ClientScreen::InGame);
        app.update();
        (app, camera)
    }

    fn advance_presentation_and_virtual_time(app: &mut App, delta: Duration) {
        let mut real = *app.world().resource::<Time<Real>>();
        real.advance_by(delta);
        let mut virtual_time = *app.world().resource::<Time<Virtual>>();
        let mut game_time = *app.world().resource::<Time<()>>();
        bevy::time::update_virtual_time(&mut game_time, &mut virtual_time, &real);
        app.world_mut().insert_resource(real);
        app.world_mut().insert_resource(virtual_time);
        app.world_mut().insert_resource(game_time);
    }

    #[test]
    fn arrows_follow_the_native_scroll_target_and_settle_on_release() {
        let mut state = ArrowScroll::default();
        let mut keys = ButtonInput::default();
        let mut moved = Vec2::ZERO;
        let frame = Duration::from_nanos(33_333_333);
        keys.press(KeyCode::ArrowRight);
        for _ in 0..15 {
            moved += state.advance(&keys, frame, 1.0);
        }
        assert_eq!(moved, Vec2::new(247.25, 0.0));
        keys.release(KeyCode::ArrowRight);
        for _ in 0..15 {
            moved += state.advance(&keys, frame, 1.0);
        }
        assert_eq!(moved, Vec2::new(300.0, 0.0));
        assert_eq!(state.advance(&keys, frame, 1.0), Vec2::ZERO);
        keys.press(KeyCode::KeyD);
        assert_eq!(state.advance(&keys, frame, 1.0), Vec2::ZERO);
    }

    #[test]
    fn move_camera_without_camera_query_is_noop() {
        let mut world = World::new();
        world.insert_resource(Time::<Real>::default());
        world.insert_resource(ButtonInput::<KeyCode>::default());
        world.insert_resource(ButtonInput::<MouseButton>::default());
        world.insert_resource(AccumulatedMouseMotion::default());
        world.insert_resource(AccumulatedMouseScroll::default());
        world.insert_resource(CameraVelocity::default());
        world.insert_resource(SimWorld::default());
        world.run_system_once(move_camera).unwrap();
    }

    #[test]
    fn move_camera_handles_keyboard_drag_and_scroll() {
        let mut world = World::new();
        let mut time = Time::<Real>::default();
        time.advance_by(Duration::from_millis(16));
        world.insert_resource(time);

        let mut kbd = ButtonInput::<KeyCode>::default();
        kbd.press(KeyCode::KeyW);
        kbd.press(KeyCode::Equal);
        world.insert_resource(kbd);

        let mut mouse = ButtonInput::<MouseButton>::default();
        mouse.press(MouseButton::Right);
        world.insert_resource(mouse);

        world.insert_resource(AccumulatedMouseMotion {
            delta: Vec2::new(8.0, -4.0),
        });
        world.insert_resource(AccumulatedMouseScroll {
            delta: Vec2::new(0.0, 1.0),
            ..default()
        });
        world.insert_resource(CameraVelocity::default());
        world.insert_resource(SimWorld::default());

        world.spawn((
            Window {
                resolution: WindowResolution::new(1280, 720),
                ..default()
            },
            PrimaryWindow,
        ));
        world.spawn((
            PrimaryGameCamera,
            Transform::default(),
            Projection::Orthographic(OrthographicProjection::default_2d()),
        ));

        world.run_system_once(move_camera).unwrap();
    }

    #[test]
    fn move_camera_handles_non_ortho_and_ctrl_s_combo() {
        let mut world = World::new();
        let mut time = Time::<Real>::default();
        time.advance_by(Duration::from_millis(30));
        world.insert_resource(time);

        let mut kbd = ButtonInput::<KeyCode>::default();
        kbd.press(KeyCode::ControlLeft);
        kbd.press(KeyCode::KeyS);
        kbd.press(KeyCode::Minus);
        world.insert_resource(kbd);
        world.insert_resource(ButtonInput::<MouseButton>::default());
        world.insert_resource(AccumulatedMouseMotion::default());
        world.insert_resource(AccumulatedMouseScroll::default());
        world.insert_resource(CameraVelocity::default());
        world.insert_resource(SimWorld::default());

        world.spawn((
            PrimaryGameCamera,
            Transform::default(),
            Projection::Perspective(PerspectiveProjection::default()),
        ));
        world.run_system_once(move_camera).unwrap();
    }

    #[test]
    fn camera_moves_and_focuses_with_real_time_while_simulation_is_paused() {
        let (mut app, camera) = camera_schedule_app();
        app.world_mut()
            .resource_mut::<NextState<SimRunState>>()
            .set(SimRunState::Paused);
        app.update();
        assert_eq!(
            *app.world().resource::<State<SimRunState>>().get(),
            SimRunState::Paused
        );
        assert!(app.world().resource::<Time<Virtual>>().is_paused());

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.world_mut().resource_mut::<CameraFocusRequest>().target = Some(Vec2::new(120.0, 0.0));
        let tick_before = app.world().resource::<SimWorld>().state.tick.get();

        advance_presentation_and_virtual_time(&mut app, Duration::from_millis(16));
        assert_eq!(app.world().resource::<Time<Real>>().delta_secs(), 0.016);
        assert_eq!(app.world().resource::<Time<Virtual>>().delta_secs(), 0.0);
        app.update();

        let transform = app.world().get::<Transform>(camera).unwrap();
        assert!(
            transform.translation.x > 0.0,
            "el foco avanza con reloj real"
        );
        assert!(transform.translation.y > 0.0, "WASD avanza con reloj real");
        assert_eq!(
            app.world().resource::<SimWorld>().state.tick.get(),
            tick_before,
            "mover la cámara pausada no avanza la simulación"
        );
        assert_eq!(
            *app.world().resource::<State<SimRunState>>().get(),
            SimRunState::Paused
        );
    }

    #[test]
    fn camera_response_is_independent_of_virtual_simulation_speed() {
        let move_once = |speed: f32| {
            let (mut app, camera) = camera_schedule_app();
            app.world_mut().resource_mut::<SimHudControls>().sim_speed = speed;
            // `sync_sim_time_controls` aplica exactamente el multiplicador que
            // usa producción antes de que Bevy derive Virtual desde Real.
            app.update();
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::KeyW);
            advance_presentation_and_virtual_time(&mut app, Duration::from_millis(16));
            let virtual_delta = app.world().resource::<Time<Virtual>>().delta_secs();
            app.update();
            (
                app.world().get::<Transform>(camera).unwrap().translation.y,
                virtual_delta,
            )
        };

        let (at_1x, virtual_at_1x) = move_once(1.0);
        let (at_4x, virtual_at_4x) = move_once(4.0);
        let (at_8x, virtual_at_8x) = move_once(8.0);

        assert!(virtual_at_1x < virtual_at_4x && virtual_at_4x < virtual_at_8x);
        assert!((at_1x - at_4x).abs() < f32::EPSILON);
        assert!((at_1x - at_8x).abs() < f32::EPSILON);
    }

    #[test]
    fn focused_text_captures_camera_keys_clears_inertia_and_releases_controls() {
        let mut world = World::new();
        let mut time = Time::<Real>::default();
        time.advance_by(Duration::from_millis(16));
        world.insert_resource(time);

        let mut keyboard = ButtonInput::<KeyCode>::default();
        keyboard.press(KeyCode::KeyD);
        keyboard.press(KeyCode::NumpadAdd);
        world.insert_resource(keyboard);
        world.insert_resource(ButtonInput::<MouseButton>::default());
        world.insert_resource(AccumulatedMouseMotion::default());
        world.insert_resource(AccumulatedMouseScroll::default());
        world.insert_resource(CameraVelocity(Vec2::new(320.0, -50.0)));
        world.insert_resource(SimWorld::default());

        let field = world.spawn(EditableText::new("wasd")).id();
        world.insert_resource(InputFocus::from_entity(field));
        let camera = world
            .spawn((
                PrimaryGameCamera,
                Transform::default(),
                Projection::Orthographic(OrthographicProjection::default_2d()),
            ))
            .id();

        world.run_system_once(move_camera).unwrap();

        assert_eq!(
            world.get::<Transform>(camera).unwrap().translation,
            Vec3::ZERO
        );
        let Projection::Orthographic(projection) = world.get::<Projection>(camera).unwrap() else {
            panic!("se esperaba cámara ortográfica");
        };
        assert_eq!(projection.scale, 1.0, "el zoom de teclado queda en la UI");
        assert_eq!(world.resource::<CameraVelocity>().0, Vec2::ZERO);

        assert!(world.remove_resource::<InputFocus>().is_some());
        world.run_system_once(move_camera).unwrap();

        assert!(
            world.get::<Transform>(camera).unwrap().translation.x > 0.0,
            "la cámara vuelve a responder al perder el foco de texto"
        );
        let Projection::Orthographic(projection) = world.get::<Projection>(camera).unwrap() else {
            panic!("se esperaba cámara ortográfica");
        };
        assert_eq!(
            projection.scale, 0.5,
            "el zoom vuelve a responder sin captura"
        );
    }

    #[test]
    fn visible_exit_modal_captures_camera_keys_until_hidden() {
        let mut world = World::new();
        let mut time = Time::<Real>::default();
        time.advance_by(Duration::from_millis(16));
        world.insert_resource(time);

        let mut keyboard = ButtonInput::<KeyCode>::default();
        keyboard.press(KeyCode::KeyW);
        keyboard.press(KeyCode::NumpadSubtract);
        world.insert_resource(keyboard);
        world.insert_resource(ButtonInput::<MouseButton>::default());
        world.insert_resource(AccumulatedMouseMotion::default());
        world.insert_resource(AccumulatedMouseScroll::default());
        world.insert_resource(CameraVelocity::default());
        world.insert_resource(SimWorld::default());

        let modal = world
            .spawn((
                EditorExitConfirmRoot,
                Node {
                    display: Display::Flex,
                    ..default()
                },
            ))
            .id();
        let camera = world
            .spawn((
                PrimaryGameCamera,
                Transform::default(),
                Projection::Orthographic(OrthographicProjection::default_2d()),
            ))
            .id();

        world.run_system_once(move_camera).unwrap();
        assert_eq!(
            world.get::<Transform>(camera).unwrap().translation,
            Vec3::ZERO
        );

        world.get_mut::<Node>(modal).unwrap().display = Display::None;
        world.run_system_once(move_camera).unwrap();

        assert!(
            world.get::<Transform>(camera).unwrap().translation.y > 0.0,
            "ocultar el modal libera el teclado de la cámara"
        );
    }

    #[test]
    fn keyboard_capture_does_not_block_explicit_camera_focus_requests() {
        let (mut app, camera) = camera_schedule_app();
        let field = app.world_mut().spawn(EditableText::new("wasd")).id();
        app.world_mut()
            .insert_resource(InputFocus::from_entity(field));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.world_mut().resource_mut::<CameraFocusRequest>().target = Some(Vec2::new(120.0, 0.0));

        advance_presentation_and_virtual_time(&mut app, Duration::from_millis(16));
        app.update();

        let transform = app.world().get::<Transform>(camera).unwrap();
        assert!(
            transform.translation.x > 0.0,
            "el foco explícito sigue avanzando"
        );
        assert_eq!(
            transform.translation.y, 0.0,
            "WASD queda capturado aunque el request de UI sea válido"
        );
        assert_eq!(app.world().resource::<CameraVelocity>().0, Vec2::ZERO);
    }

    #[test]
    fn presentation_delta_is_bounded_after_a_long_system_stall() {
        let mut time = Time::<Real>::default();
        time.advance_by(Duration::from_secs(1));
        assert_eq!(presentation_delta_secs(&time), MAX_PRESENTATION_DELTA_SECS);
    }

    #[test]
    fn zoom_display_magnification_is_reciprocal_of_ortho_scale() {
        assert!((zoom_display_magnification(1.0) - 1.0).abs() < 0.001);
        assert!((zoom_display_magnification(0.25) - 4.0).abs() < 0.001);
        assert!((zoom_display_magnification(20.0) - 0.05).abs() < 0.001);
    }

    #[test]
    fn tile_camera_uses_geometric_tile_center_not_sprite_anchor() {
        let map = Map::new_flat(8, 8, 3);
        let coord = TileCoord::new(2, 5);

        let actual = tile_camera_world_pos(&map, coord);
        let top = iso(coord.x, coord.y);
        let expected = Vec2::new(top.x, top.y - ISO_QH + 3.0 * HEIGHT_PX);

        assert_eq!(actual, expected);
        // La diferencia de medio píxel respecto al ancla visual del sprite
        // es intencional: el scroll de OpenTTD centra el rombo lógico 64×32.
        assert_eq!(actual.y, top.y - 16.0 + 24.0);
    }

    #[test]
    fn map_shot_camera_keeps_normal_capture_at_requested_tile() {
        let map = Map::new_flat(64, 64, 1);
        let coord = TileCoord::new(24, 24);
        let direct = tile_camera_world_pos(&map, coord);

        assert_eq!(
            map_shot_camera_world_pos(&map, coord, 800.0, 600.0, 1.0, 15, true),
            direct
        );
    }

    #[test]
    fn map_shot_edge_bias_matches_fixed_zoom_phase() {
        assert_eq!(map_shot_edge_screen_bias(false, 2.0), Vec2::ZERO);
        assert_eq!(map_shot_edge_screen_bias(true, 2.0), Vec2::new(-1.0, 1.0));
        assert_eq!(map_shot_edge_screen_bias(true, 8.0), Vec2::new(-8.0, 8.0));
    }

    #[test]
    fn map_shot_camera_reproduces_viewport_clamp_for_zoomed_edge_capture() {
        let map = Map::new_flat(256, 256, 1);
        let coord = TileCoord::new(132, 2);
        let direct = tile_camera_world_pos(&map, coord);
        let target = map_shot_camera_target(&map, coord, 800.0, 600.0, 2.0, 15, true);
        let clamped = target.position;

        assert!(target.clamped);
        assert_ne!(clamped, direct);
        assert!(clamped.x > direct.x);
        assert!(clamped.y < direct.y);
    }

    #[test]
    fn zoom_mode_defaults_to_fixed_openttd() {
        assert_eq!(ZoomMode::default(), ZoomMode::Fixed);
    }

    #[test]
    fn fixed_zoom_uses_all_openttd_levels_on_large_maps() {
        assert_eq!(snap_fixed_ortho_scale(0.78, 1280.0, 720.0, false), 1.0);
        assert_eq!(
            zoom_step_scale(1.0, true, ZoomMode::Fixed, 1280.0, 720.0, false),
            0.5
        );
        assert_eq!(
            zoom_step_scale(1.0, false, ZoomMode::Fixed, 1280.0, 720.0, false),
            2.0
        );

        // Out4x sigue disponible con culling: los viewports dentro del
        // presupuesto conservan sprites completos y el resto usa el resumen.
        assert_eq!(
            zoom_step_scale(2.0, false, ZoomMode::Fixed, 1280.0, 720.0, true),
            4.0
        );
    }

    #[test]
    fn fixed_zoom_matrix_matches_all_openttd_levels_and_hud_magnification() {
        // OpenTTD exposes seis niveles: In4x, In2x, Normal, Out2x, Out4x y
        // Out8x. La escala ortográfica es la inversa de la magnificación que
        // se muestra en el título/HUD.
        let levels = [0.25_f32, 0.5, 1.0, 2.0, 4.0, 8.0];
        let expected_magnification = [4.0_f32, 2.0, 1.0, 0.5, 0.25, 0.125];

        for (index, (&scale, &magnification)) in
            levels.iter().zip(expected_magnification.iter()).enumerate()
        {
            assert_eq!(snap_fixed_ortho_scale(scale, 1280.0, 720.0, true), scale);
            assert!((zoom_display_magnification(scale) - magnification).abs() < 0.001);

            if index > 0 {
                assert_eq!(
                    zoom_step_scale(
                        levels[index - 1],
                        false,
                        ZoomMode::Fixed,
                        1280.0,
                        720.0,
                        true,
                    ),
                    scale
                );
            }
            if index + 1 < levels.len() {
                assert_eq!(
                    zoom_step_scale(scale, false, ZoomMode::Fixed, 1280.0, 720.0, true,),
                    levels[index + 1]
                );
            }
        }
    }

    #[test]
    fn move_camera_scroll_without_window_returns_after_zoom_branch() {
        let mut world = World::new();
        let mut time = Time::<Real>::default();
        time.advance_by(Duration::from_millis(16));
        world.insert_resource(time);
        world.insert_resource(ButtonInput::<KeyCode>::default());
        world.insert_resource(ButtonInput::<MouseButton>::default());
        world.insert_resource(AccumulatedMouseMotion::default());
        world.insert_resource(AccumulatedMouseScroll {
            delta: Vec2::new(0.0, 1.0),
            ..default()
        });
        world.insert_resource(CameraVelocity::default());
        world.insert_resource(SimWorld::default());

        world.spawn((
            PrimaryGameCamera,
            Transform::default(),
            Projection::Orthographic(OrthographicProjection::default_2d()),
        ));

        world.run_system_once(move_camera).unwrap();
    }
}
