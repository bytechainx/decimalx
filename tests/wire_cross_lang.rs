#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    reason = "集成测试允许断言式 unwrap/expect/panic"
)]
//! 跨语言 wire RFC v1 · C1/C2 样例回放（string mantissa）。

use std::fs;
use std::path::PathBuf;

use decimalx::{Decimal, Money};
use serde::de::value::{Error as ValueError, MapDeserializer};
use serde::de::{DeserializeOwned, IntoDeserializer, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

fn cross_lang_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cross-lang")
}

#[derive(Debug, serde::Deserialize)]
struct Manifest {
    samples: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct SampleEnvelope {
    #[serde(rename = "type")]
    type_name: String,
    payload: Value,
}

fn load_manifest() -> Manifest {
    let path = cross_lang_dir().join("manifest.json");
    let text =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("missing {}: {e}", path.display()));
    serde_json::from_str(&text).expect("manifest parse")
}

fn load_sample(name: &str) -> SampleEnvelope {
    let path = cross_lang_dir().join(name);
    let text =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("missing {}: {e}", path.display()));
    serde_json::from_str(&text).expect("sample parse")
}

fn assert_string_mantissa_roundtrip<T>(payload: &Value)
where
    T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let decoded: T =
        serde_json::from_value(payload.clone()).expect("deserialize cross-lang sample");
    let re = serde_json::to_value(&decoded).expect("re-serialize");
    assert_eq!(payload, &re, "string mantissa roundtrip mismatch");
}

#[test]
fn cross_lang_manifest_samples_exist() {
    let manifest = load_manifest();
    assert_eq!(manifest.samples.len(), 3);
    for name in &manifest.samples {
        assert!(cross_lang_dir().join(name).is_file(), "missing sample {name}");
    }
}

#[test]
fn cross_lang_decimal_and_money_string_mantissa() {
    for name in ["decimal_basic.v1.json", "money_usd.v1.json"] {
        let env = load_sample(name);
        match env.type_name.as_str() {
            "Decimal" => assert_string_mantissa_roundtrip::<Decimal>(&env.payload),
            "Money" => assert_string_mantissa_roundtrip::<Money>(&env.payload),
            other => panic!("unexpected type {other} in {name}"),
        }
    }
}

#[test]
fn cross_lang_legacy_integer_mantissa_still_reads() {
    let legacy = r#"{"mantissa":100,"scale":2}"#;
    let d: Decimal = serde_json::from_str(legacy).unwrap();
    assert_eq!(d.mantissa(), 100);
    assert_eq!(serde_json::to_string(&d).unwrap(), r#"{"mantissa":"100","scale":2}"#);
}

const WIDE_MANTISSAS: [i128; 4] = [1_i128 << 64, -(1_i128 << 63) - 1, i128::MIN, i128::MAX];
const I128_OVERFLOW: &str = "170141183460469231731687303715884105728";
const JSON_NUMBER_KEY: &str = "$serde_json::private::Number";

#[test]
fn cross_lang_string_mantissa_preserves_i128_boundaries() {
    for mantissa in WIDE_MANTISSAS {
        let json = format!(r#"{{"mantissa":"{mantissa}","scale":2}}"#);
        let decimal = serde_json::from_str::<Decimal>(&json).unwrap();
        assert_eq!((decimal.mantissa(), decimal.scale()), (mantissa, 2));
        assert_eq!(serde_json::to_string(&decimal).unwrap(), json);
    }
    let overflow = format!(r#"{{"mantissa":"{I128_OVERFLOW}","scale":2}}"#);
    assert!(serde_json::from_str::<Decimal>(&overflow).is_err());
}

#[test]
fn cross_lang_default_json_rejects_wide_bare_integers() {
    for mantissa in WIDE_MANTISSAS
        .map(|mantissa| mantissa.to_string())
        .iter()
        .map(String::as_str)
        .chain([I128_OVERFLOW])
    {
        let json = format!(r#"{{"mantissa":{mantissa},"scale":2}}"#);
        let error = serde_json::from_str::<Decimal>(&json).unwrap_err();
        assert!(error.to_string().contains("serde_json/arbitrary_precision"), "{error}");
    }
}

enum WireValue<'a> {
    Signed(i128),
    Unsigned(u128),
    NumberMap(&'a [(&'a str, &'a str)]),
    Scale(u8),
}

impl<'de> IntoDeserializer<'de, ValueError> for WireValue<'de> {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

impl<'de> Deserializer<'de> for WireValue<'de> {
    type Error = ValueError;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, ValueError> {
        match self {
            Self::Signed(value) => visitor.visit_i128(value),
            Self::Unsigned(value) => visitor.visit_u128(value),
            Self::NumberMap(entries) => {
                visitor.visit_map(MapDeserializer::new(entries.iter().copied()))
            }
            Self::Scale(scale) => visitor.visit_u8(scale),
        }
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple tuple_struct
        map struct enum identifier ignored_any
    }
}

fn decode_with_mantissa(mantissa: WireValue<'_>) -> Result<Decimal, ValueError> {
    Decimal::deserialize(MapDeserializer::new(
        [("mantissa", mantissa), ("scale", WireValue::Scale(2))].into_iter(),
    ))
}

#[test]
fn cross_lang_integer_visitors_preserve_i128_boundaries() {
    for mantissa in WIDE_MANTISSAS {
        let signed = decode_with_mantissa(WireValue::Signed(mantissa)).unwrap();
        assert_eq!((signed.mantissa(), signed.scale()), (mantissa, 2));
        if let Ok(unsigned) = u128::try_from(mantissa) {
            let decoded = decode_with_mantissa(WireValue::Unsigned(unsigned)).unwrap();
            assert_eq!((decoded.mantissa(), decoded.scale()), (mantissa, 2));
        }
        let raw = mantissa.to_string();
        let mapped =
            decode_with_mantissa(WireValue::NumberMap(&[(JSON_NUMBER_KEY, &raw)])).unwrap();
        assert_eq!((mapped.mantissa(), mapped.scale()), (mantissa, 2));
    }
}

#[test]
fn cross_lang_integer_visitors_reject_overflow_and_invalid_number_maps() {
    for mantissa in [i128::MAX.unsigned_abs() + 1, u128::MAX] {
        let error = decode_with_mantissa(WireValue::Unsigned(mantissa)).unwrap_err();
        assert!(error.to_string().contains("超出 i128 范围"), "{error}");
    }

    let u128_max = u128::MAX.to_string();
    for raw in [I128_OVERFLOW, &u128_max, "", "1.0", "1e0", "x"] {
        assert!(decode_with_mantissa(WireValue::NumberMap(&[(JSON_NUMBER_KEY, raw)])).is_err());
    }
    for entries in [&[][..], &[("unexpected", "1")], &[(JSON_NUMBER_KEY, "1"), ("extra", "2")]] {
        assert!(decode_with_mantissa(WireValue::NumberMap(entries)).is_err());
    }
}
