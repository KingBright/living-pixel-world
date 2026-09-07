# Living Pixel World · 0.7 源码候选

Rust 核心的俯视角像素开放世界 RPG。通过不同场景牵引可复用组件，不维护一套脱离正式世界的 Demo 逻辑。

**本轮先实施 0.7 功能，再集中检查。已写入代码并完成文件级检查；编译、Rust 测试、原生启动及玩法验收没有执行成功，也没有启动到编译器。当前环境没有 rustc/cargo，官方工具链获取因 DNS 解析失败未成功。** 本包不是经过实机验收的发行版。详见 [当前状态](docs/SOURCE_STATUS.zh-CN.md)、[证据与限制](docs/VALIDATION.md)。

## 0.7 的使用变化

Q 切换附近目标，单击人物身体或地块选中；E 打开当前对象的操作面板，不再按隐含优先级直接交谈、拾取或开闸。目标使用稳定身份，消失后不会悄悄换成另一个对象。

角色活动由只读投影提供：工作、移动、交谈、休息、避险、等待条件等。玩家与 NPC 使用同一个分层像素身体与姿态采样器；步态依据观测位移而不是“工作意图”。绘制不推进工期、不生成物品、不扣工资。

F1 打开可选河谷手册，依据实际材料、工作单、货运、灌溉和目标证据提出下一步。Y 打开时间与有限等待。**菜单默认暂停**，可在 Y 中切换，或启动时指定 `--live-menus`。关闭菜单只解除菜单暂停，不解除手动暂停或失焦安全暂停。

## 从完整工程启动

在本仓库根目录使用 Rust 1.85.1。以下是待验证命令，不是本次运行成功记录。

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --new --scenario assets/scenarios/river-journey.tsv --seed 42 --size 1024 --radius 0 --save saves/river-v7
```

新河谷配置没有赠送维修木板，需要通过真实购买、采集或生产筹备；完成工程后仍需观察真实面包运输和入库。20～30 分钟是这段体验的设计目标，尚未测量，也不保证自然条件下必定完成。NPC 联系人来自现有居民，没有额外生成剧情演员。

继续保存的世界，去掉 `--new` 和 `--scenario`，保留相同路径：

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --save saves/river-v7
```

**0.7 软件版本仍使用版本 6 存档格式。** 没有修改权威状态字段或 Action 编码，不要求仅因升级表现层而新建世界。旧 0.6 存档的实际跨版本加载仍未运行验证，请保留备份。版本 5 存档仍不兼容，不能更改头部伪装迁移。读取后默认暂停、倍率归 1，旧等待和选中对象不会自动恢复。

既有 `--scenario river-crossing` 和 `--scenario dry-fields` 继续有效，分别适合检查施工/物流和灌溉。没有场景参数时，默认 8000 米的普通世界仍保留。上面的 1024 米场景不是产品规模上限的新定义。

## 键位

| 功能 | 键位 |
|---|---|
| 行走、闪避、近战 | WASD、Shift、空格 |
| 选择对象、查看对象操作 | Q / 单击、E |
| 可选手册、时间与等待 | F1、Y |
| 工程、目标/契约/真实到货日志 | V、J |
| 背包、制作、市场 | I、C、T |
| 采集、物品使用、播种 | G、U、K |
| 地图、帮助 | M、H |
| 手动暂停、单步、模拟倍率 | P、N、等号/减号 |
| 菜单选项、执行、关闭 | 上下、Enter、Esc |
| 保存、读取、回放、当前帧截图 | F5、F9、F6、F12 |

标记目标只给方向和近似距离，不是点击寻路或自动移动。角色需要靠近才能执行有距离限制的操作。输入不会穿过手册、目标提示和等待面板触发背后的世界操作。

### 世界时间

正常运行时，即使玩家不操作，世界仍自动模拟。有限等待逐 tick 推进同一个 Game，可选择固定时间、指定工作单或目标。受伤、饥饿、附近威胁、火灾或危险天气会中断；相关工程阻塞也会说明原因。Esc 取消，保留已经经过的时间。等待不代表睡觉，不自动吃饭，不保证补货和天气变化。

失焦、较长宿主停顿或过大的模拟积压会暂停，回来需要明确恢复；关闭游戏不离线补算。1～16 倍是模拟时间目标倍率，不是实测性能保证。宿主每帧最多请求 64 tick，过多积压会触发安全暂停。

### 字体与语言

关键操作、手册和时间原因支持中英表达，物品、名字、旧领域细节仍有英文。默认尝试读取本机 CJK 字体；可用 `--font /path/to/local-font.ttc`，无合适字体时回退英文，`--english` 强制英文。**不包含、不下载、不分发字体。** `--no-guide` 隐藏开局手册和简短提示，但 F1 仍能打开。

## Agent 和无窗口入口

```sh
cargo run --release --locked --offline -p world_cli -- shell --scenario dry-fields --size 1024 --radius 0
```

```text
targets 12
activity player
guide
offer work objective
work objective
wait-work-safe latest 120
goals
wait-goal-safe watering 120
assert water
verify
```

`target person:ID` 查看一个稳定身份，`activity ID` 查看指定 NPC，`wait-safe 5` 最多推进五游戏分钟。安全等待是同步、有限的当前操作，不是后台任务。中断返回失败及当前 tick；世界不会回滚。旧开发命令 `wait`、`ticks`、`until-goal` 保留原有语义，不自动获得安全中断能力。终端等待输入期间不会自行模拟。

## 集中验收入口

```sh
cargo build --workspace --locked --offline
cargo test --workspace --locked --offline --no-fail-fast
cargo test --release --workspace --locked --offline --no-fail-fast
rustc --edition=2024 tools/validate.rs -o lpw-validate
./lpw-validate --native
```

Windows 执行对应的 `.exe`。已有 `tools/validate.rs` 已扩展，而不是又新增一套验证管线。它记录实际进程状态、stdout/stderr、平台和提交；首次创建 `out/validation`，不会删除旧证据。原生运行需要桌面图形环境；Linux CI 使用 Xvfb。原生第三方锁文件仍未解析，首次真实解析必须审核并提交；已有锁文件不再自动重写。格式检查只检查，不修改测试中的源码。

[0.7 组件与体验边界](docs/V07_PLAYABLE_LOOP.zh-CN.md) · [集中验收矩阵](docs/ACCEPTANCE_V07.zh-CN.md) · [原始需求](docs/REQUIREMENTS.zh-CN.md)

没有新增引擎、第二玩法语言、全局事件总线或通用脚本 DSL。没有宣称完整骨骼美术、全部中文剧情、多路径政治主线、65 km 分层世界或长期生态平衡已经完成。**本轮没有写入 GitHub；本地提交和 bundle 不等于远端更新。**
