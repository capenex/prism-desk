// Prism-Desk Pure-GPU 15,000 Solar Wind Particle System (cs_5_0 + vs_5_0 + ps_5_0)
// 1. cs_solar_wind: Curl-noise geomagnetic field flow + automatic Glass Card SDF bow-shock deflection + edge ionization sparks
// 2. vs_solar_wind: Velocity-aligned elongated stardust & razor-sharp ionization spark quads (DrawInstanced(4, 15000, 0, 0))
// 3. ps_solar_wind: Premultiplied luminous glow + ACES-safe highlight core + rounded window clip + sRGB encode

cbuffer SceneGlobals : register(b0)
{
    float2 viewport_size;
    float  window_corner_radius;
    float  enable_srgb_manual_encode;
    float4 punch_hole_ltrb;
    float4 punch_hole_params;
    float4 cursor_params;
    float4 click_pulse_params;
    float4 click_pulse_color;
    float4 optical_params;
    float4 fluid_params;
    float4 aurora_fx_params; // x = kp_index, y = aurora_hdr, z = mood, w = aurora_mesh
};

cbuffer SolarWindCb : register(b1)
{
    float4 sim_params;     // x = width, y = height, z = dt, w = time
    float4 wind_params;    // x = solar_wind_strength, y = kp_index, z = mood (0/1/2), w = dpi_scale
    float4 cursor_info;    // x = cursor_x_px, y = cursor_y_px, z = active, w = card_count (0..16)
    float4 card_boxes[16]; // xy = center_px, zw = half_size_px
    float4 card_radii[16]; // (tl, tr, br, bl) in physical px
    float4 audio_params;   // x = audio_pulse (0..2.0), yzw = reserved
};

struct SolarParticle
{
    float2 pos;
    float2 vel;
    float  life;
    float  seed;
    float  spark;
    float  vis;
};

static const uint PARTICLE_COUNT = 15000u;

float sw_hash11(float p)
{
    p = frac(p * 0.1031);
    p *= p + 33.33;
    p *= p + p;
    return frac(p);
}

float2 sw_hash21(float p)
{
    float3 p3 = frac(float3(p, p, p) * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.xx + p3.yz) * p3.zy);
}

float sw_vnoise(float2 p)
{
    float2 i = floor(p);
    float2 f = frac(p);
    float2 u = f * f * (3.0 - 2.0 * f);
    float a = sw_hash11(dot(i, float2(127.1, 311.7)));
    float b = sw_hash11(dot(i + float2(1.0, 0.0), float2(127.1, 311.7)));
    float c = sw_hash11(dot(i + float2(0.0, 1.0), float2(127.1, 311.7)));
    float d = sw_hash11(dot(i + float2(1.0, 1.0), float2(127.1, 311.7)));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

// Smooth divergence-free 2D curl potential for geomagnetic stream lines
float sw_potential(float2 uv, float t, float kp)
{
    float freq = lerp(2.6, 4.4, kp);
    float n1 = sw_vnoise(uv * freq + float2(t * 0.24, -t * 0.17));
    float n2 = sw_vnoise(uv * (freq * 2.15) + float2(-t * 0.36 + n1 * 1.4, t * 0.28));
    float wave = sin(uv.x * 5.2 + uv.y * 2.4 - t * 0.65) * 0.28;
    return n1 * 0.62 + n2 * 0.38 + wave;
}

float2 sw_curl_velocity(float2 pos, float2 dims, float t, float kp)
{
    float2 uv = pos / max(dims, float2(1.0, 1.0));
    float eps = 0.012;
    float p_y1 = sw_potential(uv + float2(0.0, eps), t, kp);
    float p_y0 = sw_potential(uv - float2(0.0, eps), t, kp);
    float p_x1 = sw_potential(uv + float2(eps, 0.0), t, kp);
    float p_x0 = sw_potential(uv - float2(eps, 0.0), t, kp);
    float2 curl = float2(p_y1 - p_y0, -(p_x1 - p_x0)) / (2.0 * eps);
    // Sweeping geomagnetic wind drift along upper-left -> lower-right diagonal
    float2 drift = float2(0.95 + 0.35 * sin(uv.y * 4.0 + t * 0.5), -0.26 + 0.32 * cos(uv.x * 3.5 - t * 0.4));
    return curl * lerp(0.55, 1.35, kp) + drift;
}

float sd_rounded_box(float2 p, float2 half_b, float4 r)
{
    float2 rx = (p.x > 0.0) ? float2(r.y, r.z) : float2(r.x, r.w);
    float rad = (p.y > 0.0) ? rx.y : rx.x;
    rad = min(rad, min(half_b.x, half_b.y));
    float2 q = abs(p) - half_b + rad;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - rad;
}

float2 sd_rounded_box_grad(float2 rel, float2 half_b, float4 r)
{
    float e = 1.0;
    float dx = sd_rounded_box(rel + float2(e, 0.0), half_b, r) - sd_rounded_box(rel - float2(e, 0.0), half_b, r);
    float dy = sd_rounded_box(rel + float2(0.0, e), half_b, r) - sd_rounded_box(rel - float2(0.0, e), half_b, r);
    float2 g = float2(dx, dy);
    float l = length(g);
    return (l > 0.0001) ? (g / l) : float2(0.0, -1.0);
}

RWStructuredBuffer<SolarParticle> g_particles_rw : register(u0);

[numthreads(64, 1, 1)]
void cs_solar_wind(uint3 tid : SV_DispatchThreadID)
{
    uint idx = tid.x;
    if (idx >= PARTICLE_COUNT)
        return;

    SolarParticle p = g_particles_rw[idx];
    float2 dims = max(sim_params.xy, float2(64.0, 64.0));
    float dt = clamp(sim_params.z, 0.0, 0.05);
    float t = sim_params.w;
    float kp = clamp(wind_params.y, 0.0, 1.0);
    float ds = max(wind_params.w, 1.0);
    int card_count = (int)clamp(round(cursor_info.w), 0.0, 16.0);

    // Respawn if uninitialized, expired, or out of padded viewport bounds
    bool out_of_bounds = (p.pos.x < -36.0 * ds || p.pos.x > dims.x + 36.0 * ds ||
                          p.pos.y < -36.0 * ds || p.pos.y > dims.y + 36.0 * ds);
    if (p.life >= 1.0 || p.life < 0.0 || out_of_bounds)
    {
        float2 rnd = sw_hash21((float)idx * 0.731 + t * 13.37 + p.seed * 19.1);
        // 30% spawn near left/top windward edges for continuous inflow, 70% anywhere across sky
        if (rnd.x < 0.30)
        {
            p.pos = float2(-8.0 * ds + rnd.x * 80.0 * ds, rnd.y * dims.y);
        }
        else
        {
            p.pos = rnd * dims;
        }
        float2 init_flow = sw_curl_velocity(p.pos, dims, t, kp);
        p.vel = init_flow * (lerp(36.0, 128.0, kp) * ds);
        p.life = frac(p.life) * 0.15;
        p.spark = 0.0;
        p.vis = 1.0;
    }

    // 1. Curl-noise geomagnetic field steering (bass beat impulse transiently accelerates solar wind!)
    float audio_p = clamp(audio_params.x, 0.0, 2.0);
    float speed_scale = lerp(42.0, 165.0, kp) * (1.0 + audio_p * 0.42) * lerp(0.55, 1.45, p.seed) * ds;
    float2 target_vel = sw_curl_velocity(p.pos, dims, t, kp) * speed_scale;

    // 2. Cursor magnetic swirl & excitation
    if (cursor_info.z > 0.5)
    {
        float2 d_cur = p.pos - cursor_info.xy;
        float r_cur = length(d_cur);
        float swirl_rad = 155.0 * ds;
        if (r_cur < swirl_rad && r_cur > 0.5)
        {
            float fall = 1.0 - (r_cur / swirl_rad);
            float env = fall * fall;
            float2 rad_n = d_cur / r_cur;
            float2 tan_n = float2(-rad_n.y, rad_n.x);
            target_vel += (tan_n * 240.0 + rad_n * 60.0) * env * ds * (0.65 + 0.65 * kp);
            p.spark = min(p.spark + dt * env * (3.5 + 5.0 * kp), 1.85);
        }
    }

    // Smooth inertial blend toward magnetic flow
    p.vel = lerp(p.vel, target_vel, saturate(dt * (3.6 + 2.4 * kp)));

    // 3. Automatic Glass Card SDF bow-shock deflection & edge ionization sparks
    float min_sd = 1e6;
    float2 best_n = float2(0.0, -1.0);
    [loop]
    for (int i = 0; i < card_count; ++i)
    {
        float2 rel = p.pos - card_boxes[i].xy;
        float sd = sd_rounded_box(rel, card_boxes[i].zw, card_radii[i]);
        if (sd < min_sd)
        {
            min_sd = sd;
            if (sd < 32.0 * ds)
            {
                best_n = sd_rounded_box_grad(rel, card_boxes[i].zw, card_radii[i]);
            }
        }
    }

    float deflect_r = 24.0 * ds;
    float spark_r = 8.5 * ds;
    float vis = 1.0;

    if (card_count > 0 && min_sd < deflect_r)
    {
        float2 tan_cw = float2(-best_n.y, best_n.x);
        float tan_sign = (dot(p.vel, tan_cw) >= 0.0) ? 1.0 : -1.0;
        float2 tangent = tan_cw * tan_sign;

        // Smooth tangential bow-shock deflection around the card contour
        float prox = saturate(1.0 - max(min_sd, 0.0) / deflect_r);
        float spd = max(length(p.vel), lerp(55.0, 155.0, kp) * ds);
        float inward = min(dot(p.vel, best_n), 0.0);
        // Cancel inward component and redirect into fast tangential graze!
        p.vel -= best_n * (inward * (0.85 + 0.55 * prox));
        p.vel = lerp(p.vel, tangent * (spd * (1.15 + 0.45 * kp)), saturate(prox * dt * 16.0));
        // Gentle outward magnetopause cushion
        p.vel += best_n * (prox * prox * (95.0 + 115.0 * kp) * ds * dt * 6.0);

    // Edge ionization spark ignition when grazing card perimeter!
        float edge_band = 1.0 - saturate(abs(min_sd - 2.2 * ds) / spark_r);
        if (edge_band > 0.01)
        {
            float ignite = edge_band * edge_band * (5.2 + 10.5 * kp + audio_p * 9.5);
            p.spark = min(p.spark + dt * ignite, 1.55 + audio_p * 0.45);
        }

        // Keep glass card interiors clean & readable: softly push out and fade interior particles
        if (min_sd < -0.5 * ds)
        {
            p.pos += best_n * (min(-min_sd + 2.0 * ds, 14.0 * ds) * saturate(dt * 26.0));
            vis = saturate(1.0 + (min_sd + 0.5 * ds) / (3.0 * ds));
            if (min_sd < -12.0 * ds)
            {
                p.life = 1.01;
                vis = 0.0;
            }
        }
    }

    // Spark energy decay in open sky (with sympathetic high-energy beat flicker)
    if (audio_p > 0.12 && p.seed > 0.72)
    {
        p.spark = min(p.spark + dt * audio_p * 1.45, 1.35);
    }
    p.spark = max(p.spark - dt * lerp(3.4, 2.4, kp), 0.0);

    // Integrate position & lifetime
    p.pos += p.vel * dt;
    p.life += dt * lerp(0.11, 0.24, p.seed) * lerp(0.75, 1.35, kp);
    p.vis = vis;

    g_particles_rw[idx] = p;
}

StructuredBuffer<SolarParticle> g_particles_ro : register(t0);

struct VSOut
{
    float4 position : SV_POSITION;
    float2 local_uv : TEXCOORD0; // x: -1..1 along velocity (tail..head), y: -1..1 across width
    float2 pixel_pos: TEXCOORD1;
    float4 color_sp : TEXCOORD2; // rgb = linear color, a = intensity
    float  spark    : TEXCOORD3;
};

float3 srgb_to_lin3(float3 c)
{
    c = saturate(c);
    float3 lo = c / 12.92;
    float3 hi = pow(max((c + 0.055) / 1.055, 0.00001), 2.4);
    return (c <= 0.04045) ? lo : hi;
}

float3 lin_to_srgb3(float3 l)
{
    l = saturate(l);
    float3 lo = l * 12.92;
    float3 hi = 1.055 * pow(max(l, 0.00001), 1.0 / 2.4) - 0.055;
    return (l <= 0.0031308) ? lo : hi;
}

VSOut vs_solar_wind(uint vid : SV_VertexID, uint iid : SV_InstanceID)
{
    VSOut o;
    SolarParticle p = g_particles_ro[iid];

    float ds = max(wind_params.w, 1.0);
    float wind_str = clamp(wind_params.x, 0.0, 1.5);
    float kp = clamp(wind_params.y, 0.0, 1.0);
    int mood = (int)round(clamp(wind_params.z, 0.0, 2.0));

    // Smooth fade-in and fade-out over particle lifetime
    float life_env = smoothstep(0.0, 0.14, p.life) * (1.0 - smoothstep(0.76, 1.0, p.life));
    float vis = saturate(p.vis) * life_env * wind_str;

    // Velocity-aligned basis
    float spd = length(p.vel);
    float2 dir = (spd > 0.5) ? (p.vel / spd) : float2(0.95, -0.31);
    float2 perp = float2(-dir.y, dir.x);

    float sp = saturate(p.spark);
    float audio_p = clamp(audio_params.x, 0.0, 2.0);
    // Razor-fine luminous micro-stardust in open sky; crisp jewel-like electric spark needles grazing card rims!
    float half_len = (lerp(1.2, 3.6, p.seed) + min(spd * 0.010, 2.8) + sp * lerp(2.8, 6.2, kp) * (1.0 + audio_p * 0.34)) * ds;
    float half_wid = (lerp(0.42, 0.78, p.seed) + sp * (0.42 + audio_p * 0.14)) * ds;

    // Gently keep top header text ultra-legible while preserving subtle cosmic shimmer
    float header_fade = lerp(0.24, 1.0, smoothstep(16.0 * ds, 86.0 * ds, p.pos.y));
    vis *= header_fade;

    if (vis <= 0.004)
    {
        half_len = 0.0;
        half_wid = 0.0;
    }

    // TriangleStrip quad: 0=(-1,-1), 1=(1,-1), 2=(-1,1), 3=(1,1)
    float2 q = float2((vid & 1u) ? 1.0 : -1.0, (vid & 2u) ? 1.0 : -1.0);
    float2 world_px = p.pos + dir * ((q.x - 0.35) * half_len) + perp * (q.y * half_wid);

    float2 vp = max(viewport_size, float2(1.0, 1.0));
    float2 ndc = float2(
        (world_px.x / vp.x) * 2.0 - 1.0,
        1.0 - (world_px.y / vp.y) * 2.0
    );

    // Mood-synchronized physical aurora particle spectrum
    float3 col_main;
    float3 col_alt;
    float3 col_spark;
    if (mood == 1)
    {
        col_main  = srgb_to_lin3(float3(0.06, 0.96, 0.86)); // Bioluminescent cyan
        col_alt   = srgb_to_lin3(float3(0.20, 0.48, 1.00)); // Abyss cobalt
        col_spark = srgb_to_lin3(float3(0.76, 0.24, 1.00)); // Electric sea-violet spark
    }
    else if (mood == 2)
    {
        col_main  = srgb_to_lin3(float3(1.00, 0.64, 0.14)); // Solar amber gold
        col_alt   = srgb_to_lin3(float3(1.00, 0.28, 0.56)); // Silk rose pink
        col_spark = srgb_to_lin3(float3(1.00, 0.82, 0.42)); // Champagne solar flare spark
    }
    else
    {
        col_main  = srgb_to_lin3(float3(0.05, 0.97, 0.64)); // Emerald O I 557.7nm
        col_alt   = srgb_to_lin3(float3(0.04, 0.82, 1.00)); // Electric glacier cyan
        col_spark = srgb_to_lin3(float3(0.98, 0.14, 0.62)); // Ionized N2+ crimson-magenta spark
    }

    float3 base_col = lerp(col_main, col_alt, frac(p.seed * 3.71));
    // Grazing sparks alternate vividly between pure emerald-cyan and crimson-magenta N2+ ionization!
    float spark_hue = frac(p.seed * 7.13 + kp * 0.45);
    float3 sp_col = lerp(col_main, col_spark, smoothstep(0.22, 0.78, spark_hue));
    float3 final_col = lerp(base_col, sp_col, saturate(sp * 1.15));

    // Refined atmospheric hierarchy: delicate starry shimmer across sky, vivid emerald & magenta sparks along card borders!
    float twinkle = 0.62 + 0.38 * sin(sim_params.w * (3.2 + p.seed * 5.0) + p.seed * 41.0);
    float sky_tier = smoothstep(0.58, 0.98, p.seed);
    float base_int = lerp(0.015, 0.044, kp) * (0.24 + 1.45 * sky_tier) * twinkle;
    float spark_gate = lerp(0.18, 1.0, smoothstep(0.40, 0.92, frac(p.seed * 13.7)));
    float spark_int = sp * sp * lerp(0.34, 0.84, kp) * (1.0 + audio_p * 0.48) * spark_gate;

    o.position = float4(ndc, 0.0, 1.0);
    o.local_uv = q;
    o.pixel_pos = world_px;
    o.color_sp = float4(final_col, (base_int + spark_int) * vis);
    o.spark = sp;
    return o;
}

float4 ps_solar_wind(VSOut input) : SV_TARGET
{
    // Clip cleanly inside rounded window corners
    if (window_corner_radius > 0.5)
    {
        float2 win_half = viewport_size * 0.5;
        float d_win = sd_rounded_box(input.pixel_pos - win_half, win_half, window_corner_radius.xxxx);
        if (d_win > 0.5)
            discard;
    }

    float2 q = input.local_uv;
    float along = saturate((q.x + 1.0) * 0.5);
    float head_dist = abs(q.x - 0.50) / (q.x > 0.50 ? 0.50 : 1.50);
    float tail_fade = smoothstep(0.0, 0.78, along) * (1.0 - smoothstep(0.84, 1.0, along));
    float cross_fall = exp(-q.y * q.y * lerp(6.0, 9.5, input.spark));
    float core = exp(-(head_dist * head_dist * 5.2 + q.y * q.y * 12.0));

    float shape = (tail_fade * cross_fall * 0.65 + core * (0.55 + 0.50 * input.spark));
    float energy = shape * input.color_sp.a;
    if (energy <= 0.0015)
        discard;

    // Keep rich emerald/magenta chromatic purity on sparks with a pinpoint incandescent tip
    float3 rgb = lerp(input.color_sp.rgb, float3(1.0, 1.0, 1.0), core * (0.18 + 0.30 * input.spark)) * energy;
    rgb = rgb / (1.0 + rgb * 0.55);

    float out_a = saturate(energy * (0.08 + 0.14 * input.spark));
    if (enable_srgb_manual_encode > 0.5)
    {
        float3 s = lin_to_srgb3(rgb);
        return float4(s, out_a);
    }
    return float4(rgb, out_a);
}
