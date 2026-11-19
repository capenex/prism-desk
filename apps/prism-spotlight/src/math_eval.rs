//! 零依赖递归下降数学与进制表达式求值器（四则/乘方/取模/括号/十六进制/常用函数）

#[derive(Debug, Clone, PartialEq)]
pub struct MathResult {
    pub expr: String,
    pub value: f64,
    pub formatted: String,
    pub hex: Option<String>,
    pub bin: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64), Ident(String),
    Plus, Minus, Star, Slash, Percent, Caret, LParen, RParen, Comma,
}

pub fn try_eval_expression(raw: &str) -> Option<MathResult> {
    let trimmed = raw.trim();
    if trimmed.is_empty() { return None; }
    let (forced, expr_src) = match trimmed.strip_prefix('=') {
        Some(rest) => (true, rest.trim()),
        None => (false, trimmed),
    };
    let tokens = tokenize(expr_src).ok()?;
    if tokens.is_empty() || (!forced && tokens.len() == 1 && matches!(tokens[0], Tok::Ident(_))) {
        return None;
    }
    if !forced && !expr_src.starts_with("0x") && !expr_src.starts_with("0X") && tokens.len() < 2 {
        return None;
    }
    let val = eval_tokens(&tokens).ok()?;
    if !val.is_finite() { return None; }
    let clean = if val.abs() < 1e-12 { 0.0 } else { val };
    let (formatted, hex, bin) = format_math_value(clean);
    Some(MathResult { expr: expr_src.to_string(), value: clean, formatted, hex, bin })
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn eval_expression(expr: &str) -> Result<f64, &'static str> {
    let tokens = tokenize(expr.trim())?;
    if tokens.is_empty() { return Err("empty expression"); }
    let v = eval_tokens(&tokens)?;
    if v.is_finite() { Ok(v) } else { Err("non-finite result") }
}

fn tokenize(src: &str) -> Result<Vec<Tok>, &'static str> {
    let (bytes, mut i, mut out) = (src.as_bytes(), 0usize, Vec::with_capacity(16));
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() { i += 1; continue; }
        if b == b'0' && i + 2 < bytes.len() && matches!(bytes[i + 1], b'x' | b'X') {
            i += 2;
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_hexdigit() || bytes[i] == b'_') { i += 1; }
            let raw_hex: String = src.get(start..i).unwrap_or("").chars().filter(|&c| c != '_').collect();
            out.push(Tok::Num(u64::from_str_radix(&raw_hex, 16).map_err(|_| "invalid hex")? as f64));
            continue;
        }
        if b.is_ascii_digit() || (b == b'.' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit()) {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || matches!(bytes[i], b'.' | b'_')) { i += 1; }
            if i < bytes.len() && matches!(bytes[i], b'e' | b'E') {
                let save = i;
                i += 1;
                if i < bytes.len() && matches!(bytes[i], b'+' | b'-') { i += 1; }
                let exp_start = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() { i += 1; }
                if i == exp_start { i = save; }
            }
            let num_s: String = src.get(start..i).unwrap_or("").chars().filter(|&c| c != '_').collect();
            out.push(Tok::Num(num_s.parse::<f64>().map_err(|_| "invalid number")?));
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') { i += 1; }
            out.push(Tok::Ident(src.get(start..i).unwrap_or("").to_ascii_lowercase()));
            continue;
        }
        out.push(match b {
            b'+' => Tok::Plus, b'-' => Tok::Minus, b'*' => Tok::Star, b'/' => Tok::Slash,
            b'%' => Tok::Percent, b'^' => Tok::Caret, b'(' => Tok::LParen, b')' => Tok::RParen,
            b',' => Tok::Comma, _ => return Err("unexpected char"),
        });
        i += 1;
    }
    Ok(out)
}

struct Parser<'a> { toks: &'a [Tok], pos: usize }

fn eval_tokens(toks: &[Tok]) -> Result<f64, &'static str> {
    let mut p = Parser { toks, pos: 0 };
    let v = p.parse_expr()?;
    if p.pos != p.toks.len() { return Err("trailing tokens"); }
    Ok(v)
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&'a Tok> { self.toks.get(self.pos) }
    fn next(&mut self) -> Option<&'a Tok> { let t = self.toks.get(self.pos)?; self.pos += 1; Some(t) }

    fn parse_expr(&mut self) -> Result<f64, &'static str> {
        let mut lhs = self.parse_term()?;
        while let Some(op) = self.peek() {
            match op {
                Tok::Plus => { self.pos += 1; lhs += self.parse_term()?; }
                Tok::Minus => { self.pos += 1; lhs -= self.parse_term()?; }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_term(&mut self) -> Result<f64, &'static str> {
        let mut lhs = self.parse_unary()?;
        while let Some(op) = self.peek() {
            match op {
                Tok::Star => { self.pos += 1; lhs *= self.parse_unary()?; }
                Tok::Slash | Tok::Percent => {
                    let is_div = matches!(op, Tok::Slash);
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs.abs() < 1e-15 { return Err("division by zero"); }
                    if is_div { lhs /= rhs; } else { lhs %= rhs; }
                }
                _ => break,
            }
        }
        Ok(lhs)
    }

    fn parse_unary(&mut self) -> Result<f64, &'static str> {
        match self.peek() {
            Some(Tok::Plus) => { self.pos += 1; self.parse_unary() }
            Some(Tok::Minus) => { self.pos += 1; Ok(-self.parse_unary()?) }
            _ => self.parse_power(),
        }
    }

    fn parse_power(&mut self) -> Result<f64, &'static str> {
        let base = self.parse_primary()?;
        if matches!(self.peek(), Some(Tok::Caret)) { self.pos += 1; return Ok(base.powf(self.parse_unary()?)); }
        Ok(base)
    }

    fn parse_primary(&mut self) -> Result<f64, &'static str> {
        match self.next() {
            Some(Tok::Num(v)) => Ok(*v),
            Some(Tok::LParen) => {
                let inner = self.parse_expr()?;
                if !matches!(self.next(), Some(Tok::RParen)) { return Err("missing closing paren"); }
                Ok(inner)
            }
            Some(Tok::Ident(name)) if matches!(self.peek(), Some(Tok::LParen)) => {
                self.pos += 1;
                let mut args = Vec::with_capacity(2);
                if !matches!(self.peek(), Some(Tok::RParen)) {
                    loop {
                        args.push(self.parse_expr()?);
                        if matches!(self.peek(), Some(Tok::Comma)) { self.pos += 1; } else { break; }
                    }
                }
                if !matches!(self.next(), Some(Tok::RParen)) { return Err("missing fn paren"); }
                eval_fn(name, &args)
            }
            Some(Tok::Ident(name)) => match name.as_str() {
                "pi" => Ok(std::f64::consts::PI),
                "e" => Ok(std::f64::consts::E),
                "tau" => Ok(std::f64::consts::TAU),
                _ => Err("unknown identifier"),
            },
            _ => Err("unexpected token"),
        }
    }
}

fn eval_fn(name: &str, args: &[f64]) -> Result<f64, &'static str> {
    match (name, args) {
        ("sqrt", [x]) if *x >= 0.0 => Ok(x.sqrt()),
        ("sin", [x]) => Ok(x.sin()),
        ("cos", [x]) => Ok(x.cos()),
        ("tan", [x]) => Ok(x.tan()),
        ("abs", [x]) => Ok(x.abs()),
        ("ln", [x]) if *x > 0.0 => Ok(x.ln()),
        ("log", [x]) if *x > 0.0 => Ok(x.log10()),
        ("log", [x, b]) if *x > 0.0 && *b > 0.0 && (*b - 1.0).abs() > 1e-12 => Ok(x.log(*b)),
        ("pow", [a, b]) => Ok(a.powf(*b)),
        ("round", [x]) => Ok(x.round()),
        ("floor", [x]) => Ok(x.floor()),
        ("ceil", [x]) => Ok(x.ceil()),
        ("min", [a, b]) => Ok(a.min(*b)),
        ("max", [a, b]) => Ok(a.max(*b)),
        _ => Err("invalid function call"),
    }
}

fn format_math_value(v: f64) -> (String, Option<String>, Option<String>) {
    let rounded = v.round();
    if (v - rounded).abs() < 1e-9 && rounded.abs() <= (i64::MAX as f64) * 0.5 {
        let n = rounded as i64;
        let hex = if n >= 0 { format!("0x{n:X}") } else { format!("-0x{:X}", n.unsigned_abs()) };
        return (n.to_string(), Some(hex), Some(format_binary(n)));
    }
    let trimmed = format!("{v:.10}").trim_end_matches('0').trim_end_matches('.').to_string();
    (if trimmed == "-0" { "0".into() } else { trimmed }, None, None)
}

fn format_binary(n: i64) -> String {
    let bits = format!("{:b}", n.unsigned_abs());
    let mut out = String::with_capacity(bits.len() + bits.len() / 4 + 3);
    if n < 0 { out.push('-'); }
    out.push_str("0b");
    for (idx, ch) in bits.chars().enumerate() {
        if idx > 0 && (bits.len() - idx) % 4 == 0 { out.push('_'); }
        out.push(ch);
    }
    out
}
