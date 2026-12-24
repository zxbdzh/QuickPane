# 参与 QuickPane / Contributing

[README.en.md](README.en.md) · [README.md](README.md) · [Pull Requests](https://github.com/zxbdzh/QuickPane/pulls)

先看 [开发环境](README.md#开发) 和 [项目约定](AGENTS.md)。从 `main` 建分支。遇到按键问题，请区分「从其他程序呼出窗口」与「窗口内切换标签」，用公开网页复现，不要上传浏览器数据。

- 地址栏匹配：附输入词和预期顺序，运行 `npm test`。
- 界面和原生交互：运行 `npm run build`、`cargo check --manifest-path src-tauri/Cargo.toml`。用 `npm run tauri dev` 验证显示、隐藏、恢复焦点和媒体静音。说明 Windows 版本和未覆盖项。
- 文档：核对两种语言的链接、快捷键与步骤。

**English** · Branch from `main`. Follow [Development](README.en.md#development) and the checks above for the affected area. Test window changes with a public page: show, hide, restore focus and check audio. Include Windows version and any untested paths. Never attach profile data.
