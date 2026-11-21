// Prism-Desk Next-Gen 3D Volumetric Raymarching Aurora + Physical Altitude Spectrum + Hue-Preserving HDR ACES
// 由 glass_backdrop.hlsl 包含（0 额外 DrawCall）：
// - eval_aurora_curtain      : 32 步蓝噪点抖动 3D 体积光线步进极光（100km N2+ 紫红底边 -> 100~250km O I 557.7nm 翡翠青绿 -> 300km+ O I 630nm 暗红/冰紫高空光幕）
// - aurora_aces_tonemap      : 保色相 ACES Filmic 色调映射 + 深邃宇宙黑 #04070D 暗部死锁（高 Kp 磁暴绝不泛白发灰！）
// - composite_aurora_details : HDR 阈值 Halation 光晕溢出 + 针尖星空 + 柔焦散景 + 防色带抖动

struct AuroraPalette
{
    float3 sky_top;
    float3 sky_mid;
    float3 sky_bot;
    float3 c_n2_low; // 底层 (<0.22, ~100km N2+) 高能紫红/品红亮边
    float3 c_edge;   // 中底层 (0.22~0.48, O I 557.7nm) 高能翡翠青绿主光
    float3 c_mid;    // 中上层 (0.48~0.68) 璀璨过渡电光青/钴蓝
    float3 c_o_high; // 顶层 (>0.68, 300km+ O I 630.0nm) 深邃暗红/冰紫高空光幕
    float3 c_spark;  // 褶皱脊线高能电离峰值色
};

AuroraPalette get_aurora_palette(int mood)
{
    AuroraPalette p;
    if (mood == 1)
    {
        // 1 · 深海荧光（DeepOcean）：深海宇宙黑 + 电离紫红底边 -> 生物荧光青绿 -> 湛海钴蓝 -> 深渊靛紫高冠
        p.sky_top  = srgb_to_linear3(float3(0.010, 0.020, 0.044)); // #03050B
        p.sky_mid  = srgb_to_linear3(float3(0.014, 0.030, 0.064));
        p.sky_bot  = srgb_to_linear3(float3(0.018, 0.044, 0.088));
        p.c_n2_low = srgb_to_linear3(float3(0.760, 0.140, 0.980)); // 电离紫品红底边
        p.c_edge   = srgb_to_linear3(float3(0.060, 0.960, 0.855)); // #0FF5DA 生物荧光青
        p.c_mid    = srgb_to_linear3(float3(0.095, 0.420, 0.980)); // 湛海电光钴蓝
        p.c_o_high = srgb_to_linear3(float3(0.380, 0.180, 0.860)); // 深渊靛紫高冠
        p.c_spark  = srgb_to_linear3(float3(0.450, 0.990, 1.000));
    }
    else if (mood == 2)
    {
        // 2 · 鎏金晚霞（SunsetGlow）：深邃暮夜黑紫 + 炽红品红底边 -> 炽暖琥珀金 -> 丝绸玫粉 -> 暮夜绯紫高冠
        p.sky_top  = srgb_to_linear3(float3(0.020, 0.011, 0.038)); // #05030A
        p.sky_mid  = srgb_to_linear3(float3(0.030, 0.015, 0.052));
        p.sky_bot  = srgb_to_linear3(float3(0.048, 0.022, 0.076));
        p.c_n2_low = srgb_to_linear3(float3(1.000, 0.150, 0.440)); // 炽红品红电离底边
        p.c_edge   = srgb_to_linear3(float3(1.000, 0.620, 0.100)); // #FF9E1A 炽暖琥珀金
        p.c_mid    = srgb_to_linear3(float3(1.000, 0.260, 0.540)); // #FF428A 丝绸玫粉
        p.c_o_high = srgb_to_linear3(float3(0.580, 0.120, 0.720)); // 暮夜绯紫高冠
        p.c_spark  = srgb_to_linear3(float3(1.000, 0.860, 0.480));
    }
    else
    {
        // 0 · 午夜北极光（MidnightAurora）：宇宙深黑 #04070D + 100km N2+ 紫红底边 -> 557.7nm 翡翠青绿 -> 630nm 暗红/冰紫高空光幕
        p.sky_top  = srgb_to_linear3(float3(0.0157, 0.0275, 0.0510)); // #04070D 宇宙深黑
        p.sky_mid  = srgb_to_linear3(float3(0.0170, 0.0320, 0.0620));
        p.sky_bot  = srgb_to_linear3(float3(0.0200, 0.0400, 0.0780));
        p.c_n2_low = srgb_to_linear3(float3(0.960, 0.110, 0.580));    // 100km N2+ 鲜明紫红/品红亮边
        p.c_edge   = srgb_to_linear3(float3(0.045, 0.975, 0.620));    // 557.7nm 翡翠青绿
        p.c_mid    = srgb_to_linear3(float3(0.015, 0.800, 0.980));    // 电光极光青
        p.c_o_high = srgb_to_linear3(float3(0.680, 0.100, 0.360));    // 300km+ O I 630nm 深邃暗红/冰紫
        p.c_spark  = srgb_to_linear3(float3(0.460, 1.000, 0.860));
    }
    return p;
}

float aurora_ign(float2 p)
{
    return frac(52.9829189 * frac(dot(p, float2(0.06711056, 0.00583715))));
}

float aurora_hash21(float2 p)
{
    p = frac(p * float2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return frac(p.x * p.y);
}

float2 aurora_hash22(float2 p)
{
    float3 p3 = frac(float3(p.xyx) * float3(0.1031, 0.1030, 0.0973));
    p3 += dot(p3, p3.yzx + 33.33);
    return frac((p3.xx + p3.yz) * p3.zy);
}

float aurora_noise(float2 p)
{
    float2 i = floor(p);
    float2 f = frac(p);
    float2 u = f * f * (3.0 - 2.0 * f);
    float a = aurora_hash21(i);
    float b = aurora_hash21(i + float2(1.0, 0.0));
    float c = aurora_hash21(i + float2(0.0, 1.0));
    float d = aurora_hash21(i + float2(1.0, 1.0));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

// 保色相 ACES Filmic 色调映射（高辐射度 HDR 光脊依然保持翡翠绿/品红/暗红纯正宝石色，绝不泛白发灰！）
float3 aurora_aces_tonemap(float3 x)
{
    x = max(x, 0.0);
    float lum = dot(x, float3(0.2126, 0.7152, 0.0722));
    if (lum <= 0.00001)
        return float3(0.0, 0.0, 0.0);
    // ACES Filmic 亮度曲线
    float mapped_lum = (lum * (2.51 * lum + 0.03)) / (lum * (2.43 * lum + 0.59) + 0.14);
    float3 hue_kept = x * (mapped_lum / lum);
    // 仅在极强辐射核心叠加极克制（8%）白炽高光，绝不吞噬纯正光谱色相
    float3 per_chan = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    float hi_mix = smoothstep(1.25, 3.60, lum) * 0.22;
    return saturate(lerp(hue_kept, per_chan, hi_mix));
}

// 保持高饱和度与纯正色相的 SDR 软压缩（向后兼容非 HDR 场景）
float3 aurora_tonemap_preserve_hue(float3 lin_col)
{
    float lum = dot(lin_col, float3(0.2126, 0.7152, 0.0722));
    float mapped = lum / (1.0 + lum * 0.55);
    float3 col = lin_col * (mapped / max(lum, 0.0001));
    float bloom_white = smoothstep(1.10, 2.60, lum) * 0.08;
    return saturate(col + bloom_white);
}

// 光标靠近光幕时产生切向磁旋涡与轻柔拨开场，卷曲 3D 极光磁力线
float2 apply_aurora_cursor_curl(float2 uv, float aspect, float t, out float cur_energy)
{
    cur_energy = 0.0;
    float attract = clamp(aurora_params.w, 0.0, 1.5);
    float cur_on = step(0.5, curved_params.z) * attract;
    if (cur_on <= 0.001)
        return uv;

    float2 cur_uv = saturate(curved_params.xy);
    float2 d = (uv - cur_uv) * float2(aspect, 1.0);
    float r2 = dot(d, d);
    float env = exp(-r2 * 11.0) * cur_on;

    float theta = (1.24 + 0.18 * sin(t * 1.4)) * env;
    float s = sin(theta);
    float c = cos(theta);
    float2 rot = float2(d.x * c - d.y * s, d.x * s + d.y * c);
    float inv_len = rsqrt(r2 + 0.0004);
    float push = 0.048 * env * exp(-r2 * 5.0);
    float2 curled_d = lerp(d, rot, 0.90) + d * (inv_len * push);

    cur_energy = exp(-r2 * 22.0) * cur_on;
    return cur_uv + curled_d / float2(aspect, 1.0);
}

float aurora_tri(float x)
{
    return saturate(abs(frac(x) - 0.5) * 2.0);
}

float2 aurora_rot2(float2 v, float a)
{
    float s = sin(a);
    float c = cos(a);
    return float2(v.x * c - v.y * s, v.x * s + v.y * c);
}

// 3D 电离层平面丝绸褶皱密度（锐利窄带褶皱 + 清晰垂向磁力线光丝 + 宽阔深黑夜空呼吸谷）
float eval_volumetric_sheet(float2 p, float h, float t, float kp, float audio_p, out float ray_striation)
{
    // 地磁倾角微偏斜，拉开 3D 垂直光幕纵深立体感
    float2 q = p + float2(h * 0.16, -h * 0.10);

    // Curl / 域扭曲：Kp 3 舒缓优雅，Kp 9 剧烈翻卷形成多折 S 型磁暴巨幕；低音鼓点到来实时放大褶皱张力
    float warp_amp = lerp(0.24, 0.62, kp) + audio_p * 0.16;
    float w1 = sin(q.x * 1.75 + t * 0.40 + cos(q.y * 1.45 - t * 0.28)) * warp_amp;
    float w2 = cos(q.y * 2.25 - t * 0.44 + sin(q.x * 1.95 + t * 0.25)) * (warp_amp * 0.58);
    float2 wp = q + float2(w1, w2);

    // 1. 主前幕（锐利收窄的斜贯 S 型丝绸光带，两侧留足深黑夜空）
    float spine1 = wp.y - (1.16 - wp.x * 0.24
                         + sin(wp.x * 1.65 + t * 0.42) * (lerp(0.24, 0.42, kp) + audio_p * 0.08)
                         + cos(wp.x * 3.10 - t * 0.32) * (lerp(0.09, 0.22, kp) + audio_p * 0.05));
    float band1 = exp(-spine1 * spine1 * lerp(28.0, 20.0, kp));

    // 2. 高空第二层远景反向帷幕（与主幕拉开深邃黑夜峡谷，形成真正 3D 景深）
    float2 wp2 = aurora_rot2(wp + float2(0.32 * sin(t * 0.20), -0.82), 0.22);
    float spine2 = wp2.y - (1.42 + wp2.x * 0.18 + sin(wp2.x * 2.10 - t * 0.48 + 2.1) * (lerp(0.20, 0.38, kp) + audio_p * 0.06));
    float band2 = exp(-spine2 * spine2 * lerp(34.0, 24.0, kp)) * (lerp(0.45, 0.85, kp) + audio_p * 0.14);

    // 3. 超级磁暴副幕（仅在 Kp > 0.40 时逐渐涌现，Kp 9 形成三层立体翻涌奇观）
    float spine3 = (wp.y - 0.64) + sin(wp.x * 2.65 + t * 0.74 + w1 * 1.6) * 0.26;
    float band3 = exp(-spine3 * spine3 * 28.0) * smoothstep(0.32, 0.96, kp) * 0.72;

    // 清晰锐利的垂向磁力线光丝（在 32 步立体积分中自然聚合成纤毫毕现的垂直光柱，鼓点瞬间跃动增强！）
    float ray_u = wp.x * 6.8 + wp.y * 2.6 + w1 * 2.8;
    float r_broad = aurora_tri(ray_u * 0.45 + t * 0.10);
    float r_fine  = aurora_tri(ray_u * 1.45 - t * 0.18 + w2 * 0.90);
    float r_spark = pow(saturate(r_broad * 0.50 + r_fine * 0.55), 2.55);
    ray_striation = lerp(0.14, 1.95 + audio_p * 0.52, r_spark);

    // 丝绸折痕明暗对比，留出暗谷透出宇宙深黑
    float pleat_mod = 0.42 + 0.58 * pow(0.5 + 0.5 * sin(wp.x * 4.2 + wp.y * 2.4 - t * 0.80 + h * 1.2), 1.4);
    return (band1 + band2 + band3) * ray_striation * pleat_mod;
}

// 真实物理海拔三段光谱积分（100km N2+ 紫红底边 -> 100~250km O I 557.7nm 翡翠青绿 -> 300km+ O I 630nm 暗红/冰紫）
float3 eval_altitude_spectrum(float h, float kp, float striation, AuroraPalette pal)
{
    // 底层 (< 0.22, ~100km 氮分子 N2+): 锐利高能紫红/品红电离亮边
    float n2_w = (1.0 - smoothstep(0.05, 0.22, h)) * lerp(0.55, 1.18, kp);
    // 中层 (0.22 ~ 0.68, 100~250km 氧原子 557.7nm): 饱满高纯度翡翠青绿 -> 电光青（超级磁暴核心主旋律！）
    float o557_t = smoothstep(0.24, 0.64, h);
    float3 mid_col = lerp(pal.c_edge, pal.c_mid, o557_t) * lerp(1.05, 1.38, kp);
    // 顶层 (> 0.68, 300km+ 氧原子 630.0nm): 深邃暗绯红/冰紫高空光幕（克制不过度发粉）
    float o630_w = smoothstep(0.66, 0.92, h) * lerp(0.55, 1.02, kp);

    float3 col = lerp(mid_col, pal.c_n2_low * 1.15, saturate(n2_w * 0.90));
    col = lerp(col, pal.c_o_high * 0.95, saturate(o630_w * 0.88));
    col = lerp(col, pal.c_spark, saturate((striation - 1.45) * 0.22) * (1.0 - o630_w * 0.75));
    return col;
}

// 主场景生成器：32 步蓝噪点抖动 3D 体积光线步进极光（支持真 HDR RGBA16F 无截断输出）
float3 eval_aurora_curtain(float2 uv, float aspect, float2 pixel_pos)
{
    float strength = clamp(aurora_params.x, 0.0, 1.5);
    int mood = (int)round(clamp(aurora_params.y, 0.0, 2.0));
    float speed = clamp(aurora_params.z, 0.0, 4.0);
    float kp = clamp(aurora_extra.x, 0.0, 1.0);
    bool is_hdr = (aurora_extra.y > 0.5);
    float audio_p = clamp(aurora_extra.w, 0.0, 2.0);
    float t = curved_params.w * speed * lerp(0.55, 1.05, kp);

    AuroraPalette pal = get_aurora_palette(mood);

    // 1. 深邃宇宙黑夜底色（死锁 #04070D 深邃夜幕，衬托三层光谱体积极光与卡片对比度）
    float sky_y = saturate(uv.y);
    float3 sky = (sky_y < 0.55)
        ? lerp(pal.sky_top, pal.sky_mid, smoothstep(0.0, 0.55, sky_y))
        : lerp(pal.sky_mid, pal.sky_bot, smoothstep(0.55, 1.0, sky_y));
    if (is_hdr)
    {
        sky *= 0.72;
    }

    // 2. 鼠标实时磁旋涡扭曲
    float cur_energy = 0.0;
    float2 wuv = apply_aurora_cursor_curl(uv, aspect, t, cur_energy);

    // 3. 构造 3D 仰望极地电离层视线
    float2 cam_xy = float2((wuv.x - 0.5) * aspect, 0.5 - wuv.y);
    float3 rd = normalize(float3(cam_xy.x * 1.15, 0.36 + (1.0 - wuv.y) * 0.84, 0.84));

    // 4. 32 步蓝噪点（IGN）抖动 3D 体积光线步进积分
    const int STEPS = 32;
    float jitter = aurora_ign(pixel_pos);
    float3 vol_accum = float3(0.0, 0.0, 0.0);
    float transmittance = 1.0;

    [loop]
    for (int i = 0; i < STEPS; ++i)
    {
        float h = ((float)i + jitter) / (float)STEPS; // 0 = 100km 底层, 1 = 350km 高空顶冠
        float alt = 0.58 + h * lerp(1.05, 1.42, kp);
        float dist = alt / max(rd.y, 0.18);
        float2 p3d = rd.xz * dist;

        float striation = 1.0;
        float density = eval_volumetric_sheet(p3d, h, t, kp, audio_p, striation);

        // 物理海拔发光权重：100km N2+ 锐利亮边、中层翡翠主光、300km+ O I 630nm 暗红高冠
        float bottom_cut = smoothstep(0.0, 0.08, h);
        float top_fade = pow(1.0 - h, lerp(1.55, 1.15, kp));
        float lower_rim_boost = exp(-pow((h - 0.10) / 0.060, 2.0)) * (lerp(0.78, 1.48, kp) + audio_p * 0.34);
        float mid_emerald_boost = exp(-pow((h - 0.40) / 0.18, 2.0)) * lerp(0.45, 0.95, kp);
        float upper_crown_boost = exp(-pow((h - 0.80) / 0.14, 2.0)) * lerp(0.24, 0.72, kp);
        float vert_weight = bottom_cut * (top_fade * 0.72 + lower_rim_boost + mid_emerald_boost + upper_crown_boost);

        // 远景大气消光 + 顶栏微克制压暗（保证左上标题在 Kp 9 下依然清晰锐利！）
        float horizon_fade = exp(-max(dist - 0.90, 0.0) * 0.56);
        float step_d = density * vert_weight * horizon_fade * (1.0 / (float)STEPS);

        float3 emit_col = eval_altitude_spectrum(h, kp, striation, pal);
        vol_accum += emit_col * (step_d * transmittance * lerp(2.10, 3.15, kp));
        transmittance *= exp(-step_d * 1.55);
    }

    // 5. 鼠标磁旋涡追光辉光
    if (cur_energy > 0.001)
    {
        float3 cur_tint = lerp(pal.c_edge, pal.c_n2_low, 0.30 + 0.40 * kp);
        vol_accum += cur_tint * (cur_energy * lerp(0.32, 0.58, kp));
    }

    // 暗角收拢边缘 + 顶部标题区轻柔减光，稳稳托起深黑夜幕景深与标题可读性
    float2 vig_d = (uv - 0.5) * float2(1.12, 1.06);
    float vig = 1.0 - saturate(dot(vig_d, vig_d) * 0.44);
    float top_guard = lerp(0.58, 1.0, smoothstep(0.0, 0.15, uv.y));

    if (is_hdr)
    {
        // 精准校准真 HDR 浮点辐射度直出 RGBA16F（低音鼓点到来瞬态提振辐射度，绝不过曝发白！）
        float hdr_gain = lerp(1.05, 1.38, kp) * (1.0 + audio_p * 0.28) * strength * top_guard;
        float3 hdr_col = sky + vol_accum * (hdr_gain * lerp(0.55, 1.05, vig));
        return max(hdr_col, 0.0);
    }

    // SDR 向后兼容路径
    float3 col = sky + vol_accum * (1.02 * (1.0 + audio_p * 0.24) * strength);
    col = aurora_tonemap_preserve_hue(col);
    col *= lerp(0.68, 1.06, vig);

    float n1 = aurora_ign(pixel_pos);
    float n2 = aurora_ign(pixel_pos + float2(17.0, 31.0));
    return saturate(col + (n1 + n2 - 1.0) * (1.1 / 255.0));
}

// 程序化单层微星尘（针尖清脆星点 / 缓慢上浮呼吸光尘）
float3 eval_stardust_layer(
    float2 uv,
    float aspect,
    float grid_y,
    float density_thresh,
    float star_radius,
    float drift_y,
    float t,
    float seed,
    float3 tint_a,
    float3 tint_b)
{
    float2 p = float2(uv.x * aspect, uv.y + drift_y * t) * grid_y + seed * 19.37;
    float2 cell = floor(p);
    float2 local = frac(p) - 0.5;

    float2 rnd = aurora_hash22(cell + seed * 7.13);
    float keep = step(density_thresh, rnd.x);
    if (keep < 0.5)
        return float3(0.0, 0.0, 0.0);

    float2 jitter = (aurora_hash22(cell + float2(13.7, 29.1) + seed) - 0.5) * 0.72;
    float2 d = local - jitter;
    float dist = length(d);

    float size = star_radius * lerp(0.58, 1.30, rnd.y);
    float core = exp(-pow(dist / max(size, 0.003), 2.0) * 3.8);
    float halo = exp(-pow(dist / max(size * 2.5, 0.01), 2.0) * 2.4) * 0.18;

    float twinkle = 0.46 + 0.54 * sin(t * lerp(1.5, 3.8, rnd.y) + rnd.x * 47.0 + rnd.y * 19.0);
    float3 star_col = lerp(tint_a, tint_b, rnd.y);
    return star_col * ((core + halo) * twinkle);
}

// 柔焦彩色散景光斑（7 颗克制漂浮光斑，增强景深）
float3 eval_aurora_bokeh(float2 uv, float aspect, float t, AuroraPalette pal)
{
    float3 acc = float3(0.0, 0.0, 0.0);
    static const float4 BOKEH_CFG[7] = {
        float4(0.08, 0.14, 0.030, 0.0),
        float4(0.92, 0.18, 0.038, 1.3),
        float4(0.18, 0.86, 0.028, 2.5),
        float4(0.84, 0.88, 0.036, 3.8),
        float4(0.49, 0.09, 0.024, 5.0),
        float4(0.95, 0.54, 0.032, 6.2),
        float4(0.04, 0.52, 0.026, 4.1)
    };

    [unroll]
    for (int i = 0; i < 7; ++i)
    {
        float4 cfg = BOKEH_CFG[i];
        float ph = cfg.w;
        float2 center = float2(
            cfg.x + 0.028 * sin(t * 0.34 + ph),
            frac(cfg.y - t * 0.008 + 0.022 * cos(t * 0.28 + ph * 1.3))
        );
        float2 d = (uv - center) * float2(aspect, 1.0);
        float r = length(d) / cfg.z;
        float disc = (1.0 - smoothstep(0.60, 1.06, r)) * 0.46;
        float ring = exp(-pow((r - 0.85) / 0.16, 2.0)) * 0.42;
        float pulse = 0.58 + 0.42 * sin(t * 0.95 + ph * 2.1);

        float3 b_col = (i == 0 || i == 3 || i == 6) ? pal.c_edge : ((i == 1 || i == 4) ? pal.c_n2_low : pal.c_o_high);
        acc += b_col * ((disc + ring) * pulse * 0.09);
    }
    return acc;
}

// 全分辨率叠加层（ps_backdrop_blit 调用：HDR 阈值 Halation 光晕 + 保色相 ACES + 深空星尘 + 防色带抖动）
float3 composite_aurora_details(float3 base_rgb, float3 blur_hdr_rgb, float2 uv, float2 pixel_pos, float sat_boost, float contrast_boost)
{
    float strength = clamp(aurora_params.x, 0.0, 1.5);
    int mood = (int)round(clamp(aurora_params.y, 0.0, 2.0));
    float speed = clamp(aurora_params.z, 0.0, 4.0);
    float kp = clamp(aurora_extra.x, 0.0, 1.0);
    bool is_hdr = (aurora_extra.y > 0.5);
    float audio_p = clamp(aurora_extra.w, 0.0, 2.0);
    float aspect = clamp(extra_params.y, 0.5, 3.0);
    float t = curved_params.w * speed * 0.62;

    AuroraPalette pal = get_aurora_palette(mood);

    float cur_energy = 0.0;
    float2 wuv = apply_aurora_cursor_curl(uv, aspect, t, cur_energy);

    // 1. 针尖清澈星空（深黑夜空处最清澈，光幕处自然柔隐）
    float base_lum = dot(base_rgb, float3(0.2126, 0.7152, 0.0722));
    float sky_vis = lerp(0.18, 1.25, saturate(1.0 - base_lum * 1.85));
    float3 stars_far = eval_stardust_layer(
        uv, aspect, 48.0, 0.83, 0.032, 0.0, t, 1.3,
        float3(0.94, 0.97, 1.00), lerp(float3(1.0, 1.0, 1.0), pal.c_spark, 0.50)
    );
    float3 dust_float = eval_stardust_layer(
        uv + float2(sin(t * 0.16) * 0.008, 0.0), aspect, 18.0, 0.89, 0.048, 0.012, t, 5.7,
        pal.c_edge, pal.c_n2_low
    );

    float3 col = base_rgb;
    if (is_hdr)
    {
        // 真 HDR 阈值 Halation 光晕溢出（低音鼓点到来时增强光晕外溢与紫红/翠绿边缘微色散，绝不雾化深黑夜空！）
        float3 hdr_bloom = max(blur_hdr_rgb - float3(0.72, 0.72, 0.72), 0.0);
        float3 halation = hdr_bloom * (lerp(0.26, 0.44, kp) + audio_p * 0.16);
        float edge_r = saturate(length((uv - 0.5) * float2(aspect, 1.0)) * 1.15);
        float3 beat_chroma = lerp(pal.c_edge, pal.c_n2_low, smoothstep(0.32, 0.84, uv.x))
            * (dot(hdr_bloom, float3(0.33, 0.33, 0.34)) * audio_p * 0.18 * (0.35 + 0.65 * edge_r));
        col = max(col, 0.0) + (halation + beat_chroma) * saturate(strength);

        col += (stars_far * 0.95 * sky_vis + dust_float * 0.28) * saturate(strength);
        col += eval_aurora_bokeh(uv, aspect, t, pal) * (0.55 * saturate(strength));

        if (cur_energy > 0.001)
        {
            float2 d_cur = (uv - saturate(curved_params.xy)) * float2(aspect, 1.0);
            float r_cur = length(d_cur);
            float swirl_ring = exp(-pow((r_cur - 0.068) / 0.025, 2.0)) * step(0.5, curved_params.z) * clamp(aurora_params.w, 0.0, 1.5);
            col += lerp(pal.c_spark, pal.c_n2_low, 0.35 + 0.30 * kp) * (cur_energy * 0.22 + swirl_ring * 0.20);
        }

        // 保色相 ACES Filmic 色调映射 + 深邃宇宙黑 #04070D 暗部死锁
        col = aurora_aces_tonemap(col);
        float3 cosmic_floor = srgb_to_linear3(float3(0.0157, 0.0275, 0.0510));
        col = max(col, cosmic_floor * 0.75);
        float lum_post = dot(col, float3(0.2126, 0.7152, 0.0722));
        float grade_mask = smoothstep(0.015, 0.16, lum_post);
        float eff_sat = lerp(1.0, clamp(sat_boost, 0.95, 1.38), grade_mask);
        col = saturate(lerp(lum_post.xxx, col, eff_sat));
    }
    else
    {
        col = apply_optical_grade(col, sat_boost, contrast_boost);
        col += (stars_far * 0.92 * sky_vis + dust_float * 0.42) * saturate(strength);
        float3 bokeh = eval_aurora_bokeh(uv, aspect, t, pal);
        col = screen_blend(col, bokeh, 0.82 * saturate(strength));
        if (cur_energy > 0.001)
        {
            float2 d_cur = (uv - saturate(curved_params.xy)) * float2(aspect, 1.0);
            float r_cur = length(d_cur);
            float swirl_ring = exp(-pow((r_cur - 0.072) / 0.028, 2.0)) * step(0.5, curved_params.z) * clamp(aurora_params.w, 0.0, 1.5);
            col = screen_blend(col, lerp(pal.c_spark, pal.c_edge, 0.45), cur_energy * 0.24 + swirl_ring * 0.18);
        }
    }

    float n1 = aurora_ign(pixel_pos);
    float n2 = aurora_ign(pixel_pos + float2(23.0, 41.0));
    col = saturate(col + (n1 + n2 - 1.0) * (1.20 / 255.0));
    return col;
}
