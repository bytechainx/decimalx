//! Wire v1 严格解析与 Wire v2 结构体定义。
//!
//! - 默认 [`Decimal`] / [`Money`] 仍保持 `WIRE_SCHEMA_VERSION = 1` 兼容读路径；
//! - [`strict`] 子模块提供严格 v1 `Decimal` 校验与 JSON 解析/格式化（拒绝前导零、`"-0"`、`"+1"`、空白、科学计数法、JSON 整数 `mantissa`、多余键、重复键与 `scale > MAX_SCALE`）；
//! - [`MoneyWireV2`] / [`TickWireV2`] 实现 [`WIRE_SCHEMA_VERSION_V2`] 严格契约。

use crate::{Currency, Decimal, DecimalError, DecimalResult, MAX_SCALE, Money};
use ::serde::de::{self, Deserializer, MapAccess, Visitor};
use ::serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Wire schema v2 版本号（`MoneyWireV2` 字符串币种 + `TickWireV2` 字符串时间戳）。
pub const WIRE_SCHEMA_VERSION_V2: u32 = 2;

/// 严格 v1 `Decimal` wire 校验、JSON 解析与格式化入口。
pub mod strict {
    use super::{
        Decimal, DecimalError, DecimalResult, Deserialize, Deserializer, JsonCursor, MAX_SCALE,
        MapAccess, Serialize, StrictString, Visitor, de, fmt, validate_canonical_int_syntax,
    };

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

        let mantissa =
            mantissa.ok_or_else(|| DecimalError::Parse("缺少必需字段: mantissa".into()))?;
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
                                return Err(de::Error::unknown_field(
                                    other,
                                    &["mantissa", "scale"],
                                ));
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
}

/// Wire v2 严格金额结构体（`currency` 为 3 字母大写 ASCII 字符串，如 `"USD"`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MoneyWireV2 {
    /// 严格 v1 `Decimal` 金额。
    pub amount: strict::DecimalWireV1Strict,
    /// 3 字母大写 ASCII 币种字符串（如 `"USD"`）。
    pub currency: String,
}

impl MoneyWireV2 {
    /// 由领域 [`Money`] 构造 v2 严格 wire 表达。
    #[must_use]
    pub fn from_money(money: Money) -> Self {
        Self {
            amount: strict::DecimalWireV1Strict::from_decimal(money.amount()),
            currency: money.currency().as_str().to_string(),
        }
    }

    /// 校验并还原为领域 [`Money`]。
    ///
    /// # Errors
    ///
    /// 当 `amount` 或 `currency` 校验失败时返回对应的 [`DecimalError`]。
    pub fn to_money(&self) -> DecimalResult<Money> {
        let amount = self.amount.to_decimal()?;
        let currency = Currency::from_str(&self.currency)?;
        Ok(Money::new(amount, currency))
    }
}

impl From<Money> for MoneyWireV2 {
    fn from(value: Money) -> Self {
        Self::from_money(value)
    }
}

impl TryFrom<MoneyWireV2> for Money {
    type Error = DecimalError;

    fn try_from(value: MoneyWireV2) -> Result<Self, Self::Error> {
        value.to_money()
    }
}

impl TryFrom<&MoneyWireV2> for Money {
    type Error = DecimalError;

    fn try_from(value: &MoneyWireV2) -> Result<Self, Self::Error> {
        value.to_money()
    }
}

impl<'de> Deserialize<'de> for MoneyWireV2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MoneyWireV2Visitor;

        impl<'de> Visitor<'de> for MoneyWireV2Visitor {
            type Value = MoneyWireV2;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(
                    "a v2 Money JSON object with strict Decimal amount and 3-letter uppercase ASCII currency string",
                )
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut amount: Option<strict::DecimalWireV1Strict> = None;
                let mut currency: Option<String> = None;

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "amount" => {
                            if amount.is_some() {
                                return Err(de::Error::duplicate_field("amount"));
                            }
                            amount = Some(map.next_value::<strict::DecimalWireV1Strict>()?);
                        }
                        "currency" => {
                            if currency.is_some() {
                                return Err(de::Error::duplicate_field("currency"));
                            }
                            let raw = map.next_value::<StrictString>()?.0;
                            Currency::from_str(&raw).map_err(de::Error::custom)?;
                            currency = Some(raw);
                        }
                        other => {
                            return Err(de::Error::unknown_field(other, &["amount", "currency"]));
                        }
                    }
                }

                let amount = amount.ok_or_else(|| de::Error::missing_field("amount"))?;
                let currency = currency.ok_or_else(|| de::Error::missing_field("currency"))?;
                let wire = MoneyWireV2 { amount, currency };
                wire.to_money().map_err(de::Error::custom)?;
                Ok(wire)
            }
        }

        deserializer.deserialize_struct("MoneyWireV2", &["amount", "currency"], MoneyWireV2Visitor)
    }
}

/// Wire v2 严格行情快照结构体（`bid`/`ask` 为严格 `DecimalWireV1Strict`，`ts` 为规范 `i64` 字符串）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TickWireV2 {
    /// 交易对符号（非空）。
    pub symbol: String,
    /// 买一价（严格 v1 `Decimal` wire）。
    pub bid: strict::DecimalWireV1Strict,
    /// 卖一价（严格 v1 `Decimal` wire）。
    pub ask: strict::DecimalWireV1Strict,
    /// 纳秒时间戳（规范十进制 `i64` 字符串）。
    pub ts: String,
}

impl TickWireV2 {
    /// 构造已校验的 v2 行情快照 wire 结构体。
    ///
    /// # Errors
    ///
    /// 当 `symbol` 为空或包含空白字符时返回 [`DecimalError::Parse`]。
    pub fn try_new(
        symbol: impl Into<String>,
        bid: Decimal,
        ask: Decimal,
        ts: i64,
    ) -> DecimalResult<Self> {
        let symbol = symbol.into();
        validate_tick_symbol(&symbol)?;
        Ok(Self {
            symbol,
            bid: strict::DecimalWireV1Strict::from_decimal(bid),
            ask: strict::DecimalWireV1Strict::from_decimal(ask),
            ts: ts.to_string(),
        })
    }

    /// 校验全部字段（`symbol` 非空、`bid`/`ask` 严格合法、`ts` 为规范 `i64` 字符串）。
    ///
    /// # Errors
    ///
    /// 当任意字段不满足 v2 严格约束时返回对应的 [`DecimalError`]。
    pub fn validate(&self) -> DecimalResult<()> {
        validate_tick_symbol(&self.symbol)?;
        let _ = self.bid.to_decimal()?;
        let _ = self.ask.to_decimal()?;
        let _ = strict::validate_canonical_i64_str(&self.ts)?;
        Ok(())
    }

    /// 解析并返回买一价 [`Decimal`]。
    ///
    /// # Errors
    ///
    /// 当 `bid` 校验失败时返回对应的 [`DecimalError`]。
    pub fn bid_decimal(&self) -> DecimalResult<Decimal> {
        self.bid.to_decimal()
    }

    /// 解析并返回卖一价 [`Decimal`]。
    ///
    /// # Errors
    ///
    /// 当 `ask` 校验失败时返回对应的 [`DecimalError`]。
    pub fn ask_decimal(&self) -> DecimalResult<Decimal> {
        self.ask.to_decimal()
    }

    /// 解析并返回规范 `i64` 时间戳。
    ///
    /// # Errors
    ///
    /// 当 `ts` 不是规范 `i64` 字符串时返回对应的 [`DecimalError`]。
    pub fn ts_i64(&self) -> DecimalResult<i64> {
        strict::validate_canonical_i64_str(&self.ts)
    }
}

impl<'de> Deserialize<'de> for TickWireV2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct TickWireV2Visitor;

        impl<'de> Visitor<'de> for TickWireV2Visitor {
            type Value = TickWireV2;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(
                    "a v2 Tick JSON object with symbol, strict Decimal bid/ask, and canonical i64 string ts",
                )
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut symbol: Option<String> = None;
                let mut bid: Option<strict::DecimalWireV1Strict> = None;
                let mut ask: Option<strict::DecimalWireV1Strict> = None;
                let mut ts: Option<String> = None;

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "symbol" => {
                            if symbol.is_some() {
                                return Err(de::Error::duplicate_field("symbol"));
                            }
                            let raw = map.next_value::<StrictString>()?.0;
                            validate_tick_symbol(&raw).map_err(de::Error::custom)?;
                            symbol = Some(raw);
                        }
                        "bid" => {
                            if bid.is_some() {
                                return Err(de::Error::duplicate_field("bid"));
                            }
                            bid = Some(map.next_value::<strict::DecimalWireV1Strict>()?);
                        }
                        "ask" => {
                            if ask.is_some() {
                                return Err(de::Error::duplicate_field("ask"));
                            }
                            ask = Some(map.next_value::<strict::DecimalWireV1Strict>()?);
                        }
                        "ts" => {
                            if ts.is_some() {
                                return Err(de::Error::duplicate_field("ts"));
                            }
                            let raw = map.next_value::<StrictString>()?.0;
                            strict::validate_canonical_i64_str(&raw).map_err(de::Error::custom)?;
                            ts = Some(raw);
                        }
                        other => {
                            return Err(de::Error::unknown_field(
                                other,
                                &["symbol", "bid", "ask", "ts"],
                            ));
                        }
                    }
                }

                let symbol = symbol.ok_or_else(|| de::Error::missing_field("symbol"))?;
                let bid = bid.ok_or_else(|| de::Error::missing_field("bid"))?;
                let ask = ask.ok_or_else(|| de::Error::missing_field("ask"))?;
                let ts = ts.ok_or_else(|| de::Error::missing_field("ts"))?;
                let wire = TickWireV2 { symbol, bid, ask, ts };
                wire.validate().map_err(de::Error::custom)?;
                Ok(wire)
            }
        }

        deserializer.deserialize_struct(
            "TickWireV2",
            &["symbol", "bid", "ask", "ts"],
            TickWireV2Visitor,
        )
    }
}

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

fn validate_tick_symbol(symbol: &str) -> DecimalResult<()> {
    if symbol.is_empty() || symbol.trim() != symbol {
        return Err(DecimalError::Parse(format!("非法 Tick symbol: {symbol:?}")));
    }
    Ok(())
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

/// 零外部依赖的严格 JSON 游标（仅用于 `parse_strict_decimal_json`）。
struct JsonCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonCursor<'a> {
    const fn new(raw: &'a str) -> Self {
        Self { bytes: raw.as_bytes(), pos: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn advance(&mut self) {
        if self.pos < self.bytes.len() {
            self.pos += 1;
        }
    }

    const fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn expect_byte(&mut self, expected: u8, err_msg: &str) -> DecimalResult<()> {
        if self.peek() == Some(expected) {
            self.advance();
            Ok(())
        } else {
            Err(DecimalError::Parse(err_msg.into()))
        }
    }

    fn parse_json_string(&mut self, not_str_msg: &str) -> DecimalResult<String> {
        if self.peek() != Some(b'"') {
            return Err(DecimalError::Parse(not_str_msg.into()));
        }
        self.advance();

        let mut out = String::new();
        while let Some(b) = self.peek() {
            match b {
                b'"' => {
                    self.advance();
                    return Ok(out);
                }
                b'\\' => {
                    self.advance();
                    let esc = self
                        .peek()
                        .ok_or_else(|| DecimalError::Parse("JSON 字符串转义不完整".into()))?;
                    self.advance();
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            let ch = char::from_u32(u32::from(code)).ok_or_else(|| {
                                DecimalError::Parse("JSON 字符串包含非法 Unicode 转义".into())
                            })?;
                            out.push(ch);
                        }
                        _ => {
                            return Err(DecimalError::Parse("JSON 字符串包含非法转义序列".into()));
                        }
                    }
                }
                0x00..=0x1F => {
                    return Err(DecimalError::Parse("JSON 字符串不允许未转义控制字符".into()));
                }
                _ => {
                    let start = self.pos;
                    while let Some(next_b) = self.peek() {
                        if matches!(next_b, b'"' | b'\\' | 0x00..=0x1F) {
                            break;
                        }
                        self.advance();
                    }
                    let slice = self
                        .bytes
                        .get(start..self.pos)
                        .ok_or_else(|| DecimalError::Parse("JSON 字符串切片越界".into()))?;
                    let chunk = std::str::from_utf8(slice)
                        .map_err(|_| DecimalError::Parse("JSON 字符串包含非法 UTF-8".into()))?;
                    out.push_str(chunk);
                }
            }
        }
        Err(DecimalError::Parse("JSON 字符串未闭合".into()))
    }

    fn parse_hex4(&mut self) -> DecimalResult<u16> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let b =
                self.peek().ok_or_else(|| DecimalError::Parse("JSON \\u 转义长度不足".into()))?;
            self.advance();
            let digit = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a') + 10,
                b'A'..=b'F' => u16::from(b - b'A') + 10,
                _ => {
                    return Err(DecimalError::Parse("JSON \\u 转义包含非十六进制字符".into()));
                }
            };
            value = (value << 4) | digit;
        }
        Ok(value)
    }

    fn parse_strict_scale(&mut self) -> DecimalResult<u8> {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.advance();
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(DecimalError::Parse("scale 必须为非负 JSON 整数".into()));
        }
        if matches!(self.peek(), Some(b'.' | b'e' | b'E')) {
            return Err(DecimalError::Parse("scale 不允许小数或科学计数法".into()));
        }
        let slice = self
            .bytes
            .get(start..self.pos)
            .ok_or_else(|| DecimalError::Parse("scale 切片越界".into()))?;
        if slice.len() > 1 && slice.first() == Some(&b'0') {
            return Err(DecimalError::Parse("scale 不允许前导零".into()));
        }
        let text = std::str::from_utf8(slice)
            .map_err(|_| DecimalError::Parse("scale 包含非法字符".into()))?;
        let scale = text
            .parse::<u8>()
            .map_err(|_| DecimalError::Parse(format!("scale 超出 u8 范围: {text}")))?;
        if scale > MAX_SCALE {
            return Err(DecimalError::ScaleOutOfRange { scale, max: MAX_SCALE });
        }
        Ok(scale)
    }
}
