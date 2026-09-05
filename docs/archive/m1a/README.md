# Living Pixel World

以 Rust 为唯一核心语言的俯视角 2D 像素风开放世界 RPG。

**当前交付：M1a 源码候选，版本 0.2.0。不是完整 M1，也不是已经可玩的 RPG。**

此版本在原 M0 上补入可审计的水量输运、命令、回放和诊断工具。当前环境没有 Rust 工具链，尚未完成 Rust 编译、原生测试或运行。仓库中的 37 个测试是已编写的测试，不是已通过的测试。详见 [验证记录](docs/VALIDATION.md)。

## 需求保持不变

地形、水文、天气、生态、聚落、生产贸易和 NPC 故事属于同一个因果系统。玩家没有固定职业。完整首个可玩切片仍是 8×8 km 流域、六类生物群系、四季、一城四村、24 种植物、12 种动物、80 种基础商品、40 个配方、150 名持久化 NPC、10 个故事锚点及系统任务；完整目标包括战斗、对话、采集、交易和长期稳定性测试。

[原设计全文](docs/DESIGN.md) 保留不动；[需求基线](docs/REQUIREMENTS.zh-CN.md) 区分产品要求与可以调整的工程参数。

## 本次新增或修正

| 部分 | 源码中的实现 | 尚不具备 |
|---|---|---|
| 基础状态 | 固定整数时钟、元组分域随机数、顺序稳定哈希、负坐标区块定位 | 跨平台原生结果比对 |
| 水文 | 10 Hz 双阶段四邻域通量、跨区块输运、整数水量账本 | 动量、波浪、地下水、侵蚀、开放边界 |
| 区域排水 | Priority-flood、洼地溢流水位、无环下游图、汇流累积 | 排水图与细粒度地形/水量的耦合 |
| 操作 | 定量降雨、蒸发、注水、地形编辑，失败前置校验 | 自主天气、施工经济和能量账本 |
| 回放 | 版本化 seed + 有序命令日志、校验、大小/工作量限制 | 快照、快速长档载入、版本迁移 |
| 诊断 | CLI 场景检查、交互式终端、状态 JSON、BMP 导出 | 游戏窗口、角色移动、正式像素美术 |

原 M0 的“推进时钟”不再是唯一行为；`terrain` 和运河场景均接入实际水量更新。海面水深现在与 `elevation_dm` 使用一致基准，水深从 `u16` 扩为 `u32`。该变更影响世界结果，因此模拟版本提升到 2。

## 构建与检查

以下是待在有 Rust 工具链的环境中执行的命令，不是本次已成功执行的记录。`rust-toolchain.toml` 将 CI 工具链固定为 1.85.1；当前依赖全部来自本 workspace，没有 crates.io 依赖。

```sh
cargo fmt --all
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo run --release --locked -p world_headless -- check
```

`check` 在验证关闸、开闸、水量守恒和回放后才会输出成功标记。任一检查失败都会以非零退出码退出。

### 交互式水文检查器

```sh
cargo run --release --locked -p world_headless -- shell 42
```

进入终端后逐行输入：

```text
status
inspect 64 32
gate open
tick 600
inspect 64 32
rain 10
tick 120
status
map trial-01.bmp
save trial-01.lpw
load trial-01.lpw
quit
```

坐标单位为米，水深命令单位为毫米，`ground X Y DM` 的高度单位为分米。每格面积为 1 m²，所以每毫米水深对应 1 升水。运河是跨两个区块的手工测试夹具，不是程序生成的完整游戏关卡。

### 场景、地形和区域排水图

```sh
cargo run --release --locked -p world_headless -- demo run-001
cargo run --release --locked -p world_headless -- terrain 42
cargo run --release --locked -p world_headless -- atlas 42 atlas-001.bmp
cargo run --release --locked -p world_headless -- replay run-001/canal.lpw
```

`demo` 的预期输出包括开闸前后 BMP、命令日志和状态 JSON。`atlas` 对 8 km 区域做 32 m 间距采样，展示虚拟排水面与汇流代理量，**不代表已经生成 8×8 km 的完整细粒度游戏世界**。BMP 只是诊断图，不是最终像素画面。

所有文件使用 `create_new`，已有文件不会被覆盖。重复运行时使用新的输出名称。文件写入不是跨文件事务；磁盘错误可能留下不完整的新文件，需要检查后删除。

## 工程边界

```text
world_headless -> simulation -> hydrology -> world_model -> sim_core
                         \-> worldgen -----^
```

权威模拟不依赖窗口、渲染帧率、系统时钟或脚本运行时。未来客户端负责把输入转为命令，并把世界状态转为画面。当前区块实现是 AoS，即密集数组中的 tile 记录；并非已经完成 SoA 或 ECS 优化。

当前仅激活预先指定的最多 25 个区块。缺失区块是封闭边界，不会自动加载、运行或吞掉边界水。这不等于已经实现大世界流式加载与远场模拟。原设计的更大活跃半径仍是后续性能预算问题，未改成产品限制。

水量求解器是可审计的整数松弛模型，**不是浅水方程求解器**。它没有速度场；每条边按水头差的八分之一以及两端预算提交通量。存在小于 8 mm 的水头死区、少于 4 mm 的薄层滞留以及近存储上限的量化滞留。

Rain/Evaporate 是外部受控源汇。蒸发的水进入输出账本，没有模拟为大气水汽。改变地面不会凭空增加水，但尚未核算土方、能量或施工成本。

日志按模拟版本检查，FNV 校验只检查复现/偶发损坏，不提供加密或身份认证。载入默认最多 60,000 ticks、100,000,000 估算工作单元、25 个区块、10,000 条命令及 2 MiB 文件。实际允许的时长还受区块数和命令数影响。CLI 保存前检查默认回放预算，超限会拒绝；库调用者可以指定自己的载入预算。生产存档必须先补快照，不能拿重放整个历史冒充即时读档。

## 下一步与交付门槛

先在目标仓库 CI 编译、格式化并运行测试，处理真实失败，再把这一候选标为通过。随后补原生像素客户端与玩家交互，再做区域水文和流式边界耦合。只有客户端、模拟、存档与验收场景一起成立，才关闭完整 M1。

[实施计划](docs/IMPLEMENTATION_PLAN.zh-CN.md) · [验证记录](docs/VALIDATION.md) · [来源记录](docs/PROVENANCE.md)
