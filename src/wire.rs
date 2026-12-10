//! Wire v1 严格解析与 Wire v2 结构体定义。
//!
//! - 默认 [`Decimal`](crate::Decimal) / [`Money`](crate::Money) 仍保持 `WIRE_SCHEMA_VERSION = 1` 兼容读路径；
//! - [`strict`] 子模块提供严格 v1 `Decimal` 校验与 JSON 解析/格式化（拒绝前导零、`"-0"`、`"+1"`、空白、科学计数法、JSON 整数 `mantissa`、多余键、重复键与 `scale > MAX_SCALE`）；
//! - [`MoneyWireV2`] / [`TickWireV2`] 实现 [`WIRE_SCHEMA_VERSION_V2`] 严格契约。

use ::serde::Deserialize;
use ::serde::de::{self, Deserializer, Visitor};
use std::fmt;

mod cursor;
pub mod strict;
mod v2;

/// Wire schema v2 版本号（`MoneyWireV2` 字符串币种 + `TickWireV2` 字符串时间戳）。
pub const WIRE_SCHEMA_VERSION_V2: u32 = 2;

pub use v2::{MoneyWireV2, TickWireV2};

/// 仅接受 JSON 字符串的反序列化包装（显式拒绝数字/数组/布尔/null）。
struct StrictString(String);

impl<'de> Deserialize<'de> for StrictString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct StrOnlyVisitor;

        impl Visitor<'_> for StrOnlyVisitor {
            type Value = StrictString;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON string")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(StrictString(v.to_owned()))
            }

            fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(StrictString(v))
            }
        }

        deserializer.deserialize_str(StrOnlyVisitor)
    }
}
