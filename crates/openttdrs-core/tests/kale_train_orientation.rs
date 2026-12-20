//! Uses the independent direction and absolute coordinates recorded by OpenTTD.
#![allow(clippy::expect_used)]
use openttdrs_core::{
    FleetIndex, GameState, TileCoord, TileKind, VehicleKind,
    apply_newgrf_stack_catalogs_default_dirs, road_movement::extrapolate_vehicle_pose_with_map,
    sav, train_consist::consist_render_poses_with_map, vehicle_sprite_direction_at_with_map,
};

#[test]
#[ignore = "requires the external save/Kale_TitleGame.sav"]
fn kale_train_orientation_and_tiles_match_vehs() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../save/Kale_TitleGame.sav");
    let bytes = std::fs::read(path).expect("Kale title game");
    let original = sav::load(&bytes).expect("native VEHS");
    let mut state = GameState::from_sav_game(sav::load(&bytes).expect("game"));
    apply_newgrf_stack_catalogs_default_dirs(&mut state);
    let mut fleet = FleetIndex::default();
    fleet.ensure_current(&state.vehicles);
    let mut heads = 0;
    let mut followers = 0;
    for head in state
        .vehicles
        .iter()
        .filter(|v| v.kind == VehicleKind::Train && v.is_consist_head())
    {
        let ids = fleet.consist(head.id);
        let slots: Vec<_> = ids
            .iter()
            .map(|id| fleet.slot(*id).expect("unit index"))
            .collect();
        let pose = extrapolate_vehicle_pose_with_map(head, 0.0, Some(&state.map));
        let poses = consist_render_poses_with_map(&state.vehicles, &slots, pose, Some(&state.map));
        assert_eq!(ids.len(), poses.len());
        for (&slot, pose) in slots.iter().zip(poses) {
            let unit = &state.vehicles[slot];
            let native = original
                .vehicles
                .iter()
                .find(|v| v.sav_id == unit.id)
                .expect("VEHS unit");
            let dir = vehicle_sprite_direction_at_with_map(unit, pose, Some(&state.map));
            assert_eq!(dir, native.direction, "head {}, unit {}", head.id, unit.id);
            let tile = TileCoord::new(native.x_pos.div_euclid(16), native.y_pos.div_euclid(16));
            assert_eq!(
                pose.physical_tile(dir),
                tile,
                "head {}, unit {}",
                head.id,
                unit.id
            );
            let (x, y) = openttdrs_core::vehicle_subtile_at_with_map(unit, pose, Some(&state.map));
            let (base, dz) = openttdrs_core::train_movement::train_surface_height(
                &state.map,
                pose.pos,
                pose.train_span_offset,
                x,
                y,
            );
            assert_eq!(
                i32::from(base) * 8 + i32::from(dz),
                native.z_pos,
                "wrong height for head {}, unit {}",
                head.id,
                unit.id
            );
            if unit.is_consist_head() {
                heads += 1;
            } else {
                followers += 1;
            }
        }
    }
    assert_eq!((heads, followers), (151, 1543));
    let mut turns = 0;
    for _ in 0..=500 {
        let slots = fleet.multi_unit_slots(2902).expect("train 138");
        let head = &state.vehicles[slots[0]];
        for alpha in [0.0, 0.75] {
            let pose = extrapolate_vehicle_pose_with_map(head, alpha, Some(&state.map));
            let poses =
                consist_render_poses_with_map(&state.vehicles, slots, pose, Some(&state.map));
            for (&slot, pose) in slots.iter().zip(poses).skip(1) {
                if !matches!((pose.pos.x, pose.pos.y), (58, 6 | 7))
                    || state.map.get_kind(pose.pos) != Some(TileKind::Rail)
                {
                    continue;
                }
                let Some((enter, exit)) = pose.train_route else {
                    continue;
                };
                if !matches!((enter, exit), (3, 5) | (5, 3)) {
                    continue;
                }
                let unit = &state.vehicles[slot];
                let dir = vehicle_sprite_direction_at_with_map(unit, pose, Some(&state.map));
                assert_eq!(
                    dir,
                    openttdrs_core::DIR_S,
                    "unit {}, tick {}",
                    unit.id,
                    state.tick.get()
                );
                turns += 1;
            }
        }
        state.step();
        fleet.ensure_current(&state.vehicles);
    }
    assert!(turns > 0, "the route must actually reach the switches");
}
