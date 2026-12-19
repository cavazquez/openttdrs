//! `RoadVehCheckOvertake` — adelantamiento por el carril opuesto.

use crate::map::{Map, TileCoord, TileKind};
use crate::road_movement::rvsb::{RVSB_DRIVE_SIDE, RVSB_IN_ROAD_STOP, RVSB_TRACKDIR_MASK};
use crate::road_movement::traffic::is_road_vehicle_kind;
use crate::vehicle::{DIR_NE, DIR_NW, DIR_SE, DIR_SW, Vehicle, VehicleKind};

/// Timeout de adelantamiento (`roadveh.h` `RV_OVERTAKE_TIMEOUT`).
pub const RV_OVERTAKE_TIMEOUT: u8 = 35;
/// Aceleración original mientras se adelanta (`roadveh_cmd.cpp` `UpdateSpeed`).
pub const ROAD_ACCEL_OVERTAKE: u16 = 512;

/// ¿Trackdir recto (sin curva)?
#[must_use]
pub fn is_straight_road_trackdir(trackdir: u8) -> bool {
    matches!(trackdir & RVSB_TRACKDIR_MASK, 0 | 1 | 8 | 9)
}

/// Intenta iniciar adelantamiento sobre el vehículo `blocker` delante.
///
/// Paridad reducida con `RoadVehCheckOvertake`: mismo rumbo diagonal, recta,
/// sin estación, sin tranvía, carril opuesto libre en la tesela actual y la
/// siguiente; `overtaking = RVSB_DRIVE_SIDE` y timeout 35 (mitad si parado).
pub fn road_veh_check_overtake(
    vehicles: &mut [Vehicle],
    v_idx: usize,
    blocker_idx: usize,
    map: Option<&Map>,
) {
    road_veh_check_overtake_with_catalog(vehicles, v_idx, blocker_idx, map, &[]);
}

/// Variante de [`road_veh_check_overtake`] que consulta el catálogo activo.
pub fn road_veh_check_overtake_with_catalog(
    vehicles: &mut [Vehicle],
    v_idx: usize,
    blocker_idx: usize,
    map: Option<&Map>,
    engine_catalog: &[crate::engine::EngineDef],
) {
    if v_idx == blocker_idx {
        return;
    }
    let Some(v) = vehicles.get(v_idx) else {
        return;
    };
    let v_kind = v.kind;
    let v_pos = v.pos;
    let v_direction = v.direction;
    let v_road_state = v.road_state;
    let v_overtaking = v.overtaking;
    if v_overtaking != 0 || !is_road_vehicle_kind(v_kind) {
        return;
    }
    if v_kind == VehicleKind::Tram {
        return;
    }
    if v_road_state >= RVSB_IN_ROAD_STOP {
        return;
    }
    if !is_straight_road_trackdir(v_road_state) {
        return;
    }
    // Solo diagonales de sprite (`direction & 1` en OpenTTD Direction 0..7).
    if !matches!(v_direction, DIR_NE | DIR_SE | DIR_SW | DIR_NW) {
        return;
    }
    let Some(u) = vehicles.get(blocker_idx) else {
        return;
    };
    let u_direction = u.direction;
    let u_pos = u.pos;
    let u_running = u.running;
    let u_cur_speed = u.cur_speed;
    if v_direction != u_direction {
        return;
    }
    if map.is_some_and(|m| tile_is_station(m, v_pos) || tile_is_station(m, u_pos)) {
        return;
    }
    let v_max = vehicles.get_mut(v_idx).map(|vehicle| {
        let engine = crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, vehicle);
        crate::newgrf_callback::vehicle_max_speed(engine, vehicle)
    });
    let u_max = vehicles.get_mut(blocker_idx).map(|vehicle| {
        let engine = crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, vehicle);
        crate::newgrf_callback::vehicle_max_speed(engine, vehicle)
    });
    let (v_max, u_max) = (v_max.unwrap_or_default(), u_max.unwrap_or_default());
    let u_speed = if u_running && u_cur_speed != 0 {
        u_max
    } else {
        u_cur_speed
    };
    if u_speed >= v_max && u_running && u_cur_speed != 0 {
        return;
    }
    if map.is_some_and(|m| {
        road_blocked_for_overtaking(m, vehicles, v_idx, blocker_idx, v_pos, v_direction)
            || next_tile(v_pos, v_direction).is_some_and(|n| {
                road_blocked_for_overtaking(m, vehicles, v_idx, blocker_idx, n, v_direction)
            })
    }) {
        return;
    }

    let half = u_cur_speed == 0 || !u_running;
    let v = &mut vehicles[v_idx];
    v.overtaking = RVSB_DRIVE_SIDE;
    v.overtaking_ctr = if half { RV_OVERTAKE_TIMEOUT / 2 } else { 0 };
}

/// Avanza / aborta el adelantamiento en curso (`IndividualRoadVehicleController`).
pub fn tick_overtaking(v: &mut Vehicle, map: Option<&Map>) {
    if v.overtaking == 0 {
        return;
    }
    if map.is_some_and(|m| tile_is_station(m, v.pos)) {
        v.overtaking = 0;
        return;
    }
    v.overtaking_ctr = v.overtaking_ctr.saturating_add(1);
    if v.overtaking_ctr >= RV_OVERTAKE_TIMEOUT
        && v.road_state < RVSB_IN_ROAD_STOP
        && is_straight_road_trackdir(v.road_state)
    {
        v.overtaking = 0;
    }
}

/// Índice de tabla `_road_drive_data` con carril opuesto si `overtaking`.
#[must_use]
pub fn drive_state_with_overtake(road_state: u8, overtaking: u8) -> u8 {
    drive_state_with_overtake_and_side(road_state, overtaking, false)
}

/// Como [`drive_state_with_overtake`], aplicando `vehicle.road_side` de `OpenTTD`
/// (`road_side << RVS_DRIVE_SIDE` XOR overtaking).
#[must_use]
pub fn drive_state_with_overtake_and_side(
    road_state: u8,
    overtaking: u8,
    drive_on_right: bool,
) -> u8 {
    let side = if drive_on_right { RVSB_DRIVE_SIDE } else { 0 };
    // DT stops encode EnteredStop inside the ordinary trackdir nibble.
    // Native movement always uses the straight entry direction there.
    let trackdir = if crate::road_movement::rvsb::is_drive_through_road_state(road_state) {
        road_state & crate::road_movement::rvsb::RVSB_ROAD_STOP_TRACKDIR_MASK
    } else {
        road_state & RVSB_TRACKDIR_MASK
    };
    trackdir ^ (overtaking & RVSB_DRIVE_SIDE) ^ side
}

fn tile_is_station(map: &Map, pos: TileCoord) -> bool {
    map.get_kind(pos) == Some(TileKind::Station)
}

fn next_tile(pos: TileCoord, dir: u8) -> Option<TileCoord> {
    match dir {
        DIR_NE => Some(TileCoord::new(pos.x.saturating_sub(1), pos.y)),
        DIR_SE => Some(TileCoord::new(pos.x, pos.y.saturating_add(1))),
        DIR_SW => Some(TileCoord::new(pos.x.saturating_add(1), pos.y)),
        DIR_NW => Some(TileCoord::new(pos.x, pos.y.saturating_sub(1))),
        _ => None,
    }
}

fn road_blocked_for_overtaking(
    map: &Map,
    vehicles: &[Vehicle],
    v_idx: usize,
    blocker_idx: usize,
    tile: TileCoord,
    dir: u8,
) -> bool {
    let Some(t) = map.get(tile) else {
        return true;
    };
    let along_x = matches!(dir, DIR_NE | DIR_SW);
    let junction_or_barrier = if crate::map::is_road_level_crossing(t.mapt, t.m5, t.kind) {
        if (t.m5 & 1 == 0) != along_x {
            return true;
        }
        t.m5 & (1 << 5) != 0
    } else if t.kind == TileKind::Road && t.m5 >> 6 == 0 {
        // GetTileTrackStatus uses 0x100 for DRD 1 (SW/NW only) and 0x1
        // for DRD 2 (NE/SE only), independent of the traffic side.
        let straight = if along_x { 0x0a } else { 0x05 };
        let forbidden = if matches!(dir, DIR_NE | DIR_SE) { 1 } else { 2 };
        if t.m5 & straight != straight || crate::disallowed_road_directions(t.m5) & forbidden != 0 {
            return true;
        }
        t.m5 & 0x0f != straight
    } else {
        return true;
    };
    // The exception belongs to the tile AFTER the junction, even when
    // the junction itself is the second tile inspected by the caller.
    if junction_or_barrier
        && !next_tile(tile, dir)
            .and_then(|c| map.get(c))
            .is_some_and(|next| {
                next.kind == TileKind::Road
                    && next.m5 >> 6 == 0
                    && crate::disallowed_road_directions(next.m5) != 0
            })
    {
        return true;
    }
    // Otros vehículos en la tesela (salvo nosotros y el adelantado).
    vehicles.iter().enumerate().any(|(i, other)| {
        i != v_idx && i != blocker_idx && is_road_vehicle_kind(other.kind) && other.pos == tile
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    #[test]
    fn entered_drive_through_stop_keeps_the_native_straight_exit() {
        use crate::road_movement::{drive_data::road_drive_entry, rvsb};
        for direction in [0, 1, 8, 9] {
            for right in [false, true] {
                for overtaking in [0, rvsb::RVSB_DRIVE_SIDE] {
                    let state = rvsb::RVSB_IN_DT_ROAD_STOP | direction | rvsb::RVSB_ENTERED_STOP;
                    let expected = direction ^ overtaking ^ if right { 16 } else { 0 };
                    let lookup =
                        super::drive_state_with_overtake_and_side(state, overtaking, right);
                    assert_eq!(lookup, expected);
                    for frame in 12..=15 {
                        assert_eq!(
                            road_drive_entry(lookup, frame),
                            road_drive_entry(expected, frame)
                        );
                        assert!(road_drive_entry(lookup, frame).is_some());
                    }
                }
            }
        }
    }
    use super::*;
    use crate::vehicle::{DIR_SW, VehicleKind};
    use std::collections::VecDeque;

    fn bus_at(id: u32, x: i32, speed: u16) -> Vehicle {
        let mut v = Vehicle::new(
            id,
            VehicleKind::Bus,
            TileCoord::new(x, 0),
            TileCoord::new(x + 5, 0),
        );
        v.direction = DIR_SW;
        v.road_state = 8;
        v.cur_speed = speed;
        v.running = true;
        v.path = VecDeque::from([TileCoord::new(x + 1, 0)]);
        v
    }

    #[test]
    fn starts_overtake_on_slower_leader() {
        // Con AM_ORIGINAL OpenTTD compara max_speed: mismo motor no adelanta
        // si el líder se mueve. Solo si está parado (o más lento de techo).
        let mut vehicles = vec![bus_at(1, 0, 40), bus_at(2, 1, 0)];
        vehicles[1].running = false;
        road_veh_check_overtake(&mut vehicles, 0, 1, None);
        assert_eq!(vehicles[0].overtaking, RVSB_DRIVE_SIDE);
    }

    #[test]
    fn same_max_speed_moving_leader_blocks_overtake() {
        let mut vehicles = vec![bus_at(1, 0, 40), bus_at(2, 1, 5)];
        road_veh_check_overtake(&mut vehicles, 0, 1, None);
        assert_eq!(vehicles[0].overtaking, 0);
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn catalog_variant_compares_newgrf_speed_limits() {
        let mut faster = crate::engine::engine_by_id(crate::engine::ENGINE_BUS_MPS)
            .unwrap()
            .clone();
        faster.id = crate::engine::NEWGRF_ENGINE_ID_BASE;
        faster.max_speed = 100;
        let mut slower = faster.clone();
        slower.id = crate::engine::NEWGRF_ENGINE_ID_BASE + 1;
        slower.max_speed = 90;
        let catalog = vec![faster, slower];
        let mut vehicles = vec![bus_at(1, 0, 40), bus_at(2, 1, 5)];
        vehicles[0].engine_id = Some(crate::engine::NEWGRF_ENGINE_ID_BASE);
        vehicles[1].engine_id = Some(crate::engine::NEWGRF_ENGINE_ID_BASE + 1);

        road_veh_check_overtake_with_catalog(&mut vehicles, 0, 1, None, &catalog);
        assert_eq!(vehicles[0].overtaking, RVSB_DRIVE_SIDE);
    }

    #[test]
    fn trucks_only_pass_a_junction_with_a_one_way_exit() {
        let mut faster = crate::engine::engine_by_id(crate::engine::ENGINE_TRUCK_MPS)
            .unwrap()
            .clone();
        faster.id = crate::engine::NEWGRF_ENGINE_ID_BASE;
        faster.max_speed = 100;
        let mut slower = faster.clone();
        slower.id += 1;
        slower.max_speed = 90;
        let catalog = [faster, slower];
        let trucks = [bus_at(1, 0, 40), bus_at(2, 1, 30)];
        let cases = include_str!("../../tests/fixtures/parity/overtake_16_0.tsv");
        for row in cases.lines().skip(1) {
            let [here, ahead, exit, expected]: [u8; 4] = row
                .split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let mut map = Map::new_flat(4, 3, 0);
            for (x, m5) in (0..).zip([here, ahead, exit]) {
                let pos = TileCoord::new(x, 1);
                map.set_kind(pos, TileKind::Road).unwrap();
                map.set_mapt_m5(pos, 0x20, m5).unwrap();
            }
            let mut vehicles = trucks.clone();
            for (truck, engine) in vehicles.iter_mut().zip(&catalog) {
                truck.kind = VehicleKind::Truck;
                truck.pos.y = 1;
                truck.engine_id = Some(engine.id);
            }
            road_veh_check_overtake_with_catalog(&mut vehicles, 0, 1, Some(&map), &catalog);
            assert_eq!(vehicles[0].overtaking, expected, "{row}");
            assert_eq!(vehicles[0].overtaking_ctr, 0);
        }
    }

    #[test]
    fn half_timeout_when_leader_stopped() {
        let mut vehicles = vec![bus_at(1, 0, 40), bus_at(2, 1, 0)];
        vehicles[1].running = false;
        road_veh_check_overtake(&mut vehicles, 0, 1, None);
        assert_eq!(vehicles[0].overtaking_ctr, RV_OVERTAKE_TIMEOUT / 2);
    }

    #[test]
    fn timeout_clears_overtaking_on_straight() {
        let mut v = bus_at(1, 0, 40);
        v.overtaking = RVSB_DRIVE_SIDE;
        v.overtaking_ctr = RV_OVERTAKE_TIMEOUT - 1;
        tick_overtaking(&mut v, None);
        assert_eq!(v.overtaking, 0);
        assert_eq!(v.overtaking_ctr, RV_OVERTAKE_TIMEOUT);
    }
}
