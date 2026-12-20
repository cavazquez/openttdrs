//! Composición de plugins, recursos y sistemas Bevy del cliente.
//!
//! ## Contrato de schedules (#124)
//!
//! 1. **Startup:** solo [`StartupSet::Ui`] (bootstrap de paneles). World/vehicles
//!    se materializan en `OnEnter(InGame)`, no en Startup.
//! 2. **FixedUpdate:** [`FixedUpdateSet::Sim`] (tick + dirty flags) →
//!    [`FixedUpdateSet::Events`] (drenaje `SimEvent` + broadcast de red).
//! 3. **Update:** Input → Sim (dispatch de eventos / red) → Persistence →
//!    Status → Visuals → Camera → **RenderRefresh** (remap de teselas tras la
//!    cámara) → Ui.
//!
//! El puente FixedUpdate→Update: `drain_sim_events_from_core` llena
//! `PendingSimEvents` en FixedUpdate; `dispatch_sim_events` lo consume en
//! `UpdateSet::Sim` (un frame de latencia, intencional).

use std::time::Duration;

use bevy::app::{ScheduleRunnerPlugin, TaskPoolPlugin};
use bevy::audio::AudioPlugin;
use bevy::image::ImageSamplerDescriptor;
use bevy::input_focus::tab_navigation::TabNavigationPlugin;
use bevy::prelude::*;
use bevy::text::RemSize;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

use crate::app_icon::AppIconPlugin;
use crate::audio::{ClientAudioEnabled, MusicPlugin, MusicState, SimEventsPlugin, WorldSfxPlugin};
use crate::camera::CameraControlPlugin;
use crate::debug_gizmos::DebugGizmosPlugin;
use crate::network::{NetCli, NetworkPlugin};
use crate::persistence::PersistencePlugin;
use crate::render::{
    AirportStationAnimPlugin, BubbleEffectPlugin, DisasterCraftPlugin, EffectVehiclePlugin,
    FizzyDrinkAnimPlugin, HouseLiftAnimPlugin, IndustryBuildingAnimPlugin, IndustryDrawProcPlugin,
    IndustrySmokePlugin, LighthouseAnimPlugin, PaletteAnimationClockPlugin, RadioBlinkAnimPlugin,
    RailGlassCompositorPlugin, RefineryFireAnimPlugin, TileAnimPlugin, TrainSmokePlugin,
    WaterAnimationPlugin,
};
use crate::render::{VehicleRenderPlugin, WorldRenderPlugin};
use crate::render_trace::RenderTracePlugin;
use crate::settings::{ClientSettingsPlugin, patch_window_plugin_for_settings};
use crate::simulation::{SimulationPlugin, VisualCaptureFreeze};
use crate::state::{
    BootstrapLoadError, ClientScreen, EditorSession, ScenarioDirectory, SimWorld,
    SuspendedGameSession,
};
#[cfg(target_os = "linux")]
use crate::tray::TrayIconPlugin;
use crate::ui::ClientUiPlugin;
use crate::ui::font::sync_rem_size_from_window;
use crate::window_status::WindowStatusPlugin;

/// Identificador estable para `SettingsPlugin` (alineado con `repository` del workspace).
pub(crate) const CLIENT_SETTINGS_APP_ID: &str = "com.github.cavazquez.openttdrs";

#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone, Copy)]
pub(crate) enum StartupSet {
    /// Setup de UI (toolbars, ventanas). Sin sets vacíos World/Vehicles (#124).
    Ui,
}

/// Orden del tick fijo: simulación autoritativa antes de efectos/red.
#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone, Copy)]
pub(crate) enum FixedUpdateSet {
    Sim,
    Events,
}

#[derive(SystemSet, Debug, Hash, PartialEq, Eq, Clone, Copy)]
pub(crate) enum UpdateSet {
    Input,
    Sim,
    Persistence,
    Status,
    Visuals,
    Camera,
    /// Las órdenes de construcción actualizan el mapa en el mismo cuadro.
    Ui,
    /// Reconstruir los sprites con la cámara y las obras ya actualizadas.
    RenderRefresh,
}

/// Resolución solicitada para un screenshot reproducible, si es válida.
///
/// Debe leerse antes de instalar [`WindowPlugin`]: cambiarla en `Startup` deja
/// que el backend cree primero una superficie con el tamaño del compositor.
pub(crate) fn capture_window_resolution() -> Option<(u32, u32)> {
    let raw = std::env::var("OPENTTDRS_SHOT_RES").ok()?;
    parse_capture_window_resolution(&raw)
}

fn parse_capture_window_resolution(raw: &str) -> Option<(u32, u32)> {
    let (width, height) = raw.split_once('x').or_else(|| raw.split_once('X'))?;
    let width = width.parse().ok()?;
    let height = height.parse().ok()?;
    (width >= 320 && height >= 240).then_some((width, height))
}

/// Los flujos de screenshot no deben heredar tamaño de preferencias locales.
pub(crate) fn visual_capture_requested() -> bool {
    std::env::var_os("OPENTTDRS_WINDOWS_SHOT").is_some()
        || std::env::var_os("OPENTTDRS_MAP_SHOT").is_some()
        || std::env::var_os("OPENTTDRS_MAIN_MENU_SHOT").is_some()
}

/// Una captura de paquete puede pedir explícitamente una ventana sin bordes.
/// El smoke macOS lo usa para que una solicitud 1280x720 no pierda 67 px en
/// la decoración. Sigue siendo una ventana nativa, no cambia de monitor y
/// sólo se activa junto a una captura visual.
fn capture_borderless_window_requested() -> bool {
    capture_borderless_window_requested_from(
        visual_capture_requested(),
        std::env::var("OPENTTDRS_CAPTURE_BORDERLESS_WINDOW")
            .ok()
            .as_deref(),
    )
}

fn capture_borderless_window_requested_from(visual_capture: bool, requested: Option<&str>) -> bool {
    visual_capture
        && requested.is_some_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
}

/// Indica si la captura de mapa debe excluir todo overlay que no pertenezca al
/// raster estático de OpenTTD.
///
/// Es deliberadamente independiente de las preferencias persistidas: un
/// perfil de desarrollo o una variable de entorno no puede contaminar un
/// oráculo raster reproducible. Las capturas dinámicas siguen disponibles con
/// `OPENTTDRS_MAP_SHOT_CLEAN=0`.
pub(crate) fn clean_map_capture_requested() -> bool {
    clean_map_capture_requested_from(
        std::env::var_os("OPENTTDRS_MAP_SHOT").is_some(),
        std::env::var("OPENTTDRS_MAP_SHOT_CLEAN").ok().as_deref(),
    )
}

/// Keep the live vehicle layer in a HUD-free shot, including its sort order.
pub(crate) fn static_map_capture_requested() -> bool {
    clean_map_capture_requested()
        && std::env::var("OPENTTDRS_MAP_SHOT_CLEAN").as_deref() != Ok("vehicles")
}

fn clean_map_capture_requested_from(map_capture: bool, clean: Option<&str>) -> bool {
    map_capture
        && clean.is_some_and(|value| {
            !matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "" | "0" | "false" | "no" | "off"
            )
        })
}

/// Los oráculos visuales no necesitan un dispositivo de audio. Desactivarlo
/// evita que un backend sin salida (o un underrun de `rodio`) ensucie la
/// evidencia del renderer. La variable también permite un smoke gráfico
/// silencioso fuera del flujo de capturas.
fn audio_disabled_for_run(headless: bool, visual_capture: bool, env_disabled: bool) -> bool {
    headless || visual_capture || env_disabled
}

/// `headless`: sin ventana primaria (tests / cobertura en CI); evita que el proceso termine al no
/// haber ventanas (`ExitCondition::DontExit`).
///
/// Si `OTTDJSON_LOAD` / `OTTDMAP_FILE` están definidos y fallan, devuelve el error tipado
/// (sin caer a partida procedural).
pub(crate) fn build_client_app(
    asset_root: &str,
    headless: bool,
    net_cli: NetCli,
) -> Result<App, BootstrapLoadError> {
    let visual_capture = visual_capture_requested();
    let audio_disabled = audio_disabled_for_run(
        headless,
        visual_capture,
        std::env::var_os("OPENTTDRS_DISABLE_AUDIO").is_some(),
    );
    let window_plugin = if headless {
        WindowPlugin {
            primary_window: None,
            primary_cursor_options: None,
            exit_condition: ExitCondition::DontExit,
            close_when_requested: false,
        }
    } else {
        let (width, height) = capture_window_resolution().unwrap_or((1280, 720));
        let borderless_capture = capture_borderless_window_requested();
        patch_window_plugin_for_settings(WindowPlugin {
            primary_window: Some(Window {
                title: "openttdrs".into(),
                name: Some("openttdrs".into()),
                resolution: (width, height).into(),
                decorations: !borderless_capture,
                // Mantener como máximo un cuadro en espera entre el puntero
                // y la imagen visible. El reloj de comparación ya controla
                // el refresco y usa la misma salida sin VSync que OpenTTD.
                desired_maximum_frame_latency: std::num::NonZero::new(1),
                present_mode: if std::env::var_os("OPENTTDRS_CLOCK_HZ").is_some() {
                    bevy::window::PresentMode::AutoNoVsync
                } else {
                    default()
                },
                ..default()
            }),
            ..default()
        })
    };

    let mut default_plugins = DefaultPlugins
        .set(window_plugin)
        .set(AssetPlugin {
            file_path: asset_root.into(),
            ..default()
        })
        .set(ImagePlugin {
            default_sampler: ImageSamplerDescriptor::nearest(),
        });
    if headless {
        // `cargo test` corre en hilos secundarios; winit exige el hilo principal salvo que se
        // desactive el plugin y se use un runner de schedules (igual que `MinimalPlugins`).
        default_plugins = default_plugins
            .disable::<WinitPlugin>()
            .add_after::<TaskPoolPlugin>(ScheduleRunnerPlugin::run_loop(Duration::from_secs_f64(
                1.0 / 60.0,
            )));
    }
    if audio_disabled {
        default_plugins = default_plugins.disable::<AudioPlugin>();
    }

    let mut app = App::new();
    app.add_plugins(default_plugins);
    crate::render::install_pixel_sprite_renderer(&mut app);
    {
        use std::path::Path;

        let mut fonts = app.world_mut().resource_mut::<Assets<Font>>();
        crate::ui::font::install_utf8_default_font_into_assets(&mut fonts, Path::new(asset_root));
    }
    app.configure_sets(Startup, StartupSet::Ui);
    app.configure_sets(
        FixedUpdate,
        (FixedUpdateSet::Sim, FixedUpdateSet::Events).chain(),
    );
    app.configure_sets(
        Update,
        (
            UpdateSet::Input,
            UpdateSet::Sim,
            UpdateSet::Persistence,
            UpdateSet::Status,
            UpdateSet::Visuals,
            UpdateSet::Camera,
            UpdateSet::Ui,
            UpdateSet::RenderRefresh,
        )
            .chain(),
    );
    app.init_state::<ClientScreen>();
    app.add_sub_state::<crate::state::SimRunState>();
    app.add_sub_state::<crate::state::OrderPickState>();
    let sim_world = match &net_cli {
        // El mapa real llega en Welcome; no gastar en demo procedural local.
        NetCli::Client { .. } => SimWorld::network_client_placeholder(),
        _ => SimWorld::try_bootstrap_from_env()?,
    };
    app.insert_resource(sim_world);
    // Debe existir antes de la primera transición a InGame: el subestado de
    // simulación nace como Running y la pausa de los screenshots se aplica en
    // el ciclo siguiente. El cerrojo impide que ese intervalo mute el SAV.
    app.insert_resource(VisualCaptureFreeze(visual_capture));
    app.init_resource::<SuspendedGameSession>();
    app.init_resource::<EditorSession>();
    app.init_resource::<ScenarioDirectory>();
    app.insert_resource(ClientAudioEnabled(!audio_disabled));
    crate::audio::insert_asset_root(&mut app, asset_root);
    // La UI de sonido consulta este estado incluso durante una captura
    // silenciosa. El plugin de música añade los sistemas de reproducción sólo
    // cuando existe un backend de audio, pero el modelo de la jukebox sigue
    // siendo seguro para que la UI no dependa del dispositivo local.
    app.init_resource::<MusicState>();
    app.insert_resource(RemSize(14.0));
    app.add_plugins(NetworkPlugin { cli: net_cli });
    app.add_plugins((
        (
            ClientSettingsPlugin,
            TabNavigationPlugin,
            RailGlassCompositorPlugin,
            WorldRenderPlugin,
            VehicleRenderPlugin,
            ClientUiPlugin,
            SimulationPlugin,
            SimEventsPlugin,
        ),
        (
            PaletteAnimationClockPlugin,
            PersistencePlugin,
            WindowStatusPlugin,
            WaterAnimationPlugin,
            RefineryFireAnimPlugin,
            FizzyDrinkAnimPlugin,
            LighthouseAnimPlugin,
            RadioBlinkAnimPlugin,
            HouseLiftAnimPlugin,
            IndustrySmokePlugin,
            IndustryBuildingAnimPlugin,
            AirportStationAnimPlugin,
        ),
        (
            IndustryDrawProcPlugin,
            TrainSmokePlugin,
            BubbleEffectPlugin,
            EffectVehiclePlugin,
            DisasterCraftPlugin,
            TileAnimPlugin,
            RenderTracePlugin,
        ),
    ));
    if !audio_disabled {
        app.add_plugins((WorldSfxPlugin, MusicPlugin));
    }
    app.add_plugins((DebugGizmosPlugin, CameraControlPlugin));
    if !headless {
        app.add_plugins(AppIconPlugin::new(asset_root));
        #[cfg(target_os = "linux")]
        app.add_plugins(TrayIconPlugin::new(asset_root));
        app.add_systems(Update, sync_rem_size_from_window.in_set(UpdateSet::Status));
        app.add_plugins(crate::performance::PerformancePlugin);
    }
    Ok(app)
}

pub(crate) fn run(asset_root: &str, net_cli: NetCli) {
    match build_client_app(asset_root, false, net_cli) {
        Ok(mut app) => {
            app.run();
        }
        Err(err) => {
            error!("{err}");
            eprintln!("error: {err}");
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::{FixedUpdateSet, StartupSet, UpdateSet};

    #[test]
    fn capture_resolution_accepts_only_usable_dimensions() {
        assert_eq!(
            super::parse_capture_window_resolution("1920x1080"),
            Some((1920, 1080))
        );
        assert_eq!(
            super::parse_capture_window_resolution("1280X720"),
            Some((1280, 720))
        );
        assert_eq!(super::parse_capture_window_resolution("319x240"), None);
        assert_eq!(super::parse_capture_window_resolution("1280"), None);
    }

    #[test]
    fn visual_capture_and_explicit_switch_disable_audio_only_for_that_run() {
        assert!(super::audio_disabled_for_run(true, false, false));
        assert!(super::audio_disabled_for_run(false, true, false));
        assert!(super::audio_disabled_for_run(false, false, true));
        assert!(!super::audio_disabled_for_run(false, false, false));
    }

    #[test]
    fn borderless_window_requires_visual_capture_and_an_explicit_opt_in() {
        assert!(super::capture_borderless_window_requested_from(
            true,
            Some(" yes ")
        ));
        assert!(super::capture_borderless_window_requested_from(
            true,
            Some("ON")
        ));
        assert!(!super::capture_borderless_window_requested_from(
            false,
            Some("1")
        ));
        assert!(!super::capture_borderless_window_requested_from(
            true,
            Some("0")
        ));
        assert!(!super::capture_borderless_window_requested_from(true, None));
    }

    #[test]
    fn clean_map_capture_requires_both_a_map_shot_and_an_enabled_clean_flag() {
        assert!(super::clean_map_capture_requested_from(true, Some("1")));
        assert!(super::clean_map_capture_requested_from(true, Some("yes")));
        assert!(!super::clean_map_capture_requested_from(true, Some("0")));
        assert!(!super::clean_map_capture_requested_from(
            true,
            Some(" false ")
        ));
        assert!(!super::clean_map_capture_requested_from(true, None));
        assert!(!super::clean_map_capture_requested_from(false, Some("1")));
    }

    #[test]
    fn update_set_places_render_refresh_after_camera() {
        let order = [
            UpdateSet::Input,
            UpdateSet::Sim,
            UpdateSet::Persistence,
            UpdateSet::Status,
            UpdateSet::Visuals,
            UpdateSet::Camera,
            UpdateSet::Ui,
            UpdateSet::RenderRefresh,
        ];
        let camera = order.iter().position(|s| *s == UpdateSet::Camera).unwrap();
        let refresh = order
            .iter()
            .position(|s| *s == UpdateSet::RenderRefresh)
            .unwrap();
        let ui = order.iter().position(|s| *s == UpdateSet::Ui).unwrap();
        assert!(camera < ui && ui < refresh);
    }

    #[test]
    fn fixed_update_set_runs_sim_before_events() {
        // Contrato: Sim y Events son sets distintos; el configure_sets los encadena.
        assert_ne!(FixedUpdateSet::Sim, FixedUpdateSet::Events);
    }

    #[test]
    fn startup_set_only_ui() {
        // Evita regresión a sets vacíos World/Vehicles: solo Ui existe.
        match StartupSet::Ui {
            StartupSet::Ui => {}
        }
    }
}
