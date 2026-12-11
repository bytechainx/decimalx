//! `ops` 子模块。

// [INPUT]: 依赖 `Decimal` 的定点表示和 `rounding` 的舍入规则。
// [OUTPUT]: 提供受检运算、整数转换、迭代求和与可选运算符。
// [POS]: 实现 `Decimal` 的算术与整数互操作。
// [PROTOCOL]: 变更时更新此头部，然后检查 CLAUDE.md

use crate::rounding::apply_rounding;
use crate::{Decimal, DecimalError, DecimalResult, MAX_SCALE, RoundingStrategy};

impl Decimal {
    /// 加减法：scale 对齐到较大值；溢出返回 `Err`（ADR-006 `checked_add`）。
    ///
    /// # Errors
    ///
    /// 当 scale 对齐或 mantissa 相加超出 `i128` 表示范围时返回 [`DecimalError`]。
    pub fn checked_add(self, rhs: Decimal) -> DecimalResult<Decimal> {
        let scale = self.scale.max(rhs.scale);
        let a = self.try_align_scale(scale)?;
        let b = rhs.try_align_scale(scale)?;
        let mantissa =
            a.mantissa.checked_add(b.mantissa).ok_or(DecimalError::RepresentationOverflow)?;
        Decimal { mantissa, scale }.finish()
    }

    /// 减法：scale 对齐到较大值；溢出返回 `Err`（ADR-006 `checked_sub`）。
    ///
    /// # Errors
    ///
    /// 当 scale 对齐或 mantissa 相减超出 `i128` 表示范围时返回 [`DecimalError`]。
    pub fn checked_sub(self, rhs: Decimal) -> DecimalResult<Decimal> {
        let scale = self.scale.max(rhs.scale);
        let a = self.try_align_scale(scale)?;
        let b = rhs.try_align_scale(scale)?;
        let mantissa =
            a.mantissa.checked_sub(b.mantissa).ok_or(DecimalError::RepresentationOverflow)?;
        Decimal { mantissa, scale }.finish()
    }

    /// 乘法：mantissa 相乘、scale 相加；溢出返回 `Err`。
    ///
    /// # Errors
    ///
    /// 当 mantissa 乘法溢出或规范化后的结果 scale 超出 [`MAX_SCALE`] 时返回 [`DecimalError`]。
    pub fn checked_mul(self, rhs: Decimal) -> DecimalResult<Decimal> {
        let mantissa =
            self.mantissa.checked_mul(rhs.mantissa).ok_or(DecimalError::MantissaOverflow)?;
        let scale = self
            .scale
            .checked_add(rhs.scale)
            .ok_or(DecimalError::ScaleOutOfRange { scale: u8::MAX, max: MAX_SCALE })?;
        Decimal { mantissa, scale }.finish()
    }

    /// 取反：`mantissa` 取相反数、`scale` 不变；`i128::MIN` 溢出时返回 `None`。
    #[must_use]
    pub fn checked_neg(self) -> Option<Self> {
        self.mantissa.checked_neg().map(|mantissa| Self { mantissa, scale: self.scale })
    }

    /// 求余：scale 对齐到较大值后做截断求余（余数与被除数同号）；除零或溢出返回 `Err`。
    ///
    /// # Errors
    ///
    /// 当除数为零或对齐/求余发生溢出时返回对应的 [`DecimalError`]。
    pub fn checked_rem(self, rhs: Self) -> DecimalResult<Self> {
        if rhs.mantissa == 0 {
            return Err(DecimalError::DivisionByZero);
        }
        let scale = self.scale.max(rhs.scale);
        let a = self.try_align_scale(scale)?;
        let b = rhs.try_align_scale(scale)?;
        let mantissa = a.mantissa.checked_rem(b.mantissa).ok_or(DecimalError::MantissaOverflow)?;
        Self { mantissa, scale }.finish()
    }

    /// 受检迭代求和：依次调用 [`Self::checked_add`]，空迭代器返回 [`Self::ZERO`]，任一步溢出返回 `Err`。
    ///
    /// # Errors
    ///
    /// 当累加过程任一步发生溢出时返回 [`DecimalError::MantissaOverflow`]。
    pub fn checked_sum<I: IntoIterator<Item = Self>>(iter: I) -> DecimalResult<Self> {
        let mut acc = Self::ZERO;
        for item in iter {
            acc = acc.checked_add(item)?;
        }
        Ok(acc)
    }

    /// 除法：必须显式指定舍入策略（ADR-006 `checked_div`）。
    ///
    /// 结果 scale = `max(self.scale, other.scale)`。
    /// 数值：`round(m1 * 10^(s_r - s1 + s2) / m2)`，等价于对齐双方后再按目标 scale 定点除。
    ///
    /// # Errors
    ///
    /// 当除数为零、中间值或舍入溢出时返回 [`DecimalError`]。
    pub fn checked_div(self, other: Decimal, strategy: RoundingStrategy) -> DecimalResult<Decimal> {
        if other.mantissa == 0 {
            return Err(DecimalError::DivisionByZero);
        }
        // 双方 scale ≤ MAX_SCALE ⇒ target_scale ≤ MAX_SCALE
        let target_scale = self.scale.max(other.scale);
        // exp = (target_scale - self.scale) + other.scale ≥ 0
        let exp = u32::from(target_scale - self.scale) + u32::from(other.scale);
        let factor = Self::pow10(exp).ok_or(DecimalError::RepresentationOverflow)?;
        let numerator = self.mantissa.checked_mul(factor).ok_or(DecimalError::MantissaOverflow)?;
        let denominator = other.mantissa;
        let q = numerator.checked_div(denominator).ok_or(DecimalError::MantissaOverflow)?;
        let r = numerator.checked_rem(denominator).ok_or(DecimalError::MantissaOverflow)?;
        let rounded = apply_rounding(q, r, denominator, strategy)?;
        Decimal { mantissa: rounded, scale: target_scale }.finish()
    }
}

/// 有符号整数 → `Decimal`（`scale = 0`）。`iN` 均落在 `i128` 内，恒成功。
macro_rules! impl_from_signed {
    ($($t:ty),+ $(,)?) => {$(
        impl From<$t> for Decimal {
            #[inline]
            fn from(value: $t) -> Self {
                Self { mantissa: i128::from(value), scale: 0 }
            }
        }
    )+};
}

/// 无符号整数 → `Decimal`（`scale = 0`）。`uN`（`N≤64`）均落在 `i128` 内，恒成功。
macro_rules! impl_from_unsigned {
    ($($t:ty),+ $(,)?) => {$(
        impl From<$t> for Decimal {
            #[inline]
            fn from(value: $t) -> Self {
                Self { mantissa: i128::from(value), scale: 0 }
            }
        }
    )+};
}

impl_from_signed!(i8, i16, i32, i64);
impl_from_unsigned!(u8, u16, u32, u64);

impl From<i128> for Decimal {
    /// 整数转十进制（`scale = 0`）；`i128` 即 mantissa 表示范围，恒成功。
    #[inline]
    fn from(value: i128) -> Self {
        Self { mantissa: value, scale: 0 }
    }
}

impl From<isize> for Decimal {
    /// 整数转十进制（`scale = 0`）。本仓库目标平台 `isize` 宽度 ≤ 64，恒可装入 `i128`。
    #[inline]
    #[expect(clippy::expect_used, reason = "目标平台 isize 宽度不超过 64 位，向 i128 转换恒成立")]
    fn from(value: isize) -> Self {
        // PANIC: 当前 Rust 目标平台的 isize 不宽于 i128；若目标 ABI 改变须重新验证。
        Self { mantissa: i128::try_from(value).expect("isize 超出 i128 表示范围"), scale: 0 }
    }
}

impl From<usize> for Decimal {
    /// 整数转十进制（`scale = 0`）。本仓库目标平台 `usize` 宽度 ≤ 64，恒可装入 `i128`。
    ///
    /// 消费侧常见：`Decimal::from(slice.len())`。
    #[inline]
    #[expect(clippy::expect_used, reason = "目标平台 usize 宽度不超过 64 位，向 i128 转换恒成立")]
    fn from(value: usize) -> Self {
        // PANIC: 当前 Rust 目标平台的 usize 不宽于 i128；若目标 ABI 改变须重新验证。
        Self { mantissa: i128::try_from(value).expect("usize 超出 i128 表示范围"), scale: 0 }
    }
}

// ---------------------------------------------------------------------------
// Sum（迭代求和；溢出 panic —— 对齐 panicking-ops 语义，非资金 checked 路径）
// ---------------------------------------------------------------------------

/// 迭代求和：内部走 [`Decimal::checked_add`]。
///
/// **溢出时 panic**（与 feature `panicking-ops` 的 `+` 一致）。
/// 生产资金路径请用 `fold` + [`Decimal::checked_add`] 显式处理错误。
///
/// 供分析域 / 测试侧 `iter.sum::<Decimal>()` 机械迁移。
impl std::iter::Sum for Decimal {
    #[expect(
        clippy::expect_used,
        reason = "对齐 panicking-ops 语义的求和 trait，溢出 fail-fast；生产资金路径应改用 checked_add"
    )]
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        // PANIC: 该标准 trait 保持显式 fail-fast 求和语义；资金路径应使用 checked_add。
        iter.fold(Self::ZERO, |acc, x| acc.checked_add(x).expect("十进制求和溢出"))
    }
}

/// 引用迭代求和（`iter.copied().sum()` / `iter.sum()` on `&Decimal`）。
impl<'a> std::iter::Sum<&'a Decimal> for Decimal {
    #[expect(
        clippy::expect_used,
        reason = "对齐 panicking-ops 语义的求和 trait，溢出 fail-fast；生产资金路径应改用 checked_add"
    )]
    fn sum<I: Iterator<Item = &'a Decimal>>(iter: I) -> Self {
        // PANIC: 该标准 trait 保持显式 fail-fast 求和语义；资金路径应使用 checked_add。
        iter.fold(Self::ZERO, |acc, x| acc.checked_add(*x).expect("十进制求和溢出"))
    }
}

// ---------------------------------------------------------------------------
// panicking 运算符（feature = "panicking-ops"；默认关闭）
// ---------------------------------------------------------------------------

/// 加法运算符：内部走 [`Decimal::checked_add`]。
///
/// **仅在 feature `panicking-ops` 下可用。生产资金路径必须用 [`Decimal::checked_add`]。**
///
/// # Panics
///
/// scale 对齐或 mantissa 加法溢出时 panic（含 `MAX_SCALE` 越界）。
#[cfg(feature = "panicking-ops")]
impl std::ops::Add for Decimal {
    type Output = Decimal;
    #[expect(
        clippy::expect_used,
        reason = "panicking-ops 特性下显式采用溢出 fail-fast 语义；生产资金路径应改用 checked_add"
    )]
    fn add(self, other: Decimal) -> Decimal {
        // PANIC: 此 feature 运算符明确采用溢出即失败语义；资金路径应使用 checked_add。
        self.checked_add(other).expect("十进制加法溢出")
    }
}

/// 减法运算符：内部走 [`Decimal::checked_sub`]。
///
/// **仅在 feature `panicking-ops` 下可用。生产资金路径必须用 [`Decimal::checked_sub`]。**
///
/// # Panics
///
/// scale 对齐或 mantissa 减法溢出时 panic（含 `MAX_SCALE` 越界）。
#[cfg(feature = "panicking-ops")]
impl std::ops::Sub for Decimal {
    type Output = Decimal;
    #[expect(
        clippy::expect_used,
        reason = "panicking-ops 特性下显式采用溢出 fail-fast 语义；生产资金路径应改用 checked_sub"
    )]
    fn sub(self, other: Decimal) -> Decimal {
        // PANIC: 此 feature 运算符明确采用溢出即失败语义；资金路径应使用 checked_sub。
        self.checked_sub(other).expect("十进制减法溢出")
    }
}

/// 乘法运算符：内部走 [`Decimal::checked_mul`]。
///
/// **仅在 feature `panicking-ops` 下可用。生产资金路径必须用 [`Decimal::checked_mul`]。**
///
/// # Panics
///
/// mantissa 相乘、scale 相加溢出或结果 `scale > MAX_SCALE` 时 panic。
#[cfg(feature = "panicking-ops")]
impl std::ops::Mul for Decimal {
    type Output = Decimal;
    #[expect(
        clippy::expect_used,
        reason = "panicking-ops 特性下显式采用溢出 fail-fast 语义；生产资金路径应改用 checked_mul"
    )]
    fn mul(self, other: Decimal) -> Decimal {
        // PANIC: 此 feature 运算符明确采用溢出即失败语义；资金路径应使用 checked_mul。
        self.checked_mul(other).expect("十进制乘法溢出")
    }
}
