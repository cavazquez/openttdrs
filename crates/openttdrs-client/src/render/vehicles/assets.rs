use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
};

use bevy::prelude::*;
use openttdrs_core::EngineDef;
use openttdrs_core::prelude::*;

use crate::render::CompanyColoredSprites;
use crate::render::newgrf_cache::{
    DecodedSpriteImagePolicy, decoded_sprite_image, decoded_sprite_image_with_twocc_map,
};
use crate::sprites::CompanyColour;

use super::{VEHICLE_IMAGE_TYPE_ON_MAP, VEHICLE_IMAGE_TYPE_PURCHASE};

#[path = "../../sprites/vehicle_gfx_data_generated.rs"]
#[cfg(not(test))]
mod vehicle_gfx;

#[path = "../../sprites/vehicle_gfx_data_generated.rs"]
#[cfg(test)]
pub(crate) mod vehicle_gfx;

use vehicle_gfx::{
    AIRCRAFT_VEHICLE_LAYERS, AIRCRAFT_VEHICLE_LAYERS_FOKKER, AIRCRAFT_VEHICLE_LAYERS_TRICARIO,
    BUS_VEHICLE_LAYERS, BUS_VEHICLE_LAYERS_LOADED, SHIP_VEHICLE_LAYERS, SHIP_VEHICLE_LAYERS_COAL,
    SHIP_VEHICLE_LAYERS_FERRY, SHIP_VEHICLE_LAYERS_OIL, TRAIN_VEHICLE_LAYERS,
    TRAIN_VEHICLE_LAYERS_T0, TRAIN_VEHICLE_LAYERS_T1, TRAIN_VEHICLE_LAYERS_TDIESEL,
    TRAIN_VEHICLE_LAYERS_TELECTRIC, TRAIN_WAGON_COAL_LAYERS, TRAIN_WAGON_COAL_LOADED_LAYERS,
    TRAIN_WAGON_GOODS_LAYERS, TRAIN_WAGON_IRON_ORE_LAYERS, TRAIN_WAGON_IRON_ORE_LOADED_LAYERS,
    TRAIN_WAGON_MAIL_LAYERS, TRAIN_WAGON_PASSENGER_LAYERS, TRUCK_VEHICLE_LAYERS,
    TRUCK_VEHICLE_LAYERS_LOADED,
};

/// Una entrada de la secuencia visual que devuelve `GetCustomVehicleSprite`.
///
/// Los offsets forman parte del sprite, no del parent: una capa apilada puede
/// tener un origen distinto aunque comparta dirección y vehículo.
#[derive(Clone)]
pub(crate) struct NewGrfVehicleLayer {
    pub handle: Handle<Image>,
    pub x_offs: i16,
    pub y_offs: i16,
    pub width: u16,
    pub height: u16,
}

pub(crate) use vehicle_gfx::{AIRCRAFT_ROTOR_LAYERS, VehicleLayerGfx};

const TRAIN_GROUP_COAL_LOADED: usize = 9;
const TRAIN_GROUP_IRON_ORE: usize = 10;
const TRAIN_GROUP_IRON_ORE_LOADED: usize = 11;
const TRAIN_GROUP_COUNT: usize = 12;

fn train_group_for_engine(engine: &EngineDef, v: &Vehicle) -> usize {
    // The simulation has a generic goods wagon for several imported units.
    // Keep its economics and resolve the actual vanilla sprite from VEHS.
    if engine.newgrf_grfid == 0 && v.is_wagon_unit() {
        let loaded = v.capacity > 0 && v.cargo >= v.capacity / 2;
        match v.native_engine_type {
            Some(27) => return 5, // Passenger Carriage
            Some(28) => return 6, // Mail Van
            Some(29) => return if loaded { TRAIN_GROUP_COAL_LOADED } else { 8 },
            Some(32) => return 7, // Goods Van
            Some(35) => {
                return if loaded {
                    TRAIN_GROUP_IRON_ORE_LOADED
                } else {
                    TRAIN_GROUP_IRON_ORE
                };
            }
            _ => {}
        }
    }
    if engine.kind == VehicleKind::Train
        && engine.cargo == Some(openttdrs_core::CargoType::Coal)
        && v.capacity > 0
        && v.cargo.saturating_mul(2) >= v.capacity
    {
        TRAIN_GROUP_COAL_LOADED
    } else {
        usize::from(openttdrs_core::train_sprite_group(engine.train_image_index))
            .min(TRAIN_GROUP_COAL_LOADED - 1)
    }
}

fn ship_layers_for_image_index(image_index: u8) -> &'static [vehicle_gfx::VehicleLayerGfx; 8] {
    match image_index {
        1 => &SHIP_VEHICLE_LAYERS_OIL,
        2 => &SHIP_VEHICLE_LAYERS_COAL,
        3 => &SHIP_VEHICLE_LAYERS_FERRY,
        _ => &SHIP_VEHICLE_LAYERS,
    }
}

fn ship_image_index_for_engine(engine: &EngineDef) -> u8 {
    let image_index = if engine.ship_image_index >= 0xFD {
        engine.original_image_index
    } else {
        engine.ship_image_index
    };
    if image_index < 4 { image_index } else { 0 }
}

/// Índice visual naval persistido en `Vehicle::native_sprite_num`.
///
/// Partidas antiguas del port no inicializaban ese byte al comprar un barco;
/// para ellas se reconstruye el índice de los cuatro motores vanilla. Un
/// índice custom (`0xFD`) cae al sprite base si no hay vistas NewGRF.
fn ship_image_index_for_vehicle(v: &Vehicle, engine: &EngineDef) -> u8 {
    match v.native_sprite_num {
        1..=3 => v.native_sprite_num,
        0 | 0xFD..=u8::MAX => ship_image_index_for_engine(engine),
        _ => 0,
    }
}

fn aircraft_layers_for_engine(engine: &EngineDef) -> &'static [vehicle_gfx::VehicleLayerGfx; 8] {
    match engine.id {
        openttdrs_core::ENGINE_AIRCRAFT_FOKKER => &AIRCRAFT_VEHICLE_LAYERS_FOKKER,
        openttdrs_core::ENGINE_AIRCRAFT_TRICARIO => &AIRCRAFT_VEHICLE_LAYERS_TRICARIO,
        _ => &AIRCRAFT_VEHICLE_LAYERS,
    }
}

fn vehicle_layers_for_engine(
    v: &Vehicle,
    engine: &EngineDef,
) -> &'static [vehicle_gfx::VehicleLayerGfx; 8] {
    match v.kind {
        VehicleKind::Truck if v.uses_loaded_road_sprite() => &TRUCK_VEHICLE_LAYERS_LOADED,
        VehicleKind::Truck => &TRUCK_VEHICLE_LAYERS,
        VehicleKind::Ship => ship_layers_for_image_index(ship_image_index_for_vehicle(v, engine)),
        VehicleKind::Bus | VehicleKind::Tram if v.uses_loaded_road_sprite() => {
            &BUS_VEHICLE_LAYERS_LOADED
        }
        VehicleKind::Bus | VehicleKind::Tram => &BUS_VEHICLE_LAYERS,
        VehicleKind::Aircraft => aircraft_layers_for_engine(engine),
        VehicleKind::Train => train_layers_for_engine(engine, v),
    }
}

fn train_layers_for_engine(
    engine: &EngineDef,
    v: &Vehicle,
) -> &'static [vehicle_gfx::VehicleLayerGfx; 8] {
    match train_group_for_engine(engine, v) {
        0 => &TRAIN_VEHICLE_LAYERS_T0,
        1 => &TRAIN_VEHICLE_LAYERS_T1,
        2 => &TRAIN_VEHICLE_LAYERS,
        3 => &TRAIN_VEHICLE_LAYERS_TDIESEL,
        4 => &TRAIN_VEHICLE_LAYERS_TELECTRIC,
        5 => &TRAIN_WAGON_PASSENGER_LAYERS,
        6 => &TRAIN_WAGON_MAIL_LAYERS,
        7 => &TRAIN_WAGON_GOODS_LAYERS,
        8 => &TRAIN_WAGON_COAL_LAYERS,
        TRAIN_GROUP_COAL_LOADED => &TRAIN_WAGON_COAL_LOADED_LAYERS,
        TRAIN_GROUP_IRON_ORE => &TRAIN_WAGON_IRON_ORE_LAYERS,
        TRAIN_GROUP_IRON_ORE_LOADED => &TRAIN_WAGON_IRON_ORE_LOADED_LAYERS,
        _ => &TRAIN_WAGON_GOODS_LAYERS,
    }
}

pub(crate) fn vehicle_layers(v: &Vehicle) -> &'static [vehicle_gfx::VehicleLayerGfx; 8] {
    let engine_id = v
        .engine_id
        .unwrap_or_else(|| openttdrs_core::default_engine_id(v.kind));
    let engine = openttdrs_core::engine_for_vehicle(v.kind, engine_id);
    vehicle_layers_for_engine(v, engine)
}

pub(crate) fn vehicle_layers_with_catalog(
    v: &Vehicle,
    catalog: &[EngineDef],
) -> &'static [vehicle_gfx::VehicleLayerGfx; 8] {
    let engine = openttdrs_core::engine_for_vehicle_catalog(catalog, v);
    vehicle_layers_for_engine(v, engine)
}

/// Devuelve el ID local del motor que encabeza la cadena de un vehículo.
///
/// `OpenTTD` guarda este valor como `first_engine` en la caché de vehículos;
/// aquí se reconstruye desde `prev_unit` porque la caché del cliente es
/// efímera y no forma parte de `SimWorld`.
fn overriding_engine_local_id(
    sim: &crate::state::SimWorld,
    vehicle: &Vehicle,
    wagon_engine: &EngineDef,
) -> Option<u16> {
    if !vehicle.is_wagon_unit() || wagon_engine.newgrf_grfid == 0 {
        return None;
    }
    let mut current_id = vehicle.id;
    let mut head_engine_id = None;
    for _ in 0..256 {
        let current = if current_id == vehicle.id {
            Some(vehicle)
        } else {
            sim.state
                .vehicles
                .iter()
                .find(|candidate| candidate.id == current_id)
        }?;
        match current.prev_unit {
            Some(previous_id) if previous_id != current.id => current_id = previous_id,
            _ => {
                head_engine_id = current.engine_id;
                break;
            }
        }
    }
    let head_engine_id = head_engine_id?;
    let head_engine = super::engine_in_sim(sim, head_engine_id)?;
    if head_engine.newgrf_grfid != wagon_engine.newgrf_grfid {
        return None;
    }
    wagon_engine
        .newgrf_runtime
        .as_ref()
        .is_some_and(|runtime| {
            runtime.has_wagon_override_u16(
                wagon_engine.newgrf_local_id,
                head_engine.newgrf_local_id,
                vehicle.cargo_type,
            )
        })
        .then_some(head_engine.newgrf_local_id)
}

/// Huella de cribado para una imagen ya horneada.
///
/// La clave no es la identidad final: los handles bajo la misma huella se
/// comparan con la [`Image`] completa antes de reutilizarse. Esto mantiene la
/// caché correcta aun si dos resultados distintos tienen la misma huella.
fn rendered_image_fingerprint(image: &Image) -> u64 {
    let mut hasher = DefaultHasher::new();
    image.data.hash(&mut hasher);
    image.data_order.hash(&mut hasher);
    image.texture_descriptor.size.hash(&mut hasher);
    image.texture_descriptor.mip_level_count.hash(&mut hasher);
    image.texture_descriptor.sample_count.hash(&mut hasher);
    image.texture_descriptor.dimension.hash(&mut hasher);
    image.texture_descriptor.format.hash(&mut hasher);
    image.texture_descriptor.usage.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NewGrfTrainSpriteCacheMetrics {
    pub(crate) entries: usize,
    pub(crate) bytes: usize,
    pub(crate) hits: usize,
    pub(crate) misses: usize,
    pub(crate) resolutions: usize,
}

/// Caché in-world / preview de imágenes NewGRF por resultado visual horneado.
#[derive(Resource, Default)]
pub(crate) struct NewGrfTrainSpriteCache {
    /// Huella del resultado RGBA → candidatas; una colisión se verifica con
    /// igualdad completa de [`Image`] antes de compartir el asset.
    handles: HashMap<u64, Vec<Handle<Image>>>,
    #[cfg(test)]
    hits: usize,
    #[cfg(test)]
    misses: usize,
    #[cfg(test)]
    resolutions: usize,
}

impl NewGrfTrainSpriteCache {
    pub(crate) fn clear(&mut self) {
        self.handles.clear();
        #[cfg(test)]
        {
            self.hits = 0;
            self.misses = 0;
            self.resolutions = 0;
        }
    }

    /// Inserta una imagen sólo si ningún resultado visual idéntico ya existe.
    ///
    /// Action2 se sigue resolviendo en cada llamada: sólo la vida del asset
    /// Bevy queda acotada por los píxeles y el descriptor que se van a mostrar.
    fn handle_for_image(&mut self, image: Image, images: &mut Assets<Image>) -> Handle<Image> {
        let fingerprint = rendered_image_fingerprint(&image);
        let matching_handle = self.handles.get(&fingerprint).and_then(|handles| {
            handles.iter().find_map(|handle| {
                images
                    .get(handle)
                    .is_some_and(|existing| existing == &image)
                    .then(|| handle.clone())
            })
        });
        if let Some(handle) = matching_handle {
            #[cfg(test)]
            {
                self.hits += 1;
            }
            return handle;
        }

        let handle = images.add(image);
        self.handles
            .entry(fingerprint)
            .or_default()
            .push(handle.clone());
        #[cfg(test)]
        {
            self.misses += 1;
        }
        handle
    }

    #[cfg(test)]
    fn entry_count(&self) -> usize {
        self.handles.values().map(Vec::len).sum()
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entry_count()
    }

    #[cfg(test)]
    pub(crate) fn metrics(&self, images: &Assets<Image>) -> NewGrfTrainSpriteCacheMetrics {
        NewGrfTrainSpriteCacheMetrics {
            entries: self.entry_count(),
            bytes: self
                .handles
                .values()
                .flatten()
                .filter_map(|handle| images.get(handle))
                .map(|image| image.data.as_ref().map_or(0, Vec::len))
                .sum(),
            hits: self.hits,
            misses: self.misses,
            resolutions: self.resolutions,
        }
    }

    #[cfg(test)]
    pub(crate) fn resolution_count(&self) -> usize {
        self.resolutions
    }

    /// Textura para la vista `dir` (0..=7) de un motor NewGRF (vistas horneadas).
    #[allow(dead_code)]
    pub(crate) fn handle_for(
        &mut self,
        engine: &EngineDef,
        dir: usize,
        colour: CompanyColour,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.handle_for_with_livery(engine, dir, colour, colour, images)
    }

    pub(crate) fn handle_for_with_livery(
        &mut self,
        engine: &EngineDef,
        dir: usize,
        primary: CompanyColour,
        secondary: CompanyColour,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        let view = engine.newgrf_view(dir)?;
        let policy = if engine.uses_2cc {
            DecodedSpriteImagePolicy::TwoCompany { primary, secondary }
        } else {
            DecodedSpriteImagePolicy::Masked { colour: primary }
        };
        Some(self.handle_for_image(decoded_sprite_image(view, policy), images))
    }

    /// Textura re-resolviendo Action2 con bits del vehículo / consist.
    #[allow(dead_code)]
    pub(crate) fn handle_for_runtime(
        &mut self,
        engine: &EngineDef,
        dir: usize,
        cargo: Option<openttdrs_core::CargoType>,
        colour: CompanyColour,
        ctx: &mut openttdrs_core::Action2EvalCtx,
        images: &mut Assets<Image>,
    ) -> Option<Handle<Image>> {
        self.handles_for_runtime(engine, dir, cargo, colour, ctx, images)
            .into_iter()
            .next()
            .map(|layer| layer.handle)
    }

    /// Resuelve la secuencia visual de un vehículo, incluyendo las capas que
    /// `EngineMiscFlag::SpriteStack` pide repetir con `var 10` alto.
    ///
    /// El registro `100h` que indica el final de la secuencia sólo existe en
    /// callbacks completos. Mientras ese callback siga fuera del subconjunto,
    /// se usa el contrato seguro de OpenTTD: como máximo ocho capas y se corta
    /// en la primera vista repetida. Esto evita duplicar una vista estática sin
    /// inventar sprites cuando el GRF no implementa stack.
    pub(crate) fn handles_for_runtime(
        &mut self,
        engine: &EngineDef,
        dir: usize,
        cargo: Option<openttdrs_core::CargoType>,
        colour: CompanyColour,
        ctx: &mut openttdrs_core::Action2EvalCtx,
        images: &mut Assets<Image>,
    ) -> Vec<NewGrfVehicleLayer> {
        self.handles_for_runtime_with_override(
            engine,
            dir,
            cargo,
            colour,
            colour,
            None,
            None,
            &[],
            ctx,
            images,
        )
    }

    /// Igual que [`Self::handles_for_runtime`], pero aplicando el motor que
    /// encabeza el consist para resolver los *wagon overrides* de Action3.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn handles_for_runtime_with_override(
        &mut self,
        engine: &EngineDef,
        dir: usize,
        cargo: Option<openttdrs_core::CargoType>,
        primary: CompanyColour,
        secondary: CompanyColour,
        overriding_local_id: Option<u16>,
        palette_override: Option<u16>,
        twocc_maps: &[Option<openttdrs_core::DecodedSprite>],
        ctx: &mut openttdrs_core::Action2EvalCtx,
        images: &mut Assets<Image>,
    ) -> Vec<NewGrfVehicleLayer> {
        self.handles_for_runtime_with_override_and_image_type(
            engine,
            dir,
            VEHICLE_IMAGE_TYPE_ON_MAP,
            cargo,
            primary,
            secondary,
            overriding_local_id,
            palette_override,
            twocc_maps,
            ctx,
            images,
        )
    }

    /// Igual que [`Self::handles_for_runtime_with_override`], conservando el
    /// `EngineImageType` que OpenTTD expone en `var 10`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn handles_for_runtime_with_override_and_image_type(
        &mut self,
        engine: &EngineDef,
        dir: usize,
        image_type: u8,
        cargo: Option<openttdrs_core::CargoType>,
        primary: CompanyColour,
        secondary: CompanyColour,
        overriding_local_id: Option<u16>,
        palette_override: Option<u16>,
        twocc_maps: &[Option<openttdrs_core::DecodedSprite>],
        ctx: &mut openttdrs_core::Action2EvalCtx,
        images: &mut Assets<Image>,
    ) -> Vec<NewGrfVehicleLayer> {
        let Some(runtime) = engine.newgrf_runtime.as_ref() else {
            return Vec::new();
        };
        #[cfg(test)]
        {
            self.resolutions += 1;
        }
        let max_stack = if engine.sprite_stack { 8 } else { 1 };
        let mut layers = Vec::with_capacity(max_stack);
        let base_ctx = ctx.clone();
        let mut previous: Option<openttdrs_core::DecodedSprite> = None;
        for stack in 0..max_stack {
            let mut stack_ctx = base_ctx.clone();
            // `var 10` carries the image type in the low byte and the
            // SpriteStack index in the high byte, exactly as
            // `GetCustomEngineSprite` sets `callback_param1` upstream.
            stack_ctx.vars.insert(
                0x10,
                u32::from(image_type) | u32::try_from(stack).unwrap_or(0) << 8,
            );
            let views = overriding_local_id
                .and_then(|overriding_id| {
                    runtime.views_for_wagon_override_u16_ctx(
                        engine.newgrf_local_id,
                        overriding_id,
                        cargo,
                        &mut stack_ctx,
                    )
                })
                .or_else(|| {
                    runtime.views_for_local_id_cargo_u16_ctx(
                        engine.newgrf_local_id,
                        cargo,
                        &mut stack_ctx,
                    )
                });
            let register_100 = engine
                .sprite_stack
                .then(|| stack_ctx.registers_100.get(&0x100).copied())
                .flatten();
            let palette_id = palette_override
                .or_else(|| register_100.and_then(|value| u16::try_from(value & 0xFFFF).ok()))
                .unwrap_or(0);
            let Some(views) = views else {
                if register_100.is_some_and(|value| value & 0x8000_0000 != 0) {
                    continue;
                }
                break;
            };
            if views.is_empty() {
                if register_100.is_some_and(|value| value & 0x8000_0000 != 0) {
                    continue;
                }
                break;
            }
            let view = views[dir % views.len()].clone();
            // GRFs that implement SpriteStack explicitly set bit 31 in
            // register 0x100 while another layer follows. Legacy fixtures do
            // not write the register, so retain the repeated-view guard only
            // for that fallback path.
            if stack > 0 && register_100.is_none() && previous.as_ref() == Some(&view) {
                break;
            }
            let image_policy =
                vehicle_image_policy(palette_override, primary, secondary, engine.uses_2cc);
            let twocc_map = (openttdrs_core::TWOCC_PALETTE_BASE
                ..openttdrs_core::TWOCC_PALETTE_BASE
                    + openttdrs_core::TWOCC_ACTION5_SLOT_COUNT as u16)
                .contains(&palette_id)
                .then(|| {
                    twocc_maps
                        .get(usize::from(palette_id - openttdrs_core::TWOCC_PALETTE_BASE))
                        .and_then(Option::as_ref)
                })
                .flatten();
            let handle = self.handle_for_image(
                decoded_sprite_image_with_twocc_map(&view, image_policy, twocc_map),
                images,
            );
            layers.push(NewGrfVehicleLayer {
                handle,
                x_offs: view.x_offs,
                y_offs: view.y_offs,
                width: view.width,
                height: view.height,
            });
            previous = Some(view);
            if register_100.is_some_and(|value| value & 0x8000_0000 == 0) {
                break;
            }
        }
        layers
    }
}

/// Resuelve la primera capa del rotor custom de un helicóptero.
///
/// `GetRotorOverrideSprite` de OpenTTD usa el grupo propio del motor, pero
/// selecciona la vista con el estado del rotor en lugar de la orientación del
/// cuerpo. `var 1F` conserva la orientación física para que un Action2 pueda
/// distinguir el helicóptero en el mapa.
/// Resuelve todas las capas del rotor custom, incluyendo `SpriteStack`.
#[allow(clippy::too_many_arguments)]
pub(super) fn custom_aircraft_rotor_layers(
    vehicle: &Vehicle,
    frame: usize,
    sim: &crate::state::SimWorld,
    owner_colour: Option<CompanyColour>,
    cache: &mut NewGrfTrainSpriteCache,
    images: &mut Assets<Image>,
) -> Vec<NewGrfVehicleLayer> {
    let Some(engine_id) = vehicle.engine_id else {
        return Vec::new();
    };
    let Some(engine) = super::engine_in_sim(sim, engine_id) else {
        return Vec::new();
    };
    if engine.kind != VehicleKind::Aircraft || !openttdrs_core::aircraft_is_helicopter_def(engine) {
        return Vec::new();
    }

    let (livery_primary, livery_secondary) = super::vehicle_livery_colours(sim, vehicle);
    let primary = owner_colour.unwrap_or(livery_primary);
    custom_aircraft_rotor_layers_for_engine(
        engine,
        frame,
        sim,
        vehicle.direction,
        primary,
        livery_secondary,
        Some(vehicle),
        cache,
        images,
    )
}

/// Resuelve las capas del rotor para una entidad que todavía no existe.
///
/// La ventana de compra usa el scope GUI de `GetRotorOverrideSprite`: la
/// orientación estable es `DIR_W` y el rotor se muestra detenido (frame 0),
/// pero conserva los parámetros del GRF y la misma semántica de `SpriteStack`
/// que el render del mapa.
#[allow(clippy::too_many_arguments)]
pub(super) fn custom_aircraft_rotor_layers_for_preview(
    engine: &EngineDef,
    sim: &crate::state::SimWorld,
    primary: CompanyColour,
    secondary: CompanyColour,
    cache: &mut NewGrfTrainSpriteCache,
    images: &mut Assets<Image>,
) -> Vec<NewGrfVehicleLayer> {
    if engine.kind != VehicleKind::Aircraft || !openttdrs_core::aircraft_is_helicopter_def(engine) {
        return Vec::new();
    }
    custom_aircraft_rotor_layers_for_engine(
        engine,
        0,
        sim,
        openttdrs_core::DIR_W,
        primary,
        secondary,
        None,
        cache,
        images,
    )
}

/// Construye el scope de compra que OpenTTD usa cuando el vehículo todavía
/// no existe. La unidad sintética sólo vive durante esta evaluación: permite
/// reutilizar las variables de vehículo y luego se sobreescribe `0x43` con
/// los dos canales efectivos de la compañía activa.
fn vehicle_preview_action2_context(
    sim: &crate::state::SimWorld,
    engine: &EngineDef,
    primary: CompanyColour,
    secondary: CompanyColour,
) -> openttdrs_core::Action2EvalCtx {
    let mut preview = Vehicle::new(
        0,
        engine.kind,
        openttdrs_core::TileCoord::new(0, 0),
        openttdrs_core::TileCoord::new(0, 0),
    );
    preview.owner = sim.state.active_company;
    preview.engine_id = Some(engine.id);
    preview.cargo_type = engine.cargo;
    preview.capacity = engine.capacity;
    let mut ctx = openttdrs_core::action2_eval_ctx_for_unit(
        std::slice::from_ref(&preview),
        preview.id,
        sim.state.tick,
        &sim.state.engine_catalog,
        primary.as_u8(),
    );
    let company_info = sim
        .state
        .companies
        .iter()
        .find(|company| company.id == sim.state.active_company)
        .map_or_else(
            || {
                u32::from(sim.state.active_company.0)
                    | (u32::from(primary.as_u8()) << 24)
                    | (u32::from(secondary.as_u8()) << 28)
            },
            |company| {
                u32::from(company.id.0)
                    | (u32::from(company.is_ai) << 16)
                    | (u32::from(primary.as_u8()) << 24)
                    | (u32::from(secondary.as_u8()) << 28)
            },
        );
    ctx.vars.insert(0x43, company_info);
    let year = openttdrs_core::calendar_year_at_tick(sim.state.tick);
    ctx.vars.insert(0x49, year);
    ctx.vars
        .insert(0xC4, year.saturating_sub(1920).min(u32::from(u8::MAX)));
    ctx
}

fn vehicle_image_policy(
    palette_override: Option<u16>,
    primary: CompanyColour,
    secondary: CompanyColour,
    uses_2cc: bool,
) -> DecodedSpriteImagePolicy {
    let palette_id = palette_override.unwrap_or_else(|| {
        if uses_2cc {
            openttdrs_core::TWOCC_PALETTE_BASE
                + u16::from(primary.as_u8())
                + u16::from(secondary.as_u8()) * 16
        } else {
            0
        }
    });
    if palette_id == 0 {
        return if palette_override.is_some() {
            DecodedSpriteImagePolicy::Raw
        } else {
            DecodedSpriteImagePolicy::Masked { colour: primary }
        };
    }
    if (775..=790).contains(&palette_id) {
        return DecodedSpriteImagePolicy::CompanyPalette {
            colour: CompanyColour::from_u8(u8::try_from(palette_id - 775).unwrap_or(0)),
        };
    }
    if (openttdrs_core::TWOCC_PALETTE_BASE
        ..openttdrs_core::TWOCC_PALETTE_BASE + openttdrs_core::TWOCC_ACTION5_SLOT_COUNT as u16)
        .contains(&palette_id)
    {
        return DecodedSpriteImagePolicy::TwoCompany { primary, secondary };
    }
    match palette_id {
        804 => DecodedSpriteImagePolicy::Crash,
        _ => DecodedSpriteImagePolicy::Raw,
    }
}

fn twocc_action5_map_for_palette(
    sim: &crate::state::SimWorld,
    palette_id: Option<u16>,
) -> Option<&openttdrs_core::DecodedSprite> {
    let palette_id = palette_id?;
    let range = openttdrs_core::TWOCC_PALETTE_BASE
        ..openttdrs_core::TWOCC_PALETTE_BASE + openttdrs_core::TWOCC_ACTION5_SLOT_COUNT as u16;
    if !range.contains(&palette_id) {
        return None;
    }
    sim.state
        .runtime
        .twocc_action5_newgrf_sprites
        .get(usize::from(palette_id - openttdrs_core::TWOCC_PALETTE_BASE))
        .and_then(Option::as_ref)
}

/// Resuelve las capas del cuerpo para una entidad que todavía no existe.
///
/// La compra usa una orientación estable (`DIR_E`) y el scope GUI. Los
/// callbacks que necesitan una unidad real reciben el contexto vacío, igual
/// que la preview de rotor; los parámetros del GRF y el `SpriteStack` sí se
/// conservan para que la vista coincida con la que se dibujará al comprar.
#[allow(clippy::too_many_arguments)]
pub(super) fn custom_vehicle_layers_for_preview(
    engine: &EngineDef,
    sim: &crate::state::SimWorld,
    primary: CompanyColour,
    secondary: CompanyColour,
    cache: &mut NewGrfTrainSpriteCache,
    images: &mut Assets<Image>,
) -> Vec<NewGrfVehicleLayer> {
    let dir = usize::from(openttdrs_core::DIR_E);
    let fallback_palette_override = if engine.newgrf_runtime.is_some() {
        let mut ctx = vehicle_preview_action2_context(sim, engine, primary, secondary);
        ctx.set_grf_params(openttdrs_core::stack_params_for_grfid(
            &sim.state.newgrf_stack,
            engine.newgrf_grfid,
        ));
        ctx.vars.insert(0x1F, u32::from(openttdrs_core::DIR_E));
        let palette_override =
            openttdrs_core::resolve_vehicle_colour_mapping_callback_with_ctx(engine, &mut ctx)
                .map(|mapping| {
                    mapping.palette_for_companies(
                        primary.as_u8(),
                        secondary.as_u8(),
                        engine.uses_2cc,
                    )
                })
                .or_else(|| {
                    engine.uses_2cc.then(|| {
                        openttdrs_core::TWOCC_PALETTE_BASE
                            + u16::from(primary.as_u8())
                            + u16::from(secondary.as_u8()) * 16
                    })
                });
        let layers = cache.handles_for_runtime_with_override_and_image_type(
            engine,
            dir,
            VEHICLE_IMAGE_TYPE_PURCHASE,
            None,
            primary,
            secondary,
            None,
            palette_override,
            &sim.state.runtime.twocc_action5_newgrf_sprites,
            &mut ctx,
            images,
        );
        if !layers.is_empty() {
            return layers;
        }
        palette_override
    } else {
        None
    };

    let Some(view) = engine.newgrf_view(dir) else {
        return Vec::new();
    };
    let policy = vehicle_image_policy(
        fallback_palette_override,
        primary,
        secondary,
        engine.uses_2cc,
    );
    let twocc_map = twocc_action5_map_for_palette(sim, fallback_palette_override);
    let handle = cache.handle_for_image(
        decoded_sprite_image_with_twocc_map(view, policy, twocc_map),
        images,
    );
    vec![NewGrfVehicleLayer {
        handle,
        x_offs: view.x_offs,
        y_offs: view.y_offs,
        width: view.width,
        height: view.height,
    }]
}

#[allow(clippy::too_many_arguments)]
fn custom_aircraft_rotor_layers_for_engine(
    engine: &EngineDef,
    frame: usize,
    sim: &crate::state::SimWorld,
    physical_direction: openttdrs_core::VehicleDirection,
    primary: CompanyColour,
    secondary: CompanyColour,
    vehicle: Option<&Vehicle>,
    cache: &mut NewGrfTrainSpriteCache,
    images: &mut Assets<Image>,
) -> Vec<NewGrfVehicleLayer> {
    let fallback_palette_override = if engine.newgrf_runtime.is_some() {
        let mut ctx = vehicle.map_or_else(
            || vehicle_preview_action2_context(sim, engine, primary, secondary),
            |vehicle| {
                let mut ctx = openttdrs_core::action2_eval_ctx_for_unit_indexed(
                    &sim.state.vehicles,
                    &sim.state.runtime.fleet_index,
                    vehicle.id,
                    sim.state.tick,
                    &sim.state.engine_catalog,
                    primary.as_u8(),
                );
                openttdrs_core::enrich_vehicle_track_badge_vars(
                    &mut ctx,
                    &sim.state.vehicles,
                    vehicle.id,
                    &sim.state.map,
                    &sim.state.engine_catalog,
                    &sim.state.runtime.rail_type_badges,
                    &sim.state.road_type_catalog,
                );
                ctx
            },
        );
        ctx.set_grf_params(openttdrs_core::stack_params_for_grfid(
            &sim.state.newgrf_stack,
            engine.newgrf_grfid,
        ));
        // OpenTTD's rotor resolver exposes the physical aircraft direction in
        // var 1F while the selected view index is the rotor animation state.
        ctx.vars.insert(0x1F, u32::from(physical_direction));
        let palette_override =
            openttdrs_core::resolve_vehicle_colour_mapping_callback_with_ctx(engine, &mut ctx)
                .map(|mapping| {
                    mapping.palette_for_companies(
                        primary.as_u8(),
                        secondary.as_u8(),
                        engine.uses_2cc,
                    )
                })
                .or_else(|| {
                    engine.uses_2cc.then(|| {
                        openttdrs_core::TWOCC_PALETTE_BASE
                            + u16::from(primary.as_u8())
                            + u16::from(secondary.as_u8()) * 16
                    })
                });
        let layers = cache.handles_for_runtime_with_override_and_image_type(
            engine,
            frame,
            if vehicle.is_some() {
                VEHICLE_IMAGE_TYPE_ON_MAP
            } else {
                VEHICLE_IMAGE_TYPE_PURCHASE
            },
            None,
            primary,
            secondary,
            None,
            palette_override,
            &sim.state.runtime.twocc_action5_newgrf_sprites,
            &mut ctx,
            images,
        );
        if !layers.is_empty() {
            return layers;
        }
        palette_override
    } else {
        None
    };

    let Some(view) = engine.newgrf_view(frame) else {
        return Vec::new();
    };
    let policy = vehicle_image_policy(
        fallback_palette_override,
        primary,
        secondary,
        engine.uses_2cc,
    );
    let twocc_map = twocc_action5_map_for_palette(sim, fallback_palette_override);
    let handle = cache.handle_for_image(
        decoded_sprite_image_with_twocc_map(view, policy, twocc_map),
        images,
    );
    vec![NewGrfVehicleLayer {
        handle,
        x_offs: view.x_offs,
        y_offs: view.y_offs,
        width: view.width,
        height: view.height,
    }]
}

type DirHandles = [Handle<Image>; 8];

#[derive(Resource)]
pub(crate) struct TruckHandles {
    pub(super) bus: DirHandles,
    pub(super) bus_loaded: DirHandles,
    pub(super) truck: DirHandles,
    pub(super) truck_loaded: DirHandles,
    pub(super) ship: DirHandles,
    pub(super) ship_oil: DirHandles,
    pub(super) ship_coal: DirHandles,
    pub(super) ship_ferry: DirHandles,
    pub(super) aircraft: DirHandles,
    pub(super) aircraft_fokker: DirHandles,
    pub(super) aircraft_tricario: DirHandles,
    pub(super) aircraft_rotor: [Handle<Image>; 4],
    pub(super) train_groups: [DirHandles; TRAIN_GROUP_COUNT],
}

impl TruckHandles {
    pub(crate) fn load(asset_server: &AssetServer) -> Self {
        fn load_set(
            server: &AssetServer,
            layers: &[vehicle_gfx::VehicleLayerGfx; 8],
        ) -> DirHandles {
            [
                server.load(layers[0].path),
                server.load(layers[1].path),
                server.load(layers[2].path),
                server.load(layers[3].path),
                server.load(layers[4].path),
                server.load(layers[5].path),
                server.load(layers[6].path),
                server.load(layers[7].path),
            ]
        }
        Self {
            bus: load_set(asset_server, &BUS_VEHICLE_LAYERS),
            bus_loaded: load_set(asset_server, &BUS_VEHICLE_LAYERS_LOADED),
            truck: load_set(asset_server, &TRUCK_VEHICLE_LAYERS),
            truck_loaded: load_set(asset_server, &TRUCK_VEHICLE_LAYERS_LOADED),
            ship: load_set(asset_server, &SHIP_VEHICLE_LAYERS),
            ship_oil: load_set(asset_server, &SHIP_VEHICLE_LAYERS_OIL),
            ship_coal: load_set(asset_server, &SHIP_VEHICLE_LAYERS_COAL),
            ship_ferry: load_set(asset_server, &SHIP_VEHICLE_LAYERS_FERRY),
            aircraft: load_set(asset_server, &AIRCRAFT_VEHICLE_LAYERS),
            aircraft_fokker: load_set(asset_server, &AIRCRAFT_VEHICLE_LAYERS_FOKKER),
            aircraft_tricario: load_set(asset_server, &AIRCRAFT_VEHICLE_LAYERS_TRICARIO),
            aircraft_rotor: std::array::from_fn(|i| {
                asset_server.load(AIRCRAFT_ROTOR_LAYERS[i].path)
            }),
            train_groups: [
                load_set(asset_server, &TRAIN_VEHICLE_LAYERS_T0),
                load_set(asset_server, &TRAIN_VEHICLE_LAYERS_T1),
                load_set(asset_server, &TRAIN_VEHICLE_LAYERS),
                load_set(asset_server, &TRAIN_VEHICLE_LAYERS_TDIESEL),
                load_set(asset_server, &TRAIN_VEHICLE_LAYERS_TELECTRIC),
                load_set(asset_server, &TRAIN_WAGON_PASSENGER_LAYERS),
                load_set(asset_server, &TRAIN_WAGON_MAIL_LAYERS),
                load_set(asset_server, &TRAIN_WAGON_GOODS_LAYERS),
                load_set(asset_server, &TRAIN_WAGON_COAL_LAYERS),
                load_set(asset_server, &TRAIN_WAGON_COAL_LOADED_LAYERS),
                load_set(asset_server, &TRAIN_WAGON_IRON_ORE_LAYERS),
                load_set(asset_server, &TRAIN_WAGON_IRON_ORE_LOADED_LAYERS),
            ],
        }
    }

    pub(super) fn aircraft_rotor(&self, frame: usize) -> Handle<Image> {
        self.aircraft_rotor[frame.min(self.aircraft_rotor.len() - 1)].clone()
    }

    pub(crate) fn intro_sprite(&self, kind: VehicleKind, dir: usize) -> Handle<Image> {
        let i = dir.min(7);
        match kind {
            VehicleKind::Bus | VehicleKind::Tram => self.bus[i].clone(),
            VehicleKind::Aircraft => self.aircraft[i].clone(),
            VehicleKind::Train => self.train_groups[2][i].clone(),
            VehicleKind::Truck => self.truck[i].clone(),
            VehicleKind::Ship => self.ship[i].clone(),
        }
    }

    /// Sprite de la composición visual maglev del fondo del menú.
    ///
    /// OpenGFX no trae una capa vanilla separada para la locomotora Lev1 en
    /// este atlas reducido; el conjunto eléctrico es su representación más
    /// cercana y mantiene la silueta moderna a escala de mapa.
    pub(crate) fn intro_maglev_sprite(&self, dir: usize) -> Handle<Image> {
        self.train_groups[4][dir.min(7)].clone()
    }

    pub(crate) fn intro_sprite_for_engine(
        &self,
        engine: &openttdrs_core::EngineDef,
        dir: usize,
    ) -> Handle<Image> {
        let i = dir.min(7);
        match engine.kind {
            VehicleKind::Ship => match ship_image_index_for_engine(engine) {
                1 => self.ship_oil[i].clone(),
                2 => self.ship_coal[i].clone(),
                3 => self.ship_ferry[i].clone(),
                _ => self.ship[i].clone(),
            },
            VehicleKind::Aircraft => match engine.id {
                openttdrs_core::ENGINE_AIRCRAFT_FOKKER => self.aircraft_fokker[i].clone(),
                openttdrs_core::ENGINE_AIRCRAFT_TRICARIO => self.aircraft_tricario[i].clone(),
                _ => self.aircraft[i].clone(),
            },
            VehicleKind::Train => self.train_preview(engine.train_image_index, dir),
            other => self.intro_sprite(other, dir),
        }
    }

    pub(crate) fn train_preview(&self, image_index: u8, dir: usize) -> Handle<Image> {
        let group = usize::from(openttdrs_core::train_sprite_group(image_index))
            .min(TRAIN_GROUP_COAL_LOADED - 1);
        self.train_groups[group][dir.min(7)].clone()
    }

    fn for_vehicle_with_engine(
        &self,
        v: &Vehicle,
        dir: usize,
        engine: &EngineDef,
        company: Option<&CompanyColoredSprites>,
        owner_colour: Option<crate::sprites::CompanyColour>,
    ) -> Handle<Image> {
        let layer = &vehicle_layers_for_engine(v, engine)[dir];
        if let Some(c) = company {
            let handle = match owner_colour {
                Some(col) => c.vehicle_handle_for_colour(col, layer.path),
                None => c.vehicle_handle(layer.path),
            };
            if let Some(handle) = handle {
                return handle.clone();
            }
        }
        let i = dir;
        match v.kind {
            VehicleKind::Truck if v.uses_loaded_road_sprite() => self.truck_loaded[i].clone(),
            VehicleKind::Truck => self.truck[i].clone(),
            VehicleKind::Ship => match ship_image_index_for_vehicle(v, engine) {
                1 => self.ship_oil[i].clone(),
                2 => self.ship_coal[i].clone(),
                3 => self.ship_ferry[i].clone(),
                _ => self.ship[i].clone(),
            },
            VehicleKind::Bus | VehicleKind::Tram if v.uses_loaded_road_sprite() => {
                self.bus_loaded[i].clone()
            }
            VehicleKind::Bus | VehicleKind::Tram => self.bus[i].clone(),
            VehicleKind::Aircraft => {
                let engine_id = v
                    .engine_id
                    .unwrap_or_else(|| openttdrs_core::default_engine_id(v.kind));
                match engine_id {
                    openttdrs_core::ENGINE_AIRCRAFT_FOKKER => self.aircraft_fokker[i].clone(),
                    openttdrs_core::ENGINE_AIRCRAFT_TRICARIO => self.aircraft_tricario[i].clone(),
                    _ => self.aircraft[i].clone(),
                }
            }
            VehicleKind::Train => {
                let group = train_group_for_engine(engine, v);
                self.train_groups[group][i].clone()
            }
        }
    }

    /// Textura del sprite según la pose de render (extrapolada entre ticks de
    /// sim) resolviendo motores NewGRF en el catálogo de la partida. Los
    /// sprites custom ya resueltos tienen prioridad en
    /// `for_vehicle_with_newgrf_layers`; este método cubre sus fallbacks
    /// nativos, sombras y trailers.
    pub(super) fn for_vehicle_with_catalog(
        &self,
        v: &Vehicle,
        pose: openttdrs_core::VehiclePose,
        company: Option<&CompanyColoredSprites>,
        owner_colour: Option<crate::sprites::CompanyColour>,
        catalog: &[EngineDef],
        map: &Map,
    ) -> Handle<Image> {
        let engine = openttdrs_core::engine_for_vehicle_catalog(catalog, v);
        // La textura y sus offsets usan el mismo tramo que el ancla. La
        // dirección lógica del vagón sólo describe la entrada a la tesela.
        let dir = openttdrs_core::vehicle_sprite_direction_at_with_map(v, pose, Some(map));
        self.for_vehicle_with_engine(v, usize::from(dir.min(7)), engine, company, owner_colour)
    }

    /// Capas NewGRF con offsets individuales para el parent y sus children.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn for_vehicle_with_newgrf_layers(
        &self,
        v: &Vehicle,
        pose: openttdrs_core::VehiclePose,
        _company: Option<&CompanyColoredSprites>,
        owner_colour: Option<crate::sprites::CompanyColour>,
        sim: &crate::state::SimWorld,
        cache: &mut NewGrfTrainSpriteCache,
        images: &mut Assets<Image>,
    ) -> Vec<NewGrfVehicleLayer> {
        self.for_vehicle_with_newgrf_layers_and_image_type(
            v,
            pose,
            _company,
            owner_colour,
            sim,
            cache,
            images,
            VEHICLE_IMAGE_TYPE_ON_MAP,
        )
    }

    /// Resuelve un vehículo real con el `EngineImageType` propio del
    /// consumidor GUI o del mapa.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn for_vehicle_with_newgrf_layers_and_image_type(
        &self,
        v: &Vehicle,
        pose: openttdrs_core::VehiclePose,
        _company: Option<&CompanyColoredSprites>,
        owner_colour: Option<crate::sprites::CompanyColour>,
        sim: &crate::state::SimWorld,
        cache: &mut NewGrfTrainSpriteCache,
        images: &mut Assets<Image>,
        image_type: u8,
    ) -> Vec<NewGrfVehicleLayer> {
        // Las tiras laterales de lista, depósito y compra conservan la vista
        // de perfil aunque la unidad real esté doblando en el mapa.
        let map = (image_type == VEHICLE_IMAGE_TYPE_ON_MAP).then_some(&sim.state.map);
        let dir =
            usize::from(openttdrs_core::vehicle_sprite_direction_at_with_map(v, pose, map).min(7));
        if let Some(eid) = v.engine_id
            && let Some(eng) = super::engine_in_sim(sim, eid)
        {
            if eng.newgrf_runtime.is_none()
                && eng.newgrf_view(dir).is_none()
                && !(eng.kind == VehicleKind::Ship && eng.ship_image_index >= 0xFD)
            {
                return Vec::new();
            }
            let (livery_primary, livery_secondary) = super::vehicle_livery_colours(sim, v);
            let colour = owner_colour.unwrap_or(livery_primary);
            if eng.newgrf_runtime.is_some() {
                let colour_u8 = colour.as_u8();
                let mut ctx = openttdrs_core::action2_eval_ctx_for_unit_indexed(
                    &sim.state.vehicles,
                    &sim.state.runtime.fleet_index,
                    v.id,
                    sim.state.tick,
                    &sim.state.engine_catalog,
                    colour_u8,
                );
                openttdrs_core::enrich_vehicle_track_badge_vars(
                    &mut ctx,
                    &sim.state.vehicles,
                    v.id,
                    &sim.state.map,
                    &sim.state.engine_catalog,
                    &sim.state.runtime.rail_type_badges,
                    &sim.state.road_type_catalog,
                );
                ctx.set_grf_params(openttdrs_core::stack_params_for_grfid(
                    &sim.state.newgrf_stack,
                    eng.newgrf_grfid,
                ));
                let overriding_local_id = overriding_engine_local_id(sim, v, eng);
                let palette_override =
                    openttdrs_core::resolve_vehicle_colour_mapping_callback_with_ctx(eng, &mut ctx)
                        .map(|mapping| {
                            mapping.palette_for_companies(
                                colour.as_u8(),
                                livery_secondary.as_u8(),
                                eng.uses_2cc,
                            )
                        })
                        .or_else(|| {
                            eng.uses_2cc.then(|| {
                                openttdrs_core::TWOCC_PALETTE_BASE
                                    + u16::from(colour.as_u8())
                                    + u16::from(livery_secondary.as_u8()) * 16
                            })
                        });
                let layers = cache.handles_for_runtime_with_override_and_image_type(
                    eng,
                    dir,
                    image_type,
                    v.cargo_type,
                    colour,
                    livery_secondary,
                    overriding_local_id,
                    palette_override,
                    &sim.state.runtime.twocc_action5_newgrf_sprites,
                    &mut ctx,
                    images,
                );
                if !layers.is_empty() {
                    return layers;
                }
                // Un runtime puede existir para callbacks, SpriteStack o
                // grupos de carga aunque la pose actual no tenga una capa
                // resoluble. Si Action1 dejó una vista estática, conservarla
                // es preferible a saltar al sprite vanilla.
                if let Some(view) = eng.newgrf_view(dir) {
                    let policy = vehicle_image_policy(
                        palette_override,
                        colour,
                        livery_secondary,
                        eng.uses_2cc,
                    );
                    let twocc_map = twocc_action5_map_for_palette(sim, palette_override);
                    let handle = cache.handle_for_image(
                        decoded_sprite_image_with_twocc_map(view, policy, twocc_map),
                        images,
                    );
                    return vec![NewGrfVehicleLayer {
                        handle,
                        x_offs: view.x_offs,
                        y_offs: view.y_offs,
                        width: view.width,
                        height: view.height,
                    }];
                }
            } else if let Some(handle) =
                cache.handle_for_with_livery(eng, dir, colour, livery_secondary, images)
                && let Some(view) = eng.newgrf_view(dir)
            {
                return vec![NewGrfVehicleLayer {
                    handle,
                    x_offs: view.x_offs,
                    y_offs: view.y_offs,
                    width: view.width,
                    height: view.height,
                }];
            }
            if eng.kind == VehicleKind::Ship && eng.ship_image_index >= 0xFD {
                let base = &ship_layers_for_image_index(ship_image_index_for_engine(eng))[dir];
                return vec![NewGrfVehicleLayer {
                    handle: self.intro_sprite_for_engine(eng, dir),
                    x_offs: base.x_offs as i16,
                    y_offs: base.y_offs as i16,
                    width: base.w as u16,
                    height: base.h as u16,
                }];
            }
        }
        Vec::new()
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn distinct_test_handles() -> TruckHandles {
        fn set(base: u128) -> [Handle<Image>; 8] {
            std::array::from_fn(|dir| {
                Handle::Uuid(
                    bevy::asset::uuid::Uuid::from_u128(base + u128::try_from(dir).unwrap_or(0)),
                    std::marker::PhantomData,
                )
            })
        }

        TruckHandles {
            bus: set(1),
            bus_loaded: set(10),
            truck: set(20),
            truck_loaded: set(30),
            ship: set(40),
            ship_oil: set(50),
            ship_coal: set(60),
            ship_ferry: set(70),
            aircraft: set(80),
            aircraft_fokker: set(90),
            aircraft_tricario: set(100),
            aircraft_rotor: std::array::from_fn(|frame| {
                Handle::Uuid(
                    bevy::asset::uuid::Uuid::from_u128(110 + u128::try_from(frame).unwrap_or(0)),
                    std::marker::PhantomData,
                )
            }),
            train_groups: std::array::from_fn(|group| set(200 + group as u128 * 10)),
        }
    }

    #[test]
    fn wagon_texture_follows_the_projected_piece_in_both_directions() {
        use openttdrs_core::{DIR_E, DIR_N, DIR_NE, DIR_NW, DIR_S, DIR_SE, DIR_SW, DIR_W};
        let handles = distinct_test_handles();
        let engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_WAGON_GOODS).unwrap();
        let logical = TileCoord::new(1, 1);
        let rendered = TileCoord::new(2, 1);
        let mut map = Map::new_flat(4, 4, 0);
        let mut wagon = Vehicle::new(2, VehicleKind::Train, logical, rendered);
        wagon.prev_unit = Some(1);
        wagon.engine_id = Some(engine.id);
        let group = train_group_for_engine(engine, &wagon);

        // OpenTTD _vehicle_subcoord. Include switches with an alternative
        // straight track and the two parallel pairs from Kale.
        for (bits, entry, exit, expected) in [
            (0x03, DIR_NE, DIR_NE, DIR_NE),
            (0x03, DIR_SW, DIR_SW, DIR_SW),
            (0x03, DIR_SE, DIR_SE, DIR_SE),
            (0x03, DIR_NW, DIR_NW, DIR_NW),
            (0x0c, DIR_SE, DIR_NE, DIR_E),
            (0x0c, DIR_SW, DIR_NW, DIR_W),
            (0x29, DIR_NE, DIR_SE, DIR_E),
            (0x0c, DIR_NW, DIR_SW, DIR_W),
            (0x30, DIR_NE, DIR_NW, DIR_N),
            (0x15, DIR_SE, DIR_SW, DIR_S),
            (0x29, DIR_SW, DIR_SE, DIR_S),
            (0x30, DIR_NW, DIR_NE, DIR_N),
        ] {
            let mut tile = map.get(rendered).unwrap();
            tile.kind = TileKind::Rail;
            tile.m5 = bits;
            map.set_tile(rendered, tile).unwrap();
            wagon.direction = entry;
            let mut pose = openttdrs_core::VehiclePose::from_vehicle(&wagon);
            pose.pos = rendered;
            pose.train_route = Some((entry, exit));
            for mirrored in [false, true] {
                wagon.newgrf_mirrored = mirrored;
                let dir = if mirrored {
                    (expected + 4) % 8
                } else {
                    expected
                };
                let selected = handles.for_vehicle_with_catalog(
                    &wagon,
                    pose,
                    None,
                    None,
                    std::slice::from_ref(engine),
                    &map,
                );
                assert_eq!(
                    selected,
                    handles.train_groups[group][usize::from(dir)],
                    "bits={bits:#x}, {entry} -> {exit}, mirrored={mirrored}"
                );
            }
        }
    }

    #[test]
    fn catalog_fallback_uses_custom_train_image_group() {
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        engine.id = 0x7F20;
        engine.train_image_index = 20;

        let mut vehicle = Vehicle::new(
            200,
            VehicleKind::Train,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        vehicle.engine_id = Some(engine.id);
        vehicle.direction = openttdrs_core::DIR_E;
        let pose = openttdrs_core::VehiclePose::from_vehicle(&vehicle);
        let handles = distinct_test_handles();

        let selected = handles.for_vehicle_with_catalog(
            &vehicle,
            pose,
            None,
            None,
            std::slice::from_ref(&engine),
            &Map::new_flat(4, 4, 0),
        );

        assert_eq!(
            selected,
            handles.train_groups[4][openttdrs_core::DIR_E as usize]
        );
        assert_eq!(
            vehicle_layers_with_catalog(&vehicle, std::slice::from_ref(&engine))
                [openttdrs_core::DIR_E as usize]
                .path,
            TRAIN_VEHICLE_LAYERS_TELECTRIC[openttdrs_core::DIR_E as usize].path
        );
    }

    #[test]
    fn imported_wagons_keep_type_and_load_even_with_generic_goods_physics() {
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_WAGON_GOODS)
            .unwrap()
            .clone();
        let mut wagon = Vehicle::new(
            1697,
            VehicleKind::Train,
            TileCoord::new(182, 28),
            TileCoord::new(179, 32),
        );
        wagon.engine_id = Some(engine.id);
        wagon.prev_unit = Some(1696);
        wagon.capacity = 30;
        for (id, load, expected) in [
            (27, 0, "passenger"),
            (28, 12, "mail"),
            (29, 14, "coal"),
            (29, 15, "coal_loaded"),
            (32, 14, "goods"),
            (35, 14, "iron_ore"),
            (35, 15, "iron_ore_loaded"),
            (35, 30, "iron_ore_loaded"),
        ] {
            wagon.native_engine_type = Some(id);
            wagon.cargo = load;
            let layers = train_layers_for_engine(&engine, &wagon);
            for (dir, name) in ["n", "ne", "e", "se", "n", "ne", "e", "se"]
                .iter()
                .enumerate()
            {
                assert!(
                    layers[dir]
                        .path
                        .ends_with(&format!("vehicle_wagon_{expected}_{name}.png")),
                    "{}",
                    layers[dir].path
                );
            }
        }
        engine.newgrf_grfid = 1;
        assert_eq!(train_group_for_engine(&engine, &wagon), 7);
    }

    #[test]
    fn catalog_fallback_uses_custom_loaded_coal_wagon() {
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_WAGON_COAL)
            .expect("vanilla coal wagon")
            .clone();
        engine.id = 0x7F21;
        engine.train_image_index = 34;

        let mut vehicle = Vehicle::new(
            201,
            VehicleKind::Train,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        vehicle.engine_id = Some(engine.id);
        vehicle.capacity = 30;
        vehicle.cargo = 20;
        vehicle.direction = openttdrs_core::DIR_E;
        let pose = openttdrs_core::VehiclePose::from_vehicle(&vehicle);
        let handles = distinct_test_handles();

        let selected = handles.for_vehicle_with_catalog(
            &vehicle,
            pose,
            None,
            None,
            std::slice::from_ref(&engine),
            &Map::new_flat(4, 4, 0),
        );

        assert_eq!(
            selected,
            handles.train_groups[TRAIN_GROUP_COAL_LOADED][openttdrs_core::DIR_E as usize]
        );
    }

    #[test]
    fn catalog_fallback_uses_original_sprite_for_custom_ship() {
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_SHIP_MPS)
            .expect("vanilla ship")
            .clone();
        engine.id = 0x7F22;
        engine.ship_image_index = 0xFD;
        engine.original_image_index = 2;

        let mut vehicle = Vehicle::new(
            202,
            VehicleKind::Ship,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        vehicle.engine_id = Some(engine.id);
        vehicle.native_sprite_num = 0xFD;
        vehicle.ship_rotation = openttdrs_core::DIR_E;
        let pose = openttdrs_core::VehiclePose::from_vehicle(&vehicle);
        let handles = distinct_test_handles();

        let selected = handles.for_vehicle_with_catalog(
            &vehicle,
            pose,
            None,
            None,
            std::slice::from_ref(&engine),
            &Map::new_flat(4, 4, 0),
        );

        assert_eq!(selected, handles.ship_coal[openttdrs_core::DIR_E as usize]);
        assert_eq!(
            vehicle_layers_with_catalog(&vehicle, std::slice::from_ref(&engine))
                [openttdrs_core::DIR_E as usize]
                .path,
            SHIP_VEHICLE_LAYERS_COAL[openttdrs_core::DIR_E as usize].path
        );
    }

    #[test]
    fn custom_ship_sprite_uses_original_index_for_fallback() {
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_SHIP_MPS)
            .expect("vanilla ship")
            .clone();
        engine.ship_image_index = 0xFD;
        engine.original_image_index = 2;

        assert_eq!(ship_image_index_for_engine(&engine), 2);
        assert_eq!(
            ship_layers_for_image_index(ship_image_index_for_engine(&engine))[0].path,
            SHIP_VEHICLE_LAYERS_COAL[0].path
        );
    }

    #[test]
    fn invalid_original_ship_sprite_uses_mps_fallback() {
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_SHIP_MPS)
            .expect("vanilla ship")
            .clone();
        engine.ship_image_index = 0xFD;
        engine.original_image_index = 0xFD;

        assert_eq!(ship_image_index_for_engine(&engine), 0);
    }

    #[test]
    fn wagon_override_lookup_requires_a_matching_action3_assignment() {
        use openttdrs_core::newgrf_sprites::{TrainSpriteGraphics, WagonOverrideAssign};

        let grfid = 0x5445_5354;
        let mut head_engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        head_engine.id = 0x7F10;
        head_engine.newgrf_grfid = grfid;
        head_engine.newgrf_local_id = 1;
        let mut wagon_engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_WAGON_PASSENGER)
            .expect("vanilla wagon")
            .clone();
        wagon_engine.id = 0x7F11;
        wagon_engine.newgrf_grfid = grfid;
        wagon_engine.newgrf_local_id = 2;
        wagon_engine.newgrf_runtime = Some(Box::new(TrainSpriteGraphics {
            wagon_overrides: vec![WagonOverrideAssign {
                wagon_local_id: wagon_engine.newgrf_local_id,
                overriding_local_id: head_engine.newgrf_local_id,
                selector: 0xFF,
                set_id: 0,
            }],
            ..Default::default()
        }));

        let mut state = openttdrs_core::GameState::new(8, 8);
        state.engine_catalog.extend([head_engine, wagon_engine]);
        let mut head = Vehicle::new(
            1,
            VehicleKind::Train,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        head.engine_id = Some(0x7F10);
        head.next_unit = Some(2);
        let mut wagon = Vehicle::new(
            2,
            VehicleKind::Train,
            TileCoord::new(1, 1),
            TileCoord::new(2, 1),
        );
        wagon.engine_id = Some(0x7F11);
        wagon.prev_unit = Some(1);
        state.vehicles.extend([head.clone(), wagon.clone()]);
        let sim = crate::state::SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        };
        let wagon_engine = sim
            .state
            .engine_catalog
            .iter()
            .find(|engine| engine.id == 0x7F11)
            .expect("catalog wagon");

        assert_eq!(
            overriding_engine_local_id(&sim, &wagon, wagon_engine),
            Some(1)
        );
        assert_eq!(overriding_engine_local_id(&sim, &head, wagon_engine), None);

        let mut wagon_without_override = wagon_engine.clone();
        wagon_without_override
            .newgrf_runtime
            .as_mut()
            .expect("wagon override runtime")
            .wagon_overrides
            .clear();
        assert_eq!(
            overriding_engine_local_id(&sim, &wagon, &wagon_without_override),
            None
        );
        assert_eq!(
            wagon_without_override
                .newgrf_runtime
                .as_ref()
                .map(|runtime| runtime.has_wagon_override_u16(2, 1, None)),
            Some(false)
        );
    }

    #[test]
    fn custom_helicopter_rotor_uses_catalog_runtime_and_var_1f() {
        use openttdrs_core::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarTerm, DecodedSprite, TrainSpriteAssign,
            TrainSpriteGraphics,
        };

        let sprite = |offset: i16, red: u8| DecodedSprite {
            width: 1,
            height: 1,
            x_offs: offset,
            y_offs: 0,
            rgba: vec![red, 0, 0, 255],
            mask: Vec::new(),
        };
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_AIRCRAFT_DAKOTA)
            .expect("vanilla aircraft")
            .clone();
        engine.id = 0x7F02;
        engine.from_newgrf = true;
        engine.is_helicopter = true;
        engine.newgrf_local_id = 0x21;
        engine.newgrf_runtime = Some(Box::new(TrainSpriteGraphics {
            sets: vec![
                Vec::new(),
                vec![sprite(1, 11), sprite(2, 12), sprite(3, 13), sprite(4, 14)],
                vec![
                    sprite(11, 21),
                    sprite(12, 22),
                    sprite(13, 23),
                    sprite(14, 24),
                ],
            ],
            assigns: vec![TrainSpriteAssign {
                local_id: 0x21,
                set_id: 1,
            }],
            action2_var: [(
                1,
                Action2VarEntry {
                    first: Action2VarTerm {
                        variable: 0x1F,
                        param: None,
                        adjust: Action2VarAdjust {
                            and_mask: 0xFF,
                            ..Default::default()
                        },
                    },
                    ops: Vec::new(),
                    ranges: vec![(2, 3, 3)],
                    default: 1,
                },
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        }));

        let mut state = GameState::new(8, 8);
        state.engine_catalog.push(engine);
        let mut vehicle = Vehicle::new(
            77,
            VehicleKind::Aircraft,
            TileCoord::new(2, 2),
            TileCoord::new(3, 2),
        );
        vehicle.engine_id = Some(0x7F02);
        vehicle.direction = 3;
        state.vehicles.push(vehicle.clone());
        let sim = crate::state::SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        };
        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();

        let layer = custom_aircraft_rotor_layers(
            &vehicle,
            2,
            &sim,
            Some(CompanyColour::Red),
            &mut cache,
            &mut images,
        )
        .into_iter()
        .next()
        .expect("custom rotor layer");
        assert_eq!(layer.x_offs, 13);
        assert_eq!(
            images.get(&layer.handle).unwrap().data.as_deref(),
            Some(&[23, 0, 0, 255][..])
        );
    }

    #[test]
    fn runtime_vehicle_layers_receive_purchase_image_type() {
        use openttdrs_core::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarTerm, DecodedSprite, TrainSpriteAssign,
            TrainSpriteGraphics,
        };

        let sprite = |red: u8| DecodedSprite {
            width: 1,
            height: 1,
            x_offs: 0,
            y_offs: 0,
            rgba: vec![red, 0, 0, 255],
            mask: Vec::new(),
        };
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        engine.id = 0x7F06;
        engine.from_newgrf = true;
        engine.newgrf_local_id = 0;
        engine.newgrf_runtime = Some(Box::new(TrainSpriteGraphics {
            sets: vec![vec![sprite(10)], vec![sprite(20)]],
            assigns: vec![TrainSpriteAssign {
                local_id: 0,
                set_id: 0,
            }],
            action2_var: [(
                0,
                Action2VarEntry {
                    first: Action2VarTerm {
                        variable: 0x10,
                        param: None,
                        adjust: Action2VarAdjust {
                            and_mask: 0xFF,
                            ..Default::default()
                        },
                    },
                    ops: Vec::new(),
                    ranges: vec![(1, 0x20, 0x20)],
                    default: 0,
                },
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        }));

        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();
        let mut map_ctx = openttdrs_core::Action2EvalCtx::default();
        let map_layers = cache.handles_for_runtime_with_override_and_image_type(
            &engine,
            0,
            VEHICLE_IMAGE_TYPE_ON_MAP,
            None,
            CompanyColour::DarkBlue,
            CompanyColour::DarkBlue,
            None,
            None,
            &[],
            &mut map_ctx,
            &mut images,
        );
        let mut purchase_ctx = openttdrs_core::Action2EvalCtx::default();
        let purchase_layers = cache.handles_for_runtime_with_override_and_image_type(
            &engine,
            0,
            VEHICLE_IMAGE_TYPE_PURCHASE,
            None,
            CompanyColour::DarkBlue,
            CompanyColour::DarkBlue,
            None,
            None,
            &[],
            &mut purchase_ctx,
            &mut images,
        );

        let map_image = images
            .get(&map_layers.first().expect("map layer").handle)
            .expect("map image");
        let purchase_image = images
            .get(&purchase_layers.first().expect("purchase layer").handle)
            .expect("purchase image");
        assert_eq!(map_image.data.as_deref(), Some(&[10, 0, 0, 255][..]));
        assert_eq!(purchase_image.data.as_deref(), Some(&[20, 0, 0, 255][..]));
    }

    #[test]
    fn vehicle_preview_applies_colour_mapping_callback() {
        use openttdrs_core::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarTerm, DecodedSprite, TrainSpriteAssign,
            TrainSpriteGraphics,
        };

        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        engine.id = 0x7F07;
        engine.from_newgrf = true;
        engine.newgrf_grfid = 0x434F_4C52;
        engine.newgrf_local_id = 0;
        engine.vehicle_callback_mask = 1 << 6;
        engine.newgrf_runtime = Some(Box::new(TrainSpriteGraphics {
            sets: vec![vec![DecodedSprite {
                width: 1,
                height: 1,
                x_offs: 0,
                y_offs: 0,
                rgba: vec![255, 255, 255, 255],
                mask: vec![198],
            }]],
            assigns: vec![TrainSpriteAssign {
                local_id: 0,
                set_id: 0,
            }],
            action2_var: [(
                0,
                Action2VarEntry {
                    first: Action2VarTerm {
                        variable: 0x1A,
                        param: None,
                        adjust: Action2VarAdjust {
                            and_mask: 781,
                            ..Default::default()
                        },
                    },
                    ops: Vec::new(),
                    ranges: Vec::new(),
                    default: 0,
                },
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        }));

        let mut state = GameState::new(8, 8);
        state.engine_catalog.push(engine.clone());
        let sim = crate::state::SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        };
        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();

        let mut callback_ctx = vehicle_preview_action2_context(
            &sim,
            &engine,
            CompanyColour::Red,
            CompanyColour::DarkBlue,
        );
        let mapping = openttdrs_core::resolve_vehicle_colour_mapping_callback_with_ctx(
            &engine,
            &mut callback_ctx,
        )
        .expect("preview colour callback");
        assert_eq!(mapping.palette_id, 781);
        assert!(!mapping.apply_company_colour);

        let views = engine
            .newgrf_runtime
            .as_ref()
            .expect("runtime")
            .views_for_local_id_cargo_u16_ctx(0, None, &mut callback_ctx)
            .expect("preview views");
        assert_eq!(views[0].mask, vec![198]);

        let layers = custom_vehicle_layers_for_preview(
            &engine,
            &sim,
            CompanyColour::Red,
            CompanyColour::DarkBlue,
            &mut cache,
            &mut images,
        );
        let image = images
            .get(&layers.first().expect("preview layer").handle)
            .expect("preview image");
        assert_eq!(
            image.data.as_deref(),
            Some(
                openttdrs_core::bake_sprite_company_palette(
                    &engine.newgrf_runtime.as_ref().unwrap().sets[0][0],
                    CompanyColour::Green.as_u8(),
                )
                .as_slice()
            )
        );
        assert_ne!(
            image.data.as_deref(),
            Some(
                openttdrs_core::bake_sprite_company_palette(
                    &engine.newgrf_runtime.as_ref().unwrap().sets[0][0],
                    CompanyColour::Red.as_u8(),
                )
                .as_slice()
            )
        );

        let static_view = engine.newgrf_runtime.as_ref().expect("runtime").sets[0][0].clone();
        let mut static_engine = engine.clone();
        static_engine.newgrf_views = vec![static_view.clone()];
        static_engine
            .newgrf_runtime
            .as_mut()
            .expect("runtime")
            .sets
            .clear();
        let mut static_cache = NewGrfTrainSpriteCache::default();
        let mut static_images = Assets::<Image>::default();
        let static_layers = custom_vehicle_layers_for_preview(
            &static_engine,
            &sim,
            CompanyColour::Red,
            CompanyColour::DarkBlue,
            &mut static_cache,
            &mut static_images,
        );
        let static_image = static_images
            .get(&static_layers.first().expect("static preview layer").handle)
            .expect("static preview image");
        assert_eq!(
            static_image.data.as_deref(),
            Some(
                openttdrs_core::bake_sprite_company_palette(
                    &static_view,
                    CompanyColour::Green.as_u8(),
                )
                .as_slice()
            )
        );
    }

    #[test]
    fn vehicle_colour_mapping_uses_prepared_consist_context() {
        use openttdrs_core::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarTerm, DecodedSprite, TrainSpriteAssign,
            TrainSpriteGraphics,
        };

        let view = DecodedSprite {
            width: 1,
            height: 1,
            x_offs: 0,
            y_offs: 0,
            rgba: vec![255, 255, 255, 255],
            mask: vec![198],
        };
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        engine.id = 0x7F09;
        engine.from_newgrf = true;
        engine.newgrf_grfid = 0x434F_4C52;
        engine.newgrf_local_id = 0;
        engine.vehicle_callback_mask = 1 << 6;
        engine.newgrf_runtime = Some(Box::new(TrainSpriteGraphics {
            sets: vec![vec![view.clone()]],
            assigns: vec![TrainSpriteAssign {
                local_id: 0,
                set_id: 0,
            }],
            // `var 0xB4` is populated by the catalogue-aware consist context,
            // but not by the legacy vehicle-only callback helper.
            action2_var: [(
                0,
                Action2VarEntry {
                    first: Action2VarTerm {
                        variable: 0xB4,
                        param: None,
                        adjust: Action2VarAdjust {
                            and_mask: 0xFFFF,
                            ..Default::default()
                        },
                    },
                    ops: Vec::new(),
                    ranges: Vec::new(),
                    default: 0,
                },
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        }));

        let mut state = GameState::new(8, 8);
        state.engine_catalog.push(engine.clone());
        let mut vehicle = Vehicle::new(
            900,
            VehicleKind::Train,
            TileCoord::new(2, 2),
            TileCoord::new(3, 2),
        );
        vehicle.engine_id = Some(engine.id);
        vehicle.direction = openttdrs_core::DIR_E;
        vehicle.cur_speed = 781;
        state.vehicles.push(vehicle.clone());
        let sim = crate::state::SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        };
        let handles = distinct_test_handles();
        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();

        let layer = handles
            .for_vehicle_with_newgrf_layers(
                &vehicle,
                openttdrs_core::VehiclePose::from_vehicle(&vehicle),
                None,
                None,
                &sim,
                &mut cache,
                &mut images,
            )
            .into_iter()
            .next()
            .expect("prepared-context layer");
        assert_eq!(
            images.get(&layer.handle).unwrap().data.as_deref(),
            Some(
                openttdrs_core::bake_sprite_company_palette(&view, CompanyColour::Green.as_u8())
                    .as_slice(),
            )
        );
    }

    #[test]
    fn runtime_empty_layers_fall_back_to_static_catalog_view() {
        use openttdrs_core::newgrf_sprites::{DecodedSprite, TrainSpriteGraphics};

        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_TRAIN_KIRBY)
            .expect("vanilla train")
            .clone();
        engine.id = 0x7F08;
        engine.from_newgrf = true;
        engine.newgrf_grfid = 0x5354_4154;
        engine.newgrf_local_id = 0x12;
        engine.newgrf_views = vec![DecodedSprite {
            width: 2,
            height: 1,
            x_offs: 4,
            y_offs: -2,
            rgba: vec![77, 0, 0, 255, 77, 0, 0, 255],
            mask: Vec::new(),
        }];
        // El runtime se conserva para callbacks del motor, pero no tiene una
        // asignación para este ID; la vista Action1 sigue siendo válida.
        engine.newgrf_runtime = Some(Box::new(TrainSpriteGraphics::default()));

        let mut state = GameState::new(8, 8);
        state.engine_catalog.push(engine.clone());
        let mut vehicle = Vehicle::new(
            203,
            VehicleKind::Train,
            TileCoord::new(2, 2),
            TileCoord::new(3, 2),
        );
        vehicle.engine_id = Some(engine.id);
        vehicle.direction = openttdrs_core::DIR_E;
        state.vehicles.push(vehicle.clone());
        let sim = crate::state::SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        };
        let handles = distinct_test_handles();
        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();

        let layers = handles.for_vehicle_with_newgrf_layers(
            &vehicle,
            openttdrs_core::VehiclePose::from_vehicle(&vehicle),
            None,
            None,
            &sim,
            &mut cache,
            &mut images,
        );

        let layer = layers.first().expect("static catalog layer");
        assert_eq!((layer.x_offs, layer.y_offs), (4, -2));
        assert_eq!((layer.width, layer.height), (2, 1));
        assert_eq!(
            images.get(&layer.handle).unwrap().data.as_deref(),
            Some(&[77, 0, 0, 255, 77, 0, 0, 255][..])
        );
        assert_ne!(
            layer.handle,
            handles.train_groups[0][openttdrs_core::DIR_E as usize]
        );
    }

    #[test]
    fn custom_helicopter_rotor_sprite_stack_returns_all_layers() {
        use openttdrs_core::newgrf_sprites::{
            Action2VarAdjust, Action2VarEntry, Action2VarTerm, DecodedSprite, TrainSpriteAssign,
            TrainSpriteGraphics,
        };

        let sprite = |offset: i16, red: u8| DecodedSprite {
            width: 1,
            height: 1,
            x_offs: offset,
            y_offs: 0,
            rgba: vec![red, 0, 0, 255],
            mask: Vec::new(),
        };
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_AIRCRAFT_DAKOTA)
            .expect("vanilla aircraft")
            .clone();
        engine.id = 0x7F03;
        engine.from_newgrf = true;
        engine.is_helicopter = true;
        engine.sprite_stack = true;
        engine.newgrf_local_id = 0x22;
        engine.newgrf_runtime = Some(Box::new(TrainSpriteGraphics {
            sets: vec![
                Vec::new(),
                Vec::new(),
                vec![sprite(10, 10)],
                vec![sprite(20, 20)],
            ],
            assigns: vec![TrainSpriteAssign {
                local_id: 0x22,
                set_id: 1,
            }],
            action2_var: [(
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
                    ranges: vec![(2, 0, 0), (3, 1, 1)],
                    default: 3,
                },
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        }));

        let mut state = GameState::new(8, 8);
        state.engine_catalog.push(engine);
        let mut vehicle = Vehicle::new(
            78,
            VehicleKind::Aircraft,
            TileCoord::new(2, 2),
            TileCoord::new(3, 2),
        );
        vehicle.engine_id = Some(0x7F03);
        state.vehicles.push(vehicle.clone());
        let sim = crate::state::SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        };
        let mut cache = NewGrfTrainSpriteCache::default();
        let mut images = Assets::<Image>::default();

        let layers = custom_aircraft_rotor_layers(
            &vehicle,
            0,
            &sim,
            Some(CompanyColour::Red),
            &mut cache,
            &mut images,
        );
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].x_offs, 10);
        assert_eq!(layers[1].x_offs, 20);
    }
}
