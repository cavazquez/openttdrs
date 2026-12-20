use crate::ui::interaction::UiInteraction;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::state::{ClientScreen, OrderPickState, SuspendedGameSession, order_pick_active};
use crate::ui::floating_window::{
    FloatingWindow, FloatingWindowClosed, close_top_visible_floating_window,
};
use crate::ui::industry_panel::IndustryPanelState;
use crate::ui::main_menu::return_to_main_menu;
use crate::ui::modal_stack::ModalStack;
use crate::ui::navigation::ToolbarMenuState;
use crate::ui::save_window::SaveWindowState;
use crate::ui::toolbar::build_input::cancel_placement;
use crate::ui::toolbar::{
    DragBuildState, MinimapLayerState, OrderEditState, RoadTypeEscapeConsumed, ToolbarCloseButton,
    ToolbarState, UiToolState,
};

#[derive(SystemParam)]
pub(crate) struct InGameEscOverlays<'w> {
    navigation_menu: Option<ResMut<'w, ToolbarMenuState>>,
    minimap_layers: Option<ResMut<'w, MinimapLayerState>>,
    road_type_escape: Res<'w, RoadTypeEscapeConsumed>,
    modal_stack: ResMut<'w, ModalStack>,
}

/// Hay herramienta, panel o modo de colocación activo que Esc debe cancelar primero.
fn ingame_placement_busy(
    save_window: &SaveWindowState,
    tool_state: &UiToolState,
    toolbar_state: &ToolbarState,
    pick_state: &State<OrderPickState>,
    order_state: &OrderEditState,
    industry_panel: &IndustryPanelState,
) -> bool {
    save_window.open
        || tool_state.active_tool.is_some()
        || toolbar_state.active_group.is_some()
        || order_pick_active(pick_state)
        || order_state.vehicle_id().is_some()
        || industry_panel.open
}

fn cancel_ingame_placement(
    toolbar_state: &mut ToolbarState,
    tool_state: &mut UiToolState,
    drag_state: &mut DragBuildState,
    order_state: &mut OrderEditState,
    next_pick: &mut NextState<OrderPickState>,
    industry_panel: &mut IndustryPanelState,
    station_state: &mut crate::ui::toolbar::StationBuildState,
) {
    toolbar_state.active_group = None;
    tool_state.active_tool = None;
    station_state.join_keep = None;
    station_state.dock_station_to_join = None;
    cancel_placement(drag_state);
    order_state.clear();
    next_pick.set(OrderPickState::Idle);
    industry_panel.open = false;
    industry_panel.focus_tile = None;
}

/// **Esc** cancela herramienta/panel activo; cierra ventanas flotantes; si no hay ninguno, vuelve al menú.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_ingame_escape(
    keyboard: Res<ButtonInput<KeyCode>>,
    save_window: Res<SaveWindowState>,
    pick_state: Res<State<OrderPickState>>,
    mut toolbar_state: ResMut<ToolbarState>,
    mut tool_state: ResMut<UiToolState>,
    mut drag_state: ResMut<DragBuildState>,
    mut order_state: ResMut<OrderEditState>,
    mut next_pick: ResMut<NextState<OrderPickState>>,
    mut industry_panel: ResMut<IndustryPanelState>,
    mut station_state: ResMut<crate::ui::toolbar::StationBuildState>,
    mut windows_q: Query<(&FloatingWindow, &GlobalZIndex, &mut Visibility)>,
    mut closed: MessageWriter<FloatingWindowClosed>,
    mut next_screen: ResMut<NextState<ClientScreen>>,
    mut suspended: ResMut<SuspendedGameSession>,
    mut overlays: InGameEscOverlays,
    endscreen: Option<Res<crate::ui::endscreen::EndScreenState>>,
) {
    if !keyboard.just_pressed(KeyCode::Escape) {
        return;
    }
    if endscreen.is_some_and(|e| crate::ui::endscreen::endscreen_blocks_escape(&e)) {
        return;
    }
    if overlays.road_type_escape.0 {
        return;
    }
    if let Some(menu) = overlays.navigation_menu.as_deref_mut()
        && menu.open.take().is_some()
    {
        menu.focus = None;
        menu.pointer_capture = false;
        return;
    }
    if let Some(layers) = overlays.minimap_layers.as_deref_mut()
        && layers.expanded
    {
        layers.expanded = false;
        return;
    }
    // #272: Escape cierra el modal tope antes que el resto de flotantes.
    if overlays.modal_stack.handle_escape() {
        return;
    }
    if ingame_placement_busy(
        &save_window,
        &tool_state,
        &toolbar_state,
        &pick_state,
        &order_state,
        &industry_panel,
    ) {
        // ResetObjectToPlace conserva la barra de ferrocarril al cancelar el
        // trazado. El botón de cierre de la barra sí debe ocultarla.
        let keep_rail = drag_state.armed
            && tool_state.active_tool == Some(crate::ui::BuildMenuAction::Rail)
            && toolbar_state.active_group == Some(crate::ui::toolbar::ToolbarGroup::Rail);
        cancel_ingame_placement(
            &mut toolbar_state,
            &mut tool_state,
            &mut drag_state,
            &mut order_state,
            &mut next_pick,
            &mut industry_panel,
            &mut station_state,
        );
        if keep_rail {
            toolbar_state.active_group = Some(crate::ui::toolbar::ToolbarGroup::Rail);
        }
        return;
    }
    if close_top_visible_floating_window(&mut windows_q, &mut closed) {
        return;
    }
    return_to_main_menu(&mut next_screen, &mut suspended);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn close_toolbar_button_interaction(
    q: Query<&UiInteraction, (Changed<UiInteraction>, With<ToolbarCloseButton>)>,
    mut toolbar_state: ResMut<ToolbarState>,
    mut tool_state: ResMut<UiToolState>,
    mut drag_state: ResMut<DragBuildState>,
    mut order_state: ResMut<OrderEditState>,
    mut next_pick: ResMut<NextState<OrderPickState>>,
    mut industry_panel: ResMut<IndustryPanelState>,
    mut station_state: ResMut<crate::ui::toolbar::StationBuildState>,
) {
    for interaction in &q {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        cancel_ingame_placement(
            &mut toolbar_state,
            &mut tool_state,
            &mut drag_state,
            &mut order_state,
            &mut next_pick,
            &mut industry_panel,
            &mut station_state,
        );
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    use crate::state::{ClientScreen, insert_test_order_pick_state};

    fn escape_test_world() -> World {
        let mut world = World::new();
        world.insert_resource(ButtonInput::<KeyCode>::default());
        world.insert_resource(SaveWindowState::default());
        world.insert_resource(ToolbarState::default());
        world.insert_resource(UiToolState::default());
        world.insert_resource(DragBuildState::default());
        world.insert_resource(OrderEditState::default());
        world.insert_resource(IndustryPanelState::default());
        world.insert_resource(crate::ui::toolbar::StationBuildState::default());
        world.insert_resource(crate::ui::toolbar::RoadTypeEscapeConsumed::default());
        world.insert_resource(ModalStack::default());
        world.insert_resource(SuspendedGameSession::default());
        world.insert_resource(NextState::<ClientScreen>::default());
        world.insert_resource(State::new(ClientScreen::InGame));
        insert_test_order_pick_state(&mut world);
        world.init_resource::<Messages<FloatingWindowClosed>>();
        world
    }

    #[test]
    fn escape_closes_modal_top_before_leaving_game() {
        let mut world = escape_test_world();
        {
            let mut stack = world.resource_mut::<ModalStack>();
            crate::ui::dialog_windows::open_error_modal(&mut stack, "test");
        }
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Escape);
        world.insert_resource(keys);
        world.run_system_once(handle_ingame_escape).unwrap();
        assert!(world.resource::<ModalStack>().is_empty());
        assert!(matches!(
            world.resource::<NextState<ClientScreen>>(),
            NextState::Unchanged
        ));
    }

    #[test]
    fn escape_with_active_tool_clears_tool_without_leaving_game() {
        let mut world = escape_test_world();
        world.resource_mut::<UiToolState>().active_tool = Some(crate::ui::BuildMenuAction::Rail);
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Escape);
        world.insert_resource(keys);
        world.run_system_once(handle_ingame_escape).unwrap();
        assert!(world.resource::<UiToolState>().active_tool.is_none());
        assert!(matches!(
            world.resource::<NextState<ClientScreen>>(),
            NextState::Unchanged
        ));
    }

    #[test]
    fn escape_during_rail_drag_clears_pending_track_but_keeps_rail_toolbar() {
        use crate::ui::toolbar::ToolbarGroup;
        let mut world = escape_test_world();
        world.resource_mut::<UiToolState>().active_tool = Some(crate::ui::BuildMenuAction::Rail);
        world.resource_mut::<ToolbarState>().active_group = Some(ToolbarGroup::Rail);
        world.insert_resource(DragBuildState {
            armed: true,
            start_tile: Some((12, 42)),
            last_tile: Some((19, 42)),
            pending_tiles: (12..20).map(|x| (x, 42)).collect(),
            ..Default::default()
        });
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        world.run_system_once(handle_ingame_escape).unwrap();
        assert_eq!(
            world.resource::<ToolbarState>().active_group,
            Some(ToolbarGroup::Rail)
        );
        assert!(world.resource::<UiToolState>().active_tool.is_none());
        let drag = world.resource::<DragBuildState>();
        assert!(!drag.armed && drag.pending_tiles.is_empty());
        assert!(drag.start_tile.is_none() && drag.last_tile.is_none());
    }

    #[test]
    fn escape_closes_navigation_menu_before_leaving_game() {
        let mut world = escape_test_world();
        world.insert_resource(ToolbarMenuState {
            open: Some(crate::ui::menu::MenuId::World),
            ..Default::default()
        });
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Escape);
        world.insert_resource(keys);
        world.run_system_once(handle_ingame_escape).unwrap();
        assert!(world.resource::<ToolbarMenuState>().open.is_none());
        assert!(matches!(
            world.resource::<NextState<ClientScreen>>(),
            NextState::Unchanged
        ));
    }

    #[test]
    fn escape_collapses_expanded_minimap_before_leaving_game() {
        let mut world = escape_test_world();
        world.insert_resource(MinimapLayerState {
            expanded: true,
            ..Default::default()
        });
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Escape);
        world.insert_resource(keys);
        world.run_system_once(handle_ingame_escape).unwrap();
        assert!(!world.resource::<MinimapLayerState>().expanded);
        assert!(matches!(
            world.resource::<NextState<ClientScreen>>(),
            NextState::Unchanged
        ));
    }

    #[test]
    fn escape_without_active_tool_returns_to_main_menu() {
        let mut world = escape_test_world();
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::Escape);
        world.insert_resource(keys);
        world.run_system_once(handle_ingame_escape).unwrap();
        assert!(matches!(
            world.resource::<NextState<ClientScreen>>(),
            NextState::Pending(ClientScreen::MainMenu)
                | NextState::PendingIfDifferent(ClientScreen::MainMenu)
        ));
        assert!(world.resource::<SuspendedGameSession>().active);
    }
}
