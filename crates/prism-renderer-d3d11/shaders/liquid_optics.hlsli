// Prism-Desk Spectral Cauchy Dispersion, Multi-Bounce TIR, Airy Thin-Film & Metaball SDF (liquid_optics.hlsli)
// 1. 7 波段确定性可见光谱柯西色散（420 / 460 / 500 / 540 / 580 / 620 / 665 nm，归一化 CIE RGB 权重，零噪点）
// 2. 4 弹射内腔全内反射（Multi-Bounce TIR）+ 真实光程累计算法
// 3. Airy 纳米薄膜相位干涉镀膜（eval_thin_film_interference，260..540nm 光学镀膜/珍珠母贝微幻彩）
// 4. C2 连续多项式 Smooth-Min 隐式双水滴液桥与 Rayleigh-Plateau 微珠 SDF
// 5. GPU 2D 阻尼波动方程梯度与交互式冷凝水雾散射采样

#ifndef PRISM_LIQUID_OPTICS_HLSLI
#define PRISM_LIQUID_OPTICS_HLSLI

static const float PI_OPT = 3.14159265;
static const float FLUID_TEXEL = 1.0 / 128.0;

float dpi_scale_rel()
{
    return max((cursor_params.w > 0.1) ? (cursor_params.w / 1.5) : 1.0, 1.0);
}

// 7 deterministic visible wavelengths (nm): Violet -> Blue -> Cyan -> Green -> Yellow -> Orange -> Deep Red
static const float SPEC_LAMBDA_NM[7] = {
    420.0, 460.0, 500.0, 540.0, 580.0, 620.0, 665.0
};

// Precomputed (1 / lambda_um^2) - (1 / 0.540^2) for physical Cauchy dispersion n(lambda) = n0 + B * delta_inv_l2
static const float SPEC_CAUCHY_DELTA[7] = {
     2.2395,  // 420 nm (highest index -> strongest inward bend)
     1.2965,  // 460 nm
     0.5706,  // 500 nm
     0.0000,  // 540 nm (green anchor)
    -0.4568,  // 580 nm
    -0.8279,  // 620 nm
    -1.1682   // 665 nm (lowest index -> weakest bend)
};

// Normalized CIE 1931 -> Linear sRGB spectral basis weights (sum strictly equals float3(1.0, 1.0, 1.0))
static const float3 SPEC_RGB_WEIGHT[7] = {
    float3(0.16, 0.00, 0.34), // 420 nm Violet
    float3(0.02, 0.08, 0.48), // 460 nm Blue
    float3(0.00, 0.28, 0.18), // 500 nm Cyan
    float3(0.07, 0.44, 0.00), // 540 nm Green
    float3(0.28, 0.18, 0.00), // 580 nm Yellow
    float3(0.32, 0.02, 0.00), // 620 nm Orange-Red
    float3(0.15, 0.00, 0.00)  // 665 nm Deep Red
};

// Exact Airy Thin-Film Phase Interference Spectrum:
// Delta = 2 * n_film * d_nm * cos(theta_t), with pi phase shift at air->film reflection.
// Produces restrained Leica optical AR-coating / mother-of-pearl / soap-film iridescent sheen.
float3 eval_thin_film_interference(float cos_theta_i, float film_thickness_nm)
{
    float n_film = 1.38;
    float sin2_i = max(1.0 - cos_theta_i * cos_theta_i, 0.0);
    float cos_t = sqrt(max(1.0 - sin2_i / (n_film * n_film), 0.04));
    float opd_nm = 2.0 * n_film * clamp(film_thickness_nm, 220.0, 620.0) * cos_t;

    float3 rgb = float3(0.0, 0.0, 0.0);
    [unroll]
    for (int k = 0; k < 7; ++k)
    {
        float phase = (2.0 * PI_OPT * opd_nm) / SPEC_LAMBDA_NM[k] + PI_OPT;
        // Restrained two-beam Airy reflectance modulation (0.18..1.00) so highlights stay luminous & refined
        float refl_k = 0.58 + 0.42 * cos(phase);
        rgb += SPEC_RGB_WEIGHT[k] * refl_k;
    }
    return saturate(rgb);
}

// Multi-bounce internal ray trace (up to 4 bounces between front meniscus & back interface):
// Accumulates true physical internal optical path length L (px) for Beer-Lambert cyan-green edge absorption.
struct SpectralTraceHit
{
    float2 hit_uv;       // Underlying scene UV when exiting back interface
    float3 exit_dir;     // Upward exit direction (or internal reflection dir) for studio dome sampling
    float  path_len_px;  // Cumulative internal optical path length L inside glass (px)
    float  tir_weight;   // 0 = direct transmission, 1 = reflected/TIR trapped toward studio env
};

SpectralTraceHit trace_multibounce_spectral_ray(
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
    SpectralTraceHit res;
    res.hit_uv = screen_uv;
    res.exit_dir = reflect(I, N_front);
    res.path_len_px = z_front;
    res.tir_weight = 0.0;

    // Interface 0: Air (1.0) -> Glass (ior)
    float3 dir = refract(I, N_front, 1.0 / max(ior, 1.0001));
    if (dot(dir, dir) < 0.0001)
    {
        res.tir_weight = 1.0;
        return res;
    }
    dir = normalize(dir);

    float2 pos_off = float2(0.0, 0.0);
    float  total_L = 0.0;
    bool   escaped = false;
    int    bounces = 0;

    // Up to 4 internal bounces between curved back & front cavity walls
    [unroll]
    for (int step = 0; step < 4; ++step)
    {
        if (escaped)
            break;

        bool heading_back = (dir.z <= 0.0);
        float dz = max(abs(dir.z), 0.17);
        float seg_len = z_front / dz;
        // Clamp extreme grazing cavity run length smoothly for numerical cleanliness
        seg_len = min(seg_len, z_front * 2.85);
        pos_off += dir.xy * seg_len;
        total_L += seg_len;

        // Inward normal of whichever wall the ray just hit
        float3 N_wall = heading_back ? N_back_in : -N_front;
        float cos_i = saturate(dot(-dir, N_wall));
        float sin2_t = ior * ior * max(1.0 - cos_i * cos_i, 0.0);

        if (sin2_t < 0.992)
        {
            float3 T_exit = refract(dir, N_wall, ior);
            if (dot(T_exit, T_exit) > 0.0001)
            {
                T_exit = normalize(T_exit);
                if (heading_back)
                {
                    float t_air = z_air / max(-T_exit.z, 0.24);
                    pos_off += T_exit.xy * t_air;
                    // Smooth critical-angle edge transition for zero aliasing on the TIR crystal ring
                    float near_crit = smoothstep(0.84, 0.992, sin2_t);
                    res.tir_weight = saturate(near_crit * 0.78 + float(bounces) * 0.24);
                    res.exit_dir = reflect(dir, N_wall);
                }
                else
                {
                    // Ray bounced off back wall via TIR and exited upward through the front crown!
                    res.tir_weight = saturate(0.76 + 0.12 * float(bounces));
                    res.exit_dir = T_exit;
                }
                escaped = true;
            }
        }

        if (!escaped)
        {
            // Total Internal Reflection! Reflect cleanly inside the optical cavity
            dir = normalize(reflect(dir, N_wall));
            bounces += 1;
        }
    }

    if (!escaped)
    {
        // Still trapped after 4 internal TIR bounces -> rich crystalline internal reflection
        res.tir_weight = 1.0;
        res.exit_dir = dir;
        pos_off += dir.xy * (z_air * 0.35);
    }

    float max_off = 46.0 * dpi_scale_rel();
    float off_len = length(pos_off);
    if (off_len > max_off)
        pos_off *= (max_off / off_len);

    res.hit_uv = saturate(screen_uv + pos_off * inv_vp);
    res.path_len_px = max(total_L, z_front * 0.5);
    return res;
}

// ============================================================================
// C2-Continuous Polynomial Smooth-Min Metaball SDF (Liquid Bridge + Snap Beads)
// ============================================================================

float sd_capsule_orb(float2 rel, float rx, float ry)
{
    float ax = max(rx - ry, 0.0);
    float ay = max(ry - rx, 0.0);
    float2 q = max(abs(rel) - float2(ax, ay), float2(0.0, 0.0));
    return length(q) - min(rx, ry);
}

float smin_cubic(float a, float b, float k)
{
    if (k <= 0.001)
        return min(a, b);
    float h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * h * k * (1.0 / 6.0);
}

float eval_metaball_sdf(float2 p, out float out_local_r, out float out_bridge_w)
{
    int count = (int)clamp(metaball_meta.x + 0.5, 0.0, 6.0);
    float k_main = max(metaball_meta.y, 1.0);
    float d = 1e5;
    float d0 = 1e5;
    float d1 = 1e5;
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
            else if (i == 1)
            {
                d = smin_cubic(d, di, k_main);
                d1 = di;
            }
            else
            {
                // Satellite Rayleigh-Plateau micro-beads use crisp surface-tension blend radius
                // so all 3 pearls separate cleanly along the snapped filament axis
                float k_bead = min(k_main * 0.16, ri * 0.58);
                d = smin_cubic(d, di, k_bead);
            }

            float wi = exp(-max(di, 0.0) / max(ri * 0.85, 8.0));
            r_acc += ri * wi;
            w_sum += wi;
        }
    }

    float ds = dpi_scale_rel();
    out_local_r = clamp(r_acc / w_sum, 8.0 * ds, 72.0 * ds);
    // Detect pixels residing inside the neck / liquid bridge between droplet 0 and droplet 1
    out_bridge_w = (count >= 2)
        ? saturate(1.0 - abs(d0 - d1) / max(k_main * 0.85, 6.0)) * saturate(1.0 - max(min(d0, d1), 0.0) / max(k_main, 8.0))
        : 0.0;
    return d;
}

float2 eval_metaball_normal(float2 p)
{
    float r_tmp, b_tmp;
    float dx = eval_metaball_sdf(p + float2(0.75, 0.0), r_tmp, b_tmp)
             - eval_metaball_sdf(p - float2(0.75, 0.0), r_tmp, b_tmp);
    float dy = eval_metaball_sdf(p + float2(0.0, 0.75), r_tmp, b_tmp)
             - eval_metaball_sdf(p - float2(0.0, 0.75), r_tmp, b_tmp);
    float2 g = float2(dx, dy);
    float gl = length(g);
    return (gl > 0.0001) ? (g / gl) : float2(0.0, 0.0);
}

// ============================================================================
// GPU 2D Damped Wave PDE Slope + Condensation Fog Micro-Droplet Scattering (t2)
// ============================================================================

struct FluidFieldSample
{
    float2 wave_slope;
    float  wave_h;
    float  fog_density;
    float2 fog_micro_slope;
};

float2 hash_micro_droplet_grad(float2 p)
{
    float2 cell = floor(p);
    float2 f = frac(p) - 0.5;
    float h1 = frac(sin(dot(cell, float2(127.1, 311.7))) * 43758.5453);
    float h2 = frac(sin(dot(cell, float2(269.5, 183.3))) * 43758.5453);
    float2 off = (float2(h1, h2) - 0.5) * 0.42;
    float2 d = f - off;
    float r2 = dot(d, d);
    float dome = exp(-r2 * 14.0);
    return d * (dome * 4.5);
}

FluidFieldSample sample_fluid_field_at(float2 raw_uv, float2 px_pos, bool field_active)
{
    FluidFieldSample s;
    s.wave_slope = float2(0.0, 0.0);
    s.wave_h = 0.0;
    s.fog_density = 0.0;
    s.fog_micro_slope = float2(0.0, 0.0);
    if (!field_active)
        return s;

    float4 fc = g_fluid_field.SampleLevel(g_linear_sampler, raw_uv, 0.0);
    float  hl = g_fluid_field.SampleLevel(g_linear_sampler, saturate(raw_uv + float2(-FLUID_TEXEL, 0.0)), 0.0).r;
    float  hr = g_fluid_field.SampleLevel(g_linear_sampler, saturate(raw_uv + float2( FLUID_TEXEL, 0.0)), 0.0).r;
    float  hu = g_fluid_field.SampleLevel(g_linear_sampler, saturate(raw_uv + float2(0.0, -FLUID_TEXEL)), 0.0).r;
    float  hd = g_fluid_field.SampleLevel(g_linear_sampler, saturate(raw_uv + float2(0.0,  FLUID_TEXEL)), 0.0).r;

    s.wave_h = fc.r;
    s.wave_slope = float2(hr - hl, hd - hu) * 2.15;
    s.fog_density = saturate(fc.b);
    if (s.fog_density > 0.004)
    {
        float2 p_ref = px_pos / dpi_scale_rel();
        float2 g_fine = hash_micro_droplet_grad(p_ref * 0.42);
        float2 g_mid  = hash_micro_droplet_grad(p_ref * 0.22 + float2(11.3, 7.1));
        s.fog_micro_slope = (g_fine * 0.55 + g_mid * 0.45) * (s.fog_density * 0.42);
    }
    return s;
}

#endif // PRISM_LIQUID_OPTICS_HLSLI
