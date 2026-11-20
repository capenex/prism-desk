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

float4 ps_backdrop_gen(VSOut input) : SV_TARGET
{
    float2 uv = saturate(input.uv);
    float aspect = clamp(extra_params.y, 0.5, 3.0);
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

float3 apply_curved_reflective_glass(float3 col, float2 uv, float2 p, float d_win, float curved)
{
    float c = clamp(curved, 0.0, 1.5);
    float c_sat = saturate(c);
    float2 ndc = uv * 2.0 - 1.0;
    float aspect = clamp(extra_params.y, 0.5, 3.0);

    float3 base_avg = 0.5 * (base_top.rgb + base_bottom.rgb);
    float base_lum = dot(base_avg, float3(0.2126, 0.7152, 0.0722));
    float is_light = smoothstep(0.14, 0.36, base_lum);

    // 与 apply_curved_display_uv 同源的 2.5D 瀑布屏凸面玻璃几何与解析 3D 法线
    float ex = saturate((abs(ndc.x) - 0.66) / 0.34);
    float ey = saturate((abs(ndc.y) - 0.78) / 0.22);
    float wx = pow(ex, 2.75);
    float wy = pow(ey, 2.75);

    float slope_x = sign(ndc.x) * (0.055 + 1.52 * pow(ex, 1.80)) * c;
    float slope_y = sign(ndc.y) * (0.038 + 0.96 * pow(ey, 1.80)) * c;
    float3 N = normalize(float3(slope_x, slope_y, 1.0));
    float ndotv = N.z; // 物理视线余弦 dot(N, V)：中央 ~1.0，弧面最外缘 ~0.53

    // 1. 物理弧面背光景深压暗（边缘随弧面向后自然沉暗，深邃黑曜石 / 清透冰蓝层次，杜绝灰白泛光）
    float roll_factor = saturate(1.0 - ndotv);
    float dark_roll = pow(ndotv, lerp(1.0, 2.65, c_sat));
    float3 dark_shade = lerp(float3(0.83, 0.91, 1.0), float3(1.0, 1.0, 1.0), ndotv) * dark_roll;
    float3 light_shade = lerp(float3(1.0, 1.0, 1.0), float3(0.65, 0.76, 0.92), saturate(roll_factor * 1.85) * c_sat);
    col *= lerp(dark_shade, light_shade, is_light);

    // 2. 极克制、锐利顺滑的抛光玻璃釉面斜向微反光（窄光带低透明，遇弧边顺曲率折弯，绝不泛白起雾）
    float curve_hook = (wx * 0.28 - wy * 0.08 + ndc.x * ndc.x * 0.04) * c;
    float diag = ndc.x * 0.56 + ndc.y * 0.83 - curve_hook;
    float glaze_core = exp(-pow((diag + 0.18) / 0.082, 2.0));
    float glaze_sub = exp(-pow((diag - 0.24) / 0.036, 2.0)) * 0.45;
    float glaze_env = smoothstep(0.65, -0.65, ndc.y) * (1.0 - roll_factor * 0.82);
    float glaze_energy = (glaze_core + glaze_sub) * glaze_env * c;
    float3 glaze_tint = lerp(float3(0.74, 0.89, 1.00), float3(1.00, 1.00, 1.00), is_light);
    col = screen_blend(col, glaze_tint, glaze_energy * lerp(0.020, 0.090, is_light));

    // 3. 鼠标随动 3D 曲面追光（紧凑小面积高光，沿真实 2.5D 法线移动，不泛白雾）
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
        float spec_sum = (spec_soft * 0.015 + spec_core * 0.024) * c;
        float3 spec_col = lerp(float3(0.70, 0.90, 1.00), float3(1.00, 1.00, 0.99), is_light);
        col = screen_blend(col, spec_col, spec_sum * lerp(1.0, 3.2, is_light));
    }

    // 4. 弧肩外侧真实跌落景深 + 最外缘 ~1.5px 暗色玻璃厚度切边 + 刀锋级弧肩反光丝线（宽 2~4px，非对称自然渐隐）
    float inner_d = (window_corner_radius > 0.5)
        ? max(-d_win, 0.0)
        : min(min(p.x, viewport_size.x - p.x), min(p.y, viewport_size.y - p.y));

    float shoulder_pos = clamp(min(viewport_size.x, viewport_size.y) * 0.0145, 9.0, 14.0);
    // 弧肩外侧（距边缘 0..13px）顺曲面陡落形成的柔和深层阴影，凸显 2.5D 弧面立体隆起感
    float outer_drop = smoothstep(shoulder_pos + 2.0, 1.5, inner_d);
    float3 dark_drop_mul = lerp(float3(1.0, 1.0, 1.0), float3(0.76, 0.82, 0.90), outer_drop * outer_drop * c_sat);
    float3 light_drop_mul = lerp(float3(1.0, 1.0, 1.0), float3(0.84, 0.89, 0.96), outer_drop * outer_drop * c_sat);
    col *= lerp(dark_drop_mul, light_drop_mul, is_light);

    // 最外缘 ~1.5px 暗色玻璃厚度切边（物理全内反射暗边，彻底取代发白外框）
    float edge_cut = saturate(1.0 - inner_d / 1.9);
    float edge_cut2 = edge_cut * edge_cut;
    float3 dark_cut_mul = lerp(float3(1.0, 1.0, 1.0), float3(0.22, 0.28, 0.38), edge_cut2 * c_sat);
    float3 light_cut_mul = lerp(float3(1.0, 1.0, 1.0), float3(0.52, 0.64, 0.80), edge_cut2 * c_sat);
    col *= lerp(dark_cut_mul, light_cut_mul, is_light);

    // 刀锋级弧肩高光丝线：精准落于曲面转折弧肩，线宽 ~2.5~3.5px，由真实 3D 法线与棚拍主/辅光非对称驱动
    float sd = inner_d - shoulder_pos;
    float shoulder_razor = exp(-pow(sd / 1.20, 2.0)) * 0.86
                         + exp(-pow(sd / 2.35, 2.0)) * 0.14;

    float3 H_left  = normalize(normalize(float3(-0.92, -0.24, 0.30)) + float3(0.0, 0.0, 1.0));
    float3 H_right = normalize(normalize(float3( 0.92, -0.10, 0.37)) + float3(0.0, 0.0, 1.0));
    float3 H_top   = normalize(normalize(float3(-0.20, -0.86, 0.47)) + float3(0.0, 0.0, 1.0));
    float spec_l = pow(saturate(dot(N, H_left)),  10.0) * smoothstep(0.02, -0.18, ndc.x);
    float spec_r = pow(saturate(dot(N, H_right)), 11.0) * smoothstep(-0.02, 0.18, ndc.x) * 0.74;
    float spec_t = pow(saturate(dot(N, H_top)),   10.0) * smoothstep(0.02, -0.18, ndc.y) * 0.56;

    // 沿左右弧边与顶弧自然渐隐，绝不形成生硬的封闭内描边框
    float left_taper  = exp(-pow((ndc.y + 0.22) / 0.54, 2.0));
    float right_taper = exp(-pow((ndc.y - 0.08) / 0.52, 2.0));
    float top_taper   = exp(-pow((ndc.x + 0.18) / 0.52, 2.0));
    float side_band   = smoothstep(0.74, 0.95, abs(ndc.x));
    float top_band    = smoothstep(0.80, 0.96, -ndc.y);
    float shoulder_vis = saturate(
        side_band * (spec_l * left_taper + spec_r * right_taper) * 1.65
      + top_band * spec_t * top_taper * 1.25
    );

    float3 shoulder_col = lerp(float3(0.78, 0.93, 1.00), float3(1.00, 1.00, 1.00), is_light);
    float shoulder_amt = shoulder_razor * shoulder_vis * c * lerp(0.24, 0.72, is_light);
    col = screen_blend(col, shoulder_col, shoulder_amt);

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
