# Living Pixel World · 0.4 源码候选

Rust 核心的俯视角像素开放世界 RPG。地形、水文、天气、生态、生产、贸易、NPC 与玩家命令共用 `world_runtime::Game`，原生客户端和 Agent CLI 不另建一套模拟。

**本版源码已继续实现和整合，但尚未编译、运行 Rust 测试或启动窗口。** 105 个测试是已写入的用例数量，不是通过数量。完整范围与限制见 [源码状态](docs/SOURCE_STATUS.zh-CN.md)、[0.4 系统说明](docs/LIVING_SYSTEMS.zh-CN.md) 和 [验证记录](docs/VALIDATION.md)。

## 0.4 新内容

有限分类型矿藏与共享开采、勘查；家庭出生与成年、遗产与迁居；公民登记、阵营、选举、玩家政策；有状态对话与赠礼；浇水、施肥、播种、治疗、装备维修与有限燃料照明；单请求异步存档写盘与写锁。命令、快照、哈希和回放一同扩展。

原始需求仍保留在 `docs/REQUIREMENTS.zh-CN.md` 与 `docs/DESIGN.md`，没有通过缩减目标宣布完成。65 km 分层异步大世界、完整文明演化、成熟美术动画和中文 UI 等尚未完成。

## 原生入口

使用项目固定的 Rust 1.85.1 工具链，在仓库根目录：

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --new --seed 42 --size 8000 --save saves/valley-v4
```

后续继续同一个世界时，省略 `--new`：

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --save saves/valley-v4
```

**请使用新的 v4 存档路径。** 本版不能读取 0.3 保存状态，并拒绝覆盖检测到的旧版本保存槽。没有存档迁移器。保留旧 `.slot0`、`.slot1`，不要直接修改文件头版本。

客户端是 Rust + minifb 的 960×540 软件像素视图，可选 `--scale2`。`--features audio` 启用 Rust 程序化环境音与 rodio。原生第三方依赖尚未解析出锁文件，首次构建需要联网获取依赖。Linux 图形依赖 X11/XWayland 及开发库，音频还需要 ALSA；这些构建条件与三平台支持均尚未在本次执行验收。

## 操作

| 键位 | 功能 |
|---|---|
| WASD / Space / Shift / 右键 | 移动、近战、闪避、射箭 |
| E / G | 交互与主题对话、采集 |
| I / C / T / J / M / H | 背包、制作、交易、契约、地图、帮助 |
| O / U / K / L | 议会、物品用途与维修、播种、勘查 |
| B / 1 至 7 / 左键 | 建造模式、选择结构、放置或检查目标 |
| 上下 / Enter / Tab | 菜单选择、执行、买卖或存取切换 |
| R / P / N / 加减键 | 休息、暂停、单步、时间倍率 |
| F5 / F9 / F6 / F12 | 异步保存、加载、导出回放、导出当前 BMP |

F5 捕获快照后先显示待确认，工作线程返回成功才显示保存代数。F9、检查点和正常退出等待此前保存完成。每个存档基址有排他 `.lock` 文件，避免两个写入者交错更新。崩溃后的残留锁需要确认没有进程仍在使用后才能处理。

## CLI 与 Agent

根 workspace 只有九个本地依赖包，可在工具链已经安装后离线构建：

```sh
cargo run --release --locked --offline -p world_cli -- shell --seed 42 --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- run examples/living-systems.lpw --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- replay out/living-systems.lpwr
```

标准输入每行一条命令，标准输出每行一个 JSON 响应。示例：

```text
status
population
family 1000000
citizen 0
faction 2
donate 0 50
council
survey
geology
use water
use torch
verify
save saves/agent-v4
```

更多命令执行 `help`。对话、赠礼、采矿、播种和制定政策都有真实位置、材料或资格条件；查询不代替执行。沙盒专用编辑和传送继续要求世界创建时显式 `--sandbox`，载入时不能借命令行升级权限。

## 代码结构

```text
crates/sim_core       时间、随机、校验
crates/world_model    区块、地表状态
crates/worldgen       地形与排水
crates/hydrology      细粒度守恒水量
crates/simulation     M1a 水文回归夹具
crates/world_headless M1a 专项诊断入口
crates/world_runtime  权威状态、玩法、社会、存档与回放
crates/world_view     只读像素渲染、菜单与声音生成
crates/world_cli      Agent 协议和场景执行
apps/world_client    Rust 原生窗口及设备适配
assets/catalog       实际加载的 TSV 内容
```

新增模块是 `geology`、`demography`、`civic`、`interactions`。原生客户端使用独立 Cargo workspace 隔离设备依赖，不是第二模拟。没有新增 Python、JavaScript、Lua 核心或游戏运行时。

本次未推送 GitHub，也没有改动其他角色编辑器分支。完整附件是本轮交付；远端此前部分导入的 PR 不能代替它。
