//! Ventana flotante «Historial de noticias» (N4 — Message history).

use crate::ui::interaction::{UiButton, UiInteraction};
use bevy::prelude::*;
use openttdrs_core::NewsDisplayMode;

use crate::news_prefs::NewsDisplayPrefs;
use crate::state::SimWorld;
use crate::ui::buy_window::BuyVehicleWindowState;
use crate::ui::floating_window::{
    FloatingWindow, FloatingWindowClosed, FloatingWindowId, TITLE_BROWN, WINDOW_TEXT,
    spawn_floating_window, window_text_font,
};
use crate::ui::font::UiFontRole;
use crate::ui::scrollbar::spawn_classic_scroll_area_with;
use crate::ui::toolbar::BuildMenuUi;

use super::sync::focus_news_reference;
use super::{NewsUiState, news_has_audible_alert};

const HISTORY_WIDTH: f32 = 420.0;
const HISTORY_LIST_HEIGHT: f32 = 300.0;
const ROW_HEIGHT: f32 = 34.0;
const HEADLINE_MAX_CHARS: usize = 52;

#[derive(Resource, Default)]
pub(crate) struct NewsHistoryState {
    pub(crate) open: bool,
}

#[derive(Component)]
pub(crate) struct NewsHistoryScrollArea;

#[derive(Component)]
pub(crate) struct NewsHistoryListRoot;

#[derive(Component, Clone, Copy)]
pub(crate) struct NewsHistoryRow {
    pub(crate) item_id: u64,
}

#[derive(Default)]
pub(crate) struct NewsHistoryListCache {
    entries: Vec<(u64, NewsDisplayMode)>,
    locale: crate::i18n::Locale,
}

fn history_entries(sim: &SimWorld, news_prefs: &NewsDisplayPrefs) -> Vec<(u64, NewsDisplayMode)> {
    sim.state
        .news
        .items
        .iter()
        .map(|item| (item.id, news_prefs.0.display_for(item.news_type)))
        .collect()
}

pub(crate) fn setup_news_history_window(mut commands: Commands, asset_server: Res<AssetServer>) {
    let asset_server = &*asset_server;
    let (_root, content) = spawn_floating_window(
        &mut commands,
        asset_server,
        FloatingWindowId::NewsHistory,
        "Historial de noticias",
        TITLE_BROWN,
        Vec2::new(12.0, 480.0),
        HISTORY_WIDTH,
    );
    commands.entity(content).insert(Node {
        height: Val::Px(HISTORY_LIST_HEIGHT + 12.0),
        ..default()
    });
    commands.entity(content).with_children(|body| {
        spawn_classic_scroll_area_with(
            body,
            asset_server,
            Node {
                flex_grow: 1.0,
                height: Val::Percent(100.0),
                min_width: Val::Px(0.0),
                overflow: Overflow::scroll_y(),
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                padding: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            Color::srgb(0.22, 0.18, 0.12),
            Color::srgb(0.45, 0.39, 0.27),
            NewsHistoryScrollArea,
            NewsHistoryListRoot,
            |_| {},
            HISTORY_LIST_HEIGHT,
        );
    });
}

pub(crate) fn handle_open_news_history(
    mut history: ResMut<NewsHistoryState>,
    interaction_q: Query<
        &UiInteraction,
        (Changed<UiInteraction>, With<super::StatusBarDateButton>),
    >,
) {
    for interaction in &interaction_q {
        if *interaction == UiInteraction::Pressed {
            history.open = true;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_news_history_window(
    history: Res<NewsHistoryState>,
    sim: Res<SimWorld>,
    news_prefs: Res<NewsDisplayPrefs>,
    mut root_q: Query<(&FloatingWindow, &mut Visibility)>,
    list_roots: Query<Entity, With<NewsHistoryListRoot>>,
    children_q: Query<&Children>,
    mut commands: Commands,
    mut cache: Local<NewsHistoryListCache>,
    prefs: Option<Res<crate::settings::ClientPreferences>>,
    asset_server: Res<AssetServer>,
) {
    let Some((_, mut vis)) = root_q
        .iter_mut()
        .find(|(w, _)| w.id == FloatingWindowId::NewsHistory)
    else {
        return;
    };
    if !history.open {
        *vis = Visibility::Hidden;
        cache.entries.clear();
        return;
    }
    *vis = Visibility::Visible;

    let entries = history_entries(&sim, &news_prefs);
    let locale = prefs
        .as_deref()
        .map(crate::settings::ClientPreferences::locale)
        .unwrap_or_default();
    if entries == cache.entries && cache.locale == locale {
        return;
    }
    cache.locale = locale;
    cache.entries.clone_from(&entries);

    let Ok(list_root) = list_roots.single() else {
        return;
    };
    if let Ok(children) = children_q.get(list_root) {
        for child in children.iter() {
            commands.entity(child).despawn();
        }
    }

    if entries.is_empty() {
        commands.entity(list_root).with_children(|list| {
            list.spawn((
                Text::new("No hay noticias todavía."),
                window_text_font(&asset_server, UiFontRole::Caption),
                TextColor(WINDOW_TEXT),
                Node {
                    padding: UiRect::all(Val::Px(8.0)),
                    ..default()
                },
            ));
        });
        return;
    }

    commands.entity(list_root).with_children(|list| {
        for (id, display) in entries {
            let Some(item) = sim.state.news.get(id) else {
                continue;
            };
            let date = item.date_label();
            let headline = truncate_headline(&super::newspaper::headline(item, &sim.state, locale));
            let mode = display_mode_tag(display);
            list.spawn((
                UiButton,
                NewsHistoryRow { item_id: id },
                Node {
                    width: Val::Percent(100.0),
                    min_height: Val::Px(ROW_HEIGHT),
                    padding: UiRect::horizontal(Val::Px(6.0)),
                    justify_content: JustifyContent::FlexStart,
                    align_items: AlignItems::Center,
                    border: UiRect::all(Val::Px(1.0)),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.30, 0.25, 0.17)),
                BorderColor::all(Color::srgb(0.50, 0.44, 0.30)),
                UiInteraction::default(),
                BuildMenuUi,
                children![(
                    Text::new(format!("{date}  {mode}  {headline}")),
                    window_text_font(&asset_server, UiFontRole::Caption),
                    TextColor(WINDOW_TEXT),
                )],
            ));
        }
    });
}

#[allow(clippy::too_many_arguments)] // sistema ECS: interacción, foco y recursos locales.
pub(crate) fn handle_news_history_row_click(
    history: Res<NewsHistoryState>,
    sim: Res<SimWorld>,
    news_prefs: Res<NewsDisplayPrefs>,
    mut news_ui: ResMut<NewsUiState>,
    mut focus: ResMut<crate::camera::CameraFocusRequest>,
    mut selected: ResMut<crate::ui::hud::SelectedTileInfo>,
    mut buy_state: ResMut<BuyVehicleWindowState>,
    mut feedback: ResMut<crate::ui::hud::HudBuildFeedback>,
    rows: Query<(&UiInteraction, &NewsHistoryRow), (Changed<UiInteraction>, With<UiButton>)>,
) {
    if !history.open {
        return;
    }
    for (interaction, row) in &rows {
        if *interaction != UiInteraction::Pressed {
            continue;
        }
        let Some(item) = sim.state.news.get(row.item_id).cloned() else {
            continue;
        };
        focus_news_reference(
            item.reference,
            &sim,
            &mut focus,
            &mut selected,
            &mut buy_state,
        );
        if news_prefs.0.display_for(item.news_type) == NewsDisplayMode::Full {
            news_ui.shown_full.remove(&item.id);
            news_ui.waiting_full.push_front(item.id);
            if news_has_audible_alert(item.news_type) {
                feedback.pending_news_chime = true;
                info!(
                    "noticias: id={} reabierta desde historial; campanilla",
                    item.id
                );
            }
        }
    }
}

pub(crate) fn news_history_on_closed(
    mut closed: MessageReader<FloatingWindowClosed>,
    mut history: ResMut<NewsHistoryState>,
) {
    for msg in closed.read() {
        if msg.0.class == FloatingWindowId::NewsHistory {
            history.open = false;
        }
    }
}

fn truncate_headline(headline: &str) -> String {
    if headline.chars().count() <= HEADLINE_MAX_CHARS {
        return headline.to_string();
    }
    let mut out: String = headline.chars().take(HEADLINE_MAX_CHARS).collect();
    out.push('…');
    out
}

fn display_mode_tag(display: NewsDisplayMode) -> &'static str {
    match display {
        NewsDisplayMode::Full => "■",
        NewsDisplayMode::Summary => "›",
        NewsDisplayMode::Off => "·",
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::ui::interaction::{UiButton, UiInteraction};

    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use openttdrs_core::{
        GameState, NewsDisplaySettings, NewsItem, NewsReference, NewsType, add_news_item,
    };

    use crate::camera::CameraFocusRequest;
    use crate::ui::hud::{HudBuildFeedback, SelectedTileInfo};

    #[test]
    fn truncate_headline_adds_ellipsis_when_long() {
        let long = "a".repeat(HEADLINE_MAX_CHARS + 10);
        let out = truncate_headline(&long);
        assert!(out.ends_with('…'));
        assert!(out.chars().count() <= HEADLINE_MAX_CHARS + 1);
    }

    fn loaded_sim_with_legacy_news() -> SimWorld {
        let mut state = GameState::new(8, 8);
        let tick = state.tick;
        add_news_item(
            &mut state,
            NewsItem::new(
                7,
                "Noticia legacy",
                None,
                NewsType::CompanyInfo,
                NewsDisplayMode::Off,
                tick,
                NewsReference::None,
            ),
        );
        SimWorld {
            state: GameState::load_json(&state.save_json().unwrap()).unwrap(),
            ..SimWorld::default()
        }
    }

    #[test]
    fn history_entries_follow_local_mode_after_load_and_preference_change() {
        let sim = loaded_sim_with_legacy_news();
        let mut settings = NewsDisplaySettings::openttd_defaults();
        settings.company_info = NewsDisplayMode::Summary;
        let mut prefs = NewsDisplayPrefs(settings);

        assert_eq!(
            history_entries(&sim, &prefs),
            vec![(7, NewsDisplayMode::Summary)]
        );
        prefs.0.company_info = NewsDisplayMode::Full;
        assert_eq!(
            history_entries(&sim, &prefs),
            vec![(7, NewsDisplayMode::Full)]
        );
        assert_eq!(sim.state.news.items[0].display, NewsDisplayMode::Off);
    }

    #[test]
    fn history_click_uses_the_current_local_mode() {
        let mut settings = NewsDisplaySettings::openttd_defaults();
        settings.company_info = NewsDisplayMode::Summary;
        let mut world = World::new();
        world.insert_resource(NewsHistoryState { open: true });
        world.insert_resource(loaded_sim_with_legacy_news());
        world.insert_resource(NewsDisplayPrefs(settings));
        world.init_resource::<NewsUiState>();
        world.init_resource::<CameraFocusRequest>();
        world.init_resource::<SelectedTileInfo>();
        world.init_resource::<BuyVehicleWindowState>();
        world.init_resource::<HudBuildFeedback>();
        let row = world
            .spawn((
                UiButton,
                NewsHistoryRow { item_id: 7 },
                UiInteraction::Pressed,
            ))
            .id();

        world
            .run_system_once(handle_news_history_row_click)
            .unwrap();
        assert!(world.resource::<NewsUiState>().waiting_full.is_empty());

        world.resource_mut::<NewsDisplayPrefs>().0.company_info = NewsDisplayMode::Full;
        world.entity_mut(row).insert(UiInteraction::Pressed);
        world
            .run_system_once(handle_news_history_row_click)
            .unwrap();
        assert_eq!(
            world.resource::<NewsUiState>().waiting_full.front(),
            Some(&7)
        );
    }
}
