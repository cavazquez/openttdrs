//! Interacción de la ventana de partidas: lista, nombre, guardar/cargar/borrar.

use crate::ui::interaction::{UiButton, UiInteraction};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;
use bevy::text::{EditableText, TextEdit};
// `TextEdit::Insert` espera el `SmolStr` de winit; usar su re-export evita
// depender de `smol_str` directo (y de que su versión coincida con la de winit).
use winit::keyboard::SmolStr;

use crate::persistence::{apply_loaded_state, load_state_from_path, save_state_to_path};
use crate::render::{MapVisualLayer, RemapMapVisualsPending, ShoreTile, VehicleIndex, WaterTile};
use crate::state::SuspendedGameSession;
use crate::state::{ClientScreen, SimWorld};
use crate::ui::SimHudControls;
use crate::ui::main_menu::{MainMenuCamera, MainMenuUi, leave_main_menu};

use super::{
    SAVE_WINDOW_ROWS, SaveFileKind, SaveWindowButton, SaveWindowConfirmText, SaveWindowMode,
    SaveWindowNameRow, SaveWindowNameText, SaveWindowPageText, SaveWindowRoot, SaveWindowRow,
    SaveWindowRowText, SaveWindowState, SaveWindowStatusText, SaveWindowTitle, default_save_name,
    sanitize_filename_char, valid_name,
};

/// Largo máximo del nombre al guardar.
const MAX_FILENAME_CHARS: usize = 40;

/// Escape cierra la ventana.
pub(crate) fn save_window_keyboard(
    mut state: ResMut<SaveWindowState>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    if state.open && keys.just_pressed(KeyCode::Escape) {
        state.close();
    }
}

/// Entrada de teclado al campo nombre (`EditableTextInputPlugin` no está en crates.io 0.19).
pub(crate) fn save_window_editable_keyboard(
    state: Res<SaveWindowState>,
    mut key_events: MessageReader<KeyboardInput>,
    mut name_q: Query<&mut EditableText, With<SaveWindowNameText>>,
) {
    if !state.open || state.mode != SaveWindowMode::Save {
        key_events.clear();
        return;
    }
    let Ok(mut editable) = name_q.single_mut() else {
        key_events.clear();
        return;
    };
    for ev in key_events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if matches!(ev.logical_key, Key::Backspace) {
            editable.queue_edit(TextEdit::Backspace);
            continue;
        }
        if matches!(ev.logical_key, Key::Delete) {
            editable.queue_edit(TextEdit::Delete);
            continue;
        }
        let Some(text) = &ev.text else {
            continue;
        };
        for c in text.chars() {
            if sanitize_filename_char(c).is_some()
                && editable.value().chars().count() < MAX_FILENAME_CHARS
            {
                editable.queue_edit(TextEdit::Insert(SmolStr::from(c.to_string())));
            }
        }
    }
}

/// Clic en el campo de nombre mueve el foco de entrada.
pub(crate) fn save_window_name_click_focus(
    state: Res<SaveWindowState>,
    mut input_focus: ResMut<InputFocus>,
    q: Query<(Entity, &UiInteraction), (With<SaveWindowNameText>, Changed<UiInteraction>)>,
) {
    if !state.open || state.mode != SaveWindowMode::Save {
        return;
    }
    for (entity, interaction) in &q {
        if *interaction == UiInteraction::Pressed {
            input_focus.set(entity, FocusCause::Pressed);
        }
    }
}

/// Al abrir en modo guardar: foco en el campo de nombre y texto por defecto.
pub(crate) fn prepare_save_window_name(
    state: Res<SaveWindowState>,
    mut input_focus: ResMut<InputFocus>,
    mut name_q: Query<(Entity, &mut EditableText), With<SaveWindowNameText>>,
    mut last_open: Local<bool>,
) {
    let just_opened = state.open && !*last_open;
    *last_open = state.open;
    if !just_opened || state.mode != SaveWindowMode::Save {
        return;
    }
    let Ok((entity, mut editable)) = name_q.single_mut() else {
        return;
    };
    let name = if state.filename.is_empty() {
        default_save_name()
    } else {
        state.filename.clone()
    };
    editable.editor_mut().set_text(&name);
    editable.queue_edit(TextEdit::SelectAll);
    input_focus.set(entity, FocusCause::Navigated);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_save_window_buttons(
    mut state: ResMut<SaveWindowState>,
    buttons: Query<(&UiInteraction, &SaveWindowButton), (Changed<UiInteraction>, With<UiButton>)>,
    rows: Query<(&UiInteraction, &SaveWindowRow), (Changed<UiInteraction>, With<UiButton>)>,
    mut name_q: Query<&mut EditableText, With<SaveWindowNameText>>,
    mut hud: ResMut<SimHudControls>,
    mut sim: ResMut<SimWorld>,
    mut vehicle_index: ResMut<VehicleIndex>,
    mut remap: ResMut<RemapMapVisualsPending>,
    screen: Option<Res<State<ClientScreen>>>,
    mut next_screen: Option<ResMut<NextState<ClientScreen>>>,
    mut suspended: Option<ResMut<SuspendedGameSession>>,
    mut editor_document: Option<ResMut<crate::ui::toolbar::editor_toolbar::EditorDocumentState>>,
    q_menu: Query<Entity, With<MainMenuUi>>,
    q_menu_cam: Query<Entity, With<MainMenuCamera>>,
    intro_layers: Query<Entity, Or<(With<MapVisualLayer>, With<WaterTile>, With<ShoreTile>)>>,
    mut commands: Commands,
) {
    if !state.open {
        return;
    }

    let from_main_menu = screen
        .as_deref()
        .is_some_and(|s| *s.get() == ClientScreen::MainMenu);
    let mut loaded_from_menu = false;

    for (interaction, row) in &rows {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let idx = state.page * SAVE_WINDOW_ROWS + row.slot;
        if idx >= state.entries.len() {
            continue;
        }
        if state.entries[idx].kind == SaveFileKind::Directory {
            let path = state.entries[idx].path.clone();
            state.visit(path);
            if let Ok(mut editable) = name_q.single_mut() {
                editable.queue_edit(TextEdit::SelectAll);
            }
            return;
        }
        state.selected = Some(idx);
        if state.mode == SaveWindowMode::Save {
            let name = state.entries[idx].name.clone();
            let lower = name.to_ascii_lowercase();
            let stem = if lower.ends_with(".json") {
                &name[..name.len() - 5]
            } else if lower.ends_with(".sav") {
                &name[..name.len() - 4]
            } else {
                name.as_str()
            };
            state.filename = stem.to_string();
            if let Ok(mut editable) = name_q.single_mut() {
                editable.editor_mut().set_text(stem);
                editable.queue_edit(TextEdit::SelectAll);
            }
        }
    }

    for (interaction, button) in &buttons {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        match button {
            SaveWindowButton::Cancel => state.close(),
            SaveWindowButton::PrevPage => {
                state.page = state.page.saturating_sub(1);
            }
            SaveWindowButton::NextPage => {
                let last = state.page_count() - 1;
                state.page = (state.page + 1).min(last);
            }
            SaveWindowButton::NewFolder => {
                if state.mode == SaveWindowMode::Save
                    && let Ok(mut editable) = name_q.single_mut()
                {
                    state.create_folder(&editable.value().to_string());
                    editable.queue_edit(TextEdit::SelectAll);
                }
            }
            SaveWindowButton::Delete => {
                let Some(idx) = state.selected else {
                    state.status = "Elegí una partida para borrar.".into();
                    continue;
                };
                let entry = state.entries[idx].clone();
                match std::fs::remove_file(&entry.path) {
                    Ok(()) => {
                        info!("Partida borrada: {}", entry.path.display());
                        state.status = format!("Borrada: {}", entry.name);
                        state.refresh();
                    }
                    Err(e) => {
                        state.status = format!("No se pudo borrar {}: {e}", entry.name);
                    }
                }
            }
            SaveWindowButton::Confirm => match state.mode {
                SaveWindowMode::Save => {
                    let name_text = name_q
                        .single()
                        .ok()
                        .map(|e| e.value().to_string())
                        .unwrap_or_default();
                    if confirm_save(&mut state, &mut hud, &sim, &name_text)
                        && let Some(document) = editor_document.as_deref_mut()
                    {
                        document.mark_saved(&sim);
                    }
                }
                SaveWindowMode::Load => {
                    if confirm_load(
                        &mut state,
                        &mut hud,
                        &mut sim,
                        &mut vehicle_index,
                        &mut remap,
                        &mut commands,
                    ) && from_main_menu
                    {
                        loaded_from_menu = true;
                    }
                }
            },
        }
    }

    if loaded_from_menu && let Some(next) = next_screen.as_mut() {
        if let Some(suspended) = suspended.as_mut() {
            suspended.active = false;
        }
        leave_main_menu(
            &mut commands,
            &q_menu,
            &q_menu_cam,
            &intro_layers,
            next.as_mut(),
        );
    }
}

fn confirm_save(
    state: &mut SaveWindowState,
    hud: &mut SimHudControls,
    sim: &SimWorld,
    name: &str,
) -> bool {
    let name = name.trim();
    if name.is_empty() {
        state.status = "Escribí un nombre para la partida.".into();
        return false;
    }
    if !valid_name(name) {
        state.status = "Nombre de partida inválido.".into();
        return false;
    }
    let dir = state.directory.clone();
    if let Err(e) = std::fs::create_dir_all(&dir) {
        state.status = format!("No se pudo crear {}: {e}", dir.display());
        return false;
    }
    let lower = name.to_ascii_lowercase();
    let file = if lower.ends_with(".json") || lower.ends_with(".sav") {
        name.to_string()
    } else {
        // Por defecto: formato OpenTTD `.sav` (mapa + DATE + PLYR).
        // Sufijo `.json` explícito conserva el save nativo completo.
        format!("{name}.sav")
    };
    let path = dir.join(file);
    let result = save_state_to_path(&sim.state, &path);
    match result {
        Ok(()) => {
            let path_s = path.to_string_lossy().to_string();
            info!("Guardado en {path_s}");
            hud.json_save_path = path_s;
            state.close();
            true
        }
        Err(e) => {
            state.status = format!("No se pudo guardar: {e}");
            false
        }
    }
}

fn confirm_load(
    state: &mut SaveWindowState,
    hud: &mut SimHudControls,
    sim: &mut SimWorld,
    vehicle_index: &mut VehicleIndex,
    remap: &mut RemapMapVisualsPending,
    commands: &mut Commands,
) -> bool {
    let Some(idx) = state.selected else {
        state.status = "Elegí una partida para cargar.".into();
        return false;
    };
    let entry = state.entries[idx].clone();
    let loaded = match load_state_from_path(&entry.path) {
        Ok(loaded) => loaded,
        Err(e) => {
            state.status = format!("No se pudo cargar {}: {e}", entry.name);
            return false;
        }
    };
    apply_loaded_state(sim, vehicle_index, remap, commands, loaded);
    hud.json_save_path = entry.path.to_string_lossy().to_string();
    info!("Partida cargada desde {}", entry.path.display());
    state.close();
    true
}

/// Refleja `SaveWindowState` en los nodos del modal.
#[allow(clippy::type_complexity)]
pub(crate) fn sync_save_window(
    state: Res<SaveWindowState>,
    mut root_q: Query<&mut Visibility, With<SaveWindowRoot>>,
    mut rows_q: Query<(&SaveWindowRow, &mut Node, &mut BackgroundColor)>,
    mut name_row_q: Query<&mut Node, (With<SaveWindowNameRow>, Without<SaveWindowRow>)>,
    mut texts: ParamSet<(
        Query<&mut Text, With<SaveWindowTitle>>,
        Query<(&SaveWindowRowText, &mut Text)>,
        Query<&mut Text, With<SaveWindowPageText>>,
        Query<&mut Text, With<SaveWindowStatusText>>,
        Query<&mut Text, With<SaveWindowConfirmText>>,
    )>,
) {
    if !state.is_changed() {
        return;
    }

    for mut vis in &mut root_q {
        *vis = if state.open {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    if !state.open {
        return;
    }

    let (title, confirm) = match state.mode {
        SaveWindowMode::Save => ("Guardar partida", "Guardar"),
        SaveWindowMode::Load => ("Cargar partida", "Cargar"),
    };
    for mut t in &mut texts.p0() {
        **t = if state.directory == state.root {
            title.to_string()
        } else {
            format!(
                "{title} — {}",
                state
                    .directory
                    .strip_prefix(&state.root)
                    .unwrap_or(&state.directory)
                    .display()
            )
        };
    }
    for mut t in &mut texts.p4() {
        **t = confirm.to_string();
    }

    for (row, mut node, mut bg) in &mut rows_q {
        let idx = state.page * SAVE_WINDOW_ROWS + row.slot;
        if idx < state.entries.len() {
            node.display = Display::Flex;
            *bg = if state.selected == Some(idx) {
                BackgroundColor(Color::srgb(0.42, 0.36, 0.2))
            } else {
                BackgroundColor(Color::srgb(0.22, 0.18, 0.12))
            };
        } else {
            node.display = Display::None;
        }
    }
    for (row_text, mut t) in &mut texts.p1() {
        let idx = state.page * SAVE_WINDOW_ROWS + row_text.slot;
        if let Some(entry) = state.entries.get(idx) {
            if entry.kind == SaveFileKind::Directory {
                **t = format!("[{}]", entry.name);
                continue;
            }
            **t = format!(
                "{:<30} {}  {:>9}",
                entry.name, entry.modified_label, entry.size_label
            );
        }
    }

    for mut node in &mut name_row_q {
        node.display = if state.mode == SaveWindowMode::Save {
            Display::Flex
        } else {
            Display::None
        };
    }
    for mut t in &mut texts.p2() {
        **t = format!("{}/{}", state.page + 1, state.page_count());
    }
    for mut t in &mut texts.p3() {
        **t = state.status.clone();
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use crate::ui::interaction::{UiButton, UiInteraction};

    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use bevy::text::EditableText;

    use crate::persistence::{PauseAfterLoad, handle_sim_save_hotkeys};
    use crate::render::{RemapMapVisualsPending, VehicleIndex};
    use crate::settings::ClientPreferences;
    use crate::state::SimWorld;
    use crate::ui::{HudBuildFeedback, SimHudControls};

    use super::super::{
        SaveWindowButton, SaveWindowMode, SaveWindowNameText, SaveWindowRow, SaveWindowState,
        save_dir_from,
    };
    use super::handle_save_window_buttons;

    fn base_world(save_path: &str) -> World {
        let mut world = World::new();
        world.insert_resource(SimWorld::default());
        world.insert_resource(VehicleIndex::default());
        world.insert_resource(RemapMapVisualsPending::default());
        world.insert_resource(SaveWindowState::default());
        world.insert_resource(ClientPreferences::default());
        world.insert_resource(HudBuildFeedback::default());
        world.insert_resource(Time::<()>::default());
        world.insert_resource(SimHudControls {
            sim_speed: 1.0,
            json_save_path: save_path.to_string(),
            minimap_visible: true,
            sfx_volume: 0.22,
            ..Default::default()
        });
        world.spawn((SaveWindowNameText, EditableText::new("mi_partida")));
        world
    }

    fn press(world: &mut World, button: SaveWindowButton) {
        world.spawn((UiButton, button, UiInteraction::Pressed));
    }

    #[test]
    fn create_and_reopen_kale_directory_from_save_window_preserves_existing_sav() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let start = root.join("initial.sav").to_string_lossy().into_owned();
        let mut world = base_world(&start);
        world
            .resource_mut::<SaveWindowState>()
            .open_in_mode(SaveWindowMode::Save, root);
        let set_name = |world: &mut World, name: &str| {
            let mut query = world.query::<&mut EditableText>();
            query.single_mut(world).unwrap().editor_mut().set_text(name);
        };
        let click = |world: &mut World, action| {
            let id = world.spawn((UiButton, action, UiInteraction::Pressed)).id();
            world.run_system_once(handle_save_window_buttons).unwrap();
            world.despawn(id);
        };
        let select = |world: &mut World, slot| {
            let id = world
                .spawn((UiButton, SaveWindowRow { slot }, UiInteraction::Pressed))
                .id();
            world.run_system_once(handle_save_window_buttons).unwrap();
            world.despawn(id);
        };

        for bad in ["", ".", "..", "../Kale", "sub/Kale"] {
            set_name(&mut world, bad);
            click(&mut world, SaveWindowButton::NewFolder);
            assert!(!world.resource::<SaveWindowState>().status.is_empty());
            assert_eq!(std::fs::read_dir(root).unwrap().count(), 0);
        }
        set_name(&mut world, "Kale");
        click(&mut world, SaveWindowButton::NewFolder);
        let state = world.resource::<SaveWindowState>();
        assert_eq!(state.entries[0].name, "Kale");
        assert!(state.entries[0].kind == super::SaveFileKind::Directory);
        select(&mut world, 0);
        assert_eq!(
            world.resource::<SaveWindowState>().directory,
            root.join("Kale")
        );
        set_name(&mut world, "viaje");
        click(&mut world, SaveWindowButton::Confirm);
        let saved = root.join("Kale/viaje.sav");
        let bytes = std::fs::read(&saved).unwrap();
        assert!(super::load_state_from_path(&saved).is_ok());
        assert!(!root.join("viaje.sav").exists());

        world
            .resource_mut::<SaveWindowState>()
            .open_in_mode(SaveWindowMode::Save, &root.join("Kale"));
        select(&mut world, 0); // parent
        set_name(&mut world, "Kale");
        click(&mut world, SaveWindowButton::NewFolder);
        let state = world.resource::<SaveWindowState>();
        assert!(state.status.starts_with("Ya existe"));
        assert_eq!(state.directory, root);
        assert_eq!(std::fs::read(&saved).unwrap(), bytes);

        world
            .resource_mut::<SaveWindowState>()
            .open_in_mode(SaveWindowMode::Load, root);
        select(&mut world, 0);
        select(&mut world, 1);
        click(&mut world, SaveWindowButton::Confirm);
        assert!(!world.resource::<SaveWindowState>().open);
        assert!(world.resource::<RemapMapVisualsPending>().is_pending());
    }

    #[test]
    fn save_then_load_roundtrip_via_window() {
        let dir = tempfile::tempdir().expect("tempdir");
        let save_path = dir.path().join("x.json").to_string_lossy().to_string();
        let mut world = base_world(&save_path);

        world
            .resource_mut::<SaveWindowState>()
            .open_in_mode(SaveWindowMode::Save, &save_dir_from(&save_path));
        press(&mut world, SaveWindowButton::Confirm);
        world.run_system_once(handle_save_window_buttons).unwrap();

        assert!(dir.path().join("mi_partida.sav").exists());
        assert!(!world.resource::<SaveWindowState>().open);

        world
            .resource_mut::<SaveWindowState>()
            .open_in_mode(SaveWindowMode::Load, &save_dir_from(&save_path));
        assert_eq!(world.resource::<SaveWindowState>().entries.len(), 1);
        world.spawn((UiButton, SaveWindowRow { slot: 0 }, UiInteraction::Pressed));
        press(&mut world, SaveWindowButton::Confirm);
        world.run_system_once(handle_save_window_buttons).unwrap();

        assert!(!world.resource::<SaveWindowState>().open);
        assert!(world.resource::<RemapMapVisualsPending>().is_pending());
    }

    #[test]
    fn save_json_when_extension_explicit() {
        let dir = tempfile::tempdir().expect("tempdir");
        let save_path = dir.path().join("x.json").to_string_lossy().to_string();
        let mut world = World::new();
        world.insert_resource(SimWorld::default());
        world.insert_resource(VehicleIndex::default());
        world.insert_resource(RemapMapVisualsPending::default());
        world.insert_resource(SaveWindowState::default());
        world.insert_resource(ClientPreferences::default());
        world.insert_resource(HudBuildFeedback::default());
        world.insert_resource(Time::<()>::default());
        world.insert_resource(SimHudControls {
            sim_speed: 1.0,
            json_save_path: save_path.clone(),
            minimap_visible: true,
            sfx_volume: 0.22,
            ..Default::default()
        });
        world.spawn((SaveWindowNameText, EditableText::new("mi_partida.json")));
        world
            .resource_mut::<SaveWindowState>()
            .open_in_mode(SaveWindowMode::Save, &save_dir_from(&save_path));
        press(&mut world, SaveWindowButton::Confirm);
        world.run_system_once(handle_save_window_buttons).unwrap();
        assert!(dir.path().join("mi_partida.json").exists());
        assert!(!dir.path().join("mi_partida.sav").exists());

        world.resource_mut::<SimWorld>().state.economy.money = 135_790;
        let mut save_keys = ButtonInput::<KeyCode>::default();
        save_keys.press(KeyCode::F5);
        world.insert_resource(save_keys);
        world.run_system_once(handle_sim_save_hotkeys).unwrap();

        let json_path = dir.path().join("mi_partida.json");
        let json = std::fs::read_to_string(&json_path).expect("JSON quick save");
        assert!(json.starts_with('{'));
        openttdrs_core::save::load(&json_path).expect("quick save remains JSON");

        world.resource_mut::<SimWorld>().state.economy.money = 1;
        let mut load_keys = ButtonInput::<KeyCode>::default();
        load_keys.press(KeyCode::F9);
        world.insert_resource(load_keys);
        world.run_system_once(handle_sim_save_hotkeys).unwrap();

        assert_eq!(world.resource::<SimWorld>().state.economy.money, 135_790);
        assert!(world.resource::<RemapMapVisualsPending>().is_pending());
        assert!(world.contains_resource::<PauseAfterLoad>());
    }

    #[test]
    fn window_saved_sav_stays_sav_for_quick_save_and_load() {
        let dir = tempfile::tempdir().expect("tempdir");
        let save_path = dir.path().join("x.json").to_string_lossy().to_string();
        let mut world = base_world(&save_path);

        world
            .resource_mut::<SaveWindowState>()
            .open_in_mode(SaveWindowMode::Save, &save_dir_from(&save_path));
        press(&mut world, SaveWindowButton::Confirm);
        world.run_system_once(handle_save_window_buttons).unwrap();

        let sav_path = dir.path().join("mi_partida.sav");
        assert_eq!(
            world.resource::<SimHudControls>().json_save_path,
            sav_path.to_string_lossy()
        );

        world.resource_mut::<SimWorld>().state.economy.money = 246_810;
        let mut save_keys = ButtonInput::<KeyCode>::default();
        save_keys.press(KeyCode::F5);
        world.insert_resource(save_keys);
        world.run_system_once(handle_sim_save_hotkeys).unwrap();

        let bytes = std::fs::read(&sav_path).expect("SAV quick save");
        assert!(
            bytes.starts_with(b"OTT"),
            "quick save must preserve SAV format"
        );
        crate::state::load_sav_state(&bytes).expect("quick save remains loadable SAV");

        world.resource_mut::<SimWorld>().state.economy.money = 1;
        let mut load_keys = ButtonInput::<KeyCode>::default();
        load_keys.press(KeyCode::F9);
        world.insert_resource(load_keys);
        world.run_system_once(handle_sim_save_hotkeys).unwrap();

        assert_eq!(world.resource::<SimWorld>().state.economy.money, 246_810);
        assert!(world.resource::<RemapMapVisualsPending>().is_pending());
        assert!(world.contains_resource::<PauseAfterLoad>());
    }

    #[test]
    fn delete_removes_selected_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("vieja.json"), "{}").unwrap();
        let save_path = dir.path().join("x.json").to_string_lossy().to_string();
        let mut world = base_world(&save_path);

        world
            .resource_mut::<SaveWindowState>()
            .open_in_mode(SaveWindowMode::Load, &save_dir_from(&save_path));
        world.resource_mut::<SaveWindowState>().selected = Some(0);
        press(&mut world, SaveWindowButton::Delete);
        world.run_system_once(handle_save_window_buttons).unwrap();

        assert!(!dir.path().join("vieja.json").exists());
        assert!(world.resource::<SaveWindowState>().entries.is_empty());
    }

    #[test]
    fn confirm_save_requires_name() {
        let dir = tempfile::tempdir().expect("tempdir");
        let save_path = dir.path().join("x.json").to_string_lossy().to_string();
        let mut world = base_world(&save_path);
        {
            let mut q = world.query::<&mut EditableText>();
            q.single_mut(&mut world).unwrap().editor_mut().set_text("");
        }

        world
            .resource_mut::<SaveWindowState>()
            .open_in_mode(SaveWindowMode::Save, &save_dir_from(&save_path));
        press(&mut world, SaveWindowButton::Confirm);
        world.run_system_once(handle_save_window_buttons).unwrap();

        let state = world.resource::<SaveWindowState>();
        assert!(state.open);
        assert!(!state.status.is_empty());
    }
}
