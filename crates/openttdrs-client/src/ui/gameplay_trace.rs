//! Observación de solo lectura de los gestos de los comparadores de X11.
use super::{
    OrderEditState, ToolbarState, UiToolState, toolbar::StationCargoPanelState,
    vehicle_list::VehicleListState, vehicle_window::VehicleWindowState,
};
use crate::{camera::FollowVehicle, state::SimWorld};
use bevy::prelude::*;
use openttdrs_core::{TileCoord, TileKind};

#[allow(clippy::too_many_arguments, clippy::print_stderr)]
pub(crate) fn trace_gameplay(
    sim: Res<SimWorld>,
    tool: Res<UiToolState>,
    bar: Res<ToolbarState>,
    window: Res<VehicleWindowState>,
    panel: Res<StationCargoPanelState>,
    list: Res<VehicleListState>,
    follow: Option<Res<FollowVehicle>>,
    orders: Res<OrderEditState>,
    sprites: Query<(&crate::render::VehicleSprite, &Transform, &Visibility)>,
    camera: Query<
        &Transform,
        (
            With<crate::render::PrimaryGameCamera>,
            Without<crate::render::MapPreviewCamera>,
        ),
    >,
) {
    let state = &sim.state;
    if state.map.dimensions() == (64, 64) {
        let mut mask = 0u16;
        for x in 12..24 {
            if state
                .map
                .get(TileCoord::new(x, 42))
                .is_some_and(|tile| tile.kind == TileKind::Rail && tile.m5 & 0x3f == 1)
            {
                mask |= 1 << (x - 12);
            }
        }
        let count: usize = state.vehicles.iter().map(|v| v.orders.len()).sum();
        eprintln!(
            "RAIL,{mask},{},{count},{},{}",
            state.economy.money,
            bar.active_group.is_some(),
            tool.active_tool.is_some()
        );
    }
    if let Some(id) = window.vehicle_id
        && let Some(v) = state.vehicles.iter().find(|v| v.id == id)
        && let Ok(cam) = camera.single()
    {
        let anchor = sprites
            .iter()
            .find(|(sprite, _, vis)| sprite.0 == id && **vis != Visibility::Hidden)
            .map_or(Vec3::NAN, |(_, tf, _)| tf.translation);
        eprintln!(
            "TRAIN,{id},{},{},{},{},{},{},{}",
            v.unit_number,
            v.cur_speed,
            anchor.x,
            anchor.y,
            cam.translation.x,
            cam.translation.y,
            state.tick.get()
        );
    }
    if list.open {
        let mut trains = state
            .vehicles
            .iter()
            .filter(|v| {
                v.owner == state.active_company
                    && v.kind == openttdrs_core::VehicleKind::Train
                    && v.is_consist_head()
            })
            .map(|v| (v.unit_number, v.id))
            .collect::<Vec<_>>();
        trains.sort_unstable();
        if let Some(&(number, first)) = trains.first() {
            eprintln!(
                "FLEET,{},{},{number},{first}",
                state.active_company.0,
                trains.len()
            );
        }
    }
    let station = |pos: TileCoord| {
        state
            .stations
            .iter()
            .find(|s| s.pos == pos)
            .and_then(|s| s.ottd_station_id)
    };
    let id = |opt: Option<u32>| opt.map_or(-1, i64::from);
    let edit = orders.vehicle_id();
    let committed = edit
        .and_then(|target| state.vehicles.iter().find(|v| v.id == target))
        .map_or(&[][..], |v| v.orders.as_slice());
    let last = committed.last().and_then(|o| station(o.destination()));
    eprintln!(
        "UI,{},{},{},{},{},{},{},{}",
        id(window.vehicle_id),
        id(panel.station_pos.and_then(station)),
        list.open,
        id(follow.map(|f| f.0)),
        id(edit),
        committed.len(),
        id(last),
        orders.orders().len()
    );
}
