//! Tablas y constantes ferroviarias portadas de `OpenTTD` (golden en
//! `tests/golden_rail.rs` contra `tests/fixtures/parity/train_movement_golden.json`).

use crate::map::rail_bits_touching_side;

/// Parámetros de frenado en curva y cambio de altura (`train_cmd.cpp:3147`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccelSlowdownParams {
    /// Penalización en giro corto (`cur_speed -= cur_speed >> 8` con 64).
    pub small_turn: u8,
    /// Penalización en giro largo (128 → −50 %).
    pub large_turn: u8,
    /// Fracción al subir (`cur_speed -= cur_speed * z_up >> 8`).
    pub z_up: u8,
    /// Bonificación al bajar (suma directa en unidades de velocidad).
    pub z_down: u8,
}

/// `_accel_slowdown[]`: normal, monorail, maglev (`train_cmd.cpp:3147-3152`).
pub const ACCEL_SLOWDOWN: [AccelSlowdownParams; 3] = [
    AccelSlowdownParams {
        small_turn: 64,
        large_turn: 128,
        z_up: 64,
        z_down: 2,
    },
    AccelSlowdownParams {
        small_turn: 64,
        large_turn: 128,
        z_up: 64,
        z_down: 2,
    },
    AccelSlowdownParams {
        small_turn: 0,
        large_turn: 128,
        z_up: 64,
        z_down: 2,
    },
];

/// `AffectSpeedByZChange` (`train_cmd.cpp:3140-3152`, `AM_ORIGINAL`).
///
/// `z_diff` = Z nueva − Z vieja. Subida: `−cur·z_up>>8`. Bajada: `+z_down` solo
/// si no supera `max_speed`.
#[must_use]
pub fn affect_speed_by_z_change(
    cur_speed: u16,
    z_diff: i16,
    railtype_idx: usize,
    max_speed: u16,
) -> u16 {
    if z_diff == 0 {
        return cur_speed;
    }
    let asp = &ACCEL_SLOWDOWN[railtype_idx.min(ACCEL_SLOWDOWN.len() - 1)];
    if z_diff > 0 {
        let penalty = (u32::from(cur_speed) * u32::from(asp.z_up)) >> 8;
        cur_speed.saturating_sub(u16::try_from(penalty).unwrap_or(u16::MAX))
    } else {
        let spd = cur_speed.saturating_add(u16::from(asp.z_down));
        if spd <= max_speed { spd } else { cur_speed }
    }
}

/// `_vehicle_initial_x_fract` por `DiagDirection` NE, SE, SW, NW.
pub const VEHICLE_INITIAL_X_FRACT: [u8; 4] = [10, 8, 4, 8];
/// `_vehicle_initial_y_fract` por `DiagDirection` NE, SE, SW, NW.
pub const VEHICLE_INITIAL_Y_FRACT: [u8; 4] = [8, 4, 8, 10];

/// `_fractcoords_enter` NE, SE, SW, NW (`rail_cmd.cpp:2975`).
pub const FRACTCOORDS_ENTER: [(u8, u8); 4] = [(10, 8), (8, 4), (4, 8), (8, 10)];
/// `_fractcoords_behind` NE, SE, SW, NW (`rail_cmd.cpp:2967`).
pub const FRACTCOORDS_BEHIND: [(u8, u8); 4] = [(15, 8), (8, 0), (0, 8), (8, 15)];
/// `_deltacoord_leaveoffset` NE, SE, SW, NW (`rail_cmd.cpp:2986`).
pub const DELTACOORD_LEAVE_OFFSET: [(i8, i8); 4] = [(-1, 0), (0, 1), (1, 0), (0, -1)];

/// Distancia centro-a-centro entre dos unidades consecutivas del consist.
///
/// Port de `Train::CalcNextVehicleOffset`: conserva el redondeo asimétrico
/// durante conducción inversa para longitudes impares.
#[must_use]
#[allow(clippy::manual_midpoint)] // fórmula exacta de OpenTTD con redondeo direccional
pub const fn calc_next_vehicle_offset(
    self_length: u8,
    next_length: u8,
    driving_backwards: bool,
) -> u16 {
    let rounding = if driving_backwards { 1 } else { 0 };
    ((self_length as u16 + rounding) / 2) + ((next_length as u16 + 1 - rounding) / 2)
}

/// Avanza un píxel ferroviario dentro de una tesela según la dirección.
///
/// La entrada/snap de tesela sigue siendo responsabilidad del controlador de
/// vía, que conoce el `track` elegido por la cabeza.
#[must_use]
pub const fn advance_train_pixel(rail_pixel: u8) -> (u8, bool) {
    let next = rail_pixel.saturating_add(1);
    if next >= 16 { (0, true) } else { (next, false) }
}

/// Cantidad de posiciones de `x_pos/y_pos` que recorre un tren dentro de una
/// tesela antes de cruzar su borde.
///
/// Las direcciones diagonales (`DIR_NE/SE/SW/NW`) avanzan sobre un solo eje y
/// consumen 16 posiciones. Las direcciones cardinales que produce
/// `_initial_tile_subcoord` avanzan sobre ambos ejes a la vez y salen después
/// de 8 posiciones; `RailPixelFromPos` también comprime ese segundo caso a
/// `0..=7`.
#[must_use]
pub const fn rail_pixels_per_tile(direction: u8) -> u8 {
    if direction & 1 == 0 { 8 } else { 16 }
}

/// `_tunnel_visibility_frame` NE, SE, SW, NW (`tunnelbridge_cmd.cpp:1956`).
pub const TUNNEL_VISIBILITY_FRAME: [u8; 4] = [12, 8, 8, 12];

/// Índice 0..3 en tablas diagonales `OpenTTD` (NE, SE, SW, NW).
#[must_use]
pub const fn diag_dir_index(diag: u8) -> usize {
    match diag {
        crate::DIR_NE => 0,
        crate::DIR_SE => 1,
        crate::DIR_SW => 2,
        _ => 3,
    }
}

/// Índice 0..3 preservando el tipo pequeño para máscaras de lados rail.
#[must_use]
pub const fn diag_dir_side(diag: u8) -> u8 {
    match diag {
        crate::DIR_NE => 0,
        crate::DIR_SE => 1,
        crate::DIR_SW => 2,
        _ => 3, // NW u otras → fila NW de la tabla
    }
}

/// `true` si el tren aún estaría oculto al entrar al túnel (frames de visibilidad
/// del original; el cliente aplica `Visibility::Hidden` vía `vehicle_hidden_in_tunnel`).
#[must_use]
pub const fn tunnel_hides_train_at_progress(enter_diag: u8, progress: u8) -> bool {
    progress < TUNNEL_VISIBILITY_FRAME[diag_dir_index(enter_diag)]
}

/// Índice de pieza en [`VEHICLE_SUBCOORD`] para un único track bit (`X`..`RIGHT`).
#[must_use]
pub const fn rail_track_index(track_bit: u8) -> Option<usize> {
    match track_bit {
        0x01 => Some(0),
        0x02 => Some(1),
        0x04 => Some(2),
        0x08 => Some(3),
        0x10 => Some(4),
        0x20 => Some(5),
        _ => None,
    }
}

/// Sub-tesela de entrada según `_vehicle_subcoord` (solo piezas válidas).
#[must_use]
pub fn openttd_subcoord_at_entry(enter_diag: u8, track_bits: u8) -> Option<(f32, f32)> {
    let bit = if track_bits.is_power_of_two() {
        track_bits
    } else if track_bits & 0x01 != 0 {
        0x01
    } else if track_bits & 0x02 != 0 {
        0x02
    } else {
        return None;
    };
    let ti = rail_track_index(bit)?;
    let sub = VEHICLE_SUBCOORD[diag_dir_index(enter_diag)][ti]?;
    Some((f32::from(sub.x), f32::from(sub.y)))
}

/// Track bits que son piezas diagonales puras (no `X`/`Y`); el render usa centro
/// de vía en lugar de la tabla por pieza.
#[must_use]
pub const fn is_diagonal_rail_piece(bits: u8) -> bool {
    bits != 0 && bits.trailing_zeros() >= 2 && bits.is_power_of_two()
}

/// Multiplicadores de `Train::UpdateSpeed` con `AM_ORIGINAL` (`train_cmd.cpp:3085`).
pub const TRAIN_UPDATE_SPEED_ACCEL_MUL: i32 = 2;
pub const TRAIN_UPDATE_SPEED_BRAKE_MUL: i32 = 4;

/// Diferencia angular entre dos direcciones (`DirDifference`, `direction_func.h:68`).
#[must_use]
pub const fn dir_difference(d0: u8, d1: u8) -> u8 {
    d0.wrapping_sub(d1) % 8
}

/// Giro de 45° (`DirDiff::Right45` / `DirDiff::Left45`).
#[must_use]
pub const fn is_45_degree_turn(d0: u8, d1: u8) -> bool {
    matches!(dir_difference(d0, d1), 1 | 7)
}

/// Sub-tesela y dirección al entrar a una tesela (`vehicle.cpp:3359`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VehicleSubcoord {
    pub x: u8,
    pub y: u8,
    pub dir: u8,
}

/// `_vehicle_subcoord[enterdir][track]` — `None` = combinación inválida (`{}`).
/// Tracks: X, Y, UPPER, LOWER, LEFT, RIGHT.
pub const VEHICLE_SUBCOORD: [[Option<VehicleSubcoord>; 6]; 4] = [
    // NE
    [
        Some(VehicleSubcoord {
            x: 15,
            y: 8,
            dir: crate::DIR_NE,
        }),
        None,
        None,
        Some(VehicleSubcoord {
            x: 15,
            y: 8,
            dir: crate::DIR_E,
        }),
        Some(VehicleSubcoord {
            x: 15,
            y: 7,
            dir: crate::DIR_N,
        }),
        None,
    ],
    // SE
    [
        None,
        Some(VehicleSubcoord {
            x: 8,
            y: 0,
            dir: crate::DIR_SE,
        }),
        Some(VehicleSubcoord {
            x: 7,
            y: 0,
            dir: crate::DIR_E,
        }),
        None,
        Some(VehicleSubcoord {
            x: 8,
            y: 0,
            dir: crate::DIR_S,
        }),
        None,
    ],
    // SW
    [
        Some(VehicleSubcoord {
            x: 0,
            y: 8,
            dir: crate::DIR_SW,
        }),
        None,
        Some(VehicleSubcoord {
            x: 0,
            y: 7,
            dir: crate::DIR_W,
        }),
        None,
        None,
        Some(VehicleSubcoord {
            x: 0,
            y: 8,
            dir: crate::DIR_S,
        }),
    ],
    // NW
    [
        None,
        Some(VehicleSubcoord {
            x: 8,
            y: 15,
            dir: crate::DIR_NW,
        }),
        None,
        Some(VehicleSubcoord {
            x: 8,
            y: 15,
            dir: crate::DIR_W,
        }),
        None,
        Some(VehicleSubcoord {
            x: 7,
            y: 15,
            dir: crate::DIR_N,
        }),
    ],
];

/// Trackbit usado al entrar en la tesela en dirección `enter_diag` (NE/SE/SW/NW).
#[must_use]
pub fn track_bit_for_movement(enter_diag: u8, track_bits: u8) -> Option<u8> {
    // `enter_diag` es la dirección 0..7 del vehículo al cruzar hacia esta
    // tesela. Su índice diagonal coincide con el lado por el que quedó detrás
    // la tesela anterior (NE/SE/SW/NW).
    track_bit_touching_side(diag_dir_side(enter_diag), track_bits)
}

/// Elige una pieza que toca un lado ferroviario 0..3.
///
/// A diferencia de [`track_bit_for_movement`], este helper recibe directamente
/// un `DiagDirection` de la topología rail y evita mezclarlo con `Direction`
/// 0..7 del vehículo.
#[must_use]
pub fn track_bit_touching_side(side: u8, track_bits: u8) -> Option<u8> {
    let tb = track_bits & 0x3F;
    if tb == 0 {
        return None;
    }
    let mask = rail_bits_touching_side(side);
    let bits = tb & mask;
    let pick = if bits.is_power_of_two() {
        bits
    } else if bits != 0 {
        // Fallback determinista. En empalmes el controlador/render debe pasar
        // el track exacto de la ruta; aquí solo resolvemos casos ambiguos legacy.
        const ORDER: [u8; 6] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20];
        ORDER.into_iter().find(|b| bits & b != 0)?
    } else if tb.is_power_of_two() {
        tb
    } else {
        return None;
    };
    Some(pick)
}

/// Par de lados que conecta un único `TrackBit`.
#[must_use]
pub const fn rail_track_sides(track_bit: u8) -> Option<(u8, u8)> {
    match track_bit {
        0x01 => Some((0, 2)), // X: NE ↔ SW
        0x02 => Some((1, 3)), // Y: SE ↔ NW
        0x04 => Some((0, 3)), // UPPER
        0x08 => Some((1, 2)), // LOWER
        0x10 => Some((2, 3)), // LEFT
        0x20 => Some((0, 1)), // RIGHT
        _ => None,
    }
}

/// Sub-tesela continua sobre un track concreto.
///
/// La entrada coincide con `_initial_tile_subcoord` nativa. El progreso de
/// movimiento representa `(rail_pixel + remanente) / 16 * 255`, incluso en
/// piezas cortas: cada incremento físico desplaza un píxel por eje activo.
/// `255` conserva el sentinel de extremo usado por consultas legacy.
#[must_use]
pub fn train_subtile_on_track(enter_diag: u8, track_bit: u8, progress: f32) -> Option<(f32, f32)> {
    let track = rail_track_index(track_bit)?;
    let sub = VEHICLE_SUBCOORD[diag_dir_index(enter_diag)][track]?;
    let (dx, dy) = match sub.dir {
        crate::DIR_N => (-1_i16, -1_i16),
        crate::DIR_NE => (-1, 0),
        crate::DIR_E => (-1, 1),
        crate::DIR_SE => (0, 1),
        crate::DIR_S => (1, 1),
        crate::DIR_SW => (1, 0),
        crate::DIR_W => (1, -1),
        crate::DIR_NW => (0, -1),
        _ => return None,
    };
    let distance_to_edge = |start: u8, delta: i16| -> u8 {
        match delta {
            -1 => start,
            1 => 15_u8.saturating_sub(start),
            _ => u8::MAX,
        }
    };
    let steps = distance_to_edge(sub.x, dx).min(distance_to_edge(sub.y, dy));
    if steps == u8::MAX {
        return None;
    }
    let pixels = if progress >= 255.0 {
        f32::from(steps)
    } else {
        (progress / 255.0).max(0.0) * 16.0
    };
    Some((
        f32::from(sub.x) + f32::from(dx) * pixels,
        f32::from(sub.y) + f32::from(dy) * pixels,
    ))
}

/// Sub-tesela continua eligiendo una pieza desde el lado de entrada.
#[must_use]
pub fn train_subtile_on_rail(enter_diag: u8, track_bits: u8, progress: f32) -> Option<(f32, f32)> {
    let bit = track_bit_for_movement(enter_diag, track_bits)?;
    train_subtile_on_track(enter_diag, bit, progress)
}

/// Dirección de sprite sobre un track concreto (`_vehicle_subcoord.dir`).
#[must_use]
pub fn train_render_dir_on_track(enter_diag: u8, track_bit: u8, _progress: f32) -> Option<u8> {
    let track = rail_track_index(track_bit)?;
    VEHICLE_SUBCOORD[diag_dir_index(enter_diag)][track].map(|sub| sub.dir)
}

/// Valida los dos extremos de un enlace largo antes de recorrerlo.
pub(crate) fn rail_span_end(map: &crate::Map, from: crate::TileCoord) -> Option<crate::TileCoord> {
    match map.get_kind(from)? {
        crate::TileKind::RailBridge => crate::rail_bridge_other_end(map, from),
        crate::TileKind::RailTunnel => {
            crate::pathfinder::tunnel_other_end(map, from, crate::TileKind::RailTunnel)
        }
        _ => None,
    }
}

/// Altura efectiva bajo un tren en niveles y píxeles adicionales.
/// La vía puede estar nivelada sobre la pendiente natural. En un puente
/// se consulta la rampa lógica incluso al pasar por encima de otra vía.
#[must_use]
pub fn train_surface_height(
    map: &crate::Map,
    pos: crate::TileCoord,
    span_offset: u16,
    x: f32,
    y: f32,
) -> (u8, u8) {
    use crate::TileKind;
    use crate::map::{
        SLOPE_NE, SLOPE_NW, SLOPE_SE, SLOPE_STEEP, SLOPE_SW, bridge_surface_slope_and_z,
        partial_pixel_z, rail_surface_slope_and_z, tile_slope_and_z,
    };

    let (tileh, base) = tile_slope_and_z(map, pos).unwrap_or_default();
    let Some(tile) = map.get(pos) else {
        return (base, 0);
    };
    match tile.kind {
        TileKind::Rail => {
            let (surface, dz) = rail_surface_slope_and_z(tileh, tile.m5 & 0x3f);
            (base.saturating_add(dz), partial_pixel_z(x, y, surface))
        }
        TileKind::Station | TileKind::RailDepot => {
            let rise = u8::from(tileh != 0) + u8::from(tileh & SLOPE_STEEP != 0);
            (base.saturating_add(rise), 0)
        }
        TileKind::RailTunnel => (base, 0),
        TileKind::RailBridge => {
            let (slope, foundation) = bridge_surface_slope_and_z(tileh, tile.m5 & 1 == 0);
            let ramp_z = base.saturating_add(foundation);
            if span_offset > 0 || slope != 0 {
                return (ramp_z.saturating_add(1), 0);
            }
            let incline = [SLOPE_NE, SLOPE_SE, SLOPE_SW, SLOPE_NW][usize::from(tile.m5 & 3)];
            (ramp_z, partial_pixel_z(x, y, incline))
        }
        _ => (base, partial_pixel_z(x, y, tileh)),
    }
}

/// Distancia entre bocas y rumbo físico en un puente o túnel.
pub(crate) fn rail_span_step(
    map: &crate::Map,
    from: crate::TileCoord,
    to: crate::TileCoord,
) -> Option<(u16, u8)> {
    let length = from.x.abs_diff(to.x).saturating_add(from.y.abs_diff(to.y));
    if length <= 1 || rail_span_end(map, from) != Some(to) {
        return None;
    }
    Some((u16::try_from(length).ok()?, (map.get(from)?.m5 & 3) * 2 + 1))
}

/// El SAV guarda el rumbo físico de la unidad, no la diagonal de entrada.
/// En las piezas cortas hay que invertir la tabla para recuperar esa diagonal.
pub(crate) fn entry_for_train_heading(track: u8, heading: u8) -> Option<u8> {
    [crate::DIR_NE, crate::DIR_SE, crate::DIR_SW, crate::DIR_NW]
        .into_iter()
        .find(|&entry| train_render_dir_on_track(entry, track, 0.0) == Some(heading))
}

/// Dirección de sprite en la pieza elegida desde el lado de entrada.
#[must_use]
pub fn train_render_dir_on_rail(enter_diag: u8, track_bits: u8, progress: f32) -> Option<u8> {
    let bit = track_bit_for_movement(enter_diag, track_bits)?;
    train_render_dir_on_track(enter_diag, bit, progress)
}

/// Dirección diagonal de salida/entrada según la orientación del depósito (`m5 & 3`).
#[must_use]
pub const fn train_depot_facing(mouth: u8) -> u8 {
    match mouth & 0x03 {
        0 => crate::DIR_NE,
        1 => crate::DIR_SE,
        2 => crate::DIR_SW,
        _ => crate::DIR_NW,
    }
}

/// Sub-tesela dentro del depósito: de `_fractcoords_behind` a `_fractcoords_enter`.
#[must_use]
pub fn train_depot_subtile(mouth: u8, progress: f32) -> (f32, f32) {
    let idx = diag_dir_index(train_depot_facing(mouth));
    let (bx, by) = FRACTCOORDS_BEHIND[idx];
    let (ex, ey) = FRACTCOORDS_ENTER[idx];
    let t = (progress / 255.0).clamp(0.0, 1.0);
    (
        f32::from(bx) + (f32::from(ex) - f32::from(bx)) * t,
        f32::from(by) + (f32::from(ey) - f32::from(by)) * t,
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::{DIR_NE, DIR_SE};

    #[test]
    fn train_rides_the_raised_coastal_track_and_level_platform() {
        use crate::{Map, RAIL_TB_LOWER, TileCoord, TileKind};
        let pos = TileCoord::new(2, 2);
        let mut map = Map::new_flat(8, 8, 0);
        map.set_kind(pos, TileKind::Rail).unwrap();
        map.set_mapt_m5(pos, 0x10, RAIL_TB_LOWER).unwrap();
        map.set_height(TileCoord::new(3, 3), 1).unwrap();
        let z = |map: &Map, x, y| {
            let (base, dz) = train_surface_height(map, pos, 0, x, y);
            base * 8 + dz
        };
        // Kale (182,28), unidad 1697. El suelo a media ladera está a 4 px.
        assert_eq!(z(&map, 13.0, 10.0), 8);
        map.set_kind(pos, TileKind::Station).unwrap();
        assert_eq!(z(&map, 2.0, 3.0), 8);
        map.set_kind(pos, TileKind::RailTunnel).unwrap();
        assert_eq!(z(&map, 13.0, 10.0), 0);
    }

    #[test]
    fn tunnel_hides_train_matches_visibility_frame() {
        assert!(tunnel_hides_train_at_progress(DIR_NE, 11));
        assert!(!tunnel_hides_train_at_progress(DIR_NE, 12));
        assert_eq!(TUNNEL_VISIBILITY_FRAME[diag_dir_index(DIR_SE)], 8);
    }

    #[test]
    fn train_subtile_on_upper_curve_moves_diagonally() {
        use super::train_subtile_on_rail;
        // NE + LEFT: `_vehicle_subcoord` entra en (15,7), rumbo N, y alcanza (8,0).
        let (x0, y0) = train_subtile_on_rail(DIR_NE, 0x10, 0.0).expect("NE left");
        let (x1, y1) = train_subtile_on_rail(DIR_NE, 0x10, 255.0).expect("NE left end");
        assert_eq!((x0, y0), (15.0, 7.0));
        assert_eq!((x1, y1), (8.0, 0.0));
        assert_eq!(
            train_render_dir_on_track(DIR_NE, 0x10, 128.0),
            Some(crate::DIR_N)
        );
    }

    #[test]
    fn track_bit_on_depot_junction_picks_valid_subcoord() {
        use crate::DIR_SW;
        assert_eq!(track_bit_for_movement(DIR_SW, 0x29), Some(0x01));
        let start = train_subtile_on_rail(DIR_SW, 0x29, 0.0).expect("SW on X|LOWER|RIGHT");
        let end = train_subtile_on_rail(DIR_SW, 0x29, 255.0).expect("SW on X|LOWER|RIGHT");
        assert_eq!(start, (0.0, 8.0));
        assert_eq!(end, (15.0, 8.0));
    }

    #[test]
    fn exact_right_track_follows_switch_instead_of_straight() {
        use crate::DIR_SW;
        let start = train_subtile_on_track(DIR_SW, 0x20, 0.0).unwrap();
        let end = train_subtile_on_track(DIR_SW, 0x20, 255.0).unwrap();
        assert_eq!(start, (0.0, 8.0));
        assert_eq!(end, (7.0, 15.0));
        assert_eq!(
            train_render_dir_on_track(DIR_SW, 0x20, 128.0),
            Some(crate::DIR_S)
        );
    }

    #[test]
    fn train_depot_subtile_ends_at_enter_fractcoord() {
        use super::{FRACTCOORDS_ENTER, train_depot_subtile};
        let mouth = 3; // NW
        let (x, y) = train_depot_subtile(mouth, 255.0);
        assert_eq!(
            (x, y),
            (
                f32::from(FRACTCOORDS_ENTER[3].0),
                f32::from(FRACTCOORDS_ENTER[3].1)
            )
        );
        let (x0, y0) = train_depot_subtile(mouth, 0.0);
        assert_eq!((x0, y0), (8.0, 15.0));
    }

    #[test]
    fn openttd_subcoord_entry_for_x_track() {
        let (x, y) = openttd_subcoord_at_entry(DIR_NE, 0x01).unwrap();
        assert_eq!((x, y), (15.0, 8.0));
    }

    #[test]
    fn cardinal_train_tiles_use_eight_positions() {
        assert_eq!(rail_pixels_per_tile(crate::DIR_W), 8);
        assert_eq!(rail_pixels_per_tile(crate::DIR_E), 8);
        assert_eq!(rail_pixels_per_tile(crate::DIR_NW), 16);
        assert_eq!(rail_pixels_per_tile(crate::DIR_SW), 16);
    }

    #[test]
    fn affect_speed_by_z_change_matches_accel_slowdown() {
        // z_up=64 → −25 %; z_down=2 suma si cabe bajo max.
        assert_eq!(
            affect_speed_by_z_change(100, 1, 0, 200),
            100 - ((100 * 64) >> 8)
        );
        assert_eq!(affect_speed_by_z_change(100, -1, 0, 200), 102);
        assert_eq!(
            affect_speed_by_z_change(199, -1, 0, 200),
            199,
            "no suma si superaría max_speed"
        );
        assert_eq!(affect_speed_by_z_change(80, 0, 0, 200), 80);
    }
}
