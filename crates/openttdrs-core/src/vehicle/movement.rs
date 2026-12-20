//! Lógica de movimiento del vehículo: step, progress, dirección, velocidad.

use crate::engine::{
    ROAD_ACCEL_ORIGINAL, TrainAccelerationModel, decelerate_road_speed, do_update_speed,
    engine_air_drag, engine_tractive_effort, get_advance_distance, progress_step_for_speed,
    train_max_te_n, train_realistic_braking_acceleration, train_realistic_station_max_speed,
    update_road_speed, update_train_speed,
};
use crate::map::{Map, TileCoord, slope_pixel_z};
use crate::rail_type::rail_type_from_tile;
use crate::train_movement::{ACCEL_SLOWDOWN, affect_speed_by_z_change, is_45_degree_turn};

/// Paso sub-tile de referencia (bus MPS en diagonal). Ver [`crate::REFERENCE_PROGRESS_STEP`].
pub const VEHICLE_PROGRESS_STEP: u8 = crate::engine::REFERENCE_PROGRESS_STEP;

/// Velocidades máximas durante una avería (`train_cmd.cpp`).
const TRAIN_BREAKDOWN_SPEEDS: [u16; 16] = [
    225, 210, 195, 180, 165, 150, 135, 120, 105, 90, 75, 60, 45, 30, 15, 15,
];

/// Replica `GB(~breakdown_ctr, 4, 4)` de `TrainCheckIfLineEnds`.
#[must_use]
const fn train_breakdown_speed_cap(breakdown_ctr: u8) -> Option<u16> {
    if breakdown_ctr <= 1 {
        return None;
    }
    let index = ((!breakdown_ctr) >> 4) & 0x0F;
    Some(TRAIN_BREAKDOWN_SPEEDS[index as usize])
}

/// Escala la distancia sub-tile de una aeronave con `vehicle.plane_speed`.
///
/// El oráculo divide la distancia después de actualizar la velocidad. El
/// cálculo se mantiene separado para que los call sites históricos, que no
/// reciben `GameState`, conserven el divisor nativo `4`.
#[must_use]
pub(crate) fn aircraft_progress_step_for_plane_speed(step: u8, plane_speed: u8) -> u8 {
    step / plane_speed.clamp(1, 4)
}

#[must_use]
fn is_adjacent_tile_step(from: TileCoord, to: TileCoord) -> bool {
    from.x.abs_diff(to.x) + from.y.abs_diff(to.y) == 1
}

/// Dirección física de un paso de path, incluidos enlaces lógicos no adyacentes.
///
/// Los portales vanilla/JGR aparecen en `Vehicle::path` como un salto entre dos
/// bocas. No existe una dirección geométrica válida para ese par; la salida
/// adyacente siguiente conserva el rumbo del vehículo y evita que el fallback
/// de `direction_from_tile_step` invente `DIR_NE`.
#[must_use]
pub(crate) fn direction_for_path_step(
    from: TileCoord,
    to: TileCoord,
    after: Option<TileCoord>,
    fallback: super::model::VehicleDirection,
) -> super::model::VehicleDirection {
    if is_adjacent_tile_step(from, to) {
        return super::direction_from_tile_step(from, to);
    }
    after
        .filter(|&next| is_adjacent_tile_step(to, next))
        .map_or(fallback, |next| super::direction_from_tile_step(to, next))
}

/// Sprite cardinal intermedio al girar 90° entre dos diagonales.
#[must_use]
const fn turn_cardinal_direction(
    entry: super::model::VehicleDirection,
    exit: super::model::VehicleDirection,
) -> super::model::VehicleDirection {
    use super::model::{DIR_E, DIR_N, DIR_NE, DIR_NW, DIR_S, DIR_SE, DIR_SW, DIR_W};
    match (entry, exit) {
        (DIR_NE, DIR_SE) | (DIR_SE, DIR_NE) => DIR_E,
        (DIR_SE, DIR_SW) | (DIR_SW, DIR_SE) => DIR_S,
        (DIR_SW, DIR_NW | DIR_NE) | (DIR_NW | DIR_NE, DIR_SW) => DIR_W,
        (DIR_NW, DIR_NE | DIR_SE) | (DIR_NE | DIR_SE, DIR_NW) => DIR_N,
        _ => entry,
    }
}

impl super::model::Vehicle {
    /// Dirección del paso en curso (eje del carril / vía).
    #[must_use]
    pub fn movement_direction(&self) -> super::model::VehicleDirection {
        let Some(next) = self.movement_target() else {
            return self.direction;
        };
        direction_for_path_step(self.pos, next, self.path.get(1).copied(), self.direction)
    }

    /// Avance sub-tile por tick según motor y dirección.
    #[must_use]
    pub fn progress_step(&self) -> u8 {
        progress_step_for_speed(self.effective_speed(), self.movement_direction())
    }

    /// Ticks de sim estimados para cruzar una tesela en la dirección actual.
    #[must_use]
    pub fn ticks_per_tile(&self) -> u32 {
        if self.kind == super::model::VehicleKind::Train {
            // 16 píxeles × `GetAdvanceDistance` / (2× `GetAdvanceSpeed` por tick).
            let adv = crate::engine::get_advance_distance(self.movement_direction()).max(1);
            let speed_adv = crate::engine::get_advance_speed(self.effective_speed()).max(1);
            let per_tick = speed_adv.saturating_mul(2).max(1);
            let units = adv.saturating_mul(16);
            return units.div_ceil(per_tick).saturating_mul(2).max(16);
        }
        if matches!(
            self.kind,
            super::model::VehicleKind::Bus
                | super::model::VehicleKind::Truck
                | super::model::VehicleKind::Tram
        ) {
            // ~16 frames × `GetAdvanceDistance` / `GetAdvanceSpeed`, con margen de aceleración.
            let adv = crate::engine::get_advance_distance(self.movement_direction()).max(1);
            let cruise = self.effective_engine().max_speed.max(1);
            let speed_adv = crate::engine::get_advance_speed(cruise).max(1);
            let units = adv.saturating_mul(16);
            return units.div_ceil(speed_adv).saturating_mul(3).max(64);
        }
        let step = self.progress_step().max(1);
        255_u32.div_ceil(u32::from(step))
    }

    /// Como `OpenTTD` `GetImage`: semi-lleno/lleno cambia sprite en bus/camión.
    #[must_use]
    pub fn uses_loaded_road_sprite(&self) -> bool {
        if self.cargo < self.capacity / 2 {
            return false;
        }
        matches!(
            self.kind,
            super::model::VehicleKind::Bus
                | super::model::VehicleKind::Truck
                | super::model::VehicleKind::Tram
                | super::model::VehicleKind::Ship
                | super::model::VehicleKind::Aircraft
        )
    }

    /// Dirección de sprite para render (8 vías; cardinales en la mitad de giros).
    #[must_use]
    pub fn render_direction(&self) -> super::model::VehicleDirection {
        if self.kind == super::model::VehicleKind::Ship {
            return self.ship_rotation & 7;
        }
        let Some(next) = self.movement_target() else {
            return self.direction;
        };
        let entry =
            direction_for_path_step(self.pos, next, self.path.get(1).copied(), self.direction);
        if self.progress < 128 {
            return entry;
        }
        if let Some(&after) = self.path.get(1) {
            let exit = direction_for_path_step(next, after, None, entry);
            if exit != entry {
                return turn_cardinal_direction(entry, exit);
            }
        }
        entry
    }

    /// Siguiente tesela hacia la que avanza (path BFS o paso Manhattan).
    #[must_use]
    pub fn movement_target(&self) -> Option<TileCoord> {
        if !self.running {
            return None;
        }
        if let Some(&next) = self.path.front() {
            return Some(next);
        }
        if self.pos == self.dest {
            return None;
        }
        // Un tren o barco nunca avanza fuera de la red: sin camino no se mueve.
        if matches!(
            self.kind,
            super::model::VehicleKind::Train
                | super::model::VehicleKind::Ship
                | super::model::VehicleKind::Aircraft
        ) {
            return None;
        }
        if !self.orders.is_empty() {
            return None;
        }
        let dx = self.dest.x - self.pos.x;
        let dy = self.dest.y - self.pos.y;
        if dx == 0 && dy == 0 {
            return None;
        }
        Some(if dx != 0 {
            TileCoord::new(self.pos.x + dx.signum(), self.pos.y)
        } else {
            TileCoord::new(self.pos.x, self.pos.y + dy.signum())
        })
    }

    /// Avanza un tick de sim: sub-tile y, al completar 255, la tesela siguiente.
    pub fn step(&mut self) {
        self.step_with_map(None);
    }

    /// Como [`Self::step`], aplicando límites de velocidad del mapa (puentes).
    pub fn step_with_map(&mut self, map: Option<&Map>) {
        self.step_with_map_and_accel(map, TrainAccelerationModel::Original);
    }

    /// Como [`Self::step_with_map`] con modelo de aceleración de tren explícito.
    pub fn step_with_map_and_accel(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
    ) {
        self.step_with_map_and_accel_and_catalog(map, train_accel, &[]);
    }

    /// Como [`Self::step_with_map_and_accel`], resolviendo motores y callbacks
    /// contra el catálogo activo de la partida. Las APIs históricas que no
    /// reciben catálogo mantienen el fallback vanilla.
    pub fn step_with_map_and_accel_and_catalog(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        self.step_with_map_and_accel_and_catalog_and_plane_speed(
            map,
            train_accel,
            engine_catalog,
            4,
        );
    }

    /// Variante que aplica `vehicle.plane_speed` a aeronaves.
    ///
    /// Las APIs anteriores delegan aquí con el default nativo `4`, de modo
    /// que no cambian los consumidores que todavía no poseen `GameState`.
    pub fn step_with_map_and_accel_and_catalog_and_plane_speed(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
        plane_speed: u8,
    ) {
        if self.prepare_vehicle_step(map, train_accel, engine_catalog) {
            if self.kind == super::model::VehicleKind::Train {
                for pass in 0..2 {
                    if self.train_pass(map, train_accel, engine_catalog, pass == 1) {
                        self.rebuild_line_end_reverse_path(map);
                    }
                }
                self.train_station_departure_hold = false;
            } else {
                self.step_non_train(map, train_accel, engine_catalog, plane_speed);
            }
        }
    }

    /// Ejecuta uno de los dos pasos de locomotora. La flota debe resolver la
    /// inversión y su reserva antes de iniciar el siguiente paso.
    pub(crate) fn train_pass(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
        second: bool,
    ) -> bool {
        let previous_flags = self.train_flags;
        if !(self.handle_breakdown(self.sim_tick) || second && self.train_station_departure_hold) {
            self.train_loco_handler(map, train_accel, engine_catalog);
        }
        (self.train_flags ^ previous_flags) & (1 << 7) != 0
    }

    pub(crate) fn prepare_vehicle_step(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
    ) -> bool {
        // `ShipController` incrementa `Vehicle::tick_counter` incluso cuando
        // el barco está detenido. Debe ejecutarse antes de la salida rápida
        // común: OpenTTD observa ese contador en callbacks y esclusas aun sin
        // movimiento físico.
        if self.kind == super::model::VehicleKind::Ship {
            crate::ship_movement::ship_controller_tick_with_catalog(self, map, engine_catalog);
            return false;
        }

        if !self.running {
            self.update_movement_speed_with_catalog(map, train_accel, engine_catalog);
            if self.kind != super::model::VehicleKind::Train {
                self.progress = 0;
            }
            return false;
        }

        self.resolve_conditional_orders();

        if self.holding_for_timetable() {
            if self.is_station_service_timetable_wait() && self.retains_station_movement_fractions()
            {
                self.hold_station_movement();
            } else {
                self.update_movement_speed_with_catalog(map, train_accel, engine_catalog);
            }
            return false;
        }

        // Carga/descarga gradual: no mover hasta cerrar la transferencia.
        if self.cargo_transfer_active() {
            self.cur_speed = 0;
            self.hold_station_movement();
            return false;
        }

        // Cierra la ventana de carga abierta en la llegada del tick anterior.
        // En `sim_step` las fases de carga/descarga corren antes que el
        // movimiento, así que a esta altura ya tuvieron su oportunidad: si
        // actuaron, la orden avanzó y la bandera se limpió; si no, la salida
        // de la parada se decide ahora.
        self.complete_station_load_window_with_catalog(engine_catalog);

        if self.kind == super::model::VehicleKind::Train
            && self.cur_speed != 0
            && self.needs_train_turnaround()
        {
            // Consumir el tick completo en detener la formación. Como el
            // handler ferroviario corre dos veces, hacerlo dentro de él
            // permitiría parar en la primera llamada y girar en la segunda.
            self.cur_speed = 0;
            self.subspeed = 0;
            return false;
        }
        true
    }

    fn step_non_train(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
        plane_speed: u8,
    ) {
        if matches!(
            self.kind,
            super::model::VehicleKind::Bus
                | super::model::VehicleKind::Truck
                | super::model::VehicleKind::Tram
        ) {
            // Las pruebas y consumidores que usan `Vehicle::step()` sin mapa
            // pueden entregar un vehículo vial ya colocado sobre su parada.
            // En el loop completo, `VehicleEnter_Station` abre la ventana de
            // carga antes del movimiento; conservar ese contrato aquí evita
            // que el controlador acelere desde la coordenada de la estación.
            let standalone_station_arrival = map.is_none()
                && self.progress == u8::MAX
                && self.pos == self.dest
                && !self.awaiting_load_window
                && !self.holding_for_timetable()
                && self
                    .current_order_ref()
                    .is_some_and(|order| order.is_station_like());
            if standalone_station_arrival {
                self.finish_arrival_processing_with_catalog(engine_catalog);
                self.cur_speed = 0;
                return;
            }
            // Sin vecinos: el tick de simulación usa `road_vehicle_tick` con la flota.
            crate::road_movement::road_vehicle_step_solo_with_catalog(self, map, engine_catalog);
            return;
        }

        // El controlador FTA ya consumió la actualización de velocidad y la
        // posición física de este tick. No dejar que el movimiento genérico
        // vuelva a desacelerar un avión que aún está dentro del aeropuerto.
        if self.kind == super::model::VehicleKind::Aircraft
            && (self.airport_fta_active || self.airport_fta_tick_consumed)
        {
            // La llegada al stand se marca en el tick FTA anterior. Aunque
            // no haya una ruta genérica que mover, el ciclo de órdenes debe
            // abrir/cerrar la ventana de carga y pasar a la siguiente orden.
            if self.airport_fta_active
                && self.airport_loading_stand_reached
                && self.pos == self.dest
            {
                self.advance_destination_after_arrival_with_catalog(engine_catalog);
            }
            self.airport_fta_tick_consumed = false;
            return;
        }

        self.step_path_vehicle(map, train_accel, engine_catalog, plane_speed);
    }

    /// Movimiento genérico de barcos y aeronaves que siguen `movement_target`.
    fn step_path_vehicle(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
        plane_speed: u8,
    ) {
        self.update_movement_speed_with_catalog(map, train_accel, engine_catalog);

        if self.movement_target().is_none() {
            let at_fta_airport_stand = self.kind == super::model::VehicleKind::Aircraft
                && self.airport_fta_active
                && self.airport_loading_stand_reached
                && self.pos == self.dest;
            if at_fta_airport_stand {
                self.cur_speed = 0;
            }
            if (self.cur_speed == 0 || at_fta_airport_stand) && self.pos == self.dest {
                self.advance_destination_after_arrival_with_catalog(engine_catalog);
            }
            return;
        }

        if self.cur_speed == 0 {
            return;
        }

        if self.depart_turn > 0 {
            let step = u16::from(self.progress_step().max(1));
            let next = u16::from(self.depart_turn) + step;
            if next < 255 {
                if let Ok(t) = u8::try_from(next) {
                    self.depart_turn = t;
                }
            } else {
                self.depart_turn = 0;
                self.progress = 0;
                if self.movement_target().is_some() {
                    self.set_direction_with_curve_penalty(
                        self.movement_direction(),
                        map,
                        TrainAccelerationModel::Original,
                    );
                }
            }
            return;
        }

        if self.progress == 255 && self.needs_depart_turnaround() {
            self.depart_turn = 1;
            return;
        }

        let progress_step = self.progress_step();
        let progress_step = if self.kind == super::model::VehicleKind::Aircraft {
            aircraft_progress_step_for_plane_speed(progress_step, plane_speed)
        } else {
            progress_step
        };
        let step = u16::from(progress_step);
        let next = u16::from(self.progress) + step;
        if next < 255 {
            if let Ok(progress) = u8::try_from(next) {
                self.progress = progress;
            }
            return;
        }
        let mut remaining = next;
        loop {
            remaining = remaining.saturating_sub(255);
            self.progress = 0;
            self.advance_one_tile_with_catalog(map, engine_catalog);
            if remaining < 255 {
                // Si `advance_destination_after_arrival` ancló en 255, no pisar con el resto.
                if self.progress != 255
                    && let Ok(progress) = u8::try_from(remaining)
                {
                    self.progress = progress;
                }
                return;
            }
            if self.movement_target().is_none() {
                return;
            }
        }
    }

    /// Un `TrainLocoHandler` de `OpenTTD`: actualizar velocidad y consumir distancia.
    #[allow(clippy::too_many_lines)]
    fn train_loco_handler(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        // Parada en estación / transferencia: no consumir el ancla `progress=255`.
        if self.awaiting_load_window || self.cargo_transfer_active() {
            return;
        }

        self.apply_immediate_train_turnaround(map, train_accel);

        if self.movement_target().is_none() {
            let already_at_station_anchor = self.cur_speed == 0
                && self.pos == self.dest
                && self.path.is_empty()
                && self.train_station_arrival_target.is_none()
                && self.rail_pixel == 0
                && self.progress == 0
                && self
                    .current_order_ref()
                    .is_some_and(|order| order.is_station_like());
            if already_at_station_anchor {
                // A vehicle loaded directly on its destination platform is
                // already at the station; it must open BeginLoading instead
                // of applying the in-platform stop coordinate as approach
                // distance.
                self.finish_arrival_processing_with_catalog(engine_catalog);
                return;
            }
            // `Train::UpdateSpeed` no depende de que `TrainController` haya
            // encontrado un siguiente tile. OpenTTD puede conservar la
            // locomotora en la tesela actual (por ejemplo, durante una ruta
            // aún no resuelta) y aun así ejecutar la aceleración; sólo una
            // señal/PBS o una parada explícita pone `AS_BRAKE`. El helper
            // genérico usaba "sin target" como freno y convertía `0 → 96`
            // en `0 → 64` después de los dos handlers del tick.
            let result =
                self.train_do_update_speed(map, train_accel, self.pbs_stuck, engine_catalog);
            self.cur_speed = result.cur_speed;
            self.subspeed = result.subspeed;
            self.apply_train_breakdown_speed_cap(result.advance);
            self.progress = 0;
            if self.cur_speed == 0
                && self.at_train_movement_destination()
                && !self.train_station_stop_pending(map)
            {
                self.advance_destination_after_arrival_with_catalog(engine_catalog);
            }
            let advance_distance = get_advance_distance(self.direction);
            // `255` es el ancla de llegada/carga de una estación, no un
            // remanente físico que deba disparar el fin de vía.
            if result.advance < advance_distance || self.progress == 255 {
                // Igual que `TrainLocoHandler`: `DoUpdateSpeed` limpia el
                // campo y el handler vuelve a guardar `j` antes de retornar.
                // La segunda llamada del mismo tick debe recibir este
                // remanente en `prior_progress`.
                self.progress =
                    u8::try_from(result.advance.min(u32::from(u8::MAX))).unwrap_or(u8::MAX);
                return;
            }

            // Las APIs históricas sin mapa no pueden consultar la tesela ni
            // distinguir una vía continua de un extremo; conservan el
            // comportamiento conservador anterior en ese caso.
            if map.is_none() {
                self.reverse_at_line_end(result.advance - advance_distance, true);
                return;
            }

            // `TrainController` se ejecuta aunque todavía no haya un path
            // cacheado. OpenTTD consume la distancia píxel a píxel dentro de
            // la tesela y sólo invierte si el frente del consist ya no cabe;
            // tratar la primera unidad de avance como fin de vía invertía un
            // tren que todavía estaba lejos del borde.
            let mut j = result.advance;
            let mut adv_spd = advance_distance;
            loop {
                let next = map.and_then(|map| self.train_next_tile_without_path(map));
                if next.is_none() {
                    if self.train_is_near_line_end() {
                        // En 16.0 TrainCheckIfLineEnds cancela el avance
                        // pendiente antes de entrar al controlador de la formación.
                        let remainder = if self.next_unit.is_some() {
                            0
                        } else {
                            j.saturating_sub(adv_spd)
                        };
                        self.reverse_at_line_end(remainder, false);
                        return;
                    }
                    self.slow_train_at_line_end();
                }

                j = j.saturating_sub(adv_spd);
                self.train_moved_this_tick = true;
                self.rail_pixel = self.rail_pixel.saturating_add(1);
                if self.rail_pixel >= crate::train_movement::rail_pixels_per_tile(self.direction) {
                    self.rail_pixel = 0;
                    if !self.advance_span_tile(map, next) {
                        if let Some(next) = next {
                            self.path.push_back(next);
                        }
                        self.advance_one_tile_with_catalog_and_accel(
                            map,
                            train_accel,
                            engine_catalog,
                        );
                    }
                }
                if self.train_enter_station_if_reached(map, engine_catalog)
                    || self.cur_speed == 0
                    || (self.at_train_movement_destination()
                        && self.path.is_empty()
                        && !self.train_station_stop_pending(map))
                {
                    break;
                }
                adv_spd = get_advance_distance(self.direction);
                if j < adv_spd {
                    break;
                }
            }

            // `TrainLocoHandler`: `if (v->progress == 0) v->progress = j`.
            if self.progress == 0 {
                self.progress = u8::try_from(j.min(u32::from(u8::MAX))).unwrap_or(u8::MAX);
            }
            return;
        }

        if self.depart_turn > 0 {
            self.update_movement_speed_with_catalog(map, train_accel, engine_catalog);
            let step = u16::from(self.progress_step().max(1));
            let next = u16::from(self.depart_turn) + step;
            if next < 255 {
                if let Ok(t) = u8::try_from(next) {
                    self.depart_turn = t;
                }
            } else {
                self.depart_turn = 0;
                self.progress = 0;
                self.rail_pixel = 0;
                if self.movement_target().is_some() {
                    self.set_direction_with_curve_penalty(
                        self.movement_direction(),
                        map,
                        train_accel,
                    );
                }
            }
            return;
        }

        let braking = !self.running || self.pbs_stuck;
        let red_signal_ahead =
            map.is_some_and(|map| crate::rail_signals::train_approaching_red_signal(map, self));
        let one_way_line_end_ahead = map.is_some_and(|map| {
            self.movement_target()
                .is_some_and(|next| self.train_next_tile_is_oneway_signal_boundary(map, next))
        });
        let result = self.train_do_update_speed(map, train_accel, braking, engine_catalog);
        self.cur_speed = result.cur_speed;
        self.subspeed = result.subspeed;
        if (red_signal_ahead || one_way_line_end_ahead)
            && result.advance >= get_advance_distance(self.direction)
        {
            // `TrainCheckIfLineEnds` runs after `UpdateSpeed` in each of the
            // two locomotive handlers and applies the positional slowdown
            // even when the current tile is not crossed yet.
            self.slow_train_at_line_end();
        }
        self.apply_train_breakdown_speed_cap(result.advance);
        self.progress = 0;

        if self.cur_speed == 0 {
            return;
        }

        let mut j = result.advance;
        let mut adv_spd = get_advance_distance(self.direction);
        if j < adv_spd {
            self.progress = u8::try_from(j.min(u32::from(u8::MAX))).unwrap_or(u8::MAX);
            if let Some(map) = map {
                self.sync_train_slope_speed_with_catalog(map, engine_catalog);
            }
            return;
        }

        loop {
            j -= adv_spd;
            let entering_oneway_boundary = map.is_some_and(|map| {
                self.movement_target()
                    .is_some_and(|next| self.train_next_tile_is_oneway_signal_boundary(map, next))
            });
            let crossing_tile_edge = self.rail_pixel.saturating_add(1)
                >= crate::train_movement::rail_pixels_per_tile(self.direction);
            if entering_oneway_boundary && crossing_tile_edge && self.train_is_near_line_end() {
                // The native controller reaches this branch only when the
                // next pixel would enter the one-way signal tile. `j` is the
                // unused distance that becomes progress after reversing.
                // The red-signal branch resets `subspeed` before calling
                // `ReverseTrainDirection`; the next locomotive handler must
                // accelerate from that same fractional state.
                self.subspeed = 0;
                self.reverse_at_line_end(j, true);
                return;
            }
            self.train_moved_this_tick = true;
            self.rail_pixel = self.rail_pixel.saturating_add(1);
            if self.rail_pixel >= crate::train_movement::rail_pixels_per_tile(self.direction) {
                self.rail_pixel = 0;
                if !self.advance_span_tile(map, self.movement_target()) {
                    self.advance_one_tile_with_catalog_and_accel(map, train_accel, engine_catalog);
                }
            }
            if self.train_enter_station_if_reached(map, engine_catalog)
                || self.cur_speed == 0
                || self.movement_target().is_none()
            {
                break;
            }
            adv_spd = get_advance_distance(self.direction);
            if j < adv_spd {
                break;
            }
        }
        // OpenTTD: `if (v->progress == 0) v->progress = j` (j cabe en u8 tras el bucle).
        if self.progress == 0 {
            self.progress = u8::try_from(j.min(u32::from(u8::MAX))).unwrap_or(u8::MAX);
        }
        if let Some(map) = map {
            self.sync_train_slope_speed_with_catalog(map, engine_catalog);
        }
    }

    /// `TrainCheckIfLineEnds` limita la velocidad sólo cuando el handler tiene
    /// remanente suficiente para intentar un paso de tesela. El remanente se
    /// calculó con la velocidad previa al límite y no debe recalcularse.
    fn apply_train_breakdown_speed_cap(&mut self, advance: u32) {
        if advance < get_advance_distance(self.direction) {
            return;
        }
        if let Some(cap) = train_breakdown_speed_cap(self.breakdown_ctr) {
            self.cur_speed = self.cur_speed.min(cap);
        }
    }

    fn train_do_update_speed(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        braking: bool,
        engine_catalog: &[crate::engine::EngineDef],
    ) -> crate::engine::DoUpdateSpeedResult {
        let engine = crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, self);
        let mut max_speed = crate::newgrf_callback::vehicle_max_speed(engine, self);
        // P3.20: techo del consist (mínimo por unidad); `u16::MAX` = aún no cacheado.
        if self.cached_max_speed > 0 && self.cached_max_speed < u16::MAX {
            max_speed = max_speed.min(self.cached_max_speed);
        }
        // Techo de la orden actual (`Order::max_speed`); `0` = sin límite.
        if let Some(order) = self.current_order_ref() {
            let order_cap = order.max_speed_limit();
            if order_cap > 0 {
                max_speed = max_speed.min(order_cap);
            }
        }
        // P3.15: techo del tipo de vía (`gcache.cached_max_track_speed`); `0` = sin límite.
        if self.cached_max_track_speed > 0 {
            max_speed = max_speed.min(self.cached_max_track_speed);
        }
        if let Some(map) = map
            && let Some(bridge_cap) = crate::bridge_spec::bridge_max_speed_for_tile(map, self.pos)
        {
            max_speed = max_speed.min(bridge_cap);
        }
        if matches!(train_accel, TrainAccelerationModel::Realistic) {
            max_speed = max_speed.min(self.cached_max_curve_speed);
            if let Some(map) = map {
                // `Train::GetCurrentMaxSpeed` limita a 61 cuando la unidad
                // conserva `TRACK_BIT_DEPOT`. La coordenada puede seguir en
                // el footprint durante la interpolación de salida, por lo
                // que la clase de tesela sola no representa ese estado.
                if crate::refit::vehicle_is_in_depot(map, self) {
                    max_speed = max_speed.min(61);
                }
                if let Some(dist) = self.realistic_station_distance_to_go(map) {
                    max_speed = train_realistic_station_max_speed(self.cur_speed, dist, max_speed);
                }
            }
        }
        let (power, weight) = if self.cached_power_hp > 0 || self.cached_weight_t > 0 {
            (
                self.cached_power_hp.max(engine.power_hp),
                self.cached_weight_t.max(engine.weight_t),
            )
        } else {
            (engine.power_hp, engine.weight_t)
        };
        let te = if self.cached_max_te_n > 0 {
            self.cached_max_te_n
        } else {
            train_max_te_n(weight, engine_tractive_effort(engine))
        };
        let air = if self.cached_air_drag > 0 {
            self.cached_air_drag
        } else {
            engine_air_drag(engine, 1)
        };
        if matches!(train_accel, TrainAccelerationModel::Realistic) && braking {
            do_update_speed(
                self.cur_speed,
                self.subspeed,
                train_realistic_braking_acceleration(self.cur_speed, power, weight, air, 0, 0),
                0,
                max_speed,
                self.progress,
            )
        } else {
            update_train_speed(
                self.cur_speed,
                self.subspeed,
                self.progress,
                train_accel,
                power,
                weight,
                te,
                air,
                max_speed,
                braking,
            )
        }
    }

    /// Distancia en teselas hasta el stop (`Train::GetCurrentMaxSpeed` estación).
    ///
    /// `distance_to_go = station_ahead - (station_length - stop_at)/TILE_SIZE`
    /// con parada Middle ≈ `station_ahead - station_length/2`.
    fn realistic_station_distance_to_go(&self, map: &Map) -> Option<i32> {
        if !crate::station::train_on_rail_platform(map, self.pos) {
            return None;
        }
        if !crate::station::train_on_rail_platform(map, self.dest) {
            return None;
        }
        let axis_y = map.get(self.pos).is_some_and(|t| t.m5 & 1 != 0);
        let on_track = |c: TileCoord| {
            crate::station::train_on_rail_platform(map, c)
                && if axis_y {
                    c.x == self.pos.x
                } else {
                    c.y == self.pos.y
                }
        };
        // Andén contiguo sobre la misma vía, ordenado a lo largo del eje.
        let mut platforms = Vec::new();
        let (mut x, mut y) = (self.pos.x, self.pos.y);
        while on_track(TileCoord::new(x, y)) {
            if axis_y {
                y -= 1;
            } else {
                x -= 1;
            }
        }
        if axis_y {
            y += 1;
        } else {
            x += 1;
        }
        loop {
            let c = TileCoord::new(x, y);
            if !on_track(c) {
                break;
            }
            platforms.push(c);
            if axis_y {
                y += 1;
            } else {
                x += 1;
            }
        }
        let station_length = i32::try_from(platforms.len()).unwrap_or(0);
        if station_length == 0 {
            return None;
        }
        let pos_i = platforms.iter().position(|c| *c == self.pos)?;
        let stop_target = self.train_station_arrival_target.unwrap_or(self.dest);
        let dest_i = platforms.iter().position(|c| *c == stop_target)?;
        let going_positive = dest_i > pos_i;
        let station_ahead = if going_positive {
            station_length - i32::try_from(pos_i).unwrap_or(0)
        } else {
            i32::try_from(pos_i).unwrap_or(0) + 1
        };
        let osl = self
            .current_order_ref()
            .map_or(crate::vehicle::OrderStopLocation::Middle, |o| {
                o.stop_location()
            });
        let train_len_tiles = i32::from(self.cached_total_length.div_ceil(16).max(1));
        let past_stop_to_end =
            crate::station::platform_past_stop_tiles(station_length, osl, train_len_tiles);
        let distance_to_go = station_ahead - past_stop_to_end;
        (distance_to_go > 0).then_some(distance_to_go)
    }

    /// Actualiza `cached_max_track_speed` desde el railtype de la tesela actual.
    ///
    /// `0` = sin techo de vía (railtype vanilla `max_speed == 0`); no se siembra con
    /// la velocidad del motor para no alterar la cinemática cuando no hay límite.
    pub(crate) fn refresh_cached_max_track_speed(
        &mut self,
        map: &Map,
        rail_type_max_speed: [u16; 4],
    ) {
        if self.kind != super::model::VehicleKind::Train || !self.is_consist_head() {
            return;
        }
        let mut max_track = 0_u16;
        if let Some(tile) = map.get(self.pos)
            && let Some(cap) =
                crate::rail_type::rail_type_track_speed_cap(tile, &rail_type_max_speed)
        {
            max_track = cap;
        }
        if let Some(bridge_cap) = crate::bridge_spec::bridge_max_speed_for_tile(map, self.pos) {
            max_track = if max_track == 0 {
                bridge_cap
            } else {
                max_track.min(bridge_cap)
            };
        }
        self.cached_max_track_speed = max_track;
    }

    /// `true` si este tick de juego (2× loco handler) cruzaría la tesela actual.
    #[must_use]
    pub fn train_would_leave_tile_this_tick(&self, train_accel: TrainAccelerationModel) -> bool {
        let engine = self.effective_engine();
        self.train_would_leave_tile_this_tick_with_engine(train_accel, engine, engine.max_speed)
    }

    /// Variante de [`Self::train_would_leave_tile_this_tick`] que resuelve el
    /// motor desde el catálogo activo de la partida.
    ///
    /// La predicción se usa mientras se evalúa una señal y recibe un `&Vehicle`
    /// compartido. Por eso CB36 se ejecuta sobre una copia: el resultado de
    /// `PROP_TRAIN_SPEED` debe afectar la física de este tick, pero una
    /// comprobación especulativa no debe escribir registros `7C` en el estado
    /// autoritativo dos veces.
    #[must_use]
    pub fn train_would_leave_tile_this_tick_with_catalog(
        &self,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
    ) -> bool {
        let engine = crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, self);
        let mut callback_vehicle = self.clone();
        let max_speed = crate::newgrf_callback::vehicle_max_speed(engine, &mut callback_vehicle);
        self.train_would_leave_tile_this_tick_with_engine(train_accel, engine, max_speed)
    }

    fn train_would_leave_tile_this_tick_with_engine(
        &self,
        train_accel: TrainAccelerationModel,
        engine: &crate::engine::EngineDef,
        mut max_speed: u16,
    ) -> bool {
        if self.kind != super::model::VehicleKind::Train || self.cur_speed == 0 {
            return false;
        }
        if self.cached_max_speed > 0 && self.cached_max_speed < u16::MAX {
            max_speed = max_speed.min(self.cached_max_speed);
        }
        let mut speed = self.cur_speed;
        let mut sub = self.subspeed;
        let mut progress = self.progress;
        let mut pixel = self.rail_pixel;
        let (power, weight) = if self.cached_power_hp > 0 || self.cached_weight_t > 0 {
            (
                self.cached_power_hp.max(engine.power_hp),
                self.cached_weight_t.max(engine.weight_t),
            )
        } else {
            (engine.power_hp, engine.weight_t)
        };
        let te = if self.cached_max_te_n > 0 {
            self.cached_max_te_n
        } else {
            train_max_te_n(weight, engine_tractive_effort(engine))
        };
        let air = if self.cached_air_drag > 0 {
            self.cached_air_drag
        } else {
            engine_air_drag(engine, 1)
        };
        for _ in 0..2 {
            let r = update_train_speed(
                speed,
                sub,
                progress,
                train_accel,
                power,
                weight,
                te,
                air,
                max_speed,
                false,
            );
            speed = r.cur_speed;
            sub = r.subspeed;
            let mut j = r.advance;
            let mut adv = get_advance_distance(self.direction);
            while j >= adv && speed > 0 {
                j -= adv;
                pixel = pixel.saturating_add(1);
                if pixel >= crate::train_movement::rail_pixels_per_tile(self.direction) {
                    return true;
                }
                adv = get_advance_distance(self.direction);
            }
            progress = u8::try_from(j.min(u32::from(u8::MAX))).unwrap_or(u8::MAX);
        }
        false
    }

    /// Máximo de teselas recordadas para huella PBS / consist.
    ///
    /// El historial de la cabeza alimenta [`crate::train_consist::consist_unit_poses`]:
    /// cada vagón se sitúa con `CalcNextVehicleOffset` sobre este recorrido.
    const RAIL_HISTORY_CAP: usize = 32;
    /// Máximo de teselas que conserva una cabeza road para ubicar trailers.
    /// Ocho unidades de longitud máxima ocupan menos de este recorrido y el
    /// límite también evita que una partida larga haga crecer el save.
    const ROAD_HISTORY_CAP: usize = 32;

    fn push_rail_tile_history(&mut self, left: TileCoord) {
        if self.kind != super::model::VehicleKind::Train {
            return;
        }
        if self.rail_tile_history.front() != Some(&left) {
            self.rail_tile_history.push_front(left);
        }
        while self.rail_tile_history.len() > Self::RAIL_HISTORY_CAP {
            self.rail_tile_history.pop_back();
        }
    }

    fn push_road_tile_history(&mut self, left: TileCoord) {
        if !matches!(
            self.kind,
            super::model::VehicleKind::Bus
                | super::model::VehicleKind::Truck
                | super::model::VehicleKind::Tram
        ) {
            return;
        }
        if self.road_tile_history.front() != Some(&left) {
            self.road_tile_history.push_front(left);
        }
        while self.road_tile_history.len() > Self::ROAD_HISTORY_CAP {
            self.road_tile_history.pop_back();
        }
    }

    #[allow(dead_code)]
    pub(crate) fn advance_one_tile(&mut self, map: Option<&Map>) {
        self.advance_one_tile_with_catalog(map, &[]);
    }

    pub(crate) fn advance_one_tile_with_catalog(
        &mut self,
        map: Option<&Map>,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        self.advance_one_tile_with_catalog_and_accel(
            map,
            TrainAccelerationModel::Original,
            engine_catalog,
        );
    }

    #[allow(clippy::too_many_lines)]
    pub(crate) fn advance_one_tile_with_catalog_and_accel(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        // P2.7: en cruces elegir vía con YAPF y reservar atómicamente al entrar.
        let chosen_train_track = if self.kind == super::model::VehicleKind::Train
            && self.is_consist_head()
            && let Some(map) = map
        {
            crate::rail_pbs::choose_train_track_on_enter(map, self, None)
        } else {
            None
        };
        if let Some(next) = self.path.pop_front() {
            let previous = self.pos;
            let entered_dir = crate::rail_signals::dir_from_to(previous, next);
            let entered_render_dir = chosen_train_track
                .filter(|chosen| {
                    chosen.next == next
                        && entered_dir.is_some_and(|enter_dir| {
                            map.is_some_and(|map| {
                                crate::rail_pbs::tile_is_track_choice(map, next, enter_dir)
                            })
                        })
                        && map.is_some_and(|map| {
                            matches!(
                                map.get_kind(next),
                                Some(
                                    super::super::map::TileKind::Rail
                                        | super::super::map::TileKind::Station
                                )
                            )
                        })
                })
                .and_then(|chosen| {
                    entered_dir
                        .map(|enter| match enter & 3 {
                            0 => 2,
                            2 => 0,
                            other => other,
                        })
                        .map(|enter| enter * 2 + 1)
                        .and_then(|enter| {
                            crate::train_movement::train_render_dir_on_track(
                                enter,
                                chosen.track,
                                0.0,
                            )
                        })
                });
            if let Some(new_dir) = entered_render_dir {
                // `TrainController` obtiene el rumbo de `_initial_tile_subcoord`
                // usando la pista elegida en la tesela que acaba de entrar. Es
                // distinto del desplazamiento entre teselas en curvas: p. ej.
                // la entrada norte a LOWER usa `DIR_W` (6), no `DIR_NW` (7).
                self.set_direction_with_curve_penalty(new_dir, map, train_accel);
            } else {
                self.update_direction_step(previous, next, map, train_accel);
            }
            if self.orders.is_empty() {
                self.origin = self.pos;
            }
            let left = self.pos;
            self.pos = next;
            if self.kind == super::model::VehicleKind::Train && self.is_consist_head() {
                self.train_tile_entered_this_tick = true;
            }
            self.push_rail_tile_history(left);
            self.push_road_tile_history(left);
            if self.at_train_movement_destination()
                && !self.defers_road_station_arrival(map)
                && !(self.kind == super::model::VehicleKind::Train
                    && self.train_station_stop_pending(map))
            {
                self.advance_destination_after_arrival_with_catalog(engine_catalog);
            }
        } else if self.at_train_movement_destination() && !self.defers_road_station_arrival(map) {
            self.advance_destination_after_arrival_with_catalog(engine_catalog);
        } else {
            if matches!(
                self.kind,
                super::model::VehicleKind::Train
                    | super::model::VehicleKind::Ship
                    | super::model::VehicleKind::Aircraft
            ) || !self.orders.is_empty()
            {
                return;
            }
            let dx = self.dest.x - self.pos.x;
            let dy = self.dest.y - self.pos.y;
            let previous = self.pos;
            if dx != 0 {
                self.pos.x += dx.signum();
            } else if dy != 0 {
                self.pos.y += dy.signum();
            }
            if self.pos != previous {
                self.update_direction_step(previous, self.pos, map, train_accel);
                self.push_road_tile_history(previous);
            }
            if self.orders.is_empty() && self.pos != previous {
                self.origin = previous;
            }
            if self.pos == self.dest
                && !self.orders.is_empty()
                && !self.defers_road_station_arrival(map)
            {
                self.advance_destination_after_arrival_with_catalog(engine_catalog);
            }
        }
        if let Some(map) = map {
            self.sync_train_slope_speed(map);
        }
    }

    /// Road stops and depots complete arrival at their native stop frame,
    /// several movement frames after crossing the tile boundary.
    fn defers_road_station_arrival(&self, map: Option<&Map>) -> bool {
        let is_road_vehicle = matches!(
            self.kind,
            super::model::VehicleKind::Bus
                | super::model::VehicleKind::Truck
                | super::model::VehicleKind::Tram
        );
        if map.is_some()
            && is_road_vehicle
            && self
                .current_order_ref()
                .is_some_and(|order| matches!(order, super::order::VehicleOrder::Station { .. }))
        {
            return true;
        }
        is_road_vehicle
            && map.is_some_and(|map| {
                crate::station::is_connected_bay_road_stop(map, self.pos)
                    || crate::station::is_drive_through_road_stop(map, self.pos)
                    || (self.road_pos_valid
                        && map.get_kind(self.pos) == Some(crate::TileKind::RoadDepot))
            })
    }

    /// `dest` es el extremo geométrico del path, pero `VehicleEnter_Station`
    /// puede confirmar el stop en el tile siguiente cuando la coordenada
    /// exacta cae sobre un borde de tesela.
    #[must_use]
    fn at_train_movement_destination(&self) -> bool {
        if let Some(target) = self.train_station_arrival_target {
            return self.pos == target;
        }
        self.pos == self.dest
    }

    /// Devuelve la posición longitudinal donde `VehicleEnter_Station` acepta
    /// la llegada dentro de la plataforma actual.
    ///
    /// `dest` identifica la tesela de andén, pero `OpenTTD` no llama a
    /// `TrainEnterStation` al cruzar su borde. `VehicleEnter_Station` vuelve a
    /// evaluarse en cada movimiento sub-tile y compara la coordenada física
    /// con `GetTrainStopLocation`; conservar esa frontera es importante para
    /// trenes más largos que una plataforma y para el remanente del consist.
    #[must_use]
    fn train_station_stop_coordinate(&self, map: Option<&Map>) -> Option<u16> {
        if self.kind != super::model::VehicleKind::Train || !self.is_consist_head() {
            return None;
        }
        let map = map?;
        let Some(super::order::VehicleOrder::Station {
            station,
            stop_location,
            ..
        }) = self.current_order_ref().copied()
        else {
            return None;
        };
        let platform = crate::station::rail_station_platform_track_tiles(map, station, self.pos);
        let &_first = platform.first()?;
        let diag = self.direction >> 1;
        let (dx, dy) = crate::map::diag_dir_offset(diag);
        let mut tile = self.pos;
        let mut station_ahead = 0_i32;
        while platform.contains(&tile) {
            station_ahead += 16;
            tile = TileCoord::new(tile.x + dx, tile.y + dy);
        }
        if station_ahead == 0 {
            return None;
        }

        // `GetTrainStopLocation` measures the platform in sixteenths and
        // switches to FarEnd when the consist is longer than that platform.
        let station_length = i32::try_from(platform.len())
            .unwrap_or(i32::MAX)
            .saturating_mul(16);
        let train_length = u16::from(self.unit_length.max(1)).max(self.cached_total_length);
        let stop = if i32::from(train_length) >= station_length {
            station_length
        } else {
            match stop_location {
                super::order::OrderStopLocation::NearEnd => i32::from(train_length),
                super::order::OrderStopLocation::Middle => {
                    station_length - (station_length - i32::from(train_length)) / 2
                }
                super::order::OrderStopLocation::FarEnd => station_length,
            }
        };
        let front_vehicle_half = u16::from(self.unit_length.max(1)).div_ceil(2);
        let stop = stop.saturating_sub(i32::from(front_vehicle_half));
        // Igual que `VehicleEnter_Station`: si el punto quedó antes de la
        // tesela actual, este paso no es una parada válida para ella.
        if stop + station_ahead - 16 >= station_length {
            return None;
        }

        u16::try_from(stop & 0x0F).ok()
    }

    /// Marca la entrada cuando la posición sub-tile coincide con el stop
    /// nativo. Devuelve `true` para que el handler no consuma distancia
    /// adicional después de abrir `BeginLoading`.
    fn train_enter_station_if_reached(
        &mut self,
        map: Option<&Map>,
        engine_catalog: &[crate::engine::EngineDef],
    ) -> bool {
        if self.awaiting_load_window {
            return true;
        }
        let Some(target) = self.train_station_stop_coordinate(map) else {
            return false;
        };
        let coordinate = if self.direction & 1 == 1 {
            u16::from(self.rail_pixel.min(15))
        } else {
            u16::from(self.rail_pixel.min(7))
                .saturating_mul(2)
                .saturating_add(1)
        };
        if coordinate < target {
            // `VehicleEnter_Station` applies a positional cap before the
            // exact stop coordinate.  The next handler must see that cap,
            // while the distance for this handler still comes from the
            // speed calculated at its start (as in OpenTTD).
            let cap = target
                .saturating_sub(coordinate)
                .saturating_mul(20)
                .saturating_sub(15);
            self.cur_speed = self.cur_speed.min(cap);
            return false;
        }
        if coordinate != target {
            return false;
        }
        self.finish_arrival_processing_with_catalog(engine_catalog);
        true
    }

    /// Indica si `dest == pos` pertenece a una orden de estación que aún debe
    /// recorrer el remanente físico hasta `VehicleEnter_Station`.
    #[must_use]
    pub(crate) fn train_station_stop_pending(&self, map: Option<&Map>) -> bool {
        self.train_station_stop_coordinate(map).is_some()
    }

    /// `UpdateInclination` + `AffectSpeedByZChange` (`ground_vehicle.hpp` / `train_cmd.cpp`).
    ///
    /// Usa Z en píxeles (`GetSlopePixelZ` ≈ base·8 + partial) en la sub-tesela actual.
    pub(super) fn sync_train_slope_speed(&mut self, map: &Map) {
        self.sync_train_slope_speed_with_catalog(map, &[]);
    }

    fn sync_train_slope_speed_with_catalog(
        &mut self,
        map: &Map,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        if self.kind != super::model::VehicleKind::Train || !self.is_consist_head() {
            return;
        }
        // La pendiente pertenece al estado autoritativo por píxel; el remanente
        // fraccional añadido para suavizar el render no debe adelantar eventos
        // físicos de Z entre ticks.
        let visual_progress = crate::engine::train_visual_progress_from_pixel(self.rail_pixel);
        let (sub_x, sub_y) = crate::road_movement::train_straight_subtile(
            self.movement_direction(),
            visual_progress,
        );
        let new_z = slope_pixel_z(map, self.pos, sub_x, sub_y);
        let Some(old_z) = self.z_pos else {
            self.z_pos = Some(new_z);
            return;
        };
        let z_diff = new_z - old_z;
        self.z_pos = Some(new_z);
        if z_diff == 0 {
            return;
        }
        let rail_idx = map
            .get(self.pos)
            .map_or(0, |t| rail_type_from_tile(t).accel_table_index());
        let engine = crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, self);
        let mut max_speed = crate::newgrf_callback::vehicle_max_speed(engine, self);
        if self.cached_max_track_speed > 0 {
            max_speed = max_speed.min(self.cached_max_track_speed);
        }
        if let Some(bridge_cap) = crate::bridge_spec::bridge_max_speed_for_tile(map, self.pos) {
            max_speed = max_speed.min(bridge_cap);
        }
        self.cur_speed = affect_speed_by_z_change(self.cur_speed, z_diff, rail_idx, max_speed);
    }

    fn update_direction_step(
        &mut self,
        from: TileCoord,
        to: TileCoord,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
    ) {
        self.set_direction_with_curve_penalty(
            direction_for_path_step(from, to, self.path.front().copied(), self.direction),
            map,
            train_accel,
        );
    }

    /// Cambia `direction` aplicando penalización de curva del modelo original:
    /// carretera `v->cur_speed -= v->cur_speed >> 2` (`roadveh_cmd.cpp:1481`);
    /// tren `_accel_slowdown` solo con `AM_ORIGINAL` (`train_cmd.cpp:3564-3568`).
    pub(crate) fn set_direction_with_curve_penalty(
        &mut self,
        new_dir: super::model::VehicleDirection,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
    ) {
        if new_dir != self.direction {
            match self.kind {
                super::model::VehicleKind::Train => {
                    if matches!(train_accel, TrainAccelerationModel::Original) {
                        // Índice por railtype: normal/eléctrico=0, mono=1, maglev=2.
                        let rail_idx = map
                            .and_then(|m| m.get(self.pos))
                            .map_or(0, |t| rail_type_from_tile(t).accel_table_index())
                            .min(ACCEL_SLOWDOWN.len() - 1);
                        let params = &ACCEL_SLOWDOWN[rail_idx];
                        let turn = if is_45_degree_turn(self.direction, new_dir) {
                            params.small_turn
                        } else {
                            params.large_turn
                        };
                        let penalty = (u32::from(turn) * u32::from(self.cur_speed)) >> 8;
                        self.cur_speed = self
                            .cur_speed
                            .saturating_sub(u16::try_from(penalty).unwrap_or(0));
                    }
                }
                super::model::VehicleKind::Bus
                | super::model::VehicleKind::Truck
                | super::model::VehicleKind::Tram => {
                    self.cur_speed -= self.cur_speed >> 2;
                }
                super::model::VehicleKind::Aircraft => self.cur_speed -= self.cur_speed >> 2,
                // Barcos: giros fuertes los resuelve `ship_controller_tick` (cur_speed=0).
                super::model::VehicleKind::Ship => {}
            }
        }
        self.direction = new_dir;
    }

    fn update_movement_speed_with_catalog(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        let engine = crate::newgrf_callback::engine_for_vehicle_catalog(engine_catalog, self);
        let mut max_speed = crate::newgrf_callback::vehicle_max_speed(engine, self);
        // Barcos: velocidad en `ship_accelerate` / `ship_controller_tick` (no road-like).
        if self.kind == super::model::VehicleKind::Ship {
            if !self.running {
                self.cur_speed = 0;
            }
            return;
        }
        if let Some(map) = map
            && let Some(bridge_cap) = crate::bridge_spec::bridge_max_speed_for_tile(map, self.pos)
        {
            max_speed = max_speed.min(bridge_cap);
        }
        let (power, weight) = if self.kind == super::model::VehicleKind::Train
            && (self.cached_power_hp > 0 || self.cached_weight_t > 0)
        {
            (
                self.cached_power_hp.max(engine.power_hp),
                self.cached_weight_t.max(engine.weight_t),
            )
        } else {
            (engine.power_hp, engine.weight_t)
        };
        if self.kind == super::model::VehicleKind::Train {
            if matches!(train_accel, TrainAccelerationModel::Realistic) {
                max_speed = max_speed.min(self.cached_max_curve_speed);
            }
            let braking = !(self.running && self.movement_target().is_some());
            // Sin controlador: no mezclar el remanente físico en el avance.
            let te = if self.cached_max_te_n > 0 {
                self.cached_max_te_n
            } else {
                train_max_te_n(weight, engine_tractive_effort(engine))
            };
            let air = if self.cached_air_drag > 0 {
                self.cached_air_drag
            } else {
                engine_air_drag(engine, 1)
            };
            let r = update_train_speed(
                self.cur_speed,
                self.subspeed,
                0,
                train_accel,
                power,
                weight,
                te,
                air,
                max_speed,
                braking,
            );
            self.cur_speed = r.cur_speed.min(max_speed);
            self.subspeed = r.subspeed;
            return;
        }
        if self.running && self.movement_target().is_some() {
            let (cur, sub) = update_road_speed(
                self.cur_speed,
                self.subspeed,
                ROAD_ACCEL_ORIGINAL,
                0,
                max_speed,
            );
            self.cur_speed = cur;
            self.subspeed = sub;
        } else {
            let (cur, sub) = decelerate_road_speed(self.cur_speed, self.subspeed);
            self.cur_speed = cur;
            self.subspeed = sub;
        }
        if self.cur_speed > max_speed {
            self.cur_speed = max_speed;
        }
    }

    #[allow(dead_code)]
    pub(crate) fn advance_destination_after_arrival(&mut self) {
        self.advance_destination_after_arrival_with_catalog(&[]);
    }

    pub(crate) fn advance_destination_after_arrival_with_catalog(
        &mut self,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        if self.train_station_arrival_target == Some(self.pos) {
            self.dest = self.pos;
        }
        self.train_station_arrival_target = None;
        self.path.clear();
        self.depart_turn = 0;
        if self.orders.is_empty() {
            self.progress = 0;
            return;
        }
        self.update_vehicle_timetable(true);
        let early = self.travel_early_wait_ticks();
        if early > 0 {
            self.timetable_wait_remaining = early.max(1);
            self.timetable_wait_kind = super::model::TimetableWaitKind::TravelEarly;
            self.progress = 255;
            return;
        }
        self.finish_arrival_processing_with_catalog(engine_catalog);
    }

    /// Salida con sentido opuesto al de llegada (giro animado en parada bus/camión).
    #[must_use]
    pub(crate) fn needs_depart_turnaround(&self) -> bool {
        if matches!(
            self.kind,
            super::model::VehicleKind::Train
                | super::model::VehicleKind::Ship
                | super::model::VehicleKind::Aircraft
        ) {
            return false;
        }
        if self.movement_target().is_none() {
            return false;
        }
        let outbound = self.movement_direction();
        outbound == super::reverse_direction(self.direction)
    }

    /// Tren unitario: invierte el rumbo únicamente después de detenerse.
    ///
    /// En `GameState`, los consists se invierten antes mediante
    /// `reverse_consist_at_stop`, que actualiza todos los vagones a la vez.
    fn apply_immediate_train_turnaround(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
    ) {
        if self.cur_speed != 0 {
            return;
        }
        if !self.needs_train_turnaround() {
            return;
        }
        if self.movement_target().is_none() {
            return;
        }
        let outbound = self.movement_direction();
        self.set_direction_with_curve_penalty(outbound, map, train_accel);
        self.rail_pixel = 15_u8.saturating_sub(self.rail_pixel.min(15));
        self.rail_tile_history.clear();
        self.depart_turn = 0;
        self.progress = 0;
    }

    /// Consume un tramo de tablero sin retirar todavía la rampa del path.
    fn advance_span_tile(&mut self, map: Option<&Map>, next: Option<TileCoord>) -> bool {
        if let (Some(map), Some(next)) = (map, next)
            && let Some((length, heading)) =
                crate::train_movement::rail_span_step(map, self.pos, next)
            && self.train_span_offset < length - 1
        {
            self.train_span_offset += 1;
            self.direction = heading;
            return true;
        }
        self.train_span_offset = 0;
        false
    }

    fn train_track_bit_for_line_end(&self, map: &Map) -> Option<u8> {
        let bits = crate::map::rail_traversal_bits(map, self.pos);
        if bits == 0 {
            return None;
        }

        // Las reservas actuales tienen prioridad sobre la máscara del SAV.
        let reserved = self
            .reserved_steps
            .iter()
            .find(|step| step.tile == self.pos)
            .map(|step| step.track)
            .filter(|track| bits & track != 0);
        let imported = imported_train_track_bit(self.train_track, bits);
        reserved
            .or(imported)
            .or_else(|| crate::train_movement::track_bit_for_movement(self.direction, bits))
    }

    /// Equivalente de `VehicleExitDir(direction, track)` de `OpenTTD`.
    #[must_use]
    const fn train_exit_diag(direction: u8, track: u8) -> u8 {
        const STATE_DIR_TABLE: [u8; 4] = [0x20, 0x08, 0x10, 0x04];
        let diag = (direction >> 1) & 3;
        if direction & 1 == 0 && track != STATE_DIR_TABLE[diag as usize] {
            (diag + 3) & 3
        } else {
            diag
        }
    }

    /// Próxima tesela física cuando el pathfinder todavía no entregó un path.
    ///
    /// La consulta queda limitada al track que conserva la cabeza: en un cruce
    /// no se inventa una rama, y en una pieza única sí permite que
    /// `TrainController` siga consumiendo la vía nativa.
    #[must_use]
    pub(crate) fn train_next_tile_without_path(&self, map: &Map) -> Option<TileCoord> {
        if self.kind != super::model::VehicleKind::Train || !self.is_consist_head() {
            return None;
        }
        if let Some(tile) = map.get(self.pos)
            && self.direction == (tile.m5 & 3) * 2 + 1
            && let Some(end) = crate::train_movement::rail_span_end(map, self.pos)
        {
            return Some(end);
        }
        let track = self.train_track_bit_for_line_end(map)?;
        // En una curva la dirección del último paso puede seguir siendo
        // diagonal. La pieza que conecta con la entrada determina la salida.
        let exit = self
            .rail_tile_history
            .front()
            .and_then(|&previous| {
                if !is_adjacent_tile_step(self.pos, previous) {
                    return None;
                }
                let entry = super::direction_from_tile_step(self.pos, previous) >> 1;
                let touching = crate::map::rail_traversal_bits(map, self.pos)
                    & crate::map::rail_bits_touching_side(entry);
                let piece = if touching.is_power_of_two() {
                    touching
                } else {
                    track & touching
                };
                (0..4).find(|&side| {
                    side != entry && piece & crate::map::rail_bits_touching_side(side) != 0
                })
            })
            .unwrap_or_else(|| Self::train_exit_diag(self.direction, track));
        let (dx, dy) = crate::map::diag_dir_offset(exit);
        let next = TileCoord::new(self.pos.x + dx, self.pos.y + dy);
        let entry = crate::map::opposite_diag_dir(exit);
        let next_bits = crate::map::rail_traversal_bits(map, next);
        (next_bits & crate::map::rail_bits_touching_side(entry) != 0).then_some(next)
    }

    /// `TrainCheckIfLineEnds` puede ver una señal `PathOneWay` en contra en la
    /// siguiente tesela sin considerarla una señal roja para el rumbo actual.
    /// La locomotora, sin embargo, no puede cruzarla: cuando su frente ya está
    /// cerca del borde debe invertir antes de entrar en esa tesela.
    #[must_use]
    fn train_next_tile_is_oneway_signal_boundary(&self, map: &Map, next: TileCoord) -> bool {
        let Some(tile) = map.get(next) else {
            return false;
        };
        if tile.kind != super::super::map::TileKind::Rail
            || !crate::rail_signals::rail_tile_is_signals(tile.m5)
        {
            return false;
        }
        let beyond = if self.path.front() == Some(&next) {
            self.path.get(1).copied()
        } else {
            None
        }
        .or_else(|| {
            let mut probe = self.clone();
            probe.pos = next;
            probe.path.clear();
            probe.train_next_tile_without_path(map)
        });
        let Some(beyond) = beyond else {
            return false;
        };
        let Some(exit_dir) = crate::rail_signals::dir_from_to(next, beyond) else {
            return false;
        };
        matches!(
            crate::rail_signals::yapf_routing_signal(map, next, exit_dir),
            crate::rail_signals::YapfSignalRouting::DeadEnd
        )
    }

    pub(crate) fn rebuild_line_end_reverse_path(&mut self, map: Option<&Map>) {
        self.path.clear();
        let Some(map) = map else {
            return;
        };
        let mut probe = self.clone();
        // Mantener la ventana histórica de cuatro teselas evita desplazar la
        // animación de trenes unitarios sin señales. Si la cuarta tesela es
        // una señal, agregar una tesela posterior permite que
        // `vehicle_segment_requires_path_reserve` observe una PathOneWay que
        // queda al final del tramo reconstruido tras la reversa.
        for _ in 0..4 {
            let Some(next) = probe.train_next_tile_without_path(map) else {
                break;
            };
            self.path.push_back(next);
            probe.pos = next;
        }
        let needs_signal_lookahead = self.path.back().is_some_and(|&tile| {
            map.get(tile).is_some_and(|tile| {
                tile.kind == super::super::map::TileKind::Rail
                    && crate::rail_signals::rail_tile_is_signals(tile.m5)
            })
        });
        if needs_signal_lookahead && let Some(next) = probe.train_next_tile_without_path(map) {
            self.path.push_back(next);
        }
    }

    /// Posición longitudinal equivalente a `x` en `TrainApproachingLineEnd`.
    ///
    /// Para diagonales `rail_pixel` ya es la coordenada física 0..15. En
    /// direcciones rectas el original sólo observa posiciones impares; el
    /// mapeo conserva ese rango para aplicar el mismo margen de longitud.
    #[must_use]
    fn train_line_end_position(&self) -> u16 {
        let pixel = u16::from(self.rail_pixel.min(15));
        if self.direction & 1 == 1 {
            pixel
        } else {
            pixel.saturating_mul(2).saturating_add(1).min(15)
        }
    }

    #[must_use]
    fn train_is_near_line_end(&self) -> bool {
        let half_length = u16::from(self.unit_length).div_ceil(2);
        let length_margin = if self.direction & 1 == 1 {
            half_length
        } else {
            half_length.saturating_mul(2)
        };
        self.train_line_end_position().saturating_add(length_margin) >= 16
    }

    /// `_breakdown_speeds[x & 0xF]` de `TrainApproachingLineEnd`.
    fn slow_train_at_line_end(&mut self) {
        const BREAKDOWN_SPEEDS: [u16; 16] = [
            225, 210, 195, 180, 165, 150, 135, 120, 105, 90, 75, 60, 45, 30, 15, 15,
        ];
        let position = usize::from(self.train_line_end_position().min(15));
        self.cur_speed = self.cur_speed.min(BREAKDOWN_SPEEDS[position]);
    }

    /// Ejecuta la parte física de `TrainLocoHandler` cuando PBS corta el
    /// avance en el borde de una señal. El controlador nativo todavía procesa
    /// `UpdateSpeed` antes de detenerse; el handler de modo `true` vuelve a
    /// actualizar el frenado en el mismo tick y en los siguientes.
    pub(crate) fn train_wait_at_pbs_signal_with_catalog(
        &mut self,
        map: Option<&Map>,
        train_accel: TrainAccelerationModel,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        if !self.pbs_stuck {
            let result = self.train_do_update_speed(map, train_accel, false, engine_catalog);
            self.cur_speed = result.cur_speed;
            self.subspeed = result.subspeed;
            self.progress = 0;

            let advance_distance = get_advance_distance(self.direction);
            if result.advance >= advance_distance {
                self.slow_train_at_line_end();
                // `TrainController` detecta la señal roja al intentar el
                // borde y deja el primer handler con velocidad/subspeed cero.
                let remainder = result.advance - advance_distance;
                self.cur_speed = 0;
                self.subspeed = 0;
                self.progress = u8::try_from(remainder.min(u32::from(u8::MAX))).unwrap_or(u8::MAX);
                self.pbs_stuck = true;
            } else {
                self.cur_speed = 0;
                self.progress =
                    u8::try_from(result.advance.min(u32::from(u8::MAX))).unwrap_or(u8::MAX);
                return;
            }
        }

        // Segundo `TrainLocoHandler` del tick, o único handler efectivo de
        // los ticks siguientes cuando el primero retorna por `Stuck`.
        let result = self.train_do_update_speed(map, train_accel, true, engine_catalog);
        self.cur_speed = result.cur_speed;
        self.subspeed = result.subspeed;
        self.progress = u8::try_from(result.advance.min(u32::from(u8::MAX))).unwrap_or(u8::MAX);
    }

    fn reverse_at_line_end(&mut self, remainder: u32, edge_pixel_zero: bool) {
        self.direction = super::reverse_direction(self.direction);
        self.cur_speed = 0;
        self.progress = u8::try_from(remainder.min(u32::from(u8::MAX))).unwrap_or(u8::MAX);
        let pixel = self.rail_pixel.min(16);
        // `ReverseTrainSwapVeh` normally uses the complementary 16-based
        // coordinate. When `TrainController` reverses at an opposing signal,
        // however, the native edge coordinate remains at pixel 0; a physical
        // no-next-tile line end uses the complement, including 15 -> 1.
        self.rail_pixel = if edge_pixel_zero && pixel == 15 {
            0
        } else {
            16_u8.saturating_sub(pixel)
        };
        // `VehicleRailFlag::Reversed` es el bit 7 y se alterna únicamente en
        // la cabeza al ejecutar `ReverseTrainDirection`. Además de conservar
        // el contrato SAV/var 0xFE, el loop de flota usa el cambio para
        // completar el intercambio físico con el último vagón.
        self.train_flags ^= 1 << 7;
        self.rail_tile_history.clear();
        self.depart_turn = 0;
    }

    #[must_use]
    fn needs_train_turnaround(&self) -> bool {
        if self.movement_target().is_none() {
            return false;
        }
        let outbound = self.movement_direction();
        outbound == super::reverse_direction(self.direction)
    }

    pub(crate) fn holding_for_timetable(&self) -> bool {
        self.timetable_active && self.timetable_wait_remaining > 0
    }

    pub(super) fn is_station_service_timetable_wait(&self) -> bool {
        matches!(
            self.timetable_wait_kind,
            super::model::TimetableWaitKind::AfterArrival
                | super::model::TimetableWaitKind::AfterLoad
                | super::model::TimetableWaitKind::AfterUnload
        ) && matches!(
            self.current_order_ref(),
            Some(crate::vehicle::order::VehicleOrder::Station { .. })
        )
    }

    pub(crate) fn resolve_conditional_orders(&mut self) {
        const MAX_STEPS: usize = 64;
        for _ in 0..MAX_STEPS {
            let Some(order) = self.orders.get(self.current_order).copied() else {
                break;
            };
            if !order.is_conditional() {
                break;
            }
            self.current_order = order.evaluate_conditional(self);
            self.path.clear();
            self.progress = 0;
        }
    }

    pub(super) fn retains_station_movement_fractions(&self) -> bool {
        self.kind == super::model::VehicleKind::Train
            || self.road_pos_valid
                && matches!(
                    self.kind,
                    super::model::VehicleKind::Bus | super::model::VehicleKind::Truck
                )
                && crate::road_movement::rvsb::is_bay_road_state(self.road_state)
    }

    pub(super) fn hold_station_movement(&mut self) {
        if self.retains_station_movement_fractions() {
            // BeginLoading stops speed; the loading guards return before
            // movement and retain both progress and subspeed.
            self.cur_speed = 0;
        } else {
            self.progress = 255;
        }
    }

    /// Cierra la ventana de carga abierta en la llegada (inicio del `step`
    /// siguiente). Si las fases de carga/descarga actuaron, ya avanzaron la
    /// orden (`advance_after_loading`/`_unloading`) y aquí no queda nada.
    #[allow(dead_code)]
    pub(crate) fn complete_station_load_window(&mut self) {
        self.complete_station_load_window_with_catalog(&[]);
    }

    pub(crate) fn complete_station_load_window_with_catalog(
        &mut self,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        if !self.awaiting_load_window {
            return;
        }
        // Carga/descarga gradual: mantener la ventana abierta mientras haya transferencia.
        if self.cargo_transfer_active() {
            self.hold_station_movement();
            return;
        }
        self.awaiting_load_window = false;
        if !self.orders.is_empty() && self.at_train_movement_destination() {
            self.finish_arrival_after_load_window_with_catalog(engine_catalog);
        }
    }

    #[allow(dead_code)]
    pub(super) fn finish_arrival_processing(&mut self) {
        self.finish_arrival_processing_with_catalog(&[]);
    }

    pub(super) fn finish_arrival_processing_with_catalog(
        &mut self,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        // Llegada a una orden de estación: abre una «ventana de carga» de un
        // tick (análogo a `Vehicle::BeginLoading` de OpenTTD) para que la fase
        // de carga/descarga de `sim_step` actúe antes de avanzar la orden.
        // `sim_step::finish_station_load_windows` la cierra tras esa fase.
        if !self.awaiting_load_window
            && matches!(
                self.orders.get(self.current_order),
                Some(crate::vehicle::order::VehicleOrder::Station { .. })
            )
        {
            // P2.17: registrar visita e insertar OT_IMPLICIT si procede.
            if let Some(crate::vehicle::order::VehicleOrder::Station { station, .. }) =
                self.orders.get(self.current_order).copied()
            {
                self.maybe_insert_implicit_order(station);
            }
            self.awaiting_load_window = true;
            self.hold_station_movement();
            return;
        }
        self.finish_arrival_after_load_window_with_catalog(engine_catalog);
    }

    #[allow(dead_code)]
    pub(super) fn finish_arrival_after_load_window(&mut self) {
        self.finish_arrival_after_load_window_with_catalog(&[]);
    }

    pub(super) fn finish_arrival_after_load_window_with_catalog(
        &mut self,
        engine_catalog: &[crate::engine::EngineDef],
    ) {
        if self.cargo_transfer_active() {
            self.hold_station_movement();
            return;
        }
        self.sanitize_current_order();
        let Some(order) = self.current_order_ref().copied() else {
            return;
        };
        // La fase de transferencia ya tuvo su oportunidad. Conservar carga
        // a bordo no impide salir si no hay transferencia activa ni full-load
        // pendiente: LoadUnloadVehicle marca LoadingFinished en ese caso.
        let pass_through = order.is_pass_through();
        if order.is_depot() {
            let halt = order.depot_stops();
            let needs = self.needs_servicing;
            let native_road_entry = crate::road_movement::traffic::is_road_vehicle_kind(self.kind)
                && self.road_state == crate::road_movement::RVSB_IN_DEPOT;
            if halt || needs || native_road_entry {
                if let Some(cargo) = order.depot_refit_cargo() {
                    self.pending_depot_order_refit = Some(cargo);
                }
                // Native road entry already called VehicleServiceInDepot
                // before processing this halt order. Do not service twice.
                if !native_road_entry {
                    if engine_catalog.is_empty() {
                        self.service_at_depot();
                    } else {
                        self.service_at_depot_with_catalog(engine_catalog);
                    }
                }
            }
            if halt {
                self.running = false;
                self.progress = 255;
                return;
            }
            self.do_advance_after_arrival(true);
            return;
        }
        if let Some(order) = self.current_order_ref().copied()
            && order.should_wait_for_loading(self.cargo, self.capacity)
        {
            self.awaiting_load_window = true;
            self.hold_station_movement();
            return;
        }
        if self.schedule_timetable_wait(super::model::TimetableWaitKind::AfterArrival) {
            return;
        }
        self.do_advance_after_arrival(pass_through);
    }

    fn travel_early_wait_ticks(&self) -> u32 {
        if !self.timetable_active {
            return 0;
        }
        let travel = self
            .orders
            .get(self.current_order)
            .map_or(0, |o| o.travel_ticks());
        if travel == 0 || self.timetable_leg_start_tick == 0 {
            return 0;
        }
        let elapsed = self.sim_tick.saturating_sub(self.timetable_leg_start_tick);
        if elapsed >= u64::from(travel) {
            return 0;
        }
        u32::try_from(u64::from(travel).saturating_sub(elapsed)).unwrap_or(1)
    }
}

fn imported_train_track_bit(train_track: u8, bits: u8) -> Option<u8> {
    crate::train_movement::rail_track_index(train_track)?;
    (bits & train_track != 0).then_some(train_track)
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{
        aircraft_progress_step_for_plane_speed, imported_train_track_bit, train_breakdown_speed_cap,
    };
    use crate::{DIR_SW, Map, TileCoord, TileKind, Vehicle, VehicleKind};
    use std::collections::VecDeque;

    #[test]
    fn aircraft_progress_step_matches_plane_speed_divisor() {
        assert_eq!(aircraft_progress_step_for_plane_speed(64, 1), 64);
        assert_eq!(aircraft_progress_step_for_plane_speed(64, 2), 32);
        assert_eq!(aircraft_progress_step_for_plane_speed(64, 3), 21);
        assert_eq!(aircraft_progress_step_for_plane_speed(64, 4), 16);
        assert_eq!(aircraft_progress_step_for_plane_speed(64, 0), 64);
        assert_eq!(aircraft_progress_step_for_plane_speed(64, 9), 16);
    }

    #[test]
    fn train_breakdown_speed_cap_matches_native_table() {
        assert_eq!(train_breakdown_speed_cap(26), Some(15));
        assert_eq!(train_breakdown_speed_cap(72), Some(60));
        assert_eq!(train_breakdown_speed_cap(1), None);
    }

    #[test]
    fn lost_train_follows_its_own_curve_on_parallel_tracks() {
        let mut map = Map::new_flat(6, 6, 0);
        let center = TileCoord::new(3, 3);
        let west = TileCoord::new(2, 3);
        let south = TileCoord::new(3, 4);
        for (pos, bits) in [(center, 0x0c), (west, 1), (south, 2)] {
            map.set_kind(pos, TileKind::Rail).unwrap();
            let mut tile = map.get(pos).unwrap();
            tile.m5 = bits;
            map.set_tile(pos, tile).unwrap();
        }
        let mut train = Vehicle::new(1, VehicleKind::Train, center, south);
        train.direction = crate::DIR_SE;
        train.no_network_route_to_order = true;
        train.rail_tile_history.push_back(TileCoord::new(3, 2));
        assert_eq!(train.train_next_tile_without_path(&map), Some(west));
        train.path.push_back(west);
        crate::rail_pbs::choose_train_track_on_enter(&map, &mut train, None);
        assert_eq!(train.path, VecDeque::from([west]));
    }

    #[test]
    fn imported_train_track_bit_accepts_only_one_matching_track_bit() {
        assert_eq!(imported_train_track_bit(u8::MAX, u8::MAX), None);
        assert_eq!(imported_train_track_bit(6, u8::MAX), None);
        assert_eq!(imported_train_track_bit(5, 0x3f), None);
        for bit in [1, 2, 4, 8, 16, 32] {
            assert_eq!(imported_train_track_bit(bit, 0x3f), Some(bit));
            assert_eq!(imported_train_track_bit(bit, !bit), None);
        }
        assert_eq!(imported_train_track_bit(64, 0xff), None);
        assert_eq!(imported_train_track_bit(5, 1 << 4), None);
    }

    #[test]
    fn stopped_ship_step_advances_native_tick_counter() {
        let mut ship = Vehicle::new(
            1,
            VehicleKind::Ship,
            TileCoord::new(3, 3),
            TileCoord::new(3, 3),
        );
        ship.running = false;

        ship.step();

        assert_eq!(ship.ship_tick_counter, 1);
        assert_eq!(ship.cur_speed, 0);
    }

    #[test]
    fn train_vanilla_tunnel_jump_keeps_outgoing_direction() {
        let mut map = Map::new_flat(8, 3, 0);
        let west = TileCoord::new(0, 1);
        let west_mouth = TileCoord::new(1, 1);
        let east_mouth = TileCoord::new(5, 1);
        let east = TileCoord::new(6, 1);

        for c in [west, east] {
            map.set_kind(c, TileKind::Rail).expect("vía");
            let mut tile = map.get(c).expect("tile");
            tile.m5 = crate::RAIL_TB_X;
            map.set_tile(c, tile).expect("vía");
        }
        map.set_kind(west_mouth, TileKind::RailTunnel)
            .expect("boca oeste");
        map.set_mapt_m5(west_mouth, 0x90, 0x02)
            .expect("datos boca oeste");
        map.set_kind(east_mouth, TileKind::RailTunnel)
            .expect("boca este");
        map.set_mapt_m5(east_mouth, 0x90, 0)
            .expect("datos boca este");

        let mut train = Vehicle::new(1, VehicleKind::Train, west, east);
        train.path = VecDeque::from([west_mouth, east_mouth, east]);
        train.direction = DIR_SW;
        train.cur_speed = 200;
        train.rail_pixel = 15;

        train.advance_one_tile(Some(&map));
        assert_eq!(train.pos, west_mouth);
        assert_eq!(train.movement_direction(), DIR_SW);

        train.rail_pixel = 15;
        train.advance_one_tile(Some(&map));
        assert_eq!(train.pos, east_mouth);
        assert_eq!(train.direction, DIR_SW);
        assert_eq!(train.movement_direction(), DIR_SW);
        assert_eq!(
            train.cur_speed, 200,
            "el portal no debe penalizar como un giro"
        );
    }

    #[test]
    fn realistic_train_depot_speed_cap_follows_track_state_during_exit() {
        let mut map = Map::new_flat(8, 8, 0);
        let depot = TileCoord::new(3, 3);
        map.set_kind(depot, TileKind::RailDepot).unwrap();

        let mut inside = Vehicle::new(1, VehicleKind::Train, depot, depot);
        inside.cur_speed = 70;
        inside.subspeed = u8::MAX;
        inside.depot_leave_cleared = false;
        let capped = inside.train_do_update_speed(
            Some(&map),
            crate::engine::TrainAccelerationModel::Realistic,
            false,
            &[],
        );

        // The train still occupies the depot tile while the exit animation
        // has already cleared `TRACK_BIT_DEPOT`.
        inside.depot_leave_cleared = true;
        let leaving = inside.train_do_update_speed(
            Some(&map),
            crate::engine::TrainAccelerationModel::Realistic,
            false,
            &[],
        );

        assert!(
            leaving.cur_speed > capped.cur_speed,
            "a train leaving the footprint must not retain the depot speed cap"
        );
    }
}
