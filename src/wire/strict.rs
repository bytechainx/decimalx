//! 严格 v1 `Decimal` wire 校验、JSON 解析与格式化入口。

use super::StrictString;
use super::cursor::JsonCursor;
use crate::{Decimal, DecimalError, DecimalResult, MAX_SCALE};
use ::serde::de::{self, Deserializer, MapAccess, Visitor};
use ::serde::{Deserialize, Serialize};
use std::fmt;

/// 严格 v1 `Decimal` wire 结构体（`mantissa` 仅接受规范十进制整数字符串）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DecimalWireV1Strict {
    /// 规范十进制整数字符串（禁止前导零、`"-0"`、`"+1"`、空白、科学计数法）。
    pub mantissa: String,
    /// 小数位数（必须满足 `<= MAX_SCALE`）。
    pub scale: u8,
}

impl DecimalWireV1Strict {
    /// 从已校验 [`Decimal`] 构造严格 wire 表达。
    #[must_use]
    pub fn from_decimal(value: Decimal) -> Self {
        Self { mantissa: value.mantissa().to_string(), scale: value.scale() }
    }

    /// 校验并还原为 [`Decimal`]。
    ///
    /// # Errors
    ///
    /// 当 `mantissa` 不是规范整数字符串或 `scale > MAX_SCALE` 时返回对应的 [`DecimalError`]。
    pub fn to_decimal(&self) -> DecimalResult<Decimal> {
        let mantissa = validate_canonical_i128_str(&self.mantissa)?;
        Decimal::try_new(mantissa, self.scale)
    }
}

impl From<Decimal> for DecimalWireV1Strict {
    fn from(value: Decimal) -> Self {
        Self::from_decimal(value)
    }
}

impl TryFrom<DecimalWireV1Strict> for Decimal {
    type Error = DecimalError;

    fn try_from(value: DecimalWireV1Strict) -> Result<Self, Self::Error> {
        value.to_decimal()
    }
}

impl TryFrom<&DecimalWireV1Strict> for Decimal {
    type Error = DecimalError;

    fn try_from(value: &DecimalWireV1Strict) -> Result<Self, Self::Error> {
        value.to_decimal()
    }
}

/// 校验规范十进制 `i128` 整数字符串。
///
/// 合法形态为 `"0"` 或 `"-?[1-9][0-9]*"`，严格拒绝：
/// - 空串、任何空白字符；
/// - 前导零（`"01"`、`"00"`、`"-01"`）、`"-0"`、前导 `"+"`（`"+1"`）；
/// - 小数点、科学计数法（`"1e3"`）或任何非 ASCII 数字字符；
/// - 超出 `i128` 表示范围的整数（返回 [`DecimalError::MantissaOverflow`]）。
///
/// # Errors
///
/// 当输入不满足规范十进制整数语法或超出 `i128` 范围时返回对应的 [`DecimalError`]。
pub fn validate_canonical_i128_str(s: &str) -> DecimalResult<i128> {
    validate_canonical_int_syntax(s)?;
    s.parse::<i128>().map_err(|_| DecimalError::MantissaOverflow)
}

/// 校验规范十进制 `i64` 整数字符串（与 [`validate_canonical_i128_str`] 遵循同一语法规范）。
///
/// # Errors
///
/// 当输入不满足规范十进制整数语法或超出 `i64` 范围时返回对应的 [`DecimalError`]。
pub fn validate_canonical_i64_str(s: &str) -> DecimalResult<i64> {
    validate_canonical_int_syntax(s)?;
    s.parse::<i64>().map_err(|_| DecimalError::MantissaOverflow)
}

/// 严格解析单条 v1 `Decimal` JSON 对象（`{"mantissa":"...","scale":...}`）。
///
/// 相比默认兼容反序列化，本入口额外强制：
/// - `mantissa` 必须为 JSON 字符串，且满足 [`validate_canonical_i128_str`]；
/// - `scale` 必须为规范非负 JSON 整数，且满足 `<= MAX_SCALE`；
/// - 拒绝任意未知字段、重复字段、缺失字段、尾随逗号或非 JSON 对象输入。
///
/// # Errors
///
/// 当输入违反严格 JSON 对象语法、字段缺失/重复/未知或数值校验失败时返回对应的 [`DecimalError`]。
pub fn parse_strict_decimal_json(raw: &str) -> DecimalResult<Decimal> {
    let mut parser = JsonCursor::new(raw);
    parser.skip_ws();
    parser.expect_byte(b'{', "期望 JSON 对象 '{'")?;
    parser.skip_ws();

    if parser.peek() == Some(b'}') {
        return Err(DecimalError::Parse("缺少必需字段 mantissa 和 scale".into()));
    }

    let mut mantissa: Option<i128> = None;
    let mut scale: Option<u8> = None;

    loop {
        parser.skip_ws();
        let key = parser.parse_json_string("字段名必须为 JSON 字符串")?;
        parser.skip_ws();
        parser.expect_byte(b':', "字段名后缺少 ':'")?;
        parser.skip_ws();

        match key.as_str() {
            "mantissa" => {
                if mantissa.is_some() {
                    return Err(DecimalError::Parse("重复字段: mantissa".into()));
                }
                let val = parser.parse_json_string("mantissa 必须为 JSON 字符串")?;
                mantissa = Some(validate_canonical_i128_str(&val)?);
            }
            "scale" => {
                if scale.is_some() {
                    return Err(DecimalError::Parse("重复字段: scale".into()));
                }
                scale = Some(parser.parse_strict_scale()?);
            }
            other => {
                return Err(DecimalError::Parse(format!("未知字段: {other}")));
            }
        }

        parser.skip_ws();
        match parser.peek() {
            Some(b',') => {
                parser.advance();
            }
            Some(b'}') => {
                parser.advance();
                break;
            }
            _ => {
                return Err(DecimalError::Parse("JSON 对象缺少 ',' 或 '}'".into()));
            }
        }
    }

    parser.skip_ws();
    if !parser.is_eof() {
        return Err(DecimalError::Parse("JSON 对象后存在多余字符".into()));
    }

    let mantissa = mantissa.ok_or_else(|| DecimalError::Parse("缺少必需字段: mantissa".into()))?;
    let scale = scale.ok_or_else(|| DecimalError::Parse("缺少必需字段: scale".into()))?;
    Decimal::try_new(mantissa, scale)
}

/// 将 [`Decimal`] 格式化为严格规范 v1 紧凑 JSON 字符串（`{"mantissa":"...","scale":...}`）。
#[must_use]
pub fn format_strict_decimal_json(d: Decimal) -> String {
    format!(r#"{{"mantissa":"{}","scale":{}}}"#, d.mantissa(), d.scale())
}

impl<'de> Deserialize<'de> for DecimalWireV1Strict {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StrictDecimalVisitor;

        impl<'de> Visitor<'de> for StrictDecimalVisitor {
            type Value = DecimalWireV1Strict;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(
                    "a strict v1 Decimal JSON object with canonical string mantissa and u8 scale <= 18",
                )
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut mantissa: Option<String> = None;
                let mut scale: Option<u8> = None;

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "mantissa" => {
                            if mantissa.is_some() {
                                return Err(de::Error::duplicate_field("mantissa"));
                            }
                            let raw = map.next_value::<StrictString>()?.0;
                            validate_canonical_i128_str(&raw).map_err(de::Error::custom)?;
                            mantissa = Some(raw);
                        }
                        "scale" => {
                            if scale.is_some() {
                                return Err(de::Error::duplicate_field("scale"));
                            }
                            let value = map.next_value::<u8>()?;
                            if value > MAX_SCALE {
                                return Err(de::Error::custom(DecimalError::ScaleOutOfRange {
                                    scale: value,
                                    max: MAX_SCALE,
                                }));
                            }
                            scale = Some(value);
                        }
                        other => {
                            return Err(de::Error::unknown_field(other, &["mantissa", "scale"]));
                        }
                    }
                }

                let mantissa = mantissa.ok_or_else(|| de::Error::missing_field("mantissa"))?;
                let scale = scale.ok_or_else(|| de::Error::missing_field("scale"))?;
                let wire = DecimalWireV1Strict { mantissa, scale };
                wire.to_decimal().map_err(de::Error::custom)?;
                Ok(wire)
            }
        }

        deserializer.deserialize_struct(
            "DecimalWireV1Strict",
            &["mantissa", "scale"],
            StrictDecimalVisitor,
        )
    }
}

fn validate_canonical_int_syntax(s: &str) -> DecimalResult<()> {
    let bytes = s.as_bytes();
    if bytes.is_empty() {
        return Err(DecimalError::Parse("规范整数字符串不能为空".into()));
    }
    if bytes == b"0" {
        return Ok(());
    }
    let digits = if let Some(rest) = bytes.strip_prefix(b"-") {
        if rest.is_empty() {
            return Err(DecimalError::Parse(format!("非法规范整数字符串: {s:?}")));
        }
        rest
    } else {
        bytes
    };

    let Some((&first, tail)) = digits.split_first() else {
        return Err(DecimalError::Parse(format!("非法规范整数字符串: {s:?}")));
    };

    if !(b'1'..=b'9').contains(&first) || !tail.iter().all(u8::is_ascii_digit) {
        return Err(DecimalError::Parse(format!(
            "非规范十进制整数字符串（禁止前导零/-0/+号/空白/科学计数法）: {s:?}"
        )));
    }
    Ok(())
}
