//! `Decimal` 的字符串解析与规范化展示实现。

use super::{
    Decimal, DecimalError, DecimalResult, MAX_PARSE_INPUT_BYTES, MAX_SCALE, RoundingStrategy,
};
use std::cmp::Ordering;
use std::fmt;
use std::str::FromStr;

/// 科学计数法指数绝对值上限（防 OOM / CPU DoS；远超 `i128` 与 `MAX_SCALE` 可表示范围）。
const MAX_SCIENTIFIC_EXPONENT: i64 = 10_000;

/// `i128` 十进制表示的最大位数（`170141183460469231731687303715884105728` 共 39 位）。
const MAX_I128_DECIMAL_DIGITS: usize = 39;

/// `i128::MIN` 绝对值（`2^127`）。
const I128_MIN_MAGNITUDE: u128 = i128::MIN.unsigned_abs();

/// 解析符号（避免布尔形参，显式表达正负语义）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sign {
    Positive,
    Negative,
}

/// 纯文本科学计数法拆解后的规范中间表示。
///
/// 非零时满足：`value = sign * sig_digits * 10^pow10`，
/// 且 `sig_digits` 非空、无前导零、无尾随零。
enum ParsedScientific {
    Zero,
    NonZero { sign: Sign, sig_digits: Vec<u8>, pow10: i64 },
}

impl Decimal {
    /// 按当前 `self.scale` 格式化为十进制字符串（保留尾随小数零，如 `Decimal::new(595010, 2)` → `"5950.10"`）。
    ///
    /// 与 [`fmt::Display`] 的区别：`Display` 会先 [`Decimal::normalize`] 去尾零，
    /// 而本方法保留当前 `scale` 的全部小数位。
    #[must_use]
    pub fn to_fixed_string(self) -> String {
        if self.scale == 0 {
            return self.mantissa.to_string();
        }

        let neg = self.mantissa < 0;
        let abs = self.mantissa.unsigned_abs();
        if let Some(divisor) = 10u128.checked_pow(u32::from(self.scale)) {
            let int_part = abs / divisor;
            let frac_part = abs % divisor;
            let width = usize::from(self.scale);
            return if neg {
                format!("-{int_part}.{frac_part:0width$}")
            } else {
                format!("{int_part}.{frac_part:0width$}")
            };
        }

        // 不变量：self.scale <= MAX_SCALE (18) 保证 10^scale 恒落入 u128；此分支仅作无 panic 兜底。
        self.mantissa.to_string()
    }

    /// 纯文本解析十进制或科学计数法字符串（无损路径，绝不隐式舍入，零 `f32`/`f64` 运算）。
    ///
    /// 支持格式：`[+-]?(\d+(\.\d*)?|\.\d+)([eE][+-]?\d+)?`（允许首尾空白，禁止 `NaN`/`Inf`）。
    ///
    /// - 输入超过 [`MAX_PARSE_INPUT_BYTES`] 或指数绝对值越界时立即返回 [`DecimalError::Parse`]。
    /// - 展开十进制指数后，先移除无意义尾随小数零再校验 `scale <= MAX_SCALE`；零值不受指数溢出影响。
    /// - 有效小数位超过 [`MAX_SCALE`] 返回 [`DecimalError::ScaleOutOfRange`]（超过 `u8::MAX` 时返回 [`DecimalError::Parse`]）。
    /// - 整数或尾数超出 `i128` 范围返回 [`DecimalError::MantissaOverflow`]。
    ///
    /// # Errors
    ///
    /// 当输入超长、语法非法、小数位越界或尾数溢出时返回对应的 [`DecimalError`]。
    pub fn from_scientific_str(s: &str) -> DecimalResult<Self> {
        match parse_scientific_components(s)? {
            ParsedScientific::Zero => Ok(Self::ZERO),
            ParsedScientific::NonZero { sign, sig_digits, pow10 } => {
                build_exact_decimal(sign, &sig_digits, pow10)
            }
        }
    }

    /// 纯文本解析十进制或科学计数法字符串，并在有效小数位超过 `target_max_scale` 时按显式
    /// [`RoundingStrategy`] 执行精确十进制舍入（零浮点运算）。
    ///
    /// - `target_max_scale > MAX_SCALE` 立即返回 [`DecimalError::ScaleOutOfRange`]。
    /// - 输入超过 [`MAX_PARSE_INPUT_BYTES`] 或指数绝对值越界时返回 [`DecimalError::Parse`]。
    /// - 若展开去尾零后有效小数位 `<= target_max_scale`，等价于无损解析（不强行补零也不丢精度）。
    /// - 若展开后有效小数位 `> target_max_scale`，直接基于原始 ASCII 数字串切分保留位与舍弃位，
    ///   按 `strategy` 精确判定进位（支持任意长尾随非零位检测）。
    ///
    /// # Errors
    ///
    /// 当 `target_max_scale > MAX_SCALE`、输入超长或非法、或尾数/舍入溢出时返回对应的 [`DecimalError`]。
    pub fn from_str_rounded(
        s: &str,
        target_max_scale: u8,
        strategy: RoundingStrategy,
    ) -> DecimalResult<Self> {
        if target_max_scale > MAX_SCALE {
            return Err(DecimalError::ScaleOutOfRange { scale: target_max_scale, max: MAX_SCALE });
        }

        let ParsedScientific::NonZero { sign, sig_digits, pow10 } = parse_scientific_components(s)?
        else {
            return Ok(Self::ZERO);
        };

        let neg_target = -i64::from(target_max_scale);
        if pow10 >= neg_target {
            return build_exact_decimal(sign, &sig_digits, pow10);
        }

        // 需要舍弃的十进制低位个数（恒 >= 1）
        let drop_count = neg_target
            .checked_sub(pow10)
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(|| DecimalError::Parse(format!("指数计算溢出: {}", s.trim())))?;

        let (q, cmp_half) = match drop_count.cmp(&sig_digits.len()) {
            Ordering::Greater => (0i128, Ordering::Less),
            Ordering::Equal => (0i128, compare_dropped_against_half(&sig_digits)),
            Ordering::Less => {
                let keep_len = sig_digits.len() - drop_count;
                let Some((kept, dropped)) = sig_digits.split_at_checked(keep_len) else {
                    return Err(DecimalError::Parse(format!("非法十进制: {}", s.trim())));
                };
                let q_abs = digits_to_u128(kept)?;
                let q_signed = signed_mantissa(sign, q_abs)?;
                (q_signed, compare_dropped_against_half(dropped))
            }
        };

        let rounded = apply_nonzero_remainder_rounding(q, sign, cmp_half, strategy)?;
        Ok(Self { mantissa: rounded, scale: target_max_scale })
    }
}

fn parse_scientific_components(s: &str) -> DecimalResult<ParsedScientific> {
    if s.len() > MAX_PARSE_INPUT_BYTES {
        return Err(DecimalError::Parse(format!(
            "输入长度 {} 超过上限 {}",
            s.len(),
            MAX_PARSE_INPUT_BYTES
        )));
    }

    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Err(DecimalError::Parse("空字符串".into()));
    }

    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "nan" | "+nan" | "-nan" | "inf" | "+inf" | "-inf" | "infinity" | "+infinity" | "-infinity"
    ) {
        return Err(DecimalError::Parse("不允许 NaN/Inf".into()));
    }

    let (sign, body) = if let Some(rest) = trimmed.strip_prefix('-') {
        (Sign::Negative, rest)
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (Sign::Positive, rest)
    } else {
        (Sign::Positive, trimmed)
    };

    if body.is_empty() {
        return Err(DecimalError::Parse(format!("非法十进制: {trimmed}")));
    }

    let (mantissa_part, exponent) = match body.bytes().position(|b| matches!(b, b'e' | b'E')) {
        Some(idx) => {
            let Some((m_part, e_with_prefix)) = body.split_at_checked(idx) else {
                return Err(DecimalError::Parse(format!("非法十进制: {trimmed}")));
            };
            let Some(exp_raw) = e_with_prefix.get(1..) else {
                return Err(DecimalError::Parse(format!("非法十进制: {trimmed}")));
            };
            let exp = parse_exponent(exp_raw, trimmed)?;
            (m_part, exp)
        }
        None => (body, 0),
    };

    if mantissa_part.is_empty() || mantissa_part.bytes().filter(|&b| b == b'.').count() > 1 {
        return Err(DecimalError::Parse(format!("非法十进制: {trimmed}")));
    }

    let (int_part, frac_part) = match mantissa_part.split_once('.') {
        Some((i, f)) => (i, f),
        None => (mantissa_part, ""),
    };

    if int_part.is_empty() && frac_part.is_empty() {
        return Err(DecimalError::Parse(format!("非法十进制: {trimmed}")));
    }
    if !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(DecimalError::Parse(format!("非法十进制: {trimmed}")));
    }

    let mut raw_digits = Vec::with_capacity(int_part.len() + frac_part.len());
    raw_digits.extend_from_slice(int_part.as_bytes());
    raw_digits.extend_from_slice(frac_part.as_bytes());

    let Some(first_nz) = raw_digits.iter().position(|&b| b != b'0') else {
        return Ok(ParsedScientific::Zero);
    };
    let Some(last_nz) = raw_digits.iter().rposition(|&b| b != b'0') else {
        return Ok(ParsedScientific::Zero);
    };
    let Some(sig_slice) = raw_digits.get(first_nz..=last_nz) else {
        return Ok(ParsedScientific::Zero);
    };

    let trailing_zeros = raw_digits.len().saturating_sub(last_nz + 1);
    let frac_len = i64::try_from(frac_part.len())
        .map_err(|_| DecimalError::Parse(format!("小数位数超出范围: {trimmed}")))?;
    let tz = i64::try_from(trailing_zeros)
        .map_err(|_| DecimalError::Parse(format!("尾随零位数超出范围: {trimmed}")))?;
    let pow10 = exponent
        .checked_sub(frac_len)
        .and_then(|v| v.checked_add(tz))
        .ok_or_else(|| DecimalError::Parse(format!("指数计算溢出: {trimmed}")))?;

    Ok(ParsedScientific::NonZero { sign, sig_digits: sig_slice.to_vec(), pow10 })
}

fn parse_exponent(exp_raw: &str, original: &str) -> DecimalResult<i64> {
    let (exp_sign, exp_digits) = if let Some(rest) = exp_raw.strip_prefix('-') {
        (Sign::Negative, rest)
    } else if let Some(rest) = exp_raw.strip_prefix('+') {
        (Sign::Positive, rest)
    } else {
        (Sign::Positive, exp_raw)
    };

    if exp_digits.is_empty() || !exp_digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(DecimalError::Parse(format!("非法科学计数法指数: {original}")));
    }

    let nonzero = exp_digits.trim_start_matches('0');
    if nonzero.is_empty() {
        return Ok(0);
    }

    let magnitude =
        nonzero.parse::<i64>().ok().filter(|&v| v <= MAX_SCIENTIFIC_EXPONENT).ok_or_else(|| {
            DecimalError::Parse(format!("科学计数法指数超出允许范围: {original}"))
        })?;

    Ok(match exp_sign {
        Sign::Positive => magnitude,
        Sign::Negative => -magnitude,
    })
}

fn digits_to_u128(digits: &[u8]) -> DecimalResult<u128> {
    let mut acc: u128 = 0;
    for &b in digits {
        let digit = u128::from(b.saturating_sub(b'0'));
        acc = acc
            .checked_mul(10)
            .and_then(|v| v.checked_add(digit))
            .ok_or(DecimalError::MantissaOverflow)?;
    }
    Ok(acc)
}

fn signed_mantissa(sign: Sign, magnitude: u128) -> DecimalResult<i128> {
    match sign {
        Sign::Negative => {
            if magnitude == I128_MIN_MAGNITUDE {
                Ok(i128::MIN)
            } else {
                let positive: i128 =
                    magnitude.try_into().map_err(|_| DecimalError::MantissaOverflow)?;
                Ok(-positive)
            }
        }
        Sign::Positive => magnitude.try_into().map_err(|_| DecimalError::MantissaOverflow),
    }
}

fn build_exact_decimal(sign: Sign, sig_digits: &[u8], pow10: i64) -> DecimalResult<Decimal> {
    if pow10 >= 0 {
        let shift = usize::try_from(pow10).map_err(|_| DecimalError::MantissaOverflow)?;
        if sig_digits.len().saturating_add(shift) > MAX_I128_DECIMAL_DIGITS {
            return Err(DecimalError::MantissaOverflow);
        }
        let base = digits_to_u128(sig_digits)?;
        let shift_u32 = u32::try_from(shift).map_err(|_| DecimalError::MantissaOverflow)?;
        let factor = 10u128.checked_pow(shift_u32).ok_or(DecimalError::MantissaOverflow)?;
        let magnitude = base.checked_mul(factor).ok_or(DecimalError::MantissaOverflow)?;
        let mantissa = signed_mantissa(sign, magnitude)?;
        return Ok(Decimal { mantissa, scale: 0 });
    }

    let needed_scale = pow10.unsigned_abs();
    if needed_scale > u64::from(MAX_SCALE) {
        if let Ok(scale_u8) = u8::try_from(needed_scale) {
            return Err(DecimalError::ScaleOutOfRange { scale: scale_u8, max: MAX_SCALE });
        }
        return Err(DecimalError::Parse(format!(
            "小数位数 {needed_scale} 超过可表示范围 {}",
            u8::MAX
        )));
    }

    let scale = u8::try_from(needed_scale).map_err(|_| {
        DecimalError::Parse(format!("小数位数 {needed_scale} 超过可表示范围 {}", u8::MAX))
    })?;
    let magnitude = digits_to_u128(sig_digits)?;
    let mantissa = signed_mantissa(sign, magnitude)?;
    Ok(Decimal { mantissa, scale })
}

fn compare_dropped_against_half(dropped: &[u8]) -> Ordering {
    let Some((&first_byte, tail)) = dropped.split_first() else {
        return Ordering::Less;
    };
    let first_digit = first_byte.saturating_sub(b'0');
    match first_digit.cmp(&5) {
        Ordering::Less => Ordering::Less,
        Ordering::Greater => Ordering::Greater,
        Ordering::Equal => {
            if tail.iter().any(|&b| b != b'0') {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        }
    }
}

fn apply_nonzero_remainder_rounding(
    q: i128,
    sign: Sign,
    cmp_half: Ordering,
    strategy: RoundingStrategy,
) -> DecimalResult<i128> {
    let is_negative = sign == Sign::Negative;
    let round_away = match strategy {
        RoundingStrategy::Floor => is_negative,
        RoundingStrategy::Ceiling => !is_negative,
        RoundingStrategy::HalfUp => matches!(cmp_half, Ordering::Greater | Ordering::Equal),
        RoundingStrategy::HalfDown => matches!(cmp_half, Ordering::Greater),
        RoundingStrategy::HalfEven => match cmp_half {
            Ordering::Greater => true,
            Ordering::Equal => q % 2 != 0,
            Ordering::Less => false,
        },
    };

    if !round_away {
        return Ok(q);
    }

    match sign {
        Sign::Negative => q.checked_sub(1).ok_or(DecimalError::RoundingOverflow),
        Sign::Positive => q.checked_add(1).ok_or(DecimalError::RoundingOverflow),
    }
}

impl FromStr for Decimal {
    type Err = DecimalError;

    /// 解析十进制字符串（如 `"100"` / `"100.5"` / `"-1.25"`）。
    ///
    /// 禁止 `NaN` / `Inf` 等非有限表示；非法输入返回 [`DecimalError`]。
    fn from_str(s: &str) -> DecimalResult<Self> {
        let s = s.trim();
        if s.is_empty() {
            return Err(DecimalError::Parse("空字符串".into()));
        }

        let lower = s.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "nan" | "inf" | "+inf" | "-inf" | "infinity" | "+infinity" | "-infinity"
        ) {
            return Err(DecimalError::Parse("不允许 NaN/Inf".into()));
        }

        let (negative, body) = if let Some(rest) = s.strip_prefix('-') {
            (true, rest)
        } else if let Some(rest) = s.strip_prefix('+') {
            (false, rest)
        } else {
            (false, s)
        };

        if body.is_empty() {
            return Err(DecimalError::Parse(format!("非法十进制: {s}")));
        }

        if body.bytes().filter(|&b| b == b'.').count() > 1 {
            return Err(DecimalError::Parse(format!("非法十进制: {s}")));
        }

        let (int_part, frac_part) = match body.split_once('.') {
            Some((i, f)) => (i, f),
            None => (body, ""),
        };

        if int_part.is_empty() && frac_part.is_empty() {
            return Err(DecimalError::Parse(format!("非法十进制: {s}")));
        }
        if !int_part.is_empty() && !int_part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(DecimalError::Parse(format!("非法十进制: {s}")));
        }
        if !frac_part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(DecimalError::Parse(format!("非法十进制: {s}")));
        }

        let fraction_len = frac_part.len();
        let scale = u8::try_from(fraction_len).map_err(|_| {
            DecimalError::Parse(format!("小数位数 {fraction_len} 超过可表示范围 {}", u8::MAX))
        })?;
        if scale > MAX_SCALE {
            return Err(DecimalError::ScaleOutOfRange { scale, max: MAX_SCALE });
        }

        let digits = if int_part.is_empty() {
            frac_part.to_string()
        } else if frac_part.is_empty() {
            int_part.to_string()
        } else {
            format!("{int_part}{frac_part}")
        };

        let magnitude: u128 = if digits.is_empty() || digits.bytes().all(|b| b == b'0') {
            0
        } else {
            digits.parse::<u128>().map_err(|_| DecimalError::MantissaOverflow)?
        };

        let mantissa = if negative {
            if magnitude == I128_MIN_MAGNITUDE {
                i128::MIN
            } else {
                let positive: i128 =
                    magnitude.try_into().map_err(|_| DecimalError::MantissaOverflow)?;
                -positive
            }
        } else {
            magnitude.try_into().map_err(|_| DecimalError::MantissaOverflow)?
        };

        Decimal { mantissa, scale }.finish()
    }
}

impl fmt::Display for Decimal {
    /// 规范化展示：去掉无意义尾随小数零；纯整数不带小数点。
    ///
    /// 例：`100.0` → `"100"`，`10.50` → `"10.5"`，`0.00` → `"0"`。
    #[expect(
        clippy::expect_used,
        reason = "n.scale <= MAX_SCALE 保证 10 的幂可由 u128 表示，不变量成立不会触发 panic"
    )]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let n = self.normalize();
        if n.scale == 0 {
            return write!(f, "{}", n.mantissa);
        }

        let neg = n.mantissa < 0;
        let abs = n.mantissa.unsigned_abs();
        // 不变量：scale ≤ MAX_SCALE 时 10^scale 可装入 u128
        let divisor = 10u128
            .checked_pow(u32::from(n.scale))
            // PANIC: n.scale 受 MAX_SCALE 限制，10 的该次幂可由 u128 表示。
            .expect("scale <= MAX_SCALE 保证 10 的幂可由 u128 表示");
        let int_part = abs / divisor;
        let frac_part = abs % divisor;
        let width = usize::from(n.scale);
        if neg {
            write!(f, "-{int_part}.{frac_part:0width$}")
        } else {
            write!(f, "{int_part}.{frac_part:0width$}")
        }
    }
}
