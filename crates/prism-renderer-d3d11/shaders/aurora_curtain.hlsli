// Prism-Desk Pure-GPU Aurora Curtain, Vertical Ray Striations, Interactive Curl Swirl & Stardust Bokeh
// 由 glass_backdrop.hlsl 包含（0 额外 DrawCall）：
// - eval_aurora_curtain      : 在 ps_backdrop_gen 中生成深邃极夜黑幕（保留 ~40% 呼吸暗部）+ 两层高对比 S 型 Domain-Warped 丝绸极光帷幕 + 清晰垂向光丝射线 + 鼠标磁旋涡
// - composite_aurora_details : 在全分辨率 ps_backdrop_blit 中叠加锐利冰岛极光微光丝、两层针尖微星尘与漂浮微光、柔焦散景光点与三角波防色带抖动

struct AuroraPalette
{
    float3 sky_top;
    float3 sky_mid;
    float3 sky_bot;
    float3 c_edge;  // 帷幕底缘高能电离主光色
    float3 c_mid;   // 帷幕中段璀璨过渡光色
    float3 c_crown; // 帷幕顶冠羽化空灵光色
    float3 c_spark; // 褶皱脊线峰值高光与星尘提亮色
};

AuroraPalette get_aurora_palette(int mood)
{
    AuroraPalette p;
    if (mood == 1)
    {
        // 1 · 深海荧光（DeepOcean）：深海黑靛底 + 生物荧光青 #14F1D9 -> 湛海钴蓝 #2563EB -> 星海靛蓝 #6366F1
        p.sky_top = srgb_to_linear3(float3(0.012, 0.031, 0.078)); // #030814
        p.sky_mid = srgb_to_linear3(float3(0.016, 0.052, 0.114)); // #040D1D
        p.sky_bot = srgb_to_linear3(float3(0.024, 0.078, 0.157)); // #061428
        p.c_edge  = srgb_to_linear3(float3(0.078, 0.945, 0.851)); // #14F1D9 生物荧光青
        p.c_mid   = srgb_to_linear3(float3(0.145, 0.388, 0.922)); // #2563EB 湛海钴蓝
        p.c_crown = srgb_to_linear3(float3(0.388, 0.400, 0.945)); // #6366F1 星海靛蓝
        p.c_spark = srgb_to_linear3(float3(0.460, 0.975, 0.990)); // 冰晶荧光亮青
    }
    else if (mood == 2)
    {
        // 2 · 鎏金晚霞（SunsetGlow）：深邃暮夜紫黑底 + 炽暖琥珀金 #FF9F1C -> 丝绸玫粉 #FF4D8D -> 梦幻紫罗兰 #A855F7
        p.sky_top = srgb_to_linear3(float3(0.043, 0.024, 0.078)); // #0B0614
        p.sky_mid = srgb_to_linear3(float3(0.055, 0.028, 0.094)); // #0E0718
        p.sky_bot = srgb_to_linear3(float3(0.090, 0.043, 0.133)); // #170B22
        p.c_edge  = srgb_to_linear3(float3(1.000, 0.624, 0.110)); // #FF9F1C 炽暖琥珀金
        p.c_mid   = srgb_to_linear3(float3(1.000, 0.302, 0.553)); // #FF4D8D 丝绸玫粉
        p.c_crown = srgb_to_linear3(float3(0.659, 0.333, 0.969)); // #A855F7 梦幻紫罗兰
        p.c_spark = srgb_to_linear3(float3(1.000, 0.860, 0.500)); // 鎏金香槟高光
    }
    else
    {
        // 0 · 午夜北极光（MidnightAurora）：极夜黑蓝底 + 翡翠青绿 #10F5A8 -> 电光极光青 #00D8FF -> 冰川星紫 #8B5CF6
        p.sky_top = srgb_to_linear3(float3(0.016, 0.027, 0.071)); // #040712
        p.sky_mid = srgb_to_linear3(float3(0.020, 0.044, 0.098)); // #050B19
        p.sky_bot = srgb_to_linear3(float3(0.027, 0.063, 0.133)); // #071022
        p.c_edge  = srgb_to_linear3(float3(0.063, 0.961, 0.659)); // #10F5A8 翡翠青绿
        p.c_mid   = srgb_to_linear3(float3(0.000, 0.847, 1.000)); // #00D8FF 电光极光青
        p.c_crown = srgb_to_linear3(float3(0.545, 0.361, 0.965)); // #8B5CF6 冰川星紫
        p.c_spark = srgb_to_linear3(float3(0.520, 1.000, 0.900)); // 极光冰薄荷高光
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

// 光标靠近光幕时产生切向磁旋涡与轻柔拨开场，卷曲丝绸极光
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
    float env = exp(-r2 * 10.5) * cur_on;

    float theta = (1.32 + 0.18 * sin(t * 1.4)) * env;
    float s = sin(theta);
    float c = cos(theta);
    float2 rot = float2(d.x * c - d.y * s, d.x * s + d.y * c);
    float inv_len = rsqrt(r2 + 0.0004);
    float push = 0.056 * env * exp(-r2 * 4.8);
    float2 curled_d = lerp(d, rot, 0.90) + d * (inv_len * push);

    cur_energy = exp(-r2 * 22.0) * cur_on;
    return cur_uv + curled_d / float2(aspect, 1.0);
}

// 统一计算帷幕底缘曲线高度与域扭曲量（供 ps_backdrop_gen 与 ps_backdrop_blit 精确对齐）
void eval_curtain_spine(
    float2 wuv,
    float t,
    float y_base,
    float slope,
    float amp_a,
    float freq_a,
    float amp_b,
    float freq_b,
    float seed,
    out float ridge_y,
    out float fold1,
    out float fold2)
{
    fold1 = aurora_noise(float2(wuv.x * 2.45 + t * 0.22 + seed, wuv.y * 1.35 - t * 0.11));
    fold2 = aurora_noise(float2(wuv.x * 5.10 - t * 0.34 + fold1 * 1.65, wuv.y * 2.10 + t * 0.15 + seed * 1.7));

    ridge_y = y_base
        + (wuv.x - 0.5) * slope
        + sin(wuv.x * freq_a + t * 0.44 + seed * 2.3 + fold1 * 2.15) * amp_a
        + cos(wuv.x * freq_b - t * 0.31 + seed * 4.1 + fold2 * 1.45) * amp_b;
}

// 单层高对比 Domain-Warped 丝绸极光帷幕 + 清晰垂向极光光丝射线
float3 eval_single_curtain(
    float2 wuv,
    float t,
    float y_base,
    float slope,
    float amp_a,
    float freq_a,
    float amp_b,
    float freq_b,
    float height_up,
    float sharp_dn,
    float ray_scale,
    float seed,
    float3 c_edge,
    float3 c_mid,
    float3 c_crown,
    float3 c_spark)
{
    float ridge_y, fold1, fold2;
    eval_curtain_spine(wuv, t, y_base, slope, amp_a, freq_a, amp_b, freq_b, seed, ridge_y, fold1, fold2);

    // dy > 0：位于发光底缘之上，拉出垂向光丝；dy < 0：底缘陡峭收束入深邃极夜暗部
    float dy = ridge_y - wuv.y;
    float neg_dy = max(-dy, 0.0);
    float pos_dy = max(dy, 0.0);

    float lower_falloff = exp(-neg_dy * neg_dy * sharp_dn);
    float upper_falloff = exp(-pos_dy / max(height_up, 0.05));
    float curtain_env = (dy >= 0.0) ? upper_falloff : lower_falloff;

    // 清晰立体的垂向极光光丝射线（高对比宽光柱 + 锐利细光丝，留出暗谷透出深黑夜空）
    float ray_coord = wuv.x * ray_scale + dy * 1.65 + fold1 * 2.40;
    float pleat_broad = 0.50 + 0.50 * sin(ray_coord * 1.12 + t * 0.72 + fold2 * 2.85);
    float ray_mid     = 0.50 + 0.50 * sin(ray_coord * 2.95 - t * 1.32 + seed * 3.1);
    float ray_fine    = aurora_noise(float2(ray_coord * 2.55, wuv.y * 1.10 - t * 0.44 + seed));
    float ray_mix     = saturate(pleat_broad * 0.48 + ray_mid * 0.30 + ray_fine * 0.36);
    float striation   = lerp(0.08, 1.72, pow(ray_mix, 2.05));

    // 底缘高能电离丝绸亮带（锐利收边、沿 S 褶皱闪耀）
    float bright_rim = exp(-pow((dy - 0.011) / 0.025, 2.0)) * (0.48 + 0.88 * pow(pleat_broad, 1.35));

    // 真实极光高度色阶：底缘高能电离主光 -> 中段过渡光 -> 高空羽冠
    float h_t = saturate(pos_dy / max(height_up * 1.25, 0.08));
    float3 band_col = lerp(c_edge, c_mid, smoothstep(0.02, 0.36, h_t));
    band_col = lerp(band_col, c_crown, smoothstep(0.32, 0.86, h_t));
    band_col = lerp(band_col, c_spark, saturate(bright_rim * 0.44));

    // 横向优雅渐隐包络，留出四角深黑呼吸暗部
    float edge_breath = smoothstep(-0.08, 0.16, wuv.x) * smoothstep(1.08, 0.84, wuv.x);
    float energy = curtain_env * (striation * 0.72 + bright_rim * 1.15) * lerp(0.55, 1.08, edge_breath);
    return band_col * energy;
}

// 保持高饱和度与纯正色相的亮度软压缩（告别发灰发闷）
float3 aurora_tonemap_preserve_hue(float3 lin_col)
{
    float lum = dot(lin_col, float3(0.2126, 0.7152, 0.0722));
    float mapped = lum / (1.0 + lum * 0.52);
    float3 col = lin_col * (mapped / max(lum, 0.0001));
    float bloom_white = smoothstep(0.95, 2.40, lum) * 0.10;
    return saturate(col + bloom_white);
}

// 主场景生成器（ps_backdrop_gen 调用，同时驱动毛玻璃后景透光与主画布底色）
float3 eval_aurora_curtain(float2 uv, float aspect, float2 pixel_pos)
{
    float strength = clamp(aurora_params.x, 0.0, 1.5);
    int mood = (int)round(clamp(aurora_params.y, 0.0, 2.0));
    float speed = clamp(aurora_params.z, 0.0, 4.0);
    float t = curved_params.w * speed * 0.62;

    AuroraPalette pal = get_aurora_palette(mood);

    // 1. 深邃极夜黑蓝 / 暮夜墨靛真空底色（稳稳占住 ~40% 呼吸暗部，把高饱和丝绸光幕衬得耀眼通透）
    float sky_y = saturate(uv.y);
    float3 sky = (sky_y < 0.58)
        ? lerp(pal.sky_top, pal.sky_mid, smoothstep(0.0, 0.58, sky_y))
        : lerp(pal.sky_mid, pal.sky_bot, smoothstep(0.58, 1.0, sky_y));

    // 2. 鼠标实时拨动磁旋涡场
    float cur_energy = 0.0;
    float2 wuv = apply_aurora_cursor_curl(uv, aspect, t, cur_energy);

    // 3. 主前景冰岛丝绸极光帷幕（斜贯画面的 S 型璀璨光带：底边锐利发光、向上拉出修长垂向光丝）
    float3 curtain1 = eval_single_curtain(
        wuv, t,
        0.64, -0.34,
        0.105, 4.4,
        0.044, 7.8,
        0.24, 480.0, 18.5, 0.7,
        pal.c_edge, pal.c_mid, pal.c_crown, pal.c_spark
    );

    // 4. 高空第二层反向翻卷光幕（与主幕拉开暗夜深谷，形成双层立体极光天幕）
    float3 curtain2 = eval_single_curtain(
        wuv + float2(0.025 * sin(t * 0.24), 0.0), t * 0.85 + 2.1,
        0.27, 0.18,
        0.068, 3.9,
        0.028, 7.1,
        0.17, 520.0, 22.0, 3.4,
        lerp(pal.c_mid, pal.c_edge, 0.30), pal.c_crown, pal.c_mid, pal.c_spark
    );

    // 5. 极克制的右下角远景丝绸微澜（只轻抚底边，绝不吞噬深黑夜空）
    float3 curtain3 = eval_single_curtain(
        wuv, t * 0.72 + 4.4,
        0.95, -0.14,
        0.048, 3.4,
        0.020, 6.2,
        0.13, 380.0, 14.0, 6.2,
        pal.c_edge, pal.c_mid, pal.c_crown, pal.c_spark
    );

    float3 aurora_light = curtain1 * 1.14 + curtain2 * 0.68 + curtain3 * 0.34;

    // 6. 鼠标磁旋涡追光辉光（鼠标激活时在旋涡核心点亮柔和极光晕）
    if (cur_energy > 0.001)
    {
        float3 cur_tint = lerp(pal.c_edge, pal.c_spark, 0.45);
        aurora_light += cur_tint * (cur_energy * 0.62);
    }

    float3 col = sky + aurora_light * (0.92 * strength);
    col = aurora_tonemap_preserve_hue(col);

    // 柔和暗角收拢边缘，强化深黑夜幕景深
    float2 vig_d = (uv - 0.5) * float2(1.12, 1.06);
    float vig = 1.0 - saturate(dot(vig_d, vig_d) * 0.40);
    col *= lerp(0.68, 1.06, vig);

    // 三角波防色带抖动
    float n1 = aurora_ign(pixel_pos);
    float n2 = aurora_ign(pixel_pos + float2(17.0, 31.0));
    col = saturate(col + (n1 + n2 - 1.0) * (1.1 / 255.0));
    return col;
}

// 全分辨率锐利垂向丝绸微光丝（精确贴合主副帷幕脊线，1.5x HiDPI 下清晰可见丝状射线）
float3 eval_sharp_filaments(
    float2 wuv,
    float t,
    float y_base,
    float slope,
    float amp_a,
    float freq_a,
    float amp_b,
    float freq_b,
    float height_up,
    float seed,
    float3 c_edge,
    float3 c_mid,
    float3 c_spark)
{
    float ridge_y, fold1, fold2;
    eval_curtain_spine(wuv, t, y_base, slope, amp_a, freq_a, amp_b, freq_b, seed, ridge_y, fold1, fold2);

    float dy = ridge_y - wuv.y;
    float gate = (dy >= 0.0) ? exp(-dy / max(height_up, 0.05)) : exp(-dy * dy * 580.0);
    if (gate <= 0.01)
        return float3(0.0, 0.0, 0.0);

    float ray_x = wuv.x * 58.0 + dy * 4.8 + fold1 * 7.2;
    float f1 = pow(0.5 + 0.5 * sin(ray_x + t * 1.55 + fold2 * 4.5), 4.2);
    float f2 = pow(0.5 + 0.5 * sin(ray_x * 1.85 - t * 2.15 + seed * 5.0), 5.0);
    float rim_boost = 0.65 + 1.35 * exp(-pow((dy - 0.009) / 0.022, 2.0));
    float energy = (f1 * 0.68 + f2 * 0.45) * gate * rim_boost;

    float3 col = lerp(c_spark, lerp(c_edge, c_mid, 0.55), saturate(max(dy, 0.0) * 4.8));
    return col * energy;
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

    float size = star_radius * lerp(0.58, 1.32, rnd.y);
    float core = exp(-pow(dist / max(size, 0.003), 2.0) * 3.6);
    float halo = exp(-pow(dist / max(size * 2.6, 0.01), 2.0) * 2.2) * 0.22;

    float twinkle = 0.46 + 0.54 * sin(t * lerp(1.5, 3.8, rnd.y) + rnd.x * 47.0 + rnd.y * 19.0);
    float3 star_col = lerp(tint_a, tint_b, rnd.y);
    return star_col * ((core + halo) * twinkle);
}

// 柔焦彩色散景光斑（7 颗克制漂浮光斑，带通透电影光学散景环，增强景深而不抢前景）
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
        float disc = (1.0 - smoothstep(0.60, 1.06, r)) * 0.52;
        float ring = exp(-pow((r - 0.85) / 0.16, 2.0)) * 0.48;
        float pulse = 0.58 + 0.42 * sin(t * 0.95 + ph * 2.1);

        float3 b_col = (i == 0 || i == 3 || i == 6) ? pal.c_edge : ((i == 1 || i == 4) ? pal.c_mid : pal.c_crown);
        acc += b_col * ((disc + ring) * pulse * 0.13);
    }
    return acc;
}

// 全分辨率叠加层（ps_backdrop_blit 调用：锐利微光丝 + 2 层微星尘 + 柔焦散景 + 光标漩涡微芒 + 防色带抖动）
float3 composite_aurora_details(float3 base_rgb, float2 uv, float2 pixel_pos)
{
    float strength = clamp(aurora_params.x, 0.0, 1.5);
    int mood = (int)round(clamp(aurora_params.y, 0.0, 2.0));
    float speed = clamp(aurora_params.z, 0.0, 4.0);
    float aspect = clamp(extra_params.y, 0.5, 3.0);
    float t = curved_params.w * speed * 0.62;

    AuroraPalette pal = get_aurora_palette(mood);

    float cur_energy = 0.0;
    float2 wuv = apply_aurora_cursor_curl(uv, aspect, t, cur_energy);

    // 1. 双层全分辨率锐利垂向光丝射线（确保高分屏下冰岛极光丝绸质感纤毫毕现）
    float3 fila1 = eval_sharp_filaments(
        wuv, t, 0.64, -0.34, 0.105, 4.4, 0.044, 7.8, 0.21, 0.7,
        pal.c_edge, pal.c_mid, pal.c_spark
    );
    float3 fila2 = eval_sharp_filaments(
        wuv + float2(0.025 * sin(t * 0.24), 0.0), t * 0.85 + 2.1,
        0.27, 0.18, 0.068, 3.9, 0.028, 7.1, 0.15, 3.4,
        pal.c_mid, pal.c_crown, pal.c_spark
    );
    float3 col = base_rgb + (fila1 * 0.34 + fila2 * 0.20) * strength;

    // 2. 两层微星尘（远景锐利针尖星点 + 缓慢上浮呼吸光尘，深暗夜空处格外清澈）
    float base_lum = dot(base_rgb, float3(0.2126, 0.7152, 0.0722));
    float sky_vis = lerp(0.32, 1.20, saturate(1.0 - base_lum * 2.10));
    float3 stars_far = eval_stardust_layer(
        uv, aspect, 44.0, 0.84, 0.036, 0.0, t, 1.3,
        float3(0.94, 0.97, 1.00), lerp(float3(1.0, 1.0, 1.0), pal.c_spark, 0.50)
    );
    float3 dust_float = eval_stardust_layer(
        uv + float2(sin(t * 0.16) * 0.008, 0.0), aspect, 18.0, 0.89, 0.058, 0.012, t, 5.7,
        pal.c_edge, pal.c_crown
    );
    col += (stars_far * 0.92 * sky_vis + dust_float * 0.42) * saturate(strength);

    // 3. 柔焦彩色散景光点
    float3 bokeh = eval_aurora_bokeh(uv, aspect, t, pal);
    col = screen_blend(col, bokeh, 0.88 * saturate(strength));

    // 4. 光标磁漩涡轻柔追光环（仅鼠标激活时显现）
    if (cur_energy > 0.001)
    {
        float2 d_cur = (uv - saturate(curved_params.xy)) * float2(aspect, 1.0);
        float r_cur = length(d_cur);
        float swirl_ring = exp(-pow((r_cur - 0.072) / 0.028, 2.0)) * step(0.5, curved_params.z) * clamp(aurora_params.w, 0.0, 1.5);
        col = screen_blend(col, lerp(pal.c_spark, pal.c_edge, 0.45), cur_energy * 0.24 + swirl_ring * 0.18);
    }

    // 5. 最终全分辨率三角波防色带微抖动
    float n1 = aurora_ign(pixel_pos);
    float n2 = aurora_ign(pixel_pos + float2(23.0, 41.0));
    col = saturate(col + (n1 + n2 - 1.0) * (1.20 / 255.0));
    return col;
}
