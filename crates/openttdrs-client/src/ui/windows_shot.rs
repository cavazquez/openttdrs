//! Verificación visual automatizada de las ventanas flotantes.
//!
//! Con `OPENTTDRS_WINDOWS_SHOT=/ruta/captura.png` el cliente abre **todas** las
//! [`FloatingWindowId`] (más SaveWindow / OrderPanel / paneles auxiliares),
//! guarda una captura y sale. `OPENTTDRS_WINDOW_SHOT_ID=Town` limita la captura
//! a una sola entrada de [`WINDOW_PARITY_MATRIX`].
//!
//! Inventario cubierto: ver [`windows_shot_covered_ids`] (debe == `FloatingWindowId::ALL`).
//!
//! Resolución opcional: `OPENTTDRS_SHOT_RES=1280x720` o `1920x1080`.
//! Escala opcional: `OPENTTDRS_SHOT_UI_SCALE=1` o `2`.
//! `OPENTTDRS_MAIN_MENU_SHOT=/ruta/captura.png` guarda el menú real sin
//! arrancar una partida; es el smoke visual de sus accesos localizados.
//! En captura individual, `OPENTTDRS_MAP_SHOT_SCALE=1/2/4/8` fija además el
//! zoom de la cámara del mapa antes de abrir la ventana (UI sin escalar).
//! `OPENTTDRS_WINDOW_SHOT_DEPOT_KIND=road|rail|ship` selecciona la familia
//! de depósito para la captura de `Depot`; sin ella conserva road/rail y usa
//! un depósito naval sólo si no hay otro. Para barcos prioriza un depósito con
//! una unidad estacionada, si el save ofrece uno.
//! Para `TownAuthority`, `OPENTTDRS_TOWN_AUTHORITY_SHOT_STATE=normal|no-funds|unavailable`
//! prepara estados reproducibles para el oráculo visual de #295.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::ui::UiScale;
use bevy::window::PrimaryWindow;
use openttdrs_core::prelude::*;
use std::fmt::Write as _;

use crate::bevy_app::UpdateSet;
use crate::camera::{CameraVelocity, MapShotCameraState, map_shot_camera_target};
use crate::render::{
    AircraftRotorSprite, AircraftShadowSprite, ConsistUnitSprite, MapPreviewCamera, MapVisualLayer,
    PrimaryGameCamera, ShoreTile, SignLabel, StationLabel, TownLabel, VehicleCargoLabel,
    VehicleSprite, WaterTile, clamp_ortho_scale, large_map_viewport_cull_enabled,
};
use crate::settings::ClientPreferences;
use crate::state::{ClientScreen, SimRunState, SimWorld};
use crate::ui::ai_settings_window::AiSettingsWindowState;
use crate::ui::audio_settings_window::SoundMusicWindowState;
use crate::ui::autoreplace_window::AutoreplaceWindowState;
use crate::ui::buy_window::BuyVehicleWindowState;
use crate::ui::cargo_dist_settings_window::CargoDistSettingsWindowState;
use crate::ui::cargo_payment_window::CargoPaymentWindowState;
use crate::ui::cheat_window::CheatWindowState;
use crate::ui::company_view_window::CompanyViewWindowState;
use crate::ui::destination_window::DestinationPickerState;
use crate::ui::dev_console::DevConsoleState;
use crate::ui::dialog_windows::{
    ErrorDialogWindowState, OskWindowState, QueryStringWindowState, open_error_modal,
    open_osk_for_query, open_query_for_newgrf_rename,
};
use crate::ui::display_options_window::DisplayOptionsWindowState;
use crate::ui::extra_viewport_window::ExtraViewportWindowState;
use crate::ui::finances_window::FinancesWindowState;
use crate::ui::floating_window::{FloatingWindow, FloatingWindowId, WindowKey};
use crate::ui::genland_window::GenLandWindowState;
use crate::ui::goal_list_window::GoalListWindowState;
use crate::ui::graph_window::GraphWindowState;
use crate::ui::help_window::HelpWindowState;
use crate::ui::hud::{SimHudControls, TileInfoText};
use crate::ui::industry_directory::IndustryDirectoryState;
use crate::ui::industry_panel::IndustryPanelState;
use crate::ui::industry_production_window::IndustryProductionWindowState;
use crate::ui::league_window::LeagueWindowState;
use crate::ui::main_menu::{MainMenuCamera, MainMenuLocalizedText, MainMenuUi, leave_main_menu};
use crate::ui::modal_stack::ModalStack;
use crate::ui::newgrf_window::NewGrfWindowState;
use crate::ui::news_settings_window::NewsSettingsWindowState;
use crate::ui::pathfinding_settings_window::PathfindingSettingsWindowState;
use crate::ui::refit_window::RefitWindowState;
use crate::ui::save_window::{SaveWindowMode, SaveWindowState, save_dir_from};
use crate::ui::shared_orders_window::SharedOrdersWindowState;
use crate::ui::sign_list_window::SignListWindowState;
use crate::ui::station_directory::StationDirectoryState;
use crate::ui::statusbar::NewsHistoryState;
use crate::ui::story_window::StoryWindowState;
use crate::ui::subsidy_list::SubsidyListState;
use crate::ui::tile_inspector_window::TileInspectorWindowState;
use crate::ui::timetable_window::TimetableWindowState;
use crate::ui::toolbar::{
    BridgeBuildState, BuildMenuAction, DepotPanelState, OrderEditState, PendingBridge,
    StationCargoPanelState, StationCatalogKind, StationCatalogPickerState, ToolbarGroup,
    ToolbarState, UiToolState,
};
use crate::ui::town_authority_window::TownAuthorityWindowState;
use crate::ui::town_directory::TownDirectoryState;
use crate::ui::town_window::TownWindowState;
use crate::ui::ui5_blocked_stubs::LinkGraphWindowState;
use crate::ui::vehicle_chain::{MAX_VEHICLE_CHAIN_SLOTS, VehicleChainRegistry, VehicleChainSlot};
use crate::ui::vehicle_details_window::VehicleDetailsWindowState;
use crate::ui::vehicle_list::VehicleListState;
use crate::ui::vehicle_window::VehicleWindowState;

const OPEN_FRAME: u32 = 30;
/// Evita que `RenderRefresh` ordene el mapa con la pose panorámica inicial.
const MAP_SHOT_CAMERA_FRAME: u32 = 1;
const SHOT_FRAME: u32 = 60;
const EXIT_FRAME: u32 = 120;
/// Geometría lógica certificada para la evidencia visual V1 de Órdenes (#590).
///
/// Es deliberadamente independiente de la cascada de autoposicionamiento:
/// esta última depende del orden en que Bevy materializa ventanas ocultas y
/// haría que dos ejecuciones idénticas no fueran comparables píxel a píxel.
const ORDERS_V1_SHOT_SIZE: Vec2 = Vec2::new(384.0, 310.0);
const ORDERS_V1_SHOT_MARGIN: f32 = 8.0;
const ORDERS_V1_SHOT_TOP: f32 = 80.0;
const ORDERS_V1_SHOT_STATUSBAR_AVOID: f32 = 28.0;
/// Un `.sav` grande puede necesitar varios frames para materializar todos los
/// chunks visibles tras mover la cámara. La captura de mapa espera más que la
/// de ventanas y se puede extender sin recompilar.
const MAP_SHOT_DEFAULT_SETTLE_FRAMES: u32 = 150;
const MAP_SHOT_MIN_SETTLE_FRAMES: u32 = OPEN_FRAME + 10;
const MAP_SHOT_MAX_SETTLE_FRAMES: u32 = 900;
const MAP_SHOT_EXIT_GRACE_FRAMES: u32 = 30;

/// Contador compartido entre la preparación del mapa y la toma del raster.
/// Separarlos permite fijar cursor/herramienta antes de UI y capturar después
/// del último ocultamiento de UI, sin introducir un ciclo de schedules.
#[derive(Resource, Default)]
struct MapShotProgress {
    frame: u32,
}

/// Guarda las preferencias reales mientras una captura limpia usa un perfil
/// visual fijo. El proceso de captura no debe convertir sus valores efímeros
/// en una preferencia del usuario.
#[derive(Resource, Default)]
struct MapShotPreferenceGuard {
    original: Option<ClientPreferences>,
}

impl MapShotPreferenceGuard {
    fn apply_clean_profile(&mut self, prefs: &mut ClientPreferences) -> bool {
        if self.original.is_some() {
            return false;
        }
        self.original = Some(prefs.clone());
        normalize_clean_map_shot_preferences(prefs);
        true
    }

    fn restore(&mut self, prefs: &mut ClientPreferences) -> bool {
        let Some(original) = self.original.take() else {
            return false;
        };
        *prefs = original;
        true
    }
}

/// Perfil reproducible para el raster estático. Se parece a un arranque
/// limpio de OpenTTD, salvo que las etiquetas y el humo se excluyen de forma
/// deliberada porque la captura CLEAN compara sólo mundo estático.
fn normalize_clean_map_shot_preferences(prefs: &mut ClientPreferences) {
    prefs.show_debug_gizmos = false;
    prefs.show_diagnostics_overlay = false;
    prefs.show_link_graph_overlay = false;
    // `gui.show_track_reservation` arranca en true en OpenTTD; conservarlo
    // evita que una preferencia local cambie los overlays PBS del oráculo.
    prefs.show_pbs_reservations = true;
    prefs.show_town_labels = false;
    prefs.show_station_labels = false;
    prefs.smoke_amount = 0;
    prefs.full_detail = true;
    // `PrepareCleanWorldScreenshot` limpia `DO_FULL_ANIMATION` antes de
    // renderizar. El perfil debe reflejarlo aunque el usuario tuviera la
    // animación completa activa en su configuración.
    prefs.full_animation = false;
    // El pase de zoom vuelve a mostrar los letreros ya instanciados.
    // Excluirlos desde la creación, igual que los nombres de estación.
    let signs = crate::sprites::TransparencyOption::Signs.bit();
    prefs.transparency_opt = signs;
    prefs.invisibility_opt = signs;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TownAuthorityShotState {
    Normal,
    NoFunds,
    Unavailable,
}

fn town_authority_shot_state() -> TownAuthorityShotState {
    parse_town_authority_shot_state(
        std::env::var("OPENTTDRS_TOWN_AUTHORITY_SHOT_STATE")
            .ok()
            .as_deref(),
    )
}

fn parse_town_authority_shot_state(raw: Option<&str>) -> TownAuthorityShotState {
    match raw {
        Some("no-funds") => TownAuthorityShotState::NoFunds,
        Some("unavailable") => TownAuthorityShotState::Unavailable,
        _ => TownAuthorityShotState::Normal,
    }
}

/// Inventario de `FloatingWindowId` que `windows_shot` intenta abrir.
/// Debe coincidir con [`FloatingWindowId::ALL`] (test de cobertura).
#[allow(dead_code)] // consumido en tests de inventario
#[must_use]
pub(crate) fn windows_shot_covered_ids() -> &'static [FloatingWindowId] {
    FloatingWindowId::ALL
}

/// Estado de la ruta equivalente en OpenTTD 15.3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WindowParityKind {
    /// Ventana directamente comparable con una clase upstream.
    Upstream,
    /// UI propia del port: se inventaría, pero no se fuerza una falsa equivalencia.
    Extension,
}

/// Entrada del inventario verificable de ventanas (#240).
#[derive(Clone, Copy, Debug)]
pub(crate) struct WindowParityEntry {
    pub(crate) id: FloatingWindowId,
    pub(crate) family: &'static str,
    pub(crate) upstream_source: &'static str,
    pub(crate) upstream_window: &'static str,
    pub(crate) parent: Option<FloatingWindowId>,
    pub(crate) kind: WindowParityKind,
}

macro_rules! upstream_window {
    ($id:ident, $family:literal, $source:literal, $window:literal) => {
        WindowParityEntry {
            id: FloatingWindowId::$id,
            family: $family,
            upstream_source: $source,
            upstream_window: $window,
            parent: None,
            kind: WindowParityKind::Upstream,
        }
    };
    ($id:ident, $family:literal, $source:literal, $window:literal, $parent:ident) => {
        WindowParityEntry {
            id: FloatingWindowId::$id,
            family: $family,
            upstream_source: $source,
            upstream_window: $window,
            parent: Some(FloatingWindowId::$parent),
            kind: WindowParityKind::Upstream,
        }
    };
}

macro_rules! extension_window {
    ($id:ident, $family:literal) => {
        WindowParityEntry {
            id: FloatingWindowId::$id,
            family: $family,
            upstream_source: "",
            upstream_window: "",
            parent: None,
            kind: WindowParityKind::Extension,
        }
    };
}

/// Matriz OpenTTD 15.3 commit `14ec60f`: cada ventana del port aparece una vez.
pub(crate) const WINDOW_PARITY_MATRIX: &[WindowParityEntry] = &[
    upstream_window!(Town, "world", "town_gui.cpp", "WC_TOWN_VIEW"),
    upstream_window!(
        TownAuthority,
        "world",
        "town_gui.cpp",
        "WC_TOWN_AUTHORITY",
        Town
    ),
    upstream_window!(TownDirectory, "world", "town_gui.cpp", "WC_TOWN_DIRECTORY"),
    upstream_window!(
        IndustryDirectory,
        "world",
        "industry_gui.cpp",
        "WC_INDUSTRY_DIRECTORY"
    ),
    upstream_window!(Industry, "world", "industry_gui.cpp", "WC_INDUSTRY_VIEW"),
    upstream_window!(
        IndustryProduction,
        "world",
        "graph_gui.cpp",
        "WC_INDUSTRY_PRODUCTION",
        Industry
    ),
    upstream_window!(
        StationDirectory,
        "world",
        "station_gui.cpp",
        "WC_STATION_LIST"
    ),
    upstream_window!(Station, "world", "station_gui.cpp", "WC_STATION_VIEW"),
    upstream_window!(
        VehicleList,
        "vehicles",
        "vehicle_gui.cpp",
        "WC_TRAINS_LIST/WC_ROADVEH_LIST/WC_SHIPS_LIST/WC_AIRCRAFT_LIST"
    ),
    upstream_window!(
        SubsidyList,
        "economy",
        "subsidy_gui.cpp",
        "WC_SUBSIDIES_LIST"
    ),
    upstream_window!(Depot, "vehicles", "depot_gui.cpp", "WC_VEHICLE_DEPOT"),
    upstream_window!(
        BuyVehicle,
        "vehicles",
        "build_vehicle_gui.cpp",
        "WC_BUILD_VEHICLE",
        Depot
    ),
    upstream_window!(Vehicle, "vehicles", "vehicle_gui.cpp", "WC_VEHICLE_VIEW"),
    upstream_window!(
        VehicleDetails,
        "vehicles",
        "vehicle_gui.cpp",
        "WC_VEHICLE_DETAILS",
        Vehicle
    ),
    upstream_window!(
        RailStationPicker,
        "construction",
        "rail_gui.cpp",
        "WC_BUILD_STATION"
    ),
    upstream_window!(
        AirportPicker,
        "construction",
        "airport_gui.cpp",
        "WC_BUILD_STATION"
    ),
    upstream_window!(
        RoadStopPicker,
        "construction",
        "road_gui.cpp",
        "WC_BUILD_STATION"
    ),
    upstream_window!(
        ObjectPicker,
        "construction",
        "object_gui.cpp",
        "WC_BUILD_OBJECT"
    ),
    upstream_window!(
        BridgePicker,
        "construction",
        "bridge_gui.cpp",
        "WC_BUILD_BRIDGE"
    ),
    upstream_window!(DockPicker, "construction", "dock_gui.cpp", "WC_BUILD_DOCK"),
    upstream_window!(BuoyPicker, "construction", "dock_gui.cpp", "WC_BUILD_BUOY"),
    extension_window!(RailWaypointPicker, "construction"),
    extension_window!(RoadWaypointPicker, "construction"),
    extension_window!(TreePicker, "editor"),
    extension_window!(TerraformPicker, "editor"),
    extension_window!(SignPicker, "world"),
    extension_window!(DepotBuildPicker, "construction"),
    upstream_window!(
        DestinationPicker,
        "vehicles",
        "station_gui.cpp",
        "WC_SELECT_STATION",
        Orders
    ),
    upstream_window!(NewsHistory, "reports", "news_gui.cpp", "WC_MESSAGE_HISTORY"),
    upstream_window!(Finances, "economy", "company_gui.cpp", "WC_FINANCES"),
    upstream_window!(CompanyView, "economy", "company_gui.cpp", "WC_COMPANY"),
    upstream_window!(
        NewsSettings,
        "reports",
        "settings_gui.cpp",
        "WC_GAME_OPTIONS"
    ),
    upstream_window!(
        PathfindingSettings,
        "settings",
        "settings_gui.cpp",
        "WC_GAME_OPTIONS"
    ),
    upstream_window!(
        CargoDistSettings,
        "settings",
        "settings_gui.cpp",
        "WC_GAME_OPTIONS"
    ),
    upstream_window!(AiSettings, "settings", "ai/ai_gui.cpp", "WC_GAME_OPTIONS"),
    upstream_window!(
        NewGrf,
        "settings",
        "newgrf_gui.cpp",
        "WC_GAME_OPTIONS/GS_NEWGRF"
    ),
    upstream_window!(SoundMusic, "settings", "music_gui.cpp", "WC_MUSIC_WINDOW"),
    upstream_window!(
        Timetable,
        "vehicles",
        "timetable_gui.cpp",
        "WC_VEHICLE_TIMETABLE",
        Vehicle
    ),
    upstream_window!(
        Orders,
        "vehicles",
        "order_gui.cpp",
        "WC_VEHICLE_ORDERS",
        Vehicle
    ),
    upstream_window!(
        Refit,
        "vehicles",
        "vehicle_gui.cpp",
        "WC_VEHICLE_REFIT",
        Vehicle
    ),
    upstream_window!(
        SharedOrders,
        "vehicles",
        "vehicle_gui.cpp",
        "WC_VEHICLE_LIST"
    ),
    upstream_window!(
        Autoreplace,
        "vehicles",
        "autoreplace_gui.cpp",
        "WC_REPLACE_VEHICLE"
    ),
    upstream_window!(GraphIncome, "economy", "graph_gui.cpp", "WC_INCOME_GRAPH"),
    upstream_window!(
        GraphOperatingProfit,
        "economy",
        "graph_gui.cpp",
        "WC_OPERATING_PROFIT_GRAPH"
    ),
    upstream_window!(
        GraphCompanyValue,
        "economy",
        "graph_gui.cpp",
        "WC_COMPANY_VALUE"
    ),
    upstream_window!(
        CargoPaymentRates,
        "economy",
        "graph_gui.cpp",
        "WC_PAYMENT_RATES"
    ),
    upstream_window!(
        DisplayOptions,
        "settings",
        "settings_gui.cpp",
        "WC_GAME_OPTIONS"
    ),
    upstream_window!(
        ExtraViewport,
        "world",
        "viewport_gui.cpp",
        "WC_EXTRA_VIEW_PORT"
    ),
    upstream_window!(SignList, "world", "signs_gui.cpp", "WC_SIGN_LIST"),
    upstream_window!(
        LinkGraphLegend,
        "world",
        "linkgraph/linkgraph_gui.cpp",
        "WC_LINKGRAPH_LEGEND"
    ),
    upstream_window!(
        SignalPicker,
        "construction",
        "rail_gui.cpp",
        "WC_BUILD_SIGNAL"
    ),
    upstream_window!(Help, "settings", "help_gui.cpp", "WC_HELPWIN"),
    extension_window!(DevConsole, "debug"),
    upstream_window!(TileInspector, "debug", "misc_gui.cpp", "WC_LAND_INFO"),
    upstream_window!(CheatWindow, "settings", "cheat_gui.cpp", "WC_CHEATS"),
    upstream_window!(
        GenLand,
        "editor",
        "genworld_gui.cpp",
        "WC_GENERATE_LANDSCAPE"
    ),
    upstream_window!(Goals, "gamescript", "goal_gui.cpp", "WC_GOALS_LIST"),
    upstream_window!(Story, "gamescript", "story_gui.cpp", "WC_STORY_BOOK"),
    upstream_window!(League, "gamescript", "league_gui.cpp", "WC_LEAGUE"),
    upstream_window!(
        QueryString,
        "dialogs",
        "querystring_gui.cpp",
        "WC_QUERY_STRING"
    ),
    upstream_window!(ErrorDialog, "dialogs", "error_gui.cpp", "WC_ERRMSG"),
    upstream_window!(OnScreenKeyboard, "dialogs", "osk_gui.cpp", "WC_OSK"),
];

/// Path relativo al crate client (`src/`) de la implementación Rust (#240).
#[must_use]
pub(crate) const fn window_rust_impl(id: FloatingWindowId) -> &'static str {
    match id {
        FloatingWindowId::Town => "ui/town_window.rs",
        FloatingWindowId::TownAuthority => "ui/town_authority_window.rs",
        FloatingWindowId::TownDirectory => "ui/town_directory.rs",
        FloatingWindowId::IndustryDirectory => "ui/industry_directory.rs",
        FloatingWindowId::Industry => "ui/industry_panel/mod.rs",
        FloatingWindowId::IndustryProduction => "ui/industry_production_window.rs",
        FloatingWindowId::StationDirectory => "ui/station_directory.rs",
        FloatingWindowId::Station => "ui/toolbar/station_panel.rs",
        FloatingWindowId::VehicleList => "ui/vehicle_list.rs",
        FloatingWindowId::SubsidyList => "ui/subsidy_list.rs",
        FloatingWindowId::Depot => "ui/toolbar/mod.rs",
        FloatingWindowId::BuyVehicle => "ui/buy_window.rs",
        FloatingWindowId::Vehicle => "ui/vehicle_window/mod.rs",
        FloatingWindowId::VehicleDetails => "ui/vehicle_details_window/mod.rs",
        FloatingWindowId::RailStationPicker => "ui/toolbar/rail_station_window.rs",
        FloatingWindowId::AirportPicker => "ui/toolbar/airport_picker_window.rs",
        FloatingWindowId::RoadStopPicker => "ui/toolbar/road_stop_picker_window.rs",
        FloatingWindowId::ObjectPicker => "ui/toolbar/object_picker_window.rs",
        FloatingWindowId::BridgePicker => "ui/toolbar/bridge_window.rs",
        FloatingWindowId::DockPicker => "ui/toolbar/construction_picker_windows.rs",
        FloatingWindowId::BuoyPicker => "ui/toolbar/construction_picker_windows.rs",
        FloatingWindowId::RailWaypointPicker => "ui/toolbar/construction_picker_windows.rs",
        FloatingWindowId::RoadWaypointPicker => "ui/toolbar/construction_picker_windows.rs",
        FloatingWindowId::TreePicker => "ui/toolbar/construction_picker_windows.rs",
        FloatingWindowId::TerraformPicker => "ui/toolbar/construction_picker_windows.rs",
        FloatingWindowId::SignPicker => "ui/toolbar/construction_picker_windows.rs",
        FloatingWindowId::DepotBuildPicker => "ui/toolbar/construction_picker_windows.rs",
        FloatingWindowId::DestinationPicker => "ui/destination_window.rs",
        FloatingWindowId::NewsHistory => "ui/statusbar/history.rs",
        FloatingWindowId::Finances => "ui/finances_window.rs",
        FloatingWindowId::CompanyView => "ui/company_view_window.rs",
        FloatingWindowId::NewsSettings => "ui/news_settings_window.rs",
        FloatingWindowId::PathfindingSettings => "ui/pathfinding_settings_window.rs",
        FloatingWindowId::CargoDistSettings => "ui/cargo_dist_settings_window.rs",
        FloatingWindowId::AiSettings => "ui/ai_settings_window.rs",
        FloatingWindowId::NewGrf => "ui/newgrf_window.rs",
        FloatingWindowId::SoundMusic => "ui/audio_settings_window.rs",
        FloatingWindowId::Timetable => "ui/timetable_window.rs",
        FloatingWindowId::Orders => "ui/toolbar/mod.rs",
        FloatingWindowId::Refit => "ui/refit_window.rs",
        FloatingWindowId::SharedOrders => "ui/shared_orders_window.rs",
        FloatingWindowId::Autoreplace => "ui/autoreplace_window.rs",
        FloatingWindowId::GraphIncome => "ui/graph_window.rs",
        FloatingWindowId::GraphOperatingProfit => "ui/graph_window.rs",
        FloatingWindowId::GraphCompanyValue => "ui/graph_window.rs",
        FloatingWindowId::CargoPaymentRates => "ui/cargo_payment_window.rs",
        FloatingWindowId::DisplayOptions => "ui/display_options_window.rs",
        FloatingWindowId::ExtraViewport => "ui/extra_viewport_window.rs",
        FloatingWindowId::SignList => "ui/sign_list_window.rs",
        FloatingWindowId::LinkGraphLegend => "ui/ui5_blocked_stubs.rs",
        FloatingWindowId::SignalPicker => "ui/toolbar/signal_picker_window.rs",
        FloatingWindowId::Help => "ui/help_window.rs",
        FloatingWindowId::DevConsole => "ui/dev_console.rs",
        FloatingWindowId::TileInspector => "ui/tile_inspector_window.rs",
        FloatingWindowId::CheatWindow => "ui/cheat_window.rs",
        FloatingWindowId::GenLand => "ui/genland_window.rs",
        FloatingWindowId::Goals => "ui/goal_list_window.rs",
        FloatingWindowId::Story => "ui/story_window.rs",
        FloatingWindowId::League => "ui/league_window.rs",
        FloatingWindowId::QueryString => "ui/dialog_windows.rs",
        FloatingWindowId::ErrorDialog => "ui/dialog_windows.rs",
        FloatingWindowId::OnScreenKeyboard => "ui/dialog_windows.rs",
    }
}

/// Stem de captura esperada: `window_<storage_key>_1x.png` (#240).
#[must_use]
pub(crate) fn window_capture_stem(id: FloatingWindowId) -> String {
    format!("window_{}_1x", id.storage_key())
}

/// Ruta versionada de una captura para resolución y escala concretas (#284).
#[must_use]
pub(crate) fn window_capture_path(
    id: FloatingWindowId,
    width: u16,
    height: u16,
    ui_scale: u8,
) -> String {
    format!(
        "docs/parity/screenshots/{width}x{height}/window_{}_{}x.png",
        id.storage_key(),
        ui_scale
    )
}

#[must_use]
fn window_visual_states(id: FloatingWindowId) -> &'static [&'static str] {
    if DIALOGS_FAMILY_WINDOW_IDS.contains(&id) {
        &["normal", "pressed", "disabled", "modal"]
    } else {
        &[
            "normal", "pressed", "disabled", "shaded", "sticky", "resized",
        ]
    }
}

/// Gap conocido: categoría → issue GitHub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WindowKnownGap {
    pub(crate) category: &'static str,
    pub(crate) issue: u16,
}

/// Gaps documentados mientras faltan capturas/oráculo pixel.
///
/// - `geometry→#243` sólo sin fila en [`WINDOW_REFERENCE_GEOMETRY`].
/// - `lifecycle→#242` no aplica a la familia vehículo (pools #244), a la
///   familia construction de pickers existentes (#246), a la familia world
///   inventariada (#245), a la familia economy/reports (#247), ni a la familia
///   dialogs/settings (#248); sí al resto de clases aún singleton.
#[must_use]
pub(crate) fn window_known_gaps(id: FloatingWindowId) -> &'static [WindowKnownGap] {
    const VISUAL_REGRESSION_CAPTURE: &[WindowKnownGap] = &[WindowKnownGap {
        category: "capture",
        issue: 297,
    }];
    const CONSTRUCTION_VISUAL_REGRESSION_CAPTURE: &[WindowKnownGap] = &[WindowKnownGap {
        category: "capture",
        issue: 299,
    }];
    const ECONOMY_VISUAL_REGRESSION_CAPTURE: &[WindowKnownGap] = &[WindowKnownGap {
        category: "capture",
        issue: 300,
    }];
    const SETTINGS_DIALOGS_VISUAL_REGRESSION_CAPTURE: &[WindowKnownGap] = &[WindowKnownGap {
        category: "capture",
        issue: 301,
    }];
    const WORLD_VEHICLES_VISUAL_REGRESSION_CAPTURE: &[WindowKnownGap] = &[WindowKnownGap {
        category: "capture",
        issue: 302,
    }];
    const CAPTURE_ONLY: &[WindowKnownGap] = &[WindowKnownGap {
        category: "capture",
        issue: 240,
    }];
    const WITH_GEOMETRY: &[WindowKnownGap] = &[
        WindowKnownGap {
            category: "capture",
            issue: 240,
        },
        WindowKnownGap {
            category: "lifecycle",
            issue: 242,
        },
    ];
    const WITHOUT_GEOMETRY: &[WindowKnownGap] = &[
        WindowKnownGap {
            category: "capture",
            issue: 240,
        },
        WindowKnownGap {
            category: "lifecycle",
            issue: 242,
        },
        WindowKnownGap {
            category: "geometry",
            issue: 243,
        },
    ];
    if VISUAL_REGRESSION_WINDOW_IDS.contains(&id) {
        return VISUAL_REGRESSION_CAPTURE;
    }
    if CONSTRUCTION_VISUAL_REGRESSION_WINDOW_IDS.contains(&id) {
        return CONSTRUCTION_VISUAL_REGRESSION_CAPTURE;
    }
    if ECONOMY_VISUAL_REGRESSION_WINDOW_IDS.contains(&id) {
        return ECONOMY_VISUAL_REGRESSION_CAPTURE;
    }
    if SETTINGS_DIALOGS_VISUAL_REGRESSION_WINDOW_IDS.contains(&id) {
        return SETTINGS_DIALOGS_VISUAL_REGRESSION_CAPTURE;
    }
    if WORLD_VEHICLES_VISUAL_REGRESSION_WINDOW_IDS.contains(&id) {
        return WORLD_VEHICLES_VISUAL_REGRESSION_CAPTURE;
    }
    if VEHICLE_FAMILY_WINDOW_IDS.contains(&id)
        || CONSTRUCTION_FAMILY_WINDOW_IDS.contains(&id)
        || WORLD_FAMILY_WINDOW_IDS.contains(&id)
        || ECONOMY_FAMILY_WINDOW_IDS.contains(&id)
        || SETTINGS_FAMILY_WINDOW_IDS.contains(&id)
        || DIALOGS_FAMILY_WINDOW_IDS.contains(&id)
    {
        return CAPTURE_ONLY;
    }
    if reference_geometry_primary(id).is_some() {
        WITH_GEOMETRY
    } else {
        WITHOUT_GEOMETRY
    }
}

/// Hijos directos según [`WINDOW_PARITY_MATRIX`] (ownership padre/hija, #242).
#[must_use]
pub(crate) fn window_child_ids(parent: FloatingWindowId) -> Vec<FloatingWindowId> {
    WINDOW_PARITY_MATRIX
        .iter()
        .filter(|entry| entry.parent == Some(parent))
        .map(|entry| entry.id)
        .collect()
}

/// Descendientes (BFS) para cierre en cascada singleton (#242 foundation).
#[must_use]
pub(crate) fn window_descendant_ids(root: FloatingWindowId) -> Vec<FloatingWindowId> {
    let mut out = Vec::new();
    let mut stack = window_child_ids(root);
    while let Some(id) = stack.pop() {
        if out.contains(&id) {
            continue;
        }
        out.push(id);
        stack.extend(window_child_ids(id));
    }
    out
}

/// ¿La captura 1280×720 1× está pendiente? Ausencia → issue, no silencio.
///
/// La primera familia del gate de píxel se sigue en #297, los pickers de
/// construcción de la segunda en #299, economy/reports de la tercera en #300
/// y settings/dialogs de la cuarta en #301. Mundo y vehículos residuales se
/// cubren en la quinta fase (#302). El resto conserva la deuda de inventario
/// de #240 hasta que entre al mismo pipeline.
#[must_use]
pub(crate) fn capture_is_pending(id: FloatingWindowId) -> Option<u16> {
    match id {
        id if VISUAL_REGRESSION_WINDOW_IDS.contains(&id) => Some(297),
        id if CONSTRUCTION_VISUAL_REGRESSION_WINDOW_IDS.contains(&id) => Some(299),
        id if ECONOMY_VISUAL_REGRESSION_WINDOW_IDS.contains(&id) => Some(300),
        id if SETTINGS_DIALOGS_VISUAL_REGRESSION_WINDOW_IDS.contains(&id) => Some(301),
        id if WORLD_VEHICLES_VISUAL_REGRESSION_WINDOW_IDS.contains(&id) => Some(302),
        _ => Some(240),
    }
}

/// Política inicial declarada por `WindowDesc` en OpenTTD 15.3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ReferencePlacement {
    Auto,
    Center,
}

/// Geometría explícita del descriptor upstream. Un eje `None` significa que
/// 15.3 lo calcula desde el árbol de widgets (`0` o constante dinámica).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ReferenceGeometry {
    pub(crate) id: FloatingWindowId,
    pub(crate) variant: &'static str,
    pub(crate) placement: ReferencePlacement,
    pub(crate) width: Option<u16>,
    pub(crate) height: Option<u16>,
    /// Mínimo de resize; por defecto el tamaño inicial si está definido (#243).
    pub(crate) min_width: Option<u16>,
    pub(crate) min_height: Option<u16>,
    /// Paso de resize `(dx, dy)` en px; `None` → 1×1.
    pub(crate) resize_step: Option<(u16, u16)>,
}

macro_rules! reference_geometry {
    ($id:ident, $variant:literal, $placement:ident, $width:expr, $height:expr) => {
        ReferenceGeometry {
            id: FloatingWindowId::$id,
            variant: $variant,
            placement: ReferencePlacement::$placement,
            width: $width,
            height: $height,
            min_width: $width,
            min_height: $height,
            resize_step: Some((1, 1)),
        }
    };
}

/// Variante de geometría según tipo de vehículo (#244).
#[must_use]
#[allow(dead_code)] // consumido en tests de geometría por kind
pub(crate) fn reference_geometry_for_vehicle_kind(
    id: FloatingWindowId,
    kind: openttdrs_core::VehicleKind,
) -> Option<&'static ReferenceGeometry> {
    let prefer = match kind {
        openttdrs_core::VehicleKind::Train => "train",
        _ => "road/ship/aircraft",
    };
    WINDOW_REFERENCE_GEOMETRY
        .iter()
        .find(|geometry| geometry.id == id && geometry.variant == prefer)
        .or_else(|| reference_geometry_primary(id))
}

/// Inventario de la familia vehículo cubierta por #244.
pub(crate) const VEHICLE_FAMILY_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::VehicleList,
    FloatingWindowId::Depot,
    FloatingWindowId::BuyVehicle,
    FloatingWindowId::Vehicle,
    FloatingWindowId::VehicleDetails,
    FloatingWindowId::Orders,
    FloatingWindowId::Timetable,
    FloatingWindowId::Refit,
    FloatingWindowId::SharedOrders,
    FloatingWindowId::Autoreplace,
    FloatingWindowId::DestinationPicker,
];

/// Primera familia con referencia OpenTTD, candidato, diff y sidecar (#297).
///
/// El harness upstream abre exactamente estas seis ventanas sobre el fixture
/// rico. Las demás entradas de la matriz continúan como backlog de #240 hasta
/// que se añadan en fases posteriores.
pub(crate) const VISUAL_REGRESSION_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::Vehicle,
    FloatingWindowId::Orders,
    FloatingWindowId::Timetable,
    FloatingWindowId::Depot,
    FloatingWindowId::Town,
    FloatingWindowId::Industry,
];

/// Segunda familia con oráculo visual: los pickers de construcción (#299).
///
/// El driver OpenTTD abre cada destino por el mismo toolbar o selector que usa
/// el juego. Así el artefacto no depende de una captura manual ni de una
/// configuración persistida en el perfil local.
pub(crate) const CONSTRUCTION_VISUAL_REGRESSION_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::RailStationPicker,
    FloatingWindowId::AirportPicker,
    FloatingWindowId::RoadStopPicker,
    FloatingWindowId::ObjectPicker,
    FloatingWindowId::BridgePicker,
    FloatingWindowId::DockPicker,
    FloatingWindowId::BuoyPicker,
    FloatingWindowId::RailWaypointPicker,
    FloatingWindowId::RoadWaypointPicker,
    FloatingWindowId::TreePicker,
    FloatingWindowId::TerraformPicker,
    FloatingWindowId::SignPicker,
    FloatingWindowId::DepotBuildPicker,
    FloatingWindowId::SignalPicker,
];

/// Tercera familia con oráculo visual: economy/reports (#300).
///
/// Las nueve pantallas económicas tienen una ruta directa de OpenTTD 15.3. La
/// configuración de noticias se abre mediante Game Options, que es su
/// superficie equivalente en 15.3 y no una inexistente `WC_MESSAGE_OPTIONS`.
pub(crate) const ECONOMY_VISUAL_REGRESSION_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::Finances,
    FloatingWindowId::CompanyView,
    FloatingWindowId::GraphIncome,
    FloatingWindowId::GraphOperatingProfit,
    FloatingWindowId::GraphCompanyValue,
    FloatingWindowId::CargoPaymentRates,
    FloatingWindowId::SubsidyList,
    FloatingWindowId::League,
    FloatingWindowId::NewsHistory,
    FloatingWindowId::NewsSettings,
];

/// Cuarta familia con oráculo visual: settings y diálogos modales (#301).
///
/// `PathfindingSettings`, `CargoDistSettings` y `DisplayOptions` se comparan
/// contra la pestaña Advanced de Game Options: OpenTTD 15.3 concentra allí esas
/// preferencias mientras el port las expone como superficies independientes.
/// Los dos diálogos de texto usan el filtro de esa ventana como dueño temporal;
/// así QueryString y OSK se crean por las APIs upstream reales.
pub(crate) const SETTINGS_DIALOGS_VISUAL_REGRESSION_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::NewGrf,
    FloatingWindowId::SoundMusic,
    FloatingWindowId::DisplayOptions,
    FloatingWindowId::PathfindingSettings,
    FloatingWindowId::CargoDistSettings,
    FloatingWindowId::AiSettings,
    FloatingWindowId::Help,
    FloatingWindowId::CheatWindow,
    FloatingWindowId::QueryString,
    FloatingWindowId::ErrorDialog,
    FloatingWindowId::OnScreenKeyboard,
];

/// Quinta familia con oráculo visual: superficies residuales de mundo y vehículos (#302).
///
/// Las rutas de referencia abren las ventanas a través de los menús/APIs de
/// OpenTTD 15.3; cuando una clase hija es privada, el driver acciona el widget
/// público de su dueño real (Town Authority, detalles y refit de vehículo).
pub(crate) const WORLD_VEHICLES_VISUAL_REGRESSION_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::TownAuthority,
    FloatingWindowId::TownDirectory,
    FloatingWindowId::IndustryDirectory,
    FloatingWindowId::IndustryProduction,
    FloatingWindowId::StationDirectory,
    FloatingWindowId::Station,
    FloatingWindowId::VehicleList,
    FloatingWindowId::BuyVehicle,
    FloatingWindowId::VehicleDetails,
    FloatingWindowId::DestinationPicker,
    FloatingWindowId::Refit,
    FloatingWindowId::SharedOrders,
    FloatingWindowId::Autoreplace,
    FloatingWindowId::ExtraViewport,
    FloatingWindowId::SignList,
    FloatingWindowId::LinkGraphLegend,
];

/// Inventario de pickers construction cubiertos por #246 y #270 (#270 greenfield).
pub(crate) const CONSTRUCTION_FAMILY_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::RailStationPicker,
    FloatingWindowId::AirportPicker,
    FloatingWindowId::RoadStopPicker,
    FloatingWindowId::ObjectPicker,
    FloatingWindowId::BridgePicker,
    FloatingWindowId::DockPicker,
    FloatingWindowId::BuoyPicker,
    FloatingWindowId::RailWaypointPicker,
    FloatingWindowId::RoadWaypointPicker,
    FloatingWindowId::TreePicker,
    FloatingWindowId::TerraformPicker,
    FloatingWindowId::SignPicker,
    FloatingWindowId::DepotBuildPicker,
    FloatingWindowId::SignalPicker,
];

/// Inventario world (Town/Industry/Station + hijas + directorios) cubierto por #245/#269.
///
/// Residual: capturas PNG (#240); dual-entity Station (pool stub hoy); chrome
/// Station fino (#240); Authority acciones 15.3 completas; plot Production.
pub(crate) const WORLD_FAMILY_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::Town,
    FloatingWindowId::TownAuthority,
    FloatingWindowId::TownDirectory,
    FloatingWindowId::Industry,
    FloatingWindowId::IndustryProduction,
    FloatingWindowId::IndustryDirectory,
    FloatingWindowId::StationDirectory,
    FloatingWindowId::Station,
];

/// Inventario economy/reports cubiertos por #247/#271.
///
/// Residual: Livery / ManagerFace / Infrastructure detallado; polish plot;
/// PerformanceHistory como clase propia; capturas PNG (#240).
pub(crate) const ECONOMY_FAMILY_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::Finances,
    FloatingWindowId::CompanyView,
    FloatingWindowId::GraphIncome,
    FloatingWindowId::GraphOperatingProfit,
    FloatingWindowId::GraphCompanyValue,
    FloatingWindowId::CargoPaymentRates,
    FloatingWindowId::SubsidyList,
    FloatingWindowId::League,
    FloatingWindowId::NewsHistory,
    FloatingWindowId::NewsSettings,
];

/// Inventario settings/dialogs existentes cubiertos por #248 slice 1.
///
/// `DevConsole` / `TileInspector` quedan en familia matriz `"debug"` (fuera de
/// este slice). Follow-up: pila modal/parent ownership, OSK, Enter/Escape
/// pixel-perfect; capturas PNG.
pub(crate) const SETTINGS_FAMILY_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::NewGrf,
    FloatingWindowId::SoundMusic,
    FloatingWindowId::DisplayOptions,
    FloatingWindowId::PathfindingSettings,
    FloatingWindowId::CargoDistSettings,
    FloatingWindowId::AiSettings,
    FloatingWindowId::Help,
    FloatingWindowId::CheatWindow,
];

/// Inventario diálogos modales (#272): QueryString / Error / OSK.
///
/// Snapshots residual → #240. Pila modal / Enter / Escape en `modal_stack.rs`.
pub(crate) const DIALOGS_FAMILY_WINDOW_IDS: &[FloatingWindowId] = &[
    FloatingWindowId::QueryString,
    FloatingWindowId::ErrorDialog,
    FloatingWindowId::OnScreenKeyboard,
];

/// Variante preferida al spawnear (singleton): `default`/`game`/`owned`/`settings`…
#[must_use]
pub(crate) fn reference_geometry_primary(
    id: FloatingWindowId,
) -> Option<&'static ReferenceGeometry> {
    let matches: Vec<_> = WINDOW_REFERENCE_GEOMETRY
        .iter()
        .filter(|geometry| geometry.id == id)
        .collect();
    if matches.is_empty() {
        return None;
    }
    for preferred in [
        "default", "game", "owned", "settings", "main", "config", "train",
    ] {
        if let Some(geometry) = matches
            .iter()
            .find(|geometry| geometry.variant == preferred)
        {
            return Some(*geometry);
        }
    }
    Some(matches[0])
}

/// Tamaños iniciales que 15.3 expresa directamente en sus `WindowDesc`.
/// Las variantes comparten class; `WindowKey.instance` sigue en 0 hasta #242.
pub(crate) const WINDOW_REFERENCE_GEOMETRY: &[ReferenceGeometry] = &[
    reference_geometry!(Town, "game", Auto, Some(260), None),
    reference_geometry!(TownAuthority, "default", Auto, Some(300), None),
    reference_geometry!(TownDirectory, "default", Auto, Some(208), Some(202)),
    // La preview fija mide 320 px y los detalles crecen con la industria:
    // fijar 260×120 hacía desbordar el contenido fuera del chrome.
    reference_geometry!(Industry, "default", Auto, Some(340), None),
    reference_geometry!(IndustryProduction, "default", Auto, Some(300), Some(215)),
    reference_geometry!(IndustryDirectory, "default", Auto, Some(428), Some(190)),
    reference_geometry!(StationDirectory, "default", Auto, Some(358), Some(162)),
    reference_geometry!(Station, "default", Auto, Some(249), Some(117)),
    reference_geometry!(VehicleList, "train", Auto, Some(325), Some(246)),
    reference_geometry!(
        VehicleList,
        "road/ship/aircraft",
        Auto,
        Some(260),
        Some(246)
    ),
    reference_geometry!(Vehicle, "train", Auto, Some(250), Some(134)),
    reference_geometry!(Vehicle, "road/ship/aircraft", Auto, Some(250), Some(116)),
    reference_geometry!(VehicleDetails, "train", Auto, Some(405), Some(178)),
    reference_geometry!(
        VehicleDetails,
        "road/ship/aircraft",
        Auto,
        Some(405),
        Some(113)
    ),
    reference_geometry!(RailStationPicker, "default", Auto, Some(280), Some(220)),
    // El catálogo Action0 y la vista previa pueden añadir filas. Una altura
    // fija de 220 px dejaba orientación, cobertura y estado fuera del marco;
    // el árbol de widgets calcula la altura real igual que los pickers cuyo
    // contenido depende del catálogo.
    reference_geometry!(AirportPicker, "default", Auto, Some(320), None),
    reference_geometry!(RoadStopPicker, "default", Auto, Some(220), Some(180)),
    reference_geometry!(ObjectPicker, "default", Auto, Some(220), Some(200)),
    reference_geometry!(BridgePicker, "default", Auto, Some(200), Some(114)),
    reference_geometry!(DockPicker, "default", Auto, Some(258), Some(120)),
    reference_geometry!(BuoyPicker, "default", Auto, Some(258), Some(96)),
    reference_geometry!(RailWaypointPicker, "default", Auto, Some(284), Some(96)),
    reference_geometry!(RoadWaypointPicker, "default", Auto, Some(284), Some(96)),
    reference_geometry!(TreePicker, "default", Auto, Some(260), Some(96)),
    reference_geometry!(TerraformPicker, "default", Auto, Some(260), Some(96)),
    reference_geometry!(SignPicker, "default", Auto, Some(300), Some(96)),
    reference_geometry!(DepotBuildPicker, "default", Auto, Some(260), Some(96)),
    reference_geometry!(SignalPicker, "default", Auto, Some(200), Some(140)),
    reference_geometry!(DestinationPicker, "default", Auto, Some(200), Some(180)),
    reference_geometry!(SubsidyList, "default", Auto, Some(500), Some(127)),
    reference_geometry!(NewsHistory, "default", Auto, Some(400), Some(140)),
    reference_geometry!(Finances, "default", Auto, None, None),
    reference_geometry!(CompanyView, "default", Auto, Some(280), None),
    reference_geometry!(NewsSettings, "settings", Center, None, None),
    reference_geometry!(PathfindingSettings, "settings", Center, None, None),
    reference_geometry!(CargoDistSettings, "settings", Center, None, None),
    reference_geometry!(AiSettings, "config", Center, None, None),
    reference_geometry!(NewGrf, "settings", Center, Some(300), Some(263)),
    reference_geometry!(SoundMusic, "main", Auto, None, None),
    reference_geometry!(Timetable, "default", Auto, Some(400), Some(130)),
    // La lista de órdenes comparte el alto disponible con las acciones y no
    // las deja desbordar fuera del marco. La altura entra completa también en
    // 1280×720 @ 2× gracias al clamp de ventana.
    reference_geometry!(Orders, "owned", Auto, Some(384), Some(310)),
    reference_geometry!(Orders, "competitor", Auto, Some(384), Some(86)),
    reference_geometry!(Refit, "default", Auto, Some(240), Some(174)),
    reference_geometry!(GraphIncome, "default", Auto, None, None),
    reference_geometry!(GraphOperatingProfit, "default", Auto, None, None),
    reference_geometry!(GraphCompanyValue, "default", Auto, None, None),
    reference_geometry!(CargoPaymentRates, "default", Auto, None, None),
    reference_geometry!(DisplayOptions, "settings", Center, None, None),
    reference_geometry!(ExtraViewport, "default", Auto, Some(300), Some(268)),
    reference_geometry!(Help, "default", Center, None, None),
    reference_geometry!(CheatWindow, "default", Auto, None, None),
    reference_geometry!(GenLand, "main", Center, None, None),
    reference_geometry!(League, "default", Auto, None, None),
    reference_geometry!(QueryString, "default", Center, Some(300), Some(90)),
    reference_geometry!(ErrorDialog, "default", Center, Some(280), Some(90)),
    reference_geometry!(OnScreenKeyboard, "default", Center, Some(360), Some(144)),
];

fn window_id_by_storage_key(requested: &str) -> Option<FloatingWindowId> {
    WINDOW_PARITY_MATRIX
        .iter()
        .find(|entry| {
            entry
                .id
                .storage_key()
                .eq_ignore_ascii_case(requested.trim())
        })
        .map(|entry| entry.id)
}

fn requested_window_shot_id() -> Result<Option<FloatingWindowId>, String> {
    let Ok(requested) = std::env::var("OPENTTDRS_WINDOW_SHOT_ID") else {
        return Ok(None);
    };
    if requested.trim().is_empty() {
        return Ok(None);
    }
    window_id_by_storage_key(&requested)
        .map(Some)
        .ok_or(requested)
}

fn json_string(value: &str) -> String {
    format!("{value:?}")
}

fn window_parity_matrix_json() -> String {
    let mut missing_captures = Vec::new();
    let mut output = String::from(
        "{\n  \"schema_version\": 2,\n  \"openttd_commit\": \"14ec60f248547d4d062a1160f0fc26d742319888\",\n  \"windows\": [\n",
    );
    for (index, entry) in WINDOW_PARITY_MATRIX.iter().enumerate() {
        let kind = match entry.kind {
            WindowParityKind::Upstream => "upstream",
            WindowParityKind::Extension => "extension",
        };
        let parent = entry
            .parent
            .map(|id| json_string(id.storage_key()))
            .unwrap_or_else(|| "null".to_owned());
        let rust_impl = window_rust_impl(entry.id);
        let capture = window_capture_stem(entry.id);
        let key = WindowKey::singleton(entry.id);
        if capture_is_pending(entry.id).is_some() {
            missing_captures.push(entry.id.storage_key());
        }
        let _ = write!(
            output,
            "    {{\"id\":{},\"family\":{},\"kind\":{},\"upstream_source\":{},\"upstream_window\":{},\"parent\":{},\"rust_impl\":{},\"capture_stem\":{},\"states\":[{}],\"captures\":[{}],\"window_key\":{{\"class\":{},\"instance\":{}}},\"known_gaps\":[",
            json_string(entry.id.storage_key()),
            json_string(entry.family),
            json_string(kind),
            json_string(entry.upstream_source),
            json_string(entry.upstream_window),
            parent,
            json_string(rust_impl),
            json_string(&capture),
            window_visual_states(entry.id)
                .iter()
                .map(|state| json_string(state))
                .collect::<Vec<_>>()
                .join(","),
            [
                (1280, 720, 1),
                (1280, 720, 2),
                (1920, 1080, 1),
                (1920, 1080, 2),
            ]
            .iter()
            .map(|&(width, height, scale)| json_string(&window_capture_path(
                entry.id, width, height, scale
            )))
            .collect::<Vec<_>>()
            .join(","),
            json_string(key.class.storage_key()),
            key.instance,
        );
        for (gap_i, gap) in window_known_gaps(entry.id).iter().enumerate() {
            if gap_i > 0 {
                output.push(',');
            }
            let _ = write!(
                output,
                "{{\"category\":{},\"issue\":{}}}",
                json_string(gap.category),
                gap.issue,
            );
        }
        output.push_str("],\"geometry\":[");
        for (geometry_index, geometry) in WINDOW_REFERENCE_GEOMETRY
            .iter()
            .filter(|geometry| geometry.id == entry.id)
            .enumerate()
        {
            if geometry_index > 0 {
                output.push(',');
            }
            let placement = match geometry.placement {
                ReferencePlacement::Auto => "auto",
                ReferencePlacement::Center => "center",
            };
            let width = geometry
                .width
                .map_or_else(|| "null".to_owned(), |v| v.to_string());
            let height = geometry
                .height
                .map_or_else(|| "null".to_owned(), |v| v.to_string());
            let min_width = geometry
                .min_width
                .map_or_else(|| "null".to_owned(), |v| v.to_string());
            let min_height = geometry
                .min_height
                .map_or_else(|| "null".to_owned(), |v| v.to_string());
            let (step_x, step_y) = geometry.resize_step.unwrap_or((1, 1));
            let _ = write!(
                output,
                "{{\"variant\":{},\"placement\":{},\"width\":{},\"height\":{},\"min_width\":{},\"min_height\":{},\"resize_step\":[{step_x},{step_y}]}}",
                json_string(geometry.variant),
                json_string(placement),
                width,
                height,
                min_width,
                min_height,
            );
        }
        let comma = if index + 1 == WINDOW_PARITY_MATRIX.len() {
            ""
        } else {
            ","
        };
        let _ = writeln!(output, "]}}{comma}");
    }
    output.push_str("  ],\n  \"report\": {\n");
    output.push_str(&format!(
        "    \"missing_captures\": [{}],\n",
        missing_captures
            .iter()
            .map(|id| json_string(id))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    output.push_str("    \"missing_rust_files\": [],\n");
    output.push_str(
        "    \"notes\": \"Pixel/chrome diffs → #241; multi-instance instance≠0 → #242; geometry gaps = clases sin WindowDesc inventariado\"\n",
    );
    output.push_str("  }\n}\n");
    output
}

fn export_window_parity_matrix_if_requested() {
    let Ok(path) = std::env::var("OPENTTDRS_WINDOW_MATRIX") else {
        return;
    };
    match std::fs::write(&path, window_parity_matrix_json()) {
        Ok(()) => info!("window parity: matriz JSON guardada en {path}"),
        Err(error) => error!("window parity: no se pudo escribir {path}: {error}"),
    }
}

pub(crate) struct WindowsShotPlugin;

impl Plugin for WindowsShotPlugin {
    fn build(&self, app: &mut App) {
        export_window_parity_matrix_if_requested();
        let windows_shot = std::env::var_os("OPENTTDRS_WINDOWS_SHOT").is_some();
        let map_shot = std::env::var_os("OPENTTDRS_MAP_SHOT").is_some();
        let main_menu_shot = std::env::var_os("OPENTTDRS_MAIN_MENU_SHOT").is_some();
        if windows_shot || map_shot || main_menu_shot {
            app.add_systems(Startup, apply_shot_settings);
        }
        if main_menu_shot {
            app.add_systems(
                Update,
                main_menu_shot_driver
                    .run_if(in_state(ClientScreen::MainMenu))
                    .after(UpdateSet::Ui),
            );
        }
        if windows_shot {
            // La captura debe medir la misma partida, no un frame que depende de
            // cuánto tarde en iniciar el renderer. `OnEnter` ocurre antes del
            // primer `FixedUpdate` ya dentro de la partida.
            app.add_systems(
                OnEnter(ClientScreen::InGame),
                pause_simulation_for_visual_capture,
            );
            app.add_systems(
                Update,
                (
                    auto_start_game.run_if(in_state(ClientScreen::MainMenu)),
                    windows_shot_camera_driver
                        .run_if(in_state(ClientScreen::InGame))
                        .in_set(UpdateSet::Camera)
                        .after(crate::camera::move_camera),
                    windows_shot_driver
                        .run_if(in_state(ClientScreen::InGame))
                        // Los sync de cada ventana también viven en `UpdateSet::Ui`.
                        // Ocultar antes permite que vuelvan a mostrarla en el mismo frame.
                        .after(UpdateSet::Ui),
                ),
            );
        } else if map_shot {
            app.init_resource::<MapShotProgress>()
                .init_resource::<MapShotPreferenceGuard>()
                .init_resource::<MapShotCameraState>();
            app.add_systems(
                OnEnter(ClientScreen::InGame),
                (
                    pause_simulation_for_visual_capture,
                    apply_clean_map_shot_preferences,
                )
                    .chain(),
            );
            app.add_systems(
                Update,
                (
                    auto_start_game.run_if(in_state(ClientScreen::MainMenu)),
                    // Los sistemas normales pueden volver a mostrar su UI durante
                    // `UpdateSet::Ui`; este ocultamiento corre después y deja el
                    // framebuffer del mapa libre para la comparación raster.
                    hide_map_shot_ui
                        .run_if(in_state(ClientScreen::InGame))
                        .after(UpdateSet::Ui)
                        .before(UpdateSet::RenderRefresh),
                    map_shot_driver
                        .run_if(in_state(ClientScreen::InGame))
                        // El driver fija cámara/zoom y pide remap. Debe correr
                        // después del control normal de cámara, pero antes de
                        // `RenderRefresh`; de otro modo el culling puede
                        // materializar un frame con la cámara anterior.
                        .in_set(UpdateSet::Camera)
                        .after(crate::camera::move_camera)
                        // El fantasma de obra lee el cursor que fija el driver.
                        .before(crate::ui::toolbar::update_build_ghost_preview),
                    // La captura se encola después del último ocultamiento,
                    // no en paralelo con él: así no queda una barra de estado
                    // de un frame anterior en el PNG.
                    map_shot_capture_driver
                        .run_if(in_state(ClientScreen::InGame))
                        .after(hide_map_shot_ui),
                    // La salida se retrasa varios frames para dar tiempo al
                    // readback del screenshot. Restaurar al final mantiene el
                    // perfil limpio hasta entonces sin dejar valores mutados
                    // en el recurso de preferencias.
                    restore_clean_map_shot_preferences
                        .run_if(in_state(ClientScreen::InGame))
                        .after(map_shot_capture_driver),
                ),
            );
        }
    }
}

/// Captura el menú ya compuesto; no usa el atajo de partida de los otros shots.
fn main_menu_shot_driver(
    mut commands: Commands,
    mut frame: Local<u32>,
    mut exit: MessageWriter<AppExit>,
    prefs: Res<ClientPreferences>,
    labels: Query<(&MainMenuLocalizedText, &Text)>,
) {
    *frame += 1;
    if *frame == SHOT_FRAME
        && let Ok(path) = std::env::var("OPENTTDRS_MAIN_MENU_SHOT")
    {
        let expected = crate::i18n::text(prefs.locale(), "Nueva partida");
        let new_game_is_localized = labels
            .iter()
            .any(|(key, text)| key.0 == "Nueva partida" && text.as_str() == expected);
        if !new_game_is_localized {
            error!("main_menu_shot: el menú no refleja la navegación actual");
            exit.write(AppExit::error());
            return;
        }
        info!("main_menu_shot: menú localizado sin escenario guiado listo");
        info!("main_menu_shot: guardando captura en {path}");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
    }
    if *frame == EXIT_FRAME {
        exit.write(AppExit::Success);
    }
}

fn pause_simulation_for_visual_capture(mut next_simulation: ResMut<NextState<SimRunState>>) {
    next_simulation.set(SimRunState::Paused);
}

fn map_shot_clean_requested() -> bool {
    crate::bevy_app::clean_map_capture_requested()
}

/// Aplica el perfil sólo dentro del proceso de captura y pide reconstruir las
/// capas que ya pudieron nacer con la configuración local durante `OnEnter`.
fn apply_clean_map_shot_preferences(
    mut guard: ResMut<MapShotPreferenceGuard>,
    mut prefs: ResMut<ClientPreferences>,
    mut remap: ResMut<crate::render::RemapMapVisualsPending>,
) {
    if !map_shot_clean_requested() || !guard.apply_clean_profile(&mut prefs) {
        return;
    }
    crate::sprites::set_transparency_preferences(prefs.transparency_opt, prefs.invisibility_opt);
    remap.request_full();
    remap.mark_labels_dirty();
    info!("map_shot: perfil visual limpio temporal aplicado");
}

/// Devuelve los valores originales antes de que el proceso de captura emita
/// `AppExit`. No pide remapeo: ya no habrá otro frame del mundo que renderizar.
fn restore_clean_map_shot_preferences(
    progress: Res<MapShotProgress>,
    mut guard: ResMut<MapShotPreferenceGuard>,
    mut prefs: ResMut<ClientPreferences>,
) {
    if progress.frame != map_shot_capture_frame() + MAP_SHOT_EXIT_GRACE_FRAMES {
        return;
    }
    if guard.restore(&mut prefs) {
        crate::sprites::set_transparency_preferences(
            prefs.transparency_opt,
            prefs.invisibility_opt,
        );
        info!("map_shot: preferencias visuales restauradas antes de salir");
    }
}

fn parse_shot_ui_scale(raw: &str) -> Option<f32> {
    let scale = raw.trim().parse::<f32>().ok()?;
    (scale.is_finite() && (0.5..=4.0).contains(&scale)).then_some(scale)
}

fn apply_shot_settings(
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut ui_scale: ResMut<UiScale>,
) {
    if let Some((w, h)) = crate::bevy_app::capture_window_resolution() {
        for mut window in &mut windows {
            window.resolution.set(w as f32, h as f32);
            info!("shot: resolución {w}×{h}");
        }
    }
    if let Ok(raw) = std::env::var("OPENTTDRS_SHOT_UI_SCALE") {
        if let Some(scale) = parse_shot_ui_scale(&raw) {
            ui_scale.0 = scale;
            info!("shot: escala UI {scale}");
        } else {
            error!("shot: OPENTTDRS_SHOT_UI_SCALE inválida: {raw:?}; rango permitido 0.5..=4");
        }
    }
}

/// Salta el menú principal directamente al juego (igual que pulsar «Jugar»).
fn auto_start_game(
    mut commands: Commands,
    q_menu: Query<Entity, With<MainMenuUi>>,
    q_menu_cam: Query<Entity, With<MainMenuCamera>>,
    intro_layers: Query<Entity, Or<(With<MapVisualLayer>, With<WaterTile>, With<ShoreTile>)>>,
    mut next_screen: ResMut<NextState<ClientScreen>>,
) {
    // El menú tiene un mapa procedural propio. Reutilizar su salida normal
    // evita que las capas de ese fondo queden por debajo de la captura del
    // save real cuando OPENTTDRS_MAP_SHOT arranca sin interacción humana.
    leave_main_menu(
        &mut commands,
        &q_menu,
        &q_menu_cam,
        &intro_layers,
        &mut next_screen,
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WindowShotDepotKind {
    Any,
    Road,
    Rail,
    Ship,
}

fn parse_window_shot_depot_kind(raw: Option<&str>) -> WindowShotDepotKind {
    match raw.map(str::trim) {
        Some(value) if value.eq_ignore_ascii_case("road") => WindowShotDepotKind::Road,
        Some(value) if value.eq_ignore_ascii_case("rail") => WindowShotDepotKind::Rail,
        Some(value) if value.eq_ignore_ascii_case("ship") => WindowShotDepotKind::Ship,
        _ => WindowShotDepotKind::Any,
    }
}

fn window_shot_depot_kind() -> WindowShotDepotKind {
    parse_window_shot_depot_kind(
        std::env::var("OPENTTDRS_WINDOW_SHOT_DEPOT_KIND")
            .ok()
            .as_deref(),
    )
}

fn first_depot(sim: &SimWorld) -> Option<TileCoord> {
    let requested = window_shot_depot_kind();
    let (w, h) = sim.state.map.dimensions();
    let mut first_ship = None;
    let mut first_ship_with_vehicle = None;
    for y in 0..h {
        for x in 0..w {
            let pos = TileCoord::new(x.cast_signed(), y.cast_signed());
            let Some(kind) = sim.state.map.get_kind(pos) else {
                continue;
            };
            if kind == TileKind::ShipDepot {
                let canonical =
                    openttdrs_core::ship_depot_north_tile(&sim.state.map, pos).unwrap_or(pos);
                if first_ship.is_none() {
                    first_ship = Some(canonical);
                }
                if first_ship_with_vehicle.is_none()
                    && sim.state.vehicles.iter().any(|vehicle| {
                        vehicle.kind == VehicleKind::Ship
                            && openttdrs_core::vehicle_is_in_depot(&sim.state.map, vehicle)
                            && openttdrs_core::vehicle_at_depot_command_tile(
                                &sim.state.map,
                                vehicle,
                                canonical,
                            )
                    })
                {
                    first_ship_with_vehicle = Some(canonical);
                }
                continue;
            }
            let matches = match requested {
                WindowShotDepotKind::Any => {
                    matches!(kind, TileKind::RoadDepot | TileKind::RailDepot)
                }
                WindowShotDepotKind::Road => kind == TileKind::RoadDepot,
                WindowShotDepotKind::Rail => kind == TileKind::RailDepot,
                WindowShotDepotKind::Ship => false,
            };
            if matches {
                return Some(pos);
            }
        }
    }
    if requested == WindowShotDepotKind::Ship {
        return first_ship_with_vehicle.or(first_ship);
    }
    (requested == WindowShotDepotKind::Any)
        .then_some(first_ship_with_vehicle.or(first_ship))
        .flatten()
}

fn first_station(sim: &SimWorld) -> Option<TileCoord> {
    sim.state.stations.first().map(|s| s.pos)
}

fn first_industry_tile(sim: &SimWorld) -> Option<TileCoord> {
    sim.state.industries.first().map(|i| i.pos)
}

/// Oculta las capas que no forman parte de la geografía estática al tomar un
/// `OPENTTDRS_MAP_SHOT_CLEAN=1`, después de que los sync normales pudieron
/// actualizarlas en el frame actual. Incluye HUD y diagnóstico: las
/// preferencias locales nunca forman parte de un oráculo raster.
fn hide_map_shot_ui(world: &mut World) {
    if !map_shot_clean_requested() {
        return;
    }
    // Son rótulos propios del cliente, no parte del raster estático que se
    // contrasta. Se actualizan junto con mapa/vehículos, por eso se ocultan de
    // nuevo en cada frame de la captura limpia, después de `UpdateSet::Ui`.
    // El estado del save ya queda pausado al entrar en juego, pero los dos
    // renderers pueden componer el primer frame en instantes distintos. La
    // captura "clean" excluye vehículos para que sirva de oráculo de terreno,
    // infraestructura y edificios; una captura sin CLEAN sigue disponible
    // para investigar la familia de sprites de vehículos específicamente.
    let mut chrome =
        world.query_filtered::<&mut Visibility, With<crate::ui::toolbar::BuildMenuUi>>();
    for mut visibility in chrome.iter_mut(world) {
        *visibility = Visibility::Hidden;
    }
    let mut hud_text = world.query_filtered::<&mut Visibility, With<TileInfoText>>();
    for mut visibility in hud_text.iter_mut(world) {
        *visibility = Visibility::Hidden;
    }
    let mut diagnostics = world
        .query_filtered::<&mut Visibility, With<crate::debug_gizmos::DiagnosticsOverlayRoot>>();
    for mut visibility in diagnostics.iter_mut(world) {
        *visibility = Visibility::Hidden;
    }
    // `sync_status_bar` vuelve visible explícitamente su texto central cada
    // frame. No lleva `BuildMenuUi`, así que ocultar sólo el contenedor no
    // basta para un raster limpio: el estado "Pausado" seguiría apareciendo
    // encima del mundo aun sin toolbar. Ocultamos sus capas finales también.
    let mut status_bar_layers = world.query_filtered::<&mut Visibility, Or<(
        With<crate::ui::statusbar::StatusBarDateText>,
        With<crate::ui::statusbar::StatusBarTickerText>,
        With<crate::ui::statusbar::StatusBarDefaultText>,
        With<crate::ui::statusbar::StatusBarMoneyText>,
        With<crate::ui::statusbar::StatusBarReminderDot>,
        With<crate::ui::statusbar::NewsPopupDateText>,
        With<crate::ui::statusbar::NewsPopupHeadlineText>,
        With<crate::ui::statusbar::NewsPopupBodyText>,
    )>>();
    for mut visibility in status_bar_layers.iter_mut(world) {
        *visibility = Visibility::Hidden;
    }
    hide_clean_map_shot_dynamic_layers(world, crate::bevy_app::static_map_capture_requested());
}

/// Oculta entidades efímeras del mundo que pueden aparecer después de que los
/// sistemas de HUD procesen un frame. Se mantiene separado del guard de entorno
/// para poder ejercer el contrato de la captura limpia sin mutar el entorno de
/// proceso desde una prueba concurrente.
fn hide_clean_map_shot_dynamic_layers(world: &mut World, hide_vehicles: bool) {
    let mut dynamic_layers = world.query_filtered::<&mut Visibility, Or<(
        With<VehicleCargoLabel>,
        With<TownLabel>,
        With<StationLabel>,
        With<SignLabel>,
        With<crate::ui::hud::IncomePopupText>,
    )>>();
    for mut visibility in dynamic_layers.iter_mut(world) {
        *visibility = Visibility::Hidden;
    }
    if !hide_vehicles {
        return;
    }
    let mut dynamic_layers = world.query_filtered::<&mut Visibility, Or<(
        With<VehicleSprite>,
        With<ConsistUnitSprite>,
        With<AircraftShadowSprite>,
        With<AircraftRotorSprite>,
    )>>();
    for mut visibility in dynamic_layers.iter_mut(world) {
        *visibility = Visibility::Hidden;
    }
}

/// Con `OPENTTDRS_MAP_SHOT=/ruta.png`: captura el mapa sin abrir ventanas y sale.
/// Con `OPENTTDRS_MAP_SHOT_TOOL=rail|rail_x|rail_y|rail_station|rail_waypoint|
/// road_stop|road_waypoint|ship_depot` activa además esa herramienta y fija el
/// cursor al centro de la ventana para capturar el fantasma de obra.
/// `OPENTTDRS_MAP_SHOT_ORIENTATION=0..3` fija la orientación del preview; es
/// especialmente útil para ejercer las cuatro huellas del depósito naval.
/// `OPENTTDRS_MAP_SHOT_CENTER=x,y` fija una tesela en el centro de la cámara y
/// `OPENTTDRS_MAP_SHOT_SCALE=N` fija la escala ortográfica directa. Juntas hacen
/// reproducibles los recortes de paridad con OpenTTD.
/// `OPENTTDRS_MAP_SHOT_SETTLE_FRAMES=N` espera hasta el frame N (150 por
/// defecto) antes de capturar, para que un mapa grande complete su remapeo y
/// el culling del viewport.
/// `OPENTTDRS_MAP_SHOT_CLEAN=1` oculta el chrome propio (toolbar, minimapa,
/// barra de estado, texto HUD, rótulos de pueblos/estaciones/carteles y
/// vehículos) justo antes de capturar. Sirve para comparar el mundo estático
/// contra el raster de OpenTTD. Con `OPENTTDRS_MAP_SHOT_CLEAN=vehicles` se
/// conservan los vehículos y su orden de dibujo sin taparlos con la interfaz.
#[allow(clippy::too_many_arguments)] // sistema ECS Bevy
fn map_shot_driver(
    mut progress: ResMut<MapShotProgress>,
    mut camera_state: ResMut<MapShotCameraState>,
    mut windows: Query<&mut Window, With<bevy::window::PrimaryWindow>>,
    mut tool_state: ResMut<crate::ui::toolbar::UiToolState>,
    mut toolbar_state: ResMut<crate::ui::toolbar::ToolbarState>,
    mut station_state: ResMut<crate::ui::toolbar::StationBuildState>,
    mut sim: ResMut<SimWorld>,
    mut remap: ResMut<crate::render::RemapMapVisualsPending>,
    mut camera_q: Query<
        (&mut Transform, &mut Projection),
        (With<PrimaryGameCamera>, Without<MapPreviewCamera>),
    >,
    mut camera_velocity: ResMut<CameraVelocity>,
) {
    progress.frame += 1;
    let shot_frame = map_shot_capture_frame();
    if progress.frame == MAP_SHOT_CAMERA_FRAME
        && let Some(center) = map_shot_center_from_env()
        && let Ok((mut transform, mut projection)) = camera_q.single_mut()
    {
        let (window_width, window_height) = windows
            .iter()
            .next()
            .map(|window| (window.width(), window.height()))
            .unwrap_or((1280.0, 720.0));
        let capture_scale = map_shot_scale_from_env().unwrap_or(1.0);
        // LargeWorldCallback accepts a world rectangle directly. The normal
        // screenshot command first clamps a second, differently sized viewport.
        let target = if crate::config::env_flag("OPENTTDRS_MAP_SHOT_DIRECT_CENTER") {
            crate::camera::MapShotCameraTarget {
                position: crate::camera::tile_camera_world_pos(&sim.state.map, center),
                clamped: false,
            }
        } else {
            map_shot_camera_target(
                &sim.state.map,
                center,
                window_width,
                window_height,
                capture_scale,
                sim.state.construction.effective_map_height_limit(),
                sim.state.construction.freeform_edges,
            )
        };
        camera_state.clamped = target.clamped;
        transform.translation.x = target.position.x;
        transform.translation.y = target.position.y;
        camera_velocity.0 = Vec2::ZERO;
        // La cámara puede cambiar el conjunto de chunks visibles. En mapas
        // grandes basta un remapeo incremental; una reconstrucción completa
        // primero desinstancia el viewport anterior y puede dejar al oráculo
        // fotografiando esa transición. Sin culling ya están todas las
        // teselas materializadas, por lo que no hace falta pedir nada.
        let (map_width, map_height) = sim.state.map.dimensions();
        let viewport_cull = large_map_viewport_cull_enabled(map_width, map_height);
        if viewport_cull {
            remap.request_incremental();
            remap.mark_labels_dirty();
        }

        if let Some(scale) = map_shot_scale_from_env()
            && let Projection::Orthographic(ortho) = &mut *projection
        {
            ortho.scale = clamp_ortho_scale(scale, window_width, window_height, viewport_cull);
        }
        info!(
            "map_shot: cámara centrada en ({}, {}) → {:?} con escala {:?}",
            center.x,
            center.y,
            target.position,
            map_shot_scale_from_env(),
        );
    }
    // Sonda de consistencia: vuelve a materializar el mundo sin modificar el
    // mapa ni avanzar el reloj desde este driver. Ausente en la ruta normal.
    if progress.frame == 90 && std::env::var("OPENTTDRS_MAP_SHOT_REDRAW").as_deref() == Ok("full") {
        remap.request_full();
        info!("map_shot: reconstrucción completa de diagnóstico");
    }
    // `OPENTTDRS_MAP_SHOT_PLACE=x,y[;x,y…]`: aplica la herramienta en esas
    // teselas antes de la captura (p. ej. colocar vía/estación y ver el render).
    if progress.frame == OPEN_FRAME + 5
        && let Ok(spec) = std::env::var("OPENTTDRS_MAP_SHOT_PLACE")
        && let Some(action) = tool_state.active_tool
    {
        for part in spec.split(';') {
            let Some((x, y)) = part.split_once(',') else {
                continue;
            };
            let (Ok(x), Ok(y)) = (x.parse::<i32>(), y.parse::<i32>()) else {
                continue;
            };
            let Some(cmd) = crate::ui::toolbar::build_input::commands::command_for_action(
                action,
                TileCoord::new(x, y),
                &station_state,
                None,
                Some(&sim.state.map),
                None,
                station_state.signal_type,
                false,
                sim.state.current_rail_type,
                sim.state.current_object_spec,
            ) else {
                continue;
            };
            let res = crate::network::apply_player_command(&mut sim.state, &cmd);
            info!("map_shot: place en ({x},{y}) → {res:?}");
        }
        remap.request_full();
    }
    if progress.frame >= OPEN_FRAME
        && let Ok(tool) = std::env::var("OPENTTDRS_MAP_SHOT_TOOL")
    {
        let (active_tool, active_group) = map_shot_tool(&tool);
        tool_state.active_tool = active_tool;
        if let Some(group) = active_group {
            toolbar_state.active_group = Some(group);
        }
        if let Some(orientation) = std::env::var("OPENTTDRS_MAP_SHOT_ORIENTATION")
            .ok()
            .and_then(|spec| parse_map_shot_orientation(&spec))
        {
            station_state.orientation = orientation;
        }
        // `OPENTTDRS_MAP_SHOT_STATION=AxL` (p. ej. 4x3): andenes × longitud.
        if let Ok(spec) = std::env::var("OPENTTDRS_MAP_SHOT_STATION")
            && let Some((a, l)) = spec.split_once('x')
            && let (Ok(a), Ok(l)) = (a.parse::<u8>(), l.parse::<u8>())
        {
            station_state.rail_platforms = a.clamp(1, 7);
            station_state.rail_length = l.clamp(1, 7);
        }
        // El panel del grupo debe estar abierto o `hide_tool_when_panel_closed`
        // limpia la herramienta en el mismo frame.
        if let Ok(mut window) = windows.single_mut() {
            // `OPENTTDRS_MAP_SHOT_CURSOR=fx,fy` (fracciones 0..1) reubica el cursor.
            let (fx, fy) = std::env::var("OPENTTDRS_MAP_SHOT_CURSOR")
                .ok()
                .and_then(|s| {
                    let (a, b) = s.split_once(',')?;
                    Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))
                })
                .unwrap_or((0.5, 0.55));
            let center = Vec2::new(window.width() * fx, window.height() * fy);
            window.set_cursor_position(Some(center));
        }
    }
    if progress.frame == shot_frame
        && let Ok(window) = windows.single_mut()
    {
        info!(
            "map_shot: tool_activa={} cursor={:?}",
            tool_state.active_tool.is_some(),
            window.cursor_position()
        );
    }
}

fn map_shot_tool(raw: &str) -> (Option<BuildMenuAction>, Option<ToolbarGroup>) {
    let (action, group) = match raw.trim().to_ascii_lowercase().as_str() {
        "rail" => (BuildMenuAction::Rail, ToolbarGroup::Rail),
        "rail_x" => (BuildMenuAction::RailX, ToolbarGroup::Rail),
        "rail_y" => (BuildMenuAction::RailY, ToolbarGroup::Rail),
        "rail_station" => (BuildMenuAction::RailStation, ToolbarGroup::Rail),
        "rail_waypoint" => (BuildMenuAction::RailWaypoint, ToolbarGroup::Rail),
        "road_stop" => (BuildMenuAction::BusStop, ToolbarGroup::Road),
        "road_waypoint" => (BuildMenuAction::RoadWaypoint, ToolbarGroup::Road),
        "ship_depot" => (BuildMenuAction::ShipDepot, ToolbarGroup::Water),
        _ => return (None, None),
    };
    (Some(action), Some(group))
}

/// Encola el screenshot tras `hide_map_shot_ui`. El driver de mapa queda antes
/// de las herramientas normales para preparar cursor/fantasma, mientras que
/// éste corre al final para observar el framebuffer ya limpio.
fn map_shot_capture_driver(
    mut commands: Commands,
    progress: Res<MapShotProgress>,
    mut exit: MessageWriter<AppExit>,
) {
    let shot_frame = map_shot_capture_frame();
    if progress.frame == shot_frame
        && let Ok(path) = std::env::var("OPENTTDRS_MAP_SHOT")
    {
        info!("map_shot: guardando captura limpia en {path}");
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
        if let Some(trace_path) = std::env::var_os("OPENTTDRS_MAP_SPRITE_TRACE_OUT") {
            commands.insert_resource(crate::render::MapSpriteTraceRequest(trace_path.into()));
        }
    }
    if progress.frame == shot_frame + MAP_SHOT_EXIT_GRACE_FRAMES {
        exit.write(AppExit::Success);
    }
}

fn map_shot_center_from_env() -> Option<TileCoord> {
    let spec = std::env::var("OPENTTDRS_MAP_SHOT_CENTER").ok()?;
    parse_map_shot_center(&spec)
}

fn parse_map_shot_center(spec: &str) -> Option<TileCoord> {
    let (x, y) = spec.split_once(',')?;
    Some(TileCoord::new(
        x.trim().parse().ok()?,
        y.trim().parse().ok()?,
    ))
}

fn map_shot_scale_from_env() -> Option<f32> {
    parse_map_shot_scale(&std::env::var("OPENTTDRS_MAP_SHOT_SCALE").ok()?)
}

fn parse_map_shot_scale(spec: &str) -> Option<f32> {
    spec.parse::<f32>()
        .ok()
        .filter(|scale| scale.is_finite() && *scale > 0.0)
}

fn parse_map_shot_orientation(spec: &str) -> Option<u8> {
    spec.trim()
        .parse::<u8>()
        .ok()
        .filter(|orientation| *orientation < 4)
}

fn map_shot_capture_frame() -> u32 {
    std::env::var("OPENTTDRS_MAP_SHOT_SETTLE_FRAMES")
        .ok()
        .and_then(|spec| parse_map_shot_settle_frames(&spec))
        .unwrap_or(MAP_SHOT_DEFAULT_SETTLE_FRAMES)
}

fn parse_map_shot_settle_frames(spec: &str) -> Option<u32> {
    let frame = spec.trim().parse().ok()?;
    (MAP_SHOT_MIN_SETTLE_FRAMES..=MAP_SHOT_MAX_SETTLE_FRAMES)
        .contains(&frame)
        .then_some(frame)
}

/// La captura individual no debe poner el slot de horario vacío delante del
/// vehículo real. `Some(0)` es un vehículo válido, no un sentinel de ausencia.
fn timetable_shot_instance_visible(
    selected: Option<FloatingWindowId>,
    slot: Option<&VehicleChainSlot>,
    timetable_slots: &[Option<u32>; MAX_VEHICLE_CHAIN_SLOTS],
) -> bool {
    selected != Some(FloatingWindowId::Timetable)
        || slot
            .and_then(|slot| timetable_slots.get(slot.0 as usize))
            .is_some_and(Option::is_some)
}

/// La captura individual de Órdenes sólo conserva el panel realmente ligado a
/// un vehículo. Sin este filtro, el slot vacío se superponía al panel V1
/// activo y ocultaba parte de su evidencia visual.
fn orders_shot_instance_visible(
    selected: Option<FloatingWindowId>,
    slot: Option<&VehicleChainSlot>,
    order_slots: &[Option<u32>; MAX_VEHICLE_CHAIN_SLOTS],
) -> bool {
    selected != Some(FloatingWindowId::Orders)
        || slot
            .and_then(|slot| order_slots.get(slot.0 as usize))
            .is_some_and(Option::is_some)
}

/// Devuelve la posición lógica estable de Órdenes para una captura V1.
///
/// Se deja una guarda de ocho unidades a la derecha y se conserva la barra de
/// estado. En un viewport bajo (1280×720 a escala 2), el panel baja sólo lo
/// necesario para seguir íntegramente visible y accionable.
#[must_use]
fn orders_v1_shot_position(viewport: Vec2) -> Vec2 {
    let max_x = (viewport.x - ORDERS_V1_SHOT_SIZE.x - ORDERS_V1_SHOT_MARGIN).max(0.0);
    let max_y = (viewport.y - ORDERS_V1_SHOT_STATUSBAR_AVOID - ORDERS_V1_SHOT_SIZE.y).max(0.0);
    Vec2::new(max_x, ORDERS_V1_SHOT_TOP.min(max_y))
}

/// Fija solamente la evidencia de Órdenes cuando se solicitó su captura
/// individual. No altera la posición ni el comportamiento de la UI normal.
fn stabilize_orders_v1_window_shot(world: &mut World) {
    if requested_window_shot_id() != Ok(Some(FloatingWindowId::Orders)) {
        return;
    }

    let ui_scale = world
        .get_resource::<UiScale>()
        .map_or(1.0, |scale| scale.0.max(0.5));
    let viewport = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .iter(world)
        .next()
        .map_or(Vec2::new(1280.0, 720.0), |window| {
            Vec2::new(window.width(), window.height()) / ui_scale
        });
    let position = orders_v1_shot_position(viewport);

    let mut windows = world.query::<(&FloatingWindow, &Visibility, &mut Node)>();
    for (window, visibility, mut node) in windows.iter_mut(world) {
        if window.id != FloatingWindowId::Orders || *visibility == Visibility::Hidden {
            continue;
        }
        node.left = Val::Px(position.x);
        node.top = Val::Px(position.y);
        node.width = Val::Px(ORDERS_V1_SHOT_SIZE.x);
        node.height = Val::Px(ORDERS_V1_SHOT_SIZE.y);
    }
}

/// Ajuste explícito de QA: `None` conserva cámara y peticiones de remap.
fn apply_window_shot_scale(world: &mut World, requested: Option<f32>) -> Option<f32> {
    let requested = requested?;
    let (map_width, map_height) = world.resource::<SimWorld>().state.map.dimensions();
    let viewport_cull = large_map_viewport_cull_enabled(map_width, map_height);
    let (width, height) = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .iter(world)
        .next()
        .map_or((1280.0, 720.0), |window| (window.width(), window.height()));
    let scale = clamp_ortho_scale(requested, width, height, viewport_cull);
    let mut cameras = world
        .query_filtered::<&mut Projection, (With<PrimaryGameCamera>, Without<MapPreviewCamera>)>();
    let Ok(mut projection) = cameras.single_mut(world) else {
        return None;
    };
    let Projection::Orthographic(ortho) = &mut *projection else {
        return None;
    };
    ortho.scale = scale;
    world.resource_mut::<CameraVelocity>().0 = Vec2::ZERO;
    let mut remap = world.resource_mut::<crate::render::RemapMapVisualsPending>();
    if viewport_cull {
        // La API conserva una reconstrucción completa o sincronización de
        // cámara ya pendientes: ajustar una captura sólo puede añadir trabajo
        // incremental, nunca degradarlo.
        remap.request_incremental();
        remap.mark_labels_dirty();
    }
    Some(scale)
}

/// Corre antes de RenderRefresh y de OPEN_FRAME para que cámara, culling y
/// etiquetas se estabilicen antes de capturar las ventanas en SHOT_FRAME.
fn windows_shot_camera_driver(world: &mut World, mut frame: Local<u32>) {
    *frame += 1;
    if *frame != OPEN_FRAME - 1
        || !requested_window_shot_id().is_ok_and(|selection| selection.is_some())
    {
        return;
    }
    if let Some(scale) = apply_window_shot_scale(world, map_shot_scale_from_env()) {
        info!(
            "windows_shot: escala de cámara {scale} (zoom {}x)",
            scale.recip()
        );
    }
}

/// Abre todas las ventanas flotantes + paneles auxiliares para captura de paridad.
/// Sistema exclusivo: demasiados `ResMut` para el límite de SystemParam de Bevy.
fn windows_shot_driver(world: &mut World, mut frame: Local<u32>) {
    *frame += 1;
    if *frame == OPEN_FRAME {
        let include_auxiliary = requested_window_shot_id().is_ok_and(|id| id.is_none());
        open_all_windows_for_shot(world, include_auxiliary);
    }

    // Fuerza visibilidad de pickers tool-gated. En modo individual oculta el
    // resto aunque sus sistemas de sync intenten reabrirlos.
    if (OPEN_FRAME..=SHOT_FRAME).contains(&*frame) {
        let selection = requested_window_shot_id();
        let timetable_slots = world.resource::<TimetableWindowState>().slots;
        let order_slots = world
            .resource::<OrderEditState>()
            .slots
            .clone()
            .map(|slot| slot.vehicle_id);
        let mut q = world.query::<(&FloatingWindow, Option<&VehicleChainSlot>, &mut Visibility)>();
        for (window, slot, mut vis) in q.iter_mut(world) {
            *vis = if selection.as_ref().is_ok_and(|selected| {
                selected.is_none_or(|id| id == window.id)
                    && timetable_shot_instance_visible(*selected, slot, &timetable_slots)
                    && orders_shot_instance_visible(*selected, slot, &order_slots)
            }) {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
        stabilize_orders_v1_window_shot(world);
    }

    if *frame == SHOT_FRAME {
        match requested_window_shot_id() {
            Ok(_) => {
                if let Ok(path) = std::env::var("OPENTTDRS_WINDOWS_SHOT") {
                    info!("windows_shot: guardando captura en {path}");
                    world
                        .commands()
                        .spawn(Screenshot::primary_window())
                        .observe(save_to_disk(path));
                }
            }
            Err(id) => error!(
                "windows_shot: OPENTTDRS_WINDOW_SHOT_ID desconocido: {id:?}; no se genera captura"
            ),
        }
    }
    if *frame == EXIT_FRAME {
        world.write_message(AppExit::Success);
    }
}

fn open_all_windows_for_shot(world: &mut World, include_auxiliary: bool) {
    let town_id = world
        .resource::<SimWorld>()
        .state
        .towns
        .first()
        .map(|t| t.id);
    if requested_window_shot_id() == Ok(Some(FloatingWindowId::TownAuthority)) {
        match town_authority_shot_state() {
            TownAuthorityShotState::Normal => {}
            TownAuthorityShotState::NoFunds => {
                world.resource_mut::<SimWorld>().state.economy.money = 0;
            }
            TownAuthorityShotState::Unavailable => {
                if let Some(town_id) = town_id
                    && let Some(town) = world
                        .resource_mut::<SimWorld>()
                        .state
                        .towns
                        .iter_mut()
                        .find(|town| town.id == town_id)
                {
                    town.road_build_months = 1;
                }
            }
        }
    }
    let vehicle_id = world
        .resource::<SimWorld>()
        .state
        .vehicles
        .first()
        .map(|v| v.id);
    let vehicle_orders = vehicle_id.and_then(|vid| {
        world
            .resource::<SimWorld>()
            .state
            .vehicles
            .iter()
            .find(|v| v.id == vid)
            .map(|v| v.orders.clone())
    });
    let depot_pos = first_depot(world.resource::<SimWorld>());
    let station_pos = first_station(world.resource::<SimWorld>());
    let industry_pos = first_industry_tile(world.resource::<SimWorld>());
    let selected_engine = depot_pos.and_then(|pos| {
        let sim = world.resource::<SimWorld>();
        crate::ui::buy_window::engines_for_buy_window(
            sim,
            pos,
            openttdrs_core::EngineCatalogSort::default(),
            openttdrs_core::RoadEngineFilter::default(),
            crate::ui::buy_window::RailBuyFilter::default(),
            "",
        )
        .first()
        .map(|e| e.id)
    });
    let save_dir = save_dir_from(&world.resource::<SimHudControls>().json_save_path);

    world.resource_mut::<TownWindowState>().town_id = town_id;
    world.resource_mut::<TownAuthorityWindowState>().town_id = town_id;
    let station_positions: Vec<_> = world
        .resource::<SimWorld>()
        .state
        .stations
        .iter()
        .filter(|station| !station.is_waypoint())
        .map(|station| station.pos)
        .take(crate::ui::station_pool::MAX_STATION_POOL_SLOTS)
        .collect();
    if let Some(&focused) = station_positions.last() {
        {
            let mut pool = world.resource_mut::<crate::ui::station_pool::StationPoolRegistry>();
            for (slot, position) in pool.slots.iter_mut().zip(station_positions.iter().copied()) {
                *slot = Some(position);
            }
            pool.focused = Some(focused);
        }
        let mut panel = world.resource_mut::<StationCargoPanelState>();
        panel.station_pos = Some(focused);
        panel.selected_tile = Some(focused);
        panel.rename_editing = false;
    }
    {
        let mut depot = world.resource_mut::<DepotPanelState>();
        depot.depot_pos = depot_pos;
    }
    {
        let mut buy = world.resource_mut::<BuyVehicleWindowState>();
        buy.depot_pos = depot_pos;
        buy.selected_engine = selected_engine;
    }
    if let Some(vid) = vehicle_id {
        world.resource_scope(|world, mut chain: Mut<VehicleChainRegistry>| {
            world
                .resource_mut::<VehicleWindowState>()
                .open_or_focus(&mut chain, vid);
        });
    } else {
        world.resource_mut::<VehicleChainRegistry>().clear();
        let mut vehicle_window = world.resource_mut::<VehicleWindowState>();
        vehicle_window.vehicle_id = None;
        vehicle_window.open.clear();
        vehicle_window.rename_editing = false;
    }
    if let Some(vid) = vehicle_id {
        let slot = world
            .resource::<VehicleChainRegistry>()
            .slot_of(vid)
            .unwrap_or(0);
        {
            let mut tt = world.resource_mut::<TimetableWindowState>();
            tt.slots[slot as usize] = Some(vid);
            tt.focused = Some(vid);
        }
        world.resource_scope(|world, chain: Mut<VehicleChainRegistry>| {
            world
                .resource_mut::<VehicleDetailsWindowState>()
                .open_for(&chain, vid);
            world
                .resource_mut::<RefitWindowState>()
                .open_for(&chain, vid);
        });
        {
            let mut order = world.resource_mut::<OrderEditState>();
            order.bind_slot(slot, vid, vehicle_orders.unwrap_or_default(), None);
        }
        {
            let mut shared = world.resource_mut::<SharedOrdersWindowState>();
            shared.open = true;
            shared.link_vehicle_id = Some(vid);
        }
        world
            .resource_mut::<DestinationPickerState>()
            .open_for_chain_slot(slot);
    } else {
        let mut tt = world.resource_mut::<TimetableWindowState>();
        tt.focused = None;
        tt.slots = [None; 2];
    }
    if let Some(pos) = depot_pos {
        world
            .resource_mut::<AutoreplaceWindowState>()
            .open_for_depot(pos);
    }
    {
        let mut panel = world.resource_mut::<StationCargoPanelState>();
        panel.station_pos = station_pos;
        panel.selected_tile = station_pos;
    }
    if let Some(pos) = industry_pos {
        let mut panel = world.resource_mut::<IndustryPanelState>();
        panel.open = true;
        panel.focus_tile = Some(pos);
    }

    world.resource_mut::<FinancesWindowState>().open = true;
    world.resource_mut::<CompanyViewWindowState>().open = true;
    world.resource_mut::<TownAuthorityWindowState>().open = true;
    world.resource_mut::<IndustryProductionWindowState>().open = true;
    world.resource_mut::<TownDirectoryState>().open = true;
    world.resource_mut::<IndustryDirectoryState>().open = true;
    world.resource_mut::<StationDirectoryState>().open = true;
    world.resource_mut::<VehicleListState>().open = true;
    world.resource_mut::<SubsidyListState>().open = true;
    world.resource_mut::<NewsHistoryState>().open = true;
    world.resource_mut::<NewsSettingsWindowState>().open = true;
    world.resource_mut::<PathfindingSettingsWindowState>().open = true;
    world.resource_mut::<CargoDistSettingsWindowState>().open = true;
    world.resource_mut::<AiSettingsWindowState>().open = true;
    world.resource_mut::<NewGrfWindowState>().open = true;
    world.resource_mut::<SoundMusicWindowState>().open = true;
    {
        let mut graphs = world.resource_mut::<GraphWindowState>();
        graphs.income_open = true;
        graphs.profit_open = true;
        graphs.value_open = true;
    }
    world.resource_mut::<CargoPaymentWindowState>().open = true;
    world.resource_mut::<DisplayOptionsWindowState>().open = true;
    world.resource_mut::<ExtraViewportWindowState>().open = true;
    world.resource_mut::<SignListWindowState>().open = true;
    world.resource_mut::<LinkGraphWindowState>().open = true;
    world.resource_mut::<HelpWindowState>().open = true;
    world.resource_mut::<DevConsoleState>().open = true;
    world.resource_mut::<TileInspectorWindowState>().open = true;
    world.resource_mut::<CheatWindowState>().open = true;
    world.resource_mut::<GenLandWindowState>().open = true;
    world.resource_mut::<GoalListWindowState>().open = true;
    world.resource_mut::<StoryWindowState>().open = true;
    world.resource_mut::<LeagueWindowState>().open = true;
    {
        let mut stack = world.resource_mut::<ModalStack>();
        open_query_for_newgrf_rename(&mut stack, "windows_shot");
        open_osk_for_query(&mut stack, "windows_shot");
        open_error_modal(&mut stack, "windows_shot error");
    }
    world.resource_mut::<QueryStringWindowState>().open = true;
    world.resource_mut::<ErrorDialogWindowState>().open = true;
    world.resource_mut::<OskWindowState>().open = true;

    if include_auxiliary {
        world
            .resource_mut::<SaveWindowState>()
            .open_in_mode(SaveWindowMode::Save, &save_dir);
        world.resource_mut::<StationCatalogPickerState>().open = Some(StationCatalogKind::Spec);

        world.resource_mut::<ToolbarState>().active_group = Some(ToolbarGroup::Rail);
        world.resource_mut::<UiToolState>().active_tool = Some(BuildMenuAction::RailStation);
        world.resource_mut::<BridgeBuildState>().pending = Some(PendingBridge {
            start: TileCoord::new(2, 2),
            end: TileCoord::new(6, 2),
            road: false,
        });
    }

    info!(
        "windows_shot: abriendo ALL FloatingWindowId ({}); auxiliares={include_auxiliary}",
        FloatingWindowId::ALL.len(),
    );
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use openttdrs_core::IncomePopup;
    use std::path::PathBuf;

    #[test]
    fn map_shot_camera_arguments_are_strict_and_reproducible() {
        assert_eq!(
            parse_map_shot_center(" 133 , 152 "),
            Some(TileCoord::new(133, 152))
        );
        assert_eq!(parse_map_shot_center("133"), None);
        assert_eq!(parse_map_shot_center("x,152"), None);
        assert_eq!(parse_map_shot_scale("0.75"), Some(0.75));
        assert_eq!(parse_map_shot_scale("0"), None);
        assert_eq!(parse_map_shot_scale("nan"), None);
        assert_eq!(
            map_shot_tool("ship_depot"),
            (Some(BuildMenuAction::ShipDepot), Some(ToolbarGroup::Water))
        );
        assert_eq!(
            map_shot_tool("ROAD_WAYPOINT"),
            (
                Some(BuildMenuAction::RoadWaypoint),
                Some(ToolbarGroup::Road)
            )
        );
        assert_eq!(map_shot_tool("unknown"), (None, None));
        assert_eq!(parse_map_shot_orientation("3"), Some(3));
        assert_eq!(parse_map_shot_orientation(" 0 "), Some(0));
        assert_eq!(parse_map_shot_orientation("4"), None);
        assert_eq!(parse_map_shot_orientation("-1"), None);
        assert_eq!(parse_map_shot_settle_frames("150"), Some(150));
        assert_eq!(parse_map_shot_settle_frames("39"), None);
        assert_eq!(parse_map_shot_settle_frames("901"), None);
    }

    #[test]
    fn window_shot_scale_updates_primary_camera_and_preserves_unspecified_state() {
        let mut world = World::new();
        world.insert_resource(SimWorld {
            state: GameState::new(64, 64),
            loaded_file: false,
            ottdmap_extras: None,
        });
        world.insert_resource(CameraVelocity(Vec2::new(3.0, 4.0)));
        let mut remap = crate::render::RemapMapVisualsPending::default();
        remap.request_full_and_sync_camera();
        world.insert_resource(remap);
        world.spawn((Window::default(), PrimaryWindow));
        let projection = || {
            Projection::Orthographic(OrthographicProjection {
                scale: 2.0,
                ..OrthographicProjection::default_2d()
            })
        };
        let primary = world.spawn((PrimaryGameCamera, projection())).id();
        let preview = world.spawn((MapPreviewCamera, projection())).id();

        assert_eq!(apply_window_shot_scale(&mut world, None), None);
        assert_eq!(world.resource::<CameraVelocity>().0, Vec2::new(3.0, 4.0));
        let remap = world.resource::<crate::render::RemapMapVisualsPending>();
        assert!(
            remap.is_pending()
                && remap.sync_camera_requested()
                && remap.is_full()
                && !remap.labels_dirty_requested()
        );
        let Projection::Orthographic(ortho) = world.get::<Projection>(primary).unwrap() else {
            panic!("primary projection changed type");
        };
        assert_eq!(ortho.scale, 2.0);

        for scale in [1.0, 2.0, 4.0, 8.0] {
            assert_eq!(
                apply_window_shot_scale(&mut world, Some(scale)),
                Some(scale)
            );
            let Projection::Orthographic(ortho) = world.get::<Projection>(primary).unwrap() else {
                panic!("primary projection changed type");
            };
            assert_eq!(ortho.scale, scale);
        }
        assert_eq!(world.resource::<CameraVelocity>().0, Vec2::ZERO);
        let remap = world.resource::<crate::render::RemapMapVisualsPending>();
        assert!(
            remap.is_pending()
                && remap.sync_camera_requested()
                && remap.is_full()
                && remap.labels_dirty_requested(),
            "una solicitud incremental de captura no puede rebajar una carga completa"
        );
        let Projection::Orthographic(ortho) = world.get::<Projection>(preview).unwrap() else {
            panic!("preview projection changed type");
        };
        assert_eq!(ortho.scale, 2.0);

        world
            .resource_mut::<crate::render::RemapMapVisualsPending>()
            .request_full();
        assert_eq!(
            apply_window_shot_scale(&mut world, Some(1000.0)),
            Some(20.0)
        );
        assert!(
            world
                .resource::<crate::render::RemapMapVisualsPending>()
                .is_full()
        );
    }

    #[test]
    fn clean_map_shot_profile_is_temporary_and_deterministic() {
        let mut prefs = ClientPreferences {
            show_debug_gizmos: true,
            show_diagnostics_overlay: true,
            show_pbs_reservations: false,
            show_link_graph_overlay: true,
            show_town_labels: true,
            show_station_labels: true,
            smoke_amount: 2,
            full_detail: false,
            transparency_opt: 0x55,
            invisibility_opt: 0xaa,
            full_animation: true,
            ..ClientPreferences::default()
        };
        let original = prefs.clone();
        let mut guard = MapShotPreferenceGuard::default();

        assert!(guard.apply_clean_profile(&mut prefs));
        assert!(!prefs.show_debug_gizmos);
        assert!(!prefs.show_diagnostics_overlay);
        assert!(prefs.show_pbs_reservations);
        assert!(!prefs.show_link_graph_overlay);
        assert!(!prefs.show_town_labels);
        assert!(!prefs.show_station_labels);
        assert_eq!(prefs.smoke_amount, 0);
        assert!(prefs.full_detail);
        let signs = crate::sprites::TransparencyOption::Signs.bit();
        assert_eq!(prefs.transparency_opt, signs);
        assert_eq!(prefs.invisibility_opt, signs);
        // La pausa de la captura, no este perfil, congela las animaciones.
        assert!(!prefs.full_animation);
        assert!(!guard.apply_clean_profile(&mut prefs));

        assert!(guard.restore(&mut prefs));
        assert_eq!(prefs, original);
        assert!(!guard.restore(&mut prefs));
    }

    #[test]
    fn clean_map_shot_hides_materialized_income_popups() {
        let mut world = World::new();
        let mut sim = SimWorld {
            state: GameState::new(4, 4),
            ..Default::default()
        };
        sim.state.runtime.pending_income_popups.push(IncomePopup {
            amount: 0,
            at: TileCoord::new(1, 1),
        });
        world.insert_resource(sim);
        world.insert_resource(crate::ui::font::HudUiFont(Handle::default()));

        world
            .run_system_once(crate::ui::hud::spawn_income_popups)
            .unwrap();
        let mut popup_visibility =
            world.query_filtered::<&Visibility, With<crate::ui::hud::IncomePopupText>>();
        assert!(
            popup_visibility
                .iter(&world)
                .all(|visibility| matches!(*visibility, Visibility::Visible)),
            "la sesión normal conserva el popup hasta que el perfil clean lo oculte"
        );

        let train = world.spawn((VehicleSprite(1), Visibility::Visible)).id();
        hide_clean_map_shot_dynamic_layers(&mut world, false);
        assert_eq!(world.get::<Visibility>(train), Some(&Visibility::Visible));
        assert!(
            popup_visibility
                .iter(&world)
                .all(|v| *v == Visibility::Hidden)
        );
        hide_clean_map_shot_dynamic_layers(&mut world, true);
        assert_eq!(world.get::<Visibility>(train), Some(&Visibility::Hidden));

        assert!(
            popup_visibility
                .iter(&world)
                .all(|visibility| matches!(*visibility, Visibility::Hidden)),
            "la captura clean no puede contaminar el raster estático con +$N"
        );
    }

    #[test]
    fn timetable_shot_hides_only_unpopulated_individual_slots() {
        let selected = Some(FloatingWindowId::Timetable);
        let slots = [Some(0), None];
        assert!(timetable_shot_instance_visible(
            selected,
            Some(&VehicleChainSlot(0)),
            &slots
        ));
        assert!(!timetable_shot_instance_visible(
            selected,
            Some(&VehicleChainSlot(1)),
            &slots
        ));
        assert!(!timetable_shot_instance_visible(
            selected,
            Some(&VehicleChainSlot(2)),
            &slots
        ));
        assert!(!timetable_shot_instance_visible(selected, None, &slots));
        let slots = [Some(0), Some(99)];
        assert!(timetable_shot_instance_visible(
            selected,
            Some(&VehicleChainSlot(0)),
            &slots
        ));
        assert!(timetable_shot_instance_visible(
            selected,
            Some(&VehicleChainSlot(1)),
            &slots
        ));
        // Capturas globales y otras clases conservan su comportamiento.
        assert!(timetable_shot_instance_visible(None, None, &[None, None]));
        assert!(timetable_shot_instance_visible(
            Some(FloatingWindowId::Orders),
            Some(&VehicleChainSlot(1)),
            &[None, None]
        ));
    }

    #[test]
    fn orders_shot_hides_only_unpopulated_individual_slots() {
        let selected = Some(FloatingWindowId::Orders);
        let slots = [Some(0), None];
        assert!(orders_shot_instance_visible(
            selected,
            Some(&VehicleChainSlot(0)),
            &slots
        ));
        assert!(!orders_shot_instance_visible(
            selected,
            Some(&VehicleChainSlot(1)),
            &slots
        ));
        assert!(!orders_shot_instance_visible(
            selected,
            Some(&VehicleChainSlot(2)),
            &slots
        ));
        assert!(!orders_shot_instance_visible(selected, None, &slots));
        assert!(orders_shot_instance_visible(
            Some(FloatingWindowId::Timetable),
            None,
            &[None, None]
        ));
    }

    #[test]
    fn orders_v1_shot_position_keeps_the_panel_inside_all_certified_viewports() {
        assert_eq!(
            orders_v1_shot_position(Vec2::new(1280.0, 720.0)),
            Vec2::new(888.0, 80.0)
        );
        assert_eq!(
            orders_v1_shot_position(Vec2::new(640.0, 360.0)),
            Vec2::new(248.0, 22.0)
        );
        assert_eq!(
            orders_v1_shot_position(Vec2::new(1920.0, 1080.0)),
            Vec2::new(1528.0, 80.0)
        );
        assert_eq!(
            orders_v1_shot_position(Vec2::new(960.0, 540.0)),
            Vec2::new(568.0, 80.0)
        );
    }

    #[test]
    fn windows_shot_covers_all_floating_ids() {
        assert_eq!(
            windows_shot_covered_ids(),
            FloatingWindowId::ALL,
            "actualizar windows_shot_covered_ids al añadir FloatingWindowId"
        );
    }

    #[test]
    fn parity_matrix_covers_every_window_exactly_once() {
        assert_eq!(WINDOW_PARITY_MATRIX.len(), FloatingWindowId::ALL.len());
        for id in FloatingWindowId::ALL {
            assert_eq!(
                WINDOW_PARITY_MATRIX
                    .iter()
                    .filter(|entry| entry.id == *id)
                    .count(),
                1,
                "la matriz debe contener exactamente una entrada para {id:?}"
            );
        }
    }

    #[test]
    fn upstream_entries_name_their_reference() {
        for entry in WINDOW_PARITY_MATRIX {
            if entry.kind == WindowParityKind::Upstream {
                assert!(!entry.family.is_empty());
                assert!(entry.upstream_source.ends_with(".cpp"));
                assert!(!entry.upstream_window.is_empty());
            }
            if let Some(parent) = entry.parent {
                assert_ne!(parent, entry.id);
                assert!(FloatingWindowId::ALL.contains(&parent));
            }
        }
    }

    #[test]
    fn reference_geometry_points_to_inventory_and_has_unique_variants() {
        for (index, geometry) in WINDOW_REFERENCE_GEOMETRY.iter().enumerate() {
            assert!(FloatingWindowId::ALL.contains(&geometry.id));
            assert!(!geometry.variant.is_empty());
            assert!(geometry.width.is_none_or(|value| value > 0));
            assert!(geometry.height.is_none_or(|value| value > 0));
            assert!(
                !WINDOW_REFERENCE_GEOMETRY[..index]
                    .iter()
                    .any(|other| other.id == geometry.id && other.variant == geometry.variant)
            );
            let _placement = geometry.placement;
        }
    }

    #[test]
    fn industry_geometry_fits_its_fixed_preview_without_clipping_details() {
        let geometry = reference_geometry_primary(FloatingWindowId::Industry)
            .expect("Industry must have reference geometry");
        assert_eq!(geometry.width, Some(340));
        assert_eq!(geometry.height, None, "details must determine the height");
    }

    #[test]
    fn individual_shot_ids_use_stable_storage_keys() {
        assert_eq!(
            window_id_by_storage_key("Vehicle"),
            Some(FloatingWindowId::Vehicle)
        );
        assert_eq!(
            window_id_by_storage_key("orders"),
            Some(FloatingWindowId::Orders)
        );
        assert_eq!(window_id_by_storage_key("does-not-exist"), None);
    }

    #[test]
    fn depot_shot_kind_selects_ship_and_falls_back_to_any() {
        assert_eq!(
            parse_window_shot_depot_kind(Some("ship")),
            WindowShotDepotKind::Ship
        );
        assert_eq!(
            parse_window_shot_depot_kind(Some("RAIL")),
            WindowShotDepotKind::Rail
        );
        assert_eq!(
            parse_window_shot_depot_kind(Some("unknown")),
            WindowShotDepotKind::Any
        );
        assert_eq!(parse_window_shot_depot_kind(None), WindowShotDepotKind::Any);
    }

    #[test]
    fn shot_ui_scale_is_finite_and_bounded() {
        assert_eq!(parse_shot_ui_scale("1"), Some(1.0));
        assert_eq!(parse_shot_ui_scale("2.0"), Some(2.0));
        assert_eq!(parse_shot_ui_scale("0"), None);
        assert_eq!(parse_shot_ui_scale("NaN"), None);
        assert_eq!(parse_shot_ui_scale("5"), None);
    }

    #[test]
    fn town_authority_shot_state_defaults_and_accepts_known_variants() {
        assert_eq!(
            parse_town_authority_shot_state(None),
            TownAuthorityShotState::Normal
        );
        assert_eq!(
            parse_town_authority_shot_state(Some("no-funds")),
            TownAuthorityShotState::NoFunds
        );
        assert_eq!(
            parse_town_authority_shot_state(Some("unavailable")),
            TownAuthorityShotState::Unavailable
        );
        assert_eq!(
            parse_town_authority_shot_state(Some("invalid")),
            TownAuthorityShotState::Normal
        );
    }

    #[test]
    fn machine_readable_matrix_contains_inventory_and_geometry() {
        let json = window_parity_matrix_json();
        assert!(json.starts_with("{\n  \"schema_version\": 2,"));
        for id in FloatingWindowId::ALL {
            assert!(json.contains(&format!("\"id\":{:?}", id.storage_key())));
            assert!(json.contains(&format!("\"rust_impl\":{:?}", window_rust_impl(*id))));
        }
        assert!(json.contains("\"variant\":\"train\""));
        assert!(json.contains("\"placement\":\"center\""));
        assert!(json.contains("\"missing_captures\""));
        assert!(json.contains("\"known_gaps\""));
        assert!(json.contains("\"window_key\""));
        assert!(json.contains("\"states\":[\"normal\",\"pressed\",\"disabled\""));
        assert!(json.contains("docs/parity/screenshots/1920x1080/window_Town_2x.png"));
    }

    #[test]
    fn capture_matrix_covers_supported_resolutions_and_scales() {
        let id = FloatingWindowId::Station;
        assert_eq!(
            window_capture_path(id, 1280, 720, 1),
            "docs/parity/screenshots/1280x720/window_Station_1x.png"
        );
        assert_eq!(
            window_capture_path(id, 1920, 1080, 2),
            "docs/parity/screenshots/1920x1080/window_Station_2x.png"
        );
        assert!(window_visual_states(id).contains(&"resized"));
        assert!(window_visual_states(FloatingWindowId::ErrorDialog).contains(&"modal"));
    }

    #[test]
    fn every_window_links_existing_rust_impl() {
        let src_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        for id in FloatingWindowId::ALL {
            let rel = window_rust_impl(*id);
            let path = src_root.join(rel);
            assert!(
                path.is_file(),
                "rust_impl de {id:?} no existe: {} ({rel})",
                path.display()
            );
        }
    }

    #[test]
    fn capture_absence_is_tracked_with_issue_not_silently() {
        for id in FloatingWindowId::ALL {
            let stem = window_capture_stem(*id);
            let capture_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../docs/parity/screenshots/1280x720")
                .join(format!("{stem}.png"));
            if capture_path.is_file() && capture_is_pending(*id).is_none() {
                assert!(
                    capture_is_pending(*id).is_none(),
                    "captura de {id:?} existe pero sigue en pending"
                );
            } else {
                let issue = capture_is_pending(*id)
                    .expect("ausencia de captura debe citar un issue abierto de seguimiento");
                assert!(issue >= 240, "issue de captura inválido: {issue}");
                let gaps = window_known_gaps(*id);
                assert!(
                    gaps.iter()
                        .any(|g| g.category == "capture" && g.issue == issue),
                    "known_gaps debe incluir capture→#{issue} para {id:?}"
                );
            }
        }
    }

    #[test]
    fn window_key_singleton_matches_class() {
        for id in FloatingWindowId::ALL {
            let key = WindowKey::singleton(*id);
            assert_eq!(key.class(), *id);
            assert_eq!(key.instance, 0);
        }
    }

    #[test]
    fn parent_child_matrix_covers_vehicle_and_depot_chains() {
        let vehicle_children = window_child_ids(FloatingWindowId::Vehicle);
        for expected in [
            FloatingWindowId::VehicleDetails,
            FloatingWindowId::Timetable,
            FloatingWindowId::Orders,
            FloatingWindowId::Refit,
        ] {
            assert!(
                vehicle_children.contains(&expected),
                "Vehicle debe listar hijo {expected:?}"
            );
        }
        assert_eq!(
            window_child_ids(FloatingWindowId::Orders),
            vec![FloatingWindowId::DestinationPicker]
        );
        assert_eq!(
            window_child_ids(FloatingWindowId::Depot),
            vec![FloatingWindowId::BuyVehicle]
        );
        let descendants = window_descendant_ids(FloatingWindowId::Vehicle);
        assert!(descendants.contains(&FloatingWindowId::DestinationPicker));
        assert!(!descendants.contains(&FloatingWindowId::Vehicle));
    }

    #[test]
    fn geometry_gap_only_for_classes_without_descriptor() {
        assert!(
            window_known_gaps(FloatingWindowId::Town)
                .iter()
                .all(|g| g.category != "geometry")
        );
        assert!(
            window_known_gaps(FloatingWindowId::Finances)
                .iter()
                .all(|g| g.category != "geometry")
        );
        assert!(
            window_known_gaps(FloatingWindowId::DevConsole)
                .iter()
                .any(|g| g.category == "geometry" && g.issue == 243)
        );
        let geo = reference_geometry_primary(FloatingWindowId::NewGrf).expect("NewGrf");
        assert_eq!(geo.placement, ReferencePlacement::Center);
        assert_eq!(geo.width, Some(300));
        assert_eq!(geo.resize_step, Some((1, 1)));
    }

    #[test]
    fn vehicle_family_inventory_is_in_parity_matrix() {
        for id in VEHICLE_FAMILY_WINDOW_IDS {
            assert!(
                WINDOW_PARITY_MATRIX.iter().any(|e| e.id == *id),
                "familia vehículo falta en matriz: {id:?}"
            );
            assert!(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("src")
                    .join(window_rust_impl(*id))
                    .is_file(),
                "rust_impl de familia vehículo ausente: {id:?}"
            );
        }
        let train = reference_geometry_for_vehicle_kind(
            FloatingWindowId::Vehicle,
            openttdrs_core::VehicleKind::Train,
        )
        .expect("train");
        let road = reference_geometry_for_vehicle_kind(
            FloatingWindowId::Vehicle,
            openttdrs_core::VehicleKind::Truck,
        )
        .expect("road");
        assert_eq!(train.height, Some(134));
        assert_eq!(road.height, Some(116));
    }

    #[test]
    fn visual_regression_family_replaces_the_legacy_capture_gap() {
        assert_eq!(VISUAL_REGRESSION_WINDOW_IDS.len(), 6);
        for id in VISUAL_REGRESSION_WINDOW_IDS {
            assert!(VEHICLE_FAMILY_WINDOW_IDS.contains(id) || WORLD_FAMILY_WINDOW_IDS.contains(id));
            assert_eq!(capture_is_pending(*id), Some(297));
            assert_eq!(
                window_known_gaps(*id),
                &[WindowKnownGap {
                    category: "capture",
                    issue: 297,
                }]
            );
        }
    }

    #[test]
    fn construction_visual_regression_family_replaces_its_legacy_capture_gap() {
        assert_eq!(
            CONSTRUCTION_VISUAL_REGRESSION_WINDOW_IDS,
            CONSTRUCTION_FAMILY_WINDOW_IDS
        );
        for id in CONSTRUCTION_VISUAL_REGRESSION_WINDOW_IDS {
            assert_eq!(capture_is_pending(*id), Some(299));
            assert_eq!(
                window_known_gaps(*id),
                &[WindowKnownGap {
                    category: "capture",
                    issue: 299,
                }]
            );
        }
    }

    #[test]
    fn construction_family_inventory_is_in_parity_matrix() {
        for id in CONSTRUCTION_FAMILY_WINDOW_IDS {
            assert!(
                WINDOW_PARITY_MATRIX.iter().any(|e| e.id == *id),
                "familia construction falta en matriz: {id:?}"
            );
            assert!(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("src")
                    .join(window_rust_impl(*id))
                    .is_file(),
                "rust_impl de familia construction ausente: {id:?}"
            );
            assert!(
                reference_geometry_primary(*id).is_some(),
                "familia construction sin geometría primary: {id:?}"
            );
        }
    }

    #[test]
    fn construction_family_known_gaps_are_capture_only() {
        for id in CONSTRUCTION_FAMILY_WINDOW_IDS {
            let gaps = window_known_gaps(*id);
            assert_eq!(
                gaps,
                &[WindowKnownGap {
                    category: "capture",
                    issue: 299,
                }],
                "familia construction debe ser solo capture→#299: {id:?}"
            );
            assert!(
                gaps.iter()
                    .all(|g| g.category != "lifecycle" && g.category != "geometry"),
                "sin lifecycle→#242 ni geometry→#243 para {id:?}"
            );
        }
    }

    #[test]
    fn world_family_inventory_is_in_parity_matrix() {
        for id in WORLD_FAMILY_WINDOW_IDS {
            assert!(
                WINDOW_PARITY_MATRIX.iter().any(|e| e.id == *id),
                "familia world falta en matriz: {id:?}"
            );
            assert!(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("src")
                    .join(window_rust_impl(*id))
                    .is_file(),
                "rust_impl de familia world ausente: {id:?}"
            );
            assert!(
                reference_geometry_primary(*id).is_some(),
                "familia world sin geometría primary: {id:?}"
            );
        }
        let station = reference_geometry_primary(FloatingWindowId::Station).expect("Station");
        assert_eq!(station.width, Some(249));
        assert_eq!(station.height, Some(117));
    }

    #[test]
    fn world_family_known_gaps_are_capture_only() {
        for id in WORLD_FAMILY_WINDOW_IDS {
            let gaps = window_known_gaps(*id);
            let issue = if VISUAL_REGRESSION_WINDOW_IDS.contains(id) {
                297
            } else if WORLD_VEHICLES_VISUAL_REGRESSION_WINDOW_IDS.contains(id) {
                302
            } else {
                240
            };
            assert_eq!(
                gaps,
                &[WindowKnownGap {
                    category: "capture",
                    issue,
                }],
                "familia world debe ser solo capture: {id:?}"
            );
            assert!(
                gaps.iter()
                    .all(|g| g.category != "lifecycle" && g.category != "geometry"),
                "sin lifecycle→#242 ni geometry→#243 para {id:?}"
            );
        }
    }

    #[test]
    fn world_family_parent_child_matrix() {
        assert_eq!(
            window_child_ids(FloatingWindowId::Town),
            vec![FloatingWindowId::TownAuthority]
        );
        assert_eq!(
            window_child_ids(FloatingWindowId::Industry),
            vec![FloatingWindowId::IndustryProduction]
        );
        assert!(
            window_descendant_ids(FloatingWindowId::Town)
                .contains(&FloatingWindowId::TownAuthority)
        );
    }

    #[test]
    fn economy_family_graph_classes_are_distinct() {
        assert!(ECONOMY_FAMILY_WINDOW_IDS.contains(&FloatingWindowId::GraphIncome));
        assert!(ECONOMY_FAMILY_WINDOW_IDS.contains(&FloatingWindowId::GraphOperatingProfit));
        assert!(ECONOMY_FAMILY_WINDOW_IDS.contains(&FloatingWindowId::GraphCompanyValue));
        assert!(ECONOMY_FAMILY_WINDOW_IDS.contains(&FloatingWindowId::CompanyView));
        assert!(
            !ECONOMY_FAMILY_WINDOW_IDS
                .iter()
                .any(|id| id.storage_key() == "Graphs")
        );
        assert_eq!(
            crate::ui::graph_window::GraphKind::Income.window_id(),
            FloatingWindowId::GraphIncome
        );
        assert_eq!(
            crate::ui::graph_window::GraphKind::OperatingProfit.window_id(),
            FloatingWindowId::GraphOperatingProfit
        );
        assert_eq!(
            crate::ui::graph_window::GraphKind::CompanyValue.window_id(),
            FloatingWindowId::GraphCompanyValue
        );
    }

    #[test]
    fn economy_family_inventory_is_in_parity_matrix() {
        for id in ECONOMY_FAMILY_WINDOW_IDS {
            assert!(
                WINDOW_PARITY_MATRIX.iter().any(|e| e.id == *id),
                "familia economy falta en matriz: {id:?}"
            );
            assert!(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("src")
                    .join(window_rust_impl(*id))
                    .is_file(),
                "rust_impl de familia economy ausente: {id:?}"
            );
            assert!(
                reference_geometry_primary(*id).is_some(),
                "familia economy sin geometría primary: {id:?}"
            );
        }
        let finances = reference_geometry_primary(FloatingWindowId::Finances).expect("Finances");
        assert_eq!(finances.placement, ReferencePlacement::Auto);
        assert_eq!(finances.width, None);
        assert_eq!(finances.height, None);
        let subsidy = reference_geometry_primary(FloatingWindowId::SubsidyList).expect("Subsidy");
        assert_eq!(subsidy.width, Some(500));
        assert_eq!(subsidy.height, Some(127));
    }

    #[test]
    fn economy_family_known_gaps_are_capture_only() {
        for id in ECONOMY_FAMILY_WINDOW_IDS {
            let gaps = window_known_gaps(*id);
            assert_eq!(
                gaps,
                &[WindowKnownGap {
                    category: "capture",
                    issue: 300,
                }],
                "familia economy debe ser solo capture→#300: {id:?}"
            );
            assert!(
                gaps.iter()
                    .all(|g| g.category != "lifecycle" && g.category != "geometry"),
                "sin lifecycle→#242 ni geometry→#243 para {id:?}"
            );
        }
    }

    #[test]
    fn economy_visual_regression_family_replaces_its_legacy_capture_gap() {
        assert_eq!(
            ECONOMY_VISUAL_REGRESSION_WINDOW_IDS,
            ECONOMY_FAMILY_WINDOW_IDS
        );
        for id in ECONOMY_VISUAL_REGRESSION_WINDOW_IDS {
            assert_eq!(capture_is_pending(*id), Some(300));
            assert_eq!(
                window_known_gaps(*id),
                &[WindowKnownGap {
                    category: "capture",
                    issue: 300,
                }]
            );
        }
    }

    #[test]
    fn settings_family_inventory_is_in_parity_matrix() {
        for id in SETTINGS_FAMILY_WINDOW_IDS {
            assert!(
                WINDOW_PARITY_MATRIX.iter().any(|e| e.id == *id),
                "familia settings falta en matriz: {id:?}"
            );
            assert!(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("src")
                    .join(window_rust_impl(*id))
                    .is_file(),
                "rust_impl de familia settings ausente: {id:?}"
            );
            assert!(
                reference_geometry_primary(*id).is_some(),
                "familia settings sin geometría primary: {id:?}"
            );
        }
        let cheat = reference_geometry_primary(FloatingWindowId::CheatWindow).expect("Cheat");
        assert_eq!(cheat.placement, ReferencePlacement::Auto);
        assert_eq!(cheat.width, None);
        assert!(!SETTINGS_FAMILY_WINDOW_IDS.contains(&FloatingWindowId::DevConsole));
        assert!(!SETTINGS_FAMILY_WINDOW_IDS.contains(&FloatingWindowId::TileInspector));
    }

    #[test]
    fn settings_family_known_gaps_are_capture_only() {
        for id in SETTINGS_FAMILY_WINDOW_IDS {
            let gaps = window_known_gaps(*id);
            assert_eq!(
                gaps,
                &[WindowKnownGap {
                    category: "capture",
                    issue: 301,
                }],
                "familia settings debe ser solo capture→#301: {id:?}"
            );
            assert!(
                gaps.iter()
                    .all(|g| g.category != "lifecycle" && g.category != "geometry"),
                "sin lifecycle→#242 ni geometry→#243 para {id:?}"
            );
        }
    }

    #[test]
    fn dialogs_family_inventory_is_in_parity_matrix() {
        for id in DIALOGS_FAMILY_WINDOW_IDS {
            assert!(
                WINDOW_PARITY_MATRIX.iter().any(|e| e.id == *id),
                "familia dialogs falta en matriz: {id:?}"
            );
            assert!(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("src")
                    .join(window_rust_impl(*id))
                    .is_file(),
                "rust_impl de familia dialogs ausente: {id:?}"
            );
            assert!(
                reference_geometry_primary(*id).is_some(),
                "familia dialogs sin geometría primary: {id:?}"
            );
            assert_eq!(
                WINDOW_PARITY_MATRIX
                    .iter()
                    .find(|e| e.id == *id)
                    .map(|e| e.family),
                Some("dialogs"),
                "familia matriz debe ser dialogs: {id:?}"
            );
        }
    }

    #[test]
    fn dialogs_family_known_gaps_are_capture_only() {
        for id in DIALOGS_FAMILY_WINDOW_IDS {
            let gaps = window_known_gaps(*id);
            assert_eq!(
                gaps,
                &[WindowKnownGap {
                    category: "capture",
                    issue: 301,
                }],
                "familia dialogs debe ser solo capture→#301: {id:?}"
            );
        }
    }

    #[test]
    fn settings_dialogs_visual_regression_family_replaces_its_legacy_capture_gap() {
        assert_eq!(
            SETTINGS_DIALOGS_VISUAL_REGRESSION_WINDOW_IDS.len(),
            SETTINGS_FAMILY_WINDOW_IDS.len() + DIALOGS_FAMILY_WINDOW_IDS.len()
        );
        for id in SETTINGS_DIALOGS_VISUAL_REGRESSION_WINDOW_IDS {
            assert!(
                SETTINGS_FAMILY_WINDOW_IDS.contains(id) || DIALOGS_FAMILY_WINDOW_IDS.contains(id)
            );
            assert_eq!(capture_is_pending(*id), Some(301));
            assert_eq!(
                window_known_gaps(*id),
                &[WindowKnownGap {
                    category: "capture",
                    issue: 301,
                }]
            );
        }
    }

    #[test]
    fn world_vehicles_visual_regression_family_replaces_its_legacy_capture_gap() {
        assert_eq!(WORLD_VEHICLES_VISUAL_REGRESSION_WINDOW_IDS.len(), 16);
        for id in WORLD_VEHICLES_VISUAL_REGRESSION_WINDOW_IDS {
            assert!(WINDOW_PARITY_MATRIX.iter().any(|entry| entry.id == *id));
            assert_eq!(capture_is_pending(*id), Some(302));
            assert_eq!(
                window_known_gaps(*id),
                &[WindowKnownGap {
                    category: "capture",
                    issue: 302,
                }]
            );
        }
    }
}
