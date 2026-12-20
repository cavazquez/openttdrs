use crate::GameState;
use crate::vehicle::{AircraftPhase, VehicleKind, VehicleRandomTrigger};

/// Ejecuta `TriggerVehicleRandomisation(Depot)` con el catálogo activo.
///
/// El evento pertenece a la cabeza del consist: las reglas de propagación de
/// `trigger_vehicle_randomisation_chain` se encargan de reseedear cada unidad
/// con la palabra independiente que exige `OpenTTD`.
fn trigger_vehicle_depot_randomisation(state: &mut GameState, vehicle_id: u32) {
    let world_seed = state.world_seed;
    let tick = state.tick.get();
    let _ = crate::newgrf_callback::trigger_vehicle_randomisation_chain_indexed(
        &mut state.vehicles,
        &state.runtime.fleet_index,
        vehicle_id,
        &state.engine_catalog,
        VehicleRandomTrigger::Depot,
        world_seed,
        tick,
    );
}

/// Estado físico de depósito usado para detectar sólo el borde de entrada.
///
/// Airport cubre toda la plataforma, por lo que los aviones se consideran
/// dentro únicamente durante `InHangar`; para carretera la fase explícita
/// distingue la boca de entrada del interior.
#[must_use]
fn vehicle_is_in_depot(state: &GameState, index: usize) -> bool {
    let Some(vehicle) = state.vehicles.get(index) else {
        return false;
    };
    crate::refit::vehicle_is_in_depot(&state.map, vehicle)
}

/// Registra el tick activo en la unidad que ejecuta el controlador nativo.
///
/// `OpenTTD` no incrementa este contador en vagones ni partes articuladas;
/// los trenes cuentan además mientras conservan velocidad aunque estén
/// marcados como detenidos.
fn record_vehicle_running_tick(
    vehicle: &mut crate::vehicle::Vehicle,
    engine_catalog: &[crate::engine::EngineDef],
) {
    if vehicle.is_timetable_controller_unit(engine_catalog)
        && crate::economy::vehicle_counts_running_tick(vehicle)
    {
        vehicle.running_ticks = vehicle.running_ticks.wrapping_add(1);
    }
}

/// Ejecuta el mismo número de handlers de avería que `Vehicle::Tick()`.
///
/// Tren requiere dos pasadas porque `Train::Tick()` llama a
/// `TrainLocoHandler` en modo normal y luego en modo de actualización de
/// consist; ambos caminos empiezan por `HandleBreakdown()`. Los demás tipos
/// tienen una sola pasada por tick.
fn handle_vehicle_breakdown(vehicle: &mut crate::vehicle::Vehicle, tick: u64) -> bool {
    if vehicle.kind == VehicleKind::Train {
        // `Train::Tick` invoca el segundo `TrainLocoHandler` aunque el
        // primero haya retornado por una avería. Si ese primer handler
        // consume el último tick (`breakdown_ctr: 1 -> 0`), el segundo debe
        // poder actualizar velocidad en el mismo tick.
        let _ = vehicle.handle_breakdown(tick);
        vehicle.handle_breakdown(tick)
    } else {
        vehicle.handle_breakdown(tick)
    }
}

/// Dispara el evento común al cruzar desde fuera hacia el interior del depot.
fn trigger_depot_on_entry(state: &mut GameState, index: usize, was_in_depot: bool) {
    if was_in_depot || !vehicle_is_in_depot(state, index) {
        return;
    }
    let Some(vehicle) = state.vehicles.get(index) else {
        return;
    };
    if vehicle.kind == VehicleKind::Train && !vehicle.is_consist_head() {
        return;
    }
    trigger_vehicle_depot_randomisation(state, vehicle.id);
}

pub(super) fn tick_aircraft_phases(state: &mut GameState) {
    // The crash queue resolves IDs with first-match semantics. A malformed
    // fleet with duplicate IDs can make a ground vehicle's queue entry refer
    // to an aircraft, so retain the previous traversal in that case. Use live
    // IDs: depot operations may have changed the fleet since the tick index.
    let mut ids = ahash::AHashSet::with_capacity(state.vehicles.len());
    let unique_ids = state.vehicles.iter().all(|vehicle| ids.insert(vehicle.id));
    tick_aircraft_phases_impl(state, unique_ids);
}

fn tick_aircraft_phases_impl(state: &mut GameState, only_aircraft: bool) {
    use crate::aircraft_movement::{
        AircraftPhaseEvent, tick_aircraft_phase_with_catalog_and_plane_speed,
    };
    use crate::sim_events::SimEvent;

    let mut brake_checks = Vec::new();
    for i in 0..state.vehicles.len() {
        if only_aircraft && state.vehicles[i].kind != VehicleKind::Aircraft {
            continue;
        }
        let previous_phase = state.vehicles[i].aircraft_phase;
        let at_stand = state.vehicles[i].airport_loading_stand_reached;
        let prev_pos = state.vehicles[i].airport_pos;
        let prev_fta = state.vehicles[i].airport_fta_active;
        let ev = tick_aircraft_phase_with_catalog_and_plane_speed(
            &mut state.vehicles[i],
            &state.map,
            &mut state.stations,
            &state.engine_catalog,
            state.construction.plane_speed,
        );
        if !at_stand && state.vehicles[i].airport_loading_stand_reached {
            super::cargo_transfer::station_arrival(state, i);
        }
        let id = state.vehicles[i].id;
        let at = state.vehicles[i].pos;
        // `AircraftLandAirplane` dispara `AirplaneTouchdown` al entrar en el
        // nodo de aterrizaje FTA. En el FSM de aeropuertos custom no existe
        // ese nodo explícito, por lo que usamos el borde Landing → Taxi /
        // Hangar como equivalente físico. Los helicópteros no ejecutan el
        // callback de avión de ala fija en OpenTTD.
        let fta_touchdown = matches!(ev, AircraftPhaseEvent::Landing)
            && prev_fta
            && state.vehicles[i].airport_fta_active;
        let simple_touchdown = !prev_fta
            && previous_phase == AircraftPhase::Landing
            && state.vehicles[i].aircraft_phase != AircraftPhase::Landing;
        let aircraft_is_helicopter = crate::engine::aircraft_is_helicopter_def(
            crate::newgrf_callback::engine_for_vehicle_catalog(
                &state.engine_catalog,
                &state.vehicles[i],
            ),
        );
        if (fta_touchdown || simple_touchdown) && !aircraft_is_helicopter {
            super::trigger_airport_animation_at(
                state,
                at,
                crate::AirportAnimationTrigger::AirplaneTouchdown,
                None,
            );
        }
        if previous_phase != AircraftPhase::InHangar
            && state.vehicles[i].aircraft_phase == AircraftPhase::InHangar
        {
            trigger_vehicle_depot_randomisation(state, id);
        }
        let engine_id = state.vehicles[i]
            .engine_id
            .unwrap_or_else(|| crate::engine::default_engine_id(VehicleKind::Aircraft));
        match ev {
            AircraftPhaseEvent::Takeoff => {
                state
                    .runtime
                    .pending_sim_events
                    .push(SimEvent::AircraftTakeoff {
                        vehicle_id: id,
                        engine_id,
                        at,
                    });
            }
            AircraftPhaseEvent::Landing => {
                state
                    .runtime
                    .pending_sim_events
                    .push(SimEvent::AircraftLanding {
                        vehicle_id: id,
                        engine_id,
                        at,
                    });
            }
            AircraftPhaseEvent::None => {}
        }
        brake_checks.push((id, prev_pos, prev_fta));
    }
    for (id, prev_pos, prev_fta) in brake_checks {
        let _ = crate::aircraft_crash::maybe_crash_after_brake_tick(state, id, prev_pos, prev_fta);
    }
}

fn run_train_pass(state: &mut GameState, i: usize, second: bool) {
    let vehicle_id = state.vehicles[i].id;
    let old_pixel = state.vehicles[i].rail_pixel;
    if state.vehicles[i].train_pass(
        Some(&state.map),
        state.train_acceleration_model,
        &state.engine_catalog,
        second,
    ) && state.vehicles[i].is_consist_head()
    {
        let is_multi_unit = state.runtime.fleet_index.consist(vehicle_id).len() > 1;
        if is_multi_unit {
            // La reversa por extremo ocurre dentro del primer
            // `TrainLocoHandler`; terminar el intercambio antes de
            // proyectar los seguidores reproduce el nuevo frente en el
            // mismo tick. Un tren unitario ya invirtió su propia pose en
            // `Vehicle::step`, por lo que no debe volver a intercambiarse
            // contra sí mismo.
            crate::train_consist::finish_line_end_reverse_indexed(
                &mut state.vehicles,
                &state.runtime.fleet_index,
                vehicle_id,
                &state.engine_catalog,
                old_pixel,
            );
        }
        // El path anterior sigue apuntando al extremo que acaba de quedar
        // detrás del consist. `ReverseTrainDirection` invalida esa ruta
        // antes de volver a pedir PBS; reconstruirla desde la nueva cabeza
        // evita que el segundo handler avance hacia atrás. La cabeza de un
        // tren unitario ya conserva la pose invertida, pero también
        // necesita esta reconstrucción para reservar su salida de estación.
        state.vehicles[i].rebuild_line_end_reverse_path(Some(&state.map));
        let reverse_had_active_reservation = !state.vehicles[i].reserved_steps.is_empty();
        let reverse_requires_reservation = !state.pathfinding.reserve_paths
            && (reverse_had_active_reservation
                || crate::rail_pbs::vehicle_segment_requires_path_reserve(
                    &state.map,
                    &state.vehicles[i],
                ));
        crate::rail_pbs::free_train_track_reservation(
            &mut state.map,
            &mut state.vehicles[i],
            &mut state.runtime.reservation_tile_dirty,
        );
        // `ReverseTrainDirection` vuelve a ejecutar `TryPathReserve`
        // sobre el frente recién invertido antes de terminar el tick.
        let reverse_pathfinding = if reverse_requires_reservation {
            crate::pathfinding_settings::PathfindingSettings {
                reserve_paths: true,
                ..state.pathfinding
            }
        } else {
            state.pathfinding
        };
        let _ = crate::rail_pbs::try_path_reserve(
            &mut state.map,
            &mut state.vehicles,
            i,
            false,
            reverse_pathfinding,
        );
    }
}

#[allow(clippy::too_many_lines)]
pub(super) fn move_vehicles(state: &mut GameState) {
    let tick = state.tick.get();
    let vehicle_count = state.vehicles.len();
    let pf = state.pathfinding;
    for vehicle in &mut state.vehicles {
        if vehicle.kind == VehicleKind::Train && vehicle.is_consist_head() {
            vehicle.train_tile_entered_this_tick = false;
            vehicle.train_moved_this_tick = false;
        }
    }
    let mut road_traffic = crate::road_movement::RoadTrafficIndex::default();
    road_traffic.rebuild(&state.vehicles);
    let mut train_crashes = crate::ground_crash::TrainCrashIndex::default();
    train_crashes.rebuild(&state.vehicles);
    for i in 0..vehicle_count {
        state.vehicles[i].sim_tick = tick;
        // `Vehicle::Tick` incrementa el contador nativo antes de cualquier
        // rama de movimiento. Debe avanzar también para vagones, articulados
        // y unidades que esperan en un depot/bloqueo: callbacks y efectos
        // visuales consultan el contador por unidad, no el tick global.
        state.vehicles[i].newgrf_tick_counter =
            state.vehicles[i].newgrf_tick_counter.wrapping_add(1);
        let was_in_depot = vehicle_is_in_depot(state, i);
        let service_vehicle_id = state.vehicles[i].id;
        // Vagones y partes articuladas: no se mueven solos; se sincronizan
        // tras la cabeza para conservar una única cinemática por vehículo.
        if state.vehicles[i].is_wagon_unit() || state.vehicles[i].is_articulated_unit() {
            continue;
        }
        record_vehicle_running_tick(&mut state.vehicles[i], &state.engine_catalog);
        // Espera ~37 ticks + reserva/PBS de boca (`CheckTrainStayInDepot`).
        if state.vehicles[i].kind == VehicleKind::Train
            && crate::depot_leave::tick_train_stay_in_depot_indexed(
                &mut state.map,
                &mut state.vehicles,
                i,
                pf,
                &state.runtime.fleet_index,
                &state.engine_catalog,
            )
        {
            continue;
        }
        // La salida ferroviaria ya ejecuta el servicio de toda la cadena;
        // comenzar aquí una nueva ventana de detección evita duplicar el
        // servicio de los seguidores al completar el movimiento del tick.
        let service_generation_before = state.vehicles[i].service_generation;
        // Activación escalonada de vagones aún en Track::Depot.
        if state.vehicles[i].kind == VehicleKind::Train
            && state.vehicles[i].is_consist_head()
            && state.vehicles[i].depot_leave_cleared
        {
            let head_id = state.vehicles[i].id;
            crate::depot_leave::activate_depot_leave_units_indexed(
                &state.map,
                &mut state.vehicles,
                head_id,
                &state.runtime.fleet_index,
            );
        }
        let previous_road_pos = state.vehicles[i].pos;
        if tick_road_depot_movement(state, i) {
            if state.vehicles[i].service_generation != service_generation_before {
                crate::vehicle::service_vehicle_followers_with_catalog(
                    &mut state.vehicles,
                    &state.runtime.fleet_index,
                    service_vehicle_id,
                    &state.engine_catalog,
                );
            }
            let articulated = sync_road_articulated_parts(state, i);
            road_traffic.update_vehicle(&state.vehicles, i, previous_road_pos);
            for (slot, previous) in articulated {
                road_traffic.update_vehicle(&state.vehicles, slot, previous);
            }
            continue;
        }
        if state.vehicles[i].kind == VehicleKind::Ship
            && state.vehicles[i].running
            && crate::ship_movement::ship_depot_exit_blocked(&state.map, &state.vehicles, i)
        {
            state.vehicles[i].cur_speed = 0;
            continue;
        }
        if state.vehicles[i].crashed {
            continue;
        }
        if matches!(
            state.vehicles[i].kind,
            VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
        ) {
            let was_broken_down = state.vehicles[i].is_broken_down();
            let was_waiting_for_station_load = state.vehicles[i].awaiting_load_window;
            let map = Some(&state.map);
            let drive_on_right = state.construction.road_drive_on_right();
            let road_acceleration_model = state.road_vehicle_acceleration_model;
            // Split borrow: tick road con flota completa para FindCloseTo.
            let mut vehicles = std::mem::take(&mut state.vehicles);
            crate::road_movement::road_vehicle_tick_side_indexed_with_acceleration_and_catalogs(
                &mut vehicles,
                i,
                map,
                drive_on_right,
                road_acceleration_model,
                &state.engine_catalog,
                &state.cargo_spec_catalog,
                &mut road_traffic,
            );
            state.vehicles = vehicles;
            trigger_depot_on_entry(state, i, was_in_depot);
            if !was_broken_down && state.vehicles[i].is_broken_down() {
                state
                    .runtime
                    .pending_sim_events
                    .push(crate::sim_events::SimEvent::Breakdown {
                        vehicle_id: state.vehicles[i].id,
                        at: state.vehicles[i].pos,
                        kind: state.vehicles[i].kind,
                    });
            }
            if state.vehicles[i].service_generation != service_generation_before {
                crate::vehicle::service_vehicle_followers_with_catalog(
                    &mut state.vehicles,
                    &state.runtime.fleet_index,
                    service_vehicle_id,
                    &state.engine_catalog,
                );
            }
            let articulated = sync_road_articulated_parts(state, i);
            // `RoadVehArrivesAt` abre `BeginLoading` dentro del controller.
            // Disparar tras recuperar el préstamo completo conserva el tile
            // exacto de llegada y habilita CB140 sin acoplar el runtime NewGRF
            // al controlador vial.
            super::trigger_pending_road_stop_departure(state, i, previous_road_pos);
            if !was_waiting_for_station_load
                && state.vehicles[i].awaiting_load_window
                && !state.vehicles[i].crashed
            {
                super::cargo_transfer::station_arrival(state, i);
                super::trigger_road_stop_animation_at(
                    state,
                    state.vehicles[i].pos,
                    crate::StationAnimationTrigger::VehicleArrives,
                    None,
                );
            }
            let _ = crate::ground_crash::maybe_road_train_crash_indexed(state, i, &train_crashes);
            for (slot, previous) in articulated {
                road_traffic.update_vehicle(&state.vehicles, slot, previous);
            }
            continue;
        }
        if state.vehicles[i].kind == VehicleKind::Train && state.vehicles[i].is_consist_head() {
            // Cerrar primero la parada: la nueva orden puede exigir salir en el
            // sentido opuesto. La inversión del consist ocurre en un tick
            // detenido y antes de evaluar tráfico o mover un solo píxel.
            let was_at_station = state.vehicles[i].awaiting_load_window;
            state.vehicles[i].complete_station_load_window_with_catalog(&state.engine_catalog);
            // El cierre sin transferencia decide la salida dentro de la fase
            // de movimiento; consumir el evento antes de re-rutear o avanzar.
            super::trigger_pending_train_station_departure(state, i);
            if was_at_station && !state.vehicles[i].awaiting_load_window {
                state.vehicles[i].sync_order_destination_with_stations(&state.map, &state.stations);
            }
            if state.vehicles[i].train_station_departure_hold {
                // La ruta global del tick se ejecutó antes de que la llegada
                // o la fase de carga avanzara la orden. Resolver ahora el próximo
                // andén permite que `TrainCheckIfLineEnds` invierta en este tick,
                // como el `OT_LEAVESTATION` nativo.
                super::routing::reroute_train_after_station_departure(state, i);
            }
            let head_id = state.vehicles[i].id;
            let reversed = crate::train_consist::reverse_consist_at_stop_indexed(
                &mut state.vehicles,
                &state.runtime.fleet_index,
                head_id,
                &state.map,
                &state.engine_catalog,
            );
            if reversed {
                state.vehicles[i].train_station_departure_hold = false;
                continue;
            }
        }
        // Sin una ruta completa el controlador sigue la pista física. Dar
        // ese mismo paso a señales, PBS y tráfico antes de mover la cabeza.
        // En un extremo no hay paso y el controlador puede invertir el tren.
        let head = &mut state.vehicles[i];
        if head.kind == VehicleKind::Train
            && head.running
            && head.no_network_route_to_order
            && head.path.is_empty()
            && head.pos != head.dest
            && !head.awaiting_load_window
            && !head.cargo_transfer_active()
            && let Some(next) = head.train_next_tile_without_path(&state.map)
        {
            head.path.push_back(next);
        }
        let blocked = {
            let vehicles = &state.vehicles;
            let vehicle = &vehicles[i];
            if vehicle.kind == VehicleKind::Train
                && vehicle.running
                && vehicle.movement_target().is_some()
            {
                if vehicle.force_proceed {
                    // Ignorar señales/PBS/tráfico: puede provocar choque (OpenTTD).
                    false
                } else {
                    // PBS fase 2: reserva por pista; bloqueo solo si el paso no está reservado.
                    crate::rail_pbs::train_blocked_by_reservation(&state.map, vehicle)
                        || crate::rail_signals::train_blocked_by_signal_with_catalog(
                            &state.map,
                            vehicles,
                            vehicle,
                            &state.engine_catalog,
                        )
                        || crate::rail_signals::train_blocked_by_traffic_indexed(
                            &state.map,
                            vehicles,
                            vehicle,
                            &state.runtime.fleet_index,
                        )
                }
            } else {
                false
            }
        };
        if blocked {
            let head_on = crate::rail_signals::train_facing_head_on_traffic_indexed(
                &state.map,
                &state.vehicles,
                &state.vehicles[i],
                &state.runtime.fleet_index,
            );
            let waiting_pbs =
                crate::rail_pbs::train_waiting_for_pbs_path(&state.map, &state.vehicles[i]);
            let waiting_signal = !waiting_pbs
                && crate::rail_signals::train_blocked_by_signal_with_catalog(
                    &state.map,
                    &state.vehicles,
                    &state.vehicles[i],
                    &state.engine_catalog,
                );
            let pbs_stuck_before_wait = state.vehicles[i].pbs_stuck;
            if waiting_pbs && !head_on && state.vehicles[i].kind == VehicleKind::Train {
                state.vehicles[i].train_wait_at_pbs_signal_with_catalog(
                    Some(&state.map),
                    state.train_acceleration_model,
                    &state.engine_catalog,
                );
            } else {
                state.vehicles[i].cur_speed = 0;
            }
            // PBS / head-on: timeout `wait_for_pbs_path`. Señal de bloque: oneway/twoway.
            let steps_before = state.vehicles[i].reserved_steps.clone();
            let pbs_marked_by_line_end =
                waiting_pbs && !pbs_stuck_before_wait && state.vehicles[i].pbs_stuck;
            let reversed = if waiting_pbs || head_on {
                if pbs_marked_by_line_end {
                    // El primer `TrainLocoHandler` que detecta el borde rojo
                    // marca Stuck, pero el contador empieza en el handler del
                    // tick siguiente (el segundo handler sólo frena).
                    false
                } else {
                    crate::rail_pbs::tick_pbs_wait_and_maybe_reverse(
                        &state.map,
                        &mut state.vehicles[i],
                        pf,
                        head_on,
                    )
                }
            } else if waiting_signal {
                crate::rail_pbs::tick_signal_wait_and_maybe_reverse(
                    &state.map,
                    &mut state.vehicles[i],
                    pf,
                )
            } else {
                false
            };
            if reversed {
                let vehicle_id = state.vehicles[i].id;
                let order = state.vehicles[i].current_order;
                let pos = state.vehicles[i].pos;
                // Liberar reserva al girar (FreeTrainTrackReservation walk + PBS rojo).
                state.vehicles[i].reserved_steps = steps_before;
                crate::rail_pbs::free_train_track_reservation(
                    &mut state.map,
                    &mut state.vehicles[i],
                    &mut state.runtime.reservation_tile_dirty,
                );
                state.vehicles[i].sync_order_destination_with_stations(&state.map, &state.stations);
                if head_on {
                    reroute_head_on_to_alt_platform(state, i);
                }
                crate::news::push_vehicle_advice_news(
                    state,
                    vehicle_id,
                    order,
                    pos,
                    crate::news::VehicleAdviceKind::PbsStuck,
                );
            }
            continue;
        }
        // Liberó el path PBS / señal: limpiar stuck (no tocar wait_counter de esclusas).
        if state.vehicles[i].kind == VehicleKind::Train
            && (state.vehicles[i].pbs_stuck || state.vehicles[i].wait_counter > 0)
        {
            state.vehicles[i].pbs_stuck = false;
            state.vehicles[i].wait_counter = 0;
        }
        let had_force = state.vehicles[i].force_proceed;
        let was_broken_down = state.vehicles[i].is_broken_down();
        let breakdown_stopped = if state.vehicles[i].kind == VehicleKind::Train {
            // El controlador ferroviario consume `HandleBreakdown` dentro de
            // cada una de sus dos pasadas; no preconsumirlo aquí o se
            // perdería la pasada de movimiento posterior al vencimiento.
            false
        } else {
            handle_vehicle_breakdown(&mut state.vehicles[i], tick)
        };
        if breakdown_stopped && !was_broken_down {
            state
                .runtime
                .pending_sim_events
                .push(crate::sim_events::SimEvent::Breakdown {
                    vehicle_id: state.vehicles[i].id,
                    at: state.vehicles[i].pos,
                    kind: state.vehicles[i].kind,
                });
        }
        if breakdown_stopped {
            // `ShipController` incrementa su contador al comienzo de
            // `Ship::Tick`, antes de que el handler de averías pueda detener
            // el movimiento. La rama normal lo hace dentro del controlador;
            // conservarlo aquí evita perder ese tick al salir temprano.
            if state.vehicles[i].kind == VehicleKind::Ship {
                state.vehicles[i].ship_tick_counter =
                    state.vehicles[i].ship_tick_counter.wrapping_add(1);
            }
            continue;
        }
        let prev_speed = state.vehicles[i].cur_speed;
        let prev_pos = state.vehicles[i].pos;
        let vehicle_id = state.vehicles[i].id;
        let vehicle_kind = state.vehicles[i].kind;
        let vehicle_running = state.vehicles[i].running;
        let was_waiting_for_station_load = state.vehicles[i].awaiting_load_window;
        let train_previous_positions: Vec<(usize, crate::TileCoord)> =
            if vehicle_kind == VehicleKind::Train {
                state
                    .runtime
                    .fleet_index
                    .consist(vehicle_id)
                    .iter()
                    .filter_map(|&unit_id| {
                        state
                            .runtime
                            .fleet_index
                            .slot(unit_id)
                            .map(|slot| (slot, state.vehicles[slot].pos))
                    })
                    .collect()
            } else {
                Vec::new()
            };
        let train_accel = state.train_acceleration_model;
        refresh_vehicle_track_speed_cap(state, i, vehicle_kind);
        if vehicle_kind == VehicleKind::Ship {
            // `ShipController` consume el mismo stream global que el resto
            // de los timers cuando YAPF genera una ruta perdida. Las APIs
            // genéricas de `Vehicle::step` no reciben `GameState`, por eso
            // esta rama inyecta el RNG sólo en el tick autoritativo.
            crate::ship_movement::ship_controller_tick_with_catalog_and_rng_and_pathfinding(
                &mut state.vehicles[i],
                Some(&state.map),
                &state.engine_catalog,
                state.pathfinding,
                &mut state.random,
            );
        } else if vehicle_kind == VehicleKind::Train {
            if state.vehicles[i].prepare_vehicle_step(
                Some(&state.map),
                train_accel,
                &state.engine_catalog,
            ) {
                run_train_pass(state, i, false);
                run_train_pass(state, i, true);
                state.vehicles[i].train_station_departure_hold = false;
            }
        } else {
            state.vehicles[i].step_with_map_and_accel_and_catalog_and_plane_speed(
                Some(&state.map),
                train_accel,
                &state.engine_catalog,
                state.construction.plane_speed,
            );
        }
        if vehicle_kind == VehicleKind::Train
            && !was_broken_down
            && state.vehicles[i].is_broken_down()
        {
            state
                .runtime
                .pending_sim_events
                .push(crate::sim_events::SimEvent::Breakdown {
                    vehicle_id,
                    at: state.vehicles[i].pos,
                    kind: vehicle_kind,
                });
        }
        if state.vehicles[i].service_generation != service_generation_before {
            crate::vehicle::service_vehicle_followers_with_catalog(
                &mut state.vehicles,
                &state.runtime.fleet_index,
                service_vehicle_id,
                &state.engine_catalog,
            );
        }
        if vehicle_kind == VehicleKind::Ship
            && was_in_depot
            && !crate::refit::vehicle_is_in_depot(&state.map, &state.vehicles[i])
        {
            // `CheckShipStayInDepot` llama a `LeaveUnbunchingDepot` justo al
            // liberar la nave. Hacerlo después del controller permite que
            // una orden same-depot permanezca dentro y que sólo una salida
            // real reprograme a sus compañeras compartidas.
            crate::depot_leave::leave_unbunching_depot(&mut state.vehicles, i);
        }
        refresh_vehicle_track_speed_cap(state, i, vehicle_kind);
        trigger_depot_on_entry(state, i, was_in_depot);
        // `Vehicle::MoveTo` calls `PlayVehicleSound(VSE_TUNNEL)` only at the
        // entrance frame. Detect the same outside→inside edge here instead of
        // emitting once per interior tile (or once per consist wagon).
        if vehicle_entered_train_tunnel(state, i, prev_pos) {
            state
                .runtime
                .pending_sim_events
                .push(crate::sim_events::SimEvent::VehicleTunnel {
                    vehicle_id,
                    at: state.vehicles[i].pos,
                    kind: vehicle_kind,
                });
        }
        let just_arrived = !was_waiting_for_station_load && state.vehicles[i].awaiting_load_window;
        if just_arrived {
            super::cargo_transfer::station_arrival(state, i);
        }
        if vehicle_kind == VehicleKind::Train && state.vehicles[i].is_consist_head() && just_arrived
        {
            // `Train::BeginLoading`: OpenTTD dispara CB140 justo después de
            // abrir la carga de la llegada, con alcance TA_PLATFORM.
            super::trigger_station_platform_animation(
                state,
                state.vehicles[i].pos,
                crate::StationAnimationTrigger::VehicleArrives,
            );
        }
        if matches!(
            vehicle_kind,
            VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
        ) && state.vehicles[i].pos != prev_pos
            && state.map.get_kind(state.vehicles[i].pos) == Some(crate::TileKind::RoadDepot)
            && matches!(
                state.vehicles[i].road_depot_phase,
                crate::vehicle::RoadDepotPhase::None
            )
        {
            let mouth =
                crate::depot::road_depot_mouth_dir(&state.map, state.vehicles[i].pos).unwrap_or(0);
            let direction = crate::road_movement::road_depot_entry_direction(mouth);
            state.vehicles[i].road_depot_phase = crate::vehicle::RoadDepotPhase::Entering {
                direction,
                progress: 0,
            };
            state.vehicles[i].cur_speed = 0;
        }
        if vehicle_kind == VehicleKind::Train {
            // Escenarios/tests que crean `Vehicle::new(Train)` directamente
            // todavía no tienen sus cachés de potencia/peso. Una vez armadas,
            // el hot path sólo propaga poses de los seguidores.
            if state.vehicles[i].cached_weight_t == 0 {
                // La reconstrucción también ocurre al recuperar saves y en
                // fixtures que crean la unidad directamente. Debe resolver
                // el motor del catálogo activo para no perder los callbacks
                // CB36 (peso, potencia, capacidad y velocidad) en el primer
                // tick de movimiento.
                crate::train_consist::consist_changed_with_map_and_catalog_and_cargo_with_freight_multiplier_and_wagon_speed_limits(
                    &mut state.vehicles,
                    vehicle_id,
                    Some(&state.map),
                    &state.engine_catalog,
                    &state.cargo_spec_catalog,
                    state.freight_trains,
                    state.construction.wagon_speed_limits,
                );
            } else {
                crate::train_consist::propagate_consist_unit_poses_with_map_indexed(
                    &mut state.vehicles,
                    &state.runtime.fleet_index,
                    vehicle_id,
                    Some(&state.map),
                );
            }
            // La propagación puede desplazar vagones a otra tesela; la
            // siguiente comprobación vial debe ver su posición actual.
            for (slot, previous) in train_previous_positions {
                train_crashes.update_vehicle(&state.vehicles, slot, previous);
            }
        }
        if state.vehicles[i].pos != prev_pos && vehicle_kind == VehicleKind::Train {
            super::routing::enqueue_signal_glob_flush(state, prev_pos);
            let pos = state.vehicles[i].pos;
            super::routing::enqueue_signal_glob_flush(state, pos);
        }
        if vehicle_running {
            if prev_speed == 0 && state.vehicles[i].cur_speed > 0 {
                state
                    .runtime
                    .pending_sim_events
                    .push(crate::sim_events::SimEvent::VehicleDepart {
                        vehicle_id,
                        at: state.vehicles[i].pos,
                        kind: vehicle_kind,
                    });
            }
            if vehicle_kind == VehicleKind::Train
                && state.vehicles[i].pos != prev_pos
                && let Some(tile) = state.map.get(state.vehicles[i].pos)
                && crate::map::is_road_level_crossing(tile.mapt, tile.m5, tile.kind)
            {
                state
                    .runtime
                    .pending_sim_events
                    .push(crate::sim_events::SimEvent::LevelCrossing {
                        at: state.vehicles[i].pos,
                    });
            }
        }
        update_vehicle_running_sounds(state, i, tick);
        if had_force && vehicle_kind == VehicleKind::Train {
            state.vehicles[i].force_proceed = false;
        }
    }
}

/// Detecta el borde exterior→interior de una boca de túnel para la cabeza de
/// un consist. Mantenerlo separado del hot path permite cubrir la regla sin
/// depender de la geometría sub-tesela del renderer.
#[must_use]
fn vehicle_entered_train_tunnel(
    state: &GameState,
    vehicle_idx: usize,
    prev_pos: crate::TileCoord,
) -> bool {
    let vehicle = &state.vehicles[vehicle_idx];
    vehicle.kind == VehicleKind::Train
        && vehicle.is_consist_head()
        && vehicle.pos != prev_pos
        && state.map.get_kind(vehicle.pos) == Some(crate::TileKind::RailTunnel)
        && state.map.get_kind(prev_pos) != Some(crate::TileKind::RailTunnel)
}

/// Propaga la pose de la cabeza a las unidades road creadas por CB16.
///
/// `OpenTTD` sólo ejecuta el controlador vial para la primera unidad de una
/// cadena articulada. Las demás conservan estado de depósito/carril y se
/// colocan detrás según la longitud de cada eslabón; si se procesaran como
/// vehículos independientes avanzarían por la misma ruta y bloquearían al
/// frente.
fn sync_road_articulated_parts(
    state: &mut GameState,
    head_idx: usize,
) -> Vec<(usize, crate::TileCoord)> {
    let Some(head) = state
        .vehicles
        .get(head_idx)
        .filter(|v| {
            matches!(
                v.kind,
                VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
            ) && v.is_consist_head()
        })
        .cloned()
    else {
        return Vec::new();
    };
    // The tick already prepared this topology. Ordinary road vehicles have
    // no followers and must not rebuild the whole fleet to discover that.
    if head.next_unit.is_none() {
        return Vec::new();
    }
    let ids = if state.runtime.fleet_index.slot(head.id).is_some() {
        state.runtime.fleet_index.consist(head.id).to_vec()
    } else {
        crate::train_consist::consist_unit_ids(&state.vehicles, head.id)
    };
    if ids.len() < 2 {
        return Vec::new();
    }

    let depot_phase = head.road_depot_phase;
    let in_depot = !matches!(depot_phase, crate::vehicle::RoadDepotPhase::None)
        || head.road_state == crate::road_movement::RVSB_IN_DEPOT;
    let head_pose = crate::road_movement::VehiclePose::from_vehicle(&head);
    let mut previous_length = u16::from(head.unit_length.max(1));
    let mut back_fractions = 0_u16;
    let mut changed = Vec::with_capacity(ids.len().saturating_sub(1));

    for unit_id in ids.into_iter().skip(1) {
        let Some(slot) = state.vehicles.iter().position(|v| v.id == unit_id) else {
            continue;
        };
        let unit_length = u16::from(state.vehicles[slot].unit_length.max(1));
        // `unit_length` is measured in sixteenths of a tile. The centers of
        // adjacent units are separated by half the sum of their lengths.
        back_fractions =
            back_fractions.saturating_add(previous_length.saturating_add(unit_length).div_ceil(2));
        let previous_pos = state.vehicles[slot].pos;
        if in_depot {
            let unit = &mut state.vehicles[slot];
            unit.pos = head.pos;
            unit.origin = head.origin;
            unit.dest = head.dest;
            unit.progress = head.progress;
            unit.frame = head.frame;
            unit.direction = head.direction;
            unit.road_state = crate::road_movement::RVSB_IN_DEPOT;
            unit.road_depot_phase = depot_phase;
            unit.running = head.running;
            unit.cur_speed = head.cur_speed;
            unit.subspeed = head.subspeed;
            unit.path.clone_from(&head.path);
            unit.depart_turn = head.depart_turn;
            unit.depot_leave_cleared = head.depot_leave_cleared;
            unit.z_pos = head.z_pos;
        } else {
            // Convert sixteenths of a tile to the 0..=255 road progress scale.
            // Keep the full distance: a long articulated vehicle can span
            // several tiles and the head's persisted history resolves each
            // predecessor instead of clamping every trailer to one tile.
            let back_progress = back_fractions.saturating_mul(255).div_ceil(16);
            let pose = crate::road_movement::retreat_vehicle_pose_distance(
                &head,
                head_pose,
                back_progress,
            );
            let unit = &mut state.vehicles[slot];
            unit.pos = pose.pos;
            unit.origin = head.origin;
            unit.dest = head.dest;
            unit.progress = pose.progress;
            unit.frame = head.frame;
            unit.direction = head.direction;
            unit.road_state = head.road_state;
            unit.road_depot_phase = crate::vehicle::RoadDepotPhase::None;
            unit.running = head.running;
            unit.cur_speed = head.cur_speed;
            unit.subspeed = head.subspeed;
            unit.path.clone_from(&head.path);
            unit.depart_turn = head.depart_turn;
            unit.depot_leave_cleared = head.depot_leave_cleared;
            unit.z_pos = head.z_pos;
        }
        changed.push((slot, previous_pos));
        previous_length = unit_length;
    }
    changed
}

/// Cruce de la boca de un depósito road. El vehículo queda oculto mientras
/// está dentro y aparece recién al iniciar el frame de salida.
#[allow(clippy::too_many_lines)] // Keep the serialized and native depot phases together.
fn tick_road_depot_movement(state: &mut GameState, i: usize) -> bool {
    use crate::VehicleKind;
    use crate::road_movement::{
        ROAD_DEPOT_EXIT_START, ROAD_DEPOT_PROGRESS_STEP, road_depot_exit_direction,
    };
    use crate::vehicle::RoadDepotPhase;

    if !matches!(
        state.vehicles[i].kind,
        VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
    ) {
        return false;
    }
    let phase = state.vehicles[i].road_depot_phase;
    let depot = state.vehicles[i].pos;
    match phase {
        RoadDepotPhase::None => false,
        RoadDepotPhase::Entering {
            direction,
            progress,
        } => {
            let next = progress.saturating_add(ROAD_DEPOT_PROGRESS_STEP);
            if next >= crate::road_movement::ROAD_DEPOT_ENTRY_STOP {
                state.vehicles[i].road_depot_phase = RoadDepotPhase::InDepot;
                state.vehicles[i].progress = 0;
                state.vehicles[i].cur_speed = 0;
                state.vehicles[i].running = false;
                let vehicle_id = state.vehicles[i].id;
                trigger_vehicle_depot_randomisation(state, vehicle_id);
            } else {
                state.vehicles[i].road_depot_phase = RoadDepotPhase::Entering {
                    direction,
                    progress: next,
                };
                state.vehicles[i].progress = next;
            }
            true
        }
        RoadDepotPhase::InDepot => {
            if !state.vehicles[i].running {
                return true;
            }
            if crate::depot_leave::vehicle_waiting_for_unbunching(&state.vehicles[i]) {
                return true;
            }
            let Some(exit) = crate::depot::road_depot_entrance_tile(&state.map, depot) else {
                return true;
            };
            let blocked = state.vehicles.iter().enumerate().any(|(other_i, other)| {
                other_i != i
                    && matches!(
                        other.kind,
                        VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
                    )
                    && other.pos == exit
                    && !matches!(other.road_depot_phase, RoadDepotPhase::InDepot)
            });
            if blocked {
                state.vehicles[i].cur_speed = 0;
                return true;
            }
            let Some(mouth) = crate::depot::road_depot_mouth_dir(&state.map, depot) else {
                return true;
            };
            let direction = road_depot_exit_direction(mouth);
            if state.vehicles[i].road_state == crate::road_movement::RVSB_IN_DEPOT {
                // RoadVehLeaveDepot starts at native frame 6, then returns
                // to the ordinary movement table and acceleration controller.
                let drive_on_right = state.construction.road_drive_on_right();
                let v = &mut state.vehicles[i];
                v.service_at_depot_with_catalog(&state.engine_catalog);
                v.road_depot_phase = RoadDepotPhase::None;
                v.road_state = crate::road_movement::trackdir_from_direction(direction);
                v.direction = direction;
                v.frame = crate::road_movement::rvsb::RVC_DEPOT_START_FRAME;
                crate::road_movement::controller::sync_road_position_from_table(v, drive_on_right);
                v.path.clear();
                crate::depot_leave::leave_unbunching_depot(&mut state.vehicles, i);
                return true;
            }
            state.vehicles[i].direction = direction;
            state.vehicles[i].progress = ROAD_DEPOT_EXIT_START;
            state.vehicles[i].road_depot_phase = RoadDepotPhase::Exiting {
                direction,
                progress: ROAD_DEPOT_EXIT_START,
            };
            true
        }
        RoadDepotPhase::Exiting {
            direction,
            progress,
        } => {
            let next = progress.saturating_add(ROAD_DEPOT_PROGRESS_STEP);
            state.vehicles[i].progress = next;
            if next == u8::MAX {
                if let Some(exit) = crate::depot::road_depot_entrance_tile(&state.map, depot) {
                    state.vehicles[i].pos = exit;
                    state.vehicles[i].origin = exit;
                }
                state.vehicles[i].road_depot_phase = RoadDepotPhase::None;
                state.vehicles[i].progress = 0;
            } else {
                state.vehicles[i].road_depot_phase = RoadDepotPhase::Exiting {
                    direction,
                    progress: next,
                };
            }
            true
        }
    }
}

/// SFX de motor en marcha (`vehicle.cpp` `motion_counter` / `VSE_RUNNING*`).
fn update_vehicle_running_sounds(state: &mut GameState, i: usize, tick: u64) {
    use crate::sim_events::VehicleRunningPhase;

    let vehicle = &state.vehicles[i];
    if vehicle.is_wagon_unit() {
        return;
    }
    if !vehicle.running && vehicle.cur_speed == 0 {
        return;
    }
    if vehicle_is_in_depot(state, i) {
        return;
    }

    let speed = vehicle.cur_speed;
    let kind = vehicle.kind;
    let vehicle_id = vehicle.id;
    let at = vehicle.pos;
    let running_flag = vehicle.running;

    if speed > 0 {
        let mc = state.vehicles[i]
            .motion_counter
            .wrapping_add(u32::from(speed));
        state.vehicles[i].motion_counter = mc;
        if (mc & 0xFF) < u32::from(speed) {
            state
                .runtime
                .pending_sim_events
                .push(crate::sim_events::SimEvent::VehicleRunning {
                    vehicle_id,
                    at,
                    kind,
                    phase: VehicleRunningPhase::Running,
                });
        }
    }

    if tick.is_multiple_of(16) {
        let moving = speed > 0 && running_flag;
        state
            .runtime
            .pending_sim_events
            .push(crate::sim_events::SimEvent::VehicleRunning {
                vehicle_id,
                at,
                kind,
                phase: if moving {
                    VehicleRunningPhase::Running16
                } else {
                    VehicleRunningPhase::Stopped16
                },
            });
    }
}

/// Techos Action0 `0x14` (railtypes / roadtypes) → `cached_max_track_speed`.
fn refresh_vehicle_track_speed_cap(state: &mut GameState, vehicle_idx: usize, kind: VehicleKind) {
    if kind == VehicleKind::Train {
        let caps = state.runtime.rail_type_max_speed;
        state.vehicles[vehicle_idx].refresh_cached_max_track_speed(&state.map, caps);
        return;
    }
    if matches!(
        kind,
        VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
    ) {
        let pos = state.vehicles[vehicle_idx].pos;
        let cap = state
            .map
            .get(pos)
            .map(|tile| crate::road_type::road_type_from_tile(&tile))
            .and_then(|id| {
                state
                    .road_type_catalog
                    .iter()
                    .find(|d| d.id == id)
                    .map(|d| d.max_speed)
            })
            .unwrap_or(0);
        state.vehicles[vehicle_idx].cached_max_track_speed = cap;
    }
}

/// Tras un reverse por head-on, cambia el destino a otro andén de la misma estación
/// si hay ruta, para no volver a encararse en la misma vía.
fn reroute_head_on_to_alt_platform(state: &mut GameState, vehicle_idx: usize) {
    let Some(crate::vehicle::VehicleOrder::Station { station, .. }) =
        state.vehicles[vehicle_idx].current_order_ref().copied()
    else {
        return;
    };
    let from = state.vehicles[vehicle_idx].pos;
    let current_dest = state.vehicles[vehicle_idx].dest;
    let engine_id = state.vehicles[vehicle_idx].engine_id;
    let wormholes = crate::pathfinder::TunnelWormholes::from_jgr_records(
        &state.map,
        &state.jgr_tunnels_from_footer,
    );
    let wh = if wormholes.is_empty() {
        None
    } else {
        Some(&wormholes)
    };
    let candidates = crate::station::rail_station_stop_candidates(&state.map, station, from);
    for alt in candidates {
        if alt == current_dest {
            continue;
        }
        if let Some(path) = crate::pathfinder::find_rail_path_for_engine_with_catalog(
            &state.map,
            from,
            alt,
            wh,
            engine_id,
            &state.engine_catalog,
        ) {
            state.vehicles[vehicle_idx].dest = alt;
            state.vehicles[vehicle_idx].path = path.into_iter().collect();
            state.vehicles[vehicle_idx].no_network_route_to_order = false;
            return;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{
        handle_vehicle_breakdown, move_vehicles, record_vehicle_running_tick,
        sync_road_articulated_parts, tick_aircraft_phases, tick_aircraft_phases_impl,
        tick_road_depot_movement, trigger_depot_on_entry, update_vehicle_running_sounds,
        vehicle_entered_train_tunnel,
    };
    use crate::engine::engines_table;
    use crate::newgrf_sprites::{Action2RandomEntry, TrainSpriteAssign, TrainSpriteGraphics};
    use crate::{GameState, TileCoord, TileKind, Vehicle, VehicleKind};
    use std::collections::VecDeque;

    #[test]
    fn native_road_depot_exit_waits_and_uses_frame_six() {
        let depot = TileCoord::new(3, 3);
        let mut state = GameState::new(8, 8);
        state.map.set_kind(depot, TileKind::RoadDepot).unwrap();
        let exit = crate::depot::road_depot_entrance_tile(&state.map, depot).unwrap();
        state.map.set_kind(exit, TileKind::Road).unwrap();
        let mut truck = Vehicle::new(314, VehicleKind::Truck, depot, TileCoord::new(6, 3));
        truck.running = true;
        truck.road_pos_valid = true;
        truck.road_state = crate::road_movement::RVSB_IN_DEPOT;
        truck.road_depot_phase = crate::vehicle::RoadDepotPhase::InDepot;
        truck.shared_order_id = Some(7);
        truck.orders = vec![
            crate::VehicleOrder::Depot {
                depot,
                stop: false,
                unbunch: true,
                wait_ticks: 0,
                travel_ticks: 0,
                refit_cargo: None,
            },
            crate::VehicleOrder::station(TileCoord::new(6, 3)),
        ];
        truck.current_order = 1;
        truck.sim_tick = 9;
        truck.depot_unbunching_next_departure = 10;
        truck.service_generation = 1;
        state.vehicles.push(truck);
        assert!(tick_road_depot_movement(&mut state, 0));
        assert_eq!(
            state.vehicles[0].road_state,
            crate::road_movement::RVSB_IN_DEPOT
        );
        state.vehicles[0].sim_tick = 10;
        state
            .vehicles
            .push(Vehicle::new(1, VehicleKind::Bus, exit, exit));
        assert!(tick_road_depot_movement(&mut state, 0));
        assert_eq!(
            state.vehicles[0].service_generation, 1,
            "traffic still blocks release"
        );
        state.vehicles.pop();
        let orders = state.vehicles[0].orders.clone();
        assert!(tick_road_depot_movement(&mut state, 0));
        let v = &state.vehicles[0];
        assert_eq!(v.road_depot_phase, crate::vehicle::RoadDepotPhase::None);
        assert_eq!(v.frame, 6);
        assert_eq!(v.service_generation, 2);
        assert_eq!(v.current_order, 1);
        assert_eq!(v.orders, orders);
        let lookup = v.road_state
            | if state.construction.road_drive_on_right() {
                0x10
            } else {
                0
            };
        let entry = crate::road_movement::road_drive_entry(lookup, 6).unwrap();
        assert_eq!(
            (v.road_x, v.road_y),
            (
                depot.x * 16 + i32::from(entry.x),
                depot.y * 16 + i32::from(entry.y)
            )
        );
        assert_eq!(v.depot_unbunching_last_departure, 10);
    }

    fn assert_aircraft_phase_state(actual: &GameState, expected: &GameState) {
        assert_eq!(actual.map.tiles(), expected.map.tiles());
        assert_eq!(
            format!("{:?}", actual.vehicles),
            format!("{:?}", expected.vehicles)
        );
        assert_eq!(
            serde_json::to_value(&actual.stations).unwrap(),
            serde_json::to_value(&expected.stations).unwrap()
        );
        assert_eq!(actual.random, expected.random);
        assert_eq!(
            actual.runtime.pending_sim_events.iter().collect::<Vec<_>>(),
            expected
                .runtime
                .pending_sim_events
                .iter()
                .collect::<Vec<_>>()
        );
        assert_eq!(
            format!("{:?}", actual.runtime.pending_newgrf_sounds),
            format!("{:?}", expected.runtime.pending_newgrf_sounds)
        );
        assert_eq!(
            actual.runtime.landscape_tile_dirty,
            expected.runtime.landscape_tile_dirty
        );
        assert_eq!(
            serde_json::to_value(&actual.news).unwrap(),
            serde_json::to_value(&expected.news).unwrap()
        );
    }

    fn add_non_aircraft(state: &mut GameState, pos: TileCoord) {
        for (offset, kind) in [
            VehicleKind::Train,
            VehicleKind::Bus,
            VehicleKind::Truck,
            VehicleKind::Tram,
            VehicleKind::Ship,
        ]
        .into_iter()
        .enumerate()
        {
            let mut vehicle = Vehicle::new(u32::try_from(offset).unwrap() + 100, kind, pos, pos);
            vehicle.aircraft_phase = crate::vehicle::AircraftPhase::Landing;
            vehicle.airport_fta_active = true;
            vehicle.airport_pos = 11;
            vehicle.running = true;
            state.vehicles.push(vehicle);
        }
    }

    #[test]
    fn aircraft_only_dispatch_preserves_mixed_fleets() {
        let mut landings = 0;
        let helicopter = engines_table()
            .iter()
            .find(|engine| crate::engine::aircraft_is_helicopter_def(engine))
            .unwrap()
            .id;
        for running in [false, true] {
            for speed in [1, 4] {
                let mut state = GameState::new(12, 12);
                let hangar = TileCoord::new(3, 3);
                state.map.set_kind(hangar, TileKind::Airport).unwrap();
                let mut tile = state.map.get(hangar).unwrap();
                tile.m5 = crate::airport::AirportPiece::Hangar as u8;
                state.map.set_tile(hangar, tile).unwrap();
                state.construction.plane_speed = speed;
                for (id, phase, engine) in [
                    (
                        1,
                        crate::vehicle::AircraftPhase::Flying,
                        crate::engine::ENGINE_AIRCRAFT_DAKOTA,
                    ),
                    (2, crate::vehicle::AircraftPhase::Takeoff, helicopter),
                    (
                        3,
                        crate::vehicle::AircraftPhase::Landing,
                        crate::engine::ENGINE_AIRCRAFT_FOKKER,
                    ),
                ] {
                    let mut vehicle = Vehicle::new(id, VehicleKind::Aircraft, hangar, hangar);
                    vehicle.engine_id = Some(engine);
                    vehicle.running = running;
                    vehicle.aircraft_phase = phase;
                    vehicle.aircraft_phase_ticks = 1;
                    vehicle.progress = 255;
                    state.vehicles.push(vehicle);
                }
                // Aircraft followers remain eligible; only the vehicle kind
                // is filtered, not consist status or whether it is stopped.
                state.vehicles[2].prev_unit = Some(1);
                add_non_aircraft(&mut state, hangar);
                let mut expected = state.clone();
                for _ in 0..40 {
                    tick_aircraft_phases_impl(&mut expected, false);
                    tick_aircraft_phases(&mut state);
                    assert_aircraft_phase_state(&state, &expected);
                    landings += state
                        .runtime
                        .pending_sim_events
                        .iter()
                        .filter(|event| {
                            matches!(event, crate::sim_events::SimEvent::AircraftLanding { .. })
                        })
                        .count();
                    state.runtime.pending_sim_events.drain();
                    expected.runtime.pending_sim_events.drain();
                }
            }
        }
        assert!(landings > 0);
    }

    fn brake_phase_fixture(running: bool, speed: u8, no_crash: bool, duplicate: bool) -> GameState {
        let mut state = GameState::new(24, 24);
        crate::apply_command(
            &mut state,
            &crate::Command::PlaceAirportArea {
                origin: TileCoord::new(2, 2),
                axis_y: false,
                spec: crate::AirportSpecId::Small,
            },
        )
        .unwrap();
        state.runtime.pending_sim_events.drain();
        let hangar = state.stations[0].pos;
        let mut aircraft = Vehicle::new(1, VehicleKind::Aircraft, hangar, hangar);
        aircraft.engine_id = Some(crate::engine::ENGINE_AIRCRAFT_FOKKER);
        aircraft.running = running;
        aircraft.aircraft_phase = crate::vehicle::AircraftPhase::Landing;
        aircraft.airport_fta_active = true;
        aircraft.airport_fta_station = Some(hangar);
        aircraft.airport_pos = 11;
        aircraft.airport_prev_pos = 10;
        aircraft.airport_heading = crate::airport_fta::AirportHeading::Landing;
        aircraft.airport_waypoint_reached = true;
        state.vehicles.push(aircraft);
        add_non_aircraft(&mut state, hangar);
        if duplicate {
            state.vehicles[1].id = 1;
        }
        state.cheats.enabled = no_crash;
        state.cheats.no_jetcrash = no_crash;
        state.construction.plane_speed = speed;
        state
    }

    #[test]
    fn aircraft_dispatch_preserves_brake_rng_crashes_and_duplicate_aliases() {
        let seed = (0..10_000)
            .find(|&seed| {
                let mut rng = crate::cargodist::parity::rng::Randomizer::new(seed);
                crate::aircraft_crash::should_crash_short_strip_jet(
                    true,
                    true,
                    false,
                    crate::aircraft_crash::roll_crash_die(&mut rng),
                )
            })
            .unwrap();
        let mut crashes = 0;
        let mut rolls = 0;
        for running in [false, true] {
            for speed in [1, 4] {
                for no_crash in [false, true] {
                    for duplicate in [false, true] {
                        let mut state = brake_phase_fixture(running, speed, no_crash, duplicate);
                        state.random.set_seed(seed);
                        let initial_rng = state.random;
                        let mut expected = state.clone();
                        tick_aircraft_phases_impl(&mut expected, false);
                        tick_aircraft_phases(&mut state);
                        assert_aircraft_phase_state(&state, &expected);
                        crashes += state
                            .runtime
                            .pending_sim_events
                            .iter()
                            .filter(|event| {
                                matches!(event, crate::sim_events::SimEvent::AircraftCrash { .. })
                            })
                            .count();
                        rolls += usize::from(state.random != initial_rng);
                        if running && no_crash && duplicate {
                            let mut two_rolls = initial_rng;
                            let _ = crate::aircraft_crash::roll_crash_die(&mut two_rolls);
                            let _ = crate::aircraft_crash::roll_crash_die(&mut two_rolls);
                            assert_eq!(state.random, two_rolls);
                        }
                    }
                }
            }
        }
        assert!(crashes > 0);
        assert!(rolls > 0);
    }

    fn depot_random_runtime() -> TrainSpriteGraphics {
        let mut gfx = TrainSpriteGraphics::default();
        gfx.assigns.push(TrainSpriteAssign {
            local_id: 0,
            set_id: 2,
        });
        gfx.action2_random.insert(
            2,
            Action2RandomEntry {
                typ: 0x80,
                consist_count: 0,
                triggers: crate::vehicle::VehicleRandomTrigger::Depot.mask(),
                randbit: 0,
                sets: vec![0x8000, 0x8001],
            },
        );
        gfx
    }

    #[test]
    fn tunnel_sound_edge_only_fires_on_outside_to_inside_transition() {
        let mut state = GameState::new(4, 4);
        let outside = TileCoord::new(0, 1);
        let entrance = TileCoord::new(1, 1);
        assert!(state.map.set_kind(entrance, TileKind::RailTunnel).is_ok());
        state
            .vehicles
            .push(Vehicle::new(1, VehicleKind::Train, entrance, entrance));

        assert!(vehicle_entered_train_tunnel(&state, 0, outside));
        assert!(!vehicle_entered_train_tunnel(&state, 0, entrance));
    }

    #[test]
    fn ship_running_sound_uses_depot_state_during_exit() {
        let mut state = GameState::new(8, 8);
        let depot = TileCoord::new(3, 3);
        state.map.set_kind(depot, TileKind::ShipDepot).unwrap();
        let mut ship = Vehicle::new(1, VehicleKind::Ship, depot, depot);
        ship.running = true;
        ship.cur_speed = 64;
        ship.ship_state = crate::ship_movement::SHIP_STATE_DEPOT;
        state.vehicles.push(ship);

        update_vehicle_running_sounds(&mut state, 0, 16);
        assert!(state.runtime.pending_sim_events.is_empty());

        state.vehicles[0].ship_state = crate::ship_movement::SHIP_STATE_TRACK_X;
        update_vehicle_running_sounds(&mut state, 0, 16);
        assert_eq!(state.runtime.pending_sim_events.iter().count(), 1);
        assert!(matches!(
            state.runtime.pending_sim_events.iter().next(),
            Some(crate::sim_events::SimEvent::VehicleRunning {
                phase: crate::sim_events::VehicleRunningPhase::Running16,
                ..
            })
        ));
    }

    #[test]
    fn movement_advances_native_tick_counter_for_every_vehicle_unit() {
        let mut state = GameState::new(8, 8);
        let pos = TileCoord::new(2, 2);
        let mut head = Vehicle::new(1, VehicleKind::Train, pos, pos);
        head.running = false;
        head.newgrf_tick_counter = 254;
        let mut wagon = Vehicle::new(2, VehicleKind::Train, pos, pos);
        wagon.running = false;
        wagon.prev_unit = Some(head.id);
        wagon.newgrf_tick_counter = u8::MAX;
        head.next_unit = Some(wagon.id);
        state.vehicles.extend([head, wagon]);

        move_vehicles(&mut state);

        assert_eq!(state.vehicles[0].newgrf_tick_counter, u8::MAX);
        assert_eq!(state.vehicles[1].newgrf_tick_counter, 0);
    }

    #[test]
    fn movement_accumulates_running_ticks_only_on_native_controllers() {
        let mut state = GameState::new(8, 8);
        let pos = TileCoord::new(2, 2);
        let mut head = Vehicle::new(1, VehicleKind::Train, pos, pos);
        head.running = true;
        let mut wagon = Vehicle::new(2, VehicleKind::Train, pos, pos);
        wagon.running = true;
        wagon.prev_unit = Some(head.id);
        head.next_unit = Some(wagon.id);
        state.vehicles.extend([head, wagon]);

        move_vehicles(&mut state);

        assert_eq!(state.vehicles[0].running_ticks, 1);
        assert_eq!(state.vehicles[1].running_ticks, 0);
    }

    #[test]
    fn running_tick_counter_counts_stopped_train_with_residual_speed() {
        let mut vehicle = Vehicle::new(
            1,
            VehicleKind::Train,
            TileCoord::new(0, 0),
            TileCoord::new(1, 0),
        );
        vehicle.running = false;
        vehicle.cur_speed = 1;

        record_vehicle_running_tick(&mut vehicle, &[]);

        assert_eq!(vehicle.running_ticks, 1);
    }

    #[test]
    fn train_breakdown_counter_uses_both_native_loco_handlers() {
        let pos = TileCoord::new(2, 2);
        let mut train = Vehicle::new(1, VehicleKind::Train, pos, pos);
        train.breakdown_ctr = 6;

        assert!(!handle_vehicle_breakdown(&mut train, 0));
        assert_eq!(train.breakdown_ctr, 4);
    }

    #[test]
    fn train_breakdown_expiry_allows_second_loco_handler_to_run() {
        let pos = TileCoord::new(2, 2);
        let mut train = Vehicle::new(1, VehicleKind::Train, pos, pos);
        train.breakdown_ctr = 1;
        train.breakdown_delay = 1;
        train.newgrf_tick_counter = 4;

        assert!(!handle_vehicle_breakdown(&mut train, 0));
        assert_eq!(train.breakdown_ctr, 0);
        assert_eq!(train.breakdown_delay, 0);
    }

    #[test]
    fn ship_breakdown_tick_still_advances_controller_counter() {
        let pos = TileCoord::new(2, 2);
        let mut ship = Vehicle::new(1, VehicleKind::Ship, pos, pos);
        ship.running = true;
        ship.breakdown_ctr = 1;
        ship.breakdown_delay = 157;
        ship.ship_tick_counter = 8;
        ship.newgrf_tick_counter = 1;

        let mut state = GameState::new(8, 8);
        state.vehicles.push(ship);
        move_vehicles(&mut state);

        assert_eq!(state.vehicles[0].ship_tick_counter, 9);
        assert_eq!(state.vehicles[0].cur_speed, 0);
        assert_eq!(state.vehicles[0].breakdown_ctr, 1);
    }

    #[test]
    fn depot_random_trigger_is_edge_triggered_for_rail_and_road() {
        let mut state = GameState::new(8, 8);
        let depot = TileCoord::new(2, 2);
        state.map.set_kind(depot, TileKind::RailDepot).unwrap();
        let mut engine = engines_table()
            .iter()
            .find(|engine| engine.kind == VehicleKind::Train && engine.power_hp > 0)
            .cloned()
            .unwrap();
        engine.id = 64_999;
        engine.newgrf_grfid = 0x4445_504F;
        engine.newgrf_local_id = 0;
        engine.newgrf_runtime = Some(Box::new(depot_random_runtime()));
        state.engine_catalog.push(engine.clone());
        let mut train = Vehicle::new(90, VehicleKind::Train, depot, depot);
        train.engine_id = Some(engine.id);
        state.vehicles.push(train);

        trigger_depot_on_entry(&mut state, 0, false);
        assert_eq!(state.vehicles[0].newgrf_waiting_random_triggers, 0);
        let random_after_entry = state.vehicles[0].newgrf_random_bits;
        trigger_depot_on_entry(&mut state, 0, true);
        assert_eq!(state.vehicles[0].newgrf_waiting_random_triggers, 0);
        assert_eq!(state.vehicles[0].newgrf_random_bits, random_after_entry);

        let road_depot = TileCoord::new(4, 4);
        state.map.set_kind(road_depot, TileKind::RoadDepot).unwrap();
        let mut road_engine = engines_table()
            .iter()
            .find(|engine| {
                matches!(
                    engine.kind,
                    VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
                )
            })
            .cloned()
            .unwrap();
        road_engine.id = 65_000;
        road_engine.newgrf_grfid = 0x4445_504F;
        road_engine.newgrf_local_id = 0;
        road_engine.newgrf_runtime = Some(Box::new(depot_random_runtime()));
        state.engine_catalog.push(road_engine.clone());
        let mut bus = Vehicle::new(91, road_engine.kind, road_depot, road_depot);
        bus.engine_id = Some(road_engine.id);
        bus.road_depot_phase = crate::vehicle::RoadDepotPhase::Entering {
            direction: 0,
            progress: crate::road_movement::ROAD_DEPOT_ENTRY_STOP
                .saturating_sub(crate::road_movement::ROAD_DEPOT_PROGRESS_STEP),
        };
        state.vehicles.push(bus);
        assert!(tick_road_depot_movement(&mut state, 1));
        assert_eq!(
            state.vehicles[1].road_depot_phase,
            crate::vehicle::RoadDepotPhase::InDepot
        );
        assert_eq!(state.vehicles[1].newgrf_waiting_random_triggers, 0);
    }

    #[test]
    fn road_articulated_parts_follow_head_without_becoming_heads() {
        let mut state = GameState::new(8, 8);
        let pos = TileCoord::new(2, 2);
        let dest = TileCoord::new(5, 2);
        let mut head = Vehicle::new(1, VehicleKind::Bus, pos, dest);
        head.running = true;
        head.progress = 128;
        head.frame = 4;
        head.path = VecDeque::from([TileCoord::new(3, 2), TileCoord::new(4, 2), dest]);
        let mut part = Vehicle::new(2, VehicleKind::Bus, pos, dest);
        part.running = false;
        part.newgrf_articulated = true;
        part.prev_unit = Some(head.id);
        head.next_unit = Some(part.id);
        state.vehicles.extend([head, part]);

        let changed = sync_road_articulated_parts(&mut state, 0);

        assert_eq!(changed, vec![(1, pos)]);
        assert!(state.vehicles[1].is_articulated_unit());
        assert!(!state.vehicles[1].is_consist_head());
        assert_eq!(state.vehicles[1].running, state.vehicles[0].running);
        assert_eq!(state.vehicles[1].frame, state.vehicles[0].frame);
        assert!(state.vehicles[1].progress < state.vehicles[0].progress);
    }

    #[test]
    fn road_articulated_parts_stay_hidden_inside_depot() {
        let mut state = GameState::new(8, 8);
        let depot = TileCoord::new(2, 2);
        state.map.set_kind(depot, TileKind::RoadDepot).unwrap();
        let mut head = Vehicle::new(1, VehicleKind::Bus, depot, depot);
        head.running = true;
        head.road_depot_phase = crate::vehicle::RoadDepotPhase::InDepot;
        head.road_state = crate::road_movement::RVSB_IN_DEPOT;
        let mut part = Vehicle::new(2, VehicleKind::Bus, depot, depot);
        part.newgrf_articulated = true;
        part.prev_unit = Some(head.id);
        head.next_unit = Some(part.id);
        state.vehicles.extend([head, part]);

        sync_road_articulated_parts(&mut state, 0);

        assert_eq!(state.vehicles[1].pos, depot);
        assert_eq!(
            state.vehicles[1].road_depot_phase,
            crate::vehicle::RoadDepotPhase::InDepot
        );
        assert_eq!(
            state.vehicles[1].road_state,
            crate::road_movement::RVSB_IN_DEPOT
        );
    }

    #[test]
    fn road_articulated_long_chain_uses_history_beyond_one_tile() {
        let mut state = GameState::new(12, 8);
        let pos = TileCoord::new(4, 2);
        let dest = TileCoord::new(8, 2);
        let mut head = Vehicle::new(1, VehicleKind::Bus, pos, dest);
        head.progress = 128;
        head.path = VecDeque::from([TileCoord::new(5, 2)]);
        head.road_tile_history = VecDeque::from([
            TileCoord::new(3, 2),
            TileCoord::new(2, 2),
            TileCoord::new(1, 2),
        ]);

        let mut units = Vec::new();
        for id in 2..=5 {
            let mut unit = Vehicle::new(id, VehicleKind::Bus, pos, dest);
            unit.running = false;
            unit.newgrf_articulated = true;
            unit.prev_unit = Some(id - 1);
            units.push(unit);
        }
        head.next_unit = Some(2);
        units[0].next_unit = Some(3);
        units[1].next_unit = Some(4);
        units[2].next_unit = Some(5);
        state.vehicles.push(head);
        state.vehicles.extend(units);

        sync_road_articulated_parts(&mut state, 0);

        assert_eq!(state.vehicles[1].pos, pos);
        assert_eq!(state.vehicles[1].progress, 0);
        assert_eq!(state.vehicles[2].pos, TileCoord::new(3, 2));
        assert_eq!(state.vehicles[2].progress, 128);
        assert_eq!(state.vehicles[3].pos, TileCoord::new(3, 2));
        assert_eq!(state.vehicles[3].progress, 0);
        assert_eq!(state.vehicles[4].pos, TileCoord::new(2, 2));
        assert_eq!(state.vehicles[4].progress, 128);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod reversal_traces {
    use super::{GameState, run_train_pass};
    use crate::{TileCoord, TileKind, train_consist};
    use std::fmt::Write;

    fn state_from(raw: &[u8]) -> GameState {
        let mut state = GameState::from_sav_game(crate::sav::load(raw).unwrap());
        state.runtime.fleet_index.rebuild(&state.vehicles);
        state
    }

    fn snapshot(state: &GameState, pass: u8) -> String {
        let head = &state.vehicles[0];
        let ids = train_consist::consist_unit_ids(&state.vehicles, head.id);
        let front = if head.train_driving_backwards() {
            *ids.last().unwrap()
        } else {
            head.id
        };
        let unit = state.vehicles.iter().find(|v| v.id == front).unwrap();
        let dir = if head.train_driving_backwards() {
            crate::vehicle::reverse_direction(unit.direction)
        } else {
            unit.direction
        };
        let mut result = format!(
            "{pass} {} {} {} {front} {dir}",
            head.progress, head.cur_speed, head.subspeed
        );
        for id in ids {
            let v = state.vehicles.iter().find(|v| v.id == id).unwrap();
            let x = v.pos.x * 16
                + i32::from(match v.direction {
                    crate::vehicle::DIR_NE => 15 - v.rail_pixel,
                    crate::vehicle::DIR_SW => v.rail_pixel,
                    other => panic!("unexpected direction {other}"),
                });
            write!(result, " {id} {x} {} {}", v.pos.y * 16 + 8, v.direction).unwrap();
        }
        result.push_str(" |");
        let (w, h) = state.map.dimensions();
        for y in 0..i32::try_from(h).unwrap() {
            for x in 0..i32::try_from(w).unwrap() {
                let t = state.map.get(TileCoord::new(x, y)).unwrap();
                let bits = match t.kind {
                    TileKind::Rail => crate::decode_rail_reservation_m2_hi(t.m2_hi),
                    TileKind::Station if crate::station::station_tile_has_reservation(t.m6) => {
                        1 << (t.m5 & 1)
                    }
                    _ => 0,
                };
                if bits != 0 {
                    write!(result, " {x},{y},{bits}").unwrap();
                }
            }
        }
        result
    }

    fn compare(raw: &[u8], trace: &str) {
        let mut state = state_from(raw);
        let rows: Vec<_> = trace.lines().collect();
        assert_eq!(rows.len(), 27);
        assert_eq!(snapshot(&state, 0), rows[0]);
        for pass in 1..=2_u8 {
            run_train_pass(&mut state, 0, pass == 2);
            let mut view = state.clone();
            train_consist::orient_backing_trains(&mut view.vehicles, &state.runtime.fleet_index);
            assert_eq!(snapshot(&view, pass), rows[usize::from(pass)]);
        }
        let mut live = state_from(raw);
        let mut profiled = state_from(raw);
        for row in rows.as_chunks::<3>().0 {
            assert_eq!(snapshot(&live, 0), row[0]);
            live.step();
            let _ = crate::sim_step::step_profiled(&mut profiled);
            for s in [&live, &profiled] {
                assert_eq!(snapshot(s, 2), row[2], "tick {}", s.tick.get());
            }
        }
    }

    #[test]
    fn train_passes_swap_wagon_at_end() {
        compare(
            include_bytes!("../../tests/fixtures/train_line_end_flip_16_0.sav"),
            include_str!("../../tests/fixtures/parity/train_line_end_flip_16_0.trace"),
        );
    }

    #[test]
    fn train_passes_keep_ids_and_switch_cab() {
        let raw = include_bytes!("../../tests/fixtures/train_line_end_cab_16_0.sav");
        compare(
            raw,
            include_str!("../../tests/fixtures/parity/train_line_end_cab_16_0.trace"),
        );
        let mut state = state_from(raw);
        let poses = train_consist::consist_unit_poses(&state.vehicles, 2);
        for backing in [true, false] {
            train_consist::reverse_by_command(&mut state.vehicles, 0, &state.engine_catalog);
            assert_eq!(state.vehicles[0].train_driving_backwards(), backing);
            assert_eq!(train_consist::consist_unit_poses(&state.vehicles, 2), poses);
        }
    }

    #[test]
    fn train_passes_match_all_reservations_including_platform_for_500_ticks() {
        let mut state = state_from(include_bytes!(
            "../../tests/fixtures/train_consist_2wagon_pbs_15_3.sav"
        ));
        let trace = include_str!("../../tests/fixtures/parity/train_line_end_long_16_0.trace");
        assert_eq!(trace.lines().count(), 501);
        for (index, line) in trace.lines().enumerate() {
            if index != 0 {
                state.step();
            }
            assert_eq!(
                snapshot(&state, if index == 0 { 0 } else { 2 }),
                line,
                "index {index}"
            );
        }
    }
}
