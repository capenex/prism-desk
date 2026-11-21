// Prism-Desk Component-Level GPU Shaders (widget_fx.hlsli)
// 1. AuroraBeam : 沿圆角轮廓双光束反向旋转多色极光霓虹边 + 外溢柔光晕 + 光标聚光追光弧
// 2. XuanInk    : 宣纸纤维高频毛边羽化 + 纸纹微肌理 + 悬停淡墨水痕外晕
// 3. XuanSeal   : 手工寿山石朱砂印泥斑驳微空隙（露纸白颗粒）+ 刻石古拙微缺口边

float xuan_hash21(float2 p)
{
    p = frac(p * float2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return frac(p.x * p.y);
}

float xuan_vnoise(float2 p)
{
    float2 i = floor(p);
    float2 f = frac(p);
    float2 u = f * f * (3.0 - 2.0 * f);
    float a = xuan_hash21(i);
    float b = xuan_hash21(i + float2(1.0, 0.0));
    float c = xuan_hash21(i + float2(0.0, 1.0));
    float d = xuan_hash21(i + float2(1.0, 1.0));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

// Anisotropic Xuan paper mulberry-fiber multi-scale noise (0..1)
float eval_xuan_fiber(float2 lp)
{
    float n1 = xuan_vnoise(lp * float2(0.32, 0.85));
    float n2 = xuan_vnoise(lp * float2(0.95, 0.36) + float2(17.3, 9.1));
    float n3 = xuan_vnoise(lp * 2.15 + float2(41.7, 23.4));
    return saturate(n1 * 0.44 + n2 * 0.36 + n3 * 0.20);
}

// Rodrigues hue rotation around luminance diagonal (1,1,1)/sqrt(3)
float3 aurora_hue_shift(float3 col, float rad)
{
    float3 k = float3(0.57735027, 0.57735027, 0.57735027);
    float c = cos(rad);
    float s = sin(rad);
    return saturate(col * c + cross(k, col) * s + k * dot(k, col) * (1.0 - c));
}

float3 aurora_boost_vivid(float3 c)
{
    float l = dot(c, float3(0.2126, 0.7152, 0.0722));
    float3 sat = lerp(l.xxx, c, 2.05);
    float peak = max(sat.r, max(sat.g, sat.b));
    return (peak > 0.02) ? saturate(sat / max(peak, 0.65)) : float3(0.08, 0.95, 0.68);
}

// Returns premultiplied additive/emissive aurora beam light (rgb + alpha) around rounded contour
float4 eval_aurora_beam_overlay(
    float2 p,
    float2 center,
    float2 half_size,
    float  d,
    float4 border_pm,
    float4 fill_pm,
    float  fluid_t,
    float  fx_s,
    float4 cursor_p,
    float  ds
)
{
    // Derive harmonious 3-color aurora triad directly from widget border/fill hue!
    float3 b_rgb = (border_pm.a > 0.015) ? saturate(border_pm.rgb / border_pm.a) : float3(0.08, 0.95, 0.68);
    float3 f_rgb = (fill_pm.a > 0.02) ? saturate(fill_pm.rgb / fill_pm.a) : b_rgb;
    float b_sat = max(b_rgb.r, max(b_rgb.g, b_rgb.b)) - min(b_rgb.r, min(b_rgb.g, b_rgb.b));
    float f_sat = max(f_rgb.r, max(f_rgb.g, f_rgb.b)) - min(f_rgb.r, min(f_rgb.g, f_rgb.b));
    float3 seed = (b_sat >= f_sat * 0.75 && b_sat > 0.06)
        ? b_rgb
        : ((f_sat > 0.08) ? f_rgb : float3(0.06, 0.94, 0.66));

    float3 col_a = aurora_boost_vivid(seed);
    // Distinct multi-color aurora triad (e.g., Emerald -> Electric Blue -> Glacier Star-Violet!)
    float3 col_b = aurora_boost_vivid(aurora_hue_shift(col_a, 1.18));
    float3 col_c = aurora_boost_vivid(aurora_hue_shift(col_a, 2.38));

    // Aspect-normalized perimeter angle so beams glide at steady speed along wide cards & pill buttons
    float2 rel = p - center;
    float2 norm_rel = rel / max(half_size, float2(1.0, 1.0));
    float theta = atan2(norm_rel.y, norm_rel.x);

    // Beam 1: Primary sculpted emerald/accent silk comet rotating clockwise with blue transition tail
    float a1 = theta - fluid_t * 1.20;
    float beam1 = pow(0.5 + 0.5 * cos(a1), 7.2);
    float tail1 = pow(0.5 + 0.5 * cos(a1 + 0.62), 3.6) * 0.55;

    // Beam 2: Counter-rotating contrasting star-violet/magenta comet on opposite perimeter arc
    float a2 = theta + fluid_t * 0.84 - 2.45;
    float beam2 = pow(0.5 + 0.5 * cos(a2), 7.6);
    float tail2 = pow(0.5 + 0.5 * cos(a2 - 0.58), 3.8) * 0.52;

    // Restrained iridescent rim floor so the 2 racing multi-color comets pop in bold contrast!
    float floor_mix = 0.5 + 0.5 * sin(theta * 2.0 - fluid_t * 0.95);
    float3 floor_col = lerp(col_b, col_c, floor_mix) * 0.14;

    float3 beam_rgb =
        floor_col +
        col_a * (beam1 * 1.48) +
        col_b * (tail1 * 1.15 + beam2 * 0.35) +
        col_c * (beam2 * 1.55 + tail2 * 1.05);

    float energy = saturate(0.14 + beam1 * 1.15 + tail1 * 0.55 + beam2 * 1.10 + tail2 * 0.50);

    // Cursor proximity spotlight arc right along the nearest border segment!
    float cur_arc = 0.0;
    if (cursor_p.z > 0.5)
    {
        float d_cur = length((p - cursor_p.xy) / max(ds, 0.5));
        cur_arc = exp(-(d_cur * d_cur) / (2.0 * 88.0 * 88.0));
        float3 cur_col = lerp(col_a, float3(1.0, 1.0, 1.0), 0.56);
        beam_rgb += cur_col * (cur_arc * 1.85);
        energy = saturate(energy + cur_arc * 1.20);
    }

    // Distance profile: crisp incandescent core filament on rim + clean jewel-like outer bloom (zero quad cutoff!)
    float d_l = d / max(ds, 0.5);
    float quad_fade = 1.0 - smoothstep(8.5, 14.5, d_l);
    float core_line = exp(-pow((d_l + 0.65) / 1.08, 2.0));
    float inner_glow = (d_l <= 0.4) ? exp(-max(-d_l, 0.0) / 2.8) * 0.36 : 0.0;
    float outer_glow = (d_l > -1.0) ? exp(-max(d_l, 0.0) / 3.2) * 0.56 * quad_fade : 0.0;

    float3 core_col = lerp(beam_rgb, float3(1.0, 1.0, 1.0), 0.42 * saturate(beam1 + beam2 + cur_arc));
    float3 glow_rgb = core_col * (core_line * (1.02 + 0.58 * cur_arc))
                    + beam_rgb * ((inner_glow + outer_glow) * (0.70 + 0.50 * energy));

    glow_rgb *= fx_s;
    float glow_a = saturate((core_line * 0.72 + outer_glow * 0.32 + inner_glow * 0.22) * fx_s * (0.42 + 0.58 * energy));
    return float4(glow_rgb, glow_a);
}

// =========================================================================================
// Xuan Paper & Hand-Carved Cinnabar Seal Widget Shaders
// =========================================================================================

float eval_xuan_ink_sdf(float2 p, float d0, float fx_s, float ds, out float out_fiber)
{
    float2 lp = p / max(ds, 0.5);
    out_fiber = eval_xuan_fiber(lp);
    float f_edge = (eval_xuan_fiber(lp * 0.24) - 0.5) * 2.15 + (out_fiber - 0.5) * 1.15;
    float band = exp(-abs(d0) / max(8.0 * ds, 1.0));
    return d0 + f_edge * (1.45 * fx_s) * ds * band;
}

// Organic ink-wash outer halo around XuanInk buttons (intensifies strongly on hover!)
float4 eval_xuan_ink_halo(
    float2 p,
    float2 center,
    float2 half_size,
    float4 radii,
    float  d_ink,
    float  fiber,
    float4 fill_pm,
    float  fx_s,
    float4 cursor_p,
    float  ds
)
{
    if (d_ink < -1.0 * ds)
        return float4(0.0, 0.0, 0.0, 0.0);

    float d_l = max(d_ink / max(ds, 0.5), 0.0);
    float hover_amt = 0.0;
    if (cursor_p.z > 0.5)
    {
        float d_cur_box = sd_rounded_box(cursor_p.xy - center, half_size, radii) / max(ds, 0.5);
        float box_prox = 1.0 - smoothstep(-2.0, 34.0, d_cur_box);
        float d_cur_px = length((p - cursor_p.xy) / max(ds, 0.5));
        float px_prox = exp(-(d_cur_px * d_cur_px) / (2.0 * 96.0 * 96.0));
        hover_amt = saturate(box_prox * 0.85 + px_prox * 0.45);
    }

    // Active dark ink buttons carry a subtle permanent capillary edge halo; hover blooms a lush ink wash!
    float3 fill_rgb = (fill_pm.a > 0.01) ? saturate(fill_pm.rgb / fill_pm.a) : float3(0.95, 0.93, 0.88);
    float lum = dot(fill_rgb, float3(0.2126, 0.7152, 0.0722));
    float base_halo = (lum < 0.25) ? 0.26 : 0.08;
    float strength = (base_halo + hover_amt * 0.88) * fx_s;
    if (strength <= 0.005)
        return float4(0.0, 0.0, 0.0, 0.0);

    float spread = lerp(2.8, 5.4, hover_amt);
    float wisp = saturate(0.58 + 0.85 * (fiber - 0.32));
    // Smoothly taper halo to exact zero before the vertex quad boundary (zero rectangular clipping!)
    float quad_fade = 1.0 - smoothstep(4.2, 11.2, d_l);
    float halo_a = exp(-d_l / spread) * wisp * strength * 0.44 * quad_fade;
    // Soft warm Huizhou diluted ink-wash linear RGB
    float3 ink_wash = float3(0.022, 0.021, 0.019);
    return float4(ink_wash * halo_a, halo_a);
}

float4 shade_xuan_ink_body(float4 body_pm, float dist_in, float fiber, float fx_s, float ds)
{
    if (body_pm.a <= 0.005)
        return body_pm;
    float3 rgb = body_pm.rgb / body_pm.a;
    float lum = dot(rgb, float3(0.2126, 0.7152, 0.0722));

    // Delicate mulberry paper grain across the widget surface
    float grain = (fiber - 0.5) * (0.075 * fx_s);
    // Subtle dark capillary ink edge ring (concentrated pigment pooling near contour)
    float edge_pool = exp(-dist_in / max(3.6 * ds, 1.0)) * (0.11 * fx_s);
    if (lum < 0.28)
    {
        // Dark Huizhou ink fill: subtle paper dry-brush flecks & deeper ink rim
        rgb = saturate(rgb + grain * 0.45 - edge_pool * 0.12);
    }
    else
    {
        // Light Xuan card / button: warm fiber variation & wispy ink-bleed edge
        rgb = saturate(rgb + grain - edge_pool * 0.22);
    }
    return float4(rgb * body_pm.a, body_pm.a);
}

float eval_xuan_seal_sdf(float2 p, float d0, float fx_s, float ds, out float out_stone)
{
    float2 lp = p / max(ds, 0.5);
    float coarse = xuan_vnoise(lp * 0.36 + float2(7.1, 13.7));
    float fine = eval_xuan_fiber(lp * 1.10);
    out_stone = saturate(coarse * 0.58 + fine * 0.42);
    // Authentic hand-carved Shoushan stone micro-chips along seal edge
    float chip = smoothstep(0.60, 0.88, coarse) * 2.25 + (fine - 0.5) * 1.10;
    float band = exp(-abs(d0) / max(7.0 * ds, 1.0));
    return d0 + chip * fx_s * ds * band;
}

float4 shade_xuan_seal_body(float2 p, float4 body_pm, float dist_in, float stone, float fx_s, float ds)
{
    if (body_pm.a <= 0.005)
        return body_pm;
    float2 lp = p / max(ds, 0.5);
    float3 rgb = body_pm.rgb / body_pm.a;

    // Two-scale mottled cinnabar stamp paste & exposed Xuan paper micro-voids!
    float p_grain = xuan_vnoise(lp * 1.65 + float2(29.3, 5.7));
    float p_speck = xuan_vnoise(lp * 3.10 + float2(11.4, 47.2));
    float mottle = saturate(stone * 0.48 + p_grain * 0.34 + p_speck * 0.18);

    // Stronger stone wear near the rim, gentler in center so label text stays 100% sharp
    float rim_wear = lerp(1.22, 0.72, smoothstep(2.0 * ds, 12.0 * ds, dist_in));
    float void_mask = smoothstep(0.61, 0.82, mottle * rim_wear) * (0.62 * fx_s);

    // Warm Xuan paper ivory (linear RGB) peeking through dry seal ink pores
    float3 paper_ivory = float3(0.90, 0.85, 0.74);
    // Rich oil-based cinnabar paste pressure variation
    float press_var = lerp(0.84, 1.12, smoothstep(0.22, 0.64, stone));
    rgb = saturate(rgb * press_var);
    rgb = lerp(rgb, paper_ivory, void_mask);

    // Crisp hand-pressed vermilion edge ring
    float rim_press = exp(-dist_in / max(2.2 * ds, 1.0)) * (0.14 * fx_s);
    rgb = saturate(rgb * (1.0 - rim_press * 0.25));

    return float4(rgb * body_pm.a, body_pm.a);
}
