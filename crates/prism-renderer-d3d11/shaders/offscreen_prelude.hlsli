// Prism-Desk Generic Offscreen Ping-Pong PS (ps_4_0) & Compute Shader (cs_5_0) Prelude
// Ping-Pong PS cartridges (`shaders/passes/*.hlsl`):
//   #include "../offscreen_prelude.hlsli"
//   float4 ps_offscreen_pass(PSPassInput inp) : SV_TARGET { ... }
//
// Compute Shader cartridges (`shaders/compute/*.hlsl`):
//   #define PRISM_OFFSCREEN_COMPUTE
//   #include "../offscreen_prelude.hlsli"
//   RWTexture2D<float4> g_out_tex : register(u0);
//   [numthreads(8, 8, 1)]
//   void prism_cs_entry(uint3 tid : SV_DispatchThreadID) { ... }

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
    float4 aurora_fx_params;
};

cbuffer OffscreenPassCb : register(b1)
{
    float4 pass_info;    // x = width, y = height, z = dt_secs, w = time_secs
    float4 cursor_info;  // x = cursor_u (0..1), y = cursor_v (0..1), z = active (1/0), w = reset (1/0)
    float4 u0;           // 64B user parameters (4 x float4)
    float4 u1;
    float4 u2;
    float4 u3;
};

Texture2D<float4> g_prev_state     : register(t0);
SamplerState      g_linear_sampler : register(s0);

float2 prism_pass_size()
{
    return max(pass_info.xy, float2(1.0, 1.0));
}

float2 prism_pass_texel()
{
    return 1.0 / prism_pass_size();
}

float prism_pass_dt()
{
    return pass_info.z;
}

float prism_pass_time()
{
    return pass_info.w;
}

float2 prism_pass_cursor_uv()
{
    return cursor_info.xy;
}

bool prism_pass_cursor_active()
{
    return cursor_info.z > 0.5;
}

bool prism_pass_reset()
{
    return cursor_info.w > 0.5;
}

float4 prism_sample_prev(float2 uv)
{
    return g_prev_state.SampleLevel(g_linear_sampler, saturate(uv), 0.0);
}

float4 prism_sample_prev_wrap(float2 uv)
{
    return g_prev_state.SampleLevel(g_linear_sampler, frac(uv), 0.0);
}

#ifndef PRISM_OFFSCREEN_COMPUTE
struct OffscreenVSOut
{
    float4 sv_pos : SV_POSITION;
    float2 uv     : TEXCOORD0;
};

struct PSPassInput
{
    float2 uv;
    float2 texel;
    float2 size;
    float  dt;
    float  time;
    bool   reset;
};

float4 ps_offscreen_pass(PSPassInput inp) : SV_TARGET;

float4 prism_pass_entry(OffscreenVSOut v) : SV_TARGET
{
    PSPassInput inp;
    inp.uv    = v.uv;
    inp.size  = prism_pass_size();
    inp.texel = 1.0 / inp.size;
    inp.dt    = prism_pass_dt();
    inp.time  = prism_pass_time();
    inp.reset = prism_pass_reset();
    return ps_offscreen_pass(inp);
}
#endif
