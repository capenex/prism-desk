// Demo Material Cartridge: Iridescent Holographic Foil Card
// u0: rgb = base linear tint (alpha > 0 overrides default), a = surface opacity
// u1: x = speed, y = iridescence intensity, z = hover boost (0..1), w = rim width px
#include "../material_prelude.hlsli"

float4 ps_material(MaterialPSInput inp) : SV_TARGET
{
    if (inp.aa_mask <= 0.001)
        discard;

    float3 base_tint = (u0.a > 0.001) ? u0.rgb : float3(0.032, 0.048, 0.095);
    float alpha = (u0.a > 0.001) ? saturate(u0.a) : 0.94;
    float speed = (u1.x > 0.001) ? u1.x : 1.0;
    float intensity = (u1.y > 0.001) ? saturate(u1.y) : 0.78;
    float hover = saturate(u1.z);
    float rim_w = max((u1.w > 0.001) ? u1.w : 1.6, 0.6) * prism_dpi_scale();

    float2 uv = inp.uv;
    float t = prism_time() * speed;

    // Cursor-reactive tilt & specular focus
    float2 focus_uv = float2(0.28 + 0.14 * sin(t * 0.7), 0.24 + 0.10 * cos(t * 0.55));
    float cursor_boost = hover * 0.35;
    if (prism_cursor_active())
    {
        float2 c_uv = (prism_cursor_px() - mat_rect_ltrb.xy) / max(inp.size_px, float2(1.0, 1.0));
        focus_uv = lerp(focus_uv, clamp(c_uv, -0.4, 1.4), 0.85);
        float c_dist = length(c_uv - 0.5);
        cursor_boost = max(cursor_boost, saturate(1.15 - c_dist) * 0.45);
    }

    // Smooth dark satin substrate with subtle depth gradient
    float3 substrate = base_tint * lerp(1.18, 0.78, saturate(uv.y * 0.85 + uv.x * 0.15));

    // Iridescent thin-film interference band + fine micro-diffraction
    float diag = uv.x * 2.15 + uv.y * 1.10 + dot(uv - focus_uv, float2(1.6, -0.9));
    float phase = diag * 3.2 + t * 0.9;
    float3 spectrum = 0.5 + 0.5 * cos(phase + float3(0.0, 2.094, 4.188));
    spectrum = lerp(float3(0.55, 0.72, 1.0), spectrum, 0.72);

    float sheen_band = exp(-pow(length((uv - focus_uv) * float2(1.0, 1.35)), 2.0) * 3.8);
    float sweep = exp(-pow(frac(uv.x * 0.65 - uv.y * 0.35 + t * 0.12) - 0.5, 2.0) * 38.0);
    float micro = 0.94 + 0.06 * sin((uv.x * 1.35 + uv.y * 0.55) * 48.0);

    float3 holo = spectrum * ((0.09 + 0.23 * sheen_band + 0.14 * sweep) * intensity * (1.0 + cursor_boost)) * micro;

    // Crisp chromatic bevel rim along rounded SDF perimeter
    float rim = exp(-abs(inp.sdf_dist) / max(rim_w * 0.65, 0.55));
    float top_light = saturate(1.15 - uv.y * 0.9 - uv.x * 0.35);
    float3 rim_spectrum = 0.55 + 0.45 * cos(atan2(uv.y - 0.5, uv.x - 0.5) * 2.0 + t * 0.8 + float3(0.3, 2.2, 4.3));
    float3 rim_col = rim_spectrum * rim * (0.45 + 0.48 * top_light + 0.32 * cursor_boost);

    float3 col = substrate + holo + rim_col;
    return prism_finalize(float4(col, alpha), inp.aa_mask);
}
