// Prism-Desk DirectWrite Glyph & Bitmap Atlas Shader (textured_glyph.hlsl)
// 在单次 Instanced DrawCall 中完成全屏文字与栅格图标绘制，支持逐实例裁剪与线性空间着色。

cbuffer SceneGlobals : register(b0)
{
    float2 viewport_size;
    float  window_corner_radius;
    float  enable_srgb_manual_encode;
    float4 punch_hole_ltrb;
    float4 punch_hole_params;
    float4 cursor_params;
};

Texture2D<float4> glyph_atlas : register(t0);
SamplerState      atlas_sampler : register(s0);

struct VSInput
{
    float2 quad_uv   : POSITION0;
    float4 dst_ltrb  : TEXCOORD0; // Physical pixel integer-snapped destination rect
    float4 uv_ltrb   : TEXCOORD1; // Normalized atlas UV rect
    float4 clip_ltrb : TEXCOORD2; // Physical pixel scissor clip rect
    float4 color_pm  : TEXCOORD3; // Premultiplied Linear RGBA tint
    float4 params    : TEXCOORD4; // x = AtlasSamplingMode (0 = GrayscaleMask, 1 = StraightRgba, 2 = PremultipliedRgba), y = layer_mode, z = corner_radius_px
};

struct PSInput
{
    float4 position  : SV_POSITION;
    float2 pixel_pos : TEXCOORD0;
    float2 uv        : TEXCOORD1;
    nointerpolation float4 clip_ltrb : TEXCOORD2;
    nointerpolation float4 color_pm  : TEXCOORD3;
    nointerpolation float4 params    : TEXCOORD4;
    nointerpolation float4 dst_ltrb  : TEXCOORD5;
};

float3 linear_to_srgb3(float3 l)
{
    l = saturate(l);
    float3 lo = l * 12.92;
    float3 hi = 1.055 * pow(max(l, 0.00001), 1.0 / 2.4) - 0.055;
    return (l <= 0.0031308) ? lo : hi;
}

float3 srgb_to_linear3(float3 c)
{
    c = saturate(c);
    float3 lo = c / 12.92;
    float3 hi = pow(max((c + 0.055) / 1.055, 0.00001), 2.4);
    return (c <= 0.04045) ? lo : hi;
}

PSInput vs_main(VSInput input)
{
    PSInput o;
    float2 px = lerp(input.dst_ltrb.xy, input.dst_ltrb.zw, input.quad_uv);
    float2 uv = lerp(input.uv_ltrb.xy, input.uv_ltrb.zw, input.quad_uv);
    float2 ndc = float2(
        (px.x / max(viewport_size.x, 1.0)) * 2.0 - 1.0,
        1.0 - (px.y / max(viewport_size.y, 1.0)) * 2.0
    );

    o.position  = float4(ndc, 0.0, 1.0);
    o.pixel_pos = px;
    o.uv        = uv;
    o.clip_ltrb = input.clip_ltrb;
    o.color_pm  = input.color_pm;
    o.params    = input.params;
    o.dst_ltrb  = input.dst_ltrb;
    return o;
}

float4 ps_main(PSInput input) : SV_TARGET
{
    float2 p = input.pixel_pos;
    if (p.x < input.clip_ltrb.x || p.x > input.clip_ltrb.z ||
        p.y < input.clip_ltrb.y || p.y > input.clip_ltrb.w)
    {
        discard;
    }

    float win_mask = 1.0;
    if (window_corner_radius > 0.5)
    {
        float2 win_half = viewport_size * 0.5;
        float rad = min(window_corner_radius, min(win_half.x, win_half.y));
        float2 q = abs(p - win_half) - win_half + rad;
        float d_win = min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - rad;
        win_mask = saturate(0.5 - d_win);
        if (win_mask <= 0.001)
            discard;
    }

    float corner_mask = 1.0;
    float corner_rad = input.params.z;
    if (corner_rad > 0.25)
    {
        float2 half_size = (input.dst_ltrb.zw - input.dst_ltrb.xy) * 0.5;
        float2 center = (input.dst_ltrb.xy + input.dst_ltrb.zw) * 0.5;
        float clamped_r = min(corner_rad, min(half_size.x, half_size.y));
        float2 qc = abs(p - center) - half_size + clamped_r;
        float d_corner = min(max(qc.x, qc.y), 0.0) + length(max(qc, 0.0)) - clamped_r;
        corner_mask = saturate(0.5 - d_corner);
        if (corner_mask <= 0.001)
            discard;
    }

    float4 tex = glyph_atlas.Sample(atlas_sampler, input.uv);
    float4 out_pm;

    if (input.params.x < 0.5)
    {
        // Mode 0 (GrayscaleMask): DirectWrite single-channel glyph coverage stored in .a channel.
        // Unpremultiply ink color before measuring linear luminance so semi-transparent text keeps accurate stem contrast.
        // Dark ink (ink_lum < 0.45) on bright/glass backgrounds uses lower gamma (~0.78) + subtle coverage gain
        // for crisp browser/macOS-grade strokes; light ink on dark surfaces stays clean (~1.06) without blooming.
        float cov = tex.a;
        if (cov <= 0.002)
            discard;
        float3 ink_rgb = input.color_pm.rgb / max(input.color_pm.a, 0.001);
        float ink_lum = dot(ink_rgb, float3(0.2126, 0.7152, 0.0722));
        float dark_factor = 1.0 - smoothstep(0.08, 0.45, ink_lum);
        float gamma_adj = lerp(1.06, 0.78, dark_factor);
        float cov_gain = lerp(1.0, 1.09, dark_factor);
        float adjusted_cov = saturate(pow(saturate(cov), gamma_adj) * cov_gain);
        out_pm = input.color_pm * adjusted_cov;
    }
    else if (input.params.x < 1.5)
    {
        // Mode 1 (StraightRgba): Straight-alpha sRGB RGBA8 -> Premultiplied Linear RGBA modulated by input.color_pm.
        if (tex.a <= 0.001)
            discard;
        float3 lin = srgb_to_linear3(tex.rgb);
        out_pm = float4(lin * tex.a, tex.a) * input.color_pm;
    }
    else
    {
        // Mode 2 (PremultipliedRgba): Texture is already Premultiplied sRGB RGBA8.
        // Safely unpremultiply in sRGB space, convert to linear, then re-multiply by alpha ONCE
        // (never multiply by tex.a twice, preventing dark/muddy fringes on semi-transparent edges).
        float a = tex.a;
        if (a <= 0.001)
            discard;
        float3 straight_srgb = (a > 1e-5) ? saturate(tex.rgb / max(a, 1e-5)) : float3(0.0, 0.0, 0.0);
        float3 lin = srgb_to_linear3(straight_srgb);
        out_pm = float4(lin * a, a) * input.color_pm;
    }

    out_pm *= win_mask * corner_mask;
    if (out_pm.a <= 0.001)
        discard;

    if (enable_srgb_manual_encode > 0.5)
    {
        float3 unpremul = out_pm.rgb / out_pm.a;
        float3 srgb = linear_to_srgb3(unpremul);
        return float4(srgb * out_pm.a, out_pm.a);
    }
    return out_pm;
}
