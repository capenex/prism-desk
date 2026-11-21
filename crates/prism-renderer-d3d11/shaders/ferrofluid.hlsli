// Prism-Desk Pure-GPU 3D Liquid Mercury Ferrofluid Shader (ferrofluid.hlsli)
// Included by sdf_primitive.hlsl when mode >= 8.5 (ferrofluid_stage = true).
// Features:
//   1. Multi-orb Smooth-Min liquid mercury fusion + dynamic magnetic liquid bridges
//   2. 3D Rosensweig magnetic spike instability heightfield + analytical finite-difference normals
//   3. Click-triggered high-energy liquid-metal standing wave ripples
//   4. High-contrast obsidian-chrome PBR Fresnel (F0 = 0.86, 0.90, 0.96) + cold industrial studio dome

// Multi-orb smooth-min SDF dedicated to ferrofluid: all satellite mercury droplets (1..5)
// form rich magnetic liquid bridges with the central ferrofluid body (orb 0), plus subtle
// perimeter Rosensweig magnetic spike modulation facing the cursor magnet!
float eval_ferrofluid_sdf(float2 p, float fluid_t, out float out_local_r, out float out_bridge_w)
{
    int count = (int)clamp(metaball_meta.x + 0.5, 0.0, 6.0);
    float k_main = max(metaball_meta.y, 1.0);
    float spike_amp = clamp(metaball_meta.w, 0.0, 2.5);
    float ds = dpi_scale_rel();

    float d = 1e5;
    float d0 = 1e5;
    float d_min_sat = 1e5;
    float w_sum = 0.0001;
    float r_acc = 0.0;

    [unroll]
    for (int i = 0; i < 6; ++i)
    {
        if (i < count)
        {
            float4 orb = metaball_orbs[i];
            float rx = max(orb.z, 1.0);
            float ry = max(orb.w, 1.0);
            float di = sd_capsule_orb(p - orb.xy, rx, ry);
            float ri = min(rx, ry);

            if (i == 0)
            {
                d = di;
                d0 = di;
            }
            else
            {
                // Stronger cohesive liquid-metal bridge smoothing for all magnetic satellite orbs
                float k_i = (i <= 2) ? k_main : (k_main * 0.72);
                d = smin_cubic(d, di, k_i);
                d_min_sat = min(d_min_sat, di);
            }

            float wi = exp(-max(di, 0.0) / max(ri * 0.95, 10.0));
            r_acc += ri * wi;
            w_sum += wi;
        }
    }

    // Subtle silhouette Rosensweig crown bristle along the outer rim facing the magnetic cursor!
    if (count > 0 && spike_amp > 0.02)
    {
        float2 c0 = metaball_orbs[0].xy;
        float2 rel0 = p - c0;
        float r0 = max(length(rel0), 1.0);
        float ang = atan2(rel0.y, rel0.x);

        float mag_bias = 0.42;
        if (cursor_params.z > 0.5)
        {
            float2 to_cur = cursor_params.xy - c0;
            float2 cur_dir = to_cur / max(length(to_cur), 1.0);
            float align = saturate(dot(rel0 / r0, cur_dir) * 0.55 + 0.45);
            float prox = exp(-length(p - cursor_params.xy) / (230.0 * ds));
            mag_bias = saturate(0.28 + 0.72 * (align * 0.58 + prox * 0.72));
        }

        float lobes = 0.5 + 0.5 * cos(ang * 14.0 - fluid_t * 1.45 + sin(ang * 5.0 + fluid_t * 0.8) * 0.45);
        float rim_spike = pow(lobes, 2.4) * (5.2 * ds) * min(spike_amp, 1.8) * mag_bias;
        float near_rim = exp(-abs(d) / (26.0 * ds));
        d -= rim_spike * near_rim;
    }

    out_local_r = clamp(r_acc / w_sum, 12.0 * ds, 118.0 * ds);
    out_bridge_w = (count >= 2)
        ? saturate(1.0 - abs(d0 - d_min_sat) / max(k_main * 0.92, 8.0))
          * saturate(1.0 - max(min(d0, d_min_sat), 0.0) / max(k_main * 1.15, 10.0))
        : 0.0;
    return d;
}

float2 eval_ferrofluid_normal_2d(float2 p, float fluid_t)
{
    float r_t, b_t;
    float eps = 0.85;
    float dx = eval_ferrofluid_sdf(p + float2(eps, 0.0), fluid_t, r_t, b_t)
             - eval_ferrofluid_sdf(p - float2(eps, 0.0), fluid_t, r_t, b_t);
    float dy = eval_ferrofluid_sdf(p + float2(0.0, eps), fluid_t, r_t, b_t)
             - eval_ferrofluid_sdf(p - float2(0.0, eps), fluid_t, r_t, b_t);
    float2 g = float2(dx, dy);
    float gl = length(g);
    return (gl > 0.0001) ? (g / gl) : float2(0.0, 0.0);
}

// 3D Rosensweig Magnetic Spike Heightfield (hexagonal close-packed + polar magnetic crown + standing wave)
float eval_ferro_spike_height(float2 p, float dist_in, float local_r, float bridge_w, float fluid_t, float spike_amp, float ds)
{
    float2 c0 = (metaball_meta.x > 0.5) ? metaball_orbs[0].xy : p;
    float2 lp = (p - c0) / max(ds, 0.5);

    // Magnetic flux density map: highest near cursor magnet, strong across central crown & stretched bridge
    float flux = 0.58 + 0.25 * bridge_w;
    float2 flow_shift = float2(fluid_t * 0.42, -fluid_t * 0.34);
    if (cursor_params.z > 0.5)
    {
        float2 to_cur = (cursor_params.xy - p) / max(ds, 0.5);
        float d_cur = length(to_cur);
        float prox = exp(-(d_cur * d_cur) / (2.0 * 145.0 * 145.0));
        flux = saturate(0.46 + 0.92 * prox + 0.32 * bridge_w);
        flow_shift += (to_cur / max(d_cur, 12.0)) * (prox * 1.15);
    }

    // Domain-warped hexagonal 3-wave interference (classic close-packed Rosensweig honeycomb cones!)
    float k_hex = 0.132;
    float2 warp = float2(
        sin(lp.y * 0.028 + fluid_t * 0.85) * 4.5 + cos(lp.x * 0.019 - fluid_t * 0.65) * 2.4,
        cos(lp.x * 0.028 - fluid_t * 0.78) * 4.5 + sin(lp.y * 0.021 + fluid_t * 0.55) * 2.4
    );
    float2 q = (lp + warp) * k_hex + flow_shift * 0.50;
    float w1 = cos(q.x);
    float w2 = cos(-0.5 * q.x + 0.8660254 * q.y);
    float w3 = cos(-0.5 * q.x - 0.8660254 * q.y);
    float hex_raw = saturate((w1 + w2 + w3 + 1.5) / 4.5);
    // Razor-sculpted conical Rosensweig peaks separated by deep pitch-black obsidian valleys!
    float hex_spike = pow(hex_raw, 2.75);

    // Secondary fine magnetic micro-cones rotated 30 deg for organic multi-scale ferrofluid cluster
    float2 q2 = mul(float2x2(0.866, -0.5, 0.5, 0.866), (lp - warp * 0.6) * 0.185) - flow_shift * 0.35;
    float m1 = cos(q2.x);
    float m2 = cos(-0.5 * q2.x + 0.8660254 * q2.y);
    float m3 = cos(-0.5 * q2.x - 0.8660254 * q2.y);
    float micro_spike = pow(saturate((m1 + m2 + m3 + 1.5) / 4.5), 3.1);

    // Smoothly taper spikes right at the silhouette edge so meniscus rim stays razor clean
    float interior_mask = smoothstep(2.0 * ds, 18.0 * ds, dist_in);
    float h_spikes = (hex_spike * 0.88 + micro_spike * 0.24) * flux * spike_amp * interior_mask;

    // Click / pulse-triggered high-energy concentric liquid-metal standing wave!
    float h_pulse = 0.0;
    if (click_pulse_color.a > 0.5 && click_pulse_params.w > 0.005)
    {
        float prog = saturate(click_pulse_params.z);
        float d_o = length(p - click_pulse_params.xy) / max(ds, 0.5);
        float front = lerp(14.0, 285.0, prog);
        float env = exp(-pow((d_o - front) / 52.0, 2.0)) * (1.0 - prog) * (1.0 - prog * 0.45);
        h_pulse = sin((d_o - front) * 0.14) * env * click_pulse_params.w * 0.72 * interior_mask;
    }

    // Plump convex liquid-mercury meniscus + dome height
    float rim_w = clamp(local_r * 0.56, 12.0 * ds, 36.0 * ds);
    float u = saturate(1.0 - dist_in / rim_w);
    float h_dome = sqrt(max(1.0 - pow(u, 2.45), 0.003)) * 1.05
                 + 0.24 * saturate(dist_in / max(local_r * 1.25, 16.0 * ds));

    return (h_dome * 19.0 + h_spikes * 18.5 + h_pulse * 9.5) * ds;
}

// High-contrast cold industrial studio reflection dome tailored specifically for black chrome / liquid mercury
float3 sample_ferro_studio_env(float3 R, float2 p, float4 cursor_p, float ds)
{
    float3 d = normalize(R);

    // Pitch-deep studio chamber backdrop -> guarantees blazing high-contrast liquid-chrome reflections!
    float elev = saturate(-d.y * 0.55 + d.z * 0.45 + 0.14);
    float3 env = lerp(float3(0.004, 0.006, 0.010), float3(0.032, 0.042, 0.064), elev);

    // 1. Primary wide curved overhead cold-white studio softbox strip (signature liquid mercury band!)
    float strip_y = exp(-pow((d.y + 0.66) / 0.18, 2.0));
    float strip_x = smoothstep(-0.88, -0.32, d.x) * (1.0 - smoothstep(0.35, 0.90, d.x));
    float strip_z = saturate(d.z * 0.85 + 0.35);
    float overhead_box = strip_y * (0.25 + 0.75 * strip_x) * strip_z;
    float overhead_core = pow(saturate(dot(d, normalize(float3(-0.24, -0.82, 0.52)))), 30.0);
    env += float3(0.97, 0.99, 1.00) * (overhead_box * 1.85 + overhead_core * 2.35);

    // 2. Crisp razor-thin secondary top-left silver bar light (makes every Rosensweig spike tip gleam!)
    float3 L_bar1 = normalize(float3(-0.70, -0.50, 0.51));
    float bar1 = pow(saturate(dot(d, L_bar1)), 16.0) * 0.85 + pow(saturate(dot(d, L_bar1)), 58.0) * 1.85;
    env += float3(0.92, 0.97, 1.00) * bar1;

    // 3. Restrained electric ice-cyan right vertical rim tube (sculpts mercury flanks & magnetic bridge necks)
    float3 L_cyan = normalize(float3(0.86, 0.14, 0.49));
    float cyan_tube = pow(saturate(dot(d, L_cyan)), 11.0) * 0.58 + pow(saturate(dot(d, L_cyan)), 42.0) * 1.25;
    env += float3(0.36, 0.84, 1.00) * cyan_tube;

    // 4. Cool silver-violet lower-left counter-bounce strip (adds depth to dark mercury underbelly)
    float3 L_vio = normalize(float3(-0.68, 0.60, 0.42));
    float vio_strip = pow(saturate(dot(d, L_vio)), 11.0) * 0.48 + pow(saturate(dot(d, L_vio)), 38.0) * 0.92;
    env += float3(0.62, 0.70, 0.98) * vio_strip;

    // 5. Focused floating 3D magnetic cursor spotlight
    if (cursor_p.z > 0.5)
    {
        float2 to_cur = (cursor_p.xy - p) / max(ds, 0.5);
        float dist2 = dot(to_cur, to_cur);
        float3 L_cur = normalize(float3(to_cur.x, to_cur.y, 120.0));
        float align = saturate(dot(d, L_cur));
        float atten = exp(-dist2 / (2.0 * 190.0 * 190.0));
        float spec = (pow(align, 12.0) * 0.75 + pow(align, 48.0) * 1.85) * atten;
        env += float3(0.88, 0.96, 1.00) * spec;
    }

    // Subtle studio dark horizon band (the iconic dark stripe inside real chrome spheres!)
    float horizon_cut = exp(-pow((d.y - 0.04) / 0.11, 2.0));
    env *= lerp(1.0, 0.24, horizon_cut * 0.75);

    return env;
}

float4 shade_ferrofluid_3d(
    float2 p,
    float  dist_in,
    float2 grad_2d,
    float  local_char_r,
    float  bridge_w,
    float  fluid_t,
    float4 cursor_p
)
{
    float ds = dpi_scale_rel();
    float spike_amp = clamp(metaball_meta.w, 0.15, 2.5);

    // 1. Finite-difference 3D heightfield normal across dome + Rosensweig spikes + standing waves
    float eps = 1.35 * ds;
    float h_c  = eval_ferro_spike_height(p, dist_in, local_char_r, bridge_w, fluid_t, spike_amp, ds);
    float d_xp = max(dist_in - grad_2d.x * eps, 0.0);
    float d_xm = max(dist_in + grad_2d.x * eps, 0.0);
    float d_yp = max(dist_in - grad_2d.y * eps, 0.0);
    float d_ym = max(dist_in + grad_2d.y * eps, 0.0);

    float h_xp = eval_ferro_spike_height(p + float2(eps, 0.0), d_xp, local_char_r, bridge_w, fluid_t, spike_amp, ds);
    float h_xm = eval_ferro_spike_height(p - float2(eps, 0.0), d_xm, local_char_r, bridge_w, fluid_t, spike_amp, ds);
    float h_yp = eval_ferro_spike_height(p + float2(0.0, eps), d_yp, local_char_r, bridge_w, fluid_t, spike_amp, ds);
    float h_ym = eval_ferro_spike_height(p - float2(0.0, eps), d_ym, local_char_r, bridge_w, fluid_t, spike_amp, ds);

    float2 slope = float2(h_xm - h_xp, h_ym - h_yp) / (2.0 * eps);
    // Reinforce crisp curved meniscus bevel along perimeter silhouette
    float rim_w = clamp(local_char_r * 0.45, 10.0 * ds, 28.0 * ds);
    float u_edge = saturate(1.0 - dist_in / rim_w);
    slope += grad_2d * (pow(u_edge, 1.85) * 1.45);

    float3 N = normalize(float3(slope.x, slope.y, 1.0));

    // View vector with subtle perspective across the ferrofluid stage
    float2 c0 = (metaball_meta.x > 0.5) ? metaball_orbs[0].xy : p;
    float3 V = normalize(float3(-(p - c0) / max(local_char_r * 7.5, 260.0 * ds), 1.0));
    float ndotv = saturate(dot(N, V));
    float3 R = reflect(-V, N);

    // 2. High-metallic Schlick Fresnel (liquid chrome / obsidian mercury F0 = 0.86, 0.90, 0.96)
    float3 F0 = float3(0.86, 0.90, 0.96);
    float fres_p = pow(1.0 - ndotv, 4.5);
    float3 fresnel = F0 + (1.0 - F0) * fres_p;

    // Valley ambient occlusion between Rosensweig spikes so spikes pop in bold 3D relief
    float rel_peak = saturate((h_c / max(ds, 0.5) - 16.0) / 17.5);
    float spike_ao = lerp(0.34, 1.08, rel_peak);

    // 3. Studio mirror reflection + subtle obsidian-black ferrofluid base absorption
    float3 env_refl = sample_ferro_studio_env(R, p, cursor_p, ds);
    float3 obsidian_base = float3(0.010, 0.014, 0.022);
    float3 metal_col = obsidian_base * 0.25 + env_refl * fresnel * spike_ao;

    // Extra crisp silver-white tip glint on tall Rosensweig spike crowns
    float tip_glint = pow(rel_peak, 3.2) * pow(saturate(dot(N, normalize(float3(-0.28, -0.64, 0.72)))), 6.0);
    metal_col += float3(0.92, 0.97, 1.00) * (tip_glint * 0.65);

    // 4. Electric blue-silver metallic grazing rim & liquid-bridge neck highlight
    float rim_band = pow(saturate(1.0 - dist_in / (5.5 * ds)), 2.2);
    float rim_dir = 0.35 + 0.65 * saturate(dot(grad_2d, normalize(float2(-0.55, -0.83))) * 0.5 + 0.5);
    metal_col += float3(0.46, 0.78, 1.00) * (rim_band * rim_dir * 0.42);
    metal_col += float3(0.38, 0.82, 1.00) * (bridge_w * fres_p * 0.32);

    // 5. Magnetic pulse shockwave specular sheen ring on click
    if (click_pulse_color.a > 0.5 && click_pulse_params.w > 0.005)
    {
        float prog = saturate(click_pulse_params.z);
        float d_o = length(p - click_pulse_params.xy) / max(ds, 0.5);
        float ring_r = lerp(10.0, 290.0, prog);
        float ring = exp(-pow((d_o - ring_r) / 22.0, 2.0)) * (1.0 - prog) * (1.0 - prog) * click_pulse_params.w;
        metal_col += float3(0.58, 0.88, 1.00) * (ring * 0.72);
    }

    // Soft ACES-like filmic shoulder so blazing chrome highlights stay crisp without harsh clipping
    metal_col = metal_col / (1.0 + metal_col * 0.32);
    metal_col = saturate(metal_col);

    // Opaque liquid mercury (alpha = 1.0; anti-aliased edge handled by outer shape_cov in ps_main)
    return float4(metal_col, 1.0);
}

// =========================================================================================
// Component-Level 3D Liquid-Chrome Ferrofluid Widget (Buttons / Switches / Tabs / Sliders)
// =========================================================================================

float eval_ferro_widget_crown(
    float2 p,
    float2 center,
    float2 half_size,
    float4 radii,
    float  d0,
    float  fluid_t,
    float  fx_s,
    float4 cursor_p,
    float  ds,
    out float2 out_n2,
    out float  out_cur_prox
)
{
    float2 rel = p - center;
    out_n2 = sd_rounded_box_normal(rel, half_size, radii);
    float2 lp = rel / max(ds, 0.5);
    // Closest point on rounded-rect contour: completely seamless around straight edges & corner arcs
    float2 edge_p = lp - out_n2 * (d0 / max(ds, 0.5));

    // Smooth glossy liquid-mercury Rosensweig crown wave along widget perimeter
    float2 q1 = edge_p * 0.34 + float2(fluid_t * 0.48, -fluid_t * 0.36);
    float w1 = cos(q1.x);
    float w2 = cos(-0.5 * q1.x + 0.8660254 * q1.y);
    float w3 = cos(-0.5 * q1.x - 0.8660254 * q1.y);
    float hex_crown = pow(saturate((w1 + w2 + w3 + 1.5) / 4.5), 2.35);

    // Subtle secondary harmonic for organic liquid crest variation (smooth, never frosty)
    float2 q2 = edge_p * 0.56 - float2(fluid_t * 0.62, fluid_t * 0.48);
    float m_wave = cos(q2.x) * cos(q2.y * 0.866 + q2.x * 0.5);
    float micro_crown = pow(saturate(m_wave * 0.5 + 0.5), 2.8);

    float raw_spike = saturate(hex_crown * 0.90 + micro_crown * 0.18);

    // Cursor magnetic attraction: spikes surge dramatically on the edge facing the magnet cursor!
    out_cur_prox = 0.0;
    float cur_boost = 0.0;
    if (cursor_p.z > 0.5)
    {
        float2 to_cur = (cursor_p.xy - p) / max(ds, 0.5);
        float d_cur = length(to_cur);
        out_cur_prox = exp(-(d_cur * d_cur) / (2.0 * 115.0 * 115.0));
        float2 cur_dir = to_cur / max(d_cur, 1.0);
        float align = saturate(dot(out_n2, cur_dir) * 0.55 + 0.45);
        cur_boost = out_cur_prox * (1.8 + 4.4 * align) * fx_s;
    }

    // Pulse surge on click
    float pulse_boost = 0.0;
    if (click_pulse_color.a > 0.5 && click_pulse_params.w > 0.005)
    {
        float prog = saturate(click_pulse_params.z);
        float d_o = length(p - click_pulse_params.xy) / max(ds, 0.5);
        float front = lerp(8.0, 260.0, prog);
        float env = exp(-pow((d_o - front) / 48.0, 2.0)) * (1.0 - prog);
        pulse_boost = env * click_pulse_params.w * 2.4 * fx_s;
    }

    float min_dim = min(half_size.x, half_size.y) / max(ds, 0.5);
    float size_k = clamp(min_dim / 11.0, 0.58, 1.15);
    float base_protrude = lerp(1.6, 4.5, fx_s) * size_k;
    return (base_protrude + cur_boost + pulse_boost) * raw_spike;
}

float eval_ferro_widget_sdf(
    float2 p,
    float2 center,
    float2 half_size,
    float4 radii,
    float  fluid_t,
    float  fx_s,
    float4 cursor_p,
    float  ds,
    out float out_spike_val,
    out float out_cur_prox
)
{
    float d0 = sd_rounded_box(p - center, half_size, radii);
    float2 n2;
    float protrude_l = eval_ferro_widget_crown(
        p, center, half_size, radii, d0, fluid_t, fx_s, cursor_p, ds, n2, out_cur_prox
    );
    out_spike_val = saturate(protrude_l / 6.2);
    float edge_band = exp(-abs(d0) / max(9.0 * ds, 1.0));
    // Divide slightly by 1.32 so angled conical flanks keep razor-crisp anti-aliasing
    return (d0 - protrude_l * ds * edge_band) / 1.32;
}

float4 shade_ferrofluid_widget_3d(
    float2 p,
    float2 center,
    float2 half_size,
    float4 radii,
    float  d_spiked,
    float  spike_val,
    float  cur_prox,
    float4 fill_pm,
    float4 border_pm,
    float  fluid_t,
    float  fx_s,
    float4 cursor_p
)
{
    float ds = dpi_scale_rel();
    float2 rel = p - center;
    float d0 = sd_rounded_box(rel, half_size, radii);
    float2 grad_2d = sd_rounded_box_normal(rel, half_size, radii);
    float dist_in = max(-d_spiked, 0.0);
    float min_r = min(half_size.x, half_size.y);
    bool is_knob = (half_size.x <= half_size.y * 1.28);

    // 1. Plump 3D convex chrome meniscus + glossy Rosensweig rim lobes (smooth dark mirror in text core!)
    float rim_w = is_knob ? clamp(min_r * 0.92, 6.0 * ds, 18.0 * ds) : clamp(min_r * 0.48, 5.5 * ds, 11.0 * ds);
    float u_edge = saturate(1.0 - dist_in / rim_w);
    float2 slope = grad_2d * (pow(u_edge, 1.75) * (is_knob ? 1.95 : 1.65));

    // Sculpted Rosensweig lobe normal perturbation strictly concentrated on knob body or button rim
    float2 lp = rel / max(ds, 0.5);
    float2 q = lp * 0.34 + float2(fluid_t * 0.48, -fluid_t * 0.36);
    float2 micro_grad = float2(
        sin(q.x) + 0.5 * sin(-0.5 * q.x + 0.866 * q.y) + 0.5 * sin(-0.5 * q.x - 0.866 * q.y),
        -0.866 * sin(-0.5 * q.x + 0.866 * q.y) + 0.866 * sin(-0.5 * q.x - 0.866 * q.y)
    );
    float ridge_mask = is_knob ? 0.90 : pow(u_edge, 1.35);
    slope += micro_grad * ((0.18 + 0.44 * spike_val + 0.24 * cur_prox) * fx_s * ridge_mask);

    // Click standing-wave metallic ripple
    float pulse_ring = 0.0;
    if (click_pulse_color.a > 0.5 && click_pulse_params.w > 0.005)
    {
        float prog = saturate(click_pulse_params.z);
        float2 dp = (p - click_pulse_params.xy) / max(ds, 0.5);
        float d_o = length(dp);
        float front = lerp(8.0, 260.0, prog);
        float env = exp(-pow((d_o - front) / 34.0, 2.0)) * (1.0 - prog) * click_pulse_params.w;
        float2 dir_o = dp / max(d_o, 1.0);
        slope += dir_o * (sin((d_o - front) * 0.24) * env * 0.75);
        pulse_ring = env;
    }

    float3 N = normalize(float3(slope.x, slope.y, 1.0));
    float3 V = normalize(float3(-rel / max(min_r * 5.5, 160.0 * ds), 1.0));
    float ndotv = saturate(dot(N, V));
    float3 R = reflect(-V, N);

    // 2. High-contrast obsidian liquid chrome Schlick Fresnel (F0 = 0.86, 0.90, 0.96)
    float3 F0 = float3(0.86, 0.90, 0.96);
    float fres_p = pow(1.0 - ndotv, 4.4);
    float3 fresnel = F0 + (1.0 - F0) * fres_p;
    float3 env_refl = sample_ferro_studio_env(R, p, cursor_p, ds);

    // Sleek obsidian-black chrome base with subtle primary/secondary hue separation
    float3 fill_rgb = (fill_pm.a > 0.01) ? saturate(fill_pm.rgb / fill_pm.a) : float3(0.03, 0.04, 0.07);
    float3 obsidian_base = lerp(float3(0.006, 0.009, 0.015), fill_rgb * 0.16, 0.45);

    // 3. Text-legibility obsidian valley: button center stays deep glossy black mirror so white text pops 100%!
    float interior_t = is_knob ? 0.0 : smoothstep(1.8 * ds, 7.2 * ds, max(-d0, 0.0));
    float refl_gain = lerp(1.15, 0.16, interior_t);
    float3 metal_col = obsidian_base + env_refl * fresnel * refl_gain;

    // 4. Razor upper chrome bevel highlight + gleaming spike tips + electric ice-cyan grazing rim!
    float upper_band = smoothstep(0.20, -0.92, rel.y / max(half_size.y, 1.0)) * pow(u_edge, 1.85);
    metal_col += float3(0.95, 0.98, 1.00) * (upper_band * (is_knob ? 0.88 : 0.44 * (1.0 - interior_t * 0.75)));

    float tip_glint = pow(spike_val, 1.75) * pow(u_edge, 1.55);
    metal_col += float3(0.84, 0.94, 1.00) * (tip_glint * (0.68 + 0.58 * cur_prox));

    float3 rim_tint = (border_pm.a > 0.02)
        ? lerp(float3(0.42, 0.82, 1.00), saturate(border_pm.rgb / border_pm.a), 0.45)
        : float3(0.42, 0.82, 1.00);
    float rim_band = pow(saturate(1.0 - dist_in / (3.0 * ds)), 2.2);
    metal_col += rim_tint * (rim_band * (0.46 + 0.44 * cur_prox));
    metal_col += float3(0.62, 0.90, 1.00) * (pulse_ring * 0.78);

    // Filmic shoulder so chrome highlights stay razor crisp without harsh clipping
    metal_col = metal_col / (1.0 + metal_col * 0.30);
    return float4(saturate(metal_col), 1.0);
}
