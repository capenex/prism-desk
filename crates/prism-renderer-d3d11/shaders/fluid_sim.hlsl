// Prism-Desk 2D Damped Wave Equation & Condensation Fog Evaporation Shader (fluid_sim.hlsl)
// 128x128 R16G16B16A16_FLOAT Ping-Pong 物理场（总显存 256 KB，仅启用时懒分配）：
//   R = wave_h (2D 阻尼波动方程高度场，9-point 各向同性拉普拉斯 + Neumann 边界反射)
//   G = wave_v (垂直速度场 d(h)/dt)
//   B = condensation_fog (鼠标划过人体体温冷凝水雾浓度 0..1，边缘优先热蒸发 ~3.5s 消散)
//   A = fog_age / auxiliary thermal trail

cbuffer FluidSimCb : register(b0)
{
    float4 sim_params;     // x = dt_secs, y = aspect (w/h), z = clear_flag (1/0), w = time_secs
    float4 pointer_params; // xy = pointer_uv (0..1), z = pointer_active (1/0), w = pointer_speed (0..2)
    float4 impulse_params; // xy = impulse_uv (0..1), z = impulse_strength, w = impulse_radius_uv
    float4 fog_params;     // x = fog_strength (0..1.5), y = wave_damping, z = wave_c2, w = evap_rate
    float4 mode_params;    // x = sim_mode (0=WaveCondensation, 1=InkCapillary), y = ink_wetness, z = ink_dry_rate, w = ink_tint (0=black, 1=cinnabar)
};

Texture2D<float4> g_prev_field     : register(t0);
SamplerState      g_linear_sampler : register(s0);

struct VSOut
{
    float4 position : SV_POSITION;
    float2 uv       : TEXCOORD0;
};

static const float GRID_SIZE = 128.0;
static const float INV_GRID  = 1.0 / 128.0;

float hash21(float2 p)
{
    p = frac(p * float2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return frac(p.x * p.y);
}

float value_noise(float2 p)
{
    float2 i = floor(p);
    float2 f = frac(p);
    float2 u = f * f * (3.0 - 2.0 * f);
    float a = hash21(i);
    float b = hash21(i + float2(1.0, 0.0));
    float c = hash21(i + float2(0.0, 1.0));
    float d = hash21(i + float2(1.0, 1.0));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

float4 sample_clamped(float2 uv)
{
    float2 c_uv = clamp(uv, float2(0.5 * INV_GRID, 0.5 * INV_GRID), float2(1.0 - 0.5 * INV_GRID, 1.0 - 0.5 * INV_GRID));
    return g_prev_field.SampleLevel(g_linear_sampler, c_uv, 0.0);
}

// Xuan paper anisotropic bamboo/mulberry fiber permeability & dominant strand angle
void eval_xuan_fiber_field(float2 uv, float aspect, out float perm, out float2 strand_dir)
{
    float2 p = uv * float2(aspect, 1.0);
    // Long flowing deckle fibers + medium criss-cross fibers + fine pore clumps
    float n_long_a = value_noise(p * float2(26.0, 7.5) + float2(1.3, 4.7));
    float n_long_b = value_noise(p * float2(9.0, 29.0) + float2(8.2, 2.1));
    float n_fine   = value_noise(p * 42.0 + float2(13.4, 7.9));
    float n_angle  = value_noise(p * 11.0 + float2(3.1, 6.4)) * 6.2831853;
    strand_dir = float2(cos(n_angle), sin(n_angle));
    perm = saturate(0.24 + 0.44 * n_long_a + 0.34 * n_long_b + 0.28 * n_fine - 0.14);
}

float4 step_ink_capillary(float2 uv, float dt, float dt_n, float aspect)
{
    float4 c  = sample_clamped(uv);
    float4 l  = sample_clamped(uv + float2(-INV_GRID,  0.0));
    float4 r  = sample_clamped(uv + float2( INV_GRID,  0.0));
    float4 u  = sample_clamped(uv + float2( 0.0, -INV_GRID));
    float4 d  = sample_clamped(uv + float2( 0.0,  INV_GRID));
    float4 ul = sample_clamped(uv + float2(-INV_GRID, -INV_GRID));
    float4 ur = sample_clamped(uv + float2( INV_GRID, -INV_GRID));
    float4 dl = sample_clamped(uv + float2(-INV_GRID,  INV_GRID));
    float4 dr = sample_clamped(uv + float2( INV_GRID,  INV_GRID));

    float perm;
    float2 fdir;
    eval_xuan_fiber_field(uv, aspect, perm, fdir);

    // Anisotropic 8-neighbor conductivity aligned to Xuan paper fibers + aspect-ratio compensation
    float inv_asp = 1.0 / max(aspect, 0.4);
    float ax = (0.72 + 0.95 * abs(fdir.x)) * inv_asp;
    float ay = (0.72 + 0.95 * abs(fdir.y)) * min(aspect, 2.2);
    float diag_comp = 0.5 * (inv_asp + min(aspect, 2.2));
    float ad1 = (0.38 + 0.62 * abs(dot(fdir, normalize(float2( 1.0,  1.0))))) * diag_comp;
    float ad2 = (0.38 + 0.62 * abs(dot(fdir, normalize(float2( 1.0, -1.0))))) * diag_comp;

    // Slight fiber pore modulation per direction so ink wicks in irregular organic tendrils
    float2 pp = uv * float2(aspect, 1.0) * 34.0;
    float wl  = ax  * (0.65 + 0.70 * value_noise(pp + float2(-1.1,  0.0)));
    float wr  = ax  * (0.65 + 0.70 * value_noise(pp + float2( 1.1,  0.0)));
    float wu  = ay  * (0.65 + 0.70 * value_noise(pp + float2( 0.0, -1.1)));
    float wd  = ay  * (0.65 + 0.70 * value_noise(pp + float2( 0.0,  1.1)));
    float wul = ad1 * (0.55 + 0.70 * value_noise(pp + float2(-0.8, -0.8)));
    float wdr = ad1 * (0.55 + 0.70 * value_noise(pp + float2( 0.8,  0.8)));
    float wur = ad2 * (0.55 + 0.70 * value_noise(pp + float2( 0.8, -0.8)));
    float wdl = ad2 * (0.55 + 0.70 * value_noise(pp + float2(-0.8,  0.8)));
    float w_inv = 1.0 / max(wl + wr + wu + wd + wul + wur + wdl + wdr, 0.0001);

    float avg_wet = (wl * l.r + wr * r.r + wu * u.r + wd * d.r
                   + wul * ul.r + wur * ur.r + wdl * dl.r + wdr * dr.r) * w_inv;
    float avg_water = (wl * l.g + wr * r.g + wu * u.g + wd * d.g
                     + wul * ul.g + wur * ur.g + wdl * dl.g + wdr * dr.g) * w_inv;

    // Ink-weighted neighbor tint for color-preserving diffusion (Huizhou black vs Cinnabar red)
    float nbr_tint_num = wl * l.r * l.a + wr * r.r * r.a + wu * u.r * u.a + wd * d.r * d.a
                       + wul * ul.r * ul.a + wur * ur.r * ur.a + wdl * dl.r * dl.a + wdr * dr.r * dr.a;
    float nbr_tint_den = wl * l.r + wr * r.r + wu * u.r + wd * d.r
                       + wul * ul.r + wur * ur.r + wdl * dl.r + wdr * dr.r;
    float nbr_tint = (nbr_tint_den > 0.0002) ? saturate(nbr_tint_num / nbr_tint_den) : c.a;

    float wetness  = clamp(mode_params.y, 0.05, 2.0);
    float dry_rate = clamp(mode_params.z, 0.05, 2.5);
    float inj_tint = saturate(mode_params.w);

    // 1. Capillary wet-ink diffusion (wicks organically along Xuan fibers, faster into pre-wetted paper!)
    float wet_mobility = smoothstep(0.002, 0.042, max(c.r, avg_wet)) * (0.56 + 0.96 * perm);
    float wet_on_wet = 1.0 + 0.38 * saturate(c.g);
    float d_ink = clamp(0.46 * wetness * wet_mobility * wet_on_wet * dt_n, 0.0, 0.64);
    float wet_diff = lerp(c.r, avg_wet, d_ink);

    // 2. Water halo diffuses ~1.65x faster ahead of pigment -> authentic pale wet outer ring!
    float water_mob = 0.72 + 0.68 * perm;
    float d_water = clamp(0.68 * wetness * water_mob * dt_n, 0.0, 0.78);
    float water_next = lerp(c.g, avg_water, d_water);
    // Active wet ink continuously bleeds clear water into the paper halo
    water_next = max(water_next, wet_diff * 0.98);
    // Gentle evaporation once ink dries, while keeping subtle watermark trace
    float dry_evap = lerp(0.075, 0.012, smoothstep(0.02, 0.25, wet_diff)) * dry_rate * dt;
    water_next = max(water_next - dry_evap, 0.0);

    // Update local tint from incoming diffused wet ink
    float total_prev = c.r + c.b;
    float incoming_wet = max(wet_diff - c.r, 0.0);
    float tint_next = (total_prev + incoming_wet > 0.0002)
        ? saturate((total_prev * c.a + incoming_wet * nbr_tint) / (total_prev + incoming_wet))
        : c.a;

    // 3. Pigment drying & coffee-ring edge deposition (wet_ink -> permanent dry_pigment)
    float wet_rim = saturate((water_next - wet_diff * 0.50) * 2.1) * smoothstep(0.012, 0.22, wet_diff);
    float k_dry = (0.24 * dry_rate) * (1.0 + 1.65 * wet_rim) * dt;
    float deposit = min(wet_diff, wet_diff * k_dry + 0.006 * dry_rate * dt * step(0.004, wet_diff));
    float wet_next = max(wet_diff - deposit, 0.0);
    float dry_next = min(c.b + deposit * (1.16 + 0.24 * wet_rim), 2.2);

    // 4. Single-frame ink droplet injection (impulse_params)
    float add_ink = 0.0;
    if (impulse_params.z > 0.001)
    {
        float2 d_imp = (uv - impulse_params.xy) * float2(aspect, 1.0);
        float r_imp = max(impulse_params.w, 0.012);
        float ang = atan2(d_imp.y, d_imp.x);
        // Organic irregular ink droplet contour distorted by paper fiber pockets
        float n_lobe = 0.80 + 0.24 * sin(ang * 3.0 + perm * 5.0) * 0.5
                     + 0.26 * value_noise(uv * float2(aspect * 24.0, 24.0) + impulse_params.xy * 11.0);
        float r_eff = r_imp * n_lobe;
        float q = dot(d_imp, d_imp) / max(r_eff * r_eff, 0.00005);
        if (q < 12.0)
        {
            float ink_blob = exp(-q * 1.35) * impulse_params.z;
            float water_blob = exp(-q * 0.58) * impulse_params.z * 0.92;
            wet_next += ink_blob * 0.95;
            dry_next += ink_blob * 0.24;
            water_next = max(water_next, water_blob);
            add_ink += ink_blob * 1.19;
        }
    }

    // 5. Interactive calligraphy brush stroke along pointer path (fog_params.x = ink load)
    if (pointer_params.z > 0.5 && fog_params.x > 0.001)
    {
        float2 d_ptr = (uv - pointer_params.xy) * float2(aspect, 1.0);
        float dist_p = length(d_ptr);
        if (dist_p < 0.13)
        {
            float speed = saturate(pointer_params.w * 0.65);
            // Slower stroke = fuller wetter ink pool; faster stroke = leaner calligraphic dry-brush (feibai)
            float brush_r = lerp(0.036, 0.020, speed) * (0.84 + 0.34 * perm);
            float q_b = (dist_p * dist_p) / max(brush_r * brush_r, 0.00004);
            float spot = exp(-q_b * 1.65);
            float feibai = lerp(1.0, smoothstep(0.24, 0.68, perm), speed * 0.42);
            float ink_load = spot * fog_params.x * feibai * dt * 34.0;
            float water_load = exp(-q_b * 0.58) * fog_params.x * 0.92;
            wet_next += ink_load * 0.86;
            dry_next += ink_load * 0.38;
            water_next = max(water_next, water_load * smoothstep(0.01, 0.16, spot));
            add_ink += ink_load * 1.24;
        }
    }

    if (add_ink > 0.0001)
    {
        float pre_tot = max(wet_next + dry_next - add_ink, 0.0);
        tint_next = saturate((pre_tot * tint_next + add_ink * inj_tint) / max(pre_tot + add_ink, 0.0001));
    }

    return float4(
        clamp(wet_next, 0.0, 2.2),
        clamp(water_next, 0.0, 1.6),
        clamp(dry_next, 0.0, 2.2),
        saturate(tint_next)
    );
}

float4 ps_fluid_step(VSOut input) : SV_TARGET
{
    if (sim_params.z > 0.5)
    {
        return float4(0.0, 0.0, 0.0, 0.0);
    }

    float2 uv = input.uv;
    float dt = clamp(sim_params.x, 0.0005, 0.022);
    float dt_n = clamp(dt * 60.0, 0.12, 1.0);
    float aspect = max(sim_params.y, 0.25);

    if (mode_params.x >= 0.5)
    {
        return step_ink_capillary(uv, dt, dt_n, aspect);
    }

    float4 c  = sample_clamped(uv);
    float4 l  = sample_clamped(uv + float2(-INV_GRID,  0.0));
    float4 r  = sample_clamped(uv + float2( INV_GRID,  0.0));
    float4 u  = sample_clamped(uv + float2( 0.0, -INV_GRID));
    float4 d  = sample_clamped(uv + float2( 0.0,  INV_GRID));
    float4 ul = sample_clamped(uv + float2(-INV_GRID, -INV_GRID));
    float4 ur = sample_clamped(uv + float2( INV_GRID, -INV_GRID));
    float4 dl = sample_clamped(uv + float2(-INV_GRID,  INV_GRID));
    float4 dr = sample_clamped(uv + float2( INV_GRID,  INV_GRID));

    // 1. 2D Damped Wave Equation: d^2 h / dt^2 = c^2 * laplacian(h) - gamma * dh/dt
    // 9-point isotropic Mehrstellen Laplacian (rotationally symmetric circular wavefronts, CFL limit c^2 <= 0.75)
    float lap_h = (4.0 * (l.r + r.r + u.r + d.r) + (ul.r + ur.r + dl.r + dr.r) - 20.0 * c.r) * (1.0 / 6.0);
    float c2 = clamp(fog_params.z, 0.10, 0.62);
    float gamma = clamp(fog_params.y, 0.20, 4.0);
    float damp = exp(-gamma * dt);

    float v_next = (c.g + lap_h * c2 * dt_n) * damp;
    float h_next = (c.r + v_next * dt_n) * exp(-0.18 * dt);

    // Subtle interior wall bounce margin at extreme 1-texel border to keep energy crisp without DC drift
    float edge_dist = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    float edge_calm = lerp(0.985, 1.0, smoothstep(0.0, 2.0 * INV_GRID, edge_dist));
    h_next *= edge_calm;

    // 2. Click / Snap Gaussian Crater Impulse Injection (triggers outward wave + boundary reflection!)
    if (abs(impulse_params.z) > 0.001)
    {
        float2 d_imp = (uv - impulse_params.xy) * float2(aspect, 1.0);
        float r_imp = max(impulse_params.w, 0.018);
        float q = dot(d_imp, d_imp) / (r_imp * r_imp);
        if (q < 9.0)
        {
            // Mexican-hat-like crater (depressed center + subtle raised rim) -> crisp, zero-DC circular wave
            float g_core = exp(-q * 1.45);
            float g_ring = exp(-pow(sqrt(q) - 1.15, 2.0) * 2.2) * 0.28;
            float imp = (g_ring - g_core) * impulse_params.z;
            h_next += imp * 0.62;
            v_next += imp * 0.48;
        }
    }

    // 3. Condensation Fog Diffusion + Edge-First Thermal Evaporation (~3.5s from center, faster at rim)
    float fog_lap = 0.25 * (l.b + r.b + u.b + d.b) - c.b;
    float fog = c.b + fog_lap * (0.14 * dt_n);

    float n_evap = value_noise(uv * float2(aspect * 18.0, 18.0) + float2(sim_params.w * 0.12, -sim_params.w * 0.09));
    float edge_boost = lerp(2.15, 0.66, saturate(fog * 1.18));
    float evap_base = max(fog_params.w, 0.08);
    fog = max(fog - dt * evap_base * edge_boost * (0.86 + 0.28 * n_evap), 0.0);

    // 4. Interactive Pointer Condensation Fog Deposit + Subtle Capillary Wake
    float fog_age = max(c.a - dt * 0.30, 0.0);
    if (pointer_params.z > 0.5)
    {
        float2 d_ptr = (uv - pointer_params.xy) * float2(aspect, 1.0);
        float dist_p = length(d_ptr);

        // Condensation breath/touch mist along pointer path
        if (fog_params.x > 0.001 && dist_p < 0.13)
        {
            float n_brush = value_noise(uv * float2(aspect * 26.0, 26.0) + float2(3.7, 9.1));
            float brush_r = 0.056 * (0.85 + 0.30 * n_brush);
            float spot = exp(-pow(dist_p / brush_r, 2.0) * 2.15);
            float speed_gain = 0.42 + 0.58 * saturate(pointer_params.w * 1.25);
            float add_fog = spot * fog_params.x * speed_gain * dt * 6.5;
            fog = saturate(fog + add_fog);
            fog_age = max(fog_age, spot);
        }

        // Gentle moving capillary wake into the 2D wave field
        if (pointer_params.w > 0.06 && dist_p < 0.08)
        {
            float wake = exp(-pow(dist_p / 0.028, 2.0) * 2.0);
            float wake_amp = min(pointer_params.w, 1.4) * 0.14 * dt_n;
            v_next -= wake * wake_amp;
        }
    }

    h_next = clamp(h_next, -1.6, 1.6);
    v_next = clamp(v_next, -4.0, 4.0);
    fog = saturate(fog);
    return float4(h_next, v_next, fog, saturate(fog_age));
}
