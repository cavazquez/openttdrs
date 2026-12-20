//! Cascada de poses de unidades después del avance autoritativo de la cabeza.
//!
//! Cada follower se coloca con `CalcNextVehicleOffset` respecto a la unidad
//! precedente ([`super::pose::consist_unit_poses`]).

use crate::map::{Map, TileKind};
use crate::vehicle::{Vehicle, VehicleKind, reverse_direction};

use super::pose::{consist_unit_poses, unit_poses_with_map};
use super::topology::consist_unit_ids;

/// Persiste las poses unidad a unidad tras avanzar la cabeza.
///
/// La cabeza conserva velocidad, `progress`, path y reservas; esta fase solo
/// propaga la geometría física a las unidades siguientes vía offsets
/// `CalcNextVehicleOffset`.
pub fn propagate_consist_unit_poses(vehicles: &mut [Vehicle], head_id: u32) {
    propagate_consist_unit_poses_with_map(vehicles, head_id, None);
}

/// Como [`propagate_consist_unit_poses`], reteniendo en depósito unidades con
/// `Track::Depot` (`!depot_leave_cleared` sobre `RailDepot`).
pub fn propagate_consist_unit_poses_with_map(
    vehicles: &mut [Vehicle],
    head_id: u32,
    map: Option<&Map>,
) {
    let ids = consist_unit_ids(vehicles, head_id);
    let Some(head) = vehicles.iter().find(|v| v.id == head_id) else {
        return;
    };
    // En un SAV de entrada parcial la cabeza ya está dentro, sin una
    // coordenada de vía que sirva para reconstruir la cola. Hasta que el
    // controlador complete la entrada, respetar las posiciones de VEHS.
    if head.train_track == 1 << 7
        && !head.depot_leave_cleared
        && map.is_some_and(|m| m.get_kind(head.pos) == Some(TileKind::RailDepot))
        && !head.rail_tile_history.is_empty()
    {
        return;
    }
    let head_pos = head.pos;
    let head_dir = head.direction;
    let head_history_empty = head.rail_tile_history.is_empty();
    let running = head.running;
    // Depósito / composición recién montada: todas las unidades comparten tesela
    // y aún no hay historial de vía. No proyectar fuera del depósito.
    let stacked_on_head = ids.iter().all(|&id| {
        vehicles
            .iter()
            .find(|v| v.id == id)
            .is_some_and(|v| v.pos == head_pos)
    });
    if head_history_empty && stacked_on_head {
        for id in ids.into_iter().skip(1) {
            if let Some(unit) = vehicles.iter_mut().find(|v| v.id == id) {
                unit.direction = head_dir;
                unit.curve_prev_direction = head_dir;
                unit.running = running;
                unit.path.clear();
                unit.orders.clear();
                unit.current_order = 0;
            }
        }
        return;
    }

    let poses = if map.is_some() && !head.train_driving_backwards() {
        let slots: Vec<_> = ids
            .iter()
            .filter_map(|id| vehicles.iter().position(|v| v.id == *id))
            .collect();
        unit_poses_with_map(vehicles, &slots, map)
    } else {
        consist_unit_poses(vehicles, head_id)
    };
    for (index, id) in ids.into_iter().enumerate().skip(1) {
        let Some(pose) = poses.get(index).copied() else {
            continue;
        };
        if let Some(unit) = vehicles.iter_mut().find(|v| v.id == id) {
            let hold_in_depot = !unit.depot_leave_cleared
                && map.is_some_and(|m| m.get_kind(unit.pos) == Some(TileKind::RailDepot));
            if hold_in_depot {
                unit.direction = head_dir;
                unit.curve_prev_direction = head_dir;
                unit.running = running;
                unit.path.clear();
                unit.orders.clear();
                unit.current_order = 0;
                continue;
            }
            unit.pos = pose.tile;
            unit.rail_pixel = pose.rail_pixel;
            unit.train_span_offset = pose.span_offset;
            unit.direction = pose.direction;
            unit.curve_prev_direction = pose.curve_prev_direction;
            unit.running = running;
            unit.path.clear();
            unit.orders.clear();
            unit.current_order = 0;
        }
    }
}

/// Variante indexada para el loop de movimiento, que reutiliza el `FleetIndex`
/// construido al inicio del tick.
pub fn propagate_consist_unit_poses_with_map_indexed(
    vehicles: &mut [Vehicle],
    fleet: &crate::fleet_index::FleetIndex,
    head_id: u32,
    map: Option<&Map>,
) {
    let slots: Vec<usize> = fleet
        .consist(head_id)
        .iter()
        .filter_map(|&id| fleet.slot(id))
        .collect();
    let Some(&head_slot) = slots.first() else {
        return;
    };
    let Some(head) = vehicles.get(head_slot) else {
        return;
    };
    // En un SAV de entrada parcial la cabeza ya está dentro, sin una
    // coordenada de vía que sirva para reconstruir la cola. Hasta que el
    // controlador complete la entrada, respetar las posiciones de VEHS.
    if head.train_track == 1 << 7
        && !head.depot_leave_cleared
        && map.is_some_and(|m| m.get_kind(head.pos) == Some(TileKind::RailDepot))
        && !head.rail_tile_history.is_empty()
    {
        return;
    }
    let head_pos = head.pos;
    let head_dir = head.direction;
    let head_history_empty = head.rail_tile_history.is_empty();
    let running = head.running;
    let stacked_on_head = slots
        .iter()
        .all(|&slot| vehicles.get(slot).is_some_and(|v| v.pos == head_pos));
    if head_history_empty && stacked_on_head {
        for &slot in slots.iter().skip(1) {
            let unit = &mut vehicles[slot];
            unit.direction = head_dir;
            unit.curve_prev_direction = head_dir;
            unit.running = running;
            unit.path.clear();
            unit.orders.clear();
            unit.current_order = 0;
        }
        return;
    }

    let poses = unit_poses_with_map(vehicles, &slots, map);
    for (index, &slot) in slots.iter().enumerate().skip(1) {
        let Some(pose) = poses.get(index).copied() else {
            continue;
        };
        let unit = &mut vehicles[slot];
        let hold_in_depot = !unit.depot_leave_cleared
            && map.is_some_and(|m| m.get_kind(unit.pos) == Some(TileKind::RailDepot));
        if hold_in_depot {
            unit.direction = head_dir;
            unit.curve_prev_direction = head_dir;
            unit.running = running;
            unit.path.clear();
            unit.orders.clear();
            unit.current_order = 0;
            continue;
        }
        unit.pos = pose.tile;
        unit.rail_pixel = pose.rail_pixel;
        unit.train_span_offset = pose.span_offset;
        unit.direction = pose.direction;
        unit.curve_prev_direction = pose.curve_prev_direction;
        unit.running = running;
        unit.path.clear();
        unit.orders.clear();
        unit.current_order = 0;
    }
}

/// La cabeza lógica conserva órdenes y reservas. Sólo si el extremo trasero
/// puede conducir se invierte el sentido de marcha sin girar las unidades.
fn select_driving_end(
    vehicles: &mut [Vehicle],
    slots: &[usize],
    catalog: &[crate::engine::EngineDef],
) {
    let [head, .., tail] = slots else { return };
    let can_lead = |unit: &Vehicle| {
        unit.engine_id
            .and_then(|id| {
                catalog
                    .iter()
                    .find(|engine| engine.id == id)
                    .or_else(|| crate::engine::engine_by_id(id))
            })
            .is_some_and(|engine| engine.is_train_engine() || engine.extra_flags & (1 << 4) != 0)
    };
    if vehicles[*head].train_driving_backwards()
        || vehicles[*tail].other_multiheaded_part.is_some()
        || can_lead(&vehicles[*tail])
        || (vehicles[*tail].newgrf_articulated
            && slots
                .iter()
                .rev()
                .map(|&slot| &vehicles[slot])
                .find(|unit| !unit.newgrf_articulated)
                .is_some_and(can_lead))
    {
        vehicles[*head].vehicle_flags ^= Vehicle::DRIVING_BACKWARDS;
    }
}

/// Conversión reversible entre poses de dibujo (ID físico) y de simulación
/// (orden de marcha). No se intercambian IDs, carga, motores ni órdenes.
fn reverse_poses(vehicles: &mut [Vehicle], slots: &[usize]) {
    let read_pose = |unit: &Vehicle| {
        (
            unit.pos,
            unit.rail_pixel,
            unit.direction,
            unit.curve_prev_direction,
            unit.train_span_offset,
            unit.train_track,
            unit.z_pos,
        )
    };
    for (&a, &b) in slots
        .iter()
        .zip(slots.iter().rev())
        .take(slots.len().div_ceil(2))
    {
        let front = read_pose(&vehicles[a]);
        let rear = read_pose(&vehicles[b]);
        for (slot, (pos, pixel, enter, exit, offset, track, z)) in [(a, rear), (b, front)] {
            let unit = &mut vehicles[slot];
            unit.pos = pos;
            unit.train_span_offset = offset;
            unit.train_track = track;
            unit.z_pos = z;
            unit.direction = reverse_direction(exit);
            unit.curve_prev_direction = reverse_direction(enter);
            unit.rail_pixel = 15_u8.saturating_sub(pixel);
        }
    }
}

pub(crate) fn orient_backing_trains(
    vehicles: &mut [Vehicle],
    fleet: &crate::fleet_index::FleetIndex,
) {
    for i in 0..vehicles.len() {
        let head = &vehicles[i];
        if head.train_driving_backwards() && head.is_consist_head() && head.next_unit.is_some() {
            let slots: Vec<_> = fleet
                .consist(head.id)
                .iter()
                .filter_map(|&id| fleet.slot(id))
                .collect();
            reverse_poses(vehicles, &slots);
        }
    }
}

pub(crate) fn reverse_by_command(
    vehicles: &mut [Vehicle],
    head: usize,
    catalog: &[crate::engine::EngineDef],
) {
    let slots: Vec<_> = consist_unit_ids(vehicles, vehicles[head].id)
        .into_iter()
        .filter_map(|id| vehicles.iter().position(|unit| unit.id == id))
        .collect();
    if slots.len() < 2 {
        vehicles[head].reverse_heading();
        return;
    }
    let was_backing = vehicles[head].train_driving_backwards();
    select_driving_end(vehicles, &slots, catalog);
    if was_backing == vehicles[head].train_driving_backwards() {
        reverse_poses(vehicles, &slots);
    }
    vehicles[head].rail_tile_history.clear();
    vehicles[head].train_flags ^= 1 << 7;
}

/// Invierte en reposo el sentido de marcha de la formación.
pub fn reverse_consist_at_stop(vehicles: &mut [Vehicle], head_id: u32, _map: &Map) -> bool {
    let ids = consist_unit_ids(vehicles, head_id);
    let Some(head_index) = vehicles.iter().position(|v| v.id == head_id) else {
        return false;
    };
    let slots: Vec<usize> = ids
        .iter()
        .filter_map(|&id| vehicles.iter().position(|v| v.id == id))
        .collect();
    if vehicles[head_index].train_driving_backwards() {
        reverse_poses(vehicles, &slots);
    }
    let reversed = reverse_consist_at_stop_slots(vehicles, head_index, &slots, &[]);
    if vehicles[head_index].train_driving_backwards() {
        reverse_poses(vehicles, &slots);
    }
    reversed
}

/// Variante de [`reverse_consist_at_stop`] para el loop de simulación: usa la
/// topología ya indexada del tick en vez de reconstruirla por cada tren.
pub fn reverse_consist_at_stop_indexed(
    vehicles: &mut [Vehicle],
    fleet: &crate::fleet_index::FleetIndex,
    head_id: u32,
    _map: &Map,
    catalog: &[crate::engine::EngineDef],
) -> bool {
    let Some(head_index) = fleet.slot(head_id) else {
        return false;
    };
    // A single engine has no entry in the multi-unit table.
    let slots = fleet.multi_unit_slots(head_id).unwrap_or_else(|| {
        if fleet.consist(head_id).is_empty() {
            &[]
        } else {
            std::slice::from_ref(&head_index)
        }
    });
    reverse_consist_at_stop_slots(vehicles, head_index, slots, catalog)
}

/// Al detectar un extremo, el handler ya invirtió la cabeza aislada.
/// Reponer su pose de entrada antes de invertir toda la cadena a la vez.
pub(crate) fn finish_line_end_reverse_indexed(
    vehicles: &mut [Vehicle],
    fleet: &crate::fleet_index::FleetIndex,
    head_id: u32,
    catalog: &[crate::engine::EngineDef],
    old_pixel: u8,
) {
    let slots: Vec<_> = fleet
        .consist(head_id)
        .iter()
        .filter_map(|&id| fleet.slot(id))
        .collect();
    let Some(&head) = slots.first() else { return };
    vehicles[head].direction = reverse_direction(vehicles[head].direction);
    vehicles[head].rail_pixel = old_pixel;
    select_driving_end(vehicles, &slots, catalog);
    reverse_poses(vehicles, &slots);
}

fn reverse_consist_at_stop_slots(
    vehicles: &mut [Vehicle],
    head_index: usize,
    slots: &[usize],
    catalog: &[crate::engine::EngineDef],
) -> bool {
    let head = &vehicles[head_index];
    if head.kind != VehicleKind::Train || !head.is_consist_head() || head.cur_speed != 0 {
        return false;
    }
    if head.movement_target().is_none() {
        return false;
    }
    let outbound = head.movement_direction();
    if outbound != reverse_direction(head.direction) {
        return false;
    }
    let original_path = head.path.clone();

    select_driving_end(vehicles, slots, catalog);
    reverse_poses(vehicles, slots);
    for &slot in slots {
        let unit = &mut vehicles[slot];
        // `ReverseTrainSwapVeh` no resetea `progress`: la unidad conserva la
        // distancia sobrante del handler que acaba de invertirla. En
        // particular, una llegada a estación puede terminar con progress=15
        // y la reversa del siguiente tick debe conservarlo.
        unit.depart_turn = 0;
        unit.cur_speed = 0;
        unit.subspeed = 0;
        unit.path.clear();
        unit.rail_tile_history.clear();
        unit.reserved_steps.clear();
    }

    let head = &mut vehicles[head_index];
    head.direction = outbound;
    head.curve_prev_direction = outbound;
    // Un tren unitario (o una formación muy corta dentro de la misma tesela)
    // puede seguir usando el path original. Tras intercambiar extremos en un
    // consist largo, el primer paso ya no es adyacente y se recalculará en el
    // tick siguiente.
    if original_path
        .front()
        .is_some_and(|next| head.pos.x.abs_diff(next.x) + head.pos.y.abs_diff(next.y) == 1)
    {
        head.path = original_path;
    }
    head.wait_counter = 0;
    head.pbs_stuck = false;
    head.no_network_route_to_order = false;
    true
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;
    use crate::map::TileCoord;
    use crate::vehicle::{DIR_NE, DIR_SW};

    fn train_unit(id: u32, x: i32, rail_pixel: u8) -> Vehicle {
        let pos = TileCoord::new(x, 2);
        let mut unit = Vehicle::new(id, VehicleKind::Train, pos, pos);
        unit.direction = DIR_SW;
        unit.curve_prev_direction = DIR_SW;
        unit.rail_pixel = rail_pixel;
        unit
    }

    #[test]
    fn reversal_waits_for_stop_and_flips_the_whole_consist_atomically() {
        let map = Map::new_flat(12, 5, 0);
        let mut head = train_unit(1, 6, 3);
        head.next_unit = Some(2);
        head.path = VecDeque::from([TileCoord::new(5, 2)]);
        head.cur_speed = 1;
        let mut middle = train_unit(2, 7, 7);
        middle.prev_unit = Some(1);
        middle.next_unit = Some(3);
        let mut tail = train_unit(3, 8, 12);
        tail.engine_id = Some(crate::engine::ENGINE_WAGON_GOODS);
        tail.prev_unit = Some(2);
        let mut vehicles = vec![head, middle, tail];

        assert!(!reverse_consist_at_stop(&mut vehicles, 1, &map));
        assert_eq!(vehicles[0].pos, TileCoord::new(6, 2));

        vehicles[0].cur_speed = 0;
        assert!(reverse_consist_at_stop(&mut vehicles, 1, &map));
        assert_eq!(vehicles[0].pos, TileCoord::new(8, 2));
        assert_eq!(vehicles[1].pos, TileCoord::new(7, 2));
        assert_eq!(vehicles[2].pos, TileCoord::new(6, 2));
        assert_eq!(vehicles[0].rail_pixel, 3);
        assert_eq!(vehicles[1].rail_pixel, 8);
        assert_eq!(vehicles[2].rail_pixel, 12);
        assert!(vehicles.iter().all(|unit| unit.direction == DIR_NE));
        assert!(vehicles.iter().all(|unit| unit.cur_speed == 0));
        assert!(vehicles.iter().all(|unit| unit.path.is_empty()));
    }

    #[test]
    fn reversal_detects_vanilla_tunnel_outbound_direction() {
        let map = Map::new_flat(8, 3, 0);
        let west_mouth = TileCoord::new(1, 1);
        let east_mouth = TileCoord::new(5, 1);
        let east = TileCoord::new(6, 1);
        let mut head = train_unit(4, west_mouth.x, 0);
        head.pos = west_mouth;
        head.direction = DIR_NE;
        head.curve_prev_direction = DIR_NE;
        head.path = VecDeque::from([east_mouth, east]);
        let mut vehicles = vec![head];

        assert!(reverse_consist_at_stop(&mut vehicles, 4, &map));
        assert_eq!(vehicles[0].direction, DIR_SW);
        assert!(vehicles[0].path.is_empty());
    }
}
