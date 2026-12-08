//! 舍入策略与定点商余舍入内核（ADR-006）。
//!
//! 从 `lib.rs` 下沉以保持根模块生产段精简（`MR-STRUCT-007`）；
//! [`RoundingStrategy`] 由根模块原样再导出。

use crate::{DecimalError, DecimalResult};
use std::cmp::Ordering;

/// 舍入策略（ADR-006）。
#[expect(clippy::exhaustive_enums, reason = "五种标准舍入策略的封闭枚举，调用方需穷尽匹配")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoundingStrategy {
    /// 向 −∞ 取整
    Floor,
    /// 向 +∞ 取整
    Ceiling,
    /// 四舍五入（恰好一半时远离零）
    HalfUp,
    /// 五舍六入（恰好一半时趋向零）
    HalfDown,
    /// 银行家舍入（恰好一半时趋向偶数）
    HalfEven,
}

/// 对向零截断的 `(q, r)` 按策略舍入；`r` 为余数（与 Rust `%` 同号于被除数）。
///
/// 中点判定用 `2·|r| ? |d|`，避免 `abs_d/2` 在奇数分母上把非中点当成中点。
pub(crate) fn apply_rounding(
    q: i128,
    r: i128,
    d: i128,
    strategy: RoundingStrategy,
) -> DecimalResult<i128> {
    if r == 0 {
        return Ok(q);
    }
    // 真值符号为负 ⟺ 被除数与除数异号。Rust 中 r 与被除数同号。
    let neg = (r < 0) ^ (d < 0);

    let abs_r = r.unsigned_abs();
    let abs_d = d.unsigned_abs();
    // 比较 2·|r| 与 |d|；防止 u128 乘法溢出（|r| > u128::MAX/2）
    let cmp_half = match abs_r.checked_mul(2) {
        Some(two_r) => two_r.cmp(&abs_d),
        None => Ordering::Greater,
    };

    let round_away = match strategy {
        RoundingStrategy::Floor => neg,
        RoundingStrategy::Ceiling => !neg,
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
    if neg {
        q.checked_sub(1).ok_or(DecimalError::RoundingOverflow)
    } else {
        q.checked_add(1).ok_or(DecimalError::RoundingOverflow)
    }
}
