// Windows 的 TaskDialogIndirect 依赖 Common Controls v6，单测复用 Tauri 生成的清单。
#[cfg(all(test, windows, target_env = "msvc"))]
#[link(name = "resource")]
extern "C" {}

mod browser;
mod extensions;
#[cfg(windows)]
mod popup_resize;
mod session_snapshot;
mod state;
mod update_routes;
mod windowing;
mod workspace;

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use browser::{
    activate_tab, browser_data_dir, close_tab, create_tab, emit_snapshot, ensure_tab_webview,
    eval_active, hibernate_idle_tabs, navigate_tab, proxy_browser_args, recreate_tab_webviews,
    reload_active, resize_tabs, restore_closed_tab as restore_closed_tab_record, set_all_muted,
    set_shell_mode, set_tab_muted as set_tab_muted_record, set_tab_pinned as set_tab_pinned_record,
    set_zoom,
};
use chrono::Utc;
use serde::Deserialize;
use state::{AppSnapshot, AppState, Bookmark, QuickLink};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    AppHandle, Emitter, LogicalPosition, Manager, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::GlobalShortcutExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;
use url::Url;
use uuid::Uuid;
use windowing::{
    check_auto_lock, hide_window, install_session_lock_listener, install_tray, lock_app, quit_app,
    register_shortcut, show_window, validate_shortcut,
};

#[tauri::command]
fn get_snapshot(state: tauri::State<'_, AppState>) -> AppSnapshot {
    state.snapshot()
}

fn require_unlocked(app: &AppHandle) -> Result<(), String> {
    let state = app
        .try_state::<AppState>()
        .ok_or_else(|| "应用状态不可用".to_string())?;
    let runtime = state
        .inner
        .lock()
        .map_err(|_| "应用状态无法读取".to_string())?;
    if runtime.locked || runtime.first_run {
        Err("请先解锁 QuickPane".into())
    } else {
        Ok(())
    }
}

#[tauri::command]
async fn new_tab(
    app: AppHandle,
    url: Option<String>,
    activate: Option<bool>,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    create_tab(&app, url, activate.unwrap_or(true))
}

#[tauri::command]
async fn select_tab(app: AppHandle, tab_id: String) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    activate_tab(&app, &tab_id).await
}

#[tauri::command]
async fn remove_tab(app: AppHandle, tab_id: String) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    close_tab(&app, &tab_id).await
}

#[tauri::command]
fn set_tab_pinned(app: AppHandle, tab_id: String, pinned: bool) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    set_tab_pinned_record(&app, &tab_id, pinned)
}

#[tauri::command]
async fn restore_closed_tab(app: AppHandle, tab_id: Option<String>) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    restore_closed_tab_record(&app, tab_id.as_deref()).await
}

#[tauri::command]
async fn create_workspace(app: AppHandle, name: String) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    workspace::create_workspace(&app, &name)
}

#[tauri::command]
async fn rename_workspace(
    app: AppHandle,
    workspace_id: String,
    name: String,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    workspace::rename_workspace(&app, &workspace_id, &name)
}

#[tauri::command]
async fn remove_workspace(app: AppHandle, workspace_id: String) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    workspace::remove_workspace(&app, &workspace_id)
}

#[tauri::command]
async fn switch_workspace(app: AppHandle, workspace_id: String) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    workspace::switch_workspace(&app, &workspace_id)
}

#[tauri::command]
async fn move_tab_to_workspace(
    app: AppHandle,
    tab_id: String,
    workspace_id: String,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    workspace::move_tab_to_workspace(&app, &tab_id, &workspace_id)
}

#[tauri::command]
async fn apply_tab_batch(
    app: AppHandle,
    update: workspace::TabBatchUpdate,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    workspace::apply_tab_batch(&app, &update)
}

#[tauri::command]
async fn save_session_snapshot(app: AppHandle, name: String) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    session_snapshot::save_session_snapshot(&app, &name)
}

#[tauri::command]
async fn delete_session_snapshot(
    app: AppHandle,
    snapshot_id: String,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    session_snapshot::delete_session_snapshot(&app, &snapshot_id)
}

#[tauri::command]
async fn rename_session_snapshot(
    app: AppHandle,
    snapshot_id: String,
    name: String,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    session_snapshot::rename_session_snapshot(&app, &snapshot_id, &name)
}

#[tauri::command]
async fn restore_session_snapshot(
    app: AppHandle,
    snapshot_id: String,
    as_new_workspace: bool,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    session_snapshot::restore_session_snapshot(&app, &snapshot_id, as_new_workspace)
}

#[tauri::command]
fn set_tab_muted(app: AppHandle, tab_id: String, muted: bool) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    set_tab_muted_record(&app, &tab_id, muted)
}

#[tauri::command]
async fn navigate(app: AppHandle, tab_id: String, input: String) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    navigate_tab(&app, &tab_id, &input).await
}

#[tauri::command]
fn reload(app: AppHandle) -> Result<(), String> {
    require_unlocked(&app)?;
    reload_active(&app)
}

#[tauri::command]
fn go_back(app: AppHandle) -> Result<(), String> {
    require_unlocked(&app)?;
    eval_active(&app, "history.back()")
}

#[tauri::command]
fn go_forward(app: AppHandle) -> Result<(), String> {
    require_unlocked(&app)?;
    eval_active(&app, "history.forward()")
}

#[tauri::command]
fn find_in_page(app: AppHandle) -> Result<(), String> {
    require_unlocked(&app)?;
    eval_active(
        &app,
        "window.find(prompt('在页面中查找') || '', false, false, true)",
    )
}

#[tauri::command]
fn zoom_page(app: AppHandle, scale: f64) -> Result<(), String> {
    require_unlocked(&app)?;
    set_zoom(&app, scale)
}

#[tauri::command]
fn show_shell(app: AppHandle, visible: bool) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    set_shell_mode(&app, visible)
}

#[tauri::command]
fn set_shell_expanded(app: AppHandle, expanded: bool) -> Result<(), String> {
    require_unlocked(&app)?;
    browser::set_shell_expanded(&app, expanded)
}

#[tauri::command]
async fn set_window_always_on_top(app: AppHandle, enabled: bool) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    windowing::set_window_always_on_top(&app, enabled)
}

#[tauri::command]
fn hide_to_tray(app: AppHandle) -> Result<(), String> {
    require_unlocked(&app)?;
    hide_window(&app);
    Ok(())
}

#[tauri::command]
fn show_from_tray(app: AppHandle) -> Result<(), String> {
    require_unlocked(&app)?;
    show_window(&app);
    Ok(())
}

#[tauri::command]
fn exit_app(app: AppHandle) {
    quit_app(&app);
}

#[tauri::command]
fn set_global_shortcut(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    shortcut: String,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    let previous = state
        .inner
        .lock()
        .map_err(|_| "应用状态无法读取".to_string())?
        .data
        .settings
        .shortcut
        .clone();
    if let Err(error) = register_shortcut(&app, &shortcut) {
        if let Some(old) = previous.as_deref() {
            let _ = register_shortcut(&app, old);
        }
        return Err(error);
    }
    state.mutate(|runtime| runtime.data.settings.shortcut = Some(shortcut))?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsUpdate {
    shortcut: Option<String>,
    palette_shortcut: String,
    autostart: bool,
    home_url: String,
    search_template: String,
    history_days: u32,
    lock_on_system_lock: bool,
    auto_lock_after_hide_seconds: u32,
    quick_links: Vec<QuickLink>,
    proxy_mode: String,
    proxy_url: String,
    tab_hibernation_minutes: u32,
}

fn normalized_shortcut(value: &str) -> String {
    value
        .split('+')
        .map(|part| part.trim().to_ascii_lowercase())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("+")
}

fn validate_panel_shortcuts(update: &SettingsUpdate) -> Result<(), String> {
    let configured = [(update.palette_shortcut.trim(), "快速切换面板")];
    for (shortcut, label) in configured {
        if shortcut.is_empty() {
            return Err(format!("{label}快捷键不能为空"));
        }
        validate_shortcut(shortcut)?;
    }
    if let Some(shortcut) = update
        .shortcut
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        validate_shortcut(shortcut)?;
    }
    let mut seen = Vec::new();
    for (shortcut, label) in configured.into_iter().chain(
        update
            .shortcut
            .as_deref()
            .map(|value| (value.trim(), "显示 / 隐藏 QuickPane")),
    ) {
        let normalized = normalized_shortcut(shortcut);
        if seen.iter().any(|(value, _)| *value == normalized) {
            return Err(format!("{label}与其他快捷键冲突"));
        }
        seen.push((normalized, label));
    }
    for fixed in [
        "Ctrl+Tab",
        "Ctrl+Shift+Tab",
        "Ctrl+T",
        "Ctrl+Shift+T",
        "Ctrl+L",
        "Ctrl+W",
        "Ctrl+K",
        "Ctrl+H",
        "Ctrl+J",
        "Ctrl+D",
        "Ctrl+F",
        "Ctrl+=",
        "Ctrl+-",
        "Ctrl+0",
    ] {
        if seen
            .iter()
            .any(|(value, _)| *value == normalized_shortcut(fixed))
        {
            return Err("快捷键与内置浏览器快捷键冲突".into());
        }
    }
    Ok(())
}

fn apply_global_shortcut(app: &AppHandle, shortcut: Option<&str>) -> Result<(), String> {
    match shortcut.filter(|value| !value.trim().is_empty()) {
        Some(value) => register_shortcut(app, value),
        None => app
            .global_shortcut()
            .unregister_all()
            .map_err(|error| error.to_string()),
    }
}

fn validate_proxy_url(value: &str) -> Result<(), String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("代理地址格式无效".into());
    }
    let normalized = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("http://{trimmed}")
    };
    let url = Url::parse(&normalized)
        .map_err(|_| "代理地址格式无效，示例：http://127.0.0.1:7890".to_string())?;
    if !matches!(url.scheme(), "http" | "https" | "socks4" | "socks5")
        || url.host_str().is_none()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || url.port().is_none()
    {
        return Err("代理地址仅支持 scheme://host:port 格式".into());
    }
    Ok(())
}

#[tauri::command]
async fn update_settings(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    update: SettingsUpdate,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    if !update.home_url.starts_with("http://") && !update.home_url.starts_with("https://") {
        return Err("主页必须是 HTTP 或 HTTPS 地址".into());
    }
    if !update.search_template.starts_with("https://")
        || !update.search_template.contains("{query}")
    {
        return Err("搜索地址必须使用 HTTPS，并包含 {query}".into());
    }
    if !(1..=3650).contains(&update.history_days) {
        return Err("历史保留天数必须在 1 到 3650 之间".into());
    }
    if !matches!(update.auto_lock_after_hide_seconds, 0 | 60 | 300 | 900) {
        return Err("隐藏后自动锁定时间无效".into());
    }
    if ![0, 5, 15, 30, 60].contains(&update.tab_hibernation_minutes) {
        return Err("标签休眠时间无效".into());
    }
    if update.quick_links.len() > 12 {
        return Err("快捷站点最多 12 个".into());
    }
    for link in &update.quick_links {
        let title = link.title.trim();
        let url = Url::parse(link.url.trim()).map_err(|_| "快捷站点网址格式无效".to_string())?;
        if title.is_empty() || !matches!(url.scheme(), "http" | "https") {
            return Err("快捷站点必须填写名称和 HTTP/HTTPS 地址".into());
        }
    }
    if !["system", "direct", "custom"].contains(&update.proxy_mode.as_str()) {
        return Err("代理模式无效".into());
    }
    if update.proxy_mode == "custom" {
        if update.proxy_url.trim().is_empty() {
            return Err("自定义代理模式必须填写代理地址".into());
        }
        validate_proxy_url(&update.proxy_url)?;
    }
    validate_panel_shortcuts(&update)?;

    // 自启动是外部副作用，状态提交失败时恢复注册表状态。
    let previous_settings = state
        .inner
        .lock()
        .map_err(|_| "应用状态无法读取".to_string())?
        .data
        .settings
        .clone();
    let proxy_changed = previous_settings.proxy_mode != update.proxy_mode
        || previous_settings.proxy_url.trim() != update.proxy_url.trim();
    let shortcut_changed = previous_settings.shortcut != update.shortcut;
    if shortcut_changed {
        if let Err(error) = apply_global_shortcut(&app, update.shortcut.as_deref()) {
            let _ = apply_global_shortcut(&app, previous_settings.shortcut.as_deref());
            return Err(error);
        }
    }
    if update.autostart != previous_settings.autostart {
        let result = if update.autostart {
            app.autolaunch().enable()
        } else {
            app.autolaunch().disable()
        };
        if let Err(error) = result {
            let not_found = error.to_string().contains("os error 2");
            if update.autostart || !not_found {
                if shortcut_changed {
                    let _ = apply_global_shortcut(&app, previous_settings.shortcut.as_deref());
                }
                return Err(error.to_string());
            }
        }
    }

    let home_url = update.home_url;
    let search_template = update.search_template;
    let proxy_mode = update.proxy_mode;
    let proxy_url = update.proxy_url.trim().to_string();
    let quick_links = update.quick_links;
    if let Err(error) = state.mutate(|runtime| {
        let settings = &mut runtime.data.settings;
        settings.shortcut = update.shortcut.clone();
        settings.palette_shortcut = update.palette_shortcut.trim().to_string();
        settings.autostart = update.autostart;
        settings.home_url = home_url;
        settings.search_template = search_template;
        settings.history_days = update.history_days;
        settings.lock_on_system_lock = update.lock_on_system_lock;
        settings.auto_lock_after_hide_seconds = update.auto_lock_after_hide_seconds;
        settings.quick_links = quick_links;
        settings.proxy_mode = proxy_mode;
        settings.proxy_url = proxy_url;
        settings.tab_hibernation_minutes = update.tab_hibernation_minutes;
    }) {
        if update.autostart != previous_settings.autostart {
            let _ = if previous_settings.autostart {
                app.autolaunch().enable()
            } else {
                app.autolaunch().disable()
            };
        }
        if shortcut_changed {
            let _ = apply_global_shortcut(&app, previous_settings.shortcut.as_deref());
        }
        return Err(error);
    }
    if proxy_changed {
        if let Err(error) = recreate_tab_webviews(&app).await {
            // 尽量恢复可持久化设置和自启动；WebView 重建本身仍可能受环境影响。
            let _ = state.mutate(|runtime| {
                let popup_sizes = std::mem::take(&mut runtime.data.settings.extension_popup_sizes);
                let popup_windows =
                    std::mem::take(&mut runtime.data.settings.extension_popup_windows);
                runtime.data.settings = previous_settings.clone();
                runtime.data.settings.extension_popup_sizes = popup_sizes;
                runtime.data.settings.extension_popup_windows = popup_windows;
            });
            if update.autostart != previous_settings.autostart {
                let _ = if previous_settings.autostart {
                    app.autolaunch().enable()
                } else {
                    app.autolaunch().disable()
                };
            }
            let _ = recreate_tab_webviews(&app).await;
            if shortcut_changed {
                let _ = apply_global_shortcut(&app, previous_settings.shortcut.as_deref());
            }
            return Err(error);
        }
    }
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[tauri::command]
async fn list_extensions(app: AppHandle) -> Result<Vec<extensions::ExtInfo>, String> {
    require_unlocked(&app)?;
    extensions::ensure_loaded(&app).await?;
    Ok(extensions::list(&app))
}

static TAB_MENU_TARGET: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// 标签右键菜单使用 Windows 原生菜单，避免独立 WebView 窗口的焦点与销毁竞态。
#[tauri::command]
fn show_tab_menu_window(app: AppHandle, tab_id: String, x: f64, y: f64) -> Result<(), String> {
    require_unlocked(&app)?;
    let (active, pinned, muted) = {
        let state = app.state::<AppState>();
        let runtime = state
            .inner
            .lock()
            .map_err(|_| "应用状态无法读取".to_string())?;
        let tab = runtime
            .data
            .tabs
            .iter()
            .find(|tab| tab.id == tab_id)
            .ok_or_else(|| "标签页不存在".to_string())?;
        (
            runtime.data.active_tab_id.as_deref() == Some(tab_id.as_str()),
            tab.pinned,
            tab.muted,
        )
    };
    *TAB_MENU_TARGET
        .lock()
        .map_err(|_| "标签菜单状态异常".to_string())? = Some(tab_id);

    let activate = MenuItem::with_id(
        &app,
        "tab-menu-activate",
        "激活标签页",
        !active,
        None::<&str>,
    )
    .map_err(|error| error.to_string())?;
    let pin = MenuItem::with_id(
        &app,
        "tab-menu-pin",
        if pinned {
            "取消固定"
        } else {
            "固定标签页"
        },
        true,
        None::<&str>,
    )
    .map_err(|error| error.to_string())?;
    let mute = MenuItem::with_id(
        &app,
        "tab-menu-mute",
        if muted {
            "取消静音"
        } else {
            "静音标签页"
        },
        true,
        None::<&str>,
    )
    .map_err(|error| error.to_string())?;
    let separator = PredefinedMenuItem::separator(&app).map_err(|error| error.to_string())?;
    let close = MenuItem::with_id(&app, "tab-menu-close", "关闭标签页", true, None::<&str>)
        .map_err(|error| error.to_string())?;
    let menu = Menu::with_items(&app, &[&activate, &pin, &mute, &separator, &close])
        .map_err(|error| error.to_string())?;
    let main = app
        .get_window("main")
        .ok_or_else(|| "主窗口不存在".to_string())?;
    main.popup_menu_at(&menu, LogicalPosition::new(x, y))
        .map_err(|error| error.to_string())
}

fn run_tab_menu_action(app: &AppHandle, action: &str) {
    let Some(tab_id) = TAB_MENU_TARGET
        .lock()
        .ok()
        .and_then(|target| target.clone())
    else {
        return;
    };
    match action {
        "tab-menu-activate" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = activate_tab(&app, &tab_id).await;
            });
        }
        "tab-menu-pin" => {
            let pinned = app
                .state::<AppState>()
                .inner
                .lock()
                .ok()
                .and_then(|runtime| {
                    runtime
                        .data
                        .tabs
                        .iter()
                        .find(|tab| tab.id == tab_id)
                        .map(|tab| tab.pinned)
                });
            if let Some(pinned) = pinned {
                let _ = set_tab_pinned_record(app, &tab_id, !pinned);
            }
        }
        "tab-menu-mute" => {
            let muted = app
                .state::<AppState>()
                .inner
                .lock()
                .ok()
                .and_then(|runtime| {
                    runtime
                        .data
                        .tabs
                        .iter()
                        .find(|tab| tab.id == tab_id)
                        .map(|tab| tab.muted)
                });
            if let Some(muted) = muted {
                let _ = set_tab_muted_record(app, &tab_id, !muted);
            }
        }
        "tab-menu-close" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = close_tab(&app, &tab_id).await;
            });
        }
        _ => {}
    }
}
#[tauri::command]
async fn install_extension(app: AppHandle) -> Result<Vec<extensions::ExtInfo>, String> {
    require_unlocked(&app)?;
    let folder = app
        .dialog()
        .file()
        .set_title("选择包含 manifest.json 的扩展文件夹")
        .blocking_pick_folder()
        .and_then(|path| path.into_path().ok());
    let Some(folder) = folder else {
        return Ok(extensions::list(&app));
    };
    require_unlocked(&app)?;
    extensions::install_from_folder(&app, &folder)?;
    require_unlocked(&app)?;
    extensions::ensure_loaded(&app).await?;
    recreate_tab_webviews(&app).await?;
    Ok(extensions::list(&app))
}

#[tauri::command]
async fn remove_extension(
    app: AppHandle,
    extension_id: String,
) -> Result<Vec<extensions::ExtInfo>, String> {
    require_unlocked(&app)?;
    extensions::check_id(&extension_id)?;
    extensions::update_runtime(&app, &extension_id, None).await?;
    extensions::remove(&app, &extension_id)?;
    app.state::<AppState>().mutate(|runtime| {
        runtime.data.settings.forget_popup(&extension_id);
    })?;
    require_unlocked(&app)?;
    recreate_tab_webviews(&app).await?;
    Ok(extensions::list(&app))
}

#[tauri::command]
async fn set_extension_enabled(
    app: AppHandle,
    extension_id: String,
    enabled: bool,
) -> Result<Vec<extensions::ExtInfo>, String> {
    require_unlocked(&app)?;
    extensions::check_id(&extension_id)?;
    if !enabled {
        extensions::update_runtime(&app, &extension_id, Some(false)).await?;
    }
    extensions::set_enabled(&app, &extension_id, enabled)?;
    if enabled {
        extensions::update_runtime(&app, &extension_id, Some(true)).await?;
    }
    require_unlocked(&app)?;
    recreate_tab_webviews(&app).await?;
    Ok(extensions::list(&app))
}

#[tauri::command]
async fn open_extension_options(
    app: AppHandle,
    extension_id: String,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    extensions::ensure_loaded(&app).await?;
    require_unlocked(&app)?;
    let mut url = extensions::page_url(&app, &extension_id, true)?;
    if extension_id == extensions::BUILTIN_ID {
        url.set_fragment(Some("scripts"));
    }
    create_tab(&app, Some(url.to_string()), true)
}

/// 在置顶小窗中打开扩展面板（chrome-extension:// 页面）。
/// WebView2 没有工具栏弹出面板的宿主，用与标签页相同 WebView2 环境的独立窗口承载。
/// anchor 是触发按钮在主窗口客户区内的 CSS 矩形。
#[tauri::command]
async fn show_extension_popup(
    app: AppHandle,
    extension_id: String,
    anchor: windowing::PopupAnchor,
) -> Result<(), String> {
    require_unlocked(&app)?;
    let main = app.get_window("main").ok_or("主窗口不存在")?;
    let placement = anchor.resolve(&main)?;
    let windowed = app
        .state::<AppState>()
        .inner
        .lock()
        .map_err(|_| "应用状态无法读取")?
        .data
        .settings
        .extension_popup_windows
        .contains(&extension_id);
    let lifetime = app.state::<windowing::PopupGeneration>();
    let generation = lifetime.begin_request(windowed, |generation| {
        #[cfg(windows)]
        return windowing::watch_popup_outside_clicks(&main, generation);
        #[cfg(not(windows))]
        Ok(())
    });
    let result = async {
        extensions::ensure_loaded(&app).await?;
        if !windowing::popup_can_show(&app, generation) {
            return Ok(());
        }
        let parsed = extensions::page_url(&app, &extension_id, false)?;
        // Chrome 给扩展弹窗的排版上限是 800×600：先按上限排版，测到内容尺寸后再收缩。
        // 初始视口若比扩展自己设计的宽度（常见 320–480）还窄，中文折行和网格列宽会
        // 按错误宽度定型，事后测量找不回真实宽度。
        let remembered = app
            .state::<AppState>()
            .inner
            .lock()
            .map_err(|_| "应用状态无法读取")?
            .data
            .settings
            .extension_popup_sizes
            .get(&extension_id)
            .copied()
            .filter(|size| size.valid());
        let manual = remembered.is_some();
        let layout_size = remembered
            .map(|size| (size.width, size.height))
            .unwrap_or((800.0, 600.0));
        // 每次打开重新按当前按钮定位；小屏裁剪只影响窗口，不回写记忆尺寸。
        let presentation = std::sync::Arc::new(std::sync::Mutex::new(
            windowing::PopupPresentation::new(layout_size, manual, windowed),
        ));

        // 必须与标签页 WebView 共享数据目录和环境参数（扩展、代理），否则 WebView2
        // 会因环境不一致而创建失败，且扩展在该窗口中不可用。
        let (data_dir, proxy_args) = {
            let state = app.state::<AppState>();
            let guard = state.inner.lock().map_err(|_| "应用状态无法读取")?;
            (
                browser_data_dir(&app)?,
                proxy_browser_args(
                    &guard.data.settings.proxy_mode,
                    &guard.data.settings.proxy_url,
                ),
            )
        };

        // 同一窗口标签串行替换；旧面板只有在必要校验通过后才退出。
        static OPEN_LOCK: tauri::async_runtime::Mutex<()> =
            tauri::async_runtime::Mutex::const_new(());
        let _open = OPEN_LOCK.lock().await;
        if !windowing::popup_can_show(&app, generation) {
            return Ok(());
        }
        let previous = app.get_webview_window("extension-popup");
        let wait_for_removal = previous.is_some();
        if !lifetime.replace_previous(generation, || {
            // 旧 WebView 可能停在白屏状态，不能直接复用。
            if let Some(popup) = previous {
                popup.destroy().map_err(|error| error.to_string())?;
            }
            Ok(())
        })? {
            return Ok(());
        }
        if wait_for_removal {
            // destroy 走事件循环异步移除；标签未释放时重建会报 already exists。
            for _ in 0..50 {
                if app.get_webview_window("extension-popup").is_none() {
                    break;
                }
                tauri::async_runtime::spawn_blocking(|| {
                    std::thread::sleep(Duration::from_millis(20))
                })
                .await
                .map_err(|error| error.to_string())?;
            }
        }
        let mut builder = tauri::WebviewWindowBuilder::new(
            &app,
            "extension-popup",
            tauri::WebviewUrl::External(Url::parse("about:blank").unwrap()),
        )
        .title("扩展面板")
        .inner_size(layout_size.0, layout_size.1)
        .initialization_script(include_str!("extension-popup.js").replace(
            "__POPUP_URL__",
            &serde_json::to_string(parsed.as_str()).map_err(|e| e.to_string())?,
        ))
        .decorations(windowed)
        .always_on_top(!windowed)
        .skip_taskbar(!windowed)
        .resizable(true)
        .focused(windowed)
        .data_directory(data_dir)
        .browser_extensions_enabled(true);
        if let Some(args) = &proxy_args {
            builder = builder.additional_browser_args(args);
        }
        let app_for_navigation = app.clone();
        builder = builder.on_navigation(move |url| {
            let builtin_host =
                extensions::page_url(&app_for_navigation, extensions::BUILTIN_ID, false).ok();
            if builtin_host
                .as_ref()
                .is_some_and(|builtin| builtin.host_str() == url.host_str())
                && (url.path().starts_with("/options/") || url.path().starts_with("/confirm/"))
            {
                let app = app_for_navigation.clone();
                let url = url.to_string();
                tauri::async_runtime::spawn(async move {
                    if require_unlocked(&app).is_ok() {
                        let _ = create_tab(&app, Some(url), true);
                    }
                });
                return false;
            }
            true
        });
        builder = builder.on_new_window({
            let app = app.clone();
            move |url, _features| {
                // WebView2 事件里同步创建窗口会死锁，交给异步命令处理。
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = create_tab(&app, Some(url.to_string()), true);
                });
                tauri::webview::NewWindowResponse::Deny
            }
        });
        let expected = parsed.clone();
        let on_load = presentation.clone();
        builder = builder.visible(false).on_page_load(move |popup, payload| {
            // 扩展页脚本完成前窗口是白的；about:blank 和加载开始都不能显示。
            if !windowing::popup_load_ready(&expected, payload.url(), payload.event()) {
                return;
            }
            if let Ok(mut state) = on_load.lock() {
                state.loaded();
            }
            // load 之后再量一帧，优先采用完整样式下的尺寸；脚本没响应时短等后兜底。
            let _ = popup.eval("window.dispatchEvent(new Event('quickpane-popup-measure'))");
            let fallback_popup = popup.clone();
            let fallback_state = on_load.clone();
            tauri::async_runtime::spawn(async move {
                tauri::async_runtime::spawn_blocking(|| {
                    std::thread::sleep(Duration::from_millis(250))
                })
                .await
                .ok();
                let target = fallback_popup.clone();
                let _ = fallback_popup.run_on_main_thread(move || {
                    windowing::show_prepared_popup(&target, placement, generation, &fallback_state);
                });
            });
        });
        if !windowing::popup_can_show(&app, generation) {
            return Ok(());
        }
        let popup = builder.build().map_err(|error| error.to_string())?;
        let event_app = app.clone();
        popup.on_window_event(move |event| {
            if matches!(
                event,
                WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed
            ) {
                event_app
                    .state::<windowing::PopupGeneration>()
                    .cancel(generation);
            }
        });
        let setup = async {
            if !lifetime.attach(generation, &popup)? {
                return Err("扩展面板已收起".into());
            }
            if windowed {
                popup.center().map_err(|error| error.to_string())?;
            } else {
                windowing::resize_extension_popup(&popup, placement, layout_size, manual)?;
            }
            #[cfg(windows)]
            windowing::install_popup_resize(
                &popup,
                extension_id.clone(),
                generation,
                presentation.clone(),
            )
            .await?;
            #[cfg(windows)]
            if !windowed {
                if let Err(error) = windowing::install_popup_messages(
                    &popup,
                    parsed.clone(),
                    placement,
                    generation,
                    presentation.clone(),
                )
                .await
                {
                    eprintln!("扩展面板将使用默认尺寸：{error}");
                }
            }
            // 接管失败时终止半初始化面板，否则默认脚本框仍会裁掉按钮。
            #[cfg(windows)]
            windowing::install_popup_dialogs(&popup, parsed.clone(), generation)
                .await
                .map_err(|error| format!("无法初始化扩展面板对话框：{error}"))?;
            extensions::load_profile(&app, popup.as_ref()).await?;
            if !windowing::popup_can_show(&app, generation) {
                return Err("扩展面板已收起".into());
            }
            // 先确认注册完成再首次导航，避免扩展页被当成不存在的资源拦截。
            popup.navigate(parsed).map_err(|error| error.to_string())
        }
        .await;
        lifetime.finish_setup(
            generation,
            setup,
            || windowing::popup_can_show(&app, generation),
            || {
                let _ = popup.destroy();
            },
        )
    }
    .await;
    // 校验失败只撤销自己的请求，不影响仍然可收起的旧面板。
    if result.is_err() {
        lifetime.cancel(generation);
    }
    result
}

#[tauri::command]
fn set_extension_popup_window(
    app: AppHandle,
    extension_id: String,
    enabled: bool,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    extensions::check_id(&extension_id)?;
    if !extensions::list(&app)
        .iter()
        .any(|extension| extension.id == extension_id)
    {
        return Err("扩展不存在".into());
    }
    let state = app.state::<AppState>();
    state.mutate(|runtime| {
        runtime
            .data
            .settings
            .set_popup_window(extension_id, enabled);
    })?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[tauri::command]
fn reset_extension_popup_size(app: AppHandle, extension_id: String) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    extensions::check_id(&extension_id)?;
    let state = app.state::<AppState>();
    state.mutate(|runtime| {
        runtime
            .data
            .settings
            .extension_popup_sizes
            .remove(&extension_id);
    })?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

/// 固定/取消固定扩展到导航栏（仅持久化 id 列表，图标随快照刷新）。
#[tauri::command]
fn toggle_extension_pin(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    extension_id: String,
    pinned: bool,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    extensions::check_id(&extension_id)?;
    state.mutate(|runtime| {
        let pins = &mut runtime.data.settings.pinned_extensions;
        if pinned {
            if !pins.contains(&extension_id) {
                pins.push(extension_id);
            }
        } else {
            pins.retain(|id| id != &extension_id);
        }
    })?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

/// 检查更新后的待安装更新，由 install_update 消费。
#[derive(Default)]
pub struct UpdateState(std::sync::Mutex<Option<tauri_plugin_updater::Update>>);

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    version: String,
    notes: Option<String>,
    pub_date: Option<String>,
}

#[tauri::command]
async fn check_update(
    app: AppHandle,
    state: tauri::State<'_, UpdateState>,
) -> Result<Option<UpdateInfo>, String> {
    require_unlocked(&app)?;
    let update = app
        .updater_builder()
        .configure_client(|client| {
            client
                .connect_timeout(Duration::from_secs(4))
                .read_timeout(Duration::from_secs(10))
        })
        .build()
        .map_err(|error| error.to_string())?
        .check()
        .await
        .map_err(|error| error.to_string())?;
    require_unlocked(&app)?;
    Ok(match update {
        Some(update) => {
            // 镜像清单不能指定任意下载主机；另保留发行时配置的对象存储目录。
            let url = update.download_url.as_str();
            let configured = app
                .config()
                .plugins
                .0
                .get("updater")
                .and_then(|config| config["endpoints"].as_array())
                .into_iter()
                .flatten()
                .filter_map(|entry| entry.as_str()?.strip_suffix("latest.json"))
                .any(|base| url.starts_with(base) && !base.contains("/https://"));
            if !url.starts_with(update_routes::RELEASES) && !configured {
                return Err("更新包地址与发行源不匹配".into());
            }
            let info = UpdateInfo {
                version: update.version.clone(),
                notes: update.body.clone(),
                pub_date: update.date.map(|date| date.to_string()),
            };
            *state.0.lock().map_err(|_| "更新状态异常".to_string())? = Some(update);
            Some(info)
        }
        None => {
            *state.0.lock().map_err(|_| "更新状态异常".to_string())? = None;
            None
        }
    })
}

/// 下载并安装待安装更新，进度经 update-progress 事件推送，完成后应用自动重启。
#[tauri::command]
async fn install_update(
    app: AppHandle,
    state: tauri::State<'_, UpdateState>,
) -> Result<(), String> {
    require_unlocked(&app)?;
    let mut update = state
        .0
        .lock()
        .map_err(|_| "更新状态异常".to_string())?
        .clone()
        .ok_or_else(|| "没有待安装的更新，请先检查更新".to_string())?;
    require_unlocked(&app)?;
    let mut last = String::new();
    let mut payload = None;
    for route in update_routes::routes(update.download_url.as_str()) {
        require_unlocked(&app)?;
        update.download_url = route.url.parse().map_err(|_| "更新地址无效")?;
        let downloaded = AtomicU64::new(0);
        let result = update
            .download(
                |chunk, total| {
                    let downloaded =
                        downloaded.fetch_add(chunk as u64, Ordering::Relaxed) + chunk as u64;
                    let _ = app.emit(
                        "update-progress",
                        serde_json::json!({ "downloaded": downloaded, "total": total }),
                    );
                },
                || {},
            )
            .await;
        route.record(result.is_ok());
        match result {
            Ok(bytes) => {
                payload = Some(bytes);
                break;
            }
            Err(error) => last = error.to_string(),
        }
    }
    // download 已完成签名校验。安装失败不能当作断流重试。
    require_unlocked(&app)?;
    update
        .install(payload.ok_or(last)?)
        .map_err(|error| error.to_string())?;
    app.restart();
}

#[tauri::command]
fn add_bookmark(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    title: String,
    url: String,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err("只能收藏网页地址".into());
    }
    state.mutate(|runtime| {
        if let Some(existing) = runtime
            .data
            .bookmarks
            .iter_mut()
            .find(|item| item.url == url)
        {
            existing.title = title;
        } else {
            runtime.data.bookmarks.insert(
                0,
                Bookmark {
                    id: Uuid::new_v4().simple().to_string(),
                    title,
                    url,
                    created_at: Utc::now(),
                },
            );
        }
    })?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[tauri::command]
fn remove_bookmark(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    bookmark_id: String,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    state.mutate(|runtime| runtime.data.bookmarks.retain(|item| item.id != bookmark_id))?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[tauri::command]
fn clear_history(app: AppHandle, state: tauri::State<'_, AppState>) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    state.mutate(|runtime| runtime.data.history.clear())?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[tauri::command]
fn clear_downloads(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    state.mutate(|runtime| runtime.data.downloads.clear())?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[tauri::command]
fn open_download(app: AppHandle, path: String) -> Result<(), String> {
    require_unlocked(&app)?;
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn clear_site_data(app: AppHandle) -> Result<(), String> {
    require_unlocked(&app)?;
    if let Some(webview) = app
        .webviews()
        .values()
        .find(|webview| webview.label().starts_with("tab-"))
    {
        webview
            .clear_all_browsing_data()
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
fn set_app_password(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    current_password: Option<String>,
    new_password: String,
) -> Result<AppSnapshot, String> {
    let (has_password, first_run) = {
        let runtime = state
            .inner
            .lock()
            .map_err(|_| "应用状态无法读取".to_string())?;
        (
            runtime.data.settings.password_hash.is_some(),
            runtime.first_run,
        )
    };
    // 首次设置时应用尚未解锁，这是唯一允许写入密码的锁定状态。
    if !first_run {
        require_unlocked(&app)?;
    }
    if has_password
        && current_password
            .as_deref()
            .is_none_or(|password| !state.verify_password(password))
    {
        return Err("当前应用密码不正确".into());
    }
    let hash = AppState::hash_password(&new_password)?;
    state.mutate(|runtime| {
        runtime.data.settings.password_hash = Some(hash);
        runtime.locked = false;
        runtime.first_run = false;
    })?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[tauri::command]
fn disable_app_password(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    current_password: String,
) -> Result<AppSnapshot, String> {
    require_unlocked(&app)?;
    if !state.verify_password(&current_password) {
        return Err("当前应用密码不正确".into());
    }
    state.mutate(|runtime| {
        runtime.data.settings.password_hash = None;
        runtime.locked = false;
    })?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[tauri::command]
async fn unlock_app(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    password: String,
) -> Result<AppSnapshot, String> {
    if !state.verify_password(&password) {
        return Err("应用密码不正确".into());
    }
    let active = state.mutate(|runtime| {
        runtime.locked = false;
        runtime.first_run = false;
        runtime.shell_mode = runtime
            .data
            .active_tab_id
            .as_ref()
            .and_then(|id| runtime.data.tabs.iter().find(|tab| &tab.id == id))
            .is_none_or(|tab| tab.url == "quickpane://newtab");
        runtime.data.active_tab_id.clone()
    })?;
    if let Some(id) = active {
        ensure_tab_webview(&app, &id)?;
    }
    // 解锁后恢复锁定前未静音的媒体；锁定期间不会因显示窗口而提前解除静音。
    set_all_muted(&app, false);
    browser::show_active_tab(&app);
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[tauri::command]
fn skip_password_setup(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
) -> Result<AppSnapshot, String> {
    state.mutate_result(|runtime| {
        if !runtime.first_run || runtime.data.settings.password_hash.is_some() {
            return Err("仅首次运行时可以跳过密码设置".into());
        }
        runtime.first_run = false;
        runtime.locked = false;
        Ok(())
    })?;
    emit_snapshot(&app);
    Ok(state.snapshot())
}

#[tauri::command]
fn lock_now(app: AppHandle) {
    lock_app(&app);
}

fn register_commands(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    builder.invoke_handler(tauri::generate_handler![
        get_snapshot,
        new_tab,
        select_tab,
        remove_tab,
        set_tab_pinned,
        restore_closed_tab,
        create_workspace,
        rename_workspace,
        remove_workspace,
        switch_workspace,
        move_tab_to_workspace,
        apply_tab_batch,
        save_session_snapshot,
        delete_session_snapshot,
        rename_session_snapshot,
        restore_session_snapshot,
        set_tab_muted,
        navigate,
        reload,
        go_back,
        go_forward,
        find_in_page,
        zoom_page,
        show_shell,
        set_window_always_on_top,
        hide_to_tray,
        show_from_tray,
        exit_app,
        set_global_shortcut,
        update_settings,
        add_bookmark,
        remove_bookmark,
        clear_history,
        clear_downloads,
        open_download,
        clear_site_data,
        set_app_password,
        disable_app_password,
        unlock_app,
        skip_password_setup,
        lock_now,
        list_extensions,
        open_extension_options,
        install_extension,
        remove_extension,
        set_extension_enabled,
        show_tab_menu_window,
        show_extension_popup,
        toggle_extension_pin,
        reset_extension_popup_size,
        set_extension_popup_window,
        check_update,
        install_update,
        set_shell_expanded
    ])
}

/// 开发态默认打开 CDP；已有 WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS 时只追加端口，不覆盖调用方参数。
fn apply_cdp_browser_env() {
    let Some(port) = browser::cdp_port_from_env() else {
        return;
    };
    let extra = format!("--remote-debugging-port={port}");
    match std::env::var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS") {
        Ok(existing)
            if existing
                .split_whitespace()
                .any(|part| part.starts_with("--remote-debugging-port=")) => {}
        Ok(existing) => {
            let merged = format!("{existing} {extra}");
            unsafe {
                std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", merged);
            }
        }
        Err(_) => unsafe {
            std::env::set_var("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS", extra);
        },
    }
}

// 文件选择和下载只走 Rust；不要注入会把网页 alert/confirm 改成异步调用的脚本。
struct NativeFileDialogs;

impl tauri::plugin::Plugin<tauri::Wry> for NativeFileDialogs {
    fn name(&self) -> &'static str {
        "dialog"
    }

    fn initialize(
        &mut self,
        app: &AppHandle,
        config: serde_json::Value,
    ) -> Result<(), Box<dyn std::error::Error>> {
        tauri_plugin_dialog::init().initialize(app, config)
    }
}

fn restore_window_state(label: &str) -> bool {
    label == "main"
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    apply_cdp_browser_env();
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_window(app);
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                // 只恢复主窗口，避免插件把隐藏宿主显示出来或覆盖扩展弹窗尺寸。
                .with_filter(restore_window_state)
                .build(),
        )
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg("--autostart")
                .build(),
        )
        .plugin(NativeFileDialogs)
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build());

    let run_result = register_commands(builder)
        .setup(|app| {
            let handle = app.handle().clone();
            let state = AppState::load(&handle).map_err(std::io::Error::other)?;
            if extensions::install_builtin(&handle).map_err(std::io::Error::other)? {
                state
                    .mutate(|runtime| {
                        let id = extensions::BUILTIN_ID.to_string();
                        if !runtime.data.settings.pinned_extensions.contains(&id) {
                            runtime.data.settings.pinned_extensions.push(id);
                        }
                    })
                    .map_err(std::io::Error::other)?;
            }
            let configured_shortcut = state
                .inner
                .lock()
                .ok()
                .and_then(|runtime| runtime.data.settings.shortcut.clone());
            app.manage(state);
            app.manage(windowing::PopupGeneration::default());
            app.manage(UpdateState::default());

            install_tray(&handle).map_err(std::io::Error::other)?;
            app.on_menu_event(|app, event| run_tab_menu_action(app, event.id.as_ref()));
            install_session_lock_listener(&handle).map_err(std::io::Error::other)?;
            if let Some(shortcut) = configured_shortcut {
                if let Err(error) = register_shortcut(&handle, &shortcut) {
                    let _ = handle.emit("shortcut-error", error);
                }
            }

            let from_autostart = std::env::args().any(|arg| arg == "--autostart");
            if from_autostart {
                hide_window(&handle);
            }

            let timer_app = handle.clone();
            std::thread::spawn(move || {
                let mut hibernate_ticks = 0;
                loop {
                    std::thread::sleep(Duration::from_secs(1));
                    check_auto_lock(&timer_app);
                    hibernate_ticks += 1;
                    if hibernate_ticks >= 60 {
                        hibernate_idle_tabs(&timer_app);
                        hibernate_ticks = 0;
                    }
                }
            });
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                let quitting = window
                    .app_handle()
                    .state::<AppState>()
                    .inner
                    .lock()
                    .map(|runtime| runtime.quitting)
                    .unwrap_or(false);
                if !quitting && window.label() == "main" {
                    api.prevent_close();
                    hide_window(window.app_handle());
                }
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }
                if window.label() == "main" =>
            {
                resize_tabs(window.app_handle());
            }
            // 扩展面板由实际点外监听收起；Focused(false) 也可能只是默认脚本框接管焦点。
            _ => {}
        })
        .run(tauri::generate_context!());
    // 启动失败必须明确退出，避免静默留下不可用的后台进程。
    if let Err(error) = run_result {
        eprintln!("QuickPane 启动失败: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod window_tests {
    use super::*;
    use tauri::plugin::Plugin;

    #[test]
    fn only_main_window_is_restored() {
        assert!(restore_window_state("main"));
        for label in [
            "menu",
            "extension-popup",
            "extension-host-123",
            "main-preview",
        ] {
            assert!(!restore_window_state(label));
        }
    }

    #[test]
    fn file_picker_leaves_native_script_dialogs_alone() {
        assert!(NativeFileDialogs.initialization_script_2().is_none());
    }
}
