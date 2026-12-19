use bevy::prelude::*;

use super::{HudVisibility, SimHudControls, TileInfoText};
use crate::render::RemapMapVisualsPending;
use crate::settings::ClientPreferences;
use crate::state::{SimRunState, sim_is_paused, toggle_sim_run_state};
use crate::ui::hotkeys::{UiCommandId, UiHotkeys};
use crate::ui::toolbar::build_input::cancel_placement;
use crate::ui::toolbar::{DragBuildState, ToolbarState, toolbar_group_for_action};
use crate::ui::{BuildMenuAction, UiToolState};

/// **F1** alterna pausa del tick de simulacion (`GameState::step`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_pause_toggle(
    hotkeys: Res<UiHotkeys>,
    mut hud: ResMut<SimHudControls>,
    mut prefs: ResMut<ClientPreferences>,
    mut pending_remap: ResMut<RemapMapVisualsPending>,
    run_state: Res<State<SimRunState>>,
    mut next_run: ResMut<NextState<SimRunState>>,
) {
    if hotkeys.fired(UiCommandId::Pause) {
        let will_pause = !sim_is_paused(&run_state);
        toggle_sim_run_state(&run_state, &mut next_run);
        info!("Pausa: {}", if will_pause { "ON" } else { "OFF" });
    }
    if hotkeys.fired(UiCommandId::SmallMap) {
        hud.minimap_visible = !hud.minimap_visible;
        if hud.minimap_visible {
            info!("Minimapa: visible");
        } else {
            info!("Minimapa: oculto");
        }
    }
    if hotkeys.fired(UiCommandId::ToggleReservations) {
        prefs.show_pbs_reservations = !prefs.show_pbs_reservations;
        pending_remap.request_full();
        info!(
            "Reservas PBS: {}",
            if prefs.show_pbs_reservations {
                "visibles"
            } else {
                "ocultas"
            }
        );
    }
}

/// **Ctrl+H** alterna sólo el HUD informativo, sin esconder controles de juego.
pub(crate) fn handle_hud_toggle(
    hotkeys: Res<UiHotkeys>,
    mut hud_visibility: ResMut<HudVisibility>,
    mut text_q: Query<&mut Visibility, With<TileInfoText>>,
) {
    if !hotkeys.fired(UiCommandId::ToggleHud) {
        return;
    }
    hud_visibility.visible = !hud_visibility.visible;
    let visibility = if hud_visibility.visible {
        Visibility::Visible
    } else {
        Visibility::Hidden
    };
    for mut text_visibility in &mut text_q {
        *text_visibility = visibility;
    }
    info!(
        "HUD informativo: {}",
        if hud_visibility.visible {
            "visible"
        } else {
            "oculto"
        }
    );
}

/// **F4** alterna entre dos rutas de archivo predefinidas para F5/F9.
pub(crate) fn cycle_json_save_path_hotkey(
    hotkeys: Res<UiHotkeys>,
    mut hud: ResMut<SimHudControls>,
) {
    if hotkeys.fired(UiCommandId::CycleSavePath) {
        hud.json_save_path = if hud.json_save_path.ends_with("autosave.json") {
            "save/openttdrs_sim.json".into()
        } else {
            "save/openttdrs_autosave.json".into()
        };
        info!("Ruta JSON (F5/F9): {}", hud.json_save_path);
    }
}

/// Hotkeys de herramienta: 1/2 carreteras, 3 estacion, C limpiar, Esc desactivar.
///
/// La herramienta sólo sigue activa si su grupo de toolbar también está abierto.
/// Esto replica la selección mediante botón y evita que
/// `hide_tool_when_panel_closed` la descarte en el frame siguiente.
pub(crate) fn handle_tool_hotkeys(
    hotkeys: Res<UiHotkeys>,
    mut tool_state: ResMut<UiToolState>,
    mut toolbar_state: ResMut<ToolbarState>,
    mut drag_state: ResMut<DragBuildState>,
) {
    let action = if hotkeys.fired(UiCommandId::RoadY) {
        Some(BuildMenuAction::RoadY)
    } else if hotkeys.fired(UiCommandId::RoadX) {
        Some(BuildMenuAction::RoadX)
    } else if hotkeys.fired(UiCommandId::Station) {
        Some(BuildMenuAction::Station)
    } else if hotkeys.fired(UiCommandId::BuildRail) {
        Some(BuildMenuAction::Rail)
    } else if hotkeys.fired(UiCommandId::Clear) {
        Some(BuildMenuAction::Clear)
    } else {
        None
    };
    let Some(action) = action else {
        return;
    };

    toolbar_state.active_group = Some(toolbar_group_for_action(action));
    tool_state.active_tool = Some(action);
    cancel_placement(&mut drag_state);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::ui::hotkeys::dispatch_ui_hotkeys;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::World;

    fn press_keys(world: &mut World, keys: &[KeyCode]) {
        let mut kb = ButtonInput::<KeyCode>::default();
        for k in keys {
            kb.press(*k);
        }
        world.insert_resource(kb);
    }

    #[test]
    fn hud_hotkey_systems_cover_branches() {
        let mut world = World::new();
        world.insert_resource(SimHudControls::default());
        world.insert_resource(HudVisibility::default());
        world.insert_resource(crate::settings::ClientPreferences::default());
        world.insert_resource(crate::render::RemapMapVisualsPending::default());
        world.insert_resource(UiToolState::default());
        world.insert_resource(crate::ui::toolbar::ToolbarState::default());
        world.insert_resource(crate::ui::toolbar::DragBuildState::default());
        world.insert_resource(UiHotkeys::default());
        let hud_text = world.spawn((TileInfoText, Visibility::Visible)).id();

        crate::state::insert_test_sim_run_state(&mut world);
        press_keys(&mut world, &[KeyCode::F1]);
        world.run_system_once(dispatch_ui_hotkeys).unwrap();
        world.run_system_once(handle_pause_toggle).unwrap();
        assert!(!world.resource::<HudVisibility>().visible);
        press_keys(&mut world, &[KeyCode::ControlLeft, KeyCode::KeyH]);
        world.run_system_once(dispatch_ui_hotkeys).unwrap();
        world.run_system_once(handle_hud_toggle).unwrap();
        assert!(world.resource::<HudVisibility>().visible);
        assert!(matches!(
            world.get::<Visibility>(hud_text),
            Some(Visibility::Visible)
        ));
        press_keys(&mut world, &[KeyCode::F4]);
        world.run_system_once(dispatch_ui_hotkeys).unwrap();
        world.run_system_once(handle_pause_toggle).unwrap();
        press_keys(&mut world, &[KeyCode::ControlLeft, KeyCode::F4]);
        world.run_system_once(dispatch_ui_hotkeys).unwrap();
        world.run_system_once(cycle_json_save_path_hotkey).unwrap();
        press_keys(&mut world, &[KeyCode::ControlLeft, KeyCode::F4]);
        world.run_system_once(dispatch_ui_hotkeys).unwrap();
        world.run_system_once(cycle_json_save_path_hotkey).unwrap();

        for k in [
            KeyCode::Digit1,
            KeyCode::Digit2,
            KeyCode::Digit3,
            KeyCode::Digit4,
            KeyCode::KeyC,
        ] {
            press_keys(&mut world, &[k]);
            world.run_system_once(dispatch_ui_hotkeys).unwrap();
            world.run_system_once(handle_tool_hotkeys).unwrap();
        }
    }

    #[test]
    fn tool_hotkeys_open_the_matching_panel_and_replace_an_active_drag() {
        use crate::ui::toolbar::{
            BuildMenuAction, DragBuildState, ToolbarGroup, ToolbarState,
            hide_tool_when_panel_closed,
        };

        let mut world = World::new();
        world.insert_resource(crate::settings::ClientPreferences::default());
        world.insert_resource(UiHotkeys::default());
        world.insert_resource(UiToolState::default());
        world.insert_resource(ToolbarState::default());
        world.insert_resource(DragBuildState::default());

        for (key, expected_tool, expected_group) in [
            (KeyCode::Digit1, BuildMenuAction::RoadY, ToolbarGroup::Road),
            (KeyCode::Digit2, BuildMenuAction::RoadX, ToolbarGroup::Road),
            (
                KeyCode::Digit3,
                BuildMenuAction::Station,
                ToolbarGroup::Road,
            ),
            (KeyCode::KeyC, BuildMenuAction::Clear, ToolbarGroup::Road),
        ] {
            *world.resource_mut::<DragBuildState>() = DragBuildState {
                armed: true,
                start_tile: Some((4, 5)),
                last_tile: Some((5, 5)),
                last_action: Some(BuildMenuAction::RoadY),
                pending_tiles: vec![(4, 5), (5, 5)],
                ..default()
            };
            press_keys(&mut world, &[key]);
            world.run_system_once(dispatch_ui_hotkeys).unwrap();
            world.run_system_once(handle_tool_hotkeys).unwrap();
            world.run_system_once(hide_tool_when_panel_closed).unwrap();

            assert_eq!(
                world.resource::<UiToolState>().active_tool,
                Some(expected_tool)
            );
            assert_eq!(
                world.resource::<ToolbarState>().active_group,
                Some(expected_group)
            );
            let drag = world.resource::<DragBuildState>();
            assert!(!drag.armed);
            assert!(drag.pending_tiles.is_empty());
        }

        press_keys(&mut world, &[KeyCode::ShiftLeft, KeyCode::F1]);
        world.run_system_once(dispatch_ui_hotkeys).unwrap();
        world.run_system_once(handle_tool_hotkeys).unwrap();
        world.run_system_once(hide_tool_when_panel_closed).unwrap();
        assert_eq!(
            world.resource::<UiToolState>().active_tool,
            Some(BuildMenuAction::Rail)
        );
        assert_eq!(
            world.resource::<ToolbarState>().active_group,
            Some(ToolbarGroup::Rail)
        );
    }
}
