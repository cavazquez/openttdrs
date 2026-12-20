//! Manejo de acciones de botones de la ventana de vista del vehículo.

use crate::ui::interaction::{UiButton, UiInteraction};
use bevy::prelude::*;
use bevy::text::EditableText;
use openttdrs_core::{Command, station::resolve_order_destination};

use crate::camera::tile_camera_world_pos;
use crate::i18n::Locale;
use crate::render::{
    MapPreviewCamera, NewGrfTrainSpriteCache, PrimaryGameCamera, RemapMapVisualsPending,
    TruckHandles, vehicle_world_position_with_catalog, vehicle_world_position_with_newgrf,
};
use crate::settings::ClientPreferences;
use crate::state::{OrderPickState, SimWorld};
use crate::ui::hud::{HudBuildFeedback, push_build_command_error, push_vehicle_start_stop_error};
use crate::ui::refit_window::RefitWindowState;
use crate::ui::timetable_window::{TimetableWindowState, open_timetable_for_vehicle};
use crate::ui::toolbar::{OrderEditState, open_order_edit_for_vehicle};
use crate::ui::vehicle_chain::{VehicleChainRegistry, VehicleChainSlot};
use crate::ui::vehicle_details_window::VehicleDetailsWindowState;

use super::{VehicleWindowButton, VehicleWindowRenameInput, VehicleWindowState};

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_vehicle_window_buttons(
    mut buttons: Query<
        (&UiInteraction, &VehicleWindowButton),
        (Changed<UiInteraction>, With<UiButton>),
    >,
    mut window_state: ResMut<VehicleWindowState>,
    mut chain: ResMut<VehicleChainRegistry>,
    mut details_state: ResMut<VehicleDetailsWindowState>,
    mut order_state: ResMut<OrderEditState>,
    mut next_pick: ResMut<NextState<OrderPickState>>,
    mut sim: ResMut<SimWorld>,
    mut pending: ResMut<RemapMapVisualsPending>,
    mut hud_feedback: ResMut<HudBuildFeedback>,
    mut cam_q: Query<&mut Transform, (With<PrimaryGameCamera>, Without<MapPreviewCamera>)>,
    mut rename_input_q: Query<
        (&VehicleChainSlot, &mut EditableText),
        With<VehicleWindowRenameInput>,
    >,
    mut refit_window: ResMut<RefitWindowState>,
    mut timetable: ResMut<TimetableWindowState>,
    prefs: Option<Res<ClientPreferences>>,
    time: Res<Time>,
) {
    for (interaction, button) in &mut buttons {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let Some(vehicle_id) = window_state.vehicle_id else {
            continue;
        };
        match button {
            VehicleWindowButton::ToggleRunning => {
                match crate::network::apply_player_command(
                    &mut sim.state,
                    &Command::ToggleVehicleRunning(vehicle_id),
                ) {
                    Ok(()) => pending.request_full(),
                    Err(e) => {
                        push_vehicle_start_stop_error(
                            &mut hud_feedback,
                            &mut sim,
                            e,
                            vehicle_id,
                            prefs.as_ref().map_or(Locale::Es, |prefs| prefs.locale()),
                            time.elapsed_secs(),
                        );
                    }
                }
            }
            VehicleWindowButton::Orders => {
                if let Some(vehicle) = sim.state.vehicles.iter().find(|v| v.id == vehicle_id) {
                    open_order_edit_for_vehicle(
                        &mut order_state,
                        &mut chain,
                        vehicle,
                        &mut next_pick,
                    );
                }
            }
            VehicleWindowButton::Timetable => {
                open_timetable_for_vehicle(&mut timetable, &chain, vehicle_id);
            }
            VehicleWindowButton::GotoDepot => {
                match crate::network::apply_player_command(
                    &mut sim.state,
                    &Command::AppendGotoNearestDepot(vehicle_id),
                ) {
                    Ok(()) => pending.request_full(),
                    Err(e) => {
                        push_build_command_error(&mut hud_feedback, e, time.elapsed_secs());
                    }
                }
            }
            VehicleWindowButton::CenterOrder => {
                if let Some(vehicle) = sim.state.vehicles.iter().find(|v| v.id == vehicle_id)
                    && !vehicle.orders.is_empty()
                {
                    let order = vehicle.orders[vehicle.current_order.min(vehicle.orders.len() - 1)];
                    let dest = resolve_order_destination(&sim.state.map, vehicle.kind, order);
                    let world = tile_camera_world_pos(&sim.state.map, dest);
                    if let Ok(mut transform) = cam_q.single_mut() {
                        transform.translation.x = world.x;
                        transform.translation.y = world.y;
                    }
                }
            }
            VehicleWindowButton::Rename => {
                window_state.rename_editing = true;
                if let Some(vehicle) = sim.state.vehicles.iter().find(|v| v.id == vehicle_id)
                    && let Some(slot) = chain.slot_of(vehicle_id)
                    && let Some((_, mut editable)) =
                        rename_input_q.iter_mut().find(|(s, _)| s.0 == slot)
                {
                    let seed = vehicle
                        .name
                        .as_deref()
                        .filter(|n| !n.trim().is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            vehicle.display_name_with_catalog(&sim.state.engine_catalog)
                        });
                    editable.editor_mut().set_text(&seed);
                }
            }
            VehicleWindowButton::CenterCamera => {}
            VehicleWindowButton::TurnAround => {
                match crate::network::apply_player_command(
                    &mut sim.state,
                    &Command::TurnAroundVehicle(vehicle_id),
                ) {
                    Ok(()) => pending.request_full(),
                    Err(e) => {
                        push_build_command_error(&mut hud_feedback, e, time.elapsed_secs());
                    }
                }
            }
            VehicleWindowButton::ForceProceed => {
                match crate::network::apply_player_command(
                    &mut sim.state,
                    &Command::ForceVehicleProceed(vehicle_id),
                ) {
                    Ok(()) => {}
                    Err(e) => {
                        push_build_command_error(&mut hud_feedback, e, time.elapsed_secs());
                    }
                }
            }
            VehicleWindowButton::Refit => {
                refit_window.open_for(&chain, vehicle_id);
            }
            VehicleWindowButton::Details => {
                details_state.open_for(&chain, vehicle_id);
            }
        }
    }
}

/// Centra la cámara del mapa usando la capa NewGRF efectiva del vehículo.
///
/// La acción vive en un sistema separado para poder consultar el cache de
/// sprites sin sobrepasar el límite de parámetros ECS del manejador general de
/// botones. Si la infraestructura visual aún no está instalada, mantiene el
/// cálculo catalogado/vanilla.
#[allow(clippy::too_many_arguments)]
pub(crate) fn center_vehicle_window_camera(
    mut commands: Commands,
    time: Res<Time<Real>>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut previous: Local<Option<(u32, std::time::Duration, Vec2)>>,
    window_state: Res<VehicleWindowState>,
    sim: Res<SimWorld>,
    trucks: Option<Res<TruckHandles>>,
    mut cache: Option<ResMut<NewGrfTrainSpriteCache>>,
    mut images: Option<ResMut<Assets<Image>>>,
    buttons: Query<
        (&UiInteraction, &VehicleWindowButton),
        (Changed<UiInteraction>, With<UiButton>),
    >,
    mut cam_q: Query<&mut Transform, (With<PrimaryGameCamera>, Without<MapPreviewCamera>)>,
) {
    let Some(vehicle_id) = window_state.vehicle_id else {
        return;
    };
    for (interaction, button) in &buttons {
        if *interaction != UiInteraction::Pressed
            || !matches!(*button, VehicleWindowButton::CenterCamera)
        {
            continue;
        }
        let Some(vehicle) = sim.state.vehicles.iter().find(|v| v.id == vehicle_id) else {
            continue;
        };
        let now = time.elapsed();
        let cursor = windows.single().ok().and_then(Window::cursor_position);
        let double = previous
            .take()
            .zip(cursor)
            .is_some_and(|((id, last, pos), here)| {
                id == vehicle_id
                    && now.saturating_sub(last).as_millis() <= 500
                    && (pos - here).abs().max_element() < 5.0
            });
        if double {
            commands.insert_resource(crate::camera::FollowVehicle(vehicle_id));
        } else {
            commands.remove_resource::<crate::camera::FollowVehicle>();
            *previous = cursor.map(|pos| (vehicle_id, now, pos));
        }
        let world_pos = match (
            trucks.as_deref(),
            cache.as_deref_mut(),
            images.as_deref_mut(),
        ) {
            (Some(trucks), Some(cache), Some(images)) => {
                vehicle_world_position_with_newgrf(&sim, trucks, vehicle, cache, images)
            }
            _ => vehicle_world_position_with_catalog(
                vehicle,
                &sim.state.map,
                &sim.state.engine_catalog,
            ),
        };
        if let Ok(mut transform) = cam_q.single_mut() {
            transform.translation.x = world_pos.x;
            transform.translation.y = world_pos.y;
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ui::vehicle_chain::VehicleChainRegistry;
    use crate::ui::vehicle_details_window::VehicleDetailsWindowState;

    #[test]
    fn details_button_opens_details_state() {
        let mut chain = VehicleChainRegistry::default();
        chain.open_or_focus(42);
        let mut details = VehicleDetailsWindowState::default();
        details.open_for(&chain, 42);
        assert_eq!(details.vehicle_id(), Some(42));
    }
}
