import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const app = await readFile(new URL("../src-tauri/src/lib.rs", import.meta.url), "utf8");
const windowing = await readFile(new URL("../src-tauri/src/windowing.rs", import.meta.url), "utf8");

test("重新打开扩展弹窗必须销毁旧窗口，避免 WebView 白屏旧状态", () => {
  const popup = app.slice(
    app.indexOf("async fn show_extension_popup"),
    app.indexOf("fn toggle_extension_pin"),
  );
  const reuse = popup.slice(
    popup.indexOf('if let Some(popup) = app.get_webview_window("extension-popup")'),
    popup.indexOf("let mut builder"),
  );
  assert.match(reuse, /popup\.destroy\(\)/);
  assert.doesNotMatch(reuse, /popup\.show\(\)/);
  assert.doesNotMatch(reuse, /popup\.navigate\(/);
});

test("窗口状态只恢复主窗口，不能显示隐藏的扩展宿主", () => {
  const registration = app.slice(
    app.indexOf("tauri_plugin_window_state::Builder"),
    app.indexOf("tauri_plugin_global_shortcut::Builder"),
  );
  assert.match(registration, /\.with_filter\(\|label\| label == "main"\)/);
});

test("新建扩展面板必须等扩展页加载完成后再显示", () => {
  const popup = app.slice(
    app.indexOf("async fn show_extension_popup"),
    app.indexOf("fn toggle_extension_pin"),
  );
  assert.match(popup, /\.visible\(false\)\.on_page_load/);
  assert.match(popup, /PageLoadEvent::Finished/);
  assert.match(popup, /let url = payload\.url\(\)\.as_str\(\)/);
  assert.match(popup, /!windowing::popup_document_matches\(&expected, url, url\)/);
  // 首显逻辑收进 windowing：加载完成回调只负责测量与请求显示，尺寸与存活校验在状态机里。
  assert.match(popup, /windowing::show_prepared_popup\(/);
  assert.match(windowing, /first_show_size\(eligible\)[\s\S]*?\.show\(generation, popup\)/);
});

test("无法监听点外时仍导航到扩展页，必要配置失败则清理窗口", () => {
  const popup = app.slice(app.indexOf("async fn show_extension_popup"), app.indexOf("fn toggle_extension_pin"));
  assert.match(popup, /if let Err\(error\) = windowing::watch_popup_outside_clicks\([\s\S]*?eprintln![\s\S]*?popup\.navigate\(parsed\)/);
  assert.match(popup, /if setup\.is_err\(\)[\s\S]*?popup\.destroy\(\)/);
});

test("文件选择器的插件初始化不替换原生脚本对话框", () => {
  assert.doesNotMatch(app, /\.plugin\(tauri_plugin_dialog::init\(\)\)/);
  assert.match(app, /impl tauri::plugin::Plugin<tauri::Wry> for NativeFileDialogs [\s\S]*?tauri_plugin_dialog::init\(\)\.initialize\(app, config\)/);
  assert.doesNotMatch(app, /fn initialization_script/);
});

test("新请求通过校验才替换旧面板，且准备阶段已监听点外", () => {
  const popup = app.slice(app.indexOf("async fn show_extension_popup"), app.indexOf("fn toggle_extension_pin"));
  assert.match(popup, /\.request\(\)[\s\S]*?watch_popup_outside_clicks\([\s\S]*?ensure_loaded\([\s\S]*?page_url\([\s\S]*?\.activate\(generation\)/);
});

test("监听实际前台窗口切换，并在监听线程退出时卸载", () => {
  assert.match(windowing, /SetWinEventHook\(\s*EVENT_SYSTEM_FOREGROUND,\s*EVENT_SYSTEM_FOREGROUND,[\s\S]*?Some\(foreground_changed\)/);
  assert.match(windowing, /UnhookWinEvent\(foreground_hook\)/);
  assert.match(windowing, /UnhookWindowsHookEx\(mouse_hook\)/);
});
