//! Lista global de flota (tren / carretera / barco / avión).

use crate::ui::interaction::{UiButton, UiInteraction};
use bevy::input::ButtonState;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::prelude::*;
use bevy::text::{EditableText, TextEdit};
use bevy::ui::widget::ImageNode;
use openttdrs_core::Command;
use openttdrs_core::prelude::*;

use crate::i18n::{Locale, localized_text};
use crate::render::{
    MapPreviewCamera, NewGrfTrainSpriteCache, PrimaryGameCamera, RemapMapVisualsPending,
    TruckHandles, VEHICLE_IMAGE_TYPE_IN_LIST, vehicle_world_position_with_catalog,
    vehicle_world_position_with_newgrf,
};
use crate::settings::ClientPreferences;
use crate::state::SimWorld;
use crate::ui::floating_window::{
    FloatingWindow, FloatingWindowClosed, FloatingWindowId, FloatingWindowTitleText, TITLE_CREAM,
    WINDOW_TEXT, spawn_floating_window, window_text_font,
};
use crate::ui::font::UiFontRole;
use crate::ui::hud::{HudBuildFeedback, push_build_command_error, push_vehicle_start_stop_error};
use crate::ui::list_window::{
    LIST_BTN_ACTIVE, LIST_BTN_BG, LIST_BTN_BORDER, LIST_BTN_HOVER, SortDir, clear_list_children,
    list_chip_bg, spawn_list_empty_label, spawn_list_scroll_area,
};
use crate::ui::navigation::{OpenUiRoute, UiRoute};
use crate::ui::toolbar::BuildMenuUi;
use crate::ui::vehicle_chain::VehicleChainRegistry;
use crate::ui::vehicle_window::{
    CONSIST_UNIT_SPRITE_H, CONSIST_UNIT_SPRITE_W, VehicleWindowState,
    vehicle_side_sprite_for_sim_with_image_type, vehicle_side_sprite_with_catalog,
};

const LIST_HEIGHT: f32 = 300.0;
const PLACEHOLDER_SPRITE: &str = "assets/opengfx/tiles/vehicle_train_e.png";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum VehicleListKind {
    #[default]
    Train,
    Road,
    Ship,
    Aircraft,
}

impl VehicleListKind {
    fn title(self) -> &'static str {
        match self {
            Self::Train => "Lista de trenes",
            Self::Road => "Lista de vehículos de carretera",
            Self::Ship => "Lista de barcos",
            Self::Aircraft => "Lista de aviones",
        }
    }

    fn matches(self, kind: VehicleKind) -> bool {
        match self {
            Self::Train => kind == VehicleKind::Train,
            Self::Road => matches!(
                kind,
                VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram
            ),
            Self::Ship => kind == VehicleKind::Ship,
            Self::Aircraft => kind == VehicleKind::Aircraft,
        }
    }

    fn empty_label(self) -> &'static str {
        match self {
            Self::Train => "No hay trenes.",
            Self::Road => "No hay vehículos de carretera.",
            Self::Ship => "No hay barcos.",
            Self::Aircraft => "No hay aviones.",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum VehicleListSort {
    #[default]
    Number,
    Name,
    Age,
    Speed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VehicleListAction {
    ToggleRunning,
    GotoDepot,
    CenterCamera,
    CycleGroup,
    CreateGroup,
    AssignToGroup,
    ToggleGroupRunning,
    RenameGroup,
    ApplyGroupRename,
    CancelGroupRename,
    ClearStationFilter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum VehicleCompanyFilter {
    #[default]
    Active,
    All,
}

#[derive(Resource, Default)]
pub(crate) struct VehicleListState {
    pub(crate) open: bool,
    pub(crate) locale: Locale,
    pub(crate) kind: VehicleListKind,
    pub(crate) sort: VehicleListSort,
    pub(crate) sort_dir: SortDir,
    pub(crate) selected: Option<u32>,
    /// Si está definido, solo muestra vehículos con orden a esa estación.
    pub(crate) station_filter: Option<TileCoord>,
    pub(crate) company: VehicleCompanyFilter,
    /// `None` muestra toda la flota; `Some(id)` filtra por grupo.
    pub(crate) group_filter: Option<u32>,
    pub(crate) group_rename_editing: bool,
}

impl VehicleListState {
    /// Abre la lista filtrada a vehículos que visitan `station_pos`.
    pub(crate) fn open_for_station(
        &mut self,
        station_pos: TileCoord,
        stop_kind: openttdrs_core::StopKind,
    ) {
        self.open = true;
        self.station_filter = Some(station_pos);
        self.selected = None;
        self.kind = match stop_kind {
            openttdrs_core::StopKind::BusStop | openttdrs_core::StopKind::TruckStop => {
                VehicleListKind::Road
            }
            openttdrs_core::StopKind::RailStation | openttdrs_core::StopKind::RailWaypoint => {
                VehicleListKind::Train
            }
            openttdrs_core::StopKind::RoadWaypoint => VehicleListKind::Road,
            openttdrs_core::StopKind::Dock | openttdrs_core::StopKind::Buoy => {
                VehicleListKind::Ship
            }
            openttdrs_core::StopKind::Airport => VehicleListKind::Aircraft,
            // Una plataforma acepta barcos y aviones. Esta ventana filtra un
            // único tipo; abrir por defecto la lista naval refleja su flujo
            // principal de petróleo y el usuario puede cambiar a aviones.
            openttdrs_core::StopKind::OilRig => VehicleListKind::Ship,
        };
    }
}

#[derive(Component)]
pub(crate) struct VehicleListRoot;

#[derive(Component, Clone, Copy)]
pub(crate) struct VehicleListRow {
    vehicle_id: u32,
}

#[derive(Component, Clone, Copy)]
pub(crate) struct VehicleListRowSprite {
    vehicle_id: u32,
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VehicleListSortButton(VehicleListSort);

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VehicleListKindButton(VehicleListKind);

#[derive(Component, Clone, Copy)]
pub(crate) struct VehicleListActionButton(VehicleListAction);

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VehicleCompanyFilterButton(VehicleCompanyFilter);

#[derive(Component)]
pub(crate) struct VehicleListToggleLabel;

#[derive(Component)]
pub(crate) struct VehicleListGroupLabel;

#[derive(Component)]
pub(crate) struct VehicleListGroupRenameRow;

#[derive(Component)]
pub(crate) struct VehicleListGroupRenameInput;

/// Texto estático de la ventana cuyo valor visible depende del locale activo.
#[derive(Component, Clone, Copy)]
pub(crate) struct VehicleListLocalizedText(pub(crate) &'static str);

#[derive(Default)]
pub(crate) struct VehicleListCache {
    locale: Locale,
    kind: VehicleListKind,
    sort: VehicleListSort,
    sort_dir: SortDir,
    selected: Option<u32>,
    station_filter: Option<TileCoord>,
    company: VehicleCompanyFilter,
    group_filter: Option<u32>,
    rows: Vec<FleetRow>,
    labels: Vec<Entity>,
    initialized: bool,
}

#[derive(PartialEq, Eq)]
struct FleetRow {
    id: u32,
    number: u16,
    name: String,
    age: u32,
    speed: u16,
    pos: TileCoord,
    status: String,
}

impl FleetRow {
    fn label(&self, locale: Locale) -> String {
        vehicle_list_row_label(
            locale,
            &self.name,
            self.age,
            self.speed,
            self.pos.x,
            self.pos.y,
            &self.status,
        )
    }
}

pub(crate) fn unit_display_name(vehicle: &Vehicle, sim: &SimWorld) -> String {
    let name = vehicle
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            openttdrs_core::engine_for_vehicle_catalog(&sim.state.engine_catalog, vehicle)
                .name
                .as_str()
        });
    if vehicle.unit_number == 0 {
        return vehicle.display_name_with_catalog(&sim.state.engine_catalog);
    }
    format!("{name} #{}", vehicle.unit_number)
}

pub(crate) fn setup_vehicle_list(mut commands: Commands, asset_server: Res<AssetServer>) {
    let asset_server = &*asset_server;
    let (_root, content) = spawn_floating_window(
        &mut commands,
        asset_server,
        FloatingWindowId::VehicleList,
        VehicleListKind::Train.title(),
        TITLE_CREAM,
        Vec2::new(500.0, 110.0),
        500.0,
    );
    commands.entity(content).with_children(|body| {
        body.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(4.0),
                margin: UiRect::bottom(Val::Px(4.0)),
                ..default()
            },
            BuildMenuUi,
        ))
        .with_children(|row| {
            spawn_vehicle_list_sort_button(
                row,
                asset_server,
                "Trenes",
                VehicleListKindButton(VehicleListKind::Train),
                84.0,
            );
            spawn_vehicle_list_sort_button(
                row,
                asset_server,
                "Carretera",
                VehicleListKindButton(VehicleListKind::Road),
                84.0,
            );
            spawn_vehicle_list_sort_button(
                row,
                asset_server,
                "Barcos",
                VehicleListKindButton(VehicleListKind::Ship),
                84.0,
            );
            spawn_vehicle_list_sort_button(
                row,
                asset_server,
                "Aviones",
                VehicleListKindButton(VehicleListKind::Aircraft),
                84.0,
            );
            spawn_vehicle_list_sort_button(
                row,
                asset_server,
                "Mía",
                VehicleCompanyFilterButton(VehicleCompanyFilter::Active),
                48.0,
            );
            spawn_vehicle_list_sort_button(
                row,
                asset_server,
                "Todas",
                VehicleCompanyFilterButton(VehicleCompanyFilter::All),
                56.0,
            );
        });
        body.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(4.0),
                margin: UiRect::bottom(Val::Px(4.0)),
                ..default()
            },
            BuildMenuUi,
        ))
        .with_children(|row| {
            spawn_vehicle_list_sort_button(
                row,
                asset_server,
                "Número",
                VehicleListSortButton(VehicleListSort::Number),
                68.0,
            );
            spawn_vehicle_list_sort_button(
                row,
                asset_server,
                "Nombre",
                VehicleListSortButton(VehicleListSort::Name),
                84.0,
            );
            spawn_vehicle_list_sort_button(
                row,
                asset_server,
                "Edad",
                VehicleListSortButton(VehicleListSort::Age),
                84.0,
            );
            spawn_vehicle_list_sort_button(
                row,
                asset_server,
                "Velocidad",
                VehicleListSortButton(VehicleListSort::Speed),
                84.0,
            );
        });
        body.spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(4.0),
                margin: UiRect::bottom(Val::Px(5.0)),
                ..default()
            },
            BuildMenuUi,
        ))
        .with_children(|row| {
            spawn_action_button(
                row,
                asset_server,
                "Iniciar",
                VehicleListAction::ToggleRunning,
                true,
            );
            spawn_action_button(
                row,
                asset_server,
                "Depósito",
                VehicleListAction::GotoDepot,
                false,
            );
            spawn_action_button(
                row,
                asset_server,
                "Centrar",
                VehicleListAction::CenterCamera,
                false,
            );
            spawn_action_button(
                row,
                asset_server,
                "Grupos",
                VehicleListAction::CycleGroup,
                false,
            );
            spawn_action_button(
                row,
                asset_server,
                "Crear grupo",
                VehicleListAction::CreateGroup,
                false,
            );
            spawn_action_button(
                row,
                asset_server,
                "Asignar",
                VehicleListAction::AssignToGroup,
                false,
            );
            spawn_action_button(
                row,
                asset_server,
                "Iniciar grupo",
                VehicleListAction::ToggleGroupRunning,
                false,
            );
            spawn_action_button(
                row,
                asset_server,
                "Renombrar",
                VehicleListAction::RenameGroup,
                false,
            );
            spawn_action_button(
                row,
                asset_server,
                "Quitar filtro",
                VehicleListAction::ClearStationFilter,
                false,
            );
        });
        body.spawn((
            VehicleListGroupRenameRow,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(4.0),
                margin: UiRect::bottom(Val::Px(4.0)),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|row| {
            row.spawn((
                VehicleListGroupRenameInput,
                EditableText::new(""),
                window_text_font(asset_server, UiFontRole::Caption),
                TextColor(WINDOW_TEXT),
                Node {
                    flex_grow: 1.0,
                    height: Val::Px(24.0),
                    padding: UiRect::horizontal(Val::Px(5.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BorderColor::all(Color::srgb(0.66, 0.58, 0.38)),
            ));
            spawn_action_button(
                row,
                asset_server,
                "Guardar",
                VehicleListAction::ApplyGroupRename,
                false,
            );
            spawn_action_button(
                row,
                asset_server,
                "Cancelar",
                VehicleListAction::CancelGroupRename,
                false,
            );
        });
        spawn_list_scroll_area(body, asset_server, VehicleListRoot, LIST_HEIGHT);
    });
}

fn spawn_vehicle_list_sort_button<M: Component>(
    parent: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    label: &'static str,
    marker: M,
    min_width: f32,
) {
    parent
        .spawn((
            UiButton,
            marker,
            Node {
                min_width: Val::Px(min_width),
                height: Val::Px(24.0),
                padding: UiRect::horizontal(Val::Px(6.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(LIST_BTN_BG),
            BorderColor::all(LIST_BTN_BORDER),
            UiInteraction::default(),
            BuildMenuUi,
        ))
        .with_children(|button| {
            button.spawn((
                VehicleListLocalizedText(label),
                Text::new(label),
                window_text_font(asset_server, UiFontRole::Caption),
                TextColor(WINDOW_TEXT),
            ));
        });
}

fn spawn_action_button(
    parent: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    label: &'static str,
    action: VehicleListAction,
    toggle_label: bool,
) {
    let mut entity = parent.spawn((
        UiButton,
        VehicleListActionButton(action),
        Node {
            min_width: Val::Px(88.0),
            height: Val::Px(24.0),
            padding: UiRect::horizontal(Val::Px(6.0)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(LIST_BTN_BG),
        BorderColor::all(Color::srgb(0.58, 0.50, 0.33)),
        UiInteraction::default(),
        BuildMenuUi,
    ));
    entity.with_children(|btn| {
        let mut text = btn.spawn((
            Text::new(label),
            window_text_font(asset_server, UiFontRole::Caption),
            TextColor(WINDOW_TEXT),
        ));
        if !matches!(
            action,
            VehicleListAction::ToggleRunning | VehicleListAction::CycleGroup
        ) {
            text.insert(VehicleListLocalizedText(label));
        }
        if toggle_label {
            text.insert(VehicleListToggleLabel);
        }
        if matches!(action, VehicleListAction::CycleGroup) {
            text.insert(VehicleListGroupLabel);
        }
    });
}

fn speed_to_kmh(kind: VehicleKind, units: u16) -> u16 {
    match kind {
        VehicleKind::Train | VehicleKind::Aircraft => units,
        VehicleKind::Bus | VehicleKind::Truck | VehicleKind::Tram | VehicleKind::Ship => units / 2,
    }
}

fn vehicle_status_label(locale: Locale, vehicle: &openttdrs_core::Vehicle) -> String {
    if vehicle.running {
        if vehicle.no_network_route_to_order {
            localized_text(locale, "Sin ruta")
        } else {
            localized_text(locale, "En marcha")
        }
    } else {
        localized_text(locale, "Detenido")
    }
}

fn vehicle_list_row_label(
    locale: Locale,
    name: &str,
    age: u32,
    speed: u16,
    x: i32,
    y: i32,
    status: &str,
) -> String {
    let age_unit = if locale == Locale::En { "y" } else { "a" };
    format!("{name}  ·  {age}{age_unit}  ·  {speed} km/h  ·  ({x},{y})  ·  {status}")
}

pub(crate) fn open_vehicle_list_from_routes(
    mut routes: MessageReader<OpenUiRoute>,
    mut state: ResMut<VehicleListState>,
) {
    for route in routes.read() {
        if let UiRoute::Vehicles(kind) = route.0 {
            state.kind = kind;
            state.open = true;
            state.station_filter = None;
        }
    }
}

pub(crate) fn sync_vehicle_list_locale(
    prefs: Res<ClientPreferences>,
    mut state: ResMut<VehicleListState>,
) {
    state.locale = prefs.locale();
}

pub(crate) fn sync_vehicle_list_static_labels(
    prefs: Res<ClientPreferences>,
    mut labels: Query<(&VehicleListLocalizedText, &mut Text)>,
) {
    let locale = prefs.locale();
    for (source, mut text) in &mut labels {
        let translated = localized_text(locale, source.0);
        if **text != translated {
            **text = translated;
        }
    }
}

fn vehicle_visits_station(vehicle: &openttdrs_core::Vehicle, station_pos: TileCoord) -> bool {
    vehicle.orders.iter().any(
        |order| matches!(order, VehicleOrder::Station { station, .. } if *station == station_pos),
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_vehicle_list_buttons(
    mut state: ResMut<VehicleListState>,
    kind_buttons: Query<
        (&UiInteraction, &VehicleListKindButton),
        (Changed<UiInteraction>, With<UiButton>),
    >,
    company_filter_buttons: Query<
        (&UiInteraction, &VehicleCompanyFilterButton),
        (Changed<UiInteraction>, With<UiButton>),
    >,
    sort_buttons: Query<
        (&UiInteraction, &VehicleListSortButton),
        (Changed<UiInteraction>, With<UiButton>),
    >,
    action_buttons: Query<
        (&UiInteraction, &VehicleListActionButton),
        (Changed<UiInteraction>, With<UiButton>),
    >,
    rows: Query<(&UiInteraction, &VehicleListRow), (Changed<UiInteraction>, With<UiButton>)>,
    mut vehicle_window: ResMut<VehicleWindowState>,
    mut vehicle_chain: ResMut<VehicleChainRegistry>,
    mut sim: ResMut<SimWorld>,
    mut pending: ResMut<RemapMapVisualsPending>,
    mut hud_feedback: ResMut<HudBuildFeedback>,
    prefs: Option<Res<ClientPreferences>>,
    time: Res<Time>,
) {
    for (interaction, button) in &kind_buttons {
        if *interaction == UiInteraction::Pressed {
            state.kind = button.0;
            state.selected = None;
        }
    }
    for (interaction, button) in &company_filter_buttons {
        if *interaction == UiInteraction::Pressed {
            state.company = button.0;
        }
    }
    for (interaction, button) in &sort_buttons {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        if state.sort == button.0 {
            state.sort_dir = state.sort_dir.toggle();
        } else {
            state.sort = button.0;
            state.sort_dir = match button.0 {
                VehicleListSort::Number | VehicleListSort::Name => SortDir::Asc,
                VehicleListSort::Age | VehicleListSort::Speed => SortDir::Desc,
            };
        }
    }
    for (interaction, row) in &rows {
        if *interaction == UiInteraction::Pressed {
            state.selected = Some(row.vehicle_id);
            vehicle_window.open_or_focus(&mut vehicle_chain, row.vehicle_id);
        }
    }
    for (interaction, action) in &action_buttons {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        if matches!(action.0, VehicleListAction::ClearStationFilter) {
            state.station_filter = None;
            continue;
        }
        if matches!(action.0, VehicleListAction::CycleGroup) {
            let mut groups = vec![None];
            groups.extend(sim.state.vehicle_groups.iter().map(|group| Some(group.id)));
            let current = groups
                .iter()
                .position(|group| *group == state.group_filter)
                .unwrap_or(0);
            state.group_filter = groups[(current + 1) % groups.len()];
            state.selected = None;
            continue;
        }
        if matches!(action.0, VehicleListAction::CreateGroup) {
            let name = format!("Grupo {}", sim.state.vehicle_groups.len() + 1);
            match crate::network::apply_player_command(
                &mut sim.state,
                &Command::CreateVehicleGroup { name },
            ) {
                Ok(()) => pending.request_full(),
                Err(e) => push_build_command_error(&mut hud_feedback, e, time.elapsed_secs()),
            }
            continue;
        }
        if matches!(action.0, VehicleListAction::ToggleGroupRunning) {
            let Some(group_id) = state.group_filter else {
                continue;
            };
            let running = sim
                .state
                .vehicles
                .iter()
                .filter(|vehicle| vehicle.group_id == Some(group_id))
                .any(|vehicle| !vehicle.running);
            match crate::network::apply_player_command(
                &mut sim.state,
                &Command::SetVehicleGroupRunning { group_id, running },
            ) {
                Ok(()) => pending.request_full(),
                Err(e) => {
                    let diagnostic_vehicle_id = sim
                        .state
                        .runtime
                        .last_vehicle_start_stop_diagnostic
                        .as_ref()
                        .map_or(u32::MAX, |diagnostic| diagnostic.vehicle_id);
                    push_vehicle_start_stop_error(
                        &mut hud_feedback,
                        &mut sim,
                        e,
                        diagnostic_vehicle_id,
                        prefs.as_ref().map_or(Locale::Es, |prefs| prefs.locale()),
                        time.elapsed_secs(),
                    );
                }
            }
            continue;
        }
        let Some(vehicle_id) = state.selected.or(vehicle_window.vehicle_id) else {
            continue;
        };
        match action.0 {
            VehicleListAction::ToggleRunning => {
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
            VehicleListAction::GotoDepot => {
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
            VehicleListAction::CenterCamera => {}
            VehicleListAction::CycleGroup => {}
            VehicleListAction::CreateGroup => {}
            VehicleListAction::AssignToGroup => {
                let Some(group_id) = state.group_filter else {
                    continue;
                };
                match crate::network::apply_player_command(
                    &mut sim.state,
                    &Command::AssignVehicleToGroup {
                        vehicle_id,
                        group_id: Some(group_id),
                    },
                ) {
                    Ok(()) => pending.request_full(),
                    Err(e) => push_build_command_error(&mut hud_feedback, e, time.elapsed_secs()),
                }
            }
            VehicleListAction::ToggleGroupRunning => {}
            VehicleListAction::RenameGroup
            | VehicleListAction::ApplyGroupRename
            | VehicleListAction::CancelGroupRename => {}
            VehicleListAction::ClearStationFilter => {}
        }
    }
}

/// Centra la cámara del mapa usando la misma capa NewGRF que se dibuja para el
/// vehículo seleccionado. Se mantiene separado del resto de acciones porque
/// la resolución runtime necesita cache e imágenes, y la acción general ya
/// está cerca del límite de parámetros ECS de Bevy.
#[allow(clippy::too_many_arguments)]
pub(crate) fn center_vehicle_list_camera(
    state: Res<VehicleListState>,
    vehicle_window: Res<VehicleWindowState>,
    sim: Res<SimWorld>,
    trucks: Option<Res<TruckHandles>>,
    mut cache: Option<ResMut<NewGrfTrainSpriteCache>>,
    mut images: Option<ResMut<Assets<Image>>>,
    action_buttons: Query<
        (&UiInteraction, &VehicleListActionButton),
        (Changed<UiInteraction>, With<UiButton>),
    >,
    mut cam_q: Query<&mut Transform, (With<PrimaryGameCamera>, Without<MapPreviewCamera>)>,
) {
    let Some(vehicle_id) = state.selected.or(vehicle_window.vehicle_id) else {
        return;
    };
    for (interaction, action) in &action_buttons {
        if *interaction != UiInteraction::Pressed || action.0 != VehicleListAction::CenterCamera {
            continue;
        }
        let Some(vehicle) = sim.state.vehicles.iter().find(|v| v.id == vehicle_id) else {
            continue;
        };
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

fn fleet_rows(state: &VehicleListState, sim: &SimWorld) -> Vec<FleetRow> {
    let locale = state.locale;
    let tick = sim.state.tick.get();
    let company = sim.state.active_company;
    let mut rows: Vec<_> = sim
        .state
        .vehicles
        .iter()
        .filter(|vehicle| vehicle.is_consist_head())
        .filter(|vehicle| match state.company {
            VehicleCompanyFilter::Active => vehicle.owner == company,
            VehicleCompanyFilter::All => true,
        })
        .filter(|vehicle| {
            state
                .group_filter
                .is_none_or(|id| vehicle.group_id == Some(id))
        })
        .filter(|vehicle| state.kind.matches(vehicle.kind))
        .filter(|vehicle| {
            state
                .station_filter
                .is_none_or(|pos| vehicle_visits_station(vehicle, pos))
        })
        .map(|vehicle| {
            let mut name = unit_display_name(vehicle, sim);
            if state.company == VehicleCompanyFilter::All && vehicle.owner != company {
                name = format!("[{}] {name}", vehicle.owner.0);
            }
            FleetRow {
                id: vehicle.id,
                number: vehicle.unit_number,
                name,
                age: vehicle.vehicle_age_years(tick),
                speed: speed_to_kmh(vehicle.kind, vehicle.effective_speed()),
                pos: vehicle.pos,
                status: vehicle_status_label(locale, vehicle),
            }
        })
        .collect();
    rows.sort_unstable_by(|a, b| {
        let order = match state.sort {
            VehicleListSort::Number => a.number.cmp(&b.number),
            VehicleListSort::Name => a.name.cmp(&b.name),
            VehicleListSort::Age => a.age.cmp(&b.age).then_with(|| a.name.cmp(&b.name)),
            VehicleListSort::Speed => a.speed.cmp(&b.speed).then_with(|| a.name.cmp(&b.name)),
        };
        state.sort_dir.apply(order.then_with(|| a.id.cmp(&b.id)))
    });
    rows
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn sync_vehicle_list(
    state: Res<VehicleListState>,
    sim: Res<SimWorld>,
    trucks: Option<Res<TruckHandles>>,
    mut root_q: Query<(&FloatingWindow, &mut Visibility)>,
    mut title_q: Query<
        (&FloatingWindowTitleText, &mut Text),
        (
            Without<VehicleListToggleLabel>,
            Without<VehicleListGroupLabel>,
        ),
    >,
    list_roots: Query<Entity, With<VehicleListRoot>>,
    children_q: Query<&Children>,
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut cache: Local<VehicleListCache>,
    mut kind_buttons: Query<
        (&VehicleListKindButton, &UiInteraction, &mut BackgroundColor),
        (
            With<UiButton>,
            Without<VehicleListSortButton>,
            Without<VehicleListActionButton>,
        ),
    >,
    mut sort_buttons: Query<
        (&VehicleListSortButton, &UiInteraction, &mut BackgroundColor),
        (
            With<UiButton>,
            Without<VehicleListKindButton>,
            Without<VehicleListActionButton>,
        ),
    >,
    mut action_buttons: Query<
        (
            &VehicleListActionButton,
            &UiInteraction,
            &mut BackgroundColor,
        ),
        (
            With<UiButton>,
            Without<VehicleListKindButton>,
            Without<VehicleListSortButton>,
        ),
    >,
    mut toggle_label_q: Query<
        &mut Text,
        (
            With<VehicleListToggleLabel>,
            Without<FloatingWindowTitleText>,
        ),
    >,
    mut group_label_q: Query<
        &mut Text,
        (
            With<VehicleListGroupLabel>,
            Without<FloatingWindowTitleText>,
            Without<VehicleListToggleLabel>,
        ),
    >,
    mut row_buttons: Query<
        (&VehicleListRow, &mut BackgroundColor),
        (
            With<UiButton>,
            Without<VehicleListKindButton>,
            Without<VehicleListSortButton>,
            Without<VehicleListActionButton>,
        ),
    >,
) {
    let locale = state.locale;
    let Some((_, mut visibility)) = root_q
        .iter_mut()
        .find(|(window, _)| window.id == FloatingWindowId::VehicleList)
    else {
        return;
    };
    if !state.open {
        *visibility = Visibility::Hidden;
        return;
    }
    *visibility = Visibility::Visible;

    if let Some((_, mut title)) = title_q
        .iter_mut()
        .find(|(text, _)| text.0 == FloatingWindowId::VehicleList)
    {
        **title = if let Some(pos) = state.station_filter {
            format!(
                "{} · {} ({}, {})",
                localized_text(locale, state.kind.title()),
                localized_text(locale, "estación"),
                pos.x,
                pos.y
            )
        } else {
            localized_text(locale, state.kind.title())
        };
    }

    for (button, interaction, mut bg) in &mut kind_buttons {
        *bg = list_chip_bg(button.0 == state.kind, *interaction);
    }
    for (button, interaction, mut bg) in &mut sort_buttons {
        *bg = list_chip_bg(button.0 == state.sort, *interaction);
    }
    let has_selection = state.selected.is_some();
    let has_station_filter = state.station_filter.is_some();
    for (action, interaction, mut bg) in &mut action_buttons {
        let enabled = match action.0 {
            VehicleListAction::ClearStationFilter => has_station_filter,
            VehicleListAction::CycleGroup => !sim.state.vehicle_groups.is_empty(),
            VehicleListAction::CreateGroup => true,
            VehicleListAction::AssignToGroup => has_selection && state.group_filter.is_some(),
            VehicleListAction::ToggleGroupRunning => state.group_filter.is_some(),
            _ => has_selection,
        };
        *bg = if !enabled {
            BackgroundColor(Color::srgb(0.28, 0.24, 0.17))
        } else if *interaction == UiInteraction::Hovered {
            BackgroundColor(LIST_BTN_HOVER)
        } else {
            BackgroundColor(LIST_BTN_BG)
        };
    }
    if let Ok(mut toggle) = toggle_label_q.single_mut() {
        let running = state
            .selected
            .and_then(|id| sim.state.vehicles.iter().find(|v| v.id == id))
            .is_some_and(|v| v.running);
        **toggle = if running {
            localized_text(locale, "Detener")
        } else {
            localized_text(locale, "Iniciar")
        };
    }
    if let Ok(mut group_label) = group_label_q.single_mut() {
        **group_label = state
            .group_filter
            .and_then(|id| sim.state.vehicle_groups.iter().find(|g| g.id == id))
            .map_or_else(
                || localized_text(locale, "Grupos"),
                |group| format!("{}: {}", localized_text(locale, "Grupo"), group.name),
            );
    }

    let rows = fleet_rows(&state, &sim);
    if cache.initialized
        && cache.locale == locale
        && cache.kind == state.kind
        && cache.sort == state.sort
        && cache.sort_dir == state.sort_dir
        && cache.station_filter == state.station_filter
        && cache.company == state.company
        && cache.group_filter == state.group_filter
        && cache.rows.len() == rows.len()
        && cache
            .rows
            .iter()
            .zip(&rows)
            .all(|(old, new)| old.id == new.id)
    {
        // La posición y velocidad cambian durante un clic. Conservar el botón
        // y su interacción mientras siga representando al mismo vehículo.
        for ((old, new), &entity) in cache.rows.iter().zip(&rows).zip(&cache.labels) {
            if old != new {
                commands.entity(entity).insert(Text::new(new.label(locale)));
            }
        }
        cache.rows = rows;
        if cache.selected != state.selected {
            cache.selected = state.selected;
            for (row, mut bg) in &mut row_buttons {
                *bg = if Some(row.vehicle_id) == state.selected {
                    BackgroundColor(LIST_BTN_ACTIVE)
                } else {
                    BackgroundColor(LIST_BTN_BG)
                };
            }
        }
        return;
    }
    let Ok(list_root) = list_roots.single() else {
        return;
    };
    cache.initialized = true;
    cache.locale = locale;
    cache.kind = state.kind;
    cache.sort = state.sort;
    cache.sort_dir = state.sort_dir;
    cache.station_filter = state.station_filter;
    cache.company = state.company;
    cache.group_filter = state.group_filter;
    cache.selected = state.selected;
    cache.labels.clear();
    clear_list_children(&mut commands, list_root, &children_q);
    commands.entity(list_root).with_children(|list| {
        if rows.is_empty() {
            let empty_source = if state.station_filter.is_some() {
                "Ningún vehículo visita esta estación."
            } else {
                state.kind.empty_label()
            };
            let empty = localized_text(locale, empty_source);
            spawn_list_empty_label(list, &asset_server, &empty);
            return;
        }
        for data in &rows {
            let label = spawn_vehicle_list_row(
                list,
                &asset_server,
                trucks.as_deref(),
                &sim,
                data.id,
                data.label(locale),
                Some(data.id) == state.selected,
            );
            cache.labels.push(label);
        }
    });
    cache.rows = rows;
}

/// Entrada de texto del nombre de grupo; el botón Guardar aplica el comando.
pub(crate) fn handle_vehicle_group_rename_buttons(
    mut buttons: Query<
        (&UiInteraction, &VehicleListActionButton),
        (Changed<UiInteraction>, With<UiButton>),
    >,
    mut state: ResMut<VehicleListState>,
    mut input_q: Query<&mut EditableText, With<VehicleListGroupRenameInput>>,
    mut sim: ResMut<SimWorld>,
    mut pending: ResMut<RemapMapVisualsPending>,
    mut hud_feedback: ResMut<HudBuildFeedback>,
    time: Res<Time>,
) {
    for (interaction, action) in &mut buttons {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        match action.0 {
            VehicleListAction::RenameGroup => {
                let Some(group_id) = state.group_filter else {
                    continue;
                };
                let Some(group) = sim.state.vehicle_groups.iter().find(|g| g.id == group_id) else {
                    continue;
                };
                if let Ok(mut input) = input_q.single_mut() {
                    input.editor_mut().set_text(&group.name);
                    state.group_rename_editing = true;
                }
            }
            VehicleListAction::CancelGroupRename => state.group_rename_editing = false,
            VehicleListAction::ApplyGroupRename => {
                let Some(group_id) = state.group_filter else {
                    state.group_rename_editing = false;
                    continue;
                };
                let Some(input) = input_q.iter().next() else {
                    continue;
                };
                let name = input.value().to_string().trim().to_string();
                match crate::network::apply_player_command(
                    &mut sim.state,
                    &Command::RenameVehicleGroup { group_id, name },
                ) {
                    Ok(()) => {
                        pending.request_full();
                        state.group_rename_editing = false;
                    }
                    Err(e) => push_build_command_error(&mut hud_feedback, e, time.elapsed_secs()),
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn sync_vehicle_group_rename_row(
    state: Res<VehicleListState>,
    mut row_q: Query<&mut Node, With<VehicleListGroupRenameRow>>,
) {
    if let Ok(mut row) = row_q.single_mut() {
        row.display = if state.group_rename_editing {
            Display::Flex
        } else {
            Display::None
        };
    }
}

pub(crate) fn vehicle_list_group_rename_keyboard(
    mut state: ResMut<VehicleListState>,
    keys: Res<ButtonInput<KeyCode>>,
    mut key_events: MessageReader<KeyboardInput>,
    mut input_q: Query<&mut EditableText, With<VehicleListGroupRenameInput>>,
) {
    if !state.group_rename_editing {
        return;
    }
    if keys.just_pressed(KeyCode::Escape) {
        state.group_rename_editing = false;
        return;
    }
    let Ok(mut input) = input_q.single_mut() else {
        return;
    };
    for event in key_events.read() {
        if event.state != ButtonState::Pressed {
            continue;
        }
        if matches!(event.logical_key, Key::Backspace) {
            input.queue_edit(TextEdit::Backspace);
        } else if matches!(event.logical_key, Key::Delete) {
            input.queue_edit(TextEdit::Delete);
        } else if let Some(text) = &event.text {
            for ch in text.chars() {
                if !ch.is_control() && input.value().chars().count() < 32 {
                    input.queue_edit(TextEdit::Insert(winit::keyboard::SmolStr::from(
                        ch.to_string(),
                    )));
                }
            }
        }
    }
}

fn listed_vehicle(sim: &SimWorld, id: u32) -> Option<&Vehicle> {
    let state = &sim.state;
    state
        .runtime
        .fleet_index
        .lookup_slot(&state.vehicles, id)
        .and_then(|slot| state.vehicles.get(slot))
}

fn spawn_vehicle_list_row(
    list: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    trucks: Option<&TruckHandles>,
    sim: &SimWorld,
    vehicle_id: u32,
    label: String,
    selected: bool,
) -> Entity {
    let mut label_entity = Entity::PLACEHOLDER;
    let sprite = trucks
        .and_then(|t| {
            listed_vehicle(sim, vehicle_id)
                .map(|v| vehicle_side_sprite_with_catalog(t, v, &sim.state.engine_catalog))
        })
        .unwrap_or_else(|| asset_server.load::<Image>(PLACEHOLDER_SPRITE));
    list.spawn((
        UiButton,
        VehicleListRow { vehicle_id },
        Node {
            width: Val::Percent(100.0),
            min_height: Val::Px(24.0),
            padding: UiRect::horizontal(Val::Px(4.0)),
            column_gap: Val::Px(6.0),
            justify_content: JustifyContent::FlexStart,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(if selected {
            LIST_BTN_ACTIVE
        } else {
            LIST_BTN_BG
        }),
        BorderColor::all(Color::srgb(0.50, 0.44, 0.30)),
        UiInteraction::default(),
        BuildMenuUi,
    ))
    .with_children(|row| {
        row.spawn((
            VehicleListRowSprite { vehicle_id },
            ImageNode::new(sprite),
            Node {
                width: Val::Px(CONSIST_UNIT_SPRITE_W),
                height: Val::Px(CONSIST_UNIT_SPRITE_H),
                flex_shrink: 0.0,
                ..default()
            },
        ));
        label_entity = row
            .spawn((
                Text::new(label),
                window_text_font(asset_server, UiFontRole::Caption),
                TextColor(WINDOW_TEXT),
            ))
            .id();
    });
    label_entity
}

/// Actualiza los sprites de las filas ya materializadas sin cargar el cache
/// NewGRF en el sistema que reconstruye toda la lista (que ya usa el límite
/// completo de parámetros ECS de Bevy).
pub(crate) fn sync_vehicle_list_sprites(
    state: Res<VehicleListState>,
    sim: Res<SimWorld>,
    trucks: Option<Res<TruckHandles>>,
    mut cache: ResMut<NewGrfTrainSpriteCache>,
    mut images: ResMut<Assets<Image>>,
    mut sprite_q: Query<(&VehicleListRowSprite, &mut ImageNode)>,
) {
    if !state.open {
        return;
    }
    let Some(trucks) = trucks.as_ref() else {
        return;
    };
    for (sprite, mut image) in &mut sprite_q {
        let Some(vehicle) = listed_vehicle(&sim, sprite.vehicle_id) else {
            continue;
        };
        image.image = vehicle_side_sprite_for_sim_with_image_type(
            trucks,
            &sim,
            vehicle,
            VEHICLE_IMAGE_TYPE_IN_LIST,
            &mut cache,
            &mut images,
        );
    }
}

pub(crate) fn vehicle_list_on_closed(
    mut closed: MessageReader<FloatingWindowClosed>,
    mut state: ResMut<VehicleListState>,
) {
    for message in closed.read() {
        if message.0.class == FloatingWindowId::VehicleList {
            state.open = false;
            state.selected = None;
            state.station_filter = None;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::ui::interaction::{UiButton, UiInteraction};

    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    fn fixture_resources(world: &mut World) {
        world.init_resource::<VehicleListState>();
        world.init_resource::<VehicleWindowState>();
        world.init_resource::<VehicleChainRegistry>();
        world.init_resource::<RemapMapVisualsPending>();
        world.init_resource::<HudBuildFeedback>();
        world.insert_resource(Time::<()>::default());
    }

    fn sim_with(state: GameState) -> SimWorld {
        SimWorld {
            state,
            ..SimWorld::default()
        }
    }

    #[test]
    fn fleet_defaults_to_unit_number_and_keeps_the_identity_of_the_first_train() {
        let mut sim = sim_with(GameState::new(8, 8));
        for (id, number, name) in [(5, 12, "A"), (98, 1, "Z"), (21, 1, "Y")] {
            let pos = TileCoord::new(3, 3);
            let mut v = Vehicle::new(id, VehicleKind::Train, pos, pos);
            v.unit_number = number;
            v.name = Some(name.into());
            v.owner = sim.state.active_company;
            sim.state.vehicles.push(v);
        }
        let mut state = VehicleListState::default();
        let rows = fleet_rows(&state, &sim);
        assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [21, 98, 5]);
        assert_eq!(rows[0].name, "Y #1");
        sim.state.vehicles[2].cur_speed = 90;
        assert_eq!(fleet_rows(&state, &sim)[0].id, 21);
        state.sort = VehicleListSort::Name;
        assert_eq!(fleet_rows(&state, &sim)[0].id, 5);
    }

    #[test]
    fn route_opens_vehicle_list_with_kind() {
        let mut world = World::new();
        world.init_resource::<VehicleListState>();
        world.init_resource::<Messages<OpenUiRoute>>();
        world.write_message(OpenUiRoute(UiRoute::Vehicles(VehicleListKind::Ship)));
        world
            .run_system_once(open_vehicle_list_from_routes)
            .unwrap();
        let state = world.resource::<VehicleListState>();
        assert!(state.open);
        assert_eq!(state.kind, VehicleListKind::Ship);
    }

    #[test]
    fn vehicle_row_opens_vehicle_window_and_selects() {
        let mut world = World::new();
        fixture_resources(&mut world);
        world.insert_resource(sim_with(GameState::new(8, 8)));
        world.spawn((
            UiButton,
            VehicleListRow { vehicle_id: 42 },
            UiInteraction::Pressed,
        ));
        world.run_system_once(handle_vehicle_list_buttons).unwrap();
        assert_eq!(world.resource::<VehicleWindowState>().vehicle_id, Some(42));
        assert_eq!(world.resource::<VehicleListState>().selected, Some(42));
    }

    #[test]
    fn kind_button_switches_filter() {
        let mut world = World::new();
        fixture_resources(&mut world);
        world.insert_resource(sim_with(GameState::new(8, 8)));
        world.spawn((
            UiButton,
            VehicleListKindButton(VehicleListKind::Aircraft),
            UiInteraction::Pressed,
        ));
        world.run_system_once(handle_vehicle_list_buttons).unwrap();
        assert_eq!(
            world.resource::<VehicleListState>().kind,
            VehicleListKind::Aircraft
        );
    }

    #[test]
    fn toggle_action_starts_selected_vehicle() {
        let mut world = World::new();
        fixture_resources(&mut world);
        let mut state = GameState::new(16, 16);
        let mut vehicle = Vehicle::new(
            7,
            VehicleKind::Train,
            TileCoord::new(1, 1),
            TileCoord::new(1, 1),
        );
        vehicle.running = false;
        vehicle.owner = state.active_company;
        state.vehicles.push(vehicle);
        world.insert_resource(sim_with(state));
        world.resource_mut::<VehicleListState>().selected = Some(7);
        world.spawn((
            UiButton,
            VehicleListActionButton(VehicleListAction::ToggleRunning),
            UiInteraction::Pressed,
        ));
        world.run_system_once(handle_vehicle_list_buttons).unwrap();
        let sim = world.resource::<SimWorld>();
        assert!(
            sim.state
                .vehicles
                .iter()
                .find(|v| v.id == 7)
                .unwrap()
                .running
        );
    }

    #[test]
    fn center_action_moves_camera_to_vehicle() {
        let mut world = World::new();
        fixture_resources(&mut world);
        let mut state = GameState::new(16, 16);
        let mut vehicle = Vehicle::new(
            3,
            VehicleKind::Bus,
            TileCoord::new(4, 5),
            TileCoord::new(4, 5),
        );
        vehicle.owner = state.active_company;
        let expected =
            vehicle_world_position_with_catalog(&vehicle, &state.map, &state.engine_catalog);
        state.vehicles.push(vehicle);
        world.insert_resource(sim_with(state));
        world.resource_mut::<VehicleListState>().selected = Some(3);
        world.spawn((Transform::from_xyz(0.0, 0.0, 0.0), PrimaryGameCamera));
        world.spawn((
            UiButton,
            VehicleListActionButton(VehicleListAction::CenterCamera),
            UiInteraction::Pressed,
        ));
        world.run_system_once(handle_vehicle_list_buttons).unwrap();
        world.run_system_once(center_vehicle_list_camera).unwrap();
        let cam = world
            .query_filtered::<&Transform, With<PrimaryGameCamera>>()
            .single(&world)
            .unwrap();
        assert!((cam.translation.x - expected.x).abs() < 0.01);
        assert!((cam.translation.y - expected.y).abs() < 0.01);
    }

    #[test]
    fn open_for_station_sets_kind_and_filter() {
        let mut state = VehicleListState::default();
        state.open_for_station(TileCoord::new(2, 3), openttdrs_core::StopKind::Dock);
        assert!(state.open);
        assert_eq!(state.kind, VehicleListKind::Ship);
        assert_eq!(state.station_filter, Some(TileCoord::new(2, 3)));
    }

    #[test]
    fn clear_station_filter_does_not_need_selection() {
        let mut world = World::new();
        fixture_resources(&mut world);
        world.insert_resource(sim_with(GameState::new(8, 8)));
        world.resource_mut::<VehicleListState>().station_filter = Some(TileCoord::new(1, 1));
        world.spawn((
            UiButton,
            VehicleListActionButton(VehicleListAction::ClearStationFilter),
            UiInteraction::Pressed,
        ));
        world.run_system_once(handle_vehicle_list_buttons).unwrap();
        assert!(
            world
                .resource::<VehicleListState>()
                .station_filter
                .is_none()
        );
    }

    #[test]
    fn route_clears_station_filter() {
        let mut world = World::new();
        world.init_resource::<VehicleListState>();
        world.init_resource::<Messages<OpenUiRoute>>();
        world.resource_mut::<VehicleListState>().station_filter = Some(TileCoord::new(0, 0));
        world.write_message(OpenUiRoute(UiRoute::Vehicles(VehicleListKind::Train)));
        world
            .run_system_once(open_vehicle_list_from_routes)
            .unwrap();
        assert!(
            world
                .resource::<VehicleListState>()
                .station_filter
                .is_none()
        );
    }

    #[test]
    fn vehicle_list_localizes_status_title_and_row_without_mutating_identity() {
        let mut vehicle = Vehicle::new(
            27,
            VehicleKind::Bus,
            TileCoord::new(4, 5),
            TileCoord::new(4, 5),
        );
        vehicle.name = Some("Línea Ñandú".into());
        vehicle.running = false;
        let spanish_status = vehicle_status_label(Locale::Es, &vehicle);
        let english_status = vehicle_status_label(Locale::En, &vehicle);
        assert_eq!(spanish_status, "Detenido");
        assert_eq!(english_status, "Stopped");

        let english_row = vehicle_list_row_label(
            Locale::En,
            vehicle.name.as_deref().unwrap(),
            12,
            56,
            vehicle.pos.x,
            vehicle.pos.y,
            &english_status,
        );
        assert!(english_row.contains("Línea Ñandú"));
        assert!(english_row.contains("12y"));
        assert!(english_row.contains("Stopped"));
        assert!(english_row.contains("(4,5)"));
        assert_eq!(vehicle.id, 27);
        assert_eq!(vehicle.pos, TileCoord::new(4, 5));
        assert_eq!(
            localized_text(Locale::En, VehicleListKind::Train.title()),
            "Train list"
        );
        assert_eq!(
            localized_text(Locale::En, "Ningún vehículo visita esta estación."),
            "No vehicle visits this station."
        );
    }

    #[test]
    fn vehicle_list_locale_resource_tracks_client_preferences() {
        let mut world = World::new();
        world.init_resource::<VehicleListState>();
        world.insert_resource(ClientPreferences {
            language: "en".into(),
            ..ClientPreferences::default()
        });

        world.run_system_once(sync_vehicle_list_locale).unwrap();

        assert_eq!(world.resource::<VehicleListState>().locale, Locale::En);
    }

    #[test]
    fn vehicle_list_static_labels_follow_client_locale() {
        let mut world = World::new();
        world.insert_resource(ClientPreferences {
            language: "en".into(),
            ..ClientPreferences::default()
        });
        let label = world
            .spawn((
                VehicleListLocalizedText("Crear grupo"),
                Text::new("Crear grupo"),
            ))
            .id();

        world
            .run_system_once(sync_vehicle_list_static_labels)
            .unwrap();

        assert_eq!(world.get::<Text>(label).unwrap().as_str(), "Create group");
    }
}
