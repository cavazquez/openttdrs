//! Diario de primera llegada (`OpenTTD` 16, `NewsStyle::Thin`).
use super::{
    NewsPopupCloseButton, NewsPopupFocusButton, NewsPopupRoot, PopupState, STATUS_BAR_HEIGHT,
    STATUS_BAR_Z, press,
};
use crate::{
    i18n::Locale,
    render::{MapPreviewCamera, vehicle_draw_anchor_from_pose, vehicle_pose_for_construction},
    settings::ClientPreferences,
    simulation::SimClock,
    state::{ClientScreen, SimWorld},
    ui::{interaction::UiButton, toolbar::BuildMenuUi},
};
use bevy::{
    asset::RenderAssetUsages,
    camera::RenderTarget,
    ecs::system::SystemParam,
    image::ImageSampler,
    prelude::*,
    reflect::TypePath,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
};
use openttdrs_core::{
    GameState, NewsItem, NewsReference, VehicleKind, news::calendar_ymd_from_day_index,
};

const DURATION_MS: f32 = 16_650.0;
const PREVIEW_WIDTH: u32 = 426;
const PREVIEW_HEIGHT: u32 = 70;

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct PressPhoto {
    #[texture(0)]
    scene: Handle<Image>,
    #[uniform(1)]
    settings: Vec4,
}

impl UiMaterial for PressPhoto {
    fn fragment_shader() -> ShaderRef {
        "assets/shaders/newspaper.wesl".into()
    }
}

#[derive(Component)]
struct NewsCamera(u32);

pub(crate) fn install(app: &mut App) {
    app.add_plugins(UiMaterialPlugin::<PressPhoto>::default());
    app.add_systems(
        PostUpdate,
        follow
            .run_if(in_state(ClientScreen::InGame))
            .before(TransformSystems::Propagate),
    );
}

pub(super) fn vehicle_position(sim: &SimWorld, id: u32, alpha: f32) -> Option<Vec2> {
    let vehicles = &sim.state.vehicles;
    let fleet = &sim.state.runtime.fleet_index;
    let head = &vehicles[fleet.lookup_slot(vehicles, id)?];
    let v = if head.train_driving_backwards() {
        fleet
            .consist(id)
            .last()
            .and_then(|&tail| fleet.lookup_slot(vehicles, tail))
            .and_then(|slot| vehicles.get(slot))
            .unwrap_or(head)
    } else {
        head
    };
    let mut pose = vehicle_pose_for_construction(
        v,
        if v.kind == VehicleKind::Train {
            0.0
        } else {
            alpha
        },
        &sim.state,
    );
    if v.kind == VehicleKind::Train {
        // A viewport scrolls in whole map pixels, even when the renderer
        // interpolates a sprite between two simulation ticks.
        pose.progress_f = if openttdrs_core::train_on_rail_platform(&sim.state.map, v.pos) {
            f32::from(v.rail_pixel.min(15)) * (255.0 / 15.0)
        } else {
            openttdrs_core::train_visual_progress_from_pixel(v.rail_pixel)
        };
    }
    // MapXYZToViewport follows the vehicle reference point. Sprite size,
    // offsets and direction changes must not move the newspaper camera.
    let (anchor, base_z, _, _) = vehicle_draw_anchor_from_pose(v, &sim.state.map, pose);
    let height = f32::from(base_z.saturating_add(v.altitude)) * crate::iso::HEIGHT_PX;
    Some(anchor + Vec2::Y * height)
}

fn follow(
    sim: Res<SimWorld>,
    clock: Res<SimClock>,
    mut cameras: Query<(&NewsCamera, &mut Transform)>,
    mut pending: Option<ResMut<crate::render::RemapMapVisualsPending>>,
) {
    let mut center = None;
    for (camera, mut transform) in &mut cameras {
        if let Some(pos) = vehicle_position(&sim, camera.0, clock.tick_alpha) {
            transform.translation.x = pos.x.round();
            transform.translation.y = pos.y.round();
            center = Some(pos);
        }
    }
    if let Some(pending) = pending.as_deref_mut() {
        pending.set_news_view(
            center,
            Vec2::new(PREVIEW_WIDTH as f32, PREVIEW_HEIGHT as f32),
            sim.state.map.dimensions(),
        );
    }
}

fn station_name(item: &NewsItem, state: &GameState, locale: Locale) -> String {
    let NewsReference::Arrival { station, .. } = item.reference else {
        return String::new();
    };
    let st = state.stations.iter().find(|s| s.pos == station);
    let name = st
        .and_then(|s| s.name.as_deref())
        .or(item.body.as_deref())
        .unwrap_or("");
    if let Some(st) = st
        && locale == Locale::En
        && let Some(town) = st
            .town_id
            .and_then(|id| state.towns.iter().find(|t| t.id == id))
        && let Ok(code) = u16::try_from(st.newgrf_string_id)
        && openttdrs_core::sav::format_generated_station_name(code, &town.name).as_deref()
            == Some(name)
    {
        let suffix = match code {
            0x6007 => "North",
            0x6008 => "South",
            0x6009 => "East",
            0x600A => "West",
            0x600C => "Transfer",
            0x600D => "Halt",
            0x600E => "Valley",
            0x600F => "Heights",
            0x6010 => "Woods",
            0x6011 => "Lakeside",
            0x6012 => "Exchange",
            0x6013 => "Airport",
            0x6014 => "Oilfield",
            0x6015 => "Mines",
            0x6016 => "Docks",
            0x6020 => "Annexe",
            0x6021 => "Sidings",
            0x6022 => "Branch",
            0x6023 => "Upper",
            0x6024 => "Lower",
            0x6025 => "Heliport",
            0x6026 => "Forest",
            0x6027 => "Station",
            _ => return name.to_owned(),
        };
        return format!("{} {suffix}", town.name);
    }
    name.to_owned()
}

pub(super) fn headline(item: &NewsItem, state: &GameState, locale: Locale) -> String {
    let NewsReference::Arrival {
        kind, freight_tram, ..
    } = item.reference
    else {
        return item.headline.clone();
    };
    let name = station_name(item, state, locale);
    let (es, en) = match kind {
        VehicleKind::Train => ("El primer tren", "train"),
        VehicleKind::Bus => ("El primer autobús", "bus"),
        VehicleKind::Truck => ("El primer camión", "truck"),
        VehicleKind::Ship => ("El primer barco", "ship"),
        VehicleKind::Aircraft => ("La primera aeronave", "aircraft"),
        VehicleKind::Tram if freight_tram => ("El primer tranvía de carga", "freight tram"),
        VehicleKind::Tram => ("El primer tranvía de pasajeros", "passenger tram"),
    };
    match locale {
        Locale::Es => format!("¡{es} llega a {name}!"),
        Locale::En => format!("First {en} arrives at {name}!"),
    }
}

fn date_label(item: &NewsItem, locale: Locale) -> String {
    let (year, month, day) = calendar_ymd_from_day_index(item.calendar_day);
    if locale == Locale::Es {
        let name = [
            "Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic",
        ][usize::from(month)];
        return format!("{day} {name} {year}");
    }
    let suffix = match day {
        1 | 21 | 31 => "st",
        2 | 22 => "nd",
        3 | 23 => "rd",
        _ => "th",
    };
    let name = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][usize::from(month)];
    format!("{day}{suffix} {name} {year}")
}

#[derive(SystemParam)]
pub(crate) struct PaperAssets<'w> {
    prefs: Option<Res<'w, ClientPreferences>>,
    images: Option<ResMut<'w, Assets<Image>>>,
    materials: Option<ResMut<'w, Assets<PressPhoto>>>,
    real: Option<Res<'w, Time<Real>>>,
}

impl PaperAssets<'_> {
    pub(super) fn elapsed_ms(&self, dt: f32) -> f32 {
        self.real.as_deref().map_or(dt, Time::delta_secs) * 1000.0
    }

    pub(super) fn spawn(
        &mut self,
        commands: &mut Commands,
        item: &NewsItem,
        state: &GameState,
    ) -> PopupState {
        let NewsReference::Arrival { vehicle, .. } = item.reference else {
            unreachable!()
        };
        let locale = self
            .prefs
            .as_deref()
            .map(ClientPreferences::locale)
            .unwrap_or_default();
        let color_year = self.prefs.as_deref().map_or(2000, |p| p.coloured_news_year);
        let color = calendar_ymd_from_day_index(item.calendar_day).0 >= color_year;
        let first_line = if locale == Locale::En {
            "Citizens celebrate . . ."
        } else {
            "Los ciudadanos celebran . . ."
        };
        let title = format!("{first_line}\n{}", headline(item, state, locale));
        let (data, h) = press::raster(&title, &date_label(item, locale));
        let height = h as f32;
        let width = press::WIDTH as f32;
        let mut paper = Image::new(
            Extent3d {
                width: press::WIDTH as u32,
                height: h as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        paper.sampler = ImageSampler::nearest();
        let mut scene = Image::new_target_texture(
            PREVIEW_WIDTH,
            PREVIEW_HEIGHT,
            TextureFormat::Rgba8UnormSrgb,
            None,
        );
        scene.sampler = ImageSampler::nearest();
        let mut add = |img| {
            self.images
                .as_deref_mut()
                .map(|images| images.add(img))
                .unwrap_or_default()
        };
        let paper = add(paper);
        let scene = add(scene);
        let material = self
            .materials
            .as_deref_mut()
            .map(|materials| {
                materials.add(PressPhoto {
                    scene: scene.clone(),
                    settings: Vec4::splat(if color { 1.0 } else { 0.0 }),
                })
            })
            .unwrap_or_default();
        let entity = commands
            .spawn((
                NewsPopupRoot,
                BuildMenuUi,
                GlobalZIndex(STATUS_BAR_Z - 1),
                Node {
                    position_type: PositionType::Absolute,
                    left: percent(50),
                    margin: UiRect::left(px(-width / 2.0)),
                    bottom: px(-height),
                    width: px(width),
                    height: px(height),
                    ..default()
                },
                ImageNode::new(paper),
            ))
            .with_children(|root| {
                root.spawn((
                    UiButton,
                    NewsPopupFocusButton,
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(width),
                        height: px(height),
                        ..default()
                    },
                ));
                root.spawn((
                    UiButton,
                    NewsPopupCloseButton,
                    Node {
                        position_type: PositionType::Absolute,
                        width: px(16),
                        height: px(14),
                        left: px(1),
                        top: px(1),
                        ..default()
                    },
                ));
                root.spawn((
                    UiButton,
                    MaterialNode(material),
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(2),
                        bottom: px(2),
                        width: px(PREVIEW_WIDTH as f32),
                        height: px(PREVIEW_HEIGHT as f32),
                        ..default()
                    },
                ));
            })
            .id();
        // Do not parent the camera to a UI transform. Own it via a linked
        // relationship so closing the paper also frees the render target.
        commands.spawn((
            Camera2d,
            Msaa::Off,
            MapPreviewCamera,
            NewsCamera(vehicle),
            PaperOwner(entity),
            Camera {
                order: -6,
                clear_color: ClearColorConfig::Custom(Color::BLACK),
                ..default()
            },
            RenderTarget::from(scene),
            Transform::default(),
        ));
        PopupState {
            item_id: item.id,
            entity,
            bottom: -height,
            target_bottom: STATUS_BAR_HEIGHT,
            hold_remaining_ms: DURATION_MS,
            sliding_in: true,
            paper_height: Some(height),
        }
    }
}

#[derive(Component)]
#[relationship(relationship_target = PaperCamera)]
struct PaperOwner(Entity);

#[derive(Component)]
#[relationship_target(relationship = PaperOwner, linked_spawn)]
struct PaperCamera(Vec<Entity>);

pub(super) fn advance(popup: &mut PopupState, height: f32, delta_ms: f32) -> bool {
    popup.hold_remaining_ms -= delta_ms;
    let steps = ((DURATION_MS - popup.hold_remaining_ms) / 21.0).floor();
    popup.bottom = (-height + 2.0 * steps).min(popup.target_bottom);
    popup.sliding_in = popup.bottom < popup.target_bottom;
    popup.hold_remaining_ms <= 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn news_camera_keeps_the_same_physical_pixel_across_render_frames() {
        use openttdrs_core::{DIR_SW, TileCoord, TileKind, Vehicle};
        let mut sim = SimWorld::network_client_placeholder();
        sim.state.map = openttdrs_core::Map::new_flat(8, 8, 0);
        let pos = TileCoord::new(3, 3);
        let mut v = Vehicle::new(7, VehicleKind::Train, pos, TileCoord::new(4, 3));
        v.direction = DIR_SW;
        v.cur_speed = 80;
        v.rail_pixel = 8;
        v.progress = 80;
        sim.state.vehicles.push(v);
        assert!(sim.state.map.set_kind(pos, TileKind::Station).is_ok());
        let at = vehicle_position(&sim, 7, 0.0);
        assert_eq!(at, Some(Vec2::new(0.0, -112.0)));
        assert_eq!(vehicle_position(&sim, 7, 0.99), at);
        assert_eq!(vehicle_position(&sim, 8, 0.0), None);
    }

    #[test]
    fn newspaper_slides_in_real_time_and_expires_without_an_extra_hold() {
        let mut popup = PopupState {
            item_id: 1,
            entity: Entity::PLACEHOLDER,
            bottom: -132.0,
            target_bottom: STATUS_BAR_HEIGHT,
            hold_remaining_ms: DURATION_MS,
            sliding_in: true,
            paper_height: Some(132.0),
        };
        assert!(!advance(&mut popup, 132.0, 20.0));
        assert_eq!(popup.bottom, -132.0);
        assert!(!advance(&mut popup, 132.0, 1.0));
        assert_eq!(popup.bottom, -130.0);
        assert!(!advance(&mut popup, 132.0, 2_000.0));
        assert_eq!(popup.bottom, STATUS_BAR_HEIGHT);
        assert!(!popup.sliding_in);
        assert!(!advance(&mut popup, 132.0, DURATION_MS - 2_022.0));
        assert!(advance(&mut popup, 132.0, 1.0));
    }
}
