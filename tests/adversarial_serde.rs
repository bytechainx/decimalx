#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable)]
//! 对抗性 / 模糊输入反序列化（W1 fuzz 轻量入口）。
//!
//! 完整 `cargo fuzz` 可后续加；本文件用 proptest 覆盖任意 JSON 片段与字节噪声，
//! 保证：反序列化失败或得到合法 `Decimal`，且 checked 运算不 panic。

use decimalx::{Decimal, MAX_SCALE, RoundingStrategy};
use proptest::prelude::*;

proptest! {
    /// 任意 mantissa/scale 经 try_new：要么拒绝，要么后续 checked 安全。
    #[test]
    fn try_new_full_u8_scale_space(m in any::<i128>(), s in any::<u8>()) {
        match Decimal::try_new(m, s) {
            Ok(d) => {
                prop_assert!(d.scale() <= MAX_SCALE);
                let _ = d.checked_add(Decimal::ZERO);
                let _ = d.checked_mul(Decimal::new(1, 0));
                let _ = d.checked_div(Decimal::new(2, 0), RoundingStrategy::Floor);
                let _ = format!("{d}");
            }
            Err(_) => prop_assert!(s > MAX_SCALE),
        }
    }

    /// 任意 JSON 字符串 → Decimal：不得 panic。
    #[test]
    fn serde_from_random_json(s in "\\PC{0,64}") {
        let _ = serde_json::from_str::<Decimal>(&s);
        let wrapped = s.to_string();
        let _ = serde_json::from_str::<Decimal>(&wrapped);
    }

    #[test]
    fn serde_struct_arbitrary_scale(m in any::<i128>(), s in any::<u8>()) {
        let json = format!(r#"{{"mantissa":"{m}","scale":{s}}}"#);
        let result = serde_json::from_str::<Decimal>(&json);
        if s <= MAX_SCALE {
            let decoded = result.unwrap();
            prop_assert_eq!((decoded.mantissa(), decoded.scale()), (m, s));
            prop_assert_eq!(serde_json::to_string(&decoded).unwrap(), json);
        } else {
            prop_assert!(result.is_err());
        }
    }

    #[test]
    fn serde_legacy_integer_arbitrary_scale(
        m in prop_oneof![any::<i128>(), any::<i64>().prop_map(i128::from), any::<u64>().prop_map(i128::from)],
        s in any::<u8>(),
    ) {
        let json = format!(r#"{{"mantissa":{m},"scale":{s}}}"#);
        let result = serde_json::from_str::<Decimal>(&json);
        if s <= MAX_SCALE && (i128::from(i64::MIN)..=i128::from(u64::MAX)).contains(&m) {
            let decoded = result.unwrap();
            prop_assert_eq!((decoded.mantissa(), decoded.scale()), (m, s));
            prop_assert_eq!(
                serde_json::to_string(&decoded).unwrap(),
                format!(r#"{{"mantissa":"{m}","scale":{s}}}"#),
            );
        } else {
            prop_assert!(result.is_err());
        }
    }
}

#[test]
fn serde_rejects_unknown_and_truncated() {
    assert!(serde_json::from_str::<Decimal>("null").is_err());
    assert!(serde_json::from_str::<Decimal>("[]").is_err());
    assert!(serde_json::from_str::<Decimal>(r#""1.25""#).is_err());
    assert!(serde_json::from_str::<Decimal>(r#"{"mantissa":1}"#).is_err());
    assert!(serde_json::from_str::<Decimal>(r#"{"scale":0}"#).is_err());
    assert!(serde_json::from_str::<Decimal>(r#"{"mantissa":1,"scale":0,"extra":true}"#).is_err());
}
