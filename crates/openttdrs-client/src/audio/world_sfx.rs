//! SFX espaciales del mundo (OpenSFX completo) con mixer de 8 canales.
//!
//! NewGRF (#254): la cola `GameState.runtime.pending_newgrf_sounds` se valida
//! en core y se materializa aquí desde PCM Action11. Los callbacks de tesela
//! conservan su origen para respetar Ambiente y la atenuación espacial.

use std::sync::Arc;

use bevy::audio::AudioSource;
use bevy::prelude::*;

use openttdrs_core::SoundId;
use openttdrs_core::prelude::*;

use crate::audio::ClientAssetRoot;
use crate::bevy_app::UpdateSet;
use crate::iso::tile_pos;
use crate::render::{MapTileSpawnViewport, PrimaryGameCamera, TileViewportBounds};
use crate::state::ClientScreen;
use crate::ui::SimHudControls;

/// Canales concurrentes de efectos (paridad `mixer.cpp` `_channels[8]`).
pub(crate) const SFX_MIXER_CHANNELS: usize = 8;

/// Reproducir un efecto en coordenadas de tesela.
#[derive(Message)]
pub(crate) struct PlayWorldSfx {
    pub sound: SoundId,
    pub at: TileCoord,
    pub volume: f32,
    /// Prioridad 0..=255; mayor gana al robar canal (OpenTTD usa 0 por defecto).
    pub priority: u8,
}

impl PlayWorldSfx {
    #[must_use]
    pub(crate) fn new(sound: SoundId, at: TileCoord, volume: f32) -> Self {
        Self {
            sound,
            at,
            volume,
            priority: 64,
        }
    }

    #[must_use]
    pub(crate) fn with_priority(mut self, priority: u8) -> Self {
        self.priority = priority;
        self
    }
}

#[derive(Component)]
struct WorldSfxChannel(#[allow(dead_code)] u8);

#[derive(Clone, Copy)]
struct MixerSlot {
    entity: Entity,
    priority: u8,
    age: u32,
}

#[derive(Resource, Default)]
pub(crate) struct WorldSfxHandles {
    handles: std::collections::HashMap<SoundId, Handle<AudioSource>>,
    newgrf_handles: std::collections::HashMap<(u32, u8), Handle<AudioSource>>,
}

impl WorldSfxHandles {
    fn newgrf_handle(
        &mut self,
        grfid: u32,
        local_id: u8,
        pcm: &[u8],
        assets: &mut Assets<AudioSource>,
    ) -> Handle<AudioSource> {
        self.newgrf_handles
            .entry((grfid, local_id))
            .or_insert_with(|| {
                assets.add(AudioSource {
                    bytes: Arc::from(pcm_to_wav(pcm)),
                })
            })
            .clone()
    }
}

/// Mixer de 8 canales: como máximo 8 `AudioPlayer` de mundo a la vez.
#[derive(Resource)]
pub(crate) struct SfxMixer {
    slots: [Option<MixerSlot>; SFX_MIXER_CHANNELS],
}

impl Default for SfxMixer {
    fn default() -> Self {
        Self {
            slots: [None; SFX_MIXER_CHANNELS],
        }
    }
}

pub(crate) struct WorldSfxPlugin;

impl Plugin for WorldSfxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WorldSfxHandles>()
            .init_resource::<SfxMixer>()
            .add_systems(Startup, load_world_sfx)
            .add_systems(
                Update,
                (reap_finished_sfx_channels, play_world_sfx)
                    .chain()
                    .in_set(UpdateSet::Status)
                    .run_if(in_state(ClientScreen::InGame)),
            );
    }
}

fn load_world_sfx(
    root: Res<ClientAssetRoot>,
    mut handles: ResMut<WorldSfxHandles>,
    asset_server: Res<AssetServer>,
) {
    if !handles.handles.is_empty() {
        return;
    }
    for sound in SoundId::ALL {
        if sound.is_unused() {
            continue;
        }
        let path = sound.asset_path();
        if !root.asset_file_exists(path) {
            continue;
        }
        handles.handles.insert(sound, asset_server.load(path));
    }
}

/// Factor de volumen por distancia al centro del viewport (paridad simplificada con `sound.cpp`).
fn spatial_volume_factor(
    at: TileCoord,
    bounds: Option<&TileViewportBounds>,
    camera: Option<&Transform>,
) -> f32 {
    let Some(bounds) = bounds else {
        return 1.0;
    };
    let cx = (bounds.tx0 + bounds.tx1) as f32 * 0.5;
    let cy = (bounds.ty0 + bounds.ty1) as f32 * 0.5;
    let dx = at.x as f32 - cx;
    let dy = at.y as f32 - cy;
    let dist = (dx * dx + dy * dy).sqrt();
    let max_dist = ((bounds.tx1 - bounds.tx0).max(bounds.ty1 - bounds.ty0) as f32) * 0.65;
    let mut factor = (1.0 - dist / max_dist.max(1.0)).clamp(0.15, 1.0);
    if let Some(cam) = camera {
        let world = tile_pos(at.x, at.y, 0, 0.0);
        let cam_dist = cam.translation.truncate().distance(world.truncate());
        factor *= 1.0 - (cam_dist / 12_000.0).clamp(0.0, 0.5);
    }
    factor
}

fn reap_finished_sfx_channels(
    mut mixer: ResMut<SfxMixer>,
    q: Query<Entity, With<WorldSfxChannel>>,
) {
    let alive: std::collections::HashSet<Entity> = q.iter().collect();
    for slot in &mut mixer.slots {
        if let Some(s) = *slot
            && !alive.contains(&s.entity)
        {
            *slot = None;
        }
    }
    for slot in mixer.slots.iter_mut().flatten() {
        slot.age = slot.age.saturating_add(1);
    }
}

fn allocate_channel(mixer: &mut SfxMixer, priority: u8) -> Option<(usize, Option<Entity>)> {
    for (i, slot) in mixer.slots.iter().enumerate() {
        if slot.is_none() {
            return Some((i, None));
        }
    }
    // Robar el de menor prioridad; empate → el más viejo.
    let mut best: Option<(usize, u8, u32)> = None;
    for (i, slot) in mixer.slots.iter().enumerate() {
        let Some(s) = slot else {
            continue;
        };
        if s.priority > priority {
            continue;
        }
        let replace = match best {
            None => true,
            Some((_, bp, ba)) => s.priority < bp || (s.priority == bp && s.age >= ba),
        };
        if replace {
            best = Some((i, s.priority, s.age));
        }
    }
    best.map(|(i, _, _)| (i, mixer.slots[i].map(|s| s.entity)))
}

// The mixer needs both its cached handles and the asset store, plus the
// simulation queue and camera used by the existing spatial-effects path.
#[allow(clippy::too_many_arguments)]
fn play_world_sfx(
    mut commands: Commands,
    mut reader: MessageReader<PlayWorldSfx>,
    mut handles: ResMut<WorldSfxHandles>,
    mut assets: ResMut<Assets<AudioSource>>,
    mut sim: ResMut<crate::state::SimWorld>,
    mut mixer: ResMut<SfxMixer>,
    hud: Res<SimHudControls>,
    viewport: Option<Res<MapTileSpawnViewport>>,
    camera: Query<&Transform, With<PrimaryGameCamera>>,
) {
    let base = hud.sfx_volume.clamp(0.0, 1.0);
    let cam = camera.iter().next();
    let bounds = viewport.as_deref().map(|v| &v.bounds);

    // `play_newgrf_sound` ya valida catálogo, sample y volumen en el core.
    // Convertir el PCM raw de Action11 a WAV aquí permite que Bevy/rodio lo
    // decodifique sin escribir archivos temporales. Los callbacks de vehículo
    // y de animación conservan origen espacial; sólo los segundos obedecen
    // `sound.ambient`, mientras los primeros llegan filtrados por
    // `sound.vehicle` en el puente de eventos.
    if !sim.state.runtime.pending_newgrf_sounds.is_empty() {
        let pending_newgrf = std::mem::take(&mut sim.state.runtime.pending_newgrf_sounds);
        for pending in pending_newgrf {
            if pending.ambient && !hud.sound_ambient {
                continue;
            }
            let Some(def) = sim
                .state
                .sound_effect_catalog
                .iter()
                .find(|def| def.grfid == pending.grfid && def.local_id == pending.local_id)
            else {
                continue;
            };
            if !def.has_sample || def.sample_pcm.is_empty() {
                continue;
            }
            let handle = handles.newgrf_handle(
                pending.grfid,
                pending.local_id,
                &def.sample_pcm,
                &mut assets,
            );
            let spatial = pending
                .at
                .map(|at| spatial_volume_factor(at, bounds, cam))
                .unwrap_or(1.0);
            let vol = (base * pending.volume.clamp(0.0, 1.0) * spatial).clamp(0.0, 1.0);
            if vol < 0.02 {
                continue;
            }
            let Some((channel, steal)) = allocate_channel(&mut mixer, pending.priority) else {
                continue;
            };
            if let Some(old) = steal {
                commands.entity(old).despawn();
            }
            let entity = commands
                .spawn((
                    AudioPlayer::new(handle),
                    PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(vol)),
                    WorldSfxChannel(channel as u8),
                ))
                .id();
            mixer.slots[channel] = Some(MixerSlot {
                entity,
                priority: pending.priority,
                age: 0,
            });
        }
    }

    for msg in reader.read() {
        if msg.sound.is_unused() {
            continue;
        }
        let Some(handle) = handles.handles.get(&msg.sound) else {
            continue;
        };
        let spatial = spatial_volume_factor(msg.at, bounds, cam);
        let vol = (base * msg.volume.clamp(0.0, 1.0) * msg.sound.base_volume_factor() * spatial)
            .clamp(0.0, 1.0);
        if vol < 0.02 {
            continue;
        }
        let Some((channel, steal)) = allocate_channel(&mut mixer, msg.priority) else {
            continue;
        };
        if let Some(old) = steal {
            commands.entity(old).despawn();
        }
        let entity = commands
            .spawn((
                AudioPlayer::new(handle.clone()),
                PlaybackSettings::DESPAWN.with_volume(bevy::audio::Volume::Linear(vol)),
                WorldSfxChannel(channel as u8),
            ))
            .id();
        mixer.slots[channel] = Some(MixerSlot {
            entity,
            priority: msg.priority,
            age: 0,
        });
    }
}

/// Empaqueta el PCM mono unsigned de Action11 como WAV PCM 8-bit/11.025 kHz.
/// OpenTTD usa esa frecuencia para samples raw; el header hace explícito el
/// formato que espera el decoder de Bevy.
fn pcm_to_wav(pcm: &[u8]) -> Vec<u8> {
    let data_len = u32::try_from(pcm.len()).unwrap_or(u32::MAX);
    let riff_len = 36_u32.saturating_add(data_len);
    let mut wav = Vec::with_capacity(44usize.saturating_add(pcm.len()));
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_len.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes()); // PCM fmt chunk length
    wav.extend_from_slice(&1_u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1_u16.to_le_bytes()); // mono
    wav.extend_from_slice(&11_025_u32.to_le_bytes());
    wav.extend_from_slice(&11_025_u32.to_le_bytes()); // byte rate
    wav.extend_from_slice(&1_u16.to_le_bytes()); // block align
    wav.extend_from_slice(&8_u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(pcm);
    wav
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use openttdrs_core::{GameState, PendingNewgrfSound, SoundEffectDef, TileCoord};

    use crate::state::SimWorld;

    fn sfx_test_app(sim: SimWorld) -> App {
        let hud = SimHudControls {
            sfx_volume: 1.0,
            ..Default::default()
        };
        let mut app = App::new();
        app.add_message::<PlayWorldSfx>()
            .insert_resource(WorldSfxHandles::default())
            .insert_resource(Assets::<AudioSource>::default())
            .insert_resource(sim)
            .insert_resource(SfxMixer::default())
            .insert_resource(hud)
            .add_systems(Update, play_world_sfx);
        app
    }

    #[test]
    fn pcm_to_wav_writes_a_decodable_mono_header() {
        let wav = pcm_to_wav(&[0x00, 0x80, 0xFF]);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1);
        assert_eq!(
            u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]),
            11_025
        );
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(&wav[40..44], 3_u32.to_le_bytes());
        assert_eq!(&wav[44..], &[0x00, 0x80, 0xFF]);
    }

    #[test]
    fn mixer_prefers_free_slot_then_steals_lower_priority() {
        let mut mixer = SfxMixer::default();
        let Some((c0, steal0)) = allocate_channel(&mut mixer, 10) else {
            panic!("expected free channel");
        };
        assert_eq!(c0, 0);
        assert!(steal0.is_none());
        mixer.slots[0] = Some(MixerSlot {
            entity: Entity::from_bits(1),
            priority: 5,
            age: 3,
        });
        for (i, slot) in mixer.slots.iter_mut().enumerate().skip(1) {
            *slot = Some(MixerSlot {
                entity: Entity::from_bits(u64::try_from(i).unwrap_or(1) + 1),
                priority: 100,
                age: 0,
            });
        }
        let Some((c, steal)) = allocate_channel(&mut mixer, 50) else {
            panic!("expected stealable channel");
        };
        assert_eq!(c, 0);
        assert_eq!(steal, Some(Entity::from_bits(1)));
    }

    #[test]
    fn empty_newgrf_queue_keeps_sim_clean_and_still_plays_regular_messages() {
        let mut app = sfx_test_app(SimWorld::default());
        app.world_mut()
            .resource_mut::<WorldSfxHandles>()
            .handles
            .insert(SoundId::CashTill, Handle::default());
        app.world_mut().clear_trackers();
        let before = app
            .world()
            .get_resource_ref::<SimWorld>()
            .unwrap()
            .last_changed();
        app.world_mut().write_message(PlayWorldSfx::new(
            SoundId::CashTill,
            TileCoord::new(1, 1),
            1.0,
        ));

        app.update();

        assert_eq!(
            app.world()
                .get_resource_ref::<SimWorld>()
                .unwrap()
                .last_changed(),
            before,
            "la cola NewGRF vacía no marca SimWorld"
        );
        assert_eq!(
            app.world()
                .resource::<SfxMixer>()
                .slots
                .iter()
                .flatten()
                .count(),
            1,
            "un PlayWorldSfx normal no se pierde cuando la cola NewGRF está vacía"
        );

        app.update();
        assert_eq!(
            app.world()
                .resource::<SfxMixer>()
                .slots
                .iter()
                .flatten()
                .count(),
            1,
            "el mensaje se consume exactamente una vez"
        );
    }

    #[test]
    fn pending_newgrf_sound_is_materialized_once() {
        let mut state = GameState::new(4, 4);
        state.sound_effect_catalog.push(SoundEffectDef {
            local_id: 7,
            grfid: 0x5346_0001,
            volume: 128,
            priority: 42,
            override_old: None,
            has_sample: true,
            sample_pcm: vec![0x10, 0x80, 0xF0],
            from_newgrf: true,
        });
        state
            .runtime
            .pending_newgrf_sounds
            .push(PendingNewgrfSound {
                grfid: 0x5346_0001,
                local_id: 7,
                volume: 1.0,
                priority: 42,
                at: Some(TileCoord::new(1, 1)),
                ambient: true,
            });
        let mut app = sfx_test_app(SimWorld {
            state,
            ..Default::default()
        });

        app.update();

        assert!(
            app.world()
                .resource::<SimWorld>()
                .state
                .runtime
                .pending_newgrf_sounds
                .is_empty()
        );
        assert_eq!(
            app.world()
                .resource::<SfxMixer>()
                .slots
                .iter()
                .flatten()
                .count(),
            1
        );

        app.update();
        assert_eq!(
            app.world()
                .resource::<SfxMixer>()
                .slots
                .iter()
                .flatten()
                .count(),
            1,
            "un segundo frame no vuelve a reproducir la cola ya drenada"
        );
    }

    #[test]
    fn ambient_newgrf_tile_sound_obeys_ambient_setting() {
        let mut state = GameState::new(4, 4);
        state.sound_effect_catalog.push(SoundEffectDef {
            local_id: 3,
            grfid: 0x5346_0002,
            volume: 128,
            priority: 42,
            override_old: None,
            has_sample: true,
            sample_pcm: vec![0x80],
            from_newgrf: true,
        });
        state
            .runtime
            .pending_newgrf_sounds
            .push(PendingNewgrfSound {
                grfid: 0x5346_0002,
                local_id: 3,
                volume: 1.0,
                priority: 42,
                at: Some(TileCoord::new(2, 2)),
                ambient: true,
            });
        let mut app = sfx_test_app(SimWorld {
            state,
            ..Default::default()
        });
        app.world_mut()
            .resource_mut::<SimHudControls>()
            .sound_ambient = false;

        app.update();

        assert!(
            app.world()
                .resource::<SimWorld>()
                .state
                .runtime
                .pending_newgrf_sounds
                .is_empty(),
            "el mensaje se descarta en el cliente cuando Ambiente está desactivado"
        );
        assert!(
            app.world()
                .resource::<SfxMixer>()
                .slots
                .iter()
                .all(Option::is_none),
            "no reserva un canal para un sonido ambiental silenciado"
        );
    }

    #[test]
    fn spatial_vehicle_newgrf_sound_ignores_ambient_setting() {
        let mut state = GameState::new(4, 4);
        state.sound_effect_catalog.push(SoundEffectDef {
            local_id: 6,
            grfid: 0x5346_0003,
            volume: 128,
            priority: 42,
            override_old: None,
            has_sample: true,
            sample_pcm: vec![0x80],
            from_newgrf: true,
        });
        state
            .runtime
            .pending_newgrf_sounds
            .push(PendingNewgrfSound {
                grfid: 0x5346_0003,
                local_id: 6,
                volume: 1.0,
                priority: 42,
                at: Some(TileCoord::new(1, 2)),
                ambient: false,
            });
        let mut app = sfx_test_app(SimWorld {
            state,
            ..Default::default()
        });
        app.world_mut()
            .resource_mut::<SimHudControls>()
            .sound_ambient = false;

        app.update();

        assert_eq!(
            app.world()
                .resource::<SfxMixer>()
                .slots
                .iter()
                .flatten()
                .count(),
            1,
            "un sonido de vehículo no se clasifica como ambiente"
        );
    }
}
