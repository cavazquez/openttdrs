//! Simulación del tick principal de `GameState`.
//!
//! ## Fases autoritativas del tick (orden `OpenTTD`; P2.2 / P2.4)
//!
//! 1. **`tile_animation`**: `AnimateAnimatedTiles` sobre el tick persistido.
//! 2. **timers**: calendario/economía sobre el mismo tick persistido.
//! 3. **`timer_economy`**: economía diaria/mensual/anual antes de avanzar el tick.
//! 4. **tick**: incremento de `TimerGameTick` tras los timers, como `OpenTTD`.
//! 5. **`tile_loop`**: `RunTileLoop` (LFSR).
//! 6. **`path_recompute`**: liberación de depot + rutas (sin PBS completo).
//! 7. **`cargo_transfer`**: descarga y carga (`LoadUnloadStation`) + barridos diarios.
//! 8. **`vehicle_ops_pre_move`**: horarios, autoreemplazo, wander, aeronaves.
//! 9. **`movement`**: movimiento + PBS post-move.
//! 10. **`landscape`**: `CallLandscapeTick` town → trees → station → industry → companies → linkgraph.
//! 11. **`post_tick`**: refits, señales, costos, noticias, paridad.

mod cargo_transfer;
mod economy;
mod landscape;
mod movement;
mod routing;
mod vehicle_ops;

use std::collections::HashSet;
use std::time::Instant;

use crate::GameState;

/// Tiempos por fase de un tick (`GameState::step_profiled` / bin `sim_profile`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TickPhaseTimings {
    pub timer_economy_ns: u64,
    pub tile_animation_ns: u64,
    pub tile_loop_ns: u64,
    pub path_recompute_ns: u64,
    /// Subfase: actualizar los destinos a partir de órdenes.
    pub path_order_sync_ns: u64,
    /// Subfase: adjudicar andenes y rutear trenes de estación.
    pub path_station_route_ns: u64,
    /// Trenes de estación que requirieron adjudicación de andén.
    pub path_station_route_trains: u32,
    /// Andenes candidatos considerados para esos trenes.
    pub path_station_route_candidates: u32,
    /// Búsquedas YAPF efectuadas durante la adjudicación de andén.
    pub path_station_route_queries: u32,
    /// Búsquedas YAPF que encontraron una ruta durante la adjudicación.
    pub path_station_route_found: u32,
    /// Tiempo acumulado de las búsquedas YAPF de adjudicación.
    pub path_station_route_search_ns: u64,
    /// Duración de la búsqueda YAPF más lenta de adjudicación.
    pub path_station_route_search_max_ns: u64,
    /// Subfase: rutas de vehículos que no pasaron por la adjudicación de andén.
    pub path_generic_route_ns: u64,
    pub vehicle_ops_pre_move_ns: u64,
    /// Horarios, servicio, autoreemplazo y aeronaves antes de mover.
    pub vehicle_ops_only_ns: u64,
    /// Intentos de autoreemplazo en depósitos dentro de `vehicle_ops`.
    pub vehicle_ops_autoreplace_ns: u64,
    /// Primera pasada de actualización de reservas PBS del tick.
    pub pbs_pre_move_ns: u64,
    /// Barrido diario de calendario repartido entre `DAY_TICKS` slots.
    pub cargo_calendar_day_ns: u64,
    /// Barrido diario de economía/servicio repartido entre `DAY_TICKS` slots.
    pub cargo_economy_day_ns: u64,
    /// Envejecimiento de paquetes de carga antes de descarga/carga.
    pub cargo_aging_ns: u64,
    /// Descarga de vehículos en estación.
    pub cargo_unload_ns: u64,
    /// Órdenes, elegibilidad y terminal; incluye la bodega de mail de aeronaves.
    pub cargo_unload_selection_ns: u64,
    /// Consulta viva de aceptación/catchment y sus callbacks.
    pub cargo_unload_acceptance_ns: u64,
    /// Preparación, clasificación y extracción de paquetes.
    pub cargo_unload_staging_ns: u64,
    /// Entrega, transferencias, subsidios y cálculo por paquete.
    pub cargo_unload_packets_ns: u64,
    /// Reencolado, eventos, pagos y cierre de cada unidad descargada.
    pub cargo_unload_commit_ns: u64,
    /// Subconjunto de commit: reinserción de paquetes y agregados de estación.
    pub cargo_unload_reinsert_ns: u64,
    /// Subconjunto de commit: triggers de estación/airport/roadstop y sonidos.
    pub cargo_unload_station_events_ns: u64,
    /// Cierre de formaciones y pagos después del recorrido de vehículos.
    pub cargo_unload_finish_ns: u64,
    /// Carga de vehículos desde industrias o estaciones.
    pub cargo_load_ns: u64,
    /// Total de las cinco subfases anteriores.
    pub cargo_transfer_ns: u64,
    pub movement_ns: u64,
    /// Subfase de avance de vehículos dentro de `movement`.
    pub vehicle_move_ns: u64,
    /// Subfase de detección/resolución de choques de tren dentro de `movement`.
    pub train_collision_ns: u64,
    /// Subfase de timers/eliminación de vehículos estrellados dentro de `movement`.
    pub crashed_vehicle_ns: u64,
    /// Subfase PBS posterior al movimiento dentro de `movement`.
    pub pbs_post_move_ns: u64,
    pub landscape_ns: u64,
    pub post_tick_ns: u64,
    pub total_ns: u64,
}

impl TickPhaseTimings {
    fn record_cargo_unload(&mut self, unload: [u64; 8]) {
        self.cargo_unload_selection_ns = unload[0];
        self.cargo_unload_acceptance_ns = unload[1];
        self.cargo_unload_staging_ns = unload[2];
        self.cargo_unload_packets_ns = unload[3];
        self.cargo_unload_commit_ns = unload[4];
        self.cargo_unload_finish_ns = unload[5];
        self.cargo_unload_reinsert_ns = unload[6];
        self.cargo_unload_station_events_ns = unload[7];
    }

    /// Suma las fases en nanosegundos (sin overhead de instrumentación entre fases).
    #[must_use]
    pub const fn phases_sum_ns(self) -> u64 {
        self.timer_economy_ns
            + self.tile_animation_ns
            + self.tile_loop_ns
            + self.path_recompute_ns
            + self.vehicle_ops_pre_move_ns
            + self.cargo_transfer_ns
            + self.movement_ns
            + self.landscape_ns
            + self.post_tick_ns
    }

    /// Acumula otro tick (para promedios).
    pub fn accumulate(&mut self, other: Self) {
        self.timer_economy_ns += other.timer_economy_ns;
        self.tile_animation_ns += other.tile_animation_ns;
        self.tile_loop_ns += other.tile_loop_ns;
        self.path_recompute_ns += other.path_recompute_ns;
        self.path_order_sync_ns += other.path_order_sync_ns;
        self.path_station_route_ns += other.path_station_route_ns;
        self.path_station_route_trains += other.path_station_route_trains;
        self.path_station_route_candidates += other.path_station_route_candidates;
        self.path_station_route_queries += other.path_station_route_queries;
        self.path_station_route_found += other.path_station_route_found;
        self.path_station_route_search_ns += other.path_station_route_search_ns;
        self.path_station_route_search_max_ns = self
            .path_station_route_search_max_ns
            .max(other.path_station_route_search_max_ns);
        self.path_generic_route_ns += other.path_generic_route_ns;
        self.vehicle_ops_pre_move_ns += other.vehicle_ops_pre_move_ns;
        self.vehicle_ops_only_ns += other.vehicle_ops_only_ns;
        self.vehicle_ops_autoreplace_ns += other.vehicle_ops_autoreplace_ns;
        self.pbs_pre_move_ns += other.pbs_pre_move_ns;
        self.cargo_calendar_day_ns += other.cargo_calendar_day_ns;
        self.cargo_economy_day_ns += other.cargo_economy_day_ns;
        self.cargo_aging_ns += other.cargo_aging_ns;
        self.cargo_unload_ns += other.cargo_unload_ns;
        self.cargo_unload_selection_ns += other.cargo_unload_selection_ns;
        self.cargo_unload_acceptance_ns += other.cargo_unload_acceptance_ns;
        self.cargo_unload_staging_ns += other.cargo_unload_staging_ns;
        self.cargo_unload_packets_ns += other.cargo_unload_packets_ns;
        self.cargo_unload_commit_ns += other.cargo_unload_commit_ns;
        self.cargo_unload_reinsert_ns += other.cargo_unload_reinsert_ns;
        self.cargo_unload_station_events_ns += other.cargo_unload_station_events_ns;
        self.cargo_unload_finish_ns += other.cargo_unload_finish_ns;
        self.cargo_load_ns += other.cargo_load_ns;
        self.cargo_transfer_ns += other.cargo_transfer_ns;
        self.movement_ns += other.movement_ns;
        self.vehicle_move_ns += other.vehicle_move_ns;
        self.train_collision_ns += other.train_collision_ns;
        self.crashed_vehicle_ns += other.crashed_vehicle_ns;
        self.pbs_post_move_ns += other.pbs_post_move_ns;
        self.landscape_ns += other.landscape_ns;
        self.post_tick_ns += other.post_tick_ns;
        self.total_ns += other.total_ns;
    }

    /// Divide totales por `n` ticks (media aritmética).
    #[must_use]
    pub fn mean(self, n: u64) -> Self {
        if n == 0 {
            return Self::default();
        }
        Self {
            timer_economy_ns: self.timer_economy_ns / n,
            tile_animation_ns: self.tile_animation_ns / n,
            tile_loop_ns: self.tile_loop_ns / n,
            path_recompute_ns: self.path_recompute_ns / n,
            path_order_sync_ns: self.path_order_sync_ns / n,
            path_station_route_ns: self.path_station_route_ns / n,
            path_station_route_trains: self.path_station_route_trains
                / u32::try_from(n).unwrap_or(u32::MAX),
            path_station_route_candidates: self.path_station_route_candidates
                / u32::try_from(n).unwrap_or(u32::MAX),
            path_station_route_queries: self.path_station_route_queries
                / u32::try_from(n).unwrap_or(u32::MAX),
            path_station_route_found: self.path_station_route_found
                / u32::try_from(n).unwrap_or(u32::MAX),
            path_station_route_search_ns: self.path_station_route_search_ns / n,
            path_station_route_search_max_ns: self.path_station_route_search_max_ns,
            path_generic_route_ns: self.path_generic_route_ns / n,
            vehicle_ops_pre_move_ns: self.vehicle_ops_pre_move_ns / n,
            vehicle_ops_only_ns: self.vehicle_ops_only_ns / n,
            vehicle_ops_autoreplace_ns: self.vehicle_ops_autoreplace_ns / n,
            pbs_pre_move_ns: self.pbs_pre_move_ns / n,
            cargo_calendar_day_ns: self.cargo_calendar_day_ns / n,
            cargo_economy_day_ns: self.cargo_economy_day_ns / n,
            cargo_aging_ns: self.cargo_aging_ns / n,
            cargo_unload_ns: self.cargo_unload_ns / n,
            cargo_unload_selection_ns: self.cargo_unload_selection_ns / n,
            cargo_unload_acceptance_ns: self.cargo_unload_acceptance_ns / n,
            cargo_unload_staging_ns: self.cargo_unload_staging_ns / n,
            cargo_unload_packets_ns: self.cargo_unload_packets_ns / n,
            cargo_unload_commit_ns: self.cargo_unload_commit_ns / n,
            cargo_unload_reinsert_ns: self.cargo_unload_reinsert_ns / n,
            cargo_unload_station_events_ns: self.cargo_unload_station_events_ns / n,
            cargo_unload_finish_ns: self.cargo_unload_finish_ns / n,
            cargo_load_ns: self.cargo_load_ns / n,
            cargo_transfer_ns: self.cargo_transfer_ns / n,
            movement_ns: self.movement_ns / n,
            vehicle_move_ns: self.vehicle_move_ns / n,
            train_collision_ns: self.train_collision_ns / n,
            crashed_vehicle_ns: self.crashed_vehicle_ns / n,
            pbs_post_move_ns: self.pbs_post_move_ns / n,
            landscape_ns: self.landscape_ns / n,
            post_tick_ns: self.post_tick_ns / n,
            total_ns: self.total_ns / n,
        }
    }
}

/// Tick principal de la simulación (sin instrumentación).
pub(crate) fn step(state: &mut GameState) {
    // El cliente consume estas listas después de este `step`. Abrir aquí el
    // delta siguiente impide que señales/reservas de ticks viejos fuercen
    // remaps de chunks en cada frame.
    state.runtime.begin_tick_visual_delta();
    state.ensure_companies();
    sync_vehicle_breakdown_setting(state);
    state.runtime.fleet_index.ensure_current(&state.vehicles);
    crate::train_consist::orient_backing_trains(&mut state.vehicles, &state.runtime.fleet_index);
    state
        .runtime
        .terminal_spatial_index
        .ensure_current(&state.map, &state.stations);
    refresh_road_stop_statuses(state);
    // `StateGameLoop` anima antes de hacer avanzar los timers. Esto se
    // observa en `AnimateTile_Town`: comprueba `TimerGameTick::counter & 3`
    // antes de `TimerGameTick::Elapsed(1)`. Usar el tick ya incrementado
    // desplaza los `RandomRange(7)` de la lista global de ascensores.
    phase_tile_animation(state, state.tick.get());
    state.advance_game_timers();
    phase_timer_economy(state);
    // `StateGameLoop` avanza calendario/economía y sus callbacks antes de
    // `TimerGameTick`. Es observable: el scheduler diario de industrias toma
    // su snapshot antes de que `OnTick_Industry` decremente los counters.
    state.tick.advance();
    let t = state.tick.get();
    phase_tile_loop(state, t);
    phase_path_recompute(state);

    let mut loaded_this_tick = vec![false; state.vehicles.len()];
    let mut unloaded_this_tick = vec![false; state.vehicles.len()];
    // Barridos escalonados dentro de CallVehicleTicks (P2.5).
    crate::vehicle::process_vehicle_calendar_day(state);
    crate::vehicle::process_vehicle_economy_day(state);
    economy::age_vehicle_cargo(state);
    // OpenTTD: LoadUnloadStation antes de Vehicle::Tick (movimiento).
    cargo_transfer::unload_vehicles(state, t, &loaded_this_tick, &mut unloaded_this_tick);
    cargo_transfer::load_vehicles(state, &mut loaded_this_tick, &unloaded_this_tick);
    // El peso de la carga se conoce después de `LoadUnloadStation`; actualizar
    // ahora evita reconstruir la topología antes de cargar y deja la física
    // del mismo tick con el `cached_weight_t` correcto.
    cargo_transfer::refresh_runtime_vehicle_capacities(state);
    cargo_transfer::trigger_pending_industry_deliveries(state);
    // Ops que pueden cambiar destino van tras la carga (p. ej. wander orderless).
    let _ = phase_vehicle_ops_pre_move(state);
    trigger_pending_train_station_departures(state);
    // PBS grueso tras la carga y antes del move (P2.2: ya no precede a LoadUnload).
    // ChooseTrainTrack (P2.7) elige vía + reserva atómica al entrar en tesela.
    phase_pbs_reservations(state);

    phase_movement(state);
    refresh_road_stop_statuses(state);
    landscape::call_landscape_tick(state, t);
    phase_post_tick(state);
    crate::train_consist::orient_backing_trains(&mut state.vehicles, &state.runtime.fleet_index);
}

/// Igual que el tick principal interno, midiendo cada fase (solo para profiling / bin `sim_profile`).
#[must_use]
pub fn step_profiled(state: &mut GameState) -> TickPhaseTimings {
    let wall0 = Instant::now();
    let mut timings = TickPhaseTimings::default();

    state.runtime.begin_tick_visual_delta();
    state.ensure_companies();
    sync_vehicle_breakdown_setting(state);
    state.runtime.fleet_index.ensure_current(&state.vehicles);
    crate::train_consist::orient_backing_trains(&mut state.vehicles, &state.runtime.fleet_index);
    state
        .runtime
        .terminal_spatial_index
        .ensure_current(&state.map, &state.stations);
    refresh_road_stop_statuses(state);
    let p0 = Instant::now();
    phase_tile_animation(state, state.tick.get());
    timings.tile_animation_ns = nanos(p0);
    state.advance_game_timers();
    let p0 = Instant::now();
    phase_timer_economy(state);
    timings.timer_economy_ns = nanos(p0);

    // Mantener la misma frontera que `step`: los callbacks de calendario y
    // economía observan el tick persistido; landscape observa el incrementado.
    state.tick.advance();
    let t = state.tick.get();

    let p0 = Instant::now();
    phase_tile_loop(state, t);
    timings.tile_loop_ns = nanos(p0);

    let p0 = Instant::now();
    let routing = routing::recompute_vehicle_paths_profiled(state);
    timings.path_recompute_ns = nanos(p0);
    timings.path_order_sync_ns = routing.order_sync_ns;
    timings.path_station_route_ns = routing.station_route_ns;
    timings.path_station_route_trains = routing.station_route_trains;
    timings.path_station_route_candidates = routing.station_route_candidates;
    timings.path_station_route_queries = routing.station_route_path_queries;
    timings.path_station_route_found = routing.station_route_path_found;
    timings.path_station_route_search_ns = routing.station_route_path_ns;
    timings.path_station_route_search_max_ns = routing.station_route_path_max_ns;
    timings.path_generic_route_ns = routing.generic_route_ns;

    let p0 = Instant::now();
    let mut loaded_this_tick = vec![false; state.vehicles.len()];
    let mut unloaded_this_tick = vec![false; state.vehicles.len()];
    let cargo_phase = Instant::now();
    crate::vehicle::process_vehicle_calendar_day(state);
    timings.cargo_calendar_day_ns = nanos(cargo_phase);
    let cargo_phase = Instant::now();
    crate::vehicle::process_vehicle_economy_day(state);
    timings.cargo_economy_day_ns = nanos(cargo_phase);
    let cargo_phase = Instant::now();
    economy::age_vehicle_cargo(state);
    timings.cargo_aging_ns = nanos(cargo_phase);
    let cargo_phase = Instant::now();
    let unload = cargo_transfer::unload_vehicles_profiled(
        state,
        t,
        &loaded_this_tick,
        &mut unloaded_this_tick,
    );
    timings.record_cargo_unload(unload);
    timings.cargo_unload_ns = nanos(cargo_phase);
    let cargo_phase = Instant::now();
    cargo_transfer::load_vehicles(state, &mut loaded_this_tick, &unloaded_this_tick);
    cargo_transfer::refresh_runtime_vehicle_capacities(state);
    timings.cargo_load_ns = nanos(cargo_phase);
    cargo_transfer::trigger_pending_industry_deliveries(state);
    timings.cargo_transfer_ns = nanos(p0);

    let p0 = Instant::now();
    let vehicle_ops = Instant::now();
    let vehicle_ops_timings = phase_vehicle_ops_pre_move(state);
    timings.vehicle_ops_only_ns = nanos(vehicle_ops);
    timings.vehicle_ops_autoreplace_ns = vehicle_ops_timings.autoreplace_ns;
    trigger_pending_train_station_departures(state);
    let pbs = Instant::now();
    phase_pbs_reservations(state);
    timings.pbs_pre_move_ns = nanos(pbs);
    timings.vehicle_ops_pre_move_ns = nanos(p0);

    let p0 = Instant::now();
    let vehicle_move = Instant::now();
    movement::move_vehicles(state);
    timings.vehicle_move_ns = nanos(vehicle_move);
    let collisions = Instant::now();
    crate::train_collision::resolve_moving_train_collisions(state);
    timings.train_collision_ns = nanos(collisions);
    let crashed = Instant::now();
    crate::ground_crash::tick_crashed_vehicles(state);
    refresh_road_stop_statuses(state);
    timings.crashed_vehicle_ns = nanos(crashed);
    let pbs = Instant::now();
    phase_pbs_reservations_after_movement(state);
    timings.pbs_post_move_ns = nanos(pbs);
    timings.movement_ns = nanos(p0);

    let p0 = Instant::now();
    landscape::call_landscape_tick(state, t);
    timings.landscape_ns = nanos(p0);

    let p0 = Instant::now();
    phase_post_tick(state);
    crate::train_consist::orient_backing_trains(&mut state.vehicles, &state.runtime.fleet_index);
    timings.post_tick_ns = nanos(p0);
    timings.total_ns = nanos(wall0);

    timings
}

/// Propaga el setting global al contexto efímero que necesitan las rutinas de
/// servicio invocadas desde controladores que sólo reciben `Vehicle`.
fn sync_vehicle_breakdown_setting(state: &mut GameState) {
    let setting = state.vehicle_breakdowns.min(2);
    for vehicle in &mut state.vehicles {
        vehicle.service_breakdown_level = setting;
    }
}

/// Reconstruye el byte que `RoadStop::status.base()` expone a `StationScope`.
///
/// `OpenTTD` conserva este estado en cada elemento del pool `RoadStop`; el
/// modelo propio agrupa la parada lógica en `Station`, por lo que se recalcula
/// desde la geometría y los vehículos primarios en los mismos límites de tick.
fn refresh_road_stop_statuses(state: &mut GameState) {
    let mut statuses = vec![0_u8; state.stations.len()];
    for (index, station) in state.stations.iter().enumerate() {
        if !matches!(
            station.stop_kind,
            crate::StopKind::BusStop | crate::StopKind::TruckStop
        ) {
            continue;
        }
        let mut status =
            crate::station::ROAD_STOP_STATUS_BAY0_FREE | crate::station::ROAD_STOP_STATUS_BAY1_FREE;
        if crate::station::is_drive_through_road_stop(&state.map, station.pos) {
            status |= crate::station::ROAD_STOP_STATUS_BASE_ENTRY;
        }
        statuses[index] = status;
    }

    for vehicle in &state.vehicles {
        if vehicle.crashed || !vehicle.is_consist_head() {
            continue;
        }
        if !crate::road_movement::rvsb::is_bay_road_state(vehicle.road_state) {
            continue;
        }
        let compatible = match vehicle.kind {
            crate::VehicleKind::Bus | crate::VehicleKind::Tram => crate::StopKind::BusStop,
            crate::VehicleKind::Truck => crate::StopKind::TruckStop,
            _ => continue,
        };
        let Some((index, _)) = state.stations.iter().enumerate().find(|(_, station)| {
            station.stop_kind == compatible && station.covers_tile(vehicle.pos)
        }) else {
            continue;
        };
        if vehicle.road_state & crate::road_movement::rvsb::RVSB_USING_SECOND_BAY != 0 {
            statuses[index] &= !crate::station::ROAD_STOP_STATUS_BAY1_FREE;
        } else {
            statuses[index] &= !crate::station::ROAD_STOP_STATUS_BAY0_FREE;
        }
        // RoadStop::Enter marca EntryBusy hasta RoadStop::Leave, incluido el
        // tiempo de carga detenido dentro de la bahía.
        statuses[index] |= crate::station::ROAD_STOP_STATUS_ENTRY_BUSY;
    }

    for (station, status) in state.stations.iter_mut().zip(statuses) {
        if status != 0 {
            station.road_stop_status = status;
        }
    }
}

fn nanos(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

/// Economía disparada por timers (mes/año), no landscape.
fn phase_timer_economy(state: &mut GameState) {
    // `_economy_industries_daily` corre en TimerGameEconomy, antes de
    // TimerGameTick y de OnTick_Industry. Usar el reloj económico (no el
    // calendario) preserva también el modo wallclock.
    if state.runtime.economy_triggers.new_day {
        economy::advance_industry_daily_scheduler(state);
    }
    if state.runtime.economy_triggers.new_month {
        economy::process_monthly_economy(state);
    }
    if state.runtime.calendar_triggers.new_year {
        economy::rollover_vehicle_profit_year(state);
        crate::town::increment_all_house_ages(&mut state.map);
    }
}

/// `AnimateAnimatedTiles`: animación de industrias y aeropuertos.
///
/// Usa las visitas del tile loop del tick anterior (si las hay) más la lista de industrias.
#[allow(clippy::too_many_lines)]
fn phase_tile_animation(state: &mut GameState, t: u64) {
    let visits = std::mem::take(&mut state.runtime.tile_loop_visited);
    let tile_loop_animation_coords: Vec<_> = visits
        .iter()
        .filter(|(_, tile)| tile.kind == crate::TileKind::Industry)
        .map(|(coord, _)| *coord)
        .collect();
    let mut house_animation_sounds = Vec::new();
    let house_animation_dirty = crate::map::step_house_animations_with_newgrf_and_sounds(
        &mut state.map,
        t,
        &mut state.random,
        &mut state.active_house_animations,
        &mut state.towns,
        &state.house_spec_catalog,
        state.climate,
        &mut house_animation_sounds,
    );
    for coord in house_animation_dirty {
        // Vanilla lifts only move a retained child sprite. Classify at the
        // animation phase, before a later house mutation can change its type.
        // Other notices for this coordinate still enter the landscape list.
        if state
            .map
            .get(coord)
            .is_some_and(crate::map::house_tile_has_lift)
        {
            state.runtime.house_lift_animation_dirty.push(coord);
        } else {
            state.runtime.landscape_tile_dirty.push(coord);
        }
    }
    for sound in house_animation_sounds {
        let _ = crate::play_newgrf_tile_sound(state, sound.grfid, sound.local_id, sound.at);
    }
    let animation_coords: Vec<_> = state
        .industries
        .iter()
        .flat_map(|industry| {
            if industry.tiles.is_empty() {
                vec![industry.pos]
            } else {
                industry.tiles.clone()
            }
        })
        .collect();
    state.runtime.industry_tile_dirty =
        crate::map::industry_construction::step_industry_tiles_without_tile_loop_events_with_seed_and_catalog_and_world_and_cargo_catalog(
            &mut state.map,
            t,
            &visits,
            state.world_seed,
            &mut state.industries,
            &state.towns,
            &state.industry_tile_spec_catalog,
            &state.industry_spec_catalog,
            state.climate,
            &state.cargo_spec_catalog,
        );
    state.runtime.industry_tile_dirty.extend(
        crate::map::trigger_newgrf_industry_animation_with_world_and_cargo_catalog(
            &mut state.map,
            t,
            &tile_loop_animation_coords,
            &mut state.industries,
            &state.towns,
            &state.industry_tile_spec_catalog,
            &state.industry_spec_catalog,
            state.climate,
            state.world_seed,
            &mut state.newgrf_animated_industry_tiles,
            crate::map::IndustryAnimationTrigger::TileLoop,
            &state.cargo_spec_catalog,
        ),
    );
    state.runtime.industry_tile_dirty.extend(
        crate::map::advance_newgrf_industry_animation_frames_with_world_and_cargo_catalog(
            &mut state.map,
            t,
            &animation_coords,
            &mut state.industries,
            &state.towns,
            &state.industry_tile_spec_catalog,
            &state.industry_spec_catalog,
            state.climate,
            state.world_seed,
            &mut state.newgrf_animated_industry_tiles,
            &state.cargo_spec_catalog,
        ),
    );
    // Respaldo para rigs rehidratados: `BuildOilRig` se dispara al terminar la
    // pieza norte `GFX_OILRIG_1` si existe su gemela sur. En la ruta regular,
    // `phase_tile_loop` lo materializa en esa misma visita. La plataforma no
    // sustituye a la industria: sólo la tesela norte pasa a estación neutral
    // con helipuerto y muelle; las cinco piezas restantes siguen en el INDY.
    let oil_rig_dirty = materialize_completed_oil_rigs(state);
    state.runtime.industry_tile_dirty.extend(oil_rig_dirty);
    state
        .runtime
        .industry_tile_dirty
        .sort_by_key(|coord| (coord.x, coord.y));
    state.runtime.industry_tile_dirty.dedup();
    state.runtime.airport_tile_animation_dirty =
        crate::map::step_airport_tiles(&mut state.map, t, &state.stations);
    let mut airport_sounds = Vec::new();
    let newgrf_airport_dirty =
        crate::map::step_newgrf_airport_tiles_with_towns_and_airport_catalog_and_sounds_with_snow_line_and_overrides(
            &mut state.map,
            t,
            &mut state.stations,
            &state.towns,
            state.climate,
            state.snow_line_height,
            &state.airport_tile_overrides,
            &state.airport_tile_spec_catalog,
            &state.airport_spec_catalog,
            &mut state.newgrf_animated_airport_tiles,
            &state.newgrf_stack,
            &visits,
            &mut airport_sounds,
        );
    state
        .runtime
        .industry_tile_dirty
        .extend(newgrf_airport_dirty);
    crate::map::play_station_animation_sounds(state, airport_sounds);
    let road_stop_dirty = crate::map::step_newgrf_road_stop_tiles_with_world(
        &state.map,
        t,
        &mut state.stations,
        &state.road_stop_spec_catalog,
        &visits,
        Some(crate::RoadStopCallbackWorld {
            map: &state.map,
            road_stop_catalog: &state.road_stop_spec_catalog,
            cargo_spec_catalog: &state.cargo_spec_catalog,
            towns: &state.towns,
            companies: &state.companies,
            industries: &state.industries,
            road_type_catalog: &state.road_type_catalog,
            climate: state.climate,
        }),
    );
    state.runtime.industry_tile_dirty.extend(road_stop_dirty);
    let mut station_sounds = Vec::new();
    let station_dirty =
        crate::map::step_newgrf_station_tiles_with_towns_and_world_and_cargo_catalog_and_sounds(
            &mut state.map,
            t,
            &mut state.stations,
            &state.companies,
            &state.towns,
            &state.industries,
            &state.cargo_spec_catalog,
            state.climate,
            &state.station_spec_catalog,
            &mut state.newgrf_animated_station_tiles,
            &visits,
            &mut station_sounds,
        );
    state.runtime.industry_tile_dirty.extend(station_dirty);
    crate::map::play_station_animation_sounds(state, station_sounds);
    let object_dirty = crate::map::step_newgrf_object_tiles(
        &mut state.map,
        t,
        &state.objects,
        &mut state.towns,
        &state.object_spec_catalog,
        state.climate,
        state.world_seed,
        &mut state.newgrf_animated_object_tiles,
        &mut state.newgrf_object_animation_initialized,
        &visits,
    );
    state.runtime.industry_tile_dirty.extend(object_dirty);
    state
        .runtime
        .industry_tile_dirty
        .sort_by_key(|coord| (coord.x, coord.y));
    state.runtime.industry_tile_dirty.dedup();
}

/// Materializa la estación neutral que `OpenTTD` crea al terminar un Oil Rig.
///
/// En `industry_cmd.cpp`, `BuildOilRig` se activa cuando termina la pieza
/// norte `GFX_OILRIG_1` y encuentra debajo su gemela, aunque ésta continúe
/// en construcción. Conservamos esa guarda, en vez de transformar cualquier
/// industria con agua, para que la transición sea idempotente y no altere Oil
/// Wells ni plataformas importadas ya materializadas.
fn materialize_completed_oil_rigs(state: &mut GameState) -> Vec<crate::TileCoord> {
    let rigs: Vec<_> = state
        .industries
        .iter()
        .enumerate()
        .filter_map(|(index, industry)| {
            (industry.spec == Some(crate::IndustrySpec::OilRig)
                && industry.neutral_station_id.is_none())
            .then_some((
                index,
                industry.instance_id,
                oil_rig_station_tile(state, industry)?,
            ))
        })
        .collect();
    let mut dirty = Vec::with_capacity(rigs.len());

    for (industry_index, industry_id, origin) in rigs {
        let Some(station_id) = next_neutral_station_id(state) else {
            // El ID de estación cabe en MAP2 (u16). Un pool lleno no debe
            // degradar la plataforma ni inventar un enlace inválido.
            continue;
        };
        let Some(mut tile) = state.map.get(origin) else {
            continue;
        };
        let water_class = crate::map::water_class_from_m1(tile.m1);

        tile.kind = crate::TileKind::Station;
        tile.mapt = 0x50 | (tile.mapt & 0x0F);
        tile.m1 = crate::map::set_water_class_m1(crate::company::OWNER_NONE_M1, water_class);
        let [station_id_low, station_id_high] = station_id.to_le_bytes();
        tile.m2 = station_id_low;
        tile.m2_hi = station_id_high;
        tile.m3 = 0;
        tile.m3hi = 0;
        tile.m5 = 0;
        tile.m6 = crate::station::STATION_TYPE_OILRIG << 3;
        tile.m7 = 0;
        tile.m8 = 0;
        if state.map.set_tile(origin, tile).is_err() {
            continue;
        }

        let mut station = crate::Station::new_with_kind(origin, crate::StopKind::OilRig);
        station.ottd_station_id = Some(u32::from(station_id));
        station.owner = crate::company::CompanyId::NONE;
        station.neutral_industry_id = Some(industry_id);
        station.airport_spec = crate::AirportSpecId::Oilrig;
        station.airport_tiles.push(origin);
        station.build_date =
            crate::station::STATION_BUILD_DATE_DEFAULT.saturating_add(state.calendar.date);
        state.stations.push(station);
        state.industries[industry_index].neutral_station_id = Some(u32::from(station_id));
        state.newgrf_animated_industry_tiles.remove(&origin);
        dirty.push(origin);
    }
    dirty
}

/// Primer `StationID` libre en el rango que MAP2 puede representar.
fn next_neutral_station_id(state: &GameState) -> Option<u16> {
    (0..=u16::MAX).find(|candidate| {
        !state
            .stations
            .iter()
            .any(|station| station.ottd_station_id == Some(u32::from(*candidate)))
    })
}

/// Devuelve la pieza norte que `BuildOilRig` convierte en estación.
fn oil_rig_station_tile(state: &GameState, industry: &crate::Industry) -> Option<crate::TileCoord> {
    let mut candidates: Vec<_> = industry.tiles.clone();
    candidates.sort_by_key(|coord| (coord.x, coord.y));
    candidates.into_iter().find(|&coord| {
        let south = crate::TileCoord::new(coord.x, coord.y + 1);
        let Some(tile) = state.map.get(coord) else {
            return false;
        };
        let Some(south_tile) = state.map.get(south) else {
            return false;
        };
        // `BuildOilRig` se alcanza desde `MakeIndustryTileBigger` cuando esta
        // pieza norte acaba de completarse; sólo exige que la sur exista, no
        // que ésta ya esté terminada.
        tile.kind == crate::TileKind::Industry
            && south_tile.kind == crate::TileKind::Industry
            && crate::map::industry_gfx(&tile) == crate::map::industry_terrain::GFX_OILRIG_FIRST
            && crate::map::industry_gfx(&south_tile)
                == crate::map::industry_terrain::GFX_OILRIG_FIRST
            && crate::map::is_industry_completed(tile.m1)
            && crate::map::industry_instance_id(&tile) == industry.instance_id
            && crate::map::industry_instance_id(&south_tile) == industry.instance_id
            && industry.contains_tile(south)
    })
}

/// `RunTileLoop`: LFSR de Galois.
fn trigger_industry_construction_stage_changed(
    state: &mut GameState,
    t: u64,
    coord: crate::TileCoord,
) -> Vec<crate::TileCoord> {
    crate::map::trigger_newgrf_industry_animation_with_world_and_cargo_catalog(
        &mut state.map,
        t,
        &[coord],
        &mut state.industries,
        &state.towns,
        &state.industry_tile_spec_catalog,
        &state.industry_spec_catalog,
        state.climate,
        state.world_seed,
        &mut state.newgrf_animated_industry_tiles,
        crate::map::IndustryAnimationTrigger::ConstructionStageChanged,
        &state.cargo_spec_catalog,
    )
}

fn phase_tile_loop(state: &mut GameState, t: u64) {
    state.runtime.tile_loop_visited =
        crate::map::collect_tile_loop_visits(&state.map, t, &mut state.cur_tileloop_tile);

    // `RunTileLoop` despacha cada visita LFSR en orden, no un barrido por
    // clase. Mantener esa intercalación es esencial: Town e Industry toman
    // palabras del mismo `_random` y sus efectos/callbacks ven el resultado
    // de la visita anterior, aunque sea de otro tipo de tesela.
    let visits = state.runtime.tile_loop_visited.clone();
    let mut global_rng = state.random;
    let mut industry_dirty = Vec::new();
    let mut bubble_spawns = Vec::new();
    for (coord, snapshot) in visits {
        // Un árbol plantado por una visita anterior puede llegar a su propia
        // posición más adelante en la misma franja. `RunTileLoop` relee la
        // tesela viva antes de despachar; no usar sólo el snapshot conserva
        // también ese caso de propagación.
        let live_kind = state.map.get(coord).map_or(snapshot.kind, |tile| tile.kind);
        if state.climate == crate::world_gen::Climate::Temperate
            && live_kind == crate::TileKind::Forest
        {
            // `TileLoop_Trees` delega primero una costa a `TileLoop_Water`.
            // Esa llamada puede normalizar el sustrato o convertir la tesela;
            // el procesador de árboles vuelve a leer el estado vivo antes de
            // decidir si corresponde crecer. Mantenerlo dentro de la visita
            // LFSR preserva además el orden nativo frente a Town e Industry.
            if let Some(live_tile) = state.map.get(coord)
                && (live_tile.m2 >> 6) & 0x07 == 3
            {
                crate::map::water_flood::tile_loop_water_at(state, coord, live_tile);
            }
            crate::map::tree_tile_loop::process_generation_tree_growth_at_with_placement(
                &mut state.map,
                state.climate,
                t,
                &mut global_rng,
                coord,
                state.construction.extra_tree_placement,
            );
            continue;
        }
        match snapshot.kind {
            crate::TileKind::Industry => {
                let Some(live_tile) = state.map.get(coord) else {
                    continue;
                };
                if live_tile.kind != crate::TileKind::Industry {
                    continue;
                }
                if !crate::map::is_industry_completed(live_tile.m1) {
                    // El rollover 3 → 0 toma `Random()` antes de consultar
                    // NewGRF; hacerlo aquí conserva el orden LFSR nativo.
                    let stage_rollover =
                        crate::map::industry_construction_counter(live_tile.m1) == 3;
                    if crate::map::advance_industry_construction_tile_loop_at(&mut state.map, coord)
                    {
                        industry_dirty.push(coord);
                    }
                    if stage_rollover {
                        let _construction_stage_changed_random = global_rng.next();
                        industry_dirty
                            .extend(trigger_industry_construction_stage_changed(state, t, coord));
                    }
                    let completed_now = state
                        .map
                        .get(coord)
                        .is_some_and(|tile| crate::map::is_industry_completed(tile.m1));
                    if completed_now {
                        // `MakeIndustryTileBigger` llama `BuildOilRig` en la
                        // misma visita que completa la pieza norte GFX 24.
                        // No diferir esta transición a AnimateAnimatedTiles:
                        // ese tick puede incluir el AcceptanceTick de la
                        // nueva estación y por tanto consumir RNG global.
                        industry_dirty.extend(materialize_completed_oil_rigs(state));
                    }
                    continue;
                }
                // `TileLoop_Industry` no pertenece a
                // `AnimateAnimatedTiles`: `TriggerIndustryTileAnimation`
                // toma una palabra antes de decidir si la tesela tiene
                // callback. El snapshot evita animar una obra completada por
                // una pasada anterior al llegar a esta visita.
                let events = crate::map::industry_tile_anim::
                    advance_industry_tile_loop_events_from_visits_with_rng_and_effects(
                        &mut state.map,
                        t,
                        &[(coord, snapshot)],
                        &mut global_rng,
                    );
                industry_dirty.extend(events.dirty);
                bubble_spawns.extend(events.bubble_spawns);
            }
            crate::TileKind::House => {
                crate::world_gen::advance_town_tile_loop_from_visit_with_rng(
                    state,
                    t,
                    coord,
                    snapshot,
                    &mut global_rng,
                );
            }
            crate::TileKind::Grass
                if crate::world_gen::advance_clear_field_tile_loop_from_visit(state, coord) =>
            {
                state.runtime.landscape_tile_dirty.push(coord);
            }
            _ => {}
        }
    }
    state.random = global_rng;
    state.runtime.industry_tile_dirty.extend(industry_dirty);
    for (at, direction) in bubble_spawns {
        state
            .runtime
            .pending_sim_events
            .push(crate::sim_events::SimEvent::Bubble { at, direction });
    }
    state
        .runtime
        .industry_tile_dirty
        .sort_by_key(|coord| (coord.x, coord.y));
    state.runtime.industry_tile_dirty.dedup();
}

/// Recálculo de rutas sin reservas PBS (el PBS se resuelve tras el movimiento / en B4).
fn phase_path_recompute(state: &mut GameState) {
    crate::parity::release_staged_depot_trains(state);
    routing::recompute_vehicle_paths(state);
}

/// Horarios, autoreemplazo, extensión de rutas, fases de aeronaves (antes del movimiento).
#[derive(Debug, Clone, Copy, Default)]
struct VehicleOpsTimings {
    autoreplace_ns: u64,
}

fn phase_vehicle_ops_pre_move(state: &mut GameState) -> VehicleOpsTimings {
    let mut timings = VehicleOpsTimings::default();
    let service_generations: Vec<(u32, u32)> = state
        .vehicles
        .iter()
        .map(|vehicle| (vehicle.id, vehicle.service_generation))
        .collect();
    vehicle_ops::tick_vehicle_timetables(state);
    service_followers_after_generation_changes(state, &service_generations);
    vehicle_ops::sync_autoreplace_depot_flags(state);
    let p0 = Instant::now();
    vehicle_ops::run_autoreplace_in_depots(state);
    timings.autoreplace_ns = nanos(p0);
    vehicle_ops::update_servicing_and_road_depot_orders(state);
    routing::extend_orderless_vehicle_paths(state);
    routing::assign_orderless_wander_destinations(state);
    movement::tick_aircraft_phases(state);
    timings
}

/// Completa el servicio de seguidores cuando una espera de horario cierra una
/// llegada desde un método que sólo tenía prestada una unidad.
fn service_followers_after_generation_changes(state: &mut GameState, before: &[(u32, u32)]) {
    let changed_heads: Vec<u32> = before
        .iter()
        .filter_map(|&(id, generation)| {
            let slot = state.runtime.fleet_index.slot(id)?;
            let vehicle = state.vehicles.get(slot)?;
            (vehicle.service_generation != generation && vehicle.is_consist_head()).then_some(id)
        })
        .collect();
    for head_id in changed_heads {
        crate::vehicle::service_vehicle_followers_with_catalog(
            &mut state.vehicles,
            &state.runtime.fleet_index,
            head_id,
            &state.engine_catalog,
        );
    }
}

/// Reservas PBS + sync a `m2_hi` (fase gruesa hasta B4).
fn phase_pbs_reservations(state: &mut GameState) {
    phase_pbs_reservations_with_wait_retry(state, true);
}

/// Igual que [`phase_pbs_reservations`], pero para el barrido posterior al
/// movimiento. Ese pase actualiza huellas liberadas sin volver a ejecutar el
/// `TryPathReserve` periódico de un tren que ya fue bloqueado este tick.
fn phase_pbs_reservations_after_movement(state: &mut GameState) {
    phase_pbs_reservations_with_wait_retry(state, false);
}

fn phase_pbs_reservations_with_wait_retry(state: &mut GameState, allow_stuck_wait_retry: bool) {
    let wormholes_pbs = state.jgr_tunnel_wormholes();
    let wh_pbs = if wormholes_pbs.is_empty() {
        None
    } else {
        Some(&wormholes_pbs)
    };
    let station_reservations_before = station_reservation_tiles(state);
    let dirty_before = state.runtime.reservation_tile_dirty.len();
    state.runtime.fleet_index.ensure_current(&state.vehicles);
    crate::rail_pbs::update_reservations_indexed(
        &state.map,
        &mut state.vehicles,
        state.pathfinding,
        wh_pbs,
        state.train_acceleration_model,
        allow_stuck_wait_retry,
        &state.runtime.fleet_index,
    );
    trigger_station_path_reservation_animations(state, &station_reservations_before);
    crate::rail_pbs::sync_reservations_to_map(
        &mut state.map,
        &state.vehicles,
        &mut state.runtime.reservation_tiles_active,
        &mut state.runtime.reservation_tile_dirty,
    );
    if state.runtime.reservation_tile_dirty.len() > dirty_before {
        crate::rail_signals::enqueue_pbs_reservations_for_signal_update(
            &mut state.runtime.signal_globset,
            &state.vehicles,
        );
        routing::drain_signal_globset_now(state);
    }
}

/// Teselas rail de estación actualmente reservadas por una cabeza de tren.
///
/// `HasStationReservation` de `OpenTTD` es un bit por tesela, no por track;
/// guardar sólo la coordenada preserva que CB140 se ejecute una vez cuando la
/// estación pasa de no reservada a reservada.
fn station_reservation_tiles(state: &GameState) -> HashSet<crate::TileCoord> {
    state
        .vehicles
        .iter()
        .filter(|vehicle| vehicle.kind == crate::VehicleKind::Train && vehicle.is_consist_head())
        .flat_map(|vehicle| vehicle.reserved_steps.iter().map(|step| step.tile))
        .filter(|&tile| state.map.get_kind(tile) == Some(crate::TileKind::Station))
        .collect()
}

/// Emite CB140 `PathReservation` al reservar por primera vez una tesela rail
/// de estación. El trigger usa `TA_PLATFORM`, igual que `pbs.cpp`.
fn trigger_station_path_reservation_animations(
    state: &mut GameState,
    station_reservations_before: &HashSet<crate::TileCoord>,
) {
    let mut emitted = HashSet::new();
    let mut newly_reserved_tiles = Vec::new();
    for vehicle in state
        .vehicles
        .iter()
        .filter(|vehicle| vehicle.kind == crate::VehicleKind::Train && vehicle.is_consist_head())
    {
        for step in &vehicle.reserved_steps {
            let tile = step.tile;
            if state.map.get_kind(tile) != Some(crate::TileKind::Station)
                || station_reservations_before.contains(&tile)
                || !emitted.insert(tile)
            {
                continue;
            }
            newly_reserved_tiles.push(tile);
        }
    }

    for trigger_tile in newly_reserved_tiles {
        trigger_station_platform_animation(
            state,
            trigger_tile,
            crate::StationAnimationTrigger::PathReservation,
        );
    }
}

/// Ejecuta un CB140 ferroviario con área `TA_PLATFORM` en la plataforma que
/// contiene la tesela del tren. Es la semántica compartida por llegada, salida
/// y reserva PBS de `station_cmd.cpp` / `pbs.cpp`.
pub(super) fn trigger_station_platform_animation(
    state: &mut GameState,
    trigger_tile: crate::TileCoord,
    trigger: crate::StationAnimationTrigger,
) {
    let Some(station_anchor) =
        crate::station::station_at_tile(&state.map, &state.stations, trigger_tile)
            .map(|station| station.pos)
    else {
        return;
    };
    let mut station_sounds = Vec::new();
    let dirty =
        crate::map::trigger_newgrf_station_animation_for_platform_with_towns_and_world_and_cargo_catalog_and_sounds(
            &mut state.map,
            state.tick.get(),
            &mut state.stations,
            &state.companies,
            &state.towns,
            &state.industries,
            &state.cargo_spec_catalog,
            state.climate,
            &state.station_spec_catalog,
            &mut state.newgrf_animated_station_tiles,
            station_anchor,
            trigger_tile,
            trigger,
            &mut station_sounds,
        );
    state.runtime.industry_tile_dirty.extend(dirty);
    crate::map::play_station_animation_sounds(state, station_sounds);
}

/// Ejecuta los triggers `AirportTile` que cubren una estación.
///
/// `TriggerAirportAnimation` de `OpenTTD` recibe el cargo traducido al espacio
/// local del GRF en los bits altos de `var 18`. Los catálogos antiguos no
/// conservan una CTT por tesela, por lo que usamos la traducción moderna
/// global (`bitnum`) como fallback; cuando el catálogo aporte tablas propias
/// esta función seguirá siendo el único punto de integración de los eventos.
pub(super) fn trigger_airport_animation_at(
    state: &mut GameState,
    trigger_tile: crate::TileCoord,
    trigger: crate::AirportAnimationTrigger,
    cargo: Option<crate::CargoType>,
) {
    let Some(station_anchor) =
        crate::station::station_at_tile(&state.map, &state.stations, trigger_tile)
            .filter(|station| station.stop_kind.has_airport_facility())
            .map(|station| station.pos)
    else {
        return;
    };
    // Esta etapa se limita a los producers observados en la traza diaria:
    // AcceptanceTick, NewCargo y CargoTaken. Los demás triggers conservan el
    // camino local hasta tener una medición native que pruebe su cadencia.
    let mut airport_sounds = Vec::new();
    let dirty = if matches!(
        trigger,
        crate::AirportAnimationTrigger::AcceptanceTick
            | crate::AirportAnimationTrigger::NewCargo
            | crate::AirportAnimationTrigger::CargoTaken
    ) {
        crate::map::trigger_newgrf_airport_animation_for_station_with_towns_and_cargo_catalog_and_airport_catalog_with_global_rng_and_sounds_with_snow_line_and_overrides(
            &mut state.map,
            &mut state.stations,
            &state.towns,
            &state.cargo_spec_catalog,
            state.climate,
            state.snow_line_height,
            &state.airport_tile_overrides,
            &state.airport_tile_spec_catalog,
            &state.airport_spec_catalog,
            &mut state.newgrf_animated_airport_tiles,
            &state.newgrf_stack,
            station_anchor,
            trigger,
            cargo,
            &mut state.random,
            &mut airport_sounds,
        )
    } else {
        crate::map::trigger_newgrf_airport_animation_for_station_with_towns_and_cargo_catalog_and_airport_catalog_and_sounds_with_snow_line_and_overrides(
            &mut state.map,
            state.tick.get(),
            &mut state.stations,
            &state.towns,
            &state.cargo_spec_catalog,
            state.climate,
            state.snow_line_height,
            &state.airport_tile_overrides,
            &state.airport_tile_spec_catalog,
            &state.airport_spec_catalog,
            &mut state.newgrf_animated_airport_tiles,
            &state.newgrf_stack,
            station_anchor,
            trigger,
            cargo,
            &mut airport_sounds,
        )
    };
    state.runtime.industry_tile_dirty.extend(dirty);
    crate::map::play_station_animation_sounds(state, airport_sounds);
}

/// Ejecuta CB140 de un `RoadStop` `NewGRF` en su tesela concreta.
///
/// Los triggers viales de vehículo se resuelven sobre su tesela exacta; los de
/// carga y aceptación recorren todas las teselas custom de la estación, como
/// `TriggerRoadStopAnimation` de `OpenTTD`.
pub(super) fn trigger_road_stop_animation_at(
    state: &mut GameState,
    trigger_tile: crate::TileCoord,
    trigger: crate::StationAnimationTrigger,
    cargo: Option<crate::CargoType>,
) {
    let Some(station_index) = state
        .stations
        .iter()
        .position(|station| station.covers_tile(trigger_tile))
    else {
        return;
    };
    let tick = state.tick.get();
    let climate = state.climate;
    let whole_station = matches!(
        trigger,
        crate::StationAnimationTrigger::NewCargo
            | crate::StationAnimationTrigger::CargoTaken
            | crate::StationAnimationTrigger::AcceptanceTick
    );
    let target_tiles = if whole_station {
        state.stations[station_index].road_stop_custom_tiles()
    } else {
        vec![trigger_tile]
    };

    for tile_pos in target_tiles {
        let Some(spec_id) = state.stations[station_index].road_stop_spec_at(tile_pos) else {
            continue;
        };
        let Some(tile) = state.map.get(tile_pos) else {
            continue;
        };
        let Some(def) =
            crate::road_stop_spec::road_stop_spec_def(&state.road_stop_spec_catalog, spec_id)
        else {
            continue;
        };
        let cargo_local_id = cargo.map(|cargo| {
            def.newgrf_cargo_local_id_with_catalog(cargo, climate, &state.cargo_spec_catalog)
        });
        let randomisation_changed = crate::StationRandomTrigger::from_animation_trigger(trigger)
            .is_some_and(|random_trigger| {
                crate::newgrf_callback::trigger_road_stop_randomisation_at_with_world(
                    def,
                    &mut state.stations[station_index],
                    tile_pos,
                    random_trigger,
                    cargo,
                    crate::newgrf_callback::RoadStopRandomisationContext {
                        climate,
                        world_seed: state.world_seed,
                        tick,
                    },
                    Some(crate::RoadStopCallbackWorld {
                        map: &state.map,
                        road_stop_catalog: &state.road_stop_spec_catalog,
                        cargo_spec_catalog: &state.cargo_spec_catalog,
                        towns: &state.towns,
                        companies: &state.companies,
                        industries: &state.industries,
                        road_type_catalog: &state.road_type_catalog,
                        climate,
                    }),
                )
            });
        let animation_changed = crate::newgrf_callback::trigger_road_stop_animation_at_with_world(
            def,
            &mut state.stations[station_index],
            tile_pos,
            tile.m5,
            trigger,
            cargo_local_id,
            tick,
            Some(crate::RoadStopCallbackWorld {
                map: &state.map,
                road_stop_catalog: &state.road_stop_spec_catalog,
                cargo_spec_catalog: &state.cargo_spec_catalog,
                towns: &state.towns,
                companies: &state.companies,
                industries: &state.industries,
                road_type_catalog: &state.road_type_catalog,
                climate,
            }),
        );
        if randomisation_changed || animation_changed {
            state.runtime.industry_tile_dirty.push(tile_pos);
        }
    }
}

/// Consume las salidas de estación que terminaron antes del movimiento
/// (descarga/carga o espera de horario). Las salidas decididas dentro de
/// `movement` usan la variante por índice inmediatamente antes de avanzar.
fn trigger_pending_train_station_departures(state: &mut GameState) {
    for vehicle_idx in 0..state.vehicles.len() {
        trigger_pending_train_station_departure(state, vehicle_idx);
    }
}

/// Ejecuta una salida ferroviaria pendiente conservando la tesela de la
/// plataforma, antes de que el tren pueda mover un píxel. Equivale al bloque
/// `Vehicle::LeaveStation` de `OpenTTD`.
pub(super) fn trigger_pending_train_station_departure(state: &mut GameState, vehicle_idx: usize) {
    let Some(vehicle) = state.vehicles.get_mut(vehicle_idx) else {
        return;
    };
    if vehicle.kind != crate::VehicleKind::Train || !vehicle.is_consist_head() || vehicle.crashed {
        return;
    }
    let pending = vehicle.take_station_departure();
    let Some(trigger_tile) = pending.then_some(vehicle.pos) else {
        return;
    };
    trigger_station_platform_animation(
        state,
        trigger_tile,
        crate::StationAnimationTrigger::VehicleDeparts,
    );
}

/// Emite la salida de un bus/camión/tranvía antes de que el movimiento deje
/// atrás su `RoadStop`. `road_vehicle_tick` puede cerrar la carga y avanzar en
/// el mismo tick, por lo que recibe la posición tomada antes de conducir.
pub(super) fn trigger_pending_road_stop_departure(
    state: &mut GameState,
    vehicle_idx: usize,
    trigger_tile: crate::TileCoord,
) {
    let Some(vehicle) = state.vehicles.get_mut(vehicle_idx) else {
        return;
    };
    if !matches!(
        vehicle.kind,
        crate::VehicleKind::Bus | crate::VehicleKind::Truck | crate::VehicleKind::Tram
    ) || vehicle.crashed
    {
        return;
    }
    if !vehicle.take_station_departure() {
        return;
    }
    trigger_road_stop_animation_at(
        state,
        trigger_tile,
        crate::StationAnimationTrigger::VehicleDeparts,
        None,
    );
}

/// Movimiento de vehículos, colisiones y PBS post-move.
fn phase_movement(state: &mut GameState) {
    movement::move_vehicles(state);
    crate::train_collision::resolve_moving_train_collisions(state);
    crate::ground_crash::tick_crashed_vehicles(state);
    // OpenTTD sigue/libera la reserva al cruzar tesela; recalcular evita un tick de retraso.
    phase_pbs_reservations_after_movement(state);
}

/// Refits, señales post-movimiento, sincronización de destinos, costos, noticias, paridad.
fn phase_post_tick(state: &mut GameState) {
    vehicle_ops::apply_pending_depot_order_refits(state);

    // También cubre cambios externos de la flota (tests, red, carga) que no
    // pasan por el movimiento y por lo tanto no encolan su tesela anterior.
    // Las reservas PBS sí se actualizan sólo al cambiar para evitar barrerlas
    // completas cada tick.
    crate::rail_signals::enqueue_trains_for_signal_update(
        &mut state.runtime.signal_globset,
        &state.vehicles,
    );
    routing::drain_signal_globset_now(state);

    vehicle_ops::sync_vehicle_order_destinations(state);
    economy::apply_vehicle_running_costs(state);
    if state.runtime.calendar_triggers.new_day {
        crate::engine::poll_engine_previews(state);
    }
    crate::news::poll_new_vehicle_news(state);
    crate::news::poll_vehicle_advice_news(state);
    crate::news::maybe_purge_old_news(state);
    crate::parity::record_tick(state);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::VecDeque;

    use super::*;
    use crate::command::{Command, apply_command};
    use crate::newgrf_sprites::{
        Action2VarAdjust, Action2VarEntry, Action2VarTerm, TrainSpriteAssign, TrainSpriteGraphics,
    };
    use crate::{
        GameState, Industry, IndustrySpec, PathNetwork, STATION_ANIMATION_TRIGGER_PATH_RESERVATION,
        STATION_ANIMATION_TRIGGER_VEHICLE_ARRIVES, STATION_ANIMATION_TRIGGER_VEHICLE_DEPARTS,
        TileCoord, Vehicle, VehicleKind, VehicleOrder, find_path,
    };

    #[test]
    fn simulation_syncs_vehicle_breakdown_setting_before_runtime_work() {
        let mut state = GameState::new(8, 8);
        state.vehicle_breakdowns = 1;
        state.vehicles.push(Vehicle::new(
            1,
            VehicleKind::Bus,
            TileCoord::new(2, 2),
            TileCoord::new(3, 2),
        ));

        sync_vehicle_breakdown_setting(&mut state);
        assert_eq!(state.vehicles[0].service_breakdown_level, 1);

        state.vehicle_breakdowns = 2;
        sync_vehicle_breakdown_setting(&mut state);
        assert_eq!(state.vehicles[0].service_breakdown_level, 2);
    }

    #[test]
    fn timetable_tick_advances_only_native_controller_units() {
        let pos = TileCoord::new(2, 2);
        let mut head = Vehicle::new(1, VehicleKind::Train, pos, pos);
        head.timetable_active = true;
        head.current_order_time = 4;

        let mut wagon = Vehicle::new(2, VehicleKind::Train, pos, pos);
        wagon.prev_unit = Some(head.id);
        wagon.timetable_active = true;
        wagon.current_order_time = 9;
        wagon.timetable_wait_remaining = 3;
        head.next_unit = Some(wagon.id);

        let mut state = GameState::new(8, 8);
        state.tick = crate::GameTick::new(17);
        state.vehicles = vec![head, wagon];

        vehicle_ops::tick_vehicle_timetables(&mut state);

        assert_eq!(state.vehicles[0].current_order_time, 5);
        assert_eq!(state.vehicles[1].current_order_time, 9);
        assert_eq!(state.vehicles[1].timetable_wait_remaining, 3);
        assert_eq!(state.vehicles[0].sim_tick, 17);
        assert_eq!(state.vehicles[1].sim_tick, 17);
    }

    /// CB140 sintético: conserva en MAP7 el ordinal de `var 18`.
    fn path_reservation_callbacks() -> TrainSpriteGraphics {
        let mut gfx = TrainSpriteGraphics::default();
        gfx.assigns.push(TrainSpriteAssign {
            local_id: 0,
            set_id: 2,
        });
        gfx.action2_var.insert(
            2,
            Action2VarEntry {
                first: Action2VarTerm {
                    variable: 0x18,
                    param: None,
                    adjust: Action2VarAdjust {
                        shift: 0,
                        and_mask: 0xFF,
                        ..Action2VarAdjust::default()
                    },
                },
                ops: Vec::new(),
                ranges: Vec::new(),
                default: 0,
            },
        );
        gfx
    }

    fn state_with_newgrf_road_stop(trigger_mask: u16) -> (GameState, TileCoord) {
        let pos = TileCoord::new(4, 3);
        let mut state = GameState::new(12, 8);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = crate::TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = crate::RSV_DRIVE_THROUGH_X;
        tile.m6 = 2;
        state.map.set_tile(pos, tile).unwrap();
        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::BusStop);
        station.road_stop_spec = Some(7);
        state.stations.push(station);
        state.road_stop_spec_catalog.push(crate::RoadStopSpecDef {
            id: 7,
            class: 0,
            label: "RoadStop animado".into(),
            short_label: "RSAN".into(),
            stop_type: crate::ROADSTOP_TYPE_BUS,
            from_newgrf: true,
            grfid: 0x5253_414E,
            newgrf_local_id: 0,
            newgrf_grf_version: 0,
            draw_mode: crate::ROADSTOP_DRAW_MODE_DEFAULT,
            random_cargo_triggers: 0,
            flags: 0,
            build_cost_multiplier: 16,
            clear_cost_multiplier: 16,
            bridgeable_info: [crate::road_stop_spec::RoadStopBridgeableInfo::default();
                crate::road_stop_spec::ROADSTOP_LAYOUT_COUNT],
            callback_mask: 0,
            animation_status: 1,
            animation_frames: u8::MAX,
            animation_speed: 0,
            animation_triggers: trigger_mask,
            newgrf_views: Vec::new(),
            newgrf_runtime: Some(Box::new(path_reservation_callbacks())),
            newgrf_type_tables: None,
            associated_badges: Vec::new(),
            newgrf_badge_translation: Vec::new(),
        });
        (state, pos)
    }

    #[test]
    fn daily_industry_scheduler_samples_before_same_tick_production() {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(4, 4);
        state.tick = crate::GameTick::new(17);
        state.calendar.date_fract = crate::DAY_TICKS - 1;
        state.economy_timer.date_fract = crate::DAY_TICKS - 1;
        state.industries.push(
            Industry::with_tiles_spec(
                pos,
                IndustrySpec::CoalMine.kind(),
                IndustrySpec::CoalMine,
                vec![pos],
                0,
            )
            .with_persisted_counter(42),
        );
        state.enable_industry_scheduler_trace();

        state.step();

        let samples = state.take_industry_scheduler_trace_samples();
        assert_eq!(samples.len(), 1);
        assert_eq!(samples[0].tick, 17, "timer antes de TimerGameTick");
        assert_eq!(samples[0].industries[0].counter, 42);
        assert_eq!(state.tick.get(), 18);
        assert_eq!(state.industries[0].counter, 41, "OnTick_Industry posterior");
    }

    #[test]
    fn industry_tile_loop_uses_the_current_lfsr_visit_and_global_rng() {
        // En tick 0 `RunTileLoop` visita explícitamente la tesela cero. No
        // sembramos `runtime.tile_loop_visited`: la aserción prueba que el
        // dispatcher usa la visita que acaba de recoger, no la del tick
        // anterior que consume `AnimateAnimatedTiles`.
        let coord = TileCoord::new(0, 0);
        let mut state = GameState::new(64, 64);
        let mut tile = state.map.get(coord).unwrap();
        tile.kind = crate::TileKind::Industry;
        tile.m1 = 0x80;
        let powerplant_sparks =
            u8::try_from(crate::map::industry_tile_anim::GFX_POWERPLANT_SPARKS).unwrap_or(u8::MAX);
        assert_eq!(
            u16::from(powerplant_sparks),
            crate::map::industry_tile_anim::GFX_POWERPLANT_SPARKS
        );
        tile.m5 = powerplant_sparks;
        state.map.set_tile(coord, tile).unwrap();
        state.random = crate::linkgraph_parity::Randomizer {
            // La segunda palabra (`Chance16(1, 3)`) fuerza AddAnimatedTile.
            state: [0x3849_BDDF, 0x221D_69C1],
        };
        let mut expected_random = state.random;
        let _trigger_random = expected_random.next();
        assert!(expected_random.chance16(1, 3));

        phase_tile_loop(&mut state, 0);

        assert!(
            state
                .runtime
                .tile_loop_visited
                .iter()
                .any(|(visited, _)| *visited == coord)
        );
        assert_eq!(state.random, expected_random);
        assert_eq!(state.map.get(coord).unwrap().m6 & 0x03, 0x03);
        assert!(state.runtime.industry_tile_dirty.contains(&coord));
    }

    #[test]
    fn incomplete_industry_rollover_uses_current_visit_and_global_rng() {
        // `MakeIndustryTileBigger` pasa contador 3 → 0 y cambia de etapa en
        // la visita LFSR actual. OpenTTD llama entonces
        // `TriggerIndustryTileAnimation_ConstructionStageChanged`, cuya
        // extracción de `Random()` es incondicional aun sin callback NewGRF.
        let coord = TileCoord::new(0, 0);
        let mut state = GameState::new(64, 64);
        let mut tile = state.map.get(coord).unwrap();
        tile.kind = crate::TileKind::Industry;
        tile.m1 = 0x0C; // etapa 0, contador de construcción 3.
        state.map.set_tile(coord, tile).unwrap();
        state.random = crate::linkgraph_parity::Randomizer {
            state: [0x1122_3344, 0x5566_7788],
        };
        let mut expected_random = state.random;
        let _construction_stage_changed_random = expected_random.next();

        phase_tile_loop(&mut state, 0);

        assert_eq!(state.random, expected_random);
        assert_eq!(state.map.get(coord).unwrap().m1, 1);
        assert!(state.runtime.industry_tile_dirty.contains(&coord));
    }

    #[test]
    fn prior_animation_phase_does_not_repeat_incomplete_industry_construction() {
        // La visita actual, no `AnimateAnimatedTiles` del tick siguiente,
        // debe avanzar la obra. De lo contrario cada tesela incompleta suma
        // dos contadores y un rollover posterior queda adelantado.
        let coord = TileCoord::new(0, 0);
        let mut state = GameState::new(64, 64);
        let mut tile = state.map.get(coord).unwrap();
        tile.kind = crate::TileKind::Industry;
        tile.m1 = 0;
        state.map.set_tile(coord, tile).unwrap();

        phase_tile_loop(&mut state, 0);
        assert_eq!(state.map.get(coord).unwrap().m1, 4);

        phase_tile_animation(&mut state, 1);
        assert_eq!(
            state.map.get(coord).unwrap().m1,
            4,
            "la fase de animación no reaplica MakeIndustryTileBigger"
        );
    }

    fn newgrf_house_animation_fixture() -> (GameState, TileCoord) {
        let coord = TileCoord::new(2, 2);
        let house_id = crate::house_spec::NEW_HOUSE_OFFSET;
        // The minimum native map avoids repeated masked visits of a small
        // synthetic map. This house is outside the first two LFSR stripes.
        let mut state = GameState::new(64, 64);
        let Ok(()) = state.map.set_completed_house(coord, house_id, 0) else {
            panic!("NewGRF house inside map");
        };
        assert!(crate::map::house_lift::activate_newgrf_house_animation(
            &mut state.map,
            &mut state.active_house_animations,
            coord,
        ));
        state
            .house_spec_catalog
            .push(crate::house_spec::HouseSpecDef {
                id: house_id,
                local_id: 0,
                subst_id: 0,
                building_flags: crate::house_spec::BUILDING_FLAG_SIZE_1X1,
                min_year: 0,
                max_year: crate::house_spec::HOUSE_YEAR_MAX,
                population: 0,
                mail_generation: 0,
                availability: crate::house_spec::DEFAULT_HOUSE_AVAILABILITY,
                probability: crate::house_spec::DEFAULT_HOUSE_PROBABILITY,
                processing_time: 0,
                extra_flags: 0,
                animation_frames: 1,
                animation_status: 1,
                animation_speed: 0,
                override_id: None,
                callback_mask: 0,
                name: "animation-phase".into(),
                from_newgrf: true,
                grfid: 1,
                newgrf_views: Vec::new(),
                newgrf_local_id: 0,
                newgrf_runtime: None,
            });

        (state, coord)
    }

    #[test]
    fn newgrf_house_animation_phase_marks_changed_frame_dirty() {
        let (mut state, coord) = newgrf_house_animation_fixture();

        phase_tile_animation(&mut state, 0);

        let Some(animated_house) = state.map.get(coord) else {
            panic!("animated house");
        };
        assert_eq!(animated_house.m7, 1);
        assert!(state.runtime.landscape_tile_dirty.contains(&coord));
    }

    #[test]
    fn whole_tick_preserves_house_animation_redraws_until_the_next_tick() {
        for profiled in [false, true] {
            let (mut state, coord) = newgrf_house_animation_fixture();
            let previous_tick_coord = TileCoord::new(7, 7);
            state.runtime.landscape_tile_dirty.push(previous_tick_coord);
            let before_random = state.random;

            if profiled {
                let _ = step_profiled(&mut state);
            } else {
                step(&mut state);
            }

            assert_eq!(state.map.get(coord).unwrap().m7, 1);
            assert!(
                !state
                    .runtime
                    .tile_loop_visited
                    .iter()
                    .any(|(at, _)| *at == coord),
                "the house redraw must come from animation, not the later tile loop",
            );
            assert!(
                state.runtime.landscape_tile_dirty.contains(&coord),
                "profiled={profiled}: retain the changed animation frame for the renderer",
            );
            assert!(
                !state
                    .runtime
                    .landscape_tile_dirty
                    .contains(&previous_tick_coord)
            );
            assert_eq!(state.random, before_random);

            state.active_house_animations.clear();
            if profiled {
                let _ = step_profiled(&mut state);
            } else {
                step(&mut state);
            }
            assert!(
                !state.runtime.landscape_tile_dirty.contains(&coord),
                "a previous tick's redraw must not repeat after animation stops",
            );
        }
    }

    #[test]
    fn vanilla_lift_motion_keeps_a_distinct_delta_from_newgrf_house_frames() {
        for profiled in [false, true] {
            let (mut state, newgrf_coord) = newgrf_house_animation_fixture();
            let lift_coord = TileCoord::new(3, 2);
            state.map.set_completed_house(lift_coord, 4, 0).unwrap();
            let lift = crate::map::house_lift::with_lift_destination(
                state.map.get(lift_coord).unwrap(),
                6,
            );
            state.map.set_tile(lift_coord, lift).unwrap();
            assert!(crate::map::house_lift::activate_house_lift_animation(
                &mut state.map,
                &mut state.active_house_animations,
                lift_coord,
            ));
            let before_random = state.random;

            if profiled {
                let _ = step_profiled(&mut state);
            } else {
                step(&mut state);
            }

            assert_eq!(crate::lift_position(state.map.get(lift_coord).unwrap()), 1);
            assert_eq!(state.runtime.house_lift_animation_dirty, [lift_coord]);
            assert!(state.runtime.landscape_tile_dirty.contains(&newgrf_coord));
            assert!(!state.runtime.landscape_tile_dirty.contains(&lift_coord));
            assert_eq!(state.random, before_random);

            // The next tick is outside the vanilla four-tick cadence. Its
            // direct delta expires while the NewGRF frame still needs remap.
            if profiled {
                let _ = step_profiled(&mut state);
            } else {
                step(&mut state);
            }
            assert_eq!(crate::lift_position(state.map.get(lift_coord).unwrap()), 1);
            assert!(state.runtime.house_lift_animation_dirty.is_empty());
            assert!(state.runtime.landscape_tile_dirty.contains(&newgrf_coord));
            assert_eq!(state.random, before_random);
        }
    }

    #[test]
    fn vanilla_airport_frames_keep_a_distinct_tick_delta() {
        for profiled in [false, true] {
            let mut state = GameState::new(4, 4);
            let pos = TileCoord::new(2, 2);
            let mut tile = state.map.get(pos).unwrap();
            tile.kind = crate::TileKind::Airport;
            tile.m5 = 31;
            state.map.set_tile(pos, tile).unwrap();
            let mut station = crate::Station::new_with_kind(pos, crate::StopKind::Airport);
            station.ottd_station_id = Some(77);
            station.airport_tiles.push(pos);
            state.stations.push(station);
            state.tick = crate::GameTick::new(4);
            let before_random = state.random;
            let before_json = serde_json::to_value(&state.runtime).unwrap();
            if profiled {
                let _ = step_profiled(&mut state);
            } else {
                step(&mut state);
            }
            assert_eq!(state.map.get(pos).unwrap().m7, 1);
            assert_eq!(state.runtime.airport_tile_animation_dirty, [pos]);
            assert!(!state.runtime.industry_tile_dirty.contains(&pos));
            assert_eq!(state.random, before_random);
            assert_eq!(serde_json::to_value(&state.runtime).unwrap(), before_json);
            if profiled {
                let _ = step_profiled(&mut state);
            } else {
                step(&mut state);
            }
            assert_eq!(state.map.get(pos).unwrap().m7, 1);
            assert!(state.runtime.airport_tile_animation_dirty.is_empty());
            assert_eq!(state.random, before_random);
            state.runtime.airport_tile_animation_dirty.push(pos);
            state.runtime.clear_transient();
            assert!(state.runtime.airport_tile_animation_dirty.is_empty());
        }
    }

    #[test]
    fn industry_tile_loop_bubble_reuses_its_rng_word_for_the_effect_direction() {
        let coord = TileCoord::new(0, 0);
        let mut state = GameState::new(64, 64);
        let mut tile = state.map.get(coord).unwrap();
        tile.kind = crate::TileKind::Industry;
        tile.m1 = 0x80;
        let bubble_generator = u8::try_from(crate::map::GFX_BUBBLE_GENERATOR).unwrap_or(u8::MAX);
        assert_eq!(
            u16::from(bubble_generator),
            crate::map::GFX_BUBBLE_GENERATOR
        );
        tile.m5 = bubble_generator;
        state.map.set_tile(coord, tile).unwrap();
        state.random = crate::linkgraph_parity::Randomizer {
            state: [0x1133_5577, 0x2244_6688],
        };
        let mut expected_random = state.random;
        let _trigger_random = expected_random.next();
        let expected_direction = u8::try_from(expected_random.next() & 3).unwrap();

        phase_tile_loop(&mut state, 0);

        assert_eq!(state.random, expected_random);
        assert_eq!(
            state
                .runtime
                .pending_sim_events
                .iter()
                .cloned()
                .collect::<Vec<_>>(),
            vec![crate::sim_events::SimEvent::Bubble {
                at: coord,
                direction: expected_direction,
            }]
        );
    }

    #[test]
    fn town_tile_loop_uses_the_current_lfsr_visit_and_global_rng() {
        // Igual que la rama industrial, la casa debe procesarse en la visita
        // recogida por este `RunTileLoop`, no en el lote anterior usado por
        // `AnimateAnimatedTiles`. En (0, 0)/tick 0 toca además la franja
        // binomial, por lo que hay tres extracciones nativas.
        let coord = TileCoord::new(0, 0);
        let mut state = GameState::new(64, 64);
        state
            .map
            .set_tile(coord, crate::map::Tile::completed_house(0, 0, 0))
            .unwrap();
        state.random = crate::linkgraph_parity::Randomizer {
            state: [0x1122_3344, 0x5566_7788],
        };
        let mut expected_random = state.random;
        let _house_random = expected_random.next();
        let _passenger_random = expected_random.next();
        let _mail_random = expected_random.next();

        phase_tile_loop(&mut state, 0);

        assert!(
            state
                .runtime
                .tile_loop_visited
                .iter()
                .any(|(visited, _)| *visited == coord)
        );
        assert_eq!(state.random, expected_random);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn temperate_tree_tile_loop_runs_the_shore_water_callback_first() {
        // La visita inicial de tick 0 contiene (0, 0). Una costa de árbol sin
        // vecino inundable se seca mediante `TileLoop_Water` antes de que
        // `TileLoop_Trees` evalúe crecimiento; omitir el despacho deja MAP2
        // en `TreeGround::Shore` y diverge de `tree_cmd.cpp`.
        let coord = TileCoord::new(0, 0);
        let mut state = GameState::new(64, 64);
        let mut tree = state.map.get(coord).expect("tree fixture tile");
        tree.kind = crate::TileKind::Forest;
        tree.m2 = (3 << 6) | (3 << 4); // `TreeGround::Shore`, densidad 3.
        state.map.set_tile(coord, tree).expect("tree fixture write");

        phase_tile_loop(&mut state, 0);

        assert_eq!(
            state.map.get(coord).expect("tree after tile loop").m2,
            3 << 4,
            "TileLoop_Water seca la costa antes del callback de árbol"
        );
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn regular_tile_loop_advances_clear_fields_without_consuming_global_rng() {
        // Tick 0 visita expresamente la tesela cero. La prueba cubre el
        // despacho regular, distinto de la cola usada al generar un mundo,
        // y conserva el contrato de `TileLoop_Clear`: campos no toman
        // palabras del RNG global.
        let coord = TileCoord::new(0, 0);
        let mut state = GameState::new(64, 64);
        let mut field = state.map.get(coord).expect("field fixture tile");
        field.kind = crate::TileKind::Grass;
        field.mapt = 0;
        field.m5 = crate::world_gen::clear_ground_m5(crate::world_gen::CLEAR_GROUND_FIELDS, 3);
        field.m3 = 0;
        field.m3hi = 0;
        field.m6 = 0;
        state
            .map
            .set_tile(coord, field)
            .expect("field fixture write");
        state.random = crate::linkgraph_parity::Randomizer {
            state: [0x1122_3344, 0x5566_7788],
        };
        let before_random = state.random;

        phase_tile_loop(&mut state, 0);

        let updated = state.map.get(coord).expect("field after tile loop");
        assert_eq!(crate::map::tree_tile_loop::clear_counter(updated.m5), 1);
        assert_eq!(state.random, before_random);
        assert!(state.runtime.landscape_tile_dirty.contains(&coord));

        // Fences are now stable. The next counter step changes map bytes,
        // but native TileLoop_Clear does not request a redraw for it.
        state.runtime.begin_tick_visual_delta();
        phase_tile_loop(&mut state, 0);
        let updated = state.map.get(coord).expect("field after counter step");
        assert_eq!(crate::map::tree_tile_loop::clear_counter(updated.m5), 2);
        assert_eq!(state.random, before_random);
        assert!(!state.runtime.landscape_tile_dirty.contains(&coord));

        let mut mature = updated;
        mature.m5 = crate::map::tree_tile_loop::with_clear_counter(mature.m5, 7);
        state.map.set_tile(coord, mature).expect("mature field");
        state.runtime.begin_tick_visual_delta();
        phase_tile_loop(&mut state, 0);
        assert_eq!(state.map.get(coord).expect("new crop stage").m3 & 0x0F, 1);
        assert_eq!(state.random, before_random);
        assert!(state.runtime.landscape_tile_dirty.contains(&coord));
    }

    #[test]
    fn tile_loop_interleaves_town_and_industry_rng_by_lfsr_visit() {
        // Tick cero visita primero la tesela especial 0 y luego el cursor
        // LFSR 1. La casa de (0, 0) toma tres palabras y debe cambiar la
        // tirada posterior de las chispas: agrupar Industry antes de Town
        // produciría el resultado opuesto con esta semilla.
        let house_coord = TileCoord::new(0, 0);
        let mut state = GameState::new(64, 64);
        let industry_coord = crate::map::tile_index_to_coord(1, &state.map).unwrap();
        state
            .map
            .set_tile(house_coord, crate::map::Tile::completed_house(0, 0, 0))
            .unwrap();
        let mut industry = state.map.get(industry_coord).unwrap();
        industry.kind = crate::TileKind::Industry;
        industry.m1 = 0x80;
        industry.m5 = 10; // `GFX_POWERPLANT_SPARKS`, que cabe en MAP5.
        state.map.set_tile(industry_coord, industry).unwrap();
        state.random = crate::linkgraph_parity::Randomizer::new(5);

        let mut expected_random = state.random;
        let _house_random = expected_random.next();
        let _passenger_random = expected_random.next();
        let _mail_random = expected_random.next();
        let _industry_trigger_random = expected_random.next();
        assert!(expected_random.chance16(1, 3));

        let mut grouped_random = state.random;
        let _wrong_industry_trigger = grouped_random.next();
        assert!(
            !grouped_random.chance16(1, 3),
            "la semilla debe distinguir el orden por tipo del orden LFSR"
        );

        phase_tile_loop(&mut state, 0);

        assert_eq!(state.random, expected_random);
        assert_eq!(state.map.get(industry_coord).unwrap().m6 & 0x03, 0x03);
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn completed_oil_rig_creates_one_neutral_airport_and_dock() {
        let origin = TileCoord::new(4, 4);
        let mut state = GameState::new(16, 16);
        // Layout nativo: (0,0)/(0,1) son las dos piezas GFX_OILRIG_1. Basta
        // que termine la norte: `BuildOilRig` sólo comprueba que exista su
        // pareja sur del mismo IndustryID.
        for y in 0..16 {
            for x in 0..16 {
                crate::map::make_water_tile(
                    &mut state.map,
                    TileCoord::new(x, y),
                    crate::WaterClass::Sea,
                )
                .expect("mar plano para los checks Oil Rig");
            }
        }
        for (coord, water_class) in [
            (origin, crate::WaterClass::River),
            (TileCoord::new(4, 5), crate::WaterClass::Sea),
            (TileCoord::new(4, 6), crate::WaterClass::Sea),
            (TileCoord::new(5, 4), crate::WaterClass::Sea),
            (TileCoord::new(5, 5), crate::WaterClass::Sea),
            (TileCoord::new(5, 6), crate::WaterClass::Sea),
        ] {
            crate::map::make_water_tile(&mut state.map, coord, water_class)
                .expect("water footprint");
        }
        apply_command(
            &mut state,
            &Command::PlaceIndustrySpecLayout(origin, crate::IndustrySpec::OilRig, 0),
        )
        .expect("place oil rig");
        for coord in state.industries[0].tiles.clone() {
            let mut tile = state.map.get(coord).expect("industry tile");
            tile.m1 |= 0x80;
            state.map.set_tile(coord, tile).expect("complete tile");
        }
        let south_top = TileCoord::new(origin.x, origin.y + 1);
        let mut south_top_tile = state.map.get(south_top).expect("south GFX 24 tile");
        south_top_tile.m1 &= !0x80;
        state
            .map
            .set_tile(south_top, south_top_tile)
            .expect("leave south GFX 24 under construction");

        assert_eq!(materialize_completed_oil_rigs(&mut state), vec![origin]);
        assert_eq!(state.stations.len(), 1);
        let station = &state.stations[0];
        assert_eq!(station.stop_kind, crate::StopKind::OilRig);
        assert_eq!(station.owner, crate::company::CompanyId::NONE);
        assert_eq!(station.airport_spec, crate::AirportSpecId::Oilrig);
        assert_eq!(station.airport_tiles, vec![origin]);
        assert!(station.can_service_vehicle(VehicleKind::Ship));
        assert!(station.can_service_vehicle(VehicleKind::Aircraft));
        assert_eq!(station.ottd_station_id, Some(0));
        assert_eq!(station.neutral_industry_id, Some(0));
        assert_eq!(state.industries[0].neutral_station_id, Some(0));

        let tile = state.map.get(origin).expect("oilrig station tile");
        assert_eq!(tile.kind, crate::TileKind::Station);
        assert_eq!(tile.m6, crate::station::STATION_TYPE_OILRIG << 3);
        assert_eq!(
            crate::map::water_class_from_m1(tile.m1),
            crate::WaterClass::River
        );
        assert_eq!(
            state.industries[0]
                .tiles
                .iter()
                .filter(|&&coord| state.map.get_kind(coord) == Some(crate::TileKind::Industry))
                .count(),
            5
        );

        assert!(materialize_completed_oil_rigs(&mut state).is_empty());
        assert_eq!(state.stations.len(), 1, "BuildOilRig is idempotent");

        let bytes = crate::sav::save_to_bytes_with(&state, crate::sav::SavContainer::Ottn)
            .expect("export oil rig save");
        let loaded = GameState::from_sav_game(crate::sav::load(&bytes).expect("reload oil rig"));
        assert_eq!(loaded.industries.len(), 1);
        assert_eq!(loaded.industries[0].spec, Some(crate::IndustrySpec::OilRig));
        assert_eq!(loaded.industries[0].tiles.len(), 6);
        assert!(loaded.industries[0].tiles.contains(&origin));
        assert_eq!(loaded.industries[0].neutral_station_id, Some(0));
        assert_eq!(loaded.stations.len(), 1);
        assert_eq!(loaded.stations[0].stop_kind, crate::StopKind::OilRig);
        assert_eq!(loaded.stations[0].neutral_industry_id, Some(0));
        assert_eq!(loaded.map.get_kind(origin), Some(crate::TileKind::Station));
    }

    #[test]
    #[allow(clippy::expect_used)]
    fn oil_rig_station_materializes_in_the_north_tile_completion_visit() {
        let origin = TileCoord::new(4, 4);
        let south_top = TileCoord::new(4, 5);
        let mut state = GameState::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                crate::map::make_water_tile(
                    &mut state.map,
                    TileCoord::new(x, y),
                    crate::WaterClass::Sea,
                )
                .expect("sea map");
            }
        }
        apply_command(
            &mut state,
            &Command::PlaceIndustrySpecLayout(origin, crate::IndustrySpec::OilRig, 0),
        )
        .expect("place oil rig");

        let mut north_tile = state.map.get(origin).expect("north GFX 24 tile");
        // etapa 2 + contador 3: esta visita completa exactamente la pieza
        // norte. La gemela sur sigue en obra y debe bastar para BuildOilRig.
        north_tile.m1 = (north_tile.m1 & 0x60) | 0x0E;
        state
            .map
            .set_tile(origin, north_tile)
            .expect("arm north completion");

        // En un mapa 64×64 el TileIndex OpenTTD de (4,4) es 4 + 4*64.
        // `phase_tile_loop` debe materializar la estación en esta misma
        // visita, antes de OnTick_Station del tick actual.
        state.cur_tileloop_tile = 4 + 4 * 64;
        phase_tile_loop(&mut state, 1);

        assert_eq!(state.stations.len(), 1);
        assert_eq!(state.stations[0].ottd_station_id, Some(0));
        assert_eq!(state.map.get_kind(origin), Some(crate::TileKind::Station));
        assert_eq!(
            state.map.get_kind(south_top),
            Some(crate::TileKind::Industry)
        );
        assert!(
            !crate::map::is_industry_completed(
                state
                    .map
                    .get(south_top)
                    .expect("south GFX 24 after visit")
                    .m1
            ),
            "la pieza sur no necesita terminar para crear la estación"
        );
    }

    #[test]
    fn road_stop_status_replays_base_and_bay_occupancy() {
        let bay = TileCoord::new(4, 3);
        let mut state = GameState::new(12, 8);
        let mut tile = state.map.get(bay).unwrap();
        tile.kind = crate::TileKind::Station;
        tile.m5 = crate::RSV_BAY_NE;
        tile.m6 = 2 << 3; // truck stop (StationType in bits 3..6)
        state.map.set_tile(bay, tile).unwrap();
        state.stations.push(crate::Station::new_with_kind(
            bay,
            crate::StopKind::TruckStop,
        ));

        refresh_road_stop_statuses(&mut state);
        assert_eq!(state.stations[0].road_stop_status, 0x03);

        let mut far = Vehicle::new(1, VehicleKind::Truck, bay, bay);
        far.road_state = crate::road_movement::rvsb::RVSB_IN_ROAD_STOP
            | crate::road_movement::rvsb::RVSB_ENTERED_STOP;
        state.vehicles.push(far);
        refresh_road_stop_statuses(&mut state);
        assert_eq!(state.stations[0].road_stop_status, 0x82);

        let mut near = Vehicle::new(2, VehicleKind::Truck, bay, bay);
        near.road_state = crate::road_movement::rvsb::RVSB_IN_ROAD_STOP
            | crate::road_movement::rvsb::RVSB_ENTERED_STOP
            | crate::road_movement::rvsb::RVSB_USING_SECOND_BAY;
        state.vehicles.push(near);
        refresh_road_stop_statuses(&mut state);
        assert_eq!(state.stations[0].road_stop_status, 0x80);

        state.vehicles.clear();
        let through = TileCoord::new(6, 3);
        let mut through_tile = state.map.get(through).unwrap();
        through_tile.kind = crate::TileKind::Station;
        through_tile.m5 = crate::RSV_DRIVE_THROUGH_X;
        through_tile.m3 = 0x05;
        through_tile.m6 = 3 << 3; // bus stop (StationType in bits 3..6)
        state.map.set_tile(through, through_tile).unwrap();
        state.stations.push(crate::Station::new_with_kind(
            through,
            crate::StopKind::BusStop,
        ));
        refresh_road_stop_statuses(&mut state);
        assert_eq!(state.stations[1].road_stop_status, 0x43);
    }

    #[test]
    fn path_reservation_triggers_station_cb140_once_per_new_station_tile() {
        let station_first = TileCoord::new(4, 3);
        let station_second = TileCoord::new(5, 3);
        let start = TileCoord::new(3, 3);
        let exit = TileCoord::new(6, 3);
        let mut state = GameState::new(12, 8);
        apply_command(
            &mut state,
            &Command::PlaceRailStationArea {
                origin: station_first,
                axis_y: false,
                platforms: 1,
                length: 2,
            },
        )
        .unwrap();
        for tile in [start, exit] {
            apply_command(&mut state, &Command::PlaceRail(tile)).unwrap();
        }
        let station_anchor = state.stations[0].pos;
        let path = find_path(&state.map, start, exit, PathNetwork::Rail).unwrap();
        assert_eq!(path, vec![station_first, station_second, exit]);

        let mut train = Vehicle::new(1, VehicleKind::Train, start, exit);
        train.running = true;
        train.cur_speed = 1;
        train.path = VecDeque::from(path);
        state.vehicles = vec![train];
        state.pathfinding.reserve_paths = true;
        let spec = &mut state.station_spec_catalog[0];
        spec.from_newgrf = true;
        spec.animation_triggers = STATION_ANIMATION_TRIGGER_PATH_RESERVATION;
        spec.newgrf_runtime = Some(Box::new(path_reservation_callbacks()));

        phase_pbs_reservations(&mut state);
        assert!(
            state.vehicles[0]
                .reserved_steps
                .iter()
                .any(|step| step.tile == station_first)
        );
        assert!(
            state.vehicles[0]
                .reserved_steps
                .iter()
                .any(|step| step.tile == station_second)
        );
        assert_eq!(state.map.get(station_first).unwrap().m7, 8);
        assert_eq!(state.map.get(station_second).unwrap().m7, 8);

        // Una reserva ya existente no vuelve a emitir CB140 durante el
        // recálculo incremental posterior.
        for tile in [station_first, station_second] {
            let mut map_tile = state.map.get(tile).unwrap();
            map_tile.m7 = 0;
            state.map.set_tile(tile, map_tile).unwrap();
            state.newgrf_animated_station_tiles.remove(&tile);
        }
        phase_pbs_reservations(&mut state);
        assert_eq!(state.map.get(station_first).unwrap().m7, 0);
        assert_eq!(state.map.get(station_second).unwrap().m7, 0);
        assert_eq!(state.stations[0].pos, station_anchor);
    }

    #[test]
    fn train_arrival_triggers_station_cb140_for_its_platform() {
        let station_tile = TileCoord::new(4, 3);
        let mut state = GameState::new(12, 8);
        apply_command(
            &mut state,
            &Command::PlaceRailStationArea {
                origin: station_tile,
                axis_y: false,
                platforms: 1,
                length: 1,
            },
        )
        .unwrap();

        let mut train = Vehicle::new(1, VehicleKind::Train, station_tile, station_tile);
        train.running = true;
        train.orders.push(VehicleOrder::station(station_tile));
        state.vehicles = vec![train];
        let spec = &mut state.station_spec_catalog[0];
        spec.from_newgrf = true;
        spec.animation_triggers = STATION_ANIMATION_TRIGGER_VEHICLE_ARRIVES;
        spec.newgrf_runtime = Some(Box::new(path_reservation_callbacks()));

        state.step();

        assert!(state.vehicles[0].awaiting_load_window);
        assert_eq!(
            state.map.get(station_tile).unwrap().m7,
            crate::StationAnimationTrigger::VehicleArrives as u8,
            "CB140 debe recibir VehicleArrives=3 al ejecutar BeginLoading"
        );
    }

    #[test]
    fn road_stop_vehicle_arrives_and_departs_trigger_cb140() {
        let (mut state, stop) = state_with_newgrf_road_stop(
            crate::ROADSTOP_ANIMATION_TRIGGER_VEHICLE_ARRIVES
                | crate::ROADSTOP_ANIMATION_TRIGGER_VEHICLE_DEPARTS,
        );

        // La llegada vial alcanza el mismo ordinal CB140 que OpenTTD.
        trigger_road_stop_animation_at(
            &mut state,
            stop,
            crate::StationAnimationTrigger::VehicleArrives,
            None,
        );
        assert_eq!(
            state.stations[0].road_stop_animation_frame,
            crate::StationAnimationTrigger::VehicleArrives as u8,
        );

        // La salida real se decide dentro del controller vial al cerrar
        // BeginLoading; debe consumir el evento antes de abandonar el stop.
        let mut bus = Vehicle::new(41, VehicleKind::Bus, stop, stop);
        bus.running = true;
        bus.progress = u8::MAX;
        bus.awaiting_load_window = true;
        bus.orders = vec![
            VehicleOrder::station(stop),
            VehicleOrder::Tile(TileCoord::new(7, 3)),
        ];
        state.vehicles.push(bus);

        state.step();

        assert_eq!(
            state.stations[0].road_stop_animation_frame,
            crate::StationAnimationTrigger::VehicleDeparts as u8,
            "CB140 debe salir antes de que el bus abandone el RoadStop",
        );
    }

    #[test]
    fn road_stop_compound_state_keeps_tile_events_separate_and_whole_events_broadcast() {
        let (mut state, first) = state_with_newgrf_road_stop(
            crate::ROADSTOP_ANIMATION_TRIGGER_VEHICLE_ARRIVES
                | crate::ROADSTOP_ANIMATION_TRIGGER_NEW_CARGO,
        );
        let second = TileCoord::new(first.x + 1, first.y);
        let mut tile = state.map.get(first).unwrap();
        tile.m5 = crate::RSV_DRIVE_THROUGH_X;
        state.map.set_tile(second, tile).unwrap();
        {
            let station = &mut state.stations[0];
            station.joined_tiles.push(second);
            let first_state = station.ensure_road_stop_tile_state(first);
            first_state.spec = Some(7);
            first_state.animation_frame = 1;
            let second_state = station.ensure_road_stop_tile_state(second);
            second_state.spec = Some(7);
            second_state.animation_frame = 99;
            second_state.random_bits = 0xA4;
            station.sync_legacy_road_stop_anchor();
        }

        // Llegada vial: sólo se anima la tesela que tocó el vehículo.
        trigger_road_stop_animation_at(
            &mut state,
            first,
            crate::StationAnimationTrigger::VehicleArrives,
            None,
        );
        assert_eq!(
            state.stations[0].road_stop_animation_frame_at(first),
            crate::StationAnimationTrigger::VehicleArrives as u8
        );
        assert_eq!(state.stations[0].road_stop_animation_frame_at(second), 99);

        // NewCargo usa área completa: cada RoadStopTileData custom recibe
        // CB140 aunque la carga haya llegado por el ancla de la estación.
        trigger_road_stop_animation_at(
            &mut state,
            first,
            crate::StationAnimationTrigger::NewCargo,
            Some(crate::CargoType::Mail),
        );
        let expected = crate::StationAnimationTrigger::NewCargo as u8;
        assert_eq!(
            state.stations[0].road_stop_animation_frame_at(first),
            expected
        );
        assert_eq!(
            state.stations[0].road_stop_animation_frame_at(second),
            expected
        );
    }

    #[test]
    fn train_departure_after_load_window_triggers_station_cb140() {
        let station_tile = TileCoord::new(4, 3);
        let mut state = GameState::new(12, 8);
        apply_command(
            &mut state,
            &Command::PlaceRailStationArea {
                origin: station_tile,
                axis_y: false,
                platforms: 1,
                length: 1,
            },
        )
        .unwrap();

        let mut train = Vehicle::new(1, VehicleKind::Train, station_tile, station_tile);
        train.running = true;
        train.progress = u8::MAX;
        train.awaiting_load_window = true;
        train.orders.push(VehicleOrder::station(station_tile));
        state.vehicles = vec![train];
        let spec = &mut state.station_spec_catalog[0];
        spec.from_newgrf = true;
        spec.animation_triggers = STATION_ANIMATION_TRIGGER_VEHICLE_DEPARTS;
        spec.newgrf_runtime = Some(Box::new(path_reservation_callbacks()));

        state.step();

        assert_eq!(
            state.map.get(station_tile).unwrap().m7,
            crate::StationAnimationTrigger::VehicleDeparts as u8,
            "CB140 debe recibir VehicleDeparts=4 antes de mover fuera de la plataforma"
        );
    }

    #[test]
    fn train_departure_after_cargo_unload_triggers_station_cb140() {
        let station_tile = TileCoord::new(4, 3);
        let source = TileCoord::new(2, 3);
        let mut state = GameState::new(12, 8);
        apply_command(
            &mut state,
            &Command::PlaceRailStationArea {
                origin: station_tile,
                axis_y: false,
                platforms: 1,
                length: 1,
            },
        )
        .unwrap();

        let mut train = Vehicle::new(1, VehicleKind::Train, station_tile, station_tile);
        train.running = true;
        train.orders.push(VehicleOrder::station(station_tile));
        train
            .cargo_packets
            .push(crate::CargoPacket::new(crate::CargoType::Coal, 1, source));
        train.sync_cargo_from_packets();
        train.last_pickup_station = Some(source);
        state.vehicles = vec![train];
        let spec = &mut state.station_spec_catalog[0];
        spec.from_newgrf = true;
        spec.animation_triggers = STATION_ANIMATION_TRIGGER_VEHICLE_DEPARTS;
        spec.newgrf_runtime = Some(Box::new(path_reservation_callbacks()));

        state.step();

        assert_eq!(
            state.map.get(station_tile).unwrap().m7,
            crate::StationAnimationTrigger::VehicleDeparts as u8,
            "CB140 debe salir también cuando LoadUnloadStation avanzó la orden"
        );
    }

    #[test]
    fn train_departure_waits_for_timetable_before_triggering_station_cb140() {
        let station_tile = TileCoord::new(4, 3);
        let mut state = GameState::new(12, 8);
        apply_command(
            &mut state,
            &Command::PlaceRailStationArea {
                origin: station_tile,
                axis_y: false,
                platforms: 1,
                length: 1,
            },
        )
        .unwrap();

        let mut train = Vehicle::new(1, VehicleKind::Train, station_tile, station_tile);
        train.running = true;
        train.progress = u8::MAX;
        train.awaiting_load_window = true;
        train.timetable_active = true;
        train.orders = vec![
            VehicleOrder::station(station_tile)
                .with_cycled_wait()
                .unwrap(),
            VehicleOrder::Tile(TileCoord::new(6, 3)),
        ];
        state.vehicles = vec![train];
        let spec = &mut state.station_spec_catalog[0];
        spec.from_newgrf = true;
        spec.animation_triggers = STATION_ANIMATION_TRIGGER_VEHICLE_DEPARTS;
        spec.newgrf_runtime = Some(Box::new(path_reservation_callbacks()));

        state.step();
        assert_eq!(state.vehicles[0].timetable_wait_remaining, 30);
        assert_eq!(
            state.map.get(station_tile).unwrap().m7,
            0,
            "CB140 no puede salir mientras el tren todavía espera en la estación"
        );

        state.vehicles[0].timetable_wait_remaining = 1;
        state.step();
        assert_eq!(
            state.map.get(station_tile).unwrap().m7,
            crate::StationAnimationTrigger::VehicleDeparts as u8,
            "CB140 sale al completar la espera y avanzar la orden"
        );
    }
}
