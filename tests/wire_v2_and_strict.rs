#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    reason = "集成测试允许断言式 unwrap/expect/panic"
)]
//! Wire v1/v2 四向矩阵、`wire::strict` 严格校验与 `checked_neg`/`checked_rem`/`checked_sum` 测试。

use std::fs;
use std::path::PathBuf;

use decimalx::wire::strict::{
    DecimalWireV1Strict, format_strict_decimal_json, parse_strict_decimal_json,
    validate_canonical_i64_str, validate_canonical_i128_str,
};
use decimalx::wire::{MoneyWireV2, TickWireV2, WIRE_SCHEMA_VERSION_V2};
use decimalx::{Currency, Decimal, DecimalError, DecimalErrorKind, MAX_SCALE, Money};
use serde::{Deserialize, Serialize};
use serde_json::Value;

fn cross_lang_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cross-lang")
}

#[derive(Debug, Deserialize)]
struct Manifest {
    schema_version: u32,
    samples: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SampleEnvelope {
    #[serde(rename = "type")]
    type_name: String,
    schema_version: u32,
    payload: Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TickV1Legacy {
    symbol: String,
    bid: Decimal,
    ask: Decimal,
    ts: i64,
}

fn load_manifest(name: &str) -> Manifest {
    let path = cross_lang_dir().join(name);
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

// ---------------------------------------------------------------------------
// 1. v1 / v2 四向兼容矩阵
// ---------------------------------------------------------------------------

#[test]
fn v2_manifest_and_samples_exist() {
    let manifest = load_manifest("manifest.v2.json");
    assert_eq!(manifest.schema_version, WIRE_SCHEMA_VERSION_V2);
    assert_eq!(manifest.samples, vec!["money_usd.v2.json", "tick_bid_ask.v2.json"]);
    for name in &manifest.samples {
        assert!(cross_lang_dir().join(name).is_file(), "missing v2 sample {name}");
    }
}

#[test]
fn matrix_old_reader_reads_old_v1_fixtures() {
    // 旧读旧：v1 Money / v1 Tick / v1 Decimal 均无损读取 v1 夹具
    let money_v1 = load_sample("money_usd.v1.json");
    assert_eq!(money_v1.schema_version, 1);
    assert_eq!(money_v1.type_name, "Money");
    let decoded_money: Money = serde_json::from_value(money_v1.payload).unwrap();
    assert_eq!(decoded_money.amount(), Decimal::new(999, 2));
    assert_eq!(decoded_money.currency(), Currency::try_new(*b"USD").unwrap());

    let tick_v1 = load_sample("tick_bid_ask.v1.json");
    assert_eq!(tick_v1.schema_version, 1);
    assert_eq!(tick_v1.type_name, "Tick");
    let decoded_tick: TickV1Legacy = serde_json::from_value(tick_v1.payload).unwrap();
    assert_eq!(decoded_tick.symbol, "BTCUSDT");
    assert_eq!(decoded_tick.bid, Decimal::new(49_999, 0));
    assert_eq!(decoded_tick.ask, Decimal::new(50_001, 0));
    assert_eq!(decoded_tick.ts, 1_700_000_000_123_000_000);
}

#[test]
fn matrix_new_reader_reads_old_v1_and_upgrades_to_v2() {
    // 新读旧：默认 Decimal / Money 兼容读 v1（含历史 JSON 整数 mantissa），并可显式升级为 v2
    let legacy_int: Decimal = serde_json::from_str(r#"{"mantissa":999,"scale":2}"#).unwrap();
    assert_eq!(legacy_int, Decimal::new(999, 2));

    let money_v1 = load_sample("money_usd.v1.json");
    let money_v2_fixture = load_sample("money_usd.v2.json");
    let old_money: Money = serde_json::from_value(money_v1.payload).unwrap();
    let upgraded = MoneyWireV2::from_money(old_money);
    assert_eq!(serde_json::to_value(&upgraded).unwrap(), money_v2_fixture.payload);

    let tick_v1 = load_sample("tick_bid_ask.v1.json");
    let tick_v2_fixture = load_sample("tick_bid_ask.v2.json");
    let old_tick: TickV1Legacy = serde_json::from_value(tick_v1.payload).unwrap();
    let upgraded_tick =
        TickWireV2::try_new(old_tick.symbol, old_tick.bid, old_tick.ask, old_tick.ts).unwrap();
    assert_eq!(serde_json::to_value(&upgraded_tick).unwrap(), tick_v2_fixture.payload);
}

#[test]
fn matrix_new_reader_reads_new_v2_fixtures_roundtrip() {
    // 新读新：MoneyWireV2 / TickWireV2 完整往返
    let money_env = load_sample("money_usd.v2.json");
    assert_eq!(money_env.schema_version, WIRE_SCHEMA_VERSION_V2);
    assert_eq!(money_env.type_name, "Money");
    let money_v2: MoneyWireV2 = serde_json::from_value(money_env.payload.clone()).unwrap();
    assert_eq!(money_v2.currency, "USD");
    let domain_money = money_v2.to_money().unwrap();
    assert_eq!(domain_money.amount(), Decimal::new(999, 2));
    assert_eq!(domain_money.currency().as_str(), "USD");
    assert_eq!(serde_json::to_value(&money_v2).unwrap(), money_env.payload);

    let tick_env = load_sample("tick_bid_ask.v2.json");
    assert_eq!(tick_env.schema_version, WIRE_SCHEMA_VERSION_V2);
    assert_eq!(tick_env.type_name, "Tick");
    let tick_v2: TickWireV2 = serde_json::from_value(tick_env.payload.clone()).unwrap();
    assert_eq!(tick_v2.symbol, "BTCUSDT");
    assert_eq!(tick_v2.bid_decimal().unwrap(), Decimal::new(49_999, 0));
    assert_eq!(tick_v2.ask_decimal().unwrap(), Decimal::new(50_001, 0));
    assert_eq!(tick_v2.ts_i64().unwrap(), 1_700_000_000_123_000_000);
    assert_eq!(serde_json::to_value(&tick_v2).unwrap(), tick_env.payload);
}

#[test]
fn matrix_old_v1_readers_must_reject_v2_fixtures() {
    // 旧读新必失败拒绝：旧 v1 Money reader 读 v2 字符串 currency 必须失败
    let money_v2 = load_sample("money_usd.v2.json");
    let err = serde_json::from_value::<Money>(money_v2.payload)
        .expect_err("旧 v1 Money reader 必须拒绝 v2 字符串 currency");
    assert_ne!(err.to_string(), "");

    // 旧 v1 Tick reader（ts: i64）读 v2 字符串 ts 必须失败
    let tick_v2 = load_sample("tick_bid_ask.v2.json");
    let err = serde_json::from_value::<TickV1Legacy>(tick_v2.payload)
        .expect_err("旧 v1 Tick reader 必须拒绝 v2 字符串 ts");
    assert_ne!(err.to_string(), "");

    // v2 严格结构体也必须拒绝 v1 形状（数组 currency / 整数 ts）
    let money_v1 = load_sample("money_usd.v1.json");
    assert!(serde_json::from_value::<MoneyWireV2>(money_v1.payload).is_err());

    let tick_v1 = load_sample("tick_bid_ask.v1.json");
    assert!(serde_json::from_value::<TickWireV2>(tick_v1.payload).is_err());
}

// ---------------------------------------------------------------------------
// 2. wire::strict 严格校验测试
// ---------------------------------------------------------------------------

#[test]
fn strict_canonical_i128_and_i64_accept_valid_boundaries() {
    for (text, expected) in [
        ("0", 0i128),
        ("1", 1),
        ("-1", -1),
        ("999", 999),
        ("1234567890123456789", 1_234_567_890_123_456_789),
        (&i128::MAX.to_string(), i128::MAX),
        (&i128::MIN.to_string(), i128::MIN),
    ] {
        assert_eq!(validate_canonical_i128_str(text).unwrap(), expected);
    }

    assert_eq!(validate_canonical_i64_str("0").unwrap(), 0);
    assert_eq!(validate_canonical_i64_str(&i64::MAX.to_string()).unwrap(), i64::MAX);
    assert_eq!(validate_canonical_i64_str(&i64::MIN.to_string()).unwrap(), i64::MIN);
}

#[test]
fn strict_rejects_non_canonical_mantissa_and_invalid_json() {
    let invalid_mantissas = [
        "", "01", "00", "-0", "-01", "+1", "+0", " 1", "1 ", "1 0", "1e3", "1E3", "1e-2", "1.0",
        "-", "abc",
    ];
    for bad in invalid_mantissas {
        assert!(
            validate_canonical_i128_str(bad).is_err(),
            "validate_canonical_i128_str 应拒绝 {bad:?}"
        );
        let raw_json = format!(r#"{{"mantissa":"{bad}","scale":2}}"#);
        assert!(
            parse_strict_decimal_json(&raw_json).is_err(),
            "parse_strict_decimal_json 应拒绝 mantissa={bad:?}"
        );
        assert!(
            serde_json::from_str::<DecimalWireV1Strict>(&raw_json).is_err(),
            "DecimalWireV1Strict serde 应拒绝 mantissa={bad:?}"
        );
    }

    // 超出 i128 范围返回 MantissaOverflow
    let overflow_str = "170141183460469231731687303715884105728";
    assert_eq!(validate_canonical_i128_str(overflow_str), Err(DecimalError::MantissaOverflow));

    // JSON 整数 / 浮点 mantissa 必须拒绝
    for raw in [
        r#"{"mantissa":100,"scale":2}"#,
        r#"{"mantissa":100.0,"scale":2}"#,
        r#"{"mantissa":null,"scale":2}"#,
        r#"{"mantissa":true,"scale":2}"#,
    ] {
        assert!(parse_strict_decimal_json(raw).is_err(), "应拒绝 {raw}");
        assert!(serde_json::from_str::<DecimalWireV1Strict>(raw).is_err(), "serde 应拒绝 {raw}");
    }

    // scale > 18 必须返回 ScaleOutOfRange
    let scale_19 = r#"{"mantissa":"100","scale":19}"#;
    assert_eq!(
        parse_strict_decimal_json(scale_19),
        Err(DecimalError::ScaleOutOfRange { scale: 19, max: MAX_SCALE })
    );
    assert!(serde_json::from_str::<DecimalWireV1Strict>(scale_19).is_err());

    // 非法 scale 形态（前导零、负号、字符串、小数）
    for raw in [
        r#"{"mantissa":"100","scale":01}"#,
        r#"{"mantissa":"100","scale":-1}"#,
        r#"{"mantissa":"100","scale":"2"}"#,
        r#"{"mantissa":"100","scale":2.0}"#,
    ] {
        assert!(parse_strict_decimal_json(raw).is_err(), "应拒绝非法 scale: {raw}");
    }

    // 多余键、重复键、缺失键、尾随逗号、尾随垃圾
    for raw in [
        r#"{"mantissa":"100","scale":2,"extra":1}"#,
        r#"{"mantissa":"100","mantissa":"200","scale":2}"#,
        r#"{"mantissa":"100","scale":2,"scale":3}"#,
        r#"{"mantissa":"100"}"#,
        r#"{"scale":2}"#,
        "{}",
        r#"{"mantissa":"100","scale":2,}"#,
        r#"{"mantissa":"100","scale":2} trailing"#,
    ] {
        assert!(parse_strict_decimal_json(raw).is_err(), "parse_strict 应拒绝 {raw}");
        if !raw.contains("trailing") && !raw.ends_with(",}") {
            assert!(
                serde_json::from_str::<DecimalWireV1Strict>(raw).is_err(),
                "serde 应拒绝 {raw}"
            );
        }
    }
}

#[test]
fn strict_format_and_parse_roundtrip() {
    for d in [
        Decimal::ZERO,
        Decimal::new(999, 2),
        Decimal::new(-123_456, 4),
        Decimal::new(i128::MAX, 18),
        Decimal::new(i128::MIN, 0),
    ] {
        let encoded = format_strict_decimal_json(d);
        let parsed = parse_strict_decimal_json(&encoded).unwrap();
        assert_eq!(parsed.mantissa(), d.mantissa());
        assert_eq!(parsed.scale(), d.scale());

        let wire: DecimalWireV1Strict = serde_json::from_str(&encoded).unwrap();
        assert_eq!(wire.to_decimal().unwrap().mantissa(), d.mantissa());
        assert_eq!(wire.to_decimal().unwrap().scale(), d.scale());
    }
}

// ---------------------------------------------------------------------------
// 3. Decimal::checked_neg / checked_rem / checked_sum 测试
// ---------------------------------------------------------------------------

#[test]
fn checked_neg_handles_i128_min_and_preserves_scale() {
    assert_eq!(Decimal::MIN.checked_neg(), None);
    assert_eq!(Decimal::new(i128::MIN, 5).checked_neg(), None);

    let pos = Decimal::new(1250, 2);
    let neg = pos.checked_neg().unwrap();
    assert_eq!(neg.mantissa(), -1250);
    assert_eq!(neg.scale(), 2);
    assert_eq!(neg.checked_neg().unwrap(), pos);

    let zero_scaled = Decimal::new(0, 4);
    let neg_zero = zero_scaled.checked_neg().unwrap();
    assert_eq!(neg_zero.mantissa(), 0);
    assert_eq!(neg_zero.scale(), 4);
}

#[test]
fn checked_rem_semantics_and_errors() {
    // 整数与小数求余
    assert_eq!(Decimal::new(105, 1).checked_rem(Decimal::new(3, 0)).unwrap(), Decimal::new(15, 1));
    assert_eq!(Decimal::new(1075, 2).checked_rem(Decimal::new(5, 1)).unwrap(), Decimal::new(25, 2));
    assert_eq!(Decimal::new(100, 0).checked_rem(Decimal::new(25, 2)).unwrap(), Decimal::ZERO);

    // 符号规则：与被除数同号
    assert_eq!(
        Decimal::new(-105, 1).checked_rem(Decimal::new(3, 0)).unwrap(),
        Decimal::new(-15, 1)
    );
    assert_eq!(Decimal::new(105, 1).checked_rem(Decimal::new(-3, 0)).unwrap(), Decimal::new(15, 1));

    // 除零错误
    let div0 = Decimal::ONE.checked_rem(Decimal::ZERO).unwrap_err();
    assert_eq!(div0, DecimalError::DivisionByZero);
    assert_eq!(div0.kind(), DecimalErrorKind::DivisionByZero);

    // i128::MIN % -1 溢出错误
    assert_eq!(
        Decimal::MIN.checked_rem(Decimal::NEGATIVE_ONE),
        Err(DecimalError::MantissaOverflow)
    );

    // 对齐溢出错误
    assert_eq!(
        Decimal::MAX.checked_rem(Decimal::new(1, 18)),
        Err(DecimalError::RepresentationOverflow)
    );
}

#[test]
fn checked_sum_normal_empty_and_overflow() {
    assert_eq!(Decimal::checked_sum(std::iter::empty()).unwrap(), Decimal::ZERO);

    let items = [Decimal::new(125, 2), Decimal::new(25, 1), Decimal::new(-75, 2)];
    assert_eq!(Decimal::checked_sum(items).unwrap(), Decimal::new(3, 0));

    // 正向溢出
    let pos_overflow = Decimal::checked_sum([Decimal::MAX, Decimal::ONE]).unwrap_err();
    assert_eq!(pos_overflow, DecimalError::RepresentationOverflow);

    // 负向溢出
    let neg_overflow = Decimal::checked_sum([Decimal::MIN, Decimal::NEGATIVE_ONE]).unwrap_err();
    assert_eq!(neg_overflow, DecimalError::RepresentationOverflow);
}
