//! 零外部依赖极简 JSON 值与手写编解码器（支持 UTF-8 直通与 `\uXXXX` / UTF-16 代理对转义）

use std::fmt;

pub const MAX_JSON_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodecError {
    pub message: String,
    pub offset: usize,
}

impl CodecError {
    pub fn new(offset: usize, message: impl Into<String>) -> Self {
        Self { message: message.into(), offset }
    }
}

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "JSON codec error at byte {}: {}", self.offset, self.message)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub fn object<I, K>(entries: I) -> Self
    where
        I: IntoIterator<Item = (K, JsonValue)>,
        K: Into<String>,
    {
        Self::Object(entries.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }

    pub fn as_str(&self) -> Option<&str> {
        if let Self::Str(s) = self { Some(s.as_str()) } else { None }
    }

    pub fn as_bool(&self) -> Option<bool> {
        if let Self::Bool(b) = self { Some(*b) } else { None }
    }

    pub fn as_i64(&self) -> Option<i64> {
        if let Self::Int(n) = self { Some(*n) } else { None }
    }

    pub fn as_u64(&self) -> Option<u64> {
        match self {
            Self::Int(n) if *n >= 0 => Some(*n as u64),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Float(v) => Some(*v),
            Self::Int(n) => Some(*n as f64),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            Self::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

pub fn encode_json_str(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let code = c as u32;
                out.push_str("\\u00");
                out.push(char::from_digit((code >> 4) & 0xF, 16).unwrap_or('0'));
                out.push(char::from_digit(code & 0xF, 16).unwrap_or('0'));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn encode_json(value: &JsonValue) -> String {
    let mut out = String::with_capacity(128);
    write_json_value(value, &mut out);
    out
}

fn write_json_value(value: &JsonValue, out: &mut String) {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Int(n) => out.push_str(&n.to_string()),
        JsonValue::Float(f) if f.is_finite() => {
            let s = f.to_string();
            out.push_str(&s);
            if !s.contains('.') && !s.contains('e') && !s.contains('E') {
                out.push_str(".0");
            }
        }
        JsonValue::Float(_) => out.push_str("null"),
        JsonValue::Str(s) => encode_json_str(s, out),
        JsonValue::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 { out.push(','); }
                write_json_value(item, out);
            }
            out.push(']');
        }
        JsonValue::Object(entries) => {
            out.push('{');
            for (idx, (k, v)) in entries.iter().enumerate() {
                if idx > 0 { out.push(','); }
                encode_json_str(k, out);
                out.push(':');
                write_json_value(v, out);
            }
            out.push('}');
        }
    }
}

pub fn parse_json(src: &str) -> Result<JsonValue, CodecError> {
    let mut parser = Parser { src, bytes: src.as_bytes(), pos: 0 };
    let val = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(CodecError::new(parser.pos, "Unexpected trailing characters"));
    }
    Ok(val)
}

struct Parser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while matches!(self.bytes.get(self.pos), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, CodecError> {
        if depth > MAX_JSON_DEPTH {
            return Err(CodecError::new(self.pos, "Exceeded max JSON nesting depth"));
        }
        self.skip_ws();
        let b = self.peek().ok_or_else(|| CodecError::new(self.pos, "Unexpected EOF"))?;
        match b {
            b'n' => self.parse_literal(b"null", JsonValue::Null),
            b't' => self.parse_literal(b"true", JsonValue::Bool(true)),
            b'f' => self.parse_literal(b"false", JsonValue::Bool(false)),
            b'"' => self.parse_string().map(JsonValue::Str),
            b'[' => self.parse_array(depth + 1),
            b'{' => self.parse_object(depth + 1),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(CodecError::new(self.pos, "Unexpected token in JSON value")),
        }
    }

    fn parse_literal(&mut self, expected: &[u8], val: JsonValue) -> Result<JsonValue, CodecError> {
        let end = self.pos.saturating_add(expected.len());
        if self.bytes.get(self.pos..end) == Some(expected) {
            self.pos = end;
            Ok(val)
        } else {
            Err(CodecError::new(self.pos, "Invalid JSON literal"))
        }
    }

    fn parse_hex4(&mut self) -> Result<u16, CodecError> {
        let mut acc: u16 = 0;
        for _ in 0..4 {
            let b = self.peek().ok_or_else(|| CodecError::new(self.pos, "Incomplete \\uXXXX"))?;
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => return Err(CodecError::new(self.pos, "Invalid hex digit in \\uXXXX")),
            };
            acc = (acc << 4) | digit;
            self.pos += 1;
        }
        Ok(acc)
    }

    fn parse_unicode_escape(&mut self) -> Result<char, CodecError> {
        let unit = self.parse_hex4()?;
        if (0xD800..=0xDBFF).contains(&unit) {
            if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                return Err(CodecError::new(self.pos, "Unpaired high surrogate"));
            }
            self.pos += 2;
            let low = self.parse_hex4()?;
            if !(0xDC00..=0xDFFF).contains(&low) {
                return Err(CodecError::new(self.pos, "Invalid low surrogate"));
            }
            let cp = 0x10000 + (((u32::from(unit) - 0xD800) << 10) | (u32::from(low) - 0xDC00));
            char::from_u32(cp).ok_or_else(|| CodecError::new(self.pos, "Invalid codepoint"))
        } else if (0xDC00..=0xDFFF).contains(&unit) {
            Err(CodecError::new(self.pos, "Lone low surrogate"))
        } else {
            char::from_u32(u32::from(unit)).ok_or_else(|| CodecError::new(self.pos, "Invalid scalar"))
        }
    }

    fn parse_string(&mut self) -> Result<String, CodecError> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let b = self.peek().ok_or_else(|| CodecError::new(self.pos, "Unterminated string"))?;
            match b {
                b'"' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let esc = self.peek().ok_or_else(|| CodecError::new(self.pos, "EOF in escape"))?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\x08'),
                        b'f' => out.push('\x0c'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => out.push(self.parse_unicode_escape()?),
                        _ => return Err(CodecError::new(self.pos - 1, "Unknown escape sequence")),
                    }
                }
                0x00..=0x1F => return Err(CodecError::new(self.pos, "Unescaped control char")),
                _ => {
                    let tail = self.src.get(self.pos..).ok_or_else(|| CodecError::new(self.pos, "Bad UTF-8"))?;
                    let ch = tail.chars().next().ok_or_else(|| CodecError::new(self.pos, "Empty slice"))?;
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
    }

    fn consume_digits(&mut self) -> bool {
        let start = self.pos;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        self.pos > start
    }

    fn parse_number(&mut self) -> Result<JsonValue, CodecError> {
        let start = self.pos;
        if self.peek() == Some(b'-') { self.pos += 1; }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => { self.consume_digits(); }
            _ => return Err(CodecError::new(self.pos, "Invalid JSON number")),
        }
        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            if !self.consume_digits() {
                return Err(CodecError::new(self.pos, "Missing fraction digits"));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) { self.pos += 1; }
            if !self.consume_digits() {
                return Err(CodecError::new(self.pos, "Missing exponent digits"));
            }
        }
        let slice = self.src.get(start..self.pos).ok_or_else(|| CodecError::new(start, "Bad slice"))?;
        if !is_float {
            if let Ok(n) = slice.parse::<i64>() {
                return Ok(JsonValue::Int(n));
            }
        }
        let f = slice.parse::<f64>().map_err(|_| CodecError::new(start, "Invalid float"))?;
        if !f.is_finite() {
            return Err(CodecError::new(start, "Non-finite float"));
        }
        Ok(JsonValue::Float(f))
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, CodecError> {
        self.pos += 1;
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(CodecError::new(self.pos, "Expected ',' or ']'")),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, CodecError> {
        self.pos += 1;
        self.skip_ws();
        let mut entries = Vec::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(CodecError::new(self.pos, "Expected string key"));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(CodecError::new(self.pos, "Expected ':'"));
            }
            self.pos += 1;
            entries.push((key, self.parse_value(depth)?));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return Err(CodecError::new(self.pos, "Expected ',' or '}'")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_escapes_chinese_and_emoji() {
        let original = JsonValue::object([
            ("title", JsonValue::Str("棱镜逃生舱 \"Prism\" \\ 路径\n第二行\t🚀🦀✨".to_string())),
            ("ctrl", JsonValue::Str("bell:\x07 backspace:\x08 formfeed:\x0c".to_string())),
            ("count", JsonValue::Int(42)),
            ("ratio", JsonValue::Float(1.25)),
            ("flags", JsonValue::Array(vec![JsonValue::Bool(true), JsonValue::Null])),
        ]);
        let encoded = encode_json(&original);
        assert_eq!(parse_json(&encoded), Ok(original));
    }

    #[test]
    fn decode_utf16_surrogate_pairs_and_bmp_escapes() {
        let raw = r#"{"msg":"\u4E2D\u6587-\uD83D\uDE80-\uD83E\uDD80\/ok"}"#;
        let parsed = parse_json(raw);
        assert!(parsed.is_ok());
        if let Ok(val) = parsed {
            assert_eq!(val.get("msg").and_then(JsonValue::as_str), Some("中文-🚀-🦀/ok"));
        }
    }

    #[test]
    fn malformed_inputs_never_panic() {
        let bad_cases = [
            "", "{", r#"{"unterminated":"abc"#, r#"{"bad_esc":"\q"}"#, r#"{"short_hex":"\u12"}"#,
            r#"{"lone_hi":"\uD83D"}"#, r#"{"lone_hi_text":"\uD83Dabc"}"#, r#"{"lone_lo":"\uDE80"}"#,
            "{\"raw_newline\":\"line1\nline2\"}", r#"{"trailing":1} extra"#, r#"[1, 2, ]"#,
            r#"{"num": -}"#, r#"{"num": 1.}"#, r#"{"num": 1e+}"#,
        ];
        for case in bad_cases {
            assert!(parse_json(case).is_err(), "expected error for: {case}");
        }
        let deep = "[".repeat(MAX_JSON_DEPTH + 4) + &"]".repeat(MAX_JSON_DEPTH + 4);
        assert!(parse_json(&deep).is_err());
    }
}
