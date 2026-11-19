// Prism-Desk Fullscreen Radial Ripple Theme Transition Shader (theme_transition.hlsl)
// 离线预编译 DXBC（0 d3dcompiler_47.dll 运行期依赖），复用 backdrop_vs 全屏三角形。
// 以点击点 origin 为圆心按 ease-out 半径向外扩散柔和羽化（~56px 软边）的玻璃折射波前：
// 波前内呈现新主题（curr_frame），波前外保留旧主题（prev_frame），波前环带叠加克制的 ring_color 玻璃微光环。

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

    // new_mask = 1 inside wavefront (curr_frame), 0 outside (prev_frame), smooth ~56px transition band
    float new_mask = 1.0 - smoothstep(radius - half_f, radius + half_f, dist);

    // Wavefront Gaussian glass refraction band & specular micro-ring
    float ring_u = (dist - radius) / (feather * 0.42);
    float ring_fade = smoothstep(0.0, 0.08, t) * (1.0 - smoothstep(0.90, 1.0, t));
    float ring_env = exp(-ring_u * ring_u) * ring_fade;

    float2 dir = (dist > 0.5) ? (delta / dist) : float2(0.0, 0.0);
    float2 sample_uv = clamp(input.uv - dir * (ring_env * 4.5) / vp, float2(0.0, 0.0), float2(1.0, 1.0));

    float4 prev_lin = premul_srgb_to_linear(g_prev_frame.Sample(g_linear_sampler, sample_uv));
    float4 curr_lin = premul_srgb_to_linear(g_curr_frame.Sample(g_linear_sampler, sample_uv));

    float4 blended = lerp(prev_lin, curr_lin, new_mask);

    // 仅在有效窗口透明度内叠加玻璃折射微光环，绝不穿透圆角外透明区
    if (ring_env > 0.002 && ring_color_pm.a > 0.001 && blended.a > 0.001)
    {
        float ring_w = saturate(ring_env * 0.72) * blended.a;
        float4 ring_pm = ring_color_pm * ring_w;
        blended = ring_pm + blended * (1.0 - ring_pm.a);
    }

    return finalize_output(blended);
}
