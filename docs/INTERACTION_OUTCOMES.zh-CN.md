# 0.6：共享交互与持久化结果观察

本文描述源码约定，不是实机验证报告。

## 复用的边界

`affordances::InteractionPreview` 是当前世界的只读观察，包含 Action、tick、sequence、地点、预计输入输出、钱与工期、typed issues。只有施工、采集、买卖已迁移；其他动作返回 None。预览不是事务预留，时间和 sequence 也不是可绕过权威校验的 token。

采集使用 gather_plan，执行消费其选定的植物、水、矿物或动物产物来源。交易先执行 trade_plan 的人物距离与携重约束，再通过 Economy 的共享 trade_quote 与原子库存/钱包转移完成。旧 NPC 经济代码可以继续使用 Economy 层，不强行套用玩家 80 kg 携重。施工以已有 work_preview/work lifecycle 为准，未重写施工状态机。

原生菜单和 CLI 调用相同预览，执行仍通过 Game::command；UI 将按钮禁用不是安全边界。预算、死亡与对象状态仍由权威入口检查。没有通过 clone Game 再尝试执行来获得预览。

## 目标观察器

- Work 使用 WorkSpec 匹配实际完成的 work order/result。
- Delivery 使用稳定路 ID、目的聚落、物品与累计数量匹配真正到货。单调 sequence 在到达时分配，不在发车时分配；新事实在 Economy 返回时立即消费，而非下一帧扫描可能淘汰的历史。
- Irrigation 使用位置所在区域与注册时累计水量 baseline，读取实际渠道 transferred_l 的差值。天气和土壤当前含水量本身不能推进此目标。
- Contract 读取已有 Claim 完成结算后的事实。目标不代替 QuestBook，不增加一份奖金来源。

完成进度单调且有上限，完成 tick 和紧凑证据持久化。Receipt 显示历史仍为工作 512 / 到货 128；删除旧显示收据不重新计算或撤销目标。工作、灌溉实体仍有自身历史预算，目标观察器没有解决原有长期归档限制。

ObjectiveBook 上限 128，新世界配置最多 16 个 goal 行。当前注册入口用于新世界/内容配置；不是能让玩家随意追加目标或索取奖励的协议。动态任务生成、所有历史事实重放、任意条件表达式与全局因果图未实现。目标达到条件后不会因道路再次损坏而退回；“保持畅通若干天”需要另一个有持续时间语义的条件，不能复用当前一次性完成字段冒充。

## 数据配置

仍为 TSV schema 1 的向后兼容可选扩展，旧配置未写 goal 时自动建立一个工程目标。已有 key、focus、objective 仍描述新世界初始处境和可开工的工作类型。

```text
goal	work	work	Restore the crossing
goal	arrival	delivery	0	1	bread	1	Receive real bread at settlement 1
goal	watering	irrigation	1000	Transfer 1000 litres
```

这里以 `\t` 表示分隔符，实际文件用真实制表符。delivery 的两个数是配置时解析的道路下标与目的聚落下标；运行期保存稳定道路 ID。不同配置不会让世界根据场景名字改执行规则。不是所有条件都适合出现在同一个配置中，例如沒有灌溉设施的修桥目标不应被要求同时转水。

## 协议与显示

`offer buy 0 bread 1`、`offer gather water 1`、`offer work objective` 返回 JSON，其中包括英文和中文原因、missing 数量及物品 ID。Action 的 debug 字符串仅供诊断，不应当成稳定的外部序列化格式。真正提交使用既有命令语法或 Rust Action。

`goals` 返回状态、hint、proof；hint 是当前能观察到的条件，不声明它找到了唯一根因。`until-goal KEY MAX_MINUTES` 为有上限的时间推进控制，不是背景任务。达到上限返回错误并保留已经演化的状态。

J 日志展示目标和原契约；Backspace 只对选中的已接受契约执行放弃，不会因为目标行插入导致下标错位。共享预览接入 Work/Gather/Market 三个菜单。其它旧菜单没有全部迁移。

## 文本与原生检查

Frame 依赖 TextRasterizer 接口而非具体字体库，最多缓存 2048 个非 ASCII 字形，每张字形最多 64×64。fontdue 只在原生独立宿主中读取本机字体。没有字体二进制入库；没有自动下载；中文缺失退回英文。字形、UI 状态和帧缓冲不参与 Game 哈希。此版本没有完整排版、双向文字、所有语言 shaping 或玩家自选主题系统。

--smoke 使用真实 minifb 窗口与现有 key/apply 路径，检查有限步骤的移动、开工、P/N、F5/F9 和回放，保存实际帧缓冲。它使用合成输入，不代替操作系统按键、切出焦点、持续性能或美术质量的人工验证。

fontdue 固定依赖的参考：
https://docs.rs/crate/fontdue/0.9.3
https://docs.rs/fontdue/latest/fontdue/struct.Font.html
以上是接口参考，不是本工程已编译的证据。原生依赖锁文件与 MSRV 仍需实测。
