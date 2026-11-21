// Prism-Desk Pure-GPU Frosted Glass Backdrop & Separable Gaussian Blur Shader (glass_backdrop.hlsl)
// 离线预编译 5 个 DXBC 入口（0 d3dcompiler_47.dll 运行期依赖）：
// 1. vs_fullscreen         : SV_VertexID 零顶点缓冲全屏三角形
// 2. ps_backdrop_gen       : 线性空间氛围底图生成器（多色极光网格渐变 + 柔和散景光斑 + 明暗层次）
// 3. ps_backdrop_wallpaper : 自定义 WIC 本地壁纸 aspect-fill cover 采样（半透明像素底垫 base_top 防黑边）
// 4. ps_gaussian_blur      : 13-tap 可分离高斯模糊（支持水平/垂直两轮大半径平滑迭代）
// 5. ps_backdrop_blit      : 全分辨率清晰底图合成到主 RTV（含外窗口圆角裁剪、穿透孔洞与整体透明度）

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
    float4 optical_params; // x = saturation_boost, y = refraction_scale, z = contrast_boost, w = reserved
    float4 fluid_params;   // x = fluid_time_secs, y = fluid_intensity, z = live_capture, w = mode (0=off, 1=wave, 2=xuan_ink)
};

cbuffer BackdropParams : register(b1)
{
    float4 base_top;      // Linear RGB, a = 1.0
    float4 base_bottom;   // Linear RGB, a = 1.0
    float4 orb_a;         // Linear RGB, a = intensity (0..1)
    float4 orb_b;         // Linear RGB, a = intensity (0..1)
    float4 orb_c;         // Linear RGB, a = intensity (0..1)
    float4 blur_dir_step; // xy = blur direction * step_uv, z = blur_radius_px, w = window_opacity
    float4 extra_params;  // x = grain_strength, y = aspect_ratio (w / h), z = img_aspect (w / h), w = curved_glass (0..1.5)
    float4 curved_params; // xy = cursor_uv (0..1), z = cursor_active (1/0), w = fluid_time_secs
    float4 aurora_params; // x = aurora_mesh (0..1.5), y = mood (0=aurora/1=ocean/2=sunset), z = speed, w = cursor_attract
};

Texture2D<float4> g_src_tex        : register(t0);
Texture2D<float4> g_fluid_field    : register(t2);
SamplerState      g_linear_sampler : register(s0);

#include "xuan_paper.hlsli"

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

float3 srgb_to_linear3(float3 c)
{
    c = saturate(c);
    float3 lo = c / 12.92;
    float3 hi = pow(max((c + 0.055) / 1.055, 0.00001), 2.4);
    return (c <= 0.04045) ? lo : hi;
}

float3 apply_optical_grade(float3 lin_rgb, float sat_boost, float contrast_boost)
{
    if (abs(sat_boost - 1.0) < 0.001 && abs(contrast_boost - 1.0) < 0.001)
        return saturate(lin_rgb);
    float3 s = linear_to_srgb3(lin_rgb);
    s = saturate((s - 0.5) * contrast_boost + 0.5);
    float lum = dot(s, float3(0.2126, 0.7152, 0.0722));
    s = saturate(lerp(lum.xxx, s, sat_boost));
    return srgb_to_linear3(s);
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

float3 blend_halo_layer(float3 col, float3 orb_rgb, float weight, float is_light)
{
    float w = saturate(weight);
    float3 light_mix = lerp(col, lerp(orb_rgb, float3(1.0, 1.0, 1.0), 0.14), w * 0.64);
    float3 dark_mix = saturate(lerp(col, orb_rgb, w * 0.56) + orb_rgb * (w * 0.22));
    return lerp(dark_mix, light_mix, is_light);
}

float3 screen_blend(float3 base_col, float3 add_col, float strength)
{
    float3 s = saturate(add_col * saturate(strength));
    return saturate(base_col + s * (1.0 - base_col));
}

float radial_halo(float2 uv, float2 center, float radius_h, float aspect)
{
    float2 d = (uv - center) * float2(aspect, 1.0);
    float r = length(d) / max(radius_h, 0.002);
    float core = exp(-r * r * 3.4) * 0.76;
    float outer = (1.0 - smoothstep(0.0, 1.0, r)) * 0.24;
    return saturate(core + outer);
}

float ridge_mask(float2 uv, float base_y, float amp, float freq, float phase, float px_y)
{
    float ridge_y = base_y
        - sin(uv.x * freq + phase) * amp
        - cos(uv.x * freq * 2.1 + phase * 0.7) * (amp * 0.42);
    float dist_y = uv.y - ridge_y;
    float aa = max(fwidth(dist_y) * 0.85, px_y * 1.15);
    return smoothstep(-aa, aa, dist_y);
}

float soft_bokeh(float2 uv, float2 center, float radius_h, float aspect)
{
    float2 d = (uv - center) * float2(aspect, 1.0);
    float r = length(d) / max(radius_h, 0.002);
    float core = exp(-r * r * 3.2) * 0.72;
    float tail = (1.0 - smoothstep(0.0, 1.0, r)) * 0.28;
    return saturate(core + tail);
}

VSOut vs_fullscreen(uint vid : SV_VertexID)
{
    VSOut o;
    float2 uv = float2((vid == 1) ? 2.0 : 0.0, (vid == 2) ? 2.0 : 0.0);
    o.uv = uv;
    o.position = float4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    return o;
}

float aurora_ign(float2 p)
{
    return frac(52.9829189 * frac(dot(p, float2(0.06711056, 0.00583715))));
}

float aurora_blob(float2 uv, float2 center, float2 radii, float angle, float aspect)
{
    float2 d = (uv - center) * float2(aspect, 1.0);
    float s = sin(angle);
    float c = cos(angle);
    float2 rot = float2(d.x * c - d.y * s, d.x * s + d.y * c);
    float2 q = rot / max(radii, float2(0.05, 0.05));
    float r2 = dot(q, q);
    float core = exp(-r2 * 1.48);
    float halo = exp(-r2 * 0.56) * 0.44;
    return saturate(core * 0.74 + halo * 0.52);
}

float3 eval_aurora_mesh(float2 uv, float aspect, float2 pixel_pos)
{
    float strength = clamp(aurora_params.x, 0.0, 1.5);
    int mood = (int)round(clamp(aurora_params.y, 0.0, 2.0));
    float speed = clamp(aurora_params.z, 0.0, 4.0);
    float attract = clamp(aurora_params.w, 0.0, 1.5);
    float t = curved_params.w * speed * 0.55;

    // 3 套精选色盘（sRGB 输入转入线性空间计算，混合自然无灰脏）
    float3 bg_a;
    float3 bg_b;
    float3 c0;
    float3 c1;
    float3 c2;
    float3 c3;
    float3 c4;

    if (mood == 1)
    {
        // 1 = 深海潮汐：极渊海蓝底 + 青碧 / 钴蓝 / 深靛 / 冰青
        bg_a = srgb_to_linear3(float3(0.016, 0.048, 0.102));
        bg_b = srgb_to_linear3(float3(0.032, 0.098, 0.175));
        c0   = srgb_to_linear3(float3(0.176, 0.831, 0.749)); // #2DD4BF 青碧
        c1   = srgb_to_linear3(float3(0.231, 0.510, 0.965)); // #3B82F6 钴蓝
        c2   = srgb_to_linear3(float3(0.388, 0.400, 0.945)); // #6366F1 深靛
        c3   = srgb_to_linear3(float3(0.055, 0.714, 0.847)); // #0EB6D8 冰青
        c4   = srgb_to_linear3(float3(0.114, 0.306, 0.847)); // #1D4ED8 幽蓝
    }
    else if (mood == 2)
    {
        // 2 = 琥珀日落：暮夜绛紫底 + 暖橙 / 玫粉 / 暮紫 / 金珀
        bg_a = srgb_to_linear3(float3(0.082, 0.030, 0.074));
        bg_b = srgb_to_linear3(float3(0.125, 0.044, 0.098));
        c0   = srgb_to_linear3(float3(0.976, 0.451, 0.086)); // #F97316 暖橙
        c1   = srgb_to_linear3(float3(0.925, 0.282, 0.600)); // #EC4899 玫粉
        c2   = srgb_to_linear3(float3(0.545, 0.361, 0.965)); // #8B5CF6 暮紫
        c3   = srgb_to_linear3(float3(0.961, 0.620, 0.043)); // #F59E0B 金珀
        c4   = srgb_to_linear3(float3(0.957, 0.247, 0.369)); // #F43F5E 绯红
    }
    else
    {
        // 0 = 午夜极光：深午夜丝绒底 + 天蓝 / 星紫 / 珊瑚粉 / 青绿
        bg_a = srgb_to_linear3(float3(0.024, 0.039, 0.094));
        bg_b = srgb_to_linear3(float3(0.058, 0.072, 0.165));
        c0   = srgb_to_linear3(float3(0.220, 0.741, 0.973)); // #38BDF8 天蓝
        c1   = srgb_to_linear3(float3(0.659, 0.333, 0.969)); // #A855F7 星紫
        c2   = srgb_to_linear3(float3(0.984, 0.443, 0.522)); // #FB7185 珊瑚粉
        c3   = srgb_to_linear3(float3(0.176, 0.831, 0.749)); // #2DD4BF 青绿
        c4   = srgb_to_linear3(float3(0.388, 0.400, 0.945)); // #6366F1 柔靛
    }

    // 丝绸帷幕流场微扭曲（打破机械圆球感，呈现柔和极光波澜）
    float2 warp = float2(
        sin(uv.y * 3.2 + t * 0.75) * 0.032 + cos(uv.x * 2.4 - t * 0.52) * 0.018,
        cos(uv.x * 2.9 - t * 0.64) * 0.030 + sin(uv.y * 2.6 + t * 0.48) * 0.016
    );
    float2 wuv = uv + warp;

    // 5 团有机利萨茹漂移光斑轨道（四角拉开色相空间，中央轻衔接，避免过度重叠发灰）
    float2 p0 = float2(0.16 + 0.14 * sin(t * 0.63 + 0.4), 0.20 + 0.13 * cos(t * 0.51 + 0.9));
    float2 p1 = float2(0.84 + 0.12 * cos(t * 0.57 + 1.7), 0.22 + 0.14 * sin(t * 0.47 + 0.3));
    float2 p2 = float2(0.18 + 0.15 * sin(t * 0.49 + 3.1), 0.84 + 0.11 * cos(t * 0.61 + 2.2));
    float2 p3 = float2(0.84 + 0.12 * cos(t * 0.67 + 4.3), 0.82 + 0.13 * sin(t * 0.53 + 1.4));
    float2 p4 = float2(0.50 + 0.14 * sin(t * 0.41 + 2.5), 0.48 + 0.12 * cos(t * 0.45 + 3.8));

    // 光标柔和吸引：将最近光斑中心柔顺牵引，并在指针附近注入极克制的流体辉光
    float2 cur_uv = saturate(curved_params.xy);
    float cur_on = step(0.5, curved_params.z) * attract;
    if (cur_on > 0.001)
    {
        float w_a0 = saturate(1.0 - length((cur_uv - p0) * float2(aspect, 1.0)) * 0.85);
        float w_a1 = saturate(1.0 - length((cur_uv - p1) * float2(aspect, 1.0)) * 0.85);
        float w_a2 = saturate(1.0 - length((cur_uv - p2) * float2(aspect, 1.0)) * 0.85);
        float w_a3 = saturate(1.0 - length((cur_uv - p3) * float2(aspect, 1.0)) * 0.85);
        p0 = lerp(p0, cur_uv, 0.24 * cur_on * w_a0);
        p1 = lerp(p1, cur_uv, 0.24 * cur_on * w_a1);
        p2 = lerp(p2, cur_uv, 0.24 * cur_on * w_a2);
        p3 = lerp(p3, cur_uv, 0.24 * cur_on * w_a3);
        p4 = lerp(p4, cur_uv, 0.18 * cur_on);
    }

    float b0 = aurora_blob(wuv, p0, float2(0.46, 0.36),  0.42 + t * 0.18, aspect);
    float b1 = aurora_blob(wuv, p1, float2(0.48, 0.38), -0.36 - t * 0.15, aspect);
    float b2 = aurora_blob(wuv, p2, float2(0.44, 0.35),  0.28 - t * 0.17, aspect);
    float b3 = aurora_blob(wuv, p3, float2(0.44, 0.36), -0.50 + t * 0.14, aspect);
    float b4 = aurora_blob(wuv, p4, float2(0.50, 0.36),  0.15 + t * 0.11, aspect);

    // 深邃丝绒基底渐变
    float bg_t = saturate(uv.y * 0.72 + uv.x * 0.28);
    float3 base_velvet = lerp(bg_a, bg_b, smoothstep(0.0, 1.0, bg_t)) * 0.72;

    // 多团线性光斑有机累加（色彩分离鲜活，透出磨砂玻璃更有呼吸层次）
    float3 glow =
        c0 * (b0 * 0.96) +
        c1 * (b1 * 0.90) +
        c2 * (b2 * 0.82) +
        c3 * (b3 * 0.84) +
        c4 * (b4 * 0.32);

    if (cur_on > 0.001)
    {
        float cur_halo = aurora_blob(uv, cur_uv, float2(0.28, 0.24), t * 0.2, aspect);
        glow += lerp(c0, c1, 0.5) * (cur_halo * 0.26 * cur_on);
    }

    // 柔光压缩防止中心过曝发白，保持高饱和丝绒光泽与白字高对比度
    float3 col = base_velvet + glow * (0.72 * strength);
    col = col / (1.0 + col * 0.54);

    // 边缘微暗角（聚拢视觉焦点到中央卡片，边缘更沉静）
    float2 vig_d = (uv - 0.5) * float2(1.12, 1.04);
    float vig = 1.0 - saturate(dot(vig_d, vig_d) * 0.42);
    col *= lerp(0.74, 1.08, vig);

    // 柔和极光绸带微光（增强灵动斜向极光流带）
    float ribbon = exp(-pow((uv.y - (0.44 + 0.16 * sin(uv.x * 3.6 + t * 0.72))), 2.0) * 16.0);
    col += lerp(c0, c3, saturate(uv.x)) * (ribbon * 0.085 * strength);

    // 三角波微抖动（彻底消除 8-bit 暗部色带断层）
    float n1 = aurora_ign(pixel_pos);
    float n2 = aurora_ign(pixel_pos + float2(17.0, 31.0));
    float tri_dither = (n1 + n2 - 1.0) * (1.25 / 255.0);
    col = saturate(col + tri_dither);
    return col;
}

float4 ps_backdrop_gen(VSOut input) : SV_TARGET
{
    float2 uv = saturate(input.uv);
    float aspect = clamp(extra_params.y, 0.5, 3.0);

    if (aurora_params.x > 0.001)
    {
        float3 aurora_col = eval_aurora_mesh(uv, aspect, input.position.xy);
        return float4(aurora_col, 1.0);
    }

    float px_y = max(abs(ddy(uv.y)), 1.0 / 2160.0);

    // 自适应深浅主题判别（深色微光夜璃 lum < 0.14；浅色晴空/晴樱/和纸/浅霜 lum > 0.36）
    float3 base_avg = 0.5 * (base_top.rgb + base_bottom.rgb);
    float base_lum = dot(base_avg, float3(0.2126, 0.7152, 0.0722));
    float is_light = smoothstep(0.14, 0.36, base_lum);

    // 1. 三段式天空渐变（base_top -> 居中通透天际融合色 -> base_bottom）
    float sky_t = saturate(uv.y * 0.78 + uv.x * 0.22);
    float3 sky_mid_light = lerp(base_avg, float3(0.985, 0.992, 1.0), 0.58);
    float3 sky_mid_dark = saturate(base_top.rgb * 1.52 + lerp(orb_a.rgb, orb_b.rgb, 0.42) * 0.085);
    float3 sky_mid = lerp(sky_mid_dark, sky_mid_light, is_light);
    float3 col = (sky_t < 0.52)
        ? lerp(base_top.rgb, sky_mid, smoothstep(0.0, 0.52, sky_t))
        : lerp(sky_mid, base_bottom.rgb, smoothstep(0.52, 1.0, sky_t));

    // 2. 两处主大气日月光晕：uv=(0.66, 0.28) 用 orb_a，uv=(0.24, 0.62) 用 orb_b
    float w_halo1 = radial_halo(uv, float2(0.66, 0.28), 0.42 * aspect, aspect) * orb_a.a * 0.72;
    float w_halo2 = radial_halo(uv, float2(0.24, 0.62), 0.36 * aspect, aspect) * orb_b.a * 0.52;
    col = blend_halo_layer(col, orb_a.rgb, w_halo1, is_light);
    col = blend_halo_layer(col, orb_b.rgb, w_halo2, is_light);

    // 3. 三层解析抗锯齿山脊剪影（远/中/近层次由 base_top / base_bottom / orb_c 派生，深浅主题皆清晰立体）
    float3 r1_light = saturate(lerp(base_bottom.rgb * 0.82, orb_c.rgb * 1.12, 0.28 * orb_c.a));
    float3 r2_light = saturate(lerp(base_bottom.rgb * 0.64, orb_c.rgb * 0.98, 0.46 * orb_c.a));
    float3 r3_light = saturate(lerp(base_bottom.rgb * 0.48, orb_c.rgb * 0.84, 0.60 * orb_c.a));

    float3 r1_dark = saturate(lerp(base_top.rgb * 1.15, orb_c.rgb * 0.28, 0.26 * orb_c.a) + float3(0.010, 0.016, 0.024));
    float3 r2_dark = saturate(lerp(base_bottom.rgb * 0.92, orb_c.rgb * 0.18, 0.22 * orb_c.a) + base_top.rgb * 0.20);
    float3 r3_dark = saturate(lerp(base_bottom.rgb * 0.48, orb_c.rgb * 0.10, 0.16 * orb_c.a));

    float3 ridge1_col = lerp(r1_dark, r1_light, is_light);
    float3 ridge2_col = lerp(r2_dark, r2_light, is_light);
    float3 ridge3_col = lerp(r3_dark, r3_light, is_light);

    float m1 = ridge_mask(uv, 0.54, 0.088, 5.2, 0.8, px_y);
    float m2 = ridge_mask(uv, 0.68, 0.074, 6.4, 2.3, px_y);
    float m3 = ridge_mask(uv, 0.82, 0.054, 4.8, 4.1, px_y);

    float d1 = saturate((uv.y - 0.45) * 1.35);
    float d2 = saturate((uv.y - 0.60) * 1.65);
    float d3 = saturate((uv.y - 0.76) * 2.20);
    col = lerp(col, ridge1_col * lerp(1.04, 0.94, d1), m1 * 0.74);
    col = lerp(col, ridge2_col * lerp(1.03, 0.93, d2), m2 * 0.86);
    col = lerp(col, ridge3_col * lerp(1.02, 0.91, d3), m3 * 0.93);

    // 4. 五枚克制柔和散景光斑（screen 叠加，穿玻璃后形成丝滑光雾层次）
    float bokeh_gain = lerp(0.32, 0.26, is_light);
    float b0 = soft_bokeh(uv, float2(0.14, 0.19), 0.048, aspect) * orb_a.a * bokeh_gain;
    float b1 = soft_bokeh(uv, float2(0.30, 0.54), 0.082, aspect) * orb_b.a * bokeh_gain;
    float b2 = soft_bokeh(uv, float2(0.46, 0.36), 0.112, aspect) * orb_a.a * bokeh_gain;
    float b3 = soft_bokeh(uv, float2(0.62, 0.21), 0.052, aspect) * orb_b.a * bokeh_gain;
    float b4 = soft_bokeh(uv, float2(0.80, 0.56), 0.086, aspect) * orb_a.a * bokeh_gain;
    col = screen_blend(col, orb_a.rgb, b0 + b2 + b4);
    col = screen_blend(col, orb_b.rgb, b1 + b3);

    // 5. 两道极细同心几何光环弧线（圆心 (0.66, 0.28)，线宽 ~1.2px，极克制低透明度）
    float2 ring_d = (uv - float2(0.66, 0.28)) * float2(aspect, 1.0);
    float ring_r = length(ring_d);
    float half_w = px_y * 0.58;
    float ring_aa = px_y * 0.85;
    float arc1 = 1.0 - smoothstep(half_w, half_w + ring_aa, abs(ring_r - 0.20));
    float arc2 = 1.0 - smoothstep(half_w, half_w + ring_aa, abs(ring_r - 0.343));
    float ring_alpha = saturate((arc1 + arc2 * 0.76) * lerp(0.11, 0.15, is_light) * max(orb_a.a, 0.35));
    float3 ring_dark = screen_blend(col, lerp(orb_a.rgb, float3(1.0, 1.0, 1.0), 0.30), ring_alpha);
    float3 ring_light = lerp(col, orb_a.rgb, ring_alpha);
    col = lerp(ring_dark, ring_light, is_light);

    return float4(saturate(col), 1.0);
}

float4 ps_backdrop_wallpaper(VSOut input) : SV_TARGET
{
    float2 uv = saturate(input.uv);
    float vp_aspect = max(extra_params.y, 0.01);
    float img_aspect = max(extra_params.z, 0.01);

    // CSS object-fit: cover (aspect-fill) centered UV mapping
    float2 uv_scale = (img_aspect > vp_aspect)
        ? float2(vp_aspect / img_aspect, 1.0)
        : float2(1.0, img_aspect / vp_aspect);
    float2 cover_uv = saturate((uv - 0.5) * uv_scale + 0.5);

    float4 tex = g_src_tex.Sample(g_linear_sampler, cover_uv);
    float3 col = lerp(base_top.rgb, tex.rgb, saturate(tex.a));
    return float4(saturate(col), 1.0);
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

float2 apply_curved_display_uv(float2 uv, float curved)
{
    if (curved <= 0.001)
        return uv;
    float c = clamp(curved, 0.0, 1.5);
    float2 ndc = uv * 2.0 - 1.0;

    // 中心 ~68% 保持干净平直无畸变；外缘左右 ~16% / 上下 ~10% 呈 2.5D 瀑布屏陡峭弧面卷折与透视压缩
    float ex = saturate((abs(ndc.x) - 0.66) / 0.34);
    float ey = saturate((abs(ndc.y) - 0.78) / 0.22);
    float wx = pow(ex, 2.75);
    float wy = pow(ey, 2.75);

    // 中心预留采样余量，弧面折弯区采样速率陡增（网格与极光顺弧面自然弯折收紧，严防越界露黑边）
    float sx = (1.0 - 0.165 * c) + c * (0.135 * wx + 0.030 * wy);
    float sy = (1.0 - 0.155 * c) + c * (0.095 * wx + 0.060 * wy);
    return saturate(float2(ndc.x * sx, ndc.y * sy) * 0.5 + 0.5);
}

float2 sd_rounded_box_grad(float2 rel, float2 half_b, float rad)
{
    float4 r4 = rad.xxxx;
    float dx = sd_rounded_box(rel + float2(0.75, 0.0), half_b, r4)
             - sd_rounded_box(rel - float2(0.75, 0.0), half_b, r4);
    float dy = sd_rounded_box(rel + float2(0.0, 0.75), half_b, r4)
             - sd_rounded_box(rel - float2(0.0, 0.75), half_b, r4);
    float2 g = float2(dx, dy);
    float gl = length(g);
    return (gl > 0.0001) ? (g / gl) : float2(0.0, 0.0);
}

float3 apply_curved_reflective_glass(float3 col, float2 uv, float2 p, float d_win, float curved)
{
    float c = clamp(curved, 0.0, 1.5);
    float c_sat = saturate(c);
    float2 ndc = uv * 2.0 - 1.0;
    float aspect = clamp(extra_params.y, 0.5, 3.0);

    float3 base_avg = 0.5 * (base_top.rgb + base_bottom.rgb);
    float base_lum = dot(base_avg, float3(0.2126, 0.7152, 0.0722));
    float is_light = smoothstep(0.14, 0.36, base_lum);

    // 基于窗口圆角矩形 SDF 的连续 2.5D 弧面几何与光滑 3D 法线（无缝衔接四个圆角，彻底消除四角折痕与 90° 硬角塌缩）
    float2 win_half = viewport_size * 0.5;
    float win_rad = (window_corner_radius > 0.5) ? window_corner_radius : 12.0;
    float d_smooth = (window_corner_radius > 0.5)
        ? d_win
        : sd_rounded_box(p - win_half, win_half, win_rad.xxxx);
    float inner_d = max(-d_smooth, 0.0);
    float2 win_grad = sd_rounded_box_grad(p - win_half, win_half, win_rad);

    float bevel_span = clamp(min(viewport_size.x, viewport_size.y) * 0.135, 52.0, 124.0);
    float edge_u = saturate(1.0 - inner_d / bevel_span);
    float edge_curve = pow(edge_u, 2.05);

    // 连续光滑的 3D 凸面法线：中央极微弧度，外缘沿窗口圆角 SDF 法线平滑卷折
    float2 slope = win_grad * (1.22 * edge_curve * c) + ndc * float2(0.052, 0.036) * c;
    float3 N = normalize(float3(slope.x, slope.y, 1.0));
    float ndotv = N.z; // 中央 ~1.0，圆角外缘平滑降至 ~0.62

    // 1. 丝滑广域 2.5D 弧面景深压暗（与四角圆角浑然一体，绝无内缩黑带断层）
    float roll_factor = saturate(1.0 - ndotv);
    float dark_roll = pow(ndotv, lerp(1.0, 2.25, c_sat));
    float3 dark_shade = lerp(float3(0.84, 0.91, 1.0), float3(1.0, 1.0, 1.0), ndotv) * dark_roll;
    float3 light_shade = lerp(float3(1.0, 1.0, 1.0), float3(0.72, 0.81, 0.94), saturate(roll_factor * 1.65) * c_sat);
    col *= lerp(dark_shade, light_shade, is_light);

    // 2. 极克制、顺滑的抛光玻璃釉面斜向微反光（接近四角与外缘时柔和衰减，绝不在左上角堆叠灰斑）
    float corner_xy = abs(ndc.x) * abs(ndc.y);
    float corner_fade = 1.0 - smoothstep(0.46, 0.88, corner_xy);
    float curve_hook = (pow(edge_u, 2.6) * (win_grad.x * 0.22 - win_grad.y * 0.08) + ndc.x * ndc.x * 0.04) * c;
    float diag = ndc.x * 0.56 + ndc.y * 0.83 - curve_hook;
    float glaze_core = exp(-pow((diag + 0.18) / 0.088, 2.0));
    float glaze_sub = exp(-pow((diag - 0.24) / 0.040, 2.0)) * 0.42;
    float glaze_env = smoothstep(0.65, -0.58, ndc.y) * (1.0 - roll_factor * 0.88) * (0.28 + 0.72 * corner_fade);
    float glaze_energy = (glaze_core + glaze_sub) * glaze_env * c;
    float3 glaze_tint = lerp(float3(0.74, 0.89, 1.00), float3(1.00, 1.00, 1.00), is_light);
    col = screen_blend(col, glaze_tint, glaze_energy * lerp(0.018, 0.082, is_light));

    // 3. 鼠标随动 3D 曲面追光（沿连续 3D 曲面法线平滑滑行，紧凑清透）
    if (curved_params.z > 0.5)
    {
        float2 cur_ndc = curved_params.xy * 2.0 - 1.0;
        float2 to_cur = (cur_ndc - ndc) * float2(aspect, 1.0);
        float dist2 = dot(to_cur, to_cur);
        float3 L_cur = normalize(float3(to_cur.x, to_cur.y, 0.72));
        float3 H_cur = normalize(L_cur + float3(0.0, 0.0, 1.0));
        float ndh = saturate(dot(N, H_cur));
        float spec_soft = pow(ndh, 24.0) * exp(-dist2 * 3.6);
        float spec_core = pow(ndh, 76.0) * exp(-dist2 * 6.5);
        float spec_sum = (spec_soft * 0.016 + spec_core * 0.026) * c;
        float3 spec_col = lerp(float3(0.70, 0.90, 1.00), float3(1.00, 1.00, 0.99), is_light);
        col = screen_blend(col, spec_col, spec_sum * lerp(1.0, 3.0, is_light));
    }

    // 4. 贴合窗口圆角最外缘的轻柔玻璃切面高光与暗收边（距离仅 1.5..3.5px << win_rad，永不塌缩成直角，四角平滑消隐）
    float edge_cut = saturate(1.0 - inner_d / 1.6);
    float edge_cut2 = edge_cut * edge_cut;
    float3 dark_cut_mul = lerp(float3(1.0, 1.0, 1.0), float3(0.54, 0.62, 0.74), edge_cut2 * c_sat);
    float3 light_cut_mul = lerp(float3(1.0, 1.0, 1.0), float3(0.74, 0.82, 0.92), edge_cut2 * c_sat);
    col *= lerp(dark_cut_mul, light_cut_mul, is_light);

    // 柔润极细的圆角玻璃边缘斜光（严格贴合圆角内 2.2px，接近四个角时平滑淡出，绝不形成孤立内框）
    float rim_band = exp(-pow((inner_d - 2.2) / 1.35, 2.0));
    float3 H_rim_l = normalize(normalize(float3(-0.88, -0.12, 0.46)) + float3(0.0, 0.0, 1.0));
    float3 H_rim_r = normalize(normalize(float3( 0.88,  0.08, 0.47)) + float3(0.0, 0.0, 1.0));
    float3 H_rim_t = normalize(normalize(float3( 0.05, -0.88, 0.47)) + float3(0.0, 0.0, 1.0));
    float side_align = smoothstep(0.35, 0.85, abs(win_grad.x));
    float top_align  = smoothstep(0.35, 0.85, max(-win_grad.y, 0.0));
    float spec_lr = side_align * (
        pow(saturate(dot(N, H_rim_l)), 14.0) * exp(-pow((ndc.y + 0.08) / 0.48, 2.0))
      + pow(saturate(dot(N, H_rim_r)), 14.0) * exp(-pow((ndc.y - 0.12) / 0.48, 2.0)) * 0.72
    );
    float spec_top = top_align * pow(saturate(dot(N, H_rim_t)), 14.0) * exp(-pow((ndc.x - 0.04) / 0.46, 2.0)) * 0.60;
    float rim_vis = saturate((spec_lr + spec_top) * corner_fade);
    float3 rim_col = lerp(float3(0.76, 0.92, 1.00), float3(1.00, 1.00, 1.00), is_light);
    col = screen_blend(col, rim_col, rim_band * rim_vis * c * lerp(0.10, 0.36, is_light));

    return saturate(col);
}

float4 ps_backdrop_blit(VSOut input) : SV_TARGET
{
    float2 p = input.position.xy;

    float win_mask = 1.0;
    float d_win = -1000.0;
    if (window_corner_radius > 0.5)
    {
        float2 win_half = viewport_size * 0.5;
        d_win = sd_rounded_box(p - win_half, win_half, window_corner_radius.xxxx);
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

    float curved_glass = clamp(extra_params.w, 0.0, 1.5);
    float2 sample_uv = apply_curved_display_uv(input.uv, curved_glass);
    float3 sharp_rgb = g_src_tex.Sample(g_linear_sampler, sample_uv).rgb;
    bool opt_unset = (optical_params.x <= 0.001 && optical_params.y <= 0.001 && optical_params.z <= 0.001);
    float sat_boost = opt_unset ? 1.0 : clamp(optical_params.x, 0.70, 1.80);
    float contrast_boost = opt_unset ? 1.0 : clamp(optical_params.z, 0.70, 1.60);
    sharp_rgb = apply_optical_grade(sharp_rgb, sat_boost, contrast_boost);

    if (fluid_params.w > 1.5)
    {
        sharp_rgb = composite_xuan_paper_ink(sharp_rgb, sample_uv, p);
    }

    if (curved_glass > 0.001)
    {
        sharp_rgb = apply_curved_reflective_glass(sharp_rgb, input.uv, p, d_win, curved_glass);
    }

    float alpha = saturate(blur_dir_step.w) * win_mask * hole_keep;
    if (alpha <= 0.0004)
        discard;

    float4 out_pm = float4(sharp_rgb * alpha, alpha);
    return finalize_output(out_pm);
}
