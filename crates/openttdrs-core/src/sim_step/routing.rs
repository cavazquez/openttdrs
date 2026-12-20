use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

use rayon::prelude::*;

use crate::vehicle::VehicleKind;
use crate::{GameState, TileCoord, pathfinder, vehicle_ai};

#[derive(Debug, Clone, Copy, Default)]
#[allow(clippy::struct_field_names)]
pub(super) struct RoutingTimings {
    pub order_sync_ns: u64,
    pub station_route_ns: u64,
    pub station_route_trains: u32,
    pub station_route_candidates: u32,
    pub station_route_path_queries: u32,
    pub station_route_path_found: u32,
    pub station_route_path_ns: u64,
    pub station_route_path_max_ns: u64,
    pub generic_route_ns: u64,
}

/// Contadores del trabajo de selección de andén dentro de un tick.
///
/// La ruta completa es imprescindible para los trenes activos; por eso estos
/// datos permiten optimizarla sin convertir el planificador en un límite que
/// frene el movimiento de una partida importada.
#[derive(Debug, Clone, Copy, Default)]
struct StationRouteProfile {
    trains: u32,
    candidates: u32,
    path_queries: u32,
    path_found: u32,
    path_ns: u64,
    path_max_ns: u64,
}

/// Solicitud de ruta que no cambia la red ni depende de otro vehículo.
///
/// Se calcula en paralelo tras importar una partida grande y se aplica luego
/// por índice de vehículo, conservando el mismo orden determinista del estado.
#[derive(Debug, Clone, Copy)]
struct GenericRouteJob {
    vehicle_idx: usize,
    from: TileCoord,
    to: TileCoord,
    network: pathfinder::PathNetwork,
    ship_path_cost: Option<pathfinder::ShipPathCost>,
    ship_origin_trackdir_mask: Option<u16>,
}

impl GenericRouteJob {
    fn request(self) -> pathfinder::RouteRequest {
        pathfinder::RouteRequest {
            from: self.from,
            to: self.to,
            network: self.network,
            ship_cost: self.ship_path_cost,
            origin_trackdir_mask: self.ship_origin_trackdir_mask,
        }
    }

    fn result(self, path: Option<Vec<TileCoord>>) -> GenericRouteResult {
        GenericRouteResult {
            vehicle_idx: self.vehicle_idx,
            path,
            ship_path_cost: self.ship_path_cost,
            ship_origin_trackdir_mask: self.ship_origin_trackdir_mask,
        }
    }
}

fn compute_generic_route(
    map: &crate::Map,
    job: GenericRouteJob,
    wormholes: Option<&pathfinder::TunnelWormholes>,
) -> Option<Vec<TileCoord>> {
    job.ship_path_cost.map_or_else(
        || pathfinder::find_path_with_wormholes(map, job.from, job.to, job.network, wormholes),
        |cost| {
            job.ship_origin_trackdir_mask.map_or_else(
                || pathfinder::find_ship_path_with_cost(map, job.from, job.to, cost),
                |mask| {
                    pathfinder::find_ship_path_with_cost_and_trackdirs(
                        map, job.from, job.to, cost, mask,
                    )
                },
            )
        },
    )
}

#[derive(Debug)]
struct GenericRouteResult {
    vehicle_idx: usize,
    path: Option<Vec<TileCoord>>,
    ship_path_cost: Option<pathfinder::ShipPathCost>,
    ship_origin_trackdir_mask: Option<u16>,
}

#[derive(Debug)]
struct ShipDockRouteCandidate {
    key: (u32, usize, u32, i32, i32),
    dest: TileCoord,
    path: Vec<TileCoord>,
}

/// Por debajo de este tamaño, el overhead de sincronización supera el ahorro
/// y conviene resolver las búsquedas distintas secuencialmente.
const PARALLEL_GENERIC_ROUTE_THRESHOLD: usize = 32;
const SHIP_DOCKING_OCCUPANCY_PENALTY: u32 = 3 * crate::rail_pbs::YAPF_TILE_LENGTH;

impl StationRouteProfile {
    fn record_path(&mut self, elapsed_ns: u64, found: bool) {
        self.path_queries = self.path_queries.saturating_add(1);
        self.path_ns = self.path_ns.saturating_add(elapsed_ns);
        self.path_max_ns = self.path_max_ns.max(elapsed_ns);
        self.path_found = self.path_found.saturating_add(u32::from(found));
    }
}

/// Índice de ocupación/reserva ferroviaria para una pasada de adjudicación.
///
/// La comprobación legacy recorre toda la flota y reconstruye la topología del
/// consist por cada tesela de cada andén candidato. En una partida importada
/// con miles de vehículos eso escala de forma cuadrática, aunque la respuesta
/// para un andén sólo dependa de sus pocas teselas. Este índice preserva la
/// misma pregunta ("¿otro tren ocupa o reservó esta tesela?") con consultas
/// directas y se descarta al finalizar el tick.
#[derive(Debug, Default)]
struct TrainPlatformOccupancy {
    // The only query is whether any *other* train owns this tile. A
    // second distinct owner makes it unavailable to every train. A unit
    // reserving its own track must never count as a second owner.
    owners: ahash::AHashMap<TileCoord, Option<u32>>,
}

impl TrainPlatformOccupancy {
    fn from_state(state: &GameState) -> Self {
        let mut index = Self::default();
        for vehicle in state
            .vehicles
            .iter()
            .filter(|vehicle| vehicle.kind == VehicleKind::Train && vehicle.is_consist_head())
        {
            for step in &vehicle.reserved_steps {
                index.insert(step.tile, vehicle.id);
            }

            let consist = state.runtime.fleet_index.consist(vehicle.id);
            for &unit_id in consist {
                if let Some(slot) = state.runtime.fleet_index.slot(unit_id) {
                    index.insert(state.vehicles[slot].pos, vehicle.id);
                }
            }

            // Mantener el fallback de `consist_occupied_tiles` para saves que
            // declaran longitud sin encadenar las unidades físicas.
            if consist.len() <= 1 {
                let span = usize::try_from(
                    u32::from(vehicle.cached_total_length)
                        .div_ceil(u32::from(crate::train_consist::TILE_FRACTIONS))
                        .max(1),
                )
                .unwrap_or(usize::MAX);
                for &tile in vehicle
                    .rail_tile_history
                    .iter()
                    .take(span.saturating_sub(1))
                {
                    index.insert(tile, vehicle.id);
                }
            }
        }
        index
    }

    fn insert(&mut self, tile: TileCoord, id: u32) {
        let owner = self.owners.entry(tile).or_insert(Some(id));
        if *owner != Some(id) {
            *owner = None;
        }
    }

    fn platform_reserved_or_occupied(
        &self,
        platform: &[TileCoord],
        self_id: u32,
        already_reserved: &HashSet<crate::rail_pbs::ReservedRailStep>,
    ) -> bool {
        platform.iter().any(|tile| {
            already_reserved.iter().any(|step| step.tile == *tile)
                || self
                    .owners
                    .get(tile)
                    .is_some_and(|owner| *owner != Some(self_id))
        })
    }
}

pub(super) fn drain_signal_globset_now(state: &mut GameState) {
    let wormholes = state.jgr_tunnel_wormholes();
    let wh = if wormholes.is_empty() {
        None
    } else {
        Some(&wormholes)
    };
    crate::rail_signals::drain_signal_globset_indexed_with_wormholes(
        &mut state.map,
        &state.vehicles,
        &mut state.runtime.signal_tile_dirty,
        &mut state.runtime.signal_globset,
        &mut state.runtime.signal_spatial_index,
        wh,
    );
}

/// Encola y, si `_globset` llega a 64 entradas, drena de inmediato (`SIG_GLOB_UPDATE`).
pub(super) fn enqueue_signal_glob_flush(state: &mut GameState, tile: TileCoord) {
    crate::rail_signals::enqueue_signal_glob(&mut state.runtime.signal_globset, tile);
    if crate::rail_signals::signal_globset_needs_flush(&state.runtime.signal_globset) {
        drain_signal_globset_now(state);
    }
}

pub(super) fn recompute_vehicle_paths(state: &mut GameState) {
    let _ = recompute_vehicle_paths_profiled(state);
}

#[allow(clippy::too_many_lines)]
pub(super) fn recompute_vehicle_paths_profiled(state: &mut GameState) -> RoutingTimings {
    let mut timings = RoutingTimings::default();
    state.runtime.path_cache.begin_tick(state.tick.get());
    let wormholes =
        pathfinder::TunnelWormholes::from_jgr_records(&state.map, &state.jgr_tunnels_from_footer);
    let wh = if wormholes.is_empty() {
        None
    } else {
        Some(&wormholes)
    };

    let p0 = Instant::now();
    state
        .runtime
        .terminal_spatial_index
        .ensure_current(&state.map, &state.stations);
    let mut order_depots = crate::depot::DepotSpatialIndex::default();
    for vehicle in &mut state.vehicles {
        vehicle.sync_order_destination_with_indexes(
            &state.map,
            &state.stations,
            &mut order_depots,
            &state.runtime.terminal_spatial_index,
        );
    }
    timings.order_sync_ns = nanos(p0);

    let p0 = Instant::now();
    // La ruta es una precondición de movimiento. Diferir la de un vehículo
    // activo lo hace frenar en seco y altera la simulación cargada desde SAV.
    // El trabajo pesado deberá presupuestarse fuera del tick (o conservando un
    // paso local válido); nunca omitiendo la ruta de un vehículo en marcha.
    let (station_route_resolved, station_profile) = route_station_bound_trains(state, wh);
    timings.station_route_ns = nanos(p0);
    timings.station_route_trains = station_profile.trains;
    timings.station_route_candidates = station_profile.candidates;
    timings.station_route_path_queries = station_profile.path_queries;
    timings.station_route_path_found = station_profile.path_found;
    timings.station_route_path_ns = station_profile.path_ns;
    timings.station_route_path_max_ns = station_profile.path_max_ns;

    let p0 = Instant::now();
    let mut nonrail_jobs = Vec::new();
    let mut rail_jobs = Vec::new();
    for (i, station_route_resolved) in station_route_resolved.iter().copied().enumerate() {
        if !state.vehicles[i].running {
            continue;
        }
        if state.vehicles[i].orders.is_empty() {
            state.vehicles[i].no_network_route_to_order = false;
            continue;
        }
        if state.vehicles[i].no_network_route_to_order {
            continue;
        }
        if station_route_resolved {
            continue;
        }
        if !state.vehicles[i].path.is_empty() {
            state.vehicles[i].no_network_route_to_order = false;
            continue;
        }
        if state.vehicles[i].pos == state.vehicles[i].dest {
            state.vehicles[i].no_network_route_to_order = false;
            continue;
        }
        let net = pathfinder::path_network_for_vehicle(state.vehicles[i].kind);
        if net == pathfinder::PathNetwork::Rail {
            rail_jobs.push(i);
        } else {
            let ship_path_cost = (state.vehicles[i].kind == VehicleKind::Ship).then(|| {
                let engine = crate::newgrf_callback::engine_for_vehicle_catalog(
                    &state.engine_catalog,
                    &state.vehicles[i],
                );
                pathfinder::ShipPathCost::from_engine_with_settings(engine, &state.pathfinding)
            });
            let ship_origin_trackdir_mask = (state.vehicles[i].kind == VehicleKind::Ship
                && (state.vehicles[i].ship_pos_valid || state.vehicles[i].ship_state != 0))
                .then(|| {
                    crate::ship_movement::ship_vehicle_origin_trackdir_mask(
                        &state.vehicles[i],
                        Some(&state.map),
                    )
                })
                .flatten();
            nonrail_jobs.push(GenericRouteJob {
                vehicle_idx: i,
                from: state.vehicles[i].pos,
                to: state.vehicles[i].dest,
                network: net,
                ship_path_cost,
                ship_origin_trackdir_mask,
            });
        }
    }

    state.runtime.path_cache.prepare(&state.map, wh);
    let mut nonrail_paths = Vec::with_capacity(nonrail_jobs.len());
    let mut unique = Vec::<GenericRouteJob>::new();
    let mut users = Vec::<Vec<usize>>::new();
    let mut pending_by_request = HashMap::new();
    for (slot, job) in nonrail_jobs.iter().copied().enumerate() {
        let request = job.request();
        if let pathfinder::CachedRoute::Hit(path) = state.runtime.path_cache.lookup(request) {
            nonrail_paths.push(Some(job.result(path)));
        } else {
            nonrail_paths.push(None);
            let pending = *pending_by_request.entry(request).or_insert_with(|| {
                let pending = unique.len();
                unique.push(job);
                users.push(Vec::new());
                pending
            });
            users[pending].push(slot);
        }
    }
    // Only unresolved, distinct requests enter the solver. Cache hits and
    // publication stay in fleet order, independent of worker completion order.
    let computed: Vec<_> = if unique.len() >= PARALLEL_GENERIC_ROUTE_THRESHOLD {
        unique
            .par_iter()
            .map(|&job| compute_generic_route(&state.map, job, wh))
            .collect()
    } else {
        unique
            .iter()
            .map(|&job| compute_generic_route(&state.map, job, wh))
            .collect()
    };
    for ((job, users), path) in unique.into_iter().zip(users).zip(computed) {
        state
            .runtime
            .path_cache
            .insert_result(job.request(), path.clone());
        for slot in users {
            nonrail_paths[slot] = Some(nonrail_jobs[slot].result(path.clone()));
        }
    }
    for GenericRouteResult {
        vehicle_idx: i,
        path,
        ship_path_cost,
        ship_origin_trackdir_mask,
    } in nonrail_paths.into_iter().flatten()
    {
        // `UpdateOrderDest` conserva el amarre geométricamente más cercano como
        // fast path. Para estaciones con varios `DockingTile`, `YapfShip`
        // compara la ruta real a cada pieza: el más cercano en coordenadas no
        // necesariamente es el de menor coste náutico cuando hay canales,
        // costas u obstáculos intermedios.
        if state.vehicles[i].kind == VehicleKind::Ship
            && ship_has_multiple_docking_candidates(state, i)
            && let Some(ship_path_cost) = ship_path_cost
            && let Some((dest, dock_path)) =
                route_ship_to_available_dock(state, i, ship_path_cost, ship_origin_trackdir_mask)
        {
            state.vehicles[i].dest = dest;
            state.vehicles[i].path = dock_path.into_iter().collect();
            state.vehicles[i].no_network_route_to_order = false;
        } else if let Some(path) = path {
            state.vehicles[i].path = path.into_iter().collect();
            state.vehicles[i].no_network_route_to_order = false;
        } else {
            state.vehicles[i].no_network_route_to_order = true;
        }
    }

    for i in rail_jobs {
        let from = state.vehicles[i].pos;
        let to = state.vehicles[i].dest;
        let path = pathfinder::find_rail_path_for_engine_with_catalog(
            &state.map,
            from,
            to,
            wh,
            state.vehicles[i].engine_id,
            &state.engine_catalog,
        );
        if let Some(path) = path {
            state.vehicles[i].path = path.into_iter().collect();
            state.vehicles[i].no_network_route_to_order = false;
        } else {
            // Estación multi-andén: el andén alineado puede no tener ruta
            // (PBS one-way / vía muerta); probar el resto de plataformas.
            let mut routed = false;
            if state.vehicles[i].kind == VehicleKind::Train
                && let Some(crate::vehicle::VehicleOrder::Station { station, .. }) =
                    state.vehicles[i].current_order_ref().copied()
            {
                let candidates =
                    crate::station::rail_station_stop_candidates(&state.map, station, from);
                for alt in candidates {
                    if alt == to {
                        continue;
                    }
                    let alt_path = pathfinder::find_rail_path_for_engine_with_catalog(
                        &state.map,
                        from,
                        alt,
                        wh,
                        state.vehicles[i].engine_id,
                        &state.engine_catalog,
                    );
                    if let Some(path) = alt_path {
                        state.vehicles[i].dest = alt;
                        state.vehicles[i].path = path.into_iter().collect();
                        state.vehicles[i].no_network_route_to_order = false;
                        routed = true;
                        break;
                    }
                }
            }
            if !routed {
                state.vehicles[i].no_network_route_to_order = true;
            }
        }
    }
    timings.generic_route_ns = nanos(p0);
    timings
}

/// Encuentra una ruta naval a cualquier amarre físico de la estación.
///
/// El destino sincronizado antes de esta fase conserva el fast path del amarre
/// más cercano. Para estaciones con varias piezas, esta búsqueda evalúa todos
/// los `DockingTile` físicos y permite elegir el de menor ruta navegable, como
/// hace `YapfShip` al resolver una estación nativa multi-muelle.
fn ship_docking_occupancy_penalty(
    state: &GameState,
    vehicle_idx: usize,
    path: &[TileCoord],
) -> u32 {
    let Some(vehicle) = state.vehicles.get(vehicle_idx) else {
        return 0;
    };
    let docking_tiles: HashSet<TileCoord> = path
        .iter()
        .copied()
        .filter(|&tile| {
            state.map.get(tile).is_some_and(|raw| {
                raw.m1 & 0x80 != 0
                    && crate::ship_movement::is_water_network_tile_at(&state.map, tile)
            })
        })
        .collect();
    docking_tiles
        .into_iter()
        .map(|tile| {
            let occupied = state
                .vehicles
                .iter()
                .filter(|other| {
                    other.kind == VehicleKind::Ship
                        && other.id != vehicle.id
                        && other.pos == tile
                        && other.ship_state & crate::ship_movement::SHIP_STATE_DEPOT == 0
                        && !state
                            .map
                            .get(other.pos)
                            .is_some_and(|raw| raw.kind == crate::TileKind::ShipDepot)
                })
                .count();
            u32::try_from(occupied)
                .unwrap_or(u32::MAX)
                .saturating_mul(SHIP_DOCKING_OCCUPANCY_PENALTY)
        })
        .fold(0, u32::saturating_add)
}

fn route_ship_to_available_dock(
    state: &mut GameState,
    vehicle_idx: usize,
    ship_path_cost: pathfinder::ShipPathCost,
    ship_origin_trackdir_mask: Option<u16>,
) -> Option<(TileCoord, Vec<TileCoord>)> {
    let vehicle = &state.vehicles[vehicle_idx];
    let Some(crate::vehicle::VehicleOrder::Station { station, .. }) =
        vehicle.current_order_ref().copied()
    else {
        return None;
    };
    let from = vehicle.pos;
    let candidates =
        crate::station::ship_docking_tiles_for_station(&state.map, &state.stations, station, from);
    let mut best: Option<ShipDockRouteCandidate> = None;
    for candidate in candidates {
        let path = if from == candidate {
            Some(Vec::new())
        } else {
            match ship_origin_trackdir_mask {
                Some(trackdir_mask) => pathfinder::find_ship_path_cached_with_trackdirs(
                    &state.map,
                    &mut state.runtime.path_cache,
                    from,
                    candidate,
                    ship_path_cost,
                    trackdir_mask,
                ),
                None => pathfinder::find_ship_path_cached(
                    &state.map,
                    &mut state.runtime.path_cache,
                    from,
                    candidate,
                    ship_path_cost,
                ),
            }
        };
        let Some(path) = path else {
            continue;
        };
        let key = (
            match ship_origin_trackdir_mask {
                Some(trackdir_mask) => pathfinder::ship_path_cost_for_path_with_trackdirs(
                    &state.map,
                    from,
                    &path,
                    ship_path_cost,
                    trackdir_mask,
                ),
                None => {
                    pathfinder::ship_path_cost_for_path(&state.map, from, &path, ship_path_cost)
                }
            }
            .saturating_add(ship_docking_occupancy_penalty(state, vehicle_idx, &path)),
            path.len(),
            candidate.x.abs_diff(from.x) + candidate.y.abs_diff(from.y),
            candidate.x,
            candidate.y,
        );
        if best.as_ref().is_none_or(|best| key < best.key) {
            best = Some(ShipDockRouteCandidate {
                key,
                dest: candidate,
                path,
            });
        }
    }
    best.map(|candidate| (candidate.dest, candidate.path))
}

/// Indica si una orden naval tiene más de un amarre físico elegible.
///
/// El routing genérico sigue siendo suficiente para estaciones con una sola
/// pieza. La selección completa se reserva para estaciones unidas para no
/// repetir búsquedas de agua innecesarias en la flota normal.
#[must_use]
fn ship_has_multiple_docking_candidates(state: &GameState, vehicle_idx: usize) -> bool {
    let vehicle = &state.vehicles[vehicle_idx];
    let Some(crate::vehicle::VehicleOrder::Station { station, .. }) = vehicle.current_order_ref()
    else {
        return false;
    };
    crate::station::ship_docking_tiles_for_station(
        &state.map,
        &state.stations,
        *station,
        vehicle.pos,
    )
    .len()
        > 1
}

/// Sincroniza destinos y adjudica primero los andenes a los trenes más cercanos.
/// El orden del `Vec<Vehicle>` no debe darle prioridad a un tren lejano sobre
/// otro que ya está entrando en la estación.
fn route_station_bound_trains(
    state: &mut GameState,
    wormholes: Option<&pathfinder::TunnelWormholes>,
) -> (Vec<bool>, StationRouteProfile) {
    let mut claimed_platform_tiles = HashSet::new();
    let mut station_route_resolved = vec![false; state.vehicles.len()];
    let mut profile = StationRouteProfile::default();
    let mut platform_occupancy = None;
    let mut train_priority: Vec<usize> = state
        .vehicles
        .iter()
        .enumerate()
        .filter(|(_, vehicle)| {
            vehicle.kind == VehicleKind::Train
                && vehicle.is_consist_head()
                && vehicle.running
                && vehicle.path.is_empty()
                // `OT_LOADING` mantiene el destino físico en el andén hasta
                // que `HandleLoading` cierra la parada. No volver a adjudicar
                // otro andén durante esa ventana: ProcessOrders nativo tampoco
                // reescribe la orden mientras el tren está cargando.
                && !vehicle.awaiting_load_window
                // Reaching the final platform tile exhausts the tile path,
                // but VehicleEnter_Station still needs its sub-tile distance.
                // Keep that destination until the front reaches BeginLoading.
                && !vehicle.train_station_stop_pending(Some(&state.map))
                // Un fallo de ruta ya se registra en esta bandera. Reintentar
                // la misma búsqueda YAPF en cada tick vuelve a congelar una
                // partida importada hasta que cambie la red u órdenes.
                && !vehicle.no_network_route_to_order
                && matches!(
                    vehicle.current_order_ref(),
                    Some(crate::vehicle::VehicleOrder::Station { .. })
                )
        })
        .map(|(index, _)| index)
        .collect();
    train_priority.sort_by_key(|&index| {
        let vehicle = &state.vehicles[index];
        (
            vehicle.pos.x.abs_diff(vehicle.dest.x) + vehicle.pos.y.abs_diff(vehicle.dest.y),
            vehicle.id,
        )
    });
    profile.trains = u32::try_from(train_priority.len()).unwrap_or(u32::MAX);
    for index in train_priority {
        let from = state.vehicles[index].pos;
        let to = state.vehicles[index].dest;
        // Un tren puede agotar un path de una sola tesela justo antes de
        // entrar/salir de un andén. Resolver ese salto directamente evita
        // iniciar YAPF sobre toda la red para un vecino ya conectado.
        if crate::rail_pbs::track_on_departure_tile(&state.map, from, to).is_some()
            && crate::rail_pbs::track_for_rail_step(&state.map, from, to).is_some()
        {
            let Some(crate::vehicle::VehicleOrder::Station {
                station,
                stop_location,
                ..
            }) = state.vehicles[index].current_order_ref().copied()
            else {
                continue;
            };
            assign_train_station_route(state, index, station, stop_location, to, vec![to]);
            station_route_resolved[index] = true;
            continue;
        }
        station_route_resolved[index] = route_train_to_available_platform(
            state,
            index,
            wormholes,
            &mut claimed_platform_tiles,
            &mut platform_occupancy,
            &mut profile,
        );
    }
    (station_route_resolved, profile)
}

/// Recalcula únicamente el próximo andén de un tren cuya orden avanzó durante
/// `LoadUnloadStation`. La pasada normal de routing ocurre antes de
/// `Train::Tick`; este punto reproduce el `ProcessOrders` que `OpenTTD` ejecuta
/// al cerrar `OT_LOADING`, sin rehacer las rutas de toda la flota.
pub(super) fn reroute_train_after_station_departure(state: &mut GameState, vehicle_idx: usize) {
    let Some(vehicle) = state.vehicles.get(vehicle_idx) else {
        return;
    };
    if vehicle.kind != VehicleKind::Train
        || !vehicle.is_consist_head()
        || !matches!(
            vehicle.current_order_ref(),
            Some(crate::vehicle::VehicleOrder::Station { .. })
        )
    {
        return;
    }
    let wormholes =
        pathfinder::TunnelWormholes::from_jgr_records(&state.map, &state.jgr_tunnels_from_footer);
    let wh = (!wormholes.is_empty()).then_some(&wormholes);
    let mut claimed_platform_tiles = HashSet::new();
    let mut platform_occupancy = None;
    let mut profile = StationRouteProfile::default();
    let _ = route_train_to_available_platform(
        state,
        vehicle_idx,
        wh,
        &mut claimed_platform_tiles,
        &mut platform_occupancy,
        &mut profile,
    );
}

/// Conserva el destino geométrico que usa YAPF y, sólo cuando el controlador
/// ferroviario lo necesita, añade el tile contiguo donde se confirma la
/// llegada. El destino geométrico no se reemplaza: hacerlo cambia la ruta y
/// las reservas varios ticks antes del stop real.
fn assign_train_station_route(
    state: &mut GameState,
    vehicle_idx: usize,
    station: TileCoord,
    stop_location: crate::vehicle::OrderStopLocation,
    candidate: TileCoord,
    mut path: Vec<TileCoord>,
) {
    let (from, direction, train_length) = {
        let vehicle = &state.vehicles[vehicle_idx];
        (vehicle.pos, vehicle.direction, vehicle.cached_total_length)
    };
    let controller_target = crate::station::rail_station_controller_stop_tile_for_platform_osl(
        &state.map,
        station,
        from,
        candidate,
        stop_location,
        train_length,
    );
    let previous = if path.len() >= 2 {
        path[path.len() - 2]
    } else {
        from
    };
    let can_extend =
        path.last().copied() == Some(candidate) || (path.is_empty() && from == candidate);
    let route_heading = if path.is_empty() && from == candidate {
        direction
    } else {
        crate::vehicle::direction_from_tile_step(previous, candidate)
    };
    let same_heading = controller_target.is_some_and(|target| {
        route_heading == crate::vehicle::direction_from_tile_step(candidate, target)
    });
    let arrival_target = controller_target.filter(|&target| {
        target != candidate
            && can_extend
            && same_heading
            && crate::rail_pbs::track_on_departure_tile(&state.map, candidate, target).is_some()
            && crate::rail_pbs::track_for_rail_step(&state.map, candidate, target).is_some()
    });
    if let Some(target) = arrival_target {
        path.push(target);
    }
    let train = &mut state.vehicles[vehicle_idx];
    train.dest = candidate;
    train.path = VecDeque::from(path);
    train.train_station_arrival_target = arrival_target;
    train.no_network_route_to_order = false;
}

fn nanos(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn station_departure_path_is_connected(
    state: &GameState,
    vehicle_idx: usize,
    from: TileCoord,
) -> bool {
    let vehicle = &state.vehicles[vehicle_idx];
    vehicle.train_station_departure_hold
        && vehicle.path.front().is_some_and(|next| {
            crate::rail_pbs::track_on_departure_tile(&state.map, from, *next).is_some()
                && crate::rail_pbs::track_for_rail_step(&state.map, from, *next).is_some()
        })
}

/// Asigna un andén libre de forma independiente. Devuelve `true` cuando la
/// orden de estación quedó resuelta (con ruta o esperando un andén), para que
/// el fallback genérico no vuelva a elegir la primera plataforma ocupada.
fn route_train_to_available_platform(
    state: &mut GameState,
    vehicle_idx: usize,
    wormholes: Option<&pathfinder::TunnelWormholes>,
    claimed_platform_tiles: &mut HashSet<TileCoord>,
    platform_occupancy: &mut Option<TrainPlatformOccupancy>,
    profile: &mut StationRouteProfile,
) -> bool {
    let (from, vehicle_id, engine_id, cached_total_length) = {
        let vehicle = &state.vehicles[vehicle_idx];
        (
            vehicle.pos,
            vehicle.id,
            vehicle.engine_id,
            vehicle.cached_total_length,
        )
    };
    let order = state.vehicles[vehicle_idx].current_order_ref().copied();
    let Some(crate::vehicle::VehicleOrder::Station {
        station,
        stop_location,
        ..
    }) = order
    else {
        return false;
    };
    state.vehicles[vehicle_idx].train_station_arrival_target = None;
    let candidates = crate::station::rail_station_stop_candidates_osl(
        &state.map,
        station,
        from,
        stop_location,
        cached_total_length,
    );
    profile.candidates = profile
        .candidates
        .saturating_add(u32::try_from(candidates.len()).unwrap_or(u32::MAX));
    if candidates.is_empty() {
        state.vehicles[vehicle_idx].no_network_route_to_order = true;
        state.vehicles[vehicle_idx].path.clear();
        return true;
    }
    // Si ya está sobre un andén válido de esta orden, conservarlo antes de
    // explorar los otros. El orden de `candidates` no garantiza que el andén
    // actual vaya primero y eso disparaba YAPF hacia plataformas remotas en
    // cada tick aunque el tren ya hubiera llegado.
    if candidates.contains(&from) {
        // `LoadUnloadStation` avanza una orden de estación de un solo andén
        // hacia sí misma antes de que `Train::Tick` pueda salir. En esa
        // transición la ruta que quedó en la cabeza ya es la continuación
        // física del andén (y contiene la señal PBS de salida); tratar el
        // andén como una llegada nueva la reemplaza por una cola vacía y
        // elimina la reserva antes de que el tren cruce el primer píxel.
        // Conservarla aquí sólo está permitido durante la ventana explícita
        // de salida y cuando el primer paso sigue conectado a la plataforma.
        if station_departure_path_is_connected(state, vehicle_idx, from) {
            state.vehicles[vehicle_idx].train_station_arrival_target = None;
            state.vehicles[vehicle_idx].no_network_route_to_order = false;
            return true;
        }
        assign_train_station_route(state, vehicle_idx, station, stop_location, from, Vec::new());
        return true;
    }

    let no_prior_reservations = HashSet::new();
    let mut occupied_fallback: Option<(TileCoord, Vec<TileCoord>, Vec<TileCoord>)> = None;
    for candidate in candidates {
        let platform =
            crate::station::rail_station_platform_track_tiles(&state.map, station, candidate);
        if platform.is_empty() {
            continue;
        }
        let claimed = platform
            .iter()
            .any(|tile| claimed_platform_tiles.contains(tile));
        // Routes assigned in this pass only change destinations and paths.
        // Positions and reservations are stable. Most ticks have no candidate
        // platform at all, so only build this snapshot on the first query.
        let occupied = platform_occupancy
            .get_or_insert_with(|| TrainPlatformOccupancy::from_state(state))
            .platform_reserved_or_occupied(&platform, vehicle_id, &no_prior_reservations);
        let path = if from == candidate {
            Some(Vec::new())
        } else {
            let started = Instant::now();
            let path = pathfinder::find_rail_path_for_engine_with_catalog(
                &state.map,
                from,
                candidate,
                wormholes,
                engine_id,
                &state.engine_catalog,
            );
            profile.record_path(nanos(started), path.is_some());
            path
        };
        let Some(path) = path else {
            continue;
        };
        // Un andén adjudicado a otro tren en este mismo tick sigue siendo un
        // destino válido de espera. Quitarle toda ruta al tercer tren (dos
        // andenes ya adjudicados) puede inmovilizarlo en la estación opuesta y
        // provocar un deadlock; las señales/PBS ya forman la cola antes del
        // acceso sin permitir que dos consists ocupen la plataforma.
        if claimed || occupied {
            occupied_fallback.get_or_insert((candidate, path, platform));
            continue;
        }
        claimed_platform_tiles.extend(platform);
        assign_train_station_route(state, vehicle_idx, station, stop_location, candidate, path);
        return true;
    }

    // Si ambos andenes están ocupados, avanzar hacia uno sin reservarlo. Las
    // señales lo detendrán antes del acceso si todavía no se liberó; impedir la
    // salida bloquearía dos estaciones llenas para siempre.
    if let Some((candidate, path, _platform)) = occupied_fallback {
        // No marcar como nueva adjudicación un andén que ya está ocupado.
        // En particular, su tren actual debe poder conservar la ruta hasta el
        // punto de parada y luego salir; adjudicárselo a un tren en espera lo
        // dejaba sin path y congelaba toda la cola.
        assign_train_station_route(state, vehicle_idx, station, stop_location, candidate, path);
        return true;
    }
    state.vehicles[vehicle_idx].train_station_arrival_target = None;
    state.vehicles[vehicle_idx].no_network_route_to_order = true;
    state.vehicles[vehicle_idx].path.clear();
    true
}

/// Extiende el camino de vehículos sin órdenes (paridad `OpenTTD`: trenes/barcos
/// siguen la red; carretera elige ramas al azar; aviones van al hangar).
pub(super) fn extend_orderless_vehicle_paths(state: &mut GameState) {
    let wormholes =
        pathfinder::TunnelWormholes::from_jgr_records(&state.map, &state.jgr_tunnels_from_footer);
    let wh = if wormholes.is_empty() {
        None
    } else {
        Some(&wormholes)
    };
    for i in 0..state.vehicles.len() {
        if !state.vehicles[i].running || !state.vehicles[i].orders.is_empty() {
            continue;
        }
        if !state.vehicles[i].path.is_empty() {
            continue;
        }
        let pos = state.vehicles[i].pos;
        let prev = if state.vehicles[i].origin == pos {
            None
        } else {
            Some(state.vehicles[i].origin)
        };
        let preferred = dir_from_vehicle(&state.vehicles[i], prev);
        let id = state.vehicles[i].id;
        let tick = state.tick;

        match state.vehicles[i].kind {
            VehicleKind::Train => {
                if let Some(next) =
                    vehicle_ai::orderless_rail_next(&state.map, pos, prev, preferred, id, tick)
                {
                    state.vehicles[i].path.push_back(next);
                }
            }
            VehicleKind::Ship => {
                if let Some(next) =
                    vehicle_ai::orderless_water_next(&state.map, pos, prev, preferred, id, tick)
                {
                    state.vehicles[i].path.push_back(next);
                }
            }
            VehicleKind::Bus | VehicleKind::Truck => {
                if let Some(next) = vehicle_ai::orderless_road_next(&state.map, pos, prev, id, tick)
                {
                    state.vehicles[i].path.push_back(next);
                }
            }
            VehicleKind::Tram => {
                if let Some(next) = vehicle_ai::orderless_tram_next(&state.map, pos, prev, id, tick)
                {
                    state.vehicles[i].path.push_back(next);
                }
            }
            VehicleKind::Aircraft => {
                if pos != state.vehicles[i].dest {
                    continue;
                }
                let owner = state.vehicles[i].owner;
                let engine = crate::newgrf_callback::engine_for_vehicle_catalog(
                    &state.engine_catalog,
                    &state.vehicles[i],
                );
                let is_helicopter = crate::engine::aircraft_is_helicopter_def(engine);
                let Some(hangar) = vehicle_ai::orderless_aircraft_hangar(
                    &state.map,
                    pos,
                    owner,
                    is_helicopter,
                    &state.stations,
                    &mut state.runtime.depot_spatial_index,
                ) else {
                    continue;
                };
                if hangar == pos {
                    continue;
                }
                if let Some(path) = pathfinder::find_path_cached(
                    &state.map,
                    &mut state.runtime.path_cache,
                    pos,
                    hangar,
                    pathfinder::PathNetwork::Air,
                    wh,
                ) {
                    // `HandleMissingAircraftOrders` termina llamando a
                    // `SendToDepot` sin `Service`, que crea una orden temporal
                    // de depósito con `Halt`. El modelo local guarda ese
                    // `current_order` en la lista para que la llegada detenga
                    // el avión, igual que los demás desvíos implícitos.
                    state.vehicles[i]
                        .orders
                        .push(crate::vehicle::VehicleOrder::depot(hangar));
                    state.vehicles[i].current_order = 0;
                    state.vehicles[i].cur_implicit_order_index = 0;
                    state.vehicles[i].dest = hangar;
                    state.vehicles[i].no_network_route_to_order = false;
                    state.vehicles[i].path = path.into_iter().collect();
                }
            }
        }
    }
}

pub(super) fn assign_orderless_wander_destinations(state: &mut GameState) {
    // Compat: camiones sin red de carretera siguen usando Manhattan hacia `dest`.
    for i in 0..state.vehicles.len() {
        if !matches!(
            state.vehicles[i].kind,
            VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
        ) {
            continue;
        }
        if state.vehicles[i].running
            && state.vehicles[i].orders.is_empty()
            && state.vehicles[i].path.is_empty()
            && state.vehicles[i].pos == state.vehicles[i].dest
        {
            let prev = if state.vehicles[i].origin == state.vehicles[i].pos {
                None
            } else {
                Some(state.vehicles[i].origin)
            };
            let has_next = match state.vehicles[i].kind {
                VehicleKind::Tram => vehicle_ai::orderless_tram_next(
                    &state.map,
                    state.vehicles[i].pos,
                    prev,
                    state.vehicles[i].id,
                    state.tick,
                )
                .is_some(),
                _ => vehicle_ai::orderless_road_next(
                    &state.map,
                    state.vehicles[i].pos,
                    prev,
                    state.vehicles[i].id,
                    state.tick,
                )
                .is_some(),
            };
            if !has_next
                && let Some(dest) = vehicle_ai::orderless_wander_destination(
                    &state.map,
                    state.vehicles[i].id,
                    state.vehicles[i].pos,
                    state.vehicles[i].origin,
                    state.tick,
                )
            {
                state.vehicles[i].dest = dest;
            }
        }
    }
}

pub(super) fn dir_from_vehicle(vehicle: &crate::Vehicle, prev: Option<TileCoord>) -> u8 {
    if let Some(previous) = prev
        && let Some(dir) = crate::rail_signals::dir_from_to(previous, vehicle.pos)
    {
        return dir;
    }
    vehicle_ai::vehicle_direction_to_diag(vehicle.direction)
}

#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::unwrap_used
)]
mod tests {
    use super::*;
    use crate::rail_pbs::ReservedRailStep;
    use crate::vehicle::Vehicle;

    #[test]
    fn exhausted_platform_path_keeps_subtile_stop_until_begin_loading() {
        let mut state = GameState::new(16, 8);
        crate::apply_command(
            &mut state,
            &crate::Command::PlaceRailStationArea {
                origin: TileCoord::new(4, 3),
                axis_y: false,
                platforms: 1,
                length: 6,
            },
        )
        .unwrap();
        let end = TileCoord::new(9, 3);
        let mut train = Vehicle::new(1, VehicleKind::Train, end, end);
        train.engine_id = Some(crate::engine::ENGINE_TRAIN_SH_8P);
        train.direction = crate::DIR_SW;
        train.cur_speed = 60;
        train.running = true;
        train.cached_total_length = 96;
        train.unit_length = 8;
        train.orders = vec![crate::VehicleOrder::station(state.stations[0].pos)];
        state.vehicles.push(train);
        for _ in 0..100 {
            recompute_vehicle_paths(&mut state);
            assert_eq!(state.vehicles[0].dest, end);
            assert!(state.vehicles[0].path.is_empty());
            state.vehicles[0].step_with_map(Some(&state.map));
            assert_eq!(state.vehicles[0].pos, end);
            if state.vehicles[0].awaiting_load_window {
                assert_eq!(state.vehicles[0].rail_pixel, 12);
                return;
            }
        }
        panic!("front engine did not reach its native stop coordinate");
    }

    #[test]
    fn large_route_batch_shares_searches_and_keeps_vehicle_publication_order() {
        let mut state = GameState::new(6, 6);
        let from = TileCoord::new(0, 0);
        let to = TileCoord::new(4, 0);
        for x in 0..=4 {
            let coord = TileCoord::new(x, 0);
            state.map.set_kind(coord, crate::TileKind::Road).unwrap();
            state.map.set_mapt_m5(coord, 0x20, 0x0A).unwrap();
        }
        let expected = pathfinder::find_path_with_wormholes(
            &state.map,
            from,
            to,
            pathfinder::PathNetwork::Road,
            None,
        )
        .unwrap();
        for id in (0..40).rev() {
            let mut vehicle = Vehicle::new(id, VehicleKind::Truck, from, to);
            vehicle.running = true;
            vehicle.orders = vec![crate::vehicle::VehicleOrder::tile(to)];
            state.vehicles.push(vehicle);
        }
        let ids: Vec<_> = state.vehicles.iter().map(|v| v.id).collect();
        recompute_vehicle_paths(&mut state);
        assert_eq!(state.runtime.path_cache.stats().computations, 1);
        assert_eq!(state.vehicles.iter().map(|v| v.id).collect::<Vec<_>>(), ids);
        assert!(
            state
                .vehicles
                .iter()
                .all(|v| v.path.iter().copied().collect::<Vec<_>>() == expected)
        );

        // Another vehicle needs the same trip on a later tick: no new search.
        state.vehicles[0].path.clear();
        state.tick.advance();
        recompute_vehicle_paths(&mut state);
        assert_eq!(state.runtime.path_cache.stats().computations, 1);
        assert_eq!(state.runtime.path_cache.stats().hits, 1);
    }

    #[test]
    fn a_train_can_use_its_own_reserved_tile_until_another_train_shares_it() {
        let tile = TileCoord::new(3, 1);
        let mut state = GameState::new(8, 8);
        let mut lead = Vehicle::new(10, VehicleKind::Train, tile, tile);
        lead.reserved_steps.push(ReservedRailStep::new(tile, 1));
        state.vehicles = vec![lead];
        state.runtime.fleet_index.rebuild(&state.vehicles);
        let alone = TrainPlatformOccupancy::from_state(&state);
        assert!(!alone.platform_reserved_or_occupied(&[tile], 10, &HashSet::new()));
        assert!(alone.platform_reserved_or_occupied(&[tile], 20, &HashSet::new()));

        let other = TileCoord::new(2, 1);
        let mut second = Vehicle::new(20, VehicleKind::Train, other, tile);
        second.reserved_steps.push(ReservedRailStep::new(tile, 1));
        state.vehicles.push(second);
        for _ in 0..2 {
            state.vehicles.reverse();
            state.runtime.fleet_index.rebuild(&state.vehicles);
            let shared = TrainPlatformOccupancy::from_state(&state);
            for id in [10, 20, 30] {
                assert!(shared.platform_reserved_or_occupied(&[tile], id, &HashSet::new()));
            }
        }
    }

    #[test]
    fn platform_occupancy_index_keeps_self_out_and_indexes_consists_and_reservations() {
        let own = TileCoord::new(1, 1);
        let wagon = TileCoord::new(2, 1);
        let other = TileCoord::new(3, 1);
        let reserved = TileCoord::new(4, 1);
        let mut state = GameState::new(8, 8);

        let mut lead = Vehicle::new(10, VehicleKind::Train, own, own);
        let mut follower = Vehicle::new(11, VehicleKind::Train, wagon, wagon);
        lead.next_unit = Some(follower.id);
        follower.prev_unit = Some(lead.id);
        let mut another = Vehicle::new(20, VehicleKind::Train, other, other);
        another
            .reserved_steps
            .push(ReservedRailStep::new(reserved, 0x01));
        state.vehicles = vec![lead, follower, another];
        state.runtime.fleet_index.rebuild(&state.vehicles);

        let index = TrainPlatformOccupancy::from_state(&state);
        let no_prior_reservations = HashSet::new();

        assert!(
            !index.platform_reserved_or_occupied(&[own, wagon], 10, &no_prior_reservations),
            "la propia cabeza y sus vagones no ocupan su andén"
        );
        assert!(
            index.platform_reserved_or_occupied(&[wagon], 20, &no_prior_reservations),
            "el vagón del otro consist ocupa la plataforma"
        );
        assert!(
            index.platform_reserved_or_occupied(&[reserved], 10, &no_prior_reservations),
            "una reserva de otro tren bloquea la plataforma"
        );
        assert!(
            index.platform_reserved_or_occupied(
                &[TileCoord::new(5, 1)],
                10,
                &HashSet::from([ReservedRailStep::new(TileCoord::new(5, 1), 0x01)]),
            ),
            "las reservas ya acumuladas siguen teniendo prioridad"
        );
    }

    #[test]
    fn ship_docking_occupancy_matches_yapf_and_ignores_depot_ships() {
        let mut state = GameState::new(8, 8);
        let docking = TileCoord::new(3, 3);
        crate::map::make_water_tile(&mut state.map, docking, crate::WaterClass::Sea)
            .expect("agua de amarre");
        let mut raw = state.map.get(docking).expect("amarre");
        raw.m1 |= 0x80;
        state.map.set_tile(docking, raw).expect("amarre raw");

        let own = Vehicle::new(10, VehicleKind::Ship, docking, docking);
        let other = Vehicle::new(20, VehicleKind::Ship, docking, docking);
        let mut in_depot = Vehicle::new(30, VehicleKind::Ship, docking, docking);
        in_depot.ship_state = crate::ship_movement::SHIP_STATE_DEPOT;
        state.vehicles = vec![own, other, in_depot];

        assert_eq!(
            ship_docking_occupancy_penalty(&state, 0, &[docking]),
            SHIP_DOCKING_OCCUPANCY_PENALTY,
            "YAPF cuenta el barco visible y excluye el propio y el del depósito"
        );
    }

    #[test]
    fn orderless_aircraft_fallback_creates_halt_depot_order() {
        let mut state = GameState::new(24, 24);
        crate::apply_command(
            &mut state,
            &crate::Command::PlaceAirportArea {
                origin: TileCoord::new(14, 14),
                axis_y: false,
                spec: crate::AirportSpecId::Small,
            },
        )
        .unwrap();
        let hangar = state.stations[0]
            .airport_tiles
            .iter()
            .copied()
            .find(|&tile| crate::airport::airport_tile_is_hangar(&state.map, tile))
            .unwrap();
        let from = TileCoord::new(2, 2);
        let mut aircraft = Vehicle::new(1, VehicleKind::Aircraft, from, from);
        aircraft.aircraft_phase = crate::vehicle::AircraftPhase::Flying;
        state.vehicles.push(aircraft);

        extend_orderless_vehicle_paths(&mut state);

        assert!(matches!(
            state.vehicles[0].current_order_ref(),
            Some(crate::vehicle::VehicleOrder::Depot {
                depot,
                stop: true,
                ..
            }) if *depot == hangar
        ));
        assert_eq!(state.vehicles[0].dest, hangar);
        assert_eq!(state.vehicles[0].path.back(), Some(&hangar));
    }

    #[test]
    fn ship_routing_tries_alternate_joined_dock_when_nearest_is_unreachable() {
        let mut state = GameState::new(20, 20);
        let first_land = TileCoord::new(5, 4);
        let second_land = TileCoord::new(5, 10);
        let first_water = crate::station::dock_water_tile(first_land, 1);
        let second_water = crate::station::dock_water_tile(second_land, 1);
        let first_docking = TileCoord::new(5, 6);
        let second_docking = TileCoord::new(5, 12);
        let native_id = 23_u16;

        for tile in [first_water, second_water] {
            crate::map::make_water_tile(&mut state.map, tile, crate::WaterClass::Sea)
                .expect("agua bajo el muelle");
        }
        for (land, water) in [(first_land, first_water), (second_land, second_water)] {
            for (tile, gfx) in [
                (land, 1_u8),
                (water, crate::station::DOCK_WATER_PART_GFX + 1),
            ] {
                let mut raw = state.map.get(tile).expect("tesela de muelle");
                raw.kind = crate::TileKind::Station;
                raw.mapt = 0x50;
                raw.m1 = crate::map::set_water_class_m1(raw.m1, crate::WaterClass::Sea);
                raw.m2 = native_id as u8;
                raw.m2_hi = (native_id >> 8) as u8;
                raw.m5 = gfx;
                raw.m6 = crate::station::STATION_TYPE_DOCK << 3;
                state.map.set_tile(tile, raw).unwrap();
            }
        }

        for y in 7..=12 {
            if y == second_water.y {
                continue;
            }
            let tile = TileCoord::new(5, y);
            crate::map::make_water_tile(&mut state.map, tile, crate::WaterClass::Sea)
                .expect("corredor naval");
        }
        // El amarre más cercano queda una altura por encima sin esclusa: es un
        // DockingTile válido, pero no pertenece a la cuenca del barco.
        crate::map::make_water_tile(&mut state.map, first_docking, crate::WaterClass::Sea)
            .expect("amarre aislado");
        state.map.set_height(first_docking, 2).unwrap();
        let mut first_docking_raw = state.map.get(first_docking).unwrap();
        first_docking_raw.m1 |= 0x80;
        state
            .map
            .set_tile(first_docking, first_docking_raw)
            .unwrap();

        let mut second_docking_raw = state.map.get(second_docking).unwrap();
        second_docking_raw.m1 |= 0x80;
        state
            .map
            .set_tile(second_docking, second_docking_raw)
            .unwrap();

        let mut station = crate::Station::new_with_kind(first_land, crate::StopKind::Dock);
        station.facilities = 0x10;
        station.ottd_station_id = Some(u32::from(native_id));
        station.joined_tiles = vec![first_water, second_land, second_water];
        state.stations.push(station);

        let from = TileCoord::new(5, 7);
        let mut ship = Vehicle::new(1, VehicleKind::Ship, from, from);
        ship.running = true;
        ship.orders = vec![crate::vehicle::VehicleOrder::station(first_land)];
        state.vehicles.push(ship);

        let first_path = crate::find_path(
            &state.map,
            from,
            first_docking,
            pathfinder::PathNetwork::Water,
        );
        assert_ne!(
            state.map.get(from).unwrap().height,
            state.map.get(first_docking).unwrap().height,
            "las alturas de fixture deben diferir"
        );
        assert!(!crate::ship_movement::water_tiles_connected(
            &state.map,
            from,
            first_docking,
        ));
        assert!(first_path.is_none(), "ruta inesperada: {first_path:?}");
        recompute_vehicle_paths_profiled(&mut state);

        assert_eq!(state.vehicles[0].dest, second_docking);
        assert_eq!(state.vehicles[0].path.back(), Some(&second_docking));
        assert!(!state.vehicles[0].no_network_route_to_order);
    }

    #[test]
    fn ship_routing_prefers_shorter_reachable_joined_dock() {
        let mut state = GameState::new(20, 20);
        for y in 0..20 {
            for x in 0..20 {
                crate::map::make_water_tile(
                    &mut state.map,
                    TileCoord::new(x, y),
                    crate::WaterClass::Sea,
                )
                .expect("mapa de agua");
            }
        }

        // La barrera obliga al amarre cercano a dar un rodeo por la apertura
        // de la izquierda. El segundo amarre está más lejos en coordenadas,
        // pero queda conectado por la ruta directa del barco.
        for x in 5..=14 {
            state
                .map
                .set_kind(TileCoord::new(x, 9), crate::TileKind::Grass)
                .unwrap();
        }

        let first_land = TileCoord::new(10, 6);
        let second_land = TileCoord::new(3, 8);
        let first_water = crate::station::dock_water_tile(first_land, 1);
        let second_water = crate::station::dock_water_tile(second_land, 1);
        let first_docking = TileCoord::new(10, 8);
        let second_docking = TileCoord::new(3, 10);
        let native_id = 24_u16;

        for (land, water) in [(first_land, first_water), (second_land, second_water)] {
            for (tile, gfx) in [
                (land, 1_u8),
                (water, crate::station::DOCK_WATER_PART_GFX + 1),
            ] {
                let mut raw = state.map.get(tile).expect("tesela de muelle");
                raw.kind = crate::TileKind::Station;
                raw.mapt = 0x50;
                raw.m1 = crate::map::set_water_class_m1(raw.m1, crate::WaterClass::Sea);
                raw.m2 = native_id as u8;
                raw.m2_hi = (native_id >> 8) as u8;
                raw.m5 = gfx;
                raw.m6 = crate::station::STATION_TYPE_DOCK << 3;
                state.map.set_tile(tile, raw).unwrap();
            }
        }
        for tile in [first_docking, second_docking] {
            let mut raw = state.map.get(tile).expect("amarre");
            raw.m1 |= 0x80;
            state.map.set_tile(tile, raw).unwrap();
        }

        let mut station = crate::Station::new_with_kind(first_land, crate::StopKind::Dock);
        station.facilities = 0x10;
        station.ottd_station_id = Some(u32::from(native_id));
        station.joined_tiles = vec![first_water, second_land, second_water];
        state.stations.push(station);

        let from = TileCoord::new(10, 10);
        let mut ship = Vehicle::new(1, VehicleKind::Ship, from, from);
        ship.running = true;
        ship.orders = vec![crate::vehicle::VehicleOrder::station(first_land)];
        state.vehicles.push(ship);

        let first_path = crate::find_path(
            &state.map,
            from,
            first_docking,
            pathfinder::PathNetwork::Water,
        )
        .expect("el amarre cercano debe ser alcanzable");
        let second_path = crate::find_path(
            &state.map,
            from,
            second_docking,
            pathfinder::PathNetwork::Water,
        )
        .expect("el amarre directo debe ser alcanzable");
        assert!(
            second_path.len() < first_path.len(),
            "la ruta directa debe ser más corta: cercana={}, directa={}",
            first_path.len(),
            second_path.len()
        );

        recompute_vehicle_paths_profiled(&mut state);

        assert_eq!(state.vehicles[0].dest, second_docking);
        assert_eq!(state.vehicles[0].path.back(), Some(&second_docking));
        assert!(!state.vehicles[0].no_network_route_to_order);
    }
}
