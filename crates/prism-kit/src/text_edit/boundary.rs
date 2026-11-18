//! 字符分类与鼠标命中定位（纯函数下层子模块，零状态）。

use prism_math::LogicalPx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CharClass {
    Space,
    Word,
    Punct,
}

pub(super) fn classify(c: char) -> CharClass {
    if c.is_whitespace() {
        CharClass::Space
    } else if c.is_alphanumeric() || c == '_' {
        CharClass::Word
    } else {
        CharClass::Punct
    }
}

/// 鼠标命中：给定每个字符的逻辑像素前进宽度，返回最接近 `x` 的光标字符索引。
pub fn hit_test_char_index(x: LogicalPx, advances: &[LogicalPx]) -> usize {
    let mut acc = 0.0_f32;
    for (i, w) in advances.iter().enumerate() {
        if x.0 < acc + w.0 * 0.5 {
            return i;
        }
        acc += w.0;
    }
    advances.len()
}
