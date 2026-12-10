//! 零外部依赖的严格 JSON 游标（仅用于 `strict::parse_strict_decimal_json`）。

use crate::{DecimalError, DecimalResult, MAX_SCALE};

/// 零外部依赖的严格 JSON 游标（仅用于 `parse_strict_decimal_json`）。
pub(super) struct JsonCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonCursor<'a> {
    pub(super) const fn new(raw: &'a str) -> Self {
        Self { bytes: raw.as_bytes(), pos: 0 }
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    pub(super) fn advance(&mut self) {
        if self.pos < self.bytes.len() {
            self.pos += 1;
        }
    }

    pub(super) const fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    pub(super) fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.advance();
            } else {
                break;
            }
        }
    }

    pub(super) fn expect_byte(&mut self, expected: u8, err_msg: &str) -> DecimalResult<()> {
        if self.peek() == Some(expected) {
            self.advance();
            Ok(())
        } else {
            Err(DecimalError::Parse(err_msg.into()))
        }
    }

    pub(super) fn parse_json_string(&mut self, not_str_msg: &str) -> DecimalResult<String> {
        if self.peek() != Some(b'"') {
            return Err(DecimalError::Parse(not_str_msg.into()));
        }
        self.advance();

        let mut out = String::new();
        while let Some(b) = self.peek() {
            match b {
                b'"' => {
                    self.advance();
                    return Ok(out);
                }
                b'\\' => {
                    self.advance();
                    let esc = self
                        .peek()
                        .ok_or_else(|| DecimalError::Parse("JSON 字符串转义不完整".into()))?;
                    self.advance();
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            let ch = char::from_u32(u32::from(code)).ok_or_else(|| {
                                DecimalError::Parse("JSON 字符串包含非法 Unicode 转义".into())
                            })?;
                            out.push(ch);
                        }
                        _ => {
                            return Err(DecimalError::Parse("JSON 字符串包含非法转义序列".into()));
                        }
                    }
                }
                0x00..=0x1F => {
                    return Err(DecimalError::Parse("JSON 字符串不允许未转义控制字符".into()));
                }
                _ => {
                    let start = self.pos;
                    while let Some(next_b) = self.peek() {
                        if matches!(next_b, b'"' | b'\\' | 0x00..=0x1F) {
                            break;
                        }
                        self.advance();
                    }
                    let slice = self
                        .bytes
                        .get(start..self.pos)
                        .ok_or_else(|| DecimalError::Parse("JSON 字符串切片越界".into()))?;
                    let chunk = std::str::from_utf8(slice)
                        .map_err(|_| DecimalError::Parse("JSON 字符串包含非法 UTF-8".into()))?;
                    out.push_str(chunk);
                }
            }
        }
        Err(DecimalError::Parse("JSON 字符串未闭合".into()))
    }

    fn parse_hex4(&mut self) -> DecimalResult<u16> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let b =
                self.peek().ok_or_else(|| DecimalError::Parse("JSON \\u 转义长度不足".into()))?;
            self.advance();
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a') + 10,
                b'A'..=b'F' => u16::from(b - b'A') + 10,
                _ => {
                    return Err(DecimalError::Parse("JSON \\u 转义包含非十六进制字符".into()));
                }
            };
            value = (value << 4) | digit;
        }
        Ok(value)
    }

    pub(super) fn parse_strict_scale(&mut self) -> DecimalResult<u8> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.advance();
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(DecimalError::Parse("scale 必须为非负 JSON 整数".into()));
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(DecimalError::Parse("scale 不允许小数或科学计数法".into()));
        }
        let slice = self
            .bytes
            .get(start..self.pos)
            .ok_or_else(|| DecimalError::Parse("scale 切片越界".into()))?;
        if slice.len() > 1 && slice.first() == Some(&b'0') {
            return Err(DecimalError::Parse("scale 不允许前导零".into()));
        }
        let text = std::str::from_utf8(slice)
            .map_err(|_| DecimalError::Parse("scale 包含非法字符".into()))?;
        let scale = text
            .parse::<u8>()
            .map_err(|_| DecimalError::Parse(format!("scale 超出 u8 范围: {text}")))?;
        if scale > MAX_SCALE {
            return Err(DecimalError::ScaleOutOfRange { scale, max: MAX_SCALE });
        }
        Ok(scale)
    }
}
