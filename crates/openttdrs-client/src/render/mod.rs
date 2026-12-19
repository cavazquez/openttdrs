//! Tipos y helpers para construir la capa visual del mapa.

mod action5_newgrf;
mod airport_radar_anim;
mod animation_gate;
mod assets;
mod atlas;
mod bubble;
mod catenary_newgrf;
mod company_recolor;
mod components;
mod disaster_craft;
pub(crate) mod effect_fx;
mod effect_vehicle;
mod fizzy_drink;
mod grid;
mod house_lift_anim;
pub(crate) mod house_newgrf;
mod house_viewport_sort;
mod industry_anim;
mod industry_draw_proc;
pub(crate) mod industry_newgrf;
mod label_spatial_index;
mod lighthouse_anim;
pub(crate) mod newgrf_cache;
pub(crate) mod object_newgrf;
mod pixel_sprite;
mod radio_blink;
mod rail_glass_compositor;
mod refinery_fire;
mod road_newgrf;
mod shore_newgrf;
mod sign_labels;
mod signal_newgrf;
mod smoke;
mod station_labels;
mod station_newgrf;
mod tile_anims;
mod tiles;
mod town_labels;
mod train_smoke;
mod vehicles;
mod viewport;
// La captura de bounds/children de todos los spawners se integra por etapas;
// el port puro ya se prueba contra la semántica de `ViewportSortParentSprites`.
#[allow(dead_code)]
pub(crate) mod viewport_sort;
mod water;
mod world;

pub(crate) use pixel_sprite::install_pixel_sprite_renderer;
pub(crate) mod world_draw_trace;

pub(crate) use airport_radar_anim::{AirportStationAnim, AirportStationAnimPlugin};
pub(crate) use animation_gate::{
    PaletteAnimationClock, PaletteAnimationClockPlugin, palette_animation_phase,
    palette_animation_phase_reverse, palette_animations_should_run,
};
pub(crate) use assets::{OverviewRenderAssets, WorldAssets};
pub(crate) use atlas::{AtlasSprite, TileAtlas};
pub(crate) use bubble::{BubbleEffectPlugin, BubbleSpawnQueue};
pub(crate) use company_recolor::{
    CompanyColoredSprites, sprite_from_atlas_or_company_colour,
    sprite_from_atlas_or_company_white_colour, sprite_from_atlas_or_industry_palette,
    sprite_from_company_or_asset,
};
pub(crate) use components::{
    FizzyDrinkAnimFrames, IndustryPreviewCamera, LighthouseAnimFrames, MapDynamicVisual,
    MapLabelLod, MapLabelText, MapPreviewCamera, MapSpriteBatches, MapTileChunk, MapVisualLayer,
    PrimaryGameCamera, RadioBlinkAnimFrames, RefineryFireAnimFrames, ShoreTile, WaterAnimFrames,
    WaterAtlasAnimation, WaterTile,
};
pub(crate) use disaster_craft::DisasterCraftPlugin;
pub(crate) use effect_fx::EffectVehiclePlugin;
pub(crate) use effect_vehicle::EffectVehicleFrames;
pub(crate) use fizzy_drink::{FizzyDrinkAnim, FizzyDrinkAnimPlugin};
pub(crate) use grid::{RenderGrid, TileRenderContext};
pub(crate) use house_lift_anim::{
    HOUSE_LIFT_SCREEN_X, HOUSE_LIFT_SCREEN_Y, HouseLiftAnim, HouseLiftAnimPlugin,
    house_sprite_has_lift,
};
pub(crate) use house_viewport_sort::{
    EMPTY_BOUNDING_BOX_SPRITE_ID, ViewportSortableChild, ViewportSortableChildDepthWindows,
    ViewportSortableParent, ViewportSortablePromotableChild, ViewportSortableSegmentedChild,
    ViewportSortableSegmentedSource, sort_viewport_sortable_parents,
    sync_viewport_sortable_children, viewport_insertion_key, viewport_source_depth,
};
pub(crate) use industry_anim::{
    IndustryBuildingAnim, IndustryBuildingAnimPlugin, IndustryOverlayContext, industry_anim_phase,
    spawn_industry_anim_layer,
};
pub(crate) use industry_draw_proc::{IndustryDrawProcPlugin, spawn_industry_draw_proc_overlays};
pub(crate) use label_spatial_index::{MapLabelCandidates, MapLabelSpatialIndex};
pub(crate) use lighthouse_anim::{LighthouseAnim, LighthouseAnimPlugin};
pub(crate) use radio_blink::{RADIO_BLINK_FRAME_COUNT, RadioBlinkAnim, RadioBlinkAnimPlugin};
pub(crate) use rail_glass_compositor::{
    MapSpriteTraceRequest, RAIL_GLASS_RENDER_LAYER, RailGlassCompositorPlugin, RailGlassMaskProxy,
    RailGlassMaskSource, RailGlassPostProcessSettings,
};
pub(crate) use refinery_fire::{RefineryFireAnim, RefineryFireAnimPlugin};
pub(crate) use sign_labels::SignLabel;
pub(crate) use smoke::{
    ChimneySmokeFrames, CopperMineSmokeFrames, GFX_COPPER_MINE_CHIMNEY, GFX_POWERPLANT_CHIMNEY,
    IndustrySmokePlugin, spawn_chimney_smoke, spawn_copper_mine_smoke,
};
pub(crate) use station_labels::StationLabel;
pub(crate) use tile_anims::TileAnimPlugin;
pub(crate) use town_labels::{TownLabel, town_id_at_label_pos};
pub(crate) use train_smoke::TrainSmokePlugin;

pub(crate) use action5_newgrf::NewGrfAction5SpriteCache;
pub(crate) use catenary_newgrf::{
    CatenarySpriteAnchor, NewGrfCatenarySpriteCache, catenary_sprite_anchor,
    catenary_sprite_center, catenary_sprite_horizontal_crop, tramway_bridge_sprite,
};
pub(crate) use house_newgrf::NewGrfHouseSpriteCache;
pub(crate) use industry_newgrf::NewGrfIndustrySpriteCache;
pub(crate) use object_newgrf::NewGrfObjectSpriteCache;
pub(crate) use road_newgrf::NewGrfRoadSpriteCache;
pub(crate) use road_newgrf::{road_newgrf_view_index, specific_sprite_for_tile};
pub(crate) use shore_newgrf::NewGrfShoreSpriteCache;
pub(crate) use signal_newgrf::NewGrfSignalSpriteCache;
pub(crate) use station_newgrf::NewGrfStationSpriteCache;
pub(crate) use tiles::{
    BridgeRampGround, HouseSpawnResources, PillarHalf, TramwayDepotAction5,
    bridge_foundation_decision_at, bridge_ramp_catenary_slope, bridge_ramp_catenary_world_z_delta,
    bridge_ramp_ground_kind, canal_dike_slots, canal_feature_sprite_for_preview,
    catenary_local_z_delta, flush_map_batches, forced_leveled_foundation_decision_at,
    leveled_foundation_overlay_pos, pillar_ground_heights, pillar_half_crop, pillar_segments,
    push_forest_tree, push_water_tile_with_action5, river_edge_slots, river_edge_sprite_offset,
    river_slope_sprite_index, road_stop_blocks_bridge_pillars,
    spawn_bridge_middle_with_road_types_and_stations,
    spawn_generic_land_tile_with_objects_and_water, spawn_house_tile,
    spawn_industry_tile_with_world, spawn_rail_tile, spawn_road_tile,
    spawn_station_tile_with_world_and_road_types,
    spawn_transport_object_tile_with_road_types_and_tramway_action5_and_airport_overrides,
    spawn_void_tile,
};
pub(crate) use vehicles::{
    AircraftRotorSprite, AircraftShadowSprite, ConsistUnitSprite, NewGrfTrainSpriteCache,
    NewGrfVehicleLayer, TruckHandles, VEHICLE_IMAGE_TYPE_IN_DEPOT, VEHICLE_IMAGE_TYPE_IN_DETAILS,
    VEHICLE_IMAGE_TYPE_IN_LIST, VehicleCargoLabel, VehicleIndex, VehicleRenderPlugin,
    VehicleSprite, aircraft_rotor_preview_layers, pick_vehicle_id_at_world,
    pick_vehicle_id_at_world_with_newgrf, vehicle_draw_anchor_from_pose,
    vehicle_pose_for_construction, vehicle_preview_layers, vehicle_preview_livery_colours,
    vehicle_side_layers_for_sim_with_image_type, vehicle_sprite_pos_at_with_catalog,
    vehicle_world_position_with_catalog, vehicle_world_position_with_newgrf,
};
pub(crate) use viewport::{
    ABSOLUTE_MAX_ORTHO_SCALE, MIN_ORTHO_SCALE, TileViewportBounds, chunk_tile_bounds,
    chunks_in_bounds, clamp_ortho_scale, large_map_viewport_cull_enabled,
};
pub(crate) use water::WaterAnimationPlugin;
pub(crate) use water::water_anim_frames_from_assets;
pub(crate) use world::{
    LoadedMapTileChunks, MapTileSpawnViewport, RemapMapVisualsPending, WORLD_CAMERA_FAR,
    WORLD_CAMERA_NEAR, WorldRenderPlugin, initial_map_camera_pose, request_map_visual_remap,
    request_map_visual_remap_with_labels, spawn_intro_map_render,
};
