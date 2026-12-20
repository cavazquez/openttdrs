//! Inicialización de la ventana de vista del vehículo (setup, spawn helpers).

use crate::ui::interaction::{UiButton, UiInteraction};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::text::EditableText;
use bevy::ui::widget::ImageNode;

use crate::render::{MapPreviewCamera, WORLD_CAMERA_FAR, WORLD_CAMERA_NEAR};
use crate::ui::floating_window::{
    FloatingWindowId, TITLE_CRIMSON, WINDOW_TEXT, WindowKey, spawn_floating_window_keyed,
    window_text_font,
};
use crate::ui::font::UiFontRole;
use crate::ui::toolbar::{BuildMenuUi, ToolbarTooltipTarget};
use crate::ui::vehicle_chain::{MAX_VEHICLE_CHAIN_SLOTS, VehicleChainSlot};

use super::{
    BTN_BG, BTN_BORDER, CONSIST_STRIP_MAX_UNITS, CONSIST_UNIT_SPRITE_H, CONSIST_UNIT_SPRITE_W,
    ICON_BTN, ICON_IMG, PLACEHOLDER_SPRITE, PREVIEW_SCALE, PREVIEW_TEX_H, PREVIEW_TEX_W,
    STATUS_STOPPED, VehicleConsistUnitSprite, VehicleWindowButton, VehicleWindowPreviewCamera,
    VehicleWindowRefitOnly, VehicleWindowRenameButton, VehicleWindowRenameInput,
    VehicleWindowRenameRow, VehicleWindowStatusText, VehicleWindowToggleText,
    VehicleWindowTrainOnly,
};

const BASE_POS: Vec2 = Vec2::new(720.0, 148.0);
const SLOT_OFFSET: Vec2 = Vec2::new(40.0, 40.0);

pub(crate) fn setup_vehicle_window(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    asset_server: Res<AssetServer>,
) {
    let asset_server = &*asset_server;
    let image = Image::new_target_texture(
        PREVIEW_TEX_W,
        PREVIEW_TEX_H,
        TextureFormat::Rgba8UnormSrgb,
        None,
    );
    let rt_handle = images.add(image);

    // Una sola cámara de preview: sigue al vehículo enfocado (#242).
    commands.spawn((
        Camera2d,
        Msaa::Off,
        MapPreviewCamera,
        VehicleWindowPreviewCamera,
        Camera {
            order: -3,
            is_active: false,
            // El exterior del mapa debe coincidir con la cámara principal.
            clear_color: ClearColorConfig::Custom(Color::BLACK),
            ..default()
        },
        RenderTarget::from(rt_handle.clone()),
        Transform::default(),
        Projection::Orthographic(OrthographicProjection {
            scale: PREVIEW_SCALE,
            // La cámara sigue al tren en z=999. La proyección 2D por defecto
            // recorta el suelo en z=-100 y deja las vías sobre el fondo.
            near: WORLD_CAMERA_NEAR,
            far: WORLD_CAMERA_FAR,
            ..OrthographicProjection::default_2d()
        }),
    ));

    for slot in 0..MAX_VEHICLE_CHAIN_SLOTS {
        let slot_u8 = slot as u8;
        let pos = BASE_POS + SLOT_OFFSET * slot as f32;
        let (root, content) = spawn_floating_window_keyed(
            &mut commands,
            asset_server,
            WindowKey {
                class: FloatingWindowId::Vehicle,
                instance: 0,
            },
            "Vehículo",
            TITLE_CRIMSON,
            pos,
            280.0,
        );
        commands.entity(root).insert(VehicleChainSlot(slot_u8));
        spawn_vehicle_window_content(
            &mut commands,
            content,
            asset_server,
            rt_handle.clone(),
            slot_u8,
        );
    }
}

fn spawn_vehicle_window_content(
    commands: &mut Commands,
    content: Entity,
    asset_server: &AssetServer,
    rt_handle: Handle<Image>,
    slot: u8,
) {
    let chain_slot = VehicleChainSlot(slot);
    commands.entity(content).with_children(|panel| {
        // Slot 0 comparte el RT de la cámara; slot 1 usa placeholder (misma RT también OK).
        let preview_image = if slot == 0 {
            rt_handle
        } else {
            asset_server.load::<Image>(PLACEHOLDER_SPRITE)
        };
        panel.spawn((
            ImageNode::new(preview_image),
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(PREVIEW_TEX_H as f32),
                flex_grow: 1.0,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BorderColor::all(Color::srgb(0.13, 0.10, 0.07)),
            BuildMenuUi,
        ));
        panel
            .spawn(Node {
                width: Val::Percent(100.0),
                height: Val::Px(CONSIST_UNIT_SPRITE_H + 2.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(1.0),
                margin: UiRect::bottom(Val::Px(2.0)),
                overflow: Overflow::clip(),
                ..default()
            })
            .with_children(|strip| {
                for unit_idx in 0..CONSIST_STRIP_MAX_UNITS {
                    strip.spawn((
                        VehicleConsistUnitSprite { unit_idx },
                        chain_slot,
                        ImageNode::new(asset_server.load::<Image>(PLACEHOLDER_SPRITE)),
                        Node {
                            width: Val::Px(CONSIST_UNIT_SPRITE_W),
                            height: Val::Px(CONSIST_UNIT_SPRITE_H),
                            display: Display::None,
                            ..default()
                        },
                    ));
                }
            });
        panel.spawn((
            VehicleWindowStatusText,
            chain_slot,
            Text::new(""),
            window_text_font(asset_server, UiFontRole::Caption),
            TextColor(STATUS_STOPPED),
            BackgroundColor(Color::srgb(0.18, 0.15, 0.10)),
            Node {
                width: Val::Percent(100.0),
                min_height: Val::Px(16.0),
                padding: UiRect::all(Val::Px(3.0)),
                margin: UiRect::bottom(Val::Px(2.0)),
                ..default()
            },
        ));
        panel
            .spawn((
                VehicleWindowRenameRow,
                chain_slot,
                Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(4.0),
                    align_items: AlignItems::Center,
                    display: Display::None,
                    margin: UiRect::bottom(Val::Px(2.0)),
                    ..default()
                },
                BuildMenuUi,
            ))
            .with_children(|row| {
                row.spawn((
                    VehicleWindowRenameInput,
                    chain_slot,
                    EditableText::new(""),
                    window_text_font(asset_server, UiFontRole::Caption),
                    TextColor(WINDOW_TEXT),
                    Node {
                        flex_grow: 1.0,
                        height: Val::Px(22.0),
                        padding: UiRect::horizontal(Val::Px(4.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor::all(BTN_BORDER),
                ));
                spawn_rename_action(
                    row,
                    asset_server,
                    VehicleWindowRenameButton::Apply,
                    "Guardar",
                );
                spawn_rename_action(
                    row,
                    asset_server,
                    VehicleWindowRenameButton::Cancel,
                    "Cancelar",
                );
            });
        // Toolbar de iconos (#174).
        panel
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(2.0),
                flex_wrap: FlexWrap::Wrap,
                row_gap: Val::Px(2.0),
                ..default()
            })
            .with_children(|row| {
                spawn_vehicle_icon(
                    row,
                    asset_server,
                    VehicleWindowButton::ToggleRunning,
                    "text:▶",
                    "Iniciar / Detener",
                    true,
                    slot,
                );
                spawn_vehicle_icon(
                    row,
                    asset_server,
                    VehicleWindowButton::Orders,
                    "assets/opengfx/tiles/toolbar_rail_station.png",
                    "Órdenes",
                    false,
                    slot,
                );
                spawn_vehicle_icon(
                    row,
                    asset_server,
                    VehicleWindowButton::Timetable,
                    "text:◷",
                    "Horario",
                    false,
                    slot,
                );
                spawn_vehicle_icon(
                    row,
                    asset_server,
                    VehicleWindowButton::GotoDepot,
                    "assets/opengfx/tiles/toolbar_rail_depot.png",
                    "Enviar al depósito",
                    false,
                    slot,
                );
                spawn_vehicle_icon(
                    row,
                    asset_server,
                    VehicleWindowButton::CenterOrder,
                    "assets/opengfx/tiles/toolbar_rail_waypoint.png",
                    "Ir a orden activa",
                    false,
                    slot,
                );
                spawn_vehicle_icon(
                    row,
                    asset_server,
                    VehicleWindowButton::CenterCamera,
                    "assets/opengfx/tiles/ui_terraform_up.png",
                    "Centrar cámara",
                    false,
                    slot,
                );
                spawn_vehicle_icon(
                    row,
                    asset_server,
                    VehicleWindowButton::Details,
                    "assets/opengfx/tiles/ui_settings.png",
                    "Detalles",
                    false,
                    slot,
                );
                spawn_vehicle_icon(
                    row,
                    asset_server,
                    VehicleWindowButton::Rename,
                    "text:Aa",
                    "Renombrar",
                    false,
                    slot,
                );
                for (action, icon, tooltip) in [
                    (VehicleWindowButton::TurnAround, "text:↺", "Dar la vuelta"),
                    (VehicleWindowButton::ForceProceed, "text:»", "Forzar paso"),
                    (VehicleWindowButton::Refit, "text:↔", "Refit carga"),
                ] {
                    spawn_vehicle_icon(row, asset_server, action, icon, tooltip, false, slot);
                }
            });
    });
}

fn spawn_rename_action(
    parent: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    action: VehicleWindowRenameButton,
    label: &'static str,
) {
    parent
        .spawn((
            UiButton,
            action,
            Node {
                width: Val::Px(66.0),
                height: Val::Px(24.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(1.0)),
                ..default()
            },
            BackgroundColor(BTN_BG),
            BorderColor::all(BTN_BORDER),
            UiInteraction::default(),
            BuildMenuUi,
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                window_text_font(asset_server, UiFontRole::Caption),
                TextColor(Color::srgb(0.92, 0.88, 0.72)),
            ));
        });
}

fn spawn_vehicle_icon(
    parent: &mut ChildSpawnerCommands,
    asset_server: &AssetServer,
    action: VehicleWindowButton,
    icon: &str,
    tip: &'static str,
    is_toggle: bool,
    slot: u8,
) {
    let mut button = parent.spawn((
        UiButton,
        action,
        ToolbarTooltipTarget { text: tip },
        Node {
            width: Val::Px(ICON_BTN),
            height: Val::Px(ICON_BTN),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(Val::Px(1.0)),
            ..default()
        },
        BackgroundColor(BTN_BG),
        BorderColor::all(BTN_BORDER),
        UiInteraction::default(),
        BuildMenuUi,
    ));
    match action {
        VehicleWindowButton::TurnAround | VehicleWindowButton::ForceProceed => {
            button.insert((VehicleWindowTrainOnly, VehicleChainSlot(slot)));
        }
        VehicleWindowButton::Refit => {
            button.insert((VehicleWindowRefitOnly, VehicleChainSlot(slot)));
        }
        _ => {}
    }
    button.with_children(|btn| {
        if let Some(label) = icon.strip_prefix("text:") {
            let mut text = btn.spawn((
                Text::new(label),
                TextFont {
                    font_size: FontSize::Px(ICON_IMG + 2.0),
                    ..default()
                },
                TextColor(Color::srgb(0.96, 0.92, 0.78)),
            ));
            if is_toggle {
                text.insert((VehicleWindowToggleText, VehicleChainSlot(slot)));
            }
        } else {
            btn.spawn((
                ImageNode::new(asset_server.load::<Image>(icon.to_string())),
                Node {
                    width: Val::Px(ICON_IMG),
                    height: Val::Px(ICON_IMG),
                    ..default()
                },
            ));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn vehicle_preview_keeps_world_depth_and_black_outside_the_map() -> Result<(), String> {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(AssetPlugin::default())
            .init_asset::<Image>()
            .init_asset::<Font>();
        let world = app.world_mut();
        world
            .run_system_once(setup_vehicle_window)
            .map_err(|error| error.to_string())?;
        let mut cameras =
            world.query_filtered::<(&Camera, &Projection), With<VehicleWindowPreviewCamera>>();
        let (camera, projection) = cameras.single(world).map_err(|error| error.to_string())?;
        assert!(
            matches!(camera.clear_color, ClearColorConfig::Custom(color) if color == Color::BLACK)
        );
        let Projection::Orthographic(projection) = projection else {
            panic!("el visor de vehículo debe ser ortográfico");
        };
        assert_eq!(projection.near, WORLD_CAMERA_NEAR);
        assert_eq!(projection.far, WORLD_CAMERA_FAR);
        Ok(())
    }
}
