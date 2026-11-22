// Demo Material Cartridge: Live-Refracting Chromatic Optical Glass Lens
// Set `needs_live_backdrop = true` on MaterialPrimitive / MaterialAttachment to refract live UI underneath.
// u0: x = refraction strength, y = chromatic dispersion px, z = tint strength, w = magnification
// u1: rgb = crystal glass tint (linear), a = unused
#include "../material_prelude.hlsli"

float4 ps_material(MaterialPSInput inp) : SV_TARGET
{
    if (inp.aa_mask <= 0.001)
        discard;

    float refract_s = (u0.x > 0.001) ? u0.x : 1.0;
    float disp_px   = (u0.y > 0.001) ? u0.y : 2.8;
    float tint_s    = (u0.z > 0.001) ? saturate(u0.z) : 0.14;
    float mag       = (u0.w > 0.001) ? clamp(u0.w, 0.0, 0.35) : 0.12;
    float3 tint_rgb = (dot(u1.rgb, u1.rgb) > 0.0001) ? u1.rgb : float3(0.74, 0.89, 1.0);

    float2 vp = max(viewport_size, float2(1.0, 1.0));
    float2 inv_vp = 1.0 / vp;
    float2 half_b = max(inp.size_px * 0.5, float2(1.0, 1.0));
    float2 rel = inp.local_px - half_b;
    float2 norm_p = rel / half_b;

    // Dome profile: strong refraction at lens bevel + smooth magnification in center
    float bevel_span = max(min(half_b.x, half_b.y) * 0.42, 8.0);
    float edge_t = 1.0 - saturate(-inp.sdf_dist / bevel_span);
    float2 n = prism_sd_rounded_box_normal(rel, half_b, mat_radii);

    float r2 = saturate(dot(norm_p, norm_p));
    float2 mag_shift_px = -rel * mag * (1.0 - 0.65 * r2);
    float2 rim_shift_px = -n * (edge_t * edge_t) * (14.0 * refract_s * prism_dpi_scale());
    float2 sample_uv = inp.screen_uv + (mag_shift_px + rim_shift_px) * inv_vp;

    // Chromatic RGB dispersion strongest along curved edge
    float2 disp_uv = n * (disp_px * prism_dpi_scale() * (0.28 + 0.95 * edge_t)) * inv_vp;
    float r_ch = prism_sample_backdrop(sample_uv + disp_uv).r;
    float g_ch = prism_sample_backdrop(sample_uv).g;
    float b_ch = prism_sample_backdrop(sample_uv - disp_uv).b;
    float3 refracted = float3(r_ch, g_ch, b_ch);

    // Subtle crystal tint + crisp top-left Fresnel specular + bright optical rim
    float3 col = lerp(refracted, refracted * 0.72 + tint_rgb * 0.34, tint_s + 0.10 * edge_t);
    float crescent = saturate(dot(-n, normalize(float2(0.55, 0.83)))) * pow(edge_t, 2.2);
    float inner_rim = exp(-abs(inp.sdf_dist + 0.8) / max(1.1 * prism_dpi_scale(), 0.7));
    float top_glint = exp(-length((inp.uv - float2(0.32, 0.22)) * float2(1.6, 2.8)) * 3.4);

    col += float3(0.88, 0.95, 1.0) * (0.34 * crescent + 0.28 * inner_rim + 0.10 * top_glint);
    return prism_finalize(float4(col, 1.0), inp.aa_mask);
}
