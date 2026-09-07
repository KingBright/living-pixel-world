# v0.5 provenance update

Developed in this chat from the mounted complete v0.4 bundle, commit `9a86f1fe12f48f50e92b17e6a0877fb2801988a6` and tree `fe9c35d9d326d62ba1f0c4e0117df222f0f6917f`, with the v0.4 source ZIP retained for comparison. This work does not use the incomplete remote PR as its source baseline.

The original DESIGN, REQUIREMENTS and catalog files remain byte-identical. Historical v0.4 README, source status, validation, save format and plan are archived. New source, tests, scene TSV, documentation and CI inputs are authored locally. Current evidence is in `verification/source_checks_v0_5.json` and `docs/VALIDATION.md`.

No Rust compiler is available in the authoring environment. Toolchain retrieval did not succeed, so no native or Rust test result is claimed. File/structure checks and eventual ZIP/bundle restoration checks are separate from runtime verification. No actual game screenshots were produced. No font files or executable authoring scripts in another language were added.

This turn did not write to GitHub, change repository visibility, merge PRs or alter Library files. Local commit/bundle delivery does not resolve the previous remote partial-import status.

---

# v0.4 provenance update

This version was developed from the mounted full v0.3 conversation source archive and local Git baseline `fc901ec46723188501778e2c0264d8bac947b2ee`, not from the partial remote import. Original DESIGN and REQUIREMENTS files are retained byte-for-byte. The v0.3 README/status/validation records are archived as historical documents. No other GitHub branch was modified and no v0.4 source was pushed in this turn.

The sections below describe earlier artifact history, not current runtime validation.

# 本版来源与边界

本版以当前对话提供的 `living_pixel_world_m1a_candidate.zip` 为输入，在工作副本中扩展到 0.3.0。输入包 SHA-256：`00332b5421975984750f65e13a9a2e943f66bb0924c0561ae19f3f460f4cfce3`。

原始 `docs/DESIGN.md`、`docs/REQUIREMENTS.zh-CN.md`、`docs/CONTENT_SCHEMA.md` 与 RON 样例保持原内容。M1a 来源说明、README、计划和验证记录单独归档到 `docs/archive/m1a/`。新实现实际加载 TSV 内容，历史 RON 不冒充可执行管线。

新源码、数据和文档在本次环境写入；没有执行 Rust 工具链，没有运行窗口，没有生成实际游戏截图，也没有写入 Library 或 GitHub。CLI 场景文件与测试函数都是待执行源码，不是测试结果。

原生窗口 API 参考 minifb 0.28.0 的官方 docs.rs 文档；可选音频使用 rodio 0.20.1 的接口。直接依赖固定版本，不代表传递依赖已解析或原生构建已验证。系统字体没有作为资产加入。工作区不包含作者侧文件生成脚本或第二核心语言的实现。
