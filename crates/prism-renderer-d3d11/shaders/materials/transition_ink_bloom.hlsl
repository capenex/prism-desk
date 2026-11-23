// Transition Cartridge: Xuan-Paper Ink Diffusion Bloom (transition_ink_bloom.hlsl)
// u0: xy = origin_px, z = progress (0..1), w = feather_px (default 24px * dpi)
// u1: premultiplied linear ring_color_pm (subtle mineral/cinnabar accent)
// u2: x = organic_amp (def 1.0), y = rim_strength (def 1.0)
#include "../material_prelude.hlsli"

float ink_hash21(float2 p)
{
    p = frac(p * float2(123.34, 456.21));
    p += dot(p, p + 45.32);
    return frac(p.x * p.y);
}

float ink_vnoise(float2 p)
{
    float2 i = floor(p);
    float2 f = frac(p);
    float2 u = f * f * (3.0 - 2.0 * f);
    float a = ink_hash21(i);
    float b = ink_hash21(i + float2(1.0, 0.0));
    float c = ink_hash21(i + float2(0.0, 1.0));
    float d = ink_hash21(i + float2(1.0, 1.0));
    return lerp(lerp(a, b, u.x), lerp(c, d, u.x), u.y);
}

float ink_fiber_fbm(float2 p)
{
    float v = 0.0;
    float a = 0.54;
    // Slight horizontal Xuan bamboo-screen anisotropy
    float2 q = p * float2(0.82, 1.18);
    v += a * ink_vnoise(q); q = q * 2.03 + float2(17.1, 31.7); a *= 0.5;
    v += a * ink_vnoise(q); q = q * 2.07 + float2(11.3, 19.4); a *= 0.5;
    v += a * ink_vnoise(q);
    return v;
}

float4 ps_material(MaterialPSInput inp) : SV_TARGET
{
    float2 vp = max(viewport_size, float2(1.0, 1.0));
    float dpi = prism_dpi_scale();
    float2 orig = u0.xy;
    float t = saturate(u0.z);
    float feather = max((u0.w > 0.5) ? u0.w : (24.0 * dpi), 8.0);
    float half_f = feather * 0.5;
    float amp_scale = (u2.x > 0.001) ? u2.x : 1.0;
    float rim_scale = (u2.y > 0.001) ? u2.y : 1.0;

    float2 delta = inp.pos_px - orig;
    float dist = length(delta);
    float2 dir = (dist > 0.5) ? (delta / dist) : float2(1.0, 0.0);

    float max_r = prism_transition_max_radius(orig, vp);
    float margin = 46.0 * dpi * amp_scale + half_f;
    float ease = 1.0 - pow(1.0 - t, 1.95);
    float radius = lerp(-margin, max_r + margin, ease);

    // Anisotropic Xuan fiber noise perturbs ONLY the mask distance (ZERO UV shift!)
    float edge_fade = smoothstep(0.0, 0.10, t) * (1.0 - smoothstep(0.86, 1.0, t));
    float2 fiber_uv = inp.pos_px * (0.0135 / dpi);
    float broad = ink_fiber_fbm(fiber_uv + dir * (-t * 0.45)) - 0.5;
    float fine  = ink_vnoise(inp.pos_px * (0.052 / dpi) + float2(broad * 2.2, -broad * 1.7)) - 0.5;
    float distort = (broad * 38.0 + fine * 12.0) * dpi * amp_scale * edge_fade;

    float perturbed_d = (dist - radius) + distort;
    float new_mask = 1.0 - smoothstep(-half_f, half_f, perturbed_d);

    // Strictly 0.0px UV displacement on both frames
    float4 prev_lin = prism_sample_prev_linear(inp.screen_uv);
    float4 curr_lin = prism_sample_curr_linear(inp.screen_uv);
    float4 blended = lerp(prev_lin, curr_lin, new_mask);

    if (edge_fade > 0.002 && blended.a > 0.001)
    {
        // Capillary damp water-halo leading ahead of the soaking ink edge
        float water_band = exp(-pow((perturbed_d - 11.0 * dpi) / (15.0 * dpi), 2.0)) * edge_fade * rim_scale;
        // Concentrated Huizhou sumi-ink frontier rim right along the diffusion crest
        float ink_band = exp(-pow((perturbed_d + 2.5 * dpi) / (6.0 * dpi), 2.0)) * edge_fade * rim_scale;
        // Delicate warm handmade-paper capillary highlight at the dry/wet margin
        float paper_crest = exp(-pow((perturbed_d - 3.5 * dpi) / (3.4 * dpi), 2.0)) * edge_fade * rim_scale;

        float grain = 0.72 + 0.56 * saturate(fine + 0.5);
        float3 damp_tint = float3(0.86, 0.83, 0.77);
        blended.rgb = lerp(blended.rgb, blended.rgb * damp_tint, saturate(water_band * 0.48 * grain));

        float3 sumi_col = float3(0.045, 0.048, 0.055);
        float3 accent = (u1.a > 0.001) ? (u1.rgb / u1.a) : float3(0.62, 0.14, 0.10);
        float3 ink_edge_col = lerp(sumi_col, accent * 0.42 + sumi_col, 0.28);
        blended.rgb = lerp(blended.rgb, ink_edge_col * blended.a, saturate(ink_band * 0.52 * grain));

        float3 warm_paper = float3(0.96, 0.90, 0.78);
        blended.rgb += warm_paper * (paper_crest * 0.14 * grain) * blended.a;
    }

    return prism_finalize_premul(blended, 1.0);
}
