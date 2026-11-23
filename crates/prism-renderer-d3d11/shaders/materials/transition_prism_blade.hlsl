// Transition Cartridge: Zero-Offset Optical Prism Blade (transition_prism_blade.hlsl)
// u0: xy = origin_px, z = progress (0..1), w = feather_px (default 22px * dpi)
// u1: premultiplied linear ring_color_pm
// u2: x = glow_intensity (def 1.0), y = chroma_strength (def 1.0)
#include "../material_prelude.hlsli"

float4 ps_material(MaterialPSInput inp) : SV_TARGET
{
    float2 vp = max(viewport_size, float2(1.0, 1.0));
    float dpi = prism_dpi_scale();
    float2 orig = u0.xy;
    float t = saturate(u0.z);
    float feather = max((u0.w > 0.5) ? u0.w : (22.0 * dpi), 6.0);
    float half_f = feather * 0.5;
    float glow_gain = (u2.x > 0.001) ? u2.x : 1.0;
    float chroma_gain = (u2.y > 0.001) ? u2.y : 1.0;

    float max_r = prism_transition_max_radius(orig, vp);
    float ease = 1.0 - pow(1.0 - t, 2.2);
    float radius = lerp(-half_f, max_r + half_f, ease);

    float dist = length(inp.pos_px - orig);
    float signed_d = dist - radius;
    float new_mask = 1.0 - smoothstep(-half_f, half_f, signed_d);

    // Strictly 0.0px UV displacement on both frames
    float4 prev_lin = prism_sample_prev_linear(inp.screen_uv);
    float4 curr_lin = prism_sample_curr_linear(inp.screen_uv);
    float4 blended = lerp(prev_lin, curr_lin, new_mask);

    float edge_fade = smoothstep(0.0, 0.07, t) * (1.0 - smoothstep(0.88, 1.0, t)) * glow_gain;
    if (edge_fade > 0.002 && blended.a > 0.001)
    {
        float halo = exp(-pow(signed_d / max(feather * 0.62, 2.5), 2.0)) * edge_fade;
        float core = exp(-pow(signed_d / max(feather * 0.11, 1.3), 2.0)) * edge_fade;

        // Non-displacing chromatic dispersion hairlines flanking the prism blade
        float shift = max(feather * 0.20, 3.0);
        float fringe_w = max(feather * 0.16, 1.8);
        float warm_fringe = exp(-pow((signed_d - shift) / fringe_w, 2.0)) * edge_fade * chroma_gain;
        float cool_fringe = exp(-pow((signed_d + shift) / fringe_w, 2.0)) * edge_fade * chroma_gain;

        float3 accent = (u1.a > 0.001) ? (u1.rgb / u1.a) : float3(0.28, 0.72, 1.0);
        float halo_alpha = saturate(halo * 0.36 * max(u1.a, 0.55)) * blended.a;
        blended.rgb = lerp(blended.rgb, accent * blended.a, halo_alpha * 0.48);

        float3 blade_glow =
            lerp(float3(1.0, 0.99, 0.98), accent + float3(0.32, 0.32, 0.36), 0.30) * (core * 0.48)
            + accent * (halo * 0.16)
            + float3(1.0, 0.38, 0.20) * (warm_fringe * 0.28)
            + float3(0.14, 0.86, 1.0) * (cool_fringe * 0.30);

        blended.rgb += blade_glow * blended.a;
    }

    return prism_finalize_premul(blended, 1.0);
}
