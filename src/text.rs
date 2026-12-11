//! `text` 子模块。

// [INPUT]: 依赖 `Decimal` 的定点表示、精度上限与规范化方法。
// [OUTPUT]: 提供 `FromStr`、`Display` 和按当前小数位数输出的方法。
// [POS]: 实现普通十进制文本转换，并声明科学计数法子模块。
// [PROTOCOL]: 变更时更新此头部，然后检查 CLAUDE.md

mod scientific;

use super::{Decimal, DecimalError, DecimalResult, MAX_SCALE};
use std::fmt;
use std::str::FromStr;

/// `i128::MIN` 绝对值（`2^127`）。
const I128_MIN_MAGNITUDE: u128 = i128::MIN.unsigned_abs();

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
