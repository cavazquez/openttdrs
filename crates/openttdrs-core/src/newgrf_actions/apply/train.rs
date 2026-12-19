//! Aplicación de Action0 `Trains` desde el `NewGRF` stack.

use std::collections::HashSet;
use std::path::Path;

use crate::GameState;
use crate::cargo::CargoType;
use crate::cargo_spec::CargoSpecDef;
use crate::engine::{
    EngineDef, next_free_engine_id, vanilla_engine_catalog, vanilla_ship_image_index_for_local_id,
};
use crate::newgrf_type_tables::{GrfTypeTranslationTables, cargo_from_local_id_with_catalog};
use crate::vehicle::VehicleKind;

use super::super::action0::{
    ACTION0_FEATURE_AIRCRAFT, ACTION0_FEATURE_ROAD_VEHICLES, ACTION0_FEATURE_SHIPS,
    collect_train_metas_from_grf, collect_vehicle_metas_from_grf,
};

fn vehicle_price_bases(kind: VehicleKind) -> (i64, i64) {
    match kind {
        VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram => (14_000, 1_600),
        VehicleKind::Ship => (65_000, 5_600),
        VehicleKind::Aircraft => (700_000, 9_600),
        VehicleKind::Train => (400_000, 5_200),
    }
}

/// Aplica las operaciones Action0 de orden de compra después de que todos los
/// vehículos del stack estén materializados, como `CommitVehicleListOrderChanges`.
fn apply_purchase_list_order_changes(catalog: &mut Vec<EngineDef>) {
    let changes = catalog
        .iter()
        .filter_map(|engine| {
            engine.purchase_list_order_target.map(|target| {
                (
                    engine.id,
                    engine.kind,
                    engine.newgrf_grfid,
                    engine.newgrf_local_id,
                    target,
                )
            })
        })
        .collect::<Vec<_>>();
    for (source_id, kind, grfid, source_local_id, target_local_id) in changes {
        if source_local_id == target_local_id {
            continue;
        }
        let Some(source_index) = catalog.iter().position(|engine| engine.id == source_id) else {
            continue;
        };
        let Some(target_index) = catalog.iter().position(|engine| {
            engine.kind == kind
                && engine.newgrf_grfid == grfid
                && engine.newgrf_local_id == target_local_id
        }) else {
            continue;
        };
        if source_index == target_index {
            continue;
        }
        let source = catalog.remove(source_index);
        let insert_index = catalog
            .iter()
            .position(|engine| {
                engine.kind == kind
                    && engine.newgrf_grfid == grfid
                    && engine.newgrf_local_id == target_local_id
            })
            .unwrap_or(target_index.min(catalog.len()));
        catalog.insert(insert_index, source);
    }
}

/// Resuelve `Action0 0x20` desde IDs locales del GRF a IDs globales del
/// catálogo, una vez que se cargaron todos los vehículos del stack.
fn resolve_variant_parent_links(catalog: &mut [EngineDef]) {
    let links = catalog
        .iter()
        .filter_map(|engine| {
            engine
                .newgrf_variant_parent_local_id
                .map(|parent_local_id| {
                    (
                        engine.id,
                        engine.kind,
                        engine.newgrf_grfid,
                        engine.newgrf_local_id,
                        parent_local_id,
                    )
                })
        })
        .collect::<Vec<_>>();

    for engine in catalog.iter_mut() {
        engine.variant_parent_id = None;
    }

    for (source_id, kind, grfid, source_local_id, parent_local_id) in links {
        if source_local_id == parent_local_id {
            continue;
        }
        let Some(parent_id) = catalog
            .iter()
            .find(|engine| {
                engine.kind == kind
                    && engine.newgrf_grfid == grfid
                    && engine.newgrf_local_id == parent_local_id
            })
            .map(|engine| engine.id)
        else {
            continue;
        };
        if let Some(source) = catalog.iter_mut().find(|engine| engine.id == source_id) {
            source.variant_parent_id = Some(parent_id);
        }
    }

    // Native FinaliseEngineArray drops a relation that would create a cycle.
    // Do the same per source so malformed GRFs cannot make list traversal loop.
    let ids = catalog.iter().map(|engine| engine.id).collect::<Vec<_>>();
    for source_id in ids {
        let mut seen = HashSet::new();
        let mut current = Some(source_id);
        let mut cyclic = false;
        while let Some(id) = current {
            if !seen.insert(id) {
                cyclic = true;
                break;
            }
            current = catalog
                .iter()
                .find(|engine| engine.id == id)
                .and_then(|engine| engine.variant_parent_id);
        }
        if cyclic && let Some(source) = catalog.iter_mut().find(|engine| engine.id == source_id) {
            source.variant_parent_id = None;
        }
    }
}

/// Traduce `EngineInfo::refit_mask` desde los slots locales del GRF al
/// `CargoType` global, equivalente a `TranslateRefitMask` de `newgrf.cpp`.
fn translate_legacy_refit_mask(
    raw_mask: u32,
    cargo_tables: &GrfTypeTranslationTables,
    grf_version: u8,
    climate: crate::world_gen::Climate,
    cargo_catalog: &[CargoSpecDef],
) -> u32 {
    let mut translated = 0u32;
    for bit in 0..u32::BITS {
        if raw_mask & (1u32 << bit) == 0 {
            continue;
        }
        let Some(local_id) = u8::try_from(bit).ok() else {
            continue;
        };
        let Some(cargo) = cargo_from_local_id_with_catalog(
            Some(cargo_tables),
            grf_version,
            local_id,
            climate,
            cargo_catalog,
        ) else {
            continue;
        };
        if u32::from(cargo.cargo_id()) < u32::BITS {
            translated |= 1u32 << cargo.cargo_id();
        }
    }
    translated
}

fn resolve_vehicle_badges(
    local_ids: &[u16],
    badge_labels: &[String],
    badge_catalog: &[crate::badge::BadgeDef],
    grfid: u32,
) -> (Vec<u16>, Vec<u16>, Vec<String>) {
    crate::badge::resolve_badge_local_ids(local_ids, badge_labels, badge_catalog, grfid)
}

fn resolve_ctt_cargo_indices(
    indices: &[u8],
    tables: &GrfTypeTranslationTables,
    grf_version: u8,
    climate: crate::world_gen::Climate,
    cargo_catalog: &[CargoSpecDef],
) -> Vec<CargoType> {
    let mut cargos = Vec::new();
    for &local_id in indices {
        let Some(cargo) = cargo_from_local_id_with_catalog(
            Some(tables),
            grf_version,
            local_id,
            climate,
            cargo_catalog,
        ) else {
            continue;
        };
        if !cargos.contains(&cargo) {
            cargos.push(cargo);
        }
    }
    cargos
}

fn resolve_vehicle_default_cargo(
    parsed: Option<CargoType>,
    local_id: Option<u8>,
    tables: &GrfTypeTranslationTables,
    grf_version: u8,
    climate: crate::world_gen::Climate,
    cargo_catalog: &[CargoSpecDef],
) -> Option<CargoType> {
    local_id.map_or(parsed, |local_id| {
        (local_id != u8::MAX)
            .then(|| {
                cargo_from_local_id_with_catalog(
                    Some(tables),
                    grf_version,
                    local_id,
                    climate,
                    cargo_catalog,
                )
            })
            .flatten()
    })
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn push_feature_vehicles(
    catalog: &mut Vec<EngineDef>,
    data: &[u8],
    feature: u8,
    grfid: u32,
    climate_bit: u8,
    badge_catalog: &[crate::badge::BadgeDef],
    badge_labels: &[String],
    cargo_tables: &GrfTypeTranslationTables,
    grf_version: u8,
    climate: crate::world_gen::Climate,
    cargo_catalog: &[CargoSpecDef],
    diagnostics: &mut Vec<String>,
) {
    let metas = collect_vehicle_metas_from_grf(data, feature);
    let gfx =
        crate::newgrf_sprites::collect_feature_sprite_graphics(data, feature).unwrap_or_default();
    for meta in metas {
        if meta.climate_mask & climate_bit == 0 {
            continue;
        }
        let Some(id) = next_free_engine_id(catalog) else {
            break;
        };
        let cargo = resolve_vehicle_default_cargo(
            meta.cargo,
            meta.default_cargo_local_id,
            cargo_tables,
            grf_version,
            climate,
            cargo_catalog,
        );
        let ctt_include_cargos = resolve_ctt_cargo_indices(
            &meta.ctt_include_cargo_indices,
            cargo_tables,
            grf_version,
            climate,
            cargo_catalog,
        );
        let ctt_exclude_cargos = resolve_ctt_cargo_indices(
            &meta.ctt_exclude_cargo_indices,
            cargo_tables,
            grf_version,
            climate,
            cargo_catalog,
        );
        let mut ctx = crate::newgrf_sprites::Action2EvalCtx::default();
        let views = gfx
            .views_for_local_id_cargo_u16_ctx(meta.local_id, cargo, &mut ctx)
            .map_or_default(<[crate::newgrf_sprites::DecodedSprite]>::to_vec);
        let has_cargo_groups = gfx
            .specific_assigns
            .keys()
            .any(|(local_id, _)| u16::from(*local_id) == meta.local_id);
        let has_cargo_groups = has_cargo_groups
            || gfx
                .extended_specific_assigns
                .keys()
                .any(|(local_id, _)| *local_id == meta.local_id);
        let has_extended_id = gfx
            .extended_assigns
            .iter()
            .any(|(local_id, _)| *local_id == meta.local_id);
        // Un SpriteStack estático también necesita conservar el grafo: el
        // cliente resuelve cada slot con var 10 aunque no haya random ni
        // variational que, por sí solos, obliguen a mantenerlo.
        let newgrf_runtime = if meta.sprite_stack
            || gfx.needs_runtime_resolve()
            || has_cargo_groups
            || has_extended_id
            || !gfx.wagon_overrides.is_empty()
            || meta.callback_mask & (1 << 6) != 0
        {
            Some(Box::new(gfx.clone()))
        } else {
            None
        };
        let (price_base, running_base) = vehicle_price_bases(meta.kind);
        let legacy_refit_mask = translate_legacy_refit_mask(
            meta.legacy_refit_mask,
            cargo_tables,
            grf_version,
            climate,
            cargo_catalog,
        );
        let (badges, newgrf_badge_translation, unresolved_badges) =
            resolve_vehicle_badges(&meta.badge_local_ids, badge_labels, badge_catalog, grfid);
        for label in unresolved_badges {
            diagnostics.push(format!(
                "vehicle '{}': badge '{}' no resuelto",
                meta.name, label
            ));
        }
        catalog.push(EngineDef {
            id,
            kind: meta.kind,
            name: meta.name,
            max_speed: meta.max_speed,
            price: (price_base * i64::from(meta.price_factor)) >> 8,
            running_cost_year: (running_base * i64::from(meta.running_cost_factor)) >> 8,
            capacity: meta.capacity,
            mail_capacity: meta.mail_capacity,
            cargo,
            power_hp: meta.power_hp,
            weight_t: meta.weight_t,
            intro_year: meta.intro_year,
            reliability_pct: 85,
            reliability_spd_dec: meta.reliability_spd_dec,
            lifelength_years: meta.lifelength_years,
            model_life_years: meta.model_life_years,
            retire_early_years: meta.retire_early_years,
            purchase_list_order_target: meta.purchase_list_order_target,
            variant_parent_id: None,
            newgrf_variant_parent_local_id: meta.variant_parent_local_id,
            extra_flags: meta.extra_flags,
            no_default_cargo_multiplier: meta.no_default_cargo_multiplier,
            no_breakdown_smoke: meta.no_breakdown_smoke,
            cargo_age_period: meta.cargo_age_period,
            ship_acceleration: meta.ship_acceleration,
            ship_refittable: meta.kind != VehicleKind::Ship || meta.ship_refittable,
            load_amount: meta.load_amount,
            train_image_index: 0,
            ship_image_index: meta.ship_image_index,
            original_image_index: if meta.kind == VehicleKind::Ship {
                vanilla_ship_image_index_for_local_id(meta.local_id)
            } else {
                0
            },
            dual_headed: false,
            rail_engine_class: 0,
            rail_is_mu: false,
            uses_2cc: meta.uses_2cc,
            rail_tilts: false,
            curve_speed_mod: 0,
            pow_wag_power: 0,
            pow_wag_weight: 0,
            from_newgrf: true,
            tractive_effort: 0,
            air_drag: 0,
            shorten_factor: 0,
            required_rail_type: None,
            refit_mask: (legacy_refit_mask | meta.refit_mask) & !meta.refit_exclude_mask,
            refit_cost: meta.refit_cost,
            ctt_include_cargos,
            ctt_exclude_cargos,
            cargo_classes_allowed: meta.cargo_classes_allowed,
            cargo_classes_disallowed: meta.cargo_classes_disallowed,
            cargo_classes_required: meta.cargo_classes_required,
            cargo_classes_specified: meta.cargo_classes_specified,
            is_helicopter: meta.is_helicopter,
            is_large_aircraft: meta.is_large_aircraft,
            aircraft_range: meta.aircraft_range,
            sprite_stack: meta.sprite_stack,
            ocean_speed_frac: meta.ocean_speed_frac,
            canal_speed_frac: meta.canal_speed_frac,
            sound_effect: meta.sound_effect,
            visual_effect: meta.visual_effect,
            newgrf_views: views,
            newgrf_local_id: meta.local_id,
            newgrf_runtime,
            newgrf_grfid: grfid,
            newgrf_grf_version: grf_version,
            newgrf_type_tables: (!cargo_tables.is_empty()).then_some(cargo_tables.clone()),
            vehicle_callback_mask: meta.callback_mask,
            badges,
            newgrf_badge_translation,
        });
    }
}

/// Reconstruye el catálogo de motores (vanilla + Action0/1/2/3 de los cuatro
/// features de vehículos).
#[allow(clippy::too_many_lines)]
pub fn apply_newgrf_vehicles_trains(state: &mut GameState, search_dirs: &[&Path]) {
    let mut catalog = vanilla_engine_catalog();
    let badge_catalog = state.badge_catalog.clone();
    let stack = state.newgrf_stack.clone();
    let climate_bit = state.climate.newgrf_landscape_bit();
    for entry in &stack {
        if !entry.enabled {
            continue;
        }
        let Some(path) = search_dirs
            .iter()
            .map(|d| d.join(&entry.filename))
            .find(|p| p.is_file())
        else {
            continue;
        };
        let Ok(data) = std::fs::read(&path) else {
            continue;
        };
        let metas = collect_train_metas_from_grf(&data);
        let type_tables = crate::newgrf_type_tables::collect_type_tables_from_grf(&data);
        let badge_labels = type_tables.badges.clone();
        let cargo_tables = type_tables;
        let gfx = crate::newgrf_sprites::collect_train_sprite_graphics(&data).unwrap_or_default();
        // Action0 conserva el id local del primer vehículo del bloque; no lo
        // sustituimos por el índice de aparición porque CB16 necesita volver a
        // localizar partes articuladas dentro del mismo GRF.
        for meta in metas {
            if meta.climate_mask & climate_bit == 0 {
                continue;
            }
            let Some(id) = next_free_engine_id(&catalog) else {
                break;
            };
            let local_id = meta.local_id;
            let cargo = resolve_vehicle_default_cargo(
                meta.cargo,
                meta.default_cargo_local_id,
                &cargo_tables,
                entry.grf_version,
                state.climate,
                &state.cargo_spec_catalog,
            );
            let ctt_include_cargos = resolve_ctt_cargo_indices(
                &meta.ctt_include_cargo_indices,
                &cargo_tables,
                entry.grf_version,
                state.climate,
                &state.cargo_spec_catalog,
            );
            let ctt_exclude_cargos = resolve_ctt_cargo_indices(
                &meta.ctt_exclude_cargo_indices,
                &cargo_tables,
                entry.grf_version,
                state.climate,
                &state.cargo_spec_catalog,
            );
            let views = gfx
                .views_for_local_id_u16(local_id)
                .map_or_default(<[crate::newgrf_sprites::DecodedSprite]>::to_vec);
            let has_extended_id = gfx.extended_assigns.iter().any(|(id, _)| *id == local_id);
            // El flag SpriteStack cambia la forma de consumir Action1/2 aun
            // cuando la selección sea estática; no perder el grafo aquí.
            let newgrf_runtime = if meta.sprite_stack
                || gfx.needs_runtime_resolve()
                || has_extended_id
                || !gfx.wagon_overrides.is_empty()
                || meta.callback_mask & (1 << 6) != 0
            {
                Some(Box::new(gfx.clone()))
            } else {
                None
            };
            let (badges, newgrf_badge_translation, unresolved_badges) = resolve_vehicle_badges(
                &meta.badge_local_ids,
                &badge_labels,
                &badge_catalog,
                entry.grfid,
            );
            for label in unresolved_badges {
                state.runtime.newgrf_diagnostics.push(format!(
                    "vehicle '{}': badge '{}' no resuelto",
                    meta.name, label
                ));
            }
            catalog.push(EngineDef {
                id,
                kind: VehicleKind::Train,
                name: meta.name,
                max_speed: meta.max_speed,
                price: (400_000_i64 * i64::from(meta.price_factor)) >> 8,
                running_cost_year: (5_200 * i64::from(meta.running_cost_factor)) >> 8,
                capacity: meta.capacity,
                mail_capacity: 0,
                cargo,
                power_hp: meta.power_hp,
                weight_t: meta.weight_t,
                intro_year: meta.intro_year,
                reliability_pct: 85,
                reliability_spd_dec: meta.reliability_spd_dec,
                lifelength_years: meta.lifelength_years,
                model_life_years: meta.model_life_years,
                retire_early_years: 0,
                purchase_list_order_target: None,
                variant_parent_id: None,
                newgrf_variant_parent_local_id: None,
                extra_flags: meta.extra_flags,
                no_default_cargo_multiplier: meta.no_default_cargo_multiplier,
                no_breakdown_smoke: meta.no_breakdown_smoke,
                cargo_age_period: crate::engine::DEFAULT_CARGO_AGE_PERIOD,
                ship_acceleration: 0,
                ship_refittable: true,
                load_amount: meta.load_amount,
                train_image_index: meta.train_image_index,
                ship_image_index: 0,
                original_image_index: 0,
                dual_headed: meta.dual_headed,
                rail_engine_class: meta.rail_engine_class,
                rail_is_mu: meta.rail_is_mu,
                uses_2cc: meta.uses_2cc,
                rail_tilts: meta.rail_tilts,
                curve_speed_mod: meta.curve_speed_mod,
                pow_wag_power: meta.pow_wag_power,
                pow_wag_weight: meta.pow_wag_weight,
                from_newgrf: true,
                tractive_effort: meta.tractive_effort,
                air_drag: meta.air_drag,
                shorten_factor: meta.shorten_factor,
                required_rail_type: meta.required_rail_type,
                refit_mask: meta.refit_mask,
                refit_cost: meta.refit_cost,
                ctt_include_cargos,
                ctt_exclude_cargos,
                cargo_classes_allowed: meta.cargo_classes_allowed,
                cargo_classes_disallowed: meta.cargo_classes_disallowed,
                cargo_classes_required: meta.cargo_classes_required,
                cargo_classes_specified: meta.cargo_classes_specified,
                is_helicopter: false,
                is_large_aircraft: false,
                aircraft_range: 0,
                sprite_stack: meta.sprite_stack,
                ocean_speed_frac: 0,
                canal_speed_frac: 0,
                sound_effect: 0,
                visual_effect: meta.visual_effect,
                newgrf_views: views,
                newgrf_local_id: local_id,
                newgrf_runtime,
                newgrf_grfid: entry.grfid,
                newgrf_grf_version: entry.grf_version,
                newgrf_type_tables: (!cargo_tables.is_empty()).then_some(cargo_tables.clone()),
                vehicle_callback_mask: meta.callback_mask,
                badges,
                newgrf_badge_translation,
            });
        }

        for feature in [
            ACTION0_FEATURE_ROAD_VEHICLES,
            ACTION0_FEATURE_SHIPS,
            ACTION0_FEATURE_AIRCRAFT,
        ] {
            push_feature_vehicles(
                &mut catalog,
                &data,
                feature,
                entry.grfid,
                climate_bit,
                &badge_catalog,
                &badge_labels,
                &cargo_tables,
                entry.grf_version,
                state.climate,
                &state.cargo_spec_catalog,
                &mut state.runtime.newgrf_diagnostics,
            );
        }
    }
    resolve_variant_parent_links(&mut catalog);
    apply_purchase_list_order_changes(&mut catalog);
    state.engine_catalog = catalog;
    crate::sav::rehydrate_sav_vehicle_engines(state);
}

/// Aplica trains con directorios de búsqueda por defecto.
pub fn apply_newgrf_vehicles_trains_default_dirs(state: &mut GameState) {
    let owned = super::default_newgrf_search_dirs();
    let refs: Vec<&Path> = owned.iter().map(AsRef::as_ref).collect();
    apply_newgrf_vehicles_trains(state, &refs);
}
