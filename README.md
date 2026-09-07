# Living Pixel World · 0.6 源码候选

Rust 核心的俯视角像素开放世界 RPG。用不同可玩场景牵引正式游戏的可复用交互、施工、资源、经济和结果观察组件，而不是维护另一套 Demo 逻辑。

**当前没有完成构建或运行验收。编写环境没有 rustc/cargo，执行门槛被阻塞。没有可执行发行版、通过的 Rust 测试或真实游戏截图。** 先阅读 [实现与验收状态](docs/SOURCE_STATUS.zh-CN.md)，不要把本 README 的操作说明当作已通过实机验证。

## 与 0.5 相比

施工、采集与买卖通过 `Game::interaction_preview` 解释当前条件，提交时重新校验。`offer` 与原生菜单使用同一查询，缺料、缺钱、缺工具、距离和冷却等原因不只存在于 UI。

新增持久化目标观察器：工程完成、真实到货、灌溉设施实际转水、原有契约结算分别是不同事实。修好桥不代表货到了，湿润的土壤也不代表灌溉设施转过水。目标只观察，不人为兑现演出结果。

J 查看目标和契约，V 管理工程，G 采集，T 买卖。加入常驻操作和暂停提示。关键操作有中文提示，宿主从本机读取 CJK 字体；没有分发字体，也没有完成全内容翻译。模拟与游戏运行代码仍全部使用 Rust。

## 第一道门：真实构建与测试

在项目根目录，使用固定的 Rust 1.85.1 工具链执行：

```sh
cargo build --workspace --locked --offline
cargo test --workspace --locked --offline --no-fail-fast
cargo fmt --all
cargo clippy --workspace --all-targets --locked --offline
```

这些命令在本次环境没有启动到 Rust 程序，实际阻塞记录见 [validation](docs/VALIDATION.md)。根工作区只使用本地依赖；原生宿主独立工作区仍依赖 minifb、可选 rodio，本次加入 fontdue 0.9.3。原生传递依赖锁文件必须在真实构建环境解析并审核，不伪造锁文件校验值。

## 原生试玩入口

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --new --scenario dry-fields --seed 42 --size 1024 --radius 0 --save saves/fields-v6
```

断桥场景改为 `--scenario river-crossing --save saves/river-v6`。场景使用小世界方便诊断；没有场景时默认世界仍为 8000 米。继续已有世界时去掉 `--new` 与 `--scenario`，保持 `--save` 路径。版本 5 存档不能由版本 6 直接读取，不要覆盖旧存档。

| 操作 | 键位 |
|---|---|
| 按住移动 | WASD；菜单关闭且未暂停时生效 |
| 附近交互、采集 | E、G |
| 工程与目标日志 | V、J |
| 市场、背包、制作 | T、I、C |
| 菜单选择、提交、关闭 | 上下、Enter、Esc |
| 暂停、单步、倍率 | P、N、等号/减号 |
| 保存、读取、回放、截图 | F5、F9、F6、F12 |

世界未暂停时自动运行，包括打开普通菜单时。切换应用会暂停，回来按 P 恢复；关闭游戏没有离线补算。鼠标点击不是寻路行走。

中文提示默认仅在加载到支持中文的本地字体时启用。可传 `--font /path/to/local-font.ttc`，也可用 `--english`。没有字体时使用英文，不会下载字体。F12 保存当前实际帧缓冲，而非重新生成一帧无字体画面。

## 观察结果与 Agent 接口

```sh
cargo run --release --locked --offline -p world_cli -- shell --scenario dry-fields --size 1024 --radius 0
```

```text
goals
offer work objective
work objective
until-goal work 20
until-goal watering 30
goals
assert goals
verify
save out/fields-v6
record out/fields-v6.lpwr
```

`offer buy 0 bread 1` 或 `offer gather water 1` 只查询，不执行操作。`until-goal` 第二个数字是允许推进的游戏分钟上限；达不到就明确失败，世界保留已经推进的时间。CLI 等待输入时不自动推进时间。

自然场景试验：

```sh
cargo run --release --locked --offline -p world_cli -- run examples/bridge-outcomes.lpw --scenario river-crossing --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- run examples/irrigation-outcomes.lpw --scenario dry-fields --size 1024 --radius 0
```

自然场景不冻结天气，也不保证一定调度面包货运。其成功与耗时仍待运行；失败应调研真实库存、采购资金、工人/天气、道路与在途货物，而不是跳过条件设置目标成功。

## 运行证据工具

```sh
rustc --edition=2024 tools/validate.rs -o lpw-validate
./lpw-validate
# 包含原生依赖和窗口，要求可用桌面或 Xvfb：
./lpw-validate --native
```

工具要求新的 `out/validation` 目录，保留 stdout、stderr、退出码及每项报告，连续尝试每个门槛。格式不一致也会报失败；先审核 `cargo fmt --all` 的结果。第二次运行前自行归档旧证据，不会自动删掉旧报告。

也可单独执行有限帧原生检查：

```sh
cargo run --manifest-path apps/world_client/Cargo.toml -- --smoke out/native-v6 --size 1024 --radius 0
```

这会真正创建窗口，使用合成宿主输入调用原有操作，再写截图和报告。它不是玩家体验测试，也不注入物理键盘事件。没有运行时不会存在成功报告。本次未生成这些截图。

## 架构与范围

九个本地 crate 和一个独立原生客户端保持不变。新增模块职责见 [交互与结果设计](docs/INTERACTION_OUTCOMES.zh-CN.md)。之前的 [施工组件](docs/REUSABLE_WORK.zh-CN.md)、[人口与自治](docs/LIVING_SYSTEMS.zh-CN.md) 文档保留其历史版本标记。

[原始需求](docs/REQUIREMENTS.zh-CN.md) 和 [完整设计](docs/DESIGN.md) 未缩减。所有新增能力目前是源码候选；首个正式可玩版本必须先完成构建、行为与窗口验收。GitHub 远端的部分上传状态未在本轮修复。
