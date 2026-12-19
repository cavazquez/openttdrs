use crate::ui::interaction::{UiButton, UiInteraction};
use bevy::prelude::*;
use openttdrs_core::{
    Command, NewsDisplayMode, NewsReference, NewsType, PendingNewsEvent, format_money,
};

use crate::camera::{CameraFocusRequest, tile_camera_world_pos};
use crate::i18n::{Locale, localize_calendar_source};
use crate::news_prefs::NewsDisplayPrefs;
use crate::settings::ClientPreferences;
use crate::state::{EditorSession, SimRunState, SimWorld, sim_is_paused};
use crate::ui::buy_window::{BuyVehicleWindowState, select_engine_from_news};
use crate::ui::hud::{HudBuildFeedback, SelectedTileInfo, push_build_command_error};

use super::{
    COMPANY_DISPLAY_NAME, NewsUiState, StatusBarDateText, StatusBarDefaultText, StatusBarMoneyText,
    StatusBarReminderDot, StatusBarTickerText, TICKER_SCROLL_MAX, TICKER_SCROLL_SPEED, TickerState,
    news_has_audible_alert, news_is_history_only,
};

fn active_company_display_name(sim: &SimWorld) -> String {
    sim.state
        .companies
        .iter()
        .find(|c| c.id == sim.state.active_company)
        .map(|c| c.name.clone())
        .unwrap_or_else(|| COMPANY_DISPLAY_NAME.to_string())
}

#[derive(Default)]
pub(crate) struct StatusBarCache {
    locale: Locale,
    date: String,
    money: String,
    company: String,
    editor: bool,
    ticker: Option<(u64, f32)>,
    default_visible: bool,
    ticker_visible: bool,
    reminder_visible: bool,
    paused_label: Option<String>,
}

#[allow(clippy::too_many_arguments)] // firma dictada por consultas ECS de la barra.
pub(crate) fn sync_status_bar(
    sim: Res<SimWorld>,
    prefs: Res<ClientPreferences>,
    news_ui: Res<NewsUiState>,
    run_state: Res<State<SimRunState>>,
    editor: Res<EditorSession>,
    mut queries: ParamSet<(
        Query<&mut Text, With<StatusBarDateText>>,
        Query<&mut Text, With<StatusBarMoneyText>>,
        Query<(&mut Text, &mut Visibility), With<StatusBarDefaultText>>,
        Query<(&mut Text, &mut Node, &mut Visibility), With<StatusBarTickerText>>,
        Query<&mut Visibility, With<StatusBarReminderDot>>,
    )>,
    time: Res<Time>,
    mut cache: Local<StatusBarCache>,
) {
    let locale = prefs.locale();
    let date = localize_calendar_source(
        locale,
        openttdrs_core::news::format_calendar_date_from_state(&sim.state),
    );
    let money = format_money(sim.state.economy.money);
    let company_name = active_company_display_name(&sim);
    let company = if editor.active {
        format!("EDITOR · {company_name}")
    } else {
        company_name
    };
    let paused_label = sim_is_paused(&run_state).then(|| {
        if locale == Locale::Es {
            "Pausado".to_string()
        } else {
            "Paused".to_string()
        }
    });
    let ticker_key = news_ui.ticker.as_ref().map(|t| (t.item_id, t.scroll));
    let default_visible = news_ui.ticker.is_none() && paused_label.is_none();
    let ticker_visible = news_ui.ticker.is_some() && paused_label.is_none();
    let reminder_visible = time.elapsed_secs() < news_ui.reminder_until_secs
        && !ticker_visible
        && paused_label.is_none();

    if cache.locale == locale
        && cache.date == date
        && cache.money == money
        && cache.company == company
        && cache.editor == editor.active
        && cache.ticker == ticker_key
        && cache.default_visible == default_visible
        && cache.ticker_visible == ticker_visible
        && cache.reminder_visible == reminder_visible
        && cache.paused_label == paused_label
    {
        return;
    }
    cache.locale = locale;
    cache.date = date.clone();
    cache.money = money.clone();
    cache.company = company.clone();
    cache.editor = editor.active;
    cache.ticker = ticker_key;
    cache.default_visible = default_visible;
    cache.ticker_visible = ticker_visible;
    cache.reminder_visible = reminder_visible;
    cache.paused_label = paused_label.clone();

    if let Ok(mut text) = queries.p0().single_mut() {
        *text = Text::new(date);
    }
    if let Ok(mut text) = queries.p1().single_mut() {
        *text = Text::new(money);
    }

    if let Ok((mut text, mut vis)) = queries.p2().single_mut() {
        if let Some(ref paused) = paused_label {
            *text = Text::new(paused.clone());
            *vis = Visibility::Visible;
        } else if default_visible {
            *text = Text::new(company);
            *vis = Visibility::Visible;
        } else {
            *vis = Visibility::Hidden;
        }
    }

    if let Ok((mut text, mut node, mut vis)) = queries.p3().single_mut() {
        if ticker_visible {
            if let Some(ticker) = &news_ui.ticker
                && let Some(item) = sim.state.news.get(ticker.item_id)
            {
                *text = Text::new(super::newspaper::headline(item, &sim.state, locale));
            }
            node.left = Val::Px(-ticker_key.map_or(0.0, |(_, s)| s));
            *vis = Visibility::Visible;
        } else {
            *vis = Visibility::Hidden;
        }
    }

    if let Ok(mut vis) = queries.p4().single_mut() {
        *vis = if reminder_visible {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

pub(crate) fn drain_news_events(
    mut sim: ResMut<SimWorld>,
    mut news_ui: ResMut<NewsUiState>,
    mut feedback: ResMut<HudBuildFeedback>,
    news_prefs: Res<NewsDisplayPrefs>,
    time: Res<Time>,
) {
    if sim.state.runtime.pending_news_events.is_empty() {
        return;
    }
    let events = std::mem::take(&mut sim.state.runtime.pending_news_events);
    for event in events {
        let PendingNewsEvent::ItemAdded { id } = event;
        let (display, news_type) = sim
            .state
            .news
            .items
            .iter()
            .find(|item| item.id == id)
            .map(|item| (news_prefs.0.display_for(item.news_type), item.news_type))
            .unwrap_or((NewsDisplayMode::Full, NewsType::CompanyInfo));
        if news_is_history_only(news_type) {
            debug!("noticias: id={id} tipo={news_type:?}; sólo historial y log");
            continue;
        }
        match display {
            NewsDisplayMode::Full => {
                if !news_ui.shown_full.contains(&id) {
                    news_ui.waiting_full.push_back(id);
                }
            }
            NewsDisplayMode::Summary => {
                news_ui.waiting_ticker.push_back(id);
                if news_has_audible_alert(news_type) {
                    feedback.pending_news_ticker = true;
                    info!("noticias: id={id} tipo={news_type:?}; ticker con sonido");
                } else {
                    debug!("noticias: id={id} tipo={news_type:?}; ticker sin sonido");
                }
            }
            NewsDisplayMode::Off => {
                news_ui.reminder_until_secs = time.elapsed_secs() + 1.35;
            }
        }
    }
}

/// Reubica una noticia ya encolada cuando la preferencia local cambió entre
/// frames. Sólo modifica recursos de UI: la cola de noticias de `GameState`
/// conserva su snapshot legacy intacto.
fn reroute_pending_news(
    id: u64,
    news_type: NewsType,
    display: NewsDisplayMode,
    news_ui: &mut NewsUiState,
    feedback: &mut HudBuildFeedback,
    now_secs: f32,
) {
    match display {
        NewsDisplayMode::Full => news_ui.waiting_full.push_front(id),
        NewsDisplayMode::Summary => {
            news_ui.waiting_ticker.push_front(id);
            if news_has_audible_alert(news_type) {
                feedback.pending_news_ticker = true;
            }
        }
        NewsDisplayMode::Off => {
            news_ui.reminder_until_secs = now_secs + 1.35;
        }
    }
}

#[allow(clippy::too_many_arguments)] // sistema ECS: reproducción, UI y recursos de cliente.
pub(crate) fn update_news_playback(
    mut commands: Commands,
    time: Res<Time>,
    run_state: Res<State<SimRunState>>,
    sim: Res<SimWorld>,
    news_prefs: Res<NewsDisplayPrefs>,
    mut news_ui: ResMut<NewsUiState>,
    mut feedback: ResMut<HudBuildFeedback>,
    mut popup_nodes: Query<&mut Node, With<super::NewsPopupRoot>>,
    mut paper: super::newspaper::PaperAssets,
) {
    let dt = time.delta_secs();
    let paused = sim_is_paused(&run_state);
    if paused
        && news_ui
            .popup
            .as_ref()
            .is_none_or(|p| p.paper_height.is_none())
    {
        return;
    }

    let popup_reroute = news_ui.popup.as_ref().and_then(|popup| {
        sim.state.news.get(popup.item_id).and_then(|item| {
            let display = news_prefs.0.display_for(item.news_type);
            (display != NewsDisplayMode::Full).then_some((
                popup.entity,
                item.id,
                item.news_type,
                display,
            ))
        })
    });
    if let Some((entity, id, news_type, display)) = popup_reroute {
        commands.entity(entity).despawn();
        news_ui.popup = None;
        reroute_pending_news(
            id,
            news_type,
            display,
            &mut news_ui,
            &mut feedback,
            time.elapsed_secs(),
        );
    }

    let ticker_reroute = news_ui.ticker.as_ref().and_then(|ticker| {
        sim.state.news.get(ticker.item_id).and_then(|item| {
            let display = news_prefs.0.display_for(item.news_type);
            (display != NewsDisplayMode::Summary).then_some((item.id, item.news_type, display))
        })
    });
    if let Some((id, news_type, display)) = ticker_reroute {
        news_ui.ticker = None;
        reroute_pending_news(
            id,
            news_type,
            display,
            &mut news_ui,
            &mut feedback,
            time.elapsed_secs(),
        );
    }

    if !paused && news_ui.popup.is_none() {
        while let Some(id) = news_ui.waiting_full.pop_front() {
            let Some(item) = sim.state.news.get(id).cloned() else {
                continue;
            };
            let display = news_prefs.0.display_for(item.news_type);
            if display != NewsDisplayMode::Full {
                reroute_pending_news(
                    id,
                    item.news_type,
                    display,
                    &mut news_ui,
                    &mut feedback,
                    time.elapsed_secs(),
                );
                continue;
            }
            if let NewsReference::Arrival { vehicle, .. } = item.reference {
                if sim.state.vehicles.iter().any(|v| v.id == vehicle) {
                    news_ui.popup = Some(paper.spawn(&mut commands, &item, &sim.state));
                    news_ui.shown_full.insert(id);
                    feedback.pending_news_applause = true;
                    break;
                }
                continue;
            }
            let preview_engine_id = preview_engine_id_for_news(&sim.state, &item);
            spawn_news_popup(
                &mut commands,
                &item,
                preview_engine_id.is_some(),
                &mut news_ui,
                &mut feedback,
            );
            news_ui.shown_full.insert(id);
            break;
        }
    }

    let mut popup_despawn: Option<Entity> = None;
    let mut popup_layout: Option<(Entity, f32)> = None;
    if let Some(popup) = news_ui.popup.as_mut() {
        if let Some(height) = popup.paper_height {
            let exists =
                sim.state
                    .news
                    .get(popup.item_id)
                    .is_some_and(|item| match item.reference {
                        NewsReference::Arrival {
                            vehicle, station, ..
                        } => {
                            sim.state.vehicles.iter().any(|v| v.id == vehicle)
                                && sim.state.stations.iter().any(|s| s.pos == station)
                        }
                        _ => false,
                    });
            if !exists || super::newspaper::advance(popup, height, paper.elapsed_ms(dt)) {
                popup_despawn = Some(popup.entity);
            }
        } else if popup.sliding_in {
            popup.bottom += super::POPUP_SLIDE_SPEED * dt;
            if popup.bottom >= popup.target_bottom {
                popup.bottom = popup.target_bottom;
                popup.sliding_in = false;
                popup.hold_remaining_ms = super::POPUP_HOLD_MS;
            }
        } else {
            popup.hold_remaining_ms -= dt * 1000.0;
            if popup.hold_remaining_ms <= 0.0 {
                popup_despawn = Some(popup.entity);
            }
        }
        if popup_despawn.is_none() {
            popup_layout = Some((popup.entity, popup.bottom));
        }
    }

    if let Some(entity) = popup_despawn {
        commands.entity(entity).despawn();
        news_ui.popup = None;
    } else if let Some((entity, bottom)) = popup_layout
        && let Ok(mut node) = popup_nodes.get_mut(entity)
    {
        node.bottom = Val::Px(bottom);
    }

    if paused {
        return;
    }
    if news_ui.popup.is_none() && news_ui.ticker.is_none() {
        while let Some(id) = news_ui.waiting_ticker.pop_front() {
            let Some(item) = sim.state.news.get(id) else {
                continue;
            };
            let display = news_prefs.0.display_for(item.news_type);
            if display != NewsDisplayMode::Summary {
                reroute_pending_news(
                    id,
                    item.news_type,
                    display,
                    &mut news_ui,
                    &mut feedback,
                    time.elapsed_secs(),
                );
                continue;
            }
            news_ui.ticker = Some(TickerState {
                item_id: id,
                scroll: 0.0,
            });
            break;
        }
    }
    if let Some(ticker) = news_ui.ticker.as_mut() {
        ticker.scroll += TICKER_SCROLL_SPEED * dt;
        if ticker.scroll >= TICKER_SCROLL_MAX {
            news_ui.ticker = None;
        }
    }
}

fn spawn_news_popup(
    commands: &mut Commands,
    item: &openttdrs_core::NewsItem,
    show_preview_accept: bool,
    news_ui: &mut NewsUiState,
    feedback: &mut HudBuildFeedback,
) {
    use crate::ui::font::UiFontRole;

    let target_bottom = super::STATUS_BAR_HEIGHT + 4.0;
    let body = item.body.clone().unwrap_or_else(|| item.headline.clone());
    let date_label = item.date_label();

    let entity = commands
        .spawn((
            super::NewsPopupRoot,
            crate::ui::toolbar::BuildMenuUi,
            GlobalZIndex(super::STATUS_BAR_Z + 5),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                bottom: Val::Px(-220.0),
                width: Val::Px(super::POPUP_WIDTH),
                margin: UiRect::left(Val::Px(-super::POPUP_WIDTH * 0.5)),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(10.0)),
                border: UiRect::all(Val::Px(2.0)),
                row_gap: Val::Px(6.0),
                ..default()
            },
            BackgroundColor(Color::srgb(0.98, 0.98, 0.94)),
            BorderColor::all(Color::srgb(0.08, 0.08, 0.08)),
        ))
        .with_children(|popup| {
            popup.spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    width: Val::Percent(100.0),
                    ..default()
                },
                children![
                    (
                        Text::new("Noticias"),
                        TextFont {
                            font_size: FontSize::Rem(UiFontRole::Title.rem_size()),
                            ..default()
                        },
                        TextColor(Color::srgb(0.12, 0.12, 0.12)),
                    ),
                    (
                        Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(8.0),
                            ..default()
                        },
                        children![
                            (
                                super::NewsPopupDateText,
                                Text::new(date_label.clone()),
                                TextFont {
                                    font_size: FontSize::Rem(UiFontRole::Caption.rem_size()),
                                    ..default()
                                },
                                TextColor(Color::srgb(0.35, 0.35, 0.35)),
                            ),
                            (
                                super::NewsPopupCloseButton,
                                UiButton,
                                Node {
                                    min_width: Val::Px(22.0),
                                    min_height: Val::Px(22.0),
                                    justify_content: JustifyContent::Center,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(Color::NONE),
                                UiInteraction::default(),
                                children![(
                                    Text::new("×"),
                                    TextFont {
                                        font_size: FontSize::Rem(UiFontRole::Title.rem_size()),
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.25, 0.25, 0.25)),
                                )],
                            ),
                        ],
                    ),
                ],
            ));
            popup
                .spawn((
                    super::NewsPopupFocusButton,
                    UiButton,
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(6.0),
                        width: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    UiInteraction::default(),
                ))
                .with_children(|focus| {
                    focus.spawn((
                        super::NewsPopupHeadlineText,
                        Text::new(item.headline.clone()),
                        TextFont {
                            font_size: FontSize::Rem(UiFontRole::Hud.rem_size()),
                            ..default()
                        },
                        TextColor(Color::srgb(0.05, 0.05, 0.05)),
                    ));
                    focus.spawn((
                        super::NewsPopupBodyText,
                        Text::new(body),
                        TextFont {
                            font_size: FontSize::Rem(UiFontRole::Body.rem_size()),
                            ..default()
                        },
                        TextColor(Color::srgb(0.15, 0.15, 0.15)),
                    ));
                });
            if show_preview_accept {
                popup
                    .spawn((
                        super::NewsPopupAcceptButton,
                        UiButton,
                        crate::ui::toolbar::BuildMenuUi,
                        Node {
                            align_self: AlignSelf::FlexEnd,
                            min_width: Val::Px(150.0),
                            min_height: Val::Px(28.0),
                            justify_content: JustifyContent::Center,
                            align_items: AlignItems::Center,
                            padding: UiRect::horizontal(Val::Px(10.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgb(0.48, 0.43, 0.25)),
                        BorderColor::all(Color::srgb(0.15, 0.13, 0.08)),
                        UiInteraction::default(),
                    ))
                    .with_children(|button| {
                        button.spawn((
                            Text::new("Aceptar preview"),
                            TextFont {
                                font_size: FontSize::Rem(UiFontRole::Body.rem_size()),
                                ..default()
                            },
                            TextColor(Color::srgb(0.98, 0.96, 0.86)),
                        ));
                    });
            }
        })
        .id();

    news_ui.popup = Some(super::PopupState {
        item_id: item.id,
        bottom: -220.0,
        target_bottom,
        hold_remaining_ms: 0.0,
        paper_height: None,
        sliding_in: true,
        entity,
    });

    match item.news_type {
        NewsType::ArrivalCompany
        | NewsType::ArrivalOther
        | NewsType::FirstCargoDelivered
        | NewsType::FirstVehicleRunning
        | NewsType::NewVehicles => {
            feedback.pending_news_applause = true;
            info!(
                "noticias: id={} tipo={:?}; popup con sonido",
                item.id, item.news_type
            );
        }
        // Las descargas posteriores a la primera no deben encadenar repiques.
        NewsType::CargoDelivered => {
            debug!(
                "noticias: id={} entrega recurrente; popup sin sonido",
                item.id
            );
        }
        NewsType::VehicleAdvice => {
            debug!("noticias: id={} aviso operativo; popup sin sonido", item.id);
        }
        NewsType::CompanyInfo
        | NewsType::IndustryOpen
        | NewsType::IndustryClose
        | NewsType::Economy => {
            feedback.pending_news_ticker = true;
            info!(
                "noticias: id={} tipo={:?}; aviso sonoro",
                item.id, item.news_type
            );
        }
        NewsType::Accident => {
            feedback.pending_news_chime = true;
            info!("noticias: id={} accidente; campanilla", item.id);
        }
    }
}

fn preview_engine_id_for_news(
    state: &openttdrs_core::GameState,
    item: &openttdrs_core::NewsItem,
) -> Option<u16> {
    if item.news_type != NewsType::NewVehicles {
        return None;
    }
    let NewsReference::Engine(engine_id) = item.reference else {
        return None;
    };
    state
        .runtime
        .engine_preview_offers
        .get(&engine_id)
        .is_some_and(|offer| offer.company == Some(state.active_company))
        .then_some(engine_id)
}

pub(crate) fn focus_news_reference(
    reference: NewsReference,
    sim: &SimWorld,
    focus: &mut CameraFocusRequest,
    selected: &mut SelectedTileInfo,
    buy_state: &mut BuyVehicleWindowState,
) {
    match reference {
        NewsReference::None => {}
        NewsReference::Arrival {
            vehicle, station, ..
        } => {
            let position = super::newspaper::vehicle_position(sim, vehicle, 0.0)
                .unwrap_or_else(|| tile_camera_world_pos(&sim.state.map, station));
            focus.target = Some(position);
        }
        NewsReference::Tile(coord) => {
            focus.target = Some(tile_camera_world_pos(&sim.state.map, coord));
            selected.pos = Some(coord);
        }
        NewsReference::Engine(engine_id) => select_engine_from_news(buy_state, sim, engine_id),
    }
}

pub(crate) fn handle_news_popup_focus(
    news_ui: Res<NewsUiState>,
    sim: Res<SimWorld>,
    mut focus: ResMut<CameraFocusRequest>,
    mut selected: ResMut<SelectedTileInfo>,
    mut buy_state: ResMut<BuyVehicleWindowState>,
    interaction_q: Query<
        &UiInteraction,
        (Changed<UiInteraction>, With<super::NewsPopupFocusButton>),
    >,
) {
    for interaction in &interaction_q {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let Some(popup) = news_ui.popup.as_ref() else {
            continue;
        };
        let Some(item) = sim.state.news.get(popup.item_id) else {
            continue;
        };
        focus_news_reference(
            item.reference,
            &sim,
            &mut focus,
            &mut selected,
            &mut buy_state,
        );
    }
}

pub(crate) fn handle_news_popup_close(
    keys: Res<ButtonInput<KeyCode>>,
    keyboard_capture: crate::ui::KeyboardCapture,
    mut news_ui: ResMut<NewsUiState>,
    mut interaction_q: Query<
        &UiInteraction,
        (Changed<UiInteraction>, With<super::NewsPopupCloseButton>),
    >,
    mut commands: Commands,
) {
    if keys.just_pressed(KeyCode::Space)
        && !keyboard_capture.active()
        && let Some(popup) = news_ui.popup.take()
    {
        commands.entity(popup.entity).despawn();
        return;
    }
    for interaction in &mut interaction_q {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let Some(popup) = news_ui.popup.take() else {
            continue;
        };
        commands.entity(popup.entity).despawn();
    }
}

/// Ejecuta la aceptación de una preview desde su noticia, usando el mismo
/// dispatch autoritativo que el resto de acciones del HUD.
pub(crate) fn handle_news_popup_accept(
    mut commands: Commands,
    mut news_ui: ResMut<NewsUiState>,
    mut sim: ResMut<SimWorld>,
    mut feedback: ResMut<HudBuildFeedback>,
    time: Res<Time>,
    interaction_q: Query<
        &UiInteraction,
        (Changed<UiInteraction>, With<super::NewsPopupAcceptButton>),
    >,
) {
    for interaction in &interaction_q {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let Some(popup) = news_ui.popup.as_ref() else {
            continue;
        };
        let Some(item) = sim.state.news.get(popup.item_id) else {
            continue;
        };
        let Some(engine_id) = preview_engine_id_for_news(&sim.state, item) else {
            continue;
        };
        match crate::network::apply_player_command(
            &mut sim.state,
            &Command::WantEnginePreview(engine_id),
        ) {
            Ok(()) => {
                if let Some(popup) = news_ui.popup.take() {
                    commands.entity(popup.entity).despawn();
                }
                feedback.message =
                    Some("Preview aceptada: el modelo ya está disponible para tu compañía.".into());
                feedback.expires_at_secs = time.elapsed_secs() + 5.0;
            }
            Err(error) => push_build_command_error(&mut feedback, error, time.elapsed_secs()),
        }
    }
}

#[allow(clippy::too_many_arguments)] // sistema ECS: noticia, foco y catálogo.
pub(crate) fn handle_status_bar_center_click(
    mut news_ui: ResMut<NewsUiState>,
    mut interaction_q: Query<
        &UiInteraction,
        (Changed<UiInteraction>, With<super::StatusBarCenterButton>),
    >,
    sim: Res<SimWorld>,
    news_prefs: Res<NewsDisplayPrefs>,
    mut feedback: ResMut<HudBuildFeedback>,
    mut focus: ResMut<CameraFocusRequest>,
    mut selected: ResMut<SelectedTileInfo>,
    mut buy_state: ResMut<BuyVehicleWindowState>,
) {
    for interaction in &mut interaction_q {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        if let Some(ticker) = &news_ui.ticker
            && let Some(item) = sim.state.news.get(ticker.item_id)
        {
            focus_news_reference(
                item.reference,
                &sim,
                &mut focus,
                &mut selected,
                &mut buy_state,
            );
            continue;
        }
        let Some(item) = sim.state.news.items.front().cloned() else {
            continue;
        };
        if news_prefs.0.display_for(item.news_type) != NewsDisplayMode::Full {
            continue;
        }
        focus_news_reference(
            item.reference,
            &sim,
            &mut focus,
            &mut selected,
            &mut buy_state,
        );
        news_ui.shown_full.remove(&item.id);
        news_ui.waiting_full.push_front(item.id);
        if news_has_audible_alert(item.news_type) {
            feedback.pending_news_chime = true;
            info!("noticias: id={} reabierta; campanilla", item.id);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::ui::interaction::{UiButton, UiInteraction};

    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use openttdrs_core::{
        GameState, NewsDisplayMode, NewsDisplaySettings, NewsItem, NewsReference, NewsType,
        add_news_item,
    };

    use super::{
        drain_news_events, handle_news_popup_accept, sync_status_bar, update_news_playback,
    };
    use crate::news_prefs::NewsDisplayPrefs;
    use crate::settings::ClientPreferences;
    use crate::state::{EditorSession, SimRunState, SimWorld};
    use crate::ui::hud::HudBuildFeedback;
    use crate::ui::statusbar::{NewsUiState, StatusBarDefaultText};

    #[test]
    fn paused_status_bar_follows_the_live_locale() {
        let mut world = World::new();
        world.insert_resource(SimWorld::default());
        world.insert_resource(ClientPreferences {
            language: "en".into(),
            ..ClientPreferences::default()
        });
        world.insert_resource(NewsUiState::default());
        world.insert_resource(State::new(SimRunState::Paused));
        world.insert_resource(EditorSession::default());
        world.insert_resource(Time::<()>::default());
        let label = world
            .spawn((StatusBarDefaultText, Text::new(""), Visibility::Hidden))
            .id();

        let mut schedule = Schedule::default();
        schedule.add_systems(sync_status_bar);
        schedule.run(&mut world);
        assert_eq!(
            world.entity(label).get::<Text>().unwrap().as_str(),
            "Paused"
        );

        world.resource_mut::<ClientPreferences>().language = "es-AR".into();
        schedule.run(&mut world);
        assert_eq!(
            world.entity(label).get::<Text>().unwrap().as_str(),
            "Pausado"
        );
    }

    #[test]
    fn local_news_prefs_drive_playback_without_changing_loaded_news() {
        let mut state = GameState::new(8, 8);
        let tick = state.tick;
        add_news_item(
            &mut state,
            NewsItem::new(
                7,
                "Legacy headline",
                None,
                NewsType::CompanyInfo,
                NewsDisplayMode::Full,
                tick,
                NewsReference::None,
            ),
        );
        let mut state = GameState::load_json(&state.save_json().unwrap()).unwrap();
        assert_eq!(state.news.items[0].display, NewsDisplayMode::Full);
        let tick = state.tick;
        add_news_item(
            &mut state,
            NewsItem::new(
                8,
                "Noticia tras cargar",
                None,
                NewsType::CompanyInfo,
                NewsDisplayMode::Full,
                tick,
                NewsReference::None,
            ),
        );
        let hash_before = state.canonical_hash();
        let mut settings = NewsDisplaySettings::openttd_defaults();
        settings.company_info = NewsDisplayMode::Full;

        let mut world = World::new();
        world.insert_resource(SimWorld {
            state,
            ..SimWorld::default()
        });
        world.insert_resource(NewsDisplayPrefs(settings));
        world.init_resource::<NewsUiState>();
        world.init_resource::<HudBuildFeedback>();
        world.insert_resource(Time::<()>::default());
        world.insert_resource(State::new(SimRunState::Running));

        world.run_system_once(drain_news_events).unwrap();
        assert_eq!(
            world.resource::<SimWorld>().state.canonical_hash(),
            hash_before,
            "una preferencia local no puede alterar el estado hasheado"
        );
        assert_eq!(
            world.resource::<SimWorld>().state.news.items[0].display,
            NewsDisplayMode::Full,
            "se conserva el valor legacy cargado"
        );
        assert_eq!(world.resource::<NewsUiState>().waiting_full.len(), 1);
        assert!(world.resource::<NewsUiState>().waiting_ticker.is_empty());

        world.run_system_once(drain_news_events).unwrap();
        assert_eq!(
            world.resource::<NewsUiState>().waiting_full.len(),
            1,
            "la noticia pendiente se entrega una sola vez"
        );

        world.resource_mut::<NewsDisplayPrefs>().0.company_info = NewsDisplayMode::Summary;

        world.run_system_once(update_news_playback).unwrap();
        assert_eq!(
            world
                .resource::<NewsUiState>()
                .ticker
                .as_ref()
                .map(|ticker| ticker.item_id),
            Some(8),
            "el playback reencola el modo local cambiado, no display del save"
        );
        assert!(world.resource::<NewsUiState>().popup.is_none());
    }

    #[test]
    fn empty_pending_news_does_not_mark_simworld_changed() {
        let mut world = World::new();
        world.insert_resource(SimWorld::default());
        world.insert_resource(NewsDisplayPrefs::default());
        world.init_resource::<NewsUiState>();
        world.init_resource::<HudBuildFeedback>();
        world.insert_resource(Time::<()>::default());
        world.clear_trackers();
        let before = world.get_resource_ref::<SimWorld>().unwrap().last_changed();

        world.run_system_once(drain_news_events).unwrap();

        assert_eq!(
            world.get_resource_ref::<SimWorld>().unwrap().last_changed(),
            before,
            "un drain vacío no invalida consumidores de SimWorld"
        );
    }

    #[test]
    fn preview_news_button_accepts_offer_and_closes_popup() {
        let mut state = GameState::new(8, 8);
        let mut engine = openttdrs_core::engine_by_id(openttdrs_core::ENGINE_BUS_MPS)
            .unwrap()
            .clone();
        engine.id = 30_020;
        engine.name = "Preview button bus".into();
        engine.intro_year = 1950;
        engine.from_newgrf = true;
        state.engine_catalog.push(engine);
        state.runtime.engine_preview_offers.insert(
            30_020,
            openttdrs_core::EnginePreviewOffer {
                company: Some(openttdrs_core::CompanyId::PLAYER),
                wait_days: 20,
                asked_companies: 1,
            },
        );
        let tick = state.tick;
        add_news_item(
            &mut state,
            NewsItem::new(
                7,
                "Preview exclusiva",
                Some("Aceptar modelo".into()),
                NewsType::NewVehicles,
                NewsDisplayMode::Full,
                tick,
                NewsReference::Engine(30_020),
            ),
        );
        let mut world = World::new();
        let button = world
            .spawn((
                super::super::NewsPopupAcceptButton,
                UiButton,
                UiInteraction::Pressed,
            ))
            .id();
        world.insert_resource(SimWorld {
            state,
            loaded_file: false,
            ottdmap_extras: None,
        });
        world.insert_resource(NewsUiState {
            popup: Some(super::super::PopupState {
                item_id: 7,
                bottom: 0.0,
                target_bottom: 0.0,
                hold_remaining_ms: 0.0,
                paper_height: None,
                sliding_in: false,
                entity: button,
            }),
            ..NewsUiState::default()
        });
        world.init_resource::<HudBuildFeedback>();
        world.insert_resource(Time::<()>::default());

        world.run_system_once(handle_news_popup_accept).unwrap();

        let sim = world.resource::<SimWorld>();
        assert!(sim.state.companies[0].has_available_engine(30_020));
        assert!(sim.state.runtime.engine_preview_offers.is_empty());
        assert!(world.resource::<NewsUiState>().popup.is_none());
        assert_eq!(
            world.resource::<HudBuildFeedback>().message.as_deref(),
            Some("Preview aceptada: el modelo ya está disponible para tu compañía.")
        );
    }
}
