#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    reason = "集成测试允许断言式 unwrap/expect/panic"
)]
//! decimalx 公开消费面：构造器、四则、newtypes、Money/Currency、错误与舍入。

use decimalx::wire::strict::{
    DecimalWireV1Strict, format_strict_decimal_json, parse_strict_decimal_json,
    validate_canonical_i128_str,
};
use decimalx::wire::{MoneyWireV2, TickWireV2, WIRE_SCHEMA_VERSION_V2};
use decimalx::{
    Currency, Decimal, DecimalError, DecimalErrorKind, DecimalResult, MAX_PARSE_INPUT_BYTES,
    MAX_SCALE, Money, Price, Qty, Ratio, RoundingStrategy, TECH_MAX_POW10_EXP, WIRE_SCHEMA_VERSION,
};
use std::cmp::Ordering;
use std::str::FromStr;

#[test]
fn constants_and_limits() {
    assert_eq!(MAX_SCALE, 18);
    assert_eq!(MAX_PARSE_INPUT_BYTES, 1024);
    assert_eq!(TECH_MAX_POW10_EXP, 38);
    assert_eq!(WIRE_SCHEMA_VERSION, 1);
    assert_eq!(WIRE_SCHEMA_VERSION_V2, 2);
}

#[test]
fn decimal_construct_ops_normalize() {
    let zero = Decimal::ZERO;
    assert_eq!(zero.mantissa(), 0);
    let dec = Decimal::new(1234, 2);
    assert_eq!(dec.scale(), 2);
    assert!(Decimal::try_new(1, 99).is_err());

    let lhs = Decimal::new(10, 0);
    let rhs = Decimal::new(3, 0);
    assert_eq!(lhs.checked_add(rhs).unwrap().mantissa(), 13);
    assert_eq!(lhs.checked_sub(rhs).unwrap().mantissa(), 7);
    assert_eq!(lhs.checked_mul(rhs).unwrap().mantissa(), 30);
    let quot = lhs.checked_div(rhs, RoundingStrategy::HalfEven).unwrap();
    assert_eq!(lhs.checked_div(rhs, RoundingStrategy::HalfEven).unwrap(), quot);
    assert_eq!(lhs.cmp_value(rhs), Ordering::Greater);
    assert!(lhs.eq_value(Decimal::new(100, 1)));
    let rescaled = lhs.rescale(2, RoundingStrategy::HalfUp);
    assert_eq!(rescaled.scale(), 2);
    assert!(lhs.checked_rescale(2, RoundingStrategy::HalfEven).is_ok());
    assert_eq!(Decimal::new(100, 2).normalize().mantissa(), 1);

    // FromStr / Display / to_fixed_string / scientific & rounded parsing
    let parsed = Decimal::from_str("12.34").unwrap();
    assert_eq!(parsed.mantissa(), 1234);
    assert_eq!(parsed.scale(), 2);
    assert_eq!(parsed.to_string(), "12.34");
    assert_eq!(Decimal::new(595_010, 2).to_fixed_string(), "5950.10");
    assert_eq!(Decimal::from_scientific_str("1.5e-6").unwrap(), Decimal::new(15, 7));
    assert_eq!(
        Decimal::from_str_rounded("1e-19", 18, RoundingStrategy::Ceiling).unwrap(),
        Decimal::new(1, 18)
    );
    assert!(Decimal::from_str("not-a-number").is_err());

    // 默认 feature 下生产路径走 checked_*（+/-/* 需 panicking-ops）
    assert_eq!(lhs.checked_add(rhs).unwrap().mantissa(), 13);
    assert_eq!(lhs.checked_sub(rhs).unwrap().mantissa(), 7);
    assert_eq!(lhs.checked_mul(rhs).unwrap().mantissa(), 30);

    // checked_neg / checked_rem / checked_sum
    assert_eq!(lhs.checked_neg(), Some(Decimal::new(-10, 0)));
    assert_eq!(Decimal::MIN.checked_neg(), None);
    assert_eq!(lhs.checked_rem(rhs).unwrap(), Decimal::new(1, 0));
    assert_eq!(Decimal::checked_sum([lhs, rhs]).unwrap(), Decimal::new(13, 0));

    // wire::strict 与 wire v2 公开面
    assert_eq!(validate_canonical_i128_str("-42").unwrap(), -42);
    let strict_json = format_strict_decimal_json(dec);
    assert_eq!(parse_strict_decimal_json(&strict_json).unwrap(), dec);
    let strict_wire = DecimalWireV1Strict::from_decimal(dec);
    assert_eq!(strict_wire.to_decimal().unwrap(), dec);
    let money_v2 = MoneyWireV2::from_money(Money::new(dec, Currency::from_str("USD").unwrap()));
    assert_eq!(money_v2.currency, "USD");
    let tick_v2 = TickWireV2::try_new("BTCUSDT", lhs, rhs, 1_700_000_000_123_000_000).unwrap();
    assert_eq!(tick_v2.ts_i64().unwrap(), 1_700_000_000_123_000_000);

    // 除零
    let div0 = lhs.checked_div(Decimal::ZERO, RoundingStrategy::Floor).unwrap_err();
    assert_eq!(div0.kind(), DecimalErrorKind::DivisionByZero);
    assert!(div0.to_string().contains("除零"));
}

#[cfg(feature = "panicking-ops")]
#[test]
fn panicking_ops_available_when_feature_enabled() {
    let a = Decimal::new(10, 0);
    let b = Decimal::new(3, 0);
    assert_eq!((a + b).mantissa(), 13);
    assert_eq!((a - b).mantissa(), 7);
    assert_eq!((a * b).mantissa(), 30);
}

#[test]
fn all_rounding_strategies() {
    let a = Decimal::new(10, 0);
    let b = Decimal::new(3, 0);
    for strategy in [
        RoundingStrategy::Floor,
        RoundingStrategy::Ceiling,
        RoundingStrategy::HalfUp,
        RoundingStrategy::HalfDown,
        RoundingStrategy::HalfEven,
    ] {
        let q = a.checked_div(b, strategy).unwrap();
        assert!(q.mantissa() != 0 || a.mantissa() == 0);
        assert_eq!(a.checked_div(b, strategy).unwrap(), q);
    }
}

#[test]
fn newtypes_money_currency_errors() {
    let d = Decimal::new(5, 0);
    assert_eq!(Price::new(d).as_decimal(), d);
    assert_eq!(Price::new(d).into_inner(), d);
    assert_eq!(Qty::new(d).as_decimal(), d);
    assert_eq!(Qty::new(d).into_inner(), d);
    assert_eq!(Ratio::new(d).as_decimal(), d);
    assert_eq!(Ratio::new(d).into_inner(), d);

    let c = Currency::try_new(*b"USD").unwrap();
    assert_eq!(c.as_str(), "USD");
    assert_eq!(c.as_bytes(), *b"USD");
    assert!(Currency::try_new(*b"usd").is_err());
    let c2 = Currency::from_str("EUR").unwrap();
    assert_eq!(c2.as_str(), "EUR");
    assert!(Currency::from_str("us").is_err());
    assert!(Currency::from_str("usd").is_err());

    let m = Money::new(d, c);
    assert_eq!(m.amount(), d);
    assert_eq!(m.currency(), c);

    let err = Decimal::try_new(1, 99).unwrap_err();
    assert_eq!(err.kind(), DecimalErrorKind::Scale);
    assert!(err.to_string().contains("scale"));
    let _: DecimalErrorKind = err.kind();
    let _: DecimalResult<Decimal> = Err(err);

    // 全部错误变体 kind + Display
    for (e, kind, needle) in [
        (
            DecimalError::ScaleOutOfRange { scale: 99, max: MAX_SCALE },
            DecimalErrorKind::Scale,
            "scale",
        ),
        (DecimalError::MantissaOverflow, DecimalErrorKind::Mantissa, "mantissa"),
        (DecimalError::DivisionByZero, DecimalErrorKind::DivisionByZero, "除零"),
        (DecimalError::RoundingOverflow, DecimalErrorKind::Rounding, "舍入"),
        (DecimalError::RepresentationOverflow, DecimalErrorKind::Representation, "表示"),
        (DecimalError::Parse("x".into()), DecimalErrorKind::Parse, "解析"),
        (DecimalError::InvalidCurrency, DecimalErrorKind::Currency, "币种"),
    ] {
        assert_eq!(e.kind(), kind);
        assert!(e.to_string().contains(needle), "display {:?} missing {needle}", e.to_string());
    }

    #[cfg(feature = "kernel-interop")]
    {
        let xe: kernel::XError = DecimalError::InvalidCurrency.into();
        assert_eq!(xe.kind(), kernel::ErrorKind::Invalid);
    }

    // serde 往返（当前字段 shape 事实）
    let json = serde_json::to_string(&d).unwrap();
    let back: Decimal = serde_json::from_str(&json).unwrap();
    assert_eq!(back, d);
    let m_json = serde_json::to_string(&m).unwrap();
    let m_back: Money = serde_json::from_str(&m_json).unwrap();
    assert_eq!(m_back.amount(), d);
    assert_eq!(m_back.currency().as_str(), "USD");
}
