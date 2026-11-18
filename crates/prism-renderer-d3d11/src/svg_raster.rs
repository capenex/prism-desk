//! 零外部依赖轻量图标级 SVG 路径解析与抗锯齿光栅化模块桩（Track B 实现目标）
//!
//! 目标契约输入/输出：[`crate::stage1_contract::SvgRasterSpec`] -> [`crate::stage1_contract::DecodedPremulImage`]。

#[cfg(test)]
mod tests {
    use crate::stage1_contract::SvgRasterSpec;

    #[test]
    fn svg_raster_module_stub_ready() {
        let spec = SvgRasterSpec {
            target_width_px: 24,
            target_height_px: 24,
            tint_rgba: Some([255, 255, 255, 255]),
        };
        assert_eq!(spec.target_width_px, 24);
    }
}
