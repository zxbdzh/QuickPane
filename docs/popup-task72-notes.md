# 扩展面板复验（task/72）

工具栏与扩展管理页各用触发按钮的右下角定位。尺寸消息只接受当前扩展主文档，校验并限制宽高。窗口在目标文档加载完成后首显，每次重新打开都销毁旧窗口。锁定、隐藏、关闭、换面板会使旧请求失效。点外监听失败仍加载面板，可用 Alt+F4 或收起主窗口关闭。必要配置或导航失败会销毁半初始化窗口。

面板通过 WebView2 `ScriptDialogOpening` 接管 `alert`、`confirm`、`prompt`，以独立原生模态框显示，避免矮面板裁掉默认按钮。文件选择和下载仍使用 Rust 的原生选择器。面板区分真实的前台窗口切换与同一窗口族内的对话框焦点；脚本对话框打开期间不因点外事件收起面板，收起或替换面板时会关闭对应对话框。

## 本轮：断网客机实窗复验

原客机通过保存状态后以 headless 模式重启恢复交互，没有恢复快照或修改认证。八块网卡仍无连接，剪贴板和拖放共享关闭。通过只读共享传入调试版，用独立 `com.quickpane.popupqa` 配置，仅导入离线 MV3 夹具。未操作宿主桌面或正式安装。

运行候选程序路径为 `C:\Users\Administrator\AppData\Local\qp72-test-run\quickpane.exe`。已核对客机运行文件、共享候选文件和工作树构建文件 SHA-256 一致：

```text
a904583749aab30007fe96e1318a97de38dab8dee2934b7c759a21c27b5d30b7
```

版本身份截图：`F:/tmp/ego/shots/qp72-dialog/r9-version-match.png`。

| 实测项 | 结果 |
| --- | --- |
| 脚本对话框与面板 | `confirm` 打开时面板保持显示；两个按钮完整可见。鼠标点击「确定」得到 `confirm: true`，点击「取消」得到 `confirm: false`。 |
| `alert` | 鼠标确认后脚本继续执行，面板显示已继续结果。 |
| `prompt` | 分别核实默认文本、输入 `QP-test` 后确认、清空后确认得到空字符串 `""`、取消得到 `null`。 |
| 对话框后的面板操作 | 对话框结束后可将面板放大、缩回；点击主窗口外部可收起面板。 |
| 定位和重开 | 管理页与工具栏均能打开；同一窗口位置下，小面板内容区左上角分别为 `(883,662)` 和 `(932,454)`。收起后重复打开可见完整夹具内容。 |
| 尺寸、滚动和 body 替换 | 内容区从 320×100 增至 640×400，再缩回；4000×4000 内容限制在工作区内，键盘可双向滚动。替换 `document.body` 后面板跟随新 body 调整尺寸。 |
| 加载中取消与无效打开 | 加载时 Alt+Tab 切走后面板未迟到弹出；新请求校验失败时旧面板仍可点外或 Alt+Tab 收起。 |

主要实窗截图均位于 `F:/tmp/ego/shots/qp72-dialog/`，包括 `r9-confirm-dialog.jpg`、`r9-confirm-true-panel.jpg`、`r9-confirm-false.png`、`r9-alert-result.png`、`r9-prompt-text-result.png`、`r9-prompt-empty-detail.png`、`r9-prompt-null.png`、`r9-large-after-dialog.png`、`r9-restored-small.png` 和 `r9-outside-dismiss.png`。

本轮此前观察到的问题是：Tauri 文件对话框插件会改变页面 `confirm` 行为，Wry 的消息读取方式也使原尺寸桥收不到预期数据。尺寸桥改用限定格式的 JSON 字符串后，仍校验来源与当前文档并限制尺寸，没有给页面开放 Tauri 权限。矮面板裁掉默认脚本对话框按钮是本任务要修复的缺陷，不是面板尺寸的固有表现。

验证边界：本轮未实测 `beforeunload`、处理器初始化失败注入、锁屏、托盘/全局快捷键、多屏负坐标与接缝、分数 DPI、自定义滚动条，以及文件夹选择器。本轮实窗使用无安装包的隔离调试版，未运行 `tauri dev`。初始化失败时清理半初始化面板的路径仅作静态代码复核，不能视为故障注入通过。VirtualBox 的 `vm_mouse_scroll` 在面板内不生效，因此滚动通过 PageDown/PageUp 验证；这不代表真实鼠标滚轮已验证。

## 上一轮：断网客机未能交互


## 上一轮：断网客机未能交互

- 原 VirtualBox 客机以 headless 模式运行，8 块网卡均为 `none`，剪贴板与拖放关闭。保留 `task72-clean` 快照和获准使用的 `qp72` 只读共享。
- 恢复的 1920×1080 截图可解码。识别到 Windows 桌面图标、任务栏和时间，Guest Additions 属性也记录了已登录用户。截图之后多次复拍仍显示同一帧。
- 通过 VirtualBox 客机控制台发送 `Win+R`、`Win+E`、`Ctrl+Alt+Delete`，命令已发送，随后截图 SHA-256 与原图相同。客机鼠标工具连接本机 VirtualBox Web Service `127.0.0.1:18083` 被拒绝。虚拟机日志记录了 `Guest seems to be unresponsive. Last heartbeat received 120 seconds ago`。
- Guest Additions 命令执行报 `Waiting for guest process failed: The specified user was not able to logon on guest`，虚拟机日志同时记录 `VERR_AUTHENTICATION_FAILURE`。共享目录在宿主可见，未能在客机里打开共享，未启动当前版本或导入假扩展。

## 实窗复验步骤

1. 在可交互的断网 Windows 客机中运行本分支。若通过只读共享交付，先用 `npm run tauri -- build --debug --no-bundle --config <隔离配置文件>` 构建调试程序，配置文件放在仓库外，将 `identifier` 设为 `com.quickpane.popupqa`，用新的应用数据目录。将调试程序、同级的 `resources/violentmonkey/` 和 `scripts/fixtures/popup-regression/` 放入共享，复制到客机独立目录后运行。若客机已有开发环境，可用同一隔离配置执行 `npm run tauri -- dev --config <隔离配置文件>`。
2. 在扩展管理页添加假扩展目录并固定到工具栏。分别从「打开面板」与工具栏图标打开，对比两个按钮的实际锚点。重复关闭再打开，检查只在扩展页就绪后显示且没有白屏。
3. 依次点击「小」「大」「小」「超出工作区」，验证放大、缩回和横纵滚动，滚到右侧和底部标记。把主窗口移到屏边，验证工作区约束。有条件时在分数 DPI、负坐标副屏复验。
4. 依次触发 `alert`、`confirm`、`prompt`。检查 `alert` 确认后继续执行，`confirm` 确认和取消分别得到 `true`、`false`，`prompt` 分别得到输入文本、空字符串和 `null`。每次关闭对话框后，检查面板仍可操作，再点击主窗口或其它客机窗口，检查面板收起。
5. 加载过程中分别通过全局快捷键、托盘、应用锁定收起，尝试关闭窗口或改开另一个扩展。检查旧面板没有迟到弹出，新面板独立显示。另行模拟监听安装失败，验证面板仍可打开并可通过 Alt+F4 或收起主窗口关闭。

## 自动化证据

- `npm test` 覆盖测量脚本和窗口接线（48 项全通过），`npm run build` 检查类型与前端构建。
- 本轮 Rust 定向回归在仓库外测试二进制副本嵌入 Common-Controls v6 清单后运行，12 项全通过；新增项覆盖脚本对话框期间保留面板及结束后的收起行为。原始测试二进制因缺少该清单以 `0xc0000139 STATUS_ENTRYPOINT_NOT_FOUND` 退出；仓库内测试产物未修改。分数 DPI 样例在修复前右缘为 1921 像素，工作区右缘为 1920 像素。先取整尺寸再限制位置后通过。
- Windows 注意：`cargo test --lib` 产出的测试 exe 缺 Common-Controls v6 清单会以 `0xc0000139 STATUS_ENTRYPOINT_NOT_FOUND` 直接退出。`rustc-link-arg-tests` 对 lib 单元测试无效，全局 `/MANIFEST:EMBED` 又与 tauri-build 的主程序清单冲突（CVT1100/LNK1123）。做法是构建后手工嵌入：`mt.exe -manifest <controls.manifest> -outputresource:target/debug/deps/quickpane_lib-<hash>.exe;#1`，再直接运行该 exe。本机清单放在仓库外。
