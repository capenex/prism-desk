//! 原生 Win32 WIC（`IWICImagingFactory`）内存与文件图像解码模块桩（Track B 实现目标）
//!
//! 目标契约输出：[`crate::stage1_contract::DecodedPremulImage`]（标准 `Premultiplied RGBA8`）。

#[cfg(test)]
mod tests {
    use crate::stage1_contract::DecodedPremulImage;

    #[test]
    fn wic_module_stub_ready() {
        let empty = DecodedPremulImage {
            width_px: 0,
            height_px: 0,
            premul_rgba8: Vec::new(),
        };
        assert!(empty.check_premultiplied_invariant());
    }
}
