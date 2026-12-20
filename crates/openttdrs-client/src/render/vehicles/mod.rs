mod assets;
mod picking;
mod plugin;
mod pose;
mod spawn;
mod sync;

use bevy::prelude::{Assets, Image, Vec3};
use openttdrs_core::{EngineDef, GameState, VehicleKind};

use crate::state::SimWorld;

/// Identificador reservado para los parents de vehículos del viewport.
///
/// OpenTTD no agrega estos sprites al pase de paisaje cuando prepara una
/// captura limpia; el sorter Bevy usa el mismo identificador para distinguir
/// esa familia antes de asignar slots de profundidad.
pub(crate) const VEHICLE_SORT_SPRITE_ID: u32 = 0xFFFE_0000;

/// The native raster origin includes the train's direction-dependent box.
/// Other vehicle types still use their independent drawing anchors.
#[derive(bevy::prelude::Component)]
pub(crate) struct TrainBody;

pub(crate) use assets::{NewGrfTrainSpriteCache, NewGrfVehicleLayer, TruckHandles};
pub(crate) use picking::pick_vehicle_id_at_world_with_assets;
pub(crate) use plugin::VehicleRenderPlugin;
pub(crate) use pose::{
    vehicle_draw_anchor_from_pose, vehicle_pose_for_construction,
    vehicle_sprite_pos_at_with_catalog, vehicle_world_position_with_catalog,
};
pub(crate) use spawn::spawn_initial_vehicles;
pub(crate) use sync::{
    AircraftRotorSprite, AircraftShadowSprite, ConsistUnitSprite, VehicleCargoLabel, VehicleIndex,
    VehicleSprite,
};

fn engine_in_sim(sim: &SimWorld, engine_id: u16) -> Option<&EngineDef> {
    openttdrs_core::engine_in_catalog(&sim.state.engine_catalog, engine_id)
        .or_else(|| openttdrs_core::engine_by_id(engine_id))
}

/// `EngineImageType` low-byte values passed through Action2 `var 10`.
pub(crate) const VEHICLE_IMAGE_TYPE_ON_MAP: u8 = 0x00;
pub(crate) const VEHICLE_IMAGE_TYPE_IN_DEPOT: u8 = 0x10;
pub(crate) const VEHICLE_IMAGE_TYPE_IN_DETAILS: u8 = 0x11;
pub(crate) const VEHICLE_IMAGE_TYPE_IN_LIST: u8 = 0x12;
pub(crate) const VEHICLE_IMAGE_TYPE_PURCHASE: u8 = 0x20;

/// Capas del rotor que se dibuja en la vista previa de compra.
///
/// El preview no tiene una unidad real para aportar estado de consist, por lo
/// que el resolver usa el scope GUI y frame detenido. Si el motor no publica
/// una vista custom, se conserva el rotor OpenGFX con sus bounds nativos.
#[allow(clippy::too_many_arguments)]
pub(crate) fn aircraft_rotor_preview_layers(
    sim: &SimWorld,
    engine: &EngineDef,
    cache: &mut NewGrfTrainSpriteCache,
    images: &mut Assets<Image>,
    trucks: &TruckHandles,
) -> Vec<NewGrfVehicleLayer> {
    if engine.kind != VehicleKind::Aircraft || !openttdrs_core::aircraft_is_helicopter_def(engine) {
        return Vec::new();
    }
    let (primary, secondary) = vehicle_preview_livery_colours(sim, engine);
    let custom = assets::custom_aircraft_rotor_layers_for_preview(
        engine, sim, primary, secondary, cache, images,
    );
    if !custom.is_empty() {
        return custom;
    }
    let layer = &assets::AIRCRAFT_ROTOR_LAYERS[0];
    vec![NewGrfVehicleLayer {
        handle: trucks.aircraft_rotor(0),
        x_offs: layer.x_offs as i16,
        y_offs: layer.y_offs as i16,
        width: layer.w as u16,
        height: layer.h as u16,
    }]
}

/// Capas del cuerpo custom que se dibuja en la vista previa de compra.
///
/// Devuelve sólo capas NewGRF; el llamador conserva el sprite vanilla como
/// fallback cuando el motor no tiene una vista resoluble.
#[allow(clippy::too_many_arguments)]
pub(crate) fn vehicle_preview_layers(
    sim: &SimWorld,
    engine: &EngineDef,
    cache: &mut NewGrfTrainSpriteCache,
    images: &mut Assets<Image>,
) -> Vec<NewGrfVehicleLayer> {
    let (primary, secondary) = vehicle_preview_livery_colours(sim, engine);
    assets::custom_vehicle_layers_for_preview(engine, sim, primary, secondary, cache, images)
}

/// Capas de una unidad real para las tiras laterales de las ventanas.
///
/// La orientación visual de una tira sigue siendo fija (`DIR_E`), pero la
/// resolución conserva el vehículo real: cargo, consist, callbacks y librea
/// de grupo. El `image_type` mantiene además el contrato GUI de OpenTTD para
/// distinguir lista, depósito, detalles y compra.
pub(crate) fn vehicle_side_layers_for_sim_with_image_type(
    trucks: &TruckHandles,
    sim: &SimWorld,
    vehicle: &openttdrs_core::Vehicle,
    image_type: u8,
    cache: &mut NewGrfTrainSpriteCache,
    images: &mut Assets<Image>,
) -> Vec<NewGrfVehicleLayer> {
    let Some(engine_id) = vehicle.engine_id else {
        return Vec::new();
    };
    if engine_in_sim(sim, engine_id).is_none() {
        return Vec::new();
    }

    // `for_vehicle_with_newgrf_layers` usa la dirección de la pose para
    // seleccionar la vista. Clonar sólo para la orientación evita mutar la
    // simulación y mantiene el id real para todos los scopes Action2.
    let mut side_vehicle = vehicle.clone();
    side_vehicle.direction = openttdrs_core::DIR_E;
    let pose = openttdrs_core::VehiclePose::from_vehicle(&side_vehicle)
        .with_drive_on_right(sim.state.construction.road_drive_on_right());
    trucks.for_vehicle_with_newgrf_layers_and_image_type(
        &side_vehicle,
        pose,
        None,
        Some(vehicle_livery_colour(sim, vehicle)),
        sim,
        cache,
        images,
        image_type,
    )
}

/// Devuelve la librea que OpenTTD usa para un motor todavía no construido.
///
/// `GetEnginePalette` resuelve el esquema de la compañía activa con una
/// unidad nula: no hay grupo ni cabeza de consist, pero sí cuentan la clase,
/// el cargo por defecto y los dos canales de la librea. El cliente recibía
/// antes sólo `company_colour` y repetía ese valor para 2CC, ocultando un
/// secundario personalizado en las previews de compra y de vehículo.
#[must_use]
pub(crate) fn vehicle_preview_livery_colours(
    sim: &SimWorld,
    engine: &EngineDef,
) -> (crate::sprites::CompanyColour, crate::sprites::CompanyColour) {
    let fallback = crate::sprites::CompanyColour::from_u8(sim.state.company_colour);
    let Some(company) = sim
        .state
        .companies
        .iter()
        .find(|company| company.id == sim.state.active_company)
    else {
        return (fallback, fallback);
    };

    let mut preview = openttdrs_core::Vehicle::new(
        0,
        engine.kind,
        openttdrs_core::TileCoord::new(0, 0),
        openttdrs_core::TileCoord::new(0, 0),
    );
    preview.engine_id = Some(engine.id);
    preview.cargo_type = engine.cargo;
    let scheme = openttdrs_core::vehicle_livery_scheme(&preview, engine, None);
    let (primary, secondary) = openttdrs_core::company_livery_colours(company, scheme);
    (
        crate::sprites::CompanyColour::from_u8(primary),
        crate::sprites::CompanyColour::from_u8(secondary),
    )
}

/// Clasifica el avión con el `EngineDef` activo, incluidos motores NewGRF.
fn aircraft_is_helicopter_for(sim: &SimWorld, vehicle: &openttdrs_core::Vehicle) -> bool {
    let engine = vehicle
        .engine_id
        .and_then(|id| engine_in_sim(sim, id))
        .unwrap_or_else(|| vehicle.effective_engine());
    openttdrs_core::aircraft_is_helicopter_def(engine)
}

/// Sólo estos vehículos tienen children estables para `SpriteStack`.
fn vehicle_uses_newgrf_stack(sim: &SimWorld, vehicle: &openttdrs_core::Vehicle) -> bool {
    vehicle
        .engine_id
        .and_then(|id| engine_in_sim(sim, id))
        .is_some_and(|engine| engine.sprite_stack)
}

/// Devuelve la cabeza de un consist sin confiar en que los enlaces cargados
/// desde un SAV sean acíclicos. OpenTTD aplica la librea de la cabeza a todas
/// sus unidades, incluidos vagones y partes articuladas.
fn vehicle_head_id(state: &GameState, vehicle: &openttdrs_core::Vehicle) -> u32 {
    if vehicle.prev_unit.is_none() {
        return vehicle.id;
    }
    let mut current_id = vehicle.id;
    let mut seen = std::collections::HashSet::new();
    while seen.insert(current_id) {
        let Some(current) = vehicle_by_id(state, current_id) else {
            break;
        };
        let Some(previous_id) = current.prev_unit else {
            return current.id;
        };
        current_id = previous_id;
    }
    vehicle.id
}

fn vehicle_by_id(state: &GameState, id: u32) -> Option<&openttdrs_core::Vehicle> {
    state
        .runtime
        .fleet_index
        .slot(id)
        .and_then(|slot| state.vehicles.get(slot))
        .filter(|vehicle| vehicle.id == id)
        .or_else(|| state.vehicles.iter().find(|vehicle| vehicle.id == id))
}

/// Colores de librea que debe usar el renderer para una unidad.
///
/// La prioridad coincide con `GetEngineLivery`: librea explícita del grupo (o
/// de uno de sus padres), esquema por tipo de vehículo si el default está
/// habilitado y, por último, el color por defecto de la compañía.
pub(crate) fn vehicle_livery_colours_for_state(
    state: &GameState,
    vehicle: &openttdrs_core::Vehicle,
) -> (crate::sprites::CompanyColour, crate::sprites::CompanyColour) {
    let fallback = crate::sprites::CompanyColour::from_u8(state.company_colour);
    let Some(company) = state.companies.get(vehicle.owner.index()) else {
        return (fallback, fallback);
    };
    let head_id = vehicle_head_id(state, vehicle);
    let head = if head_id == vehicle.id {
        vehicle
    } else {
        vehicle_by_id(state, head_id).unwrap_or(vehicle)
    };
    let engine = vehicle
        .engine_id
        .and_then(|id| openttdrs_core::engine_in_catalog(&state.engine_catalog, id))
        .or_else(|| vehicle.engine_id.and_then(openttdrs_core::engine_by_id))
        .unwrap_or_else(|| vehicle.effective_engine());
    let parent_engine = (head.id != vehicle.id)
        .then(|| {
            head.engine_id
                .and_then(|id| openttdrs_core::engine_in_catalog(&state.engine_catalog, id))
                .or_else(|| head.engine_id.and_then(openttdrs_core::engine_by_id))
        })
        .flatten();
    let scheme = openttdrs_core::vehicle_livery_scheme(vehicle, engine, parent_engine);
    let (mut primary, mut secondary) = openttdrs_core::company_livery_colours(company, scheme);

    let mut group_id = head.group_id;
    let mut seen = std::collections::HashSet::new();
    while let Some(id) = group_id {
        if !seen.insert(id) {
            break;
        }
        let Some(group) = state.vehicle_groups.iter().find(|group| group.id == id) else {
            break;
        };
        if group.livery_in_use
            & (openttdrs_core::COMPANY_LIVERY_FLAG_PRIMARY
                | openttdrs_core::COMPANY_LIVERY_FLAG_SECONDARY)
            != 0
        {
            primary = group.livery_colour1;
            secondary = group.livery_colour2;
            return (
                crate::sprites::CompanyColour::from_u8(primary),
                crate::sprites::CompanyColour::from_u8(secondary),
            );
        }
        group_id = group.parent;
    }
    (
        crate::sprites::CompanyColour::from_u8(primary),
        crate::sprites::CompanyColour::from_u8(secondary),
    )
}

fn vehicle_livery_colours(
    sim: &SimWorld,
    vehicle: &openttdrs_core::Vehicle,
) -> (crate::sprites::CompanyColour, crate::sprites::CompanyColour) {
    vehicle_livery_colours_for_state(&sim.state, vehicle)
}

pub(crate) fn vehicle_livery_colour_for_state(
    state: &GameState,
    vehicle: &openttdrs_core::Vehicle,
) -> crate::sprites::CompanyColour {
    vehicle_livery_colours_for_state(state, vehicle).0
}

/// Color primario que debe usar el renderer para una unidad.
fn vehicle_livery_colour(
    sim: &SimWorld,
    vehicle: &openttdrs_core::Vehicle,
) -> crate::sprites::CompanyColour {
    vehicle_livery_colours(sim, vehicle).0
}

/// Posición para centrar una vista usando la primera capa que realmente
/// resolverá el renderer, incluidos cuerpos NewGRF definidos sólo en runtime.
///
/// El preview de vehículo comparte el ancla lógica con el mapa, pero su
/// cámara debe conocer también el offset y el tamaño de la capa seleccionada;
/// de lo contrario un `SpriteStack` desplazado queda corrido aunque el mapa
/// lo dibuje correctamente.
#[must_use]
pub(crate) fn vehicle_world_position_with_newgrf(
    sim: &SimWorld,
    trucks: &TruckHandles,
    vehicle: &openttdrs_core::Vehicle,
    cache: &mut NewGrfTrainSpriteCache,
    images: &mut Assets<Image>,
) -> Vec3 {
    let pose = openttdrs_core::extrapolate_vehicle_pose(vehicle, 0.0);
    let layers = trucks.for_vehicle_with_newgrf_layers(
        vehicle,
        pose,
        None,
        Some(vehicle_livery_colour(sim, vehicle)),
        sim,
        cache,
        images,
    );
    if let Some(layer) = layers.first() {
        return pose::vehicle_sprite_pos_at_offsets(
            vehicle,
            &sim.state.map,
            pose,
            f32::from(layer.x_offs),
            f32::from(layer.y_offs),
            f32::from(layer.width),
            f32::from(layer.height),
        );
    }
    vehicle_world_position_with_catalog(vehicle, &sim.state.map, &sim.state.engine_catalog)
}

fn ensure_vehicle_livery_palettes(
    sim: &SimWorld,
    company: &mut crate::render::CompanyColoredSprites,
    images: &mut Assets<Image>,
) {
    for vehicle in &sim.state.vehicles {
        company.ensure_palette(vehicle_livery_colour(sim, vehicle), images);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::VecDeque;

    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use openttdrs_core::prelude::*;
    use openttdrs_core::{
        COMPANY_LIVERY_FLAG_PRIMARY, COMPANY_LIVERY_FLAG_SECONDARY, CargoType, CompanyLivery,
        LIVERY_SCHEME_BUS, LIVERY_SCHEME_DEFAULT, VehicleGroup,
    };

    use assets::vehicle_gfx::{
        AIRCRAFT_ROTOR_LAYERS, BUS_VEHICLE_LAYERS, SHIP_VEHICLE_LAYERS, SHIP_VEHICLE_LAYERS_OIL,
        TRAIN_VEHICLE_LAYERS, TRAIN_WAGON_COAL_LAYERS, TRAIN_WAGON_COAL_LOADED_LAYERS,
        TRAIN_WAGON_PASSENGER_LAYERS,
    };
    use assets::{TruckHandles, vehicle_layers};
    use picking::{pick_vehicle_id_at_world, pick_vehicle_id_at_world_with_newgrf};
    use pose::{
        vehicle_parent_bounds, vehicle_sprite_pos, vehicle_sprite_pos_at,
        vehicle_sprite_pos_at_with_catalog,
    };
    use spawn::{vehicle_cargo_color, vehicle_cargo_label};
    use sync::{VehicleIndex, rebuild_vehicle_index, update_vehicles, vehicle_tint};

    fn sample_vehicle(id: u32) -> Vehicle {
        let dest = TileCoord::new(2, 1);
        let mut v = Vehicle::new(id, VehicleKind::Truck, TileCoord::new(1, 1), dest);
        v.path = VecDeque::from([dest]);
        v.direction = DIR_SW;
        v.engine_id = Some(openttdrs_core::ENGINE_TRUCK_MPS);
        v.cur_speed = 96;
        v
    }

    #[test]
    fn custom_catalog_helicopter_uses_helicopter_classification() {
        let mut sim = SimWorld {
            state: GameState::new(8, 8),
            loaded_file: false,
            ottdmap_extras: None,
        };
        let mut custom = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_AIRCRAFT_DAKOTA)
            .unwrap()
            .clone();
        custom.id = 0x7F01;
        custom.from_newgrf = true;
        custom.is_helicopter = true;
        sim.state.engine_catalog = vec![custom];

        let pos = TileCoord::new(2, 2);
        let mut vehicle = Vehicle::new(1, VehicleKind::Aircraft, pos, pos);
        vehicle.engine_id = Some(0x7F01);

        assert!(aircraft_is_helicopter_for(&sim, &vehicle));
    }

    fn default_handles() -> TruckHandles {
        TruckHandles {
            bus: Default::default(),
            bus_loaded: Default::default(),
            truck: Default::default(),
            truck_loaded: Default::default(),
            ship: Default::default(),
            ship_oil: Default::default(),
            ship_coal: Default::default(),
            ship_ferry: Default::default(),
            aircraft: Default::default(),
            aircraft_fokker: Default::default(),
            aircraft_tricario: Default::default(),
            aircraft_rotor: Default::default(),
            train_groups: Default::default(),
        }
    }

    fn eight_layer_sprite_stack_engine(id: u16, red: u8) -> openttdrs_core::EngineDef {
        use openttdrs_core::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarOp, Action2VarTerm, TrainSpriteAssign,
            TrainSpriteGraphics,
        };

        let literal = |value: u32| Action2VarTerm {
            variable: 0x1A,
            param: None,
            adjust: Action2VarAdjust {
                and_mask: value,
                ..Default::default()
            },
        };
        let mut graphics = TrainSpriteGraphics {
            sets: vec![
                Vec::new(),
                vec![openttdrs_core::DecodedSprite {
                    width: 1,
                    height: 1,
                    x_offs: i16::from(red),
                    y_offs: 0,
                    rgba: vec![red, 0, 0, 255],
                    mask: Vec::new(),
                }],
            ],
            assigns: vec![TrainSpriteAssign {
                local_id: 0,
                set_id: 1,
            }],
            ..Default::default()
        };
        // El bit de continuación permanece encendido para los slots 0..=6 y
        // se apaga en el 7; así el fixture usa los ocho slots estables.
        graphics.action2_var.insert(
            1,
            Action2VarEntry {
                first: Action2VarTerm {
                    variable: 0x10,
                    param: None,
                    adjust: Action2VarAdjust {
                        shift: 8,
                        and_mask: 0xFF,
                        ..Default::default()
                    },
                },
                ops: vec![
                    Action2VarOp {
                        operator: 0x12,
                        rhs: literal(7),
                    },
                    Action2VarOp {
                        operator: 0x12,
                        rhs: literal(0),
                    },
                    Action2VarOp {
                        operator: 0x14,
                        rhs: literal(31),
                    },
                    Action2VarOp {
                        operator: 0x0E,
                        rhs: literal(0x100),
                    },
                ],
                ranges: Vec::new(),
                default: 0,
            },
        );
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        engine.id = id;
        engine.newgrf_local_id = 0;
        engine.variant_parent_id = None;
        engine.newgrf_variant_parent_local_id = None;
        engine.sprite_stack = true;
        engine.newgrf_runtime = Some(Box::new(graphics));
        engine
    }

    fn two_layer_sprite_stack_engine(
        id: u16,
        first_offset: i16,
        second_offset: i16,
    ) -> openttdrs_core::EngineDef {
        use openttdrs_core::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarTerm, TrainSpriteAssign,
            TrainSpriteGraphics,
        };

        let solid = |x_offs| openttdrs_core::DecodedSprite {
            width: 1,
            height: 1,
            x_offs,
            y_offs: 0,
            rgba: vec![255, 0, 0, 255],
            mask: Vec::new(),
        };
        let mut graphics = TrainSpriteGraphics {
            sets: vec![vec![solid(first_offset)], vec![solid(second_offset)]],
            assigns: vec![TrainSpriteAssign {
                local_id: 0,
                set_id: 1,
            }],
            ..Default::default()
        };
        graphics.action2_var.insert(
            1,
            Action2VarEntry {
                first: Action2VarTerm {
                    variable: 0x10,
                    param: None,
                    adjust: Action2VarAdjust {
                        shift: 8,
                        and_mask: 0xFF,
                        ..Default::default()
                    },
                },
                ops: Vec::new(),
                ranges: vec![(0, 0, 0)],
                default: 1,
            },
        );
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        engine.id = id;
        engine.newgrf_local_id = 0;
        engine.variant_parent_id = None;
        engine.newgrf_variant_parent_local_id = None;
        engine.sprite_stack = true;
        engine.newgrf_runtime = Some(Box::new(graphics));
        engine
    }

    #[test]
    fn vehicle_livery_colour_follows_company_scheme_and_group_parent() {
        let mut sim = SimWorld {
            state: openttdrs_core::GameState::new(8, 8),
            loaded_file: false,
            ottdmap_extras: None,
        };
        let mut vehicle = Vehicle::new(
            7,
            VehicleKind::Bus,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        vehicle.owner = CompanyId::PLAYER;
        vehicle.cargo_type = Some(CargoType::Passengers);
        vehicle.group_id = Some(9);
        sim.state.vehicles.push(vehicle);
        sim.state.companies[0].liveries[LIVERY_SCHEME_DEFAULT].in_use = COMPANY_LIVERY_FLAG_PRIMARY;
        sim.state.companies[0].liveries[LIVERY_SCHEME_BUS] = CompanyLivery {
            in_use: COMPANY_LIVERY_FLAG_PRIMARY,
            colour1: 12,
            colour2: 0,
        };
        assert_eq!(
            vehicle_livery_colour(&sim, &sim.state.vehicles[0]).as_u8(),
            12
        );

        let mut parent = VehicleGroup::new(4, "parent");
        parent.livery_in_use = COMPANY_LIVERY_FLAG_PRIMARY;
        parent.livery_colour1 = 5;
        let mut child = VehicleGroup::new(9, "child");
        child.parent = Some(parent.id);
        sim.state.vehicle_groups.extend([parent, child]);
        assert_eq!(
            vehicle_livery_colour(&sim, &sim.state.vehicles[0]).as_u8(),
            5
        );
    }

    #[test]
    fn vehicle_side_layers_use_actual_group_livery() {
        let view = openttdrs_core::DecodedSprite {
            width: 2,
            height: 1,
            x_offs: 0,
            y_offs: 0,
            rgba: vec![120, 120, 120, 255, 120, 120, 120, 255],
            mask: vec![0xC6, 0x50],
        };
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_BUS_MPS)
            .expect("vanilla bus")
            .clone();
        engine.id = openttdrs_core::NEWGRF_ENGINE_ID_BASE + 74;
        engine.from_newgrf = true;
        engine.uses_2cc = true;
        engine.newgrf_views = vec![view.clone()];

        let mut sim = SimWorld {
            state: GameState::new(8, 8),
            loaded_file: false,
            ottdmap_extras: None,
        };
        sim.state.engine_catalog.push(engine);
        let mut group = VehicleGroup::new(9, "grupo azul");
        group.livery_in_use = COMPANY_LIVERY_FLAG_PRIMARY | COMPANY_LIVERY_FLAG_SECONDARY;
        group.livery_colour1 = 4;
        group.livery_colour2 = 9;
        sim.state.vehicle_groups.push(group);
        let mut vehicle = Vehicle::new(
            701,
            VehicleKind::Bus,
            TileCoord::new(2, 2),
            TileCoord::new(3, 2),
        );
        vehicle.engine_id = Some(openttdrs_core::NEWGRF_ENGINE_ID_BASE + 74);
        vehicle.group_id = Some(9);
        sim.state.vehicles.push(vehicle);

        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();
        let handles = default_handles();
        let layers = vehicle_side_layers_for_sim_with_image_type(
            &handles,
            &sim,
            &sim.state.vehicles[0],
            VEHICLE_IMAGE_TYPE_IN_DETAILS,
            &mut cache,
            &mut images,
        );
        let image = images
            .get(&layers.first().expect("group-livery layer").handle)
            .expect("group-livery image");
        assert_eq!(
            image.data.as_deref(),
            Some(openttdrs_core::bake_sprite_two_company_palette(&view, 4, 9).as_slice())
        );
    }

    #[test]
    fn pick_vehicle_prefers_closest_sprite() {
        let mut sim = SimWorld {
            state: openttdrs_core::GameState::new(16, 16),
            loaded_file: false,
            ottdmap_extras: None,
        };
        let on_road = TileCoord::new(4, 4);
        sim.state
            .map
            .set_kind(on_road, TileKind::Road)
            .expect("road tile");
        sim.state
            .vehicles
            .push(Vehicle::new(42, VehicleKind::Bus, on_road, on_road));
        let anchor = vehicle_sprite_pos(&sim.state.vehicles[0], &sim.state.map, 0.0).truncate();
        assert_eq!(pick_vehicle_id_at_world(anchor, &sim), Some(42));
        assert_eq!(
            pick_vehicle_id_at_world(anchor + Vec2::new(200.0, 0.0), &sim),
            None
        );
    }

    #[test]
    fn pick_vehicle_uses_catalog_sprite_offsets() {
        let mut sim = SimWorld {
            state: openttdrs_core::GameState::new(16, 16),
            loaded_file: false,
            ottdmap_extras: None,
        };
        let tile = TileCoord::new(4, 4);
        sim.state
            .map
            .set_kind(tile, TileKind::Road)
            .expect("road tile");

        let mut custom = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_BUS_MPS)
            .expect("vanilla bus")
            .clone();
        custom.id = openttdrs_core::NEWGRF_ENGINE_ID_BASE + 73;
        custom.newgrf_views = vec![openttdrs_core::DecodedSprite {
            width: 80,
            height: 4,
            x_offs: 96,
            y_offs: 0,
            rgba: vec![255; 80 * 4 * 4],
            mask: Vec::new(),
        }];
        sim.state.engine_catalog.push(custom.clone());

        let mut vehicle = Vehicle::new(43, VehicleKind::Bus, tile, tile);
        vehicle.engine_id = Some(custom.id);
        sim.state.vehicles.push(vehicle);

        let vehicle = &sim.state.vehicles[0];
        let pose = openttdrs_core::extrapolate_vehicle_pose(vehicle, 0.0);
        let catalog_pos = vehicle_sprite_pos_at_with_catalog(
            vehicle,
            &sim.state.map,
            pose,
            Some(&sim.state.engine_catalog),
        )
        .truncate();
        let vanilla_pos = vehicle_sprite_pos_at(vehicle, &sim.state.map, pose).truncate();

        assert!(catalog_pos.distance(vanilla_pos) > 34.0);
        assert_eq!(pick_vehicle_id_at_world(catalog_pos, &sim), Some(43));
        assert_eq!(
            pick_vehicle_id_at_world(catalog_pos + Vec2::new(35.0, 0.0), &sim),
            Some(43)
        );
        assert_eq!(
            pick_vehicle_id_at_world(catalog_pos + Vec2::new(41.0, 0.0), &sim),
            Some(43)
        );
        assert_eq!(
            pick_vehicle_id_at_world(catalog_pos + Vec2::new(42.0, 0.0), &sim),
            None
        );
        assert_eq!(pick_vehicle_id_at_world(vanilla_pos, &sim), None);
    }

    #[test]
    fn pick_vehicle_uses_runtime_sprite_offsets() {
        let mut sim = SimWorld {
            state: openttdrs_core::GameState::new(16, 16),
            loaded_file: false,
            ottdmap_extras: None,
        };
        let tile = TileCoord::new(4, 4);
        sim.state
            .map
            .set_kind(tile, TileKind::Rail)
            .expect("rail tile");

        let engine = eight_layer_sprite_stack_engine(0x7F09, 96);
        sim.state.engine_catalog.push(engine.clone());
        let mut vehicle = Vehicle::new(44, VehicleKind::Train, tile, tile);
        vehicle.engine_id = Some(engine.id);
        sim.state.vehicles.push(vehicle);

        let vehicle = &sim.state.vehicles[0];
        let pose = openttdrs_core::extrapolate_vehicle_pose(vehicle, 0.0);
        let vanilla_pos = vehicle_sprite_pos_at(vehicle, &sim.state.map, pose).truncate();
        let handles = default_handles();
        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();
        let runtime_pos =
            vehicle_world_position_with_newgrf(&sim, &handles, vehicle, &mut cache, &mut images)
                .truncate();

        assert!(runtime_pos.distance(vanilla_pos) > 34.0);
        assert_eq!(pick_vehicle_id_at_world(runtime_pos, &sim), None);
        assert_eq!(
            pick_vehicle_id_at_world_with_newgrf(
                runtime_pos,
                &sim,
                &handles,
                &mut cache,
                &mut images,
            ),
            Some(44)
        );
        assert_eq!(
            pick_vehicle_id_at_world_with_newgrf(
                vanilla_pos,
                &sim,
                &handles,
                &mut cache,
                &mut images,
            ),
            None
        );
    }

    #[test]
    fn pick_vehicle_uses_union_of_runtime_sprite_stack_layers() {
        let mut sim = SimWorld {
            state: GameState::new(16, 16),
            loaded_file: false,
            ottdmap_extras: None,
        };
        let tile = TileCoord::new(4, 4);
        sim.state
            .map
            .set_kind(tile, TileKind::Rail)
            .expect("rail tile");

        let engine = two_layer_sprite_stack_engine(0x7F0A, 80, 140);
        sim.state.engine_catalog.push(engine.clone());
        let mut vehicle = Vehicle::new(45, VehicleKind::Train, tile, tile);
        vehicle.engine_id = Some(engine.id);
        sim.state.vehicles.push(vehicle);

        let handles = default_handles();
        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();
        let vehicle = &sim.state.vehicles[0];
        let pose = openttdrs_core::extrapolate_vehicle_pose(vehicle, 0.0);
        let layers = handles.for_vehicle_with_newgrf_layers(
            vehicle,
            pose,
            None,
            None,
            &sim,
            &mut cache,
            &mut images,
        );
        assert_eq!(layers.len(), 2);
        let second_layer_pos = pose::vehicle_sprite_pos_at_offsets(
            vehicle,
            &sim.state.map,
            pose,
            f32::from(layers[1].x_offs),
            f32::from(layers[1].y_offs),
            f32::from(layers[1].width),
            f32::from(layers[1].height),
        )
        .truncate();
        assert_eq!(pick_vehicle_id_at_world(second_layer_pos, &sim), None);
        assert_eq!(
            pick_vehicle_id_at_world_with_newgrf(
                second_layer_pos,
                &sim,
                &handles,
                &mut cache,
                &mut images,
            ),
            Some(45)
        );
    }

    #[test]
    fn vehicle_indices_follow_replacement_without_rebuilding_for_motion() {
        let mut sim = SimWorld::default();
        sim.state.vehicles = vec![sample_vehicle(7), sample_vehicle(3)];
        let mut idx = VehicleIndex::default();
        idx.rebuild_state(&mut sim.state);
        let n = sim.state.runtime.fleet_index.rebuilds();
        sim.state.vehicles[0].pos.x += 1;
        idx.rebuild_state(&mut sim.state);
        assert_eq!(idx.core.rebuilds(), 1);
        assert_eq!(sim.state.runtime.fleet_index.rebuilds(), n);
        sim.state.vehicles.swap(0, 1);
        idx.rebuild_state(&mut sim.state);
        assert_eq!(idx.core.slot(3), Some(0));
        assert_eq!(sim.state.runtime.fleet_index.slot(3), Some(0));
    }

    #[test]
    fn vehicle_index_and_sprite_helpers_work() {
        let mut idx = VehicleIndex::default();
        let v = sample_vehicle(7);
        idx.rebuild(std::slice::from_ref(&v));
        assert_eq!(idx.core.slot(7), Some(0));
        assert_eq!(v.render_direction(), DIR_SW);
        assert_ne!(vehicle_layers(&v)[1].path, vehicle_layers(&v)[3].path);
        assert!(!v.uses_loaded_road_sprite());
        let mut loaded = sample_vehicle(1);
        loaded.cargo = 15;
        assert!(loaded.uses_loaded_road_sprite());
        let mut empty_bus = sample_vehicle(2);
        empty_bus.kind = VehicleKind::Bus;
        let mut loaded_bus = sample_vehicle(3);
        loaded_bus.kind = VehicleKind::Bus;
        loaded_bus.cargo = 15;
        assert!(loaded_bus.uses_loaded_road_sprite());
        assert_ne!(
            vehicle_layers(&empty_bus)[5].path,
            vehicle_layers(&loaded_bus)[5].path
        );
    }

    #[test]
    fn vehicle_tint_amber_when_pbs_stuck() {
        let mut v = sample_vehicle(1);
        v.kind = VehicleKind::Train;
        assert_eq!(vehicle_tint(&v), Color::WHITE);
        v.pbs_stuck = true;
        assert_eq!(vehicle_tint(&v), Color::srgb(1.0, 0.75, 0.35));
    }

    #[test]
    fn vehicle_bounds_match_openttd_kind_extents() {
        let map = Map::new_flat(32, 32, 0);
        let tile = TileCoord::new(8, 8);

        let mut road = Vehicle::new(1, VehicleKind::Bus, tile, tile);
        road.direction = DIR_E;
        let road_bounds = vehicle_parent_bounds(
            &road,
            &map,
            openttdrs_core::VehiclePose::from_vehicle(&road),
        );
        assert_eq!(
            (
                road_bounds.xmax - road_bounds.xmin + 1,
                road_bounds.ymax - road_bounds.ymin + 1,
                road_bounds.zmax - road_bounds.zmin + 1,
            ),
            (3, 3, 6)
        );

        let mut train = Vehicle::new(2, VehicleKind::Train, tile, tile);
        train.direction = DIR_NE;
        train.unit_length = 12;
        let train_bounds = vehicle_parent_bounds(
            &train,
            &map,
            openttdrs_core::VehiclePose::from_vehicle(&train),
        );
        assert_eq!(
            (
                train_bounds.xmax - train_bounds.xmin + 1,
                train_bounds.ymax - train_bounds.ymin + 1,
                train_bounds.zmax - train_bounds.zmin + 1,
            ),
            (12, 3, 6)
        );

        let mut ship = Vehicle::new(3, VehicleKind::Ship, tile, tile);
        ship.direction = DIR_SE;
        ship.ship_rotation = DIR_SE;
        let ship_bounds = vehicle_parent_bounds(
            &ship,
            &map,
            openttdrs_core::VehiclePose::from_vehicle(&ship),
        );
        assert_eq!(
            (
                ship_bounds.xmax - ship_bounds.xmin + 1,
                ship_bounds.ymax - ship_bounds.ymin + 1,
                ship_bounds.zmax - ship_bounds.zmin + 1,
            ),
            (6, 32, 6)
        );

        ship.ship_pos_valid = true;
        ship.ship_x = tile.x * 16 + 12;
        ship.ship_y = tile.y * 16 + 8;
        ship.direction = DIR_NE;
        ship.ship_rotation = DIR_SE;
        ship.ship_rotation_x_pos = Some(tile.x * 16 + 8);
        ship.ship_rotation_y_pos = Some(tile.y * 16 + 8);
        let rotating_ship_bounds = vehicle_parent_bounds(
            &ship,
            &map,
            openttdrs_core::VehiclePose::from_vehicle(&ship),
        );
        assert_eq!(
            (
                rotating_ship_bounds.xmin,
                rotating_ship_bounds.ymin,
                rotating_ship_bounds.xmax,
                rotating_ship_bounds.ymax,
            ),
            (133, 120, 138, 151),
            "el bounds debe conservar el ancla previa mientras el barco gira"
        );

        let mut aircraft = Vehicle::new(4, VehicleKind::Aircraft, tile, tile);
        aircraft.aircraft_phase = openttdrs_core::AircraftPhase::Flying;
        let aircraft_bounds = vehicle_parent_bounds(
            &aircraft,
            &map,
            openttdrs_core::VehiclePose::from_vehicle(&aircraft),
        );
        assert_eq!(
            (
                aircraft_bounds.xmax - aircraft_bounds.xmin + 1,
                aircraft_bounds.ymax - aircraft_bounds.ymin + 1,
                aircraft_bounds.zmax - aircraft_bounds.zmin + 1,
            ),
            (24, 24, 5)
        );
        let aircraft_ground_z = aircraft_bounds.zmin;
        aircraft.altitude = openttdrs_core::aircraft_movement::AIRCRAFT_CRUISE_ALTITUDE;
        let airborne_bounds = vehicle_parent_bounds(
            &aircraft,
            &map,
            openttdrs_core::VehiclePose::from_vehicle(&aircraft),
        );
        assert_eq!(
            airborne_bounds.zmin - aircraft_ground_z,
            i32::from(openttdrs_core::aircraft_movement::AIRCRAFT_CRUISE_ALTITUDE)
                * i32::from(openttdrs_core::TILE_PIXEL_HEIGHT)
        );
    }

    #[test]
    fn newgrf_offsets_are_used_for_road_ship_and_aircraft_sprites() {
        let map = Map::new_flat(32, 32, 0);
        let cases = [
            (VehicleKind::Bus, openttdrs_core::ENGINE_BUS_MPS),
            (VehicleKind::Ship, openttdrs_core::ENGINE_SHIP_MPS),
            (
                VehicleKind::Aircraft,
                openttdrs_core::ENGINE_AIRCRAFT_DAKOTA,
            ),
        ];
        for (kind, engine_id) in cases {
            let tile = TileCoord::new(8, 8);
            let mut vehicle = Vehicle::new(10, kind, tile, tile);
            vehicle.engine_id = Some(engine_id);
            let mut engine = openttdrs_core::engine_by_id(engine_id)
                .expect("motor vanilla de fixture")
                .clone();
            engine.newgrf_views = vec![openttdrs_core::DecodedSprite {
                width: 4,
                height: 4,
                x_offs: 20,
                y_offs: 18,
                rgba: vec![255; 4 * 4 * 4],
                mask: Vec::new(),
            }];
            let vanilla = vehicle_sprite_pos(&vehicle, &map, 0.0);
            let custom = vehicle_sprite_pos_at_with_catalog(
                &vehicle,
                &map,
                openttdrs_core::VehiclePose::from_vehicle(&vehicle),
                Some(std::slice::from_ref(&engine)),
            );
            assert_ne!(
                (vanilla.x, vanilla.y),
                (custom.x, custom.y),
                "offset NewGRF ignorado para {kind:?}"
            );
        }
    }

    #[test]
    fn train_crosses_rail_bridge_without_visual_jump() {
        let mut map = Map::new_flat(16, 8, 0);
        let west = TileCoord::new(3, 3);
        let east = TileCoord::new(10, 3);
        for x in 4..10 {
            map.set_kind(TileCoord::new(x, 3), TileKind::Water)
                .expect("agua bajo el puente");
        }
        let mut state = GameState::from_map(map);
        apply_command(
            &mut state,
            &openttdrs_core::Command::PlaceRailBridge(
                west,
                east,
                openttdrs_core::BridgeType::Wooden,
            ),
        )
        .expect("puente ferroviario");
        let mut train = Vehicle::new(1, VehicleKind::Train, west, east);
        train.path = VecDeque::from([east]);
        train.direction = openttdrs_core::DIR_SW;
        train.rail_pixel = 8;
        let height =
            openttdrs_core::bridge_height_for_ramp(&state.map, west).expect("altura de la rampa");
        for offset in 0..7_u16 {
            train.train_span_offset = offset;
            let pose = openttdrs_core::VehiclePose::from_vehicle(&train);
            let (anchor, z, x, y) = vehicle_draw_anchor_from_pose(&train, &state.map, pose);
            assert_eq!((x, y), (west.x + i32::from(offset), west.y));
            assert_eq!(train.pos, west);
            if offset > 0 {
                let expected = crate::iso::road_vehicle_tile_anchor(x, y, 8., 8., 0.);
                assert_eq!(anchor, expected);
                assert_eq!(z, height);
            }
        }
    }

    #[test]
    fn helicopter_rotor_sprite_set_is_complete_and_positioned_above_shadow() {
        assert_eq!(AIRCRAFT_ROTOR_LAYERS.len(), 4);
        for layer in AIRCRAFT_ROTOR_LAYERS {
            let file_name = layer.path.rsplit('/').next().expect("path de sprite");
            assert!(
                crate::sprites::TILE_ATLAS_NAMES
                    .binary_search_by(|(name, _)| (*name).cmp(file_name))
                    .is_ok(),
                "sprite ausente del atlas versionado: {file_name}"
            );
            assert!(layer.w > 0.0 && layer.h > 0.0);
        }

        let map = Map::new_flat(4, 4, 0);
        let pos = TileCoord::new(1, 1);
        let mut heli = Vehicle::new(1, VehicleKind::Aircraft, pos, pos);
        heli.engine_id = Some(openttdrs_core::ENGINE_AIRCRAFT_TRICARIO);
        heli.altitude = 8;
        let pose = openttdrs_core::VehiclePose::from_vehicle(&heli);
        let body = &vehicle_layers(&heli)[0];
        let shadow = pose::aircraft_aux_sprite_pos_at(&heli, &map, pose, body, false, 0.85);
        let rotor = pose::aircraft_aux_sprite_pos_at(
            &heli,
            &map,
            pose,
            &AIRCRAFT_ROTOR_LAYERS[1],
            true,
            1.1,
        );
        assert!(rotor.y > shadow.y);
        assert!(rotor.z > shadow.z);
    }

    #[test]
    fn stopped_train_in_rail_depot_is_hidden_from_pick() {
        let mut sim = SimWorld {
            state: openttdrs_core::GameState::new(16, 16),
            loaded_file: false,
            ottdmap_extras: None,
        };
        let depot = TileCoord::new(5, 5);
        sim.state
            .map
            .set_kind(depot, TileKind::RailDepot)
            .expect("rail depot");
        let mut train = Vehicle::new(9, VehicleKind::Train, depot, depot);
        train.running = false;
        sim.state.vehicles.push(train);
        let anchor = vehicle_sprite_pos(&sim.state.vehicles[0], &sim.state.map, 0.0).truncate();
        let pose = openttdrs_core::extrapolate_vehicle_pose(&sim.state.vehicles[0], 0.0);
        assert!(openttdrs_core::vehicle_hidden_from_view(
            &sim.state.map,
            &sim.state.vehicles[0],
            pose.pos,
            pose.progress
        ));
        assert_eq!(pick_vehicle_id_at_world(anchor, &sim), None);
    }

    #[test]
    fn rebuild_and_update_systems_run() {
        let mut sim = SimWorld {
            state: GameState::new(4, 4),
            loaded_file: false,
            ottdmap_extras: None,
        };
        sim.state.vehicles.push(sample_vehicle(11));
        let mut custom = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRUCK_MPS)
            .expect("vanilla truck")
            .clone();
        custom.id = openttdrs_core::NEWGRF_ENGINE_ID_BASE + 74;
        custom.newgrf_views = vec![openttdrs_core::DecodedSprite {
            width: 4,
            height: 4,
            x_offs: 96,
            y_offs: 0,
            rgba: vec![255; 4 * 4 * 4],
            mask: Vec::new(),
        }];
        sim.state.engine_catalog.push(custom.clone());
        sim.state.vehicles[0].engine_id = Some(custom.id);

        let mut world = World::new();
        world.insert_resource(sim);
        world.insert_resource(crate::simulation::SimClock::default());
        world.insert_resource(default_handles());
        world.insert_resource(crate::render::CompanyColoredSprites::default());
        world.insert_resource(VehicleIndex::default());
        world.insert_resource(crate::render::NewGrfTrainSpriteCache::default());
        world.init_resource::<Assets<Image>>();

        world.spawn((
            sync::VehicleSprite(11),
            Transform::default(),
            Sprite::default(),
            Visibility::Visible,
        ));
        world.spawn((
            sync::VehicleCargoLabel(11),
            Transform::default(),
            Text2d::new(""),
            TextColor(Color::WHITE),
            Visibility::Visible,
        ));

        world.run_system_once(rebuild_vehicle_index).unwrap();
        assert_eq!(
            world
                .resource::<SimWorld>()
                .state
                .runtime
                .fleet_index
                .slot(11),
            Some(0)
        );
        world.run_system_once(update_vehicles).unwrap();

        let mut labels = world.query_filtered::<&Text2d, With<sync::VehicleCargoLabel>>();
        assert_eq!(labels.single(&world).unwrap().to_string(), "ANY 0/20");
        let vehicle_pos = world
            .query_filtered::<&Transform, With<sync::VehicleSprite>>()
            .single(&world)
            .unwrap()
            .translation;
        let label_pos = world
            .query_filtered::<&Transform, With<sync::VehicleCargoLabel>>()
            .single(&world)
            .unwrap()
            .translation;
        assert_eq!(
            label_pos,
            Vec3::new(vehicle_pos.x, vehicle_pos.y + 21.0, vehicle_pos.z + 0.35),
            "la etiqueta debe seguir la posición de la capa custom"
        );
    }

    #[test]
    fn aircraft_shadow_reuses_custom_body_layer() {
        use openttdrs_core::newgrf_sprites::{
            DecodedSprite, TrainSpriteAssign, TrainSpriteGraphics,
        };

        let mut state = GameState::new(8, 8);
        let mut custom = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_AIRCRAFT_DAKOTA)
            .expect("vanilla aircraft")
            .clone();
        custom.id = 0x7F08;
        custom.from_newgrf = true;
        custom.newgrf_grfid = 0x5348_444F;
        custom.newgrf_local_id = 0;
        custom.newgrf_runtime = Some(Box::new(TrainSpriteGraphics {
            sets: vec![vec![DecodedSprite {
                width: 2,
                height: 2,
                x_offs: 32,
                y_offs: 4,
                rgba: vec![
                    17, 33, 49, 255, 17, 33, 49, 255, 17, 33, 49, 255, 17, 33, 49, 255,
                ],
                mask: Vec::new(),
            }]],
            assigns: vec![TrainSpriteAssign {
                local_id: 0,
                set_id: 0,
            }],
            ..Default::default()
        }));
        state.engine_catalog.push(custom.clone());
        let pos = TileCoord::new(2, 2);
        let mut aircraft = Vehicle::new(11, VehicleKind::Aircraft, pos, pos);
        aircraft.engine_id = Some(custom.id);
        state.vehicles.push(aircraft);

        let mut world = World::new();
        world.insert_resource(SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        });
        world.insert_resource(crate::simulation::SimClock::default());
        world.insert_resource(default_handles());
        world.insert_resource(crate::render::CompanyColoredSprites::default());
        world.insert_resource(VehicleIndex::default());
        world.insert_resource(NewGrfTrainSpriteCache::default());
        world.init_resource::<Assets<Image>>();

        let body = world
            .spawn((
                sync::VehicleSprite(11),
                Transform::default(),
                Sprite::default(),
                Visibility::Visible,
            ))
            .id();
        let shadow = world
            .spawn((
                sync::AircraftShadowSprite(11),
                Transform::default(),
                Sprite::default(),
                Visibility::Visible,
            ))
            .id();

        world.run_system_once(rebuild_vehicle_index).unwrap();
        world.run_system_once(update_vehicles).unwrap();

        let body_sprite = world.entity(body).get::<Sprite>().expect("body sprite");
        let shadow_sprite = world.entity(shadow).get::<Sprite>().expect("shadow sprite");
        assert_eq!(body_sprite.image, shadow_sprite.image);
        let body_pos = world.entity(body).get::<Transform>().expect("body pos");
        let shadow_pos = world.entity(shadow).get::<Transform>().expect("shadow pos");
        assert_eq!(body_pos.translation.x, shadow_pos.translation.x);
        assert_eq!(body_pos.translation.y, shadow_pos.translation.y);
    }

    #[test]
    fn stable_vehicle_sync_keeps_the_viewport_sorter_idle() {
        use crate::render::viewport_sort::ParentSpriteBounds;
        use crate::render::{
            ViewportSortableChild, ViewportSortableChildDepthWindows, ViewportSortableParent,
            sort_viewport_sortable_parents, sync_viewport_sortable_children,
        };

        let mut sim = SimWorld {
            state: GameState::new(4, 4),
            loaded_file: false,
            ottdmap_extras: None,
        };
        sim.state.vehicles.push(sample_vehicle(11));

        let mut world = World::new();
        world.insert_resource(sim);
        world.insert_resource(crate::simulation::SimClock::default());
        world.insert_resource(default_handles());
        world.insert_resource(crate::render::CompanyColoredSprites::default());
        world.insert_resource(VehicleIndex::default());
        world.insert_resource(crate::render::NewGrfTrainSpriteCache::default());
        world.init_resource::<Assets<Image>>();
        world.init_resource::<ViewportSortableChildDepthWindows>();

        let vehicle = world
            .spawn((
                sync::VehicleSprite(11),
                Transform::default(),
                Sprite::default(),
                Visibility::Visible,
                ViewportSortableParent {
                    sprite_id: 0,
                    bounds: ParentSpriteBounds::new(0, 0, 0, 0, 0, 0),
                    insertion_key: 0,
                    source_depth: 0.0,
                },
            ))
            .id();

        world.run_system_once(rebuild_vehicle_index).unwrap();
        world.run_system_once(update_vehicles).unwrap();
        let initial_parent = *world
            .entity(vehicle)
            .get::<ViewportSortableParent>()
            .unwrap();

        // Esta caja inmediatamente anterior hace que la primera ejecución
        // intercambie los slots de profundidad del vehículo y del blocker.
        // Así el test detecta si un sync estable restaura erróneamente la Z
        // fuente antes de que el fast path pueda devolver temprano.
        world.spawn((
            ViewportSortableParent {
                sprite_id: 9_999,
                bounds: ParentSpriteBounds::new(
                    initial_parent.bounds.xmin - 1,
                    initial_parent.bounds.ymin - 1,
                    initial_parent.bounds.zmin - 1,
                    initial_parent.bounds.xmax - 1,
                    initial_parent.bounds.ymax - 1,
                    initial_parent.bounds.zmax - 1,
                ),
                insertion_key: initial_parent.insertion_key + 1,
                source_depth: initial_parent.source_depth + 0.000_5,
            },
            Transform::from_xyz(0.0, 0.0, initial_parent.source_depth + 0.000_5),
        ));
        let child = world
            .spawn((
                ViewportSortableChild {
                    parent: vehicle,
                    source_depth: initial_parent.source_depth + 0.000_1,
                },
                Transform::default(),
            ))
            .id();

        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                update_vehicles,
                sort_viewport_sortable_parents,
                sync_viewport_sortable_children,
            )
                .chain(),
        );
        schedule.run(&mut world);

        let sorted_vehicle_depth = world
            .entity(vehicle)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        let sorted_child_depth = world
            .entity(child)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        assert!(
            sorted_vehicle_depth > initial_parent.source_depth,
            "el fixture debe entrar por el sorter antes de comprobar el fast path"
        );
        assert!((sorted_child_depth - sorted_vehicle_depth - 0.000_1).abs() < 1e-6);
        assert_eq!(
            world
                .resource::<ViewportSortableChildDepthWindows>()
                .sort_runs,
            1
        );

        for _ in 0..3 {
            schedule.run(&mut world);
        }

        assert_eq!(
            world
                .resource::<ViewportSortableChildDepthWindows>()
                .sort_runs,
            1,
            "un vehículo pausado y estable no debe volver a entrar al sorter"
        );
        assert_eq!(
            world
                .entity(vehicle)
                .get::<Transform>()
                .unwrap()
                .translation
                .z,
            sorted_vehicle_depth,
            "el sync no puede restaurar la profundidad fuente ya ordenada"
        );
        assert_eq!(
            world
                .entity(child)
                .get::<Transform>()
                .unwrap()
                .translation
                .z,
            sorted_child_depth,
            "el child debe conservar su relación con el parent estable"
        );

        world.resource_mut::<SimWorld>().state.vehicles[0].pos = TileCoord::new(2, 1);
        schedule.run(&mut world);

        let moved_parent = world
            .entity(vehicle)
            .get::<ViewportSortableParent>()
            .unwrap();
        let moved_vehicle_depth = world
            .entity(vehicle)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        let moved_child_depth = world
            .entity(child)
            .get::<Transform>()
            .unwrap()
            .translation
            .z;
        assert_ne!(moved_parent.bounds, initial_parent.bounds);
        assert_eq!(
            world
                .resource::<ViewportSortableChildDepthWindows>()
                .sort_runs,
            2,
            "un cambio real de pose debe invalidar y ejecutar el sorter"
        );
        assert!(
            (moved_child_depth
                - (initial_parent.source_depth
                    + 0.000_1
                    + (moved_vehicle_depth - moved_parent.source_depth)))
                .abs()
                < 1e-6,
            "el child debe seguir la profundidad resuelta del parent tras moverse"
        );

        {
            let mut sim = world.resource_mut::<SimWorld>();
            let depot = {
                let vehicle = &mut sim.state.vehicles[0];
                vehicle.running = false;
                vehicle.pos
            };
            sim.state.map.set_kind(depot, TileKind::RoadDepot).unwrap();
        }
        schedule.run(&mut world);
        assert_eq!(
            *world.entity(vehicle).get::<Visibility>().unwrap(),
            Visibility::Hidden
        );
        assert_eq!(
            world
                .resource::<ViewportSortableChildDepthWindows>()
                .sort_runs,
            3,
            "ocultar el vehículo debe invalidar el sort exactamente una vez"
        );

        schedule.run(&mut world);
        assert_eq!(
            world
                .resource::<ViewportSortableChildDepthWindows>()
                .sort_runs,
            3,
            "un vehículo oculto estable tampoco puede invalidar el sorter"
        );
    }

    #[test]
    fn newgrf_train_sprite_cache_and_pos_use_decoded_views() {
        use crate::sprites::CompanyColour;
        use openttdrs_core::apply_newgrf_vehicles_trains;
        use openttdrs_core::extrapolate_vehicle_pose;
        use openttdrs_core::newgrf_actions::build_action0_train_payload;
        use openttdrs_core::newgrf_sprites::build_grf_v2_train_with_preview_sprite;

        let a0 = build_action0_train_payload(1960, 100, 800, "InWorld Loco");
        let mut indices = vec![0u8; 8 * 8];
        for y in 2..6 {
            for x in 2..6 {
                indices[y * 8 + x] = 174;
            }
        }
        let bytes = build_grf_v2_train_with_preview_sprite(
            &a0,
            0,
            8,
            8,
            &indices,
            [b'T', b'I', 0, 1],
            "tinworld",
        );
        let dir = tempfile::tempdir().expect("tmp");
        std::fs::write(dir.path().join("tinworld.grf"), &bytes).expect("write grf");
        let mut state = GameState::new(8, 8);
        state
            .newgrf_stack
            .push(openttdrs_core::NewGrfEntry::new("tinworld.grf", 1));
        apply_newgrf_vehicles_trains(&mut state, &[dir.path()]);
        let eng = state
            .engine_catalog
            .iter()
            .find(|e| e.from_newgrf)
            .expect("newgrf engine")
            .clone();
        assert!(!eng.newgrf_views.is_empty());

        let mut images = Assets::<Image>::default();
        let mut cache = NewGrfTrainSpriteCache::default();
        let handle = cache
            .handle_for(&eng, 0, CompanyColour::DarkBlue, &mut images)
            .expect("newgrf texture");
        let handle_again = cache
            .handle_for(&eng, 3, CompanyColour::DarkBlue, &mut images)
            .expect("reuse single view");
        assert_eq!(handle, handle_again);
        assert_eq!(cache.len(), 1);

        let mut v = sample_vehicle(99);
        v.kind = VehicleKind::Train;
        v.engine_id = Some(eng.id);
        let pose = extrapolate_vehicle_pose(&v, 0.0);
        let map = &state.map;
        let pos_vanilla = vehicle_sprite_pos_at(&v, map, pose);
        let pos_newgrf =
            vehicle_sprite_pos_at_with_catalog(&v, map, pose, Some(&state.engine_catalog));
        assert_ne!(
            (pos_vanilla.x, pos_vanilla.y),
            (pos_newgrf.x, pos_newgrf.y),
            "offsets NewGRF deben mover el sprite vs OpenGFX"
        );
        let pos_camera = vehicle_world_position_with_catalog(&v, map, &state.engine_catalog);
        let pos_vanilla_camera = vehicle_sprite_pos_at(&v, map, pose);
        assert_ne!(
            (pos_camera.x, pos_camera.y),
            (pos_vanilla_camera.x, pos_vanilla_camera.y),
            "la cámara debe usar los offsets del catálogo NewGRF"
        );

        let sim = SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        };
        let trucks = default_handles();
        let selected = trucks
            .for_vehicle_with_newgrf_layers(&v, pose, None, None, &sim, &mut cache, &mut images)
            .into_iter()
            .next()
            .expect("newgrf layer");
        assert_eq!(selected.handle, handle);
    }

    #[test]
    fn vehicle_preview_layers_resolve_runtime_body_sprite_stack() {
        let engine = eight_layer_sprite_stack_engine(0x7F04, 42);
        let mut state = GameState::new(8, 8);
        state.engine_catalog.push(engine.clone());
        let mut vehicle = Vehicle::new(
            700,
            VehicleKind::Train,
            TileCoord::new(2, 2),
            TileCoord::new(3, 2),
        );
        vehicle.engine_id = Some(engine.id);
        state.vehicles.push(vehicle);
        let sim = SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        };
        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();

        let layers = vehicle_preview_layers(&sim, &engine, &mut cache, &mut images);

        assert_eq!(layers.len(), 8);
        assert_eq!(layers[0].x_offs, 42);
        assert_eq!(layers[7].x_offs, 42);
        assert_eq!(
            images.get(&layers[0].handle).unwrap().data.as_deref(),
            Some(&[42, 0, 0, 255][..])
        );

        let vehicle = &sim.state.vehicles[0];
        let runtime_pos = vehicle_world_position_with_newgrf(
            &sim,
            &default_handles(),
            vehicle,
            &mut cache,
            &mut images,
        );
        let fallback_pos =
            vehicle_world_position_with_catalog(vehicle, &sim.state.map, &sim.state.engine_catalog);
        assert_ne!(
            (runtime_pos.x, runtime_pos.y),
            (fallback_pos.x, fallback_pos.y),
            "la cámara debe adoptar los offsets del cuerpo runtime"
        );

        let pose = openttdrs_core::extrapolate_vehicle_pose(vehicle, 0.0);
        let expected_pos =
            pose::vehicle_sprite_pos_at_offsets(vehicle, &sim.state.map, pose, 42.0, 0.0, 1.0, 1.0);
        assert_eq!(runtime_pos, expected_pos);
    }

    #[test]
    fn vehicle_preview_uses_secondary_company_livery_for_2cc() {
        let view = openttdrs_core::DecodedSprite {
            width: 2,
            height: 1,
            x_offs: 0,
            y_offs: 0,
            rgba: vec![120, 120, 120, 255, 120, 120, 120, 255],
            mask: vec![0xC6, 0x50],
        };
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_BUS_MPS)
            .expect("vanilla bus")
            .clone();
        engine.id = 0x7F05;
        engine.from_newgrf = true;
        engine.uses_2cc = true;
        engine.newgrf_views = vec![view.clone()];

        let mut state = GameState::new(8, 8);
        state.companies[0].liveries[openttdrs_core::LIVERY_SCHEME_DEFAULT] = CompanyLivery {
            in_use: COMPANY_LIVERY_FLAG_PRIMARY | COMPANY_LIVERY_FLAG_SECONDARY,
            colour1: 2,
            colour2: 9,
        };
        state.engine_catalog.push(engine.clone());
        let sim = SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        };
        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();

        let layers = vehicle_preview_layers(&sim, &engine, &mut cache, &mut images);
        let image = images
            .get(&layers.first().expect("2CC preview layer").handle)
            .expect("preview image");
        assert_eq!(
            image.data.as_deref(),
            Some(openttdrs_core::bake_sprite_two_company_palette(&view, 2, 9).as_slice())
        );
        assert_ne!(
            image.data.as_deref(),
            Some(openttdrs_core::bake_sprite_two_company_palette(&view, 2, 2).as_slice())
        );
    }

    #[test]
    fn newgrf_runtime_cache_deduplicates_resolved_images_across_contexts() {
        use crate::sprites::CompanyColour;
        use openttdrs_core::newgrf_sprites::{TrainSpriteAssign, TrainSpriteGraphics};

        let shared_view = |x_offs, y_offs| openttdrs_core::DecodedSprite {
            width: 2,
            height: 1,
            x_offs,
            y_offs,
            rgba: vec![255, 255, 255, 255, 255, 255, 255, 255],
            // Primario (C6) y secundario (50), para verificar también 2CC.
            mask: vec![0xC6, 0x50],
        };
        let distinct_view = openttdrs_core::DecodedSprite {
            width: 1,
            height: 1,
            x_offs: 9,
            y_offs: 3,
            rgba: vec![40, 80, 120, 255],
            mask: vec![0xC6],
        };
        let runtime = TrainSpriteGraphics {
            sets: vec![vec![shared_view(-3, 4), shared_view(7, -5), distinct_view]],
            assigns: vec![TrainSpriteAssign {
                local_id: 0,
                set_id: 0,
            }],
            ..Default::default()
        };
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        engine.newgrf_local_id = 0;
        engine.newgrf_runtime = Some(Box::new(runtime));

        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();
        {
            let mut first_handle = None;
            // Ninguna de estas entradas interviene en el Action2 fijo. Antes,
            // cada combinación terminaba en una clave runtime distinta.
            for age in 0..100_u32 {
                for speed in [0_u32, 48, 96] {
                    let mut ctx = openttdrs_core::Action2EvalCtx::default();
                    ctx.vars.insert(0xB4, speed);
                    ctx.relative_vars.insert((0, 0xC0), age);
                    ctx.random_bits = age << 8 | speed;
                    ctx.vehicle_palette_generation = age;
                    let layer = cache
                        .handles_for_runtime(
                            &engine,
                            0,
                            None,
                            CompanyColour::DarkBlue,
                            &mut ctx,
                            &mut images,
                        )
                        .into_iter()
                        .next()
                        .expect("runtime layer");
                    if let Some(first) = &first_handle {
                        assert_eq!(&layer.handle, first);
                    } else {
                        first_handle = Some(layer.handle);
                    }
                }
            }
            let first_handle = first_handle.expect("first runtime image");
            let metrics = cache.metrics(&images);
            assert_eq!(metrics.entries, 1);
            assert_eq!(metrics.bytes, 8);
            assert_eq!(metrics.hits, 299);
            assert_eq!(metrics.misses, 1);
            assert_eq!(images.len(), 1);

            let mut ctx = openttdrs_core::Action2EvalCtx::default();
            let same_raster_different_offset = cache
                .handles_for_runtime(
                    &engine,
                    1,
                    None,
                    CompanyColour::DarkBlue,
                    &mut ctx,
                    &mut images,
                )
                .into_iter()
                .next()
                .expect("second runtime layer");
            assert_eq!(same_raster_different_offset.handle, first_handle);
            assert_eq!(same_raster_different_offset.x_offs, 7);
            assert_eq!(same_raster_different_offset.y_offs, -5);
            assert_eq!(same_raster_different_offset.width, 2);
            assert_eq!(same_raster_different_offset.height, 1);

            let distinct_selection = cache
                .handles_for_runtime(
                    &engine,
                    2,
                    None,
                    CompanyColour::DarkBlue,
                    &mut ctx,
                    &mut images,
                )
                .into_iter()
                .next()
                .expect("distinct runtime layer");
            assert_ne!(distinct_selection.handle, first_handle);
            assert_eq!(distinct_selection.x_offs, 9);
            assert_eq!(distinct_selection.y_offs, 3);
            assert_eq!(distinct_selection.width, 1);
            assert_eq!(distinct_selection.height, 1);

            let red = cache
                .handles_for_runtime(&engine, 0, None, CompanyColour::Red, &mut ctx, &mut images)
                .into_iter()
                .next()
                .expect("red runtime layer");
            assert_ne!(red.handle, first_handle);

            let palette_red = cache
                .handles_for_runtime_with_override(
                    &engine,
                    0,
                    None,
                    CompanyColour::DarkBlue,
                    CompanyColour::DarkBlue,
                    None,
                    Some(775 + u16::from(CompanyColour::Red.as_u8())),
                    &[],
                    &mut ctx,
                    &mut images,
                )
                .into_iter()
                .next()
                .expect("company palette layer");
            assert_eq!(palette_red.handle, red.handle);

            let crash = cache
                .handles_for_runtime_with_override(
                    &engine,
                    0,
                    None,
                    CompanyColour::DarkBlue,
                    CompanyColour::DarkBlue,
                    None,
                    Some(804),
                    &[],
                    &mut ctx,
                    &mut images,
                )
                .into_iter()
                .next()
                .expect("crash layer");
            assert_ne!(crash.handle, first_handle);

            let twocc_dark_blue = cache
                .handles_for_runtime_with_override(
                    &engine,
                    0,
                    None,
                    CompanyColour::Red,
                    CompanyColour::DarkBlue,
                    None,
                    Some(openttdrs_core::TWOCC_PALETTE_BASE + 4),
                    &[],
                    &mut ctx,
                    &mut images,
                )
                .into_iter()
                .next()
                .expect("2CC dark-blue layer");
            let twocc_green = cache
                .handles_for_runtime_with_override(
                    &engine,
                    0,
                    None,
                    CompanyColour::Red,
                    CompanyColour::Green,
                    None,
                    Some(openttdrs_core::TWOCC_PALETTE_BASE + 4 + 6 * 16),
                    &[],
                    &mut ctx,
                    &mut images,
                )
                .into_iter()
                .next()
                .expect("2CC green layer");
            assert_ne!(twocc_dark_blue.handle, twocc_green.handle);
        }

        cache.clear();
        let cleared = cache.metrics(&images);
        assert_eq!(cleared.entries, 0);
        assert_eq!(cleared.bytes, 0);
        assert_eq!(cleared.hits, 0);
        assert_eq!(cleared.misses, 0);
    }

    #[test]
    fn newgrf_sprite_stack_resolves_var10_layers() {
        use crate::sprites::CompanyColour;
        use assets::NewGrfVehicleLayer;
        use openttdrs_core::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarTerm, TrainSpriteAssign,
            TrainSpriteGraphics,
        };

        let solid = |red| openttdrs_core::DecodedSprite {
            width: 1,
            height: 1,
            x_offs: i16::from(red),
            y_offs: 0,
            rgba: vec![red, 0, 0, 255],
            mask: Vec::new(),
        };
        let mut graphics = TrainSpriteGraphics {
            sets: vec![vec![solid(10)], vec![solid(20)]],
            assigns: vec![TrainSpriteAssign {
                local_id: 0,
                set_id: 1,
            }],
            ..Default::default()
        };
        graphics.action2_var.insert(
            1,
            Action2VarEntry {
                first: Action2VarTerm {
                    variable: 0x10,
                    param: None,
                    adjust: Action2VarAdjust {
                        shift: 8,
                        and_mask: 0xFF,
                        ..Default::default()
                    },
                },
                ops: Vec::new(),
                ranges: vec![(0, 0, 0)],
                default: 1,
            },
        );
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        engine.newgrf_local_id = 0;
        engine.sprite_stack = true;
        engine.newgrf_runtime = Some(Box::new(graphics));

        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();
        let mut ctx = openttdrs_core::Action2EvalCtx::default();
        let layers: Vec<NewGrfVehicleLayer> = cache.handles_for_runtime(
            &engine,
            0,
            None,
            CompanyColour::DarkBlue,
            &mut ctx,
            &mut images,
        );
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].x_offs, 10);
        assert_eq!(layers[1].x_offs, 20);
        assert_ne!(layers[0].handle, layers[1].handle);
        assert_eq!(
            images.get(&layers[0].handle).unwrap().data.as_deref(),
            Some(&[10, 0, 0, 255][..])
        );
        assert_eq!(
            images.get(&layers[1].handle).unwrap().data.as_deref(),
            Some(&[20, 0, 0, 255][..])
        );
    }

    #[test]
    fn newgrf_sprite_stack_honors_register_100_termination() {
        use crate::sprites::CompanyColour;
        use assets::NewGrfVehicleLayer;
        use openttdrs_core::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarOp, Action2VarTerm, TrainSpriteAssign,
            TrainSpriteGraphics,
        };

        let solid = |red| openttdrs_core::DecodedSprite {
            width: 1,
            height: 1,
            x_offs: i16::from(red),
            y_offs: 0,
            rgba: vec![red, 0, 0, 255],
            mask: Vec::new(),
        };
        let literal = |value: u32| Action2VarTerm {
            variable: 0x1A,
            param: None,
            adjust: Action2VarAdjust {
                and_mask: value,
                ..Default::default()
            },
        };
        let mut graphics = TrainSpriteGraphics {
            sets: vec![Vec::new(), vec![solid(33)]],
            assigns: vec![TrainSpriteAssign {
                local_id: 0,
                set_id: 1,
            }],
            ..Default::default()
        };
        // Compare var 10 (the SpriteStack index) with zero, shift the result
        // by 31 and store it in register 100. Stack 0 sets the continuation
        // bit; stack 1 clears it, so exactly two layers are emitted even
        // though both iterations resolve the same sprite.
        graphics.action2_var.insert(
            1,
            Action2VarEntry {
                first: Action2VarTerm {
                    variable: 0x10,
                    param: None,
                    adjust: Action2VarAdjust {
                        shift: 8,
                        and_mask: 1,
                        ..Default::default()
                    },
                },
                ops: vec![
                    Action2VarOp {
                        operator: 0x12,
                        rhs: literal(0),
                    },
                    Action2VarOp {
                        operator: 0x14,
                        rhs: literal(31),
                    },
                    Action2VarOp {
                        operator: 0x0E,
                        rhs: literal(0x100),
                    },
                ],
                ranges: Vec::new(),
                default: 0,
            },
        );
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        engine.newgrf_local_id = 0;
        engine.sprite_stack = true;
        engine.newgrf_runtime = Some(Box::new(graphics));

        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();
        let mut ctx = openttdrs_core::Action2EvalCtx::default();
        let layers: Vec<NewGrfVehicleLayer> = cache.handles_for_runtime(
            &engine,
            0,
            None,
            CompanyColour::DarkBlue,
            &mut ctx,
            &mut images,
        );
        assert_eq!(layers.len(), 2);
    }

    #[test]
    fn newgrf_stack_sync_resolves_once_per_parent_without_crossing_trailers() {
        assert_newgrf_stack_sync(false);
    }

    #[test]
    fn newgrf_trailer_stack_uses_the_native_heads_half_pixel_step() {
        assert_newgrf_stack_sync(true);
    }

    fn assert_newgrf_stack_sync(moving: bool) {
        use crate::render::{
            ViewportSortableChild, ViewportSortablePromotableChild, ViewportSortableSegmentedChild,
            ViewportSortableSegmentedSource,
        };
        use sync::VehicleNewGrfStackSprite;

        const HEAD_ID: u32 = 801;
        const TRAILER_ID: u32 = 802;
        const TRAILER_ENGINE_ID: u16 = 9_999;

        let mut state = GameState::new(8, 8);
        let head_engine = eight_layer_sprite_stack_engine(openttdrs_core::ENGINE_TRAIN_KIRBY, 33);
        let catalog_head = state
            .engine_catalog
            .iter_mut()
            .find(|engine| engine.id == head_engine.id)
            .expect("Kirby in catalog");
        *catalog_head = head_engine;
        state
            .engine_catalog
            .push(eight_layer_sprite_stack_engine(TRAILER_ENGINE_ID, 77));

        let mut head = Vehicle::new(
            HEAD_ID,
            VehicleKind::Train,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        head.engine_id = Some(openttdrs_core::ENGINE_TRAIN_KIRBY);
        head.next_unit = Some(TRAILER_ID);
        let mut trailer = Vehicle::new(
            TRAILER_ID,
            VehicleKind::Train,
            TileCoord::new(2, 1),
            TileCoord::new(3, 1),
        );
        trailer.engine_id = Some(TRAILER_ENGINE_ID);
        trailer.prev_unit = Some(HEAD_ID);
        trailer.cur_speed = 96;
        trailer.rail_pixel = 8;
        trailer.progress = 64;
        trailer.path.push_back(TileCoord::new(3, 1));
        state.vehicles.extend([head, trailer]);
        if moving {
            // Native route 0, head pixel 0, lengths 8/8: budget 96 moves
            // both units half a pixel. The follower is at world (86.5,72).
            for x in 2..=7 {
                let tile = TileCoord::new(x, 4);
                state.map.set_kind(tile, TileKind::Rail).expect("rail");
                state.map.set_mapt_m5(tile, 0, 1).expect("track");
            }
            let head = &mut state.vehicles[0];
            head.pos = TileCoord::new(4, 4);
            head.direction = openttdrs_core::DIR_NE;
            head.curve_prev_direction = openttdrs_core::DIR_NE;
            head.running = true;
            head.cur_speed = 512;
            head.unit_length = 8;
            head.path
                .extend([TileCoord::new(3, 4), TileCoord::new(2, 4)]);
            head.rail_tile_history.extend([
                TileCoord::new(5, 4),
                TileCoord::new(6, 4),
                TileCoord::new(7, 4),
            ]);
            let trailer = &mut state.vehicles[1];
            trailer.pos = TileCoord::new(5, 4);
            trailer.unit_length = 8;
            trailer.direction = openttdrs_core::DIR_NE;
            trailer.curve_prev_direction = openttdrs_core::DIR_NE;
            trailer.cur_speed = 0;
            trailer.progress = 0;
            trailer.path.clear();
        }

        let mut world = World::new();
        world.insert_resource(SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        });
        world.insert_resource(crate::simulation::SimClock {
            tick_alpha: if moving { 0.125 } else { 0.5 },
            frozen: false,
        });
        world.insert_resource(default_handles());
        world.insert_resource(crate::render::CompanyColoredSprites::default());
        world.insert_resource(VehicleIndex::default());
        world.insert_resource(NewGrfTrainSpriteCache::default());
        world.init_resource::<Assets<Image>>();

        let head_parent = world
            .spawn((
                sync::VehicleSprite(HEAD_ID),
                Transform::default(),
                Sprite::default(),
                Visibility::Hidden,
            ))
            .id();
        let trailer_parent = world
            .spawn((
                sync::ConsistUnitSprite {
                    head_id: HEAD_ID,
                    unit_index: 1,
                },
                Transform::default(),
                Sprite::default(),
                Visibility::Hidden,
            ))
            .id();
        let head_children: Vec<_> = (1..8)
            .map(|stack_index| {
                world
                    .spawn((
                        VehicleNewGrfStackSprite {
                            vehicle_id: HEAD_ID,
                            stack_index,
                        },
                        Transform::default(),
                        Sprite::default(),
                        Visibility::Hidden,
                        ViewportSortableChild {
                            parent: head_parent,
                            source_depth: 0.0,
                        },
                    ))
                    .id()
            })
            .collect();
        let trailer_child = world
            .spawn((
                VehicleNewGrfStackSprite {
                    vehicle_id: TRAILER_ID,
                    stack_index: 1,
                },
                Transform::default(),
                Sprite::default(),
                Visibility::Hidden,
                ViewportSortableChild {
                    parent: trailer_parent,
                    source_depth: 0.0,
                },
            ))
            .id();

        world.run_system_once(rebuild_vehicle_index).unwrap();
        world.run_system_once(update_vehicles).unwrap();
        assert_eq!(
            world
                .resource::<NewGrfTrainSpriteCache>()
                .resolution_count(),
            2,
            "la cabeza y el trailer resuelven una vez cada uno, no una vez por child"
        );

        let head_image = world
            .entity(head_parent)
            .get::<Sprite>()
            .expect("head sprite")
            .image
            .clone();
        let trailer_image = world
            .entity(trailer_parent)
            .get::<Sprite>()
            .expect("trailer sprite")
            .image
            .clone();
        assert_ne!(head_image, trailer_image);
        for &child in &head_children {
            assert_eq!(
                *world.entity(child).get::<Visibility>().expect("head child"),
                Visibility::Visible
            );
            assert_eq!(
                world
                    .entity(child)
                    .get::<Sprite>()
                    .expect("head child sprite")
                    .image,
                head_image
            );
        }
        let head_bounds = world
            .entity(head_children[0])
            .get::<ViewportSortablePromotableChild>()
            .expect("head stack sortable metadata")
            .bounds;
        let head_insertion_key = world
            .entity(head_children[0])
            .get::<ViewportSortablePromotableChild>()
            .expect("head stack insertion")
            .insertion_key;
        for (ordinal, &child) in head_children.iter().enumerate() {
            let promotable = world
                .entity(child)
                .get::<ViewportSortablePromotableChild>()
                .expect("head stack promotable child");
            assert_eq!(promotable.bounds, head_bounds);
            assert_eq!(promotable.insertion_key, head_insertion_key);
            assert_eq!(
                promotable.combine_ordinal,
                u8::try_from(ordinal + 1).unwrap()
            );
            assert!(
                world
                    .entity(child)
                    .contains::<ViewportSortableSegmentedChild>()
            );
            let actual_sprite = world
                .entity(child)
                .get::<Sprite>()
                .expect("head child sprite");
            let actual_transform = world
                .entity(child)
                .get::<Transform>()
                .expect("head child transform");
            let source = world
                .entity(child)
                .get::<ViewportSortableSegmentedSource>()
                .expect("head stack source");
            assert_eq!(source.sprite.image, actual_sprite.image);
            assert_eq!(source.sprite.color, actual_sprite.color);
            assert_eq!(
                source.transform.translation.truncate(),
                actual_transform.translation.truncate()
            );
            assert_eq!(
                source.transform.translation.z,
                world
                    .entity(child)
                    .get::<ViewportSortableChild>()
                    .expect("head child sortable")
                    .source_depth
            );
        }
        assert_eq!(
            *world
                .entity(trailer_child)
                .get::<Visibility>()
                .expect("trailer child"),
            Visibility::Visible
        );
        assert_eq!(
            world
                .entity(trailer_child)
                .get::<Sprite>()
                .expect("trailer child sprite")
                .image,
            trailer_image
        );
        let trailer_promotable = world
            .entity(trailer_child)
            .get::<ViewportSortablePromotableChild>()
            .expect("trailer stack promotable child");
        assert_eq!(trailer_promotable.combine_ordinal, 1);
        assert!(
            world
                .entity(trailer_child)
                .contains::<ViewportSortableSegmentedChild>()
        );
        assert!(
            world
                .entity(trailer_child)
                .contains::<ViewportSortableSegmentedSource>()
        );
        assert_eq!(
            world
                .entity(trailer_child)
                .get::<Transform>()
                .expect("trailer child transform")
                .translation
                .truncate(),
            world
                .entity(trailer_parent)
                .get::<Transform>()
                .expect("trailer parent transform")
                .translation
                .truncate(),
            "el child del trailer debe usar la misma pose que su parent"
        );

        if moving {
            let sim = world.resource::<SimWorld>();
            let unit = &sim.state.vehicles[1];
            let mut native_pose = openttdrs_core::VehiclePose::from_vehicle(unit);
            native_pose.progress_f = 135.46875; // (pixel 8 + 1/2) * 255/16
            native_pose.progress = 135;
            assert_eq!(
                openttdrs_core::vehicle_subtile_at_with_map(
                    unit,
                    native_pose,
                    Some(&sim.state.map)
                ),
                (6.5, 8.0)
            );
            let expected = pose::vehicle_sprite_pos_at_offsets(
                unit,
                &sim.state.map,
                native_pose,
                77.0,
                0.0,
                1.0,
                1.0,
            );
            assert_eq!(
                world
                    .entity(trailer_parent)
                    .get::<Transform>()
                    .expect("parent")
                    .translation
                    .truncate(),
                expected.truncate()
            );
            assert_eq!(
                world
                    .entity(trailer_child)
                    .get::<Transform>()
                    .expect("child")
                    .translation
                    .truncate(),
                expected.truncate()
            );
        }

        world.clear_trackers();
        let stable_parent_sprite_change = world
            .entity(head_parent)
            .get_ref::<Sprite>()
            .expect("head sprite")
            .last_changed();
        let stable_stack_sprite_change = world
            .entity(head_children[0])
            .get_ref::<Sprite>()
            .expect("head stack sprite")
            .last_changed();
        world.run_system_once(update_vehicles).unwrap();
        assert_eq!(
            world
                .resource::<NewGrfTrainSpriteCache>()
                .resolution_count(),
            4,
            "la compartición es temporal: una vez por parent en cada frame"
        );
        assert_eq!(
            world
                .entity(head_parent)
                .get_ref::<Sprite>()
                .expect("head sprite estable")
                .last_changed(),
            stable_parent_sprite_change,
            "un parent estable no debe volver a invalidar su Sprite"
        );
        assert_eq!(
            world
                .entity(head_children[0])
                .get_ref::<Sprite>()
                .expect("head stack sprite estable")
                .last_changed(),
            stable_stack_sprite_change,
            "un child SpriteStack estable no debe volver a invalidar el renderer"
        );
    }

    #[test]
    fn train_layers_differ_from_bus() {
        assert_ne!(
            TRAIN_VEHICLE_LAYERS[DIR_SW as usize].path,
            BUS_VEHICLE_LAYERS[DIR_SW as usize].path
        );
    }

    #[test]
    fn ship_layers_follow_persisted_native_sprite_index() {
        let mut mps = Vehicle::new(
            1,
            VehicleKind::Ship,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        mps.native_sprite_num = 0;
        assert_eq!(
            vehicle_layers(&mps)[DIR_E as usize].path,
            SHIP_VEHICLE_LAYERS[DIR_E as usize].path
        );

        let mut oil = mps.clone();
        oil.native_sprite_num = 1;
        assert_eq!(
            vehicle_layers(&oil)[DIR_E as usize].path,
            SHIP_VEHICLE_LAYERS_OIL[DIR_E as usize].path
        );

        let mut custom_without_views = mps;
        custom_without_views.native_sprite_num = 0xFD;
        assert_eq!(
            vehicle_layers(&custom_without_views)[DIR_E as usize].path,
            SHIP_VEHICLE_LAYERS[DIR_E as usize].path
        );
    }

    #[test]
    fn vanilla_wagons_use_their_own_opengfx_sprite_groups() {
        let mut passenger = Vehicle::new(
            100,
            VehicleKind::Train,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        passenger.engine_id = Some(openttdrs_core::ENGINE_WAGON_PASSENGER);
        let direction = DIR_E as usize;
        assert_eq!(
            vehicle_layers(&passenger)[direction].path,
            TRAIN_WAGON_PASSENGER_LAYERS[direction].path
        );
        assert_ne!(
            vehicle_layers(&passenger)[direction].path,
            TRAIN_VEHICLE_LAYERS[direction].path,
            "el coche de pasajeros no debe dibujarse como una locomotora Kirby"
        );

        let mut coal = passenger;
        coal.engine_id = Some(openttdrs_core::ENGINE_WAGON_COAL);
        coal.capacity = 30;
        coal.cargo = 0;
        assert_eq!(
            vehicle_layers(&coal)[direction].path,
            TRAIN_WAGON_COAL_LAYERS[direction].path
        );
        coal.cargo = 15;
        assert_eq!(
            vehicle_layers(&coal)[direction].path,
            TRAIN_WAGON_COAL_LOADED_LAYERS[direction].path
        );
    }

    #[test]
    fn sprite_selection_uses_extrapolated_pose_not_logical_direction() {
        use openttdrs_core::extrapolate_vehicle_pose;
        use pose::vehicle_layer;

        let mut v = sample_vehicle(1);
        v.kind = VehicleKind::Bus;
        v.pos = TileCoord::new(1, 1);
        v.path = VecDeque::from([TileCoord::new(0, 1), TileCoord::new(0, 2)]);
        v.direction = openttdrs_core::DIR_NE;
        v.road_state = 3; // TRACKDIR_LOWER_E: curva NE -> SE
        v.frame = 4;
        v.road_pos_valid = true;
        v.set_cruise_speed();
        v.progress = 140;

        let logical_pose = extrapolate_vehicle_pose(&v, 0.0);
        let logical_dir =
            openttdrs_core::vehicle_sprite_direction_at(&v, logical_pose).min(7) as usize;
        assert_eq!(logical_dir, openttdrs_core::DIR_NE as usize);

        let pose = extrapolate_vehicle_pose(&v, 1.0);
        assert!(
            pose.road_frame_f >= 5.0,
            "el presupuesto alcanza el punto anterior al giro"
        );
        assert_eq!(
            openttdrs_core::vehicle_sprite_direction_at(&v, pose),
            openttdrs_core::DIR_NE,
            "el giro espera su paso adicional sin avanzar"
        );
        let mut pose = pose;
        pose.road_frame_f = f32::from(v.frame) + 2.0;
        let render_dir = openttdrs_core::vehicle_sprite_direction_at(&v, pose).min(7) as usize;
        assert_eq!(render_dir, openttdrs_core::DIR_E as usize);

        assert_eq!(
            vehicle_layer(&v, None, pose).path,
            vehicle_layers(&v)[render_dir].path
        );
        assert_ne!(
            vehicle_layer(&v, None, pose).path,
            vehicle_layers(&v)[logical_dir].path
        );

        let handles = default_handles();
        let selected = assets::TruckHandles::for_vehicle_with_catalog(
            &handles,
            &v,
            pose,
            None,
            None,
            &[],
            &Map::new_flat(4, 4, 0),
        );
        assert_eq!(selected, handles.bus[render_dir]);
    }

    #[test]
    fn sprite_selection_uses_extrapolated_pose_for_train() {
        use openttdrs_core::{extrapolate_vehicle_pose, vehicle_subtile_at};
        use pose::vehicle_layer;

        let mut v = sample_vehicle(1);
        v.kind = VehicleKind::Train;
        v.pos = TileCoord::new(5, 6);
        v.path = VecDeque::from([TileCoord::new(6, 6)]);
        v.direction = openttdrs_core::DIR_NE;
        v.set_cruise_speed();
        v.progress = 40;

        let logical_pose = extrapolate_vehicle_pose(&v, 0.0);
        let extrap_pose = extrapolate_vehicle_pose(&v, 1.0);
        assert!(
            extrap_pose.progress > logical_pose.progress || extrap_pose.pos != logical_pose.pos,
            "la extrapolación avanza el tren entre ticks"
        );
        let logical_sub = vehicle_subtile_at(&v, logical_pose);
        let extrap_sub = vehicle_subtile_at(&v, extrap_pose);
        assert_ne!(
            logical_sub, extrap_sub,
            "sub-tesela extrapolada distinta de la lógica"
        );
        assert_eq!(
            vehicle_layer(&v, None, extrap_pose).path,
            vehicle_layers(&v)
                [openttdrs_core::vehicle_sprite_direction_at(&v, extrap_pose).min(7) as usize]
                .path
        );
    }

    #[test]
    fn render_direction_cardinal_layer_differs_from_diagonal() {
        let mut v = sample_vehicle(1);
        v.kind = VehicleKind::Bus;
        v.pos = TileCoord::new(0, 0);
        v.path = VecDeque::from([TileCoord::new(0, 1), TileCoord::new(1, 1)]);
        v.progress = 200;
        assert_eq!(v.render_direction(), DIR_S);
        assert_ne!(
            BUS_VEHICLE_LAYERS[DIR_S as usize].path,
            BUS_VEHICLE_LAYERS[openttdrs_core::DIR_SE as usize].path
        );
    }

    #[test]
    fn cargo_label_formats_correctly() {
        let mut v = sample_vehicle(1);
        v.cargo_type = Some(openttdrs_core::CargoType::Coal);
        v.cargo = 5;
        v.capacity = 20;
        assert_eq!(vehicle_cargo_label(&v), "COAL 5/20");
        assert_eq!(vehicle_cargo_color(&v), Color::srgb(0.95, 0.9, 0.35));

        v.cargo = 0;
        assert_eq!(vehicle_cargo_color(&v), Color::srgba(0.8, 0.85, 0.9, 0.72));
    }
}
