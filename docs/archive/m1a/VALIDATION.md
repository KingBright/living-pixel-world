# 验证记录

版本：0.2.0，模拟语义版本 2。日期：2026-09-05。

## 原生验证状态

| 检查 | 本次状态 |
|---|---|
| `rustc` / `cargo` / `rustfmt` | 当前环境不存在这些工具 |
| Rust 编译与类型/借用检查 | 未执行 |
| `cargo test --workspace --locked` | 未执行；已编写 37 个测试 |
| Rustfmt 格式化 | 未执行 |
| Clippy | 未执行 |
| `world_headless check/demo/shell/atlas` | 未运行 |
| Linux / macOS / Windows CI | 工作流已编写，未推送、未执行 |
| 游戏客户端视觉/操作验收 | 客户端尚未实现，不适用 |
| GitHub commit / PR | 未创建；当前连接未返回可访问仓库，目标仓库尚未明确 |

所以本包是**待原生验证的源码候选**，不是通过 CI 的发布版本，也没有附带声称来自 Rust 运行的截图、存档或测试成功日志。代码可能仍有类型、借用、格式、lint、性能或运行期问题，必须由实际工具运行发现并修复。

## 已做的检查

人工检查原 M0 与变更源码的状态边界、单位、整数上限、更新顺序、解析预算和错误返回路径。检查 workspace manifest 与本地依赖，统计测试声明，保留来源文件哈希。静态文件检查结果见 `verification/static_checks.json`；它不是 Rust 语法或编译器检查。

此外在独立 Python 参考实现中执行算法级检查。参考实现运行在开发环境外部辅助流程中，不是游戏运行时、生产工具链或第二套核心；源码包不引入 Python 依赖。以下结果**不能证明 Rust 实现已经正确编译或运行**。

| 参考检查 | 执行内容 | 结果 |
|---|---|---|
| 整数水量通量 | 200 个随机网格，4,000 次更新，包含零水量、薄层及 `u32::MAX` 邻域 | 每步总量不变、所有水深在 u32 范围 |
| 运河 | 关闸 20 次水文更新，再开闸 100 次水文更新 | 最终总量 160,000 升，下游 4,760 升 |
| 区域排水 | 200 个随机网格，与独立 minimax Dijkstra 溢流水位结果比较 | 水位一致，下游无环，出口累计径流守恒 |

参考随机种子：`0x4c505732`。水量参考模型对每条边计算 `min(abs(head_a-head_b)/8, source/4, remaining_target_capacity/4)` 并汇总到第二阶段。排水 oracle 独立使用重复松弛的 minimax 最短路，而不是仅重复同一个 visited-on-discovery 流程。机器可读摘要见 `verification/reference_checks.json`。

## 已编写的 Rust 测试范围

`sim_core` 6 个：固定哈希向量、流式哈希、随机调用顺序、元组 XOR 退化回归、调度、时钟溢出。

`world_model` 5 个：负坐标映射、单位换算、区块插入顺序、渲染 revision 不进入权威哈希、移除区块。

`worldgen` 9 个：同种子、不同种子、接缝、直接 tile 查询、海面基准，以及洼地溢流、平地无环、汇流守恒、非法尺寸。

`hydrology` 5 个：跨区块通量、重复步守恒、无水/等水位静止、缺失区块封闭、最大存储范围。

`simulation` 10 个：水闸闭环、源汇账本、错误操作不变更、步长分批一致、同 tick 命令顺序回放、损坏/截断/版本文件拒绝、回放预算、区块顺序与重复、时钟哈希、零 tick 全图命令不能绕过预算。

`world_headless` 2 个：BMP 头部/像素顺序/行填充和非法尺寸。

运河原生测试包含 4,760 升参考值，真正的结果仍需 Rust 执行来核对。

## 待目标仓库执行

```sh
cargo fmt --all
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo run --release --locked -p world_headless -- check
cargo run --release --locked -p world_headless -- terrain 42
cargo run --release --locked -p world_headless -- demo ci-output
cargo run --release --locked -p world_headless -- atlas 42 ci-atlas.bmp
```

CI 中格式化操作会产生供审阅的 patch，不会自动提交到仓库。需要把该 patch 合入开发分支，再建立格式不变检查。严格 clippy 或编译若失败，应先修复，不能将检查删除以获得绿色状态。

CI 的 compare-platforms 作业会逐字节比较三平台运河状态 JSON 和日志文件；该作业尚未执行。单平台确定性测试不等于跨平台验证。当前没有帧率、吞吐、内存或长期运行实测，不能把原设计预算写成已达到的性能。
