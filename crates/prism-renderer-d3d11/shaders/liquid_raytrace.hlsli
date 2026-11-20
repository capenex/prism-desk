// Prism-Desk Analytic 3D Spectral Ray-Traced Liquid Glass Optics (liquid_raytrace.hlsli)
// 纯 D3D11 HLSL 五连击物理光学管线：
// 1. 7 波段确定性光谱柯西色散（420..665nm 零噪点连续彩虹棱镜）
// 2. 4 弹射内腔全内反射（Multi-Bounce TIR）+ 真实物理光程光学青绿玻璃边 Beer-Lambert 吸光
// 3. Airy 纳米薄膜干涉镀膜（260..540nm 光学镀膜/珍珠母贝微幻彩）
// 4. GPU 2D 阻尼波动方程真实波面法线扰动 + 鼠标冷凝水雾散射与热蒸发
// 5. Smooth-Min 双水滴液桥与 Rayleigh-Plateau 微珠曲面光追 + 焦散阴影

#ifndef PRISM_LIQUID_RAYTRACE_HLSLI
#define PRISM_LIQUID_RAYTRACE_HLSLI

#include "liquid_optics.hlsli"

// 3-harmonic traveling capillary wave field: xy = surface slope, z = height (-1..1)
float3 eval_fluid_wave(float2 p, float t)
{
    float2 pr = p / dpi_scale_rel();
    float ph1 = dot(pr, float2(0.031, 0.020)) - t * 2.15;
    float ph2 = dot(pr, float2(-0.023, 0.035)) + t * 1.65;
    float ph3 = dot(pr, float2(0.015, -0.028)) - t * 1.32;
    float h = sin(ph1) * 0.45 + sin(ph2) * 0.35 + cos(ph3) * 0.25;
    float2 g = float2(0.031, 0.020) * cos(ph1) * 0.45
             + float2(-0.023, 0.035) * cos(ph2) * 0.35
             - float2(0.015, -0.028) * sin(ph3) * 0.25;
    return float3(g * 28.0, h);
}

struct LiquidSurface3D
{
    float3 N_front;     // 3D front-surface unit normal (+z toward viewer)
    float  z_front;     // Physical glass thickness height at p (px)
    float  H_peak;      // Nominal peak thickness of this droplet/pill (px)
    float  u_edge;      // Normalized rim factor: 0 inside flat dome, 1 at outer lip
    float2 grad_2d;     // Outward 2D SDF unit gradient
};

// Analytic 3D convex pillow-dome height field & exact normal (with live wave + 2D PDE wave + capillary shockwave)
LiquidSurface3D eval_liquid_surface_3d(
    float2 rel,
    float2 half_size,
    float  local_char_r,
    float  dist_in,
    float2 grad_2d,
    float  liquid_lens,
    float  local_flow,
    float3 fluid_wave,
    float2 pde_slope,
    float  pde_height,
    float2 ripple_slope,
    float  ripple_height,
    bool   live_cap,
    bool   is_metaball
)
{
    LiquidSurface3D s;
    float ds = dpi_scale_rel();
    float min_half = max(is_metaball ? local_char_r : min(half_size.x, half_size.y), 4.0 * ds);
    float rim_w = clamp(min_half * (is_metaball ? 0.52 : (live_cap ? 0.70 : 0.66)), 7.0 * ds, (is_metaball ? 25.0 : (live_cap ? 28.0 : 22.0)) * ds);
    float u = saturate(1.0 - dist_in / rim_w);

    // Super-elliptical meniscus height profile: crisp curved crystal rim transitioning into clean magnifying dome
    float H_peak = clamp(min_half * (is_metaball ? 0.44 : (live_cap ? 0.52 : 0.46)), 7.0 * ds, (is_metaball ? 21.0 : (live_cap ? 24.0 : 20.0)) * ds) * liquid_lens;
    float k_exp = is_metaball ? 2.55 : 2.35;
    float uk = pow(u, k_exp);
    float h_rim = sqrt(max(1.0 - uk, 0.0025));
    float dh_du = -0.5 * k_exp * pow(max(u, 0.0001), k_exp - 1.0) / sqrt(max(1.0 - uk, 0.0075));
    float rim_slope_mag = clamp((H_peak / rim_w) * abs(dh_du), 0.0, is_metaball ? 3.2 : 4.2);

    // Convex crown dome: clean optical magnifying lens across interior so refracted text stays crisp & legible
    float h_dome;
    float2 dome_slope;
    if (is_metaball)
    {
        float crown = saturate(dist_in / max(min_half * 1.10, 6.0));
        h_dome = 0.16 * sqrt(max(crown, 0.002));
        dome_slope = grad_2d * (0.14 * (1.0 - crown * 0.72) * (H_peak / max(min_half, 8.0)));
    }
    else
    {
        float2 norm_rel = rel / max(half_size, float2(1.0, 1.0));
        float r2 = dot(norm_rel, norm_rel);
        float dome_amp = live_cap ? 0.20 : 0.15;
        h_dome = dome_amp * max(1.0 - r2 * 0.78, 0.0);
        dome_slope = (norm_rel / max(half_size, float2(1.0, 1.0))) * (dome_amp * 1.45 * H_peak);
    }

    // Live traveling capillary wave + real 2D PDE damped wave equation displacement
    float wave_amp = 0.042 * min(local_flow, 1.4) * liquid_lens;
    float h_wave = fluid_wave.z * wave_amp + pde_height * 0.24 * liquid_lens;
    float2 wave_slope = fluid_wave.xy * (0.12 * min(local_flow, 1.4) * liquid_lens) * (0.45 + 0.55 * u)
                      + pde_slope * (1.05 * liquid_lens);

    float z_front = max(H_peak * (h_rim + h_dome + h_wave + ripple_height * 0.16), 0.6);
    float2 total_slope = grad_2d * rim_slope_mag + dome_slope + wave_slope + ripple_slope;

    s.N_front = normalize(float3(total_slope.x, total_slope.y, 1.0));
    s.z_front = z_front;
    s.H_peak  = max(H_peak, 1.0);
    s.u_edge  = u;
    s.grad_2d = grad_2d;
    return s;
}

// Procedural 3D studio softbox environment dome + floating 3D mouse point light
float3 sample_studio_env(
    float3 dir,
    float2 p,
    float4 cursor_p,
    float  refract_scale,
    float  hover_sheen,
    float  is_light_bg,
    float3 thin_film_rgb,
    float  thin_film_mix
)
{
    float3 d = normalize(dir);

    // High-contrast studio horizon so crystal reflections stay sculpted and razor crisp (never milky on light bg)
    float up_t = saturate(-d.y * 0.55 + d.z * 0.45 + 0.24);
    float3 sky_dark  = lerp(float3(0.012, 0.020, 0.036), float3(0.14, 0.21, 0.33), up_t);
    float3 sky_light = lerp(float3(0.09, 0.15, 0.24), float3(0.76, 0.84, 0.94), up_t);
    float3 env = lerp(sky_dark, sky_light, is_light_bg);

    // 1. Primary overhead studio softbox ceiling
    float3 L_top = normalize(float3(-0.30, -0.85, 0.43));
    float a_top = saturate(dot(d, L_top));
    float overhead_strip = pow(saturate(-d.y * 0.92 - d.x * 0.32), 2.5) * (0.38 + 0.62 * saturate(1.0 - abs(d.z) * 0.45));
    float softbox_broad = pow(a_top, 7.5) * 0.46 + overhead_strip * 0.82;
    float softbox_core  = pow(a_top, 32.0) * 1.55;
    float3 top_col = lerp(float3(0.94, 0.98, 1.00), float3(1.00, 1.00, 1.00), is_light_bg);
    env += top_col * (softbox_broad + softbox_core);

    // 2. Cool silver-cyan counter bounce reflector (lower meniscus rim)
    float3 L_rim = normalize(float3(0.46, 0.80, 0.39));
    float a_rim = saturate(dot(d, L_rim));
    float lower_bounce = pow(saturate(d.y * 0.90 + d.x * 0.38), 2.8) * (0.35 + 0.65 * saturate(1.0 - abs(d.z) * 0.45));
    float rim_glow = pow(a_rim, 9.5) * 0.36 + pow(a_rim, 30.0) * 0.88 + lower_bounce * 0.64;
    float3 rim_col = lerp(float3(0.68, 0.92, 0.98), float3(0.86, 0.95, 1.00), is_light_bg);
    env += rim_col * rim_glow;

    // 3. Subtle warm studio kicker (top-right)
    float3 L_warm = normalize(float3(0.74, -0.44, 0.51));
    float a_warm = saturate(dot(d, L_warm));
    env += float3(1.00, 0.92, 0.84) * (pow(a_warm, 22.0) * 0.40);

    // 4. Floating 3D mouse-tracked studio point light
    if (cursor_p.z > 0.5 && hover_sheen > 0.005)
    {
        float2 to_cur = (cursor_p.xy - p) / dpi_scale_rel();
        float dist2 = dot(to_cur, to_cur);
        float3 L_cur = normalize(float3(to_cur.x, to_cur.y, 135.0));
        float cur_align = saturate(dot(d, L_cur));
        float atten = exp(-dist2 / (2.0 * 175.0 * 175.0));
        float cur_spec = (pow(cur_align, 10.0) * 0.52 + pow(cur_align, 38.0) * 1.10) * atten * hover_sheen * min(refract_scale, 1.6);
        env += float3(0.94, 0.98, 1.00) * cur_spec;
    }

    // Apply restrained Airy thin-film optical coating tint to studio reflections
    float3 tinted = env * lerp(float3(1.0, 1.0, 1.0), thin_film_rgb * 1.24, saturate(thin_film_mix));
    return saturate(tinted);
}

// Optical Caustics in Drop Shadow: works for both rounded rects and Smooth-Min metaball unions!
float4 eval_liquid_caustic_shadow(
    float2 p,
    float2 center,
    float2 half_size,
    float4 radii,
    float  d_shape,
    float  shadow_blur,
    float  shadow_off_y,
    float4 shadow_color,
    float4 fill_top,
    float4 fill_bottom,
    float  liquid_lens,
    float  refract_scale,
    float3 fluid_wave,
    float  local_flow,
    bool   is_metaball
)
{
    float d_shadow;
    if (is_metaball)
    {
        float r_tmp, b_tmp;
        d_shadow = eval_metaball_sdf(p - float2(0.0, shadow_off_y), r_tmp, b_tmp);
    }
    else
    {
        float2 shadow_p = p - float2(center.x, center.y + shadow_off_y);
        d_shadow = sd_rounded_box(shadow_p, half_size, radii);
    }

    float sigma = max(shadow_blur * 0.55, 0.5);
    float s = max(d_shadow, 0.0) / sigma;
    float shadow_cov = exp(-0.55 * s * s) * saturate(1.0 - max(d_shadow, 0.0) / (shadow_blur * 2.2));
    float outside_mask = saturate(0.5 + d_shape);

    if (liquid_lens <= 0.005 || refract_scale <= 0.01)
    {
        return shadow_color * (shadow_cov * outside_mask);
    }

    float d_focal;
    float under_lip;
    float x_center_bias;
    float disp_x;
    if (is_metaball)
    {
        float r_f, b_f;
        float2 shift = float2(shadow_off_y * 0.18, shadow_off_y * 1.08);
        d_focal = eval_metaball_sdf(p - shift, r_f, b_f) + shadow_blur * 0.22;
        float d_above = eval_metaball_sdf(p - float2(0.0, shadow_off_y * 1.35), r_f, b_f);
        under_lip = saturate(1.0 - max(d_above, 0.0) / max(shadow_blur * 0.85, 6.0));
        x_center_bias = 0.85;
        disp_x = sin((p.x / dpi_scale_rel()) * 0.025) * 0.65;
    }
    else
    {
        float2 light_shift = float2(shadow_off_y * 0.22, shadow_off_y * 1.05);
        float2 c_rel = p - (center + light_shift);
        float2 focal_half = max(half_size - float2(shadow_blur * 0.42, shadow_blur * 0.30), float2(2.0, 2.0));
        d_focal = sd_rounded_box(c_rel, focal_half, radii);
        under_lip = smoothstep(half_size.y * 0.15, half_size.y * 0.98, p.y - center.y);
        x_center_bias = 1.0 - smoothstep(half_size.x * 0.55, half_size.x * 1.05, abs(c_rel.x));
        disp_x = clamp(c_rel.x / max(half_size.x, 8.0), -1.0, 1.0);
    }

    float core_w = max(shadow_blur * 0.34, 2.4);
    float focal_core = exp(-pow(max(d_focal, 0.0) / core_w, 2.0));
    float lower_band = saturate(1.0 - max(d_shape, 0.0) / max(shadow_blur * 0.95, 5.0));
    float wave_shimmer = 1.0 + fluid_wave.z * 0.18 * min(local_flow, 1.4);
    float caustic_energy = focal_core * under_lip * (0.45 + 0.55 * x_center_bias) * lower_band
                         * saturate(refract_scale / 1.45) * liquid_lens * wave_shimmer * outside_mask;

    float4 fill_avg = 0.5 * (fill_top + fill_bottom);
    float fill_a = saturate(fill_avg.a);
    float3 fill_straight = (fill_a > 0.005) ? saturate(fill_avg.rgb / fill_a) : float3(1.0, 1.0, 1.0);
    float chroma = max(fill_straight.r, max(fill_straight.g, fill_straight.b))
                 - min(fill_straight.r, min(fill_straight.g, fill_straight.b));
    float color_mix = saturate(chroma * 1.45 * smoothstep(0.06, 0.42, fill_a));

    float3 jewel_tint = saturate(pow(max(fill_straight, 0.01), 0.78) * 1.18);
    float3 crystal_tint = float3(0.80, 0.97, 0.98);
    float3 caustic_rgb = lerp(crystal_tint, jewel_tint, color_mix);
    caustic_rgb *= saturate(float3(1.0 + disp_x * 0.14, 1.0, 1.0 - disp_x * 0.14));

    float shadow_punch = 1.0 - saturate(caustic_energy * lerp(0.52, 0.42, color_mix));
    float4 out_sh = shadow_color * (shadow_cov * outside_mask * shadow_punch);
    float caustic_gain = lerp(0.14, 0.30, color_mix) * saturate(shadow_cov * 2.1);
    out_sh.rgb += caustic_rgb * (caustic_energy * caustic_gain);
    return out_sh;
}

// Complete 7-Band Spectral Cauchy + 4-Bounce TIR + Airy Thin-Film + 2D PDE Wave & Condensation Fog Shader
float4 shade_liquid_glass_3d(
    float2 p,
    float2 center,
    float2 half_size,
    float4 radii,
    float  dist_in,
    float2 grad_2d,
    float  local_char_r,
    float  bridge_w,
    float4 fill_pm,
    float  glass_strength,
    float  specular_rim,
    float  hover_sheen,
    float  liquid_lens,
    float  sat_boost,
    float  refract_scale,
    float  contrast_boost,
    float  local_flow,
    float  fluid_t,
    float3 fluid_wave,
    float2 ripple_slope,
    float  ripple_height,
    float  ripple_crest,
    float  curved_glass,
    float4 cursor_p,
    bool   live_cap,
    bool   is_metaball,
    bool   fluid_field_active,
    out float3 out_irid_col
)
{
    float2 inv_vp = 1.0 / max(viewport_size, float2(1.0, 1.0));
    float2 raw_uv = p * inv_vp;
    float2 screen_uv = live_cap ? raw_uv : apply_curved_display_uv(raw_uv, curved_glass);
    float2 rel = p - center;

    // 1. Sample 128x128 GPU 2D Wave Equation + Interactive Condensation Fog Field (t2)
    FluidFieldSample ffs = sample_fluid_field_at(raw_uv, p, fluid_field_active);
    float fog = ffs.fog_density;

    // 2. Analytic 3D pillow-dome surface height & normal (perturbed by 2D PDE waves + condensation micro-droplets)
    LiquidSurface3D surf = eval_liquid_surface_3d(
        rel, half_size, local_char_r, dist_in, grad_2d, liquid_lens, local_flow,
        fluid_wave, ffs.wave_slope + ffs.fog_micro_slope * 0.55, ffs.wave_h,
        ripple_slope, ripple_height, live_cap, is_metaball
    );

    float ds = dpi_scale_rel();
    float min_half = max(is_metaball ? local_char_r : min(half_size.x, half_size.y), 4.0 * ds);
    float3 I = normalize(float3(rel / max(min_half * 5.6, 95.0 * ds), -1.0));

    // 3. Physical Cauchy Dispersion Anchor & B Coefficient (n0 = 1.52 at default 1.50x)
    float r_norm = clamp(refract_scale / 1.5, 0.0, 1.38);
    float n0 = 1.0 + 0.52 * r_norm;
    float cauchy_B = 0.024 * clamp(refract_scale / 1.5, 0.0, 1.48);

    // Curved meniscus inward back-wall normal (triggers multi-bounce TIR near perimeter & bridge walls)
    float meniscus_tilt = pow(surf.u_edge, 2.75) * (is_metaball ? 0.64 : 0.64) * liquid_lens;
    float3 N_back_in = normalize(float3(-grad_2d * meniscus_tilt, 1.0));
    float z_air = (live_cap ? (is_metaball ? 12.5 : 15.0) : 10.0) * ds * liquid_lens;

    // 4. Airy Thin-Film Interference Coating (260..540nm dynamic film thickness -> refined Leica/pearl sheen)
    float ndotv = saturate(dot(surf.N_front, -I));
    float film_nm = clamp(
        325.0
        + surf.u_edge * 95.0
        + fluid_wave.z * 38.0 * min(local_flow, 1.3)
        + ffs.wave_h * 92.0
        + bridge_w * 68.0
        + metaball_meta.z * 42.0 * bridge_w
        + sin(fluid_t * 0.85 + dot(p / ds, float2(0.008, 0.006))) * 22.0 * min(local_flow, 1.0),
        260.0,
        540.0
    );
    float3 thin_film_rgb = eval_thin_film_interference(ndotv, film_nm);
    out_irid_col = thin_film_rgb;

    // Quick center reference luminance for dark vs light gallery studio dome adaptation
    float4 ref_scene = sample_sharp_linear(screen_uv, live_cap);
    float bg_lum = dot(ref_scene.rgb, float3(0.2126, 0.7152, 0.0722));
    float is_light_bg = smoothstep(0.30, 0.68, bg_lum);

    float thin_film_mix = saturate(
        (0.24 + 0.34 * pow(1.0 - ndotv, 1.5) + bridge_w * 0.24 + abs(ffs.wave_h) * 0.25 + ripple_crest * 0.28)
        * liquid_lens * (1.0 - fog * 0.75)
    );

    // 5. 7-Band Deterministic Spectral Cauchy Ray Trace + 4-Bounce Multi-Bounce TIR Loop (Zero Noise!)
    float3 refr_accum = float3(0.0, 0.0, 0.0);
    float  path_accum = 0.0;
    float  tir_accum  = 0.0;
    float  sample_a   = ref_scene.a;
    float2 center_hit_uv = screen_uv;

    [unroll]
    for (int k = 0; k < 7; ++k)
    {
        float n_k = max(n0 + cauchy_B * SPEC_CAUCHY_DELTA[k], 1.01);
        SpectralTraceHit hit = trace_multibounce_spectral_ray(
            I, surf.N_front, N_back_in, surf.z_front, z_air, n_k, screen_uv, inv_vp
        );

        float4 s_sharp = sample_sharp_linear(hit.hit_uv, live_cap);
        float3 col_k = s_sharp.rgb;
        if (!live_cap)
        {
            float4 s_blur = g_blurred_backdrop.SampleLevel(g_linear_sampler, hit.hit_uv, 0.0);
            float frost_m = lerp(0.18, 0.02, smoothstep(0.08, 0.80, surf.u_edge));
            col_k = lerp(col_k, s_blur.rgb, saturate(frost_m + fog * 0.72));
            if (k == 3)
                sample_a = max(s_sharp.a, s_blur.a);
        }
        else if (k == 3)
        {
            center_hit_uv = hit.hit_uv;
            sample_a = s_sharp.a;
        }

        if (hit.tir_weight > 0.005)
        {
            float3 env_tir = sample_studio_env(
                hit.exit_dir, p, cursor_p, refract_scale, hover_sheen, is_light_bg, thin_film_rgb, thin_film_mix * 0.82
            );
            float tir_blend = saturate(hit.tir_weight * (0.58 + 0.30 * specular_rim) * liquid_lens * (1.0 - fog * 0.45));
            col_k = lerp(col_k, env_tir, tir_blend);
        }

        refr_accum += col_k * SPEC_RGB_WEIGHT[k];
        path_accum += hit.path_len_px * (1.0 / 7.0);
        tir_accum  += hit.tir_weight * (1.0 / 7.0);
    }

    // Live-capture condensation frosting: diffuse refracted text cleanly where mouse left breath/touch mist
    if (live_cap && fog > 0.004)
    {
        float3 soft_1 = sample_live_soft(center_hit_uv, inv_vp * ds * (1.0 + fog * 3.8));
        float3 soft_2 = sample_live_soft(center_hit_uv, inv_vp * ds * (2.2 + fog * 6.5));
        float3 fog_blur = 0.55 * soft_1 + 0.45 * soft_2;
        refr_accum = lerp(refr_accum, fog_blur, saturate(fog * 0.88));
    }

    float eff_sat = min(sat_boost * (live_cap ? 1.07 : 1.12), 1.92);
    float3 ray_rgb = apply_optical_grade(refr_accum, eff_sat, live_cap ? 1.02 : contrast_boost);

    // Subtle internal caustic focusing near lens curvature inflection + 2D PDE wave crests
    float int_caustic = pow(surf.u_edge, 2.6) * (1.0 - pow(surf.u_edge, 10.0)) * 0.13 * liquid_lens * r_norm
                      + saturate(ffs.wave_h * 0.9 + 0.08 * fluid_wave.z * min(local_flow, 1.3)) * 0.14 * liquid_lens;
    ray_rgb = saturate(ray_rgb * (1.0 + int_caustic) + int_caustic * 0.035);

    // 6. Beer-Lambert Physical Optical Absorption (High-Purity Cyan-Green Optical Glass Edge + Jewel Volume)
    float path_norm = clamp(path_accum / max(surf.H_peak, 1.0), 0.35, 5.2);
    float fill_a = saturate(fill_pm.a);
    float3 fill_straight = (fill_a > 0.002) ? saturate(fill_pm.rgb / fill_a) : float3(1.0, 1.0, 1.0);
    float chroma = max(fill_straight.r, max(fill_straight.g, fill_straight.b))
                 - min(fill_straight.r, min(fill_straight.g, fill_straight.b));
    float is_jewel = saturate(chroma * 1.45) * smoothstep(0.06, 0.38, fill_a);

    // Clear optical glass: trace iron-ion absorption yields pure crystal center + refined pale cyan-green thick rim!
    float3 clear_sigma = float3(0.072, 0.016, 0.022);
    float3 clear_trans = exp(-clear_sigma * path_norm);
    // Subtle dark optical edge depth on long multi-bounce TIR paths (real thick crystal ring)
    float tir_rim_depth = lerp(1.0, lerp(0.84, 0.72, is_light_bg), saturate((path_norm - 1.55) * 0.32) * surf.u_edge);
    float3 clear_body = fill_pm.rgb + (ray_rgb * clear_trans * tir_rim_depth) * (1.0 - fill_a);

    // Colored jewel glass (Tinted sapphire / Accent cobalt / Danger ruby)
    float3 absorb_target = max(lerp(float3(0.985, 0.992, 1.0), fill_straight, saturate(fill_a * 1.25)), float3(0.035, 0.035, 0.035));
    float3 sigma = -log(absorb_target);
    float3 jewel_trans = exp(-sigma * min(path_norm * 0.85, 2.2));
    float  vol_depth = lerp(0.54, 0.82, saturate((path_norm - 0.35) * 0.55));
    float3 jewel_body = saturate(ray_rgb * jewel_trans * (1.0 - fill_a * 0.44) + fill_straight * (fill_a * vol_depth));

    float3 body_rgb = lerp(clear_body, jewel_body, is_jewel);

    // 7. Condensation Fog Surface Scattering Layer (silky matte mist over glass, clears from edges inward)
    if (fog > 0.004)
    {
        float micro_sparkle = saturate(dot(ffs.fog_micro_slope, float2(-0.55, -0.83)) * 0.45 + 0.5);
        float3 fog_albedo = lerp(float3(0.68, 0.79, 0.90), float3(0.92, 0.95, 0.99), is_light_bg);
        fog_albedo *= (0.93 + 0.10 * micro_sparkle);
        float fog_scatter = smoothstep(0.04, 0.92, fog) * lerp(0.38, 0.42, is_light_bg);
        body_rgb = lerp(body_rgb, fog_albedo, fog_scatter);
    }

    // 8. Schlick Fresnel Reflection + Airy Thin-Film Iridescence + Studio Dome
    float f0 = pow((n0 - 1.0) / (n0 + 1.0), 2.0);
    float fresnel = f0 + (1.0 - f0) * pow(1.0 - ndotv, 5.0);
    float3 R_front = reflect(I, surf.N_front);
    float3 env_front = sample_studio_env(
        R_front, p, cursor_p, refract_scale, hover_sheen, is_light_bg, thin_film_rgb, thin_film_mix
    );

    float fog_gloss_damp = 1.0 - fog * 0.72;
    float refl_gain = lerp(1.0, 0.68, is_light_bg);
    float refl_w = saturate(fresnel * (0.48 + 0.56 * specular_rim) * liquid_lens * fog_gloss_damp * refl_gain);
    float lip_k1 = pow(saturate(dot(grad_2d, normalize(float2(-0.42, -0.91))) * 0.88 + 0.20), 2.0);
    float lip_k2 = pow(saturate(dot(grad_2d, normalize(float2( 0.42,  0.91))) * 0.86 + 0.16), 2.2);
    float lip_fresnel = pow(saturate(1.0 - dist_in / (2.6 * ds)), 2.0) * (0.15 + lip_k1 * 0.74 + lip_k2 * 0.46) * specular_rim * liquid_lens * fog_gloss_damp;
    float total_refl = saturate(refl_w + lip_fresnel * 0.62);

    // Subtle pearlescent Airy thin-film sheen strictly along curved shoulders & liquid bridge neck
    float film_sheen = (pow(1.0 - ndotv, 2.0) * 0.20 + bridge_w * 0.16) * liquid_lens * fog_gloss_damp;
    body_rgb = saturate(
        body_rgb * (1.0 - total_refl * lerp(0.32, 0.24, is_light_bg))
        + env_front * total_refl
        + thin_film_rgb * (film_sheen * lerp(0.62, 0.36, is_light_bg))
    );

    // Optical cyan-green crystal contour on bright gallery backgrounds for crisp silhouette legibility
    float body_lum = dot(body_rgb, float3(0.2126, 0.7152, 0.0722));
    float bright_body = smoothstep(0.40, 0.74, body_lum);
    float outer_contour = saturate(1.0 - dist_in / (1.85 * ds)) * bright_body * 0.30 * liquid_lens;
    body_rgb = lerp(body_rgb, float3(0.06, 0.20, 0.24), outer_contour);

    float eff_alpha = saturate(max(fill_a, glass_strength * saturate(sample_a)));
    return float4(body_rgb * eff_alpha, eff_alpha);
}

#endif // PRISM_LIQUID_RAYTRACE_HLSLI
