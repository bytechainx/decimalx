//! [`Decimal`] 的整数转换、`Sum` 迭代求和与可选 `panicking-ops` 运算符实现。
//!
//! 从 `lib.rs` 下沉以保持根模块生产段精简（`MR-STRUCT-007`）；
//! 全部为 [`Decimal`] 的 trait 实现，不改变 crate 公开 API。

use crate::Decimal;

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
