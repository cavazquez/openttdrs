//! Humo/chispas de locomotoras (`EV_STEAM_SMOKE`, `EV_DIESEL_SMOKE`, `EV_ELECTRIC_SPARK`).
//!
//! En partida local cada tick decide emisiones, RNG y callbacks antes del siguiente
//! paso. Los pares de red conservan su ruta de actualización por AdvanceTicks.

use bevy::prelude::*;

use openttdrs_core::prelude::*;
use openttdrs_core::{
    EngineDef, Vehicle, VehicleAdvancedVisualEffectSpawn, VehicleVisualEffectKind,
    VehicleVisualEffectSpec, extrapolate_vehicle_pose, slope_dz_at_subtile,
    train_smoke_kind_for_engine, vehicle_subtile_at_with_map,
};

use crate::audio::{PlayWorldSfx, play_vehicle_event_sound_with_default};
use crate::bevy_app::{FixedUpdateSet, UpdateSet};
use crate::iso::{road_vehicle_tile_anchor, tile_slope_and_min_z, wang_hash};
use crate::render::effect_vehicle::{EffectSpriteSet, EffectVehicleFrames, apply_effect_frame};
use crate::render::viewport_sort::ParentSpriteBounds;
use crate::render::{
    MapDynamicVisual, MapVisualLayer, ViewportSortableParent, palette_animations_should_run,
    vehicles::vehicle_draw_anchor_from_pose, viewport_insertion_key, viewport_source_depth,
};
use crate::settings::ClientPreferences;
use crate::simulation::{
    SimClock, cargo_routing_ready, offline_simulation, simulation_step_allowed,
};
use crate::state::{ClientScreen, SimRunState, SimWorld};
use crate::ui::SimHudControls;

const MAX_TRAIN_SMOKE_EFFECTS: usize = 48;
const TRAIN_EFFECT_PARENT_ORDINAL_BASE: u8 = 0x80;
const TRAIN_EFFECT_SORT_SPRITE_ID_BASE: u32 = 0xFFFE_0010;
const TILE_SIZE_PX: i32 = 16;

pub(crate) struct TrainSmokePlugin;

impl Plugin for TrainSmokePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TrainSmokeSpawnClock>()
            .init_resource::<TrainSmokeSortSequence>()
            .add_systems(
                FixedUpdate,
                (spawn_train_smoke, animate_train_smoke)
                    .chain()
                    .after(FixedUpdateSet::Sim)
                    .before(FixedUpdateSet::Events)
                    .run_if(offline_simulation)
                    .run_if(in_state(ClientScreen::InGame).and_then(in_state(SimRunState::Running)))
                    .run_if(simulation_step_allowed)
                    .run_if(cargo_routing_ready)
                    .run_if(palette_animations_should_run),
            )
            .add_systems(
                Update,
                (spawn_train_smoke, animate_train_smoke)
                    .chain()
                    .in_set(UpdateSet::Visuals)
                    .run_if(not(offline_simulation))
                    .run_if(in_state(ClientScreen::InGame))
                    .run_if(palette_animations_should_run),
            );
    }
}

/// Evita volver a evaluar el mismo tick si Bevy dibuja varios frames entre ticks.
#[derive(Resource, Default)]
struct TrainSmokeSpawnClock {
    last_tick: Option<u64>,
}

/// Desempate estable para `EffectVehicle`s creados en el mismo pase visual.
/// El límite simultáneo de efectos es menor que los 128 ordinales disponibles,
/// por lo que el wrap no puede volver a empatar dos penachos vivos.
#[derive(Resource, Default)]
struct TrainSmokeSortSequence(u8);

#[derive(Component)]
pub(crate) struct TrainSmokeEffect {
    started_tick: u64,
    origin: TrainSmokeWorldPosition,
    set: TrainSmokeSet,
    sort_ordinal: u8,
}

/// Posición de mundo del `EffectVehicle` que OpenTTD crea con
/// `CreateEffectVehicleRel`. La traslación puede conservar fracciones de la
/// interpolación de render; el prisma del compositor se redondea al píxel de
/// mundo que usa el vehículo nativo.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TrainSmokeWorldPosition {
    x: f32,
    y: f32,
    z: f32,
    source_tile: TileCoord,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrainSmokeSet {
    Steam,
    Diesel,
    Electric,
    AircraftSmoke,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct EffectTickState {
    frame: usize,
    rise: u8,
}

fn sprite_set<'a>(frames: &'a EffectVehicleFrames, kind: TrainSmokeSet) -> EffectSpriteSet<'a> {
    match kind {
        TrainSmokeSet::Steam => frames.steam_set(),
        TrainSmokeSet::Diesel => frames.diesel_set(),
        TrainSmokeSet::Electric => frames.electric_set(),
        TrainSmokeSet::AircraftSmoke => frames.aircraft_smoke_set(),
    }
}

/// Estado de `SteamSmokeTick`, `DieselSmokeTick`, `ElectricSparkTick` y `SmokeTick`.
/// `None` equivale al `Delete()` del EffectVehicle de OpenTTD.
#[must_use]
fn effect_tick_state(kind: TrainSmokeSet, age_ticks: u64) -> Option<EffectTickState> {
    let mut frame = 0_usize;
    let mut rise = 0_u8;
    match kind {
        TrainSmokeSet::Steam => {
            let mut progress = 12_u8;
            for _ in 0..age_ticks.min(96) {
                progress = progress.wrapping_add(1);
                if progress & 7 == 0 {
                    rise = rise.saturating_add(1);
                }
                if progress & 0x0F == 4 {
                    frame += 1;
                    if frame >= 5 {
                        return None;
                    }
                }
            }
        }
        TrainSmokeSet::AircraftSmoke => {
            let mut progress = 12_u8;
            for _ in 0..age_ticks.min(96) {
                progress = progress.wrapping_add(1);
                if progress & 3 == 0 {
                    rise = rise.saturating_add(1);
                }
                if progress & 0x0F == 4 {
                    frame += 1;
                    if frame >= 5 {
                        return None;
                    }
                }
            }
        }
        TrainSmokeSet::Diesel => {
            let mut progress = 0_u8;
            for _ in 0..age_ticks.min(64) {
                progress = progress.wrapping_add(1);
                if progress.is_multiple_of(4) {
                    rise = rise.saturating_add(1);
                } else if progress % 8 == 1 {
                    frame += 1;
                    if frame >= 6 {
                        return None;
                    }
                }
            }
        }
        TrainSmokeSet::Electric => {
            let mut progress = 1_u8;
            for _ in 0..age_ticks.min(32) {
                if progress < 2 {
                    progress += 1;
                } else {
                    progress = 0;
                    frame += 1;
                    if frame >= 6 {
                        return None;
                    }
                }
            }
        }
    }
    Some(EffectTickState { frame, rise })
}

fn visual_random_word(
    random: &mut Option<&mut openttdrs_core::linkgraph_parity::Randomizer>,
    vehicle_id: u32,
    tick_counter: u8,
    salt: u32,
) -> u32 {
    match random.as_mut() {
        Some(random) => random.next(),
        None => wang_hash(vehicle_id, u32::from(tick_counter), salt),
    }
}

fn visual_random16(
    random: &mut Option<&mut openttdrs_core::linkgraph_parity::Randomizer>,
    vehicle_id: u32,
    tick_counter: u8,
    salt: u32,
) -> u16 {
    visual_random_word(random, vehicle_id, tick_counter, salt) as u16
}

fn chance16(random: u16, numerator: i32, denominator: u32) -> bool {
    if numerator <= 0 || denominator == 0 {
        return false;
    }
    let random_low = u64::from(random);
    let denominator = u64::from(denominator);
    ((random_low * denominator + denominator / 2) >> 16) < u64::try_from(numerator).unwrap_or(0)
}

fn train_is_stopping_at_station(map: &Map, vehicle: &Vehicle, max_speed: u16) -> bool {
    openttdrs_core::train_on_rail_platform(map, vehicle.pos)
        && vehicle.cur_speed >= max_speed
        && (vehicle.awaiting_load_window
            || vehicle.cargo_loading
            || vehicle.cargo_unloading
            || vehicle.current_order_ref().is_some_and(|order| {
                order.should_stop_at_station(vehicle.last_station_visited, vehicle.pos)
            }))
}

/// Snapshot de las condiciones que `Vehicle::ShowVisualEffect` lee de la
/// cabeza del consist. OpenTTD decide una sola vez si el consist puede emitir
/// y usa la velocidad/potencia/peso de la cabeza al evaluar cada unidad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct VisualEffectHeadState {
    kind: VehicleKind,
    running: bool,
    crashed: bool,
    cur_speed: u16,
    max_speed: u16,
    cached_power_hp: u32,
    cached_weight_t: u16,
    train_flags: u16,
    stopping_at_station: bool,
}

impl VisualEffectHeadState {
    #[must_use]
    fn from_vehicle(map: &Map, vehicle: &Vehicle, engine: &EngineDef) -> Self {
        let max_speed = if vehicle.cached_max_speed == 0 || vehicle.cached_max_speed == u16::MAX {
            engine.max_speed.max(1)
        } else {
            vehicle.cached_max_speed.max(1)
        };
        Self {
            kind: vehicle.kind,
            running: vehicle.running,
            crashed: vehicle.crashed,
            cur_speed: vehicle.cur_speed,
            max_speed,
            cached_power_hp: vehicle.cached_power_hp.max(engine.power_hp),
            cached_weight_t: vehicle.cached_weight_t.max(engine.weight_t),
            train_flags: vehicle.train_flags,
            stopping_at_station: vehicle.kind == VehicleKind::Train
                && train_is_stopping_at_station(map, vehicle, max_speed),
        }
    }

    #[must_use]
    fn allows_visual_effect(self, smoke_amount: u8) -> bool {
        if smoke_amount == 0 || !self.running || self.crashed || self.cur_speed < 2 {
            return false;
        }
        self.kind != VehicleKind::Train || (self.train_flags & 1 == 0 && !self.stopping_at_station)
    }
}

/// Replica el filtro `HasPowerOnRail` de `Vehicle::ShowVisualEffect`.
///
/// La compatibilidad de una locomotora eléctrica con una vía normal no
/// implica que tenga tracción allí: los efectos se suprimen cuando el
/// railtype actual no pertenece a la máscara alimentada por el motor. La
/// máscara puede venir de `RailTypeRuntimeProps` cuando un NewGRF redefine
/// `powered_railtypes`; las demás clases de vehículo no pasan por este filtro
/// nativo.
#[must_use]
fn vehicle_has_power_on_current_rail(
    map: &Map,
    vehicle: &Vehicle,
    engine: &EngineDef,
    rail_type_props: &[openttdrs_core::RailTypeRuntimeProps; 4],
) -> bool {
    if vehicle.kind != VehicleKind::Train {
        return true;
    }
    let Some(tile) = map.get(vehicle.pos) else {
        return true;
    };
    let rail_type = openttdrs_core::rail_type_from_tile(tile);
    let required = engine.required_rail_type.map_or_else(
        || openttdrs_core::required_rail_type_for_engine(engine.id),
        openttdrs_core::RailType::from_u8,
    );
    openttdrs_core::railtypes_mask_contains(
        openttdrs_core::powered_railtypes_mask_with_props(required, rail_type_props),
        rail_type,
    )
}

/// Port de las reglas de `Vehicle::ShowVisualEffect` para trenes.
#[must_use]
#[cfg(test)]
fn train_smoke_to_emit(
    map: &Map,
    vehicle: &mut Vehicle,
    tick_counter: u8,
    smoke_amount: u8,
) -> Option<TrainSmokeSet> {
    vehicle.newgrf_tick_counter = tick_counter;
    let engine = vehicle.effective_engine();
    train_smoke_to_emit_with_engine(map, vehicle, engine, smoke_amount)
}

/// Igual que `train_smoke_to_emit`, pero usando el catálogo de motores de la
/// partida para resolver callbacks de vehículos NewGRF.
#[cfg(test)]
fn train_smoke_to_emit_with_engine(
    map: &Map,
    vehicle: &mut Vehicle,
    engine: &EngineDef,
    smoke_amount: u8,
) -> Option<TrainSmokeSet> {
    let head = VisualEffectHeadState::from_vehicle(map, vehicle, engine);
    let rail_type_props = openttdrs_core::RailTypeRuntimeProps::defaults();
    let mut random = None;
    train_smoke_to_emit_with_engine_and_random(
        map,
        vehicle,
        engine,
        head,
        smoke_amount,
        &rail_type_props,
        &mut random,
    )
}

/// Igual que [`train_smoke_to_emit_with_engine`], pero consumiendo el stream
/// global cuando el caller está dentro del tick visual autoritativo.
#[cfg(test)]
fn train_smoke_to_emit_with_engine_and_random(
    map: &Map,
    vehicle: &mut Vehicle,
    engine: &EngineDef,
    head: VisualEffectHeadState,
    smoke_amount: u8,
    rail_type_props: &[openttdrs_core::RailTypeRuntimeProps; 4],
    random: &mut Option<&mut openttdrs_core::linkgraph_parity::Randomizer>,
) -> Option<TrainSmokeSet> {
    let visual_spec = openttdrs_core::vehicle_visual_effect_spec(engine, vehicle);
    train_smoke_to_emit_with_engine_and_random_with_spec(
        map,
        vehicle,
        engine,
        visual_spec,
        head,
        smoke_amount,
        rail_type_props,
        random,
    )
}

/// Variante del emisor que recibe CB10 ya evaluado con el scope real del
/// vehículo. Evita volver a ejecutar el callback con el contexto reducido.
#[allow(clippy::too_many_arguments)]
fn train_smoke_to_emit_with_engine_and_random_with_spec(
    map: &Map,
    vehicle: &mut Vehicle,
    engine: &EngineDef,
    visual_spec: VehicleVisualEffectSpec,
    head: VisualEffectHeadState,
    smoke_amount: u8,
    rail_type_props: &[openttdrs_core::RailTypeRuntimeProps; 4],
    random: &mut Option<&mut openttdrs_core::linkgraph_parity::Randomizer>,
) -> Option<TrainSmokeSet> {
    let amount = smoke_amount.min(2);
    if vehicle.kind != VehicleKind::Train
        || !head.allows_visual_effect(amount)
        || !vehicle_has_power_on_current_rail(map, vehicle, engine, rail_type_props)
        // The departure gate resets as soon as the train reaches open
        // track. A cleared gate only has meaning on a depot tile.
        || openttdrs_core::vehicle_is_in_depot(map, vehicle)
        || openttdrs_core::vehicle_hidden_from_view(map, vehicle, vehicle.pos, vehicle.progress)
    {
        return None;
    }

    let max_speed = head.max_speed;
    let speed = head.cur_speed.min(max_speed);
    let smoke_kind = match visual_spec.kind {
        VehicleVisualEffectKind::Disabled => return None,
        VehicleVisualEffectKind::Steam => openttdrs_core::TrainSmokeKind::Steam,
        VehicleVisualEffectKind::Diesel => openttdrs_core::TrainSmokeKind::Diesel,
        VehicleVisualEffectKind::Electric => openttdrs_core::TrainSmokeKind::Electric,
        VehicleVisualEffectKind::Default if engine.is_train_engine() => {
            train_smoke_kind_for_engine(engine)
        }
        // OpenTTD disables the default effect for wagons; only an explicit
        // CB10 result may opt a wagon into a standard effect.
        VehicleVisualEffectKind::Default => return None,
    };
    let tick_counter = vehicle.newgrf_tick_counter;
    match smoke_kind {
        openttdrs_core::TrainSmokeKind::Steam => {
            let bits = u32::from((4_u8 >> amount) + (speed.saturating_mul(3) / max_speed) as u8);
            let mask = (1_u64 << bits.min(63)).saturating_sub(1);
            (u64::from(tick_counter) & mask == 0).then_some(TrainSmokeSet::Steam)
        }
        openttdrs_core::TrainSmokeKind::Diesel => {
            let power = head.cached_power_hp;
            let weight = head.cached_weight_t;
            let power_shift = (power >> 10).min(31);
            let weight_shift = (u32::from(weight) >> 9).min(31);
            let power_weight_effect =
                (32_u32 >> power_shift) as i32 - (32_u32 >> weight_shift) as i32;
            let speed_limit = max_speed >> (2_u8 >> amount);
            let numerator = 64 - i32::from(speed) * 32 / i32::from(max_speed) + power_weight_effect;
            (speed < speed_limit
                && chance16(
                    visual_random16(random, vehicle.id, tick_counter, 0xD1E5_E100),
                    numerator,
                    512_u32 >> amount,
                ))
            .then_some(TrainSmokeSet::Diesel)
        }
        openttdrs_core::TrainSmokeKind::Electric => {
            let numerator = 6 - i32::from(speed) * 4 / i32::from(max_speed);
            (tick_counter & 3 == 0
                && chance16(
                    visual_random16(random, vehicle.id, tick_counter, 0xE1EC_7A1C),
                    numerator,
                    360_u32 >> amount,
                ))
            .then_some(TrainSmokeSet::Electric)
        }
    }
}

fn advanced_effect_set(effect_type: u8) -> Option<TrainSmokeSet> {
    match effect_type {
        0xF1 => Some(TrainSmokeSet::Steam),
        0xF2 => Some(TrainSmokeSet::Diesel),
        0xF3 => Some(TrainSmokeSet::Electric),
        0xFA => Some(TrainSmokeSet::AircraftSmoke),
        _ => None,
    }
}

/// Proyecta `SpawnAdvancedVisualEffect`: rotación signed de 8 bits y centro
/// dependiente del tipo de vehículo y del bit 13 del callback.
#[must_use]
fn advanced_effect_world_offset(
    vehicle: &Vehicle,
    spawn: VehicleAdvancedVisualEffectSpawn,
    auto_center: bool,
    auto_rotate: bool,
) -> IVec3 {
    let mut x = i32::from(spawn.x);
    let mut y = i32::from(spawn.y);
    let direction = if vehicle.kind == VehicleKind::Train && vehicle.train_flags & (1 << 4) != 0 {
        vehicle.direction.wrapping_add(4) & 7
    } else {
        vehicle.direction & 7
    };
    if auto_rotate {
        const SMOKE_POS: [i32; 8] = [1, 1, 1, 0, -1, -1, -1, 0];
        let longitudinal = usize::from(direction);
        let transverse = (longitudinal + 2) & 7;
        let local_x = x;
        let local_y = y;
        // Upstream asigna el resultado a int8_t antes de sumar el centro.
        x = i32::from((SMOKE_POS[longitudinal] * local_x + SMOKE_POS[transverse] * local_y) as i8);
        y = i32::from((SMOKE_POS[transverse] * local_x - SMOKE_POS[longitudinal] * local_y) as i8);
    }
    {
        // OpenTTD centra los efectos de carretera respecto del frente de la
        // unidad y los de tren respecto de la posición de su sprite. Barcos y
        // aeronaves ya reciben una posición centrada de `CreateEffectVehicle`.
        // El centro se suma después de rotar el registro, como en
        // `SpawnAdvancedVisualEffect` upstream.
        let length_delta = i32::from(openttdrs_core::train_consist::VEHICLE_LENGTH)
            - i32::from(vehicle.unit_length.max(1));
        let longitudinal = match vehicle.kind {
            VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram if auto_center => {
                -length_delta / 2
            }
            VehicleKind::Train if !auto_center => length_delta / 2,
            _ => 0,
        };
        const SMOKE_POS: [i32; 8] = [1, 1, 1, 0, -1, -1, -1, 0];
        let transverse = (usize::from(direction) + 2) & 7;
        x += SMOKE_POS[usize::from(direction)] * longitudinal;
        y += SMOKE_POS[transverse] * longitudinal;
    }
    IVec3::new(x, y, i32::from(spawn.z))
}

/// Convierte un offset relativo de `CreateEffectVehicleRel` a pantalla. Se
/// conserva para las comprobaciones de CB160; el spawn real usa las mismas
/// coordenadas de mundo para construir el prisma sortable.
#[must_use]
#[cfg(test)]
fn vehicle_effect_overlay_offset(offset: IVec3) -> Vec3 {
    let screen = road_vehicle_tile_anchor(0, 0, offset.x as f32, offset.y as f32, offset.z as f32);
    Vec3::new(screen.x, screen.y, 0.0)
}

#[must_use]
#[cfg(test)]
fn advanced_effect_offset(
    vehicle: &Vehicle,
    spawn: VehicleAdvancedVisualEffectSpawn,
    auto_center: bool,
    auto_rotate: bool,
) -> Vec3 {
    vehicle_effect_overlay_offset(advanced_effect_world_offset(
        vehicle,
        spawn,
        auto_center,
        auto_rotate,
    ))
}

/// Replica la decisión de `Vehicle::ShowVisualEffect` que precede a CB160.
/// El callback avanzado no debe ejecutarse para un vehículo detenido, oculto,
/// dentro de un depósito/túnel o cubierto por un puente.
#[must_use]
#[cfg(test)]
fn advanced_effect_should_emit(
    map: &Map,
    vehicle: &Vehicle,
    engine: &EngineDef,
    kind: VehicleVisualEffectKind,
    smoke_amount: u8,
) -> bool {
    let head = VisualEffectHeadState::from_vehicle(map, vehicle, engine);
    let rail_type_props = openttdrs_core::RailTypeRuntimeProps::defaults();
    let mut random = None;
    advanced_effect_should_emit_with_random(
        map,
        vehicle,
        engine,
        head,
        kind,
        smoke_amount,
        &rail_type_props,
        &mut random,
    )
}

/// Igual que `advanced_effect_should_emit`, usando `_random` para las
/// comprobaciones `Chance16` del tick visual real.
#[allow(clippy::too_many_arguments)]
fn advanced_effect_should_emit_with_random(
    map: &Map,
    vehicle: &Vehicle,
    engine: &EngineDef,
    head: VisualEffectHeadState,
    kind: VehicleVisualEffectKind,
    smoke_amount: u8,
    rail_type_props: &[openttdrs_core::RailTypeRuntimeProps; 4],
    random: &mut Option<&mut openttdrs_core::linkgraph_parity::Randomizer>,
) -> bool {
    let amount = smoke_amount.min(2);
    if !head.allows_visual_effect(amount)
        || !vehicle_has_power_on_current_rail(map, vehicle, engine, rail_type_props)
        || openttdrs_core::vehicle_hidden_from_view(map, vehicle, vehicle.pos, vehicle.progress)
        || openttdrs_core::vehicle_in_depot(map, vehicle.pos)
        || map
            .get_kind(vehicle.pos)
            .is_some_and(|tile| matches!(tile, TileKind::RailTunnel | TileKind::RoadTunnel))
        || map
            .get(vehicle.pos)
            .is_some_and(|tile| openttdrs_core::bridge_above_axis_from_mapt(tile.mapt).is_some())
    {
        return false;
    }
    let max_speed = head.max_speed;
    let speed = head.cur_speed.min(max_speed);
    let tick_counter = vehicle.newgrf_tick_counter;
    match kind {
        VehicleVisualEffectKind::Steam => {
            let bits = u32::from((4_u8 >> amount) + (speed.saturating_mul(3) / max_speed) as u8);
            u64::from(tick_counter) & (1_u64 << bits.min(63)).saturating_sub(1) == 0
        }
        VehicleVisualEffectKind::Diesel => {
            let power_weight_effect = if head.kind == VehicleKind::Train {
                let power_shift = (head.cached_power_hp >> 10).min(31);
                let weight_shift = (u32::from(head.cached_weight_t) >> 9).min(31);
                (32_u32 >> power_shift) as i32 - (32_u32 >> weight_shift) as i32
            } else {
                0
            };
            let speed_limit = max_speed >> (2_u8 >> amount);
            let numerator = 64 - i32::from(speed) * 32 / i32::from(max_speed) + power_weight_effect;
            speed < speed_limit
                && chance16(
                    visual_random16(random, vehicle.id, tick_counter, 0xD1E5_E100),
                    numerator,
                    512_u32 >> amount,
                )
        }
        VehicleVisualEffectKind::Electric => {
            let numerator = 6 - i32::from(speed) * 4 / i32::from(max_speed);
            tick_counter & 3 == 0
                && chance16(
                    visual_random16(random, vehicle.id, tick_counter, 0xE1EC_7A1C),
                    numerator,
                    360_u32 >> amount,
                )
        }
        VehicleVisualEffectKind::Default | VehicleVisualEffectKind::Disabled => false,
    }
}

/// Offset de `CreateEffectVehicleRel` para el modelo vanilla de CB10.
/// `offset=8` es el centro de una unidad estándar; OpenTTD corrige las
/// unidades ferroviarias acortadas y respeta la inversión visual de trenes.
#[must_use]
fn standard_effect_world_offset(vehicle: &Vehicle, offset: u8) -> IVec3 {
    let direction = if vehicle.kind == VehicleKind::Train && vehicle.train_flags & (1 << 4) != 0 {
        vehicle.direction.wrapping_add(4) & 7
    } else {
        vehicle.direction & 7
    };
    let mut longitudinal =
        i32::from(offset) - i32::from(openttdrs_core::train_consist::VEHICLE_LENGTH);
    if vehicle.kind == VehicleKind::Train {
        longitudinal += (i32::from(openttdrs_core::train_consist::VEHICLE_LENGTH)
            - i32::from(vehicle.unit_length.max(1)))
            / 2;
    }
    const SMOKE_POS: [i32; 8] = [1, 1, 1, 0, -1, -1, -1, 0];
    let transverse = (usize::from(direction) + 2) & 7;
    IVec3::new(
        SMOKE_POS[usize::from(direction)] * longitudinal,
        SMOKE_POS[transverse] * longitudinal,
        10,
    )
}

#[must_use]
#[cfg(test)]
fn standard_effect_offset(vehicle: &Vehicle, offset: u8) -> Vec3 {
    vehicle_effect_overlay_offset(standard_effect_world_offset(vehicle, offset))
}

/// Tesela segura que referencia un `EffectVehicle` aun si CB160 lo desplazó
/// fuera del borde del mapa. OpenTTD conserva las coordenadas del efecto, pero
/// sus consultas de mapa se limitan al borde más próximo.
fn train_smoke_source_tile(map: &Map, x: f32, y: f32) -> TileCoord {
    let (width, height) = map.dimensions();
    let max_x = i32::try_from(width.saturating_sub(1))
        .unwrap_or(i32::MAX)
        .saturating_mul(TILE_SIZE_PX);
    let max_y = i32::try_from(height.saturating_sub(1))
        .unwrap_or(i32::MAX)
        .saturating_mul(TILE_SIZE_PX);
    let x = x.round() as i32;
    let y = y.round() as i32;
    TileCoord::new(
        x.clamp(0, max_x).div_euclid(TILE_SIZE_PX),
        y.clamp(0, max_y).div_euclid(TILE_SIZE_PX),
    )
}

/// Convierte la ancla de dibujo de un vehículo al punto de mundo que usa
/// `CreateEffectVehicleRel`. Resolver a partir de la proyección conserva el
/// cruce continuo de rampas de puentes que ya modela
/// `vehicle_draw_anchor_from_pose`, a la vez que recupera una caja de mundo
/// para el compositor global.
fn train_smoke_world_position(
    vehicle: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
    offset: IVec3,
) -> TrainSmokeWorldPosition {
    let (anchor, base_z, tx, ty) = vehicle_draw_anchor_from_pose(vehicle, map, pose);
    let (sub_x, sub_y) = vehicle_subtile_at_with_map(vehicle, pose, Some(map));
    let (tileh, _) = tile_slope_and_min_z(
        map,
        u32::try_from(tx).unwrap_or(0),
        u32::try_from(ty).unwrap_or(0),
    );
    let height_px = f32::from(openttdrs_core::TILE_PIXEL_HEIGHT);
    let terrain_z = f32::from(base_z) * height_px + slope_dz_at_subtile(sub_x, sub_y, tileh);
    // `road_vehicle_tile_anchor(0, 0, x, y, z)` cumple:
    //   screen.x = 2 · (y - x), screen.y = -(x + y - z).
    // La ancla histórica ya incluye la pendiente; el desplazamiento por
    // `base_z` lo aplicaba `effect_overlay_pos`. Invertir esa proyección
    // mantiene exactamente el mismo X/Y visual y también en los puentes.
    let projected_y = anchor.y + f32::from(base_z) * height_px;
    let world_sum = terrain_z - projected_y;
    let world_delta = anchor.x * 0.5;
    let x = (world_sum - world_delta) * 0.5 + offset.x as f32;
    let y = (world_sum + world_delta) * 0.5 + offset.y as f32;
    let aircraft_altitude = if vehicle.kind == VehicleKind::Aircraft {
        f32::from(vehicle.altitude) * height_px
    } else {
        0.0
    };
    TrainSmokeWorldPosition {
        x,
        y,
        z: terrain_z + aircraft_altitude + offset.z as f32,
        source_tile: train_smoke_source_tile(map, x, y),
    }
}

fn train_smoke_source_depth(position: TrainSmokeWorldPosition, map_width: u32) -> f32 {
    let diagonal_depth = (position.source_tile.x + position.source_tile.y) as f32 * 0.01;
    let height_depth = position.z / f32::from(openttdrs_core::TILE_PIXEL_HEIGHT) * 0.0001;
    viewport_source_depth(
        diagonal_depth + height_depth + 0.001,
        u32::try_from(position.source_tile.x).unwrap_or(0),
        map_width,
    )
}

fn train_smoke_sort_sprite_id(set: TrainSmokeSet) -> u32 {
    TRAIN_EFFECT_SORT_SPRITE_ID_BASE
        + match set {
            TrainSmokeSet::Steam => 0,
            TrainSmokeSet::Diesel => 1,
            TrainSmokeSet::Electric => 2,
            TrainSmokeSet::AircraftSmoke => 3,
        }
}

/// `EffectVehicle::UpdateDeltaXY` fija `{ {}, {1, 1, 1}, {} }`; la caja
/// inclusiva del compositor es por tanto exactamente un píxel cúbico.
fn train_smoke_parent(
    position: TrainSmokeWorldPosition,
    set: TrainSmokeSet,
    sort_ordinal: u8,
    map_width: u32,
) -> ViewportSortableParent {
    let x = position.x.round() as i32;
    let y = position.y.round() as i32;
    let z = position.z.round() as i32;
    let source_x = u32::try_from(position.source_tile.x).unwrap_or(0);
    let source_y = u32::try_from(position.source_tile.y).unwrap_or(0);
    ViewportSortableParent {
        sprite_id: train_smoke_sort_sprite_id(set),
        bounds: ParentSpriteBounds::new(x, y, z, x, y, z),
        insertion_key: viewport_insertion_key(
            source_x,
            source_y,
            TRAIN_EFFECT_PARENT_ORDINAL_BASE | (sort_ordinal & 0x7F),
        ),
        source_depth: train_smoke_source_depth(position, map_width),
    }
}

fn train_smoke_translation(
    position: TrainSmokeWorldPosition,
    frame: usize,
    set: &EffectSpriteSet<'_>,
    source_depth: f32,
) -> Vec3 {
    let idx = frame.min(set.meta.len().saturating_sub(1));
    let (w, h, xrel, yrel) = set.meta[idx];
    let anchor = road_vehicle_tile_anchor(0, 0, position.x, position.y, position.z);
    Vec3::new(
        anchor.x + xrel + w * 0.5,
        anchor.y - (yrel + h * 0.5),
        source_depth,
    )
}

/// El sorter escribe la Z efectiva del parent. La animación puede cambiar
/// sprite y altura física, pero no debe restaurar la profundidad fuente en un
/// frame estable.
fn set_train_smoke_translation_if_changed(
    transform: &mut Mut<Transform>,
    source_translation: Vec3,
    preserves_sorted_depth: bool,
) {
    let translation = if preserves_sorted_depth {
        Vec3::new(
            source_translation.x,
            source_translation.y,
            transform.translation.z,
        )
    } else {
        source_translation
    };
    if transform.translation != translation {
        transform.translation = translation;
    }
}

fn spawn_train_smoke_effect(
    commands: &mut Commands,
    frames: &EffectVehicleFrames,
    tick: u64,
    set: TrainSmokeSet,
    origin: TrainSmokeWorldPosition,
    sort_ordinal: u8,
    map_width: u32,
) -> bool {
    let effect_set = sprite_set(frames, set);
    let Some(atlas) = effect_set.frames.first() else {
        return false;
    };
    let parent = train_smoke_parent(origin, set, sort_ordinal, map_width);
    let sprite = atlas.sprite();
    commands.spawn((
        MapVisualLayer,
        MapDynamicVisual,
        TrainSmokeEffect {
            started_tick: tick,
            origin,
            set,
            sort_ordinal,
        },
        sprite,
        Transform::from_translation(train_smoke_translation(
            origin,
            0,
            &effect_set,
            parent.source_depth,
        )),
        Visibility::Visible,
        parent,
    ));
    true
}

/// Ordena las unidades como `Vehicle::ShowVisualEffect`: cabeza primaria y
/// luego `Next()` hasta la cola. Los ids que no pertenecen a una cadena sana
/// se conservan al final para que un save parcialmente corrupto no pierda sus
/// efectos visuales.
fn visual_effect_vehicle_slots(
    vehicles: &[Vehicle],
    fleet: &openttdrs_core::FleetIndex,
) -> Vec<usize> {
    let mut slots = Vec::with_capacity(vehicles.len());
    let mut seen = vec![false; vehicles.len()];
    for vehicle in vehicles.iter().filter(|vehicle| vehicle.is_consist_head()) {
        for &unit_id in fleet.consist(vehicle.id) {
            let Some(slot) = fleet.slot(unit_id) else {
                continue;
            };
            if !seen[slot] {
                seen[slot] = true;
                slots.push(slot);
            }
        }
    }
    for (slot, seen) in seen.into_iter().enumerate() {
        if !seen {
            slots.push(slot);
        }
    }
    slots
}

/// Calcula una vez por unidad la cabeza de consist que gobierna sus filtros y
/// fórmulas. El snapshot se construye antes del préstamo mutable del loop de
/// spawn para poder leer la cabeza y escribir el efecto de cualquier follower.
fn visual_effect_head_states(
    map: &Map,
    vehicles: &[Vehicle],
    fleet: &openttdrs_core::FleetIndex,
    engine_catalog: &[EngineDef],
) -> Vec<VisualEffectHeadState> {
    vehicles
        .iter()
        .enumerate()
        .map(|(slot, vehicle)| {
            let head_slot = fleet
                .head_id(vehicle.id)
                .and_then(|head_id| fleet.slot(head_id))
                .unwrap_or(slot);
            let head = vehicles.get(head_slot).unwrap_or(vehicle);
            let engine_id = head
                .engine_id
                .unwrap_or_else(|| openttdrs_core::default_engine_id(head.kind));
            let engine = openttdrs_core::engine_in_catalog(engine_catalog, engine_id)
                .or_else(|| openttdrs_core::engine_by_id(engine_id))
                .unwrap_or_else(|| head.effective_engine());
            VisualEffectHeadState::from_vehicle(map, head, engine)
        })
        .collect()
}

/// Contexto Action2 compartido por CB10/CB160 en el renderer autoritativo.
///
/// Los callbacks visuales de `OpenTTD` se evalúan sobre el vehículo real, pero
/// con el scope completo de vehículo: consist, carga, badges, parámetros del
/// GRF y estado de la unidad. El helper antiguo sólo podía reconstruir los
/// registros persistentes y los random bits, por lo que una cadena que leyera
/// variables como `0x40`, `0x47` o `0xB4` podía elegir otro efecto.
/// Cuando ningún callback visual puede ejecutarse, conservar esa vista reducida
/// evita preparar variables relativas y badges que no se consultarán.
fn vehicle_visual_effect_context(
    state: &openttdrs_core::GameState,
    fleet: &openttdrs_core::FleetIndex,
    vehicle_id: u32,
    engine: &EngineDef,
) -> openttdrs_core::Action2EvalCtx {
    let Some(vehicle) = fleet
        .lookup_slot(&state.vehicles, vehicle_id)
        .and_then(|slot| state.vehicles.get(slot))
    else {
        return openttdrs_core::Action2EvalCtx::default();
    };
    let has_runtime = engine.newgrf_grfid != 0 && engine.newgrf_runtime.is_some();
    let has_cb10 = engine.vehicle_callback_mask & 1 != 0;
    // CB160 does not require the CB10 mask. Action0 can enable it directly;
    // the default sentinel has bit 6 set but never selects advanced effects.
    let has_advanced_effect = engine.visual_effect
        != openttdrs_core::engine::VEHICLE_VISUAL_EFFECT_DEFAULT
        && engine.visual_effect & (1 << 6) != 0;
    if !has_runtime || (!has_cb10 && !has_advanced_effect) {
        return openttdrs_core::action2_eval_ctx_from_vehicle(vehicle);
    }
    full_vehicle_visual_effect_context(state, vehicle, engine)
}

fn full_vehicle_visual_effect_context(
    state: &openttdrs_core::GameState,
    vehicle: &Vehicle,
    engine: &EngineDef,
) -> openttdrs_core::Action2EvalCtx {
    let primary = crate::render::vehicles::vehicle_livery_colour_for_state(state, vehicle);
    let mut ctx = openttdrs_core::action2_eval_ctx_for_unit_indexed(
        &state.vehicles,
        &state.runtime.fleet_index,
        vehicle.id,
        state.tick,
        &state.engine_catalog,
        primary.as_u8(),
    );
    openttdrs_core::enrich_vehicle_track_badge_vars(
        &mut ctx,
        &state.vehicles,
        vehicle.id,
        &state.map,
        &state.engine_catalog,
        &state.runtime.rail_type_badges,
        &state.road_type_catalog,
    );
    ctx.set_grf_params(openttdrs_core::stack_params_for_grfid(
        &state.newgrf_stack,
        engine.newgrf_grfid,
    ));
    ctx
}

#[allow(clippy::too_many_arguments)]
fn spawn_train_smoke(
    mut sim: ResMut<SimWorld>,
    sim_clock: Res<SimClock>,
    net: Option<Res<crate::network::NetworkRuntime>>,
    prefs: Res<ClientPreferences>,
    hud: Res<SimHudControls>,
    frames: Res<EffectVehicleFrames>,
    mut spawn_clock: ResMut<TrainSmokeSpawnClock>,
    mut sort_sequence: ResMut<TrainSmokeSortSequence>,
    mut commands: Commands,
    existing: Query<(), With<TrainSmokeEffect>>,
    mut sfx: MessageWriter<PlayWorldSfx>,
) {
    if !frames.is_loaded() {
        return;
    }
    let tick = sim.state.tick.get();
    if spawn_clock.last_tick == Some(tick) {
        return;
    }
    spawn_clock.last_tick = Some(tick);
    // No usar la interpolación del cuadro anterior como origen del tick fijo.
    let tick_alpha = if offline_simulation(net) {
        0.0
    } else {
        sim_clock.tick_alpha
    };

    let _measurement = crate::performance::measure(crate::performance::Phase::Effects);

    let mut active_count = existing.iter().count();
    let state = &mut sim.state;
    let map = &state.map;
    let map_width = map.dimensions().0;
    let engine_catalog = &state.engine_catalog;
    let rail_type_props = &state.runtime.rail_type_props;
    let mut fleet = openttdrs_core::FleetIndex::default();
    fleet.rebuild(&state.vehicles);
    let visual_slots = visual_effect_vehicle_slots(&state.vehicles, &fleet);
    let head_states = visual_effect_head_states(map, &state.vehicles, &fleet, engine_catalog);
    let mut visual_sound_events = Vec::new();
    for slot in visual_slots {
        let head = head_states[slot];
        if !head.allows_visual_effect(prefs.smoke_amount) {
            continue;
        }
        let vehicle_id = state.vehicles[slot].id;
        let engine_id = state.vehicles[slot]
            .engine_id
            .unwrap_or_else(|| openttdrs_core::default_engine_id(state.vehicles[slot].kind));
        let Some(engine) = openttdrs_core::engine_in_catalog(engine_catalog, engine_id)
            .or_else(|| openttdrs_core::engine_by_id(engine_id))
        else {
            continue;
        };
        let mut visual_ctx = vehicle_visual_effect_context(state, &fleet, vehicle_id, engine);
        let vehicle = &mut state.vehicles[slot];
        let visual_spec =
            openttdrs_core::vehicle_visual_effect_spec_with_ctx(engine, &mut visual_ctx);
        openttdrs_core::writeback_vehicle_persistent_registers(vehicle, &visual_ctx);
        let mut random = Some(&mut state.random);
        if visual_spec.advanced {
            // Un modelo avanzado todavía puede resolver a `Disabled` (por
            // ejemplo, un valor reservado del GRF). En ese caso OpenTTD no
            // invoca CB160: el vehículo queda sin efecto visual.
            if matches!(visual_spec.kind, VehicleVisualEffectKind::Disabled) {
                continue;
            }
            if !advanced_effect_should_emit_with_random(
                map,
                vehicle,
                engine,
                head,
                visual_spec.kind,
                prefs.smoke_amount,
                rail_type_props,
                &mut random,
            ) {
                continue;
            }
            // `ShowVisualEffect` no emite el modelo vanilla cuando el bit 6
            // pide el callback avanzado: si el callback falla, el resultado
            // correcto es no crear efectos, no degradar a humo estándar.
            let random_word = visual_random_word(
                &mut random,
                vehicle.id,
                vehicle.newgrf_tick_counter,
                0x1600_0000,
            );
            let advanced = openttdrs_core::resolve_vehicle_spawn_visual_effect_callback_with_ctx(
                engine,
                &mut visual_ctx,
                random_word,
            );
            openttdrs_core::writeback_vehicle_persistent_registers(vehicle, &visual_ctx);
            let Some(advanced) = advanced else {
                continue;
            };
            let pose = extrapolate_vehicle_pose(vehicle, tick_alpha);
            let mut emitted = false;
            for spawn in advanced.spawns.iter().take(usize::from(advanced.count)) {
                let Some(set_kind) = advanced_effect_set(spawn.effect_type) else {
                    continue;
                };
                if active_count >= MAX_TRAIN_SMOKE_EFFECTS {
                    break;
                }
                let offset = advanced_effect_world_offset(
                    vehicle,
                    *spawn,
                    advanced.auto_center,
                    advanced.auto_rotate,
                );
                let origin = train_smoke_world_position(vehicle, map, pose, offset);
                let sort_ordinal = sort_sequence.0;
                if spawn_train_smoke_effect(
                    &mut commands,
                    &frames,
                    tick,
                    set_kind,
                    origin,
                    sort_ordinal,
                    map_width,
                ) {
                    sort_sequence.0 = sort_sequence.0.wrapping_add(1);
                    emitted = true;
                    active_count += 1;
                }
            }
            if emitted && hud.sound_vehicle && vehicle.is_consist_head() {
                visual_sound_events.push((vehicle.id, vehicle.pos));
            }
            continue;
        }
        let set_kind = if vehicle.kind == VehicleKind::Train {
            train_smoke_to_emit_with_engine_and_random_with_spec(
                map,
                vehicle,
                engine,
                visual_spec,
                head,
                prefs.smoke_amount,
                rail_type_props,
                &mut random,
            )
        } else if matches!(
            visual_spec.kind,
            VehicleVisualEffectKind::Steam
                | VehicleVisualEffectKind::Diesel
                | VehicleVisualEffectKind::Electric
        ) && advanced_effect_should_emit_with_random(
            map,
            vehicle,
            engine,
            head,
            visual_spec.kind,
            prefs.smoke_amount,
            rail_type_props,
            &mut random,
        ) {
            Some(match visual_spec.kind {
                VehicleVisualEffectKind::Steam => TrainSmokeSet::Steam,
                VehicleVisualEffectKind::Diesel => TrainSmokeSet::Diesel,
                VehicleVisualEffectKind::Electric => TrainSmokeSet::Electric,
                VehicleVisualEffectKind::Default | VehicleVisualEffectKind::Disabled => {
                    unreachable!("standard model was checked above")
                }
            })
        } else {
            None
        };
        let Some(set_kind) = set_kind else {
            continue;
        };
        // Native allocation can fail after the emission decision. Continue
        // evaluating later units so the visual cap does not skip RNG draws.
        if active_count >= MAX_TRAIN_SMOKE_EFFECTS {
            continue;
        }
        let pose = extrapolate_vehicle_pose(vehicle, tick_alpha);
        let origin = train_smoke_world_position(
            vehicle,
            map,
            pose,
            standard_effect_world_offset(vehicle, visual_spec.offset),
        );
        let sort_ordinal = sort_sequence.0;
        if !spawn_train_smoke_effect(
            &mut commands,
            &frames,
            tick,
            set_kind,
            origin,
            sort_ordinal,
            map_width,
        ) {
            continue;
        }
        sort_sequence.0 = sort_sequence.0.wrapping_add(1);
        // `ShowVisualEffect` llama a `PlayVehicleSound(VSE_VISUAL_EFFECT)`
        // una vez por vehículo primario cuando al menos un humo/chispa fue
        // creado. Los efectos de los vagones se siguen dibujando, pero no
        // duplican el callback del consist.
        if hud.sound_vehicle && vehicle.is_consist_head() {
            visual_sound_events.push((vehicle.id, vehicle.pos));
        }
        active_count += 1;
    }
    for (vehicle_id, at) in visual_sound_events {
        play_vehicle_event_sound_with_default(
            &mut sim,
            &mut sfx,
            vehicle_id,
            VehicleSoundEvent::VisualEffect,
            None,
            at,
            0.35,
            5,
        );
    }
}

fn animate_train_smoke(
    sim: Res<SimWorld>,
    frames: Res<EffectVehicleFrames>,
    mut q: Query<(
        Entity,
        &mut Transform,
        &TrainSmokeEffect,
        &mut Sprite,
        Option<&mut ViewportSortableParent>,
    )>,
    mut commands: Commands,
) {
    if !frames.is_loaded() {
        return;
    }
    let tick = sim.state.tick.get();
    let map_width = sim.state.map.dimensions().0;
    for (entity, mut transform, smoke, mut sprite, parent) in &mut q {
        let age = tick.saturating_sub(smoke.started_tick);
        let Some(state) = effect_tick_state(smoke.set, age) else {
            commands.entity(entity).despawn();
            continue;
        };
        let effect_set = sprite_set(&frames, smoke.set);
        let frame_changed = !effect_set
            .frames
            .get(state.frame)
            .is_some_and(|atlas| atlas.matches(&sprite));
        if frame_changed {
            apply_effect_frame(&mut sprite, &effect_set, state.frame);
        }
        let position = TrainSmokeWorldPosition {
            z: smoke.origin.z + f32::from(state.rise),
            ..smoke.origin
        };
        let next_parent = train_smoke_parent(position, smoke.set, smoke.sort_ordinal, map_width);
        let translation =
            train_smoke_translation(position, state.frame, &effect_set, next_parent.source_depth);
        let preserves_sorted_depth = parent.is_some();
        set_train_smoke_translation_if_changed(&mut transform, translation, preserves_sorted_depth);
        if let Some(mut parent) = parent {
            if *parent != next_parent {
                *parent = next_parent;
            }
        } else {
            commands.entity(entity).insert(next_parent);
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use openttdrs_core::{
        Action2VarAdjust, Action2VarEntry, Action2VarTerm, ENGINE_TRAIN_ASIASTAR,
        ENGINE_TRAIN_KIRBY, Map, TileCoord, TrainSmokeKind, TrainSpriteAssign, TrainSpriteGraphics,
        Vehicle, VehicleKind, train_smoke_kind,
    };

    use super::*;
    use crate::render::effect_vehicle::effect_overlay_pos;
    use crate::render::{ViewportSortableChildDepthWindows, sort_viewport_sortable_parents};

    fn running_train(engine_id: u16) -> Vehicle {
        let pos = TileCoord::new(1, 1);
        let mut vehicle = Vehicle::new(7, VehicleKind::Train, pos, TileCoord::new(2, 1));
        vehicle.engine_id = Some(engine_id);
        vehicle.cur_speed = 24;
        vehicle.depot_leave_cleared = true;
        vehicle
    }

    fn callback_literal(value: u8) -> TrainSpriteGraphics {
        let mut gfx = TrainSpriteGraphics::default();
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

    fn callback_vehicle_variable(variable: u8, mask: u32) -> TrainSpriteGraphics {
        let mut gfx = callback_literal(0);
        let entry = gfx.action2_var.get_mut(&2).expect("callback base");
        entry.first.variable = variable;
        entry.first.adjust.and_mask = mask;
        gfx
    }

    #[test]
    fn smoke_kind_matches_engine_class() {
        assert_eq!(train_smoke_kind(ENGINE_TRAIN_KIRBY), TrainSmokeKind::Steam);
        assert_eq!(
            train_smoke_kind(ENGINE_TRAIN_ASIASTAR),
            TrainSmokeKind::Electric
        );
    }

    #[test]
    fn catalog_engine_class_controls_default_visual_effect() {
        let mut custom = openttdrs_core::engine_by_id(ENGINE_TRAIN_KIRBY)
            .expect("motor vanilla ausente")
            .clone();
        custom.id = openttdrs_core::NEWGRF_ENGINE_ID_BASE + 64;
        custom.rail_engine_class = 4;
        custom.reliability_pct = 75;

        assert_eq!(
            train_smoke_kind_for_engine(&custom),
            TrainSmokeKind::Electric
        );
    }

    #[test]
    fn visual_random_word_uses_global_stream_when_available() {
        let mut expected = openttdrs_core::linkgraph_parity::Randomizer::new(1);
        let expected_word = expected.next();
        let mut actual = openttdrs_core::linkgraph_parity::Randomizer::new(1);
        let mut random = Some(&mut actual);

        assert_eq!(
            visual_random_word(&mut random, 7, 3, 0x1600_0000),
            expected_word
        );
        assert_eq!(actual, expected);

        let mut fallback = None;
        assert_eq!(
            visual_random_word(&mut fallback, 7, 3, 0x1600_0000),
            wang_hash(7, 3, 0x1600_0000)
        );
    }

    #[test]
    fn visual_effect_slots_follow_consist_chain_order() {
        let pos = TileCoord::new(1, 1);
        let mut head = Vehicle::new(1, VehicleKind::Train, pos, pos);
        head.next_unit = Some(2);
        let mut wagon = Vehicle::new(2, VehicleKind::Train, pos, pos);
        wagon.prev_unit = Some(1);
        wagon.next_unit = Some(3);
        let mut tail = Vehicle::new(3, VehicleKind::Train, pos, pos);
        tail.prev_unit = Some(2);
        let vehicles = vec![tail, head, wagon];
        let mut fleet = openttdrs_core::FleetIndex::default();
        fleet.rebuild(&vehicles);

        assert_eq!(
            visual_effect_vehicle_slots(&vehicles, &fleet),
            vec![1, 2, 0]
        );
    }

    #[test]
    fn visual_effects_use_head_context_for_wagons() {
        let map = Map::new_flat(4, 4, 0);
        let mut head = running_train(ENGINE_TRAIN_KIRBY);
        head.next_unit = Some(8);
        head.cached_max_speed = 160;
        let mut wagon = running_train(ENGINE_TRAIN_KIRBY);
        wagon.id = 8;
        wagon.prev_unit = Some(head.id);
        wagon.cur_speed = 0;
        wagon.cached_max_speed = u16::MAX;
        let engine = wagon.effective_engine();
        let head_state = VisualEffectHeadState::from_vehicle(&map, &head, head.effective_engine());
        let rail_type_props = openttdrs_core::RailTypeRuntimeProps::defaults();
        let mut random = None;

        assert_eq!(
            train_smoke_to_emit_with_engine_and_random(
                &map,
                &mut wagon,
                engine,
                head_state,
                2,
                &rail_type_props,
                &mut random,
            ),
            Some(TrainSmokeSet::Steam)
        );
    }

    #[test]
    fn visual_effect_head_gate_blocks_a_wagon_when_head_is_stopped() {
        let map = Map::new_flat(4, 4, 0);
        let mut head = running_train(ENGINE_TRAIN_KIRBY);
        head.running = false;
        let state = VisualEffectHeadState::from_vehicle(&map, &head, head.effective_engine());

        assert!(!state.allows_visual_effect(2));
    }

    #[test]
    fn probabilistic_train_effect_consumes_global_stream_only_when_needed() {
        let map = Map::new_flat(4, 4, 0);
        let mut diesel = running_train(openttdrs_core::engine::ENGINE_TRAIN_MANLEY_MOREL);
        let diesel_engine = diesel.effective_engine();
        let mut diesel_rng = openttdrs_core::linkgraph_parity::Randomizer::new(1);
        let diesel_before = diesel_rng.state;
        let mut diesel_random = Some(&mut diesel_rng);
        let diesel_head = VisualEffectHeadState::from_vehicle(&map, &diesel, diesel_engine);
        let rail_type_props = openttdrs_core::RailTypeRuntimeProps::defaults();
        let _ = train_smoke_to_emit_with_engine_and_random(
            &map,
            &mut diesel,
            diesel_engine,
            diesel_head,
            2,
            &rail_type_props,
            &mut diesel_random,
        );
        assert_ne!(diesel_rng.state, diesel_before);

        let mut steam = running_train(ENGINE_TRAIN_KIRBY);
        let steam_engine = steam.effective_engine();
        let mut steam_rng = openttdrs_core::linkgraph_parity::Randomizer::new(1);
        let steam_before = steam_rng.state;
        let mut steam_random = Some(&mut steam_rng);
        let steam_head = VisualEffectHeadState::from_vehicle(&map, &steam, steam_engine);
        let _ = train_smoke_to_emit_with_engine_and_random(
            &map,
            &mut steam,
            steam_engine,
            steam_head,
            2,
            &rail_type_props,
            &mut steam_random,
        );
        assert_eq!(steam_rng.state, steam_before);
    }

    #[test]
    fn smoke_call_site_honors_newgrf_visual_effect_disable() {
        let map = Map::new_flat(4, 4, 0);
        let mut vehicle = running_train(ENGINE_TRAIN_KIRBY);
        let Some(mut engine) = openttdrs_core::engine_by_id(ENGINE_TRAIN_KIRBY).cloned() else {
            panic!("motor vanilla ausente");
        };
        engine.newgrf_grfid = 0x5649_5355;
        engine.newgrf_local_id = 0;
        engine.vehicle_callback_mask = 1;
        // CB10 bit 6 = VE_DISABLE_EFFECT.
        engine.newgrf_runtime = Some(Box::new(callback_literal(0x40)));
        assert!(train_smoke_to_emit_with_engine(&map, &mut vehicle, &engine, 2).is_none());
    }

    #[test]
    fn indexed_visual_context_keeps_all_fields_callbacks_registers_and_rng() {
        let mut cases = 0;
        for engine_id in [
            ENGINE_TRAIN_KIRBY,
            openttdrs_core::engine::ENGINE_TRAIN_MANLEY_MOREL,
            ENGINE_TRAIN_ASIASTAR,
        ] {
            for mode in 0..6 {
                for topology in 0..7 {
                    let mut state = GameState::new(4, 4);
                    for (slot, id) in [17, 4, 23, 81].into_iter().enumerate() {
                        let mut vehicle = running_train(engine_id);
                        vehicle.id = id;
                        vehicle.cur_speed = 24 + slot as u16 * 5;
                        vehicle.newgrf_tick_counter = slot as u8 * 4;
                        vehicle.newgrf_random_bits =
                            0x1234 + u16::try_from(id).expect("small fixture ID");
                        vehicle.newgrf_persistent_regs.insert(0x23, 147 + id);
                        state.vehicles.push(vehicle);
                    }
                    let mut fleet = openttdrs_core::FleetIndex::default();
                    fleet.rebuild(&state.vehicles);
                    match topology {
                        0 => {}
                        1 => fleet = Default::default(),
                        2 => state.vehicles.rotate_left(1),
                        3 => {
                            state.vehicles.remove(0);
                        }
                        4 => {
                            state.vehicles[2].id = state.vehicles[0].id;
                            fleet.rebuild(&state.vehicles);
                        }
                        5 => state.vehicles.clear(),
                        6 => state.vehicles[0].id = 55,
                        _ => unreachable!(),
                    }
                    state.runtime.fleet_index.rebuild(&state.vehicles);
                    let mut engine = openttdrs_core::engine_by_id(engine_id)
                        .expect("vanilla engine")
                        .clone();
                    if mode != 0 {
                        engine.newgrf_grfid = 0x5649_5355;
                        engine.newgrf_local_id = 0;
                        engine.vehicle_callback_mask = u16::from(mode == 1);
                        engine.newgrf_runtime =
                            Some(Box::new(callback_vehicle_variable(0xB4, 0xFF)));
                        if mode == 2 {
                            engine.visual_effect = 0x41;
                        } else if mode == 3 {
                            engine.newgrf_grfid = 0;
                        } else if mode == 4 {
                            engine.newgrf_runtime = None;
                        }
                    }
                    for id in [17, 4, 23, 81, 55, 999] {
                        let vehicle = state.vehicles.iter().find(|vehicle| vehicle.id == id);
                        let mut expected = vehicle.map_or_else(Default::default, |vehicle| {
                            if matches!(mode, 1 | 2) {
                                full_vehicle_visual_effect_context(&state, vehicle, &engine)
                            } else {
                                openttdrs_core::action2_eval_ctx_from_vehicle(vehicle)
                            }
                        });
                        let mut actual = vehicle_visual_effect_context(&state, &fleet, id, &engine);
                        macro_rules! compare_fields {
                            ($($field:ident),* $(,)?) => {
                                $(assert_eq!(actual.$field, expected.$field, stringify!($field));)*
                            };
                        }
                        compare_fields!(
                            vars,
                            parameterized_vars,
                            parent_vars,
                            parent_parameterized_vars,
                            random_bits,
                            parent_random_bits,
                            vehicle_palette_generation,
                            parent_vehicle_palette_generation,
                            consist_random_bits,
                            relative_random_bits,
                            relative_same_engine_random_bits,
                            relative_vars,
                            relative_parameterized_vars,
                            temp_registers,
                            registers_100,
                            persistent_registers,
                            persistent_storage_available,
                            parent_persistent_registers,
                            parent_persistent_storage_available,
                            last_result,
                            grf_params,
                            vehicle_loading,
                            vehicle_cargo,
                            vehicle_capacity,
                        );
                        let expected_spec = openttdrs_core::vehicle_visual_effect_spec_with_ctx(
                            &engine,
                            &mut expected,
                        );
                        let actual_spec = openttdrs_core::vehicle_visual_effect_spec_with_ctx(
                            &engine,
                            &mut actual,
                        );
                        assert_eq!(actual_spec, expected_spec);
                        if let Some(vehicle) = vehicle {
                            let mut expected_vehicle = vehicle.clone();
                            let mut actual_vehicle = vehicle.clone();
                            openttdrs_core::writeback_vehicle_persistent_registers(
                                &mut expected_vehicle,
                                &expected,
                            );
                            openttdrs_core::writeback_vehicle_persistent_registers(
                                &mut actual_vehicle,
                                &actual,
                            );
                            let head =
                                VisualEffectHeadState::from_vehicle(&state.map, vehicle, &engine);
                            let props = openttdrs_core::RailTypeRuntimeProps::defaults();
                            let mut expected_rng =
                                openttdrs_core::linkgraph_parity::Randomizer::new(99);
                            let mut actual_rng = expected_rng;
                            let before = train_smoke_to_emit_with_engine_and_random_with_spec(
                                &state.map,
                                &mut expected_vehicle,
                                &engine,
                                expected_spec,
                                head,
                                2,
                                &props,
                                &mut Some(&mut expected_rng),
                            );
                            let after = train_smoke_to_emit_with_engine_and_random_with_spec(
                                &state.map,
                                &mut actual_vehicle,
                                &engine,
                                actual_spec,
                                head,
                                2,
                                &props,
                                &mut Some(&mut actual_rng),
                            );
                            assert_eq!(after, before);
                            assert_eq!(actual_rng, expected_rng);
                            assert_eq!(
                                serde_json::to_value(&actual_vehicle).expect("actual"),
                                serde_json::to_value(&expected_vehicle).expect("expected"),
                            );
                        }
                        cases += 1;
                    }
                }
            }
        }
        assert_eq!(cases, 756);
    }

    #[test]
    fn visual_effect_context_exposes_vehicle_variables_to_cb10() {
        let mut state = openttdrs_core::GameState::new(4, 4);
        let vehicle = running_train(ENGINE_TRAIN_KIRBY);
        state.vehicles.push(vehicle.clone());

        let mut engine = openttdrs_core::engine_by_id(ENGINE_TRAIN_KIRBY)
            .expect("motor vanilla ausente")
            .clone();
        engine.newgrf_grfid = 0x5649_5355;
        engine.newgrf_local_id = 0;
        engine.vehicle_callback_mask = 1;
        // CB10 lee la velocidad real (var B4) y convierte 0x18 en tipo vapor.
        engine.newgrf_runtime = Some(Box::new(callback_vehicle_variable(0xB4, 0xFF)));

        let mut rich_ctx =
            vehicle_visual_effect_context(&state, &Default::default(), vehicle.id, &engine);
        let rich = openttdrs_core::vehicle_visual_effect_spec_with_ctx(&engine, &mut rich_ctx);
        assert_eq!(rich.kind, VehicleVisualEffectKind::Steam);

        // La vista reducida no conoce B4 y devuelve el default Action2 (0).
        let mut reduced_vehicle = vehicle;
        let reduced = openttdrs_core::vehicle_visual_effect_spec(&engine, &mut reduced_vehicle);
        assert_eq!(reduced.kind, VehicleVisualEffectKind::Default);
    }

    #[test]
    fn unavailable_visual_callbacks_keep_emission_registers_and_rng() {
        let mut emitted = 0;
        for engine_id in [
            ENGINE_TRAIN_KIRBY,
            openttdrs_core::engine::ENGINE_TRAIN_MANLEY_MOREL,
            ENGINE_TRAIN_ASIASTAR,
        ] {
            for mode in 0..5 {
                let mut state = GameState::new(4, 4);
                let mut vehicle = running_train(engine_id);
                vehicle.newgrf_persistent_regs.insert(0x23, 147);
                vehicle.newgrf_random_bits = 0x1234;
                state.vehicles.push(vehicle);
                let mut engine = state.vehicles[0].effective_engine().clone();
                if mode != 0 {
                    engine.newgrf_grfid = 0x5649_5355;
                    engine.vehicle_callback_mask = 1;
                    if mode != 1 {
                        engine.newgrf_runtime = Some(Box::new(callback_literal(0x40)));
                    }
                    if mode == 3 {
                        engine.newgrf_grfid = 0;
                    } else if mode >= 2 {
                        engine.vehicle_callback_mask = 0;
                    }
                    if mode == 4 {
                        engine.visual_effect = 0x18;
                    }
                }
                for counter in 0..32 {
                    state.vehicles[0].newgrf_tick_counter = counter;
                    let vehicle = &state.vehicles[0];
                    let mut expected = vehicle.clone();
                    let mut actual = vehicle.clone();
                    let mut full = full_vehicle_visual_effect_context(&state, vehicle, &engine);
                    let mut reduced = vehicle_visual_effect_context(
                        &state,
                        &Default::default(),
                        vehicle.id,
                        &engine,
                    );
                    assert!(!reduced.vars.contains_key(&0xB4));
                    let expected_spec =
                        openttdrs_core::vehicle_visual_effect_spec_with_ctx(&engine, &mut full);
                    let spec =
                        openttdrs_core::vehicle_visual_effect_spec_with_ctx(&engine, &mut reduced);
                    assert_eq!(spec, expected_spec);
                    openttdrs_core::writeback_vehicle_persistent_registers(&mut expected, &full);
                    openttdrs_core::writeback_vehicle_persistent_registers(&mut actual, &reduced);
                    let head = VisualEffectHeadState::from_vehicle(&state.map, vehicle, &engine);
                    let props = openttdrs_core::RailTypeRuntimeProps::defaults();
                    let mut expected_rng = openttdrs_core::linkgraph_parity::Randomizer::new(99);
                    let mut actual_rng = expected_rng;
                    let before = train_smoke_to_emit_with_engine_and_random_with_spec(
                        &state.map,
                        &mut expected,
                        &engine,
                        expected_spec,
                        head,
                        2,
                        &props,
                        &mut Some(&mut expected_rng),
                    );
                    let after = train_smoke_to_emit_with_engine_and_random_with_spec(
                        &state.map,
                        &mut actual,
                        &engine,
                        spec,
                        head,
                        2,
                        &props,
                        &mut Some(&mut actual_rng),
                    );
                    assert_eq!(after, before);
                    assert_eq!(actual_rng, expected_rng);
                    assert_eq!(
                        serde_json::to_value(&actual).expect("actual"),
                        serde_json::to_value(&expected).expect("expected")
                    );
                    assert_eq!(actual.newgrf_persistent_regs.get(&0x23), Some(&147));
                    emitted += usize::from(after.is_some());
                }
            }
        }
        assert!(emitted > 0);
    }

    #[test]
    fn advanced_visual_callback_keeps_full_scope_without_cb10_mask() {
        let mut state = GameState::new(4, 4);
        let mut vehicle = running_train(ENGINE_TRAIN_KIRBY);
        vehicle.cur_speed = 25;
        let mut engine = vehicle.effective_engine().clone();
        engine.newgrf_grfid = 0x5649_5355;
        engine.newgrf_local_id = 0;
        engine.vehicle_callback_mask = 0;
        engine.visual_effect = 0x41;
        engine.newgrf_runtime = Some(Box::new(callback_vehicle_variable(0xB4, 3)));
        state.vehicles.push(vehicle);

        let mut ctx = vehicle_visual_effect_context(
            &state,
            &Default::default(),
            state.vehicles[0].id,
            &engine,
        );
        let spec = openttdrs_core::vehicle_visual_effect_spec_with_ctx(&engine, &mut ctx);
        assert!(spec.advanced);
        assert_eq!(spec.kind, VehicleVisualEffectKind::Steam);
        let result = openttdrs_core::resolve_vehicle_spawn_visual_effect_callback_with_ctx(
            &engine, &mut ctx, 0,
        )
        .expect("CB160");
        assert_eq!(
            result.count, 1,
            "B4=25 must reach CB160 even when CB10 is disabled"
        );
    }

    #[test]
    fn advanced_effect_offsets_rotate_with_vehicle_direction() {
        let mut vehicle = running_train(ENGINE_TRAIN_KIRBY);
        vehicle.direction = 0;
        let spawn = VehicleAdvancedVisualEffectSpawn {
            effect_type: 0xF1,
            x: 2,
            y: 3,
            z: -4,
        };
        assert_eq!(
            advanced_effect_offset(&vehicle, spawn, false, false),
            Vec3::new(2.0, -9.0, 0.0)
        );
        assert_eq!(
            advanced_effect_offset(&vehicle, spawn, false, true),
            Vec3::new(-12.0, -8.0, 0.0)
        );
    }

    #[test]
    fn advanced_effect_offset_applies_vehicle_center_by_kind() {
        let spawn = VehicleAdvancedVisualEffectSpawn {
            effect_type: 0xF1,
            ..VehicleAdvancedVisualEffectSpawn::default()
        };
        let mut train = running_train(ENGINE_TRAIN_KIRBY);
        train.unit_length = 4;
        train.direction = 0;
        assert_eq!(
            advanced_effect_offset(&train, spawn, false, false),
            Vec3::new(0.0, -4.0, 0.0)
        );
        assert_eq!(
            advanced_effect_offset(
                &train,
                VehicleAdvancedVisualEffectSpawn {
                    x: 2,
                    y: 3,
                    ..spawn
                },
                false,
                true,
            ),
            Vec3::new(-12.0, -8.0, 0.0)
        );

        let mut bus = Vehicle::new(
            8,
            VehicleKind::Bus,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        bus.unit_length = 4;
        bus.direction = 0;
        assert_eq!(
            advanced_effect_offset(&bus, spawn, true, false),
            Vec3::new(0.0, 4.0, 0.0)
        );

        let mut ship = Vehicle::new(
            9,
            VehicleKind::Ship,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        ship.unit_length = 4;
        assert_eq!(
            advanced_effect_offset(&ship, spawn, true, false),
            Vec3::ZERO
        );
    }

    #[test]
    fn advanced_effect_emission_works_for_non_train_vehicles_and_stops_when_hidden() {
        let map = Map::new_flat(8, 8, 0);
        for kind in [VehicleKind::Bus, VehicleKind::Ship, VehicleKind::Aircraft] {
            let mut vehicle = Vehicle::new(
                30 + kind as u32,
                kind,
                TileCoord::new(2, 2),
                TileCoord::new(3, 2),
            );
            vehicle.cur_speed = 24;
            let engine = vehicle.effective_engine();
            assert!(advanced_effect_should_emit(
                &map,
                &vehicle,
                engine,
                VehicleVisualEffectKind::Steam,
                2
            ));
            vehicle.newgrf_tick_counter = 1;
            assert!(!advanced_effect_should_emit(
                &map,
                &vehicle,
                engine,
                VehicleVisualEffectKind::Steam,
                2
            ));
            vehicle.running = false;
            assert!(!advanced_effect_should_emit(
                &map,
                &vehicle,
                engine,
                VehicleVisualEffectKind::Steam,
                2
            ));
        }
    }

    #[test]
    fn standard_effect_offset_uses_cb10_offset_and_train_flip() {
        let mut train = running_train(ENGINE_TRAIN_KIRBY);
        train.direction = 0;
        train.unit_length = 4;
        assert_eq!(standard_effect_offset(&train, 8), Vec3::new(0.0, 6.0, 0.0));
        train.train_flags |= 1 << 4;
        assert_eq!(standard_effect_offset(&train, 8), Vec3::new(0.0, 14.0, 0.0));

        let mut bus = Vehicle::new(
            40,
            VehicleKind::Bus,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        bus.direction = 0;
        assert_eq!(standard_effect_offset(&bus, 4), Vec3::new(0.0, 18.0, 0.0));
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn train_effect_world_position_preserves_legacy_projection_on_a_slope() {
        let mut map = Map::new_flat(4, 4, 4);
        map.set_height(TileCoord::new(1, 1), 5)
            .expect("slope corner");
        let mut vehicle = running_train(ENGINE_TRAIN_KIRBY);
        vehicle.direction = 0;
        vehicle.unit_length = 4;
        let pose = openttdrs_core::VehiclePose::from_vehicle(&vehicle);
        let offset = standard_effect_world_offset(&vehicle, 8);
        let origin = train_smoke_world_position(&vehicle, &map, pose, offset);
        let (anchor, base_z, _, _) = vehicle_draw_anchor_from_pose(&vehicle, &map, pose);
        let legacy_offset = vehicle_effect_overlay_offset(offset);
        let legacy = Vec2::new(
            anchor.x + legacy_offset.x,
            anchor.y
                + legacy_offset.y
                + f32::from(base_z) * f32::from(openttdrs_core::TILE_PIXEL_HEIGHT),
        );
        assert_eq!(
            road_vehicle_tile_anchor(0, 0, origin.x, origin.y, origin.z),
            legacy,
            "la posición de mundo reproduce el ancla local previa incluso sobre una pendiente"
        );
        let parent = train_smoke_parent(origin, TrainSmokeSet::Steam, 9, map.dimensions().0);
        assert_eq!(
            parent.bounds,
            ParentSpriteBounds::new(
                origin.x.round() as i32,
                origin.y.round() as i32,
                origin.z.round() as i32,
                origin.x.round() as i32,
                origin.y.round() as i32,
                origin.z.round() as i32,
            ),
            "EffectVehicle::UpdateDeltaXY usa un prisma inclusivo de 1×1×1"
        );
    }

    #[test]
    fn aircraft_effect_world_position_tracks_flight_altitude() {
        let map = Map::new_flat(4, 4, 0);
        let pos = TileCoord::new(1, 1);
        let mut aircraft = Vehicle::new(12, VehicleKind::Aircraft, pos, pos);
        aircraft.aircraft_phase = openttdrs_core::AircraftPhase::Flying;
        let pose = openttdrs_core::VehiclePose::from_vehicle(&aircraft);
        let ground = train_smoke_world_position(&aircraft, &map, pose, IVec3::ZERO);

        aircraft.altitude = openttdrs_core::aircraft_movement::AIRCRAFT_CRUISE_ALTITUDE;
        let airborne = train_smoke_world_position(&aircraft, &map, pose, IVec3::ZERO);

        assert_eq!(airborne.x, ground.x);
        assert_eq!(airborne.y, ground.y);
        assert_eq!(
            airborne.z - ground.z,
            f32::from(openttdrs_core::aircraft_movement::AIRCRAFT_CRUISE_ALTITUDE)
                * f32::from(openttdrs_core::TILE_PIXEL_HEIGHT)
        );
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn cb160_positions_match_native_oracle_at_every_zoom() {
        use bevy::camera::CameraProjection;

        // Generated by executing SpawnAdvancedVisualEffect from OpenTTD 15.3.
        let fixture = include_str!("../../tests/fixtures/vehicle_effect_positions.tsv");
        for line in fixture.lines().skip(1) {
            let fields: Vec<i32> = line
                .split('\t')
                .map(|value| value.parse().unwrap())
                .collect();
            assert_eq!(fields.len(), 12);
            let kind = [
                VehicleKind::Train,
                VehicleKind::Bus,
                VehicleKind::Ship,
                VehicleKind::Aircraft,
            ][fields[0] as usize];
            let mut vehicle = Vehicle::new(1, kind, TileCoord::new(1, 1), TileCoord::new(2, 1));
            vehicle.direction = fields[1] as u8;
            vehicle.unit_length = fields[2] as u8;
            vehicle.train_flags = (fields[3] as u16) << 4;
            let actual = advanced_effect_offset(
                &vehicle,
                VehicleAdvancedVisualEffectSpawn {
                    effect_type: 0xF1,
                    x: fields[6] as i8,
                    y: fields[7] as i8,
                    z: fields[8] as i8,
                },
                fields[4] != 0,
                fields[5] != 0,
            );
            // RemapCoords / ZOOM_BASE, Y inverted for Bevy, at Normal zoom.
            let expected = Vec3::new(
                ((fields[10] - fields[9]) * 2) as f32,
                (fields[11] - fields[9] - fields[10]) as f32,
                0.0,
            );
            assert_eq!(actual, expected, "oracle row: {line}");
            for scale in [0.25, 0.5, 1.0, 2.0, 4.0, 8.0] {
                let mut projection = OrthographicProjection {
                    scale,
                    ..OrthographicProjection::default_2d()
                };
                projection.update(1280.0, 720.0);
                let matrix = projection.get_clip_from_view();
                let projected = matrix.project_point3(actual) - matrix.project_point3(Vec3::ZERO);
                let pixels = projected.truncate() * Vec2::new(640.0, 360.0);
                assert!(
                    pixels.distance(expected.truncate() / scale) < 0.001,
                    "scale={scale}, oracle row: {line}, pixels={pixels:?}"
                );
            }
        }
    }

    #[test]
    #[allow(clippy::unwrap_used)]
    fn standard_smoke_keeps_its_world_prism_and_resolved_depth_through_animation() {
        use crate::render::AtlasSprite;

        let mut state = GameState::from_map(Map::new_flat(4, 4, 0));
        let mut vehicle = running_train(ENGINE_TRAIN_KIRBY);
        vehicle.direction = 0;
        vehicle.unit_length = 4;
        state.vehicles.push(vehicle.clone());
        let frames = EffectVehicleFrames {
            steam: (0..5)
                .map(|index| AtlasSprite {
                    image: Handle::default(),
                    atlas: TextureAtlas {
                        layout: Handle::default(),
                        index,
                    },
                    size: Vec2::splat(16.0),
                })
                .collect(),
            diesel: Vec::new(),
            electric_spark: Vec::new(),
            explosion_large: Vec::new(),
            breakdown: Vec::new(),
            aircraft_smoke: Vec::new(),
        };
        let pose = openttdrs_core::VehiclePose::from_vehicle(&vehicle);
        let (anchor, base_z, tx, ty) = vehicle_draw_anchor_from_pose(&vehicle, &state.map, pose);
        let origin = train_smoke_world_position(
            &vehicle,
            &state.map,
            pose,
            standard_effect_world_offset(&vehicle, 8),
        );
        let mut app = App::new();
        app.insert_resource(SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        })
        .insert_resource(frames.clone())
        .insert_resource(SimHudControls {
            sound_vehicle: false,
            ..default()
        })
        .init_resource::<ClientPreferences>()
        .init_resource::<SimClock>()
        .init_resource::<TrainSmokeSpawnClock>()
        .init_resource::<TrainSmokeSortSequence>()
        .add_message::<PlayWorldSfx>()
        .add_systems(Update, (spawn_train_smoke, animate_train_smoke).chain());
        app.update();
        let mut query = app.world_mut().query::<(
            Entity,
            &Transform,
            &TrainSmokeEffect,
            &ViewportSortableParent,
        )>();
        let (entity, transform, smoke, parent) = query.single(app.world()).unwrap();
        let emission_offset = standard_effect_offset(&vehicle, 8);
        assert_eq!(smoke.origin, origin);
        assert_eq!(
            parent,
            &train_smoke_parent(origin, TrainSmokeSet::Steam, 0, 4),
            "el efecto estándar entra como un prisma EffectVehicle real"
        );
        assert_eq!(
            transform.translation.truncate(),
            (effect_overlay_pos(anchor, 0, &frames.steam_set(), base_z, (tx, ty), 0.38, 0.0)
                + emission_offset)
                .truncate(),
            "la transición a coordenadas de mundo no cambia la proyección histórica"
        );
        let sorted_depth = 9.75;
        app.world_mut()
            .get_mut::<Transform>(entity)
            .unwrap()
            .translation
            .z = sorted_depth;

        // Stop further emissions; the existing effect continues to rise and
        // change atlas frames from its original world position without
        // replacing the Z previously resolved by the global sorter.
        app.world_mut().resource_mut::<SimWorld>().state.vehicles[0].running = false;
        for (tick, frame, rise) in [(1, 0, 0_u8), (4, 0, 1), (8, 1, 1)] {
            app.world_mut().resource_mut::<SimWorld>().state.tick = GameTick::new(tick);
            app.update();
            let position = TrainSmokeWorldPosition {
                z: origin.z + f32::from(rise),
                ..origin
            };
            let expected_parent = train_smoke_parent(position, TrainSmokeSet::Steam, 0, 4);
            let transform = app.world().get::<Transform>(entity).unwrap();
            assert_eq!(
                transform.translation.truncate(),
                (effect_overlay_pos(
                    anchor,
                    frame,
                    &frames.steam_set(),
                    base_z,
                    (tx, ty),
                    0.38,
                    f32::from(rise)
                ) + emission_offset)
                    .truncate()
            );
            assert_eq!(transform.translation.z, sorted_depth);
            assert_eq!(
                app.world().get::<ViewportSortableParent>(entity),
                Some(&expected_parent),
                "la elevación de SmokeTick actualiza el prisma sin perder su identidad"
            );
        }
    }

    #[test]
    fn train_smoke_parent_enters_the_global_viewport_sorter() {
        let position = TrainSmokeWorldPosition {
            x: 32.0,
            y: 48.0,
            z: 72.0,
            source_tile: TileCoord::new(2, 3),
        };
        let parent = train_smoke_parent(position, TrainSmokeSet::Steam, 5, 8);
        let mut world = World::new();
        world.init_resource::<ViewportSortableChildDepthWindows>();
        let smoke = world
            .spawn((
                parent,
                Transform::from_translation(train_smoke_translation(
                    position,
                    0,
                    &EffectVehicleFrames {
                        steam: Vec::new(),
                        diesel: Vec::new(),
                        electric_spark: Vec::new(),
                        explosion_large: Vec::new(),
                        breakdown: Vec::new(),
                        aircraft_smoke: Vec::new(),
                    }
                    .steam_set(),
                    parent.source_depth,
                )),
            ))
            .id();
        world.spawn((
            ViewportSortableParent {
                sprite_id: 9_998,
                bounds: ParentSpriteBounds::new(31, 48, 72, 32, 48, 72),
                insertion_key: parent.insertion_key + 1,
                source_depth: parent.source_depth + 0.000_5,
            },
            Transform::from_xyz(0.0, 0.0, parent.source_depth + 0.000_5),
        ));

        let mut schedule = Schedule::default();
        schedule.add_systems(sort_viewport_sortable_parents);
        schedule.run(&mut world);

        let sorted_depth = world
            .entity(smoke)
            .get::<Transform>()
            .expect("train smoke transform")
            .translation
            .z;
        assert!(
            sorted_depth > parent.source_depth,
            "el humo de vehículo debe recibir la profundidad resuelta por el compositor global"
        );
    }

    #[test]
    fn steam_effect_uses_openttd_frame_and_rise_cadence() {
        assert_eq!(
            effect_tick_state(TrainSmokeSet::Steam, 0),
            Some(EffectTickState { frame: 0, rise: 0 })
        );
        assert_eq!(
            effect_tick_state(TrainSmokeSet::Steam, 4),
            Some(EffectTickState { frame: 0, rise: 1 })
        );
        assert_eq!(
            effect_tick_state(TrainSmokeSet::Steam, 8),
            Some(EffectTickState { frame: 1, rise: 1 })
        );
        assert_eq!(
            effect_tick_state(TrainSmokeSet::Steam, 56),
            Some(EffectTickState { frame: 4, rise: 7 })
        );
        assert_eq!(effect_tick_state(TrainSmokeSet::Steam, 72), None);
    }

    #[test]
    fn advanced_effect_lifetimes_match_native_dispatch_and_ticks() {
        let fixture = include_str!("../../tests/fixtures/native-vehicle-effect-cadence.csv");
        let mut count = 0;
        for line in fixture.lines().skip(1) {
            let values: Vec<i64> = line
                .split(',')
                .map(|value| value.parse().expect("native numeric column"))
                .collect();
            let [effect_type, tick, alive, _, frame, rise, _] = values[..] else {
                panic!("native effect row must have seven columns");
            };
            let kind = advanced_effect_set(u8::try_from(effect_type).expect("native effect byte"))
                .expect("native supported effect");
            let actual =
                effect_tick_state(kind, u64::try_from(tick).expect("native nonnegative tick"));
            let expected = (alive != 0).then(|| EffectTickState {
                frame: usize::try_from(frame).expect("native live frame"),
                rise: u8::try_from(rise).expect("native live rise"),
            });
            assert_eq!(actual, expected, "type {effect_type:#x}, tick {tick}");
            count += 1;
        }
        assert_eq!(count, 4 * 97);
    }

    #[test]
    fn cb160_fa_sprite_and_entity_follow_native_complete_lifetime() {
        use crate::render::AtlasSprite;
        use bevy::ecs::system::RunSystemOnce;

        let make_frame = |index| AtlasSprite {
            image: Handle::default(),
            atlas: TextureAtlas {
                layout: Handle::default(),
                index,
            },
            size: Vec2::splat(16.0),
        };
        let frames = EffectVehicleFrames {
            steam: vec![make_frame(0)],
            diesel: Vec::new(),
            electric_spark: Vec::new(),
            explosion_large: Vec::new(),
            breakdown: (0..4).map(make_frame).collect(),
            aircraft_smoke: (100..105).map(make_frame).collect(),
        };
        let mut world = World::new();
        world.insert_resource(SimWorld {
            state: GameState::from_map(Map::new_flat(4, 4, 0)),
            loaded_file: false,
            ottdmap_extras: None,
        });
        world.insert_resource(frames);
        world
            .run_system_once(|mut commands: Commands, frames: Res<EffectVehicleFrames>| {
                assert!(spawn_train_smoke_effect(
                    &mut commands,
                    &frames,
                    0,
                    advanced_effect_set(0xFA).expect("native FA dispatch"),
                    TrainSmokeWorldPosition {
                        x: 16.0,
                        y: 16.0,
                        z: 10.0,
                        source_tile: TileCoord::new(1, 1),
                    },
                    0,
                    4,
                ));
            })
            .expect("spawn FA system");
        let entity = world
            .query_filtered::<Entity, With<TrainSmokeEffect>>()
            .single(&world)
            .expect("one native effect");
        let fixture = include_str!("../../tests/fixtures/native-vehicle-effect-cadence.csv");
        let mut count = 0;
        for line in fixture
            .lines()
            .skip(1)
            .filter(|line| line.starts_with("250,"))
        {
            let values: Vec<i64> = line
                .split(',')
                .map(|value| value.parse().expect("native numeric column"))
                .collect();
            let [_, tick, alive, sprite_id, frame, rise, _] = values[..] else {
                panic!("native effect row must have seven columns");
            };
            world.resource_mut::<SimWorld>().state.tick =
                GameTick::new(u64::try_from(tick).expect("native tick"));
            world
                .run_system_once(animate_train_smoke)
                .expect("animate FA system");
            if alive == 0 {
                assert!(
                    world.get_entity(entity).is_err(),
                    "native deletion tick {tick}"
                );
            } else {
                assert_eq!(sprite_id, 2040 + frame);
                let sprite = world.get::<Sprite>(entity).expect("live FA sprite");
                assert_eq!(
                    sprite
                        .texture_atlas
                        .as_ref()
                        .expect("native frame atlas")
                        .index,
                    100 + usize::try_from(frame).expect("native frame"),
                    "native FA texture at tick {tick}"
                );
                assert_eq!(sprite.color, Color::WHITE);
                let parent = world
                    .get::<ViewportSortableParent>(entity)
                    .expect("live FA parent");
                assert_eq!(
                    parent.bounds,
                    ParentSpriteBounds::new(
                        16,
                        16,
                        10 + i32::try_from(rise).expect("native rise"),
                        16,
                        16,
                        10 + i32::try_from(rise).expect("native rise"),
                    )
                );
            }
            count += 1;
        }
        assert_eq!(count, 97);
    }

    fn native_palette_effect_world(effect_type: u8) -> (World, Entity) {
        use crate::render::AtlasSprite;
        use bevy::ecs::system::RunSystemOnce;

        let make_frame = |index| AtlasSprite {
            image: Handle::default(),
            atlas: TextureAtlas {
                layout: Handle::default(),
                index,
            },
            size: Vec2::splat(16.0),
        };
        let mut world = World::new();
        world.insert_resource(SimWorld {
            state: GameState::from_map(Map::new_flat(4, 4, 0)),
            loaded_file: false,
            ottdmap_extras: None,
        });
        world.insert_resource(EffectVehicleFrames {
            steam: (0..5).map(make_frame).collect(),
            diesel: (100..106).map(make_frame).collect(),
            electric_spark: (200..206).map(make_frame).collect(),
            explosion_large: Vec::new(),
            breakdown: Vec::new(),
            aircraft_smoke: (300..305).map(make_frame).collect(),
        });
        world
            .run_system_once(
                move |mut commands: Commands, frames: Res<EffectVehicleFrames>| {
                    assert!(spawn_train_smoke_effect(
                        &mut commands,
                        &frames,
                        0,
                        advanced_effect_set(effect_type).expect("native supported dispatch"),
                        TrainSmokeWorldPosition {
                            x: 16.0,
                            y: 16.0,
                            z: 10.0,
                            source_tile: TileCoord::new(1, 1),
                        },
                        0,
                        4,
                    ));
                },
            )
            .expect("spawn native palette effect");
        let entity = world
            .query_filtered::<Entity, With<TrainSmokeEffect>>()
            .single(&world)
            .expect("one native effect");
        (world, entity)
    }

    #[test]
    fn effect_sprites_keep_native_unmodified_palette_for_complete_lifetimes() {
        use bevy::ecs::system::RunSystemOnce;

        let fixture = include_str!("../../tests/fixtures/native-vehicle-effect-palette.csv");
        let mut count = 0;
        for (effect_type, atlas_start, native_start) in [
            (0xF1, 0, 3079),
            (0xF2, 100, 3073),
            (0xF3, 200, 3084),
            (0xFA, 300, 2040),
        ] {
            let (mut world, entity) = native_palette_effect_world(effect_type);
            for line in fixture.lines().skip(1) {
                let values: Vec<i64> = line
                    .split(',')
                    .map(|value| value.parse().expect("native numeric column"))
                    .collect();
                let [
                    kind,
                    tick,
                    alive,
                    sprite_id,
                    frame,
                    _,
                    _,
                    palette,
                    shadow,
                    flags,
                    _,
                    _,
                    _,
                ] = values[..]
                else {
                    panic!("native palette row must have thirteen columns");
                };
                if kind != i64::from(effect_type) {
                    continue;
                }
                world.resource_mut::<SimWorld>().state.tick =
                    GameTick::new(u64::try_from(tick).expect("native tick"));
                world
                    .run_system_once(animate_train_smoke)
                    .expect("animate native palette effect");
                if alive == 0 {
                    assert!(
                        world.get_entity(entity).is_err(),
                        "native deletion tick {tick}"
                    );
                } else {
                    assert_eq!((palette, shadow, flags), (0, 0, 4));
                    assert_eq!(sprite_id, native_start + frame);
                    let sprite = world.get::<Sprite>(entity).expect("live effect sprite");
                    assert_eq!(
                        sprite.texture_atlas.as_ref().expect("effect atlas").index,
                        atlas_start + usize::try_from(frame).expect("native frame")
                    );
                    assert_eq!(
                        sprite.color,
                        Color::WHITE,
                        "native palette zero, effect {effect_type:#x}, tick {tick}"
                    );
                }
                count += 1;
            }
        }
        assert_eq!(count, 388);
    }

    #[test]
    fn electric_spark_frame_changes_keep_native_unmodified_palette() {
        use bevy::ecs::system::RunSystemOnce;

        let (mut world, entity) = native_palette_effect_world(0xF3);
        // Isolate animation from the creation regression above.
        world.get_mut::<Sprite>(entity).expect("new spark").color = Color::WHITE;
        let fixture = include_str!("../../tests/fixtures/native-vehicle-effect-palette.csv");
        let mut count = 0;
        for line in fixture
            .lines()
            .skip(1)
            .filter(|line| line.starts_with("243,"))
        {
            let values: Vec<i64> = line
                .split(',')
                .map(|value| value.parse().expect("native numeric column"))
                .collect();
            let [_, tick, alive, _, frame, _, _, palette, shadow, _, _, _, _] = values[..] else {
                panic!("native palette row must have thirteen columns");
            };
            world.resource_mut::<SimWorld>().state.tick =
                GameTick::new(u64::try_from(tick).expect("native tick"));
            world
                .run_system_once(animate_train_smoke)
                .expect("animate electric spark");
            if alive != 0 {
                assert_eq!((palette, shadow), (0, 0));
                let sprite = world.get::<Sprite>(entity).expect("live electric spark");
                assert_eq!(
                    sprite.texture_atlas.as_ref().expect("electric atlas").index,
                    200 + usize::try_from(frame).expect("native frame")
                );
                assert_eq!(
                    sprite.color,
                    Color::WHITE,
                    "native spark palette at tick {tick}"
                );
            }
            count += 1;
        }
        assert_eq!(count, 97);
    }

    #[test]
    fn diesel_consumes_the_same_random_words_on_two_ticks_in_one_frame() {
        use crate::render::AtlasSprite;
        use bevy::time::{TimePlugin, TimeUpdateStrategy};
        use openttdrs_core::linkgraph_parity::Randomizer;
        use std::time::Duration;

        fn run(deltas: &[u64]) -> ([u32; 2], u8) {
            let mut state = GameState::from_map(Map::new_flat(4, 4, 0));
            state.random = Randomizer::new(1);
            let mut engine = openttdrs_core::engine_by_id(ENGINE_TRAIN_KIRBY)
                .expect("Kirby")
                .clone();
            engine.visual_effect = 0x28;
            state.engine_catalog = vec![engine];
            let mut vehicle = running_train(ENGINE_TRAIN_KIRBY);
            vehicle.cached_max_speed = 160;
            vehicle.cached_power_hp = 2048;
            vehicle.cached_weight_t = 1024;
            state.vehicles.push(vehicle);
            let make_frame = |index| AtlasSprite {
                image: Handle::default(),
                atlas: TextureAtlas {
                    layout: Handle::default(),
                    index,
                },
                size: Vec2::splat(16.0),
            };
            let mut app = App::new();
            app.add_plugins((TimePlugin, TrainSmokePlugin))
                .insert_resource(Time::<Fixed>::from_duration(Duration::from_millis(27)))
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
                .insert_resource(State::new(ClientScreen::InGame))
                .insert_resource(State::new(SimRunState::Running))
                .insert_resource(crate::simulation::CargoRoutingReady(true))
                .insert_resource(SimWorld {
                    state,
                    loaded_file: false,
                    ottdmap_extras: None,
                })
                .insert_resource(EffectVehicleFrames {
                    steam: (0..5).map(make_frame).collect(),
                    diesel: (100..106).map(make_frame).collect(),
                    electric_spark: Vec::new(),
                    explosion_large: Vec::new(),
                    breakdown: Vec::new(),
                    aircraft_smoke: Vec::new(),
                })
                .insert_resource(ClientPreferences {
                    full_animation: true,
                    smoke_amount: 2,
                    ..default()
                })
                .insert_resource(SimHudControls {
                    sound_vehicle: false,
                    ..default()
                })
                .init_resource::<SimClock>()
                .add_message::<PlayWorldSfx>()
                .add_systems(
                    FixedUpdate,
                    (|mut sim: ResMut<SimWorld>| {
                        sim.state.tick.advance();
                        sim.state.vehicles[0].newgrf_tick_counter += 1;
                    })
                    .in_set(FixedUpdateSet::Sim),
                );
            app.update();
            for &delta in deltas {
                app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                    delta,
                )));
                app.update();
            }
            (
                app.world().resource::<SimWorld>().state.random.state,
                app.world().resource::<TrainSmokeSortSequence>().0,
            )
        }

        let mut expected = Randomizer::new(1);
        let _ = expected.next();
        let _ = expected.next();
        let separate = run(&[27, 27]);
        assert_eq!(separate.0, expected.state);
        assert_eq!(run(&[54, 0]), separate);
    }

    #[test]
    fn effect_pool_capacity_preserves_native_emission_rng_and_creations() {
        use crate::render::AtlasSprite;
        use bevy::ecs::system::RunSystemOnce;

        let make_frame = |index| AtlasSprite {
            image: Handle::default(),
            atlas: TextureAtlas {
                layout: Handle::default(),
                index,
            },
            size: Vec2::splat(16.0),
        };
        let frames = EffectVehicleFrames {
            steam: (0..5).map(make_frame).collect(),
            diesel: (100..106).map(make_frame).collect(),
            electric_spark: (200..206).map(make_frame).collect(),
            explosion_large: Vec::new(),
            breakdown: Vec::new(),
            aircraft_smoke: Vec::new(),
        };
        let fixture = include_str!("../../tests/fixtures/native-vehicle-effect-pool-loop.csv");
        let mut count = 0;
        for line in fixture.lines().skip(1) {
            let fields: Vec<u32> = line
                .split(',')
                .map(|value| value.parse().expect("native numeric column"))
                .collect();
            let [
                seed,
                model,
                free,
                heads,
                chain,
                counter,
                amount,
                speed,
                _,
                created,
                _,
                rng0,
                rng1,
                _,
            ] = fields[..]
            else {
                panic!("native pool row must have fourteen columns");
            };
            let mut state = GameState::from_map(Map::new_flat(4, 4, 0));
            state.random = openttdrs_core::linkgraph_parity::Randomizer::new(seed);
            let mut engine = openttdrs_core::engine_by_id(ENGINE_TRAIN_KIRBY)
                .expect("native base engine")
                .clone();
            engine.visual_effect = u8::try_from((model << 4) | 8).expect("native standard effect");
            state.engine_catalog = vec![engine];
            for slot in 0..heads * chain {
                let mut vehicle = running_train(ENGINE_TRAIN_KIRBY);
                vehicle.id = slot + 1;
                vehicle.prev_unit = (slot % chain != 0).then_some(slot);
                vehicle.next_unit = (slot % chain != chain - 1).then_some(slot + 2);
                vehicle.cur_speed = u16::try_from(speed).expect("native speed");
                vehicle.cached_max_speed = 160;
                vehicle.cached_power_hp = 2048;
                vehicle.cached_weight_t = 1024;
                vehicle.newgrf_tick_counter = u8::try_from(counter).expect("native counter");
                state.vehicles.push(vehicle);
            }
            let mut world = World::new();
            world.insert_resource(SimWorld {
                state,
                loaded_file: false,
                ottdmap_extras: None,
            });
            world.insert_resource(frames.clone());
            world.insert_resource(ClientPreferences {
                smoke_amount: u8::try_from(amount).expect("native smoke amount"),
                ..default()
            });
            world.insert_resource(SimHudControls {
                sound_vehicle: false,
                ..default()
            });
            world.init_resource::<SimClock>();
            world.init_resource::<TrainSmokeSpawnClock>();
            world.init_resource::<TrainSmokeSortSequence>();
            world.init_resource::<Messages<PlayWorldSfx>>();
            let occupied =
                MAX_TRAIN_SMOKE_EFFECTS - usize::try_from(free).expect("native free slots");
            for ordinal in 0..occupied {
                world.spawn(TrainSmokeEffect {
                    started_tick: 0,
                    origin: TrainSmokeWorldPosition {
                        x: 16.0,
                        y: 16.0,
                        z: 10.0,
                        source_tile: TileCoord::new(1, 1),
                    },
                    set: TrainSmokeSet::Steam,
                    sort_ordinal: u8::try_from(ordinal).expect("small occupied pool"),
                });
            }
            world
                .run_system_once(spawn_train_smoke)
                .expect("native pool emission");
            assert_eq!(
                world.resource::<SimWorld>().state.random.state,
                [rng0, rng1],
                "native RNG with limited allocation: {line}"
            );
            assert_eq!(
                world
                    .query_filtered::<Entity, With<TrainSmokeEffect>>()
                    .iter(&world)
                    .count(),
                occupied + usize::try_from(created).expect("native creations"),
                "native creations with limited allocation: {line}"
            );
            count += 1;
        }
        assert_eq!(count, 1944);
    }

    #[test]
    fn diesel_and_electric_effects_reach_last_frame_then_cull() {
        assert_eq!(
            effect_tick_state(TrainSmokeSet::Diesel, 0),
            Some(EffectTickState { frame: 0, rise: 0 })
        );
        assert_eq!(
            effect_tick_state(TrainSmokeSet::Diesel, 33).map(|state| state.frame),
            Some(5)
        );
        assert_eq!(effect_tick_state(TrainSmokeSet::Diesel, 41), None);
        assert_eq!(
            effect_tick_state(TrainSmokeSet::Electric, 16).map(|state| state.frame),
            Some(5)
        );
        assert_eq!(effect_tick_state(TrainSmokeSet::Electric, 17), None);
    }

    #[test]
    fn emission_rejects_off_stopped_wagon_hidden_and_station_states() {
        let mut map = Map::new_flat(4, 4, 0);
        let mut vehicle = running_train(ENGINE_TRAIN_KIRBY);
        assert!(train_smoke_to_emit(&map, &mut vehicle, 0, 0).is_none());
        vehicle.cur_speed = 0;
        assert!(train_smoke_to_emit(&map, &mut vehicle, 0, 2).is_none());
        vehicle.cur_speed = 24;
        vehicle.running = false;
        assert!(train_smoke_to_emit(&map, &mut vehicle, 0, 2).is_none());
        vehicle.running = true;
        vehicle.engine_id = Some(openttdrs_core::ENGINE_WAGON_COAL);
        assert!(train_smoke_to_emit(&map, &mut vehicle, 0, 2).is_none());

        vehicle.engine_id = Some(ENGINE_TRAIN_KIRBY);
        // `ShowVisualEffect` suprime la emisión sólo al alcanzar el techo de
        // entrada de estación, no durante cualquier aproximación.
        vehicle.cached_max_speed = vehicle.cur_speed;
        vehicle.set_station_orders(vec![vehicle.pos]);
        assert!(map.set_kind(vehicle.pos, TileKind::Station).is_ok());
        assert!(train_smoke_to_emit(&map, &mut vehicle, 0, 2).is_none());
    }

    #[test]
    fn steam_resumes_on_track_after_the_departure_gate_resets() {
        let mut map = Map::new_flat(4, 4, 0);
        let mut train = running_train(ENGINE_TRAIN_KIRBY);
        train.depot_leave_cleared = false;
        train.newgrf_tick_counter = 0;
        assert!(map.set_kind(train.pos, TileKind::RailDepot).is_ok());
        assert!(train_smoke_to_emit(&map, &mut train, 0, 2).is_none());
        assert!(map.set_kind(train.pos, TileKind::Rail).is_ok());
        assert_eq!(
            train_smoke_to_emit(&map, &mut train, 0, 2),
            Some(TrainSmokeSet::Steam)
        );
    }

    #[test]
    fn station_gate_only_suppresses_effect_at_entry_speed() {
        let mut map = Map::new_flat(4, 4, 0);
        let mut vehicle = running_train(ENGINE_TRAIN_KIRBY);
        vehicle.set_station_orders(vec![vehicle.pos]);
        assert!(map.set_kind(vehicle.pos, TileKind::Station).is_ok());

        vehicle.cached_max_speed = 48;
        assert_eq!(
            train_smoke_to_emit(&map, &mut vehicle, 0, 2),
            Some(TrainSmokeSet::Steam)
        );
        vehicle.cached_max_speed = vehicle.cur_speed;
        assert!(train_smoke_to_emit(&map, &mut vehicle, 0, 2).is_none());
    }

    #[test]
    fn steam_density_uses_vehicle_tick_counter() {
        let map = Map::new_flat(4, 4, 0);
        let mut vehicle = running_train(ENGINE_TRAIN_KIRBY);
        let engine = vehicle.effective_engine();
        vehicle.newgrf_tick_counter = 0;
        assert_eq!(
            train_smoke_to_emit_with_engine(&map, &mut vehicle, engine, 2),
            Some(TrainSmokeSet::Steam)
        );
        vehicle.newgrf_tick_counter = 1;
        assert!(train_smoke_to_emit_with_engine(&map, &mut vehicle, engine, 2).is_none());
    }

    #[test]
    fn visual_effects_skip_unpowered_electric_train_on_normal_rail() {
        use openttdrs_core::{RailType, set_rail_type_on_tile};

        let mut map = Map::new_flat(4, 4, 0);
        let mut vehicle = running_train(openttdrs_core::engine::ENGINE_TRAIN_SH_30);
        let pos = vehicle.pos;
        map.set_kind(pos, TileKind::Rail).expect("rail kind");
        let rail = set_rail_type_on_tile(map.get(pos).expect("rail tile"), RailType::Rail);
        map.set_tile(pos, rail).expect("normal rail");
        let engine = vehicle.effective_engine();
        let rail_type_props = openttdrs_core::RailTypeRuntimeProps::defaults();

        assert!(!vehicle_has_power_on_current_rail(
            &map,
            &vehicle,
            engine,
            &rail_type_props,
        ));
        assert!(train_smoke_to_emit_with_engine(&map, &mut vehicle, engine, 2).is_none());
        assert!(!advanced_effect_should_emit(
            &map,
            &vehicle,
            engine,
            VehicleVisualEffectKind::Electric,
            2,
        ));

        let electric =
            set_rail_type_on_tile(map.get(pos).expect("normal rail tile"), RailType::Electric);
        map.set_tile(pos, electric).expect("electric rail");
        assert!(vehicle_has_power_on_current_rail(
            &map,
            &vehicle,
            engine,
            &rail_type_props,
        ));
    }

    #[test]
    fn visual_effects_use_newgrf_powered_railtypes_mask() {
        use openttdrs_core::{RailType, rail_type_bit, set_rail_type_on_tile};

        let mut map = Map::new_flat(4, 4, 0);
        let vehicle = running_train(openttdrs_core::engine::ENGINE_TRAIN_SH_30);
        let pos = vehicle.pos;
        map.set_kind(pos, TileKind::Rail).expect("rail kind");
        let rail = set_rail_type_on_tile(map.get(pos).expect("rail tile"), RailType::Rail);
        map.set_tile(pos, rail).expect("normal rail");
        let engine = vehicle.effective_engine();
        let mut rail_type_props = openttdrs_core::RailTypeRuntimeProps::defaults();
        rail_type_props[usize::from(RailType::Electric.as_u8())].powered_mask =
            rail_type_bit(RailType::Rail);

        assert!(vehicle_has_power_on_current_rail(
            &map,
            &vehicle,
            engine,
            &rail_type_props,
        ));
    }

    #[test]
    fn explicit_cb10_can_enable_standard_effect_on_a_wagon() {
        let map = Map::new_flat(4, 4, 0);
        let mut vehicle = running_train(openttdrs_core::ENGINE_WAGON_COAL);
        let mut engine = openttdrs_core::engine::engine_by_id(openttdrs_core::ENGINE_WAGON_COAL)
            .expect("vagón vanilla")
            .clone();
        engine.newgrf_grfid = 0x5649_5355;
        engine.newgrf_local_id = 0;
        engine.vehicle_callback_mask = 1;
        // CB10 type=steam; a default wagon remains disabled below.
        engine.newgrf_runtime = Some(Box::new(callback_literal(0x10)));

        assert_eq!(
            train_smoke_to_emit_with_engine(&map, &mut vehicle, &engine, 2),
            Some(TrainSmokeSet::Steam)
        );

        engine.newgrf_runtime = None;
        assert!(train_smoke_to_emit_with_engine(&map, &mut vehicle, &engine, 2).is_none());
    }
}
