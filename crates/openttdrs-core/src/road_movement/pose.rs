//! Estructura de pose y extrapolación entre ticks.

use crate::map::TileCoord;
use crate::vehicle::{
    Vehicle, VehicleKind, direction_for_path_step, direction_from_tile_step, reverse_direction,
};

/// Posición sub-tesela usada para dibujo (puede diferir del estado de sim tras extrapolar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VehiclePose {
    pub pos: TileCoord,
    pub progress: u8,
    /// Progreso sub-tesela continuo (0–255) para interpolación de render.
    pub progress_f: f32,
    pub depart_turn: u8,
    pub depart_turn_f: f32,
    /// Frame continuo de `_road_drive_data`: `Vehicle::frame` más el remanente
    /// físico normalizado por `GetAdvanceDistance`.
    pub road_frame_f: f32,
    /// Índice en `Vehicle::path` del siguiente paso desde `pos`.
    pub path_index: usize,
    /// Distancia recorrida por el tablero a partir de la rampa lógica.
    pub train_span_offset: u16,
    /// Entrada/salida de la pieza proyectada para un follower sin path propio.
    /// Sólo presentación; no modifica los rumbos autoritativos del vehículo.
    pub train_route: Option<(
        crate::vehicle::VehicleDirection,
        crate::vehicle::VehicleDirection,
    )>,
    /// `vehicle.road_side` / conducción por la derecha (`_rv_station_right_*`).
    pub drive_on_right: bool,
}

impl VehiclePose {
    /// Position at the current simulation tick. A train's progress counter
    /// accumulates work towards its next pixel, not part of its saved x/y.
    #[must_use]
    pub fn at_tick(v: &Vehicle) -> Self {
        let mut pose = Self::from_vehicle(v);
        if v.kind == VehicleKind::Train {
            pose.progress_f = crate::engine::train_visual_progress_from_pixel(v.rail_pixel.min(15));
            pose.sync_discrete_fields();
        }
        pose
    }

    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn from_vehicle(v: &Vehicle) -> Self {
        let progress_f = if v.kind == VehicleKind::Train {
            crate::engine::train_visual_progress_from_motion(
                v.rail_pixel,
                if v.cur_speed == 0 { 0 } else { v.progress },
                crate::engine::get_advance_distance(v.direction),
            )
        } else {
            f32::from(v.progress)
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let progress = progress_f.round() as u8;
        let road_frame_f = if matches!(
            v.kind,
            VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
        ) {
            let in_bay_before_stop = crate::road_movement::rvsb::is_bay_road_state(v.road_state)
                && v.road_state & crate::road_movement::rvsb::RVSB_ENTERED_STOP == 0;
            if v.cur_speed == 0 || v.movement_target().is_none() && !in_bay_before_stop {
                f32::from(v.frame)
            } else {
                f32::from(v.frame)
                    + f32::from(v.progress)
                        / crate::engine::get_advance_distance(v.direction) as f32
            }
        } else {
            0.0
        };
        Self {
            pos: v.pos,
            progress,
            progress_f,
            depart_turn: v.depart_turn,
            depart_turn_f: f32::from(v.depart_turn),
            road_frame_f,
            path_index: 0,
            train_route: None,
            train_span_offset: v.train_span_offset,
            drive_on_right: false,
        }
    }

    /// Tesela física, que difiere de la rampa lógica dentro de un puente.
    #[must_use]
    pub fn physical_tile(self, direction: u8) -> TileCoord {
        let (dx, dy) = crate::map::diag_dir_offset(direction >> 1);
        let distance = i32::from(self.train_span_offset);
        TileCoord::new(self.pos.x + dx * distance, self.pos.y + dy * distance)
    }

    /// Marca el lado de circulación para tablas `_rv_station_*` / `_road_drive_data`.
    #[must_use]
    pub const fn with_drive_on_right(mut self, drive_on_right: bool) -> Self {
        self.drive_on_right = drive_on_right;
        self
    }

    #[must_use]
    pub(super) fn movement_progress_f(self) -> f32 {
        if self.depart_turn_f > 0.0 {
            self.depart_turn_f
        } else {
            self.progress_f
        }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub(crate) fn sync_discrete_fields(&mut self) {
        self.progress_f = self.progress_f.clamp(0.0, 255.0);
        self.depart_turn_f = self.depart_turn_f.clamp(0.0, 255.0);
        self.progress = self.progress_f.round() as u8;
        self.depart_turn = self.depart_turn_f.round() as u8;
    }
}

pub(super) fn movement_target_at(
    v: &Vehicle,
    pos: TileCoord,
    path_index: usize,
) -> Option<TileCoord> {
    if !v.running {
        return None;
    }
    if let Some(&next) = v.path.get(path_index) {
        return Some(next);
    }
    if pos == v.dest {
        return None;
    }
    if v.kind == VehicleKind::Train {
        return None;
    }
    if !v.orders.is_empty() && v.no_network_route_to_order {
        return None;
    }
    let dx = v.dest.x - pos.x;
    let dy = v.dest.y - pos.y;
    if dx == 0 && dy == 0 {
        return None;
    }
    Some(if dx != 0 {
        TileCoord::new(pos.x + dx.signum(), pos.y)
    } else {
        TileCoord::new(pos.x, pos.y + dy.signum())
    })
}

fn needs_depart_turnaround_at(v: &Vehicle, pos: TileCoord, path_index: usize) -> bool {
    if v.kind == VehicleKind::Train {
        return false;
    }
    let Some(next) = movement_target_at(v, pos, path_index) else {
        return false;
    };
    let outbound = direction_from_tile_step(pos, next);
    outbound == reverse_direction(v.direction)
}

pub(super) fn virtual_advance_tile(
    v: &Vehicle,
    pos: TileCoord,
    path_index: usize,
) -> Option<(TileCoord, usize)> {
    if let Some(&next) = v.path.get(path_index) {
        return Some((next, path_index + 1));
    }
    if pos == v.dest {
        return None;
    }
    let dx = v.dest.x - pos.x;
    let dy = v.dest.y - pos.y;
    if dx == 0 && dy == 0 {
        return None;
    }
    Some((
        if dx != 0 {
            TileCoord::new(pos.x + dx.signum(), pos.y)
        } else {
            TileCoord::new(pos.x, pos.y + dy.signum())
        },
        path_index,
    ))
}

/// Reconstruct the ordinary selected piece after entering a route tile. The
/// physical heading can be cardinal even though both path steps are diagonal.
fn train_heading_after_tile_entry(v: &Vehicle, previous: TileCoord, pose: VehiclePose) -> u8 {
    let next = movement_target_at(v, pose.pos, pose.path_index);
    let enter = direction_for_path_step(previous, pose.pos, next, v.direction);
    let outbound = next.map_or(enter, |next| {
        direction_for_path_step(
            pose.pos,
            next,
            v.path.get(pose.path_index + 1).copied(),
            enter,
        )
    });
    let entry_side = crate::map::opposite_diag_dir(crate::train_movement::diag_dir_side(enter));
    let exit_side = crate::train_movement::diag_dir_side(outbound);
    let track = crate::map::rail_bit_for_sides(entry_side, exit_side);
    crate::train_movement::train_render_dir_on_track(enter, track, 0.0).unwrap_or(enter)
}

#[allow(clippy::cast_precision_loss)]
fn extrapolate_train_pose(
    v: &Vehicle,
    mut pose: VehiclePose,
    alpha: f32,
    map: Option<&crate::Map>,
) -> VehiclePose {
    if v.cur_speed == 0 || movement_target_at(v, pose.pos, pose.path_index).is_none() {
        return pose;
    }
    let physical_step =
        crate::engine::get_advance_speed(v.effective_speed()).saturating_mul(2) as f32;
    let mut direction = v.direction;
    let mut advance_distance = crate::engine::get_advance_distance(direction) as f32;
    let mut pixel = f32::from(v.rail_pixel) + f32::from(v.progress) / advance_distance;
    let mut budget = physical_step * alpha;
    loop {
        let span = f32::from(crate::train_movement::rail_pixels_per_tile(direction));
        let boundary_cost = (span - pixel).max(0.0) * advance_distance;
        if budget < boundary_cost {
            pixel += budget / advance_distance;
            break;
        }
        let Some((next, next_index)) = virtual_advance_tile(v, pose.pos, pose.path_index) else {
            // Preserve the legacy endpoint query when the route ends.
            pose.progress_f = 255.0;
            pose.sync_discrete_fields();
            return pose;
        };
        budget -= boundary_cost;
        if let Some((length, heading)) =
            map.and_then(|m| crate::train_movement::rail_span_step(m, pose.pos, next))
            && pose.train_span_offset < length - 1
        {
            pose.train_span_offset += 1;
            direction = heading;
            pixel = 0.0;
            continue;
        }
        pose.train_span_offset = 0;
        let previous = pose.pos;
        pose.pos = next;
        pose.path_index = next_index;
        direction = train_heading_after_tile_entry(v, previous, pose);
        advance_distance = crate::engine::get_advance_distance(direction) as f32;
        pixel = 0.0;
        if budget <= 0.0 {
            break;
        }
    }
    // progress_f retains its public 16-pixel scale for either track length.
    pose.progress_f = pixel * (255.0 / 16.0);
    pose.sync_discrete_fields();
    pose
}

/// Pose un poco detrás del vehículo para emitir humo/chispas (cola en la vía).
#[must_use]
pub fn retreat_vehicle_pose(v: &Vehicle, pose: VehiclePose, back: u8) -> VehiclePose {
    retreat_vehicle_pose_distance(v, pose, u16::from(back))
}

/// Retrocede una pose una distancia expresada en la escala de progreso road
/// (`255` unidades por tesela).
///
/// La versión histórica de [`retreat_vehicle_pose`] recibía un `u8`, lo que
/// truncaba cualquier trailer separado más de una tesela. `OpenTTD` mantiene la
/// huella completa de la cabeza y puede colocar cadenas largas sobre varias
/// teselas; este helper recorre `road_tile_history` para conservar esa
/// separación sin convertir las unidades articuladas en vehículos autónomos.
#[must_use]
pub fn retreat_vehicle_pose_distance(v: &Vehicle, pose: VehiclePose, back: u16) -> VehiclePose {
    if back == 0 || pose.depart_turn_f > 0.0 {
        return pose;
    }
    let mut remaining = f32::from(back);
    let mut p = pose;
    let mut history_index = 0;
    loop {
        if remaining <= p.progress_f {
            p.progress_f -= remaining;
            p.sync_discrete_fields();
            return p;
        }

        // Reach the beginning of the current tile, then continue over the
        // previous tile(s). A missing history entry leaves the best pose that
        // can be inferred from the route rather than inventing coordinates.
        remaining -= p.progress_f;
        let Some((prev, idx, from_history)) =
            previous_tile_on_route(v, p.pos, p.path_index, history_index)
        else {
            return p;
        };
        p.pos = prev;
        p.path_index = idx;
        p.progress_f = 255.0;
        if from_history {
            history_index += 1;
        }

        if remaining <= p.progress_f {
            p.progress_f -= remaining;
            p.sync_discrete_fields();
            return p;
        }
        remaining -= p.progress_f;
        p.progress_f = 0.0;

        // The neighbour fallback is only authoritative for one tile. Without
        // persisted history, using it repeatedly would place long chains on a
        // made-up loop of the same adjacent tile.
        if !from_history {
            p.progress_f = 0.0;
            p.sync_discrete_fields();
            return p;
        }
    }
}

fn previous_tile_on_route(
    v: &Vehicle,
    pos: TileCoord,
    path_index: usize,
    history_index: usize,
) -> Option<(TileCoord, usize, bool)> {
    if path_index > 0 {
        return v
            .path
            .get(path_index - 1)
            .map(|&c| (c, path_index - 1, false));
    }
    if matches!(
        v.kind,
        VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
    ) && let Some(&prev) = v.road_tile_history.get(history_index)
        && (prev.x - pos.x).abs() <= 1
        && (prev.y - pos.y).abs() <= 1
    {
        return Some((prev, path_index, true));
    }
    for (dx, dy) in [
        (-1_i32, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-1, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
    ] {
        let prev = TileCoord::new(pos.x - dx, pos.y - dy);
        if movement_target_at(v, prev, path_index) == Some(pos) {
            return Some((prev, path_index, false));
        }
    }
    None
}

/// Extrapola la pose entre ticks de sim. En carretera avanza el frame continuo
/// de la tabla. Aeronaves y barcos con coordenadas físicas mantienen la
/// posición confirmada por su controlador: una ruta lógica no representa
/// su movimiento subtesela. Nunca combinar tesela extrapolada y subtesela
/// física del tick actual.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn extrapolate_vehicle_pose(v: &Vehicle, alpha: f32) -> VehiclePose {
    extrapolate_vehicle_pose_with_map(v, alpha, None)
}

/// Proyección que también conoce el largo de los enlaces entre rampas.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn extrapolate_vehicle_pose_with_map(
    v: &Vehicle,
    alpha: f32,
    map: Option<&crate::Map>,
) -> VehiclePose {
    let mut pose = VehiclePose::from_vehicle(v);
    let alpha = alpha.clamp(0.0, 1.0);
    if alpha <= 0.0
        || !v.running
        || v.kind == VehicleKind::Aircraft
        || (v.kind == VehicleKind::Ship && v.ship_pos_valid)
    {
        return pose;
    }
    if matches!(
        v.kind,
        VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
    ) {
        let entering_bay = crate::road_movement::rvsb::is_bay_road_state(v.road_state)
            && v.road_state & crate::road_movement::rvsb::RVSB_ENTERED_STOP == 0;
        if v.cur_speed > 0 && (v.movement_target().is_some() || entering_bay) {
            pose.road_frame_f += crate::engine::get_advance_speed(v.cur_speed) as f32 * alpha
                / crate::engine::get_advance_distance(v.direction) as f32;
        }
        return pose;
    }
    if v.kind == VehicleKind::Train {
        return extrapolate_train_pose(v, pose, alpha, map);
    }
    let mut step = f32::from(v.progress_step());
    if step <= f32::EPSILON {
        if v.cur_speed == 0 {
            return pose;
        }
        step = 1.0;
    }
    let mut delta = step * alpha;
    if delta <= f32::EPSILON {
        return pose;
    }

    let mut path_index = pose.path_index;

    if pose.depart_turn_f > 0.0 {
        pose.depart_turn_f += delta;
        if pose.depart_turn_f < 255.0 {
            pose.sync_discrete_fields();
            pose.path_index = path_index;
            return pose;
        }
        delta = pose.depart_turn_f - 255.0;
        pose.depart_turn_f = 0.0;
        pose.progress_f = 0.0;
        pose.progress = 0;
    }

    if pose.progress_f >= 255.0 && needs_depart_turnaround_at(v, pose.pos, path_index) {
        pose.depart_turn_f = delta;
        pose.path_index = path_index;
        pose.sync_discrete_fields();
        return pose;
    }

    pose.progress_f += delta;
    while pose.progress_f >= 255.0 {
        pose.progress_f -= 255.0;
        let Some((next, next_index)) = virtual_advance_tile(v, pose.pos, path_index) else {
            pose.progress_f = 255.0;
            break;
        };
        pose.pos = next;
        path_index = next_index;
    }

    pose.path_index = path_index;
    pose.sync_discrete_fields();
    pose
}

/// Progreso sub-tesela para dibujo (permite extrapolación visual entre ticks de sim).
#[must_use]
pub fn vehicle_render_progress(v: &Vehicle, tick_alpha: f32) -> u8 {
    extrapolate_vehicle_pose(v, tick_alpha).progress
}
