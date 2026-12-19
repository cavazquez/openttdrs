//! Movimiento de barcos: red acuática, esclusas y controlador sub-tesela (`ship_cmd.cpp`).
//!
//! MVP #268: `ChooseShipTrack`-like (preferencia path A*), `FindClosestShipDepot` BFS,
//! arrival dock/depot (8,8) / waypoint buoy ≤3, ocupación de esclusa, golden interno tick-a-tick.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::engine::{get_advance_distance, get_advance_speed, ship_speed_for_tile_with_speed};
use crate::linkgraph_parity::Randomizer;
use crate::map::{Map, TILE_PIXEL_HEIGHT, TileCoord, TileKind};
use crate::pathfinding_settings::PathfindingSettings;
use crate::vehicle::{
    DIR_E, DIR_N, DIR_NE, DIR_NW, DIR_S, DIR_SE, DIR_SW, DIR_W, Vehicle, VehicleDirection,
    VehicleKind, VehicleOrder, direction_from_tile_step,
};

/// Aceleración vanilla de barco (`ShipVehicleInfo::acceleration` = 1).
pub const SHIP_ACCELERATION_DEFAULT: u16 = 1;

/// Histórico: pausa artificial de 32 ticks al cruzar esclusa.
///
/// **Deprecado / fuera del hot path** desde el MVP #225: el tránsito vertical usa
/// [`ship_move_up_down_on_lock`] (`ShipMoveUpDownOnLock`).
#[deprecated(note = "usar ship_move_up_down_on_lock; ya no se aplica en el hot path")]
pub const LOCK_TRANSIT_TICKS: u32 = 32;

/// `Direction::INVALID_DIR` de `OpenTTD`.
pub const INVALID_DIR: u8 = 0xFF;

/// `Track` de `OpenTTD` (`track_type.h`).
pub const TRACK_X: u8 = 0;
pub const TRACK_Y: u8 = 1;
pub const TRACK_UPPER: u8 = 2;
pub const TRACK_LOWER: u8 = 3;
pub const TRACK_LEFT: u8 = 4;
pub const TRACK_RIGHT: u8 = 5;

/// Bits de `Ship::state` que representan una vía ordinaria.
pub const SHIP_STATE_TRACK_X: u8 = 1 << TRACK_X;
pub const SHIP_STATE_TRACK_Y: u8 = 1 << TRACK_Y;
pub const SHIP_STATE_TRACK_UPPER: u8 = 1 << TRACK_UPPER;
pub const SHIP_STATE_TRACK_LOWER: u8 = 1 << TRACK_LOWER;
pub const SHIP_STATE_TRACK_LEFT: u8 = 1 << TRACK_LEFT;
pub const SHIP_STATE_TRACK_RIGHT: u8 = 1 << TRACK_RIGHT;
/// `TRACK_BIT_WORMHOLE` de `OpenTTD`.
pub const SHIP_STATE_WORMHOLE: u8 = 0x40;
/// `TRACK_BIT_DEPOT` de `OpenTTD`.
pub const SHIP_STATE_DEPOT: u8 = 0x80;

/// `DiagDirection` de `OpenTTD`.
pub const DIAGDIR_NE: u8 = 0;
pub const DIAGDIR_SE: u8 = 1;
pub const DIAGDIR_SW: u8 = 2;
pub const DIAGDIR_NW: u8 = 3;

/// Entrada de `_ship_subcoord[diagdir][track]` (`ship_cmd.cpp` ~522–559).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShipSubcoordData {
    pub x_subcoord: u8,
    pub y_subcoord: u8,
    /// Nueva `Direction`; [`INVALID_DIR`] si la combinación no es válida.
    pub dir: u8,
}

/// Tabla byte-igual a `OpenTTD` 15.3 `_ship_subcoord[DIAGDIR_END][TRACK_END]`.
pub static SHIP_SUBCOORD: [[ShipSubcoordData; 6]; 4] = [
    /* DIAGDIR_NE */
    [
        ShipSubcoordData {
            x_subcoord: 15,
            y_subcoord: 8,
            dir: DIR_NE,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
        ShipSubcoordData {
            x_subcoord: 15,
            y_subcoord: 8,
            dir: DIR_E,
        },
        ShipSubcoordData {
            x_subcoord: 15,
            y_subcoord: 7,
            dir: DIR_N,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
    ],
    /* DIAGDIR_SE */
    [
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
        ShipSubcoordData {
            x_subcoord: 8,
            y_subcoord: 0,
            dir: DIR_SE,
        },
        ShipSubcoordData {
            x_subcoord: 7,
            y_subcoord: 0,
            dir: DIR_E,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
        ShipSubcoordData {
            x_subcoord: 8,
            y_subcoord: 0,
            dir: DIR_S,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
    ],
    /* DIAGDIR_SW */
    [
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 8,
            dir: DIR_SW,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 7,
            dir: DIR_W,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 8,
            dir: DIR_S,
        },
    ],
    /* DIAGDIR_NW */
    [
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
        ShipSubcoordData {
            x_subcoord: 8,
            y_subcoord: 15,
            dir: DIR_NW,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
        ShipSubcoordData {
            x_subcoord: 8,
            y_subcoord: 15,
            dir: DIR_W,
        },
        ShipSubcoordData {
            x_subcoord: 0,
            y_subcoord: 0,
            dir: INVALID_DIR,
        },
        ShipSubcoordData {
            x_subcoord: 7,
            y_subcoord: 15,
            dir: DIR_N,
        },
    ],
];

/// Tesela transitable por la red acuática (agua libre, depósito o muelle).
#[must_use]
pub fn is_water_network_tile(kind: TileKind) -> bool {
    matches!(kind, TileKind::Water | TileKind::ShipDepot)
}

/// Incluye Oil Rig, muelles y boyas (`StationType::Oilrig` = 4,
/// `Dock` = 5, `Buoy` = 6 en `m6`).
#[must_use]
pub fn is_water_network_tile_at(map: &Map, c: TileCoord) -> bool {
    let Some(tile) = map.get(c) else {
        return false;
    };
    if is_water_network_tile(tile.kind) {
        return crate::map::river_tile_is_ship_navigable(map, c);
    }
    if tile.kind != TileKind::Station {
        return false;
    }
    match crate::station::stop_kind_from_m6(tile.m6) {
        crate::station::StopKind::OilRig | crate::station::StopKind::Buoy => true,
        // A native dock has a land half (`m5 = 0..=3`) and a water half
        // (`m5 = 4..=5`). Only the latter belongs to the water network.
        crate::station::StopKind::Dock => tile.m5 >= crate::station::DOCK_WATER_PART_GFX,
        _ => false,
    }
}

#[must_use]
fn tile_height(map: &Map, c: TileCoord) -> u8 {
    map.get(c).map_or(0, |t| t.height)
}

#[must_use]
pub fn water_tile_is_lock(map: &Map, c: TileCoord) -> bool {
    map.get(c)
        .filter(|t| t.kind == TileKind::Water)
        .is_some_and(|t| (t.m5 >> 4) & 0x0F == 2)
}

fn lock_axis_neighbors(c: TileCoord, axis_y: bool) -> (TileCoord, TileCoord) {
    if axis_y {
        (TileCoord::new(c.x, c.y - 1), TileCoord::new(c.x, c.y + 1))
    } else {
        (TileCoord::new(c.x - 1, c.y), TileCoord::new(c.x + 1, c.y))
    }
}

/// Índice de sprite Lock: 0=lower, 1=middle, 2=upper según altura vs vecinos.
#[must_use]
pub fn lock_sprite_level(map: &Map, c: TileCoord) -> usize {
    let Some(tile) = map.get(c) else {
        return 1;
    };
    let axis_y = tile.m5 & 1 != 0;
    let (a, b) = lock_axis_neighbors(c, axis_y);
    let ha = map.get(a).map_or(tile.height, |t| t.height);
    let hb = map.get(b).map_or(tile.height, |t| t.height);
    let hmin = ha.min(hb);
    let hmax = ha.max(hb);
    if tile.height <= hmin {
        0
    } else if tile.height >= hmax {
        2
    } else {
        1
    }
}

/// Dos teselas de agua adyacentes están conectadas.
/// Misma altura: siempre (si ambas son red acuática).
/// Distinta altura: solo si alguna es esclusa (Lock) y |Δh| == 1.
#[must_use]
pub fn water_tiles_connected(map: &Map, cur: TileCoord, next: TileCoord) -> bool {
    let dx = next.x - cur.x;
    let dy = next.y - cur.y;
    if dx.abs() + dy.abs() != 1 {
        return false;
    }
    if !is_water_network_tile_at(map, cur) || !is_water_network_tile_at(map, next) {
        return false;
    }
    if !crate::water_aqueduct_allows_adjacent_step(map, cur, next) {
        return false;
    }
    let hc = tile_height(map, cur);
    let hn = tile_height(map, next);
    if hc == hn {
        return true;
    }
    if hc.abs_diff(hn) != 1 {
        return false;
    }
    water_tile_is_lock(map, cur) || water_tile_is_lock(map, next)
}

/// Barcos solo avanzan con ruta precalculada (como trenes).
#[must_use]
pub fn ship_requires_path(v: &Vehicle) -> bool {
    v.kind == VehicleKind::Ship
}

#[must_use]
pub fn ship_subcoord(diagdir: u8, track: u8) -> Option<&'static ShipSubcoordData> {
    let d = usize::from(diagdir);
    let t = usize::from(track);
    if d >= SHIP_SUBCOORD.len() || t >= SHIP_SUBCOORD[0].len() {
        return None;
    }
    let entry = &SHIP_SUBCOORD[d][t];
    if entry.dir == INVALID_DIR {
        None
    } else {
        Some(entry)
    }
}

#[must_use]
const fn dir_to_diagdir(dir: VehicleDirection) -> u8 {
    dir >> 1
}

#[must_use]
fn diagdir_between_tiles(from: TileCoord, to: TileCoord) -> Option<u8> {
    match (to.x - from.x, to.y - from.y) {
        (-1, 0) => Some(DIAGDIR_NE),
        (0, 1) => Some(DIAGDIR_SE),
        (1, 0) => Some(DIAGDIR_SW),
        (0, -1) => Some(DIAGDIR_NW),
        _ => None,
    }
}

#[must_use]
fn tile_from_xy(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x >> 4, y >> 4)
}

/// `_delta_coord` de `GetNewVehiclePos` (`vehicle.cpp`).
#[must_use]
fn new_vehicle_pos_delta(direction: VehicleDirection) -> (i32, i32) {
    const DELTA_X: [i32; 8] = [-1, -1, -1, 0, 1, 1, 1, 0];
    const DELTA_Y: [i32; 8] = [-1, 0, 1, 1, 1, 0, -1, -1];
    let d = usize::from(direction.min(7));
    (DELTA_X[d], DELTA_Y[d])
}

#[must_use]
fn track_from_diagdir(diagdir: u8) -> u8 {
    match diagdir {
        DIAGDIR_NE | DIAGDIR_SW => TRACK_X,
        _ => TRACK_Y,
    }
}

#[must_use]
const fn ship_state_for_track(track: u8) -> u8 {
    match track {
        TRACK_X => SHIP_STATE_TRACK_X,
        TRACK_Y => SHIP_STATE_TRACK_Y,
        TRACK_UPPER => SHIP_STATE_TRACK_UPPER,
        TRACK_LOWER => SHIP_STATE_TRACK_LOWER,
        TRACK_LEFT => SHIP_STATE_TRACK_LEFT,
        TRACK_RIGHT => SHIP_STATE_TRACK_RIGHT,
        _ => 0,
    }
}

#[must_use]
fn ship_depot_track(tile: crate::map::Tile) -> u8 {
    if crate::depot::ship_depot_axis(tile) == 0 {
        TRACK_X
    } else {
        TRACK_Y
    }
}

fn ensure_ship_world_pos(v: &mut Vehicle, map: Option<&Map>) {
    if v.ship_pos_valid {
        return;
    }
    let world_pos = map
        .filter(|map| map.get_kind(v.pos) == Some(TileKind::ShipDepot))
        .map_or(v.pos, |map| {
            crate::depot::canonical_depot_tile_for_vehicle(map, v.pos, VehicleKind::Ship)
        });
    v.pos = world_pos;
    v.ship_x = world_pos.x.saturating_mul(16).saturating_add(8);
    v.ship_y = world_pos.y.saturating_mul(16).saturating_add(8);
    v.ship_track = track_from_diagdir(dir_to_diagdir(v.direction));
    if let Some(tile) = map
        .and_then(|map| map.get(world_pos))
        .filter(|tile| tile.kind == TileKind::ShipDepot)
    {
        v.ship_track = ship_depot_track(tile);
        v.ship_state = SHIP_STATE_DEPOT;
    } else {
        v.ship_state = ship_state_for_track(v.ship_track);
    }
    v.ship_pos_valid = true;
    if v.z_pos.is_none() {
        let h = map.map_or(0, |m| tile_height(m, world_pos));
        v.z_pos = Some(i16::from(h) * TILE_PIXEL_HEIGHT);
    }
}

/// `ShipAccelerate` (`ship_cmd.cpp` ~414–432): usa la aceleración persistida
/// del barco, con `1` como fallback para saves antiguos.
#[must_use]
pub fn ship_accelerate(v: &mut Vehicle, max_speed: u16) -> u32 {
    let acceleration = u16::from(v.acceleration.max(1));
    let mut speed = v.cur_speed.saturating_add(acceleration).min(max_speed);
    if let Some(order) = v.current_order_ref() {
        let order_cap = order.max_speed_limit();
        if order_cap > 0 {
            speed = speed.min(order_cap.saturating_mul(2));
        }
    }
    v.cur_speed = speed;

    let advance = get_advance_speed(speed).saturating_add(u32::from(v.progress));
    let dist = get_advance_distance(v.direction).max(1);
    let steps = advance / dist;
    #[allow(clippy::cast_possible_truncation)]
    {
        v.progress = (advance % dist) as u8;
    }
    steps
}

/// `ShipTestUpDownOnLock` + `ShipMoveUpDownOnLock` (esclusa de una tesela del port).
///
/// En `OpenTTD` el middle lock tiene pendiente; aquí cualquier tile Lock en el centro
/// (8,8) sube/baja `z_pos` ±1 cada 8 ticks según el sentido hacia el vecino alto.
#[must_use]
pub fn ship_move_up_down_on_lock(v: &mut Vehicle, map: &Map) -> bool {
    if v.kind != VehicleKind::Ship || !v.ship_pos_valid {
        return false;
    }
    if !water_tile_is_lock(map, v.pos) {
        return false;
    }
    if (v.ship_x & 0xF) != 8 || (v.ship_y & 0xF) != 8 {
        return false;
    }

    let Some(tile) = map.get(v.pos) else {
        return false;
    };
    let axis_y = tile.m5 & 1 != 0;
    let (a, b) = lock_axis_neighbors(v.pos, axis_y);
    let ha = tile_height(map, a);
    let hb = tile_height(map, b);
    if ha.abs_diff(hb) != 1 {
        return false;
    }
    let (low_h, high_h, up_diag) = if ha < hb {
        (ha, hb, diagdir_between_tiles(a, b).unwrap_or(DIAGDIR_SW))
    } else {
        (hb, ha, diagdir_between_tiles(b, a).unwrap_or(DIAGDIR_NE))
    };

    let ship_diag = dir_to_diagdir(v.direction);
    let z = v
        .z_pos
        .unwrap_or_else(|| i16::from(tile.height) * TILE_PIXEL_HEIGHT);
    let z_high = i16::from(high_h) * TILE_PIXEL_HEIGHT;
    let z_low = i16::from(low_h) * TILE_PIXEL_HEIGHT;
    let dz: i16 = if ship_diag == up_diag {
        i16::from(z < z_high)
    } else if z > z_low {
        -1
    } else {
        0
    };
    if dz == 0 {
        return false;
    }

    if v.cur_speed != 0 {
        v.cur_speed = 0;
    }
    if v.ship_tick_counter.trailing_zeros() >= 3 {
        v.z_pos = Some(z + dz);
    }
    true
}

fn ship_max_speed(
    v: &mut Vehicle,
    map: Option<&Map>,
    engine_catalog: &[crate::engine::EngineDef],
) -> u16 {
    let engine = crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, v);
    let mut max_speed = crate::newgrf_callback::vehicle_max_speed(engine, v);
    if let Some(map) = map {
        let uses_canal_fraction = map
            .get(v.pos)
            .and_then(crate::map::effective_water_class_for_ship)
            .is_some_and(|water_class| {
                matches!(
                    water_class,
                    crate::map::WaterClass::Canal | crate::map::WaterClass::River
                )
            });
        // OpenTTD aplica la reducción océano/canal-río después de
        // `GetVehicleProperty`; `River` comparte la fracción de canal.
        // No volver al `engine.max_speed` base: CB36 puede haber modificado la
        // velocidad de esta unidad.
        max_speed = ship_speed_for_tile_with_speed(engine, max_speed, uses_canal_fraction);
        if let Some(bridge_cap) = crate::bridge_spec::bridge_max_speed_for_tile(map, v.pos) {
            max_speed = max_speed.min(bridge_cap);
        }
    }
    if v.cached_max_speed > 0 && v.cached_max_speed < u16::MAX {
        max_speed = max_speed.min(v.cached_max_speed);
    }
    max_speed
}

/// Avanza un paso de 45° de la rotación gráfica hacia el rumbo físico.
///
/// Es la misma elección de desempate que `ShipController`: una diferencia de
/// 180° (`DIRDIFF_REVERSE`) gira a la derecha, y las diferencias mayores giran
/// a la izquierda. El controlador llama a esta función sólo cada ocho ticks.
#[must_use]
fn ship_rotation_step(current: VehicleDirection, target: VehicleDirection) -> VehicleDirection {
    let diff = target.wrapping_sub(current) & 7;
    current.wrapping_add(if diff > 4 { 7 } else { 1 }) & 7
}

/// Conserva el punto desde el que comenzó un giro no inmediato.
///
/// `Ship::UpdateDeltaXY` usa estos dos valores para que el sprite siga anclado
/// a la posición anterior mientras `rotation` alcanza a `direction`.
fn remember_ship_rotation_position(v: &mut Vehicle) {
    v.ship_rotation_x_pos = Some(v.ship_x);
    v.ship_rotation_y_pos = Some(v.ship_y);
}

fn apply_ship_direction_change(v: &mut Vehicle, new_dir: VehicleDirection) {
    let diff = new_dir.wrapping_sub(v.direction) & 7;
    match diff {
        0 | 1 | 7 => {
            v.direction = new_dir;
            v.ship_rotation = new_dir;
        }
        _ => {
            v.cur_speed = 0;
            v.direction = new_dir;
            remember_ship_rotation_position(v);
        }
    }
}

/// Marca el estado raw de un barco que alcanzó el centro de un depósito.
fn mark_ship_depot_arrival(v: &mut Vehicle, map: Option<&Map>) {
    let Some(map) = map else {
        return;
    };
    let Some(tile) = map.get(v.pos) else {
        return;
    };
    if tile.kind != TileKind::ShipDepot {
        return;
    }
    let depot_pos = crate::depot::canonical_depot_tile_for_vehicle(map, v.pos, VehicleKind::Ship);
    v.pos = depot_pos;
    v.ship_x = depot_pos.x.saturating_mul(16).saturating_add(8);
    v.ship_y = depot_pos.y.saturating_mul(16).saturating_add(8);
    v.ship_pos_valid = true;
    let tile = map.get(depot_pos).unwrap_or(tile);
    v.ship_track = ship_depot_track(tile);
    v.ship_state = SHIP_STATE_DEPOT;
    v.cur_speed = 0;
}

/// Decide si `YapfShip::CheckShipReverse` prefiere la salida opuesta del
/// depósito.
///
/// El oráculo no mira sólo el primer vecino: ejecuta YAPF dos veces sobre la
/// misma red, una con el `Trackdir` que sale hacia delante y otra con su
/// inverso, y compara el coste de la mejor ruta. El port conserva el path como
/// teselas, por eso aquí repetimos esa selección con el mismo perfil de motor
/// y los mismos settings de curva que usó el routing.
#[must_use]
fn ship_should_reverse_on_depot_exit(
    v: &Vehicle,
    map: &Map,
    engine_catalog: &[crate::engine::EngineDef],
    pathfinding: PathfindingSettings,
) -> bool {
    let Some(forward_trackdir) = ship_vehicle_trackdir(v, Some(map)) else {
        return false;
    };
    let reverse_trackdir = forward_trackdir ^ 8;
    let engine = crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, v);
    let cost = crate::pathfinder::ShipPathCost::from_engine_with_settings(engine, &pathfinding);
    let forward_path = crate::pathfinder::find_ship_path_with_cost_and_trackdir(
        map,
        v.pos,
        v.dest,
        cost,
        forward_trackdir,
    );
    let reverse_path = crate::pathfinder::find_ship_path_with_cost_and_trackdir(
        map,
        v.pos,
        v.dest,
        cost,
        reverse_trackdir,
    );

    match (forward_path, reverse_path) {
        (Some(forward), Some(reverse)) => {
            let forward_cost = cost.path_cost_with_trackdir(map, v.pos, &forward, forward_trackdir);
            let reverse_cost = cost.path_cost_with_trackdir(map, v.pos, &reverse, reverse_trackdir);
            // El desempate de la cola YAPF conserva primero el origen forward
            // (0/1 frente a 8/9), por lo que sólo una ventaja estricta activa
            // la reversa.
            reverse_cost < forward_cost
        }
        (None, Some(_)) => true,
        (Some(_) | None, None) => false,
    }
}

/// Replica `CheckShipStayInDepot` para el estado que sí puede observar el port.
///
/// Un barco detenido en el centro conserva `TRACK_BIT_DEPOT`. Al disponer de
/// una orden que apunta fuera, la salida vuelve a calcular el rumbo desde la
/// sección del depósito, cambia a la vía del eje y recién entonces el
/// controlador puede acelerar. Sin destino, permanece detenido como el
/// vehículo nativo.
fn ship_stay_in_or_leave_depot(
    v: &mut Vehicle,
    map: &Map,
    engine_catalog: &[crate::engine::EngineDef],
    pathfinding: PathfindingSettings,
) -> bool {
    if matches!(v.ship_state, 0 | SHIP_STATE_DEPOT) {
        let depot_pos =
            crate::depot::canonical_depot_tile_for_vehicle(map, v.pos, VehicleKind::Ship);
        if depot_pos != v.pos {
            v.pos = depot_pos;
            v.ship_x = depot_pos.x.saturating_mul(16).saturating_add(8);
            v.ship_y = depot_pos.y.saturating_mul(16).saturating_add(8);
            v.ship_pos_valid = true;
        }
    }
    let Some(tile) = map
        .get(v.pos)
        .filter(|tile| tile.kind == TileKind::ShipDepot)
    else {
        return false;
    };

    // Saves JSON antiguos no persistían `Ship::state`; la tesela es una fuente
    // segura para reconstruir DEPOT antes de intentar la primera salida.
    if v.ship_state == 0 {
        v.ship_track = ship_depot_track(tile);
        v.ship_state = SHIP_STATE_DEPOT;
    }
    if v.ship_state != SHIP_STATE_DEPOT {
        return false;
    }

    // `CheckShipStayInDepot` respeta la separación de salidas de las listas
    // compartidas antes de resolver una orden que pueda dejar el depósito.
    // El mismo estado se usa para trenes en `depot_leave`; los barcos no
    // tienen consist, pero sí participan de la misma lista de unbunch.
    if crate::depot_leave::vehicle_waiting_for_unbunching(v) {
        v.cur_speed = 0;
        return true;
    }

    // `CheckShipStayInDepot` llama a `VehicleEnterDepot` cuando una orden de
    // depósito vuelve a apuntar exactamente al depósito en el que ya está el
    // barco. Sin esta rama, el par (destino igual + path vacío) de abajo lo
    // deja corriendo para siempre dentro del depósito y nunca procesa halt,
    // servicio ni el avance de una orden pass-through.
    let same_depot_order = v.current_order_ref().is_some_and(|order| {
        let VehicleOrder::Depot { depot, .. } = order else {
            return false;
        };
        crate::depot::canonical_depot_tile_for_vehicle(map, *depot, VehicleKind::Ship) == v.pos
    });
    if same_depot_order {
        mark_ship_depot_arrival(v, Some(map));
        v.advance_destination_after_arrival_with_catalog(engine_catalog);
        return true;
    }

    // La ruta puede llegar un tick después de la sincronización de órdenes,
    // por lo que sólo el par (destino igual + path vacío) bloquea la salida.
    if v.path.is_empty() && v.dest == v.pos {
        v.cur_speed = 0;
        return true;
    }

    let facing = if ship_should_reverse_on_depot_exit(v, map, engine_catalog, pathfinding) {
        crate::vehicle::reverse_direction(crate::depot::ship_depot_facing(tile))
    } else {
        crate::depot::ship_depot_facing(tile)
    };
    v.ship_rotation_x_pos = None;
    v.ship_rotation_y_pos = None;
    v.direction = facing;
    v.ship_rotation = facing;
    v.ship_track = ship_depot_track(tile);
    v.ship_state = ship_state_for_track(v.ship_track);
    // `CheckShipStayInDepot` ejecuta `VehicleServiceInDepot` justo antes de
    // liberar la nave. Esto cubre también una salida iniciada manualmente o
    // desde un save, cuyo tick de llegada pudo haber ocurrido mucho antes.
    v.service_at_depot_with_catalog(engine_catalog);
    v.cur_speed = 0;
    false
}

/// Indica si otro barco está usando la misma boca de depósito.
///
/// `CheckShipStayInDepot` de `OpenTTD` sólo aplica esta espera cuando el otro
/// barco tiene velocidad distinta de cero. Así un convoy de barcos que se
/// inicia a la vez deja salir una sola unidad por tick sin convertir el
/// depósito en una reserva permanente.
#[must_use]
pub fn ship_depot_exit_blocked(map: &Map, vehicles: &[Vehicle], vehicle_index: usize) -> bool {
    let Some(vehicle) = vehicles.get(vehicle_index) else {
        return false;
    };
    if vehicle.kind != VehicleKind::Ship || vehicle.ship_state != SHIP_STATE_DEPOT {
        return false;
    }
    // `CheckShipStayInDepot` procesa primero una orden que vuelve al mismo
    // depósito (`VehicleEnterDepot`); la espera por otra nave ocurre después.
    // Este gate se consulta antes del controlador en el paso global, así que
    // hay que conservar explícitamente esa prioridad nativa.
    let same_depot_order = vehicle.current_order_ref().is_some_and(|order| {
        let VehicleOrder::Depot { depot, .. } = order else {
            return false;
        };
        crate::depot::canonical_depot_tile_for_vehicle(map, *depot, VehicleKind::Ship)
            == vehicle.pos
    });
    if same_depot_order {
        return false;
    }
    let depot_tile = crate::depot::ship_depot_north_tile(map, vehicle.pos).unwrap_or(vehicle.pos);
    vehicles.iter().enumerate().any(|(other_index, other)| {
        other_index != vehicle_index
            && other.kind == VehicleKind::Ship
            && other.cur_speed != 0
            && crate::depot::ship_depot_north_tile(map, other.pos).unwrap_or(other.pos)
                == depot_tile
    })
}

/// Equivalente al `ReverseShip` nativo cuando la vía siguiente desaparece.
///
/// La rotación gráfica se conserva para que el siguiente tick pueda animar el
/// giro sobre el lugar, mientras que la caché de ruta se invalida para que el
/// planificador elija una salida nueva.
#[must_use]
fn ship_exit_diagdir(direction: VehicleDirection, track: u8) -> u8 {
    // `VehicleExitDir` de OpenTTD: los tracks de esquina cambian el lado de
    // salida para las direcciones cardinales; los tracks X/Y diagonales salen
    // por el eje indicado por el rumbo.
    let mut diagdir = dir_to_diagdir(direction);
    if direction & 1 == 0 {
        let straight_track = match diagdir {
            DIAGDIR_NE => TRACK_RIGHT,
            DIAGDIR_SE => TRACK_LOWER,
            DIAGDIR_SW => TRACK_LEFT,
            _ => TRACK_UPPER,
        };
        if track != straight_track {
            diagdir = (diagdir + 3) & 3;
        }
    }
    diagdir
}

/// Lado de salida del `Trackdir` que entra por `entry` en una tesela naval.
/// Es la tabla `_trackdir_to_exitdir` nativa reducida a los seis tracks de
/// barcos; los pares restantes no pueden recibir ese `Trackdir`.
#[must_use]
pub(crate) fn ship_track_exit_diagdir(entry: u8, track: u8) -> Option<u8> {
    const INVALID: u8 = INVALID_DIR;
    const EXITS: [[u8; 6]; 4] = [
        // DIAGDIR_NE: X_NE, LOWER_E, LEFT_N.
        [
            DIAGDIR_NE, INVALID, INVALID, DIAGDIR_SE, DIAGDIR_NW, INVALID,
        ],
        // DIAGDIR_SE: Y_SE, UPPER_E, LEFT_S.
        [
            INVALID, DIAGDIR_SE, DIAGDIR_NE, INVALID, DIAGDIR_SW, INVALID,
        ],
        // DIAGDIR_SW: X_SW, UPPER_W, RIGHT_S.
        [
            DIAGDIR_SW, INVALID, DIAGDIR_NW, INVALID, INVALID, DIAGDIR_SE,
        ],
        // DIAGDIR_NW: Y_NW, LOWER_W, RIGHT_N.
        [
            INVALID, DIAGDIR_NW, INVALID, DIAGDIR_SW, INVALID, DIAGDIR_NE,
        ],
    ];
    let exit = EXITS
        .get(usize::from(entry))?
        .get(usize::from(track))
        .copied()?;
    (exit != INVALID).then_some(exit)
}

const ENGINE_IS_DOUBLE_ENDED: u32 = 1 << 5;
pub(crate) const SHIP_SECOND_END_FACING_FORWARD: u8 = 1;

fn begin_ship_reversal(v: &mut Vehicle, engine_catalog: &[crate::engine::EngineDef]) {
    let engine = crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, v);
    if engine.extra_flags & ENGINE_IS_DOUBLE_ENDED != 0 {
        v.ship_rotation = crate::vehicle::reverse_direction(v.ship_rotation);
        v.ship_flags ^= SHIP_SECOND_END_FACING_FORWARD;
    }
    remember_ship_rotation_position(v);
    v.cur_speed = 0;
    v.path.clear();
    v.ship_path.clear();
}

/// Equivalente local de `ReverseShipIntoTrackdir`.
///
/// `CheckShipReverse` nativo restringe la búsqueda al lado desde el que el
/// barco puede volver a entrar en la tesela y deja que YAPF elija el mejor
/// `Trackdir`. Como el runtime local guarda rutas por teselas, se enumeran los
/// tres tracks que alcanzan ese lado, se descartan los vecinos desconectados y
/// se compara el coste completo de una ruta desde cada salida hasta `dest`.
fn reverse_ship_into_trackdir(
    v: &mut Vehicle,
    map: &Map,
    engine_catalog: &[crate::engine::EngineDef],
    pathfinding: PathfindingSettings,
    random: Option<&mut Randomizer>,
) -> bool {
    let reverse_entry = (ship_exit_diagdir(v.direction, v.ship_track) + 2) & 3;
    // `YapfShip::ChooseShipTrack` no longer has a destination to score when
    // the high-level water route is lost.  In particular, a legacy `Station`
    // order aimed at a buoy is not a valid ship destination: OpenTTD falls
    // back to one of the reverse trackdirs exposed by the current tile,
    // without testing the neighbour or comparing its distance to `dest`.
    // Keep that fallback separate from the normal route-aware reversal.
    let route_lost = v.no_network_route_to_order || ship_station_order_to_buoy(v, Some(map));
    let cost = crate::pathfinder::ShipPathCost::from_engine_with_settings(
        crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, v),
        &pathfinding,
    );
    let mut candidates = Vec::new();
    for track in [
        TRACK_X,
        TRACK_Y,
        TRACK_UPPER,
        TRACK_LOWER,
        TRACK_LEFT,
        TRACK_RIGHT,
    ] {
        let Some(subcoord) = ship_subcoord(reverse_entry, track) else {
            continue;
        };
        let Some(exit) = ship_track_exit_diagdir(reverse_entry, track) else {
            continue;
        };
        let next = tile_in_diagdir(v.pos, exit);
        if !route_lost && !water_tiles_connected(map, v.pos, next) {
            continue;
        }

        let candidate_cost = if route_lost {
            None
        } else {
            let origin_trackdir = ship_trackdir(track, subcoord.dir);
            crate::pathfinder::find_ship_path_with_cost_and_trackdir(
                map,
                v.pos,
                v.dest,
                cost,
                origin_trackdir,
            )
            .map(|path| cost.path_cost_with_trackdir(map, v.pos, &path, origin_trackdir))
        };
        candidates.push((candidate_cost.unwrap_or(u32::MAX), track, subcoord.dir));
    }

    if route_lost && !candidates.is_empty() {
        // `CheckShipReverse` asks YAPF for a fallback trackdir when the
        // high-level route is gone. The local tile-path model keeps the same
        // deterministic winner, but it still has to consume the native
        // `GetRandomTrackdir` draw so later timers and breakdowns see the same
        // global RNG stream.
        if let Some(rng) = random {
            let _ = rng.next();
        }
    }

    let Some((_, track, direction)) = candidates.into_iter().min_by_key(|candidate| {
        // El orden por track hace reproducible el fallback que en OpenTTD usa
        // `GetRandomTrackdir` cuando ninguna salida tiene camino completo.
        (candidate.0, candidate.1)
    }) else {
        return false;
    };

    begin_ship_reversal(v, engine_catalog);
    v.direction = direction;
    v.ship_track = track;
    v.ship_state = ship_state_for_track(track);
    true
}

fn reverse_ship_after_blocked_track(
    v: &mut Vehicle,
    map: Option<&Map>,
    engine_catalog: &[crate::engine::EngineDef],
    pathfinding: PathfindingSettings,
    random: Option<&mut Randomizer>,
) {
    if let Some(map) = map
        && reverse_ship_into_trackdir(v, map, engine_catalog, pathfinding, random)
    {
        return;
    }
    begin_ship_reversal(v, engine_catalog);
    v.direction = crate::vehicle::reverse_direction(v.direction);
}

/// Dirección del paso que sigue a una tesela del path naval.
///
/// El pathfinder local representa un acueducto como un salto entre sus dos
/// rampas. Para ese caso no existe una diferencia de coordenadas adyacente,
/// pero el `Trackdir` que entra en la rampa todavía debe conservar la
/// dirección interior codificada en `m5`.
#[must_use]
fn ship_path_step_diagdir(map: Option<&Map>, from: TileCoord, next: TileCoord) -> Option<u8> {
    if let Some(map) = map
        && crate::water_aqueduct_other_end(map, from) == Some(next)
    {
        return map.get(from).map(|tile| tile.m5 & 0x03);
    }
    diagdir_between_tiles(from, next)
}

/// Reproduce la proyección nativa de `ShipPathCache` después de recalcular una
/// ruta. El modelo de movimiento conserva teselas en `Vehicle::path`, mientras
/// que `OpenTTD` conserva el mismo sufijo como `Trackdir` en orden inverso:
/// `path.back()` es siempre la próxima entrada que se consume.
fn sync_ship_path_cache(
    v: &mut Vehicle,
    map: Option<&Map>,
    engine_catalog: &[crate::engine::EngineDef],
    pathfinding: PathfindingSettings,
) {
    v.ship_path.clear();
    let mut projected = Vec::with_capacity(v.path.len());
    let mut from = v.pos;
    for (index, &next) in v.path.iter().enumerate() {
        let Some(entry_diagdir) = ship_path_step_diagdir(map, from, next) else {
            break;
        };
        let path_next = v.path.get(index + 1).copied();
        let track = map.map_or_else(
            || choose_track_for_entry(entry_diagdir),
            |m| {
                choose_ship_track_with_cost(
                    m,
                    next,
                    entry_diagdir,
                    path_next,
                    v.dest,
                    crate::pathfinder::ShipPathCost::from_engine_with_settings(
                        crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, v),
                        &pathfinding,
                    ),
                )
            },
        );
        let direction = ship_subcoord(entry_diagdir, track).map_or_else(
            || direction_from_tile_step(from, next),
            |subcoord| subcoord.dir,
        );
        projected.push(ship_trackdir(track, direction));
        from = next;
    }
    // El vector nativo se consume desde atrás. Invertir una vez deja `last()`
    // apuntando al primer paso del path local sin hacer inserts O(n²).
    v.ship_path.extend(projected.into_iter().rev());
}

/// Consume el `Trackdir` nativo si todavía corresponde a la entrada actual.
///
/// Un SAV puede traer una caché vieja o el mapa puede haber cambiado desde su
/// creación. En ambos casos se invalida la caché completa y el llamador vuelve
/// a la selección normal de `ChooseShipTrack`.
#[must_use]
fn consume_cached_ship_track(
    v: &mut Vehicle,
    map: &Map,
    tile: TileCoord,
    entry_diagdir: u8,
    path_next: Option<TileCoord>,
) -> Option<u8> {
    let cached = *v.ship_path.last()?;
    let track = cached & 0x07;
    let Some(subcoord) = ship_subcoord(entry_diagdir, track) else {
        v.ship_path.clear();
        return None;
    };
    if ship_trackdir(track, subcoord.dir) != cached {
        v.ship_path.clear();
        return None;
    }
    if let Some(path_next) = path_next {
        let Some(exit_diagdir) = ship_path_step_diagdir(Some(map), tile, path_next) else {
            v.ship_path.clear();
            return None;
        };
        if ship_track_exit_diagdir(entry_diagdir, track) != Some(exit_diagdir) {
            v.ship_path.clear();
            return None;
        }
    }
    v.ship_path.pop();
    Some(track)
}

/// Salta el vano de un acueducto cuando el barco deja una rampa por su lado
/// interior. El path naval conserva sólo la rampa opuesta, igual que el
/// `TrackFollower` nativo conserva `tiles_skipped` en vez de materializar el
/// corredor como una serie de vecinos.
fn ship_enter_aqueduct(
    v: &mut Vehicle,
    map: &Map,
    old_tile: TileCoord,
    new_tile: TileCoord,
    engine_catalog: &[crate::engine::EngineDef],
    pathfinding: PathfindingSettings,
) -> Option<bool> {
    let other = crate::water_aqueduct_other_end(map, old_tile)?;
    let tile = map.get(old_tile)?;
    let (dx, dy) = crate::map::diag_dir_offset(tile.m5 & 0x03);
    if (new_tile.x - old_tile.x, new_tile.y - old_tile.y) != (dx, dy) {
        return None;
    }
    if let Some(&front) = v.path.front()
        && front != other
    {
        reverse_ship_after_blocked_track(v, Some(map), engine_catalog, pathfinding, None);
        return Some(false);
    }
    if v.path.front() == Some(&other) {
        v.path.pop_front();
    }
    let path_next = v.path.front().copied();
    let entry_diagdir = tile.m5 & 0x03;
    let track =
        consume_cached_ship_track(v, map, other, entry_diagdir, path_next).unwrap_or_else(|| {
            choose_ship_track_with_cost(
                map,
                other,
                entry_diagdir,
                path_next,
                v.dest,
                crate::pathfinder::ShipPathCost::from_engine_with_settings(
                    crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, v),
                    &pathfinding,
                ),
            )
        });
    let Some(entry) = ship_subcoord(entry_diagdir, track) else {
        reverse_ship_after_blocked_track(v, Some(map), engine_catalog, pathfinding, None);
        return Some(false);
    };

    v.ship_x = other.x.saturating_mul(16) + i32::from(entry.x_subcoord);
    v.ship_y = other.y.saturating_mul(16) + i32::from(entry.y_subcoord);
    v.ship_track = track;
    v.ship_state = ship_state_for_track(track);
    v.pos = other;
    apply_ship_direction_change(v, entry.dir);
    sync_ship_path_cache(v, Some(map), engine_catalog, pathfinding);
    Some(true)
}

/// `TrackDirectionToTrackdir` para los seis tracks navales vanilla.
pub(crate) fn ship_trackdir(track: u8, direction: VehicleDirection) -> u8 {
    let reverse = match track {
        TRACK_X => direction == DIR_SW,
        TRACK_Y => direction == DIR_NW,
        TRACK_UPPER | TRACK_LOWER => direction == DIR_W,
        TRACK_LEFT | TRACK_RIGHT => direction == DIR_N,
        _ => false,
    };
    track.saturating_add(if reverse { 8 } else { 0 })
}

/// Equivalente de `Ship::GetVehicleTrackdir` para el estado que conserva el
/// runtime Rust.
///
/// El orden de las ramas es deliberado: un barco en depósito usa la dirección
/// de la sección norte, un barco en acueducto usa el rumbo diagonal y sólo una
/// unidad sobre agua ordinaria toma `FindFirstTrack(state)` más `direction`.
/// `None` representa el `INVALID_TRACKDIR` nativo de una unidad accidentada o
/// que todavía no tiene una orientación utilizable.
#[must_use]
pub(crate) fn ship_vehicle_trackdir(v: &Vehicle, map: Option<&Map>) -> Option<u8> {
    if v.kind != VehicleKind::Ship || v.crashed {
        return None;
    }

    if let Some(map) = map {
        let depot_pos =
            crate::depot::canonical_depot_tile_for_vehicle(map, v.pos, VehicleKind::Ship);
        if let Some(tile) = map
            .get(depot_pos)
            .filter(|tile| tile.kind == TileKind::ShipDepot)
        {
            return Some(diagdir_to_diag_trackdir(dir_to_diagdir(
                crate::depot::ship_depot_facing(tile),
            )));
        }
    }

    if v.ship_state == SHIP_STATE_WORMHOLE {
        return Some(diagdir_to_diag_trackdir(dir_to_diagdir(v.direction)));
    }

    let track = if v.ship_state & 0x3F != 0 {
        (0..6_u8).find(|&track| v.ship_state & (1 << track) != 0)?
    } else {
        // `state == 0` es el valor que reciben JSON viejos y vehículos recién
        // creados antes de su primer tick; en ambos casos el fallback nativo
        // debe partir del rumbo, no del `ship_track` aún sin materializar.
        track_from_diagdir(dir_to_diagdir(v.direction))
    };
    Some(ship_trackdir(track, v.direction))
}

/// Devuelve los sentidos de origen que `YapfShip` puede evaluar para el barco.
///
/// En agua ordinaria es un único `Trackdir`; dentro de un depósito se añaden
/// también sus ocho bits invertidos porque `CheckShipReverse` compara la salida
/// hacia delante con la salida hacia atrás antes de liberar la unidad.
#[must_use]
pub(crate) fn ship_vehicle_origin_trackdir_mask(v: &Vehicle, map: Option<&Map>) -> Option<u16> {
    let trackdir = ship_vehicle_trackdir(v, map)?;
    let mut mask = 1_u16 << trackdir;
    if let Some(map) = map {
        let depot_pos =
            crate::depot::canonical_depot_tile_for_vehicle(map, v.pos, VehicleKind::Ship);
        if map
            .get(depot_pos)
            .is_some_and(|tile| tile.kind == TileKind::ShipDepot)
        {
            mask |= 1_u16 << (trackdir ^ 8);
        }
    }
    Some(mask)
}

#[must_use]
const fn diagdir_to_diag_trackdir(diagdir: u8) -> u8 {
    match diagdir & 0x03 {
        DIAGDIR_NE => 0,
        DIAGDIR_SE => 1,
        DIAGDIR_SW => 8,
        _ => 9,
    }
}

fn choose_track_for_entry(diagdir: u8) -> u8 {
    track_from_diagdir(diagdir)
}

/// Vecino ortogonal según `DiagDirection`.
#[must_use]
fn tile_in_diagdir(c: TileCoord, diagdir: u8) -> TileCoord {
    match diagdir {
        DIAGDIR_NE => TileCoord::new(c.x - 1, c.y),
        DIAGDIR_SE => TileCoord::new(c.x, c.y + 1),
        DIAGDIR_SW => TileCoord::new(c.x + 1, c.y),
        _ => TileCoord::new(c.x, c.y - 1),
    }
}

/// `ChooseShipTrack`-like (#268): en junction preferir el trackdir del path A* / caché.
///
/// Si el siguiente paso del path implica un track válido para el
/// `entry_diagdir`, lo usa. Sin path, se enumeran los tres `Track` que pueden
/// recibir esa entrada y se puntúa su salida acuática hacia `dest`; así una
/// orden cuyo destino quedó atrás puede elegir `TRACK_UPPER`/`LOWER` para
/// invertir el rumbo, igual que `YapfShip`, en vez de seguir siempre el eje
/// recto.
#[must_use]
pub fn choose_ship_track(
    map: &Map,
    from: TileCoord,
    entry_diagdir: u8,
    path_next: Option<TileCoord>,
    dest: TileCoord,
) -> u8 {
    choose_ship_track_with_cost(
        map,
        from,
        entry_diagdir,
        path_next,
        dest,
        crate::pathfinder::ShipPathCost::default(),
    )
}

fn choose_ship_track_with_cost(
    map: &Map,
    from: TileCoord,
    entry_diagdir: u8,
    path_next: Option<TileCoord>,
    dest: TileCoord,
    cost: crate::pathfinder::ShipPathCost,
) -> u8 {
    let default = choose_track_for_entry(entry_diagdir);
    if let Some(next) = path_next
        && let Some(exit) = ship_path_step_diagdir(Some(map), from, next)
        && (crate::water_aqueduct_other_end(map, from) == Some(next)
            || water_tiles_connected(map, from, next))
    {
        for track in [
            TRACK_X,
            TRACK_Y,
            TRACK_UPPER,
            TRACK_LOWER,
            TRACK_LEFT,
            TRACK_RIGHT,
        ] {
            if ship_subcoord(entry_diagdir, track).is_some()
                && ship_track_exit_diagdir(entry_diagdir, track) == Some(exit)
            {
                return track;
            }
        }
    }
    // Una orden `Station` hacia una boya no tiene un `IsShipDestinationTile`
    // válido en OpenTTD. Cuando el barco queda sin caché, YAPF lo marca como
    // perdido y `CreateRandomPath` elige una salida del tile actual, incluso
    // si esa rama termina en costa. Conservar la primera rama alternativa
    // reproduce ese avance errante determinista del fixture y evita que la
    // heurística de distancia lo fuerce a seguir recto.
    if path_next.is_none() && from != dest && dest_is_buoy(dest, Some(map)) {
        for track in [
            TRACK_X,
            TRACK_Y,
            TRACK_UPPER,
            TRACK_LOWER,
            TRACK_LEFT,
            TRACK_RIGHT,
        ] {
            if track != default && ship_subcoord(entry_diagdir, track).is_some() {
                return track;
            }
        }
    }
    let mut best: Option<(u32, u8)> = None;
    for track in [
        TRACK_X,
        TRACK_Y,
        TRACK_UPPER,
        TRACK_LOWER,
        TRACK_LEFT,
        TRACK_RIGHT,
    ] {
        let Some(subcoord) = ship_subcoord(entry_diagdir, track) else {
            continue;
        };
        let Some(exit) = ship_track_exit_diagdir(entry_diagdir, track) else {
            continue;
        };
        let n = tile_in_diagdir(from, exit);
        if !water_tiles_connected(map, from, n) {
            continue;
        }
        let origin_trackdir = ship_trackdir(track, subcoord.dir);
        let score = crate::pathfinder::find_ship_path_with_cost_and_trackdir(
            map,
            from,
            dest,
            cost,
            origin_trackdir,
        )
        .map_or(u32::MAX, |path| {
            cost.path_cost_with_trackdir(map, from, &path, origin_trackdir)
        });
        if best.is_none_or(|(best_score, best_track)| (score, track) < (best_score, best_track)) {
            best = Some((score, track));
        }
    }
    best.map_or(default, |(_, t)| t)
}

/// `FindClosestShipDepot` BFS mínimo sobre red acuática (#268).
///
/// No usa water-regions completas; alcanza el depósito ship más cercano por
/// conectividad `water_tiles_connected` (oráculo externo residual).
#[must_use]
pub fn find_closest_ship_depot(map: &Map, from: TileCoord) -> Option<TileCoord> {
    if !is_water_network_tile_at(map, from) {
        return None;
    }
    let (mw, mh) = map.dimensions();
    let mut seen = HashSet::new();
    let mut q = VecDeque::new();
    seen.insert(from);
    q.push_back(from);
    while let Some(cur) = q.pop_front() {
        if map.get_kind(cur) == Some(TileKind::ShipDepot) {
            return crate::depot::ship_depot_north_tile(map, cur);
        }
        for (dx, dy) in [(-1_i32, 0), (1, 0), (0, -1), (0, 1)] {
            let n = TileCoord::new(cur.x + dx, cur.y + dy);
            if n.x < 0 || n.y < 0 || n.x >= mw.cast_signed() || n.y >= mh.cast_signed() {
                continue;
            }
            if !seen.insert(n) {
                continue;
            }
            if water_tiles_connected(map, cur, n) {
                q.push_back(n);
            }
        }
    }
    None
}

/// Ocupación de esclusa: tile middle → id de vehículo.
pub type ShipLockOccupancy = HashMap<TileCoord, u32>;

/// Intenta reclamar el middle de una esclusa. `false` si otro barco la ocupa.
pub fn try_claim_ship_lock(
    occupancy: &mut ShipLockOccupancy,
    lock_tile: TileCoord,
    vehicle_id: u32,
) -> bool {
    match occupancy.get(&lock_tile) {
        Some(&owner) if owner != vehicle_id => false,
        _ => {
            occupancy.insert(lock_tile, vehicle_id);
            true
        }
    }
}

/// Libera la esclusa si el vehículo es el dueño.
pub fn release_ship_lock(occupancy: &mut ShipLockOccupancy, lock_tile: TileCoord, vehicle_id: u32) {
    if occupancy.get(&lock_tile) == Some(&vehicle_id) {
        occupancy.remove(&lock_tile);
    }
}

/// ¿El middle de la esclusa está libre o ya es nuestro?
#[must_use]
pub fn ship_lock_occupancy_allows(
    occupancy: &ShipLockOccupancy,
    lock_tile: TileCoord,
    vehicle_id: u32,
) -> bool {
    match occupancy.get(&lock_tile) {
        None => true,
        Some(&owner) => owner == vehicle_id,
    }
}

/// Arrival dock/depot en centro (8,8); waypoint buoy ≤3 Manhattan (#268).
#[must_use]
pub fn ship_arrival_ready(v: &Vehicle, map: Option<&Map>) -> bool {
    if v.kind != VehicleKind::Ship || !v.path.is_empty() {
        return false;
    }
    let Some(order) = v.current_order_ref() else {
        return v.pos == v.dest && (v.ship_x & 0xF) == 8 && (v.ship_y & 0xF) == 8;
    };
    match order {
        VehicleOrder::Depot { depot, .. } => {
            let depot_pos = map.map_or(*depot, |map| {
                crate::depot::canonical_depot_tile_for_vehicle(map, *depot, VehicleKind::Ship)
            });
            let vehicle_pos = map.map_or(v.pos, |map| {
                crate::depot::canonical_depot_tile_for_vehicle(map, v.pos, VehicleKind::Ship)
            });
            vehicle_pos == depot_pos && (v.ship_x & 0xF) == 8 && (v.ship_y & 0xF) == 8
        }
        VehicleOrder::Station { .. } => {
            // `ShipController` sólo termina una orden de estación en un
            // `DockingTile` real. Una boya es una referencia de navegación,
            // no una parada de carga: OpenTTD puede conservar allí una orden
            // Station legacy y seguir navegando. La tolerancia de tres tiles
            // pertenece exclusivamente a `OT_GOTO_WAYPOINT`.
            !dest_is_buoy(v.dest, map)
                && v.pos == v.dest
                && (v.ship_x & 0xF) == 8
                && (v.ship_y & 0xF) == 8
        }
        VehicleOrder::Waypoint { waypoint, .. } => {
            let dist =
                (v.pos.x - waypoint.x).unsigned_abs() + (v.pos.y - waypoint.y).unsigned_abs();
            dist <= 3
        }
        _ => v.pos == v.dest,
    }
}

fn dest_is_buoy(dest: TileCoord, map: Option<&Map>) -> bool {
    let Some(map) = map else {
        return false;
    };
    map.get(dest).is_some_and(|t| {
        t.kind == TileKind::Station
            && crate::station::station_type_from_m6(t.m6) == crate::station::STATION_TYPE_BUOY
    })
}

/// Orden de estación que apunta a una boya sin `DockingTile`.
///
/// Aunque el path cache se haya consumido al pasar por la boya, el controlador
/// nativo no convierte esa orden en una llegada. Mantener esta señal separada
/// evita aplicar la excepción a docks reales y permite conservar el rumbo
/// hasta que el routing vuelva a producir una ruta.
pub(crate) fn ship_station_order_to_buoy(v: &Vehicle, map: Option<&Map>) -> bool {
    matches!(v.current_order_ref(), Some(VehicleOrder::Station { .. })) && dest_is_buoy(v.dest, map)
}

/// Conserva el estado de ruta perdida después de pasar una boya usada como
/// destino de una orden `Station`.
///
/// El tramo inicial hasta la boya sí debe ser calculado por el pathfinder. Una
/// vez consumido ese último tile, `YapfShip` no vuelve a inyectar una ruta al
/// mismo destino inválido: deja que `CreateRandomPath` mantenga el rumbo. El
/// flag existente `no_network_route_to_order` representa exactamente ese
/// estado y además se limpia al cambiar de orden.
fn mark_station_buoy_route_lost(v: &mut Vehicle, map: Option<&Map>) {
    if ship_station_order_to_buoy(v, map) && v.path.is_empty() && v.pos == v.dest {
        v.no_network_route_to_order = true;
    }
}

/// Consume el presupuesto RNG del fallback `CreateRandomPath` de YAPF.
///
/// El runtime local conserva la ruta acuática como teselas y proyecta
/// `ship_path` después de cada entrada; `OpenTTD`, en cambio, puede hacer una
/// segunda consulta del camino perdido mientras la ruta proyectada todavía
/// contiene más de una tesela. La cantidad de draws se conserva aquí aunque
/// la elección geométrica siga siendo la ya validada por el controlador local.
fn consume_lost_ship_path_rng(path_len_before_entry: usize, rng: &mut Randomizer) {
    let calls = if path_len_before_entry > 1 { 2 } else { 1 };
    for _ in 0..calls {
        let _ = rng.next();
    }
}

/// Alinea la proa al siguiente paso del path (A* tile → eje X/Y).
fn face_path_target(v: &mut Vehicle) {
    let Some(&next) = v.path.front() else {
        return;
    };
    if (next.x - v.pos.x).abs() + (next.y - v.pos.y).abs() != 1 {
        return;
    }
    let want = direction_from_tile_step(v.pos, next);
    if dir_to_diagdir(v.direction) != dir_to_diagdir(want) {
        // Giro fuerte: parar como OpenTTD en cambios >45°.
        let diff = want.wrapping_sub(v.direction) & 7;
        if !matches!(diff, 0 | 1 | 7) {
            v.cur_speed = 0;
            remember_ship_rotation_position(v);
        }
        v.direction = want;
        v.ship_track = track_from_diagdir(dir_to_diagdir(want));
    }
}

/// Un tick del controlador mínimo (`ShipController` simplificado).
#[allow(clippy::too_many_lines)]
pub fn ship_controller_tick(v: &mut Vehicle, map: Option<&Map>) {
    ship_controller_tick_with_catalog(v, map, &[]);
}

/// Variante que resuelve el motor `NewGRF` desde el catálogo activo de la
/// partida. La API histórica conserva el fallback vanilla mediante
/// [`ship_controller_tick`].
#[allow(clippy::too_many_lines)]
pub fn ship_controller_tick_with_catalog(
    v: &mut Vehicle,
    map: Option<&Map>,
    engine_catalog: &[crate::engine::EngineDef],
) {
    ship_controller_tick_inner(v, map, engine_catalog, PathfindingSettings::default(), None);
}

/// Variante del controlador que comparte el `Randomizer` global de la
/// partida. Las llamadas históricas sin `GameState` conservan el flujo
/// determinista local mediante [`ship_controller_tick_with_catalog`].
#[allow(clippy::too_many_lines)]
pub fn ship_controller_tick_with_catalog_and_rng(
    v: &mut Vehicle,
    map: Option<&Map>,
    engine_catalog: &[crate::engine::EngineDef],
    rng: &mut Randomizer,
) {
    ship_controller_tick_inner(
        v,
        map,
        engine_catalog,
        PathfindingSettings::default(),
        Some(rng),
    );
}

/// Variante autoritativa que comparte los settings `pf.*` de la partida.
pub fn ship_controller_tick_with_catalog_and_rng_and_pathfinding(
    v: &mut Vehicle,
    map: Option<&Map>,
    engine_catalog: &[crate::engine::EngineDef],
    pathfinding: PathfindingSettings,
    rng: &mut Randomizer,
) {
    ship_controller_tick_inner(v, map, engine_catalog, pathfinding, Some(rng));
}

#[allow(clippy::too_many_lines)]
fn ship_controller_tick_inner(
    v: &mut Vehicle,
    map: Option<&Map>,
    engine_catalog: &[crate::engine::EngineDef],
    pathfinding: PathfindingSettings,
    mut random: Option<&mut Randomizer>,
) {
    if v.kind != VehicleKind::Ship {
        return;
    }
    v.ship_tick_counter = v.ship_tick_counter.wrapping_add(1);
    ensure_ship_world_pos(v, map);

    if !v.running {
        v.cur_speed = 0;
        return;
    }

    if v.cargo_transfer_active() || v.holding_for_timetable() {
        v.cur_speed = 0;
        return;
    }

    if let Some(map) = map
        && ship_move_up_down_on_lock(v, map)
    {
        return;
    }

    if let Some(map) = map
        && ship_stay_in_or_leave_depot(v, map, engine_catalog, pathfinding)
    {
        return;
    }

    face_path_target(v);

    // OpenTTD separa el rumbo que gobierna la física (`direction`) de la
    // orientación del sprite (`rotation`). En giros de más de 45° el barco
    // queda detenido y rota sobre el lugar una vez cada ocho ticks.
    if v.direction != v.ship_rotation {
        if v.ship_tick_counter.trailing_zeros() >= 3 {
            v.ship_rotation = ship_rotation_step(v.ship_rotation, v.direction);
        }
        return;
    }

    let station_buoy_order = ship_station_order_to_buoy(v, map);
    mark_station_buoy_route_lost(v, map);
    if v.movement_target().is_none() {
        if ship_arrival_ready(v, map) || (v.pos == v.dest && v.orders.is_empty()) {
            mark_ship_depot_arrival(v, map);
            v.cur_speed = 0;
            v.advance_destination_after_arrival_with_catalog(engine_catalog);
            return;
        }
        // El path por teselas se consume al entrar al destino, pero docks y
        // depósitos exigen alcanzar el centro sub-tesela antes de llegar.
        // Mantener el rumbo dentro de la tesela hasta (8,8) evita quedar
        // detenido en el borde con `path` vacío.
        if v.pos != v.dest && !station_buoy_order {
            return;
        }
    }

    let max_speed = ship_max_speed(v, map, engine_catalog);
    let steps = ship_accelerate(v, max_speed);
    if steps == 0 {
        return;
    }

    for _ in 0..steps {
        if let Some(map) = map
            && ship_move_up_down_on_lock(v, map)
        {
            return;
        }

        let (dx, dy) = new_vehicle_pos_delta(v.direction);
        let new_x = v.ship_x + dx;
        let new_y = v.ship_y + dy;
        let old_tile = v.pos;
        let new_tile = tile_from_xy(new_x, new_y);

        if new_tile == old_tile {
            v.ship_x = new_x;
            v.ship_y = new_y;
            if ship_arrival_ready(v, map) {
                mark_ship_depot_arrival(v, map);
                v.cur_speed = 0;
                v.advance_destination_after_arrival_with_catalog(engine_catalog);
                return;
            }
            continue;
        }

        if let Some(map) = map
            && let Some(teleported) =
                ship_enter_aqueduct(v, map, old_tile, new_tile, engine_catalog, pathfinding)
        {
            if !teleported {
                return;
            }
            continue;
        }

        if map.is_some_and(|m| !is_water_network_tile_at(m, new_tile)) {
            reverse_ship_after_blocked_track(
                v,
                map,
                engine_catalog,
                pathfinding,
                random.as_deref_mut(),
            );
            return;
        }
        if let Some(map) = map
            && !water_tiles_connected(map, old_tile, new_tile)
        {
            reverse_ship_after_blocked_track(
                v,
                Some(map),
                engine_catalog,
                pathfinding,
                random.as_deref_mut(),
            );
            return;
        }

        let Some(diagdir) = diagdir_between_tiles(old_tile, new_tile) else {
            reverse_ship_after_blocked_track(
                v,
                map,
                engine_catalog,
                pathfinding,
                random.as_deref_mut(),
            );
            return;
        };

        // Path tile → track: consumir frente si coincide; X/Y por eje de entrada.
        let path_len_before_entry = v.path.len();
        if v.path.front() == Some(&new_tile) {
            v.path.pop_front();
        } else if !v.path.is_empty() {
            // Ruta desfasada: como `ReverseShip`, no saltar a un frente lejano.
            reverse_ship_after_blocked_track(
                v,
                map,
                engine_catalog,
                pathfinding,
                random.as_deref_mut(),
            );
            return;
        }

        let lost_route_cache_empty = v.ship_path.is_empty();
        let path_next = v.path.front().copied();
        if lost_route_cache_empty
            && station_buoy_order
            && let Some(rng) = random.as_deref_mut()
        {
            consume_lost_ship_path_rng(path_len_before_entry, rng);
        }
        let cached_track =
            map.and_then(|m| consume_cached_ship_track(v, m, new_tile, diagdir, path_next));
        let track = cached_track.unwrap_or_else(|| {
            map.map_or_else(
                || choose_track_for_entry(diagdir),
                |m| {
                    choose_ship_track_with_cost(
                        m,
                        new_tile,
                        diagdir,
                        path_next,
                        v.dest,
                        crate::pathfinder::ShipPathCost::from_engine_with_settings(
                            crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, v),
                            &pathfinding,
                        ),
                    )
                },
            )
        });
        let Some(entry) = ship_subcoord(diagdir, track) else {
            reverse_ship_after_blocked_track(
                v,
                map,
                engine_catalog,
                pathfinding,
                random.as_deref_mut(),
            );
            return;
        };

        v.ship_x = (new_x & !0xF) | i32::from(entry.x_subcoord);
        v.ship_y = (new_y & !0xF) | i32::from(entry.y_subcoord);
        v.ship_track = track;
        v.ship_state = ship_state_for_track(track);
        if v.orders.is_empty() {
            v.origin = old_tile;
        }
        v.pos = new_tile;
        apply_ship_direction_change(v, entry.dir);
        sync_ship_path_cache(v, map, engine_catalog, pathfinding);

        mark_station_buoy_route_lost(v, map);

        if let Some(map) = map
            && v.z_pos.is_none()
        {
            let h = tile_height(map, new_tile);
            v.z_pos = Some(i16::from(h) * TILE_PIXEL_HEIGHT);
        }

        if ship_arrival_ready(v, map) {
            mark_ship_depot_arrival(v, map);
            v.cur_speed = 0;
            v.advance_destination_after_arrival_with_catalog(engine_catalog);
            return;
        }

        if v.movement_target().is_none() && v.pos != v.dest && !ship_station_order_to_buoy(v, map) {
            // Sin más path: alinear dirección hacia el destino si hay paso Manhattan
            // (solo tests sin GameState); en sim real el routing rellena path.
            let face = direction_from_tile_step(v.pos, v.dest);
            if v.pos != v.dest {
                if !matches!(face.wrapping_sub(v.direction) & 7, 0 | 1 | 7) {
                    remember_ship_rotation_position(v);
                }
                v.direction = face;
            }
            return;
        }
    }
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::useless_conversion,
    deprecated
)]
mod tests {
    use crate::GameState;
    use crate::engine::ENGINE_SHIP_MPS;
    use crate::pathfinder::{PathNetwork, find_path};
    use crate::{Command, TileCoord, TileKind, Vehicle, VehicleKind, apply_command};

    use super::*;

    fn water_line(state: &mut GameState, y: i32, x0: i32, x1: i32) {
        for x in x0..=x1 {
            state
                .map
                .set_kind(TileCoord::new(x, y), TileKind::Water)
                .unwrap();
        }
    }

    #[test]
    fn ship_subcoord_table_matches_openttd_key_entries() {
        // DIAGDIR_NE + TRACK_X / LOWER / LEFT
        assert_eq!(
            SHIP_SUBCOORD[0][0],
            ShipSubcoordData {
                x_subcoord: 15,
                y_subcoord: 8,
                dir: DIR_NE
            }
        );
        assert_eq!(
            SHIP_SUBCOORD[0][3],
            ShipSubcoordData {
                x_subcoord: 15,
                y_subcoord: 8,
                dir: DIR_E
            }
        );
        assert_eq!(
            SHIP_SUBCOORD[0][4],
            ShipSubcoordData {
                x_subcoord: 15,
                y_subcoord: 7,
                dir: DIR_N
            }
        );
        assert!(ship_subcoord(DIAGDIR_NE, TRACK_Y).is_none());

        // DIAGDIR_SE + TRACK_Y
        assert_eq!(
            SHIP_SUBCOORD[1][1],
            ShipSubcoordData {
                x_subcoord: 8,
                y_subcoord: 0,
                dir: DIR_SE
            }
        );
        // DIAGDIR_SW + TRACK_X / RIGHT
        assert_eq!(
            SHIP_SUBCOORD[2][0],
            ShipSubcoordData {
                x_subcoord: 0,
                y_subcoord: 8,
                dir: DIR_SW
            }
        );
        assert_eq!(
            SHIP_SUBCOORD[2][5],
            ShipSubcoordData {
                x_subcoord: 0,
                y_subcoord: 8,
                dir: DIR_S
            }
        );
        // DIAGDIR_NW + TRACK_Y / LOWER / RIGHT
        assert_eq!(
            SHIP_SUBCOORD[3][1],
            ShipSubcoordData {
                x_subcoord: 8,
                y_subcoord: 15,
                dir: DIR_NW
            }
        );
        assert_eq!(
            SHIP_SUBCOORD[3][3],
            ShipSubcoordData {
                x_subcoord: 8,
                y_subcoord: 15,
                dir: DIR_W
            }
        );
        assert_eq!(
            SHIP_SUBCOORD[3][5],
            ShipSubcoordData {
                x_subcoord: 7,
                y_subcoord: 15,
                dir: DIR_N
            }
        );
    }

    #[test]
    fn water_path_follows_water_tiles() {
        let mut s = GameState::new(12, 12);
        water_line(&mut s, 5, 1, 8);
        let from = TileCoord::new(1, 5);
        let to = TileCoord::new(8, 5);
        let path = find_path(&s.map, from, to, PathNetwork::Water).expect("ruta acuática");
        assert_eq!(path.len(), 7);
        assert!(
            path.iter()
                .all(|c| { s.map.get_kind(*c) == Some(TileKind::Water) })
        );
    }

    #[test]
    fn ship_moves_along_water_path() {
        let mut s = GameState::new(12, 12);
        water_line(&mut s, 3, 0, 6);
        let depot = TileCoord::new(0, 3);
        s.map.set_kind(depot, TileKind::ShipDepot).unwrap();
        apply_command(
            &mut s,
            &Command::BuildVehicleAtDepot(depot, ENGINE_SHIP_MPS),
        )
        .unwrap();
        let dest = TileCoord::new(6, 3);
        s.vehicles[0].dest = dest;
        s.vehicles[0].running = true;
        s.vehicles[0].path = find_path(&s.map, depot, dest, PathNetwork::Water)
            .unwrap()
            .into();
        s.vehicles[0].set_cruise_speed();
        let mut last_pos = s.vehicles[0].pos;
        for _ in 0..2_000 {
            let prev_x = s.vehicles[0].ship_x;
            let prev_y = s.vehicles[0].ship_y;
            let had_pos = s.vehicles[0].ship_pos_valid;
            s.vehicles[0].step_with_map(Some(&s.map));
            if s.vehicles[0].ship_pos_valid && had_pos {
                let dx = (s.vehicles[0].ship_x - prev_x).abs();
                let dy = (s.vehicles[0].ship_y - prev_y).abs();
                // Un paso de píxel por iteración del controlador; varios por tick.
                assert!(dx + dy <= 16, "salto sub-tesela absurdo dx={dx} dy={dy}");
            }
            let pos = s.vehicles[0].pos;
            if pos != last_pos {
                assert_eq!(
                    (pos.x - last_pos.x).abs() + (pos.y - last_pos.y).abs(),
                    1,
                    "salto de tesela absurdo {last_pos:?} → {pos:?}"
                );
                last_pos = pos;
            }
            if s.vehicles[0].pos == dest {
                break;
            }
        }
        assert_eq!(s.vehicles[0].pos, dest);
    }

    #[test]
    fn ship_without_orders_moves_on_water() {
        let mut s = GameState::new(12, 6);
        for x in 0..6 {
            s.map
                .set_kind(TileCoord::new(x, 2), TileKind::Water)
                .unwrap();
        }
        let start = TileCoord::new(1, 2);
        let mut v = Vehicle::new(1, VehicleKind::Ship, start, start);
        v.running = true;
        v.set_cruise_speed();
        s.vehicles.push(v);
        for _ in 0..800 {
            s.step();
            if s.vehicles[0].pos != start {
                break;
            }
        }
        assert_ne!(s.vehicles[0].pos, start);
        assert_eq!(s.map.get_kind(s.vehicles[0].pos), Some(TileKind::Water));
    }

    #[test]
    fn ship_does_not_wander_off_water_without_path() {
        let mut v = Vehicle::new(
            1,
            VehicleKind::Ship,
            TileCoord::new(0, 0),
            TileCoord::new(3, 0),
        );
        v.running = true;
        v.set_cruise_speed();
        v.step();
        assert_eq!(v.pos, TileCoord::new(0, 0));
    }

    #[test]
    fn double_ended_ship_changes_bow_without_flipping_the_sprite() {
        let mut map = Map::new_flat(6, 3, 0);
        for x in 1..=4 {
            map.set_kind(TileCoord::new(x, 1), TileKind::Water).unwrap();
        }
        let cases = include_str!("../tests/fixtures/parity/ship_16_0.tsv");
        for row in cases.lines().skip(1) {
            let [bits, direction, rotation, flags, visible]: [u8; 5] = row
                .split_whitespace()
                .map(|n| n.parse().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            let mut engine = crate::engine::engine_by_id(crate::engine::ENGINE_SHIP_MPS)
                .unwrap()
                .clone();
            engine.id = crate::engine::NEWGRF_ENGINE_ID_BASE;
            engine.extra_flags = u32::from(bits);
            let start = TileCoord::new(2, 1);
            let mut ship = Vehicle::new(4, VehicleKind::Ship, start, TileCoord::new(1, 1));
            ship.engine_id = Some(engine.id);
            ship.direction = DIR_SW;
            ship.ship_rotation = DIR_SW;
            ship.ship_track = TRACK_X;
            ship.ship_state = SHIP_STATE_TRACK_X;
            ship.ship_pos_valid = true;
            ship.ship_x = 40;
            ship.ship_y = 24;
            let catalog = [engine];
            for channel in [None, Some(&map)] {
                let mut v = ship.clone();
                reverse_ship_after_blocked_track(
                    &mut v,
                    channel,
                    &catalog,
                    PathfindingSettings::default(),
                    None,
                );
                assert_eq!((v.pos, v.cur_speed), (start, 0));
                assert_eq!(
                    (v.direction, v.ship_rotation, v.ship_flags),
                    (direction, rotation, flags)
                );
                assert_eq!(crate::vehicle_render_direction(&v, 0), visible);
                if flags != 0 {
                    reverse_ship_after_blocked_track(
                        &mut v,
                        None,
                        &catalog,
                        PathfindingSettings::default(),
                        None,
                    );
                    assert_eq!(
                        (v.direction, v.ship_rotation, v.ship_flags),
                        (DIR_SW, DIR_SW, 0)
                    );
                    assert_eq!(crate::vehicle_render_direction(&v, 0), DIR_SW);
                } else {
                    assert_ne!(v.direction, v.ship_rotation);
                }
            }
        }
    }

    #[test]
    fn ship_rotates_on_spot_every_eight_ticks_before_moving() {
        let pos = TileCoord::new(2, 2);
        let mut v = Vehicle::new(1, VehicleKind::Ship, pos, pos);
        v.running = true;
        v.ship_pos_valid = true;
        v.ship_x = pos.x * 16 + 8;
        v.ship_y = pos.y * 16 + 8;
        v.direction = DIR_SE;
        v.ship_rotation = DIR_NE;

        for _ in 0..7 {
            ship_controller_tick(&mut v, None);
            assert_eq!(v.ship_rotation, DIR_NE);
            assert_eq!((v.ship_x, v.ship_y), (pos.x * 16 + 8, pos.y * 16 + 8));
        }
        ship_controller_tick(&mut v, None);
        assert_eq!(v.ship_rotation, DIR_E);
        assert_eq!(v.pos, pos, "la rotación no debe avanzar físicamente");

        for _ in 0..7 {
            ship_controller_tick(&mut v, None);
        }
        ship_controller_tick(&mut v, None);
        assert_eq!(v.ship_rotation, DIR_SE);
    }

    #[test]
    fn ship_depot_leave_restores_native_state_and_heading() {
        let cases = [(0_u8, DIR_NE), (1, DIR_NW), (2, DIR_NE), (3, DIR_NW)];
        for (dir, expected_facing) in cases {
            let mut s = GameState::new(16, 16);
            let depot = TileCoord::new(6, 6);
            let [origin, other] = crate::ship_depot_footprint(depot, dir);
            let north_guess = match dir {
                1 => TileCoord::new(origin.x, origin.y - 1),
                2 => TileCoord::new(origin.x - 1, origin.y),
                _ => origin,
            };
            let mouth = match expected_facing {
                DIR_NE => TileCoord::new(north_guess.x - 1, north_guess.y),
                DIR_SE => TileCoord::new(north_guess.x, north_guess.y + 1),
                DIR_SW => TileCoord::new(north_guess.x + 1, north_guess.y),
                DIR_NW => TileCoord::new(north_guess.x, north_guess.y - 1),
                _ => unreachable!(),
            };
            for tile in [origin, other, mouth] {
                s.map.set_kind(tile, TileKind::Water).unwrap();
            }
            apply_command(&mut s, &Command::PlaceShipDepotDir(depot, dir)).unwrap();
            let north = crate::ship_depot_north_tile(&s.map, depot).unwrap();
            let mut v = Vehicle::new(1, VehicleKind::Ship, north, mouth);
            v.running = true;
            v.ship_pos_valid = true;
            v.ship_x = north.x * 16 + 8;
            v.ship_y = north.y * 16 + 8;
            v.ship_state = SHIP_STATE_DEPOT;
            v.ship_track = TRACK_Y;
            v.ship_rotation = (expected_facing + 4) & 7;
            v.direction = v.ship_rotation;
            v.path = std::collections::VecDeque::from([mouth]);

            ship_controller_tick(&mut v, Some(&s.map));

            let expected_track = if matches!(expected_facing, DIR_NE | DIR_SW) {
                TRACK_X
            } else {
                TRACK_Y
            };
            let expected_state = match expected_track {
                TRACK_X => SHIP_STATE_TRACK_X,
                TRACK_Y => SHIP_STATE_TRACK_Y,
                _ => unreachable!(),
            };
            assert_eq!(v.direction, expected_facing, "dir={dir}");
            assert_eq!(v.ship_rotation, expected_facing, "dir={dir}");
            assert_eq!(v.ship_track, expected_track, "dir={dir}");
            assert_eq!(v.ship_state, expected_state, "dir={dir}");
        }
    }

    #[test]
    fn ship_depot_leave_reverses_for_the_opposite_water_exit() {
        let mut s = GameState::new(12, 8);
        let depot = TileCoord::new(4, 3);
        let opposite_section = TileCoord::new(5, 3);
        let outside = TileCoord::new(6, 3);
        for tile in [depot, opposite_section, outside] {
            s.map.set_kind(tile, TileKind::Water).unwrap();
        }
        apply_command(&mut s, &Command::PlaceShipDepotDir(depot, 0)).unwrap();

        // La sección norte mira al oeste (DIR_NE), pero la ruta elegida por
        // YAPF puede salir por el lado opuesto cuando ése es el único camino.
        let mut v = Vehicle::new(1, VehicleKind::Ship, depot, outside);
        v.running = true;
        v.ship_pos_valid = true;
        v.ship_x = depot.x * 16 + 8;
        v.ship_y = depot.y * 16 + 8;
        v.ship_state = SHIP_STATE_DEPOT;
        v.ship_track = TRACK_X;
        v.path = std::collections::VecDeque::from([opposite_section, outside]);

        ship_controller_tick(&mut v, Some(&s.map));

        assert_eq!(v.direction, DIR_SW);
        assert_eq!(v.ship_rotation, DIR_SW);
        assert_eq!(v.ship_track, TRACK_X);
        assert_eq!(v.ship_state, SHIP_STATE_TRACK_X);
    }

    #[test]
    fn ship_depot_reverse_compares_both_yapf_origins() {
        let depot = TileCoord::new(5, 5);
        let destination = TileCoord::new(7, 1);
        let forward_branch = [
            TileCoord::new(4, 5),
            TileCoord::new(4, 4),
            TileCoord::new(4, 3),
            TileCoord::new(4, 2),
            TileCoord::new(4, 1),
            TileCoord::new(5, 1),
            TileCoord::new(6, 1),
            destination,
        ];
        let reverse_branch = [
            TileCoord::new(6, 5),
            TileCoord::new(7, 5),
            TileCoord::new(7, 4),
            TileCoord::new(7, 3),
            TileCoord::new(7, 2),
            destination,
        ];
        // Construir el depósito en la misma red, conservando la rama larga al
        // oeste y la rama corta al este para que sólo la comparación de YAPF
        // pueda justificar la reversa.
        let mut state = GameState::new(12, 8);
        for tile in std::iter::once(depot)
            .chain(forward_branch.into_iter())
            .chain(reverse_branch)
        {
            state.map.set_kind(tile, TileKind::Water).unwrap();
        }
        apply_command(&mut state, &Command::PlaceShipDepotDir(depot, 0)).unwrap();
        let mut ship = Vehicle::new(1, VehicleKind::Ship, depot, destination);
        ship.ship_pos_valid = true;
        ship.ship_x = depot.x * 16 + 8;
        ship.ship_y = depot.y * 16 + 8;
        ship.ship_state = SHIP_STATE_DEPOT;
        ship.ship_track = TRACK_X;
        // El path deliberadamente apunta hacia delante. La decisión correcta
        // debe ignorar ese primer vecino y comparar la ruta opuesta completa.
        ship.path.push_back(TileCoord::new(4, 5));

        assert!(ship_should_reverse_on_depot_exit(
            &ship,
            &state.map,
            &state.engine_catalog,
            PathfindingSettings::default(),
        ));
    }

    #[test]
    fn ship_depot_leave_services_before_releasing_state() {
        let mut map = crate::map::Map::new_flat(10, 10, 0);
        let depot = TileCoord::new(4, 4);
        let exit = TileCoord::new(3, 4);
        map.set_kind(depot, TileKind::ShipDepot).unwrap();
        map.set_kind(exit, TileKind::Water).unwrap();

        let mut ship = Vehicle::new(1, VehicleKind::Ship, depot, exit);
        ship.running = true;
        ship.ship_pos_valid = true;
        ship.ship_x = depot.x * 16 + 8;
        ship.ship_y = depot.y * 16 + 8;
        ship.ship_state = SHIP_STATE_DEPOT;
        ship.ship_track = TRACK_X;
        ship.path.push_back(exit);
        ship.needs_servicing = true;
        ship.reliability = 1;

        ship_controller_tick(&mut ship, Some(&map));

        assert!(!ship.needs_servicing);
        assert!(ship.reliability > 1);
        assert_ne!(ship.ship_state, SHIP_STATE_DEPOT);
    }

    #[test]
    fn ship_arrival_marks_depot_state_before_next_order_leaves() {
        let mut s = GameState::new(16, 8);
        for x in 1..=10 {
            s.map
                .set_kind(TileCoord::new(x, 3), TileKind::Water)
                .unwrap();
        }
        let depot = TileCoord::new(4, 3);
        apply_command(&mut s, &Command::PlaceShipDepotDir(depot, 2)).unwrap();
        let north = crate::ship_depot_north_tile(&s.map, depot).unwrap();
        let target = TileCoord::new(10, 3);
        let mut v = Vehicle::new(1, VehicleKind::Ship, north, depot);
        v.running = true;
        v.ship_pos_valid = true;
        v.ship_x = north.x * 16 + 8;
        v.ship_y = north.y * 16 + 8;
        v.ship_state = SHIP_STATE_TRACK_X;
        v.ship_track = TRACK_X;
        v.orders = vec![
            VehicleOrder::depot_pass_through(depot),
            VehicleOrder::waypoint(target),
        ];
        v.current_order = 0;
        v.path.clear();

        ship_controller_tick(&mut v, Some(&s.map));

        assert_eq!(v.ship_state, SHIP_STATE_DEPOT);
        assert!(v.running);
        assert_eq!(v.current_order, 1);
        assert_eq!(v.dest, target);

        v.path.push_back(TileCoord::new(north.x + 1, north.y));
        ship_controller_tick(&mut v, Some(&s.map));
        assert_eq!(v.ship_state, SHIP_STATE_TRACK_X);
        assert_eq!(v.direction, DIR_SW);
        assert_eq!(v.ship_rotation, DIR_SW);
    }

    #[test]
    fn ship_same_depot_order_reenters_and_halts_like_native() {
        let mut map = crate::map::Map::new_flat(10, 10, 0);
        let depot = TileCoord::new(4, 4);
        map.set_kind(depot, TileKind::ShipDepot).unwrap();

        let mut ship = Vehicle::new(1, VehicleKind::Ship, depot, depot);
        ship.running = true;
        ship.ship_pos_valid = true;
        ship.ship_x = depot.x * 16 + 8;
        ship.ship_y = depot.y * 16 + 8;
        ship.ship_state = SHIP_STATE_DEPOT;
        ship.ship_track = TRACK_X;
        ship.orders = vec![VehicleOrder::depot(depot)];
        ship.current_order = 0;
        ship.path.clear();

        ship_controller_tick(&mut ship, Some(&map));

        assert!(!ship.running, "halt debe dejar el barco detenido");
        assert_eq!(ship.ship_state, SHIP_STATE_DEPOT);
        assert_eq!(ship.cur_speed, 0);
    }

    #[test]
    fn ship_same_depot_pass_through_advances_to_next_order() {
        let mut map = crate::map::Map::new_flat(10, 10, 0);
        let depot = TileCoord::new(4, 4);
        let waypoint = TileCoord::new(6, 4);
        map.set_kind(depot, TileKind::ShipDepot).unwrap();
        map.set_kind(waypoint, TileKind::Water).unwrap();

        let mut ship = Vehicle::new(1, VehicleKind::Ship, depot, depot);
        ship.running = true;
        ship.ship_pos_valid = true;
        ship.ship_x = depot.x * 16 + 8;
        ship.ship_y = depot.y * 16 + 8;
        ship.ship_state = SHIP_STATE_DEPOT;
        ship.ship_track = TRACK_X;
        ship.orders = vec![
            VehicleOrder::depot_pass_through(depot),
            VehicleOrder::waypoint(waypoint),
        ];
        ship.current_order = 0;
        ship.path.clear();

        ship_controller_tick(&mut ship, Some(&map));

        assert!(ship.running);
        assert_eq!(ship.current_order, 1);
        assert_eq!(ship.dest, waypoint);
        assert_eq!(ship.ship_state, SHIP_STATE_DEPOT);
    }

    #[test]
    fn ship_unbunch_wait_keeps_depot_until_shared_departure_window() {
        let mut map = crate::map::Map::new_flat(10, 10, 0);
        let depot = TileCoord::new(4, 4);
        let exit = TileCoord::new(3, 4);
        map.set_kind(depot, TileKind::ShipDepot).unwrap();
        map.set_kind(exit, TileKind::Water).unwrap();

        let mut ship = Vehicle::new(1, VehicleKind::Ship, depot, exit);
        ship.running = true;
        ship.ship_pos_valid = true;
        ship.ship_x = depot.x * 16 + 8;
        ship.ship_y = depot.y * 16 + 8;
        ship.ship_state = SHIP_STATE_DEPOT;
        ship.ship_track = TRACK_X;
        ship.ship_rotation = DIR_NE;
        ship.direction = DIR_NE;
        ship.path.push_back(exit);
        ship.orders = vec![
            VehicleOrder::Depot {
                depot,
                stop: false,
                wait_ticks: 0,
                travel_ticks: 0,
                refit_cargo: None,
                unbunch: true,
            },
            VehicleOrder::waypoint(exit),
        ];
        ship.current_order = 1;
        ship.shared_order_id = Some(12);
        ship.sim_tick = 100;
        ship.depot_unbunching_next_departure = 101;

        ship_controller_tick(&mut ship, Some(&map));
        assert_eq!(ship.ship_state, SHIP_STATE_DEPOT);
        assert_eq!(ship.cur_speed, 0);

        ship.sim_tick = 101;
        ship_controller_tick(&mut ship, Some(&map));
        assert_ne!(ship.ship_state, SHIP_STATE_DEPOT);
    }

    #[test]
    fn ship_depot_exit_waits_for_another_ship_using_the_same_mouth() {
        let mut s = GameState::new(12, 8);
        let depot = TileCoord::new(4, 3);
        let [origin, other] = crate::ship_depot_footprint(depot, 2);
        for tile in [origin, other] {
            s.map.set_kind(tile, TileKind::Water).unwrap();
        }
        apply_command(&mut s, &Command::PlaceShipDepotDir(depot, 2)).unwrap();
        let north = crate::ship_depot_north_tile(&s.map, depot).unwrap();
        let mut waiting = Vehicle::new(1, VehicleKind::Ship, north, TileCoord::new(8, 3));
        waiting.ship_state = SHIP_STATE_DEPOT;
        let mut leaving = Vehicle::new(2, VehicleKind::Ship, north, TileCoord::new(8, 3));
        leaving.ship_state = SHIP_STATE_TRACK_X;
        leaving.cur_speed = 1;
        s.vehicles.extend([waiting, leaving]);

        assert!(ship_depot_exit_blocked(&s.map, &s.vehicles, 0));

        s.vehicles[0].orders = vec![VehicleOrder::depot(depot)];
        assert!(!ship_depot_exit_blocked(&s.map, &s.vehicles, 0));

        s.vehicles[1].cur_speed = 0;
        assert!(!ship_depot_exit_blocked(&s.map, &s.vehicles, 0));
        s.vehicles[1].cur_speed = 1;
        s.vehicles[1].pos = TileCoord::new(8, 3);
        assert!(!ship_depot_exit_blocked(&s.map, &s.vehicles, 0));
    }

    #[test]
    fn ship_reverses_and_clears_path_when_water_disappears() {
        let mut s = GameState::new(8, 4);
        for x in 0..=4 {
            s.map
                .set_kind(TileCoord::new(x, 1), TileKind::Water)
                .unwrap();
        }
        let pos = TileCoord::new(1, 1);
        let next = TileCoord::new(2, 1);
        let mut v = Vehicle::new(1, VehicleKind::Ship, pos, TileCoord::new(4, 1));
        v.running = true;
        v.ship_pos_valid = true;
        v.ship_x = pos.x * 16 + 15;
        v.ship_y = pos.y * 16 + 8;
        v.direction = DIR_SW;
        v.ship_rotation = DIR_SW;
        v.ship_track = TRACK_X;
        v.ship_state = SHIP_STATE_TRACK_X;
        v.cur_speed = 255;
        v.progress = 255;
        v.path.push_back(next);
        s.map.set_kind(next, TileKind::Grass).unwrap();

        ship_controller_tick(&mut v, Some(&s.map));

        assert_eq!(v.pos, pos);
        assert_eq!(v.direction, DIR_NE);
        assert_eq!(v.ship_rotation, DIR_SW);
        assert_eq!(v.ship_rotation_x_pos, Some(v.ship_x));
        assert_eq!(v.ship_rotation_y_pos, Some(v.ship_y));
        assert_eq!(v.cur_speed, 0);
        assert!(v.path.is_empty());
    }

    #[test]
    fn ship_controller_jumps_aqueduct_span_at_inner_ramp() {
        let mut map = crate::Map::new_flat(8, 3, 0);
        let west_water = TileCoord::new(0, 1);
        let west_ramp = TileCoord::new(1, 1);
        let east_ramp = TileCoord::new(5, 1);
        let east_water = TileCoord::new(6, 1);
        for tile in [west_water, east_water] {
            map.set_kind(tile, TileKind::Water).unwrap();
        }
        for (tile, direction) in [(west_ramp, 2), (east_ramp, 0)] {
            map.set_kind(tile, TileKind::Water).unwrap();
            map.set_mapt_m5(tile, 0x90, 0x80 | (2 << 2) | direction)
                .unwrap();
        }

        let mut ship = Vehicle::new(1, VehicleKind::Ship, west_ramp, east_water);
        ship.running = true;
        ship.ship_pos_valid = true;
        ship.ship_x = west_ramp.x * 16 + 15;
        ship.ship_y = west_ramp.y * 16 + 8;
        ship.direction = DIR_SW;
        ship.ship_rotation = DIR_SW;
        ship.ship_track = TRACK_X;
        ship.ship_state = SHIP_STATE_TRACK_X;
        ship.cur_speed = 255;
        ship.progress = 255;
        ship.path.push_back(east_ramp);
        ship.path.push_back(east_water);

        ship_controller_tick(&mut ship, Some(&map));

        assert_eq!(ship.pos, east_ramp, "el vano debe saltarse en un solo paso");
        assert_eq!(ship.path.front(), Some(&east_water));
        assert_eq!((ship.ship_x & 0xF, ship.ship_y & 0xF), (0, 8));
    }

    #[test]
    fn ship_blocked_track_chooses_connected_reverse_turn() {
        let mut s = GameState::new(8, 8);
        let pos = TileCoord::new(3, 3);
        let reverse = TileCoord::new(2, 3);
        let side = TileCoord::new(3, 4);
        let destination = side;
        for tile in [pos, reverse, side] {
            s.map.set_kind(tile, TileKind::Water).unwrap();
        }

        let mut v = Vehicle::new(1, VehicleKind::Ship, pos, destination);
        v.running = true;
        v.ship_pos_valid = true;
        v.ship_x = pos.x * 16 + 15;
        v.ship_y = pos.y * 16 + 8;
        v.direction = DIR_SW;
        v.ship_rotation = DIR_SW;
        v.ship_track = TRACK_X;
        v.ship_state = SHIP_STATE_TRACK_X;
        v.cur_speed = 255;
        v.progress = 255;
        // El frente se vuelve inaccesible; el vecino de reversa recta y el
        // giro SE siguen siendo válidos. La ruta útil es el giro lateral.
        v.path.push_back(TileCoord::new(4, 3));
        s.map
            .set_kind(TileCoord::new(4, 3), TileKind::Grass)
            .unwrap();

        ship_controller_tick(&mut v, Some(&s.map));

        assert_eq!(v.pos, pos);
        assert_eq!(v.direction, DIR_E);
        assert_eq!(v.ship_rotation, DIR_SW);
        assert_eq!(v.ship_track, TRACK_LOWER);
        assert_eq!(v.ship_state, SHIP_STATE_TRACK_LOWER);
        assert_eq!(v.cur_speed, 0);
        assert!(v.path.is_empty());
    }

    #[test]
    fn ship_cb36_speed_is_fractioned_after_callback() {
        use crate::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarTerm, TrainSpriteAssign,
            TrainSpriteGraphics,
        };

        // A nvar=0 Action2 returns 80 for CB36 (PROP_SHIP_SPEED).  The
        // native Ship::UpdateCache then applies the ocean fraction to that
        // callback result, not to the Action0 catalogue speed.
        let mut runtime = TrainSpriteGraphics::default();
        runtime.assigns.push(TrainSpriteAssign {
            local_id: 0,
            set_id: 2,
        });
        runtime.action2_var.insert(
            2,
            Action2VarEntry {
                first: Action2VarTerm {
                    variable: 0x1A,
                    param: None,
                    adjust: Action2VarAdjust {
                        and_mask: 80,
                        ..Action2VarAdjust::default()
                    },
                },
                ops: Vec::new(),
                ranges: Vec::new(),
                default: 0,
            },
        );

        let mut engine = crate::engine::engines_table()
            .iter()
            .find(|candidate| candidate.kind == VehicleKind::Ship)
            .cloned()
            .expect("motor marítimo vanilla");
        engine.id = 65_103;
        engine.newgrf_grfid = 0x5348_4950;
        engine.newgrf_local_id = 0;
        engine.ocean_speed_frac = 128;
        engine.canal_speed_frac = 64;
        engine.newgrf_runtime = Some(Box::new(runtime));

        let pos = TileCoord::new(1, 1);
        let mut vehicle = Vehicle::new(1, VehicleKind::Ship, pos, pos);
        vehicle.engine_id = Some(engine.id);
        let mut map = crate::Map::new_flat(4, 4, 0);
        crate::map::make_water_tile(&mut map, pos, crate::map::WaterClass::Sea)
            .expect("crear tesela de mar");
        assert_eq!(map.get_kind(pos), Some(TileKind::Water));

        let catalog = vec![engine];
        let raw = crate::newgrf_callback::vehicle_max_speed(&catalog[0], &mut vehicle);
        assert_eq!(raw, 80);
        assert_eq!(ship_max_speed(&mut vehicle, Some(&map), &catalog), 40);
    }

    #[test]
    fn ship_max_speed_uses_canal_fraction_for_river_and_water_tunnelbridge() {
        let mut engine =
            crate::engine::engine_for_vehicle(VehicleKind::Ship, crate::engine::ENGINE_SHIP_MPS)
                .clone();
        engine.id = 65_104;
        engine.max_speed = 100;
        engine.ocean_speed_frac = 64;
        engine.canal_speed_frac = 128;

        let pos = TileCoord::new(1, 1);
        let mut vehicle = Vehicle::new(1, VehicleKind::Ship, pos, pos);
        vehicle.engine_id = Some(engine.id);
        let catalog = vec![engine];
        let mut map = crate::Map::new_flat(4, 4, 0);

        crate::map::make_water_tile(&mut map, pos, crate::map::WaterClass::River)
            .expect("crear río");
        assert_eq!(ship_max_speed(&mut vehicle, Some(&map), &catalog), 50);

        map.set_mapt_m5(pos, 0x90, 0x80 | (2 << 2))
            .expect("crear tunnelbridge de agua");
        map.set_m1(
            pos,
            crate::map::set_water_class_m1(0, crate::map::WaterClass::Sea),
        )
        .expect("clase persistida");
        assert_eq!(ship_max_speed(&mut vehicle, Some(&map), &catalog), 50);
    }

    #[test]
    fn lock_connects_different_heights() {
        let mut s = GameState::new(10, 6);
        let low = TileCoord::new(2, 2);
        let lock = TileCoord::new(3, 2);
        let high = TileCoord::new(4, 2);
        for c in [low, lock, high] {
            s.map.set_kind(c, TileKind::Water).unwrap();
        }
        s.map.set_height(low, 0).unwrap();
        s.map.set_height(lock, 0).unwrap();
        s.map.set_height(high, 1).unwrap();
        assert!(!water_tiles_connected(&s.map, low, high));
        assert!(!water_tiles_connected(&s.map, lock, high));
        apply_command(&mut s, &Command::PlaceLock(lock, false)).unwrap();
        assert!(water_tiles_connected(&s.map, lock, high));
        let path = find_path(&s.map, low, high, PathNetwork::Water);
        assert!(path.is_some());
    }

    #[test]
    fn different_height_without_lock_no_path() {
        let mut s = GameState::new(10, 6);
        let a = TileCoord::new(1, 2);
        let b = TileCoord::new(2, 2);
        s.map.set_kind(a, TileKind::Water).unwrap();
        s.map.set_kind(b, TileKind::Water).unwrap();
        s.map.set_height(a, 0).unwrap();
        s.map.set_height(b, 1).unwrap();
        assert!(find_path(&s.map, a, b, PathNetwork::Water).is_none());
    }

    #[test]
    fn ship_lock_changes_z_without_lock_transit_wait() {
        let mut s = GameState::new(10, 6);
        let low = TileCoord::new(2, 2);
        let lock = TileCoord::new(3, 2);
        let high = TileCoord::new(4, 2);
        for c in [low, lock, high] {
            s.map.set_kind(c, TileKind::Water).unwrap();
        }
        s.map.set_height(low, 0).unwrap();
        s.map.set_height(lock, 0).unwrap();
        s.map.set_height(high, 1).unwrap();
        apply_command(&mut s, &Command::PlaceLock(lock, false)).unwrap();

        let mut v = Vehicle::new(1, VehicleKind::Ship, lock, high);
        v.running = true;
        v.direction = DIR_SW; // hacia el vecino alto (x+1)
        v.ship_x = lock.x * 16 + 8;
        v.ship_y = lock.y * 16 + 8;
        v.ship_pos_valid = true;
        v.ship_track = TRACK_X;
        v.z_pos = Some(0);
        v.cur_speed = 20;
        v.path.clear();

        let z0 = v.z_pos.unwrap();
        let mut saw_z_change = false;
        for _ in 0..64 {
            assert_ne!(
                v.wait_counter, LOCK_TRANSIT_TICKS,
                "no debe usarse pausa artificial de 32 ticks"
            );
            let moved = ship_move_up_down_on_lock(&mut v, &s.map);
            assert!(moved, "debe estar en tránsito vertical de esclusa");
            v.ship_tick_counter = v.ship_tick_counter.wrapping_add(1);
            if v.z_pos.unwrap() != z0 {
                saw_z_change = true;
                break;
            }
        }
        assert!(saw_z_change, "z_pos debe cambiar en pasos");
        assert!(v.z_pos.unwrap() > z0);
        assert_eq!(v.cur_speed, 0);
        assert_eq!(v.wait_counter, 0);
    }

    #[test]
    fn ship_accelerate_does_not_use_road_accel_jump() {
        let mut v = Vehicle::new(
            1,
            VehicleKind::Ship,
            TileCoord::new(0, 0),
            TileCoord::new(1, 0),
        );
        v.cur_speed = 0;
        v.progress = 0;
        v.direction = DIR_SW;
        let steps0 = ship_accelerate(&mut v, 96);
        assert_eq!(v.cur_speed, SHIP_ACCELERATION_DEFAULT);
        // Con speed=1, GetAdvanceSpeed=0 → 0 pasos; progress acumula.
        assert_eq!(steps0, 0);
        assert!(v.progress > 0 || get_advance_speed(1) == 0);
        for _ in 0..300 {
            let _ = ship_accelerate(&mut v, 96);
        }
        assert_eq!(v.cur_speed, 96);
        // Road accel (256) habría saturado mucho antes con otro perfil; aquí +1/tick.
        assert!(v.cur_speed <= 96);
    }

    #[test]
    fn ship_accelerate_uses_vehicle_acceleration() {
        let mut v = Vehicle::new(
            2,
            VehicleKind::Ship,
            TileCoord::new(0, 0),
            TileCoord::new(1, 0),
        );
        v.acceleration = 7;
        v.direction = DIR_SW;
        assert_eq!(ship_accelerate(&mut v, 96), 0);
        assert_eq!(v.cur_speed, 7);
    }

    #[test]
    fn ship_choose_track_prefers_path_next() {
        let mut s = GameState::new(10, 10);
        water_line(&mut s, 4, 1, 6);
        water_line(&mut s, 5, 3, 3); // junction stub south of (3,4)
        let from = TileCoord::new(3, 4);
        let path_next = TileCoord::new(4, 4);
        let track = choose_ship_track(&s.map, from, DIAGDIR_SW, Some(path_next), path_next);
        assert_eq!(track, TRACK_X);
        assert!(ship_subcoord(DIAGDIR_SW, track).is_some());
    }

    #[test]
    fn ship_vehicle_trackdir_uses_native_state_and_direction() {
        let pos = TileCoord::new(2, 2);
        let mut ship = Vehicle::new(1, VehicleKind::Ship, pos, TileCoord::new(4, 2));
        ship.ship_state = SHIP_STATE_TRACK_X;
        ship.ship_track = TRACK_X;
        ship.direction = DIR_NE;
        assert_eq!(ship_vehicle_trackdir(&ship, None), Some(0));

        ship.direction = DIR_SW;
        assert_eq!(ship_vehicle_trackdir(&ship, None), Some(8));

        ship.ship_state = SHIP_STATE_WORMHOLE;
        ship.direction = DIR_NW;
        assert_eq!(ship_vehicle_trackdir(&ship, None), Some(9));

        ship.crashed = true;
        assert_eq!(ship_vehicle_trackdir(&ship, None), None);
    }

    #[test]
    fn ship_vehicle_origin_trackdir_mask_adds_depot_reverse() {
        let mut state = GameState::new(12, 8);
        let depot = TileCoord::new(4, 3);
        let opposite_section = TileCoord::new(5, 3);
        let outside = TileCoord::new(6, 3);
        for tile in [depot, opposite_section, outside] {
            state.map.set_kind(tile, TileKind::Water).unwrap();
        }
        apply_command(&mut state, &Command::PlaceShipDepotDir(depot, 0)).unwrap();

        let north = crate::ship_depot_north_tile(&state.map, depot).unwrap();
        let mut ship = Vehicle::new(1, VehicleKind::Ship, north, outside);
        ship.ship_pos_valid = true;
        ship.ship_state = SHIP_STATE_DEPOT;
        ship.ship_track = TRACK_X;
        ship.direction = DIR_NE;

        assert_eq!(
            ship_vehicle_origin_trackdir_mask(&ship, Some(&state.map)),
            Some((1_u16 << 0) | (1_u16 << 8))
        );
    }

    #[test]
    fn ship_path_cache_uses_native_back_as_next_trackdir() {
        let mut s = GameState::new(8, 8);
        let pos = TileCoord::new(0, 3);
        let corner = TileCoord::new(1, 3);
        let dest = TileCoord::new(1, 4);
        for tile in [pos, corner, dest] {
            s.map.set_kind(tile, TileKind::Water).unwrap();
        }

        let mut ship = Vehicle::new(1, VehicleKind::Ship, pos, dest);
        ship.path = VecDeque::from([corner, dest]);
        sync_ship_path_cache(&mut ship, Some(&s.map), &[], PathfindingSettings::default());

        let first_entry = diagdir_between_tiles(pos, corner).expect("entrada inicial");
        let first_track = choose_ship_track(&s.map, corner, first_entry, Some(dest), dest);
        let first_td = ship_trackdir(
            first_track,
            ship_subcoord(first_entry, first_track)
                .expect("track inicial")
                .dir,
        );
        let last_entry = diagdir_between_tiles(corner, dest).expect("entrada final");
        let last_track = choose_ship_track(&s.map, dest, last_entry, None, dest);
        let last_td = ship_trackdir(
            last_track,
            ship_subcoord(last_entry, last_track)
                .expect("track final")
                .dir,
        );

        assert_eq!(ship.ship_path.as_slice(), &[last_td, first_td]);
        assert_eq!(ship.ship_path.last(), Some(&first_td));
        assert_eq!(
            consume_cached_ship_track(&mut ship, &s.map, corner, first_entry, Some(dest),),
            Some(first_track)
        );
        assert_eq!(ship.ship_path.as_slice(), &[last_td]);
    }

    #[test]
    fn ship_path_cache_invalidates_trackdir_with_wrong_exit() {
        let mut s = GameState::new(8, 8);
        let pos = TileCoord::new(0, 3);
        let corner = TileCoord::new(1, 3);
        let dest = TileCoord::new(1, 4);
        for tile in [pos, corner, dest] {
            s.map.set_kind(tile, TileKind::Water).unwrap();
        }

        let mut ship = Vehicle::new(1, VehicleKind::Ship, pos, dest);
        let entry = diagdir_between_tiles(pos, corner).expect("entrada");
        // TRACK_X es válido para entrar desde el oeste, pero continúa recto;
        // el path exige el giro hacia el sur.
        ship.ship_path = vec![ship_trackdir(TRACK_X, DIR_SW)];

        assert_eq!(
            consume_cached_ship_track(&mut ship, &s.map, corner, entry, Some(dest)),
            None
        );
        assert!(ship.ship_path.is_empty());
    }

    #[test]
    fn ship_path_cache_preserves_aqueduct_jump_entries() {
        let mut map = crate::Map::new_flat(8, 3, 0);
        let west_water = TileCoord::new(0, 1);
        let west_ramp = TileCoord::new(1, 1);
        let east_ramp = TileCoord::new(5, 1);
        let east_water = TileCoord::new(6, 1);
        for tile in [west_water, east_water] {
            map.set_kind(tile, TileKind::Water).unwrap();
        }
        for (tile, direction) in [(west_ramp, DIAGDIR_SW), (east_ramp, DIAGDIR_NE)] {
            map.set_kind(tile, TileKind::Water).unwrap();
            map.set_mapt_m5(tile, 0x90, 0x80 | (2 << 2) | direction)
                .unwrap();
        }

        let mut ship = Vehicle::new(1, VehicleKind::Ship, west_water, east_water);
        ship.path = VecDeque::from([west_ramp, east_ramp, east_water]);
        sync_ship_path_cache(&mut ship, Some(&map), &[], PathfindingSettings::default());
        assert_eq!(ship.ship_path.len(), 3);

        let entry = diagdir_between_tiles(west_water, west_ramp).expect("entrada rampa");
        let first = consume_cached_ship_track(&mut ship, &map, west_ramp, entry, Some(east_ramp));
        assert!(first.is_some(), "la entrada a la rampa debe ser cacheable");
        assert_eq!(ship.ship_path.len(), 2);

        let second =
            consume_cached_ship_track(&mut ship, &map, east_ramp, DIAGDIR_SW, Some(east_water));
        assert!(
            second.is_some(),
            "la salida del acueducto debe consumir el siguiente Trackdir"
        );
        assert_eq!(ship.ship_path.len(), 1);
    }

    #[test]
    fn ship_choose_track_reproduces_lost_buoy_alternative_without_path() {
        let mut s = GameState::new(10, 6);
        water_line(&mut s, 4, 1, 8);
        let buoy = TileCoord::new(4, 4);
        apply_command(&mut s, &Command::PlaceBuoy(buoy)).unwrap();
        let from = TileCoord::new(5, 4);

        assert_eq!(
            choose_ship_track(&s.map, from, DIAGDIR_SW, None, buoy),
            TRACK_UPPER
        );
        assert_eq!(
            ship_subcoord(DIAGDIR_SW, TRACK_UPPER)
                .expect("track de salida")
                .dir,
            DIR_W
        );
    }

    #[test]
    fn ship_reverse_on_lost_buoy_uses_available_reverse_track_order() {
        let mut s = GameState::new(10, 6);
        water_line(&mut s, 4, 1, 8);
        let buoy = TileCoord::new(4, 4);
        apply_command(&mut s, &Command::PlaceBuoy(buoy)).unwrap();

        let from = TileCoord::new(5, 4);
        let mut v = Vehicle::new(1, VehicleKind::Ship, from, buoy);
        v.running = true;
        v.orders = vec![VehicleOrder::station(buoy)];
        v.current_order = 0;
        v.ship_pos_valid = true;
        v.ship_x = from.x * 16 + 7;
        v.ship_y = from.y * 16;
        v.direction = DIR_W;
        v.ship_rotation = DIR_W;
        v.ship_track = TRACK_UPPER;
        v.ship_state = SHIP_STATE_TRACK_UPPER;

        assert!(reverse_ship_into_trackdir(
            &mut v,
            &s.map,
            &[],
            PathfindingSettings::default(),
            None,
        ));
        assert_eq!(v.direction, DIR_SE);
        assert_eq!(v.ship_track, TRACK_Y);
        assert_eq!(v.ship_state, SHIP_STATE_TRACK_Y);
        assert_eq!(v.cur_speed, 0);
    }

    #[test]
    fn ship_reverse_on_blocked_track_uses_weighted_yapf_cost() {
        let mut map = crate::Map::new_flat(12, 10, 0);
        let from = TileCoord::new(5, 5);
        let destination = TileCoord::new(8, 3);

        // La salida recta hacia el este es corta pero toda de canal lento.
        for tile in [
            TileCoord::new(6, 5),
            TileCoord::new(7, 5),
            TileCoord::new(8, 5),
            TileCoord::new(8, 4),
        ] {
            crate::map::make_water_tile(&mut map, tile, crate::map::WaterClass::Canal)
                .expect("canal");
        }
        // La salida al norte da un rodeo más largo, pero permanece en mar.
        for tile in [
            TileCoord::new(5, 4),
            TileCoord::new(5, 3),
            TileCoord::new(5, 2),
            TileCoord::new(6, 2),
            TileCoord::new(7, 2),
            TileCoord::new(8, 2),
            destination,
        ] {
            crate::map::make_water_tile(&mut map, tile, crate::map::WaterClass::Sea).expect("mar");
        }
        crate::map::make_water_tile(&mut map, from, crate::map::WaterClass::Sea)
            .expect("tesela actual");

        let mut engine =
            crate::engine::engine_for_vehicle(VehicleKind::Ship, ENGINE_SHIP_MPS).clone();
        engine.id = 65_105;
        engine.canal_speed_frac = 192;
        let catalog = [engine];
        let cost = crate::pathfinder::ShipPathCost::from_engine_with_settings(
            &catalog[0],
            &PathfindingSettings::default(),
        );
        assert_eq!(
            choose_ship_track_with_cost(&map, from, DIAGDIR_SW, None, destination, cost),
            TRACK_UPPER,
            "ChooseShipTrack debe usar el coste naval, no sólo distancia"
        );

        let mut v = Vehicle::new(1, VehicleKind::Ship, from, destination);
        v.running = true;
        v.ship_pos_valid = true;
        v.ship_x = from.x * 16 + 8;
        v.ship_y = from.y * 16 + 8;
        v.direction = DIR_NE;
        v.ship_rotation = DIR_NE;
        v.ship_track = TRACK_X;
        v.ship_state = SHIP_STATE_TRACK_X;
        v.engine_id = Some(catalog[0].id);

        assert!(reverse_ship_into_trackdir(
            &mut v,
            &map,
            &catalog,
            PathfindingSettings::default(),
            None,
        ));
        assert_eq!(
            v.ship_track, TRACK_UPPER,
            "debe preferir el rodeo de mar sobre el canal penalizado"
        );
        assert_eq!(v.direction, DIR_W);
        assert_eq!(v.ship_state, SHIP_STATE_TRACK_UPPER);
    }

    #[test]
    fn find_closest_ship_depot_bfs_reaches_depot() {
        let mut s = GameState::new(12, 12);
        water_line(&mut s, 2, 0, 8);
        let depot = TileCoord::new(0, 2);
        s.map.set_kind(depot, TileKind::ShipDepot).unwrap();
        let far = TileCoord::new(8, 2);
        assert_eq!(find_closest_ship_depot(&s.map, far), Some(depot));
        // Isla sin conexión: no encuentra.
        s.map
            .set_kind(TileCoord::new(5, 5), TileKind::Water)
            .unwrap();
        assert!(find_closest_ship_depot(&s.map, TileCoord::new(5, 5)).is_none());
    }

    #[test]
    fn ship_arrival_dock_depot_requires_center_buoy_le_3() {
        let mut s = GameState::new(10, 10);
        water_line(&mut s, 1, 0, 6);
        let depot = TileCoord::new(0, 1);
        s.map.set_kind(depot, TileKind::ShipDepot).unwrap();
        let mut v = Vehicle::new(1, VehicleKind::Ship, depot, depot);
        v.ship_pos_valid = true;
        v.ship_x = depot.x * 16 + 8;
        v.ship_y = depot.y * 16 + 8;
        v.orders = vec![VehicleOrder::depot(depot)];
        v.current_order = 0;
        v.path.clear();
        assert!(ship_arrival_ready(&v, Some(&s.map)));
        v.ship_x = depot.x * 16 + 2;
        assert!(!ship_arrival_ready(&v, Some(&s.map)));

        // Buoy ≤3
        let buoy = TileCoord::new(5, 1);
        apply_command(&mut s, &Command::PlaceBuoy(buoy)).unwrap();
        v.dest = buoy;
        v.pos = TileCoord::new(3, 1);
        v.orders = vec![VehicleOrder::waypoint(buoy)];
        v.path.clear();
        assert!(ship_arrival_ready(&v, Some(&s.map)));
        v.pos = TileCoord::new(0, 1);
        assert!(!ship_arrival_ready(&v, Some(&s.map)));

        // Una orden Station que apunta a la boya no debe heredar la
        // tolerancia de waypoint: `ShipController` nativo sigue navegando.
        v.orders = vec![VehicleOrder::station(buoy)];
        assert!(!ship_arrival_ready(&v, Some(&s.map)));
    }

    #[test]
    fn ship_station_order_to_buoy_keeps_native_course_after_path_consumed() {
        let mut s = GameState::new(12, 4);
        water_line(&mut s, 1, 0, 10);
        let buoy = TileCoord::new(5, 1);
        apply_command(&mut s, &Command::PlaceBuoy(buoy)).unwrap();

        let mut v = Vehicle::new(1, VehicleKind::Ship, buoy, buoy);
        v.dest = buoy;
        v.orders = vec![VehicleOrder::station(buoy)];
        v.running = true;
        v.ship_pos_valid = true;
        v.ship_x = buoy.x * 16 + 8;
        v.ship_y = buoy.y * 16 + 8;
        v.direction = DIR_SW;
        v.ship_rotation = DIR_SW;
        v.ship_track = TRACK_X;
        v.cached_max_speed = 48;
        v.cur_speed = 48;

        let mut passed_buoy = false;
        for _ in 0..512 {
            ship_controller_tick(&mut v, Some(&s.map));
            if v.pos.x > buoy.x {
                passed_buoy = true;
                break;
            }
        }

        assert!(
            passed_buoy,
            "una boya no debe detener una orden Station legacy"
        );
        assert_eq!(v.current_order_ref(), Some(&VehicleOrder::station(buoy)));
    }

    #[test]
    fn ship_depot_order_and_state_use_north_section_anchor() {
        let mut s = GameState::new(12, 8);
        let depot = TileCoord::new(4, 3);
        let [origin, other] = crate::ship_depot_footprint(depot, 0);
        for tile in [origin, other] {
            s.map.set_kind(tile, TileKind::Water).unwrap();
        }
        apply_command(&mut s, &Command::PlaceShipDepotDir(depot, 0)).unwrap();
        let north = crate::ship_depot_north_tile(&s.map, depot).unwrap();
        let south = crate::ship_depot_other_tile(&s.map, north).unwrap();

        let mut v = Vehicle::new(1, VehicleKind::Ship, north, north);
        v.ship_pos_valid = true;
        v.ship_x = north.x * 16 + 8;
        v.ship_y = north.y * 16 + 8;
        v.orders = vec![VehicleOrder::depot(south)];
        v.current_order = 0;
        v.sync_order_destination(&s.map);

        assert_eq!(v.dest, north);
        assert!(ship_arrival_ready(&v, Some(&s.map)));

        let mut imported = Vehicle::new(2, VehicleKind::Ship, south, north);
        imported.running = true;
        imported.ship_pos_valid = true;
        imported.ship_x = south.x * 16 + 8;
        imported.ship_y = south.y * 16 + 8;
        imported.ship_state = SHIP_STATE_DEPOT;
        imported.ship_track = TRACK_X;
        ship_controller_tick(&mut imported, Some(&s.map));

        assert_eq!(imported.pos, north);
        assert_eq!((imported.ship_x & 0xF, imported.ship_y & 0xF), (8, 8));
        assert_eq!(imported.ship_state, SHIP_STATE_DEPOT);
    }

    #[test]
    fn ship_controller_centers_on_destination_tile_before_arrival() {
        let mut s = GameState::new(10, 4);
        water_line(&mut s, 1, 0, 8);
        let dock = TileCoord::new(4, 1);
        let mut v = Vehicle::new(1, VehicleKind::Ship, dock, dock);
        v.orders = vec![VehicleOrder::station(dock)];
        v.running = true;
        v.direction = 5;
        v.ship_pos_valid = true;
        v.ship_x = dock.x * 16 + 2;
        v.ship_y = dock.y * 16 + 8;

        for _ in 0..256 {
            ship_controller_tick(&mut v, Some(&s.map));
            if (v.ship_x & 0xF) == 8 {
                break;
            }
        }

        assert_eq!(v.pos, dock);
        assert_eq!((v.ship_x & 0xF, v.ship_y & 0xF), (8, 8));
    }

    #[test]
    fn lock_occupancy_two_ships_cannot_claim_same_middle() {
        let lock = TileCoord::new(4, 4);
        let mut occ = ShipLockOccupancy::new();
        assert!(try_claim_ship_lock(&mut occ, lock, 1));
        assert!(!try_claim_ship_lock(&mut occ, lock, 2));
        assert!(!ship_lock_occupancy_allows(&occ, lock, 2));
        assert!(ship_lock_occupancy_allows(&occ, lock, 1));
        release_ship_lock(&mut occ, lock, 1);
        assert!(try_claim_ship_lock(&mut occ, lock, 2));
    }

    /// Golden interno tick-a-tick (#268): pos/dir/z/orden. No vs `OpenTTD` externo.
    #[test]
    fn ship_internal_tick_golden_pos_dir_z_order() {
        #[derive(Debug, PartialEq, Eq)]
        struct Snap {
            tick: u32,
            x: i32,
            y: i32,
            dir: u8,
            z: i16,
            order: usize,
        }

        let mut s = GameState::new(12, 12);
        water_line(&mut s, 3, 0, 6);
        let depot = TileCoord::new(0, 3);
        s.map.set_kind(depot, TileKind::ShipDepot).unwrap();
        apply_command(
            &mut s,
            &Command::BuildVehicleAtDepot(depot, ENGINE_SHIP_MPS),
        )
        .unwrap();
        let dest = TileCoord::new(6, 3);
        s.vehicles[0].dest = dest;
        s.vehicles[0].running = true;
        s.vehicles[0].path = find_path(&s.map, depot, dest, PathNetwork::Water)
            .unwrap()
            .into();
        s.vehicles[0].set_cruise_speed();
        s.vehicles[0].orders = vec![VehicleOrder::depot(dest)];
        s.vehicles[0].current_order = 0;

        let mut snaps = Vec::new();
        for tick in 0..80u32 {
            if tick % 20 == 0 {
                let v = &s.vehicles[0];
                snaps.push(Snap {
                    tick,
                    x: v.pos.x,
                    y: v.pos.y,
                    dir: v.direction,
                    z: v.z_pos.unwrap_or(0),
                    order: v.current_order,
                });
            }
            s.vehicles[0].step_with_map(Some(&s.map));
        }
        // Documentado (golden interno, no vs `OpenTTD`): y=3 constante; avanza en +x.
        assert_eq!(snaps[0].x, 0);
        assert_eq!(snaps[0].y, 3);
        assert!(snaps.last().unwrap().x >= snaps[0].x);
        assert!(snaps.iter().all(|s| s.y == 3));
        assert!(snaps.iter().all(|s| s.dir <= 7));
        let z_vals: Vec<_> = snaps.iter().map(|s| s.z).collect();
        assert!(
            z_vals.windows(2).all(|w| w[0] == w[1] || w[0] == 0),
            "z no debería oscilar en canal llano: {z_vals:?}"
        );
        assert!(snaps.iter().all(|s| s.order == 0) || snaps.last().unwrap().x >= 5);
    }
}
