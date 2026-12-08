#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    reason = "集成测试允许断言式 unwrap/expect/panic"
)]
//! `DEC-GAP-1`（`to_fixed_string` + `serde_str` / `serde_str_option` / `serde_str_fixed`）与
//! `DEC-GAP-2`（纯文本科学计数法 `from_scientific_str` 与显式舍入 `from_str_rounded`）验收测试矩阵。

use bigdecimal::{BigDecimal, RoundingMode};
use decimalx::{
    Decimal, DecimalError, DecimalErrorKind, MAX_PARSE_INPUT_BYTES, MAX_SCALE, RoundingStrategy,
    WIRE_SCHEMA_VERSION,
};
use proptest::prelude::*;
use serde::{Deserialize, Serialize};
use std::str::FromStr;

// ---------------------------------------------------------------------------
// DEC-GAP-1: to_fixed_string + opt-in string serde modules
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct StrWireRecord {
    #[serde(with = "decimalx::serde::str")]
    price: Decimal,
    #[serde(with = "decimalx::serde::str_fixed")]
    fixed_price: Decimal,
    #[serde(default, with = "decimalx::serde::str_option")]
    opt_price: Option<Decimal>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct DirectModRecord {
    #[serde(with = "decimalx::serde_str")]
    price: Decimal,
    #[serde(with = "decimalx::serde_str_fixed")]
    fixed_price: Decimal,
    #[serde(with = "decimalx::serde_str_option")]
    opt_price: Option<Decimal>,
}

#[test]
fn to_fixed_string_preserves_scale_trailing_zeros() {
    assert_eq!(Decimal::new(595_010, 2).to_fixed_string(), "5950.10");
    assert_eq!(Decimal::new(595_010, 2).to_string(), "5950.1");
    assert_eq!(Decimal::new(0, 2).to_fixed_string(), "0.00");
    assert_eq!(Decimal::ZERO.to_fixed_string(), "0");
    assert_eq!(Decimal::new(100, 0).to_fixed_string(), "100");
    assert_eq!(Decimal::new(-5, 2).to_fixed_string(), "-0.05");
    assert_eq!(Decimal::new(-595_010, 2).to_fixed_string(), "-5950.10");
    assert_eq!(
        Decimal::new(i128::MIN, 0).to_fixed_string(),
        "-170141183460469231731687303715884105728"
    );
    assert_eq!(
        Decimal::new(i128::MIN, 18).to_fixed_string(),
        "-170141183460469231731.687303715884105728"
    );
    assert_eq!(
        Decimal::new(i128::MAX, 18).to_fixed_string(),
        "170141183460469231731.687303715884105727"
    );
}

#[test]
fn serde_str_and_fixed_and_option_roundtrip() {
    assert_eq!(WIRE_SCHEMA_VERSION, 1);

    let d = Decimal::new(595_010, 2);
    let rec = StrWireRecord { price: d, fixed_price: d, opt_price: Some(Decimal::ZERO) };
    let json = serde_json::to_string(&rec).unwrap();
    assert_eq!(json, r#"{"price":"5950.1","fixed_price":"5950.10","opt_price":"0"}"#);

    let back: StrWireRecord = serde_json::from_str(&json).unwrap();
    assert_eq!(back, rec);
    assert_eq!(back.price, d);
    assert_eq!(back.fixed_price.mantissa(), 595_010);
    assert_eq!(back.fixed_price.scale(), 2);
    assert_eq!(back.opt_price, Some(Decimal::ZERO));

    // None ↔ null
    let rec_none = StrWireRecord { price: d, fixed_price: Decimal::new(0, 4), opt_price: None };
    let json_none = serde_json::to_string(&rec_none).unwrap();
    assert_eq!(json_none, r#"{"price":"5950.1","fixed_price":"0.0000","opt_price":null}"#);
    let back_none: StrWireRecord = serde_json::from_str(&json_none).unwrap();
    assert_eq!(back_none, rec_none);

    // Missing optional field with #[serde(default)]
    let back_missing: StrWireRecord =
        serde_json::from_str(r#"{"price":"1.5","fixed_price":"1.50"}"#).unwrap();
    assert_eq!(back_missing.opt_price, None);

    // Direct top-level module path aliases (decimalx::serde_str*)
    let direct = DirectModRecord { price: d, fixed_price: d, opt_price: Some(d) };
    let direct_json = serde_json::to_string(&direct).unwrap();
    assert_eq!(direct_json, r#"{"price":"5950.1","fixed_price":"5950.10","opt_price":"5950.1"}"#);
    let direct_back: DirectModRecord = serde_json::from_str(&direct_json).unwrap();
    assert_eq!(direct_back, direct);

    // Value deserialization path (owned String)
    let value = serde_json::to_value(&direct).unwrap();
    let from_val: DirectModRecord = serde_json::from_value(value).unwrap();
    assert_eq!(from_val, direct);

    // Default Decimal wire v1 remains completely unchanged
    let default_wire = serde_json::to_string(&d).unwrap();
    assert_eq!(default_wire, r#"{"mantissa":"595010","scale":2}"#);
}

#[test]
fn serde_str_rejects_numbers_non_finite_and_oversized_scale() {
    #[derive(Debug, Deserialize)]
    struct OnlyStr {
        #[serde(with = "decimalx::serde::str")]
        _v: Decimal,
    }
    #[derive(Debug, Deserialize)]
    struct OnlyFixed {
        #[serde(with = "decimalx::serde::str_fixed")]
        _v: Decimal,
    }
    #[derive(Debug, Deserialize)]
    struct OnlyOpt {
        #[serde(with = "decimalx::serde::str_option")]
        _v: Option<Decimal>,
    }

    let invalid_values = [
        "123.45",
        "123",
        "-123",
        "true",
        "[]",
        r#"{"mantissa":"1","scale":0}"#,
        r#""NaN""#,
        r#""Inf""#,
        r#""-Infinity""#,
        r#""1.0000000000000000001""#,
        r#""1e5""#,
        r#""""#,
        r#""   ""#,
    ];

    for raw in invalid_values {
        let payload = format!(r#"{{"_v":{raw}}}"#);
        assert!(
            serde_json::from_str::<OnlyStr>(&payload).is_err(),
            "serde_str must reject {payload}"
        );
        assert!(
            serde_json::from_str::<OnlyFixed>(&payload).is_err(),
            "serde_str_fixed must reject {payload}"
        );
        assert!(
            serde_json::from_str::<OnlyOpt>(&payload).is_err(),
            "serde_str_option must reject {payload}"
        );
    }

    // null is rejected by non-optional adapters, accepted by str_option
    assert!(serde_json::from_str::<OnlyStr>(r#"{"_v":null}"#).is_err());
    assert!(serde_json::from_str::<OnlyFixed>(r#"{"_v":null}"#).is_err());
    assert!(serde_json::from_str::<OnlyOpt>(r#"{"_v":null}"#).is_ok());
}

// ---------------------------------------------------------------------------
// DEC-GAP-2: from_scientific_str & from_str_rounded
// ---------------------------------------------------------------------------

#[test]
fn from_str_keeps_rejecting_scientific_notation() {
    assert!(Decimal::from_str("1e5").is_err());
    assert!(Decimal::from_str("1.5e-6").is_err());
    assert!(Decimal::from_str("1.0000000000000000001").is_err());
}

#[test]
fn from_scientific_str_valid_cases() {
    let cases = [
        ("1.5e-6", Decimal::new(15, 7)),
        ("1.5E+6", Decimal::new(1_500_000, 0)),
        ("-3.8e9", Decimal::new(-3_800_000_000, 0)),
        ("+0.00e-99", Decimal::ZERO),
        ("-0.000e+500", Decimal::ZERO),
        ("1e0", Decimal::ONE),
        ("1E-0", Decimal::ONE),
        (".5e-2", Decimal::new(5, 3)),
        ("5.e2", Decimal::new(500, 0)),
        ("  +1.23000000000000000000e0  ", Decimal::new(123, 2)),
        ("1e-18", Decimal::new(1, 18)),
        ("10e-19", Decimal::new(1, 18)),
        ("100000000000000000000000000000000000000e-38", Decimal::ONE),
        ("-170141183460469231731687303715884105728e0", Decimal::MIN),
        ("170141183460469231731687303715884105727e0", Decimal::MAX),
        ("-1701411834604692317316873037158841057280e-1", Decimal::MIN),
    ];

    for (input, expected) in cases {
        let got = Decimal::from_scientific_str(input)
            .unwrap_or_else(|e| panic!("from_scientific_str({input:?}) failed: {e}"));
        assert_eq!(got, expected, "input={input:?}");
    }
}

#[test]
fn from_scientific_str_errors_and_dos_guards() {
    assert_eq!(
        Decimal::from_scientific_str("1e-19"),
        Err(DecimalError::ScaleOutOfRange { scale: 19, max: MAX_SCALE })
    );
    assert_eq!(Decimal::from_scientific_str("1e40"), Err(DecimalError::MantissaOverflow));
    assert_eq!(
        Decimal::from_scientific_str("170141183460469231731687303715884105728"),
        Err(DecimalError::MantissaOverflow)
    );
    assert_eq!(Decimal::from_scientific_str("1e-256").unwrap_err().kind(), DecimalErrorKind::Parse);

    // DoS guards: huge exponent & oversized input length
    for huge_exp in ["1e999999999", "1e-999999999", "1e99999999999", "1e-99999999999"] {
        assert_eq!(
            Decimal::from_scientific_str(huge_exp).unwrap_err().kind(),
            DecimalErrorKind::Parse,
            "must reject huge exponent {huge_exp}"
        );
        assert_eq!(
            Decimal::from_str_rounded(huge_exp, 18, RoundingStrategy::HalfEven).unwrap_err().kind(),
            DecimalErrorKind::Parse,
            "from_str_rounded must reject huge exponent {huge_exp}"
        );
    }

    let too_long_digits = format!("0.{}", "1".repeat(MAX_PARSE_INPUT_BYTES));
    assert!(too_long_digits.len() > MAX_PARSE_INPUT_BYTES);
    assert_eq!(
        Decimal::from_scientific_str(&too_long_digits).unwrap_err().kind(),
        DecimalErrorKind::Parse
    );
    assert_eq!(
        Decimal::from_str_rounded(&too_long_digits, 18, RoundingStrategy::HalfEven)
            .unwrap_err()
            .kind(),
        DecimalErrorKind::Parse
    );

    let too_long_spaces = format!("{}1", " ".repeat(MAX_PARSE_INPUT_BYTES));
    assert_eq!(
        Decimal::from_scientific_str(&too_long_spaces).unwrap_err().kind(),
        DecimalErrorKind::Parse
    );

    // Malformed syntax
    for bad in [
        "",
        "   ",
        "NaN",
        "+nan",
        "-NaN",
        "Inf",
        "+inf",
        "-Infinity",
        "+",
        "-",
        ".",
        "+.",
        "-.",
        ".e1",
        "e5",
        "1e",
        "1e+",
        "1e-",
        "1e1.5",
        "1e1e1",
        "1.2.3",
        "1_000",
        "1 e5",
        "1e 5",
    ] {
        assert_eq!(
            Decimal::from_scientific_str(bad).unwrap_err().kind(),
            DecimalErrorKind::Parse,
            "from_scientific_str must reject {bad:?}"
        );
        assert_eq!(
            Decimal::from_str_rounded(bad, 2, RoundingStrategy::HalfEven).unwrap_err().kind(),
            DecimalErrorKind::Parse,
            "from_str_rounded must reject {bad:?}"
        );
    }
}

#[test]
fn from_str_rounded_target_scale_validation_and_lossless_passthrough() {
    assert_eq!(
        Decimal::from_str_rounded("1.23", MAX_SCALE + 1, RoundingStrategy::HalfEven),
        Err(DecimalError::ScaleOutOfRange { scale: MAX_SCALE + 1, max: MAX_SCALE })
    );

    // Lossless passthrough: does not pad zeros when effective scale <= target_max_scale
    let d = Decimal::from_str_rounded("1.23", 6, RoundingStrategy::HalfEven).unwrap();
    assert_eq!(d.mantissa(), 123);
    assert_eq!(d.scale(), 2);

    let int_sci = Decimal::from_str_rounded("3.8e9", 2, RoundingStrategy::HalfEven).unwrap();
    assert_eq!(int_sci.mantissa(), 3_800_000_000);
    assert_eq!(int_sci.scale(), 0);

    // 10^-19 boundary at scale 18
    assert_eq!(
        Decimal::from_str_rounded("1e-19", 18, RoundingStrategy::Ceiling).unwrap(),
        Decimal::new(1, 18)
    );
    assert_eq!(
        Decimal::from_str_rounded("1e-19", 18, RoundingStrategy::Floor).unwrap(),
        Decimal::ZERO
    );
    assert_eq!(
        Decimal::from_str_rounded("-1e-19", 18, RoundingStrategy::Floor).unwrap(),
        Decimal::new(-1, 18)
    );
    assert_eq!(
        Decimal::from_str_rounded("-1e-19", 18, RoundingStrategy::Ceiling).unwrap(),
        Decimal::ZERO
    );

    // Max allowed length (1024 bytes): "0." + 1021 zeros + "1"
    let max_len_tiny = format!("0.{}1", "0".repeat(MAX_PARSE_INPUT_BYTES - 3));
    assert_eq!(max_len_tiny.len(), MAX_PARSE_INPUT_BYTES);
    assert_eq!(
        Decimal::from_str_rounded(&max_len_tiny, 18, RoundingStrategy::Ceiling).unwrap(),
        Decimal::new(1, 18)
    );
    assert_eq!(
        Decimal::from_str_rounded(&max_len_tiny, 18, RoundingStrategy::Floor).unwrap(),
        Decimal::ZERO
    );
}

#[test]
fn from_str_rounded_five_strategies_exact_matrix() {
    // (input, target_scale, Floor, Ceiling, HalfUp, HalfDown, HalfEven)
    let matrix = [
        // Exact midpoint, even kept digit (0 / 2)
        ("0.5", 0, "0", "1", "1", "0", "0"),
        ("-0.5", 0, "-1", "0", "-1", "0", "0"),
        ("2.5", 0, "2", "3", "3", "2", "2"),
        ("-2.5", 0, "-3", "-2", "-3", "-2", "-2"),
        // Exact midpoint, odd kept digit (1 / 3)
        ("1.5", 0, "1", "2", "2", "1", "2"),
        ("-1.5", 0, "-2", "-1", "-2", "-1", "-2"),
        // Strictly above midpoint by arbitrary distant tail digit
        (
            "0.0000000000000000005000000000001",
            18,
            "0",
            "0.000000000000000001",
            "0.000000000000000001",
            "0.000000000000000001",
            "0.000000000000000001",
        ),
        (
            "-0.0000000000000000005000000000001",
            18,
            "-0.000000000000000001",
            "0",
            "-0.000000000000000001",
            "-0.000000000000000001",
            "-0.000000000000000001",
        ),
        (
            "0.000000000000500000000001",
            12,
            "0",
            "0.000000000001",
            "0.000000000001",
            "0.000000000001",
            "0.000000000001",
        ),
        (
            "2.000000000000500000000001",
            12,
            "2",
            "2.000000000001",
            "2.000000000001",
            "2.000000000001",
            "2.000000000001",
        ),
        // Exact midpoint at scale 18 (even kept digit = 0)
        (
            "0.0000000000000000005",
            18,
            "0",
            "0.000000000000000001",
            "0.000000000000000001",
            "0",
            "0",
        ),
        // Slightly below midpoint
        ("0.0000000000004999999999999", 12, "0", "0.000000000001", "0", "0", "0"),
        ("-0.0000000000004999999999999", 12, "-0.000000000001", "0", "0", "0", "0"),
        // Scientific notation requiring rounding
        ("1.255e0", 2, "1.25", "1.26", "1.26", "1.25", "1.26"),
        ("1.245e0", 2, "1.24", "1.25", "1.25", "1.24", "1.24"),
        ("-1.245e0", 2, "-1.25", "-1.24", "-1.25", "-1.24", "-1.24"),
    ];

    for (input, scale, exp_floor, exp_ceil, exp_hu, exp_hd, exp_he) in matrix {
        let checks = [
            (RoundingStrategy::Floor, exp_floor),
            (RoundingStrategy::Ceiling, exp_ceil),
            (RoundingStrategy::HalfUp, exp_hu),
            (RoundingStrategy::HalfDown, exp_hd),
            (RoundingStrategy::HalfEven, exp_he),
        ];
        for (strategy, expected_str) in checks {
            let got = Decimal::from_str_rounded(input, scale, strategy).unwrap();
            let expected = Decimal::from_str(expected_str).unwrap();
            assert_eq!(
                got, expected,
                "input={input} scale={scale} strategy={strategy:?} got={got} expected={expected}"
            );
        }
    }
}

#[test]
fn from_str_rounded_i128_boundary_overflows() {
    // i128::MAX = 170141183460469231731687303715884105727 (odd)
    let max_half = "170141183460469231731687303715884105727.5";
    assert_eq!(Decimal::from_str_rounded(max_half, 0, RoundingStrategy::Floor), Ok(Decimal::MAX));
    assert_eq!(
        Decimal::from_str_rounded(max_half, 0, RoundingStrategy::HalfDown),
        Ok(Decimal::MAX)
    );
    assert_eq!(
        Decimal::from_str_rounded(max_half, 0, RoundingStrategy::Ceiling),
        Err(DecimalError::RoundingOverflow)
    );
    assert_eq!(
        Decimal::from_str_rounded(max_half, 0, RoundingStrategy::HalfUp),
        Err(DecimalError::RoundingOverflow)
    );
    assert_eq!(
        Decimal::from_str_rounded(max_half, 0, RoundingStrategy::HalfEven),
        Err(DecimalError::RoundingOverflow)
    );

    // i128::MIN = -170141183460469231731687303715884105728 (even)
    let min_half = "-170141183460469231731687303715884105728.5";
    assert_eq!(Decimal::from_str_rounded(min_half, 0, RoundingStrategy::Ceiling), Ok(Decimal::MIN));
    assert_eq!(
        Decimal::from_str_rounded(min_half, 0, RoundingStrategy::HalfDown),
        Ok(Decimal::MIN)
    );
    assert_eq!(
        Decimal::from_str_rounded(min_half, 0, RoundingStrategy::HalfEven),
        Ok(Decimal::MIN)
    );
    assert_eq!(
        Decimal::from_str_rounded(min_half, 0, RoundingStrategy::Floor),
        Err(DecimalError::RoundingOverflow)
    );
    assert_eq!(
        Decimal::from_str_rounded(min_half, 0, RoundingStrategy::HalfUp),
        Err(DecimalError::RoundingOverflow)
    );

    // Slightly past i128::MIN midpoint triggers HalfEven RoundingOverflow
    let min_past_half = "-170141183460469231731687303715884105728.500000000000000000001";
    assert_eq!(
        Decimal::from_str_rounded(min_past_half, 0, RoundingStrategy::HalfEven),
        Err(DecimalError::RoundingOverflow)
    );

    // Truncated value itself exceeds i128::MAX -> MantissaOverflow
    let beyond_max = "170141183460469231731687303715884105728.1";
    assert_eq!(
        Decimal::from_str_rounded(beyond_max, 0, RoundingStrategy::Floor),
        Err(DecimalError::MantissaOverflow)
    );
}

// ---------------------------------------------------------------------------
// Proptest: 1000+ cases BigDecimal oracle cross-check + arbitrary fuzz no-panic
// ---------------------------------------------------------------------------

fn to_big_rounding(strategy: RoundingStrategy) -> RoundingMode {
    match strategy {
        RoundingStrategy::Floor => RoundingMode::Floor,
        RoundingStrategy::Ceiling => RoundingMode::Ceiling,
        RoundingStrategy::HalfUp => RoundingMode::HalfUp,
        RoundingStrategy::HalfDown => RoundingMode::HalfDown,
        RoundingStrategy::HalfEven => RoundingMode::HalfEven,
    }
}

fn arb_strategy() -> impl Strategy<Value = RoundingStrategy> {
    prop_oneof![
        Just(RoundingStrategy::Floor),
        Just(RoundingStrategy::Ceiling),
        Just(RoundingStrategy::HalfUp),
        Just(RoundingStrategy::HalfDown),
        Just(RoundingStrategy::HalfEven),
    ]
}

fn arb_scientific_text() -> impl Strategy<Value = String> {
    let sign = prop_oneof![Just(""), Just("+"), Just("-")];
    let int_part = "[0-9]{0,12}";
    let frac_part = "[0-9]{0,26}";
    let exp_choice = prop_oneof![
        Just(String::new()),
        (-25i32..=12i32).prop_map(|e| format!("e{e}")),
        (-25i32..=12i32).prop_map(|e| format!("E{e:+}")),
    ];

    (sign, int_part, frac_part, exp_choice).prop_map(|(s, i, f, e)| {
        if i.is_empty() && f.is_empty() {
            format!("{s}0{e}")
        } else if f.is_empty() {
            format!("{s}{i}{e}")
        } else {
            format!("{s}{i}.{f}{e}")
        }
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    /// 1024 组随机科学计数法 / 长小数文本与 BigDecimal 独立 oracle 交叉比对（全部 5 舍入策略）。
    #[test]
    fn proptest_from_str_rounded_matches_bigdecimal_oracle(
        text in arb_scientific_text(),
        target_scale in 0u8..=MAX_SCALE,
        strategy in arb_strategy(),
    ) {
        let got = Decimal::from_str_rounded(&text, target_scale, strategy);
        let bd = BigDecimal::from_str(&text).expect("generated text is valid decimal");
        let rounded_bd = bd.with_scale_round(i64::from(target_scale), to_big_rounding(strategy));

        match got {
            Ok(d) => {
                let got_bd = BigDecimal::from_str(&d.to_string()).expect("Display parses");
                prop_assert_eq!(
                    got_bd.normalized(),
                    rounded_bd.normalized(),
                    "text={} target_scale={} strategy={:?} got={} oracle={}",
                    text,
                    target_scale,
                    strategy,
                    d,
                    rounded_bd
                );
            }
            Err(e) => {
                // Only i128 capability limits are acceptable errors on valid generated text
                prop_assert!(
                    matches!(e.kind(), DecimalErrorKind::Mantissa | DecimalErrorKind::Rounding),
                    "unexpected error {:?} for valid text={}",
                    e,
                    text
                );
            }
        }
    }

    /// 任意噪声字符串输入科学计数法与舍入解析入口，绝不 panic。
    #[test]
    fn proptest_scientific_and_rounded_never_panic(
        raw in "\\PC{0,96}",
        target_scale in any::<u8>(),
        strategy in arb_strategy(),
    ) {
        let _ = Decimal::from_scientific_str(&raw);
        let _ = Decimal::from_str_rounded(&raw, target_scale, strategy);
    }
}
