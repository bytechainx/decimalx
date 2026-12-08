# decimalx 公开 API

**Package**：`decimalx` · **角色**：十进制 / Money  
**生产层级**：L1 Internal Ready

## 公开消费面

### 常量与边界

| 符号 | 说明 |
|------|------|
| `MAX_SCALE` | `18` |
| `MAX_PARSE_INPUT_BYTES` | `1024`（科学计数法与舍入解析输入上限） |
| `TECH_MAX_POW10_EXP` | `38` |
| `WIRE_SCHEMA_VERSION` | `1`（Decimal/Money/Currency JSON shape） |

### Decimal

| 符号 | 说明 |
|------|------|
| `Decimal::new` / `try_new` / `ZERO` | 构造（`try_new` 生产推荐） |
| `mantissa` / `scale` | 查询 |
| `checked_add` / `checked_sub` / `checked_mul` / `checked_div` | 四则 |
| `rescale` / `checked_rescale` / `normalize` | 缩位与规范化 |
| `cmp_value` / `eq_value` | 数值比较 |
| `FromStr` / `Display` / `to_fixed_string` | 规范文本往返与保留当前 `scale` 定标输出 |
| `from_scientific_str` / `from_str_rounded` | 零浮点纯文本科学计数法解析与显式舍入解析 |
| `serde_str` / `serde_str_option` / `serde_str_fixed`（及 `serde::{str, str_option, str_fixed}`） | Opt-in 十进制字符串 `serde` 适配模块（拒绝 JSON 数字） |
| `+` / `-` / `*` | panicking 运算符；**仅** feature `panicking-ops`（默认关闭；资金路径禁用） |
| serde `{mantissa, scale}` | wire v1；反序列化强制 `scale ≤ MAX_SCALE` |

### 舍入与错误

| 符号 | 说明 |
|------|------|
| `RoundingStrategy` | `Floor` · `Ceiling` · `HalfUp` · `HalfDown` · `HalfEven` |
| `DecimalError` | `ScaleOutOfRange` · `MantissaOverflow` · `DivisionByZero` · `RoundingOverflow` · `RepresentationOverflow` · `Parse` · `InvalidCurrency` |
| `DecimalError::kind` | → `DecimalErrorKind` |
| `DecimalResult<T>` | `Result<T, DecimalError>` |
| `From<DecimalError> for kernel::XError` | → `ErrorKind::Invalid` |

`RoundingOverflow`：**INV-DEC-10 合同闭合**。公开枚举变体保留用于 `kind()`/Display/`XError` 映射；生产路径（`checked_div`/`checked_rescale`）在可达输入上不可达。测试可直接构造变体验证分类。

### Newtypes

| 类型 | 方法 |
|------|------|
| `Price` / `Qty` / `Ratio` | `new` · `as_decimal` · `into_inner` |
| `Currency` | `try_new` · `as_str` · `as_bytes` · `FromStr` |
| `Money` | `new` · `amount` · `currency` |

## 最小用法

```rust
use decimalx::{Currency, Decimal, Money, RoundingStrategy};

let a = Decimal::new(10, 0);
let b = Decimal::new(3, 0);
let q = a.checked_div(b, RoundingStrategy::HalfEven).unwrap();
let ccy = Currency::try_new(*b"USD").unwrap();
let m = Money::new(a, ccy);
assert_eq!(m.currency().as_str(), "USD");
let _ = q;
```

```bash
cargo run -p decimalx --example decimalx_basic
```

## 覆盖

`tests/public_api_surface.rs` + `entry_checked_ops` / `oracle_diff` / `boundary_matrix` / `adversarial_serde` / `proptest_ops`。  
API 棘轮：[`tests/public_api_surface.rs`](../tests/public_api_surface.rs)（本仓公开消费面测试；原 `docs/api-baselines/decimalx.txt` 不存在）。  
Wire 边界：见 [WIRE.md](./WIRE.md)。
