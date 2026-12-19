//! `GenerateClearTile` de `clear_cmd.cpp` para mapas nuevos.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::expect_used
)]

use crate::cargodist::parity::Randomizer;
use crate::map::tree_tile_loop::clear_ground_type;
use crate::map::{Map, TileCoord, TileKind};

use super::PreserveRect;
use super::config::{CLEAR_GROUND_DESERT, CLEAR_GROUND_ROCKY, CLEAR_GROUND_ROUGH, clear_ground_m5};
use super::population::scale_by_size;

/// Materializa suelo áspero y grupos de roca antes de pueblos, industrias y
/// árboles, como `GenerateClearTile` en `genworld.cpp`.
pub(crate) fn generate_clear_tiles(map: &mut Map, rng: &mut Randomizer, preserve: &[PreserveRect]) {
    let (map_w, map_h) = map.dimensions();
    if map_w == 0 || map_h == 0 {
        return;
    }
    let rock_groups = generate_rough_tiles(map, rng, preserve);
    generate_rock_tiles(map, rng, preserve, rock_groups);
}

/// Rebuild the input of the pinned 15.3 industry traces. Only the rough
/// phase changed its RNG consumption here. Never use this for new games.
#[cfg(test)]
pub(super) fn clear_for_industry_traces_15_3(map: &mut Map, rng: &mut Randomizer) {
    let (w, h) = map.dimensions();
    let attempts = scale_by_size((rng.next() & 0x3ff) + 0x400, w, h);
    let rocks = scale_by_size((rng.next() & 0x7f) + 0x80, w, h);
    for _ in 0..attempts {
        let tile = random_tile(rng.next(), w, h);
        if can_clear(map, tile, &[]) {
            set_ground(map, tile, CLEAR_GROUND_ROUGH);
        }
    }
    generate_rock_tiles(map, rng, &[], rocks);
}

fn generate_rock_tiles(
    map: &mut Map,
    rng: &mut Randomizer,
    preserve: &[PreserveRect],
    rock_groups: u32,
) {
    let (map_w, map_h) = map.dimensions();

    for _ in 0..rock_groups {
        let random = rng.next();
        let tile = random_tile(random, map_w, map_h);
        if !can_clear(map, tile, preserve) {
            continue;
        }
        place_rock_group(map, rng, preserve, tile, ((random >> 16) & 0x0F) + 5);
    }
}

/// The rock count is sampled before the first rough group, even if the
/// starting tile is unsuitable. Preserve the phase boundary for comparison.
fn generate_rough_tiles(map: &mut Map, rng: &mut Randomizer, preserve: &[PreserveRect]) -> u32 {
    let (w, h) = map.dimensions();
    let groups = scale_by_size((rng.next() & 0x1ff) + 0x200, w, h);
    let rocks = scale_by_size((rng.next() & 0x7f) + 0x80, w, h);
    for _ in 0..groups {
        let random = rng.next();
        let mut tile = random_tile(random, w, h);
        if !can_clear(map, tile, preserve) {
            continue;
        }
        set_ground(map, tile, CLEAR_GROUND_ROUGH);
        // Failed moves also cost an attempt. RandomRange uses the high bits.
        for _ in 0..((random >> 24) & 7) {
            let (dx, dy) = match rng.random_range(4) {
                0 => (-1, 0),
                1 => (0, 1),
                2 => (1, 0),
                _ => (0, -1),
            };
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            if can_clear(map, next, preserve) {
                tile = next;
                set_ground(map, tile, CLEAR_GROUND_ROUGH);
            }
        }
    }
    rocks
}

/// Porta el bucle interno de rocas de `GenerateClearTile`.
///
/// Un salto inválido no termina el grupo: `OpenTTD` consume otro `Random()` e
/// intenta una dirección distinta, salvo que ya se agotó el largo del grupo.
/// Terminar en el primer borde/agua desalineaba el stream sólo en mapas que
/// encontraban ese caso (RMAP-021).
fn place_rock_group(
    map: &mut Map,
    rng: &mut Randomizer,
    preserve: &[PreserveRect],
    mut tile: TileCoord,
    mut steps: u32,
) {
    'group: loop {
        set_ground(map, tile, CLEAR_GROUND_ROCKY);
        loop {
            steps = steps.saturating_sub(1);
            if steps == 0 {
                break 'group;
            }
            let direction = rng.next() & 0x03;
            let (dx, dy) = match direction {
                0 => (-1, 0),
                1 => (0, 1),
                2 => (1, 0),
                _ => (0, -1),
            };
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            if can_clear(map, next, preserve) {
                tile = next;
                break;
            }
        }
    }
}

fn random_tile(seed: u32, map_w: u32, map_h: u32) -> TileCoord {
    let count = map_w.saturating_mul(map_h).max(1);
    let index = if map_w.is_power_of_two() && map_h.is_power_of_two() {
        seed & count.saturating_sub(1)
    } else {
        seed % count
    };
    TileCoord::new(
        i32::try_from(index % map_w.max(1)).unwrap_or(0),
        i32::try_from(index / map_w.max(1)).unwrap_or(0),
    )
}

fn can_clear(map: &Map, c: TileCoord, preserve: &[PreserveRect]) -> bool {
    if preserve.iter().any(|rect| rect.contains(c.x, c.y)) {
        return false;
    }
    map.get(c).is_some_and(|tile| {
        tile.kind == TileKind::Grass && clear_ground_type(tile.m5) != CLEAR_GROUND_DESERT
    })
}

fn set_ground(map: &mut Map, c: TileCoord, ground: u8) {
    let Some(tile) = map.get(c) else {
        return;
    };
    let _ = map.set_mapt_m5(c, tile.mapt, clear_ground_m5(ground, 3));
}

#[cfg(test)]
mod tests {
    use super::{generate_clear_tiles, place_rock_group};
    use crate::cargodist::parity::Randomizer;
    use crate::map::{Map, TileCoord, TileKind};
    use crate::world_gen::{CLEAR_GROUND_ROCKY, clear_ground_m5};

    #[test]
    fn rough_phase_matches_openttd_16_by_tile_block_and_random_state() {
        let mut map = Map::new_flat(64, 64, 0);
        for n in 0..64 {
            for edge in [0, 63] {
                map.set_kind(TileCoord::new(n, edge), TileKind::Void)
                    .expect("border");
                map.set_kind(TileCoord::new(edge, n), TileKind::Void)
                    .expect("border");
            }
        }
        let oracle = include_str!("../../tests/fixtures/parity/rough_16_0.tsv");
        let mut rows = oracle.lines().skip(1);
        let numbers = |row: &str| {
            row.split('\t')
                .map(|n| n.parse::<u32>().expect("number"))
                .collect::<Vec<_>>()
        };
        let header = numbers(rows.next().expect("seed and RNG"));
        assert_eq!(rows.next(), Some("x\ty"));
        let mut expected = [false; 4096];
        for row in rows {
            let xy = numbers(row);
            expected[(xy[1] * 64 + xy[0]) as usize] = true;
        }
        let mut rng = Randomizer::new(header[0]);
        super::generate_rough_tiles(&mut map, &mut rng, &[]);
        let mut mismatches = Vec::new();
        let mut blocks = std::collections::BTreeSet::new();
        for (index, tile) in map.tiles().iter().enumerate() {
            let rough = tile.kind == TileKind::Grass
                && tile.m5 == clear_ground_m5(super::CLEAR_GROUND_ROUGH, 3);
            if rough != expected[index] {
                mismatches.push(index);
                blocks.insert((index % 64 / 4, index / 64 / 4));
            }
        }
        assert!(
            mismatches.is_empty(),
            "tiles {mismatches:?}, blocks {blocks:?}"
        );
        assert_eq!(rng.state, [header[1], header[2]]);
    }

    #[test]
    fn clear_generation_is_deterministic_and_keeps_map_kind() {
        let mut a = Map::new_flat(64, 64, 0);
        let mut b = a.clone();
        let mut rng_a = Randomizer::new(42);
        let mut rng_b = Randomizer::new(42);
        generate_clear_tiles(&mut a, &mut rng_a, &[]);
        generate_clear_tiles(&mut b, &mut rng_b, &[]);
        assert_eq!(a.tiles(), b.tiles());
        assert!(a.tiles().iter().any(|tile| tile.m5 >> 2 == 1));
        assert!(a.tiles().iter().any(|tile| tile.m5 >> 2 == 2));
        assert!(a.tiles().iter().all(|tile| tile.kind == TileKind::Grass));
    }

    #[test]
    fn rocky_group_retries_an_invalid_direction_without_ending_the_group() {
        let mut map = Map::new_flat(3, 3, 0);
        // Con seed 42, los dos primeros sorteos de dirección son oeste (0)
        // y sur (1). El oeste no es clear; el segundo sí debe ser aceptado.
        map.set_kind(TileCoord::new(0, 1), TileKind::Water)
            .expect("water boundary");
        let mut actual = Randomizer::new(42);

        place_rock_group(&mut map, &mut actual, &[], TileCoord::new(1, 1), 3);

        assert_eq!(
            map.get(TileCoord::new(1, 1)).expect("center").m5,
            clear_ground_m5(CLEAR_GROUND_ROCKY, 3)
        );
        assert_eq!(
            map.get(TileCoord::new(1, 2)).expect("south").m5,
            clear_ground_m5(CLEAR_GROUND_ROCKY, 3)
        );
        let mut expected = Randomizer::new(42);
        let _ = expected.next();
        let _ = expected.next();
        assert_eq!(actual, expected);
    }
}
