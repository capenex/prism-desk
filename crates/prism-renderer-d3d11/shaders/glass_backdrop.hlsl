// Prism-Desk Pure-GPU Frosted Glass Backdrop & Separable Gaussian Blur Shader (glass_backdrop.hlsl)
// 离线预编译 4 个 DXBC 入口（0 d3dcompiler_47.dll 运行期依赖）：
// 1. vs_fullscreen    : SV_VertexID 零顶点缓冲全屏三角形
// 2. ps_backdrop_gen  : 线性空间氛围底图生成器（多色极光网格渐变 + 柔和散景光斑 + 明暗层次）
// 3. ps_gaussian_blur : 13-tap 可分离高斯模糊（支持水平/垂直两轮大半径平滑迭代）
// 4. ps_backdrop_blit : 全分辨率清晰底图合成到主 RTV（含外窗口圆角裁剪、穿透孔洞与整体透明度）

cbuffer SceneGlobals : register(b0)
{
    float2 viewport_size;
    float  window_corner_radius;
    float  enable_srgb_manual_encode;
    float4 punch_hole_ltrb;
    float4 punch_hole_params;
};

cbuffer BackdropParams : register(b1)
{
    float4 base_top;      // Linear RGB, a = 1.0
    float4 base_bottom;   // Linear RGB, a = 1.0
    float4 orb_a;         // Linear RGB, a = intensity (0..1)
    float4 orb_b;         // Linear RGB, a = intensity (0..1)
    float4 orb_c;         // Linear RGB, a = intensity (0..1)
    float4 blur_dir_step; // xy = blur direction * step_uv, z = blur_radius_px, w = window_opacity
    float4 extra_params;  // x = grain_strength, y = aspect_ratio (w / h), z/w = reserved
};

Texture2D<float4> g_src_tex        : register(t0);
SamplerState      g_linear_sampler : register(s0);

struct VSOut
{
    float4 position : SV_POSITION;
    float2 uv       : TEXCOORD0;
};

static const float GAUSS_W[7] = {
    0.155285,
    0.144214,
    0.115515,
    0.079805,
    0.047552,
    0.024439,
    0.010833
};

float sd_rounded_box(float2 p, float2 half_b, float4 r)
{
    float2 rx = (p.x > 0.0) ? float2(r.y, r.z) : float2(r.x, r.w);
    float rad = (p.y > 0.0) ? rx.y : rx.x;
    rad = min(rad, min(half_b.x, half_b.y));
    float2 q = abs(p) - half_b + rad;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - rad;
}

float3 linear_to_srgb3(float3 l)
{
    l = saturate(l);
    float3 lo = l * 12.92;
    float3 hi = 1.055 * pow(max(l, 0.00001), 1.0 / 2.4) - 0.055;
    return (l <= 0.0031308) ? lo : hi;
}

float4 finalize_output(float4 pm_linear)
{
    if (enable_srgb_manual_encode > 0.5)
    {
        if (pm_linear.a <= 0.00001)
            return float4(0.0, 0.0, 0.0, 0.0);
        float3 unpremul = pm_linear.rgb / pm_linear.a;
        float3 srgb = linear_to_srgb3(unpremul);
        return float4(srgb * pm_linear.a, pm_linear.a);
    }
    return pm_linear;
}

float3 blend_orb_layer(float3 col, float3 orb_rgb, float weight)
{
    float w = saturate(weight);
    float lum = dot(col, float3(0.2126, 0.7152, 0.0722));
    // 自适应明暗混合：暗底保留通透发光感，亮底呈现清新水彩/冰雾色彩层次不惨白过曝
    float3 tinted = lerp(col, orb_rgb, w * 0.72);
    float3 glow = orb_rgb * (w * 0.18 * (1.0 - saturate(lum * 1.15)));
    return saturate(tinted + glow);
}

float gaussian_orb(float2 uv, float2 center, float2 radius, float aspect)
{
    float2 d = (uv - center) / max(radius, float2(0.001, 0.001));
    d.x *= lerp(1.0, aspect, 0.45);
    return exp(-dot(d, d) * 2.35);
}

float bokeh_disc(float2 uv, float2 center, float radius, float aspect)
{
    float2 d = uv - center;
    d.x *= aspect;
    float dist = length(d);
    float core = 1.0 - smoothstep(radius * 0.35, radius, dist);
    float ring = exp(-pow((dist - radius * 0.72) / max(radius * 0.16, 0.004), 2.0)) * 0.35;
    return saturate(core * 0.85 + ring);
}

VSOut vs_fullscreen(uint vid : SV_VertexID)
{
    VSOut o;
    float2 uv = float2((vid == 1) ? 2.0 : 0.0, (vid == 2) ? 2.0 : 0.0);
    o.uv = uv;
    o.position = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return o;
}

float4 ps_backdrop_gen(VSOut input) : SV_TARGET
{
    float2 uv = saturate(input.uv);
    float aspect = clamp(extra_params.y, 0.5, 3.0);

    // 1. 有机对角极光基底渐变（引入柔和正弦网格起伏，避免呆板直线渐变）
    float wave = 0.055 * sin(uv.x * 3.14159265 + 0.35) * cos(uv.y * 2.8 - 0.25);
    float base_t = saturate(uv.y * 0.78 + uv.x * 0.22 + wave);
    float3 col = lerp(base_top.rgb, base_bottom.rgb, base_t);

    // 2. 三大主氛围软光晕 + 两组交叉极光过渡光云（覆盖五处黄金构图区）
    float w_a = gaussian_orb(uv, float2(0.18, 0.20), float2(0.50, 0.46), aspect) * orb_a.a;
    float w_b = gaussian_orb(uv, float2(0.84, 0.30), float2(0.48, 0.50), aspect) * orb_b.a;
    float w_c = gaussian_orb(uv, float2(0.56, 0.84), float2(0.54, 0.44), aspect) * orb_c.a;

    float3 bridge_ab = lerp(orb_a.rgb, orb_b.rgb, 0.50);
    float3 bridge_ca = lerp(orb_c.rgb, orb_a.rgb, 0.45);
    float w_ab = gaussian_orb(uv, float2(0.50, 0.12), float2(0.44, 0.32), aspect)
               * (0.42 * max(orb_a.a, orb_b.a));
    float w_ca = gaussian_orb(uv, float2(0.14, 0.78), float2(0.38, 0.40), aspect)
               * (0.46 * max(orb_c.a, orb_a.a));

    col = blend_orb_layer(col, orb_a.rgb, w_a * 0.85);
    col = blend_orb_layer(col, orb_b.rgb, w_b * 0.82);
    col = blend_orb_layer(col, orb_c.rgb, w_c * 0.80);
    col = blend_orb_layer(col, bridge_ab, w_ab);
    col = blend_orb_layer(col, bridge_ca, w_ca);

    // 3. 3 枚克制精致的柔和散景光斑（清晰层呈现细腻景深，穿透毛玻璃后化为奶油光学光雾）
    float bk1 = bokeh_disc(uv, float2(0.28, 0.34), 0.115, aspect) * orb_a.a * 0.34;
    float bk2 = bokeh_disc(uv, float2(0.74, 0.48), 0.135, aspect) * orb_b.a * 0.32;
    float bk3 = bokeh_disc(uv, float2(0.46, 0.72), 0.105, aspect) * orb_c.a * 0.30;
    col = blend_orb_layer(col, lerp(orb_a.rgb, float3(1.0, 1.0, 1.0), 0.22), bk1);
    col = blend_orb_layer(col, lerp(orb_b.rgb, float3(1.0, 1.0, 1.0), 0.18), bk2);
    col = blend_orb_layer(col, lerp(orb_c.rgb, float3(1.0, 1.0, 1.0), 0.20), bk3);

    // 4. 极细微极光丝带光泽与边缘收束层次
    float ribbon = 0.5 + 0.5 * sin((uv.x * 2.2 - uv.y * 1.6) * 3.14159265);
    float lum = dot(col, float3(0.2126, 0.7152, 0.0722));
    float sheen_scale = lerp(0.04, 0.018, saturate(lum * 1.4));
    col += (orb_a.rgb * 0.4 + orb_b.rgb * 0.4 + orb_c.rgb * 0.2) * (ribbon * sheen_scale * max(orb_a.a, max(orb_b.a, orb_c.a)));

    float2 centered = (uv - 0.5) * 2.0;
    float vignette = lerp(1.02, 0.94, saturate(dot(centered, centered) * 0.45));
    col = saturate(col * vignette);

    return float4(col, 1.0);
}

float4 ps_gaussian_blur(VSOut input) : SV_TARGET
{
    float2 uv = input.uv;
    float2 step_uv = blur_dir_step.xy;

    float4 sum = g_src_tex.Sample(g_linear_sampler, uv) * GAUSS_W[0];
    [unroll]
    for (int i = 1; i <= 6; ++i)
    {
        float2 off = step_uv * (float)i;
        sum += (g_src_tex.Sample(g_linear_sampler, uv + off) +
                g_src_tex.Sample(g_linear_sampler, uv - off)) * GAUSS_W[i];
    }

    return float4(saturate(sum.rgb), 1.0);
}

float4 ps_backdrop_blit(VSOut input) : SV_TARGET
{
    float2 p = input.position.xy;

    float win_mask = 1.0;
    if (window_corner_radius > 0.5)
    {
        float2 win_half = viewport_size * 0.5;
        float d_win = sd_rounded_box(p - win_half, win_half, window_corner_radius.xxxx);
        win_mask = saturate(0.5 - d_win);
        if (win_mask <= 0.001)
            discard;
    }

    float hole_keep = 1.0;
    if (punch_hole_params.y > 0.5)
    {
        float2 hole_center = 0.5 * (punch_hole_ltrb.xy + punch_hole_ltrb.zw);
        float2 hole_half = max(0.5 * (punch_hole_ltrb.zw - punch_hole_ltrb.xy) - 0.5, float2(0.0, 0.0));
        float hole_rad = max(punch_hole_params.x - 0.5, 0.0);
        float d_hole = sd_rounded_box(p - hole_center, hole_half, hole_rad.xxxx);
        hole_keep = saturate(0.5 + d_hole);
        if (hole_keep <= 0.001)
            discard;
    }

    float3 sharp_rgb = g_src_tex.Sample(g_linear_sampler, input.uv).rgb;
    float alpha = saturate(blur_dir_step.w) * win_mask * hole_keep;
    if (alpha <= 0.0004)
        discard;

    float4 out_pm = float4(sharp_rgb * alpha, alpha);
    return finalize_output(out_pm);
}
