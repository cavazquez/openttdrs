//! Codec ORDL simétrico: constantes, flags, wire format y header (#149).
//!
//! No maneja `current_order` ni resolución de pools `ORDL`/`ORDR`
//! (eso vive en [`super::orders`]).

use std::collections::HashMap;

use crate::cargo::CargoType;
#[cfg(test)]
use crate::map::coord_to_linear_index;
use crate::map::{TileCoord, coord_from_linear_index};
use crate::vehicle::{
    OrderConditionComparator, OrderConditionKind, OrderLoadType, OrderNonStop, OrderStopLocation,
    OrderUnloadType, VehicleOrder,
};

use super::SavError;
use super::entities::{SavDepot, SavStationIndex};
use super::write::codec::write_str;

/// Tipos de orden relevantes (`order_type.h` en `OpenTTD`).
pub(crate) const OT_NOTHING: u8 = 0;
pub(crate) const OT_GOTO_STATION: u8 = 1;
pub(crate) const OT_GOTO_DEPOT: u8 = 2;
/// Orden implícita insertada al visitar estación (`OT_IMPLICIT`).
pub(crate) const OT_IMPLICIT: u8 = 4;
pub(crate) const OT_GOTO_WAYPOINT: u8 = 6;
pub(crate) const OT_CONDITIONAL: u8 = 7;

/// Sentinel `Order::refit_cargo` para autorefit durante la carga en estación.
pub(crate) const CARGO_AUTO_REFIT: u8 = 0xFD;
/// Sentinel `Order::refit_cargo` que indica que la orden no refita.
pub(crate) const CARGO_NO_REFIT: u8 = 0xFF;

/// Traduce el byte de refit de ORDL conservando los IDs vanilla templados y
/// los slots globales custom. Los IDs 11..30 dependen del clima y siguen
/// requiriendo la tabla de cargos del save para no confundirlos entre mapas.
#[must_use]
pub(crate) fn cargo_from_order_refit_id(id: u8) -> Option<CargoType> {
    CargoType::from_temperate_id(id).or_else(|| {
        (id >= crate::cargo::CUSTOM_CARGO_OFFSET)
            .then(|| CargoType::from_cargo_id(id))
            .flatten()
    })
}

pub(crate) const OTTD_DEPOT_SERVICE: u8 = 1 << 0;
pub(crate) const OTTD_DEPOT_PART_OF_ORDERS: u8 = 1 << 1;
pub(crate) const OTTD_DEPOT_HALT: u8 = 1 << 3;
const OTTD_DEPOT_NEAREST: u8 = 1 << 4;
/// `OrderDepotActionFlag::Unbunch` is bit 2 of the action flags stored at bit 3.
pub(crate) const OTTD_DEPOT_UNBUNCH: u8 = 1 << 5;

/// `OrderUnloadType::NoUnload` en bits 0–2 de `flags`.
pub(crate) const OTTD_UNLOAD_NO_UNLOAD: u8 = 4;
/// `OrderUnloadType::Unload` en bits 0–2.
pub(crate) const OTTD_UNLOAD: u8 = 1;
/// `OrderUnloadType::Transfer` en bits 0–2.
pub(crate) const OTTD_UNLOAD_TRANSFER: u8 = 2;
/// `OrderLoadType::FullLoad` / `FullLoadAny` en bits 4–6 de `flags`.
pub(crate) const OTTD_LOAD_FULL: u8 = 2;
pub(crate) const OTTD_LOAD_FULL_ANY: u8 = 3;
/// `OrderLoadType::NoLoad` en bits 4–6.
pub(crate) const OTTD_LOAD_NO_LOAD: u8 = 4;
/// `Order::IsWaitTimetabled` en órdenes no condicionales.
pub(crate) const OTTD_WAIT_TIMETABLED: u8 = 1 << 3;
/// `Order::IsTravelTimetabled` en órdenes no condicionales.
pub(crate) const OTTD_TRAVEL_TIMETABLED: u8 = 1 << 7;
/// `OrderNonStopFlag::NoIntermediate` en bit 6 de `type`.
pub(crate) const OTTD_NON_STOP_NO_INTERMEDIATE: u8 = 1 << 6;
/// `OrderStopLocation` en bits 4–5 de `type` (`order_base.h` Get/SetStopLocation).
pub(crate) const OTTD_STOP_LOCATION_SHIFT: u8 = 4;
pub(crate) const OTTD_STOP_LOCATION_MASK: u8 = 0x3 << OTTD_STOP_LOCATION_SHIFT;

/// Bytes por orden en el wire ORDL moderno:
/// `type(1) | flags(1) | dest(2) | refit(1) | wait(2) | travel(2) | max_speed(2)`.
pub(crate) const ORDER_WIRE_LEN: usize = 11;

/// Orden cruda decodificada del save (`Order::type` + `dest` + `flags` + refit + horario).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SavOrder {
    pub order_type: u8,
    pub dest: u16,
    /// Cargo de refit de la orden; `None` representa `CARGO_NO_REFIT` o
    /// `CARGO_AUTO_REFIT` (este último se distingue en [`Self::auto_refit`]).
    ///
    /// El wire conserva los IDs vanilla y los slots globales custom que puede
    /// representar el runtime. Los IDs dependientes del clima sin entrada en
    /// la tabla local siguen siendo un residual explícito.
    pub refit_cargo: Option<CargoType>,
    /// La orden usa el sentinel `CARGO_AUTO_REFIT` (0xFD).
    pub auto_refit: bool,
    /// Byte `Order::flags` (`order_base.h`: unload bits 0–2, load bits 4–6).
    pub flags: u8,
    /// `Order::wait_time` (ticks).
    pub wait_time: u16,
    /// `Order::travel_time` (ticks).
    pub travel_time: u16,
    /// `Order::max_speed` (`UINT16_MAX` = sin límite).
    pub max_speed: u16,
}

/// Flags de parada de estación decodificados del wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StationOrderFlags {
    pub load_type: OrderLoadType,
    pub unload_type: OrderUnloadType,
    pub non_stop: OrderNonStop,
    pub stop_location: OrderStopLocation,
}

#[must_use]
pub(crate) fn station_flags_from_sav(order_type: u8, flags: u8) -> StationOrderFlags {
    let unload = flags & 0x07;
    let load = (flags >> 4) & 0x07;
    let non_stop = if order_type & OTTD_NON_STOP_NO_INTERMEDIATE != 0 {
        OrderNonStop::NonStopDestination
    } else {
        OrderNonStop::StopAtIntermediate
    };
    let stop_location = OrderStopLocation::from_u8(
        (order_type & OTTD_STOP_LOCATION_MASK) >> OTTD_STOP_LOCATION_SHIFT,
    );
    StationOrderFlags {
        load_type: match load {
            OTTD_LOAD_FULL => OrderLoadType::FullLoad,
            OTTD_LOAD_FULL_ANY => OrderLoadType::FullLoadAny,
            OTTD_LOAD_NO_LOAD => OrderLoadType::NoLoad,
            _ => OrderLoadType::LoadIfPossible,
        },
        unload_type: match unload {
            OTTD_UNLOAD => OrderUnloadType::Unload,
            OTTD_UNLOAD_TRANSFER => OrderUnloadType::Transfer,
            OTTD_UNLOAD_NO_UNLOAD => OrderUnloadType::NoUnload,
            _ => OrderUnloadType::UnloadIfPossible,
        },
        non_stop,
        stop_location,
    }
}

#[must_use]
#[allow(dead_code)]
pub(crate) fn stop_flags_from_sav(flags: u8) -> (bool, bool) {
    let parsed = station_flags_from_sav(OT_GOTO_STATION, flags);
    (
        matches!(
            parsed.load_type,
            OrderLoadType::FullLoad | OrderLoadType::FullLoadAny
        ),
        parsed.unload_type == OrderUnloadType::NoUnload,
    )
}

#[must_use]
pub(crate) fn station_flags_to_sav(order: &VehicleOrder) -> (u8, u8) {
    let VehicleOrder::Station {
        load_type,
        unload_type,
        non_stop,
        stop_location,
        ..
    } = *order
    else {
        return (OT_GOTO_STATION, 0);
    };
    let mut order_type = OT_GOTO_STATION;
    if non_stop == OrderNonStop::NonStopDestination {
        order_type |= OTTD_NON_STOP_NO_INTERMEDIATE;
    }
    order_type |= (stop_location.as_u8() << OTTD_STOP_LOCATION_SHIFT) & OTTD_STOP_LOCATION_MASK;
    let mut flags = 0u8;
    flags |= match unload_type {
        OrderUnloadType::UnloadIfPossible => 0,
        OrderUnloadType::Unload => OTTD_UNLOAD,
        OrderUnloadType::Transfer => OTTD_UNLOAD_TRANSFER,
        OrderUnloadType::NoUnload => OTTD_UNLOAD_NO_UNLOAD,
    };
    flags |= match load_type {
        OrderLoadType::LoadIfPossible => 0,
        OrderLoadType::FullLoad => OTTD_LOAD_FULL << 4,
        OrderLoadType::FullLoadAny => OTTD_LOAD_FULL_ANY << 4,
        OrderLoadType::NoLoad => OTTD_LOAD_NO_LOAD << 4,
    };
    if order.wait_ticks() != 0 {
        flags |= OTTD_WAIT_TIMETABLED;
    }
    if order.travel_ticks() != 0 {
        flags |= OTTD_TRAVEL_TIMETABLED;
    }
    (order_type, flags)
}

#[must_use]
#[allow(dead_code)]
pub(crate) fn stop_flags_to_sav(full_load: bool, no_unload: bool) -> u8 {
    let mut flags = 0u8;
    if full_load {
        flags |= OTTD_LOAD_FULL << 4;
    }
    if no_unload {
        flags |= OTTD_UNLOAD_NO_UNLOAD;
    }
    flags
}

#[must_use]
pub(crate) fn depot_flags_to_sav(stop: bool, unbunch: bool) -> u8 {
    let mut flags = OTTD_DEPOT_PART_OF_ORDERS;
    if unbunch {
        // Mandatory depot visit for unbunching, without Service or Halt.
        flags |= OTTD_DEPOT_UNBUNCH;
    } else if stop {
        flags |= OTTD_DEPOT_HALT;
    } else {
        flags |= OTTD_DEPOT_SERVICE;
    }
    flags
}

/// `true` = detener en depósito (halt o sin service).
#[must_use]
pub(crate) fn depot_stop_from_sav(flags: u8) -> bool {
    let halt = flags & OTTD_DEPOT_HALT != 0;
    let service = flags & OTTD_DEPOT_SERVICE != 0;
    let unbunch = flags & OTTD_DEPOT_UNBUNCH != 0;
    (halt || !service) && !unbunch
}

#[must_use]
pub(crate) fn depot_unbunch_from_sav(flags: u8) -> bool {
    flags & OTTD_DEPOT_UNBUNCH != 0
}

/// Empaqueta campos en el layout ORDL de 11 bytes.
#[must_use]
pub(crate) fn encode_order_wire(
    order_type: u8,
    flags: u8,
    dest: u16,
    refit: u8,
    wait_time: u16,
    travel_time: u16,
    max_speed: u16,
) -> [u8; ORDER_WIRE_LEN] {
    let mut out = [0u8; ORDER_WIRE_LEN];
    out[0] = order_type;
    out[1] = flags;
    out[2..4].copy_from_slice(&dest.to_be_bytes());
    out[4] = refit;
    out[5..7].copy_from_slice(&wait_time.to_be_bytes());
    out[7..9].copy_from_slice(&travel_time.to_be_bytes());
    out[9..11].copy_from_slice(&max_speed.to_be_bytes());
    out
}

/// Desempaqueta `type`/`flags`/`dest`/`refit`/horario del wire.
#[must_use]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn decode_order_wire(bytes: &[u8]) -> Option<(SavOrder, u8)> {
    if bytes.len() < ORDER_WIRE_LEN {
        return None;
    }
    let wait_time = u16::from_be_bytes([bytes[5], bytes[6]]);
    let travel_time = u16::from_be_bytes([bytes[7], bytes[8]]);
    let max_speed = u16::from_be_bytes([bytes[9], bytes[10]]);
    Some((
        SavOrder {
            order_type: bytes[0],
            flags: bytes[1],
            dest: u16::from_be_bytes([bytes[2], bytes[3]]),
            refit_cargo: (bytes[4] != CARGO_NO_REFIT && bytes[4] != CARGO_AUTO_REFIT)
                .then(|| cargo_from_order_refit_id(bytes[4]))
                .flatten(),
            auto_refit: bytes[4] == CARGO_AUTO_REFIT,
            wait_time,
            travel_time,
            max_speed,
        },
        bytes[4],
    ))
}

/// Codifica una [`VehicleOrder`] al wire ORDL.
///
/// `station_id` resuelve el índice STNN de una tesela de estación/waypoint.
#[must_use]
#[allow(clippy::too_many_lines)]
#[cfg(test)]
pub(crate) fn encode_vehicle_order(
    order: &VehicleOrder,
    station_id: impl Fn(TileCoord) -> Option<u16>,
    map_w: u32,
) -> Option<[u8; ORDER_WIRE_LEN]> {
    encode_vehicle_order_with_depot_resolver(order, station_id, |depot| {
        u16::try_from(coord_to_linear_index(depot, map_w)?).ok()
    })
}

#[must_use]
#[allow(clippy::too_many_lines)]
pub(crate) fn encode_vehicle_order_with_depot_resolver(
    order: &VehicleOrder,
    station_id: impl Fn(TileCoord) -> Option<u16>,
    depot_id: impl Fn(TileCoord) -> Option<u16>,
) -> Option<[u8; ORDER_WIRE_LEN]> {
    let wire_max_speed = |limit: u16| -> u16 { if limit == 0 { u16::MAX } else { limit } };
    let (order_type, dest, flags, refit, wait_time, travel_time, max_speed) = match *order {
        VehicleOrder::Station {
            station,
            wait_ticks,
            travel_ticks,
            max_speed,
            implicit,
            refit_cargo,
            auto_refit,
            ..
        } => {
            let id = station_id(station)?;
            let refit = if implicit {
                CARGO_NO_REFIT
            } else if auto_refit {
                CARGO_AUTO_REFIT
            } else {
                refit_cargo.map_or(CARGO_NO_REFIT, CargoType::temperate_id)
            };
            if implicit {
                (
                    OT_IMPLICIT,
                    id,
                    0,
                    refit,
                    u16::try_from(wait_ticks).unwrap_or(u16::MAX),
                    u16::try_from(travel_ticks).unwrap_or(u16::MAX),
                    wire_max_speed(max_speed),
                )
            } else {
                let (order_type, flags) = station_flags_to_sav(order);
                (
                    order_type,
                    id,
                    flags,
                    refit,
                    u16::try_from(wait_ticks).unwrap_or(u16::MAX),
                    u16::try_from(travel_ticks).unwrap_or(u16::MAX),
                    wire_max_speed(max_speed),
                )
            }
        }
        VehicleOrder::Waypoint {
            waypoint,
            travel_ticks,
            max_speed,
        } => {
            let id = station_id(waypoint)?;
            let flags = if travel_ticks != 0 {
                OTTD_TRAVEL_TIMETABLED
            } else {
                0
            };
            (
                OT_GOTO_WAYPOINT,
                id,
                flags,
                0xFF,
                0,
                u16::try_from(travel_ticks).unwrap_or(u16::MAX),
                wire_max_speed(max_speed),
            )
        }
        VehicleOrder::Depot {
            depot,
            stop,
            refit_cargo,
            wait_ticks,
            travel_ticks,
            unbunch,
        } => {
            let nearest = depot == VehicleOrder::NEAREST_DEPOT;
            let id = if nearest { u16::MAX } else { depot_id(depot)? };
            let refit = refit_cargo.map_or(0xFF, CargoType::temperate_id);
            (
                if nearest {
                    OT_GOTO_DEPOT
                } else {
                    OT_GOTO_DEPOT | OTTD_NON_STOP_NO_INTERMEDIATE
                },
                id,
                depot_flags_to_sav(stop, unbunch) | if nearest { OTTD_DEPOT_NEAREST } else { 0 },
                refit,
                u16::try_from(wait_ticks).unwrap_or(u16::MAX),
                u16::try_from(travel_ticks).unwrap_or(u16::MAX),
                u16::MAX,
            )
        }
        VehicleOrder::Conditional {
            condition,
            comparator,
            value,
            jump_to,
        } => {
            let comparator = condition.legacy_comparator().unwrap_or(comparator).as_u8();
            let order_type = OT_CONDITIONAL | (comparator << 5);
            let flags = u8::try_from(jump_to.min(255)).unwrap_or(255);
            let var = u16::from(condition.as_u8()) << 11;
            let dest = var | (value & 0x07FF);
            (order_type, dest, flags, 0xFF, 0, 0, u16::MAX)
        }
        VehicleOrder::Tile(_) => return None,
    };
    Some(encode_order_wire(
        order_type,
        flags,
        dest,
        refit,
        wait_time,
        travel_time,
        max_speed,
    ))
}

/// Convierte órdenes del save a destinos jugables (estación/waypoint/depósito/condicional).
#[must_use]
#[allow(clippy::too_many_lines)]
#[cfg(test)]
pub(crate) fn vehicle_orders_from_sav(
    sav_orders: &[SavOrder],
    stations: &HashMap<u32, SavStationIndex>,
    map_w: u32,
) -> Vec<VehicleOrder> {
    decode_vehicle_orders(sav_orders, stations, |_| None, map_w)
}

/// `OpenTTD` uses `DepotID` for ground/water vehicles and `StationID` for hangars.
#[must_use]
pub(crate) fn vehicle_orders_from_sav_with_depots(
    sav_orders: &[SavOrder],
    stations: &HashMap<u32, SavStationIndex>,
    depots: &[SavDepot],
    kind: crate::VehicleKind,
    map_w: u32,
) -> Vec<VehicleOrder> {
    decode_vehicle_orders(
        sav_orders,
        stations,
        |id| {
            if kind == crate::VehicleKind::Aircraft {
                stations.get(&u32::from(id)).map(|station| station.pos)
            } else {
                depots
                    .iter()
                    .find(|depot| depot.depot_id == id)
                    .map(|depot| depot.tile)
            }
        },
        map_w,
    )
}

#[allow(clippy::too_many_lines)]
fn decode_vehicle_orders(
    sav_orders: &[SavOrder],
    stations: &HashMap<u32, SavStationIndex>,
    depot_for_dest: impl Fn(u16) -> Option<TileCoord>,
    map_w: u32,
) -> Vec<VehicleOrder> {
    let station_for_dest = |dest: u16| {
        stations.get(&u32::from(dest)).or_else(|| {
            // Algunos saves modernos con una sola estación conservan el destino
            // como 0 aunque el pool `STNN` empieza en 1. No adivinar cuando hay
            // más de una estación: ahí el ID exacto sigue siendo obligatorio.
            (stations.len() == 1)
                .then(|| stations.values().next())
                .flatten()
        })
    };
    let mut out = Vec::new();
    for order in sav_orders {
        let ot = order.order_type & 0x0F;
        match ot {
            OT_GOTO_STATION | OT_IMPLICIT => {
                if let Some(st) = station_for_dest(order.dest) {
                    let parsed = station_flags_from_sav(order.order_type, order.flags);
                    let limit = if order.max_speed == 0 || order.max_speed == u16::MAX {
                        0
                    } else {
                        order.max_speed
                    };
                    if st.is_waypoint {
                        let travel_ticks = if order.flags & OTTD_TRAVEL_TIMETABLED != 0 {
                            order.travel_time
                        } else {
                            0
                        };
                        out.push(VehicleOrder::Waypoint {
                            waypoint: st.pos,
                            travel_ticks: u32::from(travel_ticks),
                            max_speed: limit,
                        });
                    } else if ot == OT_IMPLICIT {
                        out.push(VehicleOrder::implicit(st.pos).with_max_speed(limit));
                    } else {
                        let wait_ticks = if order.flags & OTTD_WAIT_TIMETABLED != 0 {
                            order.wait_time
                        } else {
                            0
                        };
                        let travel_ticks = if order.flags & OTTD_TRAVEL_TIMETABLED != 0 {
                            order.travel_time
                        } else {
                            0
                        };
                        out.push(VehicleOrder::Station {
                            station: st.pos,
                            load_type: parsed.load_type,
                            unload_type: parsed.unload_type,
                            non_stop: parsed.non_stop,
                            stop_location: parsed.stop_location,
                            wait_ticks: u32::from(wait_ticks),
                            travel_ticks: u32::from(travel_ticks),
                            max_speed: limit,
                            refit_cargo: order.refit_cargo,
                            auto_refit: order.auto_refit,
                            implicit: false,
                        });
                    }
                }
            }
            OT_GOTO_WAYPOINT => {
                if let Some(st) = station_for_dest(order.dest) {
                    let limit = if order.max_speed == 0 || order.max_speed == u16::MAX {
                        0
                    } else {
                        order.max_speed
                    };
                    out.push(VehicleOrder::Waypoint {
                        waypoint: st.pos,
                        travel_ticks: u32::from(order.travel_time),
                        max_speed: limit,
                    });
                }
            }
            OT_GOTO_DEPOT => {
                // El bit NearestDepot usa un destino inválido. No interpretar
                // 0xffff como la última casilla de un mapa de 256×256.
                let pos = if order.flags & OTTD_DEPOT_NEAREST != 0 {
                    VehicleOrder::NEAREST_DEPOT
                } else {
                    depot_for_dest(order.dest)
                        .or_else(|| coord_from_linear_index(u64::from(order.dest), map_w))
                        .unwrap_or(TileCoord::new(0, 0))
                };
                let mut depot_order = if depot_unbunch_from_sav(order.flags) {
                    VehicleOrder::Depot {
                        depot: pos,
                        stop: false,
                        wait_ticks: 0,
                        travel_ticks: 0,
                        refit_cargo: order.refit_cargo,
                        unbunch: true,
                    }
                } else if depot_stop_from_sav(order.flags) {
                    VehicleOrder::Depot {
                        depot: pos,
                        stop: true,
                        wait_ticks: 0,
                        travel_ticks: 0,
                        refit_cargo: order.refit_cargo,
                        unbunch: false,
                    }
                } else {
                    VehicleOrder::Depot {
                        depot: pos,
                        stop: false,
                        wait_ticks: 0,
                        travel_ticks: 0,
                        refit_cargo: order.refit_cargo,
                        unbunch: false,
                    }
                };
                depot_order = depot_order
                    .with_wait_ticks(u32::from(order.wait_time))
                    .unwrap_or(depot_order)
                    .with_travel_ticks(u32::from(order.travel_time));
                out.push(depot_order);
            }
            OT_CONDITIONAL => {
                let comparator = OrderConditionComparator::from_u8((order.order_type >> 5) & 0x07);
                let value = order.dest & 0x07FF;
                let jump_to = usize::from(order.flags);
                let condition = OrderConditionKind::from_u8(((order.dest >> 11) & 0x1F) as u8);
                // Compat: saves antiguos sin variable empaquetada usaban solo comparator.
                let condition = if (order.dest >> 11) == 0
                    && matches!(
                        comparator,
                        OrderConditionComparator::MoreThan | OrderConditionComparator::LessThan
                    )
                    && value <= 100
                {
                    match comparator {
                        OrderConditionComparator::MoreThan => OrderConditionKind::CargoLoadAbove,
                        OrderConditionComparator::LessThan => OrderConditionKind::CargoLoadBelow,
                        _ => condition,
                    }
                } else {
                    condition
                };
                out.push(VehicleOrder::conditional_with(
                    condition, comparator, value, jump_to,
                ));
            }
            _ => {}
        }
    }
    out
}

/// Header SL del struct anidado `orders` del chunk ORDL.
///
/// # Errors
///
/// Falla si algún string del header no cabe en gamma.
pub(crate) fn append_ordl_orders_header(header: &mut Vec<u8>) -> Result<(), SavError> {
    header.push(0x1B); // STRUCT | HAS_LENGTH
    write_str("orders", header)?;
    header.push(0); // fin lista top-level → subcampos de orders
    header.push(2);
    write_str("type", header)?;
    header.push(2);
    write_str("flags", header)?;
    header.push(4);
    write_str("dest", header)?;
    header.push(2);
    write_str("refit_cargo", header)?;
    header.push(4);
    write_str("wait_time", header)?;
    header.push(4);
    write_str("travel_time", header)?;
    header.push(4);
    write_str("max_speed", header)?;
    header.push(0);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::map::TileCoord;

    #[test]
    fn stop_flags_roundtrip() {
        assert_eq!(
            stop_flags_from_sav(stop_flags_to_sav(false, false)),
            (false, false)
        );
        assert_eq!(
            stop_flags_from_sav(stop_flags_to_sav(true, false)),
            (true, false)
        );
        assert_eq!(
            stop_flags_from_sav(stop_flags_to_sav(false, true)),
            (false, true)
        );
        assert_eq!(
            stop_flags_from_sav(stop_flags_to_sav(true, true)),
            (true, true)
        );
        // El helper booleano considera ambos modos como carga completa.
        assert!(stop_flags_from_sav(OTTD_LOAD_FULL_ANY << 4).0);
    }

    #[test]
    fn station_flags_preserve_transfer_no_load_and_timetable() {
        use crate::vehicle::OrderNonStop;
        let flags = station_flags_from_sav(
            OT_GOTO_STATION | OTTD_NON_STOP_NO_INTERMEDIATE,
            (OTTD_LOAD_NO_LOAD << 4) | OTTD_UNLOAD_TRANSFER,
        );
        assert_eq!(flags.load_type, OrderLoadType::NoLoad);
        assert_eq!(flags.unload_type, OrderUnloadType::Transfer);
        assert_eq!(flags.non_stop, OrderNonStop::NonStopDestination);

        let order = VehicleOrder::station_with_load_unload_flags(
            TileCoord::new(2, 2),
            false,
            false,
            true,
            false,
            true,
            OrderNonStop::StopAtIntermediate,
        )
        .with_wait_ticks(120)
        .unwrap()
        .with_travel_ticks(240);
        let wire = encode_vehicle_order(&order, |_| Some(3), 64).unwrap();
        let (sav, _) = decode_order_wire(&wire).unwrap();
        assert_eq!(sav.wait_time, 120);
        assert_eq!(sav.travel_time, 240);
        let mut stations = HashMap::new();
        stations.insert(
            3,
            SavStationIndex {
                pos: TileCoord::new(2, 2),
                owner: crate::company::CompanyId::PLAYER.0,
                is_waypoint: false,
                facilities: 1,
                name: None,
                string_id: None,
                build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
                town_id: None,
                airport_type: 0,
                airport_w: 0,
                airport_h: 0,
                airport_layout: 0,
                airport_rotation: 0,
                airport_blocks: 0,
                airport_persistent_storage_id: None,
            },
        );
        let decoded = vehicle_orders_from_sav(&[sav], &stations, 64);
        assert_eq!(decoded, vec![order]);
    }

    #[test]
    fn full_load_any_flag_is_not_collapsed_to_full_load() {
        let flags = station_flags_from_sav(OT_GOTO_STATION, OTTD_LOAD_FULL_ANY << 4);
        assert_eq!(flags.load_type, OrderLoadType::FullLoadAny);
    }

    #[test]
    fn all_station_load_unload_types_roundtrip_ordl_flags() {
        let load_types = [
            OrderLoadType::LoadIfPossible,
            OrderLoadType::FullLoad,
            OrderLoadType::FullLoadAny,
            OrderLoadType::NoLoad,
        ];
        let unload_types = [
            OrderUnloadType::UnloadIfPossible,
            OrderUnloadType::Unload,
            OrderUnloadType::Transfer,
            OrderUnloadType::NoUnload,
        ];

        for load_type in load_types {
            for unload_type in unload_types {
                let order = VehicleOrder::station_with_types(
                    TileCoord::new(2, 2),
                    load_type,
                    unload_type,
                    OrderNonStop::NonStopDestination,
                );
                let wire = encode_vehicle_order(&order, |_| Some(7), 64).unwrap();
                let (sav, _) = decode_order_wire(&wire).unwrap();
                let decoded = station_flags_from_sav(sav.order_type, sav.flags);
                assert_eq!(decoded.load_type, load_type);
                assert_eq!(decoded.unload_type, unload_type);
            }
        }
    }

    #[test]
    fn depot_flags_roundtrip() {
        assert!(depot_stop_from_sav(depot_flags_to_sav(true, false)));
        assert!(!depot_stop_from_sav(depot_flags_to_sav(false, false)));
    }

    #[test]
    fn nearest_hangar_in_kale_roundtrips_without_a_fixed_tile() {
        // Avión 27 de Kale, lista 10. La visita se hace al hangar más
        // cercano y desempareja los aviones con órdenes compartidas.
        let wire = encode_order_wire(2, 50, u16::MAX, 0xff, 0, 0, u16::MAX);
        let (raw, _) = decode_order_wire(&wire).unwrap();
        for width in [64, 256, 512] {
            let orders = vehicle_orders_from_sav_with_depots(
                &[raw],
                &HashMap::new(),
                &[],
                crate::VehicleKind::Aircraft,
                width,
            );
            assert_eq!(orders[0].destination(), VehicleOrder::NEAREST_DEPOT);
            assert!(orders[0].depot_unbunch());
            assert_eq!(
                encode_vehicle_order_with_depot_resolver(&orders[0], |_| None, |_| None),
                Some(wire)
            );
        }
    }

    #[test]
    fn native_kale_unbunch_order_resolves_depot_pool_and_keeps_running() {
        let pos = TileCoord::new(118, 78);
        let depot = SavDepot {
            depot_id: 58,
            tile: pos,
            town_id: None,
            town_cn: 0,
            name: String::new(),
            build_date: 0,
        };
        // Kale bus 1888: type=66, flags=34, destination=58 from ORDL/DEPT.
        let raw = SavOrder {
            order_type: 66,
            flags: 34,
            dest: 58,
            refit_cargo: None,
            auto_refit: false,
            wait_time: 0,
            travel_time: 0,
            max_speed: u16::MAX,
        };
        let orders = vehicle_orders_from_sav_with_depots(
            &[raw],
            &HashMap::new(),
            &[depot],
            crate::VehicleKind::Bus,
            256,
        );
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0].destination(), pos);
        assert!(orders[0].depot_unbunch());
        assert!(!orders[0].depot_stops());
        let bytes = encode_vehicle_order_with_depot_resolver(
            &orders[0],
            |_| None,
            |tile| (tile == pos).then_some(58),
        )
        .unwrap();
        let (encoded, _) = decode_order_wire(&bytes).unwrap();
        assert_eq!(encoded.dest, 58);
        assert_eq!(encoded.flags, 34);
        assert_eq!(encoded.order_type, 66);
        // Action bit 4 belongs to NearestDepot, never to Unbunch.
        assert!(!depot_unbunch_from_sav(18));
    }

    #[test]
    fn native_nonstop_flag_keeps_kale_buses_from_stopping_at_intermediate_stations() {
        assert_eq!(
            station_flags_from_sav(97, 0).non_stop,
            OrderNonStop::NonStopDestination
        );
        assert_eq!(
            station_flags_from_sav(33, 0).non_stop,
            OrderNonStop::StopAtIntermediate
        );
        for (mode, bit) in [
            (OrderNonStop::NonStopDestination, 64),
            (OrderNonStop::StopAtIntermediate, 0),
        ] {
            let order = VehicleOrder::station_with_types(
                TileCoord::new(4, 4),
                OrderLoadType::LoadIfPossible,
                OrderUnloadType::UnloadIfPossible,
                mode,
            );
            assert_eq!(station_flags_to_sav(&order).0 & 64, bit);
        }
    }

    #[test]
    fn station_wire_roundtrip_preserves_flags() {
        let order = VehicleOrder::station_with_flags(TileCoord::new(3, 4), true, true);
        let wire = encode_vehicle_order(&order, |_| Some(1), 64).unwrap();
        let (sav, refit) = decode_order_wire(&wire).unwrap();
        assert_eq!(sav.order_type & 0x0F, OT_GOTO_STATION);
        assert_eq!(sav.dest, 1);
        assert_eq!(refit, 0xFF);
        let mut stations = HashMap::new();
        stations.insert(
            1,
            SavStationIndex {
                pos: TileCoord::new(3, 4),
                owner: crate::company::CompanyId::PLAYER.0,
                is_waypoint: false,
                facilities: 1,
                name: None,
                string_id: None,
                build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
                town_id: None,
                airport_type: 0,
                airport_w: 0,
                airport_h: 0,
                airport_layout: 0,
                airport_rotation: 0,
                airport_blocks: 0,
                airport_persistent_storage_id: None,
            },
        );
        let decoded = vehicle_orders_from_sav(&[sav], &stations, 64);
        assert_eq!(decoded, vec![order]);
    }

    #[test]
    fn station_refit_and_auto_refit_use_open_ttd_sentinels() {
        let station = TileCoord::new(3, 4);
        let mut stations = HashMap::new();
        stations.insert(
            1,
            SavStationIndex {
                pos: station,
                owner: crate::company::CompanyId::PLAYER.0,
                is_waypoint: false,
                facilities: 1,
                name: None,
                string_id: None,
                build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
                town_id: None,
                airport_type: 0,
                airport_w: 0,
                airport_h: 0,
                airport_layout: 0,
                airport_rotation: 0,
                airport_blocks: 0,
                airport_persistent_storage_id: None,
            },
        );
        let manual = VehicleOrder::station_with_refit(
            station,
            OrderLoadType::LoadIfPossible,
            OrderUnloadType::UnloadIfPossible,
            OrderNonStop::NonStopDestination,
            Some(CargoType::Coal),
            false,
        );
        let automatic = VehicleOrder::station_with_refit(
            station,
            OrderLoadType::LoadIfPossible,
            OrderUnloadType::UnloadIfPossible,
            OrderNonStop::NonStopDestination,
            None,
            true,
        );
        let manual_wire = encode_vehicle_order(&manual, |_| Some(1), 64).unwrap();
        assert_eq!(manual_wire[4], CargoType::Coal.temperate_id());
        let (manual_sav, _) = decode_order_wire(&manual_wire).unwrap();
        assert!(!manual_sav.auto_refit);
        assert_eq!(
            vehicle_orders_from_sav(&[manual_sav], &stations, 64),
            vec![manual]
        );

        let automatic_wire = encode_vehicle_order(&automatic, |_| Some(1), 64).unwrap();
        assert_eq!(automatic_wire[4], CARGO_AUTO_REFIT);
        let (automatic_sav, _) = decode_order_wire(&automatic_wire).unwrap();
        assert!(automatic_sav.auto_refit);
        assert_eq!(
            vehicle_orders_from_sav(&[automatic_sav], &stations, 64),
            vec![automatic]
        );

        let custom = VehicleOrder::station_with_refit(
            station,
            OrderLoadType::LoadIfPossible,
            OrderUnloadType::UnloadIfPossible,
            OrderNonStop::NonStopDestination,
            Some(CargoType::Custom(32)),
            false,
        );
        let custom_wire = encode_vehicle_order(&custom, |_| Some(1), 64).unwrap();
        let (custom_sav, _) = decode_order_wire(&custom_wire).unwrap();
        assert_eq!(custom_sav.refit_cargo, Some(CargoType::Custom(32)));
        assert_eq!(
            vehicle_orders_from_sav(&[custom_sav], &stations, 64),
            vec![custom]
        );
    }

    #[test]
    fn station_order_falls_back_to_only_station_for_modern_pool_offset() {
        let mut stations = HashMap::new();
        stations.insert(
            1,
            SavStationIndex {
                pos: TileCoord::new(7, 9),
                owner: crate::company::CompanyId::PLAYER.0,
                is_waypoint: false,
                facilities: 1,
                name: None,
                string_id: None,
                build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
                town_id: None,
                airport_type: 0,
                airport_w: 0,
                airport_h: 0,
                airport_layout: 0,
                airport_rotation: 0,
                airport_blocks: 0,
                airport_persistent_storage_id: None,
            },
        );
        let order = SavOrder {
            // Middle + native NoIntermediate, matching VehicleOrder::station.
            order_type: OT_GOTO_STATION | (1 << 4) | (1 << 6),
            dest: 0,
            refit_cargo: None,
            auto_refit: false,
            flags: 0,
            wait_time: 0,
            travel_time: 0,
            max_speed: u16::MAX,
        };
        assert_eq!(
            vehicle_orders_from_sav(&[order], &stations, 64),
            vec![VehicleOrder::station(TileCoord::new(7, 9))]
        );
    }

    #[test]
    fn depot_and_conditional_wire_roundtrip() {
        let depot = VehicleOrder::depot(TileCoord::new(5, 2));
        let cond = VehicleOrder::conditional(OrderConditionKind::CargoLoadAbove, 50, 2);
        let map_w = 64u32;
        let depot_wire = encode_vehicle_order(&depot, |_| None, map_w).unwrap();
        let cond_wire = encode_vehicle_order(&cond, |_| None, map_w).unwrap();
        let (depot_sav, _) = decode_order_wire(&depot_wire).unwrap();
        let (cond_sav, _) = decode_order_wire(&cond_wire).unwrap();
        let decoded = vehicle_orders_from_sav(&[depot_sav, cond_sav], &HashMap::new(), map_w);
        assert_eq!(decoded, vec![depot, cond]);
    }

    #[test]
    fn depot_refit_cargo_roundtrips_through_sav_order() {
        let depot = VehicleOrder::Depot {
            depot: TileCoord::new(5, 2),
            stop: true,
            wait_ticks: 0,
            travel_ticks: 0,
            refit_cargo: Some(CargoType::Coal),
            unbunch: false,
        };
        let wire = encode_vehicle_order(&depot, |_| None, 64).unwrap();
        assert_eq!(wire[4], CargoType::Coal.temperate_id());
        let (sav, _) = decode_order_wire(&wire).unwrap();
        assert_eq!(sav.refit_cargo, Some(CargoType::Coal));
        assert_eq!(
            vehicle_orders_from_sav(&[sav], &HashMap::new(), 64),
            vec![depot]
        );
    }

    #[test]
    fn waypoint_wire_roundtrip() {
        let order = VehicleOrder::waypoint(TileCoord::new(1, 1));
        let wire = encode_vehicle_order(&order, |_| Some(7), 32).unwrap();
        let (sav, _) = decode_order_wire(&wire).unwrap();
        assert_eq!(sav.order_type & 0x0F, OT_GOTO_WAYPOINT);
        let mut stations = HashMap::new();
        stations.insert(
            7,
            SavStationIndex {
                pos: TileCoord::new(1, 1),
                owner: crate::company::CompanyId::NONE.0,
                is_waypoint: true,
                facilities: 0,
                name: None,
                string_id: None,
                build_date: crate::station::STATION_BUILD_DATE_DEFAULT,
                town_id: None,
                airport_type: 0,
                airport_w: 0,
                airport_h: 0,
                airport_layout: 0,
                airport_rotation: 0,
                airport_blocks: 0,
                airport_persistent_storage_id: None,
            },
        );
        assert_eq!(vehicle_orders_from_sav(&[sav], &stations, 32), vec![order]);
    }

    #[test]
    fn ordl_header_is_stable() {
        let mut header = Vec::new();
        append_ordl_orders_header(&mut header).unwrap();
        assert_eq!(header.first().copied(), Some(0x1B));
        assert!(header.windows(6).any(|w| w == b"orders"));
        assert!(header.windows(4).any(|w| w == b"type"));
        assert!(header.windows(4).any(|w| w == b"dest"));
        assert_eq!(*header.last().unwrap(), 0);
        assert_eq!(
            header,
            hex_literal_ordl_header(),
            "header ORDL debe coincidir byte-a-byte con el export histórico"
        );
    }

    /// Golden del header ORDL previo al codec (#149).
    fn hex_literal_ordl_header() -> Vec<u8> {
        // 1b 06 "orders" 00 02 04 "type" 02 05 "flags" 04 04 "dest" 02 0b "refit_cargo"
        // 04 09 "wait_time" 04 0b "travel_time" 04 09 "max_speed" 00
        vec![
            0x1b, 0x06, b'o', b'r', b'd', b'e', b'r', b's', 0x00, 0x02, 0x04, b't', b'y', b'p',
            b'e', 0x02, 0x05, b'f', b'l', b'a', b'g', b's', 0x04, 0x04, b'd', b'e', b's', b't',
            0x02, 0x0b, b'r', b'e', b'f', b'i', b't', b'_', b'c', b'a', b'r', b'g', b'o', 0x04,
            0x09, b'w', b'a', b'i', b't', b'_', b't', b'i', b'm', b'e', 0x04, 0x0b, b't', b'r',
            b'a', b'v', b'e', b'l', b'_', b't', b'i', b'm', b'e', 0x04, 0x09, b'm', b'a', b'x',
            b'_', b's', b'p', b'e', b'e', b'd', 0x00,
        ]
    }
}
