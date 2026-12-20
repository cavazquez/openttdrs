//! Spawn: traducir PreviewPlan en entidades Bevy.

use bevy::prelude::*;
use openttdrs_core::Command;
use openttdrs_core::prelude::*;
use openttdrs_core::rail_station_footprint;

use crate::iso::{TILE_HALF_H, slope_half_h, tile_pos_half, tile_slope_and_min_z};
use crate::render::{CompanyColoredSprites, TileAtlas, WorldAssets};
use crate::state::SimWorld;
use crate::ui::toolbar::StationBuildState;

use super::BuildGhostPreview;
use super::PreviewNewGrfResources;
use super::bridge::{BridgeSpanPreviewSpawn, spawn_bridge_span_preview};
use super::dock::spawn_dock_preview;
use super::industry::spawn_industry_template_preview;
use super::plan::{PreviewPlan, TilePreviewKind, TilePreviewPlan, preview_tint, rail_signal_tint};
use super::rail_depot::{RailDepotPreviewSpawn, spawn_rail_depot_preview};
use super::rail_station::spawn_rail_station_area_sprite_preview;
use super::rail_waypoint::spawn_rail_waypoint_preview;
use super::road_depot::{RoadDepotPreviewSpawn, spawn_road_depot_preview};
use super::road_stop::{
    RoadStopPreviewSpawn, bus_stop_ground_path, spawn_road_stop_preview, truck_stop_ground_path,
};
use super::road_waypoint::spawn_road_waypoint_preview;
use super::ship_depot::spawn_ship_depot_preview;
use super::sprites::preview_image_for_action;
use super::station_coverage::{spawn_station_coverage_preview, station_preview_has_coverage};
use super::tunnel::spawn_tunnel_entrance_preview;
use super::validation::preview_build_command_valid;

use crate::sprites::StationTileClass;

/// Spawn de entidades según el plan de preview.
#[allow(clippy::too_many_arguments)] // parámetros ECS/assets de spawn
pub(crate) fn spawn_preview_plan(
    commands: &mut Commands,
    plan: &PreviewPlan,
    asset_server: &AssetServer,
    atlas: Option<&TileAtlas>,
    company: Option<&CompanyColoredSprites>,
    sim: &SimWorld,
    station_state: &StationBuildState,
    action: crate::ui::toolbar::BuildMenuAction,
    anim_cursor_frame: u8,
    preview_newgrf: &mut PreviewNewGrfResources<'_, '_>,
    world_assets: Option<&WorldAssets>,
    bridge_type: openttdrs_core::BridgeType,
) {
    match plan {
        PreviewPlan::None | PreviewPlan::HandledByDedicatedSystem => {}
        PreviewPlan::RailStation {
            origin,
            show_coverage,
        } => {
            spawn_rail_station_area_preview(
                commands,
                asset_server,
                atlas,
                world_assets,
                company,
                sim,
                station_state,
                *origin,
                *show_coverage,
            );
        }
        PreviewPlan::Airport {
            origin,
            show_coverage,
        } => {
            spawn_airport_preview(
                commands,
                asset_server,
                sim,
                station_state,
                *origin,
                *show_coverage,
            );
        }
        PreviewPlan::RailWaypoint { coord, valid } => {
            spawn_rail_waypoint_preview(
                commands,
                atlas,
                world_assets,
                company,
                &sim.state.map,
                *coord,
                *valid,
            );
        }
        PreviewPlan::RoadWaypoint { coord, valid } => {
            spawn_road_waypoint_preview(
                commands,
                asset_server,
                atlas,
                world_assets,
                &sim.state.map,
                *coord,
                *valid,
                &sim.state.runtime.foundation_newgrf_sprites,
                &mut preview_newgrf.action5_sprites,
                &mut preview_newgrf.images,
                &sim.state.road_type_catalog,
                sim.state.climate,
                &sim.state.newgrf_stack,
                &mut preview_newgrf.road_sprites,
                &sim.state.runtime.catenary_newgrf_sprites,
            );
        }
        PreviewPlan::ShipDepot { origin, dir, valid } => {
            spawn_ship_depot_preview(
                commands,
                asset_server,
                company,
                world_assets,
                &sim.state.map,
                *origin,
                *dir,
                *valid,
                sim.state.climate,
                sim.state.snow_line_height,
                &sim.state.canal_feature_catalog,
                &sim.state.runtime.canal_action5_newgrf_sprites,
                &mut preview_newgrf.action5_sprites,
                &mut preview_newgrf.images,
            );
        }
        PreviewPlan::Dock {
            origin,
            water,
            dir,
            valid,
        } => {
            spawn_dock_preview(
                commands,
                asset_server,
                company,
                &sim.state.map,
                *origin,
                *water,
                *dir,
                *valid,
            );
        }
        PreviewPlan::BridgeSpan { tiles, valid } => {
            let road_def = (action == crate::ui::toolbar::BuildMenuAction::RoadBridge)
                .then(|| {
                    openttdrs_core::road_type_def(
                        &sim.state.road_type_catalog,
                        sim.state.current_road_type,
                    )
                })
                .flatten();
            spawn_bridge_span_preview(
                commands,
                BridgeSpanPreviewSpawn {
                    asset_server,
                    action,
                    tiles,
                    map: &sim.state.map,
                    valid: *valid,
                    rail_type: sim.state.current_rail_type,
                    road_def,
                    road_catalog: &sim.state.road_type_catalog,
                    climate: sim.state.climate,
                    newgrf_stack: &sim.state.newgrf_stack,
                    road_sprites: &mut preview_newgrf.road_sprites,
                    tramway_newgrf: &sim.state.runtime.tramway_action5_newgrf_sprites,
                    catenary_newgrf: &sim.state.runtime.catenary_newgrf_sprites,
                    catenary_sprites: &mut preview_newgrf.catenary_sprites,
                    foundation_newgrf: &sim.state.runtime.foundation_newgrf_sprites,
                    action5_sprites: &mut preview_newgrf.action5_sprites,
                    images: &mut preview_newgrf.images,
                    bridge_assets: world_assets,
                    bridge_decks_newgrf: &sim.state.runtime.bridge_decks_newgrf_sprites,
                    bridge_type,
                    stations: &sim.state.stations,
                    road_stop_catalog: &sim.state.road_stop_spec_catalog,
                    bridge_spec_catalog: &sim.state.bridge_spec_catalog,
                },
            );
        }
        PreviewPlan::RailSignalDrag {
            tiles,
            signal_fract,
        } => {
            spawn_rail_signal_drag_preview(
                commands,
                &sim.state,
                tiles,
                *signal_fract,
                station_state,
            );
        }
        PreviewPlan::TileByTile { tiles } => {
            let custom_depot_def = (action == crate::ui::toolbar::BuildMenuAction::RoadDepot)
                .then(|| {
                    openttdrs_core::road_type_def(
                        &sim.state.road_type_catalog,
                        sim.state.current_road_type,
                    )
                })
                .flatten()
                .filter(|def| def.has_newgrf_specific_group(8));
            for tile_plan in tiles {
                spawn_tile_preview(
                    commands,
                    tile_plan,
                    asset_server,
                    atlas,
                    company,
                    world_assets,
                    &sim.state.map,
                    &sim.state.runtime.catenary_newgrf_sprites,
                    sim.state.climate,
                    sim.state.calendar.date,
                    &sim.state.runtime.rail_type_depot_newgrf,
                    action,
                    anim_cursor_frame,
                    custom_depot_def,
                    &sim.state.newgrf_stack,
                    preview_newgrf,
                );
            }
        }
    }
}

/// Spawn preview de estación de tren.
#[allow(clippy::too_many_arguments)] // parámetros ECS/assets de spawn
fn spawn_rail_station_area_preview(
    commands: &mut Commands,
    asset_server: &AssetServer,
    atlas: Option<&TileAtlas>,
    world_assets: Option<&WorldAssets>,
    company: Option<&CompanyColoredSprites>,
    sim: &SimWorld,
    station_state: &StationBuildState,
    origin: TileCoord,
    show_coverage: bool,
) {
    let (w, h) = rail_station_footprint(
        station_state.rail_axis_y,
        station_state.rail_platforms,
        station_state.rail_length,
    );
    let cmd = Command::PlaceRailStationArea {
        origin,
        axis_y: station_state.rail_axis_y,
        platforms: station_state.rail_platforms,
        length: station_state.rail_length,
    };
    let valid = command_would_fail(&sim.state, &cmd).is_none();

    if show_coverage {
        let anchor = (origin.x + (w - 1) / 2, origin.y + (h - 1) / 2);
        spawn_station_coverage_preview(
            commands,
            asset_server,
            &sim.state.map,
            &[anchor],
            station_preview_has_coverage(&sim.state.map, &sim.state.industries, anchor.0, anchor.1),
        );
    }

    spawn_rail_station_area_sprite_preview(
        commands,
        atlas,
        world_assets,
        company,
        &sim.state.map,
        origin,
        station_state.rail_axis_y,
        station_state.rail_platforms,
        station_state.rail_length,
        sim.state.current_rail_type,
        valid,
    );
}

/// Spawn preview de aeropuerto.
fn spawn_airport_preview(
    commands: &mut Commands,
    asset_server: &AssetServer,
    sim: &SimWorld,
    station_state: &StationBuildState,
    origin: TileCoord,
    show_coverage: bool,
) {
    use openttdrs_core::prelude::*;
    use openttdrs_core::{
        STATION_COVERAGE_RADIUS, airport_spec_def, airport_spec_footprint, airport_spec_tiles,
        newgrf_airport_footprint_with_layout, newgrf_airport_layout_selection_with_index,
        newgrf_airport_spec_def, newgrf_airport_tile_gfx_with_layout,
    };

    let spec = station_state.airport_spec;
    let axis_y = station_state.airport_axis_y;
    let current_newgrf = sim
        .state
        .current_airport_newgrf_id
        .and_then(|id| newgrf_airport_spec_def(&sim.state.airport_spec_catalog, id));
    let catchment = current_newgrf.map_or_else(
        || {
            airport_spec_def(spec)
                .map(|d| d.catchment)
                .unwrap_or(STATION_COVERAGE_RADIUS)
        },
        |def| def.catchment,
    );
    let selected_newgrf = current_newgrf.and_then(|def| {
        let (layout, rotation) =
            newgrf_airport_layout_selection_with_index(def, station_state.airport_layout, axis_y)?;
        let footprint = newgrf_airport_footprint_with_layout(def, Some(layout), axis_y)?;
        let tiles = newgrf_airport_tile_gfx_with_layout(
            origin,
            def,
            &sim.state.airport_tile_spec_catalog,
            axis_y,
            Some(layout),
            Some(rotation),
        )
        .into_iter()
        .map(|(coord, _)| coord)
        .collect::<Vec<_>>();
        Some((footprint, tiles))
    });
    let ((w, h), airport_tiles) = selected_newgrf.unwrap_or_else(|| {
        (
            airport_spec_footprint(spec, axis_y),
            airport_spec_tiles(origin, spec, axis_y)
                .map(|(coord, _)| coord)
                .collect(),
        )
    });
    let cmd = if let (Some(newgrf_spec_id), Some(layout)) = (
        station_state.airport_newgrf_spec_id,
        station_state.airport_layout,
    ) {
        Command::PlaceAirportAreaWithLayout {
            origin,
            newgrf_spec_id,
            layout,
            spec,
        }
    } else {
        Command::PlaceAirportArea {
            origin,
            axis_y,
            spec,
        }
    };
    let valid = command_would_fail(&sim.state, &cmd).is_none();
    let select = asset_server.load::<Image>("assets/opengfx/tiles/tile_select.png");
    let tint = if valid {
        Color::srgba(0.85, 0.95, 1.0, 0.95)
    } else {
        Color::srgba(1.0, 0.3, 0.25, 0.95)
    };

    for coord in airport_tiles {
        let Some(tile) = sim.state.map.get(coord) else {
            continue;
        };
        commands.spawn((
            BuildGhostPreview,
            Sprite {
                image: select.clone(),
                color: tint,
                ..default()
            },
            Transform::from_translation(crate::iso::tile_pos(coord.x, coord.y, tile.height, 3.0))
                .with_scale(Vec3::new(1.002, 1.002, 1.0)),
        ));
    }

    if show_coverage {
        let radius = catchment;
        let coverage_img = asset_server.load::<Image>("assets/opengfx/tiles/tile_select.png");
        let coverage_tint = Color::srgba(0.35, 0.85, 0.45, 0.28);
        for dy in -radius..=(h - 1 + radius) {
            for dx in -radius..=(w - 1 + radius) {
                let x = origin.x + dx;
                let y = origin.y + dy;
                if dx >= 0 && dy >= 0 && dx < w && dy < h {
                    continue;
                }
                let Some(tile) = sim.state.map.get(TileCoord::new(x, y)) else {
                    continue;
                };
                commands.spawn((
                    BuildGhostPreview,
                    Sprite {
                        image: coverage_img.clone(),
                        color: coverage_tint,
                        ..default()
                    },
                    Transform::from_translation(crate::iso::tile_pos(x, y, tile.height, 2.5))
                        .with_scale(Vec3::new(1.001, 1.001, 1.0)),
                ));
            }
        }
    }
}

/// Spawn preview de arrastre de señales ferroviarias.
fn spawn_rail_signal_drag_preview(
    commands: &mut Commands,
    state: &GameState,
    tiles: &[(i32, i32)],
    signal_fract: (u8, u8),
    station_state: &StationBuildState,
) {
    for &(px, py) in tiles {
        let coord = TileCoord::new(px, py);
        if state.map.get(coord).is_none() {
            continue;
        }
        let valid = preview_build_command_valid(
            state,
            crate::ui::toolbar::BuildMenuAction::RailSignals,
            coord,
            station_state,
            &[(px, py)],
            None,
            Some(signal_fract),
        );
        let tint = rail_signal_tint(valid);
        let (tileh, base_z) = tile_slope_and_min_z(&state.map, px as u32, py as u32);
        let half_h = if tileh == 0 {
            TILE_HALF_H
        } else {
            slope_half_h(tileh)
        };
        let pos = tile_pos_half(px, py, base_z, 0.05, half_h);
        commands.spawn((
            BuildGhostPreview,
            Sprite {
                color: tint,
                custom_size: Some(Vec2::new(64.0, 32.0)),
                ..default()
            },
            Transform::from_translation(pos),
        ));
    }
}

/// Spawn preview de un tile individual.
#[allow(clippy::too_many_arguments)] // parámetros ECS/assets de spawn
fn spawn_tile_preview(
    commands: &mut Commands,
    tile_plan: &TilePreviewPlan,
    asset_server: &AssetServer,
    atlas: Option<&TileAtlas>,
    company: Option<&CompanyColoredSprites>,
    world_assets: Option<&WorldAssets>,
    map: &Map,
    catenary_newgrf: &[Option<openttdrs_core::DecodedSprite>],
    climate: openttdrs_core::Climate,
    calendar_date: u32,
    rail_type_depot_newgrf: &[Option<openttdrs_core::RailSignalSpriteSpec>],
    action: crate::ui::toolbar::BuildMenuAction,
    anim_cursor_frame: u8,
    custom_depot_def: Option<&openttdrs_core::RoadTypeDef>,
    newgrf_stack: &[openttdrs_core::NewGrfEntry],
    preview_newgrf: &mut PreviewNewGrfResources<'_, '_>,
) {
    let coord = tile_plan.coord;
    let (px, py) = (coord.x, coord.y);
    let (tileh, base_z) = tile_slope_and_min_z(map, px as u32, py as u32);
    let half_h = if tileh == 0 {
        TILE_HALF_H
    } else {
        slope_half_h(tileh)
    };
    let tint = preview_tint(tile_plan.valid);

    match &tile_plan.kind {
        TilePreviewKind::Industry { spec } => {
            spawn_industry_template_preview(commands, asset_server, map, coord, *spec, tint);
        }
        TilePreviewKind::RoadStop { is_bus, dir } => {
            let (class, ground) = if *is_bus {
                (StationTileClass::Bus, bus_stop_ground_path(*dir))
            } else {
                (StationTileClass::Truck, truck_stop_ground_path(*dir))
            };
            spawn_road_stop_preview(
                commands,
                RoadStopPreviewSpawn {
                    px,
                    py,
                    base_z,
                    half_h,
                    class,
                    dir: *dir,
                    ground_path: ground,
                    tint,
                    asset_server,
                    company,
                },
            );
        }
        TilePreviewKind::Rail {
            bits,
            tileh,
            rail_type,
        } => {
            if *tileh == 0
                && matches!(*bits, crate::sprites::RAIL_TB_X | crate::sprites::RAIL_TB_Y)
                && matches!(
                    action,
                    crate::ui::toolbar::BuildMenuAction::Rail
                        | crate::ui::toolbar::BuildMenuAction::RailX
                        | crate::ui::toolbar::BuildMenuAction::RailY
                )
            {
                let handle = preview_newgrf
                    .rail_highlight
                    .get_or_insert_with(|| preview_newgrf.images.add(straight_rail_highlight()));
                let mut sprite = Sprite::from_image(handle.clone());
                sprite.flip_x = *bits == crate::sprites::RAIL_TB_Y;
                if !tile_plan.valid {
                    sprite.color = Color::srgb(1., 0.18, 0.16);
                }
                let center = tile_pos_half(px, py, base_z, 3., 16.);
                commands.spawn((
                    BuildGhostPreview,
                    sprite,
                    Transform::from_translation(center),
                ));
            } else if let Some(atlas) = atlas {
                spawn_rail_ghost_preview(
                    commands,
                    atlas,
                    RailGhostSpawn {
                        px,
                        py,
                        base_z,
                        half_h,
                        tileh: *tileh,
                        bits: *bits,
                        valid: tile_plan.valid,
                        rail_type: *rail_type,
                    },
                );
            }
        }
        TilePreviewKind::RoadDepot {
            dir,
            action5_replacement,
            show_tram_overlay,
        } => {
            spawn_road_depot_preview(
                commands,
                RoadDepotPreviewSpawn {
                    px,
                    py,
                    base_z,
                    half_h,
                    dir: *dir,
                    tint,
                    asset_server,
                    company,
                    action5_replacement: *action5_replacement,
                    show_tram_overlay: *show_tram_overlay,
                    custom_depot_def,
                    newgrf_stack,
                    road_sprites: &mut preview_newgrf.road_sprites,
                    images: &mut preview_newgrf.images,
                    map_width: map.dimensions().0,
                    world_assets,
                },
            );
        }
        TilePreviewKind::RailDepot { dir, rail_type } => {
            spawn_rail_depot_preview(
                commands,
                RailDepotPreviewSpawn {
                    px,
                    py,
                    base_z,
                    half_h,
                    dir: *dir,
                    rail_type: *rail_type,
                    tint,
                    asset_server,
                    company,
                    world_assets,
                    map_width: map.dimensions().0,
                    catenary_newgrf,
                    catenary_sprites: &mut preview_newgrf.catenary_sprites,
                    images: &mut preview_newgrf.images,
                    map,
                    climate,
                    calendar_date,
                    newgrf_stack,
                    rail_type_depot_newgrf,
                    signal_sprites: &mut preview_newgrf.signal_sprites,
                },
            );
        }
        TilePreviewKind::Road { path } => {
            commands.spawn((
                BuildGhostPreview,
                Sprite {
                    image: asset_server.load::<Image>(path.clone()),
                    color: tint,
                    ..default()
                },
                Transform::from_translation(tile_pos_half(px, py, base_z, 3.0, half_h))
                    .with_scale(Vec3::new(1.002, 1.002, 1.0)),
            ));
        }
        TilePreviewKind::Tunnel => {
            spawn_tunnel_entrance_preview(
                commands,
                asset_server,
                map,
                action,
                coord,
                tile_plan.valid,
            );
        }
        TilePreviewKind::GenericSprite => {
            if let Some(image) = preview_image_for_action(
                action,
                asset_server,
                &StationBuildState::default(),
                &[(px, py)],
                anim_cursor_frame,
            ) {
                commands.spawn((
                    BuildGhostPreview,
                    Sprite {
                        image,
                        color: tint,
                        ..default()
                    },
                    Transform::from_translation(tile_pos_half(px, py, base_z, 3.0, half_h))
                        .with_scale(Vec3::new(1.002, 1.002, 1.0)),
                ));
            }
        }
    }
}

struct RailGhostSpawn {
    px: i32,
    py: i32,
    base_z: u8,
    half_h: f32,
    tileh: u8,
    bits: u8,
    valid: bool,
    rail_type: openttdrs_core::RailType,
}

/// Dos carriles claros alineados con la diagonal isométrica. El terreno
/// queda visible hasta soltar el ratón. La misma máscara sirve para ambos ejes.
fn straight_rail_highlight() -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let mut pixels = vec![0_u8; 40 * 32 * 4];
    for col in 0_usize..32 {
        for rail in [0, 6] {
            let x = col + rail + 1;
            let y = 16 + 4 - col.div_ceil(2) + rail / 2;
            for (row, shade) in [148, 216, 216, 148].into_iter().enumerate() {
                let i = ((y + row) * 40 + x) * 4;
                pixels[i..i + 4].copy_from_slice(&[shade, shade, shade, 255]);
            }
        }
    }
    Image::new(
        Extent3d {
            width: 40,
            height: 32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

/// Spawn overlay de vía ferroviaria.
fn spawn_rail_ghost_preview(commands: &mut Commands, atlas: &TileAtlas, spawn: RailGhostSpawn) {
    let mut ids = Vec::new();
    crate::sprites::collect_rail_ghost_sprites_for_type(
        spawn.bits,
        spawn.tileh,
        spawn.rail_type,
        &mut ids,
    );
    let center = tile_pos_half(spawn.px, spawn.py, spawn.base_z, 3.0, spawn.half_h);
    for (i, sid) in ids.iter().copied().enumerate() {
        let base_overlay = match sid {
            1087..=1092 => sid - crate::sprites::MONO_RAIL_SPRITE_OFFSET,
            1169..=1174 => sid - crate::sprites::MAGLEV_RAIL_SPRITE_OFFSET,
            other => other,
        };
        let is_overlay = (1005..=1010).contains(&base_overlay);
        // OpenTTD: fantasma de vía en rojo (válido más claro; inválido más oscuro).
        let tint = if spawn.valid {
            if is_overlay {
                Color::srgba(2.8, 0.55, 0.45, 0.95)
            } else {
                Color::srgba(1.0, 0.28, 0.22, 0.55)
            }
        } else if is_overlay {
            Color::srgba(2.2, 0.25, 0.2, 0.9)
        } else {
            Color::srgba(0.85, 0.12, 0.1, 0.5)
        };
        let offset = crate::sprites::rail_ghost_overlay_offset(sid);
        let img = crate::sprites::rail_sprite_atlas_keys(sid)
            .into_iter()
            .find_map(|k| atlas.try_get(&k))
            .unwrap_or_else(|| atlas.get(&format!("rail_{sid}.png")));
        commands.spawn((
            BuildGhostPreview,
            img.sprite_colored(tint),
            Transform::from_translation(center + Vec3::new(offset.x, offset.y, i as f32 * 0.001)),
        ));
    }
}
