//! 内嵌矢量图标、富排版演示资产与无依赖 WIC 图像字节生成器

use std::path::PathBuf;

pub const EMBEDDED_RICH_DOC_HTML: &str = include_str!("../../../assets/rich_doc_demo.html");

/// Stage 1 内联多色棱镜徽标 SVG（检验 `<polygon>` / `<path>` / `<circle>` 解析面积抗锯齿与预乘合成）
pub const SVG_STAGE1_PRISM_BADGE: &str = r##"<svg viewBox="0 0 48 48">
  <rect x="3" y="3" width="42" height="42" rx="10" fill="#EFF6FF" stroke="#BAE6FD" stroke-width="1.6"/>
  <polygon points="24,9 38,35 10,35" fill="#0284C7" fill-opacity="0.16" stroke="#0284C7" stroke-width="2.2" stroke-linejoin="round"/>
  <path d="M24 9 L24 35 L38 35 Z" fill="#0EA5E9" fill-opacity="0.28"/>
  <path d="M8 25 L21 22 L39 16" fill="none" stroke="#0284C7" stroke-width="2.0" stroke-linecap="round"/>
  <path d="M24 22 L39 25" fill="none" stroke="#10B981" stroke-width="2.0" stroke-linecap="round"/>
  <circle cx="24" cy="22" r="3.2" fill="#0284C7"/>
  <circle cx="38" cy="25" r="2.4" fill="#10B981"/>
</svg>"##;

/// Stage 1 内联主题跟随单色几何罗盘 SVG（检验多倍率整数物理像素对齐与 GPU 动态主题着色）
pub const SVG_STAGE1_COMPASS: &str = r##"<svg viewBox="0 0 24 24">
  <circle cx="12" cy="12" r="9.2" fill="none" stroke="currentColor" stroke-width="1.8"/>
  <polygon points="16.2,7.8 13.6,13.6 7.8,16.2 10.4,10.4" fill="currentColor" fill-opacity="0.24" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>
  <circle cx="12" cy="12" r="1.5" fill="currentColor"/>
</svg>"##;

pub fn resolve_rich_doc_asset_path() -> PathBuf {
    let rel = PathBuf::from("assets").join("rich_doc_demo.html");
    if rel.is_file() {
        return rel;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for anc in [
                dir.join("assets").join("rich_doc_demo.html"),
                dir.join("..")
                    .join("..")
                    .join("assets")
                    .join("rich_doc_demo.html"),
            ] {
                if anc.is_file() {
                    return anc;
                }
            }
        }
    }
    rel
}

/// 生成 16x16 RGBA 系统托盘棱镜图标（零外部 .ico 文件依赖）
pub fn build_tray_icon_rgba() -> Vec<u8> {
    const S: usize = 16;
    let mut buf = Vec::with_capacity(S * S * 4);
    for y in 0..S {
        for x in 0..S {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = fx - 8.0;
            let dy = fy - 8.0;
            let box_d = dx.abs().max(dy.abs()) - 6.8;
            let bg_a = (0.7 - box_d).clamp(0.0, 1.0);

            // 内部棱镜三角形判定
            let in_tri = fy >= 3.2
                && fy <= 12.6
                && (fx - 8.0).abs() <= (fy - 3.2) * 0.55;
            let (r, g, b) = if in_tri {
                (248.0, 250.0, 252.0)
            } else {
                (2.0, 132.0, 199.0)
            };
            buf.extend_from_slice(&[
                r as u8,
                g as u8,
                b as u8,
                (bg_a * 255.0).round().clamp(0.0, 255.0) as u8,
            ]);
        }
    }
    buf
}

/// 生成合法的 RFC-2083 标准 RGBA8 PNG 内存字节流（96x60 北欧冰川山脊微缩画）
pub fn build_embedded_nordic_png() -> Vec<u8> {
    const W: u32 = 96;
    const H: u32 = 60;

    fn crc32_ieee(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in bytes {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if (crc & 1) != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
        let crc_start = out.len();
        out.extend_from_slice(tag);
        out.extend_from_slice(payload);
        let crc = crc32_ieee(&out[crc_start..]);
        out.extend_from_slice(&crc.to_be_bytes());
    }

    let mut raw_scanlines = Vec::with_capacity((H * (1 + W * 4)) as usize);
    for y in 0..H {
        raw_scanlines.push(0u8);
        let yf = y as f32 / (H - 1) as f32;
        for x in 0..W {
            let xf = x as f32 / (W - 1) as f32;

            let rx = 7.0f32;
            let qx = ((x as f32 + 0.5) - W as f32 * 0.5).abs() - (W as f32 * 0.5 - rx);
            let qy = ((y as f32 + 0.5) - H as f32 * 0.5).abs() - (H as f32 * 0.5 - rx);
            let dist = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rx;
            let mask_a = (0.5 - dist).clamp(0.0, 1.0);

            let mut r = 224.0 + (186.0 - 224.0) * yf;
            let mut g = 242.0 + (230.0 - 242.0) * yf;
            let mut b = 254.0 + (253.0 - 254.0) * yf;

            let sun_d = ((x as f32 - 70.0).hypot(y as f32 - 17.0)) - 8.5;
            let sun_cov = (0.6 - sun_d).clamp(0.0, 1.0);
            r += (251.0 - r) * sun_cov;
            g += (191.0 - g) * sun_cov;
            b += (36.0 - b) * sun_cov;

            let ridge_far = 36.0 - 13.0 * (1.0 - ((xf - 0.34) * 3.1).abs()).max(0.0);
            let far_cov = ((y as f32 - ridge_far) * 0.9).clamp(0.0, 1.0);
            r += (2.0 - r) * far_cov;
            g += (132.0 - g) * far_cov;
            b += (199.0 - b) * far_cov;

            let ridge_near = 43.0 - 15.0 * (1.0 - ((xf - 0.66) * 2.9).abs()).max(0.0);
            let near_cov = ((y as f32 - ridge_near) * 0.95).clamp(0.0, 1.0);
            r += (30.0 - r) * near_cov;
            g += (41.0 - g) * near_cov;
            b += (59.0 - b) * near_cov;

            let border_cov = (1.1 - dist.abs()).clamp(0.0, 1.0) * 0.38;
            r += (2.0 - r) * border_cov;
            g += (132.0 - g) * border_cov;
            b += (199.0 - b) * border_cov;

            raw_scanlines.extend_from_slice(&[
                r.round().clamp(0.0, 255.0) as u8,
                g.round().clamp(0.0, 255.0) as u8,
                b.round().clamp(0.0, 255.0) as u8,
                (mask_a * 255.0).round().clamp(0.0, 255.0) as u8,
            ]);
        }
    }

    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &byte in &raw_scanlines {
        s1 = (s1 + byte as u32) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    let adler32 = (s2 << 16) | s1;

    let block_len = raw_scanlines.len() as u16;
    let mut zlib = Vec::with_capacity(raw_scanlines.len() + 11);
    zlib.extend_from_slice(&[0x78, 0x01, 0x01]);
    zlib.extend_from_slice(&block_len.to_le_bytes());
    zlib.extend_from_slice(&(!block_len).to_le_bytes());
    zlib.extend_from_slice(&raw_scanlines);
    zlib.extend_from_slice(&adler32.to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&W.to_be_bytes());
    ihdr[4..8].copy_from_slice(&H.to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = 6;
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);
    png
}

/// 生成合法的 32-bit BGRA BMP 内存字节流（36x36 同心冰川几何图样）
pub fn build_embedded_glacier_bmp() -> Vec<u8> {
    const S: i32 = 36;
    let pixel_bytes = (S * S * 4) as u32;
    let file_size = 54u32 + pixel_bytes;
    let mut bmp = Vec::with_capacity(file_size as usize);

    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&54u32.to_le_bytes());

    bmp.extend_from_slice(&40u32.to_le_bytes());
    bmp.extend_from_slice(&S.to_le_bytes());
    bmp.extend_from_slice(&(-S).to_le_bytes());
    bmp.extend_from_slice(&1u16.to_le_bytes());
    bmp.extend_from_slice(&32u16.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&pixel_bytes.to_le_bytes());
    bmp.extend_from_slice(&2835i32.to_le_bytes());
    bmp.extend_from_slice(&2835i32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());

    let c = S as f32 * 0.5;
    for y in 0..S {
        for x in 0..S {
            let dx = (x as f32 + 0.5) - c;
            let dy = (y as f32 + 0.5) - c;
            let d = dx.hypot(dy);
            let outer_a = (16.8 - d).clamp(0.0, 1.0);
            let ring = (1.0 - ((d - 11.2).abs() - 1.5).max(0.0)).clamp(0.0, 1.0);
            let core = (5.4 - d).clamp(0.0, 1.0);

            let mut r = 224.0;
            let mut g = 242.0;
            let mut b = 254.0;

            r += (2.0 - r) * ring;
            g += (132.0 - g) * ring;
            b += (199.0 - b) * ring;

            r += (16.0 - r) * core;
            g += (185.0 - g) * core;
            b += (129.0 - b) * core;

            bmp.extend_from_slice(&[
                b.round().clamp(0.0, 255.0) as u8,
                g.round().clamp(0.0, 255.0) as u8,
                r.round().clamp(0.0, 255.0) as u8,
                (outer_a * 255.0).round().clamp(0.0, 255.0) as u8,
            ]);
        }
    }
    bmp
}
