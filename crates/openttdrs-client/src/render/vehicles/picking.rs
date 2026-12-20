use bevy::prelude::*;
use openttdrs_core::extrapolate_vehicle_pose;
use openttdrs_core::prelude::*;

use crate::state::SimWorld;

use super::assets::{NewGrfTrainSpriteCache, NewGrfVehicleLayer, TruckHandles};
use super::pose::vehicle_sprite_geometry_at_with_catalog;

#[derive(Clone, Copy, Debug)]
struct VehiclePickBounds {
    min: Vec2,
    max: Vec2,
}

impl VehiclePickBounds {
    fn from_sprite(center: Vec2, size: Vec2) -> Self {
        let half = size * 0.5;
        // VehicleSpriteSeq::GetBounds uses an inclusive last quarter-pixel.
        // Vehicle::UpdateBoundingBoxCoordinates then extends only right
        // and bottom by 2 * ZOOM_BASE. Positive Y points up in Bevy.
        const END: f32 = 2.0 - 0.25;
        Self {
            min: center - half - Vec2::Y * END,
            max: center + half + Vec2::X * END,
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    fn contains(self, point: Vec2) -> bool {
        point.x >= self.min.x
            && point.x <= self.max.x
            && point.y >= self.min.y
            && point.y <= self.max.y
    }

    fn click_distance(self, point: Vec2) -> f32 {
        // CheckClickOnVehicle rounds the centre down in native coordinates.
        let center = (self.min + self.max) * 0.5;
        let native_center = Vec2::new((center.x * 4.0).floor(), (center.y * 4.0).ceil()) * 0.25;
        (native_center - point).abs().max_element()
    }
}

fn bounds_for_layer(
    vehicle: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
    layer: &NewGrfVehicleLayer,
) -> VehiclePickBounds {
    let center = super::pose::vehicle_sprite_pos_at_offsets(
        vehicle,
        map,
        pose,
        f32::from(layer.x_offs),
        f32::from(layer.y_offs),
        f32::from(layer.width),
        f32::from(layer.height),
    )
    .truncate();
    VehiclePickBounds::from_sprite(
        center,
        Vec2::new(
            f32::from(layer.width).max(1.0),
            f32::from(layer.height).max(1.0),
        ),
    )
}

fn bounds_for_layers(
    vehicle: &Vehicle,
    map: &Map,
    pose: openttdrs_core::VehiclePose,
    layers: &[NewGrfVehicleLayer],
) -> Option<VehiclePickBounds> {
    layers
        .iter()
        .map(|layer| bounds_for_layer(vehicle, map, pose, layer))
        .reduce(VehiclePickBounds::union)
}

fn vehicle_is_hidden_from_view(
    sim: &SimWorld,
    v: &Vehicle,
    pose: openttdrs_core::VehiclePose,
) -> bool {
    openttdrs_core::vehicle_hidden_from_view(&sim.state.map, v, pose.pos, pose.progress)
}

/// Tests with and without a sprite cache use the same geometry as map clicks.
#[cfg(test)]
pub(crate) fn pick_vehicle_id_at_world(world_pos: Vec2, sim: &SimWorld) -> Option<u32> {
    pick_vehicle_id_at_world_with_assets(world_pos, sim, None, None, None, None)
}

#[cfg(test)]
pub(crate) fn pick_vehicle_id_at_world_with_newgrf(
    world_pos: Vec2,
    sim: &SimWorld,
    trucks: &TruckHandles,
    cache: &mut NewGrfTrainSpriteCache,
    images: &mut Assets<Image>,
) -> Option<u32> {
    pick_vehicle_id_at_world_with_assets(
        world_pos,
        sim,
        None,
        Some(trucks),
        Some(cache),
        Some(images),
    )
}

/// Use the same pose and sprite layers as update_vehicles. Input can run
/// before the transforms for this frame have been written by the renderer.
#[must_use]
pub(crate) fn pick_vehicle_id_at_world_with_assets(
    world_pos: Vec2,
    sim: &SimWorld,
    clock: Option<&crate::simulation::SimClock>,
    trucks: Option<&TruckHandles>,
    cache: Option<&mut NewGrfTrainSpriteCache>,
    images: Option<&mut Assets<Image>>,
) -> Option<u32> {
    let mut cache = cache;
    let mut images = images;
    let mut closest = None;
    for v in &sim.state.vehicles {
        let pose = clock.map_or_else(
            || extrapolate_vehicle_pose(v, 0.0),
            |c| c.vehicle_pose(v, &sim.state),
        );
        if vehicle_is_hidden_from_view(sim, v, pose) {
            continue;
        }
        let bounds = match (trucks, cache.as_deref_mut(), images.as_deref_mut()) {
            (Some(trucks), Some(cache), Some(images)) => {
                let layers = trucks.for_vehicle_with_newgrf_layers(
                    v,
                    pose,
                    None,
                    Some(super::vehicle_livery_colour(sim, v)),
                    sim,
                    cache,
                    images,
                );
                bounds_for_layers(v, &sim.state.map, pose, &layers).unwrap_or_else(|| {
                    let (center, size) = vehicle_sprite_geometry_at_with_catalog(
                        v,
                        &sim.state.map,
                        pose,
                        Some(&sim.state.engine_catalog),
                    );
                    VehiclePickBounds::from_sprite(center.truncate(), size)
                })
            }
            _ => {
                let (center, size) = vehicle_sprite_geometry_at_with_catalog(
                    v,
                    &sim.state.map,
                    pose,
                    Some(&sim.state.engine_catalog),
                );
                VehiclePickBounds::from_sprite(center.truncate(), size)
            }
        };
        if !bounds.contains(world_pos) {
            continue;
        }
        let distance = bounds.click_distance(world_pos);
        if closest.is_none_or(|(closest_distance, _)| distance < closest_distance) {
            closest = Some((distance, v.id));
        }
    }
    closest.map(|(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_click_bounds_extend_only_the_last_column_and_row() {
        let b = VehiclePickBounds::from_sprite(Vec2::ZERO, Vec2::new(20., 12.));
        assert!(b.contains(Vec2::new(11.75, -7.75)));
        assert!(!b.contains(Vec2::new(12., 0.)));
        assert!(!b.contains(Vec2::new(0., -8.)));
        assert!(!b.contains(Vec2::new(-10.25, 0.)));
        assert!(!b.contains(Vec2::new(0., 6.25)));
        assert_eq!(b.click_distance(Vec2::new(3.75, 3.25)), 4.0);
    }
}
