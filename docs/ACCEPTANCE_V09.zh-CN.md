# 0.9 集中验收矩阵

> 这是原始验收计划。Mac-Studio 已执行的项目及未通过、未执行项统一记录在 `docs/MACSTUDIO_BASELINE.zh-CN.md`，不能将历史工具链缺失状态当作当前结论。

必须记录源码 commit/tree、工具链、平台、完整命令、实际退出码及输出。缺少程序是 BLOCKED，不是测试通过。继承 0.8 矩阵，不替代旧功能回归。

## 自动执行

先完整 workspace debug 构建、debug/release 测试、Clippy；格式化作为普通改动审核提交，CI 只检查。独立原生 workspace 解析真实 Cargo.lock、构建、可选音频构建；已有锁不得每次重写。复用 tools/validate.rs 和 CI 新增的三个脚本与回放。

| 场景/边界 | 必须观察的证据 | 不允许的替代 |
|---|---|---|
| 签约与缩量 | 数量、固定价、接取期限、买方 treasury 减少、escrow 增加 | 给玩家生成钱或免费原料 |
| 分批交付 | 每批双方库存和钱包；累计付款与单次同总量相等 | 对每批独立向上取整 |
| 过期预览 | 查看后移走材料/改状态，提交重新检查且失败无交易残留 | UI allowed 被当作令牌 |
| 部分交付后取消 | 已交货留买方、已赚钱留玩家、仅剩余 escrow 退款 | 产品/付款全部撤回或二次退款 |
| 延期 | 部分交付或既有可靠记录；仅一次、期限内、不额外发钱 | 无限重复延长 |
| 外部到货 | 可关闭 unsigned 公告，不取消 accepted 合同 | 判定“缺口没了”就没收已投入成本 |
| 未接取的过期 | 无失约/信任惩罚，世界继续 | 迫使所有玩家接每个任务 |
| 接洽人死亡/迁居 | 原聚落可结算、原人关系不转嫁、货物资金仍存在 | 静默生成替身或销毁托管 |
| 履约记忆 | 真实收据、来源与时间；部分批次/反复交谈不刷完成信任 | 对话产生与实际无关的功绩 |
| 供货笔记 | 本地访问、来源、记录时刻；后续库存变了笔记不偷偷更新 | 笔记成为远程实时库存 |
| 跨场景复用 | 燃料与木板配置走同一 Action/plan | 按场景名特判奖金或交付 |
| 迁移 | v6/v7 全字段、旧托管、已完成防重复、v7 active atelier 与路径保留 | 改文件头、覆盖源、虚构历史日期 |

例子运行：

```sh
cargo run --release --locked --offline -p world_cli -- run examples/local-life-fuel.lpw --scenario assets/scenarios/autumn-orders.tsv --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- replay out/local-life-fuel.lpwr
cargo run --release --locked --offline -p world_cli -- run examples/local-life-cancel.lpw --scenario assets/scenarios/autumn-orders.tsv --size 1024 --radius 0
cargo run --release --locked --offline -p world_cli -- run examples/local-life-material.lpw --scenario assets/scenarios/repair-orders.tsv --size 1024 --radius 0
```

自然天气与人物状态可能中断等待，失败必须保留。脚本允许使用普通游戏操作缓解条件，但不得以调试注水、库存增发、冻结天气、传送或修改价格制造通过。

## 人工/长期验收

使用真实键盘/鼠标打开 F3、选择订单、查看全量与缩量区别、分批交付、两步取消、J/Backspace 正确路由；中文本机字体/无字体回退、长描述换行、不穿透面板、菜单暂停与存读档。native smoke 只覆盖只读 F3 面板，不等于自动验收整条交付。

观察订单等待是否过长、公告日冷却是否合理、同市场买入再交付的净供给与财政流失、部分履约信任节奏、历史满额后可玩性。多种子运行，记录天气/危险导致的中断率和实际可完成率。不要以“金币守恒”代替“经济平衡”，不要把开始日期说成已运行历史。

迁移合成样本之外，必须拿旧版本 6/7 可执行程序生成实际中途存档，比较转换后原系统字段、托管、仓库、人物和继续演化行为；旧回放需原执行器。

原始附件作者环境没有 Rust 工具链，当时以上运行验收未执行，历史证据见 verification/execution_attempts_v0_9.json。本机后续执行结果以 MACSTUDIO_BASELINE.zh-CN.md 为准，不覆盖或改写历史记录。
