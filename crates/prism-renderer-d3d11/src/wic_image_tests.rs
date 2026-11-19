use super::*;
use crate::stage1_contract::GLYPH_ATLAS_NAMESPACE_BIT;
use windows::Win32::System::Com::COINIT_APARTMENTTHREADED;

/// 构造内存合法 PNG（含全透明脏 RGB 像素、半透明彩色像素、全不透明彩色像素）
fn build_test_rgba_png(width: u32, height: u32) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let px = match (x % 4, y % 2) {
                (0, 0) => [255u8, 0, 255, 0],
                (1, 0) => [200, 100, 50, 128],
                (2, 0) => [40, 180, 240, 192],
                (3, 0) => [30, 144, 255, 255],
                (_, 1) => [255, 255, 255, 64],
                _ => [0, 0, 0, 0],
            };
            raw.extend_from_slice(&px);
        }
    }

    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("write png header");
        writer.write_image_data(&raw).expect("write png data");
    }
    png_bytes
}

/// 构造左红 / 中绿 / 右蓝的 3:1 横幅 PNG（用于精准验证 Contain 等比缩放与 Cover 居中裁切）
fn build_tricolor_wide_png(width: u32, height: u32) -> Vec<u8> {
    let mut raw = Vec::with_capacity((width * height * 4) as usize);
    let t1 = width / 3;
    let t2 = (width * 2) / 3;
    for _y in 0..height {
        for x in 0..width {
            let px = if x < t1 {
                [240u8, 40, 40, 255]
            } else if x < t2 {
                [32u8, 210, 96, 255]
            } else {
                [40u8, 120, 245, 255]
            };
            raw.extend_from_slice(&px);
        }
    }
    let mut png_bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_bytes, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("write png header");
        writer.write_image_data(&raw).expect("write png data");
    }
    png_bytes
}

/// 构造内存合法 32-bit BGRA BMP（含 `BITMAPV4HEADER` Alpha 通道掩码，自顶向下负高度存储）
fn build_test_32bpp_bmp(width: u32, height: u32) -> Vec<u8> {
    let pixel_bytes = width * height * 4;
    let header_size = 108u32;
    let offset = 14u32 + header_size;
    let file_size = offset + pixel_bytes;

    let mut bmp = Vec::with_capacity(file_size as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&offset.to_le_bytes());

    bmp.extend_from_slice(&header_size.to_le_bytes());
    bmp.extend_from_slice(&(width as i32).to_le_bytes());
    bmp.extend_from_slice(&(-(height as i32)).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&32u16.to_le_bytes());
    bmp.extend_from_slice(&3u32.to_le_bytes());
    bmp.extend_from_slice(&pixel_bytes.to_le_bytes());
    bmp.extend_from_slice(&2835u32.to_le_bytes());
    bmp.extend_from_slice(&2835u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&0x00FF_0000u32.to_le_bytes());
    bmp.extend_from_slice(&0x0000_FF00u32.to_le_bytes());
    bmp.extend_from_slice(&0x0000_00FFu32.to_le_bytes());
    bmp.extend_from_slice(&0xFF00_0000u32.to_le_bytes());
    bmp.extend_from_slice(&0x7352_4742u32.to_le_bytes());
    bmp.extend_from_slice(&[0u8; 48]);

    for y in 0..height {
        for x in 0..width {
            let (r, g, b, a) = if (x + y) % 2 == 0 {
                (220u8, 80u8, 40u8, 128u8)
            } else {
                (20u8, 160u8, 90u8, 255u8)
            };
            bmp.extend_from_slice(&[b, g, r, a]);
        }
    }
    bmp
}

fn build_test_ico_from_png(png_bytes: &[u8], width: u8, height: u8) -> Vec<u8> {
    let mut ico = Vec::with_capacity(22 + png_bytes.len());
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.push(width);
    ico.push(height);
    ico.push(0);
    ico.push(0);
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&32u16.to_le_bytes());
    ico.extend_from_slice(&(png_bytes.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(png_bytes);
    ico
}

#[test]
fn decode_png_premultiplied_channels_and_high_quality_scaling() {
    let png = build_test_rgba_png(8, 6);
    let decoded = decode_image_bytes(&png, None).expect("decode valid RGBA PNG");
    assert_eq!(decoded.width_px, 8);
    assert_eq!(decoded.height_px, 6);
    assert!(decoded.check_premultiplied_invariant());

    assert_eq!(&decoded.premul_rgba8[0..4], &[0, 0, 0, 0]);
    let p1 = &decoded.premul_rgba8[4..8];
    assert_eq!(p1[3], 128);
    assert!((p1[0] as i16 - 100).abs() <= 1, "unexpected R_pm: {p1:?}");
    assert!((p1[1] as i16 - 50).abs() <= 1, "unexpected G_pm: {p1:?}");
    assert!((p1[2] as i16 - 25).abs() <= 1, "unexpected B_pm: {p1:?}");
    assert_eq!(&decoded.premul_rgba8[12..16], &[30, 144, 255, 255]);

    let upscaled = decode_image_bytes(&png, Some((29, 21))).expect("upscale PNG");
    assert_eq!((upscaled.width_px, upscaled.height_px), (29, 21));
    assert!(upscaled.check_premultiplied_invariant());

    let downscaled = decode_image_bytes(&png, Some((3, 2))).expect("downscale PNG");
    assert_eq!((downscaled.width_px, downscaled.height_px), (3, 2));
    assert!(downscaled.check_premultiplied_invariant());
}

#[test]
fn decode_png_with_image_fit_contain_and_cover_preserves_aspect() {
    // 90x30 (3:1) 左红/中绿/右蓝 -> 目标 60x60
    let png = build_tricolor_wide_png(90, 30);

    // Contain: 90x30 内接 60x60 应得 60x20，完整保留左红/中绿/右蓝
    let contained = decode_image_bytes_with_fit(&png, Some((60, 60)), ImageFit::Contain)
        .expect("decode Contain");
    assert_eq!((contained.width_px, contained.height_px), (60, 20));
    assert!(contained.check_premultiplied_invariant());
    let mid_row = 10 * 60 * 4;
    assert!(contained.premul_rgba8[mid_row + 4 * 4] > 200, "left band should stay red");
    assert!(contained.premul_rgba8[mid_row + 30 * 4 + 1] > 180, "center band should stay green");
    assert!(contained.premul_rgba8[mid_row + 55 * 4 + 2] > 200, "right band should stay blue");

    // Cover: 90x30 铺满 60x60 应居中裁切出中间 30x30（纯绿区）并输出 60x60
    let covered = decode_image_bytes_with_fit(&png, Some((60, 60)), ImageFit::Cover)
        .expect("decode Cover");
    assert_eq!((covered.width_px, covered.height_px), (60, 60));
    assert!(covered.check_premultiplied_invariant());
    let center_px = &covered.premul_rgba8[(30 * 60 + 30) * 4..(30 * 60 + 31) * 4];
    let left_edge_px = &covered.premul_rgba8[(30 * 60 + 4) * 4..(30 * 60 + 5) * 4];
    assert!(center_px[1] > 180 && center_px[0] < 60, "cover center must be green: {center_px:?}");
    assert!(left_edge_px[1] > 180 && left_edge_px[0] < 80, "cover left edge must be cropped inside green band: {left_edge_px:?}");

    // Cache key differentiation across ImageFit modes
    let kf = compute_image_atlas_key_with_fit(&png, Some((60, 60)), ImageFit::Fill);
    let kc = compute_image_atlas_key_with_fit(&png, Some((60, 60)), ImageFit::Contain);
    let kv = compute_image_atlas_key_with_fit(&png, Some((60, 60)), ImageFit::Cover);
    assert_eq!(kf, compute_image_atlas_key(&png, Some((60, 60))));
    assert_ne!(kf, kc);
    assert_ne!(kf, kv);
    assert_ne!(kc, kv);
}

#[test]
fn decode_bmp_ico_and_file_roundtrip() {
    let bmp = build_test_32bpp_bmp(6, 4);
    let decoded_bmp = decode_image_bytes(&bmp, None).expect("decode 32bpp BMP");
    assert_eq!((decoded_bmp.width_px, decoded_bmp.height_px), (6, 4));
    assert!(decoded_bmp.check_premultiplied_invariant());

    let px0 = &decoded_bmp.premul_rgba8[0..4];
    assert_eq!(px0[3], 128);
    assert!((px0[0] as i16 - 110).abs() <= 1, "BMP R_pm mismatch: {px0:?}");
    assert!((px0[1] as i16 - 40).abs() <= 1, "BMP G_pm mismatch: {px0:?}");
    assert!((px0[2] as i16 - 20).abs() <= 1, "BMP B_pm mismatch: {px0:?}");

    let png = build_test_rgba_png(16, 16);
    let ico = build_test_ico_from_png(&png, 16, 16);
    let decoded_ico = decode_image_bytes(&ico, Some((24, 24))).expect("decode ICO @ 1.5x");
    assert_eq!((decoded_ico.width_px, decoded_ico.height_px), (24, 24));
    assert!(decoded_ico.check_premultiplied_invariant());

    let tmp_path = std::env::temp_dir().join(format!(
        "prism_wic_test_{}_{}.png",
        std::process::id(),
        compute_image_atlas_key(&png, None)
    ));
    std::fs::write(&tmp_path, &png).expect("write temp png");
    let file_res = decode_image_file(&tmp_path, Some((12, 9)));
    let _ = std::fs::remove_file(&tmp_path);

    let file_img = file_res.expect("decode_image_file must succeed");
    assert_eq!((file_img.width_px, file_img.height_px), (12, 9));
    assert!(file_img.check_premultiplied_invariant());

    let k1 = compute_image_atlas_key(&png, Some((16, 16)));
    let k2 = compute_image_atlas_key(&png, Some((24, 24)));
    assert_ne!(k1, k2);
    assert_eq!(k1 & GLYPH_ATLAS_NAMESPACE_BIT, 0);
}

#[test]
fn corrupted_inputs_and_sta_thread_never_panic() {
    assert_eq!(decode_image_bytes(&[], None), Err(WicDecodeError::EmptyInput));
    assert!(decode_image_bytes(b"not an image at all", None).is_err());
    assert!(decode_image_bytes(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00], None).is_err());

    let valid_png = build_test_rgba_png(4, 4);
    assert!(matches!(
        decode_image_bytes(&valid_png, Some((0, 16))),
        Err(WicDecodeError::InvalidDimensions { width: 0, height: 16 })
    ));
    assert!(matches!(
        decode_image_bytes(&valid_png, Some((16, 0))),
        Err(WicDecodeError::InvalidDimensions { width: 16, height: 0 })
    ));
    assert!(matches!(
        decode_image_bytes(&valid_png, Some((MAX_DECODE_DIMENSION_PX + 1, 16))),
        Err(WicDecodeError::InvalidDimensions { .. })
    ));
    assert!(decode_image_file(Path::new(""), None).is_err());
    assert!(decode_image_file(Path::new("Z:\\__nonexistent_prism_wic_file__.png"), None).is_err());

    let png_for_sta = valid_png.clone();
    let sta_join = std::thread::spawn(move || {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        assert!(hr == S_OK || hr == S_FALSE);
        let res = decode_image_bytes(&png_for_sta, Some((8, 8)));
        unsafe {
            CoUninitialize();
        }
        res
    })
    .join()
    .expect("STA thread must not panic");

    let sta_img = sta_join.expect("WIC decode on STA thread must succeed cleanly");
    assert_eq!((sta_img.width_px, sta_img.height_px), (8, 8));
    assert!(sta_img.check_premultiplied_invariant());
}
