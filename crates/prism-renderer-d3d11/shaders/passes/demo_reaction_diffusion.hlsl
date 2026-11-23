// Demo Ping-Pong PS Pass (ps_4_0): Gray-Scott Reaction-Diffusion (Turing Coral Pattern PDE)
// Channels: r = chemical U (substrate), g = chemical V (activator), b = smoothed edge ridge, a = 1.0
// u0: x = feed F (default 0.037), y = kill k (default 0.060), z = Du (default 0.92), w = Dv (default 0.46)
#include "../offscreen_prelude.hlsli"

float rd_hash21(float2 p)
{
    float3 p3 = frac(float3(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.x + p3.y) * p3.z);
}

int2 rd_wrap(int2 coord, int2 sz)
{
    return (coord + sz) % sz;
}

float4 ps_offscreen_pass(PSPassInput inp) : SV_TARGET
{
    int2 sz = max(int2(inp.size + 0.5), int2(2, 2));
    int2 px = clamp(int2(floor(inp.uv * inp.size)), int2(0, 0), sz - 1);

    if (inp.reset)
    {
        // Seed an organic constellation of Turing nuclei so patterns bloom across the whole card rapidly
        float2 c = inp.uv - 0.5;
        float r = length(c);
        float ang = atan2(c.y, c.x);

        float v_seed = 0.0;
        // Central coral ring with angular lobes
        float ring_r = 0.115 + 0.024 * sin(ang * 5.0 + 0.4) + 0.014 * cos(ang * 3.0);
        v_seed = max(v_seed, smoothstep(0.032, 0.008, abs(r - ring_r)));
        // Center nucleus
        v_seed = max(v_seed, smoothstep(0.038, 0.012, r));

        // Outer constellation of 14 asymmetric nuclei covering all quadrants
        static const float2 SEEDS[14] = {
            float2(0.18, 0.22), float2(0.36, 0.19), float2(0.64, 0.20), float2(0.81, 0.25),
            float2(0.17, 0.50), float2(0.31, 0.42), float2(0.69, 0.44), float2(0.83, 0.53),
            float2(0.20, 0.77), float2(0.38, 0.80), float2(0.62, 0.79), float2(0.80, 0.75),
            float2(0.48, 0.28), float2(0.52, 0.72)
        };
        [unroll]
        for (int i = 0; i < 14; ++i)
        {
            float2 d = inp.uv - SEEDS[i];
            float a_i = atan2(d.y, d.x);
            // Elliptical & slightly perturbed seed shapes break radial symmetry immediately
            float rad = 0.030 + 0.011 * sin(a_i * 3.0 + (float)i * 1.7) + 0.006 * cos(a_i * 2.0);
            v_seed = max(v_seed, smoothstep(rad, rad * 0.25, length(d)));
        }

        float n = rd_hash21(float2(px) + 17.3);
        float v = saturate(v_seed * (0.26 + 0.30 * n));
        float u = saturate(1.0 - v * 1.45);
        return float4(u, v, v, 1.0);
    }

    float F  = (u0.x > 0.0001) ? u0.x : 0.037;
    float k  = (u0.y > 0.0001) ? u0.y : 0.060;
    float Du = (u0.z > 0.0001) ? u0.z : 0.92;
    float Dv = (u0.w > 0.0001) ? u0.w : 0.46;

    // 9-point isotropic Laplacian via exact texel Load (zero bilinear smearing)
    float4 s_c  = g_prev_state.Load(int3(px, 0));
    float2 s_l  = g_prev_state.Load(int3(rd_wrap(px + int2(-1,  0), sz), 0)).rg;
    float2 s_r  = g_prev_state.Load(int3(rd_wrap(px + int2( 1,  0), sz), 0)).rg;
    float2 s_u  = g_prev_state.Load(int3(rd_wrap(px + int2( 0, -1), sz), 0)).rg;
    float2 s_d  = g_prev_state.Load(int3(rd_wrap(px + int2( 0,  1), sz), 0)).rg;
    float2 s_tl = g_prev_state.Load(int3(rd_wrap(px + int2(-1, -1), sz), 0)).rg;
    float2 s_tr = g_prev_state.Load(int3(rd_wrap(px + int2( 1, -1), sz), 0)).rg;
    float2 s_bl = g_prev_state.Load(int3(rd_wrap(px + int2(-1,  1), sz), 0)).rg;
    float2 s_br = g_prev_state.Load(int3(rd_wrap(px + int2( 1,  1), sz), 0)).rg;

    float2 lap = (s_l + s_r + s_u + s_d) * 0.20
               + (s_tl + s_tr + s_bl + s_br) * 0.05
               - s_c.rg;

    float u = s_c.r;
    float v = s_c.g;
    float uvv = u * v * v;

    // Subtle spatial F modulation across the field gives organic coral-to-mitosis variety
    float local_f = F + 0.0035 * sin(inp.uv.x * 3.14159) * cos(inp.uv.y * 3.14159);
    float dt_step = 0.95;

    float u_next = saturate(u + (Du * lap.x - uvv + local_f * (1.0 - u)) * dt_step);
    float v_next = saturate(v + (Dv * lap.y + uvv - (local_f + k) * v) * dt_step);

    // Optional interactive cursor chemical brush
    if (prism_pass_cursor_active())
    {
        float cd = length(inp.uv - prism_pass_cursor_uv());
        float brush = smoothstep(0.045, 0.008, cd);
        v_next = max(v_next, brush * 0.42);
        u_next = min(u_next, 1.0 - brush * 0.45);
    }

    // Store ridge gradient hint in B for downstream display shading
    float ridge = saturate(length(float2(s_r.y - s_l.y, s_d.y - s_u.y)) * 3.2);
    return float4(u_next, v_next, ridge, 1.0);
}
