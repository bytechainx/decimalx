#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    reason = "基准测试允许直接断言与异常中止"
)]
//! decimalx 热路径：checked 四则。
use std::hint::black_box;
use std::time::Instant;

use decimalx::{Decimal, RoundingStrategy};

fn iters() -> u32 {
    if std::env::args().any(|a| a == "--quick") { 5_000 } else { 500_000 }
}

fn main() {
    let count = iters();
    let lhs = Decimal::new(123_456_789, 4);
    let rhs = Decimal::new(987_654_321, 6);
    for _ in 0..count.min(50) {
        let _ = black_box(lhs.checked_add(rhs));
    }
    let start = Instant::now();
    let mut acc = 0i128;
    for _ in 0..count {
        let sum = lhs.checked_add(rhs).expect("add");
        let diff = sum.checked_sub(rhs).expect("sub");
        let prod = diff.checked_mul(rhs).expect("mul");
        let quot = prod.checked_div(rhs, RoundingStrategy::HalfEven).expect("div");
        acc = acc.wrapping_add(quot.mantissa());
        black_box(quot);
    }
    let elapsed = start.elapsed();
    #[expect(clippy::print_stdout, reason = "基准测试需要向标准输出打印耗时统计")]
    {
        println!(
            "bench_decimalx_ops: iters={count} total={elapsed:?} per_iter={:?} acc={}",
            elapsed / count,
            black_box(acc)
        );
    }
}
