use crate::command::Command;
use crate::company::CompanyId;
use crate::map::{Tile, TileCoord};
use std::collections::{HashMap, HashSet, VecDeque};

/// Oferta efímera de una preview exclusiva de motor.
///
/// `OpenTTD` la guarda en el pool `Engine` (`preview_company`,
/// `preview_asked`, `preview_wait`). El catálogo propio conserva las
/// definiciones de motor en `GameState`, por lo que esta parte mutable vive en
/// el runtime y se reconstruye al reanudar el ciclo de calendario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnginePreviewOffer {
    /// Compañía que puede aceptar ahora; `None` significa que se busca la
    /// siguiente candidata durante la próxima comprobación diaria.
    pub company: Option<CompanyId>,
    /// Días restantes de la ventana de aceptación.
    pub wait_days: u8,
    /// Máscara de compañías ya consultadas para este motor.
    pub asked_companies: u16,
}

/// Un intento de `CreateNewIndustry` durante la creación procedural del mundo.
///
/// Es diagnóstico efímero: conserva exactamente el prefijo que gobierna el
/// RNG y si el constructor creó la industria, pero nunca se serializa en un
/// `.sav` ni participa de la simulación ordinaria.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenerationIndustryAttempt {
    pub ordinal: u32,
    pub industry_type: u16,
    pub x: u32,
    pub y: u32,
    pub random_var8f: u32,
    pub initial_random_bits: u16,
    pub layout_index: u32,
    pub succeeded: bool,
}

/// Metadatos mínimos que `AfterLoadGame()` necesita para reconstruir campos
/// de partidas SAV anteriores a `SLV_32`.
///
/// Es deliberadamente efímero: una vez ejecutada la pasada, el save no debe
/// volver a considerarse legacy ni consumir otra vez el stream de `Random()`.
#[derive(Debug, Clone)]
pub(crate) struct LegacySavIndustry {
    pub(crate) industry_id: u32,
    pub(crate) pos: TileCoord,
    pub(crate) industry_type: u16,
    pub(crate) width: i32,
    pub(crate) height: i32,
}

#[derive(Debug, Clone)]
pub(crate) struct LegacySavAfterload {
    pub(crate) version: u16,
    pub(crate) industries: Vec<LegacySavIndustry>,
}

/// Job de `CargoDist` que `OpenTTD` ya inició pero todavía no integró en los
/// `FlowStat` de las estaciones.
///
/// El grafo, ajustes y fecha se persisten; el scratch del solver se reconstruye.
/// Sólo se publica al llegar a la oportunidad nativa de `JoinNext`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PendingLinkGraphJob {
    pub join_date: u32,
    pub jobs: Vec<(crate::cargo::CargoType, crate::cargodist::parity::Job)>,
    #[serde(skip)]
    worker: Option<LinkGraphWorker>,
}

type LinkGraphWorker = std::sync::Arc<std::sync::OnceLock<Option<crate::flow_stat::StationFlows>>>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum CargoRoutingPause {
    #[default]
    Ready,
    AfterLoad,
}

impl PendingLinkGraphJob {
    #[must_use]
    pub fn new(
        join_date: u32,
        jobs: Vec<(crate::cargo::CargoType, crate::cargodist::parity::Job)>,
    ) -> Self {
        let mut pending = Self {
            join_date,
            jobs,
            worker: None,
        };
        pending.start_worker();
        pending
    }

    pub(crate) fn start_worker(&mut self) {
        if self.worker.is_some() {
            return;
        }
        let output = std::sync::Arc::new(std::sync::OnceLock::new());
        self.worker = Some(std::sync::Arc::clone(&output));
        let jobs = self
            .jobs
            .iter()
            .map(|(cargo, job)| (*cargo, job.input_snapshot()))
            .collect();
        rayon::spawn(move || {
            // A failed worker must still signal completion. Synchronous replay
            // then retries on the same inputs and reports the solver panic.
            let flows = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::linkgraph_parity::station_flows_from_jobs(jobs)
            }))
            .ok();
            let _ = output.set(flows);
        });
    }

    pub(crate) fn is_ready(&self) -> bool {
        self.worker
            .as_ref()
            .is_some_and(|worker| worker.get().is_some())
    }

    pub(crate) fn join(mut self) -> crate::flow_stat::StationFlows {
        self.start_worker();
        if let Some(flows) = self
            .worker
            .as_ref()
            .and_then(|worker| worker.wait().as_ref())
        {
            return flows.clone();
        }
        crate::linkgraph_parity::station_flows_from_jobs(self.jobs)
    }
}

/// Indices/caches efímeros y frontera persistente de `CargoDist`.
///
/// El serializer sólo guarda `station_flows` y las entradas de jobs pendientes.
/// Los demás campos se reconstruyen/limpian después de cargar un save.
#[derive(Debug, Clone)]
pub struct SimulationRuntime {
    /// Comandos locales aceptados en esta partida. El editor compara el
    /// valor con su última escritura, sin mezclar otras sesiones del proceso.
    pub player_command_revision: u64,
    /// Strings genéricos Action4 del stack activo (no se persisten).
    pub newgrf_string_catalog: crate::newgrf_text::NewGrfStringCatalog,
    /// `VehicleID -> slot` y topología de consists, validados al comienzo de cada tick.
    pub fleet_index: crate::fleet_index::FleetIndex,

    /// Teselas propias de estaciones/terminales -> slots de estación.
    pub terminal_spatial_index: crate::fleet_index::TerminalSpatialIndex,

    /// Depósitos por tipo; evita barridos repetidos de mapas grandes.
    pub depot_spatial_index: crate::depot::DepotSpatialIndex,

    /// Caché efímera de rutas A* (no persistida).
    pub path_cache: crate::pathfinder::PathCache,

    /// Ingresos recién cobrados (drenados por el cliente para texto flotante).
    pub pending_income_popups: Vec<super::IncomePopup>,

    /// Eventos del tick para audio/FX/UI en el cliente.
    pub pending_sim_events: crate::sim_events::SimEventQueue,

    /// Teselas industriales con `m1` mutado este tick (obra P6 → remap cliente).
    pub industry_tile_dirty: Vec<TileCoord>,

    /// Traza ordenada de intentos `CreateNewIndustry` de la generación actual.
    ///
    /// Sólo la consulta `world-raw --generate` la exporta para comparar contra
    /// `OpenTTD`; una partida cargada o un `.sav` no conserva este diagnóstico.
    pub industry_generation_attempts: Vec<GenerationIndustryAttempt>,

    /// Muestras opcionales del scheduler diario de industrias.
    ///
    /// El runner de paridad las habilita explícitamente para reproducir el
    /// corte post-timer del hook de `OpenTTD`. Permanecen fuera de JSON/SAV y la
    /// ruta normal sólo paga una comprobación booleana.
    pub industry_scheduler_trace_enabled: bool,
    pub industry_scheduler_trace_samples: Vec<crate::IndustrySchedulerTraceSample>,

    /// Industrias que recibieron una entrega directa durante `LoadUnloadStation`.
    ///
    /// `OpenTTD` difiere `TriggerIndustryProduction` hasta que terminó de
    /// descargar/cargar todos los vehículos de la estación. El vector evita
    /// producir la carga nueva antes de la fase de carga del mismo tick y se
    /// consume justo después de `load_vehicles`.
    pub pending_industry_deliveries: Vec<usize>,

    /// Monitores efímeros de `CargoMonitor` (`_cargo_pickups`/
    /// `_cargo_deliveries`). No se persisten: los `GameScripts` vuelven a
    /// activarlos después de cargar una partida.
    pub cargo_monitor: crate::cargo_monitor::CargoMonitor,

    /// Teselas de paisaje (nieve estacional, etc.) mutadas este tick → remap cliente.
    pub landscape_tile_dirty: Vec<TileCoord>,

    /// Vanilla lift movement already projected by the client's retained child.
    /// Other changes to the same house still use `landscape_tile_dirty`.
    pub house_lift_animation_dirty: Vec<TileCoord>,

    /// Vanilla radar/wind frame notices. The client's retained overlays can
    /// project `m7`; unrelated airport changes remain in the general deltas.
    pub airport_tile_animation_dirty: Vec<TileCoord>,

    /// Teselas visitadas por `RunTileLoop` este tick (una pasada LFSR; no persistido).
    pub tile_loop_visited: Vec<(TileCoord, Tile)>,

    /// Teselas con señales cuyo estado verde/rojo cambió este tick (remap cliente).
    pub signal_tile_dirty: Vec<TileCoord>,

    /// Cola `_globset`: teselas que invalidan señales (movimiento / construcción).
    pub signal_globset: crate::rail_signals::SignalGlobSet,

    /// Índice efímero de señales; evita barridos completos por cada drenado.
    pub signal_spatial_index: crate::rail_signals::SignalSpatialIndex,

    /// Teselas con reserva PBS activa cuyo `m2_hi` cambió (remap cliente).
    pub reservation_tile_dirty: Vec<TileCoord>,

    /// Conjunto de teselas con reserva PBS del tick anterior (sincronización mapa).
    pub reservation_tiles_active: HashSet<TileCoord>,

    /// Eventos de noticia recién creados (consumidos por el cliente).
    pub pending_news_events: Vec<crate::news::PendingNewsEvent>,

    /// Claves `(vehículo, tipo de aviso)` ya notificadas mientras persiste la condición.
    pub news_advice_sent: HashSet<u64>,

    /// Último día de calendario en que se ejecutó purga de noticias antiguas.
    pub news_last_purge_day: u64,

    /// Motores cuya introducción ya fue procesada por el ticker de noticias.
    pub engine_available_news_sent: HashSet<u16>,
    /// Evita convertir un save cargado en una ráfaga de noticias históricas.
    pub engine_available_news_initialized: bool,

    /// Ofertas exclusivas activas, indexadas por `EngineID`.
    pub engine_preview_offers: HashMap<u16, EnginePreviewOffer>,

    /// Bordes del reloj de calendario en el tick actual.
    pub calendar_triggers: crate::timer::TimerTriggers,

    /// Bordes del reloj de economía en el tick actual.
    pub economy_triggers: crate::timer::TimerTriggers,

    /// Tracer de paridad opcional (coste cero si es `None`; no se persiste).
    pub parity: Option<crate::parity::ParityTracer>,

    /// Slots `SPR_SHORE_BASE + 0..17` desde Action5 `0x0D` (`None` = `OpenGFX`).
    /// Se reconstruye al aplicar el stack; no se persiste en el save.
    pub shore_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 catenary `0x05` (wires/entrances/pylons; `None` = `OpenGFX`).
    pub catenary_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 signal graphics `0x04` (240; `None` = `OpenGFX`).
    pub signal_action5_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 foundations `0x06` (90; `None` = `OpenGFX`).
    pub foundation_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 one-way roads `0x09` (18; `None` = `OpenGFX`).
    pub oneway_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 road stops `0x11` (8; `None` = `OpenGFX`). No es el catálogo Action0 `RoadStops`.
    pub roadstop_action5_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 `OpenTTD` GUI `0x15` (192; `None` = sprite base).
    pub openttd_gui_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 airport preview `0x16` (9; `None` = preview vanilla).
    pub airport_preview_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 bridge decks `0x1B` (24; `None` = `OpenGFX`).
    pub bridge_decks_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 canals `0x08` (65; `None` = `OpenGFX`).
    pub canal_action5_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 2CC colour maps `0x0A` (256; `None` = `OpenGFX`).
    pub twocc_action5_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Slots Action5 tramway `0x0B` (119; `None` = `OpenGFX`).
    pub tramway_action5_newgrf_sprites: Vec<Option<crate::newgrf_sprites::DecodedSprite>>,

    /// Último modo de depósito que cubrió Action5 tramway; el bloque base
    /// `openttd.grf` aporta la variante inicial con vía.
    pub tramway_depot_replacement: crate::newgrf_sprites::TramwayDepotReplacement,

    /// Overrides Action3 `RailType` `Signals`, indexados por `RailType` vanilla.
    pub rail_signal_newgrf: Vec<Option<crate::rail_type::RailSignalSpriteSpec>>,

    /// Action3 `TrackOverlay` por `RailType` (selector 1).
    pub rail_type_overlay_newgrf: Vec<Option<crate::rail_type::RailSignalSpriteSpec>>,

    /// Action3 `Underlay` por `RailType` (selector 0).
    pub rail_type_underlay_newgrf: Vec<Option<crate::rail_type::RailSignalSpriteSpec>>,

    /// Action3 `GroundComplete` por `RailType` (selector 12). Se usa cuando
    /// el tipo activa `RailTypeFlag::NoSpriteCombine`.
    pub rail_type_ground_complete_newgrf: Vec<Option<crate::rail_type::RailSignalSpriteSpec>>,

    /// Action3 `Depot` por `RailType` (selector 8). Sustituye las seis capas
    /// de fachada que `DrawRailTileSeq` desplaza desde `SPR_RAIL_DEPOT_SE_1`.
    pub rail_type_depot_newgrf: Vec<Option<crate::rail_type::RailSignalSpriteSpec>>,

    /// Action3 `Tunnel` por `RailType` (selector 3). Es la superficie de la
    /// boca que `OpenTTD` dibuja encima del portal base cuando el railtype usa
    /// overlays.
    pub rail_type_tunnel_newgrf: Vec<Option<crate::rail_type::RailSignalSpriteSpec>>,

    /// Action3 `TunnelPortal` por `RailType` (selector 10). Es el overlay de
    /// la fachada de túnel; su base vanilla se conserva si el grupo no
    /// resuelve una vista para el clima/fecha actuales.
    pub rail_type_tunnel_portal_newgrf: Vec<Option<crate::rail_type::RailSignalSpriteSpec>>,

    /// Props Action0 runtime por `RailType` vanilla.
    pub rail_type_props: [crate::rail_type::RailTypeRuntimeProps; 4],

    /// Badges asociados a cada `RailType` vanilla/custom representable
    /// (`Action0` prop `0x1E`), indexados por el id de vía.
    pub rail_type_badges: [Vec<u16>; 4],

    /// Techos Action0 `0x14` por `RailType` vanilla (`0` = sin límite).
    /// Espejo de `rail_type_props[].max_speed` para callers existentes.
    pub rail_type_max_speed: [u16; 4],

    /// Últimos `FlowStat` publicados; persisten hasta el próximo join.
    pub station_flows: crate::flow_stat::StationFlows,

    /// Reconstrucciones completas de `station_flows` desde que se creó este runtime.
    ///
    /// Contador diagnóstico para detectar regresiones en el hot path de `CargoDist`;
    /// no forma parte del estado autoritativo ni se persiste.
    pub station_flow_rebuilds: u64,

    /// Solver results keyed by exact per-cargo inputs; never serialized.
    pub(crate) station_flow_cache: crate::linkgraph_parity::StationFlowCache,

    /// Jobs de link graph en vuelo, publicados en orden entre spawn y join.
    pub pending_linkgraph_jobs: Vec<PendingLinkGraphJob>,

    /// A loaded/spawned routing frontier may be empty without needing a solver.
    pub(crate) cargo_routing_initialized: bool,

    /// `AfterLoad` pause control also holds a due job outside fraction 19.
    pub(crate) cargo_routing_pause: CargoRoutingPause,

    /// Grabador opcional: cada `apply_command` exitoso se encola (plan IA progresiva).
    pub command_recorder: Option<VecDeque<Command>>,

    /// Diagnósticos `NewGRF` del último apply (listas truncadas, badges inválidos, …).
    /// No se persiste; se reconstruye al reaplicar el stack.
    pub newgrf_diagnostics: Vec<String>,

    /// Motivo textual del último rechazo CB31, sólo durante el comando actual.
    /// No se persiste y se consume únicamente si el HUD reporta ese vehículo.
    pub last_vehicle_start_stop_diagnostic:
        Option<crate::newgrf_callback::VehicleStartStopCallbackDiagnostic>,

    /// Motivo textual del último rechazo CB149 durante la construcción de una
    /// estación ferroviaria. No se persiste y se consume desde el HUD.
    pub last_station_slope_diagnostic:
        Option<crate::newgrf_callback::StationSlopeCallbackDiagnostic>,

    /// Motivo textual del último rechazo CB157 al construir un objeto.
    /// No se persiste y se consume desde el HUD.
    pub last_object_slope_diagnostic: Option<crate::newgrf_callback::ObjectSlopeCallbackDiagnostic>,

    /// Overrides baseset [`crate::SoundId`] → `(grfid, local_id)` `NewGRF` (Action0 prop `0x0A`).
    /// Índice = `SoundId` 0..72; reconstruido al aplicar Sounds.
    pub sound_overrides: [Option<(u32, u8)>; crate::sound_id::SOUND_COUNT],

    /// Cola de reproducción `NewGRF` (drenable por cliente / tests; no se persiste).
    /// El cliente puede drenar a Bevy Audio más adelante; la AC se valida en core.
    pub pending_newgrf_sounds: Vec<crate::sound_effect::PendingNewgrfSound>,

    /// Pasada diferida de `AfterLoadGame()` para SAV `< SLV_32`.
    ///
    /// Se mantiene hasta aplicar el catálogo `NewGRF` para poder resolver
    /// `IndustryBehaviour::PlantOnBuild` de industrias custom. No se persiste.
    pub(crate) legacy_sav_afterload: Option<LegacySavAfterload>,
}

impl Default for SimulationRuntime {
    fn default() -> Self {
        Self::new()
    }
}

impl SimulationRuntime {
    /// Crea un runtime con valores por defecto apropiados para una nueva partida.
    #[must_use]
    pub fn new() -> Self {
        Self {
            player_command_revision: 0,
            newgrf_string_catalog: crate::newgrf_text::NewGrfStringCatalog::default(),
            fleet_index: crate::fleet_index::FleetIndex::default(),
            terminal_spatial_index: crate::fleet_index::TerminalSpatialIndex::default(),
            depot_spatial_index: crate::depot::DepotSpatialIndex::default(),
            path_cache: crate::pathfinder::PathCache::default(),
            pending_income_popups: Vec::new(),
            pending_sim_events: crate::sim_events::SimEventQueue::new(),
            industry_tile_dirty: Vec::new(),
            industry_generation_attempts: Vec::new(),
            industry_scheduler_trace_enabled: false,
            industry_scheduler_trace_samples: Vec::new(),
            pending_industry_deliveries: Vec::new(),
            cargo_monitor: crate::cargo_monitor::CargoMonitor::default(),
            landscape_tile_dirty: Vec::new(),
            house_lift_animation_dirty: Vec::new(),
            airport_tile_animation_dirty: Vec::new(),
            tile_loop_visited: Vec::new(),
            signal_tile_dirty: Vec::new(),
            signal_globset: HashSet::new(),
            signal_spatial_index: crate::rail_signals::SignalSpatialIndex::default(),
            reservation_tile_dirty: Vec::new(),
            reservation_tiles_active: HashSet::new(),
            pending_news_events: Vec::new(),
            news_advice_sent: HashSet::new(),
            news_last_purge_day: 0,
            engine_available_news_sent: HashSet::new(),
            engine_available_news_initialized: false,
            engine_preview_offers: HashMap::new(),
            calendar_triggers: crate::timer::TimerTriggers::default(),
            economy_triggers: crate::timer::TimerTriggers::default(),
            parity: None,
            shore_newgrf_sprites: Vec::new(),
            catenary_newgrf_sprites: Vec::new(),
            signal_action5_newgrf_sprites: Vec::new(),
            foundation_newgrf_sprites: Vec::new(),
            oneway_newgrf_sprites: Vec::new(),
            roadstop_action5_newgrf_sprites: Vec::new(),
            openttd_gui_newgrf_sprites: Vec::new(),
            airport_preview_newgrf_sprites: Vec::new(),
            bridge_decks_newgrf_sprites: Vec::new(),
            canal_action5_newgrf_sprites: Vec::new(),
            twocc_action5_newgrf_sprites: Vec::new(),
            tramway_action5_newgrf_sprites: Vec::new(),
            tramway_depot_replacement: crate::newgrf_sprites::TramwayDepotReplacement::default(),
            rail_signal_newgrf: Vec::new(),
            rail_type_overlay_newgrf: Vec::new(),
            rail_type_underlay_newgrf: Vec::new(),
            rail_type_ground_complete_newgrf: Vec::new(),
            rail_type_depot_newgrf: Vec::new(),
            rail_type_tunnel_newgrf: Vec::new(),
            rail_type_tunnel_portal_newgrf: Vec::new(),
            rail_type_props: crate::rail_type::RailTypeRuntimeProps::defaults(),
            rail_type_badges: std::array::from_fn(|_| Vec::new()),
            rail_type_max_speed: [0; 4],
            station_flows: crate::flow_stat::StationFlows::default(),
            station_flow_rebuilds: 0,
            station_flow_cache: crate::linkgraph_parity::StationFlowCache::default(),
            pending_linkgraph_jobs: Vec::new(),
            cargo_routing_initialized: false,
            cargo_routing_pause: CargoRoutingPause::Ready,
            command_recorder: None,
            newgrf_diagnostics: Vec::new(),
            last_vehicle_start_stop_diagnostic: None,
            last_station_slope_diagnostic: None,
            last_object_slope_diagnostic: None,
            sound_overrides: [None; crate::sound_id::SOUND_COUNT],
            pending_newgrf_sounds: Vec::new(),
            legacy_sav_afterload: None,
        }
    }

    /// Inicia el delta visual de un tick de simulación.
    ///
    /// Las listas de paisaje, señales y reservas se consumen en el cliente después
    /// de `GameState::step`; por eso se limpian al comienzo del tick siguiente,
    /// no al terminar el actual. `tile_loop_visited` y `signal_globset` no se
    /// tocan aquí: el primero se consume en `AnimateAnimatedTiles` del próximo
    /// tick y el segundo puede contener trabajo pendiente de señales.
    pub fn begin_tick_visual_delta(&mut self) {
        // AnimateAnimatedTiles runs before the tile loop. Clear here so a
        // new house animation frame survives until the client consumes it.
        self.landscape_tile_dirty.clear();
        self.house_lift_animation_dirty.clear();
        self.airport_tile_animation_dirty.clear();
        self.signal_tile_dirty.clear();
        self.reservation_tile_dirty.clear();
    }

    /// Limpia las estructuras efímeras manteniendo capacidades asignadas cuando sea apropiado.
    pub fn clear_transient(&mut self) {
        self.pending_income_popups.clear();
        self.pending_sim_events.discard_all();
        self.industry_tile_dirty.clear();
        self.industry_generation_attempts.clear();
        self.industry_scheduler_trace_samples.clear();
        self.pending_industry_deliveries.clear();
        self.landscape_tile_dirty.clear();
        self.house_lift_animation_dirty.clear();
        self.airport_tile_animation_dirty.clear();
        self.tile_loop_visited.clear();
        self.signal_tile_dirty.clear();
        self.signal_globset.clear();
        self.reservation_tile_dirty.clear();
        self.pending_news_events.clear();
        self.pending_newgrf_sounds.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{PendingLinkGraphJob, SimulationRuntime};
    use crate::map::{Map, TileCoord};
    use crate::rail_signals::SignalGlobEntry;

    #[test]
    fn cargo_worker_completion_is_not_a_publication_or_hash_change() {
        let mut state = crate::GameState::new(8, 8);
        state
            .runtime
            .pending_linkgraph_jobs
            .push(PendingLinkGraphJob::new(100, Vec::new()));
        let hash = state.canonical_hash();
        let random = state.random;
        let Some(worker) = state.runtime.pending_linkgraph_jobs[0].worker.as_ref() else {
            panic!("worker starts at spawn");
        };
        worker.wait();
        assert!(state.runtime.pending_linkgraph_jobs[0].is_ready());
        assert!(state.runtime.station_flows.by_station.is_empty());
        assert_eq!(state.random, random);
        assert_eq!(state.canonical_hash(), hash);
    }

    #[test]
    fn cargo_pause_control_blocks_only_due_head_at_native_fraction_19() {
        let mut state = crate::GameState::new(8, 8);
        let held = std::sync::Arc::new(std::sync::OnceLock::new());
        state
            .runtime
            .pending_linkgraph_jobs
            .push(PendingLinkGraphJob {
                join_date: 2,
                jobs: Vec::new(),
                worker: Some(std::sync::Arc::clone(&held)),
            });
        // Default native interval is 8 seconds / 2 = 4 days; half is day 2.
        state.economy_timer.date = 2;
        state.economy_timer.date_fract = 18;
        assert!(state.cargo_routing_ready_to_step());
        state.economy_timer.date_fract = 19;
        assert!(!state.cargo_routing_ready_to_step());
        // A completed follower does not overtake the unfinished head.
        let follower = std::sync::Arc::new(std::sync::OnceLock::new());
        assert!(
            follower
                .set(Some(crate::flow_stat::StationFlows::default()))
                .is_ok()
        );
        state
            .runtime
            .pending_linkgraph_jobs
            .push(PendingLinkGraphJob {
                join_date: 2,
                jobs: Vec::new(),
                worker: Some(follower),
            });
        assert!(!state.cargo_routing_ready_to_step());
        assert!(
            held.set(Some(crate::flow_stat::StationFlows::default()))
                .is_ok()
        );
        assert!(state.cargo_routing_ready_to_step());
        assert_eq!(state.tick.get(), 0);
    }

    #[test]
    fn cargo_afterload_pause_waits_for_due_job_outside_join_window() {
        let mut state = crate::GameState::new(8, 8);
        let held = std::sync::Arc::new(std::sync::OnceLock::new());
        state
            .runtime
            .pending_linkgraph_jobs
            .push(PendingLinkGraphJob {
                join_date: 2,
                jobs: Vec::new(),
                worker: Some(std::sync::Arc::clone(&held)),
            });
        state.economy_timer.date = 3;
        state.economy_timer.date_fract = 7;
        state.prepare_cargo_routing_after_load();
        assert!(!state.cargo_routing_ready_to_step());
        assert!(
            held.set(Some(crate::flow_stat::StationFlows::default()))
                .is_ok()
        );
        assert!(state.cargo_routing_ready_to_step());
        assert_eq!(
            state.runtime.cargo_routing_pause,
            super::CargoRoutingPause::Ready
        );
    }

    #[test]
    fn tick_visual_delta_preserves_cross_tick_work_and_clears_render_deltas() {
        let mut runtime = SimulationRuntime::new();
        let coord = TileCoord::new(3, 4);
        let map = Map::new_flat(8, 8, 0);
        let Some(tile) = map.get(coord) else {
            panic!("la tesela de prueba debe pertenecer al mapa");
        };
        runtime.tile_loop_visited.push((coord, tile));
        runtime
            .signal_globset
            .insert(SignalGlobEntry::any_dir(coord));
        runtime.signal_tile_dirty.push(coord);
        runtime.reservation_tile_dirty.push(coord);
        runtime.landscape_tile_dirty.push(coord);
        runtime.house_lift_animation_dirty.push(coord);
        runtime.airport_tile_animation_dirty.push(coord);

        runtime.begin_tick_visual_delta();

        assert_eq!(runtime.tile_loop_visited.len(), 1);
        assert!(
            runtime
                .signal_globset
                .contains(&SignalGlobEntry::any_dir(coord))
        );
        assert!(runtime.signal_tile_dirty.is_empty());
        assert!(runtime.reservation_tile_dirty.is_empty());
        assert!(runtime.landscape_tile_dirty.is_empty());
        assert!(runtime.house_lift_animation_dirty.is_empty());
        assert!(runtime.airport_tile_animation_dirty.is_empty());
    }
}
