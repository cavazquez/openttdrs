//! Validación de solo lectura alineada con [`apply_command`] (preview / HUD).

use crate::bridge_spec::{bridge_available_at_tick_in, bridge_build_cost_in};
use crate::{GameState, IndustrySpec, StopKind};

use super::build_object::check_build_object_placement_with_towns;
use super::buy_land::check_buy_land;
use super::error::CommandError;
use super::industry::{check_place_industry_spec, check_place_industry_spec_layout};
use super::terraform::{check_level_land, check_lower_land, check_raise_land};
use super::town;
use super::transport::{
    check_airport_area, check_airport_area_with_explicit_layout, check_bridge_placement_with_state,
    check_clear_dock, check_clear_ship_depot, check_clear_tile, check_clear_tunnel_or_bridge,
    check_clear_water, check_convert_rail, check_cycle_rail_signal_type,
    check_dock_placement_at_station_with_state, check_dock_placement_with_state,
    check_object_can_be_auto_cleared, check_object_can_be_cleared, check_place_aqueduct,
    check_place_buoy, check_place_canal, check_place_lock, check_place_rail,
    check_place_rail_signal_oriented, check_place_rail_waypoint, check_place_river,
    check_place_road_bits, check_place_road_waypoint, check_rail_depot_placement,
    check_rail_station_area, check_rail_station_slope_callbacks,
    check_rail_station_spec_restrictions, check_rail_trackbits_with_autoslope, check_remove_rail,
    check_remove_rail_signal, check_road_depot_placement, check_road_stop_spec_restrictions,
    check_ship_depot_placement, check_single_transport_tile, check_station_placement,
    check_town_demolition_rating, check_tunnel, merged_rail_trackbits_on_tile,
    rail_station_footprint, rail_station_m5, rail_trackbits_from_neighbors,
};
use super::types::Command;
use super::util::require_tile_owned_by_active;

fn preview_industry_error(
    map: &crate::map::Map,
    c: crate::map::TileCoord,
    spec: IndustrySpec,
) -> Option<CommandError> {
    check_place_industry_spec(map, c, spec).err()
}

fn preview_terraform(
    map: &crate::map::Map,
    cmd: &Command,
    inflation_prices: u64,
) -> Option<CommandError> {
    match cmd {
        Command::RaiseLand(c) => check_raise_land(map, *c, inflation_prices).err(),
        Command::LowerLand(c) => check_lower_land(map, *c, inflation_prices).err(),
        Command::LevelLand { from, to, mode } => {
            check_level_land(map, *from, *to, *mode, inflation_prices).err()
        }
        _ => None,
    }
}

fn preview_industry_cmd(map: &crate::map::Map, cmd: &Command) -> Option<CommandError> {
    match cmd {
        Command::PlaceIndustry(c) => preview_industry_error(map, *c, IndustrySpec::Factory),
        Command::PlaceIndustryKind(c, kind) => {
            let spec = match kind {
                crate::IndustryKind::CoalMine => IndustrySpec::CoalMine,
                crate::IndustryKind::Forest => IndustrySpec::Forest,
                crate::IndustryKind::OilWell => IndustrySpec::OilWells,
                crate::IndustryKind::Factory => IndustrySpec::Factory,
            };
            preview_industry_error(map, *c, spec)
        }
        Command::PlaceIndustrySpec(c, spec) => preview_industry_error(map, *c, *spec),
        Command::PlaceIndustrySpecLayout(c, spec, layout_index) => {
            check_place_industry_spec_layout(map, *c, *spec, usize::from(*layout_index)).err()
        }
        _ => None,
    }
}

fn preview_depot_any<F>(
    map: &crate::map::Map,
    c: crate::map::TileCoord,
    check: F,
) -> Option<CommandError>
where
    F: Fn(&crate::map::Map, crate::map::TileCoord, u8) -> Result<(), CommandError>,
{
    if (0..4).any(|dir| check(map, c, dir).is_ok()) {
        None
    } else {
        Some(CommandError::StationNotAdjacentToTransport)
    }
}

#[allow(clippy::too_many_lines)]
fn preview_build_cmd(state: &GameState, cmd: &Command) -> Option<CommandError> {
    let map = &state.map;
    let stations = &state.stations;
    let inflation_prices = state.global_economy.inflation_prices;
    match cmd {
        Command::PlaceRoad(c)
        | Command::PlaceRoadBits(c, _)
        | Command::PlaceTramBits(c, _)
        | Command::SetRoadBits(c, _) => require_tile_owned_by_active(state, *c)
            .err()
            .or_else(|| check_object_can_be_auto_cleared(state, *c).err())
            .or_else(|| check_place_road_bits(map, *c).err())
            .or_else(|| {
                super::transport::check_road_build_budget(
                    state,
                    *c,
                    !matches!(cmd, Command::SetRoadBits(..)),
                )
                .err()
            }),
        Command::RemoveTramBits(c) => require_tile_owned_by_active(state, *c)
            .err()
            .or_else(|| check_place_road_bits(map, *c).err()),
        Command::PlaceRail(c) => require_tile_owned_by_active(state, *c).err().or_else(|| {
            check_object_can_be_auto_cleared(state, *c)
                .err()
                .or_else(|| {
                    check_place_rail(map, *c).err().or_else(|| {
                        let tb = rail_trackbits_from_neighbors(map, *c);
                        check_rail_trackbits_with_autoslope(map, *c, tb, inflation_prices).err()
                    })
                })
        }),
        Command::PlaceRailBits(c, bits) => {
            require_tile_owned_by_active(state, *c).err().or_else(|| {
                check_object_can_be_auto_cleared(state, *c)
                    .err()
                    .or_else(|| {
                        check_place_rail(map, *c).err().or_else(|| {
                            let tb = merged_rail_trackbits_on_tile(map, *c, *bits);
                            check_rail_trackbits_with_autoslope(map, *c, tb, inflation_prices).err()
                        })
                    })
            })
        }
        Command::SetRailBits(c, bits) => require_tile_owned_by_active(state, *c)
            .err()
            .or_else(|| check_object_can_be_auto_cleared(state, *c).err())
            .or_else(|| check_place_rail(map, *c).err())
            .or_else(|| {
                check_rail_trackbits_with_autoslope(map, *c, bits & 0x3F, inflation_prices).err()
            }),
        Command::PlaceRailWaypoint(c) => require_tile_owned_by_active(state, *c)
            .err()
            .or_else(|| check_place_rail_waypoint(map, *c, stations).err()),
        Command::PlaceRoadWaypoint(c) => require_tile_owned_by_active(state, *c)
            .err()
            .or_else(|| check_place_road_waypoint(map, *c, stations).err()),
        Command::RemoveRailBits(c, _) | Command::RemoveRail(c) => {
            require_tile_owned_by_active(state, *c)
                .err()
                .or_else(|| check_remove_rail(map, *c).err())
        }
        Command::ConvertRail(c, to) => {
            check_convert_rail(state, *c, crate::rail_type::RailType::from_u8(*to)).err()
        }
        Command::PlaceRailSignal(c, orientation, fract_x, fract_y, _)
        | Command::PlaceRailSignalWithVariant(c, orientation, fract_x, fract_y, _, _) => {
            require_tile_owned_by_active(state, *c).err().or_else(|| {
                check_place_rail_signal_oriented(map, *c, *orientation, *fract_x, *fract_y).err()
            })
        }
        Command::CycleRailSignalType(c, fract_x, fract_y) => {
            require_tile_owned_by_active(state, *c)
                .err()
                .or_else(|| check_cycle_rail_signal_type(map, *c, *fract_x, *fract_y).err())
        }
        Command::CycleRailSignalVariant(c, fract_x, fract_y) => {
            require_tile_owned_by_active(state, *c)
                .err()
                .or_else(|| check_cycle_rail_signal_type(map, *c, *fract_x, *fract_y).err())
        }
        Command::RemoveRailSignal(c, fract_x, fract_y) => require_tile_owned_by_active(state, *c)
            .err()
            .or_else(|| check_remove_rail_signal(map, *c, *fract_x, *fract_y).err()),
        Command::PlaceRoadDepot(c) => check_object_can_be_auto_cleared(state, *c)
            .err()
            .or_else(|| preview_depot_any(map, *c, check_road_depot_placement))
            .or_else(|| {
                crate::depot::next_free_depot_id(map)
                    .is_none()
                    .then_some(CommandError::DepotPoolFull)
            }),
        Command::PlaceRoadDepotDir(c, dir) => check_object_can_be_auto_cleared(state, *c)
            .err()
            .or_else(|| check_road_depot_placement(map, *c, *dir).err())
            .or_else(|| {
                crate::depot::next_free_depot_id(map)
                    .is_none()
                    .then_some(CommandError::DepotPoolFull)
            }),
        Command::PlaceRailDepot(c) => check_object_can_be_auto_cleared(state, *c)
            .err()
            .or_else(|| preview_depot_any(map, *c, check_rail_depot_placement))
            .or_else(|| {
                crate::depot::next_free_depot_id(map)
                    .is_none()
                    .then_some(CommandError::DepotPoolFull)
            }),
        Command::PlaceRailDepotDir(c, dir) => check_object_can_be_auto_cleared(state, *c)
            .err()
            .or_else(|| check_rail_depot_placement(map, *c, *dir).err())
            .or_else(|| {
                crate::depot::next_free_depot_id(map)
                    .is_none()
                    .then_some(CommandError::DepotPoolFull)
            }),
        Command::PlaceShipDepotDir(c, dir) => check_ship_depot_placement(state, *c, *dir)
            .err()
            .or_else(|| {
                crate::depot::next_free_depot_id(map)
                    .is_none()
                    .then_some(CommandError::DepotPoolFull)
            }),
        Command::PlaceDock(c, dir) => check_dock_placement_with_state(state, *c, *dir).err(),
        Command::PlaceDockAtStation {
            origin,
            dir,
            station_to_join,
        } => {
            check_dock_placement_at_station_with_state(state, *origin, *dir, *station_to_join).err()
        }
        Command::PlaceAirport(c) => {
            check_airport_area(state, *c, false, crate::AirportSpecId::Heliport).err()
        }
        Command::PlaceAirportArea {
            origin,
            axis_y,
            spec,
        } => check_airport_area(state, *origin, *axis_y, *spec).err(),
        Command::PlaceAirportAreaWithLayout {
            origin,
            newgrf_spec_id,
            layout,
            spec,
        } => {
            check_airport_area_with_explicit_layout(state, *origin, *newgrf_spec_id, *layout, *spec)
                .err()
        }
        Command::PlaceCanal(c) => check_place_canal(map, *c).err(),
        Command::PlaceRiver(c) => check_place_river(map, *c).err(),
        Command::PlaceBuoy(c) => check_place_buoy(map, &state.stations, *c).err(),
        Command::PlaceAqueduct(a, b) => check_place_aqueduct(map, *a, *b).err(),
        Command::PlaceLock(c, axis_y) => check_place_lock(state, *c, *axis_y).err(),
        Command::PlaceHouse(c) | Command::PlaceForest(c) => {
            check_single_transport_tile(map, *c).err()
        }
        Command::PlaceRoadTunnel(a, _) | Command::PlaceRailTunnel(a, _) => {
            check_tunnel(map, *a).err()
        }
        Command::PlaceRoadBridge(a, b, bt) => {
            check_bridge_placement_with_state(state, *a, *b, crate::map::TileKind::RoadBridge)
                .err()
                .or_else(|| {
                    if bridge_available_at_tick_in(
                        &state.bridge_spec_catalog,
                        *bt,
                        state.tick,
                        *a,
                        *b,
                    ) {
                        None
                    } else {
                        Some(CommandError::BridgeTypeNotAvailable)
                    }
                })
                .or_else(|| {
                    if state.economy.money
                        >= bridge_build_cost_in(&state.bridge_spec_catalog, *bt, *a, *b)
                    {
                        None
                    } else {
                        Some(CommandError::InsufficientFunds)
                    }
                })
        }
        Command::PlaceRailBridge(a, b, bt) => {
            check_bridge_placement_with_state(state, *a, *b, crate::map::TileKind::RailBridge)
                .err()
                .or_else(|| {
                    if bridge_available_at_tick_in(
                        &state.bridge_spec_catalog,
                        *bt,
                        state.tick,
                        *a,
                        *b,
                    ) {
                        None
                    } else {
                        Some(CommandError::BridgeTypeNotAvailable)
                    }
                })
                .or_else(|| {
                    if state.economy.money
                        >= bridge_build_cost_in(&state.bridge_spec_catalog, *bt, *a, *b)
                    {
                        None
                    } else {
                        Some(CommandError::InsufficientFunds)
                    }
                })
        }
        Command::PlaceStation(c) => {
            if stations.iter().any(|s| s.pos == *c) {
                return Some(CommandError::StationAlreadyExists);
            }
            if !crate::town::authority_allows_new_station(&state.towns, *c, state.active_company) {
                return Some(CommandError::AuthorityRatingTooLow);
            }
            preview_depot_any(map, *c, |m, tile, dir| {
                check_station_placement(m, stations, tile, dir, StopKind::TruckStop)
            })
            .or_else(|| check_object_can_be_cleared(state, *c).err())
        }
        Command::PlaceStationDir(c, dir) | Command::PlaceTruckStop(c, dir) => {
            preview_station_with_authority(state, *c, *dir, StopKind::TruckStop)
        }
        Command::PlaceBusStop(c, dir) => {
            preview_station_with_authority(state, *c, *dir, StopKind::BusStop)
        }
        Command::PlaceRailStation(c, dir) => {
            preview_station_with_authority(state, *c, *dir, StopKind::RailStation)
                .or_else(|| check_rail_station_spec_restrictions(state, 1, 1).err())
                .or_else(|| {
                    let axis_y = rail_station_m5(map, *c, *dir) & 1 != 0;
                    check_rail_station_slope_callbacks(state, *c, axis_y, 1, 1).err()
                })
        }
        Command::PlaceRailStationArea {
            origin,
            axis_y,
            platforms,
            length,
        } => {
            let platforms = (*platforms).clamp(1, 7);
            let length = (*length).clamp(1, 7);
            let (w, h) = rail_station_footprint(*axis_y, platforms, length);
            check_rail_station_spec_restrictions(state, platforms, length)
                .err()
                .or_else(|| check_rail_station_area(state, *origin, w, h).err())
                .or_else(|| {
                    check_rail_station_slope_callbacks(state, *origin, *axis_y, platforms, length)
                        .err()
                })
                .or_else(|| {
                    let anchor =
                        crate::map::TileCoord::new(origin.x + (w - 1) / 2, origin.y + (h - 1) / 2);
                    (!crate::town::authority_allows_new_station(
                        &state.towns,
                        anchor,
                        state.active_company,
                    ))
                    .then_some(CommandError::AuthorityRatingTooLow)
                })
        }
        Command::ClearTile(c) => {
            if let Some(kind) = map.get_kind(*c)
                && matches!(
                    kind,
                    crate::map::TileKind::RoadBridge
                        | crate::map::TileKind::RailBridge
                        | crate::map::TileKind::RoadTunnel
                        | crate::map::TileKind::RailTunnel
                )
            {
                return check_town_demolition_rating(state, *c, kind)
                    .err()
                    .or_else(|| check_clear_tunnel_or_bridge(state, *c).err());
            }
            if map.get(*c).is_some_and(|tile| {
                tile.kind == crate::map::TileKind::Station
                    && crate::station::stop_kind_from_m6(tile.m6) == crate::StopKind::Dock
            }) {
                return check_clear_dock(state, *c).err();
            }
            if map.get_kind(*c) == Some(crate::map::TileKind::ShipDepot) {
                return check_clear_ship_depot(state, *c).err();
            }
            if map.get_kind(*c) == Some(crate::map::TileKind::Water) {
                return check_clear_water(state, *c).err();
            }
            let ownership = if state.cheats.magic_bulldozer_active() {
                None
            } else {
                require_tile_owned_by_active(state, *c).err()
            };
            ownership
                .or_else(|| check_clear_tile(map, *c).err())
                .or_else(|| check_object_can_be_cleared(state, *c).err())
        }
        Command::FoundTown(c) => town::check_found_town(state, *c).err(),
        Command::BuyLand(c) => check_buy_land(map, *c).err(),
        Command::BuyLandArea { from, to } => {
            let any_ok =
                super::buy_land::tile_rect(*from, *to).any(|c| check_buy_land(map, c).is_ok());
            if any_ok {
                None
            } else {
                Some(CommandError::CannotBuyLandHere)
            }
        }
        Command::BuildObject { pos, object_type } => {
            // Los callbacks pueden escribir PSA del pueblo. El preview debe
            // resolverlos con el mismo contexto, pero descartando cualquier
            // mutación al no ejecutar el comando.
            let mut callback_towns = state.towns.clone();
            check_build_object_placement_with_towns(
                map,
                *pos,
                *object_type,
                &state.object_spec_catalog,
                state.climate,
                &mut callback_towns,
            )
            .err()
        }
        Command::WantEnginePreview(engine_id) => {
            super::vehicles::check_want_engine_preview(state, *engine_id).err()
        }
        Command::BuildVehicleAtDepot(_, engine_id) => {
            let exists = state
                .engine_catalog
                .iter()
                .any(|engine| engine.id == *engine_id)
                || crate::engine::engine_by_id(*engine_id).is_some();
            if exists {
                (!state.engine_available_to_active_company(*engine_id))
                    .then_some(CommandError::EngineNotAvailable)
            } else {
                Some(CommandError::EngineNotFound)
            }
        }
        Command::CloneVehicleOrders {
            from_vehicle_id,
            to_vehicle_id,
        } => super::vehicles::check_clone_vehicle_orders(state, *from_vehicle_id, *to_vehicle_id)
            .err(),
        Command::PlaceIndustry(_)
        | Command::PlaceIndustryKind(_, _)
        | Command::PlaceIndustrySpec(_, _)
        | Command::PlaceIndustrySpecLayout(_, _, _)
        | Command::RaiseLand(_)
        | Command::LowerLand(_)
        | Command::LevelLand { .. }
        | Command::SetVehicleOrders(..)
        | Command::SetVehicleStationOrders(..)
        | Command::SetVehicleOrderList(..)
        | Command::BuildRoadVehicleAtDepot(..)
        | Command::AttachWagonToConsist { .. }
        | Command::DetachConsistUnit(..)
        | Command::MoveRailVehicle { .. }
        | Command::SellVehicle(..)
        | Command::ToggleVehicleRunning(..)
        | Command::CloneVehicleAtDepot { .. }
        | Command::SellAllVehiclesAtDepot(..)
        | Command::RemoveVehicleOrderAt { .. }
        | Command::SkipVehicleOrder(..)
        | Command::ToggleVehicleOrderFullLoad { .. }
        | Command::ToggleVehicleOrderNoUnload { .. }
        | Command::AppendGotoNearestDepot(..)
        | Command::RenameVehicle { .. }
        | Command::RenameStation { .. }
        | Command::RenameDepot { .. }
        | Command::SetDepotVehiclesRunning { .. }
        | Command::MoveVehicleOrder { .. }
        | Command::ToggleVehicleOrderDepotStop { .. }
        | Command::ToggleVehicleOrderDepotUnbunch { .. }
        | Command::SetVehicleOrderMaxSpeed { .. }
        | Command::TurnAroundVehicle(..)
        | Command::ForceVehicleProceed(..)
        | Command::RefitVehicle { .. }
        | Command::CycleVehicleOrderDepotRefit { .. }
        | Command::ToggleVehicleTimetable(..)
        | Command::CycleVehicleOrderWait { .. }
        | Command::CycleVehicleOrderTravel { .. }
        | Command::SetAutoReplaceRule { .. }
        | Command::ClearAutoReplaceRule { .. }
        | Command::ToggleAutoReplaceRule { .. }
        | Command::CreateVehicleGroup { .. }
        | Command::RenameVehicleGroup { .. }
        | Command::AssignVehicleToGroup { .. }
        | Command::SetVehicleGroupRunning { .. }
        | Command::ClearVehicleTimetableLateness(..)
        | Command::SetVehicleOrderWaitTicks { .. }
        | Command::SetVehicleOrderTravelTicks { .. }
        | Command::ToggleVehicleTimetableAutofill(..)
        | Command::SetVehicleTimetableStart { .. }
        | Command::ToggleAutoReplaceOnlyWhenOld { .. }
        | Command::SetAutoReplaceRuleGroup { .. }
        | Command::DepotMassAutoreplace { .. }
        | Command::CreateSharedOrdersFromVehicle(..)
        | Command::LinkVehicleToSharedOrders { .. }
        | Command::UnlinkVehicleSharedOrders(..)
        | Command::SetSharedOrderAt { .. }
        | Command::SetVehicleOrderConditional { .. }
        | Command::DepotReorderVehicleSlot { .. }
        | Command::IncreaseLoan
        | Command::DecreaseLoan
        | Command::BuyCompany(_)
        | Command::TownAdvertise(_)
        | Command::TownFundBuildings(_)
        | Command::DoTownAction { .. }
        | Command::CheatSetEnabled(_)
        | Command::CheatAddMoney(_)
        | Command::CheatToggleInfiniteMoney
        | Command::CheatToggleMagicBulldozer
        | Command::CheatSetYear(_)
        | Command::CheatSwitchCompany(_)
        | Command::PlantTree(_)
        | Command::ClearTree(_)
        | Command::PlaceSign { .. }
        | Command::RemoveSign { .. }
        | Command::RenameSign { .. }
        | Command::JoinStations { .. }
        | Command::SetNewGrfEnabled { .. }
        | Command::MoveNewGrfInStack { .. }
        | Command::RemoveNewGrfFromStack { .. }
        | Command::AddNewGrfToStack { .. }
        | Command::SetNewGrfParam { .. }
        | Command::SetPathfindingSettings(..)
        | Command::SetConstructionSettings(..)
        | Command::SetVehicleBreakdowns(..)
        | Command::SetFreightTrains(..)
        | Command::SetCargoDistDistribution(..)
        | Command::SetCompanyColour(..)
        | Command::SetCurrentRailType(..)
        | Command::SetCurrentRoadType(..)
        | Command::SetCurrentTramType(..)
        | Command::SetCurrentStationClass(..)
        | Command::SetCurrentStationSpec(..)
        | Command::SetCurrentRoadStopClass(..)
        | Command::SetCurrentRoadStopSpec(..)
        | Command::SetCurrentAirportClass(..)
        | Command::SetCurrentAirportSpec(..)
        | Command::SetCurrentAirportNewgrfSpec(..)
        | Command::SetCurrentObjectSpec(..)
        | Command::SetAiSettings(..)
        | Command::FinalizeRoadDragLine { .. }
        | Command::RegenerateLandscape { .. } => None,
    }
}

fn preview_station_with_authority(
    state: &GameState,
    c: crate::map::TileCoord,
    dir: u8,
    stop_kind: StopKind,
) -> Option<CommandError> {
    if !crate::town::authority_allows_new_station(&state.towns, c, state.active_company) {
        return Some(CommandError::AuthorityRatingTooLow);
    }
    if let Err(e) = check_station_placement(&state.map, &state.stations, c, dir, stop_kind) {
        return Some(e);
    }
    if let Err(e) = check_object_can_be_cleared(state, c) {
        return Some(e);
    }
    if matches!(stop_kind, StopKind::BusStop | StopKind::TruckStop) {
        return check_road_stop_spec_restrictions(state, dir, stop_kind).err();
    }
    None
}

/// Devuelve el error que obtendría `apply_command` sin mutar el estado.
#[must_use]
pub fn command_would_fail(state: &GameState, cmd: &Command) -> Option<CommandError> {
    if matches!(cmd, Command::BuyLand(_) | Command::BuyLandArea { .. }) {
        let quote = super::buy_land::buy_land_quote(state, cmd);
        if quote > 0 && state.economy.money < quote {
            return Some(CommandError::InsufficientFunds);
        }
    }
    if matches!(cmd, Command::BuildObject { .. }) {
        let quote = super::build_object::build_object_quote(state, cmd);
        if quote > 0 && state.economy.money < quote {
            return Some(CommandError::InsufficientFunds);
        }
    }
    if matches!(
        cmd,
        Command::RaiseLand(_) | Command::LowerLand(_) | Command::LevelLand { .. }
    ) {
        return preview_terraform(&state.map, cmd, state.global_economy.inflation_prices);
    }
    if let Some(err) = preview_industry_cmd(&state.map, cmd) {
        return Some(err);
    }
    preview_build_cmd(state, cmd)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::map::{TileCoord, TileKind};
    use crate::{Command, GameState};

    use super::command_would_fail;
    use crate::command::CommandError;

    #[test]
    fn command_would_fail_rejects_road_on_water() {
        let mut s = GameState::new(8, 8);
        let c = TileCoord::new(1, 1);
        s.map.set_kind(c, TileKind::Water).unwrap();
        assert_eq!(
            command_would_fail(&s, &Command::PlaceRoad(c)),
            Some(CommandError::CannotPlaceRoadOnWater)
        );
    }
}
