//! Sistemas de avance de simulación independiente del render.

use std::time::Duration;

use bevy::prelude::*;

use openttdrs_core::{SIM_TICKS_PER_SECOND, SimEvent};

use crate::bevy_app::FixedUpdateSet;
use crate::network::{NetworkRole, NetworkRuntime};
use crate::render::{
    RemapMapVisualsPending, VehicleIndex, large_map_viewport_cull_enabled, request_map_visual_remap,
};
use crate::settings::ClientPreferences;
use crate::state::{ClientScreen, SimRunState, SimWorld, sim_is_paused};
use crate::ui::SimHudControls;

/// Frecuencia del tick de simulación (debe coincidir con `Time<Fixed>`).
/// OpenTTD: `1000 / MILLISECONDS_PER_TICK` (~37 Hz, `timer_game_tick.h`).
pub(crate) const SIM_TICK_HZ: f64 = SIM_TICKS_PER_SECOND;

/// Fracción del tick de simulación actual (0..1) para interpolar el render entre pasos.
#[derive(Resource, Default)]
pub(crate) struct SimClock {
    pub(crate) tick_alpha: f32,
    pub(crate) frozen: bool,
}

impl SimClock {
    pub(crate) fn vehicle_pose(
        &self,
        v: &openttdrs_core::Vehicle,
        state: &openttdrs_core::GameState,
    ) -> openttdrs_core::VehiclePose {
        if self.frozen && v.kind == openttdrs_core::VehicleKind::Train {
            return openttdrs_core::VehiclePose::at_tick(v);
        }
        crate::render::vehicle_pose_for_construction(v, self.tick_alpha, state)
    }
}

/// Impide cualquier tick autoritativo durante una captura visual.
///
/// `SimRunState` se crea como `Running` al entrar en `InGame`; la transición
/// solicitada a `Paused` desde `OnEnter` se materializa en el siguiente ciclo
/// de estados. Este cerrojo ya existe al construir la app, por lo que ni esos
/// ticks iniciales pueden cambiar el frame que mide un oráculo raster.
#[derive(Resource, Debug, Clone, Copy, Default)]
pub(crate) struct VisualCaptureFreeze(pub(crate) bool);

pub(crate) fn simulation_step_allowed(capture_freeze: Option<Res<VisualCaptureFreeze>>) -> bool {
    !capture_freeze.is_some_and(|freeze| freeze.0)
}

#[derive(Resource, Default)]
pub(crate) struct CargoRoutingReady(pub(crate) bool);

fn refresh_cargo_routing_ready(
    mut sim: ResMut<SimWorld>,
    net: Option<Res<NetworkRuntime>>,
    mut ready: ResMut<CargoRoutingReady>,
) {
    ready.0 = net.is_some_and(|network| network.role() == NetworkRole::Client)
        || sim.state.cargo_routing_ready_to_step();
}

pub(crate) fn cargo_routing_ready(ready: Res<CargoRoutingReady>) -> bool {
    ready.0
}

pub(crate) struct SimulationPlugin;

impl Plugin for SimulationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SimClock>()
            .init_resource::<CargoRoutingReady>()
            .add_systems(Startup, init_sim_fixed_timestep)
            .add_systems(OnEnter(SimRunState::Paused), pause_virtual_time)
            .add_systems(OnEnter(SimRunState::Running), unpause_virtual_time)
            .add_systems(
                PreUpdate,
                sync_sim_time_controls.run_if(in_state(ClientScreen::InGame)),
            )
            .add_systems(
                FixedUpdate,
                (
                    refresh_cargo_routing_ready,
                    (step_sim, flag_map_tile_dirty_remap)
                        .chain()
                        .run_if(cargo_routing_ready),
                )
                    .chain()
                    .in_set(FixedUpdateSet::Sim)
                    .run_if(in_state(ClientScreen::InGame).and_then(in_state(SimRunState::Running)))
                    .run_if(simulation_step_allowed),
            );
    }
}

fn init_sim_fixed_timestep(
    mut fixed: ResMut<Time<Fixed>>,
    mut virtual_time: ResMut<Time<Virtual>>,
) {
    fixed.set_timestep_hz(SIM_TICK_HZ);
    // Hasta conocer el modo de red, mantener el límite conservador.
    virtual_time.set_max_delta(fixed.timestep());
}

fn pause_virtual_time(mut virtual_time: ResMut<Time<Virtual>>) {
    virtual_time.pause();
}

fn unpause_virtual_time(mut virtual_time: ResMut<Time<Virtual>>) {
    virtual_time.unpause();
}

pub(crate) fn offline_simulation(net: Option<Res<NetworkRuntime>>) -> bool {
    net.is_none_or(|network| network.role() == NetworkRole::Offline)
}

/// `OpenTTD` 16 permite hasta cinco intervalos de deriva (`VideoDriver::ALLOWED_DRIFT`).
/// Bevy limita el tiempo virtual ya escalado. Conservar el presupuesto previo de
/// avance rápido y mantener intactos los límites de la simulación en red.
fn sync_sim_time_controls(
    hud: Res<SimHudControls>,
    net: Option<Res<NetworkRuntime>>,
    mut virtual_time: ResMut<Time<Virtual>>,
) {
    let speed = hud.sim_speed.max(0.1);
    virtual_time.set_relative_speed(speed);
    let budget = if offline_simulation(net) {
        (5.0 * speed).min(5.0).max(speed)
    } else {
        speed
    };
    virtual_time.set_max_delta(Duration::from_secs_f64(1.0 / SIM_TICK_HZ).mul_f32(budget));
}

/// Un paso de simulación por tick fijo (~37 Hz, paridad OpenTTD).
///
/// En cliente-only (`--client`) no avanza: los ticks llegan por `AdvanceTicks`.
fn step_sim(
    mut sim: ResMut<SimWorld>,
    mut vehicle_index: ResMut<VehicleIndex>,
    net: Option<Res<NetworkRuntime>>,
) {
    if net.is_some_and(|n| n.role() == NetworkRole::Client) {
        return;
    }
    let _measurement = crate::performance::measure(crate::performance::Phase::Simulation);
    sim.state.step();
    vehicle_index.rebuild_state(&mut sim.state);
}

fn retained_airport_animation_allowed(stack: &[openttdrs_core::NewGrfEntry]) -> bool {
    stack.iter().all(|entry| {
        !entry.enabled
            || (entry.is_static
                && entry.grfid == 0xff4f_5401
                && entry.filename == "ogfx1_base.grf"
                && entry.params.is_empty())
    })
}

fn flag_map_tile_dirty_remap(
    sim: Res<SimWorld>,
    prefs: Res<ClientPreferences>,
    mut pending: ResMut<RemapMapVisualsPending>,
) {
    let (mw, mh) = sim.state.map.dimensions();
    let mw_i = mw as i32;
    let mh_i = mh as i32;
    let mut tiles: Vec<(i32, i32)> = Vec::new();

    // animate_house_lift projects vanilla lift positions every Update. Its
    // distinct animation deltas need no chunk rebuild; later changes to the
    // same house still arrive through landscape notices or construction events.
    for coord in sim
        .state
        .runtime
        .industry_tile_dirty
        .iter()
        .chain(sim.state.runtime.landscape_tile_dirty.iter())
        .chain(sim.state.runtime.signal_tile_dirty.iter())
    {
        tiles.push((coord.x, coord.y));
    }
    // Only the original radar/wind frame phase uses this distinct notice.
    // Active custom GRFs can depend on m7 outside the retained vanilla layer.
    if !retained_airport_animation_allowed(&sim.state.newgrf_stack) {
        tiles.extend(
            sim.state
                .runtime
                .airport_tile_animation_dirty
                .iter()
                .map(|coord| (coord.x, coord.y)),
        );
    }
    // Las reservas sólo alteran sprites cuando está activo el overlay PBS.
    // Evitar el remap cuando está oculto corta una fuente de trabajo por tick
    // sin retrasar ni alterar la simulación ferroviaria.
    if prefs.show_pbs_reservations {
        tiles.extend(
            sim.state
                .runtime
                .reservation_tile_dirty
                .iter()
                .map(|coord| (coord.x, coord.y)),
        );
    }

    // Obra IA / comandos del tick: `SimEvent::Construction` se emite en `apply_command`
    // pero no marca landscape_tile_dirty (#186).
    let mut labels_dirty = false;
    for event in sim.state.runtime.pending_sim_events.iter() {
        let at = match event {
            SimEvent::Construction { at, .. } | SimEvent::Demolition { at } => *at,
            SimEvent::Disaster { at, .. } => *at,
            _ => continue,
        };
        labels_dirty = true;
        tiles.push((at.x, at.y));
        for (dx, dy) in [(-1_i32, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = at.x + dx;
            let ny = at.y + dy;
            if nx >= 0 && ny >= 0 && nx < mw_i && ny < mh_i {
                tiles.push((nx, ny));
            }
        }
    }

    if tiles.is_empty() {
        return;
    }

    let force_full = (!sim.state.runtime.signal_tile_dirty.is_empty()
        || (prefs.show_pbs_reservations && !sim.state.runtime.reservation_tile_dirty.is_empty()))
        && !large_map_viewport_cull_enabled(mw, mh);

    request_map_visual_remap(&mut pending, mw, mh, &tiles);
    if labels_dirty {
        pending.mark_labels_dirty();
    }
    if force_full {
        pending.request_full();
    }
}

/// Interpolación render: fracción del siguiente tick fijo.
pub(crate) fn sync_tick_alpha(
    run_state: Res<State<SimRunState>>,
    fixed_time: Res<Time<Fixed>>,
    capture_freeze: Option<Res<VisualCaptureFreeze>>,
    mut sim_clock: ResMut<SimClock>,
) {
    sim_clock.frozen = sim_is_paused(&run_state) || capture_freeze.is_some_and(|freeze| freeze.0);
    sim_clock.tick_alpha = if sim_clock.frozen {
        0.0
    } else {
        fixed_time.overstep_fraction()
    };
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{
        SIM_TICK_HZ, SimClock, VisualCaptureFreeze, flag_map_tile_dirty_remap,
        init_sim_fixed_timestep, simulation_step_allowed, step_sim, sync_sim_time_controls,
        sync_tick_alpha,
    };
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use bevy::state::app::StatesPlugin;
    use openttdrs_core::{ConstructionKind, SimEvent, TileCoord};

    use crate::render::{RemapMapVisualsPending, VehicleIndex};
    use crate::settings::ClientPreferences;
    use crate::state::{ClientScreen, SimRunState, SimWorld};
    use crate::ui::SimHudControls;

    #[test]
    fn cargo_wait_keeps_update_running_without_repeating_tick_events() {
        #[derive(Resource, Default)]
        struct DrawFrames(u32);

        let mut app = App::new();
        app.insert_resource(SimWorld::default());
        app.init_resource::<VehicleIndex>();
        app.init_resource::<ClientPreferences>();
        app.init_resource::<RemapMapVisualsPending>();
        app.init_resource::<super::CargoRoutingReady>();
        app.init_resource::<DrawFrames>();
        app.add_systems(
            FixedUpdate,
            (step_sim, flag_map_tile_dirty_remap)
                .chain()
                .run_if(super::cargo_routing_ready),
        );
        app.add_systems(Update, |mut frames: ResMut<DrawFrames>| frames.0 += 1);
        app.world_mut()
            .resource_mut::<SimWorld>()
            .state
            .runtime
            .pending_sim_events
            .push(SimEvent::Construction {
                kind: ConstructionKind::Rail,
                at: TileCoord::new(4, 4),
            });
        let tick = app.world().resource::<SimWorld>().state.tick.get();
        app.world_mut().run_schedule(FixedUpdate);
        app.world_mut().run_schedule(Update);
        assert_eq!(app.world().resource::<SimWorld>().state.tick.get(), tick);
        assert!(
            !app.world()
                .resource::<RemapMapVisualsPending>()
                .is_pending()
        );
        assert_eq!(app.world().resource::<DrawFrames>().0, 1);

        app.world_mut().resource_mut::<super::CargoRoutingReady>().0 = true;
        app.world_mut().run_schedule(FixedUpdate);
        assert_eq!(
            app.world().resource::<SimWorld>().state.tick.get(),
            tick + 1
        );
    }

    fn sim_test_app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin));
        app.init_state::<ClientScreen>();
        app.add_sub_state::<SimRunState>();
        app.init_resource::<SimClock>();
        app.insert_resource(SimWorld::default());
        app.insert_resource(VehicleIndex::default());
        app.insert_resource(ClientPreferences::default());
        app.insert_resource(SimHudControls::default());
        app.insert_resource(VisualCaptureFreeze::default());
        app.add_systems(Startup, init_sim_fixed_timestep);
        app.add_systems(OnEnter(SimRunState::Paused), super::pause_virtual_time);
        app.add_systems(OnEnter(SimRunState::Running), super::unpause_virtual_time);
        app.add_systems(PreUpdate, sync_sim_time_controls);
        app.add_systems(
            FixedUpdate,
            step_sim
                .run_if(in_state(SimRunState::Running))
                .run_if(simulation_step_allowed),
        );
        app.add_systems(Update, sync_tick_alpha);
        app.world_mut()
            .resource_mut::<NextState<ClientScreen>>()
            .set(ClientScreen::InGame);
        app
    }

    fn advance_app_time(app: &mut App, millis: u64) {
        let delta = std::time::Duration::from_millis(millis);
        let mut virtual_time = *app.world().resource::<Time<Virtual>>();
        virtual_time.advance_by(delta);
        app.world_mut().insert_resource(virtual_time);
        let mut time = *app.world().resource::<Time<()>>();
        time.advance_by(delta);
        app.world_mut().insert_resource(time);
        app.update();
    }

    #[test]
    fn init_sim_fixed_timestep_sets_openttd_tick_rate() {
        let mut app = sim_test_app();
        app.update();
        let hz = app
            .world()
            .resource::<Time<Fixed>>()
            .timestep()
            .as_secs_f64()
            .recip();
        assert!((hz - SIM_TICK_HZ).abs() < 0.01);
    }

    #[test]
    fn virtual_time_preserves_speed_and_limits_recovery_after_a_slow_frame() {
        use std::time::Duration;

        let raw_limit = Duration::from_secs_f64(1.0 / SIM_TICK_HZ);
        for (speed, limit) in [(0.5, 2.5), (1.0, 5.0), (4.0, 5.0), (8.0, 8.0)] {
            for raw_delta in [Duration::from_millis(16), Duration::from_secs(1)] {
                let mut world = World::new();
                world.init_resource::<Time<Fixed>>();
                world.init_resource::<Time<Virtual>>();
                world.insert_resource(SimHudControls {
                    sim_speed: speed,
                    ..default()
                });
                world.run_system_once(init_sim_fixed_timestep).unwrap();
                world.run_system_once(sync_sim_time_controls).unwrap();
                let mut real = Time::<Real>::default();
                real.advance_by(raw_delta);
                let mut virtual_time = *world.resource::<Time<Virtual>>();
                let mut game_time = Time::<()>::default();
                bevy::time::update_virtual_time(&mut game_time, &mut virtual_time, &real);
                assert_eq!(
                    virtual_time.delta(),
                    raw_delta.mul_f32(speed).min(raw_limit.mul_f32(limit)),
                    "speed={speed}, raw_delta={raw_delta:?}"
                );
                virtual_time.pause();
                bevy::time::update_virtual_time(&mut game_time, &mut virtual_time, &real);
                assert!(virtual_time.delta().is_zero());
            }
        }
    }

    /// Diagnóstico de #633. Aísla el reloj del coste de simular o dibujar el mapa.
    /// Un ciclo de Update no implica necesariamente una presentación en pantalla.
    #[test]
    fn normal_speed_fixed_steps_by_update_rate() {
        use bevy::time::{TimePlugin, TimeUpdateStrategy};
        use std::time::Duration;

        #[derive(Resource, Default)]
        struct Steps(u64);

        let minute = Duration::from_secs(60);
        let target = (minute.as_secs_f64() * SIM_TICK_HZ).floor() as u64;
        for hz in [30_u64, 60, 120] {
            let mut app = App::new();
            app.add_plugins(TimePlugin)
                .init_resource::<SimHudControls>()
                .init_resource::<Steps>()
                .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO))
                .add_systems(Startup, init_sim_fixed_timestep)
                .add_systems(PreUpdate, sync_sim_time_controls)
                .add_systems(FixedUpdate, |mut steps: ResMut<Steps>| steps.0 += 1);
            app.update();
            let mut previous = Duration::ZERO;
            for frame in 1..=hz * minute.as_secs() {
                // Redondear cada instante absoluto evita acumular error fraccionario.
                let now = Duration::from_secs_f64(frame as f64 / hz as f64);
                app.insert_resource(TimeUpdateStrategy::ManualDuration(now - previous));
                app.update();
                previous = now;
            }

            let world = app.world();
            assert_eq!(world.resource::<Time<Real>>().elapsed(), minute);
            let elapsed = world.resource::<Time<Virtual>>().elapsed();
            let steps = world.resource::<Steps>().0;
            println!("{hz} Hz, 60 s reales, {elapsed:?} virtuales, {steps}/{target} pasos");
            assert_eq!(elapsed, minute);
            assert_eq!(steps, target);
        }
    }

    #[test]
    fn step_sim_paused_does_not_step() {
        let mut app = sim_test_app();
        app.update();
        app.world_mut()
            .resource_mut::<NextState<SimRunState>>()
            .set(SimRunState::Paused);
        app.update();
        let before = app.world().resource::<SimWorld>().state.tick.get();
        advance_app_time(&mut app, 500);
        let after = app.world().resource::<SimWorld>().state.tick.get();
        assert_eq!(before, after);
        assert_eq!(app.world().resource::<SimClock>().tick_alpha, 0.0);
    }

    #[test]
    fn visual_capture_blocks_ticks_before_the_pause_state_applies() {
        let mut app = sim_test_app();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(13),
        ));
        app.world_mut().resource_mut::<VisualCaptureFreeze>().0 = true;

        // El primer update entra en InGame y crea el subestado Running. La
        // prueba cubre justamente el intervalo previo al OnEnter(Paused).
        app.update();
        let before = app.world().resource::<SimWorld>().state.tick.get();
        advance_app_time(&mut app, 500);
        let after = app.world().resource::<SimWorld>().state.tick.get();

        assert_eq!(before, after);
        assert_eq!(app.world().resource::<SimClock>().tick_alpha, 0.0);
    }

    #[test]
    fn step_sim_steps_and_syncs_tick_alpha() {
        let mut app = sim_test_app();
        app.update();
        let before = app.world().resource::<SimWorld>().state.tick.get();
        app.world_mut().run_system_once(step_sim).unwrap();
        let after = app.world().resource::<SimWorld>().state.tick.get();
        assert!(after > before);
        app.world_mut().run_system_once(sync_tick_alpha).unwrap();
        assert!(app.world().resource::<SimClock>().tick_alpha >= 0.0);
    }

    #[test]
    fn construction_sim_event_flags_remap_pending() {
        let mut app = sim_test_app();
        app.insert_resource(RemapMapVisualsPending::default());
        app.update();
        {
            let mut sim = app.world_mut().resource_mut::<SimWorld>();
            sim.state
                .runtime
                .pending_sim_events
                .push(SimEvent::Construction {
                    kind: ConstructionKind::Rail,
                    at: TileCoord::new(4, 4),
                });
        }
        assert!(
            !app.world()
                .resource::<RemapMapVisualsPending>()
                .is_pending()
        );
        app.world_mut()
            .run_system_once(flag_map_tile_dirty_remap)
            .unwrap();
        let pending = app.world().resource::<RemapMapVisualsPending>();
        assert!(
            pending.is_pending(),
            "Construction del tick debe encolar remap visual (#186)"
        );
        assert!(
            pending.labels_dirty_requested(),
            "Una construcción puede crear o eliminar etiquetas del mapa"
        );
    }

    #[test]
    fn hidden_pbs_overlay_does_not_remap_for_reservation_only() {
        let mut app = sim_test_app();
        app.insert_resource(RemapMapVisualsPending::default());
        app.update();
        {
            let mut prefs = app.world_mut().resource_mut::<ClientPreferences>();
            prefs.show_pbs_reservations = false;
        }
        {
            let mut sim = app.world_mut().resource_mut::<SimWorld>();
            // El mapa por defecto puede traer deltas de generación. El caso
            // prueba exclusivamente una reserva con el overlay oculto.
            sim.state.runtime.industry_tile_dirty.clear();
            sim.state.runtime.landscape_tile_dirty.clear();
            sim.state.runtime.signal_tile_dirty.clear();
            sim.state.runtime.pending_sim_events.discard_all();
            sim.state
                .runtime
                .reservation_tile_dirty
                .push(TileCoord::new(4, 4));
        }

        app.world_mut()
            .run_system_once(flag_map_tile_dirty_remap)
            .unwrap();

        assert!(
            !app.world()
                .resource::<RemapMapVisualsPending>()
                .is_pending(),
            "Una reserva invisible no debe regenerar chunks del mapa"
        );
        assert!(
            !app.world()
                .resource::<RemapMapVisualsPending>()
                .labels_dirty_requested(),
            "Una reserva invisible tampoco altera etiquetas"
        );
    }

    #[test]
    fn lift_animation_does_not_hide_other_redraws_at_the_same_coordinate() {
        let coord = TileCoord::new(4, 4);
        for cause in 0..8 {
            let mut app = App::new();
            let mut sim = SimWorld::default();
            sim.state.runtime.clear_transient();
            sim.state.runtime.house_lift_animation_dirty.push(coord);
            match cause {
                0 => {} // Only the retained lift moved.
                1 => sim.state.runtime.landscape_tile_dirty.push(coord),
                2 => sim.state.runtime.industry_tile_dirty.push(coord),
                3 => sim.state.runtime.signal_tile_dirty.push(coord),
                4 => sim.state.runtime.reservation_tile_dirty.push(coord),
                5 => sim
                    .state
                    .runtime
                    .pending_sim_events
                    .push(SimEvent::Construction {
                        kind: ConstructionKind::Road,
                        at: coord,
                    }),
                6 => sim
                    .state
                    .runtime
                    .pending_sim_events
                    .push(SimEvent::Demolition { at: coord }),
                7 => sim
                    .state
                    .runtime
                    .landscape_tile_dirty
                    .push(TileCoord::new(5, 4)),
                _ => unreachable!(),
            }
            app.insert_resource(sim);
            app.insert_resource(ClientPreferences {
                show_pbs_reservations: true,
                ..ClientPreferences::default()
            });
            app.init_resource::<RemapMapVisualsPending>();

            app.world_mut()
                .run_system_once(flag_map_tile_dirty_remap)
                .unwrap();

            let pending = app.world().resource::<RemapMapVisualsPending>();
            assert_eq!(pending.is_pending(), cause != 0, "cause={cause}");
            assert_eq!(pending.labels_dirty_requested(), matches!(cause, 5 | 6));
        }
    }

    #[test]
    fn airport_frames_keep_custom_grfs_and_other_redraws_on_the_general_path() {
        use openttdrs_core::newgrf_config::{NewGrfEntry, default_vanilla_stack};

        let mut stack = default_vanilla_stack();
        assert!(super::retained_airport_animation_allowed(&stack));
        assert!(super::retained_airport_animation_allowed(&[]));
        stack.push(NewGrfEntry::new("custom.grf", 0x1234));
        assert!(!super::retained_airport_animation_allowed(&stack));
        stack[1].enabled = false;
        assert!(super::retained_airport_animation_allowed(&stack));
        stack[0].params.push(1);
        assert!(!super::retained_airport_animation_allowed(&stack));

        let coord = TileCoord::new(4, 4);
        for custom in [false, true] {
            for cause in 0..8 {
                let mut app = App::new();
                let mut sim = SimWorld::default();
                sim.state.runtime.clear_transient();
                sim.state.runtime.airport_tile_animation_dirty.push(coord);
                if custom {
                    sim.state
                        .newgrf_stack
                        .push(NewGrfEntry::new("custom.grf", 0x1234));
                }
                match cause {
                    0 => {}
                    1 => sim.state.runtime.landscape_tile_dirty.push(coord),
                    2 => sim.state.runtime.industry_tile_dirty.push(coord),
                    3 => sim.state.runtime.signal_tile_dirty.push(coord),
                    4 => sim.state.runtime.reservation_tile_dirty.push(coord),
                    5 => sim
                        .state
                        .runtime
                        .pending_sim_events
                        .push(SimEvent::Construction {
                            kind: ConstructionKind::Other,
                            at: coord,
                        }),
                    6 => sim
                        .state
                        .runtime
                        .pending_sim_events
                        .push(SimEvent::Demolition { at: coord }),
                    7 => sim
                        .state
                        .runtime
                        .landscape_tile_dirty
                        .push(TileCoord::new(5, 4)),
                    _ => unreachable!(),
                }
                app.insert_resource(sim);
                app.insert_resource(ClientPreferences {
                    show_pbs_reservations: true,
                    ..ClientPreferences::default()
                });
                app.init_resource::<RemapMapVisualsPending>();
                app.world_mut()
                    .run_system_once(flag_map_tile_dirty_remap)
                    .unwrap();
                let pending = app.world().resource::<RemapMapVisualsPending>();
                assert_eq!(
                    pending.is_pending(),
                    custom || cause != 0,
                    "custom={custom}, cause={cause}"
                );
                assert_eq!(pending.labels_dirty_requested(), matches!(cause, 5 | 6));
            }
        }
    }
}
