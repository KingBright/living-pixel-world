# Living Pixel World 浏览器与 NAS 发布

## 架构和范围

网页已发布到 `https://games.hackerlife.fun:8443/living-pixel-world/`。本次构建为 `20260911T002501Z-7a9ad2d641fe`，本地和公网各四种视口的浏览器验收均通过，六个发布资源逐字节核验一致。后续发布状态以 `verification/web_nas_validation.json`、NAS `current.json` 和当次公网浏览器记录为准，不以文档中出现网址作为上线证据。

本地源码仍以 Mac-Studio `/Users/jinliang/workspace/living_pixel_world` 的 `main` 为准。浏览器适配版本为 0.9.1-web；游戏规则仍是现有 0.9，存档运行时版本仍为 8。不是另一套网页 Demo，也没有迁移游戏引擎。

`apps/world_web/src/session.rs` 是 Rust 宿主适配器，调用同一 `Game`、`SessionClock`、菜单预览/提交、目标选择、场景配置、像素渲染和音频合成。`apps/world_web/web/app.js` 只连接 DOM、Canvas、浏览器事件、IndexedDB 与 Web Audio；不计算库存、物价、任务奖励或 NPC 行为。部署和浏览器测试脚本属于基础设施，不进入游戏运行逻辑。

NAS 仅托管静态 HTML/CSS/JS/WASM 文件，游戏计算运行在访问者设备的浏览器中。本版不是 NAS 上持续运行的共享世界，没有多人同步、服务端存档、跨设备自动同步或关闭网页后的后台世界演化。

## 手机与电脑操作

手机自动显示左侧移动摇杆和右侧换目标、走近、交互、攻击、闪避按钮。轻点场景选对象后，可以直接交互。面板的条目可触摸滚动，先选中查看详情，再点执行/查看；不需要模拟屏幕键盘。摇杆释放、pointercancel、丢失捕获、失焦或旋转时释放方向输入。

电脑支持 WASD、Q/E、I/M 等已有快捷键，以及鼠标点选和网页按钮。菜单中的所有生活功能也可直接点击进入。游戏菜单打开时暂停，关闭菜单不会暗中取消安全暂停；点继续明确恢复。

画面保持 16:9，通过实际容器尺寸动态缩放，不裁掉游戏世界。UI 文本与按钮使用 DOM、系统字体和安全区边距，不跟随像素画面缩得过小。桌面和横屏采用并排条目/详情；窄竖屏改为上下排列。支持横竖屏切换，但横屏更适合双手操作。

全屏按钮在用户点击后调用浏览器全屏 API，再尝试横屏锁定。浏览器不允许全屏或不支持锁定时给出提示，页面仍然可操作；用户可手动横过手机。Web manifest 提供独立启动模式提示，不能保证所有浏览器都可安装或强制锁定方向。本版没有注册 Service Worker，也没有承诺首次离线可用。

切到其他标签页或应用时暂停、停止方向输入和声音。返回后需明确继续，不补算离开期间的世界时间。单次超长帧由原有 SessionClock 的挂起保护处理。

## 存档保护

数据库名为 `living-pixel-world-browser-v1`，与 games 域名下其他项目的数据库分开。维护当前代及上一代，以一次 IndexedDB readwrite 事务写入；只有事务完成才显示保存成功。两个标签页同时游戏时校验已观察到的 generation，拒绝旧页静默覆盖更新的存档。

当前代无法通过校验时尝试上一代。导入先验证完整文件的校验和、运行时版本、世界不变量和浏览器预算，成功后才替换屏幕上的世界。损坏或不兼容文件不会先清空当前世界。清除浏览器站点数据、隐私浏览及存储额度限制仍可能影响保存，应主动导出重要世界。

导出使用与原生客户端相同的 `LPWSAVE` 文件封装，而不是另造 JSON 存档。支持同运行时版本 8 的合规 `.lpwsave`、`.slot0` 或 `.slot1`。本版单文件上限 32 MiB，导入世界尺寸上限 2048、活动半径上限 1；默认新世界为 1024、半径 0，以控制浏览器开销。

旧的运行时版本 3 存档不在此迁移范围。没有改写文件头来伪造兼容性，也不触碰本机已有 `saves/valley.slot0`。浏览器导入不会自动上传 NAS。自动保存仅在已经开始游戏后进行，30 秒检查一次，并跳过未变化的世界；关闭/挂起时的最后一次异步保存可能被浏览器中断，手动保存与导出更可靠。

## 构建和验收

Mac-Studio 已安装 Rust 1.99.1 的 `wasm32-unknown-unknown` 标准库以及 wasm-bindgen-cli 0.2.130。Web crate 锁定同版本 wasm-bindgen，原生与 Web 工作区均使用仓库固定的 Rust 1.99.1；旧版编译器的历史验收记录不作为此次升级的验证结果。

```sh
bash tools/build-web.sh
cargo +1.99.1 test --release --locked --manifest-path apps/world_web/Cargo.toml
cargo test --release --workspace --locked --offline --no-fail-fast
../hilda-homeward/.venv/bin/python apps/world_web/tests/browser_smoke.py \
  --out .remote-hosts-sync/web-port-20260911/local-browser-final
```

浏览器验收器依赖 Playwright 和本机 Chrome；测试依赖应独立安装，不进入运行时包。现有虚拟环境只是本机可用的测试执行器，不是游戏依赖。

构建输出 `dist-web/`。`build.json` 记录源码摘要及逐文件大小和 SHA-256；生成后修改源码或产物会导致发布器拒绝过期验收。重新构建会生成新 build_id，需要对同一构建重新验收。

浏览器测试在真实 Chrome 中运行 WASM，使用隔离浏览器上下文与临时保存文件；手机是视口和触控仿真，不是真机 iOS/Android 验收。覆盖真实施工命令、15 个导航面板、方向输入、存档刷新恢复、导入导出、坏文件拒绝、多开保存冲突和布局边界。通过不代表每个参数组合、长期平衡或所有浏览器均验收完毕。

## 发布隔离

```sh
bash tools/deploy-web.sh .remote-hosts-sync/web-port-20260911/local-browser-final/browser-report.json
../hilda-homeward/.venv/bin/python apps/world_web/tests/browser_smoke.py \
  --url https://games.hackerlife.fun:8443/living-pixel-world/ \
  --out .remote-hosts-sync/web-port-20260911/public-browser
```

只使用已信任的 SSH 主机密钥，不关闭校验；不通过终端 Base64 或 GitHub 中转产物。NAS 部署位置为 `/volume1/web/games/living-pixel-world/releases/<build_id>/`，不覆盖其他游戏目录。入口 HTML 通过 base 指向一个不可变版本目录，避免旧页面混用新 WASM。

目录非空且没有本项目所有权标记时拒绝覆盖。发布前后核对其他游戏入口哈希。仅在 `games.hackerlife.fun` 的既有默认后端前添加 `/living-pixel-world/` 路由，保留 `/hilda/`、`/pixel-forge/`、原默认后端及其他域名配置；Caddy 候选配置先 validate，再检查是否发生并发修改，然后备份并原子替换、平滑 reload。失败时恢复本项目入口，且只在配置仍是本次写入的版本时回退配置。

公网入口逐字节核对后仍须跑公网浏览器测试，不能把 SSH 上传成功当成网页可玩。另可执行 `python3 apps/world_web/tests/http_smoke.py --out .remote-hosts-sync/web-port-20260911/public-http.json` 核验六个资源的实际响应、WASM MIME、尾斜杠重定向、缺失资源/隐藏标记的 404，以及其他游戏的 200 响应。

第一次发布后的 HTTP 探测曾连接超时，后续通过独立浏览器和有界 IPv4 重试完成验证；没有为此修改 NAS 网络或放宽证书校验。重复发布同一已验证版本已执行验证，返回 already_current，不重新切换路由或覆盖版本资源。首轮手机暂停切换用例失败的记录也保留，修正显式暂停请求后重跑本地和公网均通过。

## 回退和证据

版本资源不自动删除。入口与 current.json 的旧版本保存在本项目 `.rollback/`；首次添加路由的原配置备份为 `/etc/caddy/Caddyfile.before-lpw-<build_id>`。

常规版本回退只恢复本项目入口及 current.json 到对应已验证的旧版本，不应恢复整个旧 Caddyfile 覆盖其他人的后续站点修改。首次发布没有 previous 时，不存在可回退的旧网页版本。

执行日志位于本机 `.remote-hosts-sync/web-port-20260911/`。可提交的总结为 `verification/web_nas_validation.json`。历史失败日志保留，最终验收使用新的目录或标记，不修改失败日志来伪造通过。后续迭代先读取本机源码和 Git 状态，在本地 main 提交；本轮部署并不等于向 GitHub 发布。
