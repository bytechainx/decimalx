# decimalx

`decimalx` 提供精确十进制数和货币值对象。使用 Rust 2024，最低 Rust 版本为 1.88，依赖 `kernel` 和 `serde`。

- [src/](src/CLAUDE.md) 提供十进制类型、运算、文本转换和序列化。
- `tests/` 验证公开 API、精度、溢出边界和序列化协议。
- `benches/` 测量十进制运算热路径。
- `examples/` 演示十进制构造、运算和序列化。
- `docs/` 说明公开 API、序列化协议和语义契约。
- `Cargo.toml` 声明 crate 元数据、依赖、feature 和 Lint。
- `scripts/` 提供 Node.js 验证回执脚本。
- [.github/](.github/CLAUDE.md) 提供 GitHub 主线的 PR 模板。
- [.gitlab/](.gitlab/CLAUDE.md) 定义本仓的 Rust 验证作业。
- [.gitlab-ci.yml](.gitlab-ci.yml) 引入固定版本的共享模板和本仓作业。
