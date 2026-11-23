// Transition Cartridge: Boreal Aurora Light-Curtain Sweep (transition_aurora_curtain.hlsl)
// u0: xy = origin_px, z = progress (0..1), w = feather_px (default 26px * dpi)
// u1: premultiplied linear ring_color_pm (mood accent tint)
// u2: x = curtain_amp (def 1.0), y = ribbon_intensity (def 1.0)
#include "../material_prelude.hlsli"

float4 ps_material(MaterialPSInput inp) : SV_TARGET
{
    float2 vp = max(viewport_size, float2(1.0, 1.0));
    float dpi = prism_dpi_scale();
    float2 orig = u0.xy;
    float t = saturate(u0.z);
    float feather = max((u0.w > 0.5) ? u0.w : (26.0 * dpi), 8.0);
    float half_f = feather * 0.5;
    float amp_scale = (u2.x > 0.001) ? u2.x : 1.0;
    float glow_gain = (u2.y > 0.001) ? u2.y : 1.0;

    float2 delta = inp.pos_px - orig;
    float dist = length(delta);
    float angle = atan2(delta.y, delta.x);
    float time = prism_time();

    float max_r = prism_transition_max_radius(orig, vp);
    float margin = 38.0 * dpi * amp_scale + half_f;
    float ease = 1.0 - pow(1.0 - t, 2.1);
    float radius = lerp(-margin, max_r + margin, ease);

    // Flowing aurora curtain folds perturb ONLY the mask distance (ZERO UV shift!)
    float edge_fade = smoothstep(0.0, 0.09, t) * (1.0 - smoothstep(0.86, 1.0, t));
    float px_s = inp.pos_px.x / dpi;
    float py_s = inp.pos_px.y / dpi;
    float fold1 = sin(angle * 5.0 + px_s * 0.010 - time * 1.35 + t * 2.8);
    float fold2 = sin(angle * 11.0 - py_s * 0.0125 + time * 2.05 - t * 3.4) * 0.48;
    float fold3 = cos(px_s * 0.024 + py_s * 0.008 + fold1 * 1.65) * 0.30;
    float curtain_wave = fold1 + fold2 + fold3;

    float perturbed_d = (dist - radius) + curtain_wave * (28.0 * dpi * amp_scale * edge_fade);
    float new_mask = 1.0 - smoothstep(-half_f, half_f, perturbed_d);

    // Strictly 0.0px UV displacement on both frames
    float4 prev_lin = prism_sample_prev_linear(inp.screen_uv);
    float4 curr_lin = prism_sample_curr_linear(inp.screen_uv);
    float4 blended = lerp(prev_lin, curr_lin, new_mask);

    if (edge_fade > 0.002 && blended.a > 0.001)
    {
        // Multi-band luminous boreal ribbon (emerald -> electric cyan -> violet)
        float band_phase = saturate(0.5 + 0.48 * sin(angle * 3.2 + px_s * 0.011 + fold1 * 1.25));
        float3 emerald = float3(0.05, 0.96, 0.54);
        float3 cyan    = float3(0.06, 0.82, 1.00);
        float3 violet  = float3(0.58, 0.22, 1.00);
        float3 aurora_pal = (band_phase < 0.5)
            ? lerp(emerald, cyan, band_phase * 2.0)
            : lerp(cyan, violet, (band_phase - 0.5) * 2.0);

        if (u1.a > 0.001)
        {
            float3 mood_tint = u1.rgb / u1.a;
            aurora_pal = lerp(aurora_pal, mood_tint, 0.22);
        }

        // Shimmering vertical boreal curtain striations
        float rays = 0.62 + 0.38 * sin(px_s * 0.068 + fold1 * 2.4 + time * 1.6);
        float core_ribbon = exp(-pow(perturbed_d / (6.2 * dpi), 2.0)) * edge_fade;
        float trail_veil  = exp(-pow((perturbed_d + 15.0 * dpi) / (28.0 * dpi), 2.0)) * edge_fade;
        float lead_halo   = exp(-pow((perturbed_d - 10.0 * dpi) / (18.0 * dpi), 2.0)) * edge_fade;

        float3 ribbon_col =
            lerp(aurora_pal, float3(0.86, 1.0, 0.96), 0.32) * (core_ribbon * 0.72 * rays)
            + aurora_pal * (trail_veil * 0.34 * rays)
            + lerp(cyan, violet, 0.50) * (lead_halo * 0.22);

        blended.rgb += ribbon_col * glow_gain * blended.a;
    }

    return prism_finalize_premul(blended, 1.0);
}
