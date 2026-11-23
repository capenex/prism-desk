// Demo Material Cartridge (ps_4_0): Sleek Offscreen Surface Viewer (t3 / t4)
// u0: x = slot (0 = t3 primary, 1 = t4 secondary), y = palette mode (0 = Reaction-Diffusion Turing, 1 = HDR Particle Nebula)
// u0: z = exposure / contrast boost (default 1.0), w = rim accent hue shift
#include "../material_prelude.hlsli"

float3 aces_tonemap(float3 x)
{
    const float a = 2.51;
    const float b = 0.03;
    const float c = 2.43;
    const float d = 0.59;
    const float e = 0.14;
    return saturate((x * (a * x + b)) / (x * (c * x + d) + e));
}

float3 turing_palette(float v, float ridge)
{
    // Deep abyssal navy -> luminous turquoise-cyan -> warm pearl-gold crest
    float t = saturate(v * 2.45);
    float3 c0 = float3(0.006, 0.013, 0.034);
    float3 c1 = float3(0.014, 0.115, 0.225);
    float3 c2 = float3(0.068, 0.540, 0.640);
    float3 c3 = float3(0.920, 0.800, 0.460);

    float3 col = lerp(c0, c1, smoothstep(0.03, 0.28, t));
    col = lerp(col, c2, smoothstep(0.24, 0.62, t));
    col = lerp(col, c3, smoothstep(0.58, 0.96, t));

    // Tactile coral ridge micro-specular highlight
    col += float3(0.24, 0.62, 0.72) * ridge * 0.44;
    return col;
}

float4 ps_material(MaterialPSInput inp) : SV_TARGET
{
    if (inp.aa_mask <= 0.001)
        discard;

    float use_t4   = u0.x;
    float mode     = u0.y;
    float exposure = (u0.z > 0.001) ? u0.z : 1.0;

    float2 uv = inp.uv;
    float4 raw = (use_t4 >= 0.5) ? prism_sample_offscreen_2(uv) : prism_sample_offscreen(uv);

    float3 col = float3(0.0, 0.0, 0.0);
    if (mode < 0.5)
    {
        // Gray-Scott Reaction-Diffusion Turing surface with subtle 3D emboss lighting
        float v = raw.g;
        float2 grad = float2(ddx(v), ddy(v));
        float emboss = saturate(dot(normalize(float3(grad * 18.0, 0.35)), normalize(float3(-0.45, -0.55, 0.70))));
        col = turing_palette(v, raw.b) * (0.76 + 0.48 * emboss) * exposure;

        // Subtle vignette framing
        float vig = 1.0 - 0.22 * dot(uv - 0.5, uv - 0.5) * 2.2;
        col *= saturate(vig);
    }
    else
    {
        // HDR Compute Particle Nebula with deep space substrate + ACES filmic bloom
        float dist_c = length((uv - 0.5) * float2(1.15, 1.0));
        float3 space_bg = lerp(float3(0.020, 0.032, 0.072), float3(0.006, 0.009, 0.020), smoothstep(0.0, 0.78, dist_c));

        // Subtle precision coordinate reticle grid
        float2 g = abs(frac(uv * float2(8.0, 6.0) + 0.5) - 0.5);
        float grid = (1.0 - smoothstep(0.0, 0.018, min(g.x, g.y))) * 0.028;
        space_bg += float3(0.18, 0.34, 0.62) * grid;

        // Sample soft 5-tap bloom neighborhood from HDR offscreen texture
        float2 texel = 1.5 / max(inp.size_px, float2(1.0, 1.0));
        float3 b1 = (use_t4 >= 0.5)
            ? (prism_sample_offscreen_2(uv + float2(texel.x, 0.0)).rgb
             + prism_sample_offscreen_2(uv - float2(texel.x, 0.0)).rgb
             + prism_sample_offscreen_2(uv + float2(0.0, texel.y)).rgb
             + prism_sample_offscreen_2(uv - float2(0.0, texel.y)).rgb) * 0.25
            : (prism_sample_offscreen(uv + float2(texel.x, 0.0)).rgb
             + prism_sample_offscreen(uv - float2(texel.x, 0.0)).rgb
             + prism_sample_offscreen(uv + float2(0.0, texel.y)).rgb
             + prism_sample_offscreen(uv - float2(0.0, texel.y)).rgb) * 0.25;

        float3 hdr = space_bg + (raw.rgb * 1.15 + b1 * 0.55) * exposure;
        col = aces_tonemap(hdr);
    }

    // Subtle upper-edge glass sheen & crisp rounded SDF bevel border
    float top_sheen = exp(-uv.y * 5.2) * 0.055;
    col += float3(0.65, 0.80, 1.00) * top_sheen;

    float rim_w = 1.4 * prism_dpi_scale();
    float rim = exp(-abs(inp.sdf_dist) / max(rim_w * 0.65, 0.55));
    float3 rim_tint = (mode < 0.5) ? float3(0.24, 0.78, 0.86) : float3(0.56, 0.52, 0.98);
    float rim_light = 0.38 + 0.55 * saturate(1.1 - uv.y * 0.9);
    col += rim_tint * rim * rim_light * 0.62;

    return prism_finalize(float4(col, 1.0), inp.aa_mask);
}
