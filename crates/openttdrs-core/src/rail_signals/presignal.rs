//! Exploración de segmentos y estabilización de verdes (presignals), sin mutar el mapa.

use std::collections::{HashMap, HashSet};

use crate::map::{Map, Tile, TileCoord, TileKind, rail_signal_diag_dir_offset as diag_dir_offset};
use crate::vehicle::Vehicle;

use super::encoding::{
    SIGTYPE_BLOCK, SIGTYPE_COMBO, SIGTYPE_ENTRY, SIGTYPE_EXIT, is_pbs_signal_type,
    rail_signal_present_mask, signal_on_track_mask, signal_type_for_track,
};
use super::encoding::{signal_exit_dir, signal_track_for_bit};
use super::rail_tile_is_signals;
use super::rail_traversal_bits;
use super::topology::{dir_from_to, rail_block_ahead_with_wormholes, rail_neighbors};

/// La consulta de cada cara ve la misma flota durante todo el drenado.
/// La ocupación física y las reservas completas no son intercambiables.
pub(super) struct SignalOccupancy<'a> {
    vehicles: &'a [Vehicle],
    blocks: std::cell::OnceCell<ahash::AHashMap<TileCoord, Option<TileCoord>>>,
    reserved: std::cell::OnceCell<ahash::AHashSet<TileCoord>>,
}

impl<'a> SignalOccupancy<'a> {
    pub(super) fn new(vehicles: &'a [Vehicle]) -> Self {
        Self {
            vehicles,
            blocks: std::cell::OnceCell::new(),
            reserved: std::cell::OnceCell::new(),
        }
    }

    // Una unidad sobre la señal no debe bloquear su propia salida.
    // Some(origen) indica que sólo ese origen apunta a la tesela. None
    // significa que está ocupada o que hay varios orígenes distintos.
    pub(super) fn occupied(&self, map: &Map, signal: TileCoord, block: &[TileCoord]) -> bool {
        let tiles = self.blocks.get_or_init(|| {
            let mut tiles = ahash::AHashMap::new();
            for v in self.vehicles {
                if v.kind != crate::VehicleKind::Train
                    || (!v.depot_leave_cleared && map.get_kind(v.pos) == Some(TileKind::RailDepot))
                {
                    continue;
                }
                tiles.insert(v.pos, None);
                if let Some(next) = v.movement_target() {
                    tiles
                        .entry(next)
                        .and_modify(|origin| {
                            if *origin != Some(v.pos) {
                                *origin = None;
                            }
                        })
                        .or_insert(Some(v.pos));
                }
            }
            tiles
        });
        block.iter().any(|tile| {
            tiles
                .get(tile)
                .is_some_and(|origin| *origin != Some(signal))
        })
    }

    fn complete_reservation(&self, map: &Map, signal: TileCoord, exit: u8) -> bool {
        let reserved = self.reserved.get_or_init(|| {
            let mut tiles = ahash::AHashSet::new();
            for vehicle in self.vehicles {
                if vehicle.kind == crate::VehicleKind::Train
                    && vehicle.running
                    && crate::rail_pbs::reservation_ends_at_safe_wait(map, vehicle)
                {
                    tiles.extend(vehicle.reserved_steps.iter().map(|step| step.tile));
                }
            }
            tiles
        });
        let (dx, dy) = crate::map::diag_dir_offset(exit);
        reserved.contains(&TileCoord::new(signal.x + dx, signal.y + dy))
    }
}

/// Resultado simplificado de `ProbeSigSeg` / `ExploreSegment` (`signal.cpp`).
///
/// Flags `Exit` / `MultiExit` / `Green` / `MultiGreen` / `Split` / `MultiEnter`.
/// Ocupación (`Train`) sigue vía [`rail_block_ahead`] + [`SignalOccupancy`].
#[derive(Debug, Clone, Default)]
#[allow(clippy::struct_excessive_bools)] // espejo de `SigFlag` upstream
pub(super) struct SigSegmentProbe {
    /// `(tile, signal_bit)` de exit/combo al final del segmento.
    pub(super) exits: Vec<(TileCoord, u8)>,
    pub(super) has_exit: bool,
    pub(super) multi_exit: bool,
    pub(super) has_green: bool,
    pub(super) multi_green: bool,
    /// Bifurcación / empalme en el segmento (`SigFlag::Split`).
    pub(super) split: bool,
    /// Dos o más señales entrando al bloque (`SigFlag::MultiEnter`).
    pub(super) multi_enter: bool,
    /// Hay path signal en el segmento (`SigFlag::Pbs` → `SigSegState::Path`).
    pub(super) pbs: bool,
}

impl SigSegmentProbe {
    /// Rellena flags Green a partir del mapa de verdes estabilizado / pasada 1.
    pub(super) fn with_green_flags(mut self, greens: &HashMap<(TileCoord, u8), bool>) -> Self {
        self.has_exit = !self.exits.is_empty();
        self.multi_exit = self.exits.len() >= 2;
        let green_n = self
            .exits
            .iter()
            .filter(|k| greens.get(k).copied().unwrap_or(false))
            .count();
        self.has_green = green_n >= 1;
        self.multi_green = green_n >= 2;
        self
    }
}

/// `true` si la tesela puede formar parte del segmento `ProbeSigSeg` (vía, estación, túnel, puente).
#[must_use]
pub(super) fn is_sig_segment_traversable(map: &Map, c: TileCoord) -> bool {
    rail_traversal_bits(map, c) != 0
}

/// Explora el segmento PBS/presignal desde `signal_tile` hacia `exit_dir`.
///
/// Paridad v0 de `ProbeSigSeg` / `ExploreSegment`: atraviesa estación/túnel/puente
/// y wormholes JGR; registra `Split` (vía con >1 track) y `MultiEnter` (varias
/// señales entrando); no atraviesa señales block/path/entry; al hallar exit/combo
/// registra y corta esa rama.
pub(super) fn explore_sig_segment(
    map: &Map,
    signal_tile: TileCoord,
    exit_dir: u8,
    wormholes: Option<&crate::pathfinder::TunnelWormholes>,
) -> SigSegmentProbe {
    let (dx, dy) = diag_dir_offset(exit_dir);
    let start = TileCoord::new(signal_tile.x + dx, signal_tile.y + dy);
    let mut probe = SigSegmentProbe::default();
    // BFS con dirección de entrada a cada tesela (para detectar Enter).
    let mut queue = vec![(start, crate::map::opposite_diag_dir(exit_dir))];
    let mut visited = HashSet::from([signal_tile]);
    let mut enter_count = 0u8;

    while let Some((cur, enterdir)) = queue.pop() {
        if !visited.insert(cur) {
            continue;
        }
        let Some(tile) = map.get(cur) else {
            continue;
        };
        if !is_sig_segment_traversable(map, cur) {
            continue;
        }
        // Split: más de una pieza de vía (`tracks.Count() > 1` en `ExploreSegment`).
        if tile.kind == TileKind::Rail {
            let rails = rail_traversal_bits(map, cur);
            if rails.count_ones() > 1 {
                probe.split = true;
            }
        }
        // Señales solo en `TileKind::Rail` (no sobre estación/túnel/puente).
        if tile.kind == TileKind::Rail && rail_tile_is_signals(tile.m5) {
            let present = rail_signal_present_mask(tile.m3);
            let rails = tile.m5 & 0x3F;
            let mut closes_segment = false;
            for bit in 0..4u8 {
                if present & (1 << bit) == 0 {
                    continue;
                }
                let sig_type = signal_track_for_bit(rails, bit)
                    .map_or(SIGTYPE_BLOCK, |track| signal_type_for_track(tile.m2, track));
                let sig_exit = signal_exit_dir(rails, bit);
                // Enter: señal en sentido contrario al de entrada (`reversedir`).
                if sig_exit == enterdir {
                    enter_count = enter_count.saturating_add(1);
                }
                if is_pbs_signal_type(sig_type) {
                    // Path signal (forward o reverse) marca el segmento como PBS.
                    probe.pbs = true;
                }
                if sig_type == SIGTYPE_EXIT || sig_type == SIGTYPE_COMBO {
                    probe.exits.push((cur, bit));
                    closes_segment = true;
                } else {
                    // Block / path / entry: frontera del segmento.
                    closes_segment = true;
                }
            }
            if closes_segment {
                continue;
            }
        }
        for n in rail_neighbors(map, cur, None) {
            if visited.contains(&n) {
                continue;
            }
            let Some(dir) = dir_from_to(cur, n) else {
                continue;
            };
            queue.push((n, crate::map::opposite_diag_dir(dir)));
        }
        // Wormhole JGR: salto al otro extremo del túnel (desconectado en el mapa).
        if let Some(wh) = wormholes
            && let Some(other) = wh.other_end(cur)
            && is_sig_segment_traversable(map, other)
            && !visited.contains(&other)
        {
            queue.push((other, enterdir));
        }
    }
    probe.has_exit = !probe.exits.is_empty();
    probe.multi_exit = probe.exits.len() >= 2;
    probe.multi_enter = enter_count >= 2;
    probe
}

/// Bit de señal en el sentido contrario del mismo carril (`ReverseTrackdir`).
fn reverse_signal_bit(rails: u8, bit: u8) -> Option<u8> {
    let track = signal_track_for_bit(rails, bit)?;
    let mask = signal_on_track_mask(track);
    (0..4u8).find(|&b| b != bit && mask & (1 << b) != 0)
}

/// `true` si hay señal en ambos sentidos del mismo carril (two-way).
fn is_bidir_signal_on_bit(tile: &Tile, bit: u8) -> bool {
    let present = rail_signal_present_mask(tile.m3);
    reverse_signal_bit(tile.m5 & 0x3F, bit).is_some_and(|rev| present & (1 << rev) != 0)
}

#[cfg(test)]
pub(super) fn presignal_exit_targets_ahead(
    map: &Map,
    signal_tile: TileCoord,
    exit_dir: u8,
    wormholes: Option<&crate::pathfinder::TunnelWormholes>,
) -> Vec<(TileCoord, u8)> {
    explore_sig_segment(map, signal_tile, exit_dir, wormholes).exits
}

/// Propaga verde de combos hasta punto fijo (entry → combo → … → exit).
///
/// Pasada 1 deja combos como “solo bloque propio”; aquí aplican la regla entry
/// leyendo exits/combos aguas abajo ya estabilizados (arregla cadenas combo).
/// Combo bidireccional: regla `MultiExit`/`MultiGreen` de `signal.cpp` (~441–448).
/// Estabiliza combos sin inspeccionar señales fuera de `scope` (`None` = mapa completo).
pub(super) fn stabilize_combo_presignal_greens_scoped(
    map: &Map,
    occupancy: &SignalOccupancy<'_>,
    exit_green: &HashMap<(TileCoord, u8), bool>,
    wormholes: Option<&crate::pathfinder::TunnelWormholes>,
    scope: Option<&HashSet<TileCoord>>,
) -> HashMap<(TileCoord, u8), bool> {
    let mut greens = exit_green.clone();
    let mut combos = Vec::new();
    for (c, tile) in signal_tiles_in_scope(map, scope) {
        let present = rail_signal_present_mask(tile.m3);
        let rails = tile.m5 & 0x3F;
        for bit in 0..4u8 {
            if present & (1 << bit) == 0 {
                continue;
            }
            let sig_type = signal_track_for_bit(rails, bit)
                .map_or(SIGTYPE_BLOCK, |track| signal_type_for_track(tile.m2, track));
            if sig_type == SIGTYPE_COMBO {
                combos.push((c, bit, tile));
            }
        }
    }

    // Profundidad típica de árboles combo << 8; tope evita bucles patológicos.
    for _ in 0..8 {
        let mut changed = false;
        for &(c, bit, tile) in &combos {
            let rails = tile.m5 & 0x3F;
            let exit_dir = signal_exit_dir(rails, bit);
            let exit_ok = exit_green.get(&(c, bit)).copied().unwrap_or_else(|| {
                signal_bit_block_green(map, occupancy, c, &tile, bit, SIGTYPE_COMBO, wormholes)
            });
            let probe = explore_sig_segment(map, c, exit_dir, wormholes).with_green_flags(&greens);
            let entry_ok = if probe.has_exit {
                probe.has_green
            } else {
                true
            };
            let mut new_green = exit_ok && entry_ok;
            // Combo two-way: MultiExit + (ningún verde, o un solo verde con cara reversa verde).
            if new_green && is_bidir_signal_on_bit(&tile, bit) && probe.multi_exit {
                let rev_green = reverse_signal_bit(rails, bit)
                    .and_then(|rev| greens.get(&(c, rev)).copied())
                    .unwrap_or(false);
                if !probe.has_green || (!probe.multi_green && rev_green) {
                    new_green = false;
                }
            }
            let prev = greens.insert((c, bit), new_green);
            if prev != Some(new_green) {
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    greens
}

fn signal_bit_block_green(
    map: &Map,
    occupancy: &SignalOccupancy<'_>,
    c: TileCoord,
    tile: &Tile,
    bit: u8,
    sig_type: u8,
    wormholes: Option<&crate::pathfinder::TunnelWormholes>,
) -> bool {
    let exit_dir = signal_exit_dir(tile.m5 & 0x3F, bit);
    if is_pbs_signal_type(sig_type) {
        return occupancy.complete_reservation(map, c, exit_dir);
    }
    let block = rail_block_ahead_with_wormholes(map, c, exit_dir, wormholes);
    !occupancy.occupied(map, c, &block)
}

#[cfg(test)]
pub(super) fn compute_exit_signal_greens(
    map: &Map,
    vehicles: &[Vehicle],
    wormholes: Option<&crate::pathfinder::TunnelWormholes>,
) -> HashMap<(TileCoord, u8), bool> {
    compute_exit_signal_greens_scoped(map, &SignalOccupancy::new(vehicles), wormholes, None)
}

/// Calcula verdes sin inspeccionar señales fuera de `scope` (`None` = mapa completo).
pub(super) fn compute_exit_signal_greens_scoped(
    map: &Map,
    occupancy: &SignalOccupancy<'_>,
    wormholes: Option<&crate::pathfinder::TunnelWormholes>,
    scope: Option<&HashSet<TileCoord>>,
) -> HashMap<(TileCoord, u8), bool> {
    let mut exit_green = HashMap::new();
    for (c, tile) in signal_tiles_in_scope(map, scope) {
        let present = rail_signal_present_mask(tile.m3);
        let rails = tile.m5 & 0x3F;
        for bit in 0..4u8 {
            if present & (1 << bit) == 0 {
                continue;
            }
            let sig_type = signal_track_for_bit(rails, bit)
                .map_or(SIGTYPE_BLOCK, |track| signal_type_for_track(tile.m2, track));
            if sig_type == SIGTYPE_ENTRY {
                continue;
            }
            let green = signal_bit_block_green(map, occupancy, c, &tile, bit, sig_type, wormholes);
            exit_green.insert((c, bit), green);
        }
    }
    exit_green
}

fn signal_tiles_in_scope(map: &Map, scope: Option<&HashSet<TileCoord>>) -> Vec<(TileCoord, Tile)> {
    if let Some(scope) = scope {
        let mut coords: Vec<_> = scope.iter().copied().collect();
        coords.sort_unstable();
        return coords
            .into_iter()
            .filter_map(|c| map.get(c).map(|tile| (c, tile)))
            .filter(|(_, tile)| tile.kind == TileKind::Rail && rail_tile_is_signals(tile.m5))
            .collect();
    }

    let (w, h) = map.dimensions();
    let mut tiles = Vec::new();
    for y in 0..i32::try_from(h).unwrap_or(i32::MAX) {
        for x in 0..i32::try_from(w).unwrap_or(i32::MAX) {
            let c = TileCoord::new(x, y);
            if let Some(tile) = map
                .get(c)
                .filter(|tile| tile.kind == TileKind::Rail && rail_tile_is_signals(tile.m5))
            {
                tiles.push((c, tile));
            }
        }
    }
    tiles
}

pub(super) fn refresh_signal_tile_states(
    map: &Map,
    occupancy: &SignalOccupancy<'_>,
    c: TileCoord,
    tile: crate::map::Tile,
    signal_green: &HashMap<(TileCoord, u8), bool>,
    wormholes: Option<&crate::pathfinder::TunnelWormholes>,
) -> Option<crate::map::Tile> {
    if tile.kind != TileKind::Rail || !rail_tile_is_signals(tile.m5) {
        return None;
    }
    let present = rail_signal_present_mask(tile.m3);
    if present == 0 {
        return None;
    }
    let rails = tile.m5 & 0x3F;
    let mut states = 0u8;
    for bit in 0..4u8 {
        if present & (1 << bit) == 0 {
            continue;
        }
        let sig_type = signal_track_for_bit(rails, bit)
            .map_or(SIGTYPE_BLOCK, |track| signal_type_for_track(tile.m2, track));
        let green = if sig_type == SIGTYPE_ENTRY {
            let exit_dir = signal_exit_dir(rails, bit);
            let own_block_ok =
                signal_bit_block_green(map, occupancy, c, &tile, bit, SIGTYPE_BLOCK, wormholes);
            let probe =
                explore_sig_segment(map, c, exit_dir, wormholes).with_green_flags(signal_green);
            if probe.has_exit {
                // OpenTTD: entry verde solo si bloque propio libre Y Exit+Green en el segmento.
                own_block_ok && probe.has_green
            } else {
                own_block_ok
            }
        } else {
            signal_green.get(&(c, bit)).copied().unwrap_or_else(|| {
                signal_bit_block_green(map, occupancy, c, &tile, bit, sig_type, wormholes)
            })
        };
        if green {
            states |= 1 << bit;
        }
    }
    let mut out = tile;
    out.m3hi = (out.m3hi & 0x0F) | (states << 4);
    Some(out)
}
