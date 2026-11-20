// Prism-Desk Analytic 3D Ray-Traced Liquid Glass Optics (liquid_raytrace.hlsli)
// 纯 D3D11 HLSL 解析 3D 光线追踪（0 额外 DrawCall / 0 额外字节）：
// 1. 3D 凸枕/液滴高度场与解析法线（含 3 谐波活体行波 + 点击毛细冲击波坡度）
// 2. 双界面斯涅尔定律折射（Air -> Glass -> Air）+ 真 Cauchy RGB 三通道色散
// 3. 临界角全内反射（TIR）水晶/水银弯月亮环 + 自然红蓝临界角色散
// 4. Beer-Lambert 真实物理光程体积吸光（水晶 / 蓝琉璃 / 钴蓝 / 红宝石纵深透射）
// 5. Schlick 菲涅尔反射 + 程序化 3D 棚拍柔光环境穹顶 + 3D 悬空鼠标光源
// 6. 玻璃投影内的真实凸透镜聚焦焦散光斑（Optical Caustics in Drop Shadow）

#ifndef PRISM_LIQUID_RAYTRACE_HLSLI
#define PRISM_LIQUID_RAYTRACE_HLSLI

// 3-harmonic traveling capillary wave field: xy = surface slope, z = height (-1..1)
float3 eval_fluid_wave(float2 p, float t)
{
    float ph1 = dot(p, float2(0.031, 0.020)) - t * 2.15;
    float ph2 = dot(p, float2(-0.023, 0.035)) + t * 1.65;
    float ph3 = dot(p, float2(0.015, -0.028)) - t * 1.32;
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

// Analytic 3D convex pillow-dome height field & exact normal (with live fluid wave + capillary shockwave)
LiquidSurface3D eval_liquid_surface_3d(
    float2 rel,
    float2 half_size,
    float  dist_in,
    float2 grad_2d,
    float  liquid_lens,
    float  local_flow,
    float3 fluid_wave,
    float2 ripple_slope,
    float  ripple_height,
    bool   live_cap
)
{
    LiquidSurface3D s;
    float min_half = max(min(half_size.x, half_size.y), 1.0);
    float rim_w = clamp(min_half * (live_cap ? 0.74 : 0.68), 10.0, live_cap ? 30.0 : 22.0);
    float u = saturate(1.0 - dist_in / rim_w);

    // Super-elliptical meniscus height profile: steep crisp rim transitioning smoothly into full dome
    float H_peak = clamp(min_half * (live_cap ? 0.56 : 0.48), 10.0, live_cap ? 26.0 : 20.0) * liquid_lens;
    float k_exp = 2.35;
    float uk = pow(u, k_exp);
    float h_rim = sqrt(max(1.0 - uk, 0.0020));
    float dh_du = -0.5 * k_exp * pow(max(u, 0.0001), k_exp - 1.0) / sqrt(max(1.0 - uk, 0.0055));
    // d(z_rim)/d(dist_in) = H_peak * (-dh_du / rim_w) > 0, outward normal tilts along +grad_2d
    float rim_slope_mag = clamp((H_peak / rim_w) * abs(dh_du), 0.0, 4.4);

    // Subtle full-body convex pillow crown (gives true magnifying dome across entire droplet)
    float2 norm_rel = rel / max(half_size, float2(1.0, 1.0));
    float r2 = dot(norm_rel, norm_rel);
    float dome_amp = live_cap ? 0.24 : 0.16;
    float h_dome = dome_amp * max(1.0 - r2 * 0.78, 0.0);
    float2 dome_slope = (norm_rel / max(half_size, float2(1.0, 1.0))) * (dome_amp * 1.56 * H_peak);

    // Live traveling capillary wave perturbation on 3D height & surface normal
    float wave_amp = 0.075 * min(local_flow, 1.6) * liquid_lens;
    float h_wave = fluid_wave.z * wave_amp;
    float2 wave_slope = fluid_wave.xy * (0.28 * min(local_flow, 1.6) * liquid_lens) * (0.62 + 0.38 * u);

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
    float3 irid_col,
    float  irid_mix
)
{
    float3 d = normalize(dir);

    // Base horizon sky gradient: deep contrast zenith/ground so crystal reflections stay crisp, never milky
    float up_t = saturate(-d.y * 0.55 + d.z * 0.45 + 0.28);
    float3 sky_dark  = lerp(float3(0.01, 0.02, 0.05), float3(0.14, 0.24, 0.40), up_t);
    float3 sky_light = lerp(float3(0.08, 0.14, 0.26), float3(0.86, 0.93, 1.00), up_t);
    float3 env = lerp(sky_dark, sky_light, is_light_bg);

    // 1. Primary 360-deg overhead studio softbox ceiling (catches grazing meniscus reflections even when d.z < 0!)
    float3 L_top = normalize(float3(-0.32, -0.84, 0.44));
    float a_top = saturate(dot(d, L_top));
    // Overhead grazing ceiling strip: bright whenever reflected ray tilts upward (-d.y) at steep rim angles
    float overhead_strip = pow(saturate(-d.y * 0.92 - d.x * 0.34), 2.4) * (0.38 + 0.62 * saturate(1.0 - abs(d.z) * 0.45));
    float softbox_broad = pow(a_top, 7.0) * 0.45 + overhead_strip * 0.85;
    float softbox_core  = pow(a_top, 30.0) * 1.55;
    float3 top_col = lerp(float3(0.92, 0.98, 1.00), float3(1.00, 1.00, 1.00), is_light_bg);
    env += top_col * (softbox_broad + softbox_core);

    // 2. Cool cyan-ice counter bounce reflector (bottom-right, illuminates lower meniscus rim cleanly)
    float3 L_rim = normalize(float3(0.46, 0.80, 0.39));
    float a_rim = saturate(dot(d, L_rim));
    float lower_bounce = pow(saturate(d.y * 0.90 + d.x * 0.38), 2.8) * (0.35 + 0.65 * saturate(1.0 - abs(d.z) * 0.45));
    float rim_glow = pow(a_rim, 9.0) * 0.36 + pow(a_rim, 30.0) * 0.90 + lower_bounce * 0.68;
    float3 rim_col = lerp(float3(0.62, 0.90, 1.00), float3(0.86, 0.96, 1.00), is_light_bg);
    env += rim_col * rim_glow;

    // 3. Subtle warm studio kicker (top-right) for multi-temperature glass realism
    float3 L_warm = normalize(float3(0.74, -0.44, 0.51));
    float a_warm = saturate(dot(d, L_warm));
    float warm_glow = pow(a_warm, 20.0) * 0.42;
    env += float3(1.00, 0.90, 0.82) * warm_glow;

    // 4. Floating 3D mouse-tracked studio point light
    if (cursor_p.z > 0.5 && hover_sheen > 0.005)
    {
        float2 to_cur = cursor_p.xy - p;
        float dist2 = dot(to_cur, to_cur);
        float3 L_cur = normalize(float3(to_cur.x, to_cur.y, 135.0));
        float cur_align = saturate(dot(d, L_cur));
        float atten = exp(-dist2 / (2.0 * 175.0 * 175.0));
        float cur_spec = (pow(cur_align, 10.0) * 0.55 + pow(cur_align, 38.0) * 1.15) * atten * hover_sheen * min(refract_scale, 1.6);
        env += float3(0.92, 0.98, 1.00) * cur_spec;
    }

    // Restrained pearl thin-film iridescence tint on specular highlights when flowing
    float3 tinted = env * lerp(float3(1.0, 1.0, 1.0), irid_col, irid_mix * 0.55);
    return saturate(tinted);
}

// Trace one spectral channel (R/G/B) through front interface (Air->Glass) & back interface (Glass->Air + TIR)
// Returns: xy = scene hit UV, z = physical internal path length L (px), w = TIR blend factor (0..1)
float4 trace_snell_channel(
    float3 I,
    float3 N_front,
    float3 N_back_in,
    float  z_front,
    float  z_air,
    float  ior,
    float2 screen_uv,
    float2 inv_vp
)
{
    // Interface 1: Air (n=1.0) -> Glass (n=ior)
    float3 T1 = refract(I, N_front, 1.0 / max(ior, 1.0001));
    if (dot(T1, T1) < 0.0001)
        T1 = I;

    // Travel across physical 3D glass thickness to back surface z = 0
    float t1 = z_front / max(-T1.z, 0.16);
    float2 p2_off = T1.xy * t1;

    // Interface 2: Glass (n=ior) -> Air (n=1.0) with true critical-angle TIR
    float cos_i2 = saturate(dot(-T1, N_back_in));
    float sin2_t = ior * ior * max(1.0 - cos_i2 * cos_i2, 0.0);
    float tir_w = smoothstep(0.82, 1.01, sin2_t);

    float3 T2 = refract(T1, N_back_in, ior);
    float2 hit_off = p2_off;
    if (dot(T2, T2) > 0.0001)
    {
        float t_air = z_air / max(-T2.z, 0.24);
        hit_off += T2.xy * t_air;
    }
    else
    {
        // Beyond critical angle: internal reflection keeps lateral pull bounded inside lens
        hit_off += T1.xy * (z_air * 0.45);
        tir_w = 1.0;
    }

    // Clamp extreme grazing displacements smoothly to keep optical readout crisp & artifact-free
    float max_off = 44.0;
    float off_len = length(hit_off);
    if (off_len > max_off)
        hit_off *= (max_off / off_len);

    float2 hit_uv = saturate(screen_uv + hit_off * inv_vp);
    return float4(hit_uv, t1, tir_w);
}

// Optical Caustics in Drop Shadow: convex-lens focused light spot & colored crystal transmission inside shadow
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
    float  local_flow
)
{
    float2 shadow_p = p - float2(center.x, center.y + shadow_off_y);
    float d_shadow = sd_rounded_box(shadow_p, half_size, radii);
    float sigma = max(shadow_blur * 0.55, 0.5);
    float s = max(d_shadow, 0.0) / sigma;
    float shadow_cov = exp(-0.55 * s * s) * saturate(1.0 - max(d_shadow, 0.0) / (shadow_blur * 2.2));
    float outside_mask = saturate(0.5 + d_shape);

    if (liquid_lens <= 0.005 || refract_scale <= 0.01)
    {
        return shadow_color * (shadow_cov * outside_mask);
    }

    // Convex-lens focal caustic STRICTLY inside the lower drop shadow footprint (never a top/side halo!)
    float2 light_shift = float2(shadow_off_y * 0.22, shadow_off_y * 1.05);
    float2 c_rel = p - (center + light_shift);
    // Converging rays focus into a tighter footprint inside the outer shadow rim, preserving dark shadow framing
    float2 focal_half = max(half_size - float2(shadow_blur * 0.42, shadow_blur * 0.30), float2(2.0, 2.0));
    float d_focal = sd_rounded_box(c_rel, focal_half, radii);

    float core_w = max(shadow_blur * 0.34, 2.4);
    float focal_core = exp(-pow(max(d_focal, 0.0) / core_w, 2.0));
    // Strictly below the glass body along the downward refracted light path (0 above/beside the top half!)
    float under_lip = smoothstep(half_size.y * 0.15, half_size.y * 0.98, p.y - center.y);
    float x_center_bias = 1.0 - smoothstep(half_size.x * 0.55, half_size.x * 1.05, abs(c_rel.x));
    float lower_band = saturate(1.0 - max(d_shape, 0.0) / max(shadow_blur * 0.95, 5.0));
    float wave_shimmer = 1.0 + fluid_wave.z * 0.18 * min(local_flow, 1.4);
    float caustic_energy = focal_core * under_lip * (0.45 + 0.55 * x_center_bias) * lower_band
                         * saturate(refract_scale / 1.45) * liquid_lens * wave_shimmer * outside_mask;

    // Derive transmitted caustic color from glass body tint (Clear -> subtle crystal spot, Colored -> ruby/cobalt jewel glow)
    float4 fill_avg = 0.5 * (fill_top + fill_bottom);
    float fill_a = saturate(fill_avg.a);
    float3 fill_straight = (fill_a > 0.005) ? saturate(fill_avg.rgb / fill_a) : float3(1.0, 1.0, 1.0);
    float chroma = max(fill_straight.r, max(fill_straight.g, fill_straight.b))
                 - min(fill_straight.r, min(fill_straight.g, fill_straight.b));
    float color_mix = saturate(chroma * 1.45 * smoothstep(0.06, 0.42, fill_a));

    // Vibrant stained-glass transmission hue for colored buttons; crisp delicate focus spot for clear droplets
    float3 jewel_tint = saturate(pow(max(fill_straight, 0.01), 0.78) * 1.18);
    float3 crystal_tint = float3(0.84, 0.95, 1.00);
    float3 caustic_rgb = lerp(crystal_tint, jewel_tint, color_mix);

    // Subtle spectral fringe along horizontal caustic axis
    float disp_x = clamp(c_rel.x / max(half_size.x, 8.0), -1.0, 1.0);
    caustic_rgb *= saturate(float3(1.0 + disp_x * 0.09, 1.0, 1.0 - disp_x * 0.09));

    // Keep outer dark drop shadow crisp for 3D floating depth; punch through ONLY inside the focused caustic core
    float shadow_punch = 1.0 - saturate(caustic_energy * lerp(0.52, 0.42, color_mix));
    float4 out_sh = shadow_color * (shadow_cov * outside_mask * shadow_punch);

    // Restrained, jewel-like super-premultiplied caustic focus (distinct inside shadow, zero hazy white halo)
    float caustic_gain = lerp(0.11, 0.28, color_mix) * saturate(shadow_cov * 2.1);
    out_sh.rgb += caustic_rgb * (caustic_energy * caustic_gain);
    return out_sh;
}

// Complete Analytic 3D Ray-Traced Liquid Glass Surface Shader (0 extra DrawCalls):
// Two-surface Snell refraction + Cauchy RGB dispersion + critical-angle TIR + Beer-Lambert + Schlick Fresnel
float4 shade_liquid_glass_3d(
    float2 p,
    float2 center,
    float2 half_size,
    float4 radii,
    float  dist_in,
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
    out float3 out_irid_col
)
{
    float2 inv_vp = 1.0 / max(viewport_size, float2(1.0, 1.0));
    float2 raw_uv = p * inv_vp;
    float2 screen_uv = live_cap ? raw_uv : apply_curved_display_uv(raw_uv, curved_glass);
    float2 rel = p - center;
    float2 grad_2d = sd_rounded_box_normal(rel, half_size, radii);

    // 1. Analytic 3D pillow-dome surface height & exact normal
    LiquidSurface3D surf = eval_liquid_surface_3d(
        rel, half_size, dist_in, grad_2d, liquid_lens, local_flow, fluid_wave,
        ripple_slope, ripple_height, live_cap
    );

    // Gently perspective-tilted view ray from virtual camera above droplet center
    float min_half = max(min(half_size.x, half_size.y), 1.0);
    float3 I = normalize(float3(rel / max(min_half * 5.2, 85.0), -1.0));

    // 2. Cauchy RGB refractive indices driven by refract_scale (n_G = 1.50 at default 1.50x)
    float r_norm = clamp(refract_scale / 1.5, 0.0, 1.38);
    float n_g = 1.0 + 0.50 * r_norm;
    float dn  = 0.052 * clamp(refract_scale / 1.5, 0.0, 1.48);
    float n_r = max(n_g - dn, 1.0);
    float n_b = n_g + 1.18 * dn;

    // Back-surface inward normal (curved meniscus near perimeter triggers crisp narrow TIR crystal ring)
    float meniscus_tilt = pow(surf.u_edge, 2.8) * 0.64 * liquid_lens;
    float3 N_back_in = normalize(float3(-grad_2d * meniscus_tilt, 1.0));
    float z_air = (live_cap ? 17.5 : 10.5) * liquid_lens;

    // 3. Independent Two-Surface Snell Ray Trace for R / G / B channels
    float4 tr_r = trace_snell_channel(I, surf.N_front, N_back_in, surf.z_front, z_air, n_r, screen_uv, inv_vp);
    float4 tr_g = trace_snell_channel(I, surf.N_front, N_back_in, surf.z_front, z_air, n_g, screen_uv, inv_vp);
    float4 tr_b = trace_snell_channel(I, surf.N_front, N_back_in, surf.z_front, z_air, n_b, screen_uv, inv_vp);

    float4 sh_g = sample_sharp_linear(tr_g.xy, live_cap);
    float  sh_r = sample_sharp_linear(tr_r.xy, live_cap).r;
    float  sh_b = sample_sharp_linear(tr_b.xy, live_cap).b;

    float3 refr_rgb;
    float sample_a = sh_g.a;
    if (live_cap)
    {
        float3 soft_rgb = sample_live_soft(tr_g.xy, inv_vp);
        float frost_mix = lerp(0.04, 0.0, smoothstep(0.05, 0.55, surf.u_edge));
        refr_rgb = lerp(float3(sh_r, sh_g.g, sh_b), soft_rgb, frost_mix);
    }
    else
    {
        float4 bl_g = g_blurred_backdrop.SampleLevel(g_linear_sampler, tr_g.xy, 0.0);
        float  bl_r = g_blurred_backdrop.SampleLevel(g_linear_sampler, tr_r.xy, 0.0).r;
        float  bl_b = g_blurred_backdrop.SampleLevel(g_linear_sampler, tr_b.xy, 0.0).b;
        float frost_mix = lerp(0.20, 0.02, smoothstep(0.08, 0.80, surf.u_edge));
        refr_rgb = lerp(float3(sh_r, sh_g.g, sh_b), float3(bl_r, bl_g.g, bl_b), frost_mix);
        sample_a = max(sample_a, bl_g.a);
    }

    float eff_sat = min(sat_boost * (live_cap ? 1.06 : 1.12), 1.92);
    refr_rgb = apply_optical_grade(refr_rgb, eff_sat, live_cap ? 1.02 : contrast_boost);

    // Detect dark vs bright scene beneath glass for adaptive studio dome & outer lip contrast
    float bg_lum = dot(refr_rgb, float3(0.2126, 0.7152, 0.0722));
    float is_light_bg = smoothstep(0.32, 0.68, bg_lum);

    // Subtle thin-film pearl iridescence strictly gated on local_flow / shockwave (0 when static!)
    float irid_phase = atan2(surf.N_front.y, surf.N_front.x) * 1.5 - fluid_t * 1.25 + fluid_wave.z * 0.75;
    out_irid_col = (local_flow > 0.001 || ripple_crest > 0.005)
        ? (0.84 + 0.16 * cos(irid_phase + float3(0.0, 2.094, 4.188)))
        : float3(1.0, 1.0, 1.0);
    float irid_mix = (local_flow > 0.001 || ripple_crest > 0.005)
        ? saturate(0.22 + 0.32 * min(local_flow, 1.5) + ripple_crest * 0.36) * liquid_lens
        : 0.0;

    // 4. Critical-angle Total Internal Reflection (TIR) crystal/mercury ring along steep meniscus
    float3 T1_g = refract(I, surf.N_front, 1.0 / max(n_g, 1.0001));
    if (dot(T1_g, T1_g) < 0.0001)
        T1_g = I;
    float3 R_tir = reflect(T1_g, N_back_in);
    float3 env_tir = sample_studio_env(
        R_tir, p, cursor_p, refract_scale, hover_sheen, is_light_bg, out_irid_col, irid_mix
    );
    float tir_strength = (0.64 + 0.28 * specular_rim) * liquid_lens;
    float3 ray_rgb = float3(
        lerp(refr_rgb.r, env_tir.r, saturate(tr_r.w * tir_strength)),
        lerp(refr_rgb.g, env_tir.g, saturate(tr_g.w * tir_strength)),
        lerp(refr_rgb.b, env_tir.b, saturate(tr_b.w * tir_strength))
    );

    // Subtle internal caustic focusing boost near lens curvature inflection + live wave crests
    float int_caustic = pow(surf.u_edge, 2.6) * (1.0 - pow(surf.u_edge, 10.0)) * 0.13 * liquid_lens * r_norm
                      + pow(saturate(fluid_wave.z * 0.5 + 0.5), 3.6) * 0.08 * min(local_flow, 1.5) * liquid_lens;
    ray_rgb = saturate(ray_rgb * (1.0 + int_caustic) + int_caustic * 0.04);

    // 5. Beer-Lambert physical volumetric absorption along internal ray path length L
    float path_norm = clamp(tr_g.z / max(surf.H_peak, 1.0), 0.22, 2.1);
    float fill_a = saturate(fill_pm.a);
    float3 fill_straight = (fill_a > 0.002) ? saturate(fill_pm.rgb / fill_a) : float3(1.0, 1.0, 1.0);
    float chroma = max(fill_straight.r, max(fill_straight.g, fill_straight.b))
                 - min(fill_straight.r, min(fill_straight.g, fill_straight.b));
    float is_jewel = saturate(chroma * 1.45) * smoothstep(0.06, 0.38, fill_a);

    // Clear crystal: ultra-low optical absorption (~98% transmission, crisp crystal edge)
    float3 clear_trans = exp(-float3(0.024, 0.012, 0.004) * path_norm);
    float3 clear_body = fill_pm.rgb + (ray_rgb * clear_trans) * (1.0 - fill_a);

    // Colored jewel crystal (Tinted sapphire / Accent cobalt / Danger ruby):
    // Thin edges stay luminous & translucent; thick center deepens richly via Beer-Lambert exp(-sigma * L)
    float3 absorb_target = max(lerp(float3(0.985, 0.992, 1.0), fill_straight, saturate(fill_a * 1.25)), float3(0.035, 0.035, 0.035));
    float3 sigma = -log(absorb_target);
    float3 jewel_trans = exp(-sigma * (path_norm * 1.15));
    float  vol_depth = lerp(0.56, 0.84, saturate((path_norm - 0.24) * 0.90));
    float3 jewel_body = saturate(ray_rgb * jewel_trans * (1.0 - fill_a * 0.44) + fill_straight * (fill_a * vol_depth));

    float3 body_rgb = lerp(clear_body, jewel_body, is_jewel);

    // 6. Schlick Fresnel reflection against procedural 3D studio dome + 3D mouse point light
    float f0 = pow((n_g - 1.0) / (n_g + 1.0), 2.0);
    float ndotv = saturate(dot(surf.N_front, -I));
    float fresnel = f0 + (1.0 - f0) * pow(1.0 - ndotv, 5.0);
    float3 R_front = reflect(I, surf.N_front);
    float3 env_front = sample_studio_env(
        R_front, p, cursor_p, refract_scale, hover_sheen, is_light_bg, out_irid_col, irid_mix
    );

    float refl_w = saturate(fresnel * (0.50 + 0.58 * specular_rim) * liquid_lens);
    // Crisp dual-pole meniscus Fresnel grazing sheen right at the outer lip (dist_in < 2.3px)
    float lip_k1 = pow(saturate(dot(grad_2d, normalize(float2(-0.42, -0.91))) * 0.88 + 0.20), 2.0);
    float lip_k2 = pow(saturate(dot(grad_2d, normalize(float2( 0.42,  0.91))) * 0.86 + 0.16), 2.2);
    float lip_fresnel = pow(saturate(1.0 - dist_in / 2.4), 2.0) * (0.14 + lip_k1 * 0.72 + lip_k2 * 0.46) * specular_rim * liquid_lens;
    float total_refl = saturate(refl_w + lip_fresnel * 0.64);
    body_rgb = saturate(body_rgb * (1.0 - total_refl * 0.34) + env_front * total_refl);

    // Subtle dark optical lip contour on very bright light-theme backgrounds for clear silhouette legibility
    float body_lum = dot(body_rgb, float3(0.2126, 0.7152, 0.0722));
    float bright_body = smoothstep(0.46, 0.78, body_lum);
    float outer_contour = saturate(1.0 - dist_in / 1.45) * bright_body * 0.22 * liquid_lens;
    body_rgb = lerp(body_rgb, float3(0.04, 0.10, 0.22), outer_contour);

    float eff_alpha = saturate(max(fill_a, glass_strength * saturate(sample_a)));
    return float4(body_rgb * eff_alpha, eff_alpha);
}

#endif // PRISM_LIQUID_RAYTRACE_HLSLI
