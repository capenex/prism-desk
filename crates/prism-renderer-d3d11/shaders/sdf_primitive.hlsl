// Prism-Desk Single-Pass Instanced SDF Shader (sdf_primitive.hlsl)
// 在单次 Instanced DrawCall 中完成：
// 1. 任意四角独立圆角矩形 (sdRoundedBox)
// 2. 物理整数像素对齐的 1px 抗锯齿内描边
// 3. 高斯近似柔和投影衰减 (Analytical Soft Shadow)
// 4. 胶囊抗锯齿线段 (sdSegment，供 ShaderCanvas 实时阻尼波形与矢量图标直绘)
// 5. 逐实例像素级裁剪框 (clip_ltrb，彻底避免 Scissor 切换打断合批)
// 6. 局部鼠标穿透镂空孔洞遮罩与 Win10 模拟圆角遮罩
// 全程在线性光强空间 + 预乘 Alpha (Linear RGB + Premultiplied Alpha) 内运算！

cbuffer SceneGlobals : register(b0)
{
    float2 viewport_size;
    float  window_corner_radius;
    float  enable_srgb_manual_encode;
    float4 punch_hole_ltrb;    // (left, top, right, bottom)
    float4 punch_hole_params;  // x = radius_px, y = active (1.0 / 0.0), z/w = reserved
    float4 cursor_params;      // xy = physical mouse px, z = active (1.0 / 0.0), w = reserved
    float4 click_pulse_params; // xy = origin px, z = progress (0..1), w = strength
    float4 click_pulse_color;  // rgb = linear color, a = active (1.0 / 0.0)
    float4 optical_params;     // x = saturation_boost, y = refraction_scale, z = contrast_boost, w = curved_glass (0..1.5)
    float4 fluid_params;       // x = fluid_time_secs, y = fluid_intensity (0..2), z = live_capture (1/0), w = fluid_field_active (1/0)
    float4 aurora_fx_params;   // x = kp_index (0..1), y = aurora_hdr (1/0), z = aurora_mood (0/1/2), w = aurora_mesh (0..1.5)
};

cbuffer MetaballFieldCb : register(b2)
{
    float4 metaball_meta;     // x = count (0..6), y = smooth_k_px, z = tension (0..1), w = reserved
    float4 metaball_orbs[6];  // xy = center_px, zw = radius_px (rx, ry)
};

Texture2D<float4> g_blurred_backdrop : register(t0);
Texture2D<float4> g_sharp_backdrop   : register(t1);
Texture2D<float4> g_fluid_field      : register(t2);
SamplerState      g_linear_sampler   : register(s0);

struct VSInput
{
    // Per-vertex unit quad [0, 1]^2 (Slot 0)
    float2 quad_uv      : POSITION0;

    // Per-instance attributes (Slot 1)
    float4 rect_ltrb    : TEXCOORD0; // Mode 0: (L, T, R, B), Mode 1: (x0, y0, x1, y1)
    float4 clip_ltrb    : TEXCOORD1; // Scissor clip in physical pixels
    float4 radii        : TEXCOORD2; // Mode 0: (tl, tr, br, bl), Mode 1: (half_thickness, 0, 0, 0)
    float4 fill_top     : TEXCOORD3; // Premultiplied Linear RGBA
    float4 fill_bottom  : TEXCOORD4; // Premultiplied Linear RGBA
    float4 border_color : TEXCOORD5; // Premultiplied Linear RGBA
    float4 shadow_color : TEXCOORD6; // Premultiplied Linear RGBA
    float4 params       : TEXCOORD7; // (border_width_px, shadow_blur_px, shadow_offset_y_px, mode)
    float4 glass_params : TEXCOORD8; // (glass_strength, specular_rim, grain_strength, hover_sheen)
};

struct PSInput
{
    float4 position     : SV_POSITION;
    float2 pixel_pos    : TEXCOORD0;
    nointerpolation float4 rect_ltrb    : TEXCOORD1;
    nointerpolation float4 clip_ltrb    : TEXCOORD2;
    nointerpolation float4 radii        : TEXCOORD3;
    nointerpolation float4 fill_top     : TEXCOORD4;
    nointerpolation float4 fill_bottom  : TEXCOORD5;
    nointerpolation float4 border_color : TEXCOORD6;
    nointerpolation float4 shadow_color : TEXCOORD7;
    nointerpolation float4 params       : TEXCOORD8;
    nointerpolation float4 glass_params : TEXCOORD9;
};

float sd_rounded_box(float2 p, float2 half_b, float4 r)
{
    // r = (tl, tr, br, bl)
    float2 rx = (p.x > 0.0) ? float2(r.y, r.z) : float2(r.x, r.w);
    float rad = (p.y > 0.0) ? rx.y : rx.x;
    rad = min(rad, min(half_b.x, half_b.y));
    float2 q = abs(p) - half_b + rad;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - rad;
}

float2 sd_rounded_box_normal(float2 rel, float2 half_b, float4 r)
{
    float dx = sd_rounded_box(rel + float2(0.5, 0.0), half_b, r)
             - sd_rounded_box(rel - float2(0.5, 0.0), half_b, r);
    float dy = sd_rounded_box(rel + float2(0.0, 0.5), half_b, r)
             - sd_rounded_box(rel - float2(0.0, 0.5), half_b, r);
    float2 g = float2(dx, dy);
    float gl = length(g);
    return (gl > 0.0001) ? (g / gl) : float2(0.0, 0.0);
}

float sd_segment(float2 p, float2 a, float2 b)
{
    float2 pa = p - a;
    float2 ba = b - a;
    float denom = max(dot(ba, ba), 0.0001);
    float h = saturate(dot(pa, ba) / denom);
    return length(pa - ba * h);
}

float hash_micro_grain(float2 px)
{
    float3 p3 = frac(float3(px.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.x + p3.y) * p3.z);
}

float3 linear_to_srgb3(float3 l)
{
    l = saturate(l);
    float3 lo = l * 12.92;
    float3 hi = 1.055 * pow(max(l, 0.00001), 1.0 / 2.4) - 0.055;
    return (l <= 0.0031308) ? lo : hi;
}

float3 srgb_to_linear3(float3 c)
{
    c = saturate(c);
    float3 lo = c / 12.92;
    float3 hi = pow(max((c + 0.055) / 1.055, 0.00001), 2.4);
    return (c <= 0.04045) ? lo : hi;
}

float3 apply_optical_grade(float3 lin_rgb, float sat_boost, float contrast_boost)
{
    if (abs(sat_boost - 1.0) < 0.001 && abs(contrast_boost - 1.0) < 0.001)
        return saturate(lin_rgb);
    float3 s = linear_to_srgb3(lin_rgb);
    s = saturate((s - 0.5) * contrast_boost + 0.5);
    float lum = dot(s, float3(0.2126, 0.7152, 0.0722));
    s = saturate(lerp(lum.xxx, s, sat_boost));
    return srgb_to_linear3(s);
}

float2 apply_curved_display_uv(float2 uv, float curved)
{
    if (curved <= 0.001)
        return uv;
    float c = clamp(curved, 0.0, 1.5);
    float2 ndc = uv * 2.0 - 1.0;

    // 与 glass_backdrop.hlsl 完全一致的 2.5D 瀑布屏边缘弧面卷折映射
    float ex = saturate((abs(ndc.x) - 0.66) / 0.34);
    float ey = saturate((abs(ndc.y) - 0.78) / 0.22);
    float wx = pow(ex, 2.75);
    float wy = pow(ey, 2.75);

    float sx = (1.0 - 0.165 * c) + c * (0.135 * wx + 0.030 * wy);
    float sy = (1.0 - 0.155 * c) + c * (0.095 * wx + 0.060 * wy);
    return saturate(float2(ndc.x * sx, ndc.y * sy) * 0.5 + 0.5);
}

float4 sample_sharp_linear(float2 uv, bool live_cap)
{
    float4 s = g_sharp_backdrop.SampleLevel(g_linear_sampler, uv, 0.0);
    if (!live_cap)
        return s;
    float a = saturate(s.a);
    float3 straight = (a > 0.001) ? saturate(s.rgb / a) : float3(0.0, 0.0, 0.0);
    return float4(srgb_to_linear3(straight), a);
}

float3 sample_live_soft(float2 uv, float2 inv_vp)
{
    float2 o = inv_vp * 1.55;
    float3 c = sample_sharp_linear(uv, true).rgb * 0.40;
    c += sample_sharp_linear(saturate(uv + float2( o.x,  o.y)), true).rgb * 0.15;
    c += sample_sharp_linear(saturate(uv + float2(-o.x,  o.y)), true).rgb * 0.15;
    c += sample_sharp_linear(saturate(uv + float2( o.x, -o.y)), true).rgb * 0.15;
    c += sample_sharp_linear(saturate(uv + float2(-o.x, -o.y)), true).rgb * 0.15;
    return c;
}

#include "liquid_raytrace.hlsli"
#include "ferrofluid.hlsli"
#include "widget_fx.hlsli"

float4 finalize_output(float4 pm_linear)
{
    if (enable_srgb_manual_encode > 0.5)
    {
        float a = saturate(pm_linear.a);
        float3 base_pm = min(pm_linear.rgb, a.xxx);
        float3 add_lin = max(pm_linear.rgb - a.xxx, 0.0);
        float3 base_out = (a > 0.00001) ? (linear_to_srgb3(base_pm / a) * a) : float3(0.0, 0.0, 0.0);
        float3 add_out = (max(add_lin.r, max(add_lin.g, add_lin.b)) > 0.00001)
            ? linear_to_srgb3(add_lin)
            : float3(0.0, 0.0, 0.0);
        return float4(saturate(base_out + add_out), a);
    }
    return pm_linear;
}

PSInput vs_main(VSInput input)
{
    PSInput o;
    float mode = input.params.w;

    float2 bbox_min;
    float2 bbox_max;
    if (mode > 0.5 && mode < 1.5)
    {
        // Capsule line segment
        float pad = input.radii.x + 2.5;
        bbox_min = min(input.rect_ltrb.xy, input.rect_ltrb.zw) - pad;
        bbox_max = max(input.rect_ltrb.xy, input.rect_ltrb.zw) + pad;
    }
    else
    {
        // Rounded rect + soft shadow expansion (+ generous margin for WidgetFxMode spikes / aurora halo / ink wash)
        float expand = max(input.params.y * 2.2 + abs(input.params.z), 1.5);
        if (mode >= 10.5)
        {
            float fx_pad = ((mode < 18.5) ? 16.0 : 13.0) * dpi_scale_rel();
            expand = max(expand, fx_pad);
        }
        bbox_min = input.rect_ltrb.xy - expand;
        bbox_max = input.rect_ltrb.zw + expand;
    }

    // Clamp expanded quad to clip rect to save fillrate
    bbox_min = max(bbox_min, input.clip_ltrb.xy);
    bbox_max = min(bbox_max, input.clip_ltrb.zw);
    if (bbox_max.x < bbox_min.x || bbox_max.y < bbox_min.y)
    {
        bbox_max = bbox_min;
    }

    float2 px = lerp(bbox_min, bbox_max, input.quad_uv);
    float2 ndc = float2(
        (px.x / max(viewport_size.x, 1.0)) * 2.0 - 1.0,
        1.0 - (px.y / max(viewport_size.y, 1.0)) * 2.0
    );

    o.position     = float4(ndc, 0.0, 1.0);
    o.pixel_pos    = px;
    o.rect_ltrb    = input.rect_ltrb;
    o.clip_ltrb    = input.clip_ltrb;
    o.radii        = input.radii;
    o.fill_top     = input.fill_top;
    o.fill_bottom  = input.fill_bottom;
    o.border_color = input.border_color;
    o.shadow_color = input.shadow_color;
    o.params       = input.params;
    o.glass_params = input.glass_params;
    return o;
}

float4 ps_main(PSInput input) : SV_TARGET
{
    float2 p = input.pixel_pos;

    // 1. Per-instance physical scissor clip
    if (p.x < input.clip_ltrb.x || p.x > input.clip_ltrb.z ||
        p.y < input.clip_ltrb.y || p.y > input.clip_ltrb.w)
    {
        discard;
    }

    // 2. Optional Win10 window outer rounded corner clip
    float win_mask = 1.0;
    if (window_corner_radius > 0.5)
    {
        float2 win_half = viewport_size * 0.5;
        float d_win = sd_rounded_box(p - win_half, win_half, window_corner_radius.xxxx);
        win_mask = saturate(0.5 - d_win);
        if (win_mask <= 0.001)
            discard;
    }

    float mode = input.params.w;
    bool is_fx_ferro     = (mode >= 10.5 && mode < 14.5);
    bool is_fx_aurora    = (mode >= 14.5 && mode < 18.5);
    bool is_fx_xuan_ink  = (mode >= 18.5 && mode < 22.5);
    bool is_fx_xuan_seal = (mode >= 22.5 && mode < 26.5);
    float fx_strength = is_fx_ferro
        ? saturate((mode >= 12.5) ? (mode - 13.0) : (mode - 11.0))
        : (is_fx_aurora
            ? saturate((mode >= 16.5) ? (mode - 17.0) : (mode - 15.0))
            : (is_fx_xuan_ink
                ? saturate((mode >= 20.5) ? (mode - 21.0) : (mode - 19.0))
                : (is_fx_xuan_seal ? saturate((mode >= 24.5) ? (mode - 25.0) : (mode - 23.0)) : 0.0)));

    bool is_ferro = (mode >= 8.5 && mode < 10.5);
    bool is_metaball = (mode >= 6.5 && mode < 10.5);
    bool is_liquid = (mode >= 2.5 && mode < 10.5);
    float liquid_lens = is_liquid
        ? saturate(is_ferro ? (mode - 9.0) : (is_metaball ? (mode - 7.0) : ((mode >= 4.5) ? (mode - 5.0) : (mode - 3.0))))
        : 0.0;
    bool immune_hole = (mode >= 1.9 && mode < 2.5)
        || (mode >= 4.5 && mode < 10.5)
        || (is_fx_ferro && mode >= 12.5)
        || (is_fx_aurora && mode >= 16.5)
        || (is_fx_xuan_ink && mode >= 20.5)
        || (is_fx_xuan_seal && mode >= 24.5);
    float4 out_pm = float4(0.0, 0.0, 0.0, 0.0);

    if (mode > 0.5 && mode < 1.5)
    {
        // Mode 1: Anti-aliased Capsule Line Segment
        float half_w = max(input.radii.x, 0.5);
        float d = sd_segment(p, input.rect_ltrb.xy, input.rect_ltrb.zw) - half_w;
        float cov = saturate(0.5 - d);
        float t = saturate((p.y - min(input.rect_ltrb.y, input.rect_ltrb.w)) /
                           max(abs(input.rect_ltrb.w - input.rect_ltrb.y), 1.0));
        out_pm = lerp(input.fill_top, input.fill_bottom, t) * cov;
    }
    else
    {
        // Mode 0 (Base UI), Mode 2 (Overlay), Mode 3..6 (Liquid), Mode 7..8 (Metaball), Mode 9..10 (Ferrofluid)
        float2 center = 0.5 * (input.rect_ltrb.xy + input.rect_ltrb.zw);
        float2 half_size = max(0.5 * (input.rect_ltrb.zw - input.rect_ltrb.xy), float2(0.0, 0.0));
        float local_char_r = min(half_size.x, half_size.y);
        float bridge_w = 0.0;
        float ds = dpi_scale_rel();
        float fluid_t = fluid_params.x;
        float fx_aux = 0.0;
        float fx_aux2 = 0.0;
        float d;
        if (is_metaball)
        {
            if (metaball_meta.x < 0.5)
                discard;
            d = is_ferro
                ? eval_ferrofluid_sdf(p, fluid_t, local_char_r, bridge_w)
                : eval_metaball_sdf(p, local_char_r, bridge_w);
            float max_reach = max(input.params.y * 2.35 + abs(input.params.z) + 4.0, 6.0);
            if (d > max_reach)
                discard;
        }
        else if (is_fx_ferro)
        {
            d = eval_ferro_widget_sdf(
                p, center, half_size, input.radii, fluid_t, fx_strength, cursor_params, ds, fx_aux, fx_aux2
            );
        }
        else
        {
            d = sd_rounded_box(p - center, half_size, input.radii);
            if (is_fx_xuan_ink)
                d = eval_xuan_ink_sdf(p, d, fx_strength, ds, fx_aux);
            else if (is_fx_xuan_seal)
                d = eval_xuan_seal_sdf(p, d, fx_strength, ds, fx_aux);
        }

        float flow_int = clamp(fluid_params.y, 0.0, 2.0);
        bool live_cap = (fluid_params.z > 0.5);
        bool fluid_field_active = (fluid_params.w > 0.5 && fluid_params.w < 1.5);
        float2 ptr_rel = (p - cursor_params.xy) / ds;
        float cursor_prox = (cursor_params.z > 0.5)
            ? exp(-dot(ptr_rel, ptr_rel) / (2.0 * 115.0 * 115.0))
            : 0.0;
        float local_flow = (is_liquid && liquid_lens > 0.005) ? (flow_int * (1.0 + cursor_prox * 0.55)) : 0.0;
        float3 fluid_wave = (local_flow > 0.001) ? eval_fluid_wave(p, fluid_t) : float3(0.0, 0.0, 0.0);

        // Surface-tension organic contour breathing (smooth spatial wave <= 0.80px * ds, AA-safe, zero flat-edge pinch)
        if (local_flow > 0.001)
        {
            float2 pr = p / ds;
            float e_wave = sin(pr.x * 0.022 + pr.y * 0.015 - fluid_t * 2.10) * 0.55
                         + cos(pr.x * 0.014 - pr.y * 0.024 + fluid_t * 1.65) * 0.45;
            d += clamp(e_wave * 0.52 * min(local_flow, 1.5) * liquid_lens, -0.80, 0.80) * ds;
        }

        bool opt_unset = (optical_params.x <= 0.001 && optical_params.y <= 0.001 && optical_params.z <= 0.001);
        float sat_boost = opt_unset ? 1.0 : clamp(optical_params.x, 0.70, 1.80);
        float refract_scale = opt_unset ? 1.0 : clamp(optical_params.y, 0.0, 2.0);
        float contrast_boost = opt_unset ? 1.0 : clamp(optical_params.z, 0.70, 1.60);

        // Soft analytical drop shadow + Optical Caustics in Drop Shadow for Liquid Glass & Metaball Union
        float shadow_blur = input.params.y;
        if (shadow_blur > 0.25 && input.shadow_color.a > 0.001)
        {
            out_pm = eval_liquid_caustic_shadow(
                p, center, half_size, input.radii, d,
                shadow_blur, input.params.z, input.shadow_color,
                input.fill_top, input.fill_bottom,
                is_ferro ? 0.0 : (is_liquid ? liquid_lens : 0.0),
                refract_scale, fluid_wave, local_flow, is_metaball
            );
        }

        // XuanInk hover & capillary outer ink-wash halo (composited behind shape body)
        if (is_fx_xuan_ink)
        {
            float4 halo_pm = eval_xuan_ink_halo(
                p, center, half_size, input.radii, d, fx_aux, input.fill_top, fx_strength, cursor_params, ds
            );
            if (halo_pm.a > 0.001)
                out_pm = halo_pm + out_pm * (1.0 - halo_pm.a);
        }

        // Fill + Frosted Glass / 7-Band Spectral 3D Ray-Traced Liquid Glass + Capillary Shockwave
        float shape_cov = saturate(0.5 - d);
        if (shape_cov > 0.0005)
        {
            float grad_y = saturate((p.y - input.rect_ltrb.y) / max(half_size.y * 2.0, 1.0));
            float4 fill_pm = lerp(input.fill_top, input.fill_bottom, grad_y);
            float4 body_pm = fill_pm;

            float glass_strength = saturate(input.glass_params.x);
            float specular_rim = saturate(input.glass_params.y) * refract_scale;
            float hover_sheen = saturate(input.glass_params.w) * refract_scale;
            float dist_in = max(-d, 0.0);
            float3 irid_col = float3(1.0, 1.0, 1.0);
            float2 ripple_slope = float2(0.0, 0.0);
            float  ripple_height = 0.0;
            float  ripple_crest = 0.0;

            // Capillary radial 3D surface shockwave coupled to ClickPulseSpec
            if (is_liquid && liquid_lens > 0.005 && click_pulse_color.a > 0.5 && click_pulse_params.w > 0.005)
            {
                float2 po = click_pulse_params.xy;
                bool hit_l = po.x >= (input.rect_ltrb.x - 14.0) && po.x <= (input.rect_ltrb.z + 14.0)
                          && po.y >= (input.rect_ltrb.y - 14.0) && po.y <= (input.rect_ltrb.w + 14.0);
                if (hit_l)
                {
                    float prog = saturate(click_pulse_params.z);
                    float inv_p = 1.0 - prog;
                    float ease_out = 1.0 - inv_p * inv_p * inv_p;
                    float ring_r = lerp(5.0 * ds, max(length(half_size) * 1.55, 22.0 * ds), ease_out);
                    float2 delta_o = p - po;
                    float dist_o = length(delta_o);
                    float2 dir_o = (dist_o > 0.001) ? (delta_o / dist_o) : float2(0.0, 0.0);
                    float band_w = max(lerp(9.0, 18.0, ease_out) * ds, 8.0 * ds);
                    float dr = (dist_o - ring_r) / band_w;
                    float env = exp(-dr * dr * 1.65) * inv_p * inv_p * click_pulse_params.w;
                    float slope = -sin(clamp(dr, -1.5, 1.5) * 3.14159) * env;
                    ripple_slope = dir_o * (slope * 1.65 * liquid_lens * min(refract_scale, 1.6));
                    ripple_height = cos(clamp(dr, -1.5, 1.5) * 3.14159) * env * liquid_lens;
                    ripple_crest = saturate(exp(-dr * dr * 5.5) * inv_p * click_pulse_params.w * 1.25);
                }
            }

            if (is_ferro)
            {
                float2 grad_2d = eval_ferrofluid_normal_2d(p, fluid_t);
                body_pm = shade_ferrofluid_3d(
                    p, dist_in, grad_2d, local_char_r, bridge_w, fluid_t, cursor_params
                );
            }
            else if (is_fx_ferro)
            {
                body_pm = shade_ferrofluid_widget_3d(
                    p, center, half_size, input.radii, d, fx_aux, fx_aux2,
                    fill_pm, input.border_color, fluid_t, fx_strength, cursor_params
                );
            }
            else if (glass_strength > 0.005)
            {
                if (is_liquid && liquid_lens > 0.005)
                {
                    float2 grad_2d = is_metaball
                        ? eval_metaball_normal(p)
                        : sd_rounded_box_normal(p - center, half_size, input.radii);
                    body_pm = shade_liquid_glass_3d(
                        p, center, half_size, input.radii, dist_in, grad_2d, local_char_r, bridge_w,
                        fill_pm, glass_strength, saturate(input.glass_params.y), saturate(input.glass_params.w),
                        liquid_lens, sat_boost, refract_scale, contrast_boost,
                        local_flow, fluid_t, fluid_wave,
                        ripple_slope, ripple_height, ripple_crest,
                        optical_params.w, cursor_params, live_cap, is_metaball, fluid_field_active, irid_col
                    );
                }
                else
                {
                    float2 inv_vp = 1.0 / max(viewport_size, float2(1.0, 1.0));
                    float2 raw_uv = p * inv_vp;
                    float2 screen_uv = live_cap ? raw_uv : apply_curved_display_uv(raw_uv, optical_params.w);
                    bool is_aurora_glass = (aurora_fx_params.w > 0.001);
                    bool is_aurora_hdr = (aurora_fx_params.y > 0.5);
                    float kp_g = clamp(aurora_fx_params.x, 0.0, 1.0);

                    float4 blur_sample;
                    float bevel_w = clamp(min(half_size.x, half_size.y) * 0.28, 6.0, 14.0);
                    float bevel = saturate(1.0 - dist_in / bevel_w);
                    float2 grad = float2(0.0, 0.0);
                    if (bevel > 0.005 && (refract_scale > 0.005 || is_aurora_glass))
                    {
                        grad = sd_rounded_box_normal(p - center, half_size, input.radii);
                        float refract_px = (bevel * bevel) * 4.2 * glass_strength * refract_scale;
                        float2 base_uv = saturate(screen_uv - grad * (refract_px * inv_vp));
                        float2 disp_uv = grad * ((is_aurora_glass ? 1.45 : 0.9) * bevel * glass_strength * max(refract_scale, 0.6) * inv_vp);
                        float4 s_g = g_blurred_backdrop.SampleLevel(g_linear_sampler, base_uv, 0.0);
                        float  s_r = g_blurred_backdrop.SampleLevel(g_linear_sampler, saturate(base_uv - disp_uv), 0.0).r;
                        float  s_b = g_blurred_backdrop.SampleLevel(g_linear_sampler, saturate(base_uv + disp_uv), 0.0).b;
                        blur_sample = float4(s_r, s_g.g, s_b, s_g.a);
                    }
                    else if (is_aurora_glass)
                    {
                        // Subtle anisotropic RGB birefringence across frosted aurora glass interior
                        float2 biref = float2(1.05, 0.28) * ds * inv_vp * glass_strength;
                        float4 s_g = g_blurred_backdrop.SampleLevel(g_linear_sampler, screen_uv, 0.0);
                        float  s_r = g_blurred_backdrop.SampleLevel(g_linear_sampler, saturate(screen_uv - biref), 0.0).r;
                        float  s_b = g_blurred_backdrop.SampleLevel(g_linear_sampler, saturate(screen_uv + biref), 0.0).b;
                        blur_sample = float4(s_r, s_g.g, s_b, s_g.a);
                    }
                    else
                    {
                        blur_sample = g_blurred_backdrop.SampleLevel(g_linear_sampler, screen_uv, 0.0);
                    }

                    float eff_glass = glass_strength * saturate(blur_sample.a);
                    if (eff_glass > 0.001)
                    {
                        float3 raw_bg = max(blur_sample.rgb, 0.0);
                        // Card Bevel SSLR (Screen-Space Local Aurora Reflection off chamfered glass edge!)
                        float3 sslr_add = float3(0.0, 0.0, 0.0);
                        if (is_aurora_glass && bevel > 0.01)
                        {
                            float2 sslr_uv = saturate(screen_uv + grad * (bevel * 20.0 * ds * inv_vp));
                            float3 sslr_col = max(g_blurred_backdrop.SampleLevel(g_linear_sampler, sslr_uv, 0.0).rgb, 0.0);
                            float sslr_w = (bevel * bevel * bevel) * lerp(0.45, 0.92, kp_g) * max(specular_rim, 0.42);
                            sslr_add = sslr_col * sslr_w;
                        }

                        float3 backdrop_rgb;
                        if (is_aurora_hdr)
                        {
                            // Hue-preserving ACES Filmic inside dark frosted aurora glass (rich color, zero milky white washout!)
                            float3 hal = max(raw_bg - float3(0.68, 0.68, 0.68), 0.0) * lerp(0.18, 0.32, kp_g);
                            float3 hdr_x = max(raw_bg * 0.66 + hal + sslr_add * 0.85, 0.0);
                            float h_lum = dot(hdr_x, float3(0.2126, 0.7152, 0.0722));
                            float m_lum = (h_lum * (2.51 * h_lum + 0.03)) / (h_lum * (2.43 * h_lum + 0.59) + 0.14);
                            backdrop_rgb = (h_lum > 0.00001) ? saturate(hdr_x * (m_lum / h_lum)) : float3(0.0, 0.0, 0.0);
                            float eff_sat = (fill_pm.a > 0.01) ? min(sat_boost * 1.06, 1.48) : min(sat_boost, 1.38);
                            float lum_g = dot(backdrop_rgb, float3(0.2126, 0.7152, 0.0722));
                            backdrop_rgb = saturate(lerp(lum_g.xxx, backdrop_rgb, lerp(1.0, eff_sat, smoothstep(0.02, 0.14, lum_g))));
                        }
                        else
                        {
                            float eff_sat = (fill_pm.a > 0.01) ? min(sat_boost * 1.05, 1.90) : sat_boost;
                            backdrop_rgb = apply_optical_grade(raw_bg + sslr_add, eff_sat, contrast_boost);
                        }

                        float grain_val;
                        if (is_aurora_glass)
                        {
                            // Horizontally crisp, vertically elongated silk-curtain brushed frost fibers!
                            float s1 = hash_micro_grain(floor(float2(p.x * 1.05, p.y * 0.11))) - 0.5;
                            float s2 = hash_micro_grain(floor(float2(p.x * 0.52 + 19.0, p.y * 0.055))) - 0.5;
                            grain_val = (s1 * 0.68 + s2 * 0.32) * 2.6;
                        }
                        else
                        {
                            grain_val = (hash_micro_grain(floor(p)) - 0.5) * 2.0;
                        }
                        float grain_amp = saturate(input.glass_params.z) * lerp(0.012, 0.007, saturate(fill_pm.a));
                        float3 frosted_rgb = saturate(backdrop_rgb + grain_val * grain_amp);
                        float4 glass_pm = float4(frosted_rgb * eff_glass, eff_glass);
                        body_pm = fill_pm + glass_pm * (1.0 - fill_pm.a);
                    }
                }
            }

            float border_w = input.params.x;
            if (!is_ferro && !is_fx_ferro && border_w > 0.05 && input.border_color.a > 0.001)
            {
                float border_mix = saturate(0.5 + (d + border_w));
                float4 b = input.border_color;
                // Liquid glass relies primarily on physical Fresnel/TIR rim; keep hair border subtle
                if (is_liquid && liquid_lens > 0.005)
                    b *= 0.65;
                body_pm = lerp(body_pm, b + body_pm * (1.0 - b.a), border_mix);
            }

            if (is_fx_xuan_ink)
                body_pm = shade_xuan_ink_body(body_pm, dist_in, fx_aux, fx_strength, ds);
            else if (is_fx_xuan_seal)
                body_pm = shade_xuan_seal_body(p, body_pm, dist_in, fx_aux, fx_strength, ds);

            // Frosted-glass specular rim (Liquid glass uses physical 3D Fresnel + TIR inside shade_liquid_glass_3d)
            if (!is_ferro && !is_fx_ferro && specular_rim > 0.005 && !(is_liquid && liquid_lens > 0.005))
            {
                float d_top = sd_rounded_box(p - float2(center.x, center.y + 1.25), half_size, input.radii);
                float up_f = saturate((d_top - d) / 1.25);
                float top_band = saturate(0.5 + d_top) * up_f * up_f;

                float d_bot = sd_rounded_box(p - float2(center.x, center.y - 1.5), half_size, input.radii);
                float dn_f = saturate((d_bot - d) / 1.5);
                float bottom_band = saturate(0.5 + d_bot) * dn_f * dn_f;

                float body_lum = dot(body_pm.rgb / max(body_pm.a, 0.001), float3(0.2126, 0.7152, 0.0722));
                float rim_gain = lerp(0.36, 0.82, smoothstep(0.14, 0.58, body_lum));
                float spec_alpha = saturate((top_band + bottom_band * 0.25) * specular_rim * rim_gain);
                if (spec_alpha > 0.001)
                {
                    float4 spec_pm = float4(float3(1.0, 1.0, 1.0) * spec_alpha, spec_alpha);
                    body_pm = spec_pm + body_pm * (1.0 - spec_pm.a);
                }
            }

            // Mouse-tracking Fluent Reveal light edge (supplements 3D mouse point light on liquid glass)
            if (!is_ferro && !is_fx_ferro && hover_sheen > 0.005 && cursor_params.z > 0.5)
            {
                float2 delta_c = (p - cursor_params.xy) / ds + fluid_wave.xy * (6.5 * local_flow);
                float dist_sq = dot(delta_c, delta_c);
                float sheen_r = is_liquid ? 156.0 : 150.0;
                float border_r = is_liquid ? 118.0 : 96.0;
                float radial = exp(-dist_sq / (2.0 * sheen_r * sheen_r));
                float border_radial = exp(-dist_sq / (2.0 * border_r * border_r));
                float edge_band = saturate(1.0 - dist_in / ((is_liquid ? 2.8 : 2.0) * ds));
                float top_bias = 1.0 + 0.28 * saturate(1.0 - (p.y - input.rect_ltrb.y) / (6.0 * ds));
                float body_lum = dot(body_pm.rgb / max(body_pm.a, 0.001), float3(0.2126, 0.7152, 0.0722));
                float lum_t = smoothstep(0.12, 0.60, body_lum);
                float fill_sheen = radial * hover_sheen * lerp(is_liquid ? 0.05 : 0.065, is_liquid ? 0.14 : 0.18, lum_t);
                float rim_sheen = border_radial * (edge_band * edge_band) * top_bias * hover_sheen * lerp(is_liquid ? 0.34 : 0.32, is_liquid ? 0.58 : 0.54, lum_t);
                float sheen_alpha = saturate(fill_sheen + rim_sheen);
                if (sheen_alpha > 0.001)
                {
                    float3 sheen_rgb = is_liquid ? lerp(float3(1.0, 1.0, 1.0), irid_col, 0.25 * min(local_flow, 1.0)) : float3(1.0, 1.0, 1.0);
                    float4 sheen_pm = float4(sheen_rgb * sheen_alpha, sheen_alpha);
                    body_pm = sheen_pm + body_pm * (1.0 - sheen_pm.a);
                }
            }

            // Click highlight pulse + iridescent capillary shockwave crest ring
            if (!is_ferro && !is_fx_ferro && click_pulse_color.a > 0.5 && click_pulse_params.w > 0.005)
            {
                float2 pulse_origin = click_pulse_params.xy;
                bool hit_rect =
                    pulse_origin.x >= (input.rect_ltrb.x - 12.0) &&
                    pulse_origin.x <= (input.rect_ltrb.z + 12.0) &&
                    pulse_origin.y >= (input.rect_ltrb.y - 12.0) &&
                    pulse_origin.y <= (input.rect_ltrb.w + 12.0);
                if (hit_rect && (body_pm.a > 0.02 || glass_strength > 0.005))
                {
                    float prog = saturate(click_pulse_params.z);
                    float inv_p = 1.0 - prog;
                    float ease_out = 1.0 - inv_p * inv_p * inv_p;
                    float ring_r = lerp(6.0, max(max(half_size.x, half_size.y) * 1.45, 6.0), ease_out);
                    float dist_o = length(p - pulse_origin);
                    float band_w = max(ring_r * 0.34, 14.0);
                    float ring_off = (dist_o - ring_r) / band_w;
                    float ring = exp(-(ring_off * ring_off));
                    float core_bloom = (1.0 - smoothstep(0.0, ring_r + band_w * 0.5, dist_o)) * 0.30;
                    float fade = inv_p * inv_p * click_pulse_params.w;
                    float pulse_alpha = saturate((ring * 0.72 + core_bloom) * fade + ripple_crest * 0.68);
                    if (pulse_alpha > 0.001)
                    {
                        float3 p_rgb = is_liquid ? lerp(click_pulse_color.rgb, float3(1.0, 1.0, 1.0) * irid_col, 0.55) : click_pulse_color.rgb;
                        float4 pulse_pm = float4(p_rgb * pulse_alpha, pulse_alpha);
                        body_pm = pulse_pm + body_pm * (1.0 - pulse_pm.a);
                    }
                }
            }

            float4 shape_pm = body_pm * shape_cov;
            out_pm = shape_pm + out_pm * (1.0 - shape_pm.a);
        }

        // AuroraBeam: chromatic Fresnel aurora border + cursor magnetic storm arcs + hover curtain ripple
        if (is_fx_aurora)
        {
            float4 beam_pm = eval_aurora_beam_overlay(
                p, center, half_size, d, input.border_color, input.fill_top, fluid_t, fx_strength,
                cursor_params, ds, aurora_fx_params, saturate(input.glass_params.w)
            );
            out_pm.rgb += beam_pm.rgb;
            if (aurora_fx_params.y > 0.5)
            {
                // Soft HDR shoulder so luminous arcs & chromatic rims glow vividly without harsh clipping
                out_pm.rgb = out_pm.rgb / (1.0 + max(out_pm.rgb - 0.90, 0.0) * 0.42);
            }
            out_pm.a = saturate(out_pm.a + beam_pm.a * (1.0 - out_pm.a));
        }
    }

    // 3. Punch-out transparent viewport hole for local HTTRANSPARENT pass-through lab
    if (punch_hole_params.y > 0.5 && !immune_hole)
    {
        float2 hole_center = 0.5 * (punch_hole_ltrb.xy + punch_hole_ltrb.zw);
        float2 hole_half = max(0.5 * (punch_hole_ltrb.zw - punch_hole_ltrb.xy) - 0.5, float2(0.0, 0.0));
        float hole_rad = max(punch_hole_params.x - 0.5, 0.0);
        float d_hole = sd_rounded_box(p - hole_center, hole_half, hole_rad.xxxx);
        // Inside hole (d_hole < -0.5) -> hole_keep = 0 -> alpha = 0 (true DirectComposition desktop see-through!)
        float hole_keep = saturate(0.5 + d_hole);
        out_pm *= hole_keep;
    }

    out_pm *= win_mask;
    if (out_pm.a <= 0.0004 && max(out_pm.r, max(out_pm.g, out_pm.b)) <= 0.0004)
        discard;

    return finalize_output(out_pm);
}
