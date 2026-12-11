# src/

上级为 [decimalx](../CLAUDE.md)。

- `lib.rs` 定义 `Decimal`、构造不变量和公开入口，内含单元测试。
- `error.rs` 定义错误类型及其到 `kernel` 错误的转换。
- `ops.rs` 实现受检运算、整数转换、求和与可选的运算符。
- `rounding.rs` 定义舍入策略并计算商的舍入结果。
- `serde_str.rs` 将十进制值转为规范或保留尾零的字符串。
- `serde_wire.rs` 实现 `Decimal` 的默认 `serde` 字段格式。
- `text.rs` 实现普通十进制解析与显示，声明科学计数法子模块。
- `types.rs` 定义 `Money`、`Currency`、`Price`、`Qty` 和 `Ratio`。
- `wire.rs` 声明 wire 版本并公开协议类型。
- [text/](text/CLAUDE.md) 实现科学计数法的精确或舍入解析。
- `wire/` 实现严格 JSON 解析与 v2 交换类型。

`[PROTOCOL]: 变更时更新此头部，然后检查 CLAUDE.md`
