use crate::map::{Map, TileCoord, TileKind, diag_dir_offset};
use crate::vehicle::{VehicleKind, VehicleOrder};

use super::Station;
use super::geometry::{
    dock_station_tiles, rail_station_approach_tile, rail_station_stop_tile_for_approach,
};

/// Enumera las teselas de amarre que `YapfShip` puede usar para una estación.
///
/// El modelo local conserva la estación como ancla de la orden, mientras que
/// `OpenTTD` termina el path en una tesela acuática vecina marcada con
/// `DockingTile`. El marcador raw permite migrar esa semántica sin exigir que
/// partidas JSON antiguas ya tengan una lista de docking persistida.
///
/// El orden es estable por distancia a `from` y coordenadas. El pathfinder
/// puede recorrer la lista completa cuando el amarre geométricamente más
/// cercano no pertenece a la misma cuenca navegable.
#[must_use]
pub fn ship_docking_tiles_for_station(
    map: &Map,
    stations: &[Station],
    station: TileCoord,
    from: TileCoord,
) -> Vec<TileCoord> {
    let origins = if let Some(logical_station) = stations.iter().find(|candidate| {
        candidate.covers_tile(station) && !dock_station_tiles(map, candidate).is_empty()
    }) {
        let mut origins = Vec::new();
        for physical_tile in dock_station_tiles(map, logical_station) {
            if let Some(footprint) = crate::station::dock_footprint_for_tile(map, physical_tile) {
                origins.push(footprint[1]);
            } else if map.get(physical_tile).is_some_and(|tile| {
                tile.kind == TileKind::Station
                    && crate::station::stop_kind_from_m6(tile.m6) == super::StopKind::Dock
            }) {
                // Conserva el fallback de partidas legacy con sólo una pieza
                // de muelle persistida.
                origins.push(physical_tile);
            }
        }
        if origins.is_empty() {
            return Vec::new();
        }
        origins
    } else {
        let Some(station_tile) = map.get(station) else {
            return Vec::new();
        };
        if station_tile.kind != TileKind::Station {
            return Vec::new();
        }
        match crate::station::stop_kind_from_m6(station_tile.m6) {
            super::StopKind::Dock => crate::station::dock_footprint_for_tile(map, station)
                .map_or_else(|| vec![station], |footprint| vec![footprint[1]]),
            super::StopKind::OilRig => vec![station],
            _ => return Vec::new(),
        }
    };

    let mut candidates: Vec<_> = origins
        .into_iter()
        .flat_map(|origin| {
            (0..4).filter_map(move |dir| {
                let (dx, dy) = diag_dir_offset(dir);
                let candidate = TileCoord::new(origin.x + dx, origin.y + dy);
                map.get(candidate).and_then(|tile| {
                    (matches!(tile.kind, TileKind::Water | TileKind::ShipDepot)
                        && tile.m1 & 0x80 != 0
                        && crate::ship_movement::is_water_network_tile_at(map, candidate))
                    .then_some(candidate)
                })
            })
        })
        .collect();
    candidates.sort_unstable_by_key(|candidate| {
        (
            candidate.x.abs_diff(from.x) + candidate.y.abs_diff(from.y),
            candidate.x,
            candidate.y,
        )
    });
    candidates.dedup();
    candidates
}

/// Busca el amarre geométricamente más cercano de una estación naval.
#[must_use]
fn ship_docking_tile_for_station(
    map: &Map,
    stations: &[Station],
    station: TileCoord,
    from: TileCoord,
) -> Option<TileCoord> {
    ship_docking_tiles_for_station(map, stations, station, from)
        .into_iter()
        .next()
}

/// Physical road stops of a logical station, filtered like YAPF's
/// `PfDetectDestinationTile`. A dock or rail anchor is not a road endpoint.
#[must_use]
pub fn road_stop_tiles_for_station(
    map: &Map,
    stations: &[Station],
    kind: VehicleKind,
    station: TileCoord,
    from: TileCoord,
) -> Vec<TileCoord> {
    let mut tiles: Vec<_> = road_stop_candidates(map, stations, kind, station).collect();
    tiles.sort_unstable_by_key(|&pos| road_stop_order(pos, from));
    tiles.dedup();
    tiles
}

fn road_stop_order(pos: TileCoord, from: TileCoord) -> (u32, i32, i32) {
    (
        pos.x.abs_diff(from.x) + pos.y.abs_diff(from.y),
        pos.y,
        pos.x,
    )
}

fn road_stop_candidates<'a>(
    map: &'a Map,
    stations: &'a [Station],
    kind: VehicleKind,
    station: TileCoord,
) -> impl Iterator<Item = TileCoord> + 'a {
    let expected = match kind {
        VehicleKind::Truck => Some(2),
        VehicleKind::Bus | VehicleKind::Tram => Some(3),
        _ => None,
    };
    let logical = stations.iter().find(|s| s.covers_tile(station));
    std::iter::once(station)
        .chain(logical.map(|s| s.pos))
        .chain(
            logical
                .into_iter()
                .flat_map(|s| s.joined_tiles.iter().copied()),
        )
        .filter(move |&pos| {
            map.get(pos).is_some_and(|tile| {
                tile.kind == TileKind::Station
                    && Some(super::station_type_from_m6(tile.m6)) == expected
            })
        })
}

/// Destino de movimiento según tipo de vehículo y orden.
///
/// Bus/camión: una parada física del tipo correcto. Las órdenes conservan el
/// ancla lógica; `YapfRoad` termina en una parada de esa identidad y tipo.
/// Tren: la tesela de parada en la plataforma (`GetTrainStopLocation` simplificado).
#[must_use]
pub fn resolve_order_destination(map: &Map, kind: VehicleKind, order: VehicleOrder) -> TileCoord {
    resolve_order_destination_from(map, kind, order, order.destination())
}

/// Como [`resolve_order_destination`], eligiendo el andén alineado con `from`
/// cuando la orden es una estación rail multi-vía.
#[must_use]
pub fn resolve_order_destination_from(
    map: &Map,
    kind: VehicleKind,
    order: VehicleOrder,
    from: TileCoord,
) -> TileCoord {
    resolve_order_destination_from_with_stations(map, &[], kind, order, from)
}

/// Como `resolve_order_destination_from`, usando el estado lógico de las
/// estaciones para resolver todos los muelles unidos de una misma parada.
///
/// La variante legacy sólo conoce la tesela ancla de la orden. Eso alcanza para
/// un muelle aislado, pero en una estación unida desde SAV puede haber varias
/// huellas físicas y el amarre correcto depende de la posición actual del
/// barco.
#[must_use]
pub fn resolve_order_destination_from_with_stations(
    map: &Map,
    stations: &[Station],
    kind: VehicleKind,
    order: VehicleOrder,
    from: TileCoord,
) -> TileCoord {
    match (kind, order) {
        (
            VehicleKind::Train,
            VehicleOrder::Station {
                station,
                stop_location,
                ..
            },
        ) => {
            // Sin longitud de consist aquí (pathfinding pre-spawn); Middle/OSL de la orden.
            super::geometry::rail_station_stop_tile_for_approach_osl(
                map,
                station,
                from,
                stop_location,
                0,
            )
            .or_else(|| rail_station_approach_tile(map, station))
            .or_else(|| rail_station_stop_tile_for_approach(map, station, from))
            .unwrap_or(station)
        }
        (VehicleKind::Train, VehicleOrder::Waypoint { waypoint, .. }) => waypoint,
        (VehicleKind::Ship, VehicleOrder::Station { station, .. }) => {
            ship_docking_tile_for_station(map, stations, station, from).unwrap_or(station)
        }
        (VehicleKind::Ship, VehicleOrder::Depot { depot, .. }) => {
            crate::depot::canonical_depot_tile_for_vehicle(map, depot, VehicleKind::Ship)
        }
        (_, VehicleOrder::Depot { depot, .. }) => depot,
        (
            VehicleKind::Truck | VehicleKind::Bus | VehicleKind::Tram,
            VehicleOrder::Station { station, .. },
        ) => road_stop_candidates(map, stations, kind, station)
            .min_by_key(|&pos| road_stop_order(pos, from))
            .unwrap_or(station),
        (_, order) => order.destination(),
    }
}

/// Destino aéreo de una orden de estación (apron/loading del aeropuerto).
#[must_use]
pub fn resolve_aircraft_station_dest(
    stations: &[Station],
    map: &Map,
    station_pos: TileCoord,
) -> TileCoord {
    stations
        .iter()
        .find(|s| s.has_airport_facility() && s.covers_tile(station_pos))
        .map_or(station_pos, |s| {
            crate::airport::airport_loading_tile(s, map)
        })
}
