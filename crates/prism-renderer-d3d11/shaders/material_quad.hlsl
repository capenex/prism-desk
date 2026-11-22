// Shared 4-vertex TriangleStrip quad VS for all pluggable Material Cartridges (SV_VertexID, 0 VB)
#define PRISM_MATERIAL_VS_ONLY
#include "material_prelude.hlsli"

MaterialVSOut vs_material(uint vid : SV_VertexID)
{
    float2 quad_uv = float2((vid & 1u) ? 1.0 : 0.0, (vid & 2u) ? 1.0 : 0.0);
    float pad = max(mat_meta.y, 1.5);
    float2 bbox_min = max(mat_rect_ltrb.xy - pad, mat_clip_ltrb.xy);
    float2 bbox_max = min(mat_rect_ltrb.zw + pad, mat_clip_ltrb.zw);
    if (bbox_max.x < bbox_min.x || bbox_max.y < bbox_min.y)
    {
        bbox_max = bbox_min;
    }

    float2 px = lerp(bbox_min, bbox_max, quad_uv);
    float2 vp = max(viewport_size, float2(1.0, 1.0));
    float2 ndc = float2((px.x / vp.x) * 2.0 - 1.0, 1.0 - (px.y / vp.y) * 2.0);

    float2 size_px = max(mat_rect_ltrb.zw - mat_rect_ltrb.xy, float2(1.0, 1.0));
    float2 local_px = px - mat_rect_ltrb.xy;

    MaterialVSOut o;
    o.sv_pos    = float4(ndc, 0.0, 1.0);
    o.pos_px    = px;
    o.local_px  = local_px;
    o.uv        = local_px / size_px;
    o.size_px   = size_px;
    o.screen_uv = px / vp;
    return o;
}
