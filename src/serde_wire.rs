//! [`Decimal`] 的校验型 `serde` 实现（跨语言 JSON 交换剖面 `WIRE_SCHEMA_VERSION = 1`）。
//!
//! 从 `lib.rs` 下沉以保持根模块生产段精简（`MR-STRUCT-007`）；
//! 仅实现 [`Serialize`] 与 [`Deserialize`]，不改变 wire 格式或 crate 公开 API。

use crate::Decimal;
use ::serde::de::{self, Deserializer, IgnoredAny, MapAccess, Unexpected, Visitor};
use ::serde::{Deserialize, Serialize, Serializer};
use std::fmt;

/// JSON 交换写入：`mantissa` 十进制整数字符串（RFC cross-language wire v1）。
fn serialize_mantissa<S: Serializer>(mantissa: &i128, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&mantissa.to_string())
}

/// 读取：接受 string 或历史 JSON integer（只读兼容）。
fn deserialize_mantissa<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i128, D::Error> {
    struct MantissaVisitor;
    impl<'de> Visitor<'de> for MantissaVisitor {
        type Value = i128;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("decimal mantissa as decimal integer string or JSON integer")
        }

        fn visit_str<E: de::Error>(self, v: &str) -> Result<i128, E> {
            if v.is_empty() {
                return Err(de::Error::invalid_value(Unexpected::Str(v), &self));
            }
            v.parse::<i128>().map_err(de::Error::custom)
        }

        fn visit_i64<E: de::Error>(self, v: i64) -> Result<i128, E> {
            Ok(i128::from(v))
        }

        fn visit_u64<E: de::Error>(self, v: u64) -> Result<i128, E> {
            Ok(i128::from(v))
        }

        fn visit_i128<E: de::Error>(self, v: i128) -> Result<i128, E> {
            Ok(v)
        }

        fn visit_u128<E: de::Error>(self, v: u128) -> Result<i128, E> {
            i128::try_from(v).map_err(|_| de::Error::custom("mantissa 超出 i128 范围"))
        }

        fn visit_f64<E: de::Error>(self, _v: f64) -> Result<i128, E> {
            Err(de::Error::custom(
                "mantissa 需要精确的整数；请使用十进制整数字符串（或启用 serde_json/arbitrary_precision）",
            ))
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<i128, A::Error> {
            // serde_json 启用 arbitrary_precision 后，以单项 map 传递数字原文。
            const NUMBER_KEY: &str = "$serde_json::private::Number";
            match map.next_key::<String>()? {
                Some(key) if key == NUMBER_KEY => {}
                Some(key) => return Err(de::Error::unknown_field(&key, &[NUMBER_KEY])),
                None => return Err(de::Error::missing_field(NUMBER_KEY)),
            }
            let raw: String = map.next_value()?;
            if map.next_key::<IgnoredAny>()?.is_some() {
                return Err(de::Error::custom("mantissa 数字映射只允许一个字段"));
            }
            self.visit_str(&raw)
        }
    }
    deserializer.deserialize_any(MantissaVisitor)
}

struct MantissaStr(i128);

impl Serialize for MantissaStr {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_mantissa(&self.0, serializer)
    }
}

impl Serialize for Decimal {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use ::serde::ser::SerializeStruct;
        let mut st = serializer.serialize_struct("Decimal", 2)?;
        st.serialize_field("mantissa", &MantissaStr(self.mantissa))?;
        st.serialize_field("scale", &self.scale)?;
        st.end()
    }
}

impl<'de> Deserialize<'de> for Decimal {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct DecimalWire {
            #[serde(deserialize_with = "deserialize_mantissa")]
            mantissa: i128,
            scale: u8,
        }
        let w = DecimalWire::deserialize(deserializer)?;
        Decimal::try_new(w.mantissa, w.scale).map_err(de::Error::custom)
    }
}
