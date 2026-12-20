use std::collections::HashMap;

use bevy::ecs::change_detection::DetectChangesMut;
use bevy::prelude::*;
use openttdrs_core::prelude::*;

use crate::render::{
    CompanyColoredSprites, ViewportSortableChild, ViewportSortableParent,
    ViewportSortablePromotableChild, ViewportSortableSegmentedChild,
    ViewportSortableSegmentedSource,
};
use crate::simulation::SimClock;
use crate::state::SimWorld;

use super::assets::{
    NewGrfTrainSpriteCache, NewGrfVehicleLayer, TruckHandles, custom_aircraft_rotor_layers,
    vehicle_layers_with_catalog,
};
use super::pose::{
    aircraft_aux_sprite_pos_at, aircraft_aux_sprite_pos_at_offsets, vehicle_insertion_key,
    vehicle_parent_bounds, vehicle_pose_for_construction, vehicle_source_depth,
    vehicle_sprite_pos_at_offsets, vehicle_sprite_pos_at_with_catalog,
};
use super::spawn::{vehicle_cargo_color, vehicle_cargo_label};

/// Índice `Vehicle.id` → posición en `GameState::vehicles` (evita `find` O(V) por sprite).
#[derive(Resource, Default)]
pub(crate) struct VehicleIndex {
    pub(super) core: openttdrs_core::FleetIndex,
}

impl VehicleIndex {
    pub(crate) fn rebuild(&mut self, vehicles: &[Vehicle]) {
        self.core.rebuild(vehicles);
    }

    /// Refresh after a load/tick/command so sprite callbacks see topology
    /// changes made late in the tick, including retired or replaced units.
    pub(crate) fn rebuild_state(&mut self, state: &mut GameState) {
        // La pose y la carga cambian sin modificar los enlaces del tren.
        // Las dos vistas se validan por contenido también al reemplazar el SAV.
        state.runtime.fleet_index.ensure_current(&state.vehicles);
        self.core.ensure_current(&state.vehicles);
    }
}

pub(crate) fn rebuild_vehicle_index(mut sim: ResMut<SimWorld>, mut idx: ResMut<VehicleIndex>) {
    idx.rebuild_state(&mut sim.state);
}

#[derive(Component)]
pub(crate) struct VehicleSprite(pub(crate) u32);

#[derive(Component)]
pub(crate) struct AircraftShadowSprite(pub(super) u32);

#[derive(Component)]
pub(crate) struct AircraftRotorSprite(pub(super) u32);

/// Capa adicional del rotor auxiliar de un helicóptero `SpriteStack`.
#[derive(Component)]
pub(crate) struct AircraftRotorStackSprite {
    pub(super) vehicle_id: u32,
    pub(super) stack_index: usize,
}

/// Sprite de vagón enganchado (mismo id de cabeza + offset visual).
#[derive(Component)]
pub(crate) struct ConsistUnitSprite {
    pub(super) head_id: u32,
    pub(super) unit_index: usize,
}

/// Capa adicional de una secuencia `EngineMiscFlag::SpriteStack`.
///
/// El id es directo para que las unidades de un consist y los cuerpos
/// principales puedan compartir el mismo sistema de sincronización.
#[derive(Component)]
pub(crate) struct VehicleNewGrfStackSprite {
    pub(super) vehicle_id: u32,
    pub(super) stack_index: usize,
}

#[derive(Component)]
pub(crate) struct VehicleCargoLabel(pub(super) u32);

fn vehicle_is_hidden_from_view(
    sim: &SimWorld,
    v: &Vehicle,
    pose: openttdrs_core::VehiclePose,
) -> bool {
    openttdrs_core::vehicle_hidden_from_view(&sim.state.map, v, pose.pos, pose.progress)
}

fn vehicle_owner_colour(sim: &SimWorld, v: &Vehicle) -> crate::sprites::CompanyColour {
    super::vehicle_livery_colour(sim, v)
}

pub(super) fn vehicle_tint(v: &Vehicle) -> Color {
    if v.pbs_stuck {
        Color::srgb(1.0, 0.75, 0.35)
    } else {
        Color::WHITE
    }
}

fn vehicle_cargo_label_pos(vehicle_pos: Vec3) -> Vec3 {
    Vec3::new(vehicle_pos.x, vehicle_pos.y + 21.0, vehicle_pos.z + 0.35)
}

/// Resultado de Action2 que un parent y sus children comparten dentro de un
/// solo `update_vehicles`. La pose forma parte del resultado para que un
/// trailer comparta su propia pose proyectada con todos sus children.
struct ResolvedNewGrfStack {
    vehicle_id: u32,
    pose: openttdrs_core::VehiclePose,
    layers: Vec<NewGrfVehicleLayer>,
}

/// Actualiza sólo la traslación que entrega la simulación.
///
/// La `Z` de un parent/child sortable es salida de
/// `sort_viewport_sortable_parents`, no pose de entrada. Reescribirla con la
/// profundidad fuente en un frame estable deshace el sort aunque sus entradas
/// no hayan cambiado.
fn set_vehicle_translation_if_changed(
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

/// Evita propagar un cambio de sprite al renderer cuando la resolución de la
/// capa ya produjo exactamente el mismo asset y tint. Esto importa también
/// para children: aunque no sean parents del sorter, Bevy los extrae de nuevo
/// cuando un `Sprite` queda marcado como cambiado.
fn set_sprite_image_if_changed(sprite: &mut Mut<Sprite>, image: Handle<Image>) {
    if sprite.image != image {
        sprite.image = image;
    }
}

fn set_sprite_color_if_changed(sprite: &mut Mut<Sprite>, color: Color) {
    if sprite.color != color {
        sprite.color = color;
    }
}

fn set_segmented_source_if_changed(
    source: &mut Mut<ViewportSortableSegmentedSource>,
    next: ViewportSortableSegmentedSource,
) {
    // `Sprite` deliberately does not implement `PartialEq`. Las capas de
    // vehículos sólo cambian imagen/color y el transform conserva los campos
    // por defecto, así que comparar esos datos evita marcar la fuente en cada
    // tick sin perder una animación o remap de la capa.
    if source.sprite.image != next.sprite.image
        || source.sprite.color != next.sprite.color
        || source.transform != next.transform
    {
        **source = next;
    }
}

#[must_use]
fn aircraft_rotor_frame(v: &Vehicle, tick: u64) -> usize {
    if !v.running || v.awaiting_load_window || v.cur_speed == 0 {
        0
    } else {
        1 + usize::try_from((tick / 2) % 3).unwrap_or(0)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn update_vehicles(
    mut commands: Commands,
    sim: Res<SimWorld>,
    sim_clock: Res<SimClock>,
    trucks: Res<TruckHandles>,
    mut company: ResMut<CompanyColoredSprites>,
    vehicle_index: Res<VehicleIndex>,
    mut cache: ResMut<NewGrfTrainSpriteCache>,
    mut images: ResMut<Assets<Image>>,
    mut q: Query<(
        Entity,
        &VehicleSprite,
        &mut Transform,
        &mut Sprite,
        &mut Visibility,
        Option<&mut ViewportSortableParent>,
    )>,
    mut trailers: Query<
        (
            Entity,
            &ConsistUnitSprite,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
            Option<&mut ViewportSortableParent>,
        ),
        (
            Without<VehicleSprite>,
            Without<AircraftShadowSprite>,
            Without<AircraftRotorSprite>,
        ),
    >,
    mut stack_layers: Query<
        (
            Entity,
            &VehicleNewGrfStackSprite,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
            &mut ViewportSortableChild,
            Option<&mut ViewportSortablePromotableChild>,
            Option<&mut ViewportSortableSegmentedChild>,
            Option<&mut ViewportSortableSegmentedSource>,
        ),
        (
            Without<VehicleSprite>,
            Without<ConsistUnitSprite>,
            Without<VehicleCargoLabel>,
            Without<AircraftShadowSprite>,
            Without<AircraftRotorSprite>,
            Without<AircraftRotorStackSprite>,
        ),
    >,
    mut labels: Query<
        (
            &VehicleCargoLabel,
            &mut Transform,
            &mut Text2d,
            &mut TextColor,
            &mut Visibility,
        ),
        (
            Without<VehicleSprite>,
            Without<ConsistUnitSprite>,
            Without<AircraftShadowSprite>,
            Without<AircraftRotorSprite>,
        ),
    >,
    mut shadows: Query<
        (
            &AircraftShadowSprite,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
            Option<&mut ViewportSortableChild>,
        ),
        (
            Without<VehicleSprite>,
            Without<ConsistUnitSprite>,
            Without<VehicleCargoLabel>,
            Without<AircraftRotorSprite>,
        ),
    >,
    mut rotors: Query<
        (
            &AircraftRotorSprite,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
            Option<&mut ViewportSortableChild>,
        ),
        (
            Without<VehicleSprite>,
            Without<ConsistUnitSprite>,
            Without<VehicleCargoLabel>,
            Without<AircraftShadowSprite>,
        ),
    >,
    mut rotor_stack_layers: Query<
        (
            &AircraftRotorStackSprite,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
            &mut ViewportSortableChild,
        ),
        (
            Without<VehicleSprite>,
            Without<ConsistUnitSprite>,
            Without<VehicleCargoLabel>,
            Without<AircraftShadowSprite>,
            Without<AircraftRotorSprite>,
            Without<VehicleNewGrfStackSprite>,
        ),
    >,
) {
    let _measurement = crate::performance::measure(crate::performance::Phase::Vehicles);
    for c in &sim.state.companies {
        company.ensure_palette(
            crate::sprites::CompanyColour::from_u8(c.colour),
            &mut images,
        );
    }

    // Vive sólo durante este update: cada entity parent materializa una vez
    // su secuencia Action2 y sus children consumen exactamente ese resultado.
    // La clave es la entity, no el id de cabeza, para no cruzar trailers ni
    // poses discretas con la pose interpolada de otra representación.
    let mut stack_layers_by_parent: HashMap<Entity, ResolvedNewGrfStack> = HashMap::new();
    let mut rotor_layers_by_vehicle: HashMap<u32, Vec<NewGrfVehicleLayer>> = HashMap::new();
    let mut rendered_vehicle_layers_by_id: HashMap<u32, NewGrfVehicleLayer> = HashMap::new();
    let mut rendered_vehicle_positions =
        (!labels.is_empty()).then(|| HashMap::with_capacity(sim.state.vehicles.len()));
    // A follower can be visible while its head is hidden. Resolve lazily per
    // chain, using the same head pose/clock as the head sprite.
    let mut train_poses_by_head: HashMap<u32, Vec<openttdrs_core::VehiclePose>> = HashMap::new();
    for (entity, vs, mut transform, mut sprite, mut visibility, parent) in &mut q {
        let Some(i) = vehicle_index.core.slot(vs.0) else {
            continue;
        };
        let Some(v) = sim.state.vehicles.get(i) else {
            continue;
        };
        let pose = vehicle_pose_for_construction(v, sim_clock.tick_alpha, &sim.state);
        if vehicle_is_hidden_from_view(&sim, v, pose) {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Visible);
        let mut pos3 = vehicle_sprite_pos_at_with_catalog(
            v,
            &sim.state.map,
            pose,
            Some(&sim.state.engine_catalog),
        );
        let colour = vehicle_owner_colour(&sim, v);
        company.ensure_palette(colour, &mut images);
        let layers = trucks.for_vehicle_with_newgrf_layers(
            v,
            pose,
            Some(&company),
            Some(colour),
            &sim,
            &mut cache,
            &mut images,
        );
        if let Some(layer) = layers.first() {
            pos3 = vehicle_sprite_pos_at_offsets(
                v,
                &sim.state.map,
                pose,
                f32::from(layer.x_offs),
                f32::from(layer.y_offs),
                f32::from(layer.width),
                f32::from(layer.height),
            );
        }
        let source_depth = vehicle_source_depth(v, &sim.state.map, pose, pos3);
        pos3.z = source_depth;
        if let Some(positions) = rendered_vehicle_positions.as_mut() {
            positions.insert(v.id, pos3);
        }
        let preserves_sorted_depth = parent.is_some();
        set_vehicle_translation_if_changed(&mut transform, pos3, preserves_sorted_depth);
        if let Some(mut parent) = parent {
            parent.set_if_neq(ViewportSortableParent {
                sprite_id: parent.sprite_id,
                bounds: vehicle_parent_bounds(v, &sim.state.map, pose),
                insertion_key: vehicle_insertion_key(v, pose),
                source_depth,
            });
        }
        let image = layers
            .first()
            .map(|layer| layer.handle.clone())
            .unwrap_or_else(|| {
                trucks.for_vehicle_with_catalog(
                    v,
                    pose,
                    Some(&company),
                    Some(colour),
                    &sim.state.engine_catalog,
                    &sim.state.map,
                )
            });
        if let Some(layer) = layers.first() {
            rendered_vehicle_layers_by_id.insert(v.id, layer.clone());
        }
        set_sprite_image_if_changed(&mut sprite, image);
        set_sprite_color_if_changed(&mut sprite, vehicle_tint(v));
        if super::vehicle_uses_newgrf_stack(&sim, v) {
            stack_layers_by_parent.insert(
                entity,
                ResolvedNewGrfStack {
                    vehicle_id: v.id,
                    pose,
                    layers,
                },
            );
        }
    }

    for (entity, trailer, mut transform, mut sprite, mut visibility, parent) in &mut trailers {
        let Some(i) = vehicle_index.core.slot(trailer.head_id) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(head) = sim.state.vehicles.get(i) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let ids = vehicle_index.core.consist(head.id);
        let Some(&uid) = ids.get(trailer.unit_index) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(unit) = vehicle_index
            .core
            .slot(uid)
            .and_then(|slot| sim.state.vehicles.get(slot))
        else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let trailer_pose = if head.kind == VehicleKind::Train {
            let poses = train_poses_by_head.entry(head.id).or_insert_with(|| {
                let slots = vehicle_index
                    .core
                    .multi_unit_slots(head.id)
                    .unwrap_or_default();
                let head_pose =
                    vehicle_pose_for_construction(head, sim_clock.tick_alpha, &sim.state);
                openttdrs_core::train_consist::consist_render_poses_with_map(
                    &sim.state.vehicles,
                    slots,
                    head_pose,
                    Some(&sim.state.map),
                )
            });
            poses
                .get(trailer.unit_index)
                .copied()
                .unwrap_or_else(|| openttdrs_core::VehiclePose::from_vehicle(unit))
        } else {
            openttdrs_core::VehiclePose::from_vehicle(unit)
        }
        .with_drive_on_right(sim.state.construction.road_drive_on_right());
        if vehicle_is_hidden_from_view(&sim, unit, trailer_pose) {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Visible);
        let mut base = vehicle_sprite_pos_at_with_catalog(
            unit,
            &sim.state.map,
            trailer_pose,
            Some(&sim.state.engine_catalog),
        );
        let colour = vehicle_owner_colour(&sim, unit);
        company.ensure_palette(colour, &mut images);
        let layers = trucks.for_vehicle_with_newgrf_layers(
            unit,
            trailer_pose,
            Some(&company),
            Some(colour),
            &sim,
            &mut cache,
            &mut images,
        );
        if let Some(layer) = layers.first() {
            base = vehicle_sprite_pos_at_offsets(
                unit,
                &sim.state.map,
                trailer_pose,
                f32::from(layer.x_offs),
                f32::from(layer.y_offs),
                f32::from(layer.width),
                f32::from(layer.height),
            );
        }
        let source_depth = vehicle_source_depth(unit, &sim.state.map, trailer_pose, base);
        let mut sorted_base = base;
        sorted_base.z = source_depth;
        let preserves_sorted_depth = parent.is_some();
        set_vehicle_translation_if_changed(&mut transform, sorted_base, preserves_sorted_depth);
        if let Some(mut parent) = parent {
            parent.set_if_neq(ViewportSortableParent {
                sprite_id: parent.sprite_id,
                bounds: vehicle_parent_bounds(unit, &sim.state.map, trailer_pose),
                insertion_key: vehicle_insertion_key(unit, trailer_pose),
                source_depth,
            });
        }
        let image = layers
            .first()
            .map(|layer| layer.handle.clone())
            .unwrap_or_else(|| {
                trucks.for_vehicle_with_catalog(
                    unit,
                    trailer_pose,
                    Some(&company),
                    Some(colour),
                    &sim.state.engine_catalog,
                    &sim.state.map,
                )
            });
        set_sprite_image_if_changed(&mut sprite, image);
        set_sprite_color_if_changed(&mut sprite, vehicle_tint(unit));
        if super::vehicle_uses_newgrf_stack(&sim, unit) {
            stack_layers_by_parent.insert(
                entity,
                ResolvedNewGrfStack {
                    vehicle_id: unit.id,
                    pose: trailer_pose,
                    layers,
                },
            );
        }
    }

    for (
        entity,
        layer,
        mut transform,
        mut sprite,
        mut visibility,
        mut child,
        mut promotable,
        segmented,
        mut segmented_source,
    ) in &mut stack_layers
    {
        let Some(i) = vehicle_index.core.slot(layer.vehicle_id) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(v) = sim.state.vehicles.get(i) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(resolved) = stack_layers_by_parent
            .get(&child.parent)
            .filter(|resolved| resolved.vehicle_id == layer.vehicle_id)
        else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let pose = resolved.pose;
        if vehicle_is_hidden_from_view(&sim, v, pose) {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let Some(layer_data) = resolved.layers.get(layer.stack_index) else {
            visibility.set_if_neq(Visibility::Hidden);
            if promotable.is_some() || segmented.is_some() || segmented_source.is_some() {
                let mut entity_commands = commands.entity(entity);
                entity_commands.remove::<ViewportSortablePromotableChild>();
                entity_commands.remove::<ViewportSortableSegmentedChild>();
                entity_commands.remove::<ViewportSortableSegmentedSource>();
            }
            continue;
        };
        visibility.set_if_neq(Visibility::Visible);
        let mut pos3 = vehicle_sprite_pos_at_offsets(
            v,
            &sim.state.map,
            pose,
            f32::from(layer_data.x_offs),
            f32::from(layer_data.y_offs),
            f32::from(layer_data.width),
            f32::from(layer_data.height),
        );
        let source_depth = vehicle_source_depth(v, &sim.state.map, pose, pos3);
        pos3.z = source_depth;
        let source_transform = Transform::from_translation(pos3);
        set_vehicle_translation_if_changed(&mut transform, pos3, true);
        set_sprite_image_if_changed(&mut sprite, layer_data.handle.clone());
        set_sprite_color_if_changed(&mut sprite, vehicle_tint(v));
        child.set_if_neq(ViewportSortableChild {
            parent: child.parent,
            source_depth,
        });
        let promotable_data = ViewportSortablePromotableChild {
            sprite_id: super::VEHICLE_SORT_SPRITE_ID,
            bounds: vehicle_parent_bounds(v, &sim.state.map, pose),
            insertion_key: vehicle_insertion_key(v, pose),
            combine_ordinal: u8::try_from(layer.stack_index).unwrap_or(u8::MAX),
        };
        let source_data = ViewportSortableSegmentedSource {
            sprite: (*sprite).clone(),
            transform: source_transform,
        };
        if let Some(mut promotable) = promotable.take() {
            promotable.set_if_neq(promotable_data);
            if let Some(mut source) = segmented_source.take() {
                set_segmented_source_if_changed(&mut source, source_data);
            } else {
                commands.entity(entity).insert(source_data);
            }
            if segmented.is_none() {
                commands
                    .entity(entity)
                    .insert(ViewportSortableSegmentedChild);
            }
        } else {
            commands.entity(entity).insert((
                promotable_data,
                ViewportSortableSegmentedChild,
                source_data,
            ));
        }
    }

    for (shadow, mut transform, mut sprite, mut visibility, child) in &mut shadows {
        let Some(i) = vehicle_index.core.slot(shadow.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(v) = sim.state.vehicles.get(i) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let pose = vehicle_pose_for_construction(v, sim_clock.tick_alpha, &sim.state);
        if vehicle_is_hidden_from_view(&sim, v, pose) {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Visible);
        let dir = openttdrs_core::vehicle_render_direction_at(v, pose).min(7) as usize;
        let mut shadow_pos = if let Some(layer) = rendered_vehicle_layers_by_id.get(&v.id) {
            aircraft_aux_sprite_pos_at_offsets(
                v,
                &sim.state.map,
                pose,
                f32::from(layer.x_offs),
                f32::from(layer.y_offs),
                f32::from(layer.width),
                f32::from(layer.height),
                false,
                0.85,
            )
        } else {
            let layer = &vehicle_layers_with_catalog(v, &sim.state.engine_catalog)[dir];
            aircraft_aux_sprite_pos_at(v, &sim.state.map, pose, layer, false, 0.85)
        };
        let source_depth = vehicle_source_depth(v, &sim.state.map, pose, shadow_pos);
        shadow_pos.z = source_depth;
        let preserves_sorted_depth = child.is_some();
        set_vehicle_translation_if_changed(&mut transform, shadow_pos, preserves_sorted_depth);
        if let Some(mut child) = child {
            child.set_if_neq(ViewportSortableChild {
                parent: child.parent,
                source_depth,
            });
        }
        set_sprite_image_if_changed(
            &mut sprite,
            rendered_vehicle_layers_by_id
                .get(&v.id)
                .map(|layer| layer.handle.clone())
                .unwrap_or_else(|| {
                    trucks.for_vehicle_with_catalog(
                        v,
                        pose,
                        None,
                        None,
                        &sim.state.engine_catalog,
                        &sim.state.map,
                    )
                }),
        );
    }

    for (rotor, mut transform, mut sprite, mut visibility, child) in &mut rotors {
        let Some(i) = vehicle_index.core.slot(rotor.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(v) = sim.state.vehicles.get(i) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let pose = vehicle_pose_for_construction(v, sim_clock.tick_alpha, &sim.state);
        if vehicle_is_hidden_from_view(&sim, v, pose) {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let frame = aircraft_rotor_frame(v, sim.state.tick.get());
        let custom_rotor_layers = custom_aircraft_rotor_layers(
            v,
            frame,
            &sim,
            Some(vehicle_owner_colour(&sim, v)),
            &mut cache,
            &mut images,
        );
        let custom_rotor = custom_rotor_layers.first();
        let (x_offs, y_offs, width, height) = custom_rotor.as_ref().map_or_else(
            || {
                let layer = &super::assets::AIRCRAFT_ROTOR_LAYERS[frame];
                (layer.x_offs, layer.y_offs, layer.w, layer.h)
            },
            |layer| {
                (
                    f32::from(layer.x_offs),
                    f32::from(layer.y_offs),
                    f32::from(layer.width),
                    f32::from(layer.height),
                )
            },
        );
        visibility.set_if_neq(Visibility::Visible);
        let mut rotor_pos = aircraft_aux_sprite_pos_at_offsets(
            v,
            &sim.state.map,
            pose,
            x_offs,
            y_offs,
            width,
            height,
            true,
            1.1,
        );
        let source_depth = vehicle_source_depth(v, &sim.state.map, pose, rotor_pos);
        rotor_pos.z = source_depth;
        let preserves_sorted_depth = child.is_some();
        set_vehicle_translation_if_changed(&mut transform, rotor_pos, preserves_sorted_depth);
        if let Some(mut child) = child {
            child.set_if_neq(ViewportSortableChild {
                parent: child.parent,
                source_depth,
            });
        }
        set_sprite_image_if_changed(
            &mut sprite,
            custom_rotor
                .map(|layer| layer.handle.clone())
                .unwrap_or_else(|| trucks.aircraft_rotor(frame)),
        );
        rotor_layers_by_vehicle.insert(v.id, custom_rotor_layers);
    }

    for (layer, mut transform, mut sprite, mut visibility, mut child) in &mut rotor_stack_layers {
        let Some(i) = vehicle_index.core.slot(layer.vehicle_id) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(v) = sim.state.vehicles.get(i) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(layers) = rotor_layers_by_vehicle.get(&layer.vehicle_id) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let Some(layer_data) = layers.get(layer.stack_index) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let pose = vehicle_pose_for_construction(v, sim_clock.tick_alpha, &sim.state);
        if vehicle_is_hidden_from_view(&sim, v, pose) {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Visible);
        let mut rotor_pos = aircraft_aux_sprite_pos_at_offsets(
            v,
            &sim.state.map,
            pose,
            f32::from(layer_data.x_offs),
            f32::from(layer_data.y_offs),
            f32::from(layer_data.width),
            f32::from(layer_data.height),
            true,
            1.1,
        );
        let source_depth = vehicle_source_depth(v, &sim.state.map, pose, rotor_pos);
        rotor_pos.z = source_depth;
        set_vehicle_translation_if_changed(&mut transform, rotor_pos, true);
        set_sprite_image_if_changed(&mut sprite, layer_data.handle.clone());
        set_sprite_color_if_changed(&mut sprite, vehicle_tint(v));
        child.set_if_neq(ViewportSortableChild {
            parent: child.parent,
            source_depth,
        });
    }

    for (label, mut transform, mut text, mut color, mut visibility) in &mut labels {
        let Some(i) = vehicle_index.core.slot(label.0) else {
            continue;
        };
        let Some(v) = sim.state.vehicles.get(i) else {
            continue;
        };
        if crate::sprites::text_effects_hidden() {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        let pose = vehicle_pose_for_construction(v, sim_clock.tick_alpha, &sim.state);
        if vehicle_is_hidden_from_view(&sim, v, pose) {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        visibility.set_if_neq(Visibility::Visible);
        let pos3 = rendered_vehicle_positions
            .as_ref()
            .and_then(|positions| positions.get(&v.id))
            .copied()
            .unwrap_or_else(|| {
                vehicle_sprite_pos_at_with_catalog(
                    v,
                    &sim.state.map,
                    pose,
                    Some(&sim.state.engine_catalog),
                )
            });
        set_vehicle_translation_if_changed(&mut transform, vehicle_cargo_label_pos(pos3), false);
        let cargo_label = vehicle_cargo_label(v);
        if text.as_str() != cargo_label {
            **text = cargo_label;
        }
        let cargo_color = vehicle_cargo_color(v);
        if color.0 != cargo_color {
            color.0 = cargo_color;
        }
    }
}

#[cfg(test)]
mod aircraft_aux_tests {
    use super::*;

    #[test]
    fn rotor_stops_and_cycles_only_while_running() {
        let mut v = Vehicle::new(
            1,
            VehicleKind::Aircraft,
            TileCoord::new(1, 1),
            TileCoord::new(2, 2),
        );
        v.engine_id = Some(openttdrs_core::ENGINE_AIRCRAFT_TRICARIO);
        v.cur_speed = 40;
        assert_eq!(aircraft_rotor_frame(&v, 0), 1);
        assert_eq!(aircraft_rotor_frame(&v, 2), 2);
        assert_eq!(aircraft_rotor_frame(&v, 4), 3);
        assert_eq!(aircraft_rotor_frame(&v, 6), 1);
        v.awaiting_load_window = true;
        assert_eq!(aircraft_rotor_frame(&v, 8), 0);
        v.awaiting_load_window = false;
        v.running = false;
        assert_eq!(aircraft_rotor_frame(&v, 8), 0);
    }
}
