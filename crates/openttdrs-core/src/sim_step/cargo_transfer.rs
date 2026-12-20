use crate::vehicle::{OrderUnloadType, VehicleKind, VehicleRandomTrigger};
use crate::{CargoType, GameState, TileCoord, TileKind, economy, station, town};

/// `OpenTTD` 16 scales once at settlement, before either CB39 or the
/// built-in payment curve. The packet keeps its actual accumulated age.
fn packet_income(state: &GameState, packet: &crate::CargoPacket, distance: u32) -> i64 {
    let economy = &state.global_economy;
    let periods = u16::try_from(
        u32::from(packet.periods_in_transit) * u32::from(economy.cargo_aging_rate.min(250)) / 100,
    )
    .unwrap_or(u16::MAX);
    let count = u32::from(packet.count);
    let catalog = &state.cargo_spec_catalog;
    let spec =
        crate::cargo_spec::payment_spec_for_cargo_climate(packet.cargo, catalog, state.climate);
    crate::cargo_spec::cargo_spec_for_type(catalog, packet.cargo)
        .and_then(|def| {
            crate::newgrf_callback::resolve_cargo_profit_callback(
                def,
                count,
                distance,
                periods,
                economy::cargo_current_payment(spec, economy.inflation_payment),
            )
        })
        .unwrap_or_else(|| {
            economy::transported_goods_income_with_spec(
                count,
                distance,
                periods,
                spec,
                economy.inflation_payment,
            )
        })
}

enum UnloadPhase {
    Selection,
    Acceptance,
    Staging,
    Packets,
    Commit,
    Finish,
    Reinsert,
    StationEvents,
}

#[derive(Default)]
struct UnloadProfile {
    phase_ns: [std::cell::Cell<u64>; 8],
}

struct UnloadSpan<'a> {
    started: std::time::Instant,
    elapsed: &'a std::cell::Cell<u64>,
}

impl Drop for UnloadSpan<'_> {
    fn drop(&mut self) {
        self.elapsed.set(
            self.elapsed
                .get()
                .saturating_add(super::nanos(self.started)),
        );
    }
}

impl UnloadProfile {
    // The const false variant never reads the clock in authoritative ticks.
    fn span<const PROFILE: bool>(&self, phase: UnloadPhase) -> Option<UnloadSpan<'_>> {
        PROFILE.then(|| UnloadSpan {
            started: std::time::Instant::now(),
            elapsed: &self.phase_ns[phase as usize],
        })
    }

    fn finish(self) -> [u64; 8] {
        self.phase_ns.map(std::cell::Cell::into_inner)
    }
}

/// Tick callers already own the topology; standalone tests retain the fallback.
fn indexed_consist_head_id(state: &GameState, id: u32) -> Option<u32> {
    state
        .runtime
        .fleet_index
        .head_id(id)
        .or_else(|| crate::consist_head_id(&state.vehicles, id))
}

/// Convierte un pago de economía en el contador acumulativo de ingresos.
///
/// `Money` es firmado porque un callback `NewGRF` puede devolver un ajuste
/// negativo (por ejemplo, una penalización de entrega), mientras que los
/// contadores históricos de estaciones, compañías y estadísticas son `u64`.
/// Convertir directamente con `cast_unsigned` transforma un valor negativo
/// en un número enorme y puede desbordar el contador en el siguiente tick.
/// `OpenTTD` no registra una penalización como ingreso, por lo que la conversión
/// correcta para estos contadores es saturar los valores no positivos a cero.
#[inline]
fn positive_money(amount: i64) -> u64 {
    u64::try_from(amount).unwrap_or_default()
}

/// Obtiene (o crea) el pago de la cabeza de convoy que está atendiendo una
/// parada. `OpenTTD` mantiene un `CargoPayment` por cabeza mientras la orden de
/// carga/descarga está abierta; el id lógico se traduce al `REF_VEHICLE` nativo
/// sólo al guardar.
fn ensure_cargo_payment(state: &mut GameState, front_vehicle_id: u32) -> usize {
    if let Some(index) = state
        .cargo_payments
        .iter()
        .position(|payment| payment.front_vehicle_id == Some(front_vehicle_id))
    {
        return index;
    }
    let id = state
        .cargo_payments
        .iter()
        .map(|payment| payment.id)
        .max()
        .unwrap_or(0)
        .saturating_add(u32::from(!state.cargo_payments.is_empty()));
    state.cargo_payments.push(crate::CargoPaymentState {
        id,
        front_vehicle_ref: None,
        front_vehicle_id: Some(front_vehicle_id),
        route_profit: 0,
        visual_profit: 0,
        visual_transfer: 0,
    });
    state.cargo_payments.len() - 1
}

/// Descarta pagos creados por el runtime una vez que la cabeza y todas sus
/// unidades terminaron la descarga. Las entradas importadas desde `CAPY`
/// conservan su referencia nativa y se mantienen para round-trip.
fn purge_finished_runtime_payments(state: &mut GameState) {
    let vehicles = &state.vehicles;
    let index = &state.runtime.fleet_index;
    let pending = |&id: &u32| {
        index
            .slot(id)
            .and_then(|slot| vehicles.get(slot))
            .filter(|vehicle| vehicle.id == id)
            .or_else(|| vehicles.iter().find(|vehicle| vehicle.id == id))
            .is_some_and(|vehicle| {
                vehicle.cargo > 0
                    || vehicle.cargo_unloading
                    || vehicle.cargo_loading
                    || !vehicle.aircraft_mail_packets.is_empty()
            })
    };
    state.cargo_payments.retain(|payment| {
        let Some(front_id) = payment.front_vehicle_id else {
            return true;
        };
        if payment.front_vehicle_ref.is_some() {
            return true;
        }
        if index.slot(front_id).is_some() {
            index.consist(front_id).iter().any(pending)
        } else {
            crate::consist_unit_ids(vehicles, front_id)
                .iter()
                .any(pending)
        }
    });
}

/// Ejecuta un trigger CB140 con área `TA_WHOLE` después de que la economía
/// cambió de verdad la cola de carga de una estación.
fn trigger_station_cargo_animation(
    state: &mut GameState,
    station_pos: TileCoord,
    trigger: crate::StationAnimationTrigger,
    cargo: CargoType,
) {
    let mut station_sounds = Vec::new();
    let dirty =
        crate::map::trigger_newgrf_station_animation_for_station_with_towns_and_world_and_cargo_catalog_and_sounds(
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
            station_pos,
            trigger,
            Some(cargo),
            &mut station_sounds,
        );
    state.runtime.industry_tile_dirty.extend(dirty);
    crate::map::play_station_animation_sounds(state, station_sounds);
    let airport_trigger = match trigger {
        crate::StationAnimationTrigger::NewCargo => Some(crate::AirportAnimationTrigger::NewCargo),
        crate::StationAnimationTrigger::CargoTaken => {
            Some(crate::AirportAnimationTrigger::CargoTaken)
        }
        _ => None,
    };
    if let Some(airport_trigger) = airport_trigger {
        super::trigger_airport_animation_at(state, station_pos, airport_trigger, Some(cargo));
    }
    super::trigger_road_stop_animation_at(state, station_pos, trigger, Some(cargo));
}

/// Ejecuta CB140 tras una carga/descarga: plataforma en trenes y tesela exacta
/// en `RoadStops`.
fn trigger_station_vehicle_load_animation(
    state: &mut GameState,
    station_pos: TileCoord,
    vehicle_pos: TileCoord,
) {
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
            station_pos,
            vehicle_pos,
            crate::StationAnimationTrigger::VehicleLoads,
            &mut station_sounds,
        );
    state.runtime.industry_tile_dirty.extend(dirty);
    crate::map::play_station_animation_sounds(state, station_sounds);
    super::trigger_road_stop_animation_at(
        state,
        vehicle_pos,
        crate::StationAnimationTrigger::VehicleLoads,
        None,
    );
}

/// Ejecuta la cadena de randomización de vehículo para un evento económico.
///
/// Los eventos de carga/descarga deben pasar por la cabeza del consist cuando
/// corresponde (`NewCargo`/`Empty`), pero la función común también acepta una
/// unidad concreta para que `NewCargo` pueda evaluar primero el vehículo que
/// tomó la carga. Mantener el puente aquí evita que cada camino de carga
/// replique la combinación de catálogo, semilla y tick.
fn trigger_vehicle_randomisation_event(
    state: &mut GameState,
    vehicle_id: u32,
    trigger: VehicleRandomTrigger,
) {
    let world_seed = state.world_seed;
    let tick = state.tick.get();
    let _ = crate::newgrf_callback::trigger_vehicle_randomisation_chain_indexed(
        &mut state.vehicles,
        &state.runtime.fleet_index,
        vehicle_id,
        &state.engine_catalog,
        trigger,
        world_seed,
        tick,
    );
}

/// Dispara `Empty` exactamente al vaciarse por completo un consist.
///
/// El bucle de descarga visita las unidades de forma independiente; por eso
/// sólo se llama después de sincronizar una unidad que quedó vacía y se
/// comprueba el estado de toda la cadena. En el tick en que se vacía la última
/// unidad, ninguna iteración posterior puede volver a entrar aquí porque su
/// carga ya es cero.
fn trigger_vehicle_empty_if_consist_empty(state: &mut GameState, vehicle_idx: usize) {
    let Some(vehicle) = state.vehicles.get(vehicle_idx) else {
        return;
    };
    if vehicle.cargo != 0 {
        return;
    }
    let vehicle_id = vehicle.id;
    let Some(head_id) = indexed_consist_head_id(state, vehicle_id) else {
        return;
    };
    let unit_ids = if state.runtime.fleet_index.slot(head_id).is_some() {
        state.runtime.fleet_index.consist(head_id).to_vec()
    } else {
        crate::consist_unit_ids(&state.vehicles, head_id)
    };
    if unit_ids.is_empty()
        || !unit_ids.iter().all(|id| {
            state
                .vehicles
                .iter()
                .find(|candidate| candidate.id == *id)
                .is_some_and(|candidate| {
                    candidate.cargo == 0 && candidate.aircraft_mail_packets.is_empty()
                })
        })
    {
        return;
    }
    trigger_vehicle_randomisation_event(state, head_id, VehicleRandomTrigger::Empty);
}

fn vehicle_load_unload_speed(state: &mut GameState, vehicle_idx: usize, cargo: CargoType) -> u32 {
    let Some(vehicle) = state.vehicles.get_mut(vehicle_idx) else {
        return crate::cargo_packet::load_unload_speed(cargo);
    };
    let configured_engine = vehicle
        .engine_id
        .and_then(|engine_id| crate::engine::engine_in_catalog(&state.engine_catalog, engine_id));
    let callback_amount = configured_engine.and_then(|engine| {
        crate::newgrf_callback::resolve_vehicle_load_amount_callback(engine, vehicle)
    });
    let configured = callback_amount.or_else(|| configured_engine.map(|engine| engine.load_amount));
    configured
        .filter(|amount| *amount > 0)
        .map_or_else(|| crate::cargo_packet::load_unload_speed(cargo), u32::from)
}

/// Devuelve la capacidad de carga de la unidad que está siendo procesada.
///
/// La cabeza de un consist ferroviario guarda en `Vehicle::capacity` la suma
/// de todas sus unidades después de `ConsistChanged`; `LoadUnloadVehicle`, en
/// cambio, resta la carga de cada vagón contra su propio `cargo_cap`. Para una
/// cabeza con unidades enganchadas hay que reconstruir ese valor local desde
/// el motor/refit; los followers ya conservan su capacidad individual.
fn vehicle_unit_capacity(state: &mut GameState, vehicle_idx: usize) -> u32 {
    if vehicle_idx >= state.vehicles.len() {
        return 0;
    }
    let (vehicles, engine_catalog, cargo_spec_catalog) = (
        &mut state.vehicles,
        &state.engine_catalog,
        &state.cargo_spec_catalog,
    );
    crate::train_consist::unit_capacity_for_vehicle(
        &mut vehicles[vehicle_idx],
        engine_catalog,
        cargo_spec_catalog,
    )
}

/// Refresca las capacidades que pueden cambiar mediante CB36 antes de
/// `LoadUnloadStation`.
///
/// `OpenTTD` vuelve a consultar `GetCapacity` durante la fase de carga, no sólo
/// al comprar o refitar. Esto es observable para callbacks que dependen del
/// cargo actual, de registros persistentes o del estado del vehículo. Los
/// consist ferroviarios se recalculan de una vez (la cabeza conserva la suma y
/// cada vagón recibe su capacidad propia); las otras clases actualizan su
/// unidad directamente. Los callbacks de capacidad de los motores vanilla y
/// los `NewGRF` sin runtime siguen por el camino legacy; el peso de la carga
/// se refresca para todas las formaciones porque sí afecta a la física.
pub(super) fn refresh_runtime_vehicle_capacities(state: &mut GameState) {
    let train_heads: Vec<u32> = state
        .vehicles
        .iter()
        .filter(|vehicle| vehicle.kind == VehicleKind::Train && vehicle.is_consist_head())
        .map(|vehicle| vehicle.id)
        .collect();

    for head_id in train_heads {
        crate::train_consist::consist_changed_indexed(
            &mut state.vehicles,
            &state.runtime.fleet_index,
            head_id,
            crate::train_consist::ConsistChangeContext {
                map: Some(&state.map),
                engine_catalog: &state.engine_catalog,
                cargo_catalog: &state.cargo_spec_catalog,
                freight_trains: state.freight_trains,
                wagon_speed_limits: state.construction.wagon_speed_limits,
            },
        );
    }

    for index in 0..state.vehicles.len() {
        if state.vehicles[index].kind == VehicleKind::Train {
            continue;
        }
        let Some(engine_id) = state.vehicles[index].engine_id else {
            continue;
        };
        let Some(engine) = crate::engine::engine_in_catalog(&state.engine_catalog, engine_id)
        else {
            continue;
        };
        let cargo = state.vehicles[index].cargo_type.or(engine.cargo).unwrap_or(
            match state.vehicles[index].kind {
                VehicleKind::Bus | VehicleKind::Tram | VehicleKind::Aircraft => {
                    CargoType::Passengers
                }
                VehicleKind::Truck | VehicleKind::Ship => CargoType::Goods,
                VehicleKind::Train => unreachable!("trenes se actualizan por consist"),
            },
        );
        if state.vehicles[index].kind == VehicleKind::Aircraft {
            state.vehicles[index].aircraft_mail_capacity =
                crate::newgrf_callback::resolve_aircraft_mail_capacity(
                    engine,
                    &mut state.vehicles[index],
                    cargo,
                    &state.cargo_spec_catalog,
                );
            state.vehicles[index].clamp_aircraft_mail_cargo();
        }
        if engine.newgrf_grfid == 0 || engine.newgrf_runtime.is_none() {
            continue;
        }
        let refit_capacity = crate::newgrf_callback::resolve_vehicle_current_refit_capacity(
            engine,
            &mut state.vehicles[index],
        );
        let property_capacity = crate::newgrf_callback::resolve_vehicle_capacity_property_callback(
            engine,
            &mut state.vehicles[index],
        );
        if refit_capacity.is_none() && property_capacity.is_none() {
            continue;
        }
        state.vehicles[index].capacity = if let Some(capacity) = refit_capacity {
            capacity
        } else {
            let Some(property_capacity) = property_capacity else {
                continue;
            };
            crate::cargo_spec::apply_cargo_capacity_multiplier(
                property_capacity,
                &state.cargo_spec_catalog,
                cargo,
            )
        };
    }
}

/// Entrega carga a las industrias cubiertas por una estación.
///
/// Es el equivalente reducido de `DeliverGoodsToIndustry`: las industrias se
/// ordenan por la menor distancia `DistanceMax` de cualquiera de sus teselas,
/// se excluye la industria de origen y se recorren los slots hasta agotar la
/// cantidad o la capacidad `uint16` de `AcceptedCargo::waiting`. El callback
/// `CBID_INDUSTRY_REFUSE_CARGO` puede omitir una industria temporalmente; la
/// producción se difiere hasta terminar toda la fase de carga/descarga.
#[allow(clippy::too_many_lines)]
fn deliver_goods_to_industries(
    state: &mut GameState,
    station_idx: usize,
    cargo: CargoType,
    amount: u32,
    source: TileCoord,
    company: crate::company::CompanyId,
) -> (u32, Vec<usize>) {
    if amount == 0 {
        return (0, Vec::new());
    }
    let Some(station) = state.stations.get(station_idx) else {
        return (0, Vec::new());
    };
    let station_pos = station.pos;
    let station_owner = station.owner;
    let station_id = station.ottd_station_id;
    let neutral_industry_id = station.neutral_industry_id;
    let serve_neutral_industries = state.serve_neutral_industries;
    let station_town = town::nearest_town_index(&state.towns, station_pos)
        .filter(|(_, distance)| *distance <= town::TOWN_AUTHORITY_RADIUS)
        .and_then(|(index, _)| state.towns.get(index).map(|town| town.id));
    let cargo_source = cargo_source_for_monitor(state, cargo, source);
    let radius = station::station_catchment_radius(station);
    let mut candidates: Vec<(usize, u32, u16)> = state
        .industries
        .iter()
        .enumerate()
        .filter(|(_, industry)| {
            !industry.contains_tile(source)
                && industry.accepts_cargo(cargo)
                && industry
                    .exclusive_supplier
                    .is_none_or(|supplier| supplier == station_owner)
                && (serve_neutral_industries
                    || neutral_industry_id.is_none_or(|id| id == industry.instance_id))
                && (serve_neutral_industries
                    || industry
                        .neutral_station_id
                        .is_none_or(|id| station_id == Some(id)))
                && station::industry_in_station_coverage(industry, station_pos, radius)
        })
        .map(|(index, industry)| {
            let distance = industry
                .tiles
                .iter()
                .copied()
                .chain(std::iter::once(industry.pos))
                .map(|tile| {
                    let dx = (tile.x - station_pos.x).unsigned_abs();
                    let dy = (tile.y - station_pos.y).unsigned_abs();
                    dx.max(dy)
                })
                .min()
                .unwrap_or(0);
            (index, distance, industry.instance_id)
        })
        .collect();
    // `IndustryCompare` uses distance then the pool index as a tie breaker.
    // `instance_id` is the native pool index for SAV entities, while the
    // vector index remains a deterministic fallback for procedural games.
    candidates
        .sort_unstable_by_key(|&(index, distance, instance_id)| (distance, instance_id, index));

    let mut remaining = amount;
    let mut accepted_total = 0_u32;
    let mut destinations = Vec::new();
    let accepted_date = state
        .economy_timer
        .date
        .saturating_add(crate::industry::OPENTTD_CALENDAR_DAYS_TILL_BASE_YEAR);
    for (industry_idx, _, _) in candidates {
        if remaining == 0 {
            break;
        }
        let newgrf_def = state.industries[industry_idx]
            .newgrf_type_id
            .and_then(|type_id| {
                state
                    .industry_spec_catalog
                    .iter()
                    .find(|def| def.id == type_id)
            });
        if newgrf_def.and_then(|def| {
            crate::newgrf_callback::resolve_industry_refuse_cargo_callback_with_catalog(
                def,
                &mut state.industries[industry_idx],
                cargo,
                &state.cargo_spec_catalog,
            )
        }) == Some(true)
        {
            continue;
        }
        let waiting = state.industries[industry_idx].accepted_cargo_waiting(cargo);
        let room = u32::from(u16::MAX).saturating_sub(waiting);
        let accepted = remaining.min(room);
        if accepted == 0 {
            continue;
        }
        state.industries[industry_idx].record_accepted_cargo(cargo, accepted, accepted_date);
        state.industries[industry_idx].was_cargo_delivered = true;
        state.runtime.cargo_monitor.add_cargo_delivery(
            cargo,
            company,
            accepted,
            cargo_source,
            station_town,
            Some(state.industries[industry_idx].instance_id),
        );
        // Keep one destination per station unload even when several packets of
        // the same consist carry this cargo; OpenTTD uses a set for this list.
        if !destinations.contains(&industry_idx) {
            destinations.push(industry_idx);
        }
        remaining -= accepted;
        accepted_total = accepted_total.saturating_add(accepted);
    }

    (accepted_total, destinations)
}

/// Resuelve el origen de un packet al identificador que usa `CargoMonitor`.
///
/// Las cargas de industria conservan la tesela de producción en
/// `CargoPacket::source`. Pasajeros/correo nacen en casas; para saves con
/// `MAP2` se usa el `TownID` persistido y, como en el resto del modelo, se cae a
/// la ciudad más cercana cuando ese dato no está disponible.
fn cargo_source_for_monitor(
    state: &GameState,
    cargo: CargoType,
    source: TileCoord,
) -> crate::cargo_monitor::CargoSource {
    if let Some(industry) = state
        .industries
        .iter()
        .find(|industry| industry.contains_tile(source))
    {
        return crate::cargo_monitor::CargoSource::Industry(industry.instance_id);
    }
    if !cargo.is_town_cargo() {
        return crate::cargo_monitor::CargoSource::Unknown;
    }

    let persisted_town_id = state
        .map
        .get(source)
        .filter(|tile| tile.kind == TileKind::House)
        .map(|tile| u32::from(tile.m2) | (u32::from(tile.m2_hi) << 8))
        .and_then(|town_id| state.towns.iter().find(|town| town.id == town_id))
        .map(|town| town.id);
    persisted_town_id
        .or_else(|| {
            town::nearest_town_index(&state.towns, source)
                .and_then(|(index, _)| state.towns.get(index).map(|town| town.id))
        })
        .map_or(crate::cargo_monitor::CargoSource::Unknown, |town_id| {
            crate::cargo_monitor::CargoSource::Town(town_id)
        })
}

/// Consume the deferred `DeliverGoodsToIndustry` set after vehicle loading.
///
/// This ordering mirrors `LoadUnloadStation`: production triggered by a
/// delivery cannot be loaded by another vehicle until the next station pass.
pub(super) fn trigger_pending_industry_deliveries(state: &mut GameState) {
    let pending = std::mem::take(&mut state.runtime.pending_industry_deliveries);
    if pending.is_empty() {
        return;
    }
    super::economy::trigger_delivered_industries(state, &pending);
}

fn aircraft_mail_load_unload_speed(state: &mut GameState, vehicle_idx: usize) -> u32 {
    let base = vehicle_load_unload_speed(state, vehicle_idx, CargoType::Mail);
    base.saturating_add(3).saturating_div(4).max(1)
}

fn aircraft_mail_should_unload_at_station(state: &GameState, vehicle_idx: usize) -> Option<usize> {
    let vehicle = state.vehicles.get(vehicle_idx)?;
    if vehicle.kind != VehicleKind::Aircraft || vehicle.aircraft_mail_packets.is_empty() {
        return None;
    }
    let station_idx = station_index_at_vehicle(state, vehicle)?;
    let station = state.stations.get(station_idx)?;
    if !station.can_service_vehicle(VehicleKind::Aircraft)
        || !station_matches_current_order(vehicle, station.pos)
        || !station::vehicle_physically_at_station(&state.map, vehicle, station)
    {
        return None;
    }
    let unload_type = vehicle
        .orders
        .get(vehicle.current_order)
        .map_or(OrderUnloadType::UnloadIfPossible, |order| {
            order.unload_type()
        });
    if unload_type == OrderUnloadType::NoUnload {
        return None;
    }
    // El correo es carga de pueblo: no se entrega en la misma parada donde se
    // tomó. `first_station` conserva la misma protección por packet para los
    // lotes que llegaron por un trasbordo.
    if vehicle.last_pickup_station == Some(station.pos) {
        return None;
    }
    Some(station_idx)
}

fn finish_vehicle_unloading_if_empty(state: &mut GameState, vehicle_idx: usize) -> bool {
    if !clear_vehicle_unloading_if_empty(state, vehicle_idx) {
        return false;
    }
    if bus_service_should_attempt_loading(&state.vehicles[vehicle_idx]) {
        // Native loading follows the completed unload in the next pass.
        state.vehicles[vehicle_idx].cargo_loading = true;
    } else {
        state.vehicles[vehicle_idx].advance_after_unloading();
        state.vehicles[vehicle_idx]
            .sync_order_destination_with_stations(&state.map, &state.stations);
    }
    trigger_vehicle_empty_if_consist_empty(state, vehicle_idx);
    true
}

fn bus_service_should_attempt_loading(vehicle: &crate::Vehicle) -> bool {
    vehicle.kind == VehicleKind::Bus
        && vehicle.road_pos_valid
        && vehicle.prev_unit.is_none()
        && vehicle.awaiting_load_window
        && vehicle
            .current_order_ref()
            .is_some_and(|order| order.is_station_like() && !order.no_load())
}

fn clear_vehicle_unloading_if_empty(state: &mut GameState, vehicle_idx: usize) -> bool {
    let Some(vehicle) = state.vehicles.get(vehicle_idx) else {
        return false;
    };
    if vehicle.cargo != 0 || !vehicle.aircraft_mail_packets.is_empty() {
        return false;
    }
    state.vehicles[vehicle_idx].clear_cargo();
    state.vehicles[vehicle_idx].last_pickup_station = None;
    state.vehicles[vehicle_idx].last_depart_tick = None;
    true
}

/// Descarga la lista asociada a `AIR_SHADOW` usando el mismo contrato de
/// estación que el hold principal: `Stage` decide entrega/trasbordo, cada
/// packet conserva su feeder y la liquidación se acumula en el `CargoPayment`
/// de la cabeza visible.
#[allow(clippy::too_many_lines)]
fn try_unload_aircraft_mail_packets(
    state: &mut GameState,
    vehicle_idx: usize,
    delivered_industries: &mut Vec<usize>,
) -> bool {
    state.vehicles[vehicle_idx].ensure_aircraft_mail_packets_from_legacy();
    let Some(station_idx) = aircraft_mail_should_unload_at_station(state, vehicle_idx) else {
        return false;
    };
    let station_pos = state.stations[station_idx].pos;
    crate::news::first_arrival(state, vehicle_idx, station_idx);
    let unload_type = state.vehicles[vehicle_idx]
        .orders
        .get(state.vehicles[vehicle_idx].current_order)
        .map_or(OrderUnloadType::UnloadIfPossible, |order| {
            order.unload_type()
        });
    let mail_capacity = state.vehicles[vehicle_idx]
        .aircraft_mail_capacity
        .map_or_else(
            || state.vehicles[vehicle_idx].aircraft_mail_packets.total(),
            u32::from,
        )
        .max(1);
    let mail_cargo = state.vehicles[vehicle_idx].aircraft_mail_packets.total();
    let cargo_pct = u8::try_from((u64::from(mail_cargo) * 100 / u64::from(mail_capacity)).min(100))
        .unwrap_or(100);
    let next_stations = crate::VehicleOrder::get_next_stopping_station(
        &state.vehicles[vehicle_idx].orders,
        state.vehicles[vehicle_idx].cur_implicit_order_index,
        station_pos,
        Some(cargo_pct),
    );
    let accepted = crate::station::station_accepts_cargo_with_newgrf_and_cargo_catalog(
        &state.map,
        &mut state.industries,
        &state.towns,
        &state.industry_tile_spec_catalog,
        &state.industry_spec_catalog,
        state.climate,
        &state.stations[station_idx],
        CargoType::Mail,
        &state.cargo_spec_catalog,
    );
    if !crate::cargo_packet::prepare_unload(
        &mut state.vehicles[vehicle_idx].aircraft_mail_packets,
        accepted,
        station_pos,
        &next_stations,
        unload_type,
    ) {
        return false;
    }

    let payment_front_id = indexed_consist_head_id(state, state.vehicles[vehicle_idx].id)
        .unwrap_or(state.vehicles[vehicle_idx].id);
    let payment_index = ensure_cargo_payment(state, payment_front_id);
    let speed = aircraft_mail_load_unload_speed(state, vehicle_idx);
    let unloadable = state.vehicles[vehicle_idx]
        .aircraft_mail_packets
        .staged_transfer
        .saturating_add(
            state.vehicles[vehicle_idx]
                .aircraft_mail_packets
                .staged_deliver,
        );
    let mut taken = state.vehicles[vehicle_idx]
        .aircraft_mail_packets
        .take_amount(speed.min(unloadable));
    if taken.is_empty() {
        return false;
    }

    let unload_units: u32 = taken.iter().map(|packet| u32::from(packet.count)).sum();
    state.stations[station_idx].time_since_unload = 0;
    let vehicle_owner = state.vehicles[vehicle_idx].owner;
    if let Some(from) = state.vehicles[vehicle_idx].last_pickup_station {
        let capacity = mail_capacity.max(unload_units);
        let travel_time = state.vehicles[vehicle_idx]
            .last_depart_tick
            .map(|depart| state.tick.get().saturating_sub(depart))
            .and_then(|ticks| u32::try_from(ticks).ok())
            .unwrap_or(0);
        state.link_graph.record_trip(
            from,
            station_pos,
            CargoType::Mail,
            unload_units,
            capacity,
            travel_time,
        );
    }

    let mut payment = 0_i64;
    let mut feeder_total = 0_i64;
    let mut feeder_income_by_owner: Vec<(crate::company::CompanyId, i64)> = Vec::new();
    let mut transfer_mask = Vec::with_capacity(taken.len());
    let mut delivered_units = 0_u32;
    for packet in &mut taken {
        let distance = packet.get_distance(station_pos);
        let part = packet_income(state, packet, distance);
        let _ = crate::subsidy::try_award_subsidy(
            state,
            station_pos,
            packet.cargo,
            packet.source,
            vehicle_owner,
        );
        let part = part.saturating_mul(crate::subsidy::delivery_income_multiplier(
            state,
            station_pos,
            packet.cargo,
            packet.source,
            vehicle_owner,
        ));
        let action = crate::cargo_packet::choose_cargo_action(
            packet,
            station_pos,
            &next_stations,
            unload_type,
            accepted,
        );
        transfer_mask.push(action == crate::cargo_packet::CargoUnloadAction::Transfer);
        match action {
            crate::cargo_packet::CargoUnloadAction::Transfer => {
                if !packet.feeder_paid
                    && let Some(first) = packet.first_station
                    && first != station_pos
                {
                    let share = crate::company::feeder_share_of(part);
                    if share > 0 {
                        packet.feeder_share = packet.feeder_share.saturating_add(share);
                        if let Some(cargo_payment) = state.cargo_payments.get_mut(payment_index) {
                            cargo_payment.visual_transfer =
                                cargo_payment.visual_transfer.saturating_add(share);
                        }
                    }
                }
            }
            crate::cargo_packet::CargoUnloadAction::Deliver => {
                let (accepted_industry, destinations) = deliver_goods_to_industries(
                    state,
                    station_idx,
                    packet.cargo,
                    u32::from(packet.count),
                    packet.source,
                    vehicle_owner,
                );
                for industry_idx in destinations {
                    if !delivered_industries.contains(&industry_idx) {
                        delivered_industries.push(industry_idx);
                    }
                }
                let accepted_industry = accepted_industry.min(u32::from(packet.count));
                let station_town = town::nearest_town_index(&state.towns, station_pos)
                    .filter(|(_, distance)| *distance <= town::TOWN_AUTHORITY_RADIUS)
                    .and_then(|(index, _)| state.towns.get(index).map(|town| town.id));
                let cargo_source = cargo_source_for_monitor(state, packet.cargo, packet.source);
                state.runtime.cargo_monitor.add_cargo_delivery(
                    packet.cargo,
                    vehicle_owner,
                    u32::from(packet.count).saturating_sub(accepted_industry),
                    cargo_source,
                    station_town,
                    None,
                );
                delivered_units = delivered_units.saturating_add(u32::from(packet.count));
                if let Some(company) = state.companies.get_mut(vehicle_owner.index()) {
                    company
                        .cargo_units_delivered_by_type
                        .record_final_delivery(packet.cargo, u32::from(packet.count));
                }
                let gross_part = part;
                let mut deliverer_part = part;
                if !packet.feeder_paid
                    && packet.feeder_share > 0
                    && let Some(first) = packet.first_station
                    && first != station_pos
                    && let Some(feeder_st) = state.stations.iter().find(|st| st.pos == first)
                {
                    let feeder_owner = feeder_st.owner;
                    let accumulated = packet.feeder_share;
                    state.credit_company(feeder_owner, accumulated);
                    feeder_total = feeder_total.saturating_add(accumulated);
                    if let Some((_, acc)) = feeder_income_by_owner
                        .iter_mut()
                        .find(|(id, _)| *id == feeder_owner)
                    {
                        *acc = acc.saturating_add(accumulated);
                    } else {
                        feeder_income_by_owner.push((feeder_owner, accumulated));
                    }
                    packet.feeder_paid = true;
                    deliverer_part = part.saturating_sub(accumulated);
                }
                payment = payment.saturating_add(deliverer_part);
                if let Some(cargo_payment) = state.cargo_payments.get_mut(payment_index) {
                    cargo_payment.route_profit =
                        cargo_payment.route_profit.saturating_add(gross_part);
                    cargo_payment.visual_profit =
                        cargo_payment.visual_profit.saturating_add(deliverer_part);
                }
            }
            crate::cargo_packet::CargoUnloadAction::Keep
            | crate::cargo_packet::CargoUnloadAction::Load => {}
        }
    }

    if delivered_units > 0 {
        state.stations[station_idx]
            .goods
            .get_mut(CargoType::Mail)
            .mark_final_delivery();
        town::record_delivery_near_town(
            &mut state.towns,
            station_pos,
            CargoType::Mail,
            delivered_units,
        );
    }
    let mut reinserted = Vec::new();
    let mut reinserted_cargos = Vec::new();
    for (mut packet, was_transfer) in taken.into_iter().zip(transfer_mask) {
        if was_transfer {
            packet.update_unloading_tile(station_pos);
            packet.next_hop = None;
            if !reinserted_cargos.contains(&packet.cargo) {
                reinserted_cargos.push(packet.cargo);
            }
            reinserted.push(packet);
        }
    }
    if !reinserted.is_empty() {
        state.stations[station_idx].push_waiting_packets(reinserted);
        for cargo in reinserted_cargos {
            trigger_station_cargo_animation(
                state,
                station_pos,
                crate::StationAnimationTrigger::NewCargo,
                cargo,
            );
        }
    }
    trigger_station_vehicle_load_animation(state, station_pos, state.vehicles[vehicle_idx].pos);
    state.stations[station_idx].income = state.stations[station_idx]
        .income
        .saturating_add(positive_money(payment));
    state.credit_company(vehicle_owner, payment);
    let shown = payment.saturating_add(feeder_total);
    state.stats.cargo_income_earned = state
        .stats
        .cargo_income_earned
        .saturating_add(positive_money(shown));
    if let Some(company) = state.companies.get_mut(vehicle_owner.index()) {
        company.cargo_income_earned = company
            .cargo_income_earned
            .saturating_add(positive_money(payment));
    }
    let profit_vehicle_id = state.vehicles[vehicle_idx].id;
    let head_id = indexed_consist_head_id(state, profit_vehicle_id).unwrap_or(profit_vehicle_id);
    if let Some(head) = state
        .vehicles
        .iter_mut()
        .find(|vehicle| vehicle.id == head_id)
    {
        head.profit_this_year = head.profit_this_year.saturating_add(payment);
    }
    for (feeder_owner, share) in feeder_income_by_owner {
        if let Some(company) = state.companies.get_mut(feeder_owner.index()) {
            company.cargo_income_earned = company
                .cargo_income_earned
                .saturating_add(positive_money(share));
        }
    }
    let vpos = state.vehicles[vehicle_idx].pos;
    state
        .runtime
        .pending_income_popups
        .push(crate::IncomePopup {
            amount: payment,
            at: vpos,
        });
    state
        .runtime
        .pending_sim_events
        .push(crate::sim_events::SimEvent::Income {
            amount: payment,
            at: vpos,
        });
    if shown != 0 {
        state
            .runtime
            .pending_sim_events
            .push(crate::sim_events::SimEvent::VehicleLoadUnload {
                vehicle_id: state.vehicles[vehicle_idx].id,
                at: vpos,
                kind: state.vehicles[vehicle_idx].kind,
            });
    }
    let first_chunk = !state.vehicles[vehicle_idx].cargo_unloading;
    let first_delivery = state.stats.cargo_deliveries == 0 && first_chunk;
    if first_chunk && delivered_units > 0 {
        crate::news::push_cargo_delivery_news(
            state,
            unload_units,
            CargoType::Mail,
            payment,
            station_pos,
            first_delivery,
        );
    }
    if first_chunk {
        state.stats.cargo_deliveries += 1;
        if let Some(company) = state.companies.get_mut(vehicle_owner.index()) {
            company.cargo_deliveries += 1;
        }
    }
    state.stats.cargo_units_delivered += u64::from(unload_units);
    state.stats.cargo_units_final_delivered += u64::from(delivered_units);
    state.vehicles[vehicle_idx].aircraft_mail_cargo = Some(
        u16::try_from(
            state.vehicles[vehicle_idx]
                .aircraft_mail_packets
                .total()
                .min(u32::from(u16::MAX)),
        )
        .unwrap_or(u16::MAX),
    );
    true
}

pub(super) fn unload_vehicles(
    state: &mut GameState,
    tick: u64,
    loaded_this_tick: &[bool],
    unloaded_this_tick: &mut [bool],
) {
    let _ = unload_vehicles_impl::<false>(state, tick, loaded_this_tick, unloaded_this_tick);
}

pub(super) fn unload_vehicles_profiled(
    state: &mut GameState,
    tick: u64,
    loaded_this_tick: &[bool],
    unloaded_this_tick: &mut [bool],
) -> [u64; 8] {
    unload_vehicles_impl::<true>(state, tick, loaded_this_tick, unloaded_this_tick)
}

#[allow(clippy::too_many_lines)]
fn unload_vehicles_impl<const PROFILE: bool>(
    state: &mut GameState,
    _tick: u64,
    loaded_this_tick: &[bool],
    unloaded_this_tick: &mut [bool],
) -> [u64; 8] {
    let fully_indexed = stations_are_fully_map_indexed(state);
    let profile = UnloadProfile::default();
    let mut delivered_industries = Vec::new();
    for (i, loaded_flag) in loaded_this_tick
        .iter()
        .enumerate()
        .take(state.vehicles.len())
    {
        let selection_span = profile.span::<PROFILE>(UnloadPhase::Selection);
        let order_vehicle_idx = vehicle_order_index(state, i);
        if !vehicle_ready_for_station_transfer(
            &state.vehicles[order_vehicle_idx],
            state.construction.road_drive_on_right(),
        ) {
            continue;
        }
        if *loaded_flag {
            continue;
        }
        let mail_unloaded = state.vehicles[i].kind == VehicleKind::Aircraft
            && try_unload_aircraft_mail_packets(state, i, &mut delivered_industries);
        let mail_remaining = state.vehicles[i].kind == VehicleKind::Aircraft
            && !state.vehicles[i].aircraft_mail_packets.is_empty();
        if mail_unloaded {
            unloaded_this_tick[i] = true;
        }
        // Una reserva `MTA_LOAD` ocupa el extremo físico de la cola del
        // vehículo. `Stage` exige que ese contador sea cero y, si se ejecuta
        // antes de la carga, perdería la estación propietaria y dejaría el
        // contador de la estación reteniendo stock para siempre. La visita
        // que la creó debe consumirla en la fase de carga siguiente.
        if state.vehicles[i].cargo_packets.reserved_count() > 0 {
            continue;
        }
        let vcargo = state.vehicles[i].cargo;
        if vcargo == 0 {
            if mail_unloaded {
                if mail_remaining {
                    state.vehicles[i].cargo_unloading = true;
                } else {
                    let _ = finish_vehicle_unloading_if_empty(state, i);
                }
            }
            continue;
        }
        state.vehicles[i].ensure_packets_from_legacy();
        let vpos = state.vehicles[i].pos;
        let vcargo_type = state.vehicles[i].cargo_type;
        let Some(station_idx) = indexed_vehicle_station(state, fully_indexed, &state.vehicles[i])
        else {
            continue;
        };
        if !vehicle_should_unload_at_station(
            &state.vehicles[i],
            &state.vehicles[order_vehicle_idx],
            state,
            station_idx,
        ) {
            continue;
        }
        let cargo_type = vcargo_type.unwrap_or(CargoType::Goods);
        let Some(st) = state.stations.get(station_idx) else {
            continue;
        };
        if !station_matches_current_order(&state.vehicles[order_vehicle_idx], st.pos) {
            continue;
        }
        let station_pos = st.pos;
        if !st.can_service_vehicle(state.vehicles[i].kind) {
            continue;
        }
        // `Station::had_vehicle_of_type` se actualiza al prestar servicio,
        // incluso si la descarga termina siendo rechazada por aceptación,
        // orden o capacidad. Es el historial que consume NewGRF 0x8A.
        crate::news::first_arrival(state, order_vehicle_idx, station_idx);
        drop(selection_span);
        let staging_span = profile.span::<PROFILE>(UnloadPhase::Staging);
        // CargoDist / P2.19: `PrepareUnload` + `Stage` (TRANSFER/DELIVER/KEEP).
        let unload_type = state.vehicles[order_vehicle_idx]
            .orders
            .get(state.vehicles[order_vehicle_idx].current_order)
            .map_or(OrderUnloadType::UnloadIfPossible, |o| o.unload_type());
        let unit_capacity = vehicle_unit_capacity(state, i);
        let cargo_pct = if unit_capacity == 0 {
            0
        } else {
            u8::try_from(
                (u64::from(state.vehicles[i].cargo) * 100 / u64::from(unit_capacity)).min(100),
            )
            .unwrap_or(100)
        };
        let next_stations = crate::VehicleOrder::get_next_stopping_station(
            &state.vehicles[order_vehicle_idx].orders,
            state.vehicles[order_vehicle_idx].cur_implicit_order_index,
            station_pos,
            Some(cargo_pct),
        );
        drop(staging_span);
        let acceptance_span = profile.span::<PROFILE>(UnloadPhase::Acceptance);
        let acceptance = crate::station::station_cargo_acceptance_with_newgrf_and_cargo_catalog(
            &state.map,
            &mut state.industries,
            &state.towns,
            &state.industry_tile_spec_catalog,
            &state.industry_spec_catalog,
            state.climate,
            &state.stations[station_idx],
            cargo_type,
            &state.cargo_spec_catalog,
        );
        let accepted = acceptance.accepted;
        drop(acceptance_span);
        let staging_span = profile.span::<PROFILE>(UnloadPhase::Staging);
        let will_unload = crate::cargo_packet::prepare_unload(
            &mut state.vehicles[i].cargo_packets,
            accepted,
            station_pos,
            &next_stations,
            unload_type,
        );
        if !will_unload {
            // Native CargoUnloading follows UnloadCount, not total cargo:
            // MTA_KEEP passengers must not prevent this service from ending.
            state.vehicles[i].cargo_unloading = mail_remaining;
            continue;
        }

        // `PrepareUnload` crea el pago antes de clasificar cada paquete. Usar
        // la cabeza del consist evita generar una entrada por vagón y permite
        // guardar un CAPY coherente incluso si la descarga es gradual.
        let payment_front_id =
            indexed_consist_head_id(state, state.vehicles[i].id).unwrap_or(state.vehicles[i].id);
        let payment_index = ensure_cargo_payment(state, payment_front_id);

        let speed = vehicle_load_unload_speed(state, i, cargo_type);
        // Tras `Stage`, transfer/deliver están al frente de la lista.
        let unloadable = state.vehicles[i]
            .cargo_packets
            .staged_transfer
            .saturating_add(state.vehicles[i].cargo_packets.staged_deliver);
        let taken = state.vehicles[i]
            .cargo_packets
            .take_amount(speed.min(unloadable));
        if taken.is_empty() {
            continue;
        }
        let unload_units: u32 = taken.iter().map(|p| u32::from(p.count)).sum();
        // OpenTTD reinicia este contador en cuanto una unidad abandona el
        // vehículo, tanto si se entrega como si queda en trasbordo.
        state.stations[station_idx].time_since_unload = 0;
        let vehicle_owner = state.vehicles[i].owner;
        if let Some(from) = state.vehicles[i].last_pickup_station {
            let capacity = unit_capacity.max(unload_units);
            let travel_time = state.vehicles[i]
                .last_depart_tick
                .map(|depart| state.tick.get().saturating_sub(depart))
                .and_then(|t| u32::try_from(t).ok())
                .unwrap_or(0);
            state.link_graph.record_trip(
                from,
                station_pos,
                cargo_type,
                unload_units,
                capacity,
                travel_time,
            );
        }
        let mut payment = 0_i64;
        let mut feeder_total = 0_i64;
        let mut feeder_income_by_owner: Vec<(crate::company::CompanyId, i64)> = Vec::new();
        let mut taken = taken;
        let town_cargo = cargo_type.is_town_cargo();
        let mut reinsert_mask = Vec::with_capacity(taken.len());
        let mut delivered_units = 0_u32;
        let mut physically_delivered_units = 0_u32;
        drop(staging_span);
        let packets_span = profile.span::<PROFILE>(UnloadPhase::Packets);
        for packet in &mut taken {
            // P3.16: pago por tramos recorridos (`GetDistance`), no Manhattan origen→destino.
            let distance = packet.get_distance(station_pos);
            let part = packet_income(state, packet, distance);
            let _ = crate::subsidy::try_award_subsidy(
                state,
                station_pos,
                packet.cargo,
                packet.source,
                vehicle_owner,
            );
            let part = part.saturating_mul(crate::subsidy::delivery_income_multiplier(
                state,
                station_pos,
                packet.cargo,
                packet.source,
                vehicle_owner,
            ));
            let action = crate::cargo_packet::choose_cargo_action(
                packet,
                station_pos,
                &next_stations,
                unload_type,
                accepted,
            );
            let mut reinsert_packet = action == crate::cargo_packet::CargoUnloadAction::Transfer;
            match action {
                crate::cargo_packet::CargoUnloadAction::Transfer => {
                    if !packet.feeder_paid
                        && let Some(first) = packet.first_station
                        && first != station_pos
                    {
                        let share = crate::company::feeder_share_of(part);
                        if share > 0 {
                            packet.feeder_share = packet.feeder_share.saturating_add(share);
                            if let Some(cargo_payment) = state.cargo_payments.get_mut(payment_index)
                            {
                                // `PayTransfer` sólo actualiza la parte visual
                                // del pago; el crédito monetario se concreta
                                // cuando la entrega final liquida el feeder.
                                cargo_payment.visual_transfer =
                                    cargo_payment.visual_transfer.saturating_add(share);
                            }
                        }
                    }
                }
                crate::cargo_packet::CargoUnloadAction::Deliver => {
                    let (accepted_industry, destinations) = deliver_goods_to_industries(
                        state,
                        station_idx,
                        packet.cargo,
                        u32::from(packet.count),
                        packet.source,
                        vehicle_owner,
                    );
                    for industry_idx in destinations {
                        if !delivered_industries.contains(&industry_idx) {
                            delivered_industries.push(industry_idx);
                        }
                    }
                    // `DeliverGoodsToIndustry` ya registró cada porción
                    // aceptada por una industria. El remanente corresponde a
                    // la aceptación de la estación/pueblo y debe pasar por la
                    // segunda llamada nativa de `AddCargoDelivery`.
                    let accepted_industry = accepted_industry.min(u32::from(packet.count));
                    // El ledger V1 sólo retira un packet entero cuando su
                    // receptor aceptó todas sus unidades. Una aceptación
                    // parcial conserva la semántica histórica de reencolar
                    // el packet completo, antes que perder su remanente.
                    // DeliverGoods accepts every unit when houses contribute
                    // always_accepted. Goods delivered to a town need no industry.
                    let final_delivery = town_cargo
                        || acceptance.always_accepted
                        || accepted_industry == u32::from(packet.count);
                    if final_delivery {
                        physically_delivered_units =
                            physically_delivered_units.saturating_add(u32::from(packet.count));
                        if let Some(company) = state.companies.get_mut(vehicle_owner.index()) {
                            company
                                .cargo_units_delivered_by_type
                                .record_final_delivery(packet.cargo, u32::from(packet.count));
                        }
                    } else {
                        // Una parada de freight sin receptor final conserva la
                        // carga descargada. No debe desaparecer por confundir
                        // un `Deliver` genérico con aceptación de industria.
                        reinsert_packet = true;
                    }
                    let station_town = town::nearest_town_index(&state.towns, station_pos)
                        .filter(|(_, distance)| *distance <= town::TOWN_AUTHORITY_RADIUS)
                        .and_then(|(index, _)| state.towns.get(index).map(|town| town.id));
                    let cargo_source = cargo_source_for_monitor(state, packet.cargo, packet.source);
                    state.runtime.cargo_monitor.add_cargo_delivery(
                        packet.cargo,
                        vehicle_owner,
                        u32::from(packet.count).saturating_sub(accepted_industry),
                        cargo_source,
                        station_town,
                        None,
                    );
                    delivered_units = delivered_units.saturating_add(u32::from(packet.count));
                    let gross_part = part;
                    let mut deliverer_part = part;
                    if !packet.feeder_paid
                        && packet.feeder_share > 0
                        && let Some(first) = packet.first_station
                        && first != station_pos
                        && let Some(feeder_st) = state.stations.iter().find(|s| s.pos == first)
                    {
                        let feeder_owner = feeder_st.owner;
                        let accumulated = packet.feeder_share;
                        state.credit_company(feeder_owner, accumulated);
                        feeder_total = feeder_total.saturating_add(accumulated);
                        if let Some((_, acc)) = feeder_income_by_owner
                            .iter_mut()
                            .find(|(id, _)| *id == feeder_owner)
                        {
                            *acc = acc.saturating_add(accumulated);
                        } else {
                            feeder_income_by_owner.push((feeder_owner, accumulated));
                        }
                        packet.feeder_paid = true;
                        deliverer_part = part.saturating_sub(accumulated);
                    }
                    payment = payment.saturating_add(deliverer_part);
                    if let Some(cargo_payment) = state.cargo_payments.get_mut(payment_index) {
                        cargo_payment.route_profit =
                            cargo_payment.route_profit.saturating_add(gross_part);
                        cargo_payment.visual_profit =
                            cargo_payment.visual_profit.saturating_add(deliverer_part);
                    }
                }
                crate::cargo_packet::CargoUnloadAction::Keep
                | crate::cargo_packet::CargoUnloadAction::Load => {}
            }
            reinsert_mask.push(reinsert_packet);
        }
        drop(packets_span);
        let _commit_span = profile.span::<PROFILE>(UnloadPhase::Commit);

        if delivered_units > 0 {
            // `GoodsEntry::State` conserva el flag histórico de la acción
            // `Deliver` para CB140/var69, incluso si freight se vuelve a
            // encolar por no tener industria receptora. El ledger físico V1
            // se contabiliza por separado en `physically_delivered_units`.
            state.stations[station_idx]
                .goods
                .get_mut(cargo_type)
                .mark_final_delivery();
        }
        if (town_cargo || acceptance.always_accepted) && physically_delivered_units > 0 {
            town::record_delivery_near_town(
                &mut state.towns,
                station_pos,
                cargo_type,
                physically_delivered_units,
            );
        }
        let mut reinserted = Vec::new();
        let mut reinserted_cargos = Vec::new();
        for (mut p, reinsert_packet) in taken.into_iter().zip(reinsert_mask) {
            // Un trasbordo, o un freight sin receptor final, conserva el
            // packet en la cola. Una entrega realmente aceptada ya fue
            // contabilizada arriba y reinsertarla duplicaría carga física.
            if reinsert_packet {
                p.update_unloading_tile(station_pos);
                p.next_hop = None;
                if !reinserted_cargos.contains(&p.cargo) {
                    reinserted_cargos.push(p.cargo);
                }
                reinserted.push(p);
            }
        }
        if !reinserted.is_empty() {
            let reinsert_span = profile.span::<PROFILE>(UnloadPhase::Reinsert);
            state.stations[station_idx].push_waiting_packets(reinserted);
            drop(reinsert_span);
            for cargo in reinserted_cargos {
                let _events_span = profile.span::<PROFILE>(UnloadPhase::StationEvents);
                trigger_station_cargo_animation(
                    state,
                    station_pos,
                    crate::StationAnimationTrigger::NewCargo,
                    cargo,
                );
            }
        }
        let events_span = profile.span::<PROFILE>(UnloadPhase::StationEvents);
        trigger_station_vehicle_load_animation(state, station_pos, vpos);
        drop(events_span);
        state.stations[station_idx].income = state.stations[station_idx]
            .income
            .saturating_add(positive_money(payment));
        state.credit_company(vehicle_owner, payment);
        let shown = payment.saturating_add(feeder_total);
        state.stats.cargo_income_earned = state
            .stats
            .cargo_income_earned
            .saturating_add(positive_money(shown));
        if let Some(c) = state.companies.get_mut(vehicle_owner.index()) {
            c.cargo_income_earned = c
                .cargo_income_earned
                .saturating_add(positive_money(payment));
        }
        let profit_vehicle_id = state.vehicles[i].id;
        let head_id =
            indexed_consist_head_id(state, profit_vehicle_id).unwrap_or(profit_vehicle_id);
        if let Some(head) = state.vehicles.iter_mut().find(|v| v.id == head_id) {
            head.profit_this_year = head.profit_this_year.saturating_add(payment);
        }
        for (fo, share) in feeder_income_by_owner {
            if let Some(c) = state.companies.get_mut(fo.index()) {
                c.cargo_income_earned = c.cargo_income_earned.saturating_add(positive_money(share));
            }
        }
        state
            .runtime
            .pending_income_popups
            .push(crate::IncomePopup {
                amount: payment,
                at: vpos,
            });
        state
            .runtime
            .pending_sim_events
            .push(crate::sim_events::SimEvent::Income {
                amount: payment,
                at: vpos,
            });
        // OpenTTD calls `PlayVehicleSound(VSE_LOAD_UNLOAD)` when the route
        // profit is committed. `shown` includes feeder income, so transfers
        // also receive the callback even when the direct delivery amount is
        // zero.
        if shown != 0 {
            state
                .runtime
                .pending_sim_events
                .push(crate::sim_events::SimEvent::VehicleLoadUnload {
                    vehicle_id: state.vehicles[i].id,
                    at: vpos,
                    kind: state.vehicles[i].kind,
                });
        }
        let first_chunk = !state.vehicles[i].cargo_unloading;
        let first_delivery = state.stats.cargo_deliveries == 0 && first_chunk;
        // Sólo una aceptación física suma el ledger final; una descarga en
        // una parada intermedia o sin receptor no dispara una noticia.
        let final_delivery = physically_delivered_units > 0;
        if first_chunk && final_delivery {
            crate::news::push_cargo_delivery_news(
                state,
                unload_units,
                cargo_type,
                payment,
                station_pos,
                first_delivery,
            );
        }
        if first_chunk {
            state.stats.cargo_deliveries += 1;
            if let Some(c) = state.companies.get_mut(vehicle_owner.index()) {
                c.cargo_deliveries += 1;
            }
        }
        state.stats.cargo_units_delivered += u64::from(unload_units);
        state.stats.cargo_units_final_delivered += u64::from(physically_delivered_units);
        state.vehicles[i].sync_cargo_from_packets();
        unloaded_this_tick[i] = true;

        if state.vehicles[i].cargo == 0 {
            if mail_remaining {
                state.vehicles[i].clear_cargo();
                state.vehicles[i].cargo_unloading = true;
            } else if defer_consist_order_advance(state, order_vehicle_idx, i) {
                let _ = clear_vehicle_unloading_if_empty(state, i);
            } else {
                let _ = finish_vehicle_unloading_if_empty(state, i);
            }
        } else {
            // Remaining KEEP packets stay aboard, but are not an unfinished
            // unload. Match native UnloadCount after this gradual chunk.
            state.vehicles[i].cargo_unloading = unload_units < unloadable;
        }
        if mail_remaining {
            state.vehicles[i].cargo_unloading = true;
        }
        if !state.vehicles[i].cargo_unloading
            && bus_service_should_attempt_loading(&state.vehicles[i])
        {
            // This tick cannot load after unloading. Keep the stop window
            // open for that next attempt, including around retained cargo.
            state.vehicles[i].cargo_loading = true;
        }
    }

    let finish_span = profile.span::<PROFILE>(UnloadPhase::Finish);
    finish_consist_unloading(state, unloaded_this_tick);

    for industry_idx in delivered_industries {
        if !state
            .runtime
            .pending_industry_deliveries
            .contains(&industry_idx)
        {
            state.runtime.pending_industry_deliveries.push(industry_idx);
        }
    }

    // Native unload records usage/capacity; it keeps the last published flows
    // until LinkGraphSchedule::JoinNext. Never run Demand/MCF in this phase.
    purge_finished_runtime_payments(state);
    drop(finish_span);
    profile.finish()
}

#[allow(clippy::too_many_lines)]
pub(super) fn load_vehicles(
    state: &mut GameState,
    loaded_this_tick: &mut [bool],
    unloaded_this_tick: &[bool],
) {
    let fully_indexed = stations_are_fully_map_indexed(state);
    release_invalid_vehicle_reservations(state);
    // Si no existe ninguna fuente posible, ningún vehículo puede iniciar una
    // carga este tick. Evitar el barrido de toda la flota es especialmente
    // importante al importar un SAV que todavía no contiene `INDY`/stocks.
    // Un vehículo que ya estaba en carga debe seguir pasando por la lógica
    // normal para cerrar correctamente una orden `full_load` sin mercancía.
    // La excepción es la primera visita física a una parada: el intento vacío
    // registra `last_speed`, que habilita `selectgoods` para que la siguiente
    // producción urbana pueda llevar pasajeros al andén.
    let has_loadable_supply = has_loadable_supply(state);
    let has_pending_empty_station_attempt = state.vehicles.iter().any(|vehicle| {
        vehicle.awaiting_load_window
            && vehicle.cargo == 0
            && vehicle
                .current_order_ref()
                .is_some_and(|order| order.is_station_like() && !order.no_load())
            && indexed_vehicle_station(state, fully_indexed, vehicle).is_some()
    });
    if !has_loadable_supply
        && !has_pending_empty_station_attempt
        && !state.vehicles.iter().any(|vehicle| vehicle.cargo_loading)
        && !state
            .vehicles
            .iter()
            .any(|vehicle| vehicle.cargo_packets.reserved_count() > 0)
        && !state.vehicles.iter().any(|vehicle| {
            vehicle
                .current_order_ref()
                .is_some_and(|order| order.station_refit_requested())
        })
    {
        return;
    }

    for (i, loaded_flag) in loaded_this_tick
        .iter_mut()
        .enumerate()
        .take(state.vehicles.len())
    {
        let order_vehicle_idx = vehicle_order_index(state, i);
        if !vehicle_ready_for_station_transfer(
            &state.vehicles[order_vehicle_idx],
            state.construction.road_drive_on_right(),
        ) {
            continue;
        }
        // El refit de estación se evalúa antes de los filtros de capacidad y
        // de locomotora sin vagón: `HandleStationRefit` forma parte de la
        // misma fase que la carga y no depende de que haya stock disponible.
        if state.vehicles[i]
            .current_order_ref()
            .is_some_and(|o| o.station_refit_requested())
            && let Some(station_idx) =
                indexed_vehicle_station(state, fully_indexed, &state.vehicles[i])
        {
            maybe_refit_at_station(state, i, station_idx);
        }
        let allow_top_up = state.vehicles[order_vehicle_idx]
            .orders
            .get(state.vehicles[order_vehicle_idx].current_order)
            .is_some_and(|o| o.is_full_load_order());
        let no_load = state.vehicles[order_vehicle_idx]
            .orders
            .get(state.vehicles[order_vehicle_idx].current_order)
            .is_some_and(|o| o.no_load());
        if no_load {
            continue;
        }
        let loading = state.vehicles[i].cargo_loading;
        let mut has_reserved_load = state.vehicles[i].cargo_packets.reserved_count() > 0;
        let unit_capacity = vehicle_unit_capacity(state, i);
        // A normal service also fills the free seats around MTA_KEEP cargo.
        // Outside a loading window, only an existing gradual/full load may
        // continue; driving through a station must not start another pickup.
        if state.vehicles[i].cargo != 0
            && !allow_top_up
            && !loading
            && !has_reserved_load
            && !state.vehicles[order_vehicle_idx].awaiting_load_window
        {
            continue;
        }
        if state.vehicles[i].cargo_unloading {
            // Descarga gradual: no cargar en el mismo tick.
            continue;
        }
        // Una locomotora definida por motor no transporta carga por sí sola:
        // necesita al menos un vagón en su consist. Los trenes genéricos sin
        // engine_id se preservan para escenarios y saves antiguos.
        let locomotive_without_wagon = state.vehicles[i].kind == VehicleKind::Train
            && state.vehicles[i].engine_id.is_some_and(|engine_id| {
                crate::engine::engine_in_catalog(&state.engine_catalog, engine_id)
                    .or_else(|| crate::engine::engine_by_id(engine_id))
                    .is_some_and(crate::engine::EngineDef::is_train_engine)
            })
            && {
                let vehicle_id = state.vehicles[i].id;
                state.runtime.fleet_index.slot(vehicle_id).map_or_else(
                    || crate::consist_unit_ids(&state.vehicles, vehicle_id).len(),
                    |_| state.runtime.fleet_index.consist(vehicle_id).len(),
                ) <= 1
            };
        let can_load_aircraft_mail = state.vehicles[i].kind == VehicleKind::Aircraft
            && state.vehicles[i]
                .aircraft_mail_capacity
                .is_some_and(|capacity| {
                    state.vehicles[i].aircraft_mail_packets.total() < u32::from(capacity)
                });
        let primary_can_load = unit_capacity > 0 && !locomotive_without_wagon;
        if !primary_can_load && !can_load_aircraft_mail {
            state.vehicles[i].cargo_loading = false;
            continue;
        }
        if (allow_top_up || loading)
            && state.vehicles[i].cargo >= unit_capacity
            && !can_load_aircraft_mail
            && !has_reserved_load
        {
            state.vehicles[i].cargo_loading = false;
            continue;
        }
        let vehicle_kind = state.vehicles[i].kind;
        let physical_station = indexed_vehicle_station(state, fully_indexed, &state.vehicles[i]);
        let Some(station_idx) = physical_station
            .or_else(|| station_index_for_industry_load(state, fully_indexed, &state.vehicles[i]))
        else {
            continue;
        };
        let Some(station) = state.stations.get(station_idx) else {
            continue;
        };
        if !station.can_service_vehicle(vehicle_kind) {
            continue;
        }
        if !station_matches_current_order(&state.vehicles[order_vehicle_idx], station.pos) {
            continue;
        }
        if physical_station.is_some() {
            crate::news::first_arrival(state, order_vehicle_idx, station_idx);
        }
        let physically_at = physical_station == Some(station_idx);

        if unloaded_this_tick[i] {
            continue;
        }
        if !has_reserved_load && primary_can_load && allow_top_up {
            let _ = reserve_vehicle_cargo_at_station(state, i, order_vehicle_idx, station_idx);
            has_reserved_load = state.vehicles[i].cargo_packets.reserved_count() > 0;
        }
        if has_reserved_load {
            if primary_can_load {
                let _ = try_load_reserved_from_station(
                    state,
                    i,
                    order_vehicle_idx,
                    station_idx,
                    loaded_flag,
                );
            }
            continue;
        }
        if can_load_aircraft_mail {
            let _ = try_load_aircraft_mail_from_station_waiting_cargo(
                state,
                i,
                station_idx,
                loaded_flag,
            );
        }
        if primary_can_load
            && try_load_from_industry(state, i, order_vehicle_idx, station_idx, loaded_flag)
        {
            continue;
        }
        // Con `MoveGoodsToStation` la mina vuelca al andén: el camión en la tesela de la
        // industria carga de la estación que la cubre aunque no esté físicamente en ella.
        if primary_can_load
            && (physically_at
                || station_has_industry_waiting(state, station_idx, &state.vehicles[i]))
        {
            try_load_from_station_waiting_cargo(
                state,
                i,
                order_vehicle_idx,
                station_idx,
                loaded_flag,
            );
        }
    }
    finish_consist_loading(state, loaded_this_tick);
}

/// Devuelve la sección `MTA_LOAD` cuando la orden que debía recibirla ya no
/// forma parte de la ruta. `OpenTTD` cancela la carga al borrar la orden; sin
/// esta frontera, una mutación de órdenes dejaría packets fuera de la estación
/// y el `reserved_count` del andén retenido indefinidamente.
fn release_invalid_vehicle_reservations(state: &mut GameState) {
    let pending = state
        .vehicles
        .iter()
        .enumerate()
        .filter_map(|(vehicle_idx, vehicle)| {
            let source = vehicle.cargo_packets.reservation_station?;
            if vehicle.cargo_packets.reserved_count() == 0
                || vehicle_route_contains_station(state, vehicle_idx, source)
            {
                return None;
            }
            Some((vehicle_idx, source, vehicle.pos))
        })
        .collect::<Vec<_>>();

    for (vehicle_idx, source, current_tile) in pending {
        let Some(station_idx) = state
            .stations
            .iter()
            .position(|station| station.pos == source)
        else {
            continue;
        };
        let amount = state.vehicles[vehicle_idx].cargo_packets.reserved_count();
        let returned = state.stations[station_idx]
            .cargo_packets
            .return_reserved_from_vehicle(
                source,
                &mut state.vehicles[vehicle_idx].cargo_packets,
                amount,
                None,
                current_tile,
            );
        if returned == 0 {
            continue;
        }
        state.stations[station_idx].sync_stock_from_packets();
        state.vehicles[vehicle_idx].sync_cargo_from_packets();
        if state.vehicles[vehicle_idx].cargo_packets.reserved_count() == 0 {
            state.vehicles[vehicle_idx].cargo_loading = false;
        }
    }
}

fn vehicle_order_index(state: &GameState, vehicle_idx: usize) -> usize {
    let mut current = vehicle_idx;
    let mut visited = 0_usize;
    while let Some(previous_id) = state.vehicles[current].prev_unit {
        let Some(previous_idx) = state
            .runtime
            .fleet_index
            .lookup_slot(&state.vehicles, previous_id)
        else {
            break;
        };
        current = previous_idx;
        visited = visited.saturating_add(1);
        if visited >= 256 {
            break;
        }
    }
    current
}

fn vehicle_route_contains_station(
    state: &GameState,
    vehicle_idx: usize,
    station: TileCoord,
) -> bool {
    let vehicle = &state.vehicles[vehicle_order_index(state, vehicle_idx)];
    if vehicle.orders.is_empty() {
        return false;
    }
    let start = vehicle.current_order % vehicle.orders.len();
    (0..vehicle.orders.len()).any(|offset| {
        matches!(
            vehicle.orders[(start + offset) % vehicle.orders.len()],
            crate::VehicleOrder::Station {
                station: order_station,
                ..
            } if order_station == station
        )
    })
}

fn defer_consist_order_advance(
    state: &GameState,
    order_vehicle_idx: usize,
    vehicle_idx: usize,
) -> bool {
    order_vehicle_idx != vehicle_idx || state.vehicles[order_vehicle_idx].next_unit.is_some()
}

fn finish_consist_loading(state: &mut GameState, loaded_this_tick: &[bool]) {
    let heads: Vec<_> = state
        .vehicles
        .iter()
        .enumerate()
        .filter(|(_, vehicle)| vehicle.prev_unit.is_none() && vehicle.next_unit.is_some())
        .map(|(idx, _)| idx)
        .collect();
    for head_idx in heads {
        let mut units = Vec::new();
        let mut current = Some(head_idx);
        let mut visited = 0_usize;
        while let Some(idx) = current {
            units.push(idx);
            current = state.vehicles[idx].next_unit.and_then(|next_id| {
                state
                    .runtime
                    .fleet_index
                    .lookup_slot(&state.vehicles, next_id)
            });
            visited = visited.saturating_add(1);
            if visited >= 256 {
                break;
            }
        }
        if !units
            .iter()
            .any(|&idx| loaded_this_tick.get(idx).copied().unwrap_or(false))
            || units.iter().any(|&idx| {
                state.vehicles[idx].cargo_loading
                    || state.vehicles[idx].cargo_packets.reserved_count() > 0
            })
        {
            continue;
        }
        let consist_load = units
            .iter()
            .map(|&idx| {
                let capacity = vehicle_unit_capacity(state, idx);
                let vehicle = &state.vehicles[idx];
                (
                    vehicle
                        .cargo_type
                        .or_else(|| vehicle.cargo_packets.primary_type())
                        .unwrap_or(CargoType::Passengers),
                    vehicle.cargo,
                    capacity,
                )
            })
            .collect::<Vec<_>>();
        let should_wait = state.vehicles[head_idx]
            .current_order_ref()
            .is_some_and(|order| order.should_wait_for_consist_loading(&consist_load));
        if !should_wait {
            state.vehicles[head_idx].advance_after_consist_loading();
        }
    }
}

fn finish_consist_unloading(state: &mut GameState, unloaded_this_tick: &[bool]) {
    let heads: Vec<_> = state
        .vehicles
        .iter()
        .enumerate()
        .filter(|(_, vehicle)| vehicle.prev_unit.is_none() && vehicle.next_unit.is_some())
        .map(|(idx, _)| idx)
        .collect();
    for head_idx in heads {
        let mut units = Vec::new();
        let mut current = Some(head_idx);
        let mut visited = 0_usize;
        while let Some(idx) = current {
            units.push(idx);
            current = state.vehicles[idx].next_unit.and_then(|next_id| {
                state
                    .runtime
                    .fleet_index
                    .lookup_slot(&state.vehicles, next_id)
            });
            visited = visited.saturating_add(1);
            if visited >= 256 {
                break;
            }
        }
        if !units
            .iter()
            .any(|&idx| unloaded_this_tick.get(idx).copied().unwrap_or(false))
        {
            continue;
        }
        let all_empty = units.iter().all(|&idx| {
            state.vehicles[idx].cargo == 0 && state.vehicles[idx].aircraft_mail_packets.is_empty()
        });
        if !all_empty {
            // KEEP y la mercancía que ya se volvió a cargar no cuentan como
            // descarga pendiente. La cabeza vacía sólo refleja a los vagones
            // hasta que termine su último lote.
            let pending = units.iter().any(|&idx| {
                let unit = &state.vehicles[idx];
                unit.cargo_unloading && (unit.cargo != 0 || !unit.aircraft_mail_packets.is_empty())
            });
            state.vehicles[head_idx].cargo_unloading = pending;
            continue;
        }
        for &idx in &units {
            if state.vehicles[idx].cargo_unloading {
                let _ = clear_vehicle_unloading_if_empty(state, idx);
            }
        }
        state.vehicles[head_idx].advance_after_unloading();
        state.vehicles[head_idx].sync_order_destination_with_stations(&state.map, &state.stations);
        trigger_vehicle_empty_if_consist_empty(state, head_idx);
    }
}

/// Aplica el refit de una orden de estación al consist completo.
///
/// `OpenTTD` ejecuta esta operación fuera del depósito con `auto_refit=true`,
/// incluso cuando la orden contiene un cargo fijo. Por eso el callback
/// `CBID_VEHICLE_REFIT_COST` debe conceder explícitamente el bit 14; las
/// unidades que no lo conceden conservan su configuración y no abortan el
/// resto del consist. El coste se cobra una sola vez por cada unidad que se
/// cambia, antes de mutar ninguna de ellas.
#[allow(clippy::too_many_lines)]
fn maybe_refit_at_station(state: &mut GameState, vehicle_idx: usize, station_idx: usize) -> bool {
    let vehicle_owner = state.vehicles[vehicle_idx].owner;
    let Some(order) = state.vehicles[vehicle_idx].current_order_ref().copied() else {
        return false;
    };
    let crate::VehicleOrder::Station {
        station: order_station,
        refit_cargo,
        auto_refit,
        implicit,
        ..
    } = order
    else {
        return false;
    };
    if implicit || (!auto_refit && refit_cargo.is_none()) {
        return false;
    }
    // La función se llama después de verificar la tesela física, pero deja la
    // guarda aquí para que los tests y callers futuros no puedan refitar fuera
    // de una terminal.
    if station_idx >= state.stations.len()
        || state.stations[station_idx].pos != order_station
        || !station::vehicle_physically_at_station(
            &state.map,
            &state.vehicles[vehicle_idx],
            &state.stations[station_idx],
        )
    {
        return false;
    }
    let head_id = indexed_consist_head_id(state, state.vehicles[vehicle_idx].id)
        .unwrap_or(state.vehicles[vehicle_idx].id);
    // Una orden pertenece a la cabeza. Las unidades articuladas pueden tener
    // la misma tesela, pero no deben iniciar una segunda operación.
    if state.vehicles[vehicle_idx].id != head_id {
        return false;
    }
    let unit_ids = {
        let indexed = state.runtime.fleet_index.consist(head_id);
        if indexed.is_empty() {
            crate::consist_unit_ids(&state.vehicles, head_id)
        } else {
            indexed.to_vec()
        }
    };
    if unit_ids.is_empty() {
        return false;
    }
    // Igual que `IsEmptyAction`: un consist parcialmente cargado no cambia de
    // tipo a mitad de una visita.
    for unit_id in &unit_ids {
        let Some(idx) = state.vehicles.iter().position(|v| v.id == *unit_id) else {
            return false;
        };
        state.vehicles[idx].ensure_packets_from_legacy();
        if state.vehicles[idx].cargo > 0 {
            return false;
        }
    }

    state.stations[station_idx].ensure_packets_from_stock();
    let next_stations = crate::VehicleOrder::get_next_stopping_station(
        &state.vehicles[vehicle_idx].orders,
        state.vehicles[vehicle_idx].cur_implicit_order_index,
        order_station,
        None,
    );
    let targets: Vec<(u32, CargoType)> = if let Some(target) = refit_cargo {
        unit_ids
            .iter()
            .copied()
            .map(|unit_id| (unit_id, target))
            .collect()
    } else {
        station_auto_refit_targets(state, station_idx, &unit_ids, &next_stations)
    };
    if targets.is_empty() {
        return false;
    }

    let mut refits = Vec::new();
    let mut total_cost = 0_i64;
    for (unit_id, target) in targets {
        let Some(idx) = state.vehicles.iter().position(|v| v.id == unit_id) else {
            continue;
        };
        if state.vehicles[idx].cargo_type == Some(target) {
            continue;
        }
        if !refit_options_for_station_unit(state, idx).contains(&target) {
            continue;
        }
        let engine = state.vehicles[idx]
            .engine_id
            .and_then(|id| crate::engine::engine_in_catalog(&state.engine_catalog, id))
            .or_else(|| {
                state.vehicles[idx]
                    .engine_id
                    .and_then(crate::engine::engine_by_id)
            });
        let Some(engine) = engine else {
            // Vehículos de escenarios sin motor catalogado no tienen callback
            // de coste; conservamos la capacidad legacy sin cobrar.
            refits.push((idx, target, 0_i64));
            continue;
        };
        let subtype = state.vehicles[idx].cargo_subtype;
        let (cost, auto_allowed) = crate::economy::vehicle_refit_cost_with_callbacks(
            &state.global_economy,
            engine,
            &mut state.vehicles[idx],
            target,
            subtype,
            state.climate,
            &state.cargo_spec_catalog,
        );
        // Station refit siempre pasa por la ruta automática de OpenTTD; el
        // bit 14 no se aplica sólo al sentinel `CARGO_AUTO_REFIT`.
        if !auto_allowed {
            continue;
        }
        total_cost = total_cost.saturating_add(cost);
        refits.push((idx, target, cost));
    }
    if refits.is_empty() || total_cost > state.company_economy(vehicle_owner).money {
        return false;
    }

    for (idx, target, _cost) in refits {
        let engine = state.vehicles[idx]
            .engine_id
            .and_then(|id| crate::engine::engine_in_catalog(&state.engine_catalog, id));
        state.vehicles[idx].cargo_type = Some(target);
        state.vehicles[idx].aircraft_mail_capacity =
            if state.vehicles[idx].kind == VehicleKind::Aircraft {
                engine.and_then(|engine| {
                    crate::newgrf_callback::resolve_aircraft_mail_capacity(
                        engine,
                        &mut state.vehicles[idx],
                        target,
                        &state.cargo_spec_catalog,
                    )
                })
            } else {
                None
            };
        state.vehicles[idx].clamp_aircraft_mail_cargo();
        if let Some(engine) = engine {
            let callback_capacity = crate::newgrf_callback::resolve_vehicle_refit_capacity_callback(
                engine,
                &mut state.vehicles[idx],
                target,
            );
            let property_capacity =
                crate::newgrf_callback::resolve_vehicle_capacity_property_callback(
                    engine,
                    &mut state.vehicles[idx],
                )
                .map(|capacity| {
                    crate::cargo_spec::apply_cargo_capacity_multiplier(
                        capacity,
                        &state.cargo_spec_catalog,
                        target,
                    )
                })
                .or_else(|| {
                    (engine.capacity > 0).then(|| {
                        crate::cargo_spec::apply_cargo_capacity_multiplier(
                            engine.capacity,
                            &state.cargo_spec_catalog,
                            target,
                        )
                    })
                });
            if let Some(capacity) = callback_capacity.or(property_capacity) {
                state.vehicles[idx].capacity = capacity;
                state.vehicles[idx].refit_capacity = u16::try_from(capacity).unwrap_or(u16::MAX);
            }
        }
        if state.vehicles[idx].refit_capacity == 0 {
            state.vehicles[idx].refit_capacity =
                u16::try_from(state.vehicles[idx].capacity).unwrap_or(u16::MAX);
        }
    }
    if state
        .vehicles
        .iter()
        .find(|vehicle| vehicle.id == head_id)
        .is_some_and(|vehicle| vehicle.kind == VehicleKind::Train)
    {
        crate::train_consist::consist_changed_with_map_and_catalog_and_cargo_with_freight_multiplier_and_wagon_speed_limits(
            &mut state.vehicles,
            head_id,
            Some(&state.map),
            &state.engine_catalog,
            &state.cargo_spec_catalog,
            state.freight_trains,
            state.construction.wagon_speed_limits,
        );
    }
    state.debit_company(vehicle_owner, total_cost);
    true
}

/// Elige el cargo de cada unidad para un autorefit de estación.
///
/// `HandleStationRefit` no fuerza un único tipo para todo el consist: primero
/// retira la capacidad de la unidad actual y prefiere el candidato con menos
/// capacidad restante en las otras unidades; los empates se resuelven por
/// stock disponible. Mantener esa cuenta local evita que una cabeza y un
/// vagón con cargas distintas converjan siempre al primer cargo de la lista.
fn station_auto_refit_targets(
    state: &GameState,
    station_idx: usize,
    unit_ids: &[u32],
    next_stations: &[TileCoord],
) -> Vec<(u32, CargoType)> {
    let mut capacity_left = std::collections::HashMap::<CargoType, u32>::new();
    for &unit_id in unit_ids {
        let Some(vehicle) = state.vehicles.iter().find(|vehicle| vehicle.id == unit_id) else {
            continue;
        };
        if let Some(cargo) = vehicle.cargo_type {
            let entry = capacity_left.entry(cargo).or_default();
            *entry = entry.saturating_add(vehicle.capacity);
        }
    }

    let mut targets = Vec::new();
    for &unit_id in unit_ids {
        let Some(vehicle_idx) = state
            .vehicles
            .iter()
            .position(|vehicle| vehicle.id == unit_id)
        else {
            continue;
        };
        let current_cargo = state.vehicles[vehicle_idx].cargo_type;
        if let Some(cargo) = current_cargo
            && let Some(capacity) = capacity_left.get_mut(&cargo)
        {
            *capacity = capacity.saturating_sub(state.vehicles[vehicle_idx].capacity);
        }

        let station = &state.stations[station_idx];
        let mut candidates = crate::cargo::ALL_CARGO_TYPES.to_vec();
        candidates.extend(station.cargo_stock.custom_entries().map(|(cargo, _)| cargo));
        candidates.retain(|cargo| {
            station.cargo_stock.get(*cargo) > 0
                && station.accepts_cargo(*cargo)
                && station.cargo_packets.has_cargo_for(*cargo, next_stations)
                && refit_options_for_station_unit(state, vehicle_idx).contains(cargo)
                && station_refit_capacity_for_target(state, vehicle_idx, *cargo) > 0
        });

        let mut selected = current_cargo.filter(|cargo| candidates.contains(cargo));
        for cargo in candidates {
            let remaining = capacity_left.get(&cargo).copied().unwrap_or(0);
            let better = selected.is_none_or(|selected_cargo| {
                let selected_remaining = capacity_left.get(&selected_cargo).copied().unwrap_or(0);
                remaining < selected_remaining
                    || (remaining == selected_remaining
                        && station.cargo_stock.get(cargo) > station.cargo_stock.get(selected_cargo))
            });
            if better {
                selected = Some(cargo);
            }
        }

        if let Some(target) = selected {
            let capacity = if current_cargo == Some(target) {
                state.vehicles[vehicle_idx].capacity
            } else {
                station_refit_capacity_for_target(state, vehicle_idx, target)
            };
            let entry = capacity_left.entry(target).or_default();
            *entry = entry.saturating_add(capacity);
            targets.push((unit_id, target));
        } else if let Some(cargo) = current_cargo {
            let entry = capacity_left.entry(cargo).or_default();
            *entry = entry.saturating_add(state.vehicles[vehicle_idx].capacity);
        }
    }
    targets
}

/// Capacidad que `DetermineCapacity` usaría para una unidad y cargo destino.
///
/// La consulta se hace sobre una copia: los callbacks pueden escribir
/// registros persistentes y una evaluación de selección no debe mutar el
/// vehículo real antes de que el refit haya sido aceptado.
fn station_refit_capacity_for_target(
    state: &GameState,
    vehicle_idx: usize,
    cargo: CargoType,
) -> u32 {
    let vehicle = &state.vehicles[vehicle_idx];
    let Some(engine) = vehicle
        .engine_id
        .and_then(|id| crate::engine::engine_in_catalog(&state.engine_catalog, id))
        .or_else(|| vehicle.engine_id.and_then(crate::engine::engine_by_id))
    else {
        return vehicle.capacity;
    };
    let mut probe = vehicle.clone();
    probe.cargo_type = Some(cargo);
    let callback_capacity =
        crate::newgrf_callback::resolve_vehicle_refit_capacity_callback(engine, &mut probe, cargo);
    let property_capacity =
        crate::newgrf_callback::resolve_vehicle_capacity_property_callback(engine, &mut probe)
            .map(|capacity| {
                crate::cargo_spec::apply_cargo_capacity_multiplier(
                    capacity,
                    &state.cargo_spec_catalog,
                    cargo,
                )
            })
            .or_else(|| {
                (engine.capacity > 0).then(|| {
                    crate::cargo_spec::apply_cargo_capacity_multiplier(
                        engine.capacity,
                        &state.cargo_spec_catalog,
                        cargo,
                    )
                })
            });
    callback_capacity.or(property_capacity).unwrap_or(0)
}

fn refit_options_for_station_unit(state: &GameState, vehicle_idx: usize) -> Vec<CargoType> {
    state.vehicles[vehicle_idx]
        .engine_id
        .and_then(|id| crate::engine::engine_in_catalog(&state.engine_catalog, id))
        .map_or_else(
            || {
                crate::refit::refittable_cargo_types_with_catalog_and_climate(
                    &state.vehicles[vehicle_idx],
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
        )
}

/// Sólo una industria con stock o una estación con paquetes en espera puede
/// iniciar una carga. Las industrias que todavía no produjeron no obligan a
/// visitar toda la flota: el siguiente tick las verá cuando tengan stock.
fn has_loadable_supply(state: &GameState) -> bool {
    state.industries.iter().any(|industry| {
        industry.stock > 0 || industry.newgrf_extra_produced_cargo != crate::CargoStock::default()
    }) || state
        .stations
        .iter()
        .any(|station| station.cargo_stock != crate::CargoStock::default())
}

/// Carga la capacidad de correo de `AIR_SHADOW` sin mezclarla con el hold
/// principal de pasajeros. La estación sigue siendo la fuente canónica: la
/// reserva, el rating, `MoveGoodsToStation`, los callbacks de estación y el
/// consumo de stock deben observar el mismo flujo que una carga de correo
/// normal.
#[allow(clippy::too_many_lines)]
fn try_load_aircraft_mail_from_station_waiting_cargo(
    state: &mut GameState,
    vehicle_idx: usize,
    station_idx: usize,
    loaded_flag: &mut bool,
) -> bool {
    if state.vehicles[vehicle_idx].kind != VehicleKind::Aircraft {
        return false;
    }
    let Some(mail_capacity) = state.vehicles[vehicle_idx].aircraft_mail_capacity else {
        return false;
    };
    let mail_capacity = u32::from(mail_capacity);
    let mail_loaded = state.vehicles[vehicle_idx].aircraft_mail_packets.total();
    let room = mail_capacity.saturating_sub(mail_loaded);
    if room == 0 {
        return false;
    }

    state.stations[station_idx].ensure_packets_from_stock();
    let station_pos = state.stations[station_idx].pos;
    if !state.stations[station_idx].accepts_cargo(CargoType::Mail) {
        return false;
    }
    let next_stations = crate::VehicleOrder::get_next_stopping_station(
        &state.vehicles[vehicle_idx].orders,
        state.vehicles[vehicle_idx].cur_implicit_order_index,
        station_pos,
        None,
    );

    let visit = state.vehicles[vehicle_idx]
        .station_visit_with_callbacks_and_catalog(state.tick.get(), &state.engine_catalog);
    station::note_station_load_attempt(&mut state.stations[station_idx], CargoType::Mail, visit);
    let available = state.stations[station_idx]
        .cargo_packets
        .stock_for_next_stations(&next_stations)
        .get(CargoType::Mail);
    let company = state.vehicles[vehicle_idx].owner;
    let rating = station::station_rating_for_company_cargo(
        &state.stations[station_idx],
        company,
        CargoType::Mail,
    );
    // `GetLoadAmount` reduce la tajada de un shadow a un cuarto del avión
    // principal; mantener al menos una unidad evita un callback que bloquee
    // para siempre un hold válido.
    let speed = aircraft_mail_load_unload_speed(state, vehicle_idx);
    let mut load = station::load_amount_for_rating(available.min(room).min(speed), rating);
    if load == 0 && available > 0 && rating > 0 {
        load = 1.min(speed).min(room);
    }
    if load == 0 {
        return false;
    }

    let reserved = state.stations[station_idx]
        .cargo_packets
        .reserve_for(CargoType::Mail, load);
    if reserved == 0 {
        return false;
    }
    let mut taken = state.stations[station_idx].take_waiting_cargo_for_next_stations(
        CargoType::Mail,
        reserved,
        &next_stations,
    );
    if taken.is_empty() {
        state.stations[station_idx]
            .cargo_packets
            .consume_reserved_for(CargoType::Mail, reserved);
        return false;
    }

    let order_hop = next_stations.into_iter().next();
    for packet in &mut taken {
        if packet.first_station.is_none() {
            packet.first_station = Some(station_pos);
        }
        let origin = packet.first_station.unwrap_or(station_pos);
        let distribution = state
            .cargo_dist
            .distribution_for(CargoType::Mail, &state.cargo_spec_catalog);
        if packet.next_hop.is_none() {
            packet.next_hop = crate::flow_stat::resolve_next_hop(
                distribution,
                &state.runtime.station_flows,
                station_pos,
                CargoType::Mail,
                origin,
                order_hop,
                &mut state.random,
            );
        }
        packet.update_loading_tile(station_pos);
    }
    let loaded_units: u32 = taken.iter().map(|packet| u32::from(packet.count)).sum();
    state.stations[station_idx]
        .cargo_packets
        .consume_reserved_for(CargoType::Mail, reserved);

    let first_pickup = state.vehicles[vehicle_idx].cargo == 0
        && state.vehicles[vehicle_idx].aircraft_mail_packets.is_empty();
    if first_pickup {
        let vehicle_id = state.vehicles[vehicle_idx].id;
        trigger_vehicle_randomisation_event(state, vehicle_id, VehicleRandomTrigger::NewCargo);
    }
    state.vehicles[vehicle_idx]
        .aircraft_mail_packets
        .append_packets(taken);
    state.vehicles[vehicle_idx].aircraft_mail_cargo = Some(
        u16::try_from(
            state.vehicles[vehicle_idx]
                .aircraft_mail_packets
                .total()
                .min(u32::from(u16::MAX)),
        )
        .unwrap_or(u16::MAX),
    );
    state.vehicles[vehicle_idx].last_pickup_station = Some(station_pos);
    state.vehicles[vehicle_idx].last_depart_tick = Some(state.tick.get());
    let visit = state.vehicles[vehicle_idx]
        .station_visit_with_callbacks_and_catalog(state.tick.get(), &state.engine_catalog);
    station::on_station_cargo_pickup(
        &mut state.stations[station_idx],
        CargoType::Mail,
        company,
        visit,
    );
    if state.stations[station_idx].cargo_stock.get(CargoType::Mail) == 0 {
        trigger_station_cargo_animation(
            state,
            station_pos,
            crate::StationAnimationTrigger::CargoTaken,
            CargoType::Mail,
        );
    }
    let vehicle_pos = state.vehicles[vehicle_idx].pos;
    trigger_station_vehicle_load_animation(state, station_pos, vehicle_pos);
    *loaded_flag = true;
    if first_pickup {
        state.stats.cargo_pickups += 1;
    }
    state.stats.cargo_units_loaded += u64::from(loaded_units);

    let mail_full = state.vehicles[vehicle_idx].aircraft_mail_packets.total() >= mail_capacity;
    let station_empty = state.stations[station_idx].cargo_stock.get(CargoType::Mail) == 0;
    state.vehicles[vehicle_idx].cargo_loading = !(mail_full || station_empty);
    true
}

/// `StationCargoList::HasCargoFor` para carga primaria ya trasbordada.
///
/// La barrera de recogida primaria no debe convertir una parada intermedia en
/// una segunda mina. Un packet que llegó desde otra estación, en cambio, ya
/// recorrió un tramo y debe poder continuar hacia su siguiente orden. La
/// identidad de esa situación es `first_station != estación actual`; los
/// packets creados desde el stock propio de la parada conservan la estación
/// actual como `first_station` y siguen sujetos a la barrera.
fn station_has_transferred_freight_for_next_stations(
    station: &crate::Station,
    cargo: CargoType,
    next_stations: &[TileCoord],
) -> bool {
    station.cargo_packets.packets().any(|packet| {
        packet.cargo == cargo
            && packet
                .first_station
                .is_some_and(|first| first != station.pos)
            && packet
                .next_hop
                .is_none_or(|hop| next_stations.contains(&hop))
    })
}

/// Reserva físicamente la capacidad libre de una unidad en una orden de carga
/// completa. `OpenTTD` hace esta operación antes de `Load`, por lo que el stock
/// que ya quedó asignado a otra unidad no vuelve a competir en la misma visita.
/// La promoción a `MTA_KEEP` queda a cargo de `try_load_reserved_from_station`.
fn reserve_vehicle_cargo_at_station(
    state: &mut GameState,
    vehicle_idx: usize,
    order_vehicle_idx: usize,
    station_idx: usize,
) -> bool {
    state.vehicles[vehicle_idx].ensure_packets_from_legacy();
    state.stations[station_idx].ensure_packets_from_stock();
    let capacity = vehicle_unit_capacity(state, vehicle_idx);
    let room = capacity.saturating_sub(state.vehicles[vehicle_idx].cargo);
    if room == 0 {
        return false;
    }

    let station_pos = state.stations[station_idx].pos;
    let next_stations = crate::VehicleOrder::get_next_stopping_station(
        &state.vehicles[order_vehicle_idx].orders,
        state.vehicles[order_vehicle_idx].cur_implicit_order_index,
        station_pos,
        None,
    );
    let stock = state.stations[station_idx]
        .cargo_packets
        .stock_for_next_stations(&next_stations);
    let preferred = state.vehicles[vehicle_idx].cargo_type;
    let kind = state.vehicles[vehicle_idx].kind;
    let cargo = match kind {
        VehicleKind::Bus | VehicleKind::Tram | VehicleKind::Aircraft => {
            preferred.unwrap_or(CargoType::Passengers)
        }
        VehicleKind::Truck | VehicleKind::Train => {
            let Some(cargo) = stock.pick_freight_to_load(preferred) else {
                return false;
            };
            if cargo.is_freight()
                && !matches!(
                    cargo,
                    CargoType::Goods
                        | CargoType::Valuables
                        | CargoType::Steel
                        | CargoType::Paper
                        | CargoType::Food
                        | CargoType::Candy
                        | CargoType::Toys
                        | CargoType::FizzyDrinks
                )
                && !station::station_is_freight_pickup_stop(
                    &state.map,
                    &state.industries,
                    station_pos,
                    cargo,
                )
                && !station_has_transferred_freight_for_next_stations(
                    &state.stations[station_idx],
                    cargo,
                    &next_stations,
                )
                && !state.vehicles[vehicle_idx].orders.is_empty()
            {
                return false;
            }
            cargo
        }
        VehicleKind::Ship => {
            if preferred.is_some_and(|cargo| !cargo.is_freight()) {
                preferred.unwrap_or(CargoType::Passengers)
            } else if let Some(cargo) = stock.pick_freight_to_load(preferred) {
                cargo
            } else if stock.get(CargoType::Passengers) > 0 {
                CargoType::Passengers
            } else {
                return false;
            }
        }
    };
    if !state.stations[station_idx].accepts_cargo(cargo) {
        return false;
    }

    let visit = state.vehicles[vehicle_idx]
        .station_visit_with_callbacks_and_catalog(state.tick.get(), &state.engine_catalog);
    station::note_station_load_attempt(&mut state.stations[station_idx], cargo, visit);
    let vehicle_pos = state.vehicles[vehicle_idx].pos;
    let reserved = state.stations[station_idx]
        .cargo_packets
        .reserve_for_vehicle(
            station_pos,
            cargo,
            room,
            &next_stations,
            vehicle_pos,
            &mut state.vehicles[vehicle_idx].cargo_packets,
        );
    if reserved == 0 {
        return false;
    }

    resolve_reserved_vehicle_hops(state, vehicle_idx, station_pos, cargo, &next_stations);

    // La cola de packets ya no contiene las unidades reservadas, por lo que
    // los agregados legacy deben reflejar sólo el remanente visible.
    state.stations[station_idx].sync_stock_from_packets();
    state.vehicles[vehicle_idx].sync_cargo_from_packets();
    state.vehicles[vehicle_idx].cargo_loading = true;
    true
}

// La reserva ocurre antes de `Load`; resolver ahora el salto conserva la
// misma decisión que la carga inmediata aunque la promoción se reparta en
// varios ticks. Sólo se tocan los packets del extremo `MTA_LOAD`.
fn resolve_reserved_vehicle_hops(
    state: &mut GameState,
    vehicle_idx: usize,
    station_pos: TileCoord,
    cargo: CargoType,
    next_stations: &[TileCoord],
) {
    let order_hop = next_stations.first().copied();
    let distribution = state
        .cargo_dist
        .distribution_for(cargo, &state.cargo_spec_catalog);
    let station_flows = &state.runtime.station_flows;
    let mut reserved_left = state.vehicles[vehicle_idx].cargo_packets.reserved_count();
    for packet in state.vehicles[vehicle_idx]
        .cargo_packets
        .packets
        .iter_mut()
        .rev()
    {
        if reserved_left == 0 {
            break;
        }
        if packet.next_hop.is_none() {
            let origin = packet.first_station.unwrap_or(station_pos);
            packet.next_hop = crate::flow_stat::resolve_next_hop(
                distribution,
                station_flows,
                station_pos,
                cargo,
                origin,
                order_hop,
                &mut state.random,
            );
        }
        reserved_left = reserved_left.saturating_sub(u32::from(packet.count));
    }
}

/// Consume primero una reserva `MTA_LOAD` rehidratada o creada por el
/// primitive estación→vehículo. Los packets ya están en la bodega: sólo se
/// reasigna la cantidad cargada a `MTA_KEEP` y se libera el contador de la
/// estación, sin volver a extraer stock visible.
#[allow(clippy::too_many_lines)]
fn try_load_reserved_from_station(
    state: &mut GameState,
    vehicle_idx: usize,
    order_vehicle_idx: usize,
    station_idx: usize,
    loaded_flag: &mut bool,
) -> bool {
    let station_pos = state.stations[station_idx].pos;
    let Some(cargo) = state.vehicles[vehicle_idx].cargo_packets.reservation_cargo else {
        return false;
    };
    if state.vehicles[vehicle_idx]
        .cargo_packets
        .reservation_station
        != Some(station_pos)
    {
        return false;
    }
    let pending = state.vehicles[vehicle_idx].cargo_packets.reserved_count();
    if pending == 0 {
        return false;
    }

    let visit = state.vehicles[vehicle_idx]
        .station_visit_with_callbacks_and_catalog(state.tick.get(), &state.engine_catalog);
    station::note_station_load_attempt(&mut state.stations[station_idx], cargo, visit);
    let company = state.vehicles[vehicle_idx].owner;
    let rating =
        station::station_rating_for_company_cargo(&state.stations[station_idx], company, cargo);
    let speed = vehicle_load_unload_speed(state, vehicle_idx, cargo);
    let mut load = station::load_amount_for_rating(pending.min(speed), rating);
    if load == 0 && rating > 0 {
        load = 1.min(speed);
    }
    if load == 0 {
        return false;
    }

    let moved = state.stations[station_idx]
        .cargo_packets
        .load_reserved_from_vehicle(
            station_pos,
            &mut state.vehicles[vehicle_idx].cargo_packets,
            load,
        );
    if moved == 0 {
        return false;
    }
    let first_pickup = state.vehicles[vehicle_idx].cargo_packets.stored_count() == 0
        && state.vehicles[vehicle_idx].aircraft_mail_packets.is_empty();
    state.vehicles[vehicle_idx].mark_cargo_loaded(station_pos);
    state.vehicles[vehicle_idx].sync_cargo_from_packets();
    state.vehicles[vehicle_idx].last_pickup_station = Some(station_pos);
    state.vehicles[vehicle_idx].last_depart_tick = Some(state.tick.get());
    let visit = state.vehicles[vehicle_idx]
        .station_visit_with_callbacks_and_catalog(state.tick.get(), &state.engine_catalog);
    station::on_station_cargo_pickup(&mut state.stations[station_idx], cargo, company, visit);
    if state.stations[station_idx].cargo_packets.total_of(cargo) == 0 {
        trigger_station_cargo_animation(
            state,
            station_pos,
            crate::StationAnimationTrigger::CargoTaken,
            cargo,
        );
    }
    let vehicle_pos = state.vehicles[vehicle_idx].pos;
    trigger_station_vehicle_load_animation(state, station_pos, vehicle_pos);
    *loaded_flag = true;
    if first_pickup {
        let vehicle_id = state.vehicles[vehicle_idx].id;
        trigger_vehicle_randomisation_event(state, vehicle_id, VehicleRandomTrigger::NewCargo);
        state.stats.cargo_pickups += 1;
    }
    state.stats.cargo_units_loaded += u64::from(moved);

    let pending = state.vehicles[vehicle_idx].cargo_packets.reserved_count();
    let capacity = vehicle_unit_capacity(state, vehicle_idx);
    let full = state.vehicles[vehicle_idx].cargo >= capacity;
    let defer_order_advance = defer_consist_order_advance(state, order_vehicle_idx, vehicle_idx);
    let station_empty = state.stations[station_idx].cargo_packets.total_of(cargo) == 0;
    let full_load = state.vehicles[order_vehicle_idx]
        .orders
        .get(state.vehicles[order_vehicle_idx].current_order)
        .is_some_and(|order| order.full_load());
    if pending > 0 {
        state.vehicles[vehicle_idx].cargo_loading = true;
    } else if full || station_empty && !full_load {
        state.vehicles[vehicle_idx].cargo_loading = false;
        if !defer_order_advance {
            state.vehicles[vehicle_idx].advance_after_loading();
        }
    } else {
        state.vehicles[vehicle_idx].cargo_loading = true;
    }
    true
}

#[allow(clippy::too_many_lines)] // carga de industria, órdenes y next-hop son una transición atómica.
fn try_load_from_industry(
    state: &mut GameState,
    vehicle_idx: usize,
    order_vehicle_idx: usize,
    station_idx: usize,
    loaded_flag: &mut bool,
) -> bool {
    state.vehicles[vehicle_idx].ensure_packets_from_legacy();
    if state.vehicles[vehicle_idx].cargo_packets.reserved_count() > 0 {
        return false;
    }
    let vcap = vehicle_unit_capacity(state, vehicle_idx);
    let room = vcap.saturating_sub(state.vehicles[vehicle_idx].cargo);
    let vcargo_type = state.vehicles[vehicle_idx].cargo_type;
    let station_pos = state.stations[station_idx].pos;

    let Some(ind_idx) = state
        .industries
        .iter()
        .enumerate()
        .filter(|(_, ind)| {
            let output = ind.output_cargo();
            ind.stock > 0
                && vcargo_type.is_none_or(|c| c == output)
                && state.stations[station_idx].accepts_cargo(output)
                && station::industry_in_station_coverage(
                    ind,
                    station_pos,
                    station::station_catchment_radius(&state.stations[station_idx]),
                )
        })
        .min_by_key(|(_, ind)| {
            (ind.pos.x - station_pos.x).unsigned_abs() + (ind.pos.y - station_pos.y).unsigned_abs()
        })
        .map(|(i, _)| i)
    else {
        return false;
    };

    if room == 0 {
        state.vehicles[vehicle_idx].cargo_loading = false;
        if !defer_consist_order_advance(state, order_vehicle_idx, vehicle_idx) {
            state.vehicles[vehicle_idx].advance_after_loading();
        }
        return true;
    }

    let output = state.industries[ind_idx].output_cargo();
    let speed = vehicle_load_unload_speed(state, vehicle_idx, output);
    let load = state.industries[ind_idx].stock.min(room).min(speed);
    if load == 0 {
        return false;
    }

    let source = state.industries[ind_idx].pos;
    #[allow(clippy::cast_possible_truncation)]
    let count = load.min(u32::from(u16::MAX)) as u16;
    let mut packet = crate::cargo_packet::CargoPacket::new(output, count, source);
    // La recogida directa en la industria usa una estación cercana para
    // buscar la oferta. Esa estación aún no fue visitada por el camión.
    let direct_pickup = state.vehicles[vehicle_idx].pos == source && source != station_pos;
    packet.first_station = (!direct_pickup).then_some(station_pos);
    let order_hop = crate::VehicleOrder::get_next_stopping_station(
        &state.vehicles[order_vehicle_idx].orders,
        state.vehicles[order_vehicle_idx].cur_implicit_order_index,
        station_pos,
        None,
    )
    .into_iter()
    .next();
    let distribution = state
        .cargo_dist
        .distribution_for(output, &state.cargo_spec_catalog);
    packet.next_hop = crate::flow_stat::resolve_next_hop(
        distribution,
        &state.runtime.station_flows,
        station_pos,
        output,
        station_pos,
        order_hop,
        &mut state.random,
    );
    packet.update_loading_tile(if direct_pickup { source } else { station_pos });
    let first_pickup = state.vehicles[vehicle_idx].cargo == 0
        && state.vehicles[vehicle_idx].aircraft_mail_packets.is_empty();
    if first_pickup {
        let vehicle_id = state.vehicles[vehicle_idx].id;
        trigger_vehicle_randomisation_event(state, vehicle_id, VehicleRandomTrigger::NewCargo);
    }
    state.vehicles[vehicle_idx].cargo_packets.push(packet);
    state.vehicles[vehicle_idx].mark_cargo_loaded(source);
    state.vehicles[vehicle_idx].sync_cargo_from_packets();
    state.vehicles[vehicle_idx].last_pickup_station = Some(station_pos);
    state.vehicles[vehicle_idx].last_depart_tick = Some(state.tick.get());
    state.industries[ind_idx].stock -= u32::from(count);
    state.industries[ind_idx].record_produced_cargo(output, u32::from(count), u32::from(count));
    state.industries[ind_idx].transported_total = state.industries[ind_idx]
        .transported_total
        .saturating_add(u64::from(count));
    let vehicle_pos = state.vehicles[vehicle_idx].pos;
    trigger_station_vehicle_load_animation(state, station_pos, vehicle_pos);
    *loaded_flag = true;
    if first_pickup {
        state.stats.cargo_pickups += 1;
    }
    state.stats.cargo_units_loaded += u64::from(count);

    let full = state.vehicles[vehicle_idx].cargo >= vcap;
    let industry_empty = state.industries[ind_idx].stock == 0;
    let full_load = state.vehicles[order_vehicle_idx]
        .orders
        .get(state.vehicles[order_vehicle_idx].current_order)
        .is_some_and(|o| o.full_load());
    let full_load_any = state.vehicles[order_vehicle_idx]
        .orders
        .get(state.vehicles[order_vehicle_idx].current_order)
        .is_some_and(|o| o.full_load_any());
    let defer_order_advance = defer_consist_order_advance(state, order_vehicle_idx, vehicle_idx);
    if full || full_load_any && industry_empty || industry_empty && !full_load {
        state.vehicles[vehicle_idx].cargo_loading = false;
        if !defer_order_advance {
            state.vehicles[vehicle_idx].advance_after_loading();
        }
    } else {
        state.vehicles[vehicle_idx].cargo_loading = true;
    }
    true
}

#[allow(clippy::too_many_lines)] // carga gradual + filtros freight / hub
fn try_load_from_station_waiting_cargo(
    state: &mut GameState,
    vehicle_idx: usize,
    order_vehicle_idx: usize,
    station_idx: usize,
    loaded_flag: &mut bool,
) -> bool {
    state.vehicles[vehicle_idx].ensure_packets_from_legacy();
    state.stations[station_idx].ensure_packets_from_stock();
    let kind = state.vehicles[vehicle_idx].kind;
    let vcap = vehicle_unit_capacity(state, vehicle_idx);
    let room = vcap.saturating_sub(state.vehicles[vehicle_idx].cargo);
    let next_stations = crate::VehicleOrder::get_next_stopping_station(
        &state.vehicles[order_vehicle_idx].orders,
        state.vehicles[order_vehicle_idx].cur_implicit_order_index,
        state.stations[station_idx].pos,
        None,
    );
    if room == 0 {
        state.vehicles[vehicle_idx].cargo_loading = false;
        if !defer_consist_order_advance(state, order_vehicle_idx, vehicle_idx) {
            state.vehicles[vehicle_idx].advance_after_loading();
        }
        return true;
    }
    let preferred = state.vehicles[vehicle_idx].cargo_type;
    let stock = state.stations[station_idx]
        .cargo_packets
        .stock_for_next_stations(&next_stations);

    let station_pos = state.stations[station_idx].pos;
    let cargo = match kind {
        VehicleKind::Bus | VehicleKind::Tram | VehicleKind::Aircraft => {
            preferred.unwrap_or(CargoType::Passengers)
        }
        VehicleKind::Truck | VehicleKind::Train => {
            let Some(cargo) = stock.pick_freight_to_load(preferred) else {
                if state.vehicles[vehicle_idx].cargo_loading {
                    state.vehicles[vehicle_idx].cargo_loading = false;
                    if !defer_consist_order_advance(state, order_vehicle_idx, vehicle_idx) {
                        state.vehicles[vehicle_idx].advance_after_loading();
                    }
                }
                return false;
            };
            if cargo.is_freight()
                && !matches!(
                    cargo,
                    CargoType::Goods
                        | CargoType::Valuables
                        | CargoType::Steel
                        | CargoType::Paper
                        | CargoType::Food
                        | CargoType::Candy
                        | CargoType::Toys
                        | CargoType::FizzyDrinks
                )
                && !station::station_is_freight_pickup_stop(
                    &state.map,
                    &state.industries,
                    station_pos,
                    cargo,
                )
                && !station_has_transferred_freight_for_next_stations(
                    &state.stations[station_idx],
                    cargo,
                    &next_stations,
                )
                && !state.vehicles[order_vehicle_idx].orders.is_empty()
            {
                return false;
            }
            cargo
        }
        VehicleKind::Ship => {
            if preferred.is_some_and(|c| !c.is_freight()) {
                preferred.unwrap_or(CargoType::Passengers)
            } else if let Some(cargo) = stock.pick_freight_to_load(preferred) {
                cargo
            } else if stock.get(CargoType::Passengers) > 0 {
                CargoType::Passengers
            } else {
                return false;
            }
        }
    };

    if !state.stations[station_idx].accepts_cargo(cargo) {
        return false;
    }

    // Aunque no haya carga, el intento cuenta: desbloquea selectgoods / MoveGoodsToStation.
    let visit = state.vehicles[vehicle_idx]
        .station_visit_with_callbacks_and_catalog(state.tick.get(), &state.engine_catalog);
    station::note_station_load_attempt(&mut state.stations[station_idx], cargo, visit);

    let available = stock.get(cargo);
    let company = state.vehicles[vehicle_idx].owner;
    let rating =
        station::station_rating_for_company_cargo(&state.stations[station_idx], company, cargo);
    let speed = vehicle_load_unload_speed(state, vehicle_idx, cargo);
    let mut load = station::load_amount_for_rating(available.min(room).min(speed), rating);
    if load == 0 && available > 0 && rating > 0 {
        load = 1.min(speed).min(room);
    }
    if load == 0 {
        return false;
    }

    let reserved = state.stations[station_idx]
        .cargo_packets
        .reserve_for(cargo, load);
    if reserved == 0 {
        return false;
    }
    let mut taken = state.stations[station_idx].take_waiting_cargo_for_next_stations(
        cargo,
        reserved,
        &next_stations,
    );
    if taken.is_empty() {
        state.stations[station_idx]
            .cargo_packets
            .consume_reserved_for(cargo, reserved);
        return false;
    }
    // Feeder + next_hop: Manual = órdenes; Asymmetric/Symmetric = FlowStat.
    let order_hop = next_stations.into_iter().next();
    for packet in &mut taken {
        if packet.first_station.is_none() {
            packet.first_station = Some(station_pos);
        }
        let origin = packet.first_station.unwrap_or(station_pos);
        let distribution = state
            .cargo_dist
            .distribution_for(packet.cargo, &state.cargo_spec_catalog);
        if packet.next_hop.is_none() {
            packet.next_hop = crate::flow_stat::resolve_next_hop(
                distribution,
                &state.runtime.station_flows,
                station_pos,
                packet.cargo,
                origin,
                order_hop,
                &mut state.random,
            );
        }
        packet.update_loading_tile(station_pos);
    }
    let loaded_units: u32 = taken.iter().map(|p| u32::from(p.count)).sum();
    // P2.20: consumir reserva de la cola indexada por hop.
    state.stations[station_idx]
        .cargo_packets
        .consume_reserved_for(cargo, reserved);
    let first_pickup = state.vehicles[vehicle_idx].cargo == 0
        && state.vehicles[vehicle_idx].aircraft_mail_packets.is_empty();
    if first_pickup {
        let vehicle_id = state.vehicles[vehicle_idx].id;
        trigger_vehicle_randomisation_event(state, vehicle_id, VehicleRandomTrigger::NewCargo);
    }
    state.vehicles[vehicle_idx]
        .cargo_packets
        .append_packets(taken);
    state.vehicles[vehicle_idx].mark_cargo_loaded(station_pos);
    state.vehicles[vehicle_idx].sync_cargo_from_packets();
    state.vehicles[vehicle_idx].last_pickup_station = Some(station_pos);
    state.vehicles[vehicle_idx].last_depart_tick = Some(state.tick.get());
    let visit = state.vehicles[vehicle_idx]
        .station_visit_with_callbacks_and_catalog(state.tick.get(), &state.engine_catalog);
    station::on_station_cargo_pickup(&mut state.stations[station_idx], cargo, company, visit);
    if state.stations[station_idx].cargo_stock.get(cargo) == 0 {
        trigger_station_cargo_animation(
            state,
            station_pos,
            crate::StationAnimationTrigger::CargoTaken,
            cargo,
        );
    }
    let vehicle_pos = state.vehicles[vehicle_idx].pos;
    trigger_station_vehicle_load_animation(state, station_pos, vehicle_pos);
    *loaded_flag = true;
    if first_pickup {
        state.stats.cargo_pickups += 1;
    }
    state.stats.cargo_units_loaded += u64::from(loaded_units);

    let full = state.vehicles[vehicle_idx].cargo >= vcap;
    let station_empty = state.stations[station_idx].cargo_stock.get(cargo) == 0;
    let full_load = state.vehicles[order_vehicle_idx]
        .orders
        .get(state.vehicles[order_vehicle_idx].current_order)
        .is_some_and(|o| o.full_load());
    let full_load_any = state.vehicles[order_vehicle_idx]
        .orders
        .get(state.vehicles[order_vehicle_idx].current_order)
        .is_some_and(|o| o.full_load_any());
    let defer_order_advance = defer_consist_order_advance(state, order_vehicle_idx, vehicle_idx);
    if full || full_load_any && station_empty || station_empty && !full_load {
        state.vehicles[vehicle_idx].cargo_loading = false;
        if !defer_order_advance {
            state.vehicles[vehicle_idx].advance_after_loading();
        }
    } else {
        state.vehicles[vehicle_idx].cargo_loading = true;
    }
    true
}

/// Native trains begin loading after `VehicleEnter_Station` confirms the exact
/// stop coordinate. A wagon entering a platform is insufficient: transferring
/// then stops the head before the other wagons can reach the platform.
fn vehicle_ready_for_station_transfer(head: &crate::Vehicle, drive_on_right: bool) -> bool {
    if crate::road_movement::traffic::is_road_vehicle_kind(head.kind) && head.road_pos_valid {
        if crate::road_movement::rvsb::is_bay_road_state(head.road_state) {
            return crate::road_movement::bay::road_vehicle_stopped_in_bay_side(
                head,
                drive_on_right,
            );
        }
        if crate::road_movement::rvsb::is_drive_through_road_state(head.road_state) {
            return head.frame == crate::road_movement::rvsb::RVC_DRIVE_THROUGH_STOP_FRAME;
        }
    }
    head.kind != VehicleKind::Train
        // Abstract legacy trains do not use the native front-engine controller.
        || head.engine_id.is_none()
        || head.awaiting_load_window
        || head.cargo_transfer_active()
        || (head.cur_speed == 0 && head.pos == head.dest && head.path.is_empty())
}

fn vehicle_should_unload_at_station(
    vehicle: &crate::Vehicle,
    order_vehicle: &crate::Vehicle,
    state: &GameState,
    station_idx: usize,
) -> bool {
    if vehicle.cargo == 0 {
        return false;
    }
    // En parada física (bahía road o plataforma rail) o descarga gradual en curso.
    let at_stop = station::vehicle_at_road_stop(&state.map, vehicle)
        || vehicle.cargo_unloading
        || vehicle_at_cached_station(state, vehicle, &state.stations[station_idx]);
    if !at_stop {
        return false;
    }
    let unload_type = order_vehicle
        .orders
        .get(order_vehicle.current_order)
        .map_or(OrderUnloadType::UnloadIfPossible, |order| {
            order.unload_type()
        });
    if unload_type == OrderUnloadType::NoUnload {
        return false;
    }
    if matches!(
        unload_type,
        OrderUnloadType::Unload | OrderUnloadType::Transfer
    ) {
        return true;
    }
    let station_pos = state.stations[station_idx].pos;
    if let Some(cargo) = vehicle.cargo_type {
        // Pax/mail: nunca descargar donde se embarcó.
        // `cargo_source` tras sync apunta a la casa productora, no a la parada;
        // usar `last_pickup_station` (y first_station en decide_unload).
        if cargo.is_town_cargo()
            && (vehicle.last_pickup_station == Some(station_pos)
                || vehicle.cargo_source == Some(station_pos))
        {
            return false;
        }
        // Freight: no descargar en la parada de la orden actual si es de recogida
        // (mina en cobertura). No usar la estación física sola: una entrega
        // cercana a la mina también tendría cobertura.
        if let Some(crate::VehicleOrder::Station { station, .. }) =
            order_vehicle.orders.get(order_vehicle.current_order)
            && station::station_is_freight_pickup_stop(
                &state.map,
                &state.industries,
                *station,
                cargo,
            )
        {
            return false;
        }
        // Sin órdenes: no descargar en el origen del lote (carga en hub/industria).
        if order_vehicle.orders.is_empty() && vehicle.cargo_source == Some(station_pos) {
            return false;
        }
        // Hub de transferencia: acaba de cargar aquí y aún tiene otro destino.
        // (No aplica si `manhattan_to_dest == 0`: entrega en la misma estación
        // que cubría la industria de recogida.)
        if order_vehicle.orders.is_empty()
            && vehicle.last_pickup_station == Some(station_pos)
            && vehicle.manhattan_to_dest() > 0
        {
            return false;
        }
    }
    true
}

fn station_matches_current_order(vehicle: &crate::Vehicle, station_pos: TileCoord) -> bool {
    let Some(order) = vehicle.orders.get(vehicle.current_order) else {
        return true;
    };
    if matches!(
        order,
        crate::VehicleOrder::Tile(_)
            | crate::VehicleOrder::Waypoint { .. }
            | crate::VehicleOrder::Depot { .. }
    ) {
        return true;
    }
    matches!(
        order,
        crate::VehicleOrder::Station { station, .. } if *station == station_pos
    )
}

fn vehicle_at_cached_station(
    state: &GameState,
    vehicle: &crate::Vehicle,
    station: &crate::Station,
) -> bool {
    let vehicle = station_reference_vehicle(state, vehicle);
    let footprint = (vehicle.kind == VehicleKind::Train)
        .then(|| {
            state
                .runtime
                .terminal_spatial_index
                .station_footprint(&state.map, station.pos)
        })
        .flatten();
    station::vehicle_physically_at_station_with_footprint(&state.map, vehicle, station, footprint)
}

fn station_index_at_vehicle(state: &GameState, vehicle: &crate::Vehicle) -> Option<usize> {
    indexed_vehicle_station(state, stations_are_fully_map_indexed(state), vehicle)
}

/// Busca la estación física una sola vez al comenzar el servicio.
pub(super) fn station_arrival(state: &mut GameState, index: usize) {
    let v = &state.vehicles[index];
    if !v.crashed
        && v.is_consist_head()
        && let Some(station) = station_index_at_vehicle(state, v)
    {
        crate::news::first_arrival(state, index, station);
    }
}

// La carga cambia el inventario, nunca la identidad ni los andenes.
fn indexed_vehicle_station(
    state: &GameState,
    fully_indexed: bool,
    vehicle: &crate::Vehicle,
) -> Option<usize> {
    let vehicle = station_reference_vehicle(state, vehicle);
    if let Some(indexed) = state
        .runtime
        .terminal_spatial_index
        .at(vehicle.pos)
        .iter()
        .copied()
        .filter(|&idx| {
            state
                .stations
                .get(idx)
                .is_some_and(|station| vehicle_at_cached_station(state, vehicle, station))
        })
        .min_by_key(|&idx| {
            let station = &state.stations[idx];
            (station.pos.x - vehicle.pos.x).abs() + (station.pos.y - vehicle.pos.y).abs()
        })
    {
        return Some(indexed);
    }
    // En una partida importada todas las estaciones tienen el identificador
    // OpenTTD y el índice cubre sus teselas. Fuera de `MP_STATION`/aeropuerto
    // no hay nada que buscar. Los mapas nativos aún admiten paradas adyacentes
    // (y estaciones en road tiles), de modo que conservan el fallback.
    if fully_indexed
        && !matches!(
            state.map.get_kind(vehicle.pos),
            Some(TileKind::Station | TileKind::Airport)
        )
        && !(vehicle.kind == VehicleKind::Ship
            && state.map.get_kind(vehicle.pos) == Some(TileKind::Water))
    {
        return None;
    }
    state
        .stations
        .iter()
        .enumerate()
        .filter(|(_, station)| vehicle_at_cached_station(state, vehicle, station))
        .min_by_key(|(_, station)| {
            (station.pos.x - vehicle.pos.x).abs() + (station.pos.y - vehicle.pos.y).abs()
        })
        .map(|(idx, _)| idx)
}

/// `LoadUnloadVehicle` uses the station registered by the front engine for
/// every unit, including wagons that extend beyond a short platform.
fn station_reference_vehicle<'a>(
    state: &'a GameState,
    vehicle: &'a crate::Vehicle,
) -> &'a crate::Vehicle {
    if vehicle.kind == VehicleKind::Train
        && let Some(head_id) = state.runtime.fleet_index.head_id(vehicle.id)
        && let Some(slot) = state
            .runtime
            .fleet_index
            .lookup_slot(&state.vehicles, head_id)
        && let Some(head) = state.vehicles.get(slot)
        && head.engine_id.is_some()
        && (head.awaiting_load_window || head.cargo_transfer_active())
    {
        return head;
    }
    vehicle
}

/// Alternativa para cargar sobre la industria cuando falta una parada física.
fn station_index_for_industry_load(
    state: &GameState,
    fully_indexed: bool,
    vehicle: &crate::Vehicle,
) -> Option<usize> {
    let vpos = vehicle.pos;
    if fully_indexed && state.map.get_kind(vpos) != Some(TileKind::Industry) {
        return None;
    }
    state
        .stations
        .iter()
        .enumerate()
        .filter(|(_, station)| station.can_service_vehicle(vehicle.kind))
        .find(|(idx, station)| {
            state.industries.iter().any(|ind| {
                if ind.pos != vpos {
                    return false;
                }
                if !station::industry_in_station_coverage(
                    ind,
                    station.pos,
                    station::station_catchment_radius(station),
                ) {
                    return false;
                }
                // Stock aún en la industria, o ya repartido al andén de esta estación.
                ind.stock > 0 || state.stations[*idx].cargo_stock.get(ind.output_cargo()) > 0
            })
        })
        .map(|(idx, _)| idx)
}

fn stations_are_fully_map_indexed(state: &GameState) -> bool {
    !state.stations.is_empty()
        && state
            .stations
            .iter()
            .all(|station| station.ottd_station_id.is_some())
}

/// ¿La estación tiene en espera la carga que produce alguna industria de su cobertura?
fn station_has_industry_waiting(
    state: &GameState,
    station_idx: usize,
    vehicle: &crate::Vehicle,
) -> bool {
    let Some(station) = state.stations.get(station_idx) else {
        return false;
    };
    let radius = station::station_catchment_radius(station);
    let preferred = vehicle.cargo_type;
    state.industries.iter().any(|ind| {
        let output = ind.output_cargo();
        preferred.is_none_or(|c| c == output)
            && station.cargo_stock.get(output) > 0
            && station::industry_in_station_coverage(ind, station.pos, radius)
    })
}

#[cfg(test)]
#[allow(
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::iter_next_slice,
    clippy::unwrap_used
)] // Fixtures de mapa acotado construidos en cada prueba.
mod tests {
    use super::*;

    #[test]
    fn coal_aging_matches_openttd_16_without_modifying_packets() {
        let mut state = GameState::new(4, 4);
        state.global_economy.inflation_payment = 1 << 16;
        assert_eq!(state.global_economy.cargo_aging_rate, 100);
        let cases = include_str!("../../tests/fixtures/parity/coal_aging_16_0.tsv");
        let mut rates = Vec::new();
        for row in cases.lines().skip(1) {
            let fields: Vec<_> = row.split('\t').collect();
            assert_eq!(&fields[1..5], &["COAL", "4", "40", "31"]);
            let mut packet = crate::CargoPacket::new(CargoType::Coal, 4, TileCoord::new(0, 0));
            packet.periods_in_transit = 31;
            let rate = fields[0].parse().unwrap();
            rates.push(rate);
            state.global_economy.cargo_aging_rate = rate;
            assert_eq!(
                packet_income(&state, &packet, 40),
                fields[5].parse::<i64>().unwrap(),
                "{row}"
            );
            assert_eq!(packet.periods_in_transit, 31);
        }
        assert_eq!(rates, [0, 50, 100, 250]);
    }

    #[test]
    fn drive_through_service_waits_for_native_stop_frame() {
        let stop = TileCoord::new(4, 4);
        let next = TileCoord::new(7, 4);
        let mut state = GameState::new(12, 8);
        crate::apply_command(&mut state, &crate::Command::PlaceRoad(TileCoord::new(3, 4))).unwrap();
        crate::apply_command(
            &mut state,
            &crate::Command::PlaceBusStop(stop, crate::RSV_DRIVE_THROUGH_X),
        )
        .unwrap();
        state.stations[0].add_waiting_cargo(CargoType::Passengers, 40);
        let mut bus = crate::Vehicle::new(70, VehicleKind::Bus, stop, stop);
        bus.road_pos_valid = true;
        bus.road_state = crate::road_movement::rvsb::RVSB_IN_DT_ROAD_STOP;
        bus.frame = 0;
        bus.orders = vec![
            crate::VehicleOrder::station_with_types(
                stop,
                crate::OrderLoadType::LoadIfPossible,
                crate::OrderUnloadType::Transfer,
                crate::OrderNonStop::NonStopDestination,
            ),
            crate::VehicleOrder::station(next),
        ];
        bus.cargo_packets.push(crate::CargoPacket::new(
            CargoType::Passengers,
            10,
            TileCoord::new(1, 1),
        ));
        bus.sync_cargo_from_packets();
        state.vehicles.push(bus);
        state.runtime.fleet_index.rebuild(&state.vehicles);
        for frame in [0, 1, 10] {
            state.vehicles[0].frame = frame;
            let mut unloaded = [false];
            unload_vehicles(&mut state, 0, &[false], &mut unloaded);
            let mut loaded = [false];
            load_vehicles(&mut state, &mut loaded, &unloaded);
            assert_eq!(state.vehicles[0].cargo, 10, "incoming frame {frame}");
            assert_eq!(state.vehicles[0].current_order, 0);
            assert_eq!(state.stations[0].cargo_stock.passengers, 40);
            assert_eq!(loaded, [false]);
            assert_eq!(unloaded, [false]);
        }
        state.vehicles[0].frame = crate::road_movement::rvsb::RVC_DRIVE_THROUGH_STOP_FRAME;
        state.vehicles[0].awaiting_load_window = true;
        let mut unloaded = [false];
        unload_vehicles(&mut state, 1, &[false], &mut unloaded);
        assert!(unloaded[0]);
        assert!(state.vehicles[0].cargo < 10);
    }

    #[test]
    fn retained_packets_do_not_keep_a_finished_unload_active() {
        let stop = TileCoord::new(4, 4);
        let next = TileCoord::new(7, 4);
        let mut state = GameState::new(12, 8);
        crate::apply_command(&mut state, &crate::Command::PlaceRoad(TileCoord::new(3, 4))).unwrap();
        crate::apply_command(
            &mut state,
            &crate::Command::PlaceBusStop(stop, crate::RSV_DRIVE_THROUGH_X),
        )
        .unwrap();
        state
            .map
            .set_completed_house(TileCoord::new(4, 5), 4, 0)
            .unwrap();
        let mut bus = crate::Vehicle::new(70, VehicleKind::Bus, stop, stop);
        bus.road_pos_valid = true;
        bus.road_state = crate::road_movement::rvsb::RVSB_IN_DT_ROAD_STOP;
        bus.frame = crate::road_movement::rvsb::RVC_DRIVE_THROUGH_STOP_FRAME;
        bus.awaiting_load_window = true;
        bus.orders = vec![
            crate::VehicleOrder::station_with_types(
                stop,
                crate::OrderLoadType::NoLoad,
                crate::OrderUnloadType::UnloadIfPossible,
                crate::OrderNonStop::NonStopDestination,
            ),
            crate::VehicleOrder::station(next),
        ];
        bus.cargo_packets.push(
            crate::CargoPacket::new(CargoType::Passengers, 10, TileCoord::new(1, 1))
                .with_first_station(TileCoord::new(1, 1)),
        );
        bus.cargo_packets
            .push(crate::CargoPacket::new(CargoType::Passengers, 3, stop).with_first_station(stop));
        bus.sync_cargo_from_packets();
        state.vehicles.push(bus);
        state.runtime.fleet_index.rebuild(&state.vehicles);
        for tick in 0..20 {
            let mut unloaded = [false];
            unload_vehicles(&mut state, tick, &[false], &mut unloaded);
        }
        assert_eq!(
            state.vehicles[0].cargo, 3,
            "only boarding-station packets remain"
        );
        assert!(!state.vehicles[0].cargo_unloading);
        assert_eq!(state.stats.cargo_units_final_delivered, 10);
        assert_eq!(state.vehicles[0].orders[1].destination(), next);
    }

    #[test]
    fn goods_delivered_to_accepting_houses_are_consumed_once() {
        for houses in [1, 2] {
            let stop = TileCoord::new(4, 4);
            let source = TileCoord::new(1, 1);
            let mut state = GameState::new(12, 8);
            crate::apply_command(&mut state, &crate::Command::PlaceRoad(TileCoord::new(3, 4)))
                .unwrap();
            crate::apply_command(
                &mut state,
                &crate::Command::PlaceTruckStop(stop, crate::RSV_DRIVE_THROUGH_X),
            )
            .unwrap();
            for x in 0..houses {
                state
                    .map
                    .set_completed_house(TileCoord::new(4 + x, 5), 0, 0)
                    .unwrap();
            }
            state.towns.push(crate::town::Town {
                id: 0,
                pos: stop,
                population: 100,
                ..Default::default()
            });
            let mut truck = crate::Vehicle::new(314, VehicleKind::Truck, stop, stop);
            truck.cargo_type = Some(CargoType::Goods);
            truck.road_pos_valid = true;
            truck.road_state = crate::road_movement::rvsb::RVSB_IN_DT_ROAD_STOP;
            truck.frame = crate::road_movement::rvsb::RVC_DRIVE_THROUGH_STOP_FRAME;
            truck.awaiting_load_window = true;
            truck.orders = vec![
                crate::VehicleOrder::station_with_types(
                    stop,
                    crate::OrderLoadType::NoLoad,
                    crate::OrderUnloadType::Unload,
                    crate::OrderNonStop::NonStopDestination,
                ),
                crate::VehicleOrder::station(TileCoord::new(7, 4)),
            ];
            truck.cargo_packets.push(
                crate::CargoPacket::new(CargoType::Goods, 10, source).with_first_station(source),
            );
            truck.sync_cargo_from_packets();
            state.vehicles.push(truck);
            state.runtime.fleet_index.rebuild(&state.vehicles);
            for tick in 0..20 {
                unload_vehicles(&mut state, tick, &[false], &mut [false]);
            }
            let expected = if houses == 2 { 10 } else { 0 };
            assert_eq!(state.vehicles[0].cargo, 0);
            assert_eq!(state.stats.cargo_units_final_delivered, expected);
            assert_eq!(
                state.companies[0]
                    .cargo_units_delivered_by_type
                    .units_for(CargoType::Goods),
                expected
            );
            assert_eq!(
                state.stations[0].cargo_stock.goods,
                10 - u32::try_from(expected).unwrap()
            );
            assert_eq!(
                state.towns[0].received_new[crate::town::TownGrowthEffect::Goods as usize],
                u32::try_from(expected).unwrap()
            );
        }
    }

    #[test]
    fn ordinary_service_fills_seats_around_retained_passengers() {
        for retained in [0, 3] {
            let stop = TileCoord::new(4, 4);
            let mut state = GameState::new(12, 8);
            crate::apply_command(&mut state, &crate::Command::PlaceRoad(TileCoord::new(3, 4)))
                .unwrap();
            crate::apply_command(
                &mut state,
                &crate::Command::PlaceBusStop(stop, crate::RSV_DRIVE_THROUGH_X),
            )
            .unwrap();
            state.stations[0].cargo_stock.passengers = 12;
            state.stations[0].ensure_packets_from_stock();
            let mut bus = crate::Vehicle::new(70, VehicleKind::Bus, stop, stop);
            bus.road_pos_valid = true;
            bus.road_state = crate::road_movement::rvsb::RVSB_IN_DT_ROAD_STOP;
            bus.frame = crate::road_movement::rvsb::RVC_DRIVE_THROUGH_STOP_FRAME;
            bus.awaiting_load_window = true;
            bus.orders = vec![
                crate::VehicleOrder::station(stop),
                crate::VehicleOrder::station(TileCoord::new(7, 4)),
            ];
            state
                .map
                .set_completed_house(TileCoord::new(4, 5), 4, 0)
                .unwrap();
            bus.cargo_packets.push(
                crate::CargoPacket::new(CargoType::Passengers, 10, TileCoord::new(1, 1))
                    .with_first_station(TileCoord::new(1, 1)),
            );
            if retained > 0 {
                bus.cargo_packets.push(
                    crate::CargoPacket::new(CargoType::Passengers, retained, stop)
                        .with_first_station(stop),
                );
            }
            bus.sync_cargo_from_packets();
            state.vehicles.push(bus);
            state.runtime.fleet_index.rebuild(&state.vehicles);
            for tick in 0..20 {
                let mut unloaded = [false];
                unload_vehicles(&mut state, tick, &[false], &mut unloaded);
                load_vehicles(&mut state, &mut [false], &unloaded);
            }
            assert_eq!(state.vehicles[0].cargo, u32::from(retained) + 12);
            assert_eq!(state.stats.cargo_units_loaded, 12);
            assert_eq!(state.stations[0].cargo_stock.passengers, 0);
            assert_eq!(state.vehicles[0].current_order, 1);
            assert_eq!(state.stats.cargo_units_final_delivered, 10);
        }
    }

    #[test]
    fn wagon_on_platform_does_not_transfer_before_front_engine_begin_loading() {
        let station = TileCoord::new(4, 3);
        let end = TileCoord::new(7, 3);
        let source = TileCoord::new(1, 3);
        let mut state = GameState::new(12, 8);
        crate::apply_command(
            &mut state,
            &crate::Command::PlaceRailStationArea {
                origin: station,
                axis_y: false,
                platforms: 1,
                length: 4,
            },
        )
        .unwrap();
        let anchor = state.stations[0].pos;
        let mut head = crate::Vehicle::new(70, VehicleKind::Train, station, end);
        head.engine_id = Some(crate::engine::ENGINE_TRAIN_SH_8P);
        head.next_unit = Some(71);
        head.running = true;
        head.cur_speed = 60;
        head.path.push_back(TileCoord::new(5, 3));
        head.orders.push(crate::VehicleOrder::station_with_refit(
            anchor,
            crate::OrderLoadType::NoLoad,
            crate::OrderUnloadType::Transfer,
            crate::OrderNonStop::StopAtIntermediate,
            None,
            false,
        ));
        let mut wagon = crate::Vehicle::new(71, VehicleKind::Train, station, end);
        wagon.prev_unit = Some(70);
        wagon
            .cargo_packets
            .push(crate::CargoPacket::new(CargoType::Coal, 10, source));
        wagon.sync_cargo_from_packets();
        wagon.cargo_type = Some(CargoType::Coal);
        state.vehicles = vec![head, wagon];
        state.runtime.fleet_index.rebuild(&state.vehicles);
        let mut unloaded = vec![false; 2];
        unload_vehicles(&mut state, 0, &[false; 2], &mut unloaded);
        assert_eq!(state.vehicles[1].cargo, 10);
        assert!(!state.vehicles[0].cargo_unloading);
        assert_eq!(unloaded, [false, false]);

        // VehicleEnter_Station has now accepted the exact stop coordinate.
        state.vehicles[0].awaiting_load_window = true;
        state.vehicles[0].cur_speed = 0;
        assert_eq!(
            station_index_at_vehicle(&state, &state.vehicles[1]),
            Some(0)
        );
        assert!(vehicle_should_unload_at_station(
            &state.vehicles[1],
            &state.vehicles[0],
            &state,
            0,
        ));
        unload_vehicles(&mut state, 1, &[false; 2], &mut unloaded);
        assert!(state.vehicles[1].cargo < 10);
        assert!(unloaded[1]);
    }

    #[test]
    fn wagon_beyond_short_platform_unloads_at_front_engines_station() {
        let mut state = GameState::new(12, 8);
        let first = TileCoord::new(4, 3);
        let end = TileCoord::new(5, 3);
        crate::apply_command(
            &mut state,
            &crate::Command::PlaceRailStationArea {
                origin: first,
                axis_y: false,
                platforms: 1,
                length: 2,
            },
        )
        .unwrap();
        let anchor = state.stations[0].pos;
        let mut head = crate::Vehicle::new(70, VehicleKind::Train, end, end);
        head.engine_id = Some(crate::engine::ENGINE_TRAIN_SH_8P);
        head.next_unit = Some(71);
        head.awaiting_load_window = true;
        head.orders = vec![crate::VehicleOrder::station_with_types(
            anchor,
            crate::OrderLoadType::NoLoad,
            crate::OrderUnloadType::Transfer,
            crate::OrderNonStop::StopAtIntermediate,
        )];
        let mut wagon = crate::Vehicle::new(71, VehicleKind::Train, TileCoord::new(3, 3), end);
        wagon.prev_unit = Some(70);
        wagon.cargo_packets.push(crate::CargoPacket::new(
            CargoType::Coal,
            10,
            TileCoord::new(1, 3),
        ));
        wagon.sync_cargo_from_packets();
        wagon.cargo_type = Some(CargoType::Coal);
        state.vehicles = vec![head, wagon];
        state.runtime.fleet_index.rebuild(&state.vehicles);
        let mut unloaded = vec![false; 2];
        for tick in 0..10 {
            unload_vehicles(&mut state, tick, &[false; 2], &mut unloaded);
        }
        assert_eq!(state.vehicles[1].cargo, 0);
        assert!(unloaded[1]);
    }

    fn cb36_literal_runtime(value: u16) -> crate::newgrf_sprites::TrainSpriteGraphics {
        use crate::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarTerm, TrainSpriteAssign,
        };

        let mut gfx = crate::newgrf_sprites::TrainSpriteGraphics::default();
        gfx.assigns.push(TrainSpriteAssign {
            local_id: 0,
            set_id: 2,
        });
        gfx.action2_var.insert(
            2,
            Action2VarEntry {
                first: Action2VarTerm {
                    variable: 0x1A,
                    param: None,
                    adjust: Action2VarAdjust {
                        shift: 0,
                        and_mask: u32::from(value),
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

    fn cb140_trigger_byte_runtime() -> crate::newgrf_sprites::TrainSpriteGraphics {
        use crate::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarTerm, TrainSpriteAssign,
        };

        let mut gfx = crate::newgrf_sprites::TrainSpriteGraphics::default();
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

    fn state_with_newgrf_rail_station(trigger_mask: u16) -> (GameState, TileCoord) {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(4, 4);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 0;
        state.map.set_tile(pos, tile).unwrap();
        state.stations.push(crate::Station::new_with_kind(
            pos,
            crate::StopKind::RailStation,
        ));
        let def = &mut state.station_spec_catalog[0];
        def.from_newgrf = true;
        def.animation_triggers = trigger_mask;
        def.newgrf_runtime = Some(Box::new(cb140_trigger_byte_runtime()));
        (state, pos)
    }

    fn state_with_newgrf_road_stop(trigger_mask: u16) -> (GameState, TileCoord) {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(4, 4);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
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
            newgrf_runtime: Some(Box::new(cb140_trigger_byte_runtime())),
            newgrf_type_tables: None,
            associated_badges: Vec::new(),
            newgrf_badge_translation: Vec::new(),
        });
        (state, pos)
    }

    #[test]
    fn load_supply_requires_stock_in_industry_or_station() {
        let mut state = GameState::new(4, 4);
        assert!(!has_loadable_supply(&state));

        let mut station = crate::Station::new(TileCoord::new(1, 1));
        station.cargo_stock.passengers = 1;
        state.stations.push(station);
        assert!(has_loadable_supply(&state));
    }

    #[test]
    fn empty_station_arrival_records_load_attempt_before_town_supply_exists() {
        use crate::{Command, VehicleOrder, apply_command};

        let mut state = GameState::new(8, 8);
        let stop = TileCoord::new(3, 3);
        apply_command(&mut state, &Command::PlaceRoad(TileCoord::new(3, 2))).unwrap();
        apply_command(&mut state, &Command::PlaceBusStop(stop, 3)).unwrap();
        assert!(!has_loadable_supply(&state));

        let mut bus = crate::Vehicle::new(1, VehicleKind::Bus, stop, stop);
        bus.running = true;
        bus.awaiting_load_window = true;
        bus.orders = vec![VehicleOrder::station(stop)];
        state.vehicles.push(bus);

        state.step();

        assert!(
            state.stations[0]
                .goods
                .get(CargoType::Passengers)
                .last_speed
                > 0,
            "la visita vacía debe habilitar MoveGoodsToStation con selectgoods"
        );
    }

    #[test]
    fn aircraft_shadow_mail_loads_from_station_without_touching_primary_hold() {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(4, 4);
        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::Airport);
        station.goods.get_mut(CargoType::Mail).rating = 255;
        station.add_waiting_cargo(CargoType::Mail, 20);
        state.stations.push(station);

        let engine = state
            .engine_catalog
            .iter_mut()
            .find(|engine| engine.id == crate::engine::ENGINE_AIRCRAFT_DAKOTA)
            .expect("vanilla aircraft engine");
        engine.mail_capacity = 10;
        let mut aircraft = crate::Vehicle::new(1, VehicleKind::Aircraft, pos, pos);
        aircraft.aircraft_mail_capacity = Some(10);
        aircraft.capacity = 40;
        state.vehicles.push(aircraft);

        let mut loaded = false;
        assert!(try_load_aircraft_mail_from_station_waiting_cargo(
            &mut state,
            0,
            0,
            &mut loaded,
        ));
        assert!(loaded);
        assert_eq!(state.vehicles[0].cargo, 0);
        assert_eq!(state.vehicles[0].cargo_type, Some(CargoType::Passengers));
        assert_eq!(state.vehicles[0].aircraft_mail_cargo, Some(2));
        assert_eq!(state.vehicles[0].aircraft_mail_packets.total(), 2);
        assert_eq!(state.stations[0].cargo_stock.get(CargoType::Mail), 18);
    }

    #[test]
    fn aircraft_shadow_mail_unloads_and_records_delivery() {
        let pos = TileCoord::new(1, 1);
        let source = TileCoord::new(3, 3);
        let mut state = GameState::new(6, 6);
        state.map.set_kind(pos, TileKind::Airport).unwrap();
        state
            .stations
            .push(crate::Station::new_with_kind(pos, crate::StopKind::Airport));

        let mut aircraft = crate::Vehicle::new(1, VehicleKind::Aircraft, pos, pos);
        aircraft.aircraft_mail_capacity = Some(10);
        aircraft.aircraft_mail_cargo = Some(2);
        aircraft.last_pickup_station = Some(source);
        aircraft.last_depart_tick = Some(0);
        let packet = crate::CargoPacket::new(CargoType::Mail, 2, source)
            .with_first_station(source)
            .with_next_hop(None);
        aircraft.aircraft_mail_packets.push(packet);
        state.vehicles.push(aircraft);

        let mut unloaded = vec![false];
        unload_vehicles(&mut state, 1, &[false], &mut unloaded);

        assert!(unloaded[0]);
        assert!(state.vehicles[0].aircraft_mail_packets.is_empty());
        assert_eq!(state.vehicles[0].aircraft_mail_cargo, Some(0));
        assert_eq!(state.stats.cargo_units_delivered, 2);
        assert_eq!(
            state.companies[0]
                .cargo_units_delivered_by_type
                .units_for(CargoType::Mail),
            2
        );
    }

    #[test]
    fn aircraft_shadow_mail_unload_keeps_station_window_until_last_slice() {
        let pos = TileCoord::new(1, 1);
        let source = TileCoord::new(3, 3);
        let mut state = GameState::new(6, 6);
        state.map.set_kind(pos, TileKind::Airport).unwrap();
        state
            .stations
            .push(crate::Station::new_with_kind(pos, crate::StopKind::Airport));

        let mut aircraft = crate::Vehicle::new(1, VehicleKind::Aircraft, pos, pos);
        aircraft.aircraft_mail_capacity = Some(10);
        aircraft.aircraft_mail_cargo = Some(5);
        aircraft.last_pickup_station = Some(source);
        aircraft.last_depart_tick = Some(0);
        aircraft.aircraft_mail_packets.push(
            crate::CargoPacket::new(CargoType::Mail, 5, source)
                .with_first_station(source)
                .with_next_hop(None),
        );
        state.vehicles.push(aircraft);

        let mut unloaded = vec![false];
        unload_vehicles(&mut state, 1, &[false], &mut unloaded);
        assert_eq!(state.vehicles[0].aircraft_mail_packets.total(), 3);
        assert!(state.vehicles[0].cargo_unloading);
        assert_eq!(state.stats.cargo_deliveries, 1);

        unloaded[0] = false;
        unload_vehicles(&mut state, 2, &[false], &mut unloaded);
        assert_eq!(state.vehicles[0].aircraft_mail_packets.total(), 1);
        assert!(state.vehicles[0].cargo_unloading);
        assert_eq!(state.stats.cargo_deliveries, 1);

        unloaded[0] = false;
        unload_vehicles(&mut state, 3, &[false], &mut unloaded);
        assert!(state.vehicles[0].aircraft_mail_packets.is_empty());
        assert!(!state.vehicles[0].cargo_unloading);
        assert_eq!(state.stats.cargo_deliveries, 1);
    }

    #[test]
    fn aircraft_shadow_mail_transfer_roundtrips_through_station_queue() {
        let source = TileCoord::new(1, 1);
        let transfer = TileCoord::new(3, 3);
        let mut state = GameState::new(6, 6);
        state.map.set_kind(source, TileKind::Airport).unwrap();
        state.map.set_kind(transfer, TileKind::Airport).unwrap();
        state.stations.push(crate::Station::new_with_kind(
            source,
            crate::StopKind::Airport,
        ));
        let mut transfer_station =
            crate::Station::new_with_kind(transfer, crate::StopKind::Airport);
        transfer_station.goods.get_mut(CargoType::Mail).rating = 255;
        state.stations.push(transfer_station);

        let mut transfer_order = crate::VehicleOrder::station(transfer);
        if let crate::VehicleOrder::Station { unload_type, .. } = &mut transfer_order {
            *unload_type = crate::OrderUnloadType::Transfer;
        }
        let mut aircraft = crate::Vehicle::new(1, VehicleKind::Aircraft, transfer, transfer);
        aircraft.aircraft_mail_capacity = Some(10);
        aircraft.aircraft_mail_cargo = Some(2);
        aircraft.last_pickup_station = Some(source);
        aircraft.last_depart_tick = Some(0);
        aircraft.orders = vec![transfer_order];
        aircraft.aircraft_mail_packets.push(
            crate::CargoPacket::new(CargoType::Mail, 2, source)
                .with_first_station(source)
                .with_next_hop(None),
        );
        state.vehicles.push(aircraft);

        let mut unloaded = vec![false];
        unload_vehicles(&mut state, 1, &[false], &mut unloaded);

        assert!(unloaded[0]);
        assert!(state.vehicles[0].aircraft_mail_packets.is_empty());
        assert_eq!(state.stations[1].cargo_stock.get(CargoType::Mail), 2);
        assert_eq!(state.stats.cargo_units_delivered, 2);
        assert_eq!(state.stats.cargo_income_earned, 0);
        let queued = state.stations[1]
            .cargo_packets
            .packets()
            .find(|packet| packet.cargo == CargoType::Mail)
            .expect("transferred mail packet in station queue");
        assert_eq!(queued.first_station, Some(source));

        let mut loaded = false;
        assert!(try_load_aircraft_mail_from_station_waiting_cargo(
            &mut state,
            0,
            1,
            &mut loaded,
        ));
        assert!(loaded);
        assert_eq!(state.stations[1].cargo_stock.get(CargoType::Mail), 0);
        assert_eq!(state.vehicles[0].aircraft_mail_packets.total(), 2);
        assert_eq!(state.vehicles[0].aircraft_mail_cargo, Some(2));
        assert_eq!(
            state.vehicles[0]
                .aircraft_mail_packets
                .packets
                .iter()
                .next()
                .and_then(|packet| packet.first_station),
            Some(source)
        );
    }

    #[test]
    fn imported_ship_at_dock_approach_is_found_outside_station_tiles() {
        let mut state = GameState::new(20, 20);
        let anchor = TileCoord::new(1, 1);
        let land = TileCoord::new(5, 4);
        let water = crate::station::dock_water_tile(land, 1);
        let approach = TileCoord::new(5, 6);
        let station_id = 23_u16;

        for (tile, gfx) in [
            (land, 1_u8),
            (water, crate::station::DOCK_WATER_PART_GFX + 1),
        ] {
            let mut raw = state.map.get(tile).unwrap();
            raw.kind = TileKind::Station;
            raw.mapt = 0x50;
            raw.m1 = crate::map::set_water_class_m1(raw.m1, crate::WaterClass::Sea);
            raw.m2 = station_id as u8;
            raw.m2_hi = (station_id >> 8) as u8;
            raw.m5 = gfx;
            raw.m6 = crate::station::STATION_TYPE_DOCK << 3;
            state.map.set_tile(tile, raw).unwrap();
        }
        state.map.set_kind(approach, TileKind::Water).unwrap();
        let mut approach_tile = state.map.get(approach).unwrap();
        approach_tile.m1 =
            crate::map::set_water_class_m1(approach_tile.m1 | 0x80, crate::WaterClass::Sea);
        state.map.set_tile(approach, approach_tile).unwrap();

        let mut station = crate::Station::new_with_kind(anchor, crate::StopKind::RailStation);
        station.facilities = 0x01 | 0x10;
        station.ottd_station_id = Some(u32::from(station_id));
        station.joined_tiles = vec![land, water];
        state.stations.push(station);
        state
            .runtime
            .terminal_spatial_index
            .rebuild(&state.map, &state.stations);

        let ship = crate::Vehicle::new(1, VehicleKind::Ship, approach, approach);
        assert_eq!(station_index_at_vehicle(&state, &ship), Some(0));
    }

    #[test]
    fn station_refit_runs_without_waiting_stock_and_before_loading() {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(4, 4);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();
        state.stations.push(crate::Station::new_with_kind(
            pos,
            crate::StopKind::TruckStop,
        ));

        let mut truck = crate::Vehicle::new(31, VehicleKind::Truck, pos, pos);
        truck.orders = vec![crate::VehicleOrder::station_with_refit(
            pos,
            crate::OrderLoadType::LoadIfPossible,
            crate::OrderUnloadType::UnloadIfPossible,
            crate::OrderNonStop::NonStopDestination,
            Some(CargoType::Coal),
            false,
        )];
        state.vehicles.push(truck);
        state.runtime.fleet_index.rebuild(&state.vehicles);
        let money_before = state.economy.money;
        let mut loaded = vec![false];
        load_vehicles(&mut state, &mut loaded, &[false]);

        assert_eq!(state.vehicles[0].cargo_type, Some(CargoType::Coal));
        assert_eq!(state.vehicles[0].cargo, 0);
        assert_eq!(state.economy.money, money_before);
    }

    #[test]
    fn station_refit_charges_the_vehicle_owner_not_the_active_company() {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(4, 4);
        state.ensure_rival_transcargo();
        let rival = state
            .companies
            .iter()
            .find(|company| company.is_ai)
            .expect("rival TransCargo")
            .id;
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();
        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::TruckStop);
        station.owner = rival;
        state.stations.push(station);

        let engine = state
            .engine_catalog
            .iter_mut()
            .find(|engine| engine.id == crate::engine::ENGINE_TRUCK_MPS)
            .expect("MPS truck engine");
        engine.newgrf_grfid = 0x5245_4649;
        engine.newgrf_runtime = Some(Box::new(cb36_literal_runtime(0x4000 | 6)));

        let mut truck = crate::Vehicle::new(36, VehicleKind::Truck, pos, pos);
        truck.owner = rival;
        truck.engine_id = Some(crate::engine::ENGINE_TRUCK_MPS);
        truck.cargo_type = Some(CargoType::Mail);
        truck.orders = vec![crate::VehicleOrder::station_with_refit(
            pos,
            crate::OrderLoadType::LoadIfPossible,
            crate::OrderUnloadType::UnloadIfPossible,
            crate::OrderNonStop::NonStopDestination,
            Some(CargoType::Coal),
            false,
        )];
        state.vehicles.push(truck);
        state.runtime.fleet_index.rebuild(&state.vehicles);

        let player_before = state.companies[crate::CompanyId::PLAYER.index()]
            .economy
            .money;
        let rival_before = state.companies[rival.index()].economy.money;

        assert!(maybe_refit_at_station(&mut state, 0, 0));

        assert_eq!(state.vehicles[0].cargo_type, Some(CargoType::Coal));
        assert_eq!(
            state.companies[crate::CompanyId::PLAYER.index()]
                .economy
                .money,
            player_before
        );
        assert!(state.companies[rival.index()].economy.money < rival_before);
    }

    #[test]
    fn station_auto_refit_selects_waiting_cargo() {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(4, 4);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();
        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::TruckStop);
        station.rating = 100;
        station.add_waiting_cargo(CargoType::Goods, 7);
        state.stations.push(station);

        let mut truck = crate::Vehicle::new(32, VehicleKind::Truck, pos, pos);
        truck.orders = vec![crate::VehicleOrder::station_with_refit(
            pos,
            crate::OrderLoadType::LoadIfPossible,
            crate::OrderUnloadType::UnloadIfPossible,
            crate::OrderNonStop::NonStopDestination,
            None,
            true,
        )];
        state.vehicles.push(truck);
        state.runtime.fleet_index.rebuild(&state.vehicles);
        let mut loaded = vec![false];
        load_vehicles(&mut state, &mut loaded, &[false]);

        assert_eq!(state.vehicles[0].cargo_type, Some(CargoType::Goods));
        assert!(
            state.vehicles[0].cargo > 0,
            "el refit debe preceder a la carga"
        );
        assert!(loaded[0]);
    }

    #[test]
    fn station_auto_refit_ignores_cargo_for_other_next_station() {
        let pos = TileCoord::new(1, 1);
        let next = TileCoord::new(2, 2);
        let other = TileCoord::new(3, 3);
        let mut state = GameState::new(5, 5);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();

        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::TruckStop);
        station.rating = 100;
        station
            .cargo_packets
            .push(crate::CargoPacket::new(CargoType::Coal, 20, pos).with_next_hop(Some(other)));
        station
            .cargo_packets
            .push(crate::CargoPacket::new(CargoType::Goods, 7, pos).with_next_hop(Some(next)));
        station.sync_stock_from_packets();
        state.stations.push(station);

        let mut truck = crate::Vehicle::new(33, VehicleKind::Truck, pos, pos);
        truck.orders = vec![
            crate::VehicleOrder::station_with_refit(
                pos,
                crate::OrderLoadType::LoadIfPossible,
                crate::OrderUnloadType::UnloadIfPossible,
                crate::OrderNonStop::NonStopDestination,
                None,
                true,
            ),
            crate::VehicleOrder::station(next),
        ];
        state.vehicles.push(truck);
        state.runtime.fleet_index.rebuild(&state.vehicles);
        let mut loaded = vec![false];

        load_vehicles(&mut state, &mut loaded, &[false]);

        assert_eq!(state.vehicles[0].cargo_type, Some(CargoType::Goods));
        assert!(state.vehicles[0].cargo > 0);
        assert!(loaded[0]);
        assert_eq!(state.stations[0].cargo_stock.get(CargoType::Coal), 20);
    }

    #[test]
    fn station_auto_refit_balances_distinct_consist_cargo_types() {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(4, 4);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();

        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::TruckStop);
        station.rating = 100;
        station.add_waiting_cargo(CargoType::Coal, 20);
        station.add_waiting_cargo(CargoType::Goods, 30);
        state.stations.push(station);

        let mut head = crate::Vehicle::new(34, VehicleKind::Truck, pos, pos);
        head.cargo_type = Some(CargoType::Coal);
        head.capacity = 20;
        head.refit_capacity = 20;
        head.next_unit = Some(35);
        head.orders = vec![crate::VehicleOrder::station_with_refit(
            pos,
            crate::OrderLoadType::LoadIfPossible,
            crate::OrderUnloadType::UnloadIfPossible,
            crate::OrderNonStop::NonStopDestination,
            None,
            true,
        )];
        let mut tail = crate::Vehicle::new(35, VehicleKind::Truck, pos, pos);
        tail.cargo_type = Some(CargoType::Mail);
        tail.capacity = 30;
        tail.refit_capacity = 30;
        tail.prev_unit = Some(34);
        state.vehicles.extend([head, tail]);
        state.runtime.fleet_index.rebuild(&state.vehicles);

        assert_eq!(
            station_auto_refit_targets(&state, 0, &[34, 35], &[]),
            vec![(34, CargoType::Goods), (35, CargoType::Coal)]
        );
        assert!(maybe_refit_at_station(&mut state, 0, 0));
        assert_eq!(state.vehicles[0].cargo_type, Some(CargoType::Goods));
        assert_eq!(state.vehicles[1].cargo_type, Some(CargoType::Coal));
    }

    #[test]
    fn station_loading_preserves_packet_next_hop_across_conditional_orders() {
        let pos = TileCoord::new(1, 1);
        let first_next = TileCoord::new(2, 2);
        let second_next = TileCoord::new(3, 3);
        let mut state = GameState::new(5, 5);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();

        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::TruckStop);
        station.rating = 100;
        station.cargo_packets.push(
            crate::CargoPacket::new(CargoType::Goods, 1, pos).with_next_hop(Some(first_next)),
        );
        station.cargo_packets.push(
            crate::CargoPacket::new(CargoType::Goods, 7, pos).with_next_hop(Some(second_next)),
        );
        station.sync_stock_from_packets();
        state.stations.push(station);

        let mut truck = crate::Vehicle::new(36, VehicleKind::Truck, pos, pos);
        truck.orders = vec![
            crate::VehicleOrder::station(pos),
            crate::VehicleOrder::conditional(crate::OrderConditionKind::CargoLoadAbove, 50, 3),
            crate::VehicleOrder::station(first_next),
            crate::VehicleOrder::station(second_next),
        ];
        state.vehicles.push(truck);
        state.runtime.fleet_index.rebuild(&state.vehicles);
        let mut loaded = vec![false];

        load_vehicles(&mut state, &mut loaded, &[false]);

        assert!(loaded[0]);
        assert!(
            state.vehicles[0]
                .cargo_packets
                .packets
                .iter()
                .any(|packet| { packet.next_hop == Some(second_next) && packet.count > 0 })
        );
        assert!(state.vehicles[0].cargo_packets.total() > 1);
    }

    #[test]
    fn station_loading_consumes_only_its_new_reservation() {
        let pos = TileCoord::new(1, 1);
        let first_next = TileCoord::new(2, 2);
        let second_next = TileCoord::new(3, 3);
        let mut state = GameState::new(5, 5);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();

        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::TruckStop);
        station.rating = 100;
        station.cargo_packets.push(
            crate::CargoPacket::new(CargoType::Goods, 7, pos).with_next_hop(Some(second_next)),
        );
        station.sync_stock_from_packets();
        // Simula seis unidades reservadas por otra visita: la carga actual
        // sólo puede tomar la unidad que reserve en este call site.
        station.cargo_packets.reserved = 6;
        state.stations.push(station);

        let mut truck = crate::Vehicle::new(37, VehicleKind::Truck, pos, pos);
        truck.orders = vec![
            crate::VehicleOrder::station(pos),
            crate::VehicleOrder::conditional(crate::OrderConditionKind::CargoLoadAbove, 50, 3),
            crate::VehicleOrder::station(first_next),
            crate::VehicleOrder::station(second_next),
        ];
        state.vehicles.push(truck);
        state.runtime.fleet_index.rebuild(&state.vehicles);
        let mut loaded = vec![false];

        load_vehicles(&mut state, &mut loaded, &[false]);

        assert!(loaded[0]);
        assert_eq!(state.vehicles[0].cargo_packets.total(), 1);
        assert_eq!(state.stations[0].cargo_packets.reserved, 6);
        assert_eq!(
            state.vehicles[0].cargo_packets.packets[0].next_hop,
            Some(second_next)
        );
    }

    #[test]
    fn station_loading_consumes_existing_vehicle_reservation_first() {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(5, 5);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();

        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::TruckStop);
        station.rating = 100;
        station.add_waiting_cargo(CargoType::Goods, 5);
        station.sync_stock_from_packets();
        let mut truck = crate::Vehicle::new(38, VehicleKind::Truck, pos, pos);
        truck.cargo_type = Some(CargoType::Goods);
        truck.capacity = 10;
        truck.orders = vec![crate::VehicleOrder::station(pos)];
        assert_eq!(
            station.cargo_packets.reserve_for_vehicle(
                pos,
                CargoType::Goods,
                5,
                &[],
                pos,
                &mut truck.cargo_packets,
            ),
            5
        );
        truck.sync_cargo_from_packets();
        state.stations.push(station);
        state.vehicles.push(truck);
        state.runtime.fleet_index.rebuild(&state.vehicles);
        let mut loaded = vec![false];

        load_vehicles(&mut state, &mut loaded, &[false]);

        assert!(loaded[0]);
        assert!(state.vehicles[0].cargo_packets.stored_count() > 0);
        assert!(state.vehicles[0].cargo_packets.reserved_count() < 5);
        assert!(
            state.vehicles[0]
                .cargo_packets
                .reservation_station
                .is_some()
        );
        assert_eq!(
            state.stations[0].cargo_packets.total_of(CargoType::Goods),
            0
        );
        assert_eq!(
            state.stations[0].cargo_packets.reserved,
            state.vehicles[0].cargo_packets.reserved_count()
        );
    }

    #[test]
    fn full_load_station_reserves_before_partial_promotion() {
        let pos = TileCoord::new(1, 1);
        let mut state = GameState::new(5, 5);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();

        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::TruckStop);
        station.rating = 255;
        station.add_waiting_cargo(CargoType::Goods, 20);
        state.stations.push(station);

        let mut truck = crate::Vehicle::new(39, VehicleKind::Truck, pos, pos);
        truck.cargo_type = Some(CargoType::Goods);
        truck.capacity = 10;
        truck.orders = vec![crate::VehicleOrder::station_with_flags(pos, true, false)];
        state.vehicles.push(truck);
        state.runtime.fleet_index.rebuild(&state.vehicles);

        let mut loaded = vec![false];
        let mut unloaded = vec![false];
        unload_vehicles(&mut state, 1, &[false], &mut unloaded);
        load_vehicles(&mut state, &mut loaded, &unloaded);

        let pending = state.vehicles[0].cargo_packets.reserved_count();
        assert!(loaded[0]);
        assert!(pending > 0, "la reserva debe sobrevivir a la carga parcial");
        assert_eq!(state.vehicles[0].cargo_packets.stored_count() + pending, 10);
        assert_eq!(
            state.stations[0].cargo_packets.total_of(CargoType::Goods),
            10
        );
        assert_eq!(state.stations[0].cargo_packets.reserved, pending);
        assert_eq!(state.stations[0].cargo_stock.get(CargoType::Goods), 10);

        for tick in 2..=32 {
            let mut loaded = vec![false];
            let mut unloaded = vec![false];
            unload_vehicles(&mut state, tick, &[false], &mut unloaded);
            load_vehicles(&mut state, &mut loaded, &unloaded);
            assert!(loaded[0]);
            if state.vehicles[0].cargo_packets.reserved_count() == 0 {
                break;
            }
        }

        assert_eq!(state.vehicles[0].cargo, 10);
        assert_eq!(state.vehicles[0].cargo_packets.reserved_count(), 0);
        assert_eq!(state.stations[0].cargo_packets.reserved, 0);
        assert_eq!(
            state.stations[0].cargo_packets.total_of(CargoType::Goods),
            10
        );
    }

    #[test]
    fn full_load_reservation_returns_when_source_order_is_removed() {
        let source = TileCoord::new(1, 1);
        let other = TileCoord::new(3, 3);
        let mut state = GameState::new(6, 6);
        let mut tile = state.map.get(source).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(source, tile).unwrap();

        let mut station = crate::Station::new_with_kind(source, crate::StopKind::TruckStop);
        station.rating = 255;
        station.add_waiting_cargo(CargoType::Goods, 20);
        state.stations.push(station);

        let mut truck = crate::Vehicle::new(40, VehicleKind::Truck, source, source);
        truck.cargo_type = Some(CargoType::Goods);
        truck.capacity = 10;
        truck.orders = vec![crate::VehicleOrder::station_with_flags(source, true, false)];
        state.vehicles.push(truck);
        state.runtime.fleet_index.rebuild(&state.vehicles);

        let mut loaded = vec![false];
        let unloaded = vec![false];
        load_vehicles(&mut state, &mut loaded, &unloaded);
        let pending = state.vehicles[0].cargo_packets.reserved_count();
        let stored = state.vehicles[0].cargo_packets.stored_count();
        assert!(pending > 0);
        assert_eq!(
            state.stations[0].cargo_packets.total_of(CargoType::Goods),
            10
        );

        state.vehicles[0].orders = vec![crate::VehicleOrder::station(other)];
        state.vehicles[0].current_order = 0;
        state.vehicles[0].cur_implicit_order_index = 0;
        let mut loaded = vec![false];
        load_vehicles(&mut state, &mut loaded, &unloaded);

        assert_eq!(state.vehicles[0].cargo_packets.reserved_count(), 0);
        assert_eq!(state.vehicles[0].cargo, stored);
        assert_eq!(state.vehicles[0].cargo_packets.stored_count(), stored);
        assert_eq!(state.stations[0].cargo_packets.reserved, 0);
        assert_eq!(
            state.stations[0].cargo_packets.total_of(CargoType::Goods),
            20 - stored
        );
        assert_eq!(
            state.stations[0].cargo_stock.get(CargoType::Goods),
            20 - stored
        );
    }

    #[test]
    fn full_load_consist_uses_head_order_for_each_cargo_unit() {
        let source = TileCoord::new(1, 1);
        let destination = TileCoord::new(3, 3);
        let mut state = GameState::new(6, 6);
        let mut tile = state.map.get(source).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(source, tile).unwrap();

        let mut station = crate::Station::new_with_kind(source, crate::StopKind::TruckStop);
        station.rating = 255;
        station.add_waiting_cargo(CargoType::Goods, 20);
        state.stations.push(station);

        let mut head = crate::Vehicle::new(41, VehicleKind::Truck, source, source);
        head.cargo_type = Some(CargoType::Goods);
        head.capacity = 4;
        head.orders = vec![
            crate::VehicleOrder::station_with_flags(source, true, false),
            crate::VehicleOrder::station(destination),
        ];
        head.next_unit = Some(42);

        let mut part = crate::Vehicle::new(42, VehicleKind::Truck, source, source);
        part.cargo_type = Some(CargoType::Goods);
        part.capacity = 6;
        part.prev_unit = Some(41);
        part.newgrf_articulated = true;
        state.vehicles.extend([head, part]);
        state.runtime.fleet_index.rebuild(&state.vehicles);

        let mut loaded = vec![false; 2];
        let unloaded = vec![false; 2];
        load_vehicles(&mut state, &mut loaded, &unloaded);

        assert!(loaded.iter().all(|loaded| *loaded));
        assert_eq!(state.vehicles[0].current_order, 0);
        assert!(state.vehicles[1].cargo_packets.reserved_count() > 0);
        assert_eq!(
            state.stations[0].cargo_packets.total_of(CargoType::Goods),
            10
        );

        let mut completed = false;
        for _ in 2..=32 {
            let mut loaded = vec![false; 2];
            load_vehicles(&mut state, &mut loaded, &unloaded);
            assert!(loaded[1]);
            if state.vehicles[1].cargo_packets.reserved_count() == 0 {
                completed = true;
                break;
            }
            assert_eq!(state.vehicles[0].current_order, 0);
        }

        assert!(completed, "la reserva articulada debe terminar");
        assert_eq!(state.vehicles[0].current_order, 1);
        assert_eq!(state.vehicles[0].cargo, 4);
        assert_eq!(state.vehicles[1].cargo, 6);
        assert_eq!(
            state.stations[0].cargo_packets.total_of(CargoType::Goods),
            10
        );
    }

    #[test]
    fn full_load_train_consist_uses_each_unit_capacity() {
        let source = TileCoord::new(1, 1);
        let destination = TileCoord::new(3, 3);
        let mut state = GameState::new(6, 6);
        let mut tile = state.map.get(source).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(source, tile).unwrap();

        let mut station = crate::Station::new_with_kind(source, crate::StopKind::RailStation);
        station.rating = 255;
        station.add_waiting_cargo(CargoType::Coal, 60);
        state.stations.push(station);

        let mut head = crate::Vehicle::new(47, VehicleKind::Train, source, source);
        head.orders = vec![
            crate::VehicleOrder::station_with_flags(source, true, false),
            crate::VehicleOrder::station(destination),
        ];
        head.next_unit = Some(48);

        let mut wagon = crate::Vehicle::new(48, VehicleKind::Train, source, source);
        wagon.engine_id = Some(crate::ENGINE_WAGON_COAL);
        wagon.cargo_type = Some(CargoType::Coal);
        wagon.capacity = 30;
        wagon.prev_unit = Some(47);
        state.vehicles.extend([head, wagon]);
        crate::train_consist::consist_changed(&mut state.vehicles, 47);
        state.runtime.fleet_index.rebuild(&state.vehicles);

        assert_eq!(state.vehicles[0].capacity, 30);
        assert_eq!(state.vehicles[1].capacity, 30);

        let unloaded = vec![false; 2];
        let mut loaded = vec![false; 2];
        load_vehicles(&mut state, &mut loaded, &unloaded);

        assert!(
            !loaded[0],
            "la locomotora no debe absorber la capacidad agregada"
        );
        assert!(loaded[1]);
        assert_eq!(state.vehicles[0].cargo, 0);
        assert_eq!(state.vehicles[1].cargo, 30);
        assert!(state.vehicles[1].cargo_packets.stored_count() > 0);
        assert!(state.vehicles[1].cargo_packets.reserved_count() > 0);
        assert_eq!(state.vehicles[0].current_order, 0);
        assert_eq!(
            state.stations[0].cargo_packets.total_of(CargoType::Coal),
            30
        );

        let mut completed = false;
        for _ in 2..=32 {
            let mut loaded = vec![false; 2];
            load_vehicles(&mut state, &mut loaded, &unloaded);
            assert!(loaded[1]);
            if state.vehicles[1].cargo_packets.reserved_count() == 0 {
                completed = true;
                break;
            }
        }

        assert!(completed, "la reserva del vagón debe terminar");
        assert_eq!(state.vehicles[0].cargo, 0);
        assert_eq!(state.vehicles[1].cargo, 30);
        assert_eq!(state.vehicles[0].current_order, 1);
    }

    #[test]
    fn unload_consist_uses_head_order_for_each_cargo_unit() {
        let pos = TileCoord::new(1, 1);
        let destination = TileCoord::new(3, 3);
        let source = TileCoord::new(0, 0);
        let mut state = GameState::new(6, 6);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();

        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::RailStation);
        station.rating = 255;
        state.stations.push(station);

        let mut head = crate::Vehicle::new(43, VehicleKind::Train, pos, pos);
        head.capacity = 10;
        head.orders = vec![
            crate::VehicleOrder::station_with_flags(pos, false, true),
            crate::VehicleOrder::station(destination),
        ];
        head.next_unit = Some(44);

        let mut part = crate::Vehicle::new(44, VehicleKind::Train, pos, pos);
        part.capacity = 10;
        part.cargo_type = Some(CargoType::Goods);
        part.prev_unit = Some(43);
        part.cargo_packets
            .push(crate::CargoPacket::new(CargoType::Goods, 3, source));
        part.sync_cargo_from_packets();
        state.vehicles.extend([head, part]);
        state.runtime.fleet_index.rebuild(&state.vehicles);

        let mut unloaded = vec![false; 2];
        unload_vehicles(&mut state, 1, &[false; 2], &mut unloaded);

        assert!(!unloaded.iter().any(|unloaded| *unloaded));
        assert_eq!(state.vehicles[1].cargo, 3);
        assert_eq!(state.vehicles[0].current_order, 0);
        assert_eq!(
            state.stations[0].cargo_packets.total_of(CargoType::Goods),
            0
        );
    }

    #[test]
    fn unload_consist_defers_head_order_until_all_units_are_empty() {
        let pos = TileCoord::new(1, 1);
        let destination = TileCoord::new(3, 3);
        let source = TileCoord::new(0, 0);
        let mut state = GameState::new(6, 6);
        let mut tile = state.map.get(pos).unwrap();
        tile.kind = TileKind::Station;
        tile.mapt = 0x50;
        tile.m5 = 0;
        tile.m6 = 2 << 3;
        tile.m3 = 1;
        state.map.set_tile(pos, tile).unwrap();

        let mut station = crate::Station::new_with_kind(pos, crate::StopKind::RailStation);
        station.rating = 255;
        state.stations.push(station);

        let mut head = crate::Vehicle::new(45, VehicleKind::Train, pos, pos);
        head.capacity = 10;
        head.orders = vec![
            crate::VehicleOrder::station_with_flags(pos, false, false),
            crate::VehicleOrder::station(destination),
        ];
        head.next_unit = Some(46);
        head.cargo_packets
            .push(crate::CargoPacket::new(CargoType::Goods, 1, source));
        head.sync_cargo_from_packets();

        let mut part = crate::Vehicle::new(46, VehicleKind::Train, pos, pos);
        part.capacity = 30;
        part.cargo_type = Some(CargoType::Goods);
        part.prev_unit = Some(45);
        part.cargo_packets
            .push(crate::CargoPacket::new(CargoType::Goods, 30, source));
        part.sync_cargo_from_packets();
        state.vehicles.extend([head, part]);
        state.runtime.fleet_index.rebuild(&state.vehicles);

        let mut unloaded = vec![false; 2];
        unload_vehicles(&mut state, 1, &[false; 2], &mut unloaded);

        assert!(unloaded.iter().all(|unloaded| *unloaded));
        assert_eq!(state.vehicles[0].cargo, 0);
        assert!(state.vehicles[1].cargo > 0);
        assert_eq!(state.vehicles[0].current_order, 0);
        assert!(state.vehicles[0].cargo_unloading);
    }

    #[test]
    fn last_unload_releases_empty_engine_with_reloaded_wagon() {
        let mut state = GameState::new(6, 6);
        let pos = TileCoord::new(2, 2);
        let mut head = crate::Vehicle::new(1, VehicleKind::Train, pos, pos);
        head.next_unit = Some(2);
        head.cargo_unloading = true;
        head.orders = vec![
            crate::VehicleOrder::station(pos),
            crate::VehicleOrder::station(TileCoord::new(4, 4)),
        ];
        let mut loaded = crate::Vehicle::new(2, VehicleKind::Train, pos, pos);
        loaded.prev_unit = Some(1);
        loaded.next_unit = Some(3);
        loaded.cargo = 30;
        let mut last = crate::Vehicle::new(3, VehicleKind::Train, pos, pos);
        last.prev_unit = Some(2);
        state.vehicles.extend([head, loaded, last]);
        state.runtime.fleet_index.rebuild(&state.vehicles);
        super::finish_consist_unloading(&mut state, &[false, false, true]);
        assert!(!state.vehicles[0].cargo_transfer_active());
        assert_eq!(state.vehicles[0].current_order, 0);
        assert_eq!(state.vehicles[1].cargo, 30);
    }

    #[test]
    fn negative_cargo_payment_does_not_wrap_income_counters() {
        assert_eq!(positive_money(i64::MIN), 0);
        assert_eq!(positive_money(-1), 0);
        assert_eq!(positive_money(0), 0);
        assert_eq!(positive_money(42), 42);
        assert_eq!(positive_money(i64::MAX), i64::MAX as u64);
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn direct_delivery_skips_source_and_defers_industry_production() {
        let mut state = GameState::new(16, 16);
        let station_pos = TileCoord::new(5, 5);
        state.stations.push(crate::Station::new_with_kind(
            station_pos,
            crate::station::StopKind::TruckStop,
        ));
        state.towns.push(crate::Town {
            id: 7,
            pos: station_pos,
            ..crate::Town::default()
        });
        let source_pos = TileCoord::new(5, 4);
        let destination_pos = TileCoord::new(5, 6);
        state.industries.push(
            crate::Industry::with_tiles_spec(
                source_pos,
                crate::IndustryKind::Factory,
                crate::IndustrySpec::Factory,
                vec![source_pos],
                0,
            )
            .with_instance_id(3),
        );
        state.industries.push(
            crate::Industry::with_tiles_spec(
                destination_pos,
                crate::IndustryKind::Factory,
                crate::IndustrySpec::Factory,
                vec![destination_pos],
                0,
            )
            .with_instance_id(4),
        );

        let source_monitor = crate::encode_cargo_industry_monitor(
            crate::company::CompanyId::PLAYER,
            CargoType::Livestock,
            3,
        );
        let destination_monitor = crate::encode_cargo_industry_monitor(
            crate::company::CompanyId::PLAYER,
            CargoType::Livestock,
            4,
        );
        let town_monitor = crate::encode_cargo_town_monitor(
            crate::company::CompanyId::PLAYER,
            CargoType::Livestock,
            7,
        );
        let _ = state
            .runtime
            .cargo_monitor
            .get_pickup_amount(source_monitor, true);
        let _ = state
            .runtime
            .cargo_monitor
            .get_delivery_amount(destination_monitor, true);
        let _ = state
            .runtime
            .cargo_monitor
            .get_delivery_amount(town_monitor, true);

        let (accepted, destinations) = deliver_goods_to_industries(
            &mut state,
            0,
            CargoType::Livestock,
            12,
            source_pos,
            crate::company::CompanyId::PLAYER,
        );
        assert_eq!(accepted, 12);
        assert_eq!(destinations, vec![1]);
        assert_eq!(
            state.industries[0].accepted_cargo_waiting(CargoType::Livestock),
            0
        );
        assert_eq!(
            state.industries[1].accepted_cargo_waiting(CargoType::Livestock),
            12
        );
        assert_eq!(
            state.industries[1].last_accepted_date(CargoType::Livestock),
            crate::industry::OPENTTD_CALENDAR_DAYS_TILL_BASE_YEAR
        );
        assert_eq!(
            state
                .runtime
                .cargo_monitor
                .get_pickup_amount(source_monitor, true),
            12
        );
        assert_eq!(
            state
                .runtime
                .cargo_monitor
                .get_delivery_amount(destination_monitor, true),
            12
        );
        assert_eq!(
            state
                .runtime
                .cargo_monitor
                .get_delivery_amount(town_monitor, true),
            12
        );
        assert!(state.industries[1].was_cargo_delivered);
        assert_eq!(state.industries[1].stock, 0);

        state.runtime.pending_industry_deliveries = destinations;
        trigger_pending_industry_deliveries(&mut state);
        assert_eq!(
            state.industries[1].accepted_cargo_waiting(CargoType::Livestock),
            0
        );
        assert_eq!(state.industries[1].stock, 12);
        assert_eq!(state.stats.industry_cargo_units_produced, 12);
    }

    #[test]
    fn exclusive_supplier_uses_station_owner_for_industry_delivery() {
        let mut state = GameState::new(16, 16);
        let station_pos = TileCoord::new(5, 5);
        state.stations.push(crate::Station::new_with_kind(
            station_pos,
            crate::station::StopKind::TruckStop,
        ));
        let source_pos = TileCoord::new(5, 4);
        let destination_pos = TileCoord::new(5, 6);
        state.industries.push(
            crate::Industry::with_tiles_spec(
                source_pos,
                crate::IndustryKind::Factory,
                crate::IndustrySpec::Factory,
                vec![source_pos],
                0,
            )
            .with_instance_id(3),
        );
        let mut destination = crate::Industry::with_tiles_spec(
            destination_pos,
            crate::IndustryKind::Factory,
            crate::IndustrySpec::Factory,
            vec![destination_pos],
            0,
        )
        .with_instance_id(4);
        destination.exclusive_supplier = Some(crate::company::CompanyId(1));
        state.industries.push(destination);

        let (accepted, destinations) = deliver_goods_to_industries(
            &mut state,
            0,
            CargoType::Livestock,
            12,
            source_pos,
            crate::company::CompanyId::PLAYER,
        );
        assert_eq!(accepted, 0);
        assert!(destinations.is_empty());
        assert_eq!(
            state.industries[1].accepted_cargo_waiting(CargoType::Livestock),
            0
        );

        state.stations[0].owner = crate::company::CompanyId(1);
        let (accepted, destinations) = deliver_goods_to_industries(
            &mut state,
            0,
            CargoType::Livestock,
            12,
            source_pos,
            crate::company::CompanyId(1),
        );
        assert_eq!(accepted, 12);
        assert_eq!(destinations, vec![1]);
        assert_eq!(
            state.industries[1].accepted_cargo_waiting(CargoType::Livestock),
            12
        );
    }

    #[test]
    fn newgrf_load_amount_overrides_cargo_fallback() {
        let mut state = GameState::new(4, 4);
        let vehicle = crate::Vehicle::new(
            1,
            VehicleKind::Bus,
            TileCoord::new(1, 1),
            TileCoord::new(1, 1),
        );
        let engine_id = vehicle.engine_id;
        assert!(engine_id.is_some(), "Vehicle::new debe asignar engine_id");
        state.vehicles.push(vehicle);

        assert_eq!(
            vehicle_load_unload_speed(&mut state, 0, CargoType::Passengers),
            crate::cargo_packet::load_unload_speed(CargoType::Passengers)
        );
        let mut patched = false;
        if let Some(id) = engine_id {
            for engine in &mut state.engine_catalog {
                if engine.id == id {
                    engine.load_amount = 3;
                    patched = true;
                    break;
                }
            }
        }
        assert!(patched, "engine in catalog");
        assert_eq!(
            vehicle_load_unload_speed(&mut state, 0, CargoType::Passengers),
            3
        );
    }

    #[test]
    fn capacity_callback_is_refreshed_during_cargo_phase() {
        let mut state = GameState::new(4, 4);
        let mut engine = crate::engine::engines_table()
            .iter()
            .find(|engine| engine.kind == VehicleKind::Bus)
            .cloned()
            .unwrap();
        engine.id = 65_101;
        engine.newgrf_grfid = 0x4341_5036;
        engine.newgrf_local_id = 0;
        engine.newgrf_runtime = Some(Box::new(cb36_literal_runtime(42)));
        state.engine_catalog.push(engine.clone());

        let mut bus = crate::Vehicle::new(
            12,
            VehicleKind::Bus,
            TileCoord::new(1, 1),
            TileCoord::new(1, 1),
        );
        bus.engine_id = Some(engine.id);
        state.vehicles.push(bus);
        state.runtime.fleet_index.rebuild(&state.vehicles);

        refresh_runtime_vehicle_capacities(&mut state);
        assert_eq!(state.vehicles[0].capacity, 42);

        state
            .engine_catalog
            .iter_mut()
            .find(|candidate| candidate.id == engine.id)
            .unwrap()
            .newgrf_runtime = Some(Box::new(cb36_literal_runtime(7)));
        refresh_runtime_vehicle_capacities(&mut state);
        assert_eq!(state.vehicles[0].capacity, 7);
    }

    #[test]
    fn runtime_cargo_payment_is_keyed_by_front_and_purged_after_consist_finishes() {
        let mut state = GameState::new(4, 4);
        state.vehicles.push(crate::Vehicle::new(
            41,
            VehicleKind::Train,
            TileCoord::new(1, 1),
            TileCoord::new(1, 1),
        ));

        let index = ensure_cargo_payment(&mut state, 41);
        state.cargo_payments[index].route_profit = 123;
        state.vehicles[0].cargo = 8;
        purge_finished_runtime_payments(&mut state);
        assert_eq!(state.cargo_payments.len(), 1);
        assert_eq!(state.cargo_payments[0].front_vehicle_id, Some(41));
        assert_eq!(state.cargo_payments[0].route_profit, 123);

        state.vehicles[0].cargo = 0;
        state.vehicles[0].cargo_loading = false;
        state.vehicles[0].cargo_unloading = false;
        purge_finished_runtime_payments(&mut state);
        assert!(state.cargo_payments.is_empty());
    }

    #[test]
    fn unload_profiling_preserves_packets_callbacks_rng_and_events() {
        let (mut input, pos) =
            state_with_newgrf_rail_station(crate::STATION_ANIMATION_TRIGGER_NEW_CARGO);
        let source = TileCoord::new(0, 1);
        input.cargo_dist.distribution = crate::flow_stat::DistributionType::Asymmetric;
        for id in [21, 7] {
            let mut train = crate::Vehicle::new(id, VehicleKind::Train, pos, pos);
            train.cargo_packets.push(
                crate::CargoPacket::new(CargoType::Coal, 2, source).with_first_station(source),
            );
            train.sync_cargo_from_packets();
            train.last_pickup_station = Some(source);
            if id == 7 {
                train.next_unit = Some(21);
            } else {
                train.prev_unit = Some(7);
            }
            input.vehicles.push(train);
        }
        input
            .vehicles
            .push(crate::Vehicle::new(88, VehicleKind::Bus, source, source));
        let airport = TileCoord::new(3, 3);
        input.map.set_kind(airport, TileKind::Airport).unwrap();
        input.stations.push(crate::Station::new_with_kind(
            airport,
            crate::StopKind::Airport,
        ));
        let mut aircraft = crate::Vehicle::new(99, VehicleKind::Aircraft, airport, airport);
        aircraft.aircraft_mail_capacity = Some(10);
        aircraft.aircraft_mail_cargo = Some(2);
        aircraft
            .aircraft_mail_packets
            .push(crate::CargoPacket::new(CargoType::Mail, 2, source).with_first_station(source));
        input.vehicles.push(aircraft);
        input.runtime.fleet_index.rebuild(&input.vehicles);

        for already_loaded in [false, true] {
            let mut expected = input.clone();
            let mut actual = input.clone();
            let loaded = vec![already_loaded; input.vehicles.len()];
            let mut expected_unloaded = vec![false; loaded.len()];
            let mut actual_unloaded = expected_unloaded.clone();
            let unmeasured =
                unload_vehicles_impl::<false>(&mut expected, 1, &loaded, &mut expected_unloaded);
            let _ = unload_vehicles_profiled(&mut actual, 1, &loaded, &mut actual_unloaded);
            assert_eq!(unmeasured, [0; 8]);
            assert_eq!(actual_unloaded, expected_unloaded);
            assert_eq!(
                serde_json::to_vec(&actual).unwrap(),
                serde_json::to_vec(&expected).unwrap()
            );
            assert_eq!(
                actual.runtime.pending_sim_events.iter().collect::<Vec<_>>(),
                expected
                    .runtime
                    .pending_sim_events
                    .iter()
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                actual.runtime.pending_income_popups,
                expected.runtime.pending_income_popups
            );
            assert_eq!(
                actual.runtime.pending_industry_deliveries,
                expected.runtime.pending_industry_deliveries
            );
            assert_eq!(
                actual.runtime.industry_tile_dirty,
                expected.runtime.industry_tile_dirty
            );
            assert_eq!(actual_unloaded[0], !already_loaded);
            assert_eq!(actual_unloaded[3], !already_loaded);
        }
    }

    #[test]
    fn unloading_freight_into_station_triggers_new_cargo_cb140() {
        let (mut state, pos) =
            state_with_newgrf_rail_station(crate::STATION_ANIMATION_TRIGGER_NEW_CARGO);
        let source = TileCoord::new(0, 1);
        state.cargo_dist.distribution = crate::flow_stat::DistributionType::Asymmetric;
        let published = state.runtime.station_flows.clone();
        let mut train = crate::Vehicle::new(7, VehicleKind::Train, pos, pos);
        train
            .cargo_packets
            .push(crate::CargoPacket::new(CargoType::Coal, 1, source));
        train.sync_cargo_from_packets();
        train.last_pickup_station = Some(source);
        state.vehicles.push(train);

        let mut unloaded = vec![false];
        unload_vehicles(&mut state, 1, &[false], &mut unloaded);

        assert!(unloaded[0]);
        // Native UpdateLinkGraphStats changes statistics, never Demand/MCF.
        assert_eq!(state.runtime.station_flow_rebuilds, 0);
        assert_eq!(state.runtime.station_flows, published);
        assert_eq!(state.stations[0].cargo_stock.get(CargoType::Coal), 1);
        assert_eq!(map_frame(&state, pos), 1, "NewCargo ordinal llega a CB140");
        assert!(state.newgrf_animated_station_tiles.contains(&pos));
        assert!(
            !state
                .runtime
                .pending_sim_events
                .iter()
                .any(|event| matches!(
                    event,
                    crate::sim_events::SimEvent::VehicleLoadUnload {
                        vehicle_id: 7,
                        kind: VehicleKind::Train,
                        ..
                    }
                )),
            "una descarga sin pago de ruta ni transferencia visual no emite VSE_LOAD_UNLOAD"
        );
    }

    #[test]
    fn unloading_freight_with_route_payment_emits_vehicle_load_unload_event() {
        let source = TileCoord::new(1, 1);
        let station_pos = TileCoord::new(32, 1);
        let mut state = GameState::new(64, 4);
        state.stations.push(crate::Station::new_with_kind(
            station_pos,
            crate::StopKind::RailStation,
        ));

        let mut train = crate::Vehicle::new(9, VehicleKind::Train, station_pos, station_pos);
        train
            .cargo_packets
            .push(crate::CargoPacket::new(CargoType::Coal, 4, source).with_first_station(source));
        train.sync_cargo_from_packets();
        train.last_pickup_station = Some(source);
        state.vehicles.push(train);

        let mut unloaded = vec![false];
        unload_vehicles(&mut state, 1, &[false], &mut unloaded);

        assert!(unloaded[0]);
        assert!(state.stations[0].income > 0, "la ruta debe obtener un pago");
        assert!(
            state
                .runtime
                .pending_sim_events
                .iter()
                .any(|event| matches!(
                    event,
                    crate::sim_events::SimEvent::VehicleLoadUnload {
                        vehicle_id: 9,
                        kind: VehicleKind::Train,
                        ..
                    }
                )),
            "un pago de ruta no nulo emite VSE_LOAD_UNLOAD"
        );
    }

    #[test]
    fn loading_last_waiting_cargo_triggers_cargo_taken_cb140() {
        let (mut state, pos) =
            state_with_newgrf_rail_station(crate::STATION_ANIMATION_TRIGGER_CARGO_TAKEN);
        state.stations[0].add_waiting_cargo(CargoType::Coal, 1);
        let mut train = crate::Vehicle::new(8, VehicleKind::Train, pos, pos);
        train.cargo_type = Some(CargoType::Coal);
        state.vehicles.push(train);

        let mut loaded = false;
        assert!(try_load_from_station_waiting_cargo(
            &mut state,
            0,
            0,
            0,
            &mut loaded,
        ));

        assert!(loaded);
        assert_eq!(state.stations[0].cargo_stock.get(CargoType::Coal), 0);
        assert_eq!(
            map_frame(&state, pos),
            2,
            "CargoTaken sólo ocurre al vaciar el cargo"
        );
        assert!(state.newgrf_animated_station_tiles.contains(&pos));
    }

    #[test]
    fn road_stop_cargo_and_vehicle_load_triggers_reach_cb140() {
        let (mut state, pos) = state_with_newgrf_road_stop(
            crate::ROADSTOP_ANIMATION_TRIGGER_NEW_CARGO
                | crate::ROADSTOP_ANIMATION_TRIGGER_CARGO_TAKEN
                | crate::ROADSTOP_ANIMATION_TRIGGER_VEHICLE_LOADS,
        );

        trigger_station_cargo_animation(
            &mut state,
            pos,
            crate::StationAnimationTrigger::NewCargo,
            CargoType::Coal,
        );
        assert_eq!(state.stations[0].road_stop_animation_frame, 1);

        trigger_station_cargo_animation(
            &mut state,
            pos,
            crate::StationAnimationTrigger::CargoTaken,
            CargoType::Coal,
        );
        assert_eq!(state.stations[0].road_stop_animation_frame, 2);

        trigger_station_vehicle_load_animation(&mut state, pos, pos);
        assert_eq!(state.stations[0].road_stop_animation_frame, 5);
    }

    fn map_frame(state: &GameState, coord: TileCoord) -> u8 {
        state.map.get(coord).map_or(0, |tile| tile.m7)
    }
}
