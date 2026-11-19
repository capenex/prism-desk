//! 零外部依赖轻量图标级 SVG 路径解析与精确解析面积抗锯齿光栅化引擎
//!
//! 纯 Rust 实现（0 第三方 crate、0 C/C++ DLL、零运行时 unwrap/expect 恐慌调用）：
//! - 支持 `<svg viewBox width height preserveAspectRatio>`、`<g>` 层级样式与变换继承；
//! - 支持 `<path d="...">`（完整 `M/m, L/l, H/h, V/v, C/c, S/s, Q/q, T/t, A/a, Z/z`）、
//!   `<rect>`（含 `rx/ry` 圆角）、`<circle>`、`<ellipse>`、`<line>`、`<polyline>`、`<polygon>`；
//! - 支持 `fill`、`fill-rule`（`nonzero`/`evenodd`）、`stroke`、`stroke-width`、
//!   `stroke-linecap`（`butt`/`round`/`square`）、`stroke-linejoin`（`miter`/`round`/`bevel`）、
//!   `stroke-miterlimit`、`opacity`、`fill-opacity`、`stroke-opacity`、`color`、`style`、`transform`；
//! - 支持 `#RGB`、`#RGBA`、`#RRGGBB`、`#RRGGBBAA`、`rgb(...)`、`rgba(...)`、基础命名色、`none`、`currentColor`
//!   及 [`SvgRasterSpec::tint_rgba`] 主题着色覆盖；
//! - 采用扫描线有向梯形精确解析面积抗锯齿（Analytic Signed-Area Coverage）与预乘空间 Porter-Duff 合成，
//!   输出无黑边、锐利平滑的标准 [`DecodedPremulImage`]。

use crate::stage1_contract::{sanitize_bitmap_atlas_key, DecodedPremulImage, SvgRasterSpec};
use std::f32::consts::{PI, TAU};
use std::fmt;

/// 单张光栅化 SVG 允许的最大物理像素尺寸。
pub const MAX_SVG_RASTER_DIMENSION_PX: u32 = 8_192;

/// XML 最大嵌套层数保护，防止恶意深度嵌套导致调用栈溢出。
const MAX_XML_DEPTH: usize = 64;

/// SVG 解析与光栅化错误类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SvgRasterError {
    /// 输入 SVG 文本为空
    EmptyInput,
    /// 目标物理尺寸非法（为 0 或超出上限）
    InvalidTargetDimensions { width: u32, height: u32 },
    /// XML 语法畸形（未闭合标签、未闭合引号、标签不匹配或超出嵌套深度）
    MalformedXml(String),
    /// 未找到合法的 `<svg>` 根元素
    MissingSvgRoot,
    /// `<svg>` 的 `viewBox` 或根视口尺寸非法（`<= 0` 或非有限数）
    InvalidViewport(String),
    /// 像素缓冲区大小溢出
    BufferOverflow { width: u32, height: u32 },
}

impl fmt::Display for SvgRasterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => write!(f, "SVG XML input is empty"),
            Self::InvalidTargetDimensions { width, height } => write!(
                f,
                "Invalid SVG target dimensions: {width}x{height} (must be within 1..={MAX_SVG_RASTER_DIMENSION_PX})"
            ),
            Self::MalformedXml(msg) => write!(f, "Malformed SVG XML: {msg}"),
            Self::MissingSvgRoot => write!(f, "Missing <svg> root element"),
            Self::InvalidViewport(msg) => write!(f, "Invalid SVG viewport/viewBox: {msg}"),
            Self::BufferOverflow { width, height } => {
                write!(f, "SVG pixel buffer overflow for {width}x{height}")
            }
        }
    }
}

impl std::error::Error for SvgRasterError {}

impl From<SvgRasterError> for String {
    fn from(err: SvgRasterError) -> Self {
        err.to_string()
    }
}

/// 为 SVG 文本与 [`SvgRasterSpec`] 计算稳定的 63-bit 图集缓存键（Bit 63 恒为 `0`，绝不与字形键碰撞）。
pub fn compute_svg_atlas_key(svg_xml: &str, spec: &SvgRasterSpec) -> u64 {
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for &b in svg_xml.as_bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    let tint_packed = match spec.tint_rgba {
        Some([r, g, b, a]) => u32::from_le_bytes([r, g, b, a]) as u64 | (1u64 << 32),
        None => 0,
    };
    h ^= ((spec.target_width_px as u64) << 32) | (spec.target_height_px as u64);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= tint_packed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^= h >> 31;
    sanitize_bitmap_atlas_key(h)
}

/// 将轻量 SVG 文本光栅化为目标物理像素尺寸的标准 `Premultiplied RGBA8` 位图。
pub fn rasterize_svg(
    svg_xml: &str,
    spec: &SvgRasterSpec,
) -> Result<DecodedPremulImage, SvgRasterError> {
    if svg_xml.trim().is_empty() {
        return Err(SvgRasterError::EmptyInput);
    }
    let out_w = spec.target_width_px;
    let out_h = spec.target_height_px;
    if out_w == 0
        || out_h == 0
        || out_w > MAX_SVG_RASTER_DIMENSION_PX
        || out_h > MAX_SVG_RASTER_DIMENSION_PX
    {
        return Err(SvgRasterError::InvalidTargetDimensions {
            width: out_w,
            height: out_h,
        });
    }

    let pixel_count =
        (out_w as usize)
            .checked_mul(out_h as usize)
            .ok_or(SvgRasterError::BufferOverflow {
                width: out_w,
                height: out_h,
            })?;
    let byte_count = pixel_count
        .checked_mul(4)
        .ok_or(SvgRasterError::BufferOverflow {
            width: out_w,
            height: out_h,
        })?;

    let root = parse_svg_xml_tree(svg_xml)?;
    let svg_node = find_svg_root(&root).ok_or(SvgRasterError::MissingSvgRoot)?;
    let root_xform = compute_viewport_transform(svg_node, out_w as f32, out_h as f32)?;

    if matches!(spec.tint_rgba, Some([_, _, _, 0])) {
        return Ok(DecodedPremulImage {
            width_px: out_w,
            height_px: out_h,
            premul_rgba8: vec![0u8; byte_count],
        });
    }

    let mut canvas = PremulCanvas::new(out_w, out_h, pixel_count);
    let mut rast = AnalyticRasterizer::new(out_w, out_h);

    let tint_rgb = spec.tint_rgba.map(|[r, g, b, _]| [r, g, b]);
    let tint_alpha_mul = spec
        .tint_rgba
        .map(|[_, _, _, a]| a as f32 / 255.0)
        .unwrap_or(1.0);

    let mut base_style = RenderStyle::default_svg_root();
    if let Some([r, g, b]) = tint_rgb {
        base_style.current_color = [r, g, b, 255];
    }

    render_element(
        svg_node,
        &base_style,
        root_xform,
        tint_rgb,
        &mut canvas,
        &mut rast,
        true,
    );

    let mut out_bytes = Vec::with_capacity(byte_count);
    for px in &canvas.pixels {
        let a = ((px[3] * tint_alpha_mul).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        let r = (((px[0] * tint_alpha_mul).clamp(0.0, 1.0) * 255.0 + 0.5) as u8).min(a);
        let g = (((px[1] * tint_alpha_mul).clamp(0.0, 1.0) * 255.0 + 0.5) as u8).min(a);
        let b = (((px[2] * tint_alpha_mul).clamp(0.0, 1.0) * 255.0 + 0.5) as u8).min(a);
        out_bytes.extend_from_slice(&[r, g, b, a]);
    }

    Ok(DecodedPremulImage {
        width_px: out_w,
        height_px: out_h,
        premul_rgba8: out_bytes,
    })
}

// ============================================================================
// 2D 几何与仿射变换原语
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq)]
struct Pt {
    x: f32,
    y: f32,
}

impl Pt {
    #[inline]
    const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    #[inline]
    fn dist_sq(self, other: Self) -> f32 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        dx * dx + dy * dy
    }
}

/// 2D 仿射矩阵 `[a, b, c, d, e, f]`：`x' = a*x + c*y + e`, `y' = b*x + d*y + f`。
#[derive(Debug, Clone, Copy)]
struct Affine2d {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
}

impl Affine2d {
    const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    #[inline]
    fn translate(tx: f32, ty: f32) -> Self {
        Self {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            e: tx,
            f: ty,
        }
    }

    #[inline]
    fn scale(sx: f32, sy: f32) -> Self {
        Self {
            a: sx,
            b: 0.0,
            c: 0.0,
            d: sy,
            e: 0.0,
            f: 0.0,
        }
    }

    #[inline]
    fn rotate_deg(deg: f32) -> Self {
        let (s, c) = deg.to_radians().sin_cos();
        Self {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.0,
            f: 0.0,
        }
    }

    #[inline]
    fn then(self, local: Self) -> Self {
        Self {
            a: self.a * local.a + self.c * local.b,
            b: self.b * local.a + self.d * local.b,
            c: self.a * local.c + self.c * local.d,
            d: self.b * local.c + self.d * local.d,
            e: self.a * local.e + self.c * local.f + self.e,
            f: self.b * local.e + self.d * local.f + self.f,
        }
    }

    #[inline]
    fn map_pt(self, p: Pt) -> Pt {
        Pt::new(
            self.a * p.x + self.c * p.y + self.e,
            self.b * p.x + self.d * p.y + self.f,
        )
    }

    /// 估算变换后的最大轴向缩放倍率，用于决定曲线自适应离散容差。
    #[inline]
    fn max_scale(self) -> f32 {
        let sx = (self.a * self.a + self.b * self.b).sqrt();
        let sy = (self.c * self.c + self.d * self.d).sqrt();
        sx.max(sy).max(1e-3)
    }
}

// ============================================================================
// 零依赖严格容错 XML 解析器
// ============================================================================

#[derive(Debug, Clone)]
struct XmlElement {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<XmlElement>,
}

impl XmlElement {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .rev()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

fn find_svg_root(elements: &[XmlElement]) -> Option<&XmlElement> {
    elements
        .iter()
        .find(|el| local_tag_name(&el.tag).eq_ignore_ascii_case("svg"))
}

fn local_tag_name(tag: &str) -> &str {
    match tag.rsplit_once(':') {
        Some((_, local)) => local,
        None => tag,
    }
}

fn parse_svg_xml_tree(src: &str) -> Result<Vec<XmlElement>, SvgRasterError> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut pos = 0usize;
    let mut roots: Vec<XmlElement> = Vec::new();
    let mut stack: Vec<XmlElement> = Vec::new();

    // 跳过 UTF-8 BOM
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        pos = 3;
    }

    while pos < len {
        // 寻找下一个 '<'
        let Some(rel_lt) = src[pos..].find('<') else {
            break;
        };
        pos += rel_lt;
        if pos + 1 >= len {
            return Err(SvgRasterError::MalformedXml(
                "dangling '<' at end of input".to_string(),
            ));
        }

        let rest = &src[pos..];
        if let Some(after_comment) = rest.strip_prefix("<!--") {
            let Some(end_comment) = after_comment.find("-->") else {
                return Err(SvgRasterError::MalformedXml(
                    "unclosed XML comment".to_string(),
                ));
            };
            pos += 4 + end_comment + 3;
            continue;
        }
        if let Some(after_cdata) = rest.strip_prefix("<![CDATA[") {
            let Some(end_cdata) = after_cdata.find("]]>") else {
                return Err(SvgRasterError::MalformedXml(
                    "unclosed CDATA section".to_string(),
                ));
            };
            pos += 9 + end_cdata + 3;
            continue;
        }
        if let Some(after_pi) = rest.strip_prefix("<?") {
            let Some(end_pi) = after_pi.find("?>") else {
                return Err(SvgRasterError::MalformedXml(
                    "unclosed XML processing instruction".to_string(),
                ));
            };
            pos += 2 + end_pi + 2;
            continue;
        }
        if rest.starts_with("<!") {
            pos = skip_bang_declaration(src, pos)?;
            continue;
        }

        // 闭合标签 </tag>
        if bytes[pos + 1] == b'/' {
            pos += 2;
            pos = skip_xml_ws(bytes, pos);
            let name_start = pos;
            while pos < len && is_xml_name_byte(bytes[pos]) {
                pos += 1;
            }
            if pos == name_start {
                return Err(SvgRasterError::MalformedXml(
                    "empty closing tag name".to_string(),
                ));
            }
            let close_name = &src[name_start..pos];
            pos = skip_xml_ws(bytes, pos);
            if pos >= len || bytes[pos] != b'>' {
                return Err(SvgRasterError::MalformedXml(format!(
                    "expected '>' after </{close_name}"
                )));
            }
            pos += 1;

            let Some(open_el) = stack.pop() else {
                return Err(SvgRasterError::MalformedXml(format!(
                    "unexpected closing tag </{close_name}>"
                )));
            };
            if open_el.tag != close_name {
                return Err(SvgRasterError::MalformedXml(format!(
                    "mismatched closing tag: expected </{}>, found </{close_name}>",
                    open_el.tag
                )));
            }
            if let Some(parent) = stack.last_mut() {
                parent.children.push(open_el);
            } else {
                roots.push(open_el);
            }
            continue;
        }

        // 起始标签 <tag ...> 或 <tag .../>
        pos += 1;
        let name_start = pos;
        while pos < len && is_xml_name_byte(bytes[pos]) {
            pos += 1;
        }
        if pos == name_start {
            return Err(SvgRasterError::MalformedXml(
                "invalid or empty opening tag name".to_string(),
            ));
        }
        let tag_name = src[name_start..pos].to_string();
        let mut attrs = Vec::new();
        let mut self_closing = false;

        loop {
            pos = skip_xml_ws(bytes, pos);
            if pos >= len {
                return Err(SvgRasterError::MalformedXml(format!(
                    "unclosed start tag <{tag_name}"
                )));
            }
            if bytes[pos] == b'>' {
                pos += 1;
                break;
            }
            if bytes[pos] == b'/' {
                if pos + 1 < len && bytes[pos + 1] == b'>' {
                    self_closing = true;
                    pos += 2;
                    break;
                }
                return Err(SvgRasterError::MalformedXml(format!(
                    "unexpected '/' inside <{tag_name}>"
                )));
            }

            let attr_start = pos;
            while pos < len && is_xml_name_byte(bytes[pos]) {
                pos += 1;
            }
            if pos == attr_start {
                return Err(SvgRasterError::MalformedXml(format!(
                    "invalid attribute syntax inside <{tag_name}>"
                )));
            }
            let attr_name = src[attr_start..pos].to_string();
            pos = skip_xml_ws(bytes, pos);
            if pos >= len || bytes[pos] != b'=' {
                return Err(SvgRasterError::MalformedXml(format!(
                    "missing '=' for attribute '{attr_name}' in <{tag_name}>"
                )));
            }
            pos += 1;
            pos = skip_xml_ws(bytes, pos);
            if pos >= len || (bytes[pos] != b'"' && bytes[pos] != b'\'') {
                return Err(SvgRasterError::MalformedXml(format!(
                    "missing quote for attribute '{attr_name}' in <{tag_name}>"
                )));
            }
            let quote = bytes[pos] as char;
            pos += 1;
            let Some(rel_end_quote) = src[pos..].find(quote) else {
                return Err(SvgRasterError::MalformedXml(format!(
                    "unclosed quote for attribute '{attr_name}' in <{tag_name}>"
                )));
            };
            let raw_val = &src[pos..pos + rel_end_quote];
            pos += rel_end_quote + 1;
            attrs.push((attr_name, decode_xml_entities(raw_val)));
        }

        let elem = XmlElement {
            tag: tag_name,
            attrs,
            children: Vec::new(),
        };

        if self_closing {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(elem);
            } else {
                roots.push(elem);
            }
        } else {
            if stack.len() >= MAX_XML_DEPTH {
                return Err(SvgRasterError::MalformedXml(
                    "XML element nesting exceeds maximum allowed depth".to_string(),
                ));
            }
            stack.push(elem);
        }
    }

    if let Some(unclosed) = stack.pop() {
        return Err(SvgRasterError::MalformedXml(format!(
            "unclosed XML element <{}>",
            unclosed.tag
        )));
    }

    Ok(roots)
}

fn skip_bang_declaration(src: &str, start: usize) -> Result<usize, SvgRasterError> {
    let bytes = src.as_bytes();
    let mut pos = start + 2;
    let mut bracket_depth = 0usize;
    let mut in_quote: Option<u8> = None;
    while pos < bytes.len() {
        let b = bytes[pos];
        if let Some(q) = in_quote {
            if b == q {
                in_quote = None;
            }
        } else {
            match b {
                b'"' | b'\'' => in_quote = Some(b),
                b'[' => bracket_depth += 1,
                b']' => bracket_depth = bracket_depth.saturating_sub(1),
                b'>' if bracket_depth == 0 => return Ok(pos + 1),
                _ => {}
            }
        }
        pos += 1;
    }
    Err(SvgRasterError::MalformedXml(
        "unclosed <!DOCTYPE / declaration>".to_string(),
    ))
}

#[inline]
fn skip_xml_ws(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t' | b'\r' | b'\n') {
        pos += 1;
    }
    pos
}

#[inline]
fn is_xml_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':' | b'.') || b >= 0x80
}

fn decode_xml_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let entity = &after[..semi];
            match entity {
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    if let Some(ch) = u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                    {
                        out.push(ch);
                    }
                }
                _ if entity.starts_with('#') => {
                    if let Some(ch) = entity[1..].parse::<u32>().ok().and_then(char::from_u32) {
                        out.push(ch);
                    }
                }
                _ => {
                    out.push('&');
                    out.push_str(entity);
                    out.push(';');
                }
            }
            rest = &after[semi + 1..];
        } else {
            out.push_str(&rest[amp..]);
            return out;
        }
    }
    out.push_str(rest);
    out
}

// ============================================================================
// 视口映射、样式解析与组属性继承
// ============================================================================

fn compute_viewport_transform(
    svg_node: &XmlElement,
    target_w: f32,
    target_h: f32,
) -> Result<Affine2d, SvgRasterError> {
    let (min_x, min_y, vb_w, vb_h) = if let Some(vb_str) = svg_node.attr("viewBox") {
        let nums = parse_float_list(vb_str);
        if nums.len() != 4 {
            return Err(SvgRasterError::InvalidViewport(format!(
                "viewBox requires 4 numbers, got '{}'",
                vb_str
            )));
        }
        let (mx, my, vw, vh) = (nums[0], nums[1], nums[2], nums[3]);
        if !mx.is_finite()
            || !my.is_finite()
            || !vw.is_finite()
            || !vh.is_finite()
            || vw <= 0.0
            || vh <= 0.0
        {
            return Err(SvgRasterError::InvalidViewport(format!(
                "non-positive or non-finite viewBox '{vb_str}'"
            )));
        }
        (mx, my, vw, vh)
    } else {
        let w = match svg_node.attr("width") {
            Some(s) => {
                let v = parse_svg_length(s, target_w).ok_or_else(|| {
                    SvgRasterError::InvalidViewport(format!("invalid svg width '{s}'"))
                })?;
                if v <= 0.0 {
                    return Err(SvgRasterError::InvalidViewport(format!(
                        "non-positive svg width '{s}'"
                    )));
                }
                v
            }
            None => target_w,
        };
        let h = match svg_node.attr("height") {
            Some(s) => {
                let v = parse_svg_length(s, target_h).ok_or_else(|| {
                    SvgRasterError::InvalidViewport(format!("invalid svg height '{s}'"))
                })?;
                if v <= 0.0 {
                    return Err(SvgRasterError::InvalidViewport(format!(
                        "non-positive svg height '{s}'"
                    )));
                }
                v
            }
            None => target_h,
        };
        (0.0, 0.0, w, h)
    };

    let par = svg_node
        .attr("preserveAspectRatio")
        .unwrap_or("xMidYMid meet")
        .trim();
    if par.eq_ignore_ascii_case("none") {
        let sx = target_w / vb_w;
        let sy = target_h / vb_h;
        return Ok(Affine2d::scale(sx, sy).then(Affine2d::translate(-min_x, -min_y)));
    }

    let is_slice = par
        .split_ascii_whitespace()
        .any(|tok| tok.eq_ignore_ascii_case("slice"));
    let sx = target_w / vb_w;
    let sy = target_h / vb_h;
    let scale = if is_slice { sx.max(sy) } else { sx.min(sy) };

    let align_tok = par.split_ascii_whitespace().next().unwrap_or("xMidYMid");
    let align_lower = align_tok.to_ascii_lowercase();
    let x_factor = if align_lower.starts_with("xmin") {
        0.0
    } else if align_lower.starts_with("xmax") {
        1.0
    } else {
        0.5
    };
    let y_factor = if align_lower.ends_with("ymin") {
        0.0
    } else if align_lower.ends_with("ymax") {
        1.0
    } else {
        0.5
    };

    let tx = (target_w - vb_w * scale) * x_factor - min_x * scale;
    let ty = (target_h - vb_h * scale) * y_factor - min_y * scale;
    Ok(Affine2d {
        a: scale,
        b: 0.0,
        c: 0.0,
        d: scale,
        e: tx,
        f: ty,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Paint {
    None,
    CurrentColor,
    Color([u8; 4]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FillRule {
    NonZero,
    EvenOdd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineCap {
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineJoin {
    Miter,
    Round,
    Bevel,
}

#[derive(Debug, Clone)]
struct RenderStyle {
    fill: Paint,
    fill_rule: FillRule,
    fill_opacity: f32,
    stroke: Paint,
    stroke_width: f32,
    stroke_linecap: LineCap,
    stroke_linejoin: LineJoin,
    stroke_miterlimit: f32,
    stroke_opacity: f32,
    current_color: [u8; 4],
    display_none: bool,
    visibility_hidden: bool,
}

impl RenderStyle {
    fn default_svg_root() -> Self {
        Self {
            fill: Paint::Color([0, 0, 0, 255]),
            fill_rule: FillRule::NonZero,
            fill_opacity: 1.0,
            stroke: Paint::None,
            stroke_width: 1.0,
            stroke_linecap: LineCap::Butt,
            stroke_linejoin: LineJoin::Miter,
            stroke_miterlimit: 4.0,
            stroke_opacity: 1.0,
            current_color: [0, 0, 0, 255],
            display_none: false,
            visibility_hidden: false,
        }
    }

    /// 继承父级状态并应用当前节点属性与内联 `style="..."`（返回继承后的样式与非继承的节点自身 `opacity`）。
    fn inherit_and_apply(&self, el: &XmlElement) -> (Self, f32) {
        let mut next = self.clone();
        let mut elem_opacity = 1.0f32;

        for (k, v) in &el.attrs {
            if !k.eq_ignore_ascii_case("style") {
                apply_presentation_prop(&mut next, &mut elem_opacity, k, v);
            }
        }
        if let Some(inline_style) = el.attr("style") {
            for decl in inline_style.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    let clean_v = v.trim().trim_end_matches("!important").trim();
                    apply_presentation_prop(&mut next, &mut elem_opacity, k.trim(), clean_v);
                }
            }
        }

        (next, elem_opacity)
    }

    fn resolve_paint(&self, paint: Paint, tint_rgb: Option<[u8; 3]>) -> Option<[u8; 4]> {
        match paint {
            Paint::None => None,
            Paint::CurrentColor => {
                let c = match tint_rgb {
                    Some([tr, tg, tb]) => [tr, tg, tb, 255],
                    None => self.current_color,
                };
                if c[3] == 0 {
                    None
                } else {
                    Some(c)
                }
            }
            Paint::Color([cr, cg, cb, ca]) => {
                if ca == 0 {
                    return None;
                }
                if let Some([tr, tg, tb]) = tint_rgb {
                    Some([tr, tg, tb, ca])
                } else {
                    Some([cr, cg, cb, ca])
                }
            }
        }
    }
}

fn apply_presentation_prop(style: &mut RenderStyle, elem_opacity: &mut f32, key: &str, val: &str) {
    let val = val.trim();
    if val.is_empty() || val.eq_ignore_ascii_case("inherit") {
        return;
    }
    match key.to_ascii_lowercase().as_str() {
        "fill" => {
            if let Some(p) = parse_paint(val) {
                style.fill = p;
            }
        }
        "fill-rule" => {
            if val.eq_ignore_ascii_case("evenodd") {
                style.fill_rule = FillRule::EvenOdd;
            } else if val.eq_ignore_ascii_case("nonzero") {
                style.fill_rule = FillRule::NonZero;
            }
        }
        "fill-opacity" => {
            if let Some(op) = parse_opacity_value(val) {
                style.fill_opacity = op;
            }
        }
        "stroke" => {
            if let Some(p) = parse_paint(val) {
                style.stroke = p;
            }
        }
        "stroke-width" => {
            if let Some(w) = parse_svg_length(val, 1.0) {
                if w >= 0.0 {
                    style.stroke_width = w;
                }
            }
        }
        "stroke-linecap" => match val.to_ascii_lowercase().as_str() {
            "round" => style.stroke_linecap = LineCap::Round,
            "square" => style.stroke_linecap = LineCap::Square,
            "butt" => style.stroke_linecap = LineCap::Butt,
            _ => {}
        },
        "stroke-linejoin" => match val.to_ascii_lowercase().as_str() {
            "round" => style.stroke_linejoin = LineJoin::Round,
            "bevel" => style.stroke_linejoin = LineJoin::Bevel,
            "miter" | "miter-clip" => style.stroke_linejoin = LineJoin::Miter,
            _ => {}
        },
        "stroke-miterlimit" => {
            if let Ok(ml) = val.parse::<f32>() {
                if ml.is_finite() && ml >= 1.0 {
                    style.stroke_miterlimit = ml;
                }
            }
        }
        "stroke-opacity" => {
            if let Some(op) = parse_opacity_value(val) {
                style.stroke_opacity = op;
            }
        }
        "opacity" => {
            if let Some(op) = parse_opacity_value(val) {
                *elem_opacity = op;
            }
        }
        "color" => {
            if let Some(Paint::Color(c)) = parse_paint(val) {
                style.current_color = c;
            }
        }
        "display" => {
            style.display_none = val.eq_ignore_ascii_case("none");
        }
        "visibility" => {
            style.visibility_hidden =
                val.eq_ignore_ascii_case("hidden") || val.eq_ignore_ascii_case("collapse");
        }
        _ => {}
    }
}

fn parse_opacity_value(s: &str) -> Option<f32> {
    let s = s.trim();
    if let Some(pct) = s.strip_suffix('%') {
        let v = pct.trim().parse::<f32>().ok()?;
        if v.is_finite() {
            Some((v * 0.01).clamp(0.0, 1.0))
        } else {
            None
        }
    } else {
        let v = s.parse::<f32>().ok()?;
        if v.is_finite() {
            Some(v.clamp(0.0, 1.0))
        } else {
            None
        }
    }
}

fn parse_svg_length(s: &str, percent_base: f32) -> Option<f32> {
    let s = s.trim();
    let (num_part, factor) = if let Some(v) = s.strip_suffix('%') {
        (v, percent_base * 0.01)
    } else if let Some(v) = s.strip_suffix("px").or_else(|| s.strip_suffix("PX")) {
        (v, 1.0)
    } else if let Some(v) = s.strip_suffix("pt").or_else(|| s.strip_suffix("PT")) {
        (v, 96.0 / 72.0)
    } else if let Some(v) = s.strip_suffix("pc").or_else(|| s.strip_suffix("PC")) {
        (v, 16.0)
    } else if let Some(v) = s.strip_suffix("in").or_else(|| s.strip_suffix("IN")) {
        (v, 96.0)
    } else if let Some(v) = s.strip_suffix("cm").or_else(|| s.strip_suffix("CM")) {
        (v, 96.0 / 2.54)
    } else if let Some(v) = s.strip_suffix("mm").or_else(|| s.strip_suffix("MM")) {
        (v, 96.0 / 25.4)
    } else {
        (s, 1.0)
    };
    let v = num_part.trim().parse::<f32>().ok()?;
    if v.is_finite() {
        Some(v * factor)
    } else {
        None
    }
}

fn parse_paint(s: &str) -> Option<Paint> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("none") {
        return Some(Paint::None);
    }
    if s.eq_ignore_ascii_case("currentcolor") {
        return Some(Paint::CurrentColor);
    }
    if s.eq_ignore_ascii_case("transparent") {
        return Some(Paint::Color([0, 0, 0, 0]));
    }
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex_color(hex).map(Paint::Color);
    }
    let lower = s.to_ascii_lowercase();
    if let Some(inner) = lower
        .strip_prefix("rgba(")
        .or_else(|| lower.strip_prefix("rgb("))
        .and_then(|r| r.strip_suffix(')'))
    {
        return parse_rgb_func(inner).map(Paint::Color);
    }
    let named = match lower.as_str() {
        "black" => [0, 0, 0, 255],
        "white" => [255, 255, 255, 255],
        "red" => [255, 0, 0, 255],
        "green" => [0, 128, 0, 255],
        "lime" => [0, 255, 0, 255],
        "blue" => [0, 0, 255, 255],
        "yellow" => [255, 255, 0, 255],
        "cyan" | "aqua" => [0, 255, 255, 255],
        "magenta" | "fuchsia" => [255, 0, 255, 255],
        "gray" | "grey" => [128, 128, 128, 255],
        "silver" => [192, 192, 192, 255],
        "orange" => [255, 165, 0, 255],
        "purple" => [128, 0, 128, 255],
        "navy" => [0, 0, 128, 255],
        "teal" => [0, 128, 128, 255],
        _ => return None,
    };
    Some(Paint::Color(named))
}

fn parse_hex_color(hex: &str) -> Option<[u8; 4]> {
    let b = hex.as_bytes();
    match b.len() {
        3 => {
            let r = hex_nibble(b[0])? * 17;
            let g = hex_nibble(b[1])? * 17;
            let bl = hex_nibble(b[2])? * 17;
            Some([r, g, bl, 255])
        }
        4 => {
            let r = hex_nibble(b[0])? * 17;
            let g = hex_nibble(b[1])? * 17;
            let bl = hex_nibble(b[2])? * 17;
            let a = hex_nibble(b[3])? * 17;
            Some([r, g, bl, a])
        }
        6 => {
            let r = hex_byte(b[0], b[1])?;
            let g = hex_byte(b[2], b[3])?;
            let bl = hex_byte(b[4], b[5])?;
            Some([r, g, bl, 255])
        }
        8 => {
            let r = hex_byte(b[0], b[1])?;
            let g = hex_byte(b[2], b[3])?;
            let bl = hex_byte(b[4], b[5])?;
            let a = hex_byte(b[6], b[7])?;
            Some([r, g, bl, a])
        }
        _ => None,
    }
}

#[inline]
fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

#[inline]
fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

fn parse_rgb_func(inner: &str) -> Option<[u8; 4]> {
    let parts: Vec<&str> = inner
        .split(|c: char| c == ',' || c == '/' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let parse_chan = |tok: &str| -> Option<u8> {
        if let Some(pct) = tok.strip_suffix('%') {
            let v = pct.parse::<f32>().ok()?;
            if !v.is_finite() {
                return None;
            }
            Some(((v.clamp(0.0, 100.0) * 2.55) + 0.5) as u8)
        } else {
            let v = tok.parse::<f32>().ok()?;
            if !v.is_finite() {
                return None;
            }
            Some((v.clamp(0.0, 255.0) + 0.5) as u8)
        }
    };
    let r = parse_chan(parts[0])?;
    let g = parse_chan(parts[1])?;
    let b = parse_chan(parts[2])?;
    let a = if parts.len() == 4 {
        let op = parse_opacity_value(parts[3])?;
        (op * 255.0 + 0.5) as u8
    } else {
        255
    };
    Some([r, g, b, a])
}

fn parse_transform_attr(s: &str) -> Affine2d {
    let mut ctm = Affine2d::IDENTITY;
    let mut rest = s.trim();
    while let Some(open) = rest.find('(') {
        let name = rest[..open]
            .trim_matches(|c: char| c.is_ascii_whitespace() || c == ',');
        let after_open = &rest[open + 1..];
        let Some(close) = after_open.find(')') else {
            break;
        };
        let args = parse_float_list(&after_open[..close]);
        let step = match name.to_ascii_lowercase().as_str() {
            "translate" => match args.as_slice() {
                [tx] => Affine2d::translate(*tx, 0.0),
                [tx, ty, ..] => Affine2d::translate(*tx, *ty),
                _ => Affine2d::IDENTITY,
            },
            "scale" => match args.as_slice() {
                [sx] => Affine2d::scale(*sx, *sx),
                [sx, sy, ..] => Affine2d::scale(*sx, *sy),
                _ => Affine2d::IDENTITY,
            },
            "rotate" => match args.as_slice() {
                [deg] => Affine2d::rotate_deg(*deg),
                [deg, cx, cy, ..] => Affine2d::translate(*cx, *cy)
                    .then(Affine2d::rotate_deg(*deg))
                    .then(Affine2d::translate(-*cx, -*cy)),
                _ => Affine2d::IDENTITY,
            },
            "matrix" if args.len() >= 6 => Affine2d {
                a: args[0],
                b: args[1],
                c: args[2],
                d: args[3],
                e: args[4],
                f: args[5],
            },
            "skewx" if !args.is_empty() => Affine2d {
                a: 1.0,
                b: 0.0,
                c: args[0].to_radians().tan(),
                d: 1.0,
                e: 0.0,
                f: 0.0,
            },
            "skewy" if !args.is_empty() => Affine2d {
                a: 1.0,
                b: args[0].to_radians().tan(),
                c: 0.0,
                d: 1.0,
                e: 0.0,
                f: 0.0,
            },
            _ => Affine2d::IDENTITY,
        };
        ctm = ctm.then(step);
        rest = &after_open[close + 1..];
    }
    ctm
}

// ============================================================================
// 路径数据结构、命令解析器与几何图元构建
// ============================================================================

#[derive(Debug, Clone, Copy)]
enum PathSeg {
    Line(Pt),
    Quad(Pt, Pt),
    Cubic(Pt, Pt, Pt),
    Arc {
        rx: f32,
        ry: f32,
        x_axis_rotation_deg: f32,
        large_arc: bool,
        sweep: bool,
        to: Pt,
    },
}

#[derive(Debug, Clone)]
struct SubPath {
    start: Pt,
    segs: Vec<PathSeg>,
    closed: bool,
}

#[derive(Debug, Clone, Default)]
struct VectorPath {
    subpaths: Vec<SubPath>,
}

impl VectorPath {
    fn move_to(&mut self, p: Pt) {
        self.subpaths.push(SubPath {
            start: p,
            segs: Vec::new(),
            closed: false,
        });
    }

    fn ensure_subpath(&mut self, fallback: Pt) -> &mut SubPath {
        if self.subpaths.is_empty() {
            self.move_to(fallback);
        }
        let idx = self.subpaths.len() - 1;
        &mut self.subpaths[idx]
    }

    fn line_to(&mut self, cur: Pt, to: Pt) {
        self.ensure_subpath(cur).segs.push(PathSeg::Line(to));
    }

    fn quad_to(&mut self, cur: Pt, c1: Pt, to: Pt) {
        self.ensure_subpath(cur).segs.push(PathSeg::Quad(c1, to));
    }

    fn cubic_to(&mut self, cur: Pt, c1: Pt, c2: Pt, to: Pt) {
        self.ensure_subpath(cur)
            .segs
            .push(PathSeg::Cubic(c1, c2, to));
    }

    #[allow(clippy::too_many_arguments)]
    fn arc_to(
        &mut self,
        cur: Pt,
        rx: f32,
        ry: f32,
        x_axis_rotation_deg: f32,
        large_arc: bool,
        sweep: bool,
        to: Pt,
    ) {
        self.ensure_subpath(cur).segs.push(PathSeg::Arc {
            rx,
            ry,
            x_axis_rotation_deg,
            large_arc,
            sweep,
            to,
        });
    }

    fn close(&mut self) -> Option<Pt> {
        let last = self.subpaths.last_mut()?;
        last.closed = true;
        Some(last.start)
    }
}

/// 严格对齐 SVG 1.1 BNF 的紧凑路径词法扫描器（原生支持 `10-20`、`.5.5`、`a5 5 0 015 5` 等无空格压缩写法）。
struct PathLexer<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathLexer<'a> {
    fn new(d: &'a str) -> Self {
        Self {
            bytes: d.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws_and_commas(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b',' || b.is_ascii_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek_command(&mut self) -> Option<u8> {
        self.skip_ws_and_commas();
        let b = *self.bytes.get(self.pos)?;
        if is_svg_path_cmd(b) {
            Some(b)
        } else {
            None
        }
    }

    fn next_command(&mut self) -> Option<u8> {
        let cmd = self.peek_command()?;
        self.pos += 1;
        Some(cmd)
    }

    fn has_more_numbers(&mut self) -> bool {
        self.skip_ws_and_commas();
        match self.bytes.get(self.pos) {
            Some(b) => b.is_ascii_digit() || matches!(*b, b'+' | b'-' | b'.'),
            None => false,
        }
    }

    fn next_number(&mut self) -> Option<f32> {
        self.skip_ws_and_commas();
        let start = self.pos;
        if start >= self.bytes.len() {
            return None;
        }
        if matches!(self.bytes[self.pos], b'+' | b'-') {
            self.pos += 1;
        }
        let mut has_digits = false;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
            has_digits = true;
        }
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'.' {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
                has_digits = true;
            }
        }
        if !has_digits {
            self.pos = start;
            return None;
        }
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'e' | b'E') {
            let exp_save = self.pos;
            self.pos += 1;
            if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
                self.pos += 1;
            }
            let exp_digits_start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            if self.pos == exp_digits_start {
                self.pos = exp_save;
            }
        }
        let s = core::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
        let val = s.parse::<f32>().ok()?;
        if val.is_finite() {
            Some(val)
        } else {
            None
        }
    }

    /// SVG 圆弧 `large-arc-flag` / `sweep-flag` 仅占单个字符 `'0'` 或 `'1'`（允许 `015` 紧邻无空格）。
    fn next_arc_flag(&mut self) -> Option<bool> {
        self.skip_ws_and_commas();
        match self.bytes.get(self.pos)? {
            b'0' => {
                self.pos += 1;
                Some(false)
            }
            b'1' => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }
}

#[inline]
fn is_svg_path_cmd(b: u8) -> bool {
    matches!(
        b,
        b'M' | b'm'
            | b'L'
            | b'l'
            | b'H'
            | b'h'
            | b'V'
            | b'v'
            | b'C'
            | b'c'
            | b'S'
            | b's'
            | b'Q'
            | b'q'
            | b'T'
            | b't'
            | b'A'
            | b'a'
            | b'Z'
            | b'z'
    )
}

fn parse_float_list(s: &str) -> Vec<f32> {
    let mut lex = PathLexer::new(s);
    let mut out = Vec::new();
    while let Some(v) = lex.next_number() {
        out.push(v);
    }
    out
}

fn parse_svg_path_data(d: &str) -> VectorPath {
    let mut path = VectorPath::default();
    let mut lex = PathLexer::new(d);
    let mut cur = Pt::new(0.0, 0.0);
    let mut prev_cubic_ctrl: Option<Pt> = None;
    let mut prev_quad_ctrl: Option<Pt> = None;

    while let Some(cmd) = lex.next_command() {
        let is_rel = cmd.is_ascii_lowercase();
        let upper = cmd.to_ascii_uppercase();

        match upper {
            b'Z' => {
                if let Some(sub_start) = path.close() {
                    cur = sub_start;
                }
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
            }
            b'M' => {
                let mut first = true;
                while lex.has_more_numbers() {
                    let (Some(x), Some(y)) = (lex.next_number(), lex.next_number()) else {
                        break;
                    };
                    let target = if is_rel {
                        Pt::new(cur.x + x, cur.y + y)
                    } else {
                        Pt::new(x, y)
                    };
                    if first {
                        path.move_to(target);
                        first = false;
                    } else {
                        // SVG 规范：M/m 之后连续坐标对隐式视为 L/l
                        path.line_to(cur, target);
                    }
                    cur = target;
                }
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
            }
            b'L' => {
                while lex.has_more_numbers() {
                    let (Some(x), Some(y)) = (lex.next_number(), lex.next_number()) else {
                        break;
                    };
                    let to = if is_rel {
                        Pt::new(cur.x + x, cur.y + y)
                    } else {
                        Pt::new(x, y)
                    };
                    path.line_to(cur, to);
                    cur = to;
                }
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
            }
            b'H' => {
                while lex.has_more_numbers() {
                    let Some(x) = lex.next_number() else {
                        break;
                    };
                    let to = Pt::new(if is_rel { cur.x + x } else { x }, cur.y);
                    path.line_to(cur, to);
                    cur = to;
                }
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
            }
            b'V' => {
                while lex.has_more_numbers() {
                    let Some(y) = lex.next_number() else {
                        break;
                    };
                    let to = Pt::new(cur.x, if is_rel { cur.y + y } else { y });
                    path.line_to(cur, to);
                    cur = to;
                }
                prev_cubic_ctrl = None;
                prev_quad_ctrl = None;
            }
            b'C' => {
                while lex.has_more_numbers() {
                    let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                        lex.next_number(),
                        lex.next_number(),
                        lex.next_number(),
                        lex.next_number(),
                        lex.next_number(),
                        lex.next_number(),
                    ) else {
                        break;
                    };
                    let (c1, c2, to) = if is_rel {
                        (
                            Pt::new(cur.x + x1, cur.y + y1),
                            Pt::new(cur.x + x2, cur.y + y2),
                            Pt::new(cur.x + x, cur.y + y),
                        )
                    } else {
                        (Pt::new(x1, y1), Pt::new(x2, y2), Pt::new(x, y))
                    };
                    path.cubic_to(cur, c1, c2, to);
                    prev_cubic_ctrl = Some(c2);
                    prev_quad_ctrl = None;
                    cur = to;
                }
            }
            b'S' => {
                while lex.has_more_numbers() {
                    let (Some(x2), Some(y2), Some(x), Some(y)) = (
                        lex.next_number(),
                        lex.next_number(),
                        lex.next_number(),
                        lex.next_number(),
                    ) else {
                        break;
                    };
                    let c1 = match prev_cubic_ctrl {
                        Some(pc) => Pt::new(2.0 * cur.x - pc.x, 2.0 * cur.y - pc.y),
                        None => cur,
                    };
                    let (c2, to) = if is_rel {
                        (
                            Pt::new(cur.x + x2, cur.y + y2),
                            Pt::new(cur.x + x, cur.y + y),
                        )
                    } else {
                        (Pt::new(x2, y2), Pt::new(x, y))
                    };
                    path.cubic_to(cur, c1, c2, to);
                    prev_cubic_ctrl = Some(c2);
                    prev_quad_ctrl = None;
                    cur = to;
                }
            }
            b'Q' => {
                while lex.has_more_numbers() {
                    let (Some(x1), Some(y1), Some(x), Some(y)) = (
                        lex.next_number(),
                        lex.next_number(),
                        lex.next_number(),
                        lex.next_number(),
                    ) else {
                        break;
                    };
                    let (c1, to) = if is_rel {
                        (
                            Pt::new(cur.x + x1, cur.y + y1),
                            Pt::new(cur.x + x, cur.y + y),
                        )
                    } else {
                        (Pt::new(x1, y1), Pt::new(x, y))
                    };
                    path.quad_to(cur, c1, to);
                    prev_quad_ctrl = Some(c1);
                    prev_cubic_ctrl = None;
                    cur = to;
                }
            }
            b'T' => {
                while lex.has_more_numbers() {
                    let (Some(x), Some(y)) = (lex.next_number(), lex.next_number()) else {
                        break;
                    };
                    let c1 = match prev_quad_ctrl {
                        Some(pq) => Pt::new(2.0 * cur.x - pq.x, 2.0 * cur.y - pq.y),
                        None => cur,
                    };
                    let to = if is_rel {
                        Pt::new(cur.x + x, cur.y + y)
                    } else {
                        Pt::new(x, y)
                    };
                    path.quad_to(cur, c1, to);
                    prev_quad_ctrl = Some(c1);
                    prev_cubic_ctrl = None;
                    cur = to;
                }
            }
            b'A' => {
                while lex.has_more_numbers() {
                    let (Some(rx), Some(ry), Some(rot), Some(large_arc), Some(sweep)) = (
                        lex.next_number(),
                        lex.next_number(),
                        lex.next_number(),
                        lex.next_arc_flag(),
                        lex.next_arc_flag(),
                    ) else {
                        break;
                    };
                    let (Some(x), Some(y)) = (lex.next_number(), lex.next_number()) else {
                        break;
                    };
                    let to = if is_rel {
                        Pt::new(cur.x + x, cur.y + y)
                    } else {
                        Pt::new(x, y)
                    };
                    path.arc_to(cur, rx, ry, rot, large_arc, sweep, to);
                    prev_cubic_ctrl = None;
                    prev_quad_ctrl = None;
                    cur = to;
                }
            }
            _ => break,
        }
    }
    path
}

fn build_rect_path(el: &XmlElement) -> Option<VectorPath> {
    let x = el.attr("x").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
    let y = el.attr("y").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
    let w = el.attr("width").and_then(|s| parse_svg_length(s, 1.0))?;
    let h = el.attr("height").and_then(|s| parse_svg_length(s, 1.0))?;
    if w <= 0.0 || h <= 0.0 {
        return None;
    }

    let rx_opt = el
        .attr("rx")
        .and_then(|s| parse_svg_length(s, w))
        .filter(|v| *v >= 0.0);
    let ry_opt = el
        .attr("ry")
        .and_then(|s| parse_svg_length(s, h))
        .filter(|v| *v >= 0.0);

    let (mut rx, mut ry) = match (rx_opt, ry_opt) {
        (Some(rx), Some(ry)) => (rx, ry),
        (Some(rx), None) => (rx, rx),
        (None, Some(ry)) => (ry, ry),
        (None, None) => (0.0, 0.0),
    };
    rx = rx.min(w * 0.5);
    ry = ry.min(h * 0.5);

    let mut p = VectorPath::default();
    if rx <= 1e-5 || ry <= 1e-5 {
        let p0 = Pt::new(x, y);
        p.move_to(p0);
        p.line_to(p0, Pt::new(x + w, y));
        p.line_to(Pt::new(x + w, y), Pt::new(x + w, y + h));
        p.line_to(Pt::new(x + w, y + h), Pt::new(x, y + h));
        let _ = p.close();
    } else {
        let p0 = Pt::new(x + rx, y);
        p.move_to(p0);
        let p1 = Pt::new(x + w - rx, y);
        p.line_to(p0, p1);
        let p2 = Pt::new(x + w, y + ry);
        p.arc_to(p1, rx, ry, 0.0, false, true, p2);
        let p3 = Pt::new(x + w, y + h - ry);
        p.line_to(p2, p3);
        let p4 = Pt::new(x + w - rx, y + h);
        p.arc_to(p3, rx, ry, 0.0, false, true, p4);
        let p5 = Pt::new(x + rx, y + h);
        p.line_to(p4, p5);
        let p6 = Pt::new(x, y + h - ry);
        p.arc_to(p5, rx, ry, 0.0, false, true, p6);
        let p7 = Pt::new(x, y + ry);
        p.line_to(p6, p7);
        p.arc_to(p7, rx, ry, 0.0, false, true, p0);
        let _ = p.close();
    }
    Some(p)
}

fn build_ellipse_like_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<VectorPath> {
    if rx <= 0.0 || ry <= 0.0 {
        return None;
    }
    let mut p = VectorPath::default();
    let top = Pt::new(cx, cy - ry);
    let right = Pt::new(cx + rx, cy);
    let bottom = Pt::new(cx, cy + ry);
    let left = Pt::new(cx - rx, cy);
    p.move_to(top);
    p.arc_to(top, rx, ry, 0.0, false, true, right);
    p.arc_to(right, rx, ry, 0.0, false, true, bottom);
    p.arc_to(bottom, rx, ry, 0.0, false, true, left);
    p.arc_to(left, rx, ry, 0.0, false, true, top);
    let _ = p.close();
    Some(p)
}

fn build_poly_path(points_str: &str, close: bool) -> Option<VectorPath> {
    let nums = parse_float_list(points_str);
    if nums.len() < 4 {
        return None;
    }
    let mut p = VectorPath::default();
    let first = Pt::new(nums[0], nums[1]);
    p.move_to(first);
    let mut cur = first;
    for pair in nums[2..].as_chunks::<2>().0 {
        let next = Pt::new(pair[0], pair[1]);
        p.line_to(cur, next);
        cur = next;
    }
    if close {
        let _ = p.close();
    }
    Some(p)
}

// ============================================================================
// 曲线自适应离散化（三次贝塞尔、二次贝塞尔、SVG F.6.5 椭圆弧）
// ============================================================================

#[derive(Debug, Clone)]
struct FlatSubPath {
    pts: Vec<Pt>,
    closed: bool,
}

fn flatten_vector_path(path: &VectorPath, tol_user: f32) -> Vec<FlatSubPath> {
    let tol_sq = (tol_user * tol_user).max(1e-8);
    let mut out = Vec::with_capacity(path.subpaths.len());
    for sp in &path.subpaths {
        let mut pts = Vec::with_capacity(sp.segs.len() * 4 + 2);
        pts.push(sp.start);
        let mut cur = sp.start;

        for &seg in &sp.segs {
            match seg {
                PathSeg::Line(to) => {
                    push_distinct_pt(&mut pts, to);
                    cur = to;
                }
                PathSeg::Quad(c1, to) => {
                    // 升阶为精确等价三次贝塞尔统一递归细分
                    let cp1 = Pt::new(cur.x + (2.0 / 3.0) * (c1.x - cur.x), cur.y + (2.0 / 3.0) * (c1.y - cur.y));
                    let cp2 = Pt::new(to.x + (2.0 / 3.0) * (c1.x - to.x), to.y + (2.0 / 3.0) * (c1.y - to.y));
                    flatten_cubic(cur, cp1, cp2, to, tol_sq, 0, &mut pts);
                    cur = to;
                }
                PathSeg::Cubic(c1, c2, to) => {
                    flatten_cubic(cur, c1, c2, to, tol_sq, 0, &mut pts);
                    cur = to;
                }
                PathSeg::Arc {
                    rx,
                    ry,
                    x_axis_rotation_deg,
                    large_arc,
                    sweep,
                    to,
                } => {
                    flatten_svg_arc(
                        cur,
                        rx,
                        ry,
                        x_axis_rotation_deg,
                        large_arc,
                        sweep,
                        to,
                        tol_user,
                        &mut pts,
                    );
                    cur = to;
                }
            }
        }

        if sp.closed && pts.len() >= 2 && pts[0].dist_sq(pts[pts.len() - 1]) < 1e-10 {
            pts.pop();
        }
        out.push(FlatSubPath {
            pts,
            closed: sp.closed,
        });
    }
    out
}

#[inline]
fn push_distinct_pt(pts: &mut Vec<Pt>, p: Pt) {
    if let Some(&last) = pts.last() {
        if last.dist_sq(p) < 1e-10 {
            return;
        }
    }
    pts.push(p);
}

fn flatten_cubic(p0: Pt, p1: Pt, p2: Pt, p3: Pt, tol_sq: f32, depth: u8, out: &mut Vec<Pt>) {
    if depth >= 12 {
        push_distinct_pt(out, p3);
        return;
    }
    let ux = 3.0 * p1.x - 2.0 * p0.x - p3.x;
    let uy = 3.0 * p1.y - 2.0 * p0.y - p3.y;
    let vx = 3.0 * p2.x - 2.0 * p3.x - p0.x;
    let vy = 3.0 * p2.y - 2.0 * p3.y - p0.y;
    let max_x_sq = (ux * ux).max(vx * vx);
    let max_y_sq = (uy * uy).max(vy * vy);
    if max_x_sq + max_y_sq <= 16.0 * tol_sq {
        push_distinct_pt(out, p3);
        return;
    }

    let p01 = Pt::new((p0.x + p1.x) * 0.5, (p0.y + p1.y) * 0.5);
    let p12 = Pt::new((p1.x + p2.x) * 0.5, (p1.y + p2.y) * 0.5);
    let p23 = Pt::new((p2.x + p3.x) * 0.5, (p2.y + p3.y) * 0.5);
    let p012 = Pt::new((p01.x + p12.x) * 0.5, (p01.y + p12.y) * 0.5);
    let p123 = Pt::new((p12.x + p23.x) * 0.5, (p12.y + p23.y) * 0.5);
    let mid = Pt::new((p012.x + p123.x) * 0.5, (p012.y + p123.y) * 0.5);

    flatten_cubic(p0, p01, p012, mid, tol_sq, depth + 1, out);
    flatten_cubic(mid, p123, p23, p3, tol_sq, depth + 1, out);
}

/// W3C SVG 1.1 Appendix F.6.5 / F.6.6 标准椭圆弧端点转中心参数化离散器。
#[allow(clippy::too_many_arguments)]
fn flatten_svg_arc(
    from: Pt,
    rx_in: f32,
    ry_in: f32,
    x_axis_rotation_deg: f32,
    large_arc: bool,
    sweep: bool,
    to: Pt,
    tol_user: f32,
    out: &mut Vec<Pt>,
) {
    if from.dist_sq(to) < 1e-12 {
        return;
    }
    let mut rx = rx_in.abs();
    let mut ry = ry_in.abs();
    if rx < 1e-6 || ry < 1e-6 {
        push_distinct_pt(out, to);
        return;
    }

    let (sin_phi, cos_phi) = x_axis_rotation_deg.to_radians().sin_cos();
    let dx2 = (from.x - to.x) * 0.5;
    let dy2 = (from.y - to.y) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = rx2 * y1p2 + ry2 * x1p2;
    let mag = if den > 1e-12 { (num / den).sqrt() } else { 0.0 };
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let cxp = sign * mag * (rx * y1p / ry);
    let cyp = sign * mag * (-ry * x1p / rx);

    let cx = cos_phi * cxp - sin_phi * cyp + (from.x + to.x) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (from.y + to.y) * 0.5;

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = uy.atan2(ux);
    let mut dtheta = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let max_r = rx.max(ry).max(1e-4);
    // 弓高误差 s = r * (1 - cos(step/2)) <= tol => step <= 2 * sqrt(2 * tol / r)
    let max_angle_step = (2.0 * (2.0 * tol_user / max_r).sqrt()).clamp(0.02, PI * 0.125);
    let steps = ((dtheta.abs() / max_angle_step).ceil() as usize).clamp(1, 512);

    for i in 1..steps {
        let t = theta1 + dtheta * (i as f32 / steps as f32);
        let (st, ct) = t.sin_cos();
        let px = cx + cos_phi * rx * ct - sin_phi * ry * st;
        let py = cy + sin_phi * rx * ct + cos_phi * ry * st;
        push_distinct_pt(out, Pt::new(px, py));
    }
    push_distinct_pt(out, to);
}

// ============================================================================
// Stroke 轮廓正向多边形展开（Miter / Round / Bevel 连接 + Butt / Round / Square 端帽）
// ============================================================================

fn rasterize_stroke_subpaths(
    subpaths: &[FlatSubPath],
    style: &RenderStyle,
    ctm: Affine2d,
    tol_user: f32,
    rast: &mut AnalyticRasterizer,
) {
    let hw = style.stroke_width * 0.5;
    if hw <= 1e-6 {
        return;
    }
    let arc_step = (2.0 * (2.0 * tol_user / hw.max(1e-4)).sqrt()).clamp(0.05, PI * 0.125);
    let mut poly_buf: Vec<Pt> = Vec::with_capacity(64);

    for sp in subpaths {
        if sp.pts.is_empty() {
            continue;
        }
        // 提取非退化有向线段序列
        let mut segs: Vec<(Pt, Pt, Pt, Pt)> = Vec::with_capacity(sp.pts.len());
        let seg_count = if sp.closed {
            sp.pts.len()
        } else {
            sp.pts.len().saturating_sub(1)
        };
        for i in 0..seg_count {
            let a = sp.pts[i];
            let b = sp.pts[(i + 1) % sp.pts.len()];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let len = (dx * dx + dy * dy).sqrt();
            if len > 1e-5 {
                let tx = dx / len;
                let ty = dy / len;
                let nx = -ty;
                let ny = tx;
                segs.push((a, b, Pt::new(tx, ty), Pt::new(nx, ny)));
            }
        }

        // 零长度退化子路径（如 Feather / Lucide 中 `M12 16h0` 圆点）：按端帽规范绘制圆盘或方点
        if segs.is_empty() {
            let c = sp.pts[0];
            match style.stroke_linecap {
                LineCap::Round => {
                    emit_user_disk(c, hw, arc_step, ctm, &mut poly_buf, rast);
                }
                LineCap::Square => {
                    poly_buf.clear();
                    poly_buf.extend_from_slice(&[
                        ctm.map_pt(Pt::new(c.x - hw, c.y - hw)),
                        ctm.map_pt(Pt::new(c.x + hw, c.y - hw)),
                        ctm.map_pt(Pt::new(c.x + hw, c.y + hw)),
                        ctm.map_pt(Pt::new(c.x - hw, c.y + hw)),
                    ]);
                    emit_positive_screen_polygon(rast, &poly_buf);
                }
                LineCap::Butt => {}
            }
            continue;
        }

        // 1. 每段主体矩形
        for &(a, b, _t, n) in &segs {
            poly_buf.clear();
            poly_buf.extend_from_slice(&[
                ctm.map_pt(Pt::new(a.x - n.x * hw, a.y - n.y * hw)),
                ctm.map_pt(Pt::new(b.x - n.x * hw, b.y - n.y * hw)),
                ctm.map_pt(Pt::new(b.x + n.x * hw, b.y + n.y * hw)),
                ctm.map_pt(Pt::new(a.x + n.x * hw, a.y + n.y * hw)),
            ]);
            emit_positive_screen_polygon(rast, &poly_buf);
        }

        // 2. 相邻线段拐角连接楔形
        let join_pairs = if sp.closed {
            segs.len()
        } else {
            segs.len().saturating_sub(1)
        };
        for i in 0..join_pairs {
            let (_a0, b0, t0, n0) = segs[i];
            let (a1, _b1, t1, n1) = segs[(i + 1) % segs.len()];
            if b0.dist_sq(a1) > 1e-6 {
                continue;
            }
            let pivot = b0;
            let cross = t0.x * t1.y - t0.y * t1.x;
            if cross.abs() <= 1e-5 && (t0.x * t1.x + t0.y * t1.y) > 0.0 {
                continue;
            }
            // 选择转向外凸侧法线
            let (out0, out1) = if cross > 0.0 {
                (Pt::new(-n0.x, -n0.y), Pt::new(-n1.x, -n1.y))
            } else {
                (n0, n1)
            };

            let p_start = Pt::new(pivot.x + out0.x * hw, pivot.y + out0.y * hw);
            let p_end = Pt::new(pivot.x + out1.x * hw, pivot.y + out1.y * hw);

            poly_buf.clear();
            poly_buf.push(ctm.map_pt(pivot));
            poly_buf.push(ctm.map_pt(p_start));

            match style.stroke_linejoin {
                LineJoin::Bevel => {}
                LineJoin::Miter => {
                    let denom = 1.0 + (out0.x * out1.x + out0.y * out1.y);
                    let ml = style.stroke_miterlimit;
                    // miter_len / hw = sqrt(2 / denom) <= ml  <=>  2 <= ml^2 * denom
                    if denom > 1e-5 && 2.0 <= ml * ml * denom {
                        let det = t0.x * t1.y - t0.y * t1.x;
                        if det.abs() > 1e-5 {
                            let dx = p_end.x - p_start.x;
                            let dy = p_end.y - p_start.y;
                            let s = (dx * t1.y - dy * t1.x) / det;
                            let miter_pt = Pt::new(p_start.x + t0.x * s, p_start.y + t0.y * s);
                            poly_buf.push(ctm.map_pt(miter_pt));
                        }
                    }
                }
                LineJoin::Round => {
                    let a0 = out0.y.atan2(out0.x);
                    let mut da = (out0.x * out1.y - out0.y * out1.x)
                        .atan2(out0.x * out1.x + out0.y * out1.y);
                    // 180 度反向发卡弯沿正确外侧旋转半圆
                    if da.abs() < 1e-5 && (out0.x * out1.x + out0.y * out1.y) < 0.0 {
                        da = PI;
                    }
                    let steps = ((da.abs() / arc_step).ceil() as usize).clamp(1, 128);
                    for k in 1..steps {
                        let ang = a0 + da * (k as f32 / steps as f32);
                        let (sa, ca) = ang.sin_cos();
                        poly_buf.push(ctm.map_pt(Pt::new(pivot.x + ca * hw, pivot.y + sa * hw)));
                    }
                }
            }

            poly_buf.push(ctm.map_pt(p_end));
            emit_positive_screen_polygon(rast, &poly_buf);
        }

        // 3. 开放子路径首尾端帽
        if !sp.closed {
            let (start_pt, _, start_t, start_n) = segs[0];
            emit_cap(
                start_pt,
                Pt::new(-start_t.x, -start_t.y),
                Pt::new(-start_n.x, -start_n.y),
                hw,
                style.stroke_linecap,
                arc_step,
                ctm,
                &mut poly_buf,
                rast,
            );

            let (_, end_pt, end_t, end_n) = segs[segs.len() - 1];
            emit_cap(
                end_pt,
                end_t,
                end_n,
                hw,
                style.stroke_linecap,
                arc_step,
                ctm,
                &mut poly_buf,
                rast,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_cap(
    center: Pt,
    out_dir: Pt,
    side_n: Pt,
    hw: f32,
    cap: LineCap,
    arc_step: f32,
    ctm: Affine2d,
    poly_buf: &mut Vec<Pt>,
    rast: &mut AnalyticRasterizer,
) {
    match cap {
        LineCap::Butt => {}
        LineCap::Square => {
            let p0 = Pt::new(center.x - side_n.x * hw, center.y - side_n.y * hw);
            let p1 = Pt::new(p0.x + out_dir.x * hw, p0.y + out_dir.y * hw);
            let p3 = Pt::new(center.x + side_n.x * hw, center.y + side_n.y * hw);
            let p2 = Pt::new(p3.x + out_dir.x * hw, p3.y + out_dir.y * hw);
            poly_buf.clear();
            poly_buf.extend_from_slice(&[
                ctm.map_pt(p0),
                ctm.map_pt(p1),
                ctm.map_pt(p2),
                ctm.map_pt(p3),
            ]);
            emit_positive_screen_polygon(rast, poly_buf);
        }
        LineCap::Round => {
            emit_user_disk(center, hw, arc_step, ctm, poly_buf, rast);
        }
    }
}

fn emit_user_disk(
    center: Pt,
    radius: f32,
    arc_step: f32,
    ctm: Affine2d,
    poly_buf: &mut Vec<Pt>,
    rast: &mut AnalyticRasterizer,
) {
    let steps = ((TAU / arc_step).ceil() as usize).clamp(12, 256);
    poly_buf.clear();
    for i in 0..steps {
        let ang = TAU * (i as f32 / steps as f32);
        let (sa, ca) = ang.sin_cos();
        poly_buf.push(ctm.map_pt(Pt::new(center.x + ca * radius, center.y + sa * radius)));
    }
    emit_positive_screen_polygon(rast, poly_buf);
}

/// 保证屏幕空间多边形绕向一致（有向鞋带面积恒为正），使多段重叠笔画/圆角楔形在 `NonZero` 下完美并集无孔洞。
fn emit_positive_screen_polygon(rast: &mut AnalyticRasterizer, pts: &[Pt]) {
    if pts.len() < 3 {
        return;
    }
    let mut area2 = 0.0f32;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        area2 += a.x * b.y - b.x * a.y;
    }
    if area2.abs() < 1e-6 {
        return;
    }
    if area2 > 0.0 {
        for i in 0..pts.len() {
            rast.add_edge(pts[i], pts[(i + 1) % pts.len()]);
        }
    } else {
        for i in (0..pts.len()).rev() {
            let next = if i == 0 { pts.len() - 1 } else { i - 1 };
            rast.add_edge(pts[i], pts[next]);
        }
    }
}

// ============================================================================
// 扫描线有向梯形精确解析面积抗锯齿光栅器 & 预乘 Alpha 画布
// ============================================================================

struct AnalyticRasterizer {
    width: u32,
    height: u32,
    /// `width * height` 当前图元局部梯形面积贡献
    local_area: Vec<f32>,
    /// `(width + 1) * height` 跨列绕数增量
    winding_delta: Vec<f32>,
    /// 当前图元触及的扫描行区间 `[min_y, max_y)`，避免全屏清零开销
    dirty_y_min: u32,
    dirty_y_max: u32,
}

impl AnalyticRasterizer {
    fn new(width: u32, height: u32) -> Self {
        let w = width as usize;
        let h = height as usize;
        Self {
            width,
            height,
            local_area: vec![0.0; w * h],
            winding_delta: vec![0.0; (w + 1) * h],
            dirty_y_min: height,
            dirty_y_max: 0,
        }
    }

    fn reset(&mut self) {
        if self.dirty_y_min < self.dirty_y_max {
            let w = self.width as usize;
            let y0 = self.dirty_y_min as usize;
            let y1 = (self.dirty_y_max as usize).min(self.height as usize);
            self.local_area[y0 * w..y1 * w].fill(0.0);
            self.winding_delta[y0 * (w + 1)..y1 * (w + 1)].fill(0.0);
        }
        self.dirty_y_min = self.height;
        self.dirty_y_max = 0;
    }

    fn add_edge(&mut self, p0: Pt, p1: Pt) {
        if !p0.x.is_finite() || !p0.y.is_finite() || !p1.x.is_finite() || !p1.y.is_finite() {
            return;
        }
        if (p1.y - p0.y).abs() < 1e-7 {
            return;
        }

        let (dir, mut x0, mut y0, mut x1, mut y1) = if p0.y < p1.y {
            (1.0f32, p0.x, p0.y, p1.x, p1.y)
        } else {
            (-1.0f32, p1.x, p1.y, p0.x, p0.y)
        };

        let h_f = self.height as f32;
        if y1 <= 0.0 || y0 >= h_f {
            return;
        }

        let dx_dy = (x1 - x0) / (y1 - y0);
        if y0 < 0.0 {
            x0 += (0.0 - y0) * dx_dy;
            y0 = 0.0;
        }
        if y1 > h_f {
            x1 -= (y1 - h_f) * dx_dy;
            y1 = h_f;
        }
        if y1 <= y0 {
            return;
        }

        let row_start = (y0.floor() as i32).clamp(0, self.height as i32 - 1) as u32;
        let row_end = ((y1.ceil() as i32).clamp(0, self.height as i32) as u32).max(row_start + 1);
        self.dirty_y_min = self.dirty_y_min.min(row_start);
        self.dirty_y_max = self.dirty_y_max.max(row_end.min(self.height));

        let mut cur_y = y0;
        let mut cur_x = x0;
        for row in row_start..row_end.min(self.height) {
            let next_y = ((row + 1) as f32).min(y1);
            if next_y <= cur_y {
                continue;
            }
            let next_x = if (next_y - y1).abs() < 1e-6 {
                x1
            } else {
                x0 + (next_y - y0) * dx_dy
            };
            self.add_scanline_segment(row as usize, cur_x, cur_y, next_x, next_y, dir);
            cur_y = next_y;
            cur_x = next_x;
        }
    }

    fn add_scanline_segment(
        &mut self,
        row: usize,
        xa: f32,
        ya: f32,
        xb: f32,
        yb: f32,
        dir: f32,
    ) {
        let dy_total = (yb - ya) * dir;
        if dy_total.abs() < 1e-8 {
            return;
        }
        let w = self.width as usize;
        let w_f = self.width as f32;
        let area_row = row * w;
        let wind_row = row * (w + 1);

        let x_min = xa.min(xb);
        let x_max = xa.max(xb);

        if x_max <= 0.0 {
            self.winding_delta[wind_row] += dy_total;
            return;
        }
        if x_min >= w_f {
            return;
        }

        // 近垂直于单个像素列内部（最常见情形快速路径）
        if (xb - xa).abs() < 1e-6 {
            let col = (xa.floor() as i32).clamp(0, w as i32 - 1) as usize;
            let x_local = (xa - col as f32).clamp(0.0, 1.0);
            self.local_area[area_row + col] += dy_total * (1.0 - x_local);
            self.winding_delta[wind_row + col + 1] += dy_total;
            return;
        }

        // 统一按 x 从左向右扫描跨越的像素列，保持有向 dy 精确守恒
        let (x_left, y_left, x_right, y_right, sign_lr) = if xa < xb {
            (xa, ya, xb, yb, dir)
        } else {
            (xb, yb, xa, ya, -dir)
        };
        let dy_dx = (y_right - y_left) / (x_right - x_left);

        if x_left < 0.0 {
            let y_at_zero = y_left + (0.0 - x_left) * dy_dx;
            self.winding_delta[wind_row] += (y_at_zero - y_left) * sign_lr;
        }

        let vis_x0 = x_left.max(0.0);
        let vis_x1 = x_right.min(w_f);
        if vis_x1 <= vis_x0 {
            return;
        }

        let col_start = (vis_x0.floor() as i32).clamp(0, w as i32 - 1) as usize;
        let col_end = ((vis_x1.ceil() as i32).clamp(0, w as i32) as usize).max(col_start + 1);

        let mut cx0 = vis_x0;
        let mut cy0 = y_left + (cx0 - x_left) * dy_dx;
        for col in col_start..col_end.min(w) {
            let cx1 = ((col + 1) as f32).min(vis_x1);
            if cx1 <= cx0 {
                continue;
            }
            let cy1 = y_left + (cx1 - x_left) * dy_dx;
            let seg_dy = (cy1 - cy0) * sign_lr;
            let x_avg_local = ((cx0 - col as f32) + (cx1 - col as f32)) * 0.5;
            self.local_area[area_row + col] += seg_dy * (1.0 - x_avg_local);
            self.winding_delta[wind_row + col + 1] += seg_dy;
            cx0 = cx1;
            cy0 = cy1;
        }
    }
}

struct PremulCanvas {
    width: u32,
    height: u32,
    /// `[r_pm, g_pm, b_pm, a]` 归一化 `[0.0, 1.0]` 浮点预乘缓冲
    pixels: Vec<[f32; 4]>,
}

impl PremulCanvas {
    fn new(width: u32, height: u32, pixel_count: usize) -> Self {
        Self {
            width,
            height,
            pixels: vec![[0.0; 4]; pixel_count],
        }
    }

    fn composite_rasterizer(
        &mut self,
        rast: &AnalyticRasterizer,
        rule: FillRule,
        color_rgba: [u8; 4],
        opacity: f32,
    ) {
        if rast.dirty_y_min >= rast.dirty_y_max || opacity <= 0.0 || color_rgba[3] == 0 {
            return;
        }
        let base_a = (color_rgba[3] as f32 / 255.0) * opacity.clamp(0.0, 1.0);
        if base_a <= 1e-6 {
            return;
        }
        let cr = color_rgba[0] as f32 / 255.0;
        let cg = color_rgba[1] as f32 / 255.0;
        let cb = color_rgba[2] as f32 / 255.0;

        let w = self.width as usize;
        let y0 = rast.dirty_y_min as usize;
        let y1 = (rast.dirty_y_max as usize).min(self.height as usize);

        for row in y0..y1 {
            let area_base = row * w;
            let wind_base = row * (w + 1);
            let dst_row = &mut self.pixels[area_base..area_base + w];
            let mut accum = 0.0f32;

            for col in 0..w {
                accum += rast.winding_delta[wind_base + col];
                let raw = accum + rast.local_area[area_base + col];
                if raw.abs() <= 1e-5 {
                    continue;
                }
                let cov = match rule {
                    FillRule::NonZero => raw.abs().min(1.0),
                    FillRule::EvenOdd => {
                        let rem = raw.abs().rem_euclid(2.0);
                        let folded = if rem > 1.0 { 2.0 - rem } else { rem };
                        folded.min(1.0)
                    }
                };
                if cov <= 1e-5 {
                    continue;
                }
                let src_a = (base_a * cov).clamp(0.0, 1.0);
                let inv_sa = 1.0 - src_a;
                let dst = &mut dst_row[col];
                dst[0] = cr * src_a + dst[0] * inv_sa;
                dst[1] = cg * src_a + dst[1] * inv_sa;
                dst[2] = cb * src_a + dst[2] * inv_sa;
                dst[3] = src_a + dst[3] * inv_sa;
            }
        }
    }

    fn blend_child_layer(&mut self, layer: &PremulCanvas, opacity: f32) {
        let op = opacity.clamp(0.0, 1.0);
        if op <= 1e-6 {
            return;
        }
        for (dst, src) in self.pixels.iter_mut().zip(layer.pixels.iter()) {
            if src[3] <= 1e-6 {
                continue;
            }
            let sr = src[0] * op;
            let sg = src[1] * op;
            let sb = src[2] * op;
            let sa = src[3] * op;
            let inv_sa = 1.0 - sa;
            dst[0] = sr + dst[0] * inv_sa;
            dst[1] = sg + dst[1] * inv_sa;
            dst[2] = sb + dst[2] * inv_sa;
            dst[3] = sa + dst[3] * inv_sa;
        }
    }
}

// ============================================================================
// 递归场景图遍历与绘制
// ============================================================================

fn render_element(
    el: &XmlElement,
    parent_style: &RenderStyle,
    parent_ctm: Affine2d,
    tint_rgb: Option<[u8; 3]>,
    canvas: &mut PremulCanvas,
    rast: &mut AnalyticRasterizer,
    is_root_svg: bool,
) {
    let tag = local_tag_name(&el.tag);
    // 跳过非直接可见的定义/裁剪/元数据容器
    if matches!(
        tag.to_ascii_lowercase().as_str(),
        "defs"
            | "clippath"
            | "mask"
            | "symbol"
            | "marker"
            | "pattern"
            | "lineargradient"
            | "radialgradient"
            | "style"
            | "title"
            | "desc"
            | "metadata"
    ) {
        return;
    }

    let (style, elem_opacity) = parent_style.inherit_and_apply(el);
    if style.display_none || elem_opacity <= 0.0 {
        return;
    }

    let mut ctm = parent_ctm;
    if let Some(tf) = el.attr("transform") {
        ctm = ctm.then(parse_transform_attr(tf));
    }
    if !is_root_svg && tag.eq_ignore_ascii_case("svg") {
        let nx = el.attr("x").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
        let ny = el.attr("y").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
        if nx != 0.0 || ny != 0.0 {
            ctm = ctm.then(Affine2d::translate(nx, ny));
        }
    }

    let is_container = tag.eq_ignore_ascii_case("svg") || tag.eq_ignore_ascii_case("g");
    if is_container {
        if elem_opacity < 0.999 && !el.children.is_empty() {
            let mut group_layer =
                PremulCanvas::new(canvas.width, canvas.height, canvas.pixels.len());
            for child in &el.children {
                render_element(
                    child,
                    &style,
                    ctm,
                    tint_rgb,
                    &mut group_layer,
                    rast,
                    false,
                );
            }
            canvas.blend_child_layer(&group_layer, elem_opacity);
        } else {
            for child in &el.children {
                render_element(child, &style, ctm, tint_rgb, canvas, rast, false);
            }
        }
        return;
    }

    if style.visibility_hidden {
        return;
    }

    let tag_lower = tag.to_ascii_lowercase();
    let is_line_elem = tag_lower == "line";
    let maybe_path = match tag_lower.as_str() {
        "path" => el.attr("d").map(parse_svg_path_data),
        "rect" => build_rect_path(el),
        "circle" => {
            let cx = el.attr("cx").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            let cy = el.attr("cy").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            let r = el.attr("r").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            build_ellipse_like_path(cx, cy, r, r)
        }
        "ellipse" => {
            let cx = el.attr("cx").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            let cy = el.attr("cy").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            let rx = el.attr("rx").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            let ry = el.attr("ry").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            build_ellipse_like_path(cx, cy, rx, ry)
        }
        "line" => {
            let x1 = el.attr("x1").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            let y1 = el.attr("y1").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            let x2 = el.attr("x2").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            let y2 = el.attr("y2").and_then(|s| parse_svg_length(s, 1.0)).unwrap_or(0.0);
            let mut p = VectorPath::default();
            let a = Pt::new(x1, y1);
            let b = Pt::new(x2, y2);
            p.move_to(a);
            p.line_to(a, b);
            Some(p)
        }
        "polyline" => el.attr("points").and_then(|pts| build_poly_path(pts, false)),
        "polygon" => el.attr("points").and_then(|pts| build_poly_path(pts, true)),
        _ => None,
    };

    let Some(path) = maybe_path else {
        return;
    };
    if path.subpaths.is_empty() {
        return;
    }

    let fill_color = if is_line_elem {
        None
    } else {
        style.resolve_paint(style.fill, tint_rgb)
    };
    let stroke_color = if style.stroke_width > 0.0 {
        style.resolve_paint(style.stroke, tint_rgb)
    } else {
        None
    };
    if fill_color.is_none() && stroke_color.is_none() {
        return;
    }

    let tol_user = (0.04 / ctm.max_scale()).clamp(1e-4, 0.25);
    let flat_subpaths = flatten_vector_path(&path, tol_user);

    // 若同一图元同时存在 fill 与 stroke 且自身 `opacity < 1.0`，先在独立图层内合成再整体乘 opacity，避免描边半透明叠底透出填充
    let needs_isolated_elem_layer =
        elem_opacity < 0.999 && fill_color.is_some() && stroke_color.is_some();

    let draw_into = |dst_canvas: &mut PremulCanvas, rast: &mut AnalyticRasterizer, op_mul: f32| {
        if let Some(fc) = fill_color {
            let eff_op = style.fill_opacity * op_mul;
            if eff_op > 0.0 {
                rast.reset();
                for sp in &flat_subpaths {
                    if sp.pts.len() < 3 {
                        continue;
                    }
                    for i in 0..sp.pts.len() {
                        let a = ctm.map_pt(sp.pts[i]);
                        let b = ctm.map_pt(sp.pts[(i + 1) % sp.pts.len()]);
                        rast.add_edge(a, b);
                    }
                }
                dst_canvas.composite_rasterizer(rast, style.fill_rule, fc, eff_op);
            }
        }

        if let Some(sc) = stroke_color {
            let eff_op = style.stroke_opacity * op_mul;
            if eff_op > 0.0 {
                rast.reset();
                rasterize_stroke_subpaths(&flat_subpaths, &style, ctm, tol_user, rast);
                dst_canvas.composite_rasterizer(rast, FillRule::NonZero, sc, eff_op);
            }
        }
    };

    if needs_isolated_elem_layer {
        let mut elem_layer = PremulCanvas::new(canvas.width, canvas.height, canvas.pixels.len());
        draw_into(&mut elem_layer, rast, 1.0);
        canvas.blend_child_layer(&elem_layer, elem_opacity);
    } else {
        draw_into(canvas, rast, elem_opacity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stage1_contract::GLYPH_ATLAS_NAMESPACE_BIT;

    fn count_nonzero_alpha_pixels(img: &DecodedPremulImage) -> usize {
        img.premul_rgba8
            .chunks_exact(4)
            .filter(|px| px[3] > 0)
            .count()
    }

    fn count_smooth_edge_pixels(img: &DecodedPremulImage) -> usize {
        img.premul_rgba8
            .chunks_exact(4)
            .filter(|px| px[3] > 0 && px[3] < 255)
            .count()
    }

    #[test]
    fn complex_cubic_bezier_and_arc_path_with_antialiased_edges() {
        // 包含 M/C/S/Q/T/A/H/V/L/Z 全部路径指令的复合图标（外圆弧徽章 + 内部三次贝塞尔心形/波浪线）
        let svg = r##"
        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
            <g fill="none" stroke="#3B82F6" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                <path d="M12 2a10 10 0 100 20 10 10 0 000-20z" fill="#DBEAFE" fill-opacity="0.5"/>
                <path d="M6 13 C 8 8, 10 8, 12 12 S 16 16, 18 11 Q 19 9, 20 11 T 21 12 H 19 V 14 L 17 14"/>
            </g>
        </svg>
        "##;

        let spec = SvgRasterSpec {
            target_width_px: 48,
            target_height_px: 48,
            tint_rgba: None,
        };
        let img = rasterize_svg(svg, &spec).expect("rasterize complex path SVG");
        assert_eq!((img.width_px, img.height_px), (48, 48));
        assert!(img.check_premultiplied_invariant());

        let total_lit = count_nonzero_alpha_pixels(&img);
        let aa_edges = count_smooth_edge_pixels(&img);
        assert!(total_lit > 600, "expected substantial filled/stroked area, got {total_lit}");
        assert!(aa_edges > 80, "expected smooth anti-aliased edge pixels, got {aa_edges}");

        // 四角外侧像素应保持全透明 (0,0,0,0)
        assert_eq!(&img.premul_rgba8[0..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn circle_rect_stroke_and_dpi_scaling_1x_1_5x_2x() {
        let svg = r##"
        <svg viewBox="0 0 24 24">
            <rect x="2" y="2" width="20" height="20" rx="4" fill="none" stroke="rgb(16, 185, 129)" stroke-width="2"/>
            <circle cx="12" cy="12" r="5" fill="#10B981" opacity="0.8"/>
            <line x1="6" y1="12" x2="18" y2="12" stroke="#FFFFFF" stroke-width="1.5" stroke-linecap="round"/>
        </svg>
        "##;

        // 1.0x (24x24), 1.5x (36x36), 2.0x (48x48)
        let img_1x = rasterize_svg(
            svg,
            &SvgRasterSpec {
                target_width_px: 24,
                target_height_px: 24,
                tint_rgba: None,
            },
        )
        .expect("1.0x raster");
        let img_1_5x = rasterize_svg(
            svg,
            &SvgRasterSpec {
                target_width_px: 36,
                target_height_px: 36,
                tint_rgba: None,
            },
        )
        .expect("1.5x raster");
        let img_2x = rasterize_svg(
            svg,
            &SvgRasterSpec {
                target_width_px: 48,
                target_height_px: 48,
                tint_rgba: None,
            },
        )
        .expect("2.0x raster");

        assert_eq!((img_1x.width_px, img_1x.height_px), (24, 24));
        assert_eq!((img_1_5x.width_px, img_1_5x.height_px), (36, 36));
        assert_eq!((img_2x.width_px, img_2x.height_px), (48, 48));

        assert!(img_1x.check_premultiplied_invariant());
        assert!(img_1_5x.check_premultiplied_invariant());
        assert!(img_2x.check_premultiplied_invariant());

        let lit_1x = count_nonzero_alpha_pixels(&img_1x);
        let lit_1_5x = count_nonzero_alpha_pixels(&img_1_5x);
        let lit_2x = count_nonzero_alpha_pixels(&img_2x);
        assert!(
            lit_1x < lit_1_5x && lit_1_5x < lit_2x,
            "DPI scaling pixel coverage must strictly grow: 1x={lit_1x}, 1.5x={lit_1_5x}, 2x={lit_2x}"
        );
    }

    #[test]
    fn current_color_and_tint_rgba_theme_override_without_dark_fringes() {
        let lucide_like = r#"
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">
            <polyline points="20 6 9 17 4 12"/>
            <polygon points="18,3 21,3 19.5,5.5" fill="currentColor" stroke="none"/>
        </svg>
        "#;

        // 纯白半透明主题色 tint: [255, 255, 255, 200]
        let white_spec = SvgRasterSpec {
            target_width_px: 32,
            target_height_px: 32,
            tint_rgba: Some([255, 255, 255, 200]),
        };
        let white_img = rasterize_svg(lucide_like, &white_spec).expect("tint white");
        assert!(white_img.check_premultiplied_invariant());

        // 验证预乘纯白图标绝无黑边：任何非零 Alpha 纹素的 R_pm == G_pm == B_pm == A（误差 <= 1 LSB）
        let mut checked_semi = 0usize;
        for px in white_img.premul_rgba8.chunks_exact(4) {
            let a = px[3];
            if a > 0 {
                assert!((px[0] as i16 - a as i16).abs() <= 1, "dark fringe on R: {px:?}");
                assert!((px[1] as i16 - a as i16).abs() <= 1, "dark fringe on G: {px:?}");
                assert!((px[2] as i16 - a as i16).abs() <= 1, "dark fringe on B: {px:?}");
                assert!(a <= 200, "alpha exceeded tint alpha 200: {px:?}");
                if a < 200 {
                    checked_semi += 1;
                }
            }
        }
        assert!(checked_semi > 20, "must test semi-transparent AA pixels");

        // 珊瑚红主题色 tint: [244, 63, 94, 255]
        let coral_spec = SvgRasterSpec {
            target_width_px: 32,
            target_height_px: 32,
            tint_rgba: Some([244, 63, 94, 255]),
        };
        let coral_img = rasterize_svg(lucide_like, &coral_spec).expect("tint coral");
        assert!(coral_img.check_premultiplied_invariant());

        let has_full_coral = coral_img
            .premul_rgba8
            .chunks_exact(4)
            .any(|px| px == [244, 63, 94, 255]);
        assert!(has_full_coral, "interior stroke pixel must match exact coral tint [244, 63, 94, 255]");

        // 校验图集键命名空间与区分度
        let k_white = compute_svg_atlas_key(lucide_like, &white_spec);
        let k_coral = compute_svg_atlas_key(lucide_like, &coral_spec);
        assert_ne!(k_white, k_coral);
        assert_eq!(k_white & GLYPH_ATLAS_NAMESPACE_BIT, 0);
    }

    #[test]
    fn group_inheritance_transforms_evenodd_holes_and_color_syntaxes() {
        let svg = r##"
        <?xml version="1.0" encoding="UTF-8"?>
        <!-- Verify defs skipping, group inheritance, transforms, #RGB/#RRGGBBAA & evenodd cutout -->
        <svg viewBox="0 0 32 32" width="32" height="32">
            <defs>
                <rect x="0" y="0" width="32" height="32" fill="#FF0000"/>
            </defs>
            <g fill="#0AF" fill-rule="evenodd" opacity="0.9" transform="translate(2, 2)">
                <path d="M 2 2 H 26 V 26 H 2 Z M 9 9 H 19 V 19 H 9 Z"/>
            </g>
            <g stroke="#FF8800CC" stroke-width="2" stroke-linecap="square" stroke-linejoin="miter" fill="none">
                <ellipse cx="16" cy="16" rx="3" ry="2"/>
            </g>
        </svg>
        "##;

        let spec = SvgRasterSpec {
            target_width_px: 32,
            target_height_px: 32,
            tint_rgba: None,
        };
        let img = rasterize_svg(svg, &spec).expect("rasterize group + evenodd + defs");
        assert!(img.check_premultiplied_invariant());

        // <defs> red rect at (0, 0) MUST NOT be rendered -> pixel (0, 0) stays transparent!
        assert_eq!(&img.premul_rgba8[0..4], &[0, 0, 0, 0]);

        // Pixel (6, 6) lies inside outer ring -> must be lit with #00AAFF * 0.9
        let ring_idx = (6 * 32 + 6) * 4;
        assert!(img.premul_rgba8[ring_idx + 3] > 200);
        assert_eq!(img.premul_rgba8[ring_idx], 0);

        // Pixel (12, 12) lies inside the evenodd cutout hole (outside central ellipse rx=3, ry=2 at 16,16) -> transparent!
        let hole_idx = (12 * 32 + 12) * 4;
        assert_eq!(&img.premul_rgba8[hole_idx..hole_idx + 4], &[0, 0, 0, 0]);
    }

    #[test]
    fn malformed_xml_and_invalid_specs_return_err_cleanly() {
        let valid_spec = SvgRasterSpec {
            target_width_px: 24,
            target_height_px: 24,
            tint_rgba: None,
        };

        assert_eq!(rasterize_svg("", &valid_spec), Err(SvgRasterError::EmptyInput));
        assert_eq!(rasterize_svg("   \n\t ", &valid_spec), Err(SvgRasterError::EmptyInput));
        assert!(matches!(
            rasterize_svg("<div>not an svg</div>", &valid_spec),
            Err(SvgRasterError::MissingSvgRoot)
        ));
        assert!(matches!(
            rasterize_svg("<svg viewBox=\"0 0 24 24\"><g><path d=\"M0 0L10 10\"/></svg>", &valid_spec),
            Err(SvgRasterError::MalformedXml(_))
        ));
        assert!(matches!(
            rasterize_svg("<svg viewBox=\"0 0 24 24\"><path d=\"unclosed quote/></svg>", &valid_spec),
            Err(SvgRasterError::MalformedXml(_))
        ));
        assert!(matches!(
            rasterize_svg("<svg viewBox=\"0 0 -24 24\"></svg>", &valid_spec),
            Err(SvgRasterError::InvalidViewport(_))
        ));
        assert!(matches!(
            rasterize_svg(
                "<svg viewBox=\"0 0 24 24\"/>",
                &SvgRasterSpec {
                    target_width_px: 0,
                    target_height_px: 24,
                    tint_rgba: None,
                }
            ),
            Err(SvgRasterError::InvalidTargetDimensions { width: 0, height: 24 })
        ));
    }
}
