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
    float4 optical_params;     // x = saturation_boost, y = refraction_scale, z = contrast_boost, w = reserved
};

Texture2D<float4> g_blurred_backdrop : register(t0);
Texture2D<float4> g_sharp_backdrop   : register(t1);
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

float4 finalize_output(float4 pm_linear)
{
    if (enable_srgb_manual_encode > 0.5)
    {
        if (pm_linear.a <= 0.00001)
            return float4(0.0, 0.0, 0.0, 0.0);
        float3 unpremul = pm_linear.rgb / pm_linear.a;
        float3 srgb = linear_to_srgb3(unpremul);
        return float4(srgb * pm_linear.a, pm_linear.a);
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
        // Rounded rect + soft shadow expansion
        float expand = max(input.params.y * 2.2 + abs(input.params.z), 1.5);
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
    bool is_liquid = (mode >= 2.5);
    float liquid_lens = is_liquid ? saturate((mode >= 4.5) ? (mode - 5.0) : (mode - 3.0)) : 0.0;
    bool immune_hole = (mode >= 1.9 && mode < 2.5) || (mode >= 4.5);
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
        // Mode 0 (Base UI) or Mode 2 (Overlay UI immune to punch-hole)
        float2 center = 0.5 * (input.rect_ltrb.xy + input.rect_ltrb.zw);
        float2 half_size = max(0.5 * (input.rect_ltrb.zw - input.rect_ltrb.xy), float2(0.0, 0.0));
        float d = sd_rounded_box(p - center, half_size, input.radii);

        // Soft Gaussian-like analytical drop shadow (Linear Premultiplied)
        float shadow_blur = input.params.y;
        if (shadow_blur > 0.25 && input.shadow_color.a > 0.001)
        {
            float2 shadow_p = p - float2(center.x, center.y + input.params.z);
            float d_shadow = sd_rounded_box(shadow_p, half_size, input.radii);
            // Smooth Gaussian bell falloff outside & around edge
            float sigma = max(shadow_blur * 0.55, 0.5);
            float s = max(d_shadow, 0.0) / sigma;
            float shadow_cov = exp(-0.55 * s * s) * saturate(1.0 - max(d_shadow, 0.0) / (shadow_blur * 2.2));
            // Suppress shadow inside opaque fill to avoid darkening semi-transparent interiors
            float outside_shape = saturate(0.5 + d);
            out_pm = input.shadow_color * (shadow_cov * outside_shape);
        }

        // Fill + Frosted Glass Backdrop + Crisp 1px Inner Border + Directional Specular Glass Rim
        float shape_cov = saturate(0.5 - d);
        if (shape_cov > 0.0005)
        {
            float grad_y = saturate((p.y - input.rect_ltrb.y) / max(half_size.y * 2.0, 1.0));
            float4 fill_pm = lerp(input.fill_top, input.fill_bottom, grad_y);
            float4 body_pm = fill_pm;

            // Real-time optical parameters from SceneGlobals (0 extra DrawCalls)
            bool opt_unset = (optical_params.x <= 0.001 && optical_params.y <= 0.001 && optical_params.z <= 0.001);
            float sat_boost = opt_unset ? 1.0 : clamp(optical_params.x, 0.70, 1.80);
            float refract_scale = opt_unset ? 1.0 : clamp(optical_params.y, 0.0, 2.0);
            float contrast_boost = opt_unset ? 1.0 : clamp(optical_params.z, 0.70, 1.60);

            // Hardware Frosted / Liquid Glass Backdrop + Convex Lens Refraction & Chromatic Dispersion (Linear RGB)
            float glass_strength = saturate(input.glass_params.x);
            float dist_in = max(-d, 0.0);
            float2 liquid_grad = float2(0.0, -1.0);
            bool have_liquid_grad = false;
            float liquid_backdrop_lum = 0.0;

            if (glass_strength > 0.005)
            {
                float2 vp_safe = max(viewport_size, float2(1.0, 1.0));
                float2 inv_vp = 1.0 / vp_safe;
                float2 screen_uv = p * inv_vp;
                float4 blur_sample;

                if (is_liquid && liquid_lens > 0.005)
                {
                    float min_half = max(min(half_size.x, half_size.y), 1.0);
                    float rim_w = clamp(min_half * 0.64, 9.0, 22.0);
                    float u = saturate(1.0 - dist_in / rim_w);
                    liquid_grad = sd_rounded_box_normal(p - center, half_size, input.radii);
                    have_liquid_grad = true;

                    // Convex droplet lens: steep curved meniscus refraction at edge + gentle interior magnification
                    float edge_refract_px = pow(u, 1.90) * clamp(min_half * 0.52, 8.0, 18.0) * liquid_lens * refract_scale;
                    float2 rel_norm = (p - center) / max(half_size, float2(1.0, 1.0));
                    float dome_pull_px = (1.0 - u) * 2.8 * liquid_lens * refract_scale;
                    float2 refr_px = liquid_grad * edge_refract_px + rel_norm * dome_pull_px;
                    float2 base_uv = saturate(screen_uv - refr_px * inv_vp);

                    // Prismatic chromatic dispersion concentrated on curved glass bevel (n_B > n_G > n_R)
                    float disp_px = pow(u, 2.30) * 3.6 * liquid_lens * refract_scale;
                    float2 disp_uv = liquid_grad * (disp_px * inv_vp);

                    float4 sh_g = g_sharp_backdrop.SampleLevel(g_linear_sampler, base_uv, 0.0);
                    float  sh_r = g_sharp_backdrop.SampleLevel(g_linear_sampler, saturate(base_uv + disp_uv), 0.0).r;
                    float  sh_b = g_sharp_backdrop.SampleLevel(g_linear_sampler, saturate(base_uv - disp_uv), 0.0).b;

                    float4 bl_g = g_blurred_backdrop.SampleLevel(g_linear_sampler, base_uv, 0.0);
                    float  bl_r = g_blurred_backdrop.SampleLevel(g_linear_sampler, saturate(base_uv + disp_uv), 0.0).r;
                    float  bl_b = g_blurred_backdrop.SampleLevel(g_linear_sampler, saturate(base_uv - disp_uv), 0.0).b;

                    // Crystal-clear optical bevel (razor-sharp refracted lines) + gently softened luminous interior
                    float frost_mix = lerp(0.26, 0.03, smoothstep(0.08, 0.84, u));
                    float3 mixed_rgb = lerp(float3(sh_r, sh_g.g, sh_b), float3(bl_r, bl_g.g, bl_b), frost_mix);

                    // Subtle internal meniscus caustic brightness + optical vibrancy
                    float caustic = pow(u, 2.8) * (1.0 - pow(u, 12.0)) * 0.14 * liquid_lens * refract_scale;
                    mixed_rgb = saturate(mixed_rgb * (1.0 + caustic) + caustic * 0.06);
                    blur_sample = float4(mixed_rgb, max(sh_g.a, bl_g.a));
                }
                else
                {
                    float bevel_w = clamp(min(half_size.x, half_size.y) * 0.28, 6.0, 14.0);
                    float bevel = saturate(1.0 - dist_in / bevel_w);
                    if (bevel > 0.005 && refract_scale > 0.005)
                    {
                        float2 grad = sd_rounded_box_normal(p - center, half_size, input.radii);
                        float refract_px = (bevel * bevel) * 4.2 * glass_strength * refract_scale;
                        float2 base_uv = saturate(screen_uv - grad * (refract_px * inv_vp));
                        float2 disp_uv = grad * (0.9 * bevel * glass_strength * refract_scale * inv_vp);

                        float4 s_g = g_blurred_backdrop.SampleLevel(g_linear_sampler, base_uv, 0.0);
                        float  s_r = g_blurred_backdrop.SampleLevel(g_linear_sampler, saturate(base_uv - disp_uv), 0.0).r;
                        float  s_b = g_blurred_backdrop.SampleLevel(g_linear_sampler, saturate(base_uv + disp_uv), 0.0).b;
                        blur_sample = float4(s_r, s_g.g, s_b, s_g.a);
                    }
                    else
                    {
                        blur_sample = g_blurred_backdrop.SampleLevel(g_linear_sampler, screen_uv, 0.0);
                    }
                }

                float eff_glass = glass_strength * saturate(blur_sample.a);
                if (eff_glass > 0.001)
                {
                    float eff_sat = is_liquid
                        ? min(sat_boost * 1.12, 1.92)
                        : ((fill_pm.a > 0.01) ? min(sat_boost * 1.05, 1.90) : sat_boost);
                    float3 backdrop_rgb = apply_optical_grade(blur_sample.rgb, eff_sat, contrast_boost);
                    liquid_backdrop_lum = dot(backdrop_rgb, float3(0.2126, 0.7152, 0.0722));
                    float3 frosted_rgb = backdrop_rgb;
                    if (!is_liquid)
                    {
                        float grain_strength = saturate(input.glass_params.z);
                        float n = (hash_micro_grain(floor(p)) - 0.5) * 2.0;
                        float grain_amp = grain_strength * lerp(0.011, 0.006, saturate(fill_pm.a));
                        frosted_rgb = saturate(backdrop_rgb + n * grain_amp);
                    }
                    else
                    {
                        // Light-background refractive edge groove so clear liquid pills stay crisply sculpted on bright surfaces
                        float bright_bg = smoothstep(0.42, 0.78, liquid_backdrop_lum);
                        float edge_groove = saturate(1.0 - dist_in / 3.2) * (1.0 - saturate(1.0 - dist_in / 1.1));
                        frosted_rgb = saturate(frosted_rgb * (1.0 - bright_bg * edge_groove * 0.16 * liquid_lens));
                    }
                    float4 glass_pm = float4(frosted_rgb * eff_glass, eff_glass);
                    // Linear Premultiplied Source-Over: pure tint over frosted/liquid backdrop
                    body_pm = fill_pm + glass_pm * (1.0 - fill_pm.a);
                }
            }

            float border_w = input.params.x;
            if (border_w > 0.05 && input.border_color.a > 0.001)
            {
                // Crisp 1px hairline inner border without forced outer glare
                float border_mix = saturate(0.5 + (d + border_w));
                float4 b = input.border_color;
                float4 over_body = b + body_pm * (1.0 - b.a);
                body_pm = lerp(body_pm, over_body, border_mix);
            }

            // Dual-surface specular glass rim:
            // - Liquid glass mode: dual-angle Fresnel specular ring (top-left key + bottom-right bounce + curved inner meniscus + subtle dome sheen)
            // - Standard frosted glass mode: crisp 1.25px top lip + soft 1.5px bottom bounce (100% backward compatible)
            float specular_rim = saturate(input.glass_params.y) * refract_scale;
            if (specular_rim > 0.005)
            {
                if (is_liquid && liquid_lens > 0.005)
                {
                    float2 grad = have_liquid_grad
                        ? liquid_grad
                        : sd_rounded_box_normal(p - center, half_size, input.radii);

                    float2 key_dir = normalize(float2(-0.56, -0.83));
                    float2 bounce_dir = normalize(float2(0.56, 0.83));
                    float k1 = pow(saturate(dot(grad, key_dir) * 0.96 + 0.14), 2.4);
                    float k2 = pow(saturate(dot(grad, bounce_dir) * 0.94 + 0.10), 2.6);

                    float outer_lip = saturate(1.0 - dist_in / 2.25);
                    outer_lip *= outer_lip;
                    float inner_meniscus = pow(saturate(1.0 - dist_in / 7.2), 2.4);

                    float y_frac = saturate((p.y - input.rect_ltrb.y) / max(half_size.y * 2.0, 1.0));
                    float dome_glaze = pow(saturate(1.0 - y_frac * 2.3), 2.3) * (1.0 - outer_lip * 0.45) * 0.10;

                    float body_lum = dot(body_pm.rgb / max(body_pm.a, 0.001), float3(0.2126, 0.7152, 0.0722));
                    float rim_gain = lerp(0.84, 1.0, smoothstep(0.18, 0.62, body_lum));

                    // Delicate cool refractive outer contour on bright light backgrounds to anchor the bright specular lip
                    float bright_body = smoothstep(0.42, 0.76, body_lum);
                    float outer_contour = saturate(1.0 - dist_in / 1.45) * bright_body * 0.20 * liquid_lens;
                    if (outer_contour > 0.001)
                    {
                        float4 dark_edge = float4(float3(0.03, 0.08, 0.18) * outer_contour, outer_contour);
                        body_pm = dark_edge + body_pm * (1.0 - dark_edge.a);
                    }

                    float rim_energy = (k1 * 1.02 + k2 * 0.64 + 0.10) * outer_lip
                                     + (k1 * 0.26 + k2 * 0.16) * inner_meniscus
                                     + dome_glaze;
                    float spec_alpha = saturate(rim_energy * specular_rim * rim_gain);
                    if (spec_alpha > 0.001)
                    {
                        float4 spec_pm = float4(float3(1.0, 1.0, 1.0) * spec_alpha, spec_alpha);
                        body_pm = spec_pm + body_pm * (1.0 - spec_pm.a);
                    }
                }
                else
                {
                    float rim_h = 1.25;
                    float d_shift = sd_rounded_box(
                        p - float2(center.x, center.y + rim_h),
                        half_size,
                        input.radii
                    );
                    float up_facing = saturate((d_shift - d) / rim_h);
                    float top_band = saturate(0.5 + d_shift) * up_facing * up_facing;

                    float bot_h = 1.5;
                    float d_shift_bot = sd_rounded_box(
                        p - float2(center.x, center.y - bot_h),
                        half_size,
                        input.radii
                    );
                    float down_facing = saturate((d_shift_bot - d) / bot_h);
                    float bottom_band = saturate(0.5 + d_shift_bot) * down_facing * down_facing;

                    float body_lum = dot(body_pm.rgb / max(body_pm.a, 0.001), float3(0.2126, 0.7152, 0.0722));
                    float rim_gain = lerp(0.36, 0.82, smoothstep(0.14, 0.58, body_lum));
                    float spec_alpha = saturate((top_band + bottom_band * 0.25) * specular_rim * rim_gain);
                    if (spec_alpha > 0.001)
                    {
                        float4 spec_pm = float4(float3(1.0, 1.0, 1.0) * spec_alpha, spec_alpha);
                        body_pm = spec_pm + body_pm * (1.0 - spec_pm.a);
                    }
                }
            }

            // Mouse-tracking Liquid Glass / Fluent Reveal light edge (0 extra DrawCalls):
            // Soft interior light pool + focused flowing highlight ribbon along rounded border.
            float hover_sheen = saturate(input.glass_params.w) * refract_scale;
            if (hover_sheen > 0.005 && cursor_params.z > 0.5)
            {
                float2 delta_c = p - cursor_params.xy;
                float dist_sq = dot(delta_c, delta_c);
                float sheen_r = is_liquid ? 165.0 : 150.0;
                float radial = exp(-dist_sq / (2.0 * sheen_r * sheen_r));
                float border_r = is_liquid ? 124.0 : 96.0;
                float border_radial = exp(-dist_sq / (2.0 * border_r * border_r));
                float edge_w = is_liquid ? 3.2 : 2.0;
                float edge_band = saturate(1.0 - dist_in / edge_w);
                float edge_ribbon = edge_band * edge_band;
                float top_bias = 1.0 + 0.28 * saturate(1.0 - (p.y - input.rect_ltrb.y) / 6.0);
                float body_lum = dot(body_pm.rgb / max(body_pm.a, 0.001), float3(0.2126, 0.7152, 0.0722));
                float lum_t = smoothstep(0.12, 0.60, body_lum);
                float fill_sheen = radial * hover_sheen * lerp(is_liquid ? 0.10 : 0.065, is_liquid ? 0.24 : 0.18, lum_t);
                float rim_sheen = border_radial * edge_ribbon * top_bias * hover_sheen * lerp(is_liquid ? 0.46 : 0.32, is_liquid ? 0.74 : 0.54, lum_t);
                float sheen_alpha = saturate(fill_sheen + rim_sheen);
                if (sheen_alpha > 0.001)
                {
                    float4 sheen_pm = float4(float3(1.0, 1.0, 1.0) * sheen_alpha, sheen_alpha);
                    body_pm = sheen_pm + body_pm * (1.0 - sheen_pm.a);
                }
            }

            // Soft 280ms glass click highlight pulse (strictly clipped inside shape_cov, 0 extra DrawCalls)
            if (click_pulse_color.a > 0.5 && click_pulse_params.w > 0.005)
            {
                float2 pulse_origin = click_pulse_params.xy;
                bool hit_rect =
                    pulse_origin.x >= (input.rect_ltrb.x - 10.0) &&
                    pulse_origin.x <= (input.rect_ltrb.z + 10.0) &&
                    pulse_origin.y >= (input.rect_ltrb.y - 10.0) &&
                    pulse_origin.y <= (input.rect_ltrb.w + 10.0);
                bool visible_surface = (body_pm.a > 0.02 || glass_strength > 0.005);
                if (hit_rect && visible_surface)
                {
                    float prog = saturate(click_pulse_params.z);
                    float inv_p = 1.0 - prog;
                    float ease_out = 1.0 - inv_p * inv_p * inv_p;
                    float max_r = max(max(half_size.x, half_size.y) * 1.45, 6.0);
                    float ring_r = lerp(6.0, max_r, ease_out);
                    float dist_o = length(p - pulse_origin);
                    float band_w = max(ring_r * 0.34, 14.0);
                    float ring_off = (dist_o - ring_r) / band_w;
                    float ring = exp(-(ring_off * ring_off));
                    float core_bloom = (1.0 - smoothstep(0.0, ring_r + band_w * 0.5, dist_o)) * 0.32;
                    float fade = inv_p * inv_p * click_pulse_params.w;
                    float pulse_alpha = saturate((ring * 0.78 + core_bloom) * fade);
                    if (pulse_alpha > 0.001)
                    {
                        float4 pulse_pm = float4(click_pulse_color.rgb * pulse_alpha, pulse_alpha);
                        body_pm = pulse_pm + body_pm * (1.0 - pulse_pm.a);
                    }
                }
            }

            float4 shape_pm = body_pm * shape_cov;
            // Composite shape over shadow in Linear Premultiplied space
            out_pm = shape_pm + out_pm * (1.0 - shape_pm.a);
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
    if (out_pm.a <= 0.0004)
        discard;

    return finalize_output(out_pm);
}
