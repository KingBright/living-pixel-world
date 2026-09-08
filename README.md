# Living Pixel World · 0.8 源码候选

Rust 核心的俯视角像素开放世界 RPG，通过实际场景牵引可复用组件。此包包含此前完整工程，不是 GitHub 上的残缺导入分支。

**0.8 实现了有界走近交互和实体作坊订单，并接入同一 Game、命令、存档、回放、CLI 和原生界面。尚未在本次环境执行 Rust 编译、测试或原生窗口，因此不是已验收发行版。** 具体状态见 [当前状态](docs/SOURCE_STATUS.zh-CN.md) 与 [集中验收](docs/ACCEPTANCE_V08.zh-CN.md)。原始最终要求保留在 `docs/REQUIREMENTS.zh-CN.md` 和 `docs/DESIGN.md`。

## 启动

在完整项目根目录，用固定的 Rust 1.85.1 工具链运行：

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --new --seed 42 --size 1024 --radius 0 --save saves/atelier-v8
```

继续同一个世界时省略 `--new`。原生客户端仍为 minifb，可选 `--features audio`；中文字体从本机读取，没有分发字体文件。原生工作区的第三方传递依赖锁文件仍待首次真实解析。上述是运行入口，不是成功运行记录。

| 操作 | 用途 |
|---|---|
| WASD / Q / 单击 / E | 直接移动、切换目标、选中、对象操作 |
| F2 | 走到已选对象的交互范围；不自动交易 |
| Z / Tab | 作坊面板；切换生产、存入、取回 |
| Y | 时间与有界等待；支持等待走近或生产实际交付 |
| P / Esc | 暂停；关闭面板，已在世界视图时取消走近并暂停玩家生产 |
| F5 / F9 | 保存 / 加载 |
| V / J / F1 | 原有施工、任务日志和河谷手册 |

菜单默认暂停。开始自动走近、生产或退料会关闭菜单，但不会清除手动或失焦暂停。需要时按 P 恢复。WASD、受伤、危险、需求和目标变化都可能中断或阻塞流程。世界关闭后没有离线补算。

## 一个可使用的小作坊

普通新世界中已有工坊，不需要载入专属剧情场景。示例使用第一聚落的锯木作坊 `building:10008`。此编号来自现有生成模板，场景脚本以稳定 ID 引用；领域规则不按 ID 或场景名称特判。

选择建筑，F2 走近，Z 租用。租金为每游戏日 30 铜币，进入聚落财政；租用不赠送原料或工具。安装自己已装备的斧头，将购买的原木存入输入区，选择配方和玩家或当地 NPC。订单预约输入和工位，但直到执行者走到取料位置，材料才实际离开储存区。

过程为：取料与工具 → 搬到工作位置 → 逐批加工 → 运回工具 → 将产品送进输出区。**完成加工不等于完成交付**。取消则把未用原料送回输入区、已有产品送到输出区。每项订单单人执行，同一工位只接一项未结束订单；当前不是自主接单市场或多人协作施工。

NPC 有日程和需求；仅实际加工时间支付预留工资。旅行、等待、归还不额外计薪。租期到期会阻塞新取料和加工，但不会没收货物，也不阻止退料、送货或取回。失去执行者时，携带物资成为保留位置的订单缓存，可在现场领取。

室内采用现有建筑布局的简单揭顶表示，显示输入、工位、输出位置。不是完整房屋编辑器、土地法律或成熟室内美术。

## Agent / CLI

```sh
cargo run --release --locked --offline -p world_cli -- shell --seed 42 --size 1024 --radius 0
```

```text
buy 0 log 2
approach building:10008
wait-approach-safe 15
workshop rent 10008 1
equip axe
workshop tool 10008 install
workshop deposit 10008 log 2
production-offer 10008 saw_planks 2 player
production start 10008 saw_planks 2 player
wait-production-safe latest 120
production latest
production claim latest
workshop collect 10008 plank 6
verify
```

安全等待失败时保留已经演化的世界，并报告原因，不补货、不传送、不更改天气。人物条件不合适时可以返回直接控制、处理需求或稍后继续。终端空闲不自动推进世界。

完整验收输入为 `examples/workshop-player.lpw`、`workshop-cancel.lpw`、`workshop-npc.lpw`，使用普通世界、真实采购与有限库存，没有开局赠送物资。它们是待运行脚本，不是已经通过的录像，也不代表完成了整个过冬故事。

## 存档版本与转换

软件版本 0.8.0，权威运行时/存档版本 **7**。新增持久化路径、作坊租用、预约和携带库存，不能直接把版本 6 文件头改成 7。

0.6、0.7 的版本 6 存档提供显式转换入口：

```sh
cargo run --release --locked --offline -p world_cli -- migrate-v6 saves/valley-v6 saves/valley-v8
```

参数是 `.slot0/.slot1` 之前的基础路径，不是单个槽文件。读取最新可校验的旧代，完整解码旧字段并初始化新系统，再写入没有存档槽的新目标路径。旧文件保持不变，新录制段从转换后的状态开始；**旧回放不迁移**。版本 5 及更早仍需原运行时。转换代码与合成旧格式测试均已写入，但尚未拿旧运行时生成的真实样本执行兼容性验收，请保留备份。

## 检查入口

```sh
cargo build --workspace --locked --offline
cargo test --workspace --locked --offline --no-fail-fast
cargo test --release --workspace --locked --offline --no-fail-fast
cargo run --release --locked --offline -p world_cli -- run examples/workshop-player.lpw --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- replay out/workshop-player.lpwr
rustc --edition=2024 tools/validate.rs -o lpw-validate
./lpw-validate --native
```

继续复用既有验证执行器与 CI，没有新增平行验证管线。根工作区本地锁文件已更新；原生依赖需真实解析。缺少编译器记为 BLOCKED，不计为通过。没有把日志、截图或成功报告造出来。没有推送 GitHub。
