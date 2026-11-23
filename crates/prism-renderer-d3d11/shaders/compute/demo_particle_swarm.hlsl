// Demo Compute Shader (cs_5_0): 4096-Particle Dual-Attractor Vortex Nebula
// Persistent particle state in RWStructuredBuffer (u1, 32B/particle) + HDR comet-trail splat into RWTexture2D (u0)
// u0: x = swirl strength (default 1.0), y = trail length (default 1.0), z = glow intensity (default 1.0), w = speed
#define PRISM_OFFSCREEN_COMPUTE
#include "../offscreen_prelude.hlsli"

struct SwarmParticle
{
    float2 pos;
    float2 vel;
    float  hue;
    float  life;
    float  radius;
    float  seed;
};

RWTexture2D<float4>               g_out_tex   : register(u0);
RWStructuredBuffer<SwarmParticle> g_particles : register(u1);

float cs_hash(uint x)
{
    x ^= x >> 16;
    x *= 0x7feb352du;
    x ^= x >> 15;
    x *= 0x846ca68bu;
    x ^= x >> 16;
    return (float)(x & 0x00FFFFFFu) / 16777216.0;
}

float3 swarm_palette(float h)
{
    // Iridescent nebula palette: electric cyan -> deep cobalt -> magenta-violet -> warm solar gold
    float3 a = float3(0.42, 0.56, 0.88);
    float3 b = float3(0.46, 0.38, 0.42);
    float3 c = float3(1.00, 1.00, 1.00);
    float3 d = float3(0.05, 0.28, 0.58);
    return saturate(a + b * cos(6.28318 * (c * h + d)));
}

void splat_pixel(int2 coord, int2 sz, float3 rgb, float alpha)
{
    if (coord.x < 0 || coord.y < 0 || coord.x >= sz.x || coord.y >= sz.y)
        return;
    float4 cur = g_out_tex[coord];
    g_out_tex[coord] = cur + float4(rgb, alpha);
}

[numthreads(64, 1, 1)]
void prism_cs_entry(uint3 tid : SV_DispatchThreadID)
{
    uint idx = tid.x;
    uint count = 0;
    uint stride = 0;
    g_particles.GetDimensions(count, stride);
    if (idx >= count)
        return;

    SwarmParticle p = g_particles[idx];
    float t = prism_pass_time();
    float dt = clamp(prism_pass_dt(), 0.002, 0.033);
    float swirl_gain = (u0.x > 0.001) ? u0.x : 1.0;
    float trail_gain = (u0.y > 0.001) ? u0.y : 1.0;
    float glow_gain  = (u0.z > 0.001) ? u0.z : 1.0;
    float speed_gain = (u0.w > 0.001) ? u0.w : 1.0;

    if (prism_pass_reset() || p.life <= 0.001)
    {
        float h1 = cs_hash(idx * 4u + 1u);
        float h2 = cs_hash(idx * 4u + 2u);
        float h3 = cs_hash(idx * 4u + 3u);
        float h4 = cs_hash(idx * 4u + 7u);

        // Multi-arm spiral galaxy + dispersed outer halo around center (0.5, 0.5)
        float arm = (float)(idx % 3u) * 2.0943951;
        float rad = 0.04 + pow(h1, 0.62) * 0.43;
        float ang = arm + rad * 6.2 + (h2 - 0.5) * 1.65;
        float2 dir = float2(cos(ang), sin(ang));
        float2 tang = float2(-dir.y, dir.x);

        p.pos = float2(0.5, 0.5) + dir * float2(rad, rad * 0.90);
        p.vel = tang * (0.22 + 0.34 * (1.0 - rad * 0.75)) + dir * ((h3 - 0.5) * 0.14);
        p.hue = frac(rad * 1.35 + (float)(idx % 3u) * 0.27 + h4 * 0.16);
        p.life = 0.45 + 0.55 * h3;
        p.radius = 0.8 + 1.1 * h4;
        p.seed = h2;
    }

    // Dual orbiting vortex attractors + rich multi-octave curl turbulence
    float2 a1 = float2(0.5 + 0.21 * cos(t * 0.55), 0.5 + 0.16 * sin(t * 0.72));
    float2 a2 = float2(0.5 - 0.21 * cos(t * 0.55), 0.5 - 0.16 * sin(t * 0.72));

    float2 d1 = a1 - p.pos;
    float2 d2 = a2 - p.pos;
    float r1 = max(length(d1), 0.065);
    float r2 = max(length(d2), 0.065);

    // Gentle orbital vortex swirl without collapsing into tight thin filaments
    float2 f1 = (d1 / (r1 * r1 + 0.055)) * 0.028 + float2(-d1.y, d1.x) / (r1 + 0.12) * (0.36 * swirl_gain);
    float2 f2 = (d2 / (r2 * r2 + 0.055)) * 0.028 + float2(-d2.y, d2.x) / (r2 + 0.12) * (0.36 * swirl_gain);

    // Dual-octave divergence-free curl turbulence (unique per-particle phase via p.seed)
    float2 q1 = p.pos * 5.2 + float2(t * 0.32, -t * 0.24);
    float2 q2 = p.pos * 10.5 + float2(-t * 0.45, t * 0.38) + p.seed * 1.9;
    float2 curl = float2(cos(q1.y + sin(q1.x * 1.2)), -sin(q1.x + cos(q1.y * 1.2))) * 0.42
                + float2(cos(q2.y), -sin(q2.x)) * 0.22;

    // Gentle centering spring keeps nebula framed cleanly across the viewport
    float2 center_pull = (float2(0.5, 0.5) - p.pos) * 0.48;

    float2 accel = f1 + f2 + curl + center_pull;
    if (prism_pass_cursor_active())
    {
        float2 dc = prism_pass_cursor_uv() - p.pos;
        float rc = max(length(dc), 0.04);
        accel += (dc / (rc + 0.06)) * 0.75 + float2(-dc.y, dc.x) / (rc + 0.08) * 0.55;
    }

    p.vel = (p.vel + accel * dt * speed_gain) * exp(-dt * 0.95);
    float spd = length(p.vel);
    if (spd > 0.85)
        p.vel *= (0.85 / spd);
    p.pos += p.vel * dt * speed_gain;

    // Soft elastic containment within [0.04, 0.96]
    if (p.pos.x < 0.04 || p.pos.x > 0.96) { p.vel.x *= -0.75; p.pos.x = clamp(p.pos.x, 0.04, 0.96); }
    if (p.pos.y < 0.04 || p.pos.y > 0.96) { p.vel.y *= -0.75; p.pos.y = clamp(p.pos.y, 0.04, 0.96); }

    p.hue = frac(p.hue + dt * 0.032 + spd * dt * 0.06);
    g_particles[idx] = p;

    // Splat luminous comet trail into HDR RGBA16F RWTexture2D (u0)
    int2 sz = max(int2(prism_pass_size() + 0.5), int2(2, 2));
    float3 base_col = swarm_palette(p.hue + spd * 0.18);
    float energy = (0.18 + 0.48 * saturate(spd * 1.8)) * glow_gain;

    // 7-tap comet tail along -vel
    float tail_step = 0.011 * trail_gain;
    [unroll]
    for (int s = 0; s < 7; ++s)
    {
        float frac_s = (float)s / 6.0;
        float2 sp = p.pos - p.vel * ((float)s * tail_step);
        int2 c = int2(sp * float2(sz));
        float w = exp(-frac_s * 2.1) * energy;
        float3 c_rgb = lerp(base_col * 1.25, base_col * float3(0.48, 0.78, 1.38), frac_s);
        splat_pixel(c, sz, c_rgb * w * 0.42, w * 0.25);
    }

    // Crisp soft head halo
    int2 hc = int2(p.pos * float2(sz));
    float3 head_col = lerp(base_col, float3(1.0, 0.95, 0.86), 0.28) * energy;
    splat_pixel(hc, sz, head_col * 0.52, 0.35);
    splat_pixel(hc + int2( 1,  0), sz, head_col * 0.15, 0.10);
    splat_pixel(hc + int2(-1,  0), sz, head_col * 0.15, 0.10);
    splat_pixel(hc + int2( 0,  1), sz, head_col * 0.15, 0.10);
    splat_pixel(hc + int2( 0, -1), sz, head_col * 0.15, 0.10);
}
