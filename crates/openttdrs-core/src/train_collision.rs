//! Choques de trenes (`CheckTrainCollision` / `Train::Crash` simplificado).
//!
//! `OpenTTD` solo choca trenes de la **misma** compañía; depósitos excluidos.
//! El bloqueo preventivo evita la mayoría; `force_proceed` puede forzar solape.

use crate::GameState;
use crate::fleet_index::FleetIndex;
use crate::map::{Map, TileCoord, TileKind};
use crate::news::{NewsReference, NewsType, add_news_item, default_display_for_type};
use crate::sim_events::SimEvent;
use crate::vehicle::{Vehicle, VehicleKind};
use std::collections::HashSet;

/// Par de cabezas de consist que colisionan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrainCollision {
    pub a: u32,
    pub b: u32,
    pub at: TileCoord,
}

/// Inspección puntual que también permite detectar dos frentes superpuestos
/// sin ejecutar previamente la simulación.
#[must_use]
pub fn detect_train_collisions(map: &Map, vehicles: &[Vehicle]) -> Vec<TrainCollision> {
    let mut fleet = FleetIndex::default();
    fleet.rebuild(vehicles);
    detect_collisions(map, vehicles, &fleet, false)
}

/// Usar el píxel físico de vía, sin extrapolación gráfica.
#[allow(clippy::cast_possible_truncation)] // desplazamiento local acotado a una tesela
fn collision_position(map: &Map, v: &Vehicle) -> (i32, i32, i16) {
    let mut pose = crate::VehiclePose::from_vehicle(v);
    // Una curva sólo admite ocho posiciones. Acotar el avance antes de
    // proyectar preserva los dos ejes del carril, incluso si el rumbo del
    // controlador todavía corresponde al tramo recto de entrada.
    let dir = crate::road_movement::vehicle_render_direction_at_with_map(v, pose, Some(map));
    let last = crate::train_movement::rail_pixels_per_tile(dir) - 1;
    pose.progress_f = crate::engine::train_visual_progress_from_pixel(v.rail_pixel.min(last));
    pose.depart_turn_f = 0.0;
    let (x, y) = crate::vehicle_subtile_at_with_map(v, pose, Some(map));
    let z = v
        .z_pos
        .unwrap_or_else(|| crate::map::slope_pixel_z(map, v.pos, x, y));
    (
        v.pos.x * 16 + x.round() as i32,
        v.pos.y * 16 + y.round() as i32,
        z,
    )
}

fn touches(map: &Map, a: &Vehicle, b: &Vehicle) -> bool {
    let (ax, ay, az) = collision_position(map, a);
    let (bx, by, bz) = collision_position(map, b);
    let dx = ax.abs_diff(bx);
    let dy = ay.abs_diff(by);
    if dx > 8 || dy > 8 || az.abs_diff(bz) > 5 {
        return false;
    }
    let distance = (u32::from(a.unit_length).div_ceil(2) + u32::from(b.unit_length).div_ceil(2))
        .saturating_sub(1);
    dx * dx + dy * dy <= distance * distance
}

fn detect_collisions(
    map: &Map,
    vehicles: &[Vehicle],
    fleet: &FleetIndex,
    moving_only: bool,
) -> Vec<TrainCollision> {
    // CheckTrainCollision compara el frente en movimiento con cada unidad
    // ajena cercana. Dos colas o dos vías a distinta altura no son un choque.
    let mut out = Vec::new();
    let mut occupants = ahash::AHashMap::<TileCoord, Vec<&Vehicle>>::new();
    let mut reported_pairs = HashSet::new();
    for v in vehicles.iter().filter(|v| v.kind == VehicleKind::Train) {
        if map.get_kind(v.pos) != Some(TileKind::RailDepot) {
            occupants.entry(v.pos).or_default().push(v);
        }
    }
    for head in vehicles.iter().filter(|v| {
        v.kind == VehicleKind::Train
            && v.is_consist_head()
            && (!moving_only || v.train_moved_this_tick)
    }) {
        if map.get_kind(head.pos) == Some(TileKind::RailDepot) {
            continue;
        }
        for dy in -1..=1 {
            for dx in -1..=1 {
                let pos =
                    TileCoord::new(head.pos.x.saturating_add(dx), head.pos.y.saturating_add(dy));
                let Some(units) = occupants.get(&pos) else {
                    continue;
                };
                for &unit in units {
                    let other = fleet.head_id(unit.id).unwrap_or(unit.id);
                    if other == head.id || unit.owner != head.owner || !touches(map, head, unit) {
                        continue;
                    }
                    let pair = (other.min(head.id), other.max(head.id));
                    if reported_pairs.insert(pair) {
                        out.push(TrainCollision {
                            a: pair.0,
                            b: pair.1,
                            at: head.pos,
                        });
                    }
                }
            }
        }
    }
    out
}

pub fn resolve_train_collisions(state: &mut GameState) {
    let collisions = detect_train_collisions(&state.map, &state.vehicles);
    resolve_collisions(state, &collisions);
}

pub(crate) fn resolve_moving_train_collisions(state: &mut GameState) {
    if !state
        .vehicles
        .iter()
        .any(|v| v.kind == VehicleKind::Train && v.train_moved_this_tick)
    {
        return;
    }
    state.runtime.fleet_index.ensure_current(&state.vehicles);
    let collisions = detect_collisions(
        &state.map,
        &state.vehicles,
        &state.runtime.fleet_index,
        true,
    );
    resolve_collisions(state, &collisions);
}

fn resolve_collisions(state: &mut GameState, collisions: &[TrainCollision]) {
    if collisions.is_empty() {
        return;
    }
    let mut fleet = FleetIndex::default();
    fleet.rebuild(&state.vehicles);
    let mut doomed = HashSet::new();
    for c in collisions {
        let victims: HashSet<u32> = fleet
            .consist(c.a)
            .iter()
            .chain(fleet.consist(c.b))
            .copied()
            .collect();
        doomed.extend(victims.iter().copied());
        state
            .runtime
            .pending_sim_events
            .push(SimEvent::TrainCollision {
                at: c.at,
                vehicle_a: c.a,
                vehicle_b: c.b,
            });
        let victims = u32::try_from(victims.len()).unwrap_or(0);
        let id = state.news.next_id;
        state.news.next_id = state.news.next_id.saturating_add(1);
        let item = crate::news::NewsItem::new(
            id,
            format!("Choque de trenes ({victims} víctimas)"),
            Some(format!(
                "Los trenes #{} y #{} colisionaron en ({}, {}).",
                c.a, c.b, c.at.x, c.at.y
            )),
            NewsType::Accident,
            default_display_for_type(NewsType::Accident),
            state.tick,
            NewsReference::Tile(c.at),
        );
        add_news_item(state, item);
    }
    state.vehicles.retain(|v| !doomed.contains(&v.id));
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{Command, GameState, Vehicle, apply_command};

    #[test]
    fn same_tile_trains_crash_and_emit_news() {
        let mut state = GameState::new(16, 16);
        let pos = TileCoord::new(4, 4);
        apply_command(&mut state, &Command::PlaceRail(pos)).unwrap();
        let mut a = Vehicle::new(1, VehicleKind::Train, pos, pos);
        a.running = true;
        let mut b = Vehicle::new(2, VehicleKind::Train, pos, pos);
        b.running = true;
        state.vehicles.push(a);
        state.vehicles.push(b);

        resolve_train_collisions(&mut state);
        assert!(state.vehicles.is_empty());
        assert!(
            state
                .runtime
                .pending_sim_events
                .drain()
                .iter()
                .any(|e| matches!(e, SimEvent::TrainCollision { .. }))
        );
        assert!(
            state
                .news
                .items
                .iter()
                .any(|n| n.news_type == NewsType::Accident)
        );
    }

    #[test]
    fn parallel_curves_do_not_collide_while_turning_at_a_signal() {
        let mut state = GameState::new(8, 8);
        let a = TileCoord::new(3, 4);
        let b = TileCoord::new(4, 4);
        for (p, bits) in [(a, 0x4c), (b, 0x04)] {
            state.map.set_kind(p, TileKind::Rail).unwrap();
            let mut tile = state.map.get(p).unwrap();
            tile.m5 = bits;
            state.map.set_tile(p, tile).unwrap();
        }
        let mut front = Vehicle::new(2413, VehicleKind::Train, a, TileCoord::new(3, 3));
        front.direction = crate::DIR_SW;
        front.rail_pixel = 14;
        front.path.push_back(front.dest);
        front.rail_tile_history.push_back(TileCoord::new(2, 4));
        let mut waiting = Vehicle::new(486, VehicleKind::Train, b, a);
        waiting.direction = crate::DIR_SE;
        waiting.rail_pixel = 6;
        waiting.path.push_back(a);
        waiting.rail_tile_history.push_back(TileCoord::new(4, 3));
        assert_eq!(collision_position(&state.map, &front).0, 3 * 16 + 7);
        assert!(!touches(&state.map, &front, &waiting));
    }

    #[test]
    fn moving_front_needs_close_xy_and_z_and_actual_motion() {
        let mut state = GameState::new(16, 16);
        let pos = TileCoord::new(4, 4);
        apply_command(&mut state, &Command::PlaceRail(pos)).unwrap();
        let mut a = Vehicle::new(1, VehicleKind::Train, pos, pos);
        let mut b = Vehicle::new(2, VehicleKind::Train, pos, pos);
        a.direction = crate::DIR_SW;
        b.direction = crate::DIR_SW;
        a.z_pos = Some(16);
        b.z_pos = Some(16);
        state.vehicles = vec![a, b];
        resolve_moving_train_collisions(&mut state);
        assert_eq!(state.vehicles.len(), 2);
        state.vehicles[0].train_moved_this_tick = true;
        state.vehicles[1].rail_pixel = 14;
        resolve_moving_train_collisions(&mut state);
        assert_eq!(state.vehicles.len(), 2);
        state.vehicles[1].rail_pixel = 0;
        state.vehicles[1].z_pos = Some(22);
        resolve_moving_train_collisions(&mut state);
        assert_eq!(state.vehicles.len(), 2);
        state.vehicles[1].z_pos = Some(21);
        resolve_moving_train_collisions(&mut state);
        assert!(state.vehicles.is_empty());
    }

    #[test]
    fn different_owners_do_not_crash() {
        let mut state = GameState::new(16, 16);
        state.ensure_rival_transcargo();
        let pos = TileCoord::new(4, 4);
        apply_command(&mut state, &Command::PlaceRail(pos)).unwrap();
        let mut a = Vehicle::new(1, VehicleKind::Train, pos, pos);
        a.running = true;
        let mut b = Vehicle::new(2, VehicleKind::Train, pos, pos);
        b.running = true;
        b.owner = crate::company::CompanyId(1);
        state.vehicles.push(a);
        state.vehicles.push(b);

        resolve_train_collisions(&mut state);
        assert_eq!(state.vehicles.len(), 2);
    }
}
