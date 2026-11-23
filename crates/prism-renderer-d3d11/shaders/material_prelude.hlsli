// Prism-Desk Pluggable Material Cartridge Prelude (D3D11 SM 4.0)
// Cartridges only need:
//   #include "../material_prelude.hlsli"
//   float4 ps_material(MaterialPSInput inp) : SV_TARGET { ... }

cbuffer SceneGlobals : register(b0)
{
    float2 viewport_size;
    float  window_corner_radius;
    float  enable_srgb_manual_encode;
    float4 punch_hole_ltrb;    // (left, top, right, bottom)
    float4 punch_hole_params;  // x = radius_px, y = active (1/0), zw = reserved
    float4 cursor_params;      // xy = physical cursor px, z = active (1/0), w = dpi_scale
    float4 click_pulse_params; // xy = origin px, z = progress (0..1), w = strength
    float4 click_pulse_color;  // rgb = linear color, a = active (1/0)
    float4 optical_params;     // x = sat_boost, y = refraction_scale, z = contrast_boost, w = curved_glass
    float4 fluid_params;       // x = time_secs, y = fluid_intensity, z = live_capture, w = fluid_field_mode
    float4 aurora_fx_params;   // x = kp_index, y = aurora_hdr, z = aurora_mood, w = aurora_mesh
};

cbuffer MaterialParamsCb : register(b1)
{
    float4 mat_rect_ltrb;      // (left, top, right, bottom) in physical pixels
    float4 mat_clip_ltrb;      // scissor clip in physical pixels
    float4 mat_radii;          // (tl, tr, br, bl) in physical pixels
    float4 mat_meta;           // x = opacity (0..1), y = padding_px, z = live_capture (1/0), w = fullscreen_mode (1/0)
    float4 u0;                 // 64B user parameters (4 x float4)
    float4 u1;
    float4 u2;
    float4 u3;
};

Texture2D<float4> g_blurred_backdrop    : register(t0);
Texture2D<float4> g_sharp_backdrop      : register(t1);
Texture2D<float4> g_fluid_field         : register(t2);
Texture2D<float4> g_offscreen_primary   : register(t3);
Texture2D<float4> g_offscreen_secondary : register(t4);
SamplerState      g_linear_sampler      : register(s0);

struct MaterialVSOut
{
    float4 sv_pos    : SV_POSITION;
    float2 pos_px    : TEXCOORD0;
    float2 local_px  : TEXCOORD1;
    float2 uv        : TEXCOORD2;
    float2 size_px   : TEXCOORD3;
    float2 screen_uv : TEXCOORD4;
};

struct MaterialPSInput
{
    float2 pos_px;
    float2 local_px;
    float2 uv;
    float2 size_px;
    float2 screen_uv;
    float  sdf_dist;
    float  aa_mask;
};

float prism_dpi_scale()
{
    return (cursor_params.w > 0.1) ? cursor_params.w : 1.0;
}

float prism_time()
{
    return fluid_params.x;
}

float2 prism_cursor_px()
{
    return cursor_params.xy;
}

bool prism_cursor_active()
{
    return cursor_params.z > 0.5;
}

float3 prism_linear_to_srgb3(float3 l)
{
    l = saturate(l);
    float3 lo = l * 12.92;
    float3 hi = 1.055 * pow(max(l, 0.00001), 1.0 / 2.4) - 0.055;
    return (l <= 0.0031308) ? lo : hi;
}

float3 prism_srgb_to_linear3(float3 c)
{
    c = saturate(c);
    float3 lo = c / 12.92;
    float3 hi = pow(max((c + 0.055) / 1.055, 0.00001), 2.4);
    return (c <= 0.04045) ? lo : hi;
}

float prism_sd_rounded_box(float2 p, float2 half_b, float4 r)
{
    float2 rx = (p.x > 0.0) ? float2(r.y, r.z) : float2(r.x, r.w);
    float rad = (p.y > 0.0) ? rx.y : rx.x;
    rad = min(rad, min(half_b.x, half_b.y));
    float2 q = abs(p) - half_b + rad;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - rad;
}

float2 prism_sd_rounded_box_normal(float2 rel, float2 half_b, float4 r)
{
    float dx = prism_sd_rounded_box(rel + float2(0.5, 0.0), half_b, r)
             - prism_sd_rounded_box(rel - float2(0.5, 0.0), half_b, r);
    float dy = prism_sd_rounded_box(rel + float2(0.0, 0.5), half_b, r)
             - prism_sd_rounded_box(rel - float2(0.0, 0.5), half_b, r);
    float2 g = float2(dx, dy);
    float gl = length(g);
    return (gl > 0.0001) ? (g / gl) : float2(0.0, 0.0);
}

// Samples sharp backdrop (or live captured RTV when needs_live_backdrop=true), returning straight linear RGBA.
float4 prism_sample_backdrop(float2 uv)
{
    float4 s = g_sharp_backdrop.SampleLevel(g_linear_sampler, saturate(uv), 0.0);
    if (mat_meta.z > 0.5)
    {
        float a = saturate(s.a);
        float3 straight = (a > 0.001) ? saturate(s.rgb / a) : float3(0.0, 0.0, 0.0);
        return float4(prism_srgb_to_linear3(straight), a);
    }
    return s;
}

float4 prism_sample_blurred(float2 uv)
{
    return g_blurred_backdrop.SampleLevel(g_linear_sampler, saturate(uv), 0.0);
}

float4 prism_sample_fluid(float2 uv)
{
    return g_fluid_field.SampleLevel(g_linear_sampler, saturate(uv), 0.0);
}

float4 prism_sample_offscreen(float2 uv)
{
    return g_offscreen_primary.SampleLevel(g_linear_sampler, saturate(uv), 0.0);
}

float4 prism_sample_offscreen_2(float2 uv)
{
    return g_offscreen_secondary.SampleLevel(g_linear_sampler, saturate(uv), 0.0);
}

float4 prism_premul_srgb_to_linear(float4 srgb_pm)
{
    float a = saturate(srgb_pm.a);
    if (a <= 0.00001)
        return float4(0.0, 0.0, 0.0, 0.0);
    float3 straight = saturate(srgb_pm.rgb / a);
    return float4(prism_srgb_to_linear3(straight) * a, a);
}

// Fullscreen transition helpers (t0 = prev_frame, t1 = curr_frame; premultiplied linear RGBA)
float4 prism_sample_prev_linear(float2 uv)
{
    float4 s = g_blurred_backdrop.SampleLevel(g_linear_sampler, saturate(uv), 0.0);
    return (enable_srgb_manual_encode > 0.5) ? prism_premul_srgb_to_linear(s) : s;
}

float4 prism_sample_curr_linear(float2 uv)
{
    float4 s = g_sharp_backdrop.SampleLevel(g_linear_sampler, saturate(uv), 0.0);
    return (enable_srgb_manual_encode > 0.5) ? prism_premul_srgb_to_linear(s) : s;
}

// Minimum radius from origin_px to cover all four viewport corners
float prism_transition_max_radius(float2 origin_px, float2 vp)
{
    float d0 = length(origin_px - float2(0.0, 0.0));
    float d1 = length(origin_px - float2(vp.x, 0.0));
    float d2 = length(origin_px - float2(0.0, vp.y));
    float d3 = length(origin_px - vp);
    return max(max(d0, d1), max(d2, d3));
}

// Encodes premultiplied linear RGBA into the D3D11 RTV format (sRGB premul when manual encode is enabled).
float4 prism_finalize_premul(float4 pm_linear, float mask)
{
    float m = saturate(mask) * saturate(mat_meta.x);
    float4 pm = pm_linear * m;
    if (enable_srgb_manual_encode > 0.5)
    {
        float a = saturate(pm.a);
        float3 base_pm = min(pm.rgb, a.xxx);
        float3 add_lin = max(pm.rgb - a.xxx, 0.0);
        float3 base_out = (a > 0.00001) ? (prism_linear_to_srgb3(base_pm / a) * a) : float3(0.0, 0.0, 0.0);
        float3 add_out = (max(add_lin.r, max(add_lin.g, add_lin.b)) > 0.00001)
            ? prism_linear_to_srgb3(add_lin)
            : float3(0.0, 0.0, 0.0);
        return float4(saturate(base_out + add_out), a);
    }
    return pm;
}

// Takes straight linear RGBA + AA/shape mask, applies opacity, premultiplies alpha, and encodes output.
float4 prism_finalize(float4 straight_linear_rgba, float mask)
{
    float a = saturate(straight_linear_rgba.a);
    float4 pm_linear = float4(max(straight_linear_rgba.rgb, 0.0) * a, a);
    return prism_finalize_premul(pm_linear, mask);
}

#ifndef PRISM_MATERIAL_VS_ONLY
float4 ps_material(MaterialPSInput inp) : SV_TARGET;

float4 prism_ps_entry(MaterialVSOut v) : SV_TARGET
{
    float2 p = v.pos_px;
    if (p.x < mat_clip_ltrb.x || p.x > mat_clip_ltrb.z ||
        p.y < mat_clip_ltrb.y || p.y > mat_clip_ltrb.w)
    {
        discard;
    }

    float win_mask = 1.0;
    float d = -1000.0;
    float aa = 1.0;
    if (mat_meta.w < 0.5)
    {
        if (window_corner_radius > 0.5)
        {
            float2 win_half = viewport_size * 0.5;
            float d_win = prism_sd_rounded_box(p - win_half, win_half, window_corner_radius.xxxx);
            win_mask = saturate(0.5 - d_win);
            if (win_mask <= 0.001)
                discard;
        }

        float2 half_b = max(v.size_px * 0.5, float2(0.5, 0.5));
        float2 rel = v.local_px - half_b;
        d = prism_sd_rounded_box(rel, half_b, mat_radii);
        aa = saturate(0.5 - d) * win_mask;
    }

    MaterialPSInput inp;
    inp.pos_px    = p;
    inp.local_px  = v.local_px;
    inp.uv        = v.uv;
    inp.size_px   = v.size_px;
    inp.screen_uv = v.screen_uv;
    inp.sdf_dist  = d;
    inp.aa_mask   = aa;
    return ps_material(inp);
}
#endif
