# 来源与变更边界

用户提供分享地址：

`https://chatgpt.com/share/6a9ba3c6-f3a4-83e8-821d-6c7fae8f3496?ogimg=plain`

访问只得到《开发开放世界RPG》标题，没有得到正文。需求依据来自用户文件库中实际找到并读取的 `DESIGN(1).md`、`CONTENT_SCHEMA.md`，实现起点来自 `living_pixel_world_m0.zip`。本次明确要求 Rust 是唯一核心语言。

原始压缩包 SHA-256：

`8c0091b99386f389c7e4f07ffef13df173be23b0aec754660b1a5a718fc1c66d`

原 `DESIGN(1).md` SHA-256：

`6a5eac785a53d5e5439b1b262e3c5e75d6a1b227e022c4eba27a35c3cf15721b`

仓库保留的 `docs/DESIGN.md` 与该设计文件逐字节一致。原 `CONTENT_SCHEMA.md` 和 RON 内容示例也保留；它们仍是路线图与示例，没有被冒充为完整内容编译器。

本次仅修改开发环境中的副本。用户 Library 原文件和 GitHub 仓库没有被修改。工作区不含访问令牌、模型权重、第三方私有代码或生成的假运行截图。

包内版本变化为 M0 的 0.1.0 到 M1a 候选 0.2.0，模拟语义版本为 2。水深字段与随机组合方式变化会改变状态结果，不承诺读取不存在的旧格式存档。`Cargo.lock` 按六个仅本地依赖的 crate 写入，仍需 Cargo 原生验证。
