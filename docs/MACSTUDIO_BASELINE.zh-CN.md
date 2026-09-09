# Mac-Studio 本地开发基线

## 当前结论

完整 Living Pixel World 0.9 已同步到 Mac-Studio，并完成本机编译修复与自动化回归。后续开发以 `/Users/jinliang/workspace/living_pixel_world` 的当前本地 `main` 为唯一工作副本，不再基于旧附件或 GitHub 残缺导入代码迭代。

本次已通过 Release 全工作区 317 项测试、Debug 界面 19 项回归、工作区构建、Clippy 命令、独立原生客户端普通/音频构建、原生窗口冒烟，以及三条 CLI 场景和各自的确定性回放。317 与 19 有重复覆盖，不能相加称为 336 个不同测试。

这表示本机开发基线可用，不表示发行级美术、真实键鼠全流程试玩、长期生态经济平衡、音频听感或跨平台验收完成。

## 设备、源码和同步

- 设备：Mac-Studio，设备 ID `8af88e35-f316-4dd9-9810-fa5bd3a22196`。
- 目录：`/Users/jinliang/workspace/living_pixel_world`；本地分支只有 `main`。
- 原始 0.9 提交：`2fba6a248c22a2fc1f5259b066607d6df8882568`。
- 原始文件树：`45ed98c72e2ccbc001ef2bbfe4b17d87663aa896`。
- 原始完整源码：212 个文件，在覆盖前恢复到独立 staging，核验 HEAD、tree、MANIFEST 后逐文件安装。
- 新 `file_upload` 通道传输完整 Git bundle：547898 字节；SHA-256 `6dc984e1d1bd4efc23d7b131c93c244399021acb36cd25825f59e12266701077`。不使用终端或 GitHub Base64 分片搬运。
- 当前提交以 `git log -1 --format=fuller` 为准。本文件记录原始导入点，修复提交是其后续提交，不冒充原始文件树未改变。

本机记录的环境为 macOS 26.4 / arm64，Rust 与 Cargo 1.85.1。执行时刻取实际工具输出，完整命令、退出码、耗时和日志摘要在 `verification/macstudio_validation.json`。

## 实际修复

1. 字体透明度混合的闭包参数及 RGB 整数常量明确使用 u32，解决实际编译错误。增加透明、半透明、不透明三个像素的 RGB 混合回归。
2. 原生 smoke 从借用的 Config 构建场景时 clone Settings，避免从共享引用移走非 Copy 值。
3. ActorAnimator 在同一 tick 重绘时保留由真实位移确定的行走朝向，不再被默认朝向覆盖。保留既有暂停姿态/像素一致性测试，新增玩家及 NPC 四方向重复采样、停步恢复朝向、原地转向回归，没有跳过或放宽失败断言。
4. 将已有本机 run.sh 和真实解析生成的独立原生 Cargo.lock 纳入版本控制；默认新版存档改为 `saves/valley-v09`。客户端退出录制改为 `captures/last-session-v09.lpwr`，避免覆盖旧版回放。
5. README、AGENTS 与状态文档明确本地优先，并区分原始附件作者环境的历史限制与当前执行结果。

## 已执行验收

| 项目 | 结果 | 范围说明 |
| --- | --- | --- |
| Release 全工作区测试 | 317 passed，0 failed，0 ignored | `cargo test --release --workspace --locked --offline --no-fail-fast` |
| Debug 界面回归 | 19 passed，0 failed | `cargo test --locked --offline -p world_view --test experience_ui`，不是完整 Debug 工作区 |
| 工作区 Debug 构建 | 通过 | `cargo build --workspace --locked --offline` |
| Clippy | 命令退出码 0 | 仍有既有告警，未宣称零告警或 `-D warnings` 通过 |
| 原生普通构建 | 通过 | 独立 `apps/world_client/Cargo.toml`，锁定、离线构建 |
| 原生音频构建 | 通过 | `--features audio`，未做音频听感验收 |
| 原生窗口 smoke | 通过 | 真实创建窗口和刷新缓冲，输入为程序合成，不是真人键鼠试玩 |
| 燃料分批交付与回放 | 通过 | 原始 `local-life-fuel.lpw`，未改脚本规则或补发物资 |
| 部分交付后取消与回放 | 通过 | 原始 `local-life-cancel.lpw` |
| 作坊生产后交货与回放 | 通过 | 原始 `local-life-material.lpw` |
| 启动脚本语法、补丁空白 | 通过 | `bash -n run.sh` 与 Git diff 检查 |

原生窗口 smoke 覆盖移动、目标/菜单、指南、暂停/单步、存读档、回放、作坊面板、走近动作、订单面板，并加载本机中文字体。订单完整结算在 CLI 和运行时测试中验收，不能把 F3 面板只读检查称为全流程原生订单验收。

三条 CLI 脚本均在 `.remote-hosts-sync/v09-20260909/verification-resume/` 内各自独立目录运行，使用绝对脚本及场景路径，其 `out/` 不会写到用户原有 `out/`。原始失败与中断日志保留，没有用最终通过覆盖最初失败证据。

## 直接运行

```sh
cd /Users/jinliang/workspace/living_pixel_world
./run.sh
```

音频版：`./run.sh client-audio`。CLI：`./run.sh cli shell`。

重跑完整快速回归：

```sh
cargo test --release --workspace --locked --offline --no-fail-fast
```

运行某个原始 CLI 验收脚本时，应复制本次独立工作目录的方式，避免覆盖已有 out 或 captures。原始 `./run.sh test` 还包含全库格式检查和完整 Debug 测试，本次未声称该组合命令通过。

## 备份和旧存档

覆盖前完整备份：`.remote-hosts-sync/v09-20260909/restore-G8dGInAm/before-sync.tar.gz`。

备份 SHA-256：`c3486ed8a9960e2c3c2a966a7efd57d9077e64e1a3d71e27993d7177682edb25`。

已重新对照备份校验 `saves/valley.slot0`、`out/smoke.bmp`、`out/smoke.slot0`、`out/smoke.lpwr`、`captures/last-session.lpwr`，字节一致。run.sh 与原生 Cargo.lock 在安装时保留，随后为本机适配有意更新，其旧版本仍在完整备份内。

旧 `saves/valley.slot0` 是运行时版本 3；0.9 使用版本 8。现有 v6/v7 转换器不支持 v3，本次未尝试篡改文件头或覆盖旧存档。需要回看旧世界时，从备份恢复到单独目录并用旧程序运行，不把备份直接解压覆盖新的本地 main。

## GitHub 与剩余边界

本次没有发布修复到 GitHub main。本机 main 与远端可能不同，后续发布必须先比较远端和本机历史，不能 force push 或拿远端旧文件覆盖本机。

已通过 GitHub 分支列表读回确认，早先用于搬运的 `sync/v09-macstudio-transfer` 分支已不存在。远端另有既存分支，本次没有删除；“只用 main”指后续本项目的开发方式，不代表擅自清理所有远端分支。

完整默认 Debug 测试最初有长时间运行项，本次仅完整通过 Release 并补做 Debug 界面回归。未完成全面格式整理、零告警整改、真实旧 v6/v7 可执行程序产物迁移验收、v3 存档升级、真实键鼠全流程、音频播放听感、人工视觉评审、长期经济/生态平衡和跨平台测试。原始开放世界设计目标继续保留。

## 证据位置

- `verification/macstudio_validation.json`：可提交的验证汇总与日志哈希。
- `.remote-hosts-sync/v09-20260909/verification-resume/checks.json`：本轮逐命令结果。
- 同目录 `scenario-trials.json`、`integrity.json`、`remote-ref-readback.json`：场景回放、文件保护及远端只读核验。
- 同目录 `native-smoke/report.json`、`native-world.png`、`native-agreements.png`：实际窗口 smoke 结果及缓冲区导出画面，不是概念图。
- 同目录 `final-receipt.json`：提交后 HEAD/tree、工作区状态和清单核验。

后续 Agent 必须读取本机 AGENTS、Git 状态和相关实现后再修改，保留用户新增改动；传输文件优先使用新的 file_upload/file_download。
