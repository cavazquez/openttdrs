//! Funciones de rendering: dirección y posición sub-tesela para sprites.

use super::bay::{
    bay_direction_at_frame_side, bay_drive_entry_side, bay_render_direction, bay_subtile,
    bay_subtile_at_frame_side, direction_from_subtile_delta, parked_inside_bay,
};
use super::curves::{
    depart_u_turn_curve, sample_curve, straight_subtile, train_straight_subtile, turn_curve,
};
use super::depot::{road_depot_direction, road_depot_subtile};
use super::drive_data::road_drive_entry;
use super::overtake::drive_state_with_overtake_and_side;
use super::pose::{VehiclePose, movement_target_at};
use super::rvsb::is_bay_road_state;
use crate::depot::rail_depot_mouth_dir;
use crate::map::{Map, TileKind};
use crate::refit::vehicle_in_depot;
use crate::train_movement::{
    diag_dir_side, train_depot_facing, train_depot_subtile, train_render_dir_on_track,
    train_subtile_on_track,
};
use crate::vehicle::{
    Vehicle, VehicleDirection, VehicleKind, direction_for_path_step, direction_from_tile_step,
};

/// Sub-tesela `OpenTTD` para dibujo (recto, curva de giro o media vuelta en parada).
#[must_use]
pub fn vehicle_subtile(v: &Vehicle) -> (f32, f32) {
    vehicle_subtile_at(v, VehiclePose::from_vehicle(v))
}

/// Como [`vehicle_subtile`] con progreso explícito (p. ej. interpolación de render).
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn vehicle_subtile_with_progress(v: &Vehicle, progress: u8) -> (f32, f32) {
    let mut pose = VehiclePose::from_vehicle(v);
    pose.progress = progress;
    pose.progress_f = f32::from(progress);
    pose.road_frame_f = f32::from(v.frame)
        + f32::from(progress) / crate::engine::get_advance_distance(v.direction) as f32;
    vehicle_subtile_at(v, pose)
}

/// Sub-tesela para una pose concreta (sim actual o extrapolada).
#[must_use]
pub fn vehicle_subtile_at(v: &Vehicle, pose: VehiclePose) -> (f32, f32) {
    vehicle_subtile_at_with_map(v, pose, None)
}

/// Como [`vehicle_subtile_at`] con mapa para depósito y entrada a vía.
#[must_use]
pub fn vehicle_subtile_at_with_map(
    v: &Vehicle,
    pose: VehiclePose,
    map: Option<&Map>,
) -> (f32, f32) {
    if v.kind == VehicleKind::Aircraft && v.airport_subpos_valid {
        return (
            f32::from(u8::try_from(v.airport_sub_x.rem_euclid(16)).unwrap_or(0)),
            f32::from(u8::try_from(v.airport_sub_y.rem_euclid(16)).unwrap_or(0)),
        );
    }
    if v.kind == VehicleKind::Ship && v.ship_pos_valid {
        return (
            f32::from(u8::try_from(v.ship_x.rem_euclid(16)).unwrap_or(0)),
            f32::from(u8::try_from(v.ship_y.rem_euclid(16)).unwrap_or(0)),
        );
    }
    if matches!(v.kind, VehicleKind::Train) {
        return train_subtile_with_map(v, pose, map);
    }
    if let Some(subtile) = road_depot_subtile(v.road_depot_phase) {
        return subtile;
    }
    if parked_inside_bay(v, pose.pos)
        && !is_bay_road_state(v.road_state)
        && let Some(subtile) = bay_subtile(v, pose)
    {
        return subtile;
    }
    if is_road_kind(v.kind)
        && let Some(subtile) = road_frame_subtile(v, pose.road_frame_f, pose.drive_on_right)
    {
        return subtile;
    }
    if pose.depart_turn_f > 0.0
        && let Some(curve) = depart_u_turn_curve(v.direction)
    {
        return sample_curve(curve, pose.depart_turn_f);
    }
    if pose.progress_f >= 255.0
        && movement_target_at(v, pose.pos, pose.path_index).is_none()
        && pose.pos == v.dest
    {
        return straight_subtile(v.direction, 255.0);
    }
    if let Some((entry, exit)) = road_turn_entry_exit_at(v, pose.pos, pose.path_index)
        && let Some(curve) = turn_curve(entry, exit)
    {
        return sample_curve(curve, pose.progress_f);
    }
    let dir = if pose.progress_f >= 255.0
        && movement_target_at(v, pose.pos, pose.path_index).is_some()
        && needs_depart_turnaround_at(v, pose.pos, pose.path_index)
    {
        v.direction
    } else {
        movement_direction_at(v, pose.pos, pose.path_index)
    };
    straight_subtile(dir, pose.progress_f)
}

#[must_use]
pub fn train_subtile_direction(v: &Vehicle) -> VehicleDirection {
    if v.movement_target().is_some() && (v.rail_pixel > 0 || v.cur_speed > 0 || v.progress > 0) {
        return v.movement_direction();
    }
    v.direction
}

fn train_rail_subtile(map: &Map, v: &Vehicle, pose: VehiclePose) -> (f32, f32) {
    let (enter, track) = train_route_on_tile(map, v, pose);
    let progress = pose.movement_progress_f();
    if let Some(track) = track
        && let Some(sub) = train_subtile_on_track(enter, track, progress)
    {
        return sub;
    }
    train_straight_subtile(enter, progress)
}

fn train_render_direction_with_map(map: &Map, v: &Vehicle, pose: VehiclePose) -> VehicleDirection {
    let (enter, track) = train_route_on_tile(map, v, pose);
    let progress = pose.movement_progress_f();
    if let Some(track) = track
        && let Some(dir) = train_render_dir_on_track(enter, track, progress)
    {
        return dir;
    }
    enter
}

/// Dirección de entrada y `TrackBit` exactos de la ruta para la pose dibujada.
///
/// La selección anterior miraba todos los bits del empalme y priorizaba una
/// recta aunque YAPF hubiese elegido una curva. Aquí se reconstruyen los dos
/// lados desde `anterior → actual → siguiente`; para followers, el controlador
/// conserva esos rumbos en `direction`/`curve_prev_direction`.
pub(crate) fn train_route_on_tile(
    map: &Map,
    v: &Vehicle,
    pose: VehiclePose,
) -> (VehicleDirection, Option<u8>) {
    let (enter, outbound) = pose.train_route.unwrap_or_else(|| {
        if v.train_driving_backwards() {
            return (v.direction, v.curve_prev_direction);
        }
        let previous = train_previous_tile_at(v, pose);
        let next = movement_target_at(v, pose.pos, pose.path_index);
        let enter = previous.map_or(v.direction, |prev| {
            direction_for_path_step(prev, pose.pos, next, v.direction)
        });
        let outbound = next.map_or_else(
            || {
                if v.prev_unit.is_some() {
                    v.curve_prev_direction
                } else {
                    enter
                }
            },
            |next| {
                direction_for_path_step(
                    pose.pos,
                    next,
                    v.path.get(pose.path_index + 1).copied(),
                    enter,
                )
            },
        );
        (enter, outbound)
    });

    let Some(tile) = map.get(pose.pos) else {
        return (enter, None);
    };
    if tile.kind == TileKind::RailDepot
        && let Some(mouth) = rail_depot_mouth_dir(map, pose.pos)
        && train_entering_depot(v, pose, mouth)
    {
        return (v.direction, Some(v.train_track));
    }
    if matches!(tile.kind, TileKind::RailBridge | TileKind::RailTunnel) {
        let heading = pose.train_route.map_or(v.direction, |route| route.0);
        let heading = if heading & 1 != 0 { heading } else { enter };
        return (heading, Some(if heading & 2 == 0 { 1 } else { 2 }));
    }
    if tile.kind != TileKind::Rail {
        return (enter, None);
    }
    let track_bits = tile.m5 & 0x3F;
    // Antes del primer paso de una partida cargada puede faltar el camino.
    // El rumbo cardinal de VEHS ya es el de la pieza, no un lado de entrada.
    if pose.train_route.is_none()
        && pose.pos == v.pos
        && v.path.is_empty()
        && v.direction & 1 == 0
        && track_bits & v.train_track != 0
        && let Some(entry) =
            crate::train_movement::entry_for_train_heading(v.train_track, v.direction)
    {
        return (entry, Some(v.train_track));
    }
    let entry_side = crate::map::opposite_diag_dir(diag_dir_side(enter));
    let exit_side = diag_dir_side(outbound);
    let route_track = crate::map::rail_bit_for_sides(entry_side, exit_side);
    if route_track != 0 && track_bits & route_track != 0 {
        return (enter, Some(route_track));
    }

    if let Some(step) = v.reserved_steps.iter().find(|step| {
        step.tile == pose.pos
            && track_bits & step.track != 0
            && crate::map::rail_bits_touching_side(entry_side) & step.track != 0
    }) {
        return (enter, Some(step.track));
    }
    let track = crate::train_movement::track_bit_touching_side(entry_side, track_bits);
    if let Some(bit) = track
        && (enter & 1 == 0 || train_render_dir_on_track(enter, bit, 0.0).is_none())
        && let Some((a, b)) = crate::train_movement::rail_track_sides(bit)
    {
        // Historial incompleto: si sólo hay una pieza, usar el lado que
        // conecta con la salida conocida, incluso en las vías paralelas.
        let entry = if a == exit_side { b } else { a };
        return (crate::map::opposite_diag_dir(entry) * 2 + 1, track);
    }
    (enter, track)
}

fn train_previous_tile_at(v: &Vehicle, pose: VehiclePose) -> Option<crate::map::TileCoord> {
    match pose.path_index {
        0 if pose.pos == v.pos => v.rail_tile_history.front().copied(),
        0 => None,
        1 => Some(v.pos),
        n => v.path.get(n - 2).copied(),
    }
}

// A follower can already be on the depot tile while still occupying
// ordinary track in VEHS. It keeps facing into the mouth until stored.
fn train_entering_depot(v: &Vehicle, pose: VehiclePose, mouth: u8) -> bool {
    v.prev_unit.is_some()
        && pose.pos == v.pos
        && v.depot_leave_cleared
        && matches!(v.train_track, 1 | 2)
        && v.direction == crate::vehicle::reverse_direction(train_depot_facing(mouth))
}

fn train_subtile_with_map(v: &Vehicle, pose: VehiclePose, map: Option<&Map>) -> (f32, f32) {
    if let Some(map) = map
        && vehicle_in_depot(map, pose.pos)
        && let Some(mouth) = rail_depot_mouth_dir(map, pose.pos)
    {
        if train_entering_depot(v, pose, mouth)
            && let Some(sub) =
                train_subtile_on_track(v.direction, v.train_track, pose.movement_progress_f())
        {
            return sub;
        }
        return train_depot_subtile(mouth, pose.movement_progress_f());
    }
    if let Some(map) = map {
        return train_rail_subtile(map, v, pose);
    }
    train_straight_subtile(train_subtile_direction(v), pose.movement_progress_f())
}

/// Dirección de sprite con progreso de render (giros suaves entre ticks).
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn vehicle_render_direction(v: &Vehicle, progress: u8) -> VehicleDirection {
    let mut pose = VehiclePose::from_vehicle(v);
    pose.progress = progress;
    pose.progress_f = f32::from(progress);
    pose.road_frame_f = f32::from(v.frame)
        + f32::from(progress) / crate::engine::get_advance_distance(v.direction) as f32;
    vehicle_render_direction_at(v, pose)
}

/// Dirección de sprite para una pose concreta.
#[must_use]
pub fn vehicle_render_direction_at(v: &Vehicle, pose: VehiclePose) -> VehicleDirection {
    vehicle_render_direction_at_with_map(v, pose, None)
}

/// Dirección que debe recibir `GetCustomVehicleSprite` para una unidad.
///
/// `CBID_VEHICLE_ARTIC_ENGINE` no cambia la cinemática de la pieza: cuando
/// devuelve el bit de espejo, `OpenTTD` materializa
/// `CUSTOM_VEHICLE_SPRITENUM_REVERSED` y consulta el grupo de sprites con la
/// dirección invertida. Mantener este paso separado de
/// [`vehicle_render_direction_at`] evita invertir también el movimiento físico.
#[must_use]
pub fn vehicle_sprite_direction_at(v: &Vehicle, pose: VehiclePose) -> VehicleDirection {
    vehicle_sprite_direction_at_with_map(v, pose, None)
}

/// Como [`vehicle_sprite_direction_at`] conservando la consulta de geometría
/// ferroviaria/de depósito que requiere el mapa.
#[must_use]
pub fn vehicle_sprite_direction_at_with_map(
    v: &Vehicle,
    pose: VehiclePose,
    map: Option<&Map>,
) -> VehicleDirection {
    let direction = vehicle_render_direction_at_with_map(v, pose, map);
    if v.newgrf_mirrored {
        crate::vehicle::reverse_direction(direction)
    } else {
        direction
    }
}

/// Como [`vehicle_render_direction_at`] con mapa (orientación en depósito).
#[must_use]
pub fn vehicle_render_direction_at_with_map(
    v: &Vehicle,
    pose: VehiclePose,
    map: Option<&Map>,
) -> VehicleDirection {
    // Tanto la FTA como el vuelo libre mantienen el rumbo físico. Al salir
    // del aeropuerto queda un `path` de teselas que no describe los giros:
    // usarlo aquí hace que el sprite mire a otro lado durante el crucero.
    // OpenTTD entrega v->direction a GetImage también fuera del aeropuerto.
    if v.kind == VehicleKind::Aircraft {
        return v.direction;
    }
    if v.kind == VehicleKind::Ship {
        // `ShipController` rota el sprite en `ship_rotation` mientras
        // `direction` ya apunta al siguiente tramo navegable.
        // GetImage keeps an asymmetric sprite facing the same way when
        // the opposite bow takes over, independently of track direction.
        let rotation = v.ship_rotation & 7;
        return if v.ship_flags & crate::ship_movement::SHIP_SECOND_END_FACING_FORWARD != 0 {
            crate::vehicle::reverse_direction(rotation)
        } else {
            rotation
        };
    }
    if matches!(v.kind, VehicleKind::Train)
        && let Some(map) = map
        && vehicle_in_depot(map, pose.pos)
        && let Some(mouth) = rail_depot_mouth_dir(map, pose.pos)
    {
        return if train_entering_depot(v, pose, mouth) {
            v.direction
        } else {
            train_depot_facing(mouth)
        };
    }
    if let Some(direction) = road_depot_direction(v.road_depot_phase) {
        return direction;
    }
    if matches!(v.kind, VehicleKind::Train) {
        if let Some(map) = map {
            return train_render_direction_with_map(map, v, pose);
        }
        return train_subtile_direction(v);
    }
    if parked_inside_bay(v, pose.pos)
        && !is_bay_road_state(v.road_state)
        && pose.depart_turn_f <= 0.0
        && pose.progress_f < 255.0
        && let Some(dir) = bay_render_direction(v, pose)
    {
        return dir;
    }
    if is_road_kind(v.kind)
        && let Some(direction) = road_frame_direction(v, pose.road_frame_f, pose.drive_on_right)
    {
        return direction;
    }
    if pose.depart_turn_f > 0.0 {
        let outbound = movement_target_at(v, pose.pos, pose.path_index)
            .map_or(v.direction, |next| direction_from_tile_step(pose.pos, next));
        if pose.depart_turn_f < 128.0 {
            return v.direction;
        }
        return turn_cardinal_for_render(v.direction, outbound);
    }
    let Some(next) = movement_target_at(v, pose.pos, pose.path_index) else {
        return v.direction;
    };
    let entry = direction_from_tile_step(pose.pos, next);
    if pose.progress_f < 128.0 {
        return entry;
    }
    if let Some(after) = v.path.get(pose.path_index + 1) {
        let exit = direction_from_tile_step(next, *after);
        if exit != entry {
            return turn_cardinal_for_render(entry, exit);
        }
    }
    entry
}

#[must_use]
const fn is_road_kind(kind: VehicleKind) -> bool {
    matches!(
        kind,
        VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
    )
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn road_frame_subtile(v: &Vehicle, frame_f: f32, drive_on_right: bool) -> Option<(f32, f32)> {
    let bay = is_bay_road_state(v.road_state);
    let state = if bay {
        v.road_state
    } else {
        drive_state_with_overtake_and_side(v.road_state, v.overtaking, drive_on_right) & 0x1F
    };
    if let Some((position, _)) = road_table_render_sample(v, state, frame_f, drive_on_right) {
        return Some(position);
    }
    if bay {
        return bay_subtile_at_frame_side(v.road_state, frame_f, drive_on_right);
    }
    let frame_f = frame_f.max(0.0);
    let index = frame_f.floor().min(f32::from(u8::MAX)) as u8;
    let a = normal_road_point(state, index).or_else(|| {
        index
            .checked_sub(1)
            .and_then(|i| normal_road_point(state, i))
    })?;
    let b = index
        .checked_add(1)
        .and_then(|i| normal_road_point(state, i))
        .unwrap_or(a);
    let t = frame_f.fract();
    Some((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn road_frame_direction(
    v: &Vehicle,
    frame_f: f32,
    drive_on_right: bool,
) -> Option<VehicleDirection> {
    let bay = is_bay_road_state(v.road_state);
    let state = if bay {
        v.road_state
    } else {
        drive_state_with_overtake_and_side(v.road_state, v.overtaking, drive_on_right) & 0x1F
    };
    if let Some((_, direction)) = road_table_render_sample(v, state, frame_f, drive_on_right) {
        return Some(direction);
    }
    if bay {
        return bay_direction_at_frame_side(v.road_state, frame_f, drive_on_right);
    }
    let index = frame_f.floor().clamp(0.0, f32::from(u8::MAX)) as u8;
    let here = normal_road_point(state, index)?;
    if let Some(next) = index
        .checked_add(1)
        .and_then(|i| normal_road_point(state, i))
        && let Some(direction) = direction_from_subtile_delta(next.0 - here.0, next.1 - here.1)
    {
        return Some(direction);
    }
    let previous = index
        .checked_sub(1)
        .and_then(|i| normal_road_point(state, i))?;
    direction_from_subtile_delta(here.0 - previous.0, here.1 - previous.1)
}

/// Predict road/bay table movement from the authoritative heading. A turn
/// consumes one controller step while keeping its position/frame unchanged;
/// its new heading also changes the cost of the following step.
#[allow(clippy::cast_precision_loss)]
fn road_table_render_sample(
    v: &Vehicle,
    state: u8,
    frame_f: f32,
    drive_on_right: bool,
) -> Option<((f32, f32), VehicleDirection)> {
    if !v.road_pos_valid || (!is_bay_road_state(state) && state & 7 >= 6) {
        return None;
    }
    let mut frame = v.frame;
    let mut position = road_table_point(state, frame, drive_on_right)?;
    let mut direction = v.direction;
    let mut budget = (frame_f - f32::from(frame)).max(0.0)
        * crate::engine::get_advance_distance(direction) as f32;
    // Adding a normalized budget to a large table frame loses a few low
    // bits. Keep exact controller boundaries within that representation error.
    let budget_error = frame_f.abs().max(1.0)
        * f32::EPSILON
        * crate::engine::get_advance_distance(direction) as f32;
    loop {
        let Some(next) = frame
            .checked_add(1)
            .and_then(|index| road_table_point(state, index, drive_on_right))
        else {
            return Some((position, direction));
        };
        #[allow(clippy::cast_possible_truncation)]
        let new_direction = super::controller::road_sliding_direction_from_position(
            direction,
            position.0 as i32,
            position.1 as i32,
            next.0 as i32,
            next.1 as i32,
        );
        let cost = crate::engine::get_advance_distance(direction) as f32;
        if budget + budget_error < cost {
            if new_direction == direction {
                let fraction = budget / cost;
                position = (
                    position.0 + (next.0 - position.0) * fraction,
                    position.1 + (next.1 - position.1) * fraction,
                );
            }
            return Some((position, direction));
        }
        budget = (budget - cost).max(0.0);
        if new_direction == direction {
            frame = frame.saturating_add(1);
            position = next;
        } else {
            direction = new_direction;
        }
    }
}

fn road_table_point(state: u8, frame: u8, drive_on_right: bool) -> Option<(f32, f32)> {
    if !is_bay_road_state(state) {
        return normal_road_point(state, frame);
    }
    let entry = bay_drive_entry_side(state, frame, drive_on_right)?;
    if entry.is_next_tile() || entry.is_turned() {
        return None;
    }
    Some((f32::from(entry.x), f32::from(entry.y)))
}

fn normal_road_point(state: u8, frame: u8) -> Option<(f32, f32)> {
    let entry = road_drive_entry(state, frame)?;
    if entry.is_next_tile() || entry.is_turned() {
        return None;
    }
    Some((f32::from(entry.x), f32::from(entry.y)))
}

#[must_use]
const fn turn_cardinal_for_render(
    entry: VehicleDirection,
    exit: VehicleDirection,
) -> VehicleDirection {
    use crate::vehicle::{
        DIR_E, DIR_N, DIR_NE, DIR_NW, DIR_S, DIR_SE, DIR_SW, DIR_W, reverse_direction,
    };
    match (entry, exit) {
        (DIR_NE, DIR_SE) | (DIR_SE, DIR_NE) => DIR_E,
        (DIR_SE, DIR_SW) | (DIR_SW, DIR_SE) => DIR_S,
        (DIR_SW, DIR_NW) | (DIR_NW, DIR_SW) => DIR_W,
        (DIR_NW, DIR_NE) | (DIR_NE, DIR_NW) => DIR_N,
        _ if exit == reverse_direction(entry) => entry,
        _ => entry,
    }
}

fn movement_direction_at(
    v: &Vehicle,
    pos: crate::map::TileCoord,
    path_index: usize,
) -> VehicleDirection {
    let Some(next) = movement_target_at(v, pos, path_index) else {
        return v.direction;
    };
    direction_from_tile_step(pos, next)
}

fn road_turn_entry_exit_at(
    v: &Vehicle,
    pos: crate::map::TileCoord,
    path_index: usize,
) -> Option<(VehicleDirection, VehicleDirection)> {
    if !v.running {
        return None;
    }
    let next = movement_target_at(v, pos, path_index)?;
    let after = v.path.get(path_index + 1).copied()?;
    let entry = direction_from_tile_step(pos, next);
    let exit = direction_from_tile_step(next, after);
    if entry == exit || entry & 1 == 0 || exit & 1 == 0 {
        return None;
    }
    Some((entry, exit))
}

fn needs_depart_turnaround_at(v: &Vehicle, pos: crate::map::TileCoord, path_index: usize) -> bool {
    use crate::vehicle::reverse_direction;
    if v.kind == VehicleKind::Train {
        return false;
    }
    let Some(next) = movement_target_at(v, pos, path_index) else {
        return false;
    };
    let outbound = direction_from_tile_step(pos, next);
    outbound == reverse_direction(v.direction)
}

/// Giro de 90° en la tesela actual (`entry` → `exit` en el camino).
#[must_use]
pub fn road_turn_entry_exit(v: &Vehicle) -> Option<(VehicleDirection, VehicleDirection)> {
    if !v.running {
        return None;
    }
    let next = v.movement_target()?;
    let after = v.path.get(1).copied()?;
    let entry = direction_from_tile_step(v.pos, next);
    let exit = direction_from_tile_step(next, after);
    if entry == exit || entry & 1 == 0 || exit & 1 == 0 {
        return None;
    }
    turn_curve(entry, exit).map(|_| (entry, exit))
}
