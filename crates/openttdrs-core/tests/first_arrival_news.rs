//! Notificación al prestar servicio por primera vez en Sonwood Oeste.
#![allow(clippy::expect_used)]
use openttdrs_core::{
    GameState, NewsDisplayMode, NewsReference, NewsType, TileCoord, VehicleKind, sav,
};

#[test]
fn first_arrival_is_a_single_event_even_after_reloading_the_visited_station() {
    let bytes = include_bytes!("fixtures/train_consist_2wagon_pbs_15_3.sav");
    let mut state = GameState::from_sav_game(sav::load(bytes).expect("Sonwood"));
    assert_eq!(state.stations[0].had_vehicle_of_type & 2, 0);
    for _ in 0..135 {
        state.step();
    }
    assert!(
        !state
            .news
            .items
            .iter()
            .any(|i| matches!(i.reference, NewsReference::Arrival { .. }))
    );
    state.step();
    let arrival = state
        .news
        .items
        .iter()
        .find(|i| i.news_type == NewsType::ArrivalCompany)
        .expect("first train");
    assert_eq!(
        arrival.reference,
        NewsReference::Arrival {
            vehicle: 2,
            station: TileCoord::new(42, 37),
            kind: VehicleKind::Train,
            freight_tram: false
        }
    );
    assert_eq!(arrival.headline, "¡El primer tren llega a Sonwood Oeste!");
    assert_eq!(arrival.date_label(), "17 feb 1950");
    assert_eq!(arrival.display, NewsDisplayMode::Full);
    assert_eq!(state.stations[0].had_vehicle_of_type & 2, 2);
    let saved = sav::save_to_bytes(&state).expect("save after arrival");
    let mut copy = GameState::from_sav_game(sav::load(&saved).expect("reload Sonwood"));
    assert_eq!(copy.stations[0].had_vehicle_of_type & 2, 2);
    for _ in 0..300 {
        state.step();
        copy.step();
    }
    let count = |s: &GameState| {
        s.news
            .items
            .iter()
            .filter(|i| matches!(i.reference, NewsReference::Arrival { .. }))
            .count()
    };
    assert_eq!(count(&state), 1);
    assert_eq!(count(&copy), 0);
}
