# 变更记录

本仓库从独立 Git 源码版本 `0.1.8` 开始维护，不发布到 crates.io。

## [Unreleased]

## [0.2.1] - 2026-12-24

### 新增

- 可选 `serde_str` 序列化支持，以及纯文本科学计数法与舍入解析。
- `wire::strict`、v2 严格结构体，以及 `checked_neg`、`checked_rem`、`checked_sum` 受检算术入口。

### 修复

- 修复 wire 整数兼容边界。

### 变更

- 拆分十进制运算、舍入与 wire 序列化模块，并同步 `kernel` 依赖基线及 CI 模板。

### 测试

- 新增 Feature 040 SHA-256 绑定跨语言黄金向量回归测试（`tests/fixtures/type-vectors.json` 与 `tests/golden_type_vectors.rs`），验证全部 71 组 `decimalx` 适用向量。

## [0.2.0] - 2026-11-17

### 移除

- **破坏性变更**：删除 `DecimalLimits`（`MAX_SCALE` / `TECH_MAX_POW10_EXP` 的重复常量入口）。
- **破坏性变更**：删除 `Decimal::is_within_limits` 与 `Decimal::validate`（构造后恒真/恒 `Ok` 的冗余自检）。
- **破坏性变更**：删除 `Currency::is_valid` 与 `Currency::validate`（同上，私有字段不变量保证恒真）。
- **破坏性变更**：删除 `Money::validate`；`Money::try_new` 改为恒成功的 `Money::new`（`amount`/`currency` 类型已各自保证合法，原 `Result` 不可能为 `Err`）。
- **破坏性变更**：删除 `Decimal::from_str_exact`（`FromStr`/`parse` 的别名）。
- **破坏性变更**：删除 `Decimal::div` 别名，统一使用 `checked_div`。

### 变更

- `kernel` 依赖由 `path = "../kernel"` 改为 Git 依赖（`rev = 2b4e8422`，与 workspace lock 对齐）；只克隆本仓即可构建，CI 不再检出兄弟仓。

## [0.1.9] - 2026-11-15

- 将本体角色登记为 `kernel`，与 Feature 008 冻结名册一致；公开 API 不变。
- 将 `kernel` 依赖声明对齐 `0.5.0`（时间面迁出）。

## [0.1.8] - 2026-09-23 — bytechainx 初始迁移

### 说明

- 从 `xhyper.rs` 迁移 decimalx 实现、测试、示例和基准代码，保留 crate 版本、API 与 wire 结构。
- 将原工作区共享的 wire fixture 纳入仓库，保持测试可独立运行。
- `panicking-ops` 仍默认关闭。
