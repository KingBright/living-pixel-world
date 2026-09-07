# Living Pixel World · 0.5 可复用施工系统源码候选

Rust 核心的俯视角像素开放世界 RPG。程序生成、权威模拟、原生客户端和 Agent 命令共用同一份世界状态。本轮用断桥、干燥农田两个初始场景牵引可复用系统，而不是为每张地图写一套游戏逻辑。

**状态：本次已修改源码、编写用例并执行文件/结构检查，但没有执行 Rust 编译、Rust 测试、原生窗口或跨平台验收。** 不能把本包当作已可运行的发行版。详见 [当前状态](docs/SOURCE_STATUS.zh-CN.md) 和 [验证记录](docs/VALIDATION.md)。没有推送本轮代码到 GitHub。

原始设计和需求保留在 `docs/DESIGN.md`、`docs/REQUIREMENTS.zh-CN.md`，本轮不削减完整游戏的目标。客户端继续使用 Rust/minifb，没有改用 Godot，也没有引入 Python、JavaScript、Lua 或 GDScript 玩法。

## 本轮的可复用能力

`WorkSpec → WorkPreview → 材料托管 → 玩家/NPC 劳动 → 领域效果 → 完成收据`。

- 施工前查询地点、用料、缺口、工期和失败原因；提交时重新校验，不把过期预览当成授权。
- 原有 `Build`、`RepairRoad` 入口也走工作单；场景之外的普通世界同样可用。
- 七种建造、道路修复、局部灌溉共用开始、暂停、恢复、取消、退款和存档逻辑。
- 玩家手动工作或付钱雇用真实 NPC。工人仍使用原有需求和寻路，不传送、不额外生成普通工坊工资。
- 材料在完成时消耗。未完成取消可以取回全部材料，已经赚取的工资不退款；背包满时，退款继续由工作单保管。
- 桥修复只恢复交通，市场必须等待实际货物抵达。`logistics` 显示在途货物与真实到货收据。
- 灌溉组件只把所在 64×64 m 区域已有的地表水转入土壤，受水源、容量、启停条件约束，不创造降雨。
- 场景 TSV 只配置新世界。普通世界、内置场景和自定义配置使用同一个 Game、Action、快照和回放。

详见 [组件职责、状态机与边界](docs/REUSABLE_WORK.zh-CN.md)。这不是完整的灾害模拟、通用任务规划器或已验收的第一小时体验。

## 原生入口

在项目根目录，使用工具链文件指定的 Rust 1.85.1。以下是待执行入口，不是已经运行成功的记录。

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --new --scenario river-crossing --seed 42 --size 1024 --radius 0 --save saves/river-v5
```

第二个场景使用不同的存档路径：

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --new --scenario dry-fields --seed 42 --size 1024 --radius 0 --save saves/fields-v5
```

第三个配置示例复用农田建造，无须注册新的场景系统：

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --new --scenario assets/scenarios/community-garden.tsv --seed 42 --size 1024 --radius 0 --save saves/garden-v5
```

不传 `--scenario` 就是普通世界；默认尺寸仍为 8000 m，示例选 1024 m 便于迭代，不代表缩小产品目标。不同种子可能没有满足配置的工作站点或可走出生点，工厂会报告错误，不暗中替换世界。

**0.5 的运行时和存档版本为 5，不读取 0.4 的版本 4 存档，没有迁移工具。** 新世界使用新路径。`--new` 遇到已有 `.slot0` 或 `.slot1` 会拒绝，不覆盖已有世界。再次进入已创建世界时，去掉 `--new` 和 `--scenario`：

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --save saves/river-v5
```

窗口逻辑 framebuffer 为 960×540；`--scale2` 使用两倍窗口，可选 `--features audio`。客户端直接依赖 minifb 0.28.0，可选 rodio 0.20.1。**原生传递依赖锁文件仍未生成**，首次构建需要解析依赖。Linux 需要相应窗口开发库，可选音频需要 ALSA。三平台工作流已写入但未执行。

## 操作

| 操作 | 按键 |
|---|---|
| 连续移动 / 近战 / 闪避 | WASD / Space / Shift |
| 交互 / 采集 | E / G |
| **工程面板：目标、材料、进度、雇工、暂停/退款** | **V** |
| 菜单选择 / 执行 / 关闭 | 上下 / Enter / Esc |
| 背包 / 制作 / 市场 / 契约 / 地图 / 帮助 | I / C / T / J / M / H |
| 议事会 / 使用与修理 / 播种 / 勘查 | O / U / K / L |
| 建造模式 / 类型 / 位置 | B / 1 至 7 / 左键 |
| 暂停 / 单步 / 倍速 | P / N / `=` 和 `-` |
| 保存 / 加载 / 回放 / BMP | F5 / F9 / F6 / F12 |

打开 V，选择 `START` 行并 Enter 开工；未满足条件显示 `BLOCKED` 和原因。工期用游戏分钟显示。玩家需在工地附近，不移动、不休息、不战斗。非零移动输入会暂停手动工作，回来后在 V 选择对应工作单恢复。NPC 雇用还需要靠近健康的成年当地居民，且有工资预算。

世界在未暂停且窗口激活时自动推进。**打开普通菜单不自动暂停世界**；角色停止移动但已开始的手工作业可以继续。切出窗口会暂停，回来按 P 恢复。终端模式只在显式 `ticks` 或 `wait` 后推进。没有关闭游戏后的离线补算。中文 UI、完整新手引导与点击寻路尚未完成。

## CLI、Agent 与共享查询

```sh
cargo run --release --locked --offline -p world_cli -- shell --scenario river-crossing --size 1024 --radius 0
```

```text
scenario
preview objective
work objective
ticks 120
project latest
work pause latest
work resume latest
wait 8
work-receipts
logistics
verify
save saves/river-cli-v5
record out/river-cli.lpwr
```

`preview`、`project(s)`、`work-receipts`、`waterworks`、`logistics` 返回结构化 JSON；这些查询不修改世界。`latest` 只是 CLI 便利选择器，录制仍保存实际稳定工作单 ID。回放从完整起始快照运行，包含场景配置、托管、工资、进度和设施状态。

## 验证入口

```sh
cargo fmt --all
cargo test --workspace --locked --offline
cargo clippy --workspace --all-targets --locked --offline
cargo run --release --locked --offline -p world_cli -- run examples/bridge-work.lpw --scenario river-crossing --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- run examples/irrigation-work.lpw --scenario dry-fields --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- run examples/work-refund.lpw --scenario dry-fields --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- replay out/bridge-work.lpwr
```

场景文件是验收输入，不是通过记录。完整世界的自然天气、生态和人物需求未冻结，脚本等待时间也不是完成保证；确定性用例中另有明确的受控夹具。优先处理编译和小规模行为验证，再运行完整自然条件场景和长期模拟。

## 工程布局与范围

根目录九个 crate 保留本地/std-only依赖。`world_runtime` 是权威状态，`world_view` 是只读软件像素表现，`world_cli` 是命令接口；`apps/world_client` 是独立 Cargo workspace 的原生宿主。M1a 的 `simulation` 与 `world_headless` 继续作为专项回归夹具，不是与客户端同时运行的另一套世界。

0.3 的内容基线和 0.4 的地质、人口、公民政治、主题对话、物品用途及异步写盘均保留。本轮主要在既有 crate 内建立边界，没有用空 crate 扩大模块数量。65 km 分层流式世界、成熟像素骨骼动画、完整文化政治、完整物理化学和正式中文体验仍未完成。
