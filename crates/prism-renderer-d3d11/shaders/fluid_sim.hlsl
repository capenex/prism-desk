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
