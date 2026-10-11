# Living Pixel World · 0.9 源码候选

Rust 核心的俯视角像素开放世界 RPG。用具体场景牵引可复用组件，不把原始开放世界目标缩减为一次性 Demo。

**当前开发基线是 Mac-Studio 的 `/Users/jinliang/workspace/living_pixel_world`，只使用本地 `main`。** 完整 0.9 源码已从校验通过的 Git bundle 恢复，并在本机修复编译及暂停重绘问题。Release 工作区 317 项测试、Debug 界面 19 项回归已通过；完整构建、原生窗口及剩余验收状态见 [Mac-Studio 本地基线](docs/MACSTUDIO_BASELINE.zh-CN.md)。这仍不是完成视觉、长时间试玩和跨平台验收的发行版。原始交付记录见 [历史状态](docs/SOURCE_STATUS.zh-CN.md)、[验收矩阵](docs/ACCEPTANCE_V09.zh-CN.md)。完整原始目标继续保留在 `docs/REQUIREMENTS.zh-CN.md` 与 `docs/DESIGN.md`。

## 网页与手机入口

[打开 NAS 上的像素世界](https://games.hackerlife.fun:8443/living-pixel-world/)。浏览器适配为 **0.9.1-web**，复用同一 Rust 游戏规则、像素渲染和版本 8 存档，不是另一套简化模拟。手机提供左侧摇杆、右侧动作按钮和可点选的菜单，动态适配横屏、竖屏与安全区；电脑继续支持键鼠。全屏与横屏锁定受浏览器权限限制，不支持时仍可手动旋转并正常使用网页。

存档保存在当前浏览器，有两代恢复与多标签页覆盖保护，可导入/导出同版存档；没有 NAS 服务端存档或跨设备自动同步。重要进度请导出备份。NAS 只提供静态文件，世界运算在访问者浏览器中进行，切到后台会暂停。

代码在 `apps/world_web/`，构建使用 `bash tools/build-web.sh`。发布路径独立于 `/hilda/`、`/pixel-forge/`。操作、测试、部署与回退见 [网页部署文档](docs/WEB_DEPLOYMENT.zh-CN.md)，实际执行结果见 `verification/web_nas_validation.json`。手机视口仿真不等于已经完成所有真机和浏览器验收。

## 0.9 新增的游戏流程

已有 QuestBook 增加真实缺口公告、缩量接单、资金托管、分批交付、一次有限延期、取消/逾期结算，以及人物合作记录。生产、施工、市场和 NPC 沿用同一个 Game；契约不替玩家加工，不凭空发货或发钱。

F3 打开订单与地方生活面板。附近的公共公告和自己的已签约历史分开处理；选择订单后查看数量、固定报酬、已交/已付、托管余额、截止时间、接洽人及相关生产状态。Enter 执行当前选择，取消需先查看后果再确认。按一次 Enter 不会直接取消整份订单。

- 未接取公告过期不扣信任；有承诺后才承担明确期限。
- 采购公告可选择承接全部、半数或一份，CLI 可指定 1..=公告数量。报酬按比例缩减。
- 真实交付进入买方库存，按累计已交数量结算；拆成更多批次不会获得更多钱。
- 取消只退还买方尚未支付的托管。已经交付的物品与赚取的款项不撤销。
- 联系人死亡或迁居不改变聚落的付款和接收责任。没有创建替身人物或转移买方。
- 可靠履约可使后续订单在尚未部分交货时就具备一次延期资格；基础物资、资金和期限校验仍然存在。
- 亲自加工、既有雇工加工、购买成品都能用于普通采购契约。没有隐形要求“必须亲手砍树”。

## 原生启动

Mac-Studio 本地直接运行 `./run.sh`，或用 `./run.sh client-audio` 启用音频。启动脚本默认使用 `saves/valley-v09`，不会自动加载不兼容的旧 `saves/valley`；退出录制写入 `captures/last-session-v09.lpwr`，旧回放保留。后续修改先读取本机当前内容，不用旧附件或 GitHub 残缺版本覆盖本地。

在仓库根目录，用固定 Rust 1.85.1 工具链运行秋末补给配置：

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --new --scenario assets/scenarios/autumn-orders.tsv --seed 42 --size 1024 --radius 0 --save saves/autumn-v9
```

这是新世界初始日期为第 86 游戏日的秋季配置，不是已模拟过 85 天。场景只从现有聚落库存调拨燃料，不赠送玩家燃料，不修改天气来保证顺利。正常天气与经济随后自行推进。

继续已有 0.9 世界时，不带 `--new` 或 `--scenario`：

```sh
cargo run --release --manifest-path apps/world_client/Cargo.toml -- --save saves/autumn-v9
```

`assets/scenarios/repair-orders.tsv` 以木板采购复用完全相同的规则。普通世界也按条件产生公告，旧桥梁、灌溉与作坊流程保持可用。示例采用 1024 米便于迭代；普通世界默认 8000 米，最终大世界目标没有被替换。

| 键位 | 功能 |
|---|---|
| WASD / Q / 单击 / E | 直接移动、切换目标、选中、对象操作 |
| F2 / F3 | 走近已选对象 / 订单与地方生活 |
| F1 / J / V / Z | 引导 / 目标日志 / 工程 / 作坊 |
| Y / P / Esc | 时间控制 / 手动暂停 / 关闭面板或中断行动 |
| F5 / F9 | 保存 / 加载 |

菜单默认暂停，手动/失焦暂停不会被关闭菜单偷偷解除。中文提示使用本机字体，包中不附字体；缺失时回退英文。本轮有双语订单面板和叙事卡，但商品名称及部分错误仍为英文，不是全面中文化。

## 无窗口命令与可复用规则

```sh
cargo run --release --locked --offline -p world_cli -- shell --scenario assets/scenarios/autumn-orders.tsv --size 1024 --radius 0
```

```text
needs
agreement supply:0:firewood
agreement-offer accept supply:0:firewood 4
accept supply:0:firewood 4
observe-market 0 firewood
buy 0 log 1
craft split_firewood 1
wait-safe 16
deliver supply:0:firewood 2
extend supply:0:firewood
deliver supply:0:firewood 2
promise-history
verify
```

以上是待运行输入，不是已成功执行的日志。安全等待遇到危险会失败并保留已经演化的状态；应处理真实原因，不得补货、冻结天气或传送以伪造完成。

`agreements`、`agreement ID`、`needs`、`promise-history`、`knowledge`、`local-stories` 是只读查询。`ask-supply NPC ITEM` 只能向附近、本地市场里的在世人物取得当时的库存与报价；记录含来源、时间，不自动变为远程实时信息。CLI 全局诊断查询不是玩家知识权限的替代品。

三份输入脚本：`examples/local-life-fuel.lpw`（采购原料后制作、分批结算），`local-life-cancel.lpw`（部分交付后取消），`local-life-material.lpw`（实际作坊加工再履约）。示例供集中验收，尚未执行。

## 存档转换

软件版本 **0.9.0**，权威运行时/存档版本 **8**。本轮新增契约、需求、人物履约与知识状态，以及可无施工目标的场景元数据，不能只改旧文件头。

0.8 的版本 7 存档：

```sh
cargo run --release --locked --offline -p world_cli -- migrate-v7 saves/atelier-v8 saves/atelier-v9
```

0.6/0.7 的版本 6 存档继续使用 `migrate-v6 OLD_BASE NEW_BASE`，本轮直接转换到版本 8。目标必须是未使用的基础路径，源 `.slot0/.slot1` 保留。旧契约没有保存的日期不会被虚构，新系统不会追发旧奖励。旧回放不迁移；旧版本 5 及更早仍无转换器。

**转换实现和合成旧格式测试都尚未运行，且未拿旧可执行程序生成的真实样本验收。保留原存档备份。**

## 验证入口

```sh
cargo build --workspace --locked --offline
cargo test --workspace --locked --offline --no-fail-fast
cargo test --release --workspace --locked --offline --no-fail-fast
cargo run --release --locked --offline -p world_cli -- run examples/local-life-fuel.lpw --scenario assets/scenarios/autumn-orders.tsv --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- replay out/local-life-fuel.lpwr
rustc --edition=2024 tools/validate.rs -o lpw-validate
./lpw-validate --native
```

复用现有执行器、CI 和原生 `--smoke`；原生入口新增 F3 面板只读检查，不把合成按键称作人工试玩。根工作区无外部依赖；独立原生工作区第三方 Cargo.lock 仍待真实解析，没有新增第三方依赖或伪造锁文件。

## 当前边界

需求是三类有界库存目标（面包、燃料、木板）加真实在途与承诺量，不是完整消费预测或加工来料合同。双语故事卡有两类、七种生命周期状态，不是人物长篇分支剧本或通用脚本引擎。现有全局手册尚未全部改为知识迷雾。

普通采购不验证货物来源，因此本地买入再交回买方仍可能有效；这不保证净供应改善或经济无套利，长期定价与来源政策仍需玩法验证。已有作坊产出只是相关信息，不自动预约给某份契约。

契约历史上限 256，满后停止新增公告，不删除已有托管。最近履约收据 256、市场笔记 64；已完成状态与可靠度不依赖显示历史。选择不接取初始公告后，初始目标可能保持未完成，但世界不会因此锁死。

所有新增代码保持 Rust；本次只形成 **本地 main 提交**，没有推送 GitHub、更新 PR 或新建远端分支。
