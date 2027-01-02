# decimalx

`decimalx` 提供精确十进制、货币、价格和数量值对象，以及带溢出检查的算术操作。

| 项目 | 值 |
| --- | --- |
| 版本 | `0.2.0` |
| Rust | Edition 2024，MSRV 1.88 |
| 许可 | MIT |
| 发布 | 仅从 Git 源码消费，不发布到 crates.io |

## 获取源码

`kernel` 是可选的 Git 依赖（`rev` 与 workspace `crates.lock.json` 登记 SHA 对齐），由默认启用的 `kernel-interop` feature 引入。

消费方使用 Git 依赖：

```toml
[dependencies]
decimalx = { version = "0.2.0", git = "https://github.com/bytechainx/decimalx.git", rev = "<DECIMALX_SHA>" }
```

## `kernel-interop` 迁移

`kernel-interop` 是过渡 feature，提供从 `DecimalError` 到 `kernel::XError` 的 `From` 转换，将错误归类为 `Invalid`，并将原始 `DecimalError` 保留为错误来源。该 feature 将在下一个不兼容版本中移除。下游应改用 `map_err` 或显式转换函数，保留错误分类和 `source` 链。下游可以在 `decimalx` 依赖声明中设置 `default-features = false`，提前验证迁移结果。

## 主要类型

- `Decimal`：精确十进制值，最多 18 位小数。
- `Currency`、`Money`：货币与金额值对象。
- `Price`、`Qty`、`Ratio`：价格、数量和比例 newtype。
- `RoundingStrategy`：Floor、Ceiling、HalfUp、HalfDown、HalfEven。

资金路径使用 `checked_add`、`checked_sub`、`checked_mul`、`checked_div` 和 `checked_rescale`。`panicking-ops` 默认关闭；不使用 `f32` 或 `f64` 表示金额。

## 验证

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
