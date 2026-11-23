// Prism-Desk Fullscreen Zero-Offset Prism Blade Fallback Transition Shader (theme_transition.hlsl)
// 离线预编译 DXBC（0 d3dcompiler_47.dll 运行期依赖），复用 backdrop_vs 全屏三角形。
// 严格 0.0px UV 偏移采样 prev_frame 与 curr_frame，确保按钮、文字与卡片边框绝对静止无晃动；
// 波前呈现锐利清透的光学棱镜光刃与克制的色散微光环。

cbuffer SceneGlobals : register(b0)
{
    float2 viewport_size;
    float  window_corner_radius;
    float  enable_srgb_manual_encode;
    float4 punch_hole_ltrb;
    float4 punch_hole_params;
    float4 cursor_params;
};

cbuffer RippleParams : register(b1)
{
    float4 origin_progress_feather; // xy = origin phys px, z = progress (0..1), w = feather_px (~56.0)
    float4 ring_color_pm;           // Premultiplied Linear RGBA of wavefront glass ring
};

Texture2D<float4> g_prev_frame     : register(t0);
Texture2D<float4> g_curr_frame     : register(t1);
SamplerState      g_linear_sampler : register(s0);

struct VSOut
{
    float4 position : SV_POSITION;
    float2 uv       : TEXCOORD0;
};

float3 srgb_to_linear3(float3 c)
{
    c = saturate(c);
    float3 lo = c / 12.92;
    float3 hi = pow(max((c + 0.055) / 1.055, 0.00001), 2.4);
    return (c <= 0.04045) ? lo : hi;
}

float3 linear_to_srgb3(float3 l)
{
    l = saturate(l);
    float3 lo = l * 12.92;
    float3 hi = 1.055 * pow(max(l, 0.00001), 1.0 / 2.4) - 0.055;
    return (l <= 0.0031308) ? lo : hi;
}

float4 premul_srgb_to_linear(float4 srgb_pm)
{
    float a = saturate(srgb_pm.a);
    if (a <= 0.00001)
        return float4(0.0, 0.0, 0.0, 0.0);
    float3 straight = saturate(srgb_pm.rgb / a);
    float3 lin = srgb_to_linear3(straight);
    return float4(lin * a, a);
}

float4 finalize_output(float4 pm_linear)
{
    if (enable_srgb_manual_encode > 0.5)
    {
        float a = saturate(pm_linear.a);
        if (a <= 0.00001)
            return float4(0.0, 0.0, 0.0, 0.0);
        float3 unpremul = saturate(pm_linear.rgb / a);
        float3 srgb = linear_to_srgb3(unpremul);
        return float4(srgb * a, a);
    }
    return pm_linear;
}

float4 ps_theme_ripple(VSOut input) : SV_TARGET
{
    float2 vp = max(viewport_size, float2(1.0, 1.0));
    float2 p = input.position.xy;
    float2 orig = origin_progress_feather.xy;
    float t = saturate(origin_progress_feather.z);
    float feather = max(origin_progress_feather.w, 4.0);
    float half_f = feather * 0.5;

    // 覆盖窗口全部四角的最小最大半径
    float d0 = length(orig - float2(0.0, 0.0));
    float d1 = length(orig - float2(vp.x, 0.0));
    float d2 = length(orig - float2(0.0, vp.y));
    float d3 = length(orig - vp);
    float max_r = max(max(d0, d1), max(d2, d3));

    // Quadratic ease-out: 起步迅捷、收尾柔和减速
    float ease = 1.0 - (1.0 - t) * (1.0 - t);
    float radius = lerp(-half_f, max_r + half_f, ease);

    float2 delta = p - orig;
    float dist = length(delta);

    // new_mask = 1 inside wavefront (curr_frame), 0 outside (prev_frame), tight crisp feather (~22px)
    float signed_d = dist - radius;
    float new_mask = 1.0 - smoothstep(-half_f, half_f, signed_d);

    // Strictly 0.0px UV displacement: UI controls, borders, and text never wobble or shift
    float4 prev_lin = premul_srgb_to_linear(g_prev_frame.Sample(g_linear_sampler, input.uv));
    float4 curr_lin = premul_srgb_to_linear(g_curr_frame.Sample(g_linear_sampler, input.uv));

    float4 blended = lerp(prev_lin, curr_lin, new_mask);

    // Zero-displacement optical prism light-blade & chromatic hairline halo along wavefront
    float ring_fade = smoothstep(0.0, 0.08, t) * (1.0 - smoothstep(0.88, 1.0, t));
    float halo_u = signed_d / max(feather * 0.52, 2.0);
    float halo_env = exp(-halo_u * halo_u) * ring_fade;
    float blade_u = signed_d / max(feather * 0.14, 1.4);
    float blade_core = exp(-blade_u * blade_u) * ring_fade;

    // 仅在有效窗口透明度内叠加光刃与微光环，绝不穿透圆角外透明区
    if (halo_env > 0.002 && blended.a > 0.001)
    {
        if (ring_color_pm.a > 0.001)
        {
            float ring_w = saturate(halo_env * 0.68) * blended.a;
            float4 ring_pm = ring_color_pm * ring_w;
            blended = ring_pm + blended * (1.0 - ring_pm.a);
        }
        float fringe_shift = max(feather * 0.16, 2.2);
        float warm_fringe = exp(-pow((signed_d - fringe_shift) / max(feather * 0.18, 1.8), 2.0)) * ring_fade;
        float cool_fringe = exp(-pow((signed_d + fringe_shift) / max(feather * 0.18, 1.8), 2.0)) * ring_fade;
        float3 prism_glow = float3(1.0, 0.99, 0.98) * (blade_core * 0.34)
            + float3(1.0, 0.42, 0.24) * (warm_fringe * 0.16)
            + float3(0.20, 0.82, 1.0) * (cool_fringe * 0.18);
        blended.rgb += prism_glow * blended.a;
    }

    return finalize_output(blended);
}
