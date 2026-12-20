//! Primer servicio de tren, carretera, barco o aeronave por estación.
use super::{NewsItem, NewsReference, NewsType, add_news_item, default_display_for_type};
use crate::{CargoType, GameState, Station, VehicleKind};

/// El historial pertenece a la estación, no al jugador ni a una línea de órdenes.
/// Se marca al llegar, aun si no hay carga que transferir.
pub(crate) fn first_arrival(state: &mut GameState, vehicle_idx: usize, station_idx: usize) {
    let v = &state.vehicles[vehicle_idx];
    // Un vehículo detenido por su propietario sobre una terminal todavía
    // no ha comenzado el servicio. El chequeo de carga también lo visita.
    if !v.running || v.crashed {
        return;
    }
    let kind = v.kind;
    let station = &mut state.stations[station_idx];
    let freight_tram = kind == VehicleKind::Tram
        && v.cargo_type
            .is_some_and(|cargo| cargo != CargoType::Passengers);
    let service = if freight_tram {
        VehicleKind::Truck
    } else {
        kind
    };
    if station.is_waypoint()
        || station.had_vehicle_of_type & Station::vehicle_type_bit(service) != 0
    {
        return;
    }
    station.mark_vehicle_of_type(service);
    let category = if v.owner == state.active_company {
        NewsType::ArrivalCompany
    } else {
        NewsType::ArrivalOther
    };
    let label = match kind {
        VehicleKind::Train => "El primer tren",
        VehicleKind::Bus => "El primer autobús",
        VehicleKind::Truck => "El primer camión",
        VehicleKind::Tram if freight_tram => "El primer tranvía de carga",
        VehicleKind::Tram => "El primer tranvía de pasajeros",
        VehicleKind::Ship => "El primer barco",
        VehicleKind::Aircraft => "La primera aeronave",
    };
    let name = station
        .name
        .clone()
        .unwrap_or_else(|| format!("Estación {}, {}", station.pos.x, station.pos.y));
    let id = state.news.next_id;
    state.news.next_id = id.saturating_add(1);
    let mut item = NewsItem::new(
        id,
        format!("¡{label} llega a {name}!"),
        Some(name),
        category,
        default_display_for_type(category),
        state.tick,
        NewsReference::Arrival {
            vehicle: v.id,
            station: station.pos,
            kind,
            freight_tram,
        },
    );
    item.calendar_day = state.calendar.day_index();
    add_news_item(state, item);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CompanyId, NewsDisplayMode, NewsDisplaySettings, StopKind, TileCoord, Vehicle};

    #[test]
    fn parked_train_does_not_use_up_the_first_arrival() {
        let pos = TileCoord::new(3, 3);
        let mut state = GameState::new(8, 8);
        state
            .stations
            .push(Station::new_with_kind(pos, StopKind::RailStation));
        state
            .vehicles
            .push(Vehicle::new(2, VehicleKind::Train, pos, pos));
        state.vehicles[0].running = false;
        first_arrival(&mut state, 0, 0);
        assert!(state.news.items.is_empty());
        assert_eq!(state.stations[0].had_vehicle_of_type, 0);
        state.vehicles[0].running = true;
        first_arrival(&mut state, 0, 0);
        assert_eq!(state.news.items.len(), 1);
    }

    #[test]
    fn first_service_is_shared_across_owners_and_matching_road_types() {
        let pos = TileCoord::new(3, 3);
        let mut state = GameState::new(8, 8);
        state.stations = vec![Station::new(pos)];
        state.vehicles = vec![Vehicle::new(1, VehicleKind::Bus, pos, pos)];
        state.vehicles[0].owner = CompanyId(2);
        for (kind, cargo, bit) in [
            (VehicleKind::Bus, CargoType::Passengers, 2),
            (VehicleKind::Truck, CargoType::Mail, 3),
            (VehicleKind::Tram, CargoType::Passengers, 2),
            (VehicleKind::Tram, CargoType::Mail, 3),
            (VehicleKind::Ship, CargoType::Mail, 5),
            (VehicleKind::Aircraft, CargoType::Passengers, 4),
            (VehicleKind::Train, CargoType::Passengers, 1),
        ] {
            state.vehicles[0].kind = kind;
            state.vehicles[0].cargo_type = Some(cargo);
            first_arrival(&mut state, 0, 0);
            assert_ne!(state.stations[0].had_vehicle_of_type & (1 << bit), 0);
        }
        assert_eq!(state.news.items.len(), 5);
        assert!(state.news.items.iter().all(
            |n| n.news_type == NewsType::ArrivalOther && n.display == NewsDisplayMode::Summary
        ));
        state.vehicles[0].owner = state.active_company;
        first_arrival(&mut state, 0, 0);
        assert_eq!(state.news.items.len(), 5);

        let mut waypoint = Station::new(pos);
        waypoint.stop_kind = StopKind::RailWaypoint;
        state.stations.push(waypoint);
        first_arrival(&mut state, 0, 1);
        assert_eq!(state.news.items.len(), 5);
        assert_eq!(state.stations[1].had_vehicle_of_type, 0);
    }

    #[test]
    fn tram_headlines_and_loaded_preferences_preserve_the_service_type() {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(8, 8);
        state.stations = vec![Station::new(pos)];
        state.vehicles = vec![Vehicle::new(42, VehicleKind::Tram, pos, pos)];
        for (cargo, text) in [
            (CargoType::Passengers, "tranvía de pasajeros"),
            (CargoType::Mail, "tranvía de carga"),
        ] {
            state.vehicles[0].cargo_type = Some(cargo);
            first_arrival(&mut state, 0, 0);
            assert!(state.news.items.iter().any(|i| i.headline.contains(text)));
        }
        assert_eq!(state.stations[0].had_vehicle_of_type, 0b1100);
        let mut data = serde_json::to_value(NewsDisplaySettings::default()).unwrap_or_default();
        if let Some(fields) = data.as_object_mut() {
            fields.remove("arrival_company");
            fields.remove("arrival_other");
        }
        let old = serde_json::from_value::<NewsDisplaySettings>(data);
        assert!(old.is_ok_and(|s| s.arrival_company == NewsDisplayMode::Full
            && s.arrival_other == NewsDisplayMode::Summary));
    }
}
