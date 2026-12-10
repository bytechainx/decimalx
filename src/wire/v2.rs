//! Wire v2 严格金额与行情快照结构体定义（[`MoneyWireV2`] / [`TickWireV2`]）。

use super::{StrictString, strict};
use crate::{Currency, Decimal, DecimalError, DecimalResult, Money};
use ::serde::de::{self, Deserializer, MapAccess, Visitor};
use ::serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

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

fn validate_tick_symbol(symbol: &str) -> DecimalResult<()> {
    if symbol.is_empty() || symbol.trim() != symbol {
        return Err(DecimalError::Parse(format!("非法 Tick symbol: {symbol:?}")));
    }
    Ok(())
}
