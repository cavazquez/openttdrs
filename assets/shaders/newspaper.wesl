import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var<uniform> settings: vec4<f32>;

@fragment
fn fragment(input: UiVertexOutput) -> @location(0) vec4<f32> {
    let size = textureDimensions(scene);
    let pos = min(vec2<u32>(input.uv * vec2<f32>(size)), size - vec2<u32>(1u));
    let linear = max(textureLoad(scene, vec2<i32>(pos), 0).rgb, vec3<f32>(0.0));
    let rgb = round(255.0 * select(1.055 * pow(linear, vec3<f32>(1.0/2.4)) - 0.055,
                                  linear * 12.92, linear <= vec3<f32>(0.0031308)));
    // 32bpp_base.hpp MakeGrey and 32bpp_anim.cpp PALETTE_TO_TRANSPARENT.
    let grey = floor(dot(rgb, vec3<f32>(19595.0, 38470.0, 7471.0)) / 65536.0);
    let ink = select(vec3<f32>(grey), floor(rgb * (154.0 / 256.0)), settings.x > 0.5) / 255.0;
    let result = select(pow((ink + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)),
                        ink / 12.92, ink <= vec3<f32>(0.04045));
    return vec4<f32>(result, 1.0);
}
