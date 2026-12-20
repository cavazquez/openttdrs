use openttdrs_core::prelude::*;

use crate::state::SimWorld;

/// Destino válido para el vehículo seleccionado (estación compatible o depósito).
#[must_use]
pub(crate) fn order_pick_valid(sim: &SimWorld, vehicle_id: u32, pos: TileCoord) -> bool {
    order_for_clicked_tile(sim, vehicle_id, pos).is_some()
}

pub(crate) fn order_for_clicked_tile(
    sim: &SimWorld,
    vehicle_id: u32,
    pos: TileCoord,
) -> Option<VehicleOrder> {
    let vehicle = sim.state.vehicles.iter().find(|v| v.id == vehicle_id)?;
    if let Some(station) = openttdrs_core::station_at_tile(&sim.state.map, &sim.state.stations, pos)
    {
        let pos = station.pos;
        if station.is_waypoint() {
            return station
                .can_service_vehicle(vehicle.kind)
                .then_some(VehicleOrder::waypoint(pos));
        }
        return station
            .can_service_vehicle(vehicle.kind)
            .then_some(VehicleOrder::station(pos));
    }
    match (vehicle.kind, sim.state.map.get_kind(pos)) {
        (VehicleKind::Train, Some(TileKind::RailDepot)) => Some(VehicleOrder::depot(pos)),
        (VehicleKind::Ship, Some(TileKind::ShipDepot)) => Some(VehicleOrder::depot(pos)),
        (VehicleKind::Aircraft, Some(TileKind::Airport)) => Some(VehicleOrder::depot(pos)),
        (VehicleKind::Bus | VehicleKind::Truck, Some(TileKind::RoadDepot)) => {
            Some(VehicleOrder::depot(pos))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use openttdrs_core::{Station, StopKind, Vehicle};

    #[test]
    #[allow(clippy::unwrap_used)]
    fn either_platform_end_creates_one_order_to_the_same_station() {
        let anchor = TileCoord::new(5, 4);
        for x in [5, 8] {
            let mut sim = SimWorld::default();
            sim.state.map = Map::new_flat(16, 16, 0);
            sim.state.vehicles.clear();
            sim.state.stations = vec![Station::new_with_kind(anchor, StopKind::RailStation)];
            for dx in 0..4 {
                sim.state
                    .map
                    .set_kind(TileCoord::new(5 + dx, 4), TileKind::Station)
                    .unwrap();
            }
            let pos = TileCoord::new(2, 4);
            sim.state
                .vehicles
                .push(Vehicle::new(42, VehicleKind::Train, pos, pos));
            let mut orders = Vec::new();
            crate::ui::toolbar::try_append_order_at_tile(
                &mut sim,
                42,
                TileCoord::new(x, 4),
                &mut orders,
            )
            .unwrap();
            assert_eq!(orders, [VehicleOrder::station(anchor)]);
            assert_eq!(sim.state.vehicles[0].orders, orders);
            assert!(!order_pick_valid(&sim, 42, TileCoord::new(9, 4)));
        }
    }

    #[test]
    fn road_vehicle_can_add_a_road_waypoint_order() {
        let pos = TileCoord::new(3, 3);
        let mut sim = SimWorld::default();
        sim.state
            .vehicles
            .push(Vehicle::new(1, VehicleKind::Bus, pos, pos));
        sim.state
            .stations
            .push(Station::new_with_kind(pos, StopKind::RoadWaypoint));

        assert_eq!(
            order_for_clicked_tile(&sim, 1, pos),
            Some(VehicleOrder::waypoint(pos))
        );
        assert!(order_pick_valid(&sim, 1, pos));
    }

    #[test]
    fn incompatible_waypoint_is_not_offered_as_an_order() {
        let pos = TileCoord::new(3, 3);
        let mut sim = SimWorld::default();
        sim.state
            .vehicles
            .push(Vehicle::new(1, VehicleKind::Train, pos, pos));
        sim.state
            .stations
            .push(Station::new_with_kind(pos, StopKind::RoadWaypoint));

        assert_eq!(order_for_clicked_tile(&sim, 1, pos), None);
    }
}
