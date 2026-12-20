//! Costes YAPF y predicates de tráfico / espera ante señales.

use crate::fleet_index::FleetIndex;
use crate::ground_crash::TrainCrashIndex;
use crate::map::{Map, TileCoord, TileKind, opposite_diag_dir as opposite_dir};
use crate::vehicle::{Vehicle, VehicleKind};

use super::encoding::{
    SIGTYPE_BLOCK, SIGTYPE_ENTRY, SIGTYPE_PATH, SIGTYPE_PATH_ONEWAY, is_pbs_signal_type,
    rail_signal_present_mask, signal_is_green, signal_type_for_track,
};
use super::encoding::{signal_exit_dir, signal_track_for_bit};
use super::rail_tile_is_signals;
use super::topology::{block_is_occupied_by_trains, dir_from_to, rail_block_ahead, sole_rail_exit};

/// Resultado de evaluar señales al planificar ruta (YAPF `SignalCost` simplificado).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YapfSignalRouting {
    /// Sin señal relevante en la dirección de marcha.
    Clear,
    /// Penalización por señal roja (el camino sigue siendo válido).
    Penalty(u32),
    /// Sentido único en contra: rama inválida (`EndSegmentReason::DeadEnd`).
    DeadEnd,
}

/// Penalización YAPF por primera señal de bloque roja (`rail_firstred_penalty` = 10×tesela).
pub const YAPF_RED_SIGNAL_PENALTY: u32 = 1000;
/// Penalización YAPF por cruzar una señal path por detrás (`rail_pbs_signal_back_penalty` = 15×tesela).
pub const YAPF_PBS_BEHIND_PENALTY: u32 = 1500;

/// Evalúa señales al planificar salida de `tile` en `exit_dir` (convención `OpenTTD` / `rail_signals`).
///
/// Replica la regla central de `CYapfCostRailT::SignalCost`: señal unidireccional solo en
/// sentido contrario → callejón sin salida; roja a favor → penalización.
#[must_use]
pub fn yapf_routing_signal(map: &Map, tile: TileCoord, exit_dir: u8) -> YapfSignalRouting {
    let Some(t) = map.get(tile) else {
        return YapfSignalRouting::Clear;
    };
    if t.kind != TileKind::Rail || !rail_tile_is_signals(t.m5) {
        return YapfSignalRouting::Clear;
    }
    let rails = t.m5 & 0x3F;
    let present = rail_signal_present_mask(t.m3);
    if present == 0 {
        return YapfSignalRouting::Clear;
    }

    let mut along = false;
    let mut against = false;
    let mut red_penalty = 0u32;
    for bit in 0..4u8 {
        if present & (1 << bit) == 0 {
            continue;
        }
        let sig_type = signal_track_for_bit(rails, bit)
            .map_or(SIGTYPE_BLOCK, |track| signal_type_for_track(t.m2, track));
        let sig_exit = signal_exit_dir(rails, bit);
        if sig_exit == exit_dir {
            along = true;
            if signal_track_for_bit(rails, bit)
                .is_some_and(|track| signal_type_for_track(t.m2, track) == SIGTYPE_ENTRY)
            {
                continue;
            }
            if is_pbs_signal_type(sig_type) {
                if !signal_is_green(t.m3hi, bit) {
                    red_penalty = red_penalty.saturating_add(YAPF_RED_SIGNAL_PENALTY);
                }
                continue;
            }
            if !signal_is_green(t.m3hi, bit) {
                red_penalty = red_penalty.saturating_add(YAPF_RED_SIGNAL_PENALTY);
            }
        } else if sig_exit == opposite_dir(exit_dir) {
            against = true;
            if sig_type == SIGTYPE_PATH {
                red_penalty = red_penalty.saturating_add(YAPF_PBS_BEHIND_PENALTY);
            }
        }
    }

    // One-way real: PathOneWay, o señal de bloque convencional con un solo lado.
    // Un Path "two-way" suele tener un solo bit presente; ir en contra es
    // `YAPF_PBS_BEHIND_PENALTY`, no callejón sin salida (OpenTTD `SignalCost`).
    let is_oneway = (0..4).any(|bit| {
        if present & (1 << bit) == 0 {
            return false;
        }
        let Some(track) = signal_track_for_bit(rails, bit) else {
            return false;
        };
        let ty = signal_type_for_track(t.m2, track);
        ty == SIGTYPE_PATH_ONEWAY || (present.is_power_of_two() && !is_pbs_signal_type(ty))
    });
    if against && !along && is_oneway {
        return YapfSignalRouting::DeadEnd;
    }
    if red_penalty > 0 {
        YapfSignalRouting::Penalty(red_penalty)
    } else {
        YapfSignalRouting::Clear
    }
}

/// Bits de señal presentes que controlan la salida `from` → `to`.
#[must_use]
pub(crate) fn signal_bits_for_exit(map: &Map, from: TileCoord, to: TileCoord) -> Vec<u8> {
    let Some(tile) = map.get(from) else {
        return Vec::new();
    };
    if tile.kind != TileKind::Rail || !rail_tile_is_signals(tile.m5) {
        return Vec::new();
    }
    let exit_dir = dir_from_to(from, to).unwrap_or(0);
    let rails = tile.m5 & 0x3F;
    let present = rail_signal_present_mask(tile.m3);
    (0..4u8)
        .filter(|&bit| present & (1 << bit) != 0 && signal_exit_dir(rails, bit) == exit_dir)
        .collect()
}

/// Siguiente tesela tras `via` según el path del tren (o `dest` si es el último salto).
#[must_use]
fn path_continuation_after(vehicle: &Vehicle, via: TileCoord) -> Option<TileCoord> {
    if vehicle.path.front() != Some(&via) {
        return None;
    }
    if let Some(&next) = vehicle.path.get(1) {
        return Some(next);
    }
    if vehicle.dest != via {
        return Some(vehicle.dest);
    }
    None
}

/// `true` si la salida `signal_tile` → `beyond` está prohibida (rojo u ocupado).
///
/// Path / `PathOneWay`: el verde se deriva de la reserva PBS; no se exige verde previa
/// ni se usa ocupación de bloque (evita deadlock reserva↔rojo). `PathOneWay` en sentido
/// contrario ya es `DeadEnd` vía `yapf_routing_signal`.
#[must_use]
fn signal_exit_denied(
    map: &Map,
    vehicles: &[Vehicle],
    signal_tile: TileCoord,
    beyond: TileCoord,
    tile: &crate::map::Tile,
) -> bool {
    let exit_dir = dir_from_to(signal_tile, beyond).unwrap_or(0);
    if matches!(
        yapf_routing_signal(map, signal_tile, exit_dir),
        YapfSignalRouting::DeadEnd
    ) {
        return true;
    }
    let mut checked = false;
    for bit in signal_bits_for_exit(map, signal_tile, beyond) {
        checked = true;
        let rails = tile.m5 & 0x3F;
        let sig_type = signal_track_for_bit(rails, bit)
            .map_or(SIGTYPE_BLOCK, |track| signal_type_for_track(tile.m2, track));
        // Path: el verde se deriva de la reserva; no bloquear por rojo/ocupación de bloque.
        if is_pbs_signal_type(sig_type) {
            continue;
        }
        if sig_type == SIGTYPE_ENTRY {
            if !signal_is_green(tile.m3hi, bit) {
                return true;
            }
            continue;
        }
        if !signal_is_green(tile.m3hi, bit) {
            return true;
        }
        let block = rail_block_ahead(map, signal_tile, exit_dir);
        if block_is_occupied_by_trains(map, vehicles, signal_tile, &block) {
            return true;
        }
    }
    // Ningún bit controla esta salida: ocupación de bloque solo para señales no-PBS
    // (path permite pasar por detrás; PathOneWay ya es DeadEnd arriba).
    if !checked && tile.kind == TileKind::Rail && rail_tile_is_signals(tile.m5) {
        let rails = tile.m5 & 0x3F;
        let present = rail_signal_present_mask(tile.m3);
        let has_non_pbs = (0..4u8).any(|bit| {
            present & (1 << bit) != 0
                && !is_pbs_signal_type(
                    signal_track_for_bit(rails, bit)
                        .map_or(SIGTYPE_BLOCK, |track| signal_type_for_track(tile.m2, track)),
                )
        });
        if has_non_pbs {
            let block = rail_block_ahead(map, signal_tile, exit_dir);
            if block_is_occupied_by_trains(map, vehicles, signal_tile, &block) {
                return true;
            }
        }
    }
    false
}

/// `true` si un paso `from` → `to` puede incluirse en una reserva PBS.
#[must_use]
pub(crate) fn rail_step_signal_allows(
    map: &Map,
    vehicles: &[Vehicle],
    from: TileCoord,
    to: TileCoord,
    beyond: Option<TileCoord>,
) -> bool {
    if let Some(sig_tile) = map.get(to)
        && sig_tile.kind == TileKind::Rail
        && rail_tile_is_signals(sig_tile.m5)
        && let Some(beyond) = beyond
        && signal_exit_denied(map, vehicles, to, beyond, &sig_tile)
    {
        return false;
    }
    let Some(from_tile) = map.get(from) else {
        return true;
    };
    if from_tile.kind != TileKind::Rail || !rail_tile_is_signals(from_tile.m5) {
        return true;
    }
    !signal_exit_denied(map, vehicles, from, to, &from_tile)
}

/// `true` si el avance sub-tesela de este tick completaría la tesela actual.
#[must_use]
fn train_would_complete_current_tile(
    vehicle: &Vehicle,
    engine_catalog: &[crate::engine::EngineDef],
) -> bool {
    if vehicle.depart_turn > 0 {
        let step = u16::from(vehicle.progress_step().max(1));
        return u16::from(vehicle.depart_turn).saturating_add(step) >= 255;
    }
    if vehicle.progress == 255 && vehicle.needs_depart_turnaround() {
        return true;
    }
    // Usa el modelo físico (2× loco handler + píxeles); el setting de partida
    // realista se aplica al importar SAV; aquí asumimos realista si hay caché TE.
    let model = if vehicle.cached_max_te_n > 0 {
        crate::engine::TrainAccelerationModel::Realistic
    } else {
        crate::engine::TrainAccelerationModel::Original
    };
    if engine_catalog.is_empty() {
        vehicle.train_would_leave_tile_this_tick(model)
    } else {
        vehicle.train_would_leave_tile_this_tick_with_catalog(model, engine_catalog)
    }
}

/// `true` si la salida path en `signal_tile` → `beyond` carece de reserva completa.
#[must_use]
fn path_exit_lacks_reservation(
    map: &Map,
    vehicle: &Vehicle,
    signal_tile: TileCoord,
    beyond: TileCoord,
    tile: &crate::map::Tile,
) -> bool {
    let exit_dir = dir_from_to(signal_tile, beyond).unwrap_or(0);
    if matches!(
        yapf_routing_signal(map, signal_tile, exit_dir),
        YapfSignalRouting::DeadEnd
    ) {
        // Una PathOneWay en contra no es una señal roja que detenga al tren
        // antes de la tesela. `TrainCheckIfLineEnds` deja que el convoy se
        // aproxime y `TrainApproachingLineEnd` lo invierte por longitud;
        // la reserva PBS sí corta antes (en `rail_step_signal_allows`).
        return false;
    }
    let bits = signal_bits_for_exit(map, signal_tile, beyond);
    if bits.is_empty() {
        return false;
    }
    let rails = tile.m5 & 0x3F;
    let any_pbs = bits.iter().any(|&bit| {
        signal_track_for_bit(rails, bit)
            .is_some_and(|track| is_pbs_signal_type(signal_type_for_track(tile.m2, track)))
    });
    if !any_pbs {
        return false;
    }
    // Debe reservar `beyond` y llegar a una posición segura (TryReservePath).
    let has_beyond = vehicle.reserved_steps.iter().any(|s| s.tile == beyond);
    !(has_beyond && crate::rail_pbs::reservation_ends_at_safe_wait(map, vehicle))
}

/// `true` si el tren debe esperar ante la tesela de señal `to` (sin entrar al bloque).
#[must_use]
fn train_held_before_signal_tile(
    map: &Map,
    vehicles: &[Vehicle],
    vehicle: &Vehicle,
    to: TileCoord,
    signal_tile: &crate::map::Tile,
    engine_catalog: &[crate::engine::EngineDef],
) -> bool {
    let Some(beyond) = path_continuation_after(vehicle, to) else {
        return false;
    };
    let exit_dir = dir_from_to(to, beyond).unwrap_or(0);
    let one_way_boundary = matches!(
        yapf_routing_signal(map, to, exit_dir),
        YapfSignalRouting::DeadEnd
    );
    let denied = !one_way_boundary
        && (signal_exit_denied(map, vehicles, to, beyond, signal_tile)
            || path_exit_lacks_reservation(map, vehicle, to, beyond, signal_tile));
    if !denied {
        return false;
    }
    if vehicle.pos == to {
        return true;
    }
    // Detenido avanzando hacia la señal: mantener espera (usar píxeles, no el
    // remanente físico `progress`, que suele ser >0 en el modelo rail exacto).
    if vehicle.cur_speed == 0 && vehicle.rail_pixel > 0 {
        return true;
    }
    train_would_complete_current_tile(vehicle, engine_catalog)
}

/// `true` si el tren no puede avanzar por falta de reserva PBS completa en path.
#[must_use]
pub fn train_blocked_by_pbs_path(map: &Map, vehicle: &Vehicle) -> bool {
    if vehicle.kind != VehicleKind::Train || !vehicle.running {
        return false;
    }
    let from = vehicle.pos;
    let Some(to) = vehicle.movement_target() else {
        return false;
    };

    if let Some(signal_tile) = map.get(to)
        && signal_tile.kind == TileKind::Rail
        && rail_tile_is_signals(signal_tile.m5)
        && let Some(beyond) = path_continuation_after(vehicle, to)
        && path_exit_lacks_reservation(map, vehicle, to, beyond, &signal_tile)
    {
        return true;
    }

    let Some(tile) = map.get(from) else {
        return false;
    };
    if tile.kind != TileKind::Rail || !rail_tile_is_signals(tile.m5) {
        return false;
    }
    path_exit_lacks_reservation(map, vehicle, from, to, &tile)
}

/// `true` si el tren no puede avanzar al siguiente paso por señal en rojo.
#[must_use]
pub fn train_blocked_by_signal(map: &Map, vehicles: &[Vehicle], vehicle: &Vehicle) -> bool {
    train_blocked_by_signal_with_catalog(map, vehicles, vehicle, &[])
}

/// Variante de [`train_blocked_by_signal`] que usa los motores `NewGRF` de la
/// partida para predecir si el tren cruza la tesela durante este tick.
#[must_use]
pub fn train_blocked_by_signal_with_catalog(
    map: &Map,
    vehicles: &[Vehicle],
    vehicle: &Vehicle,
    engine_catalog: &[crate::engine::EngineDef],
) -> bool {
    if vehicle.kind != VehicleKind::Train || !vehicle.running {
        return false;
    }
    let from = vehicle.pos;
    let Some(to) = vehicle.movement_target() else {
        return false;
    };

    if let Some(signal_tile) = map.get(to)
        && signal_tile.kind == TileKind::Rail
        && rail_tile_is_signals(signal_tile.m5)
        && train_held_before_signal_tile(map, vehicles, vehicle, to, &signal_tile, engine_catalog)
    {
        return true;
    }

    let Some(tile) = map.get(from) else {
        return false;
    };
    if tile.kind != TileKind::Rail || !rail_tile_is_signals(tile.m5) {
        return false;
    }
    // Un consist que invirtió encima de una PathOneWay ya ocupa y
    // reserva esa pista. El sentido prohibido impide entrar desde fuera,
    // no salir de la señal que quedó bajo el tren.
    if vehicle.train_flags & (1 << 7) != 0
        && dir_from_to(from, to).is_some_and(|exit| {
            matches!(
                yapf_routing_signal(map, from, exit),
                YapfSignalRouting::DeadEnd
            )
        })
        && vehicle.reserved_steps.iter().any(|step| {
            step.tile == from
                && crate::rail_pbs::tile_track_reserved_by_map(map, from, step.track)
                && super::SignalTrack::from_track_bit(step.track).is_some_and(|track| {
                    signal_type_for_track(tile.m2, track) == SIGTYPE_PATH_ONEWAY
                })
        })
    {
        return false;
    }
    signal_exit_denied(map, vehicles, from, to, &tile)
        || path_exit_lacks_reservation(map, vehicle, from, to, &tile)
}

/// `true` cuando la siguiente tesela contiene una señal roja en la salida que
/// sigue el path del tren.
///
/// `TrainCheckIfLineEnds` aplica `_breakdown_speeds` al acercarse a una señal
/// roja incluso si todavía no se puede cruzar la tesela actual durante este
/// tick. El predicado de bloqueo anterior conserva la decisión de detenerse
/// sólo para el borde que realmente se va a cruzar; este segundo predicado
/// reproduce el límite gradual de velocidad previo a ese borde.
#[must_use]
pub(crate) fn train_approaching_red_signal(map: &Map, vehicle: &Vehicle) -> bool {
    if vehicle.kind != VehicleKind::Train || !vehicle.running {
        return false;
    }
    let Some(signal_tile) = vehicle.movement_target() else {
        return false;
    };
    let Some(beyond) = path_continuation_after(vehicle, signal_tile) else {
        return false;
    };
    let Some(tile) = map.get(signal_tile) else {
        return false;
    };
    if tile.kind != TileKind::Rail || !rail_tile_is_signals(tile.m5) {
        return false;
    }
    let rails = tile.m5 & 0x3F;
    signal_bits_for_exit(map, signal_tile, beyond)
        .into_iter()
        .any(|bit| {
            !signal_is_green(tile.m3hi, bit) && {
                let track = signal_track_for_bit(rails, bit);
                let signal_type = track.map_or(super::encoding::SIGTYPE_BLOCK, |track| {
                    signal_type_for_track(tile.m2, track)
                });
                // The native TrackStatus includes both block and PBS red states.
                // Keeping the type lookup here documents that the selected face
                // belongs to the actual rail under the path, rather than to an
                // unrelated signal on a crossing tile.
                track.is_some() || signal_type == super::encoding::SIGTYPE_BLOCK
            }
        })
}

/// `true` si otro tren ocupa la vía delante (misma dirección o frente a frente).
#[must_use]
pub fn train_blocked_by_traffic(map: &Map, vehicles: &[Vehicle], vehicle: &Vehicle) -> bool {
    let mut fleet = FleetIndex::default();
    fleet.rebuild(vehicles);
    train_blocked_by_traffic_indexed(map, vehicles, vehicle, &fleet)
}

/// Variante de [`train_blocked_by_traffic`] que reutiliza la topología de
/// consists ya construida para el tick. El wrapper público conserva el uso
/// puntual de tests y callers externos.
#[must_use]
pub fn train_blocked_by_traffic_indexed(
    map: &Map,
    vehicles: &[Vehicle],
    vehicle: &Vehicle,
    fleet: &FleetIndex,
) -> bool {
    if vehicle.kind != VehicleKind::Train || !vehicle.running {
        return false;
    }
    // Solo la cabeza del consist se mueve / bloquea.
    if !vehicle.is_consist_head() {
        return false;
    }
    let Some(next) = vehicle.movement_target() else {
        return false;
    };
    let self_id = vehicle.id;
    let foreign_heads = fleet.train_heads(vehicles).filter(|v| v.id != self_id);

    if foreign_heads.clone().any(|v| v.pos == next) {
        return true;
    }

    // Varios trenes pueden compartir la misma tesela de depósito (OpenTTD).
    if map.get_kind(vehicle.pos) != Some(crate::map::TileKind::RailDepot)
        && foreign_heads.clone().any(|v| v.pos == vehicle.pos)
    {
        return true;
    }

    // Colisión con huella multi-tesela de otro consist.
    let self_tiles = consist_occupied_tiles_indexed(vehicles, fleet, self_id);
    for other in foreign_heads.clone() {
        // Sólo guardar la topología. Las coordenadas se consultan en vivo:
        // un tren anterior puede haberse movido durante este mismo tick.
        let conflict = |tile: TileCoord| {
            tile == next
                || (tile != vehicle.pos
                    && self_tiles.contains(&tile)
                    && map.get_kind(tile) != Some(crate::map::TileKind::RailDepot))
        };
        if let Some(slots) = fleet.multi_unit_slots(other.id) {
            if slots.iter().any(|&slot| conflict(vehicles[slot].pos)) {
                return true;
            }
        } else if let Some(slot) = fleet.slot(other.id) {
            let head = &vehicles[slot];
            let span = u32::from(head.cached_total_length)
                .div_ceil(u32::from(crate::train_consist::TILE_FRACTIONS))
                .max(1) as usize;
            if (!fleet.consist(other.id).is_empty() && conflict(head.pos))
                || head
                    .rail_tile_history
                    .iter()
                    .take(span - 1)
                    .copied()
                    .any(conflict)
            {
                return true;
            }
        }
    }

    traffic_ahead(map, vehicle, next, |pos| {
        foreign_heads.clone().find(|v| v.pos == pos)
    })
    .blocked
}

#[derive(Default)]
struct TrafficAhead {
    blocked: bool,
    head_on: bool,
}

fn traffic_ahead<'a>(
    map: &Map,
    vehicle: &Vehicle,
    next: TileCoord,
    head_at: impl Fn(TileCoord) -> Option<&'a Vehicle>,
) -> TrafficAhead {
    let mut prev = vehicle.pos;
    let mut cur = next;
    for dist in 0..64 {
        if let Some(other) = head_at(cur) {
            let other_next = other.movement_target();
            let head_on = other_next == Some(prev) || other_next == Some(vehicle.pos);
            return TrafficAhead {
                blocked: !other.running || other_next.is_none() || head_on || dist < 2,
                head_on,
            };
        }
        let Some(exit) = sole_rail_exit(map, cur, prev) else {
            break;
        };
        prev = cur;
        cur = exit;
    }
    TrafficAhead::default()
}

/// Only actual heads participate in the lookahead. All foreign wagons count
/// on the next tile and on occupied non-depot tiles behind the head.
pub(crate) fn train_blocked_by_traffic_live(
    map: &Map,
    vehicles: &[Vehicle],
    vehicle: &Vehicle,
    fleet: &FleetIndex,
    trains: &TrainCrashIndex,
) -> bool {
    if !trains.covers_traffic(fleet) {
        return train_blocked_by_traffic_indexed(map, vehicles, vehicle, fleet);
    }
    if vehicle.kind != VehicleKind::Train || !vehicle.running || !vehicle.is_consist_head() {
        return false;
    }
    let Some(next) = vehicle.movement_target() else {
        return false;
    };
    let foreign_unit = |pos| {
        trains
            .at(pos)
            .iter()
            .any(|&slot| fleet.head_id(vehicles[slot].id) != Some(vehicle.id))
    };
    if foreign_unit(next)
        || (map.get_kind(vehicle.pos) != Some(TileKind::RailDepot)
            && foreign_head_at(trains, vehicles, vehicle.id, vehicle.pos).is_some())
    {
        return true;
    }
    if let Some(slots) = fleet.multi_unit_slots(vehicle.id)
        && slots.iter().any(|&slot| {
            let pos = vehicles[slot].pos;
            pos != vehicle.pos
                && map.get_kind(pos) != Some(TileKind::RailDepot)
                && foreign_unit(pos)
        })
    {
        return true;
    }
    traffic_ahead(map, vehicle, next, |pos| {
        foreign_head_at(trains, vehicles, vehicle.id, pos)
    })
    .blocked
}

fn foreign_head_at<'a>(
    trains: &TrainCrashIndex,
    vehicles: &'a [Vehicle],
    self_id: u32,
    pos: TileCoord,
) -> Option<&'a Vehicle> {
    trains
        .at(pos)
        .iter()
        .map(|&slot| &vehicles[slot])
        .find(|other| other.is_consist_head() && other.id != self_id)
}

/// `true` si el look-ahead detecta otro tren viniendo de frente (no un seguidor).
#[must_use]
pub fn train_facing_head_on_traffic(map: &Map, vehicles: &[Vehicle], vehicle: &Vehicle) -> bool {
    let mut trains = TrainCrashIndex::default();
    trains.rebuild(vehicles);
    train_facing_head_on_traffic_live(map, vehicles, vehicle, &trains)
}

pub(crate) fn train_facing_head_on_traffic_live(
    map: &Map,
    vehicles: &[Vehicle],
    vehicle: &Vehicle,
    trains: &TrainCrashIndex,
) -> bool {
    if vehicle.kind != VehicleKind::Train || !vehicle.running || !vehicle.is_consist_head() {
        return false;
    }
    let Some(next) = vehicle.movement_target() else {
        return false;
    };
    traffic_ahead(map, vehicle, next, |pos| {
        foreign_head_at(trains, vehicles, vehicle.id, pos)
    })
    .head_on
}

fn consist_occupied_tiles_indexed(
    vehicles: &[Vehicle],
    fleet: &FleetIndex,
    head_id: u32,
) -> Vec<TileCoord> {
    let Some(head_slot) = fleet.slot(head_id) else {
        return Vec::new();
    };
    let head = &vehicles[head_slot];
    let ids = fleet.consist(head_id);
    let mut tiles = Vec::with_capacity(ids.len());
    for &id in ids {
        let Some(slot) = fleet.slot(id) else {
            continue;
        };
        let pos = vehicles[slot].pos;
        if !tiles.contains(&pos) {
            tiles.push(pos);
        }
    }
    if ids.len() <= 1 {
        let span = u32::from(head.cached_total_length)
            .div_ceil(u32::from(crate::train_consist::TILE_FRACTIONS))
            .max(1) as usize;
        for &tile in head.rail_tile_history.iter().take(span.saturating_sub(1)) {
            if !tiles.contains(&tile) {
                tiles.push(tile);
            }
        }
    }
    tiles
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests;
