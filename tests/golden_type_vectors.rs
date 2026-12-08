#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::missing_assert_message,
    clippy::panic_in_result_fn,
    reason = "黄金向量集成测试助手允许直接断言与解包"
)]
//! Feature 040 SHA-256 绑定跨语言黄金向量测试（`decimalx` 适用全集）。
//!
//! 零新增 Cargo 依赖：内嵌纯 `std` SHA-256 校验 `tests/fixtures/type-vectors.json`
//! 字节摘要，再调用真实 `decimalx` API 逐条验证全部 71 组 `decimalx` 适用向量。

use std::fmt::Write as _;
use std::str::FromStr;

use decimalx::wire::strict::{
    DecimalWireV1Strict, format_strict_decimal_json, parse_strict_decimal_json,
    validate_canonical_i64_str,
};
use decimalx::wire::{MoneyWireV2, TickWireV2};
use decimalx::{
    Currency, Decimal, DecimalError, MAX_SCALE, Money, Price, Qty, Ratio, RoundingStrategy,
    TECH_MAX_POW10_EXP,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const EXPECTED_FIXTURE_SHA256: &str =
    "b08ed0438acc0ed1125ec2cb9ec5366a657f33b14061dc47bfd755db4087fe02";
const FIXTURE_BYTES: &[u8] = include_bytes!("fixtures/type-vectors.json");
const EXPECTED_TOTAL_CASES: usize = 139;
const EXPECTED_DECIMALX_CASES: usize = 71;

#[rustfmt::skip]
const OTHER_DOMAIN_OPS: &[&str] = &[
    "millis_to_ns", "seconds_to_ns", "micros_to_ns", "time_state", "uint64",
    "civil_date", "pg_timestamp_lossless", "proto_presence", "pit_state_5", "redis_lex_i64",
];

// ---------------------------------------------------------------------------
// Pure-std FIPS 180-4 SHA-256
// ---------------------------------------------------------------------------

#[rustfmt::skip]
const SHA256_K: [u32; 64] = [
    0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4, 0xab1c_5ed5,
    0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe, 0x9bdc_06a7, 0xc19b_f174,
    0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f, 0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da,
    0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7, 0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967,
    0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc, 0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85,
    0xa2bf_e8a1, 0xa81a_664b, 0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070,
    0x19a4_c116, 0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
    0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7, 0xc671_78f2,
];

#[rustfmt::skip]
const SHA256_H0: [u32; 8] = [
    0x6a09_e667, 0xbb67_ae85, 0x3c6e_f372, 0xa54f_f53a,
    0x510e_527f, 0x9b05_688c, 0x1f83_d9ab, 0x5be0_cd19,
];

#[expect(clippy::many_single_char_names, reason = "FIPS 180-4 SHA-256 规范状态寄存器命名 a..h")]
fn sha256_hex(data: &[u8]) -> String {
    let mut h = SHA256_H0;
    let bit_len = u64::try_from(data.len()).unwrap().wrapping_mul(8);
    let mut msg = Vec::with_capacity(data.len() + 72);
    msg.extend_from_slice(data);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for offset in (0..msg.len()).step_by(64) {
        let mut w = [0u32; 64];
        for (i, slot) in w.iter_mut().enumerate().take(16) {
            let b = offset + i * 4;
            *slot = u32::from_be_bytes([msg[b], msg[b + 1], msg[b + 2], msg[b + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 =
                hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(SHA256_K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            (hh, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        write!(&mut out, "{word:08x}").unwrap();
    }
    out
}

#[derive(Debug, Deserialize)]
struct FixtureDoc {
    schema_version: u32,
    cases: Vec<VectorCase>,
}

#[derive(Debug, Deserialize)]
struct VectorCase {
    id: String,
    op: String,
    input: Value,
    #[serde(default)]
    p: Option<Value>,
    #[serde(default)]
    s: Option<Value>,
    expected: ExpectedOutcome,
}

#[derive(Debug, Deserialize)]
struct ExpectedOutcome {
    ok: bool,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StrDecimalHolder {
    #[serde(with = "decimalx::serde_str")]
    value: Decimal,
}

fn load_fixture() -> FixtureDoc {
    assert_eq!(sha256_hex(FIXTURE_BYTES), EXPECTED_FIXTURE_SHA256);
    let doc: FixtureDoc = serde_json::from_slice(FIXTURE_BYTES).expect("valid type-vectors.json");
    assert_eq!(doc.schema_version, 1);
    assert_eq!(doc.cases.len(), EXPECTED_TOTAL_CASES);
    doc
}

fn assert_outcome(case: &VectorCase, actual: Result<String, &'static str>) {
    if case.expected.ok {
        let got = actual.unwrap_or_else(|e| panic!("case {} expected Ok, got Err({e})", case.id));
        let want = case.expected.value.as_deref().expect("ok case must have expected.value");
        assert_eq!(got, want, "case {} value mismatch", case.id);
    } else {
        let got_err =
            actual.expect_err(&format!("case {} expected Err({:?})", case.id, case.expected.error));
        let want_err = case.expected.error.as_deref().expect("err case must have expected.error");
        assert_eq!(got_err, want_err, "case {} error mismatch", case.id);
    }
}

fn assert_tick_ts_rejected(raw_ts: &str) {
    let tick_raw = format!(
        r#"{{"symbol":"BTCUSDT","bid":{{"mantissa":"1","scale":0}},"ask":{{"mantissa":"2","scale":0}},"ts":{raw_ts}}}"#
    );
    assert!(serde_json::from_str::<TickWireV2>(&tick_raw).is_err());
}

fn classify_decimal_wire_err(input: &Value, err: &DecimalError) -> &'static str {
    let Some(obj) = input.as_object() else {
        return "DECIMAL_SHAPE";
    };
    if obj.len() != 2 || !obj.contains_key("mantissa") || !obj.contains_key("scale") {
        return "DECIMAL_SHAPE";
    }
    let scale_valid =
        obj.get("scale").and_then(Value::as_u64).is_some_and(|v| v <= u64::from(MAX_SCALE));
    if matches!(err, DecimalError::ScaleOutOfRange { .. }) || !scale_valid {
        return "SCALE_RANGE";
    }
    match err {
        DecimalError::MantissaOverflow => "INTEGER_RANGE",
        _ => "INTEGER_SHAPE",
    }
}

fn eval_decimal_wire(case: &VectorCase) -> Result<String, &'static str> {
    let raw = serde_json::to_string(&case.input).unwrap();
    let strict_res = parse_strict_decimal_json(&raw);
    let serde_res = serde_json::from_value::<DecimalWireV1Strict>(case.input.clone());
    match strict_res {
        Ok(d) => {
            let from_wire = serde_res.unwrap().to_decimal().unwrap();
            assert_eq!((from_wire.mantissa(), from_wire.scale()), (d.mantissa(), d.scale()));
            let reparsed = parse_strict_decimal_json(&format_strict_decimal_json(d)).unwrap();
            assert_eq!((reparsed.mantissa(), reparsed.scale()), (d.mantissa(), d.scale()));
            assert_eq!(Price::new(d).into_inner(), d);
            assert_eq!(Qty::new(d).into_inner(), d);
            Ok(format!("{}:{}", d.mantissa(), d.scale()))
        }
        Err(err) => {
            assert!(serde_res.is_err(), "DecimalWireV1Strict must reject {raw}");
            Err(classify_decimal_wire_err(&case.input, &err))
        }
    }
}

fn eval_fixed_projection(case: &VectorCase) -> Result<String, &'static str> {
    let raw = serde_json::to_string(&case.input).unwrap();
    let d =
        parse_strict_decimal_json(&raw).map_err(|e| classify_decimal_wire_err(&case.input, &e))?;
    let p = case.p.as_ref().and_then(Value::as_u64).ok_or("PROFILE_RANGE")?;
    let s = case.s.as_ref().and_then(Value::as_u64).ok_or("PROFILE_RANGE")?;
    if p == 0 || p > u64::from(TECH_MAX_POW10_EXP) || s > p.min(u64::from(MAX_SCALE)) {
        return Err("PROFILE_RANGE");
    }
    let scale_u8 = u8::try_from(s).map_err(|_| "PROFILE_RANGE")?;
    let prec_u32 = u32::try_from(p).map_err(|_| "PROFILE_RANGE")?;
    let rescaled =
        d.checked_rescale(scale_u8, RoundingStrategy::Floor).map_err(|_| "PHYSICAL_RANGE")?;
    if scale_u8 < d.scale() && rescaled != d {
        return Err("PRECISION_LOSS");
    }
    if rescaled.mantissa().unsigned_abs() >= 10u128.pow(prec_u32) {
        return Err("PHYSICAL_RANGE");
    }
    Ok(rescaled.mantissa().to_string())
}

fn eval_unit_convert(case: &VectorCase) -> Result<String, &'static str> {
    let obj = case.input.as_object().ok_or("UNIT_SHAPE")?;
    let unit_exp = |k: &str| match obj.get(k).and_then(Value::as_str) {
        Some("ratio") => Ok(0i32),
        Some("percent") => Ok(-2i32),
        Some("bp") => Ok(-4i32),
        _ => Err("UNKNOWN_UNIT"),
    };
    let shift = unit_exp("from_unit")? - unit_exp("to_unit")?;
    let val = obj.get("value").ok_or("UNIT_SHAPE")?;
    let d = parse_strict_decimal_json(&serde_json::to_string(val).unwrap())
        .map_err(|e| classify_decimal_wire_err(val, &e))?;
    let new_scale = i32::from(d.scale()) - shift;
    let converted = if new_scale < 0 {
        let factor = 10i128.checked_pow((-new_scale).cast_unsigned()).ok_or("INTEGER_RANGE")?;
        Decimal::new(d.mantissa(), 0)
            .checked_mul(Decimal::new(factor, 0))
            .map_err(|_| "INTEGER_RANGE")?
    } else {
        let scale_u8 = u8::try_from(new_scale).map_err(|_| "SCALE_RANGE")?;
        Decimal::try_new(d.mantissa(), scale_u8).map_err(|_| "SCALE_RANGE")?
    };
    if obj.get("to_unit").and_then(Value::as_str) == Some("ratio") {
        assert_eq!(Ratio::new(converted).into_inner(), converted);
    }
    Ok(converted.to_string())
}

fn eval_currency_asset(case: &VectorCase) -> Result<String, &'static str> {
    let obj = case.input.as_object().ok_or("CURRENCY_SHAPE")?;
    let kind = obj.get("kind").and_then(Value::as_str).ok_or("CURRENCY_SHAPE")?;
    let code = obj.get("code").and_then(Value::as_str).ok_or("CURRENCY_SHAPE")?;
    match kind {
        "currency" => {
            let cur = Currency::from_str(code).map_err(|_| "CURRENCY_SHAPE")?;
            let wire = MoneyWireV2::from_money(Money::new(Decimal::ONE, cur));
            assert_eq!(wire.to_money().unwrap().currency(), cur);
            Ok(format!("currency:{}", cur.as_str()))
        }
        "asset" => {
            assert_eq!(Currency::from_str(code), Err(DecimalError::InvalidCurrency));
            Ok(format!("asset:{code}"))
        }
        _ => Err("CURRENCY_SHAPE"),
    }
}

fn eval_approx_finite(case: &VectorCase) -> Result<String, &'static str> {
    if let Some(num) = case.input.as_f64() {
        if !num.is_finite() {
            return Err("NON_FINITE");
        }
        let text = case.input.to_string();
        let parsed = Decimal::from_str(&text).unwrap();
        assert_eq!(Decimal::from_scientific_str(&text).unwrap(), parsed);
        assert!(
            serde_json::from_str::<StrDecimalHolder>(&format!(r#"{{"value":{text}}}"#)).is_err()
        );
        let ok_json = format!(r#"{{"value":"{text}"}}"#);
        assert_eq!(serde_json::from_str::<StrDecimalHolder>(&ok_json).unwrap().value, parsed);
        return Ok(parsed.to_string());
    }
    if let Some(s) = case.input.as_str() {
        assert!(Decimal::from_str(s).is_err());
        assert!(Decimal::from_scientific_str(s).is_err());
        assert!(Decimal::from_str_rounded(s, 6, RoundingStrategy::HalfEven).is_err());
        return Err("NON_FINITE");
    }
    Err("APPROX_SHAPE")
}

fn eval_json_strict_wire(case: &VectorCase) -> Result<String, &'static str> {
    let obj = case.input.as_object().ok_or("INVALID_JSON")?;
    let wire_op = obj.get("wire_op").and_then(Value::as_str).ok_or("INVALID_JSON")?;
    let raw_json = obj.get("raw_json").and_then(Value::as_str).ok_or("INVALID_JSON")?;
    match wire_op {
        "decimal_wire" => match parse_strict_decimal_json(raw_json) {
            Ok(d) => {
                let wire: DecimalWireV1Strict = serde_json::from_str(raw_json).unwrap();
                let from_wire = wire.to_decimal().unwrap();
                assert_eq!((from_wire.mantissa(), from_wire.scale()), (d.mantissa(), d.scale()));
                Ok(format!("{}:{}", d.mantissa(), d.scale()))
            }
            Err(DecimalError::Parse(msg)) if msg.contains("重复字段") => Err("DUPLICATE_KEY"),
            Err(_) => Err("INVALID_NUMBER"),
        },
        "unix_ns" => {
            assert_tick_ts_rejected(raw_json);
            Err("INVALID_NUMBER")
        }
        _ => Err("INVALID_JSON"),
    }
}

fn eval_unix_ns(case: &VectorCase) -> Result<String, &'static str> {
    let Some(s) = case.input.as_str() else {
        assert_tick_ts_rejected(&serde_json::to_string(&case.input).unwrap());
        return Err("INTEGER_SHAPE");
    };
    match validate_canonical_i64_str(s) {
        Ok(ts) => {
            let tick = TickWireV2::try_new("BTCUSDT", Decimal::ONE, Decimal::TWO, ts).unwrap();
            assert_eq!(tick.ts_i64().unwrap(), ts);
            Ok(ts.to_string())
        }
        Err(DecimalError::MantissaOverflow) => Err("INTEGER_RANGE"),
        Err(_) => Err("INTEGER_SHAPE"),
    }
}

type VectorEval = fn(&VectorCase) -> Result<String, &'static str>;

const DECIMALX_OP_SPECS: &[(&str, usize, VectorEval)] = &[
    ("decimal_wire", 23, eval_decimal_wire),
    ("fixed_projection", 14, eval_fixed_projection),
    ("unit_convert", 8, eval_unit_convert),
    ("currency_asset", 6, eval_currency_asset),
    ("approx_finite", 6, eval_approx_finite),
    ("json_strict_wire", 4, eval_json_strict_wire),
    ("unix_ns", 10, eval_unix_ns),
];

#[test]
fn fixture_sha256_matches_canonical_contract() {
    assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(sha256_hex(FIXTURE_BYTES), EXPECTED_FIXTURE_SHA256);
    let _doc = load_fixture();
}

#[test]
fn golden_vectors_by_applicable_op() {
    let doc = load_fixture();
    for &(op, expected_count, eval) in DECIMALX_OP_SPECS {
        let mut count = 0usize;
        for case in doc.cases.iter().filter(|c| c.op == op) {
            assert_outcome(case, eval(case));
            count += 1;
        }
        assert_eq!(count, expected_count, "op {op} count mismatch");
    }
}

#[test]
fn golden_vectors_exhaustive_op_partition_and_count() {
    let doc = load_fixture();
    let mut verified_decimalx = 0usize;
    let mut other_domain = 0usize;

    for case in &doc.cases {
        if let Some(&(_, _, eval)) = DECIMALX_OP_SPECS.iter().find(|&&(op, _, _)| op == case.op) {
            assert_outcome(case, eval(case));
            verified_decimalx += 1;
        } else if OTHER_DOMAIN_OPS.contains(&case.op.as_str()) {
            other_domain += 1;
        } else {
            panic!("unclassified op in type-vectors.json: {}", case.op);
        }
    }

    assert_eq!(verified_decimalx, EXPECTED_DECIMALX_CASES);
    assert_eq!(verified_decimalx + other_domain, EXPECTED_TOTAL_CASES);
    println!(
        "decimalx golden vectors verified: {verified_decimalx}/{EXPECTED_DECIMALX_CASES} applicable cases (fixture total={EXPECTED_TOTAL_CASES}, sha256={EXPECTED_FIXTURE_SHA256})"
    );
}
