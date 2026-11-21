// Prism-Desk Handmade Xuan Paper Fiber & GPU Ink Capillary Composite (xuan_paper.hlsli)
// Included by glass_backdrop.hlsl during ps_backdrop_blit when fluid_params.w > 1.5 (InkCapillary mode).
// Synthesizes museum-grade warm handmade rice paper (#F6F2E8) with anisotropic mulberry/bamboo fibers,
// micro-embossed grain lighting, fast-spreading translucent water halos, feathered Huizhou pine-soot ink,
// coffee-ring dry edges, wet ink gloss, and mineral cinnabar vermilion seal ink.

float xuan_hash21(float2 p)
{
    p = frac(p * float2(127.1, 311.7));
    p += dot(p, p + 34.23);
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

float xuan_fbm(float2 p)
{
    float v = 0.0;
    float a = 0.52;
    float2x2 rot = float2x2(0.80, -0.60, 0.60, 0.80);
    [unroll]
    for (int i = 0; i < 4; ++i)
    {
        v += a * xuan_vnoise(p);
        p = mul(rot, p) * 2.04 + float2(11.7, 5.3);
        a *= 0.48;
    }
    return v;
}

// Procedural handmade Xuan paper fiber height & directional micro-strands at native HiDPI pixel resolution
void eval_xuan_paper_texture(float2 uv, float2 p_px, out float fiber_height, out float strand_highlight, out float2 fiber_warp)
{
    float aspect = max(extra_params.y, 0.5);
    float2 q = uv * float2(aspect, 1.0);

    // 1. Soft handmade deckle sheet undulation (broad paper thickness variation)
    float sheet_cloud = xuan_fbm(q * 6.5 + float2(2.3, 8.1));

    // 2. Long horizontal & slightly tilted mulberry/bamboo fibers (authentic Xuan paper screen laid lines)
    float laid_h = xuan_vnoise(q * float2(22.0, 175.0) + float2(sheet_cloud * 1.4, 0.0));
    float laid_v = xuan_vnoise(q * float2(155.0, 26.0) + float2(0.0, sheet_cloud * 1.2));

    // 3. Fine criss-cross cellulose filaments (visible subtle golden-ivory threads on close inspection)
    float2 r1 = mul(float2x2(0.92, -0.39, 0.39, 0.92), q);
    float2 r2 = mul(float2x2(0.76,  0.65, -0.65, 0.76), q);
    float f_diag1 = xuan_vnoise(r1 * float2(42.0, 220.0) + float2(5.1, 3.7));
    float f_diag2 = xuan_vnoise(r2 * float2(210.0, 38.0) + float2(9.4, 1.9));
    float fine_grain = xuan_vnoise(p_px * 0.42);

    // Sparse delicate bamboo fiber flecks (authentic handmade Xuan paper flecks)
    float fleck_a = pow(saturate(f_diag1 * laid_h * 1.35), 4.5);
    float fleck_b = pow(saturate(f_diag2 * laid_v * 1.32), 5.0);

    fiber_height = saturate(
        0.34 * sheet_cloud
        + 0.24 * laid_h
        + 0.16 * laid_v
        + 0.14 * f_diag1
        + 0.12 * fine_grain
    );
    strand_highlight = saturate(fleck_a * 0.75 + fleck_b * 0.65 + (laid_h - 0.5) * 0.22);

    // Local capillary warp vector for crisp HiDPI feathered ink fringes
    float wx = (xuan_vnoise(q * 68.0 + float2(1.7, 3.2)) - 0.5) + (laid_h - 0.5) * 0.9;
    float wy = (xuan_vnoise(q * 68.0 + float2(7.3, 9.1)) - 0.5) + (laid_v - 0.5) * 0.9;
    fiber_warp = float2(wx, wy);
}

float3 composite_xuan_paper_ink(float3 base_rgb, float2 uv, float2 p_px)
{
    float fiber_h, strand_hi;
    float2 f_warp;
    eval_xuan_paper_texture(uv, p_px, fiber_h, strand_hi, f_warp);

    // Micro-embossed paper surface shading from soft upper-left daylight
    float fiber_dx = xuan_vnoise(p_px * 0.26 + float2(1.2, 0.0)) - xuan_vnoise(p_px * 0.26 - float2(1.2, 0.0));
    float fiber_dy = xuan_vnoise(p_px * 0.26 + float2(0.0, 1.2)) - xuan_vnoise(p_px * 0.26 - float2(0.0, 1.2));
    float micro_lit = saturate(0.5 + (-fiber_dx * 0.72 - fiber_dy * 0.68) * 1.35);

    // Warm handmade Xuan paper base (#F6F2E8 center -> subtly warmer #EFE9DA edge vignette)
    float2 centered = uv - 0.5;
    float edge_vig = smoothstep(0.28, 0.88, length(centered * float2(1.12, 1.0)));
    float3 paper_center = float3(0.920, 0.888, 0.806); // linear ~ #F6F2E8
    float3 paper_edge   = float3(0.858, 0.814, 0.718); // linear ~ #EFE9DA
    float3 paper_rgb = lerp(paper_center, paper_edge, edge_vig * 0.68);
    // Blend gently with backdrop tint if app tinted it, keeping warm Xuan paper dominant
    paper_rgb = lerp(paper_rgb, paper_rgb * 0.72 + base_rgb * 0.28, 0.18);

    // Apply tactile fiber color & micro-relief lighting
    float3 warm_fiber_tint = float3(0.865, 0.818, 0.712);
    paper_rgb = lerp(paper_rgb, warm_fiber_tint, strand_hi * 0.16);
    paper_rgb *= lerp(0.955, 1.028, fiber_h * 0.65 + micro_lit * 0.35);

    // Sample 128x128 GPU InkCapillary PDE field with fiber-warped HiDPI micro-feathering!
    float aspect = max(extra_params.y, 0.5);
    float2 inv_aspect = float2(1.0 / aspect, 1.0);
    float2 q_uv = uv * float2(aspect, 1.0);

    // Multi-scale organic capillary distortion so ink edges break into authentic feathery Xuan paper tendrils!
    float tendril_macro = xuan_fbm(q_uv * 16.0 + float2(3.1, 7.4)) - 0.5;
    float tendril_micro = xuan_fbm(q_uv * 48.0 + f_warp * 1.4) - 0.5;
    float2 warp_dir = f_warp * 0.55 + float2(tendril_macro, tendril_micro) * 0.95;

    float2 uv_warp = saturate(uv + warp_dir * inv_aspect * 0.0115);
    float2 uv_fine = saturate(uv + f_warp * inv_aspect * 0.0042);

    float4 fld_c = g_fluid_field.SampleLevel(g_linear_sampler, uv, 0.0);
    float4 fld_w = g_fluid_field.SampleLevel(g_linear_sampler, uv_warp, 0.0);
    float4 fld_f = g_fluid_field.SampleLevel(g_linear_sampler, uv_fine, 0.0);

    float wet_ink   = max(fld_c.r * 0.38 + fld_w.r * 0.42 + fld_f.r * 0.20, 0.0);
    float water_raw = max(fld_c.g * 0.32 + fld_w.g * 0.48 + fld_f.g * 0.20, 0.0);
    float dry_ink   = max(fld_c.b * 0.40 + fld_w.b * 0.40 + fld_f.b * 0.20, 0.0);
    float tint_mask = saturate(max(fld_c.a, max(fld_w.a, fld_f.a)));

    // High-frequency Xuan fiber tooth & fractal capillary front thresholding (eliminates soft airbrush look!)
    float fiber_tooth = xuan_fbm(q_uv * 34.0 + f_warp * 0.85) * 0.58
                      + xuan_vnoise(q_uv * 110.0) * 0.24
                      + strand_hi * 0.24;
    float raw_pigment = dry_ink * 1.28 + wet_ink * 1.02;
    float shaped_pigment = raw_pigment * lerp(0.74, 1.32, fiber_h)
                         + (fiber_tooth - 0.48) * 0.19 * smoothstep(0.02, 0.28, raw_pigment);

    // 1. Crisp Translucent Water Halo (water_halo races ahead of pigment -> pale grey damp paper ring + waterline!)
    float water_shaped = water_raw * lerp(0.82, 1.24, fiber_h)
                       + (fiber_tooth - 0.5) * 0.14 * smoothstep(0.015, 0.22, water_raw);
    float water_vis = smoothstep(0.045, 0.28, water_shaped);
    float water_meniscus = smoothstep(0.038, 0.095, water_shaped) * (1.0 - smoothstep(0.095, 0.22, water_shaped));
    float3 damp_paper = paper_rgb * float3(0.835, 0.832, 0.824);
    float3 col = lerp(paper_rgb, damp_paper, water_vis * 0.78);
    col *= (1.0 - water_meniscus * 0.13);

    // 2. Crisp Feathered Huizhou Pine-Soot Ink + Authentic Coffee-Ring Dark Rim (焦墨重边)
    float ink_front = smoothstep(0.045, 0.24, shaped_pigment);
    float ink_body  = 1.0 - exp(-max(shaped_pigment - 0.03, 0.0) * 3.15);
    float ink_cov   = saturate(ink_front * (0.28 + 0.72 * ink_body));

    // Coffee-ring capillary rim: concentrated dark charcoal edge right inside the feathered boundary
    float coffee_ring = smoothstep(0.06, 0.18, shaped_pigment) * (1.0 - smoothstep(0.24, 0.62, shaped_pigment));
    float density_t = saturate(shaped_pigment * 0.78 + coffee_ring * 0.42);

    float3 ink_pale   = float3(0.245, 0.244, 0.236); // 淡墨青灰
    float3 ink_mid    = float3(0.042, 0.043, 0.042); // 中墨松烟
    float3 ink_deep   = float3(0.006, 0.007, 0.009); // 浓焦徽墨
    float3 black_ink_rgb = lerp(ink_pale, ink_mid, smoothstep(0.05, 0.36, density_t));
    black_ink_rgb = lerp(black_ink_rgb, ink_deep, smoothstep(0.32, 0.86, density_t));

    // 3. Vivid Mineral Cinnabar Vermilion Seal Ink (朱砂印泥红)
    float3 cin_pale = float3(0.680, 0.110, 0.068);
    float3 cin_mid  = float3(0.455, 0.032, 0.018);
    float3 cin_deep = float3(0.245, 0.011, 0.008);
    float3 cinnabar_rgb = lerp(cin_pale, cin_mid, smoothstep(0.05, 0.36, density_t));
    cinnabar_rgb = lerp(cinnabar_rgb, cin_deep, smoothstep(0.34, 0.88, density_t));

    float3 pigment_rgb = lerp(black_ink_rgb, cinnabar_rgb, smoothstep(0.10, 0.72, tint_mask));
    // Subtle paper fiber tooth gleaming through semi-dry ink washes (飞白透纸感)
    pigment_rgb *= lerp(0.88, 1.18, fiber_h * (1.0 - saturate(shaped_pigment * 0.58)));

    float3 stained = lerp(col, pigment_rgb * lerp(float3(1.0, 1.0, 1.0), paper_rgb * 1.04, 0.12), ink_cov);

    // 4. Live Wet-Ink Surface Sheen (fades naturally as wet_ink dries into matte dry_pigment!)
    float wet_gloss = smoothstep(0.16, 0.82, wet_ink) * (0.45 + 0.55 * micro_lit);
    float3 gloss_tint = lerp(float3(0.20, 0.22, 0.25), float3(0.68, 0.24, 0.18), tint_mask);
    stained += gloss_tint * (wet_gloss * 0.075);

    return saturate(stained);
}
