//! Opt-in 十进制字符串 `serde` 适配实现。
//!
//! 默认 [`Decimal`] 仍保持 `WIRE_SCHEMA_VERSION = 1` 的 `{mantissa, scale}` wire 形状；
//! 本模块仅在消费方显式通过 `#[serde(with = "...")]` 选择字符串编码时启用。

use crate::Decimal;
use ::serde::Serializer;
use ::serde::de::{self, Deserializer, Visitor};
use std::fmt;
use std::str::FromStr;

/// 序列化为规范化去尾零十进制字符串（经 [`std::fmt::Display`]）。
///
/// # Errors
///
/// 当底层 `serializer` 返回序列化错误时透传该错误。
pub fn serialize<S: Serializer>(value: &Decimal, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.to_string())
}

/// 从十进制字符串反序列化（仅接受字符串，显式拒绝 JSON 数字，经 [`Decimal::from_str`] 校验）。
///
/// # Errors
///
/// 当输入不是合法十进制字符串或底层 `deserializer` 失败时返回反序列化错误。
pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Decimal, D::Error> {
    struct DecimalStrVisitor;

    impl Visitor<'_> for DecimalStrVisitor {
        type Value = Decimal;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter
                .write_str("a decimal string (JSON numbers are rejected to preserve precision)")
        }

        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Decimal::from_str(v).map_err(de::Error::custom)
        }
    }

    deserializer.deserialize_str(DecimalStrVisitor)
}

/// `Option<Decimal>` 序列化：`Some(d)` 输出规范化十进制字符串，`None` 输出 `null`。
#[expect(clippy::ref_option, reason = "serde(with) 适配签名固定要求传入 &Option<Decimal>")]
pub(crate) fn serialize_option<S: Serializer>(
    value: &Option<Decimal>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match value {
        Some(decimal) => serializer.serialize_some(&decimal.to_string()),
        None => serializer.serialize_none(),
    }
}

/// `Option<Decimal>` 反序列化：`null` 映射为 `None`，字符串经 [`Decimal::from_str`] 校验返回 `Some`。
pub(crate) fn deserialize_option<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Decimal>, D::Error> {
    struct OptionDecimalStrVisitor;

    impl<'de> Visitor<'de> for OptionDecimalStrVisitor {
        type Value = Option<Decimal>;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("a decimal string or null")
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_some<D: Deserializer<'de>>(
            self,
            deserializer: D,
        ) -> Result<Self::Value, D::Error> {
            deserialize(deserializer).map(Some)
        }
    }

    deserializer.deserialize_option(OptionDecimalStrVisitor)
}

/// 按当前 `scale` 序列化为保留尾随小数零的十进制字符串（[`Decimal::to_fixed_string`]）。
pub(crate) fn serialize_fixed<S: Serializer>(
    value: &Decimal,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&value.to_fixed_string())
}

/// 从十进制字符串反序列化（仅接受字符串，保留解析所得 `scale`）。
pub(crate) fn deserialize_fixed<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Decimal, D::Error> {
    deserialize(deserializer)
}
