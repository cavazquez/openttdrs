use crate::GameState;

pub(super) fn tick_vehicle_timetables(state: &mut GameState) {
    let tick = state.tick.get();
    for vehicle in &mut state.vehicles {
        vehicle.sim_tick = tick;
        if vehicle.is_timetable_controller_unit(&state.engine_catalog) {
            vehicle.tick_timetable_clock();
            vehicle.tick_timetable_wait_with_catalog(&state.engine_catalog);
        }
    }
}

pub(super) fn sync_autoreplace_depot_flags(state: &mut GameState) {
    for vehicle in &mut state.vehicles {
        if vehicle.running || !crate::refit::vehicle_is_in_depot(&state.map, vehicle) {
            vehicle.autoreplace_attempted_this_stop = false;
        }
    }
}

pub(super) fn run_autoreplace_in_depots(state: &mut GameState) {
    let candidates: Vec<u32> = state
        .vehicles
        .iter()
        .filter(|v| {
            !v.running
                && v.cargo == 0
                && !v.autoreplace_attempted_this_stop
                && crate::refit::vehicle_is_in_depot(&state.map, v)
        })
        .map(|v| v.id)
        .collect();
    for vehicle_id in candidates {
        if let Some(idx) = state.runtime.fleet_index.slot(vehicle_id) {
            state.vehicles[idx].autoreplace_attempted_this_stop = true;
        }
        let _ = crate::autoreplace::try_autoreplace_vehicle(state, vehicle_id);
    }
}

pub(super) fn update_servicing_and_road_depot_orders(state: &mut GameState) {
    crate::vehicle::update_vehicle_servicing_flags(state);
}

#[allow(clippy::too_many_lines)]
pub(super) fn apply_pending_depot_order_refits(state: &mut GameState) {
    let pending: Vec<(u32, crate::cargo::CargoType)> = state
        .vehicles
        .iter()
        .filter_map(|v| v.pending_depot_order_refit.map(|cargo| (v.id, cargo)))
        .collect();
    for (head_id, cargo) in pending {
        let Some(owner) = state
            .runtime
            .fleet_index
            .slot(head_id)
            .and_then(|slot| state.vehicles.get(slot))
            .map(|vehicle| vehicle.owner)
        else {
            continue;
        };
        if let Some(slot) = state.runtime.fleet_index.slot(head_id)
            && let Some(v) = state.vehicles.get_mut(slot)
        {
            v.pending_depot_order_refit = None;
        }
        let unit_ids = state.runtime.fleet_index.consist(head_id).to_vec();
        let mut refits = Vec::new();
        let mut total_cost = 0_i64;
        for unit_id in unit_ids {
            let Some(idx) = state.runtime.fleet_index.slot(unit_id) else {
                continue;
            };
            if state.vehicles[idx].cargo > 0
                || !crate::refit::vehicle_is_in_depot(&state.map, &state.vehicles[idx])
            {
                continue;
            }
            let allowed = state.vehicles[idx]
                .engine_id
                .and_then(|id| crate::engine::engine_in_catalog(&state.engine_catalog, id))
                .map_or_else(
                    || {
                        crate::refit::refittable_cargo_types_with_catalog_and_climate(
                            &state.vehicles[idx],
                            &state.engine_catalog,
                            &state.cargo_spec_catalog,
                            state.climate,
                        )
                    },
                    |engine| {
                        crate::refit::refittable_cargo_types_for_engine_with_catalog_and_climate(
                            engine,
                            &state.cargo_spec_catalog,
                            state.climate,
                        )
                    },
                );
            if !allowed.contains(&cargo) {
                continue;
            }
            let engine = state.vehicles[idx]
                .engine_id
                .and_then(|id| crate::engine::engine_in_catalog(&state.engine_catalog, id))
                .cloned()
                .or_else(|| {
                    state.vehicles[idx]
                        .engine_id
                        .and_then(crate::engine::engine_by_id)
                        .cloned()
                });
            let cost = engine.as_ref().map_or(0, |engine| {
                let subtype = state.vehicles[idx].cargo_subtype;
                crate::economy::vehicle_refit_cost_with_callbacks(
                    &state.global_economy,
                    engine,
                    &mut state.vehicles[idx],
                    cargo,
                    subtype,
                    state.climate,
                    &state.cargo_spec_catalog,
                )
                .0
            });
            total_cost = total_cost.saturating_add(cost);
            refits.push((idx, cost));
        }
        if total_cost > state.company_economy(owner).money {
            continue;
        }
        for (idx, _cost) in refits {
            state.vehicles[idx].cargo_type = Some(cargo);
            let engine = state.vehicles[idx]
                .engine_id
                .and_then(|id| crate::engine::engine_in_catalog(&state.engine_catalog, id))
                .cloned()
                .or_else(|| {
                    state.vehicles[idx]
                        .engine_id
                        .and_then(crate::engine::engine_by_id)
                        .cloned()
                });
            state.vehicles[idx].aircraft_mail_capacity =
                if state.vehicles[idx].kind == crate::vehicle::VehicleKind::Aircraft {
                    engine.as_ref().and_then(|engine| {
                        crate::newgrf_callback::resolve_aircraft_mail_capacity(
                            engine,
                            &mut state.vehicles[idx],
                            cargo,
                            &state.cargo_spec_catalog,
                        )
                    })
                } else {
                    None
                };
            state.vehicles[idx].clamp_aircraft_mail_cargo();
            state.vehicles[idx].refit_capacity =
                u16::try_from(state.vehicles[idx].capacity).unwrap_or(u16::MAX);
        }
        state.debit_company(owner, total_cost);
    }
}

pub(super) fn sync_vehicle_order_destinations(state: &mut GameState) {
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
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::command::{Command, apply_command};
    use crate::{CargoType, CompanyId, TileCoord, Vehicle, VehicleKind};

    #[test]
    fn depot_order_refit_charges_vehicle_owner_not_active_company() {
        let mut state = GameState::new(8, 8);
        state.ensure_rival_transcargo();
        let rival = state
            .companies
            .iter()
            .find(|company| company.is_ai)
            .expect("rival TransCargo")
            .id;
        assert!(state.set_active_company(rival));

        let depot = TileCoord::new(2, 2);
        apply_command(&mut state, &Command::PlaceRoad(TileCoord::new(1, 2))).unwrap();
        apply_command(&mut state, &Command::PlaceRoadDepotDir(depot, 0)).unwrap();
        state
            .engine_catalog
            .iter_mut()
            .find(|engine| engine.id == crate::engine::ENGINE_TRUCK_MPS)
            .expect("MPS truck engine")
            .refit_cost = 64;

        let mut truck = Vehicle::new(91, VehicleKind::Truck, depot, depot);
        truck.owner = rival;
        truck.engine_id = Some(crate::engine::ENGINE_TRUCK_MPS);
        truck.cargo_type = Some(CargoType::Mail);
        truck.road_depot_phase = crate::vehicle::RoadDepotPhase::InDepot;
        truck.pending_depot_order_refit = Some(CargoType::Coal);
        state.vehicles.push(truck);
        state.runtime.fleet_index.rebuild(&state.vehicles);
        assert!(state.set_active_company(CompanyId::PLAYER));

        let player_before = state.companies[CompanyId::PLAYER.index()].economy.money;
        let rival_before = state.companies[rival.index()].economy.money;

        apply_pending_depot_order_refits(&mut state);

        assert_eq!(state.vehicles[0].cargo_type, Some(CargoType::Coal));
        assert!(state.vehicles[0].pending_depot_order_refit.is_none());
        assert_eq!(
            state.companies[CompanyId::PLAYER.index()].economy.money,
            player_before
        );
        assert!(state.companies[rival.index()].economy.money < rival_before);
    }
}
