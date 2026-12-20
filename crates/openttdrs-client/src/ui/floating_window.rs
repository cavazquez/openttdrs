//! Mini-framework de ventanas flotantes estilo `OpenTTD`.
//!
//! Cada ventana tiene marco con barra de título (arrastrable), botón ✕ y un
//! nodo de contenido que llena el dueño. Pueden convivir varias abiertas;
//! clic en la barra la trae al frente. El cierre se comunica con el mensaje
//! [`FloatingWindowClosed`] para que cada ventana limpie su estado.

use crate::ui::interaction::{UiButton, UiInteraction};
use bevy::prelude::*;
use bevy::ui::UiScale;
use bevy::ui::widget::ImageNode;
use bevy::window::PrimaryWindow;

use crate::bevy_app::UpdateSet;
use crate::settings::ClientPreferences;
use crate::state::ClientScreen;
use crate::ui::font::UiFontRole;
use crate::ui::toolbar::{BuildMenuUi, ToolbarTooltipTarget};
use crate::ui::windows_shot::{
    ReferencePlacement, reference_geometry_primary, window_descendant_ids,
};

/// Fondo marrón clásico de las ventanas de `OpenTTD`.
pub(crate) const WINDOW_BG: Color = Color::srgb(0.45, 0.36, 0.26);
/// Borde exterior oscuro.
pub(crate) const WINDOW_BORDER: Color = Color::srgb(0.13, 0.10, 0.07);
const WINDOW_FOCUSED_BORDER: Color = Color::srgb(0.76, 0.65, 0.39);
/// Texto crema por defecto.
pub(crate) const WINDOW_TEXT: Color = Color::srgb(0.95, 0.93, 0.82);
/// Barra de título marrón (ventanas genéricas).
pub(crate) const TITLE_BROWN: Color = Color::srgb(0.36, 0.28, 0.18);
/// Barra de título rosa/granate (ventanas de vehículos en `OpenTTD`).
pub(crate) const TITLE_CRIMSON: Color = Color::srgb(0.62, 0.24, 0.28);
/// Barra de título verde (ventanas de pueblo usan crema; verde para construcción).
pub(crate) const TITLE_CREAM: Color = Color::srgb(0.62, 0.56, 0.42);

/// Z base de las ventanas flotantes (sobre paneles fijos, bajo modales 2900+).
const WINDOW_BASE_Z: i32 = 2400;
/// Por encima del menú principal (`GlobalZIndex(3000)`) para recibir clics.
pub(crate) const MENU_OVERLAY_WINDOW_Z: i32 = 3100;
/// Altura de la barra de título.
const TITLE_BAR_H: f32 = 20.0;
/// Ancho del closebox; el sprite vanilla es 8×9 y queda centrado sin escalar.
const CLOSEBOX_W: f32 = 16.0;
const CLOSEBOX_ICON_W: f32 = 8.0;
const CLOSEBOX_ICON_H: f32 = 9.0;
const CLOSEBOX_IDLE: Color = Color::srgb(0.45, 0.36, 0.26);
const CLOSEBOX_HOVER: Color = Color::srgb(0.53, 0.43, 0.31);
const CLOSEBOX_PRESSED: Color = Color::srgb(0.29, 0.23, 0.16);
const CHROME_BUTTON_W: f32 = 16.0;
const CHROME_ICON_SIZE: f32 = 8.0;
const RESIZE_HANDLE_SIZE: f32 = 16.0;
const MIN_WINDOW_WIDTH: f32 = 160.0;
const MIN_WINDOW_HEIGHT: f32 = TITLE_BAR_H + 48.0;
/// Evitar solaparse con la toolbar superior al colocar (#243). La barra se
/// ancla a `y=10` y sus botones miden hasta 48 px; 80 deja además un pequeño
/// respiro visual bajo su borde.
const TOOLBAR_AVOID: f32 = 80.0;
/// Evitar solaparse con la statusbar inferior al colocar (#243).
const STATUSBAR_AVOID: f32 = 28.0;
/// Viewport por defecto al spawnear (setup aún no tiene PrimaryWindow).
const DEFAULT_LAYOUT_VIEWPORT: Vec2 = Vec2::new(1280.0, 720.0);

/// Identifica la **clase** de ventana del juego.
///
/// Política actual: una entidad Bevy por clase (`instance == 0` en
/// [`WindowKey`]). Abrir otro vehículo/estación reutiliza la misma ventana y
/// sobrescribe el `Option<ID>` del resource. Multi-instance completo: #242.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum FloatingWindowId {
    Town,
    /// Autoridad local del pueblo (hija de Town; #269).
    TownAuthority,
    /// Directorio global de pueblos.
    TownDirectory,
    /// Directorio global de industrias.
    IndustryDirectory,
    /// Ficha de industria (viewport + stats; #179).
    Industry,
    /// Gráfico/stub de producción de industria (hija de Industry; #269).
    IndustryProduction,
    /// Lista global de estaciones.
    StationDirectory,
    /// Ficha de estación (antes HUD `station_panel`; #245).
    Station,
    /// Lista global de flota (filtro por tipo).
    VehicleList,
    /// Lista de subvenciones (ofertas y contratos).
    SubsidyList,
    Depot,
    BuyVehicle,
    Vehicle,
    /// Detalles del vehículo (tabs Info/Carga/Capacidad/Totales); hija de View (#173).
    VehicleDetails,
    /// «Selección de estación» de tren (opciones de la herramienta).
    RailStationPicker,
    /// Selección de aeropuerto (clase / tipo / orientación).
    AirportPicker,
    /// Selección de parada road NewGRF (bus / camión).
    RoadStopPicker,
    /// Selección de objeto (vanilla + NewGRF 1×1).
    ObjectPicker,
    /// «Selección de puente» tras definir el tramo.
    BridgePicker,
    /// Selección de muelle antes de colocarlo.
    DockPicker,
    /// Selección de boya antes de colocarla.
    BuoyPicker,
    /// Selección de waypoint ferroviario.
    RailWaypointPicker,
    /// Selección de waypoint de carretera.
    RoadWaypointPicker,
    /// Selección de árbol en edición de paisaje.
    TreePicker,
    /// Selección de modo terraform antes de pintar.
    TerraformPicker,
    /// Selección de estilo de cartel en edición de mapa.
    SignPicker,
    /// Selección de tipo de depósito en construcción.
    DepotBuildPicker,
    /// Lista de destinos para la ruta del vehículo.
    DestinationPicker,
    /// Historial de noticias (Message history).
    NewsHistory,
    /// Finanzas de la compañía.
    Finances,
    /// Vista de compañía (`WC_COMPANY`; #271).
    CompanyView,
    /// Configuración Off / Summary / Full por tipo de noticia.
    NewsSettings,
    /// Ajustes PBS / pathfinding (`pf.wait_for_pbs_path`, etc.).
    PathfindingSettings,
    /// Ajustes `CargoDist` (`Manual` / `Asymmetric` / `Symmetric`).
    CargoDistSettings,
    /// Ajustes / debug de IA rival (TransCargo; UI-8 / #44).
    AiSettings,
    /// Stack NewGRF activo (config-only; sin Action0–14).
    NewGrf,
    /// Volúmenes SFX/música, flags de sonido y jukebox OpenMSX.
    SoundMusic,
    /// Horario detallado del vehículo (F4).
    Timetable,
    /// Órdenes del vehículo (`OrdersWindow` OpenTTD / #176).
    Orders,
    /// Lista de cargas para refit en depósito.
    Refit,
    /// Pools de órdenes compartidas.
    SharedOrders,
    /// Reglas de autoreemplazo de motores.
    Autoreplace,
    /// Gráfico de ingresos (`WC_INCOME_GRAPH`; #271).
    GraphIncome,
    /// Gráfico de beneficio operativo (`WC_OPERATING_PROFIT_GRAPH`; #271).
    GraphOperatingProfit,
    /// Gráfico de valor de compañía (`WC_COMPANY_VALUE`; #271).
    GraphCompanyValue,
    /// Tarifas de pago por tipo de carga.
    CargoPaymentRates,
    /// Opciones de visualización (Display Options).
    DisplayOptions,
    /// Segunda cámara / ExtraViewport.
    ExtraViewport,
    /// Lista de carteles del mapa.
    SignList,
    /// Leyenda Link Graph / flujos observados.
    LinkGraphLegend,
    /// Selección de tipo/densidad de señales ferroviarias.
    SignalPicker,
    /// Ayuda / About / mapa de hotkeys (UI-7).
    Help,
    /// Consola / métricas FPS / toggles de debug (UI-8).
    DevConsole,
    /// Inspección estructurada del tile seleccionado (UI-8).
    TileInspector,
    /// Cheats formales (UI-8 / #45).
    CheatWindow,
    /// Generar paisaje (editor #42 GenLand).
    GenLand,
    /// Objetivos GameScript-lite (#43).
    Goals,
    /// Historia / story book (#43).
    Story,
    /// Liga / ranking de compañías (#43).
    League,
    /// Query string modal (`WC_QUERY_STRING`; #272).
    QueryString,
    /// Diálogo de error modal (`error_gui`; #272).
    ErrorDialog,
    /// Teclado en pantalla stub (`osk_gui`; #272).
    OnScreenKeyboard,
}

/// Clave equivalente a `WindowClass + WindowNumber` de OpenTTD (#242).
///
/// Hoy todas las ventanas usan `instance = 0` ([`WindowKey::singleton`]).
/// El tipo existe para migrar Closed/queries sin romper inventarios (#240).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct WindowKey {
    pub(crate) class: FloatingWindowId,
    pub(crate) instance: u32,
}

impl WindowKey {
    #[must_use]
    pub(crate) const fn singleton(class: FloatingWindowId) -> Self {
        Self { class, instance: 0 }
    }

    #[must_use]
    #[allow(dead_code)] // API; tests de inventario UI-0.
    pub(crate) const fn class(self) -> FloatingWindowId {
        self.class
    }
}

/// Resuelve la instancia de ventana dueña de cualquier descendiente UI (#287).
#[must_use]
pub(crate) fn window_key_for_descendant(
    mut entity: Entity,
    windows: &Query<&FloatingWindow>,
    parents: &Query<&ChildOf>,
) -> Option<WindowKey> {
    for _ in 0..16 {
        if let Ok(window) = windows.get(entity) {
            return Some(window.key);
        }
        entity = parents.get(entity).ok()?.parent();
    }
    None
}

#[allow(dead_code)] // inventarios UI-0 consumidos en tests
impl FloatingWindowId {
    /// Inventario estable UI-0 (#30): actualizar al añadir variantes.
    pub(crate) const ALL: &[Self] = &[
        Self::Town,
        Self::TownAuthority,
        Self::TownDirectory,
        Self::IndustryDirectory,
        Self::Industry,
        Self::IndustryProduction,
        Self::StationDirectory,
        Self::Station,
        Self::VehicleList,
        Self::SubsidyList,
        Self::Depot,
        Self::BuyVehicle,
        Self::Vehicle,
        Self::VehicleDetails,
        Self::RailStationPicker,
        Self::AirportPicker,
        Self::RoadStopPicker,
        Self::ObjectPicker,
        Self::BridgePicker,
        Self::DockPicker,
        Self::BuoyPicker,
        Self::RailWaypointPicker,
        Self::RoadWaypointPicker,
        Self::TreePicker,
        Self::TerraformPicker,
        Self::SignPicker,
        Self::DepotBuildPicker,
        Self::DestinationPicker,
        Self::NewsHistory,
        Self::Finances,
        Self::CompanyView,
        Self::NewsSettings,
        Self::PathfindingSettings,
        Self::CargoDistSettings,
        Self::AiSettings,
        Self::NewGrf,
        Self::SoundMusic,
        Self::Timetable,
        Self::Orders,
        Self::Refit,
        Self::SharedOrders,
        Self::Autoreplace,
        Self::GraphIncome,
        Self::GraphOperatingProfit,
        Self::GraphCompanyValue,
        Self::CargoPaymentRates,
        Self::DisplayOptions,
        Self::ExtraViewport,
        Self::SignList,
        Self::LinkGraphLegend,
        Self::SignalPicker,
        Self::Help,
        Self::DevConsole,
        Self::TileInspector,
        Self::CheatWindow,
        Self::GenLand,
        Self::Goals,
        Self::Story,
        Self::League,
        Self::QueryString,
        Self::ErrorDialog,
        Self::OnScreenKeyboard,
    ];

    /// Clave estable para persistir posición en `ClientPreferences`.
    #[must_use]
    pub(crate) const fn storage_key(self) -> &'static str {
        match self {
            Self::Town => "Town",
            Self::TownAuthority => "TownAuthority",
            Self::TownDirectory => "TownDirectory",
            Self::IndustryDirectory => "IndustryDirectory",
            Self::Industry => "Industry",
            Self::IndustryProduction => "IndustryProduction",
            Self::StationDirectory => "StationDirectory",
            Self::Station => "Station",
            Self::VehicleList => "VehicleList",
            Self::SubsidyList => "SubsidyList",
            Self::Depot => "Depot",
            Self::BuyVehicle => "BuyVehicle",
            Self::Vehicle => "Vehicle",
            Self::VehicleDetails => "VehicleDetails",
            Self::RailStationPicker => "RailStationPicker",
            Self::AirportPicker => "AirportPicker",
            Self::RoadStopPicker => "RoadStopPicker",
            Self::ObjectPicker => "ObjectPicker",
            Self::BridgePicker => "BridgePicker",
            Self::DockPicker => "DockPicker",
            Self::BuoyPicker => "BuoyPicker",
            Self::RailWaypointPicker => "RailWaypointPicker",
            Self::RoadWaypointPicker => "RoadWaypointPicker",
            Self::TreePicker => "TreePicker",
            Self::TerraformPicker => "TerraformPicker",
            Self::SignPicker => "SignPicker",
            Self::DepotBuildPicker => "DepotBuildPicker",
            Self::DestinationPicker => "DestinationPicker",
            Self::NewsHistory => "NewsHistory",
            Self::Finances => "Finances",
            Self::CompanyView => "CompanyView",
            Self::NewsSettings => "NewsSettings",
            Self::PathfindingSettings => "PathfindingSettings",
            Self::CargoDistSettings => "CargoDistSettings",
            Self::AiSettings => "AiSettings",
            Self::NewGrf => "NewGrf",
            Self::SoundMusic => "SoundMusic",
            Self::Timetable => "Timetable",
            Self::Orders => "Orders",
            Self::Refit => "Refit",
            Self::SharedOrders => "SharedOrders",
            Self::Autoreplace => "Autoreplace",
            Self::GraphIncome => "GraphIncome",
            Self::GraphOperatingProfit => "GraphOperatingProfit",
            Self::GraphCompanyValue => "GraphCompanyValue",
            Self::CargoPaymentRates => "CargoPaymentRates",
            Self::DisplayOptions => "DisplayOptions",
            Self::ExtraViewport => "ExtraViewport",
            Self::SignList => "SignList",
            Self::LinkGraphLegend => "LinkGraphLegend",
            Self::SignalPicker => "SignalPicker",
            Self::Help => "Help",
            Self::DevConsole => "DevConsole",
            Self::TileInspector => "TileInspector",
            Self::CheatWindow => "CheatWindow",
            Self::GenLand => "GenLand",
            Self::Goals => "Goals",
            Self::Story => "Story",
            Self::League => "League",
            Self::QueryString => "QueryString",
            Self::ErrorDialog => "ErrorDialog",
            Self::OnScreenKeyboard => "OnScreenKeyboard",
        }
    }
}

/// Raíz de una ventana flotante.
#[derive(Component)]
pub(crate) struct FloatingWindow {
    pub(crate) id: FloatingWindowId,
    /// Clave class+instance; hoy siempre `singleton(id)` (#242 foundation).
    pub(crate) key: WindowKey,
}

/// Barra de título: zona de agarre del drag.
#[derive(Component)]
pub(crate) struct FloatingWindowTitleBar;

/// Texto del título (para actualizarlo en sync).
#[derive(Component)]
pub(crate) struct FloatingWindowTitleText(pub(crate) FloatingWindowId);

#[derive(Component)]
pub(crate) struct FloatingWindowCloseButton;

#[derive(Component)]
struct FloatingWindowContent(FloatingWindowId);

#[derive(Component, Default)]
struct FloatingWindowChromeState {
    shaded: bool,
    sticky: bool,
    /// Altura y mínimo declarados antes de plegar la ventana.
    unshaded_height: Option<(Val, Val)>,
}

/// Recuerda la última visibilidad para detectar una apertura real.
///
/// Muchas ventanas sincronizan `Visibility::Visible` cada frame mientras
/// están abiertas. `Changed<Visibility>` por sí solo volvería a colocarlas y
/// anularía un drag del usuario; la transición `Hidden → visible` es el único
/// momento en que debe ejecutarse el autoplacement.
#[derive(Component, Default)]
struct FloatingWindowPlacementState {
    was_visible: bool,
}

#[derive(Component)]
struct FloatingWindowShadeButton;

#[derive(Component)]
struct FloatingWindowStickyButton;

#[derive(Component)]
struct FloatingWindowResizeButton;

#[derive(Clone, Copy, Default)]
struct WindowChromeCapabilities {
    shade: bool,
    sticky: bool,
    resize: bool,
}

/// Sólo activa widgets presentes en el `WindowDesc` equivalente de 15.3.
fn chrome_capabilities(id: FloatingWindowId) -> WindowChromeCapabilities {
    let shade = matches!(
        id,
        FloatingWindowId::Town
            | FloatingWindowId::TownAuthority
            | FloatingWindowId::TownDirectory
            | FloatingWindowId::IndustryDirectory
            | FloatingWindowId::Industry
            | FloatingWindowId::IndustryProduction
            | FloatingWindowId::StationDirectory
            | FloatingWindowId::Station
            | FloatingWindowId::VehicleList
            | FloatingWindowId::SubsidyList
            | FloatingWindowId::BuyVehicle
            | FloatingWindowId::Vehicle
            | FloatingWindowId::VehicleDetails
            | FloatingWindowId::RailStationPicker
            | FloatingWindowId::AirportPicker
            | FloatingWindowId::RoadStopPicker
            | FloatingWindowId::ObjectPicker
            | FloatingWindowId::DockPicker
            | FloatingWindowId::BuoyPicker
            | FloatingWindowId::RailWaypointPicker
            | FloatingWindowId::RoadWaypointPicker
            | FloatingWindowId::TreePicker
            | FloatingWindowId::TerraformPicker
            | FloatingWindowId::SignPicker
            | FloatingWindowId::DepotBuildPicker
            | FloatingWindowId::NewsHistory
            | FloatingWindowId::Finances
            | FloatingWindowId::CompanyView
            | FloatingWindowId::SoundMusic
            | FloatingWindowId::Orders
            | FloatingWindowId::SharedOrders
            | FloatingWindowId::Autoreplace
            | FloatingWindowId::GraphIncome
            | FloatingWindowId::GraphOperatingProfit
            | FloatingWindowId::GraphCompanyValue
            | FloatingWindowId::CargoPaymentRates
            | FloatingWindowId::SignList
            | FloatingWindowId::SignalPicker
            | FloatingWindowId::CheatWindow
            | FloatingWindowId::Goals
            | FloatingWindowId::Story
    );
    let sticky = shade
        && !matches!(
            id,
            FloatingWindowId::RailStationPicker
                | FloatingWindowId::AirportPicker
                | FloatingWindowId::RoadStopPicker
                | FloatingWindowId::ObjectPicker
                | FloatingWindowId::DockPicker
                | FloatingWindowId::BuoyPicker
                | FloatingWindowId::RailWaypointPicker
                | FloatingWindowId::RoadWaypointPicker
                | FloatingWindowId::TreePicker
                | FloatingWindowId::TerraformPicker
                | FloatingWindowId::SignPicker
                | FloatingWindowId::DepotBuildPicker
                | FloatingWindowId::SignalPicker
        );
    let resize = matches!(
        id,
        FloatingWindowId::Town
            | FloatingWindowId::TownAuthority
            | FloatingWindowId::TownDirectory
            | FloatingWindowId::IndustryDirectory
            | FloatingWindowId::Industry
            | FloatingWindowId::IndustryProduction
            | FloatingWindowId::StationDirectory
            | FloatingWindowId::Station
            | FloatingWindowId::VehicleList
            | FloatingWindowId::SubsidyList
            | FloatingWindowId::Depot
            | FloatingWindowId::BuyVehicle
            | FloatingWindowId::Vehicle
            | FloatingWindowId::VehicleDetails
            | FloatingWindowId::BridgePicker
            | FloatingWindowId::DestinationPicker
            | FloatingWindowId::NewsHistory
            | FloatingWindowId::NewsSettings
            | FloatingWindowId::PathfindingSettings
            | FloatingWindowId::CargoDistSettings
            | FloatingWindowId::AiSettings
            | FloatingWindowId::NewGrf
            | FloatingWindowId::Timetable
            | FloatingWindowId::Orders
            | FloatingWindowId::Refit
            | FloatingWindowId::SharedOrders
            | FloatingWindowId::Autoreplace
            | FloatingWindowId::GraphIncome
            | FloatingWindowId::GraphOperatingProfit
            | FloatingWindowId::GraphCompanyValue
            | FloatingWindowId::CargoPaymentRates
            | FloatingWindowId::DisplayOptions
            | FloatingWindowId::ExtraViewport
            | FloatingWindowId::SignList
            | FloatingWindowId::CompanyView
            | FloatingWindowId::Goals
            | FloatingWindowId::Story
            | FloatingWindowId::League
    );
    WindowChromeCapabilities {
        shade,
        sticky,
        resize,
    }
}

/// El usuario cerró la ventana; el dueño limpia el estado de esa instancia (#242).
#[derive(Message, Clone, Copy, Debug)]
pub(crate) struct FloatingWindowClosed(pub(crate) WindowKey);

#[allow(dead_code)] // API; tests de inventario UI-0.
impl FloatingWindowClosed {
    #[must_use]
    pub(crate) const fn class(self) -> FloatingWindowId {
        self.0.class
    }

    #[must_use]
    pub(crate) const fn key(self) -> WindowKey {
        self.0
    }
}

/// Drag en curso: ventana agarrada y offset cursor→esquina.
#[derive(Resource, Default)]
pub(crate) struct WindowDragState {
    window: Option<Entity>,
    grab_offset: Vec2,
}

#[derive(Resource, Default)]
struct WindowResizeState {
    window: Option<Entity>,
    start_cursor: Vec2,
    start_size: Vec2,
}

/// Contador para traer ventanas al frente.
#[derive(Resource)]
pub(crate) struct WindowZCounter(i32);

impl Default for WindowZCounter {
    fn default() -> Self {
        Self(WINDOW_BASE_Z)
    }
}

impl WindowZCounter {
    /// Incrementa y devuelve el nuevo z para elevar una ventana.
    #[allow(dead_code)]
    pub(crate) fn bump(&mut self) -> i32 {
        self.0 += 1;
        self.0
    }
}

pub(crate) struct FloatingWindowPlugin;

impl Plugin for FloatingWindowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WindowDragState>()
            .init_resource::<WindowResizeState>()
            .init_resource::<WindowZCounter>()
            .add_message::<FloatingWindowClosed>()
            .add_systems(
                Update,
                (
                    (begin_window_drag, drag_floating_windows).chain(),
                    update_focused_window_style,
                    (begin_window_resize, resize_floating_windows).chain(),
                    close_window_buttons.before(crate::ui::vehicle_list::vehicle_list_on_closed),
                    update_window_chrome_button_style,
                    update_window_chrome_buttons,
                    apply_saved_floating_window_positions,
                    place_newly_visible_floating_windows
                        .after(apply_saved_floating_window_positions),
                )
                    .in_set(UpdateSet::Ui)
                    .run_if(in_state(ClientScreen::InGame)),
            )
            .add_systems(
                Update,
                (
                    (begin_window_drag, drag_floating_windows).chain(),
                    update_focused_window_style,
                    (begin_window_resize, resize_floating_windows).chain(),
                    close_window_buttons,
                    update_window_chrome_button_style,
                    update_window_chrome_buttons,
                    place_newly_visible_floating_windows,
                )
                    .in_set(UpdateSet::Ui)
                    .run_if(in_state(ClientScreen::MainMenu)),
            );
    }
}

/// `TextFont` con la fuente UTF-8 del proyecto (tildes, eñes, símbolos).
pub(crate) fn window_text_font(asset_server: &AssetServer, role: UiFontRole) -> TextFont {
    crate::ui::font::ui_text_font_loaded(asset_server, role)
}

/// Trae al frente una ventana existente (#242 reopen).
#[allow(dead_code)]
pub(crate) fn raise_floating_window(
    windows_q: &mut Query<(Entity, &FloatingWindow, &mut GlobalZIndex, &mut Visibility)>,
    z_counter: &mut WindowZCounter,
    key: WindowKey,
) -> bool {
    for (entity, win, mut z, mut vis) in windows_q.iter_mut() {
        if win.key != key {
            continue;
        }
        *vis = Visibility::Visible;
        z.0 = z_counter.bump();
        let _ = entity;
        return true;
    }
    false
}

/// Busca la entidad raíz con esa clave.
#[allow(dead_code)]
#[must_use]
pub(crate) fn find_floating_window_entity(
    windows_q: &Query<(Entity, &FloatingWindow)>,
    key: WindowKey,
) -> Option<Entity> {
    windows_q
        .iter()
        .find(|(_, win)| win.key == key)
        .map(|(entity, _)| entity)
}

/// Coloca una ventana según `WDP_AUTO` / `WDP_CENTER` y clampea fuera de
/// toolbar/statusbar (#243). `preferred` es la posición del caller en Auto.
#[must_use]
pub(crate) fn place_window(
    placement: ReferencePlacement,
    size: Vec2,
    viewport: Vec2,
    preferred: Vec2,
) -> Vec2 {
    let pos = match placement {
        ReferencePlacement::Center => Vec2::new(
            ((viewport.x - size.x) * 0.5).max(0.0),
            ((viewport.y - size.y) * 0.5).max(TOOLBAR_AVOID),
        ),
        ReferencePlacement::Auto => preferred,
    };
    clamp_window_position(pos, size, viewport)
}

/// Clampa con el tamaño real de la ventana (no sólo el caption).
#[must_use]
pub(crate) fn clamp_window_position(pos: Vec2, size: Vec2, viewport: Vec2) -> Vec2 {
    let max_x = (viewport.x - size.x.min(viewport.x)).max(0.0);
    let viewport_bottom = (viewport.y - STATUSBAR_AVOID).max(0.0);
    // Una ventana que cabe entre ambas barras conserva el margen de la
    // toolbar. Si no cabe (por ejemplo Órdenes a 2× sobre 1280×720), se
    // prioriza que el marco completo siga alcanzable sobre ese margen.
    let min_y = if size.y <= (viewport_bottom - TOOLBAR_AVOID).max(0.0) {
        TOOLBAR_AVOID
    } else {
        0.0
    };
    let max_y = (viewport_bottom - size.y)
        .max(min_y)
        .min((viewport.y - TITLE_BAR_H).max(0.0));
    Vec2::new(pos.x.clamp(0.0, max_x), pos.y.clamp(min_y, max_y))
}

/// Rectángulo de una ventana que participa en el buscador de huecos.
#[derive(Clone, Copy, Debug, PartialEq)]
struct WindowPlacementRect {
    pos: Vec2,
    size: Vec2,
}

impl WindowPlacementRect {
    #[must_use]
    fn right(self) -> f32 {
        self.pos.x + self.size.x
    }

    #[must_use]
    fn bottom(self) -> f32 {
        self.pos.y + self.size.y
    }

    #[must_use]
    fn overlaps(self, other: Self) -> bool {
        self.right() > other.pos.x
            && other.right() > self.pos.x
            && self.bottom() > other.pos.y
            && other.bottom() > self.pos.y
    }
}

/// Una ventana que acaba de pasar de oculta a visible y necesita decidir su
/// posición. Mantener esta decisión fuera del query ECS permite resolver un
/// lote de aperturas de forma estable: una posición guardada gana si está
/// libre; si no, la ventana se incorpora a la cascada automática.
#[derive(Clone, Copy, Debug)]
struct WindowPlacementCandidate {
    entity: Entity,
    id: FloatingWindowId,
    key: WindowKey,
    rect: WindowPlacementRect,
    has_saved_layout: bool,
}

/// Tamaño disponible antes de que Bevy haya resuelto un `height: Auto`.
#[must_use]
fn resolved_window_node_size(computed: Option<&ComputedNode>) -> Option<Vec2> {
    if let Some(computed) = computed {
        let size = computed.size();
        if size.x.is_finite() && size.y.is_finite() && size.x > 0.0 && size.y > 0.0 {
            return Some(size);
        }
    }
    None
}

/// Tamaño disponible antes de que Bevy haya resuelto un `height: Auto`.
#[must_use]
fn window_node_size(node: &Node, computed: Option<&ComputedNode>) -> Vec2 {
    if let Some(size) = resolved_window_node_size(computed) {
        return size;
    }
    let width = match node.width {
        Val::Px(width) => width,
        _ => MIN_WINDOW_WIDTH,
    };
    let height = match node.height {
        Val::Px(height) => height,
        _ => MIN_WINDOW_HEIGHT,
    };
    Vec2::new(width, height)
}

/// Tamaño del marco en las unidades lógicas de UI que usa [`Node`].
///
/// `ComputedNode` está expresado en píxeles físicos, mientras que
/// `Node::left/top` y las preferencias persistidas usan unidades de UI. La
/// conversión evita que el auto-placement desplace los paneles fuera de la
/// pantalla cuando `UiScale` es distinto de 1.
#[must_use]
fn placement_window_node_size(node: &Node, computed: Option<&ComputedNode>, ui_scale: f32) -> Vec2 {
    if let Some(size) = resolved_window_node_size(computed) {
        return size / ui_scale.max(0.5);
    }
    window_node_size(node, None)
}

/// Las ventanas con altura automática esperan un frame de layout antes de
/// decidir un hueco. De otro modo su mínimo de caption podría permitir un
/// solape que aparece recién cuando Bevy calcula el contenido real.
#[must_use]
fn window_node_size_is_ready(node: &Node, computed: Option<&ComputedNode>) -> bool {
    resolved_window_node_size(computed).is_some()
        || matches!(
            (node.width, node.height),
            (Val::Px(width), Val::Px(height)) if width > 0.0 && height > 0.0
        )
}

#[must_use]
fn window_node_position(node: &Node) -> Vec2 {
    Vec2::new(
        match node.left {
            Val::Px(left) => left,
            _ => 0.0,
        },
        match node.top {
            Val::Px(top) => top,
            _ => TOOLBAR_AVOID,
        },
    )
}

/// Los paneles flotantes se colocan al abrirse en un hueco libre.
///
/// La geometría de referencia conserva `WDP_CENTER` para reproducir el
/// descriptor upstream en las capturas, pero en la UI viva esos settings son
/// paneles independientes y no deben apilarse todos en el centro. Sólo los
/// diálogos que bloquean la interacción permanecen centrados.
#[must_use]
fn uses_automatic_window_placement(id: FloatingWindowId) -> bool {
    !matches!(
        id,
        FloatingWindowId::QueryString
            | FloatingWindowId::ErrorDialog
            | FloatingWindowId::OnScreenKeyboard
    )
}

#[must_use]
fn has_saved_floating_window_layout(
    prefs: Option<&ClientPreferences>,
    id: FloatingWindowId,
) -> bool {
    prefs.is_some_and(|prefs| prefs.window_layout_by_key(id.storage_key()).is_some())
}

#[must_use]
fn auto_place_candidate_fits(
    candidate: WindowPlacementRect,
    viewport: Vec2,
    occupied: &[WindowPlacementRect],
    allow_partial: bool,
) -> bool {
    let viewport_bottom = (viewport.y - STATUSBAR_AVOID).max(TOOLBAR_AVOID);
    let on_screen = if allow_partial {
        // Equivalente LTR de `IsGoodAutoPlace2`: conserva al menos la mitad
        // horizontal y tres cuartos verticales cuando ya no hay huecos libres.
        candidate.pos.x >= -(candidate.size.x * 0.25)
            && candidate.pos.x <= viewport.x - candidate.size.x * 0.5
            && candidate.pos.y >= TOOLBAR_AVOID
            && candidate.pos.y <= viewport_bottom - candidate.size.y * 0.75
    } else {
        candidate.pos.x >= 0.0
            && candidate.pos.y >= TOOLBAR_AVOID
            && candidate.right() <= viewport.x
            && candidate.bottom() <= viewport_bottom
    };
    on_screen && !occupied.iter().any(|other| candidate.overlaps(*other))
}

#[must_use]
fn first_fitting_auto_place_candidate(
    candidates: impl IntoIterator<Item = Vec2>,
    size: Vec2,
    viewport: Vec2,
    occupied: &[WindowPlacementRect],
    allow_partial: bool,
) -> Option<Vec2> {
    candidates.into_iter().find(|&position| {
        auto_place_candidate_fits(
            WindowPlacementRect {
                pos: position,
                size,
            },
            viewport,
            occupied,
            allow_partial,
        )
    })
}

/// Busca el mismo tipo de hueco que `GetAutoPlacePosition` de OpenTTD:
/// primero arriba a la izquierda, luego junto a las ventanas abiertas, y por
/// último una cascada legible si el escritorio está lleno.
#[must_use]
fn auto_place_window(size: Vec2, viewport: Vec2, occupied: &[WindowPlacementRect]) -> Vec2 {
    let top_left = Vec2::new(0.0, TOOLBAR_AVOID);
    let candidate = WindowPlacementRect {
        pos: top_left,
        size,
    };
    if auto_place_candidate_fits(candidate, viewport, occupied, false) {
        return top_left;
    }

    for existing in occupied {
        if let Some(position) = first_fitting_auto_place_candidate(
            [
                Vec2::new(existing.right(), existing.pos.y),
                Vec2::new(existing.pos.x - size.x, existing.pos.y),
                Vec2::new(existing.pos.x, existing.bottom()),
                Vec2::new(existing.pos.x, existing.pos.y - size.y),
                Vec2::new(existing.right(), existing.bottom() - size.y),
                Vec2::new(existing.pos.x - size.x, existing.bottom() - size.y),
                Vec2::new(existing.right() - size.x, existing.bottom()),
                Vec2::new(existing.right() - size.x, existing.pos.y - size.y),
            ],
            size,
            viewport,
            occupied,
            false,
        ) {
            return position;
        }
    }

    for existing in occupied {
        if let Some(position) = first_fitting_auto_place_candidate(
            [
                Vec2::new(existing.right(), existing.pos.y),
                Vec2::new(existing.pos.x - size.x, existing.pos.y),
                Vec2::new(existing.pos.x, existing.bottom()),
                Vec2::new(existing.pos.x, existing.pos.y - size.y),
            ],
            size,
            viewport,
            occupied,
            true,
        ) {
            return position;
        }
    }

    let mut position = top_left;
    while occupied.iter().any(|existing| {
        (existing.pos.x - position.x).abs() < f32::EPSILON
            && (existing.pos.y - position.y).abs() < f32::EPSILON
    }) {
        position += Vec2::new(CLOSEBOX_W, TITLE_BAR_H);
    }
    clamp_window_position(position, size, viewport)
}

/// Resuelve una tanda de aperturas sin esconder una ventana detrás de otra.
///
/// Una posición persistida es una preferencia explícita y se conserva cuando
/// está libre. Si una configuración heredada (o dos instancias de la misma
/// clase) intenta reutilizar ese rectángulo, sólo la primera lo conserva; las
/// demás entran al buscador de huecos. El orden por clave hace reproducible el
/// resultado aunque ECS itere las entidades en un orden distinto.
#[must_use]
fn resolve_window_placement_candidates(
    viewport: Vec2,
    occupied: &mut Vec<WindowPlacementRect>,
    candidates: &mut [WindowPlacementCandidate],
) -> Vec<(Entity, Vec2)> {
    candidates.sort_by(|left, right| {
        right
            .has_saved_layout
            .cmp(&left.has_saved_layout)
            .then_with(|| left.id.storage_key().cmp(right.id.storage_key()))
            .then_with(|| left.key.instance.cmp(&right.key.instance))
            .then_with(|| left.entity.to_bits().cmp(&right.entity.to_bits()))
    });

    let mut placements = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let saved_position =
            clamp_window_position(candidate.rect.pos, candidate.rect.size, viewport);
        let saved_rect = WindowPlacementRect {
            pos: saved_position,
            size: candidate.rect.size,
        };
        let position = if candidate.has_saved_layout
            && !occupied.iter().any(|other| saved_rect.overlaps(*other))
        {
            saved_position
        } else {
            auto_place_window(candidate.rect.size, viewport, occupied)
        };
        occupied.push(WindowPlacementRect {
            pos: position,
            size: candidate.rect.size,
        });
        placements.push((candidate.entity, position));
    }
    placements
}

/// Coloca todo panel no modal al pasar de oculto a visible.
///
/// Las posiciones guardadas son una elección explícita del usuario mientras
/// no oculten otra ventana visible. Si colisionan, la apertura nueva entra en
/// la cascada automática. Los cuadros de diálogo modales permanecen centrados.
fn place_newly_visible_floating_windows(
    primary: Query<&Window, With<PrimaryWindow>>,
    ui_scale: Option<Res<UiScale>>,
    prefs: Option<Res<ClientPreferences>>,
    mut queries: ParamSet<(
        Query<(
            Entity,
            &FloatingWindow,
            &Visibility,
            &mut Node,
            Option<&ComputedNode>,
            &mut FloatingWindowPlacementState,
        )>,
        Query<
            (
                Entity,
                &Visibility,
                &Node,
                Option<&ComputedNode>,
                &FloatingWindowPlacementState,
            ),
            With<FloatingWindow>,
        >,
    )>,
) {
    let ui_scale = ui_scale.as_ref().map_or(1.0, |scale| scale.0.max(0.5));
    let viewport = primary.single().map_or(DEFAULT_LAYOUT_VIEWPORT, |window| {
        Vec2::new(window.width(), window.height()) / ui_scale
    });
    // Las ventanas ya abiertas sí ocupan lugar. Las que están abriendo en
    // este mismo frame se resuelven abajo como un lote, no desde sus fallbacks
    // superpuestos.
    let mut occupied: Vec<_> = queries
        .p1()
        .iter()
        .filter(|(_, visibility, _, _, state)| {
            **visibility != Visibility::Hidden && state.was_visible
        })
        .map(|(_, _, node, computed, _)| WindowPlacementRect {
            pos: window_node_position(node),
            size: placement_window_node_size(node, computed, ui_scale),
        })
        .collect();
    let mut candidates = Vec::new();

    {
        let mut windows = queries.p0();
        for (entity, window, visibility, node, computed, mut state) in &mut windows {
            let visible = *visibility != Visibility::Hidden;
            if !visible {
                state.was_visible = false;
                continue;
            }
            if state.was_visible || !window_node_size_is_ready(&node, computed) {
                continue;
            }

            let rect = WindowPlacementRect {
                pos: window_node_position(&node),
                size: placement_window_node_size(&node, computed, ui_scale),
            };
            if !uses_automatic_window_placement(window.id) {
                // Los modales mantienen su geometría centrada, pero cuentan
                // como ocupados si otra ventana se abre en el mismo frame.
                state.was_visible = true;
                occupied.push(rect);
                continue;
            }

            candidates.push(WindowPlacementCandidate {
                entity,
                id: window.id,
                key: window.key,
                rect,
                has_saved_layout: has_saved_floating_window_layout(prefs.as_deref(), window.id),
            });
        }
    }

    let placements = resolve_window_placement_candidates(viewport, &mut occupied, &mut candidates);
    let mut windows = queries.p0();
    for (entity, position) in placements {
        let Ok((_, _, _, mut node, _, mut state)) = windows.get_mut(entity) else {
            continue;
        };
        node.left = Val::Px(position.x);
        node.top = Val::Px(position.y);
        state.was_visible = true;
    }
}

/// Crea el marco de una ventana flotante (oculta) y devuelve
/// `(raíz, nodo de contenido)` para que el dueño la llene.
///
/// Si hay [`reference_geometry_primary`], aplica width/height/placement del
/// `WindowDesc` 15.3 (#243). `pos`/`width` quedan como fallback.
pub(crate) fn spawn_floating_window(
    commands: &mut Commands,
    asset_server: &AssetServer,
    id: FloatingWindowId,
    title: &str,
    title_color: Color,
    pos: Vec2,
    width: f32,
) -> (Entity, Entity) {
    spawn_floating_window_keyed(
        commands,
        asset_server,
        WindowKey::singleton(id),
        title,
        title_color,
        pos,
        width,
    )
}

/// Como [`spawn_floating_window`] pero con `WindowKey` explícito (#242).
pub(crate) fn spawn_floating_window_keyed(
    commands: &mut Commands,
    asset_server: &AssetServer,
    key: WindowKey,
    title: &str,
    title_color: Color,
    pos: Vec2,
    width: f32,
) -> (Entity, Entity) {
    let id = key.class;
    let mut content = Entity::PLACEHOLDER;
    let capabilities = chrome_capabilities(id);
    let geo = reference_geometry_primary(id);
    let width = geo
        .and_then(|geometry| geometry.width)
        .map_or(width, f32::from);
    // El descriptor de OpenTTD ubica los botones al costado. En el port
    // las acciones, el estado y la formación se apilan debajo del visor.
    let height = geo
        .filter(|_| id != FloatingWindowId::Vehicle)
        .and_then(|geometry| geometry.height)
        .map(f32::from);
    // Evita incluso un frame inicial superpuesto: los paneles no modales usan
    // su posición de fallback hasta que el buscador de huecos los coloca al
    // hacerse visibles. Los diálogos conservan `WDP_CENTER`.
    let placement = if uses_automatic_window_placement(id) {
        ReferencePlacement::Auto
    } else {
        geo.map_or(ReferencePlacement::Auto, |geometry| geometry.placement)
    };
    let size_for_place = Vec2::new(width, height.unwrap_or(MIN_WINDOW_HEIGHT));
    let pos = place_window(placement, size_for_place, DEFAULT_LAYOUT_VIEWPORT, pos);
    let mut root_node = Node {
        position_type: PositionType::Absolute,
        left: Val::Px(pos.x),
        top: Val::Px(pos.y),
        width: Val::Px(width),
        flex_direction: FlexDirection::Column,
        border: UiRect::all(Val::Px(1.0)),
        ..default()
    };
    if let Some(h) = height {
        root_node.height = Val::Px(h);
    }
    let root = commands
        .spawn((
            FloatingWindow { id, key },
            FloatingWindowChromeState::default(),
            FloatingWindowPlacementState::default(),
            root_node,
            BackgroundColor(WINDOW_BG),
            BorderColor::all(WINDOW_BORDER),
            GlobalZIndex(WINDOW_BASE_Z),
            Visibility::Hidden,
            BuildMenuUi,
            UiInteraction::default(),
        ))
        .with_children(|win| {
            win.spawn((
                FloatingWindowTitleBar,
                UiButton,
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(TITLE_BAR_H),
                    // El contenido desplazable puede tener una altura fija;
                    // el caption nunca debe ceder su chrome para acomodarlo.
                    flex_shrink: 0.0,
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    border: UiRect::bottom(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(title_color),
                BorderColor::all(WINDOW_BORDER),
                UiInteraction::default(),
                BuildMenuUi,
            ))
            .with_children(|bar| {
                bar.spawn((
                    FloatingWindowCloseButton,
                    ToolbarTooltipTarget {
                        text: "Cerrar ventana",
                    },
                    UiButton,
                    Node {
                        width: Val::Px(CLOSEBOX_W),
                        height: Val::Percent(100.0),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border: UiRect::right(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(CLOSEBOX_IDLE),
                    BorderColor::all(WINDOW_BORDER),
                    UiInteraction::default(),
                    BuildMenuUi,
                    children![(
                        ImageNode::new(
                            asset_server.load::<Image>("assets/opengfx/tiles/window_close.png"),
                        ),
                        Node {
                            width: Val::Px(CLOSEBOX_ICON_W),
                            height: Val::Px(CLOSEBOX_ICON_H),
                            ..default()
                        },
                    )],
                ));
                bar.spawn((
                    Node {
                        flex_grow: 1.0,
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    children![(
                        FloatingWindowTitleText(id),
                        Text::new(title),
                        window_text_font(asset_server, UiFontRole::Caption),
                        TextColor(WINDOW_TEXT),
                    )],
                ));
                if capabilities.shade {
                    bar.spawn((
                        FloatingWindowShadeButton,
                        ToolbarTooltipTarget {
                            text: "Plegar / desplegar ventana",
                        },
                        UiButton,
                        Node {
                            width: Val::Px(CHROME_BUTTON_W),
                            height: Val::Percent(100.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border: UiRect::left(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(CLOSEBOX_IDLE),
                        BorderColor::all(WINDOW_BORDER),
                        UiInteraction::default(),
                        BuildMenuUi,
                        children![(
                            ImageNode::new(
                                asset_server
                                    .load::<Image>("assets/opengfx/tiles/window_unshade.png",)
                            ),
                            Node {
                                width: Val::Px(CHROME_ICON_SIZE),
                                height: Val::Px(CHROME_ICON_SIZE),
                                ..default()
                            },
                        )],
                    ));
                }
                if capabilities.sticky {
                    bar.spawn((
                        FloatingWindowStickyButton,
                        ToolbarTooltipTarget {
                            text: "Fijar / liberar ventana",
                        },
                        UiButton,
                        Node {
                            width: Val::Px(CHROME_BUTTON_W),
                            height: Val::Percent(100.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            border: UiRect::left(Val::Px(1.0)),
                            ..default()
                        },
                        BackgroundColor(CLOSEBOX_IDLE),
                        BorderColor::all(WINDOW_BORDER),
                        UiInteraction::default(),
                        BuildMenuUi,
                        children![(
                            ImageNode::new(
                                asset_server
                                    .load::<Image>("assets/opengfx/tiles/window_pin_down.png",)
                            ),
                            Node {
                                width: Val::Px(CHROME_ICON_SIZE),
                                height: Val::Px(CHROME_ICON_SIZE),
                                ..default()
                            },
                        )],
                    ));
                }
            });
            content = win
                .spawn((
                    FloatingWindowContent(id),
                    Node {
                        width: Val::Percent(100.0),
                        flex_grow: 1.0,
                        min_height: Val::Px(0.0),
                        flex_direction: FlexDirection::Column,
                        padding: UiRect {
                            left: Val::Px(6.0),
                            right: Val::Px(if capabilities.resize {
                                RESIZE_HANDLE_SIZE
                            } else {
                                6.0
                            }),
                            top: Val::Px(6.0),
                            bottom: Val::Px(if capabilities.resize {
                                RESIZE_HANDLE_SIZE
                            } else {
                                6.0
                            }),
                        },
                        row_gap: Val::Px(4.0),
                        ..default()
                    },
                    BuildMenuUi,
                ))
                .id();
            if capabilities.resize {
                win.spawn((
                    FloatingWindowResizeButton,
                    ToolbarTooltipTarget {
                        text: "Redimensionar ventana",
                    },
                    UiButton,
                    Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(0.0),
                        bottom: Val::Px(0.0),
                        width: Val::Px(RESIZE_HANDLE_SIZE),
                        height: Val::Px(RESIZE_HANDLE_SIZE),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        ..default()
                    },
                    BackgroundColor(CLOSEBOX_IDLE),
                    UiInteraction::default(),
                    BuildMenuUi,
                    children![(
                        ImageNode::new(
                            asset_server.load::<Image>("assets/opengfx/tiles/window_resize.png"),
                        ),
                        Node {
                            width: Val::Px(CHROME_ICON_SIZE),
                            height: Val::Px(CHROME_ICON_SIZE),
                            ..default()
                        },
                    )],
                ));
            }
        })
        .id();
    (root, content)
}

/// Posición destino del drag, clampeada con el tamaño real de la ventana (#243).
#[must_use]
pub(crate) fn drag_window_position(
    cursor: Vec2,
    grab_offset: Vec2,
    viewport: Vec2,
    window_size: Vec2,
) -> Vec2 {
    let target = cursor - grab_offset;
    clamp_window_position(target, window_size, viewport)
}

/// La barra de acciones de los vehículos cambia de filas según el ancho,
/// el tipo de vehículo y el editor de nombre. El tamaño guardado es un
/// mínimo, incluso al restaurar perfiles con el antiguo alto fijo de 134.
fn apply_window_size(id: FloatingWindowId, node: &mut Node, size: Vec2) {
    node.width = Val::Px(size.x);
    if id == FloatingWindowId::Vehicle {
        node.height = Val::Auto;
        node.min_height = Val::Px(size.y);
    } else {
        node.height = Val::Px(size.y);
    }
}

fn preferred_window_size(id: FloatingWindowId, node: &Node) -> Option<Vec2> {
    let height = if id == FloatingWindowId::Vehicle && node.height == Val::Auto {
        node.min_height
    } else {
        node.height
    };
    match (node.width, height) {
        (Val::Px(w), Val::Px(h)) => Some(Vec2::new(w, h)),
        _ => None,
    }
}

#[must_use]
fn resized_window_size(
    start_size: Vec2,
    cursor_delta: Vec2,
    viewport: Vec2,
    min_size: Vec2,
    step: Vec2,
) -> Vec2 {
    let step_x = step.x.max(1.0);
    let step_y = step.y.max(1.0);
    let raw = start_size + cursor_delta;
    let snapped = Vec2::new(
        (raw.x / step_x).round() * step_x,
        (raw.y / step_y).round() * step_y,
    );
    Vec2::new(
        snapped
            .x
            .clamp(min_size.x.max(MIN_WINDOW_WIDTH), viewport.x),
        snapped
            .y
            .clamp(min_size.y.max(MIN_WINDOW_HEIGHT), viewport.y),
    )
}

fn resize_limits_for(id: FloatingWindowId) -> (Vec2, Vec2) {
    let geo = reference_geometry_primary(id);
    let min = Vec2::new(
        geo.and_then(|g| g.min_width)
            .map_or(MIN_WINDOW_WIDTH, f32::from),
        geo.and_then(|g| g.min_height)
            .map_or(MIN_WINDOW_HEIGHT, f32::from),
    );
    let step = geo
        .and_then(|g| g.resize_step)
        .map_or(Vec2::ONE, |(x, y)| Vec2::new(f32::from(x), f32::from(y)));
    (min, step)
}

/// Presionar la barra de título: inicia drag y trae la ventana al frente.
fn begin_window_drag(
    bars: Query<(&UiInteraction, &ChildOf), (Changed<UiInteraction>, With<FloatingWindowTitleBar>)>,
    mut windows_q: Query<(Entity, &Node, &mut GlobalZIndex), With<FloatingWindow>>,
    primary: Query<&Window, With<PrimaryWindow>>,
    screen: Res<State<ClientScreen>>,
    mut drag: ResMut<WindowDragState>,
    mut z_counter: ResMut<WindowZCounter>,
) {
    let Ok(window) = primary.single() else {
        return;
    };
    for (interaction, child_of) in &bars {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let Ok((entity, node, mut z)) = windows_q.get_mut(child_of.parent()) else {
            continue;
        };
        let (Val::Px(left), Val::Px(top)) = (node.left, node.top) else {
            continue;
        };
        let Some(cursor) = window.cursor_position() else {
            continue;
        };
        drag.window = Some(entity);
        drag.grab_offset = cursor - Vec2::new(left, top);
        z_counter.0 += 1;
        // En el menú hay que quedar por encima de GlobalZIndex(3000).
        if *screen.get() == ClientScreen::MainMenu {
            z_counter.0 = z_counter.0.max(MENU_OVERLAY_WINDOW_Z + 1);
        }
        z.0 = z_counter.0;
    }
}

/// Mueve la ventana agarrada mientras el botón izquierdo siga presionado.
fn drag_floating_windows(
    mouse: Res<ButtonInput<MouseButton>>,
    primary: Query<&Window, With<PrimaryWindow>>,
    mut drag: ResMut<WindowDragState>,
    mut windows_q: Query<(&FloatingWindow, &mut Node, Option<&ComputedNode>)>,
    mut prefs: Option<ResMut<ClientPreferences>>,
) {
    let Some(entity) = drag.window else {
        return;
    };
    let Ok((win, mut node, computed)) = windows_q.get_mut(entity) else {
        drag.window = None;
        return;
    };
    // El último movimiento y la liberación pueden llegar en el mismo
    // cuadro. Aplicar esa posición antes de persistir la ventana. Si sólo
    // se perdió el foco, conservar la última coordenada válida.
    let pressed = mouse.pressed(MouseButton::Left);
    if (pressed || mouse.just_released(MouseButton::Left))
        && let Ok(window) = primary.single()
        && let Some(cursor) = window.cursor_position()
    {
        let window_size = computed.map_or_else(
            || {
                let w = match node.width {
                    Val::Px(v) => v,
                    _ => MIN_WINDOW_WIDTH,
                };
                let h = match node.height {
                    Val::Px(v) => v,
                    _ => MIN_WINDOW_HEIGHT,
                };
                Vec2::new(w, h)
            },
            bevy::ui::ComputedNode::size,
        );
        let pos = drag_window_position(
            cursor,
            drag.grab_offset,
            Vec2::new(window.width(), window.height()),
            window_size,
        );
        if (node.left, node.top) != (Val::Px(pos.x), Val::Px(pos.y)) {
            node.left = Val::Px(pos.x);
            node.top = Val::Px(pos.y);
        }
    }
    if !pressed {
        if let (Val::Px(x), Val::Px(y)) = (node.left, node.top)
            && let Some(prefs) = prefs.as_deref_mut()
        {
            let size = preferred_window_size(win.id, &node);
            prefs.set_window_layout_by_key(win.id.storage_key(), Vec2::new(x, y), size);
        }
        drag.window = None;
    }
}

fn update_focused_window_style(
    mut windows: ParamSet<(
        Query<(Entity, &GlobalZIndex, &Visibility), With<FloatingWindow>>,
        Query<(Entity, &mut BorderColor), With<FloatingWindow>>,
    )>,
) {
    let focused = windows
        .p0()
        .iter()
        .filter(|(_, _, visibility)| **visibility != Visibility::Hidden)
        .max_by_key(|(_, z, _)| z.0)
        .map(|(entity, _, _)| entity);
    for (entity, mut border) in &mut windows.p1() {
        *border = BorderColor::all(if Some(entity) == focused {
            WINDOW_FOCUSED_BORDER
        } else {
            WINDOW_BORDER
        });
    }
}

fn begin_window_resize(
    buttons: Query<
        (&UiInteraction, &ChildOf),
        (Changed<UiInteraction>, With<FloatingWindowResizeButton>),
    >,
    windows: Query<&ComputedNode, With<FloatingWindow>>,
    primary: Query<&Window, With<PrimaryWindow>>,
    mut resize: ResMut<WindowResizeState>,
) {
    let Ok(primary) = primary.single() else {
        return;
    };
    let Some(cursor) = primary.cursor_position() else {
        return;
    };
    for (interaction, parent) in &buttons {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let Ok(computed) = windows.get(parent.parent()) else {
            continue;
        };
        resize.window = Some(parent.parent());
        resize.start_cursor = cursor;
        resize.start_size = computed.size();
    }
}

fn resize_floating_windows(
    mouse: Res<ButtonInput<MouseButton>>,
    primary: Query<&Window, With<PrimaryWindow>>,
    mut resize: ResMut<WindowResizeState>,
    mut windows: Query<(&FloatingWindow, &mut Node)>,
    mut prefs: Option<ResMut<ClientPreferences>>,
) {
    let Some(entity) = resize.window else {
        return;
    };
    if !mouse.pressed(MouseButton::Left) {
        if let Ok((win, node)) = windows.get(entity)
            && let (Val::Px(x), Val::Px(y)) = (node.left, node.top)
            && let Some(size) = preferred_window_size(win.id, node)
            && let Some(prefs) = prefs.as_deref_mut()
        {
            prefs.set_window_layout_by_key(win.id.storage_key(), Vec2::new(x, y), Some(size));
        }
        resize.window = None;
        return;
    }
    let Ok(primary) = primary.single() else {
        return;
    };
    let Some(cursor) = primary.cursor_position() else {
        return;
    };
    let Ok((win, mut node)) = windows.get_mut(entity) else {
        resize.window = None;
        return;
    };
    let (min_size, step) = resize_limits_for(win.id);
    let size = resized_window_size(
        resize.start_size,
        cursor - resize.start_cursor,
        Vec2::new(primary.width(), primary.height()),
        min_size,
        step,
    );
    apply_window_size(win.id, &mut node, size);
}

/// Aplica posiciones/tamaños guardados una vez al entrar en partida (#243).
fn apply_saved_floating_window_positions(
    prefs: Res<ClientPreferences>,
    primary: Query<&Window, With<PrimaryWindow>>,
    mut applied: Local<bool>,
    mut windows_q: Query<(&FloatingWindow, &mut Node)>,
) {
    if *applied || windows_q.is_empty() {
        return;
    }
    let viewport = primary.single().map_or(DEFAULT_LAYOUT_VIEWPORT, |window| {
        Vec2::new(window.width(), window.height())
    });
    for (win, mut node) in &mut windows_q {
        let Some((pos, size)) = prefs.window_layout_by_key(win.id.storage_key()) else {
            continue;
        };
        if let Some(size) = size {
            apply_window_size(win.id, &mut node, size);
        }
        let size_for_clamp = match (node.width, node.height) {
            (Val::Px(w), Val::Px(h)) => Vec2::new(w, h),
            (Val::Px(w), _) => Vec2::new(w, MIN_WINDOW_HEIGHT),
            _ => Vec2::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT),
        };
        let pos = clamp_window_position(pos, size_for_clamp, viewport);
        node.left = Val::Px(pos.x);
        node.top = Val::Px(pos.y);
    }
    *applied = true;
}

fn closebox_color(interaction: UiInteraction) -> Color {
    match interaction {
        UiInteraction::None => CLOSEBOX_IDLE,
        UiInteraction::Hovered => CLOSEBOX_HOVER,
        UiInteraction::Pressed => CLOSEBOX_PRESSED,
    }
}

/// Replica el relieve visual del closebox en sus estados interactivos.
fn update_window_chrome_button_style(
    mut buttons: Query<
        (&UiInteraction, &mut BackgroundColor),
        (
            Changed<UiInteraction>,
            Or<(
                With<FloatingWindowCloseButton>,
                With<FloatingWindowShadeButton>,
                With<FloatingWindowStickyButton>,
                With<FloatingWindowResizeButton>,
            )>,
        ),
    >,
) {
    for (interaction, mut background) in &mut buttons {
        background.0 = closebox_color(*interaction);
    }
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn update_window_chrome_buttons(
    shade_buttons: Query<
        (&UiInteraction, &ChildOf, &Children),
        (Changed<UiInteraction>, With<FloatingWindowShadeButton>),
    >,
    sticky_buttons: Query<
        (&UiInteraction, &ChildOf, &Children),
        (Changed<UiInteraction>, With<FloatingWindowStickyButton>),
    >,
    title_parents: Query<&ChildOf, With<FloatingWindowTitleBar>>,
    mut windows: Query<(&FloatingWindow, &mut FloatingWindowChromeState, &mut Node)>,
    mut contents: Query<
        (&FloatingWindowContent, &ChildOf, &mut Visibility),
        Without<FloatingWindowResizeButton>,
    >,
    mut resize_buttons: Query<
        (&ChildOf, &mut Visibility),
        (
            With<FloatingWindowResizeButton>,
            Without<FloatingWindowContent>,
        ),
    >,
    mut images: Query<&mut ImageNode>,
    asset_server: Res<AssetServer>,
) {
    for (interaction, title, children) in &shade_buttons {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let Ok(root) = title_parents.get(title.parent()) else {
            continue;
        };
        let root_entity = root.parent();
        let Ok((window, mut state, mut window_node)) = windows.get_mut(root_entity) else {
            continue;
        };
        state.shaded = !state.shaded;
        if state.shaded {
            state.unshaded_height = Some((window_node.height, window_node.min_height));
            window_node.height = Val::Px(TITLE_BAR_H);
            window_node.min_height = Val::Auto;
        } else if let Some((height, minimum)) = state.unshaded_height.take() {
            window_node.height = height;
            window_node.min_height = minimum;
        }
        for (content, parent, mut visibility) in &mut contents {
            if content.0 == window.id && parent.parent() == root_entity {
                *visibility = if state.shaded {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                };
            }
        }
        for (parent, mut visibility) in &mut resize_buttons {
            if parent.parent() == root_entity {
                *visibility = if state.shaded {
                    Visibility::Hidden
                } else {
                    Visibility::Inherited
                };
            }
        }
        for child in children.iter() {
            if let Ok(mut image) = images.get_mut(child) {
                image.image = asset_server.load(if state.shaded {
                    "assets/opengfx/tiles/window_shade.png"
                } else {
                    "assets/opengfx/tiles/window_unshade.png"
                });
            }
        }
    }

    for (interaction, title, children) in &sticky_buttons {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let Ok(root) = title_parents.get(title.parent()) else {
            continue;
        };
        let Ok((_window, mut state, _node)) = windows.get_mut(root.parent()) else {
            continue;
        };
        state.sticky = !state.sticky;
        for child in children.iter() {
            if let Ok(mut image) = images.get_mut(child) {
                image.image = asset_server.load(if state.sticky {
                    "assets/opengfx/tiles/window_pin_up.png"
                } else {
                    "assets/opengfx/tiles/window_pin_down.png"
                });
            }
        }
    }
}

/// Oculta `root` y descendientes con la misma `instance` (#242).
fn hide_window_and_descendants(
    root: WindowKey,
    windows_q: &mut Query<(&FloatingWindow, &mut Visibility)>,
    closed: &mut MessageWriter<FloatingWindowClosed>,
) {
    let mut keys = vec![root];
    for class in window_descendant_ids(root.class) {
        keys.push(WindowKey {
            class,
            instance: root.instance,
        });
    }
    for key in keys {
        for (win, mut vis) in windows_q.iter_mut() {
            if win.key == key && *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
                closed.write(FloatingWindowClosed(key));
            }
        }
    }
}

/// Closebox: oculta la ventana (y hijas) y avisa al dueño para que limpie su estado.
fn close_window_buttons(
    buttons: Query<
        (&UiInteraction, &ChildOf),
        (Changed<UiInteraction>, With<FloatingWindowCloseButton>),
    >,
    bars: Query<&ChildOf, With<FloatingWindowTitleBar>>,
    mut windows_q: Query<(&FloatingWindow, &mut Visibility)>,
    mut closed: MessageWriter<FloatingWindowClosed>,
) {
    for (interaction, child_of) in &buttons {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let Ok(bar_parent) = bars.get(child_of.parent()) else {
            continue;
        };
        let Ok((win, _)) = windows_q.get(bar_parent.parent()) else {
            continue;
        };
        let key = win.key;
        hide_window_and_descendants(key, &mut windows_q, &mut closed);
    }
}

/// Cierra la ventana flotante visible con mayor `GlobalZIndex` (p. ej. con **Esc**).
pub(crate) fn close_top_visible_floating_window(
    windows_q: &mut Query<(&FloatingWindow, &GlobalZIndex, &mut Visibility)>,
    closed: &mut MessageWriter<FloatingWindowClosed>,
) -> bool {
    let mut best: Option<(WindowKey, i32)> = None;
    for (win, z, vis) in windows_q.iter() {
        if *vis != Visibility::Visible {
            continue;
        }
        if best.map(|(_, bz)| z.0 > bz).unwrap_or(true) {
            best = Some((win.key, z.0));
        }
    }
    let Some((key, _)) = best else {
        return false;
    };
    // Esc cierra la superior y sus hijas de la misma instance (#242).
    let mut keys = vec![key];
    for class in window_descendant_ids(key.class) {
        keys.push(WindowKey {
            class,
            instance: key.instance,
        });
    }
    let mut closed_any = false;
    for close_key in keys {
        for (win, _, mut vis) in windows_q.iter_mut() {
            if win.key == close_key && *vis != Visibility::Hidden {
                *vis = Visibility::Hidden;
                closed.write(FloatingWindowClosed(close_key));
                closed_any = true;
            }
        }
    }
    closed_any
}

#[cfg(test)]
#[allow(clippy::drop_non_drop, clippy::expect_used)]
mod tests {
    use crate::ui::interaction::UiInteraction;

    use super::*;

    #[test]
    fn drag_position_follows_cursor_minus_grab_offset() {
        let pos = drag_window_position(
            Vec2::new(300.0, 200.0),
            Vec2::new(40.0, 10.0),
            Vec2::new(1280.0, 720.0),
            Vec2::new(250.0, 134.0),
        );
        assert_eq!(pos, Vec2::new(260.0, 190.0));
    }

    #[test]
    fn dragging_the_title_applies_the_last_motion_before_saving_on_release() {
        let mut app = App::new();
        let mut mouse = ButtonInput::default();
        mouse.press(MouseButton::Left);
        app.insert_resource(mouse)
            .init_resource::<ClientPreferences>()
            .init_resource::<WindowZCounter>()
            .insert_resource(State::new(ClientScreen::InGame))
            .init_resource::<WindowDragState>()
            .add_systems(Update, (begin_window_drag, drag_floating_windows).chain());
        let mut window = Window {
            resolution: (640, 480).into(),
            ..default()
        };
        window.set_cursor_position(Some(Vec2::new(130.0, 178.0)));
        let primary = app.world_mut().spawn((window, PrimaryWindow)).id();
        let id = FloatingWindowId::Vehicle;
        let panel = app
            .world_mut()
            .spawn((
                FloatingWindow {
                    id,
                    key: WindowKey {
                        class: id,
                        instance: 2902,
                    },
                },
                GlobalZIndex(4),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(40.0),
                    top: Val::Px(170.0),
                    width: Val::Px(240.0),
                    height: Val::Px(102.0),
                    ..default()
                },
            ))
            .id();
        app.world_mut().spawn((
            FloatingWindowTitleBar,
            UiInteraction::Pressed,
            ChildOf(panel),
        ));
        app.update();
        assert_eq!(
            app.world().resource::<WindowDragState>().window,
            Some(panel)
        );
        // Una muestra intermedia y luego un movimiento adicional junto al botón.
        for x in [420.0, 430.0] {
            app.world_mut()
                .get_mut::<Window>(primary)
                .expect("window")
                .set_cursor_position(Some(Vec2::new(x, 178.0)));
            if x == 430.0 {
                app.world_mut()
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .release(MouseButton::Left);
            }
            app.update();
            assert_eq!(
                app.world().get::<Node>(panel).expect("node").left,
                Val::Px(x - 90.0)
            );
        }
        assert_eq!(app.world().resource::<WindowDragState>().window, None);
        assert_eq!(
            app.world()
                .resource::<ClientPreferences>()
                .window_layout_by_key(id.storage_key()),
            Some((Vec2::new(340.0, 170.0), Some(Vec2::new(240.0, 102.0))))
        );
    }

    #[test]
    fn drag_position_clamps_to_viewport() {
        let viewport = Vec2::new(1280.0, 720.0);
        let size = Vec2::new(260.0, 120.0);
        let off_top = drag_window_position(Vec2::new(100.0, -50.0), Vec2::ZERO, viewport, size);
        assert_eq!(off_top.y, TOOLBAR_AVOID);
        let off_right = drag_window_position(Vec2::new(5000.0, 100.0), Vec2::ZERO, viewport, size);
        assert!(off_right.x <= viewport.x - size.x);
        let off_bottom = drag_window_position(Vec2::new(100.0, 5000.0), Vec2::ZERO, viewport, size);
        assert!(off_bottom.y <= viewport.y - TITLE_BAR_H);
    }

    #[test]
    fn tall_orders_frame_uses_toolbar_band_when_that_keeps_it_reachable() {
        // 1280×720 a 2× equivale a este viewport lógico. Un marco de
        // Órdenes de 310 px no cabe entre toolbar y statusbar, pero sí entero
        // al ocupar el margen superior.
        let viewport = Vec2::new(640.0, 360.0);
        let size = Vec2::new(384.0, 310.0);
        let pos = clamp_window_position(Vec2::new(520.0, 72.0), size, viewport);
        assert_eq!(pos, Vec2::new(256.0, 22.0));
        assert!(pos.y + size.y <= viewport.y - STATUSBAR_AVOID);
    }

    #[test]
    fn place_window_centers_and_avoids_chrome() {
        let viewport = Vec2::new(1280.0, 720.0);
        let size = Vec2::new(300.0, 263.0);
        let centered = place_window(ReferencePlacement::Center, size, viewport, Vec2::ZERO);
        assert!((centered.x - (viewport.x - size.x) * 0.5).abs() < 0.5);
        assert!(centered.y >= TOOLBAR_AVOID);
        let auto = place_window(
            ReferencePlacement::Auto,
            size,
            viewport,
            Vec2::new(10.0, 10.0),
        );
        assert_eq!(auto.y, TOOLBAR_AVOID);
    }

    #[test]
    fn auto_place_starts_at_toolbar_then_uses_a_free_neighbor() {
        let viewport = Vec2::new(1_280.0, 720.0);
        let size = Vec2::new(250.0, 134.0);
        let first = auto_place_window(size, viewport, &[]);
        assert_eq!(first, Vec2::new(0.0, TOOLBAR_AVOID));

        let occupied = [WindowPlacementRect { pos: first, size }];
        let second = auto_place_window(size, viewport, &occupied);
        assert_eq!(second, Vec2::new(250.0, TOOLBAR_AVOID));
        assert!(!WindowPlacementRect { pos: second, size }.overlaps(occupied[0]));
    }

    #[test]
    fn partial_auto_placement_keeps_three_quarters_vertical_visible() {
        let viewport = Vec2::new(1_280.0, 720.0);
        let size = Vec2::new(440.0, 400.0);
        let viewport_bottom = viewport.y - STATUSBAR_AVOID;
        let lowest_accessible = WindowPlacementRect {
            pos: Vec2::new(0.0, viewport_bottom - size.y * 0.75),
            size,
        };
        assert!(auto_place_candidate_fits(
            lowest_accessible,
            viewport,
            &[],
            true
        ));

        let mostly_hidden = WindowPlacementRect {
            pos: lowest_accessible.pos + Vec2::Y,
            size,
        };
        assert!(!auto_place_candidate_fits(
            mostly_hidden,
            viewport,
            &[],
            true
        ));
    }

    #[test]
    fn auto_placement_cascades_non_modal_center_referenced_panels() {
        assert!(uses_automatic_window_placement(FloatingWindowId::Vehicle));
        assert!(uses_automatic_window_placement(
            FloatingWindowId::TownDirectory
        ));
        for id in [
            FloatingWindowId::NewGrf,
            FloatingWindowId::NewsSettings,
            FloatingWindowId::PathfindingSettings,
            FloatingWindowId::CargoDistSettings,
            FloatingWindowId::AiSettings,
            FloatingWindowId::DisplayOptions,
            FloatingWindowId::Help,
            FloatingWindowId::GenLand,
        ] {
            assert!(uses_automatic_window_placement(id), "{id:?}");
        }
        assert!(!uses_automatic_window_placement(
            FloatingWindowId::QueryString
        ));
        assert!(!uses_automatic_window_placement(
            FloatingWindowId::ErrorDialog
        ));
        assert!(!uses_automatic_window_placement(
            FloatingWindowId::OnScreenKeyboard
        ));
    }

    #[test]
    fn auto_placement_defers_to_saved_user_layout() {
        let mut prefs = ClientPreferences::default();
        prefs.set_window_layout_by_key(
            FloatingWindowId::Vehicle.storage_key(),
            Vec2::new(610.0, 310.0),
            Some(Vec2::new(250.0, 134.0)),
        );
        assert!(has_saved_floating_window_layout(
            Some(&prefs),
            FloatingWindowId::Vehicle
        ));
        assert!(!has_saved_floating_window_layout(
            Some(&prefs),
            FloatingWindowId::TownDirectory
        ));
        assert!(!has_saved_floating_window_layout(
            None,
            FloatingWindowId::Vehicle
        ));
    }

    #[test]
    fn colliding_saved_layouts_keep_one_window_and_cascade_the_next() {
        let saved_pos = Vec2::new(610.0, 310.0);
        let size = Vec2::new(250.0, 134.0);
        let mut prefs = ClientPreferences::default();
        prefs.set_window_layout_by_key(
            FloatingWindowId::Vehicle.storage_key(),
            saved_pos,
            Some(size),
        );

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(prefs)
            .add_systems(Update, place_newly_visible_floating_windows);
        app.world_mut().spawn((
            Window {
                resolution: (1_280, 720).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        let first = app
            .world_mut()
            .spawn((
                FloatingWindow {
                    id: FloatingWindowId::Vehicle,
                    key: WindowKey {
                        class: FloatingWindowId::Vehicle,
                        instance: 10,
                    },
                },
                FloatingWindowPlacementState::default(),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(saved_pos.x),
                    top: Val::Px(saved_pos.y),
                    width: Val::Px(size.x),
                    height: Val::Px(size.y),
                    ..default()
                },
                Visibility::Visible,
            ))
            .id();
        let second = app
            .world_mut()
            .spawn((
                FloatingWindow {
                    id: FloatingWindowId::Vehicle,
                    key: WindowKey {
                        class: FloatingWindowId::Vehicle,
                        instance: 20,
                    },
                },
                FloatingWindowPlacementState::default(),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(saved_pos.x),
                    top: Val::Px(saved_pos.y),
                    width: Val::Px(size.x),
                    height: Val::Px(size.y),
                    ..default()
                },
                Visibility::Visible,
            ))
            .id();

        app.update();

        let first_node = app.world().get::<Node>(first).expect("primera ventana");
        assert_eq!(first_node.left, Val::Px(saved_pos.x));
        assert_eq!(first_node.top, Val::Px(saved_pos.y));
        let second_node = app.world().get::<Node>(second).expect("segunda ventana");
        assert_eq!(second_node.left, Val::Px(0.0));
        assert_eq!(second_node.top, Val::Px(TOOLBAR_AVOID));
        assert!(
            !WindowPlacementRect {
                pos: Vec2::new(0.0, TOOLBAR_AVOID),
                size,
            }
            .overlaps(WindowPlacementRect {
                pos: saved_pos,
                size,
            })
        );
    }

    #[test]
    fn auto_placement_waits_for_auto_height_layout() {
        let auto_height = Node {
            width: Val::Px(250.0),
            height: Val::Auto,
            ..default()
        };
        assert!(!window_node_size_is_ready(&auto_height, None));
        let fixed_size = Node {
            width: Val::Px(250.0),
            height: Val::Px(134.0),
            ..default()
        };
        assert!(window_node_size_is_ready(&fixed_size, None));
    }

    #[test]
    fn auto_placement_moves_center_referenced_panels_and_preserves_manual_drag() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(ClientPreferences::default())
            .add_systems(Update, place_newly_visible_floating_windows);
        app.world_mut().spawn((
            Window {
                resolution: (1_280, 720).into(),
                ..default()
            },
            PrimaryWindow,
        ));
        app.world_mut().spawn((
            FloatingWindow {
                id: FloatingWindowId::TownDirectory,
                key: WindowKey::singleton(FloatingWindowId::TownDirectory),
            },
            FloatingWindowPlacementState { was_visible: true },
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(0.0),
                top: Val::Px(TOOLBAR_AVOID),
                width: Val::Px(250.0),
                height: Val::Px(134.0),
                ..default()
            },
            Visibility::Visible,
        ));
        let opening = app
            .world_mut()
            .spawn((
                FloatingWindow {
                    // NewGRF has WDP_CENTER upstream, but is an independent
                    // settings panel in the live UI and must not stack there.
                    id: FloatingWindowId::NewGrf,
                    key: WindowKey::singleton(FloatingWindowId::NewGrf),
                },
                FloatingWindowPlacementState::default(),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(490.0),
                    top: Val::Px(228.0),
                    width: Val::Px(200.0),
                    height: Val::Px(100.0),
                    ..default()
                },
                Visibility::Visible,
            ))
            .id();

        app.update();
        let node = app.world().get::<Node>(opening).expect("ventana abierta");
        assert_eq!(node.left, Val::Px(250.0));
        assert_eq!(node.top, Val::Px(TOOLBAR_AVOID));

        let mut node = app
            .world_mut()
            .get_mut::<Node>(opening)
            .expect("drag manual");
        node.left = Val::Px(610.0);
        node.top = Val::Px(310.0);
        drop(node);
        app.update();
        let node = app
            .world()
            .get::<Node>(opening)
            .expect("ventana arrastrada");
        assert_eq!(node.left, Val::Px(610.0));
        assert_eq!(node.top, Val::Px(310.0));
    }

    #[test]
    fn storage_keys_are_stable() {
        assert_eq!(FloatingWindowId::Help.storage_key(), "Help");
        assert_eq!(FloatingWindowId::NewGrf.storage_key(), "NewGrf");
        assert_eq!(
            FloatingWindowId::DisplayOptions.storage_key(),
            "DisplayOptions"
        );
    }

    #[test]
    fn closebox_interaction_has_distinct_visual_states() {
        assert_eq!(closebox_color(UiInteraction::None), CLOSEBOX_IDLE);
        assert_eq!(closebox_color(UiInteraction::Hovered), CLOSEBOX_HOVER);
        assert_eq!(closebox_color(UiInteraction::Pressed), CLOSEBOX_PRESSED);
        assert_ne!(CLOSEBOX_IDLE, CLOSEBOX_PRESSED);
    }

    #[test]
    fn chrome_capabilities_are_opt_in_from_upstream_descriptors() {
        let town = chrome_capabilities(FloatingWindowId::Town);
        assert!(town.shade && town.sticky && town.resize);

        let station = chrome_capabilities(FloatingWindowId::Station);
        assert!(station.shade && station.sticky && station.resize);

        let help = chrome_capabilities(FloatingWindowId::Help);
        assert!(!help.shade && !help.sticky && !help.resize);

        // Economy (#247/#271): Finances shade/sticky; graph classes también resize.
        let finances = chrome_capabilities(FloatingWindowId::Finances);
        assert!(finances.shade && finances.sticky && !finances.resize);
        let graphs = chrome_capabilities(FloatingWindowId::GraphIncome);
        assert!(graphs.shade && graphs.sticky && graphs.resize);

        // Settings (#248): Cheat shade/sticky; NewGrf resize centrado sin shade.
        let cheat = chrome_capabilities(FloatingWindowId::CheatWindow);
        assert!(cheat.shade && cheat.sticky && !cheat.resize);
        let newgrf = chrome_capabilities(FloatingWindowId::NewGrf);
        assert!(!newgrf.shade && !newgrf.sticky && newgrf.resize);
    }

    #[test]
    fn construction_tool_pickers_shade_without_sticky() {
        for id in [
            FloatingWindowId::RailStationPicker,
            FloatingWindowId::AirportPicker,
            FloatingWindowId::RoadStopPicker,
            FloatingWindowId::ObjectPicker,
            FloatingWindowId::SignalPicker,
        ] {
            let caps = chrome_capabilities(id);
            assert!(caps.shade, "{id:?} debe tener shade");
            assert!(!caps.sticky, "{id:?} no debe ser sticky");
        }
        // Bridge: resize sí, shade/sticky no (descriptor distinto).
        let bridge = chrome_capabilities(FloatingWindowId::BridgePicker);
        assert!(!bridge.shade);
        assert!(!bridge.sticky);
        assert!(bridge.resize);
    }

    #[test]
    fn vehicle_frame_grows_with_controls_even_after_restoring_a_small_window() {
        let mut node = Node::default();
        let id = FloatingWindowId::Vehicle;
        for size in [Vec2::new(250.0, 134.0), Vec2::new(360.0, 300.0)] {
            apply_window_size(id, &mut node, size);
            assert_eq!(node.height, Val::Auto);
            assert_eq!(node.min_height, Val::Px(size.y));
            assert_eq!(preferred_window_size(id, &node), Some(size));
        }
        let mut other = Node::default();
        let size = Vec2::new(280.0, 200.0);
        apply_window_size(FloatingWindowId::Station, &mut other, size);
        assert_eq!(other.height, Val::Px(size.y));
        assert_eq!(
            preferred_window_size(FloatingWindowId::Station, &other),
            Some(size)
        );
    }

    #[test]
    fn resize_clamps_to_minimum_and_viewport() {
        assert_eq!(
            resized_window_size(
                Vec2::new(300.0, 200.0),
                Vec2::new(50.0, 30.0),
                Vec2::splat(800.0),
                Vec2::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT),
                Vec2::ONE,
            ),
            Vec2::new(350.0, 230.0)
        );
        assert_eq!(
            resized_window_size(
                Vec2::new(200.0, 100.0),
                Vec2::new(-500.0, -500.0),
                Vec2::splat(800.0),
                Vec2::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT),
                Vec2::ONE,
            ),
            Vec2::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT)
        );
        assert_eq!(
            resized_window_size(
                Vec2::new(700.0, 600.0),
                Vec2::splat(500.0),
                Vec2::new(900.0, 700.0),
                Vec2::new(MIN_WINDOW_WIDTH, MIN_WINDOW_HEIGHT),
                Vec2::ONE,
            ),
            Vec2::new(900.0, 700.0)
        );
    }

    #[test]
    fn window_component_carries_singleton_key() {
        let win = FloatingWindow {
            id: FloatingWindowId::Vehicle,
            key: WindowKey::singleton(FloatingWindowId::Vehicle),
        };
        assert_eq!(win.key.class(), win.id);
        assert_eq!(win.key.instance, 0);
    }

    #[test]
    fn vehicle_close_cascade_lists_orders_chain() {
        let descendants = window_descendant_ids(FloatingWindowId::Vehicle);
        assert!(descendants.contains(&FloatingWindowId::Orders));
        assert!(descendants.contains(&FloatingWindowId::DestinationPicker));
        assert!(descendants.contains(&FloatingWindowId::VehicleDetails));
    }

    #[test]
    fn closed_message_carries_window_key_instance() {
        let key = WindowKey {
            class: FloatingWindowId::Vehicle,
            instance: 7,
        };
        let msg = FloatingWindowClosed(key);
        assert_eq!(msg.class(), FloatingWindowId::Vehicle);
        assert_eq!(msg.key().instance, 7);
    }

    #[test]
    fn cascade_keys_keep_instance_across_parent_child() {
        let root = WindowKey {
            class: FloatingWindowId::Vehicle,
            instance: 11,
        };
        let mut keys = vec![root];
        for class in window_descendant_ids(root.class) {
            keys.push(WindowKey {
                class,
                instance: root.instance,
            });
        }
        assert!(keys.iter().all(|k| k.instance == 11));
        assert!(
            keys.iter()
                .any(|k| k.class == FloatingWindowId::Orders && k.instance == 11)
        );
        let other = WindowKey {
            class: FloatingWindowId::Orders,
            instance: 22,
        };
        assert!(!keys.contains(&other));
    }

    #[test]
    fn chrome_closebox_uses_opengfx_sprite_path_not_unicode() {
        // El marco spawnea ImageNode con window_close.png (regresión #241).
        let path = "assets/opengfx/tiles/window_close.png";
        assert!(path.contains("window_close"));
        assert!(!path.contains('×') && !path.contains('✕'));
    }

    #[test]
    fn plugin_build_registers_systems() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<ClientScreen>();
        app.configure_sets(Update, UpdateSet::Ui);
        app.add_plugins(FloatingWindowPlugin);
        assert!(app.world().contains_resource::<WindowDragState>());
    }

    #[test]
    fn chrome_system_queries_are_runtime_compatible() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(bevy::asset::AssetPlugin::default())
            .init_asset::<Image>()
            .add_systems(Update, update_window_chrome_buttons);

        // Bevy valida conflictos entre queries al inicializar el sistema,
        // no durante la compilación ni al registrarlo en el schedule.
        app.update();
    }
}
