use bevy::prelude::*;
use openttdrs_core::prelude::*;
use openttdrs_core::{
    EngineDef, extrapolate_vehicle_pose, slope_dz_at_subtile, vehicle_sprite_direction_at_with_map,
    vehicle_subtile_at_with_map,
};

/// Pose de render con el lado de circulación de la partida.
#[must_use]
pub(crate) fn vehicle_pose_for_construction(
    v: &Vehicle,
    tick_alpha: f32,
    state: &GameState,
) -> openttdrs_core::VehiclePose {
    openttdrs_core::road_movement::extrapolate_vehicle_pose_with_map(
        v,
        tick_alpha,
        Some(&state.map),
    )
    .with_drive_on_right(state.construction.road_drive_on_right())
}

use crate::iso::{overlay_pos, road_vehicle_tile_anchor, tile_min_z, tile_slope_and_min_z};

use crate::render::viewport_sort::ParentSpriteBounds;
use crate::render::{viewport_insertion_key, viewport_source_depth};

use super::assets::{VehicleLayerGfx, vehicle_layers, vehicle_layers_with_catalog};

pub(super) fn vehicle_layer(
    v: &Vehicle,
    map: Option<&Map>,
    pose: openttdrs_core::VehiclePose,
) -> &'static VehicleLayerGfx {
    let dir = vehicle_sprite_direction_at_with_map(v, pose, map).min(7) as usize;
    &vehicle_layers(v)[dir]
}

pub(crate) fn vehicle_draw_anchor_from_pose(
    v: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
) -> (Vec2, u8, i32, i32) {
    let (sub_x, sub_y) = vehicle_subtile_at_with_map(v, pose, Some(map));
    let tile = physical_tile(v, pose);
    let (base_z, sub_z) = vehicle_surface(map, pose, sub_x, sub_y);
    let anchor = road_vehicle_tile_anchor(tile.x, tile.y, sub_x, sub_y, sub_z);
    (anchor, base_z, tile.x, tile.y)
}

fn physical_tile(v: &Vehicle, pose: openttdrs_core::VehiclePose) -> TileCoord {
    pose.physical_tile(pose.train_route.map_or(v.direction, |r| r.0))
}

/// `GetSlopePixelZ_TunnelBridge`. Un tablero puede pasar por encima de
/// otra vía. La altura y la inclinación las determina la rampa del tren.
fn vehicle_surface(map: &Map, pose: openttdrs_core::VehiclePose, x: f32, y: f32) -> (u8, f32) {
    use openttdrs_core::map::{SLOPE_NE, SLOPE_NW, SLOPE_SE, SLOPE_SW, bridge_surface_slope_and_z};
    let (tileh, _) = tile_slope_and_min_z(map, pose.pos.x as u32, pose.pos.y as u32);
    let base = tile_min_z(map, pose.pos);
    if let Some(tile) = map
        .get(pose.pos)
        .filter(|tile| tile.kind == TileKind::RailBridge)
    {
        let (slope, foundation) = bridge_surface_slope_and_z(tileh, tile.m5 & 1 == 0);
        let ramp_z = base.saturating_add(foundation);
        if pose.train_span_offset > 0 || slope != 0 {
            return (ramp_z.saturating_add(1), 0.0);
        }
        let incline = [SLOPE_NE, SLOPE_SE, SLOPE_SW, SLOPE_NW][usize::from(tile.m5 & 3)];
        return (ramp_z, slope_dz_at_subtile(x, y, incline));
    }
    (base, slope_dz_at_subtile(x, y, tileh))
}

/// Posición para centrar cámaras usando los offsets del catálogo NewGRF.
///
/// El fallback conserva exactamente la posición vanilla cuando el motor no
/// tiene una vista horneada en el catálogo; los grupos runtime sin una entidad
/// visual materializada siguen siendo responsabilidad del renderer.
#[must_use]
pub(crate) fn vehicle_world_position_with_catalog(
    v: &Vehicle,
    map: &Map,
    catalog: &[EngineDef],
) -> Vec3 {
    vehicle_sprite_pos_at_with_catalog(v, map, extrapolate_vehicle_pose(v, 0.0), Some(catalog))
}

#[cfg(test)]
pub(crate) fn vehicle_sprite_pos_at(
    v: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
) -> Vec3 {
    vehicle_sprite_pos_at_with_catalog(v, map, pose, None)
}

pub(crate) fn vehicle_sprite_pos_at_with_catalog(
    v: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
    catalog: Option<&[EngineDef]>,
) -> Vec3 {
    vehicle_sprite_geometry_at_with_catalog(v, map, pose, catalog).0
}

/// Centro y tamaño de la vista que corresponde a la posición de render.
///
/// Mantener esta geometría junto a `vehicle_sprite_pos_at_offsets` evita que
/// los consumidores de input vuelvan a aproximar un sprite con un radio fijo
/// cuando el catálogo NewGRF aporta offsets o dimensiones propias.
pub(crate) fn vehicle_sprite_geometry_at_with_catalog(
    v: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
    catalog: Option<&[EngineDef]>,
) -> (Vec3, Vec2) {
    let dir = vehicle_sprite_direction_at_with_map(v, pose, Some(map)).min(7) as usize;
    let (x_offs, y_offs, w, h) = if let Some(cat) = catalog
        && let Some(eid) = v.engine_id
        && let Some(eng) = openttdrs_core::engine_in_catalog(cat, eid)
        && let Some(view) = eng.newgrf_view(dir)
    {
        (
            f32::from(view.x_offs),
            f32::from(view.y_offs),
            f32::from(view.width),
            f32::from(view.height),
        )
    } else {
        let layer = catalog.map_or_else(
            || vehicle_layer(v, Some(map), pose),
            |cat| &vehicle_layers_with_catalog(v, cat)[dir],
        );
        (layer.x_offs, layer.y_offs, layer.w, layer.h)
    };
    (
        vehicle_sprite_pos_at_offsets(v, map, pose, x_offs, y_offs, w, h),
        Vec2::new(w.max(1.0), h.max(1.0)),
    )
}

/// Posición de una capa de vehículo que conserva sus offsets NFO individuales.
/// Las secuencias NewGRF (sprite-stack) comparten ancla, pero no
/// necesariamente tamaño/origen.
pub(crate) fn vehicle_sprite_pos_at_offsets(
    v: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
    x_offs: f32,
    y_offs: f32,
    width: f32,
    sprite_height: f32,
) -> Vec3 {
    let (anchor, height_base, tx, ty) = vehicle_draw_anchor_from_pose(v, map, pose);
    let world_height = height_base.saturating_add(v.altitude);
    overlay_pos(
        anchor,
        x_offs,
        y_offs,
        width,
        sprite_height,
        world_height,
        1.0,
        tx,
        ty,
    )
}

#[cfg(test)]
pub(crate) fn vehicle_sprite_pos(v: &Vehicle, map: &Map, tick_alpha: f32) -> Vec3 {
    vehicle_sprite_pos_at(v, map, extrapolate_vehicle_pose(v, tick_alpha))
}

/// Caja `Vehicle::bounds` que OpenTTD entrega a `AddSortableSpriteToDraw`.
///
/// Las coordenadas son píxeles de mundo (16 por tesela), no coordenadas de
/// pantalla. El cliente conserva la misma caja para que un vehículo pueda
/// competir con edificios, puentes y estaciones en el sorter global. El
/// `offset` de OpenTTD sólo corrige el ancla del sprite y no forma parte del
/// prisma de sorting, por eso no aparece aquí.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn vehicle_parent_bounds(
    v: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
) -> ParentSpriteBounds {
    let (sub_x, sub_y) = vehicle_subtile_at_with_map(v, pose, Some(map));
    let tile = physical_tile(v, pose);
    let world_x = tile
        .x
        .saturating_mul(16)
        .saturating_add(sub_x.round() as i32);
    let world_y = tile
        .y
        .saturating_mul(16)
        .saturating_add(sub_y.round() as i32);
    let (base, ramp_dz) =
        if v.kind == VehicleKind::Train && map.get_kind(pose.pos) == Some(TileKind::RailBridge) {
            vehicle_surface(map, pose, sub_x, sub_y)
        } else {
            (tile_min_z(map, pose.pos), 0.0)
        };
    let world_z = i32::from(base)
        .saturating_mul(i32::from(openttdrs_core::TILE_PIXEL_HEIGHT))
        .saturating_add(ramp_dz as i32)
        .saturating_add(
            i32::from(v.altitude).saturating_mul(i32::from(openttdrs_core::TILE_PIXEL_HEIGHT)),
        );

    let mut origin_dir = v.direction;
    if v.kind == VehicleKind::Train {
        origin_dir = openttdrs_core::vehicle_render_direction_at_with_map(v, pose, Some(map));
    }
    let (mut origin_x, mut origin_y, extent_x, extent_y, extent_z) = match v.kind {
        VehicleKind::Ship => match v.ship_rotation & 7 {
            openttdrs_core::DIR_NE | openttdrs_core::DIR_SW => (-16, -3, 32, 6, 6),
            openttdrs_core::DIR_SE | openttdrs_core::DIR_NW => (-3, -16, 6, 32, 6),
            _ => (-3, -3, 6, 6, 6),
        },
        VehicleKind::Aircraft => {
            let airborne = matches!(
                v.aircraft_phase,
                openttdrs_core::AircraftPhase::Takeoff
                    | openttdrs_core::AircraftPhase::Landing
                    | openttdrs_core::AircraftPhase::Flying
            );
            if airborne {
                (-1, -1, 24, 24, 5)
            } else {
                (-1, -1, 2, 2, 5)
            }
        }
        VehicleKind::Train if origin_dir % 2 == 1 => {
            let length = i32::from(v.unit_length.max(1));
            match origin_dir {
                openttdrs_core::DIR_NE => (-(length + 1) / 2, -1, length, 3, 6),
                openttdrs_core::DIR_NW => (-1, -(length + 1) / 2, 3, length, 6),
                openttdrs_core::DIR_SW => (-length / 2, -1, length, 3, 6),
                openttdrs_core::DIR_SE => (-1, -length / 2, 3, length, 6),
                _ => (-1, -1, 3, 3, 6),
            }
        }
        VehicleKind::Train | VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram => {
            (-1, -1, 3, 3, 6)
        }
    };
    if v.kind == VehicleKind::Ship && v.ship_pos_valid && v.direction != v.ship_rotation {
        // `Ship::UpdateDeltaXY` aplica esta corrección mientras el rumbo físico
        // cambió pero la rotación visible todavía lo alcanza.
        let rotation_x = v.ship_rotation_x_pos.unwrap_or(v.ship_x);
        let rotation_y = v.ship_rotation_y_pos.unwrap_or(v.ship_y);
        origin_x -= v.ship_x.saturating_sub(rotation_x);
        origin_y -= v.ship_y.saturating_sub(rotation_y);
    }
    ParentSpriteBounds::new(
        world_x + origin_x,
        world_y + origin_y,
        world_z,
        world_x + origin_x + extent_x - 1,
        world_y + origin_y + extent_y - 1,
        world_z + extent_z - 1,
    )
}

/// Clave de inserción estable para los vehículos de `ViewportAddVehicles`.
///
/// El bit alto del ordinal deja los vehículos después de los productores de
/// terreno de la misma tesela, como en el pase separado de OpenTTD. Los siete
/// bits restantes conservan un desempate reproducible entre unidades.
#[must_use]
pub(crate) fn vehicle_insertion_key(v: &Vehicle, pose: openttdrs_core::VehiclePose) -> u64 {
    let tile = physical_tile(v, pose);
    viewport_insertion_key(
        u32::try_from(tile.x).unwrap_or(0),
        u32::try_from(tile.y).unwrap_or(0),
        0x80 | (u8::try_from(v.id & 0x7F).unwrap_or(0)),
    )
}

/// Profundidad fuente del parent de vehículo antes de aplicar el sorter.
#[must_use]
pub(crate) fn vehicle_source_depth(
    v: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
    sprite_pos: Vec3,
) -> f32 {
    viewport_source_depth(
        sprite_pos.z,
        u32::try_from(physical_tile(v, pose).x).unwrap_or(0),
        map.dimensions().0,
    )
}

/// Posición de una capa auxiliar de aeronave (sombra o rotor) usando los
/// offsets NFO de esa capa contra el mismo punto continuo del vehículo.
pub(super) fn aircraft_aux_sprite_pos_at(
    v: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
    layer: &VehicleLayerGfx,
    airborne: bool,
    layer_z: f32,
) -> Vec3 {
    aircraft_aux_sprite_pos_at_offsets(
        v,
        map,
        pose,
        layer.x_offs,
        layer.y_offs,
        layer.w,
        layer.h,
        airborne,
        layer_z,
    )
}

/// Posición de una capa auxiliar con offsets entregados por un sprite NewGRF.
///
/// Los rotores custom no usan necesariamente las dimensiones del atlas
/// OpenGFX, pero conservan el mismo ancla aérea y la misma profundidad que la
/// capa vanilla.
#[allow(clippy::too_many_arguments)]
pub(super) fn aircraft_aux_sprite_pos_at_offsets(
    v: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
    x_offs: f32,
    y_offs: f32,
    width: f32,
    sprite_height: f32,
    airborne: bool,
    layer_z: f32,
) -> Vec3 {
    let (anchor, base_z, tx, ty) = vehicle_draw_anchor_from_pose(v, map, pose);
    let height = if airborne {
        base_z.saturating_add(v.altitude)
    } else {
        base_z
    };
    overlay_pos(
        anchor,
        x_offs,
        y_offs,
        width,
        sprite_height,
        height,
        layer_z,
        tx,
        ty,
    )
}

#[cfg(test)]
mod physical_position_tests {
    use super::*;

    #[test]
    fn ship_anchor_does_not_jump_at_fractional_tile_thresholds() {
        let state = GameState::new(32, 32);
        let mut ship = Vehicle::new(
            1,
            VehicleKind::Ship,
            TileCoord::new(5, 5),
            TileCoord::new(10, 5),
        );
        ship.ship_pos_valid = true;
        ship.ship_x = 5 * 16 + 15;
        ship.ship_y = 5 * 16 + 1;
        ship.cur_speed = 200;
        ship.progress = 254;
        ship.running = true;
        ship.path = [TileCoord::new(6, 5)].into();
        let physical_anchor = road_vehicle_tile_anchor(5, 5, 15.0, 1.0, 0.0);
        for scale in [1.0, 2.0, 4.0, 8.0] {
            for step in 0..=1024_u16 {
                let alpha = f32::from(step) / 1024.0;
                let pose = vehicle_pose_for_construction(&ship, alpha, &state);
                let (anchor, _, _, _) = vehicle_draw_anchor_from_pose(&ship, &state.map, pose);
                assert!(
                    (anchor / scale - physical_anchor / scale).length() <= 0.001,
                    "scale={scale} alpha={alpha}: {anchor:?} != {physical_anchor:?}"
                );
            }
        }
    }

    #[test]
    fn aircraft_anchor_keeps_physical_subtile_at_four_zooms() {
        let state = GameState::new(32, 32);
        let mut plane = Vehicle::new(
            1,
            VehicleKind::Aircraft,
            TileCoord::new(5, 5),
            TileCoord::new(10, 5),
        );
        plane.airport_subpos_valid = true;
        plane.airport_sub_x = 5 * 16 + 15;
        plane.airport_sub_y = 5 * 16 + 1;
        plane.cur_speed = 200;
        plane.progress = 254;
        plane.running = true;
        plane.path = [TileCoord::new(6, 5)].into();
        let physical_anchor = road_vehicle_tile_anchor(5, 5, 15.0, 1.0, 0.0);
        for fta in [false, true] {
            plane.airport_fta_active = fta;
            for scale in [1.0, 2.0, 4.0, 8.0] {
                for alpha in [0.0, 0.5, 0.8382349, 0.83823586, 1.0] {
                    let pose = vehicle_pose_for_construction(&plane, alpha, &state);
                    let (anchor, _, _, _) = vehicle_draw_anchor_from_pose(&plane, &state.map, pose);
                    assert!(
                        (anchor / scale - physical_anchor / scale).length() <= 0.001,
                        "FTA={fta} scale={scale} alpha={alpha}: {anchor:?} != {physical_anchor:?}"
                    );
                }
            }
        }
    }
}
