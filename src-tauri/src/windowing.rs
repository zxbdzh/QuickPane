use std::sync::Mutex;

use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::{
    browser::{emit_snapshot, hide_all_tabs, set_all_muted, set_shell_mode, show_active_tab},
    state::{AppSnapshot, AppState},
};

pub fn install_tray(app: &AppHandle) -> Result<(), String> {
    let toggle = MenuItem::with_id(app, "toggle", "显示 / 隐藏", true, None::<&str>)
        .map_err(|error| error.to_string())?;
    let settings = MenuItem::with_id(app, "settings", "设置", true, None::<&str>)
        .map_err(|error| error.to_string())?;
    let quit = MenuItem::with_id(app, "quit", "退出 QuickPane", true, None::<&str>)
        .map_err(|error| error.to_string())?;
    let menu =
        Menu::with_items(app, &[&toggle, &settings, &quit]).map_err(|error| error.to_string())?;

    let icon = app.default_window_icon().cloned();
    TrayIconBuilder::with_id("quickpane-tray")
        .tooltip("QuickPane")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "toggle" => toggle_window(app),
            "settings" => {
                let _ = set_shell_mode(app, true);
                show_window(app);
                let _ = app.emit("open-section", "settings");
            }
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                toggle_window(tray.app_handle());
            }
        })
        .icon(icon.ok_or_else(|| "缺少应用图标".to_string())?)
        .build(app)
        .map_err(|error| error.to_string())?;
    Ok(())
}

pub fn register_shortcut(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    validate_shortcut(shortcut)?;
    app.global_shortcut()
        .unregister_all()
        .map_err(|error| error.to_string())?;
    app.global_shortcut()
        .on_shortcut(shortcut, move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                toggle_window(app);
            }
        })
        .map_err(|error| format!("无法注册快捷键，可能已被其他软件占用：{error}"))
}

pub fn validate_shortcut(shortcut: &str) -> Result<(), String> {
    let normalized = shortcut.to_ascii_lowercase();
    let has_modifier = ["ctrl", "control", "alt", "shift", "super", "meta"]
        .iter()
        .any(|modifier| normalized.contains(modifier));
    let parts = normalized
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    if !has_modifier || parts.len() < 2 {
        return Err("快捷键至少需要一个修饰键和一个普通按键".into());
    }
    shortcut
        .parse::<tauri_plugin_global_shortcut::Shortcut>()
        .map(|_| ())
        .map_err(|_| "快捷键格式无效".into())
}

pub fn set_window_always_on_top(app: &AppHandle, enabled: bool) -> Result<AppSnapshot, String> {
    let window = app
        .get_window("main")
        .ok_or_else(|| "主窗口不可用".to_string())?;
    window
        .set_always_on_top(enabled)
        .map_err(|error| format!("无法更新窗口置顶：{error}"))?;
    // 以原生窗口确认后的状态更新 UI，避免调用失败时按钮仍显示置顶成功。
    let always_on_top = window
        .is_always_on_top()
        .map_err(|error| format!("无法读取窗口置顶状态：{error}"))?;
    let state = app.state::<AppState>();
    state.mutate_runtime(|runtime| runtime.window_always_on_top = always_on_top)?;
    emit_snapshot(app);
    Ok(state.snapshot())
}

pub fn toggle_window(app: &AppHandle) {
    let visible = app
        .state::<AppState>()
        .inner
        .lock()
        .map(|runtime| runtime.window_visible)
        .unwrap_or(false);
    if visible {
        hide_window(app);
    } else {
        show_window(app);
    }
}

pub fn hide_window(app: &AppHandle) {
    let Some(window) = app.get_window("main") else {
        return;
    };
    let current = capture_foreground_window(window.hwnd().ok().map(|value| value.0 as isize));
    let previous = if current == 0 {
        app.state::<AppState>()
            .inner
            .lock()
            .map(|runtime| runtime.previous_window)
            .unwrap_or_default()
    } else {
        current
    };
    if let Some(state) = app.try_state::<AppState>() {
        let _ = state.mutate_runtime(|runtime| {
            runtime.window_visible = false;
            app.state::<PopupGeneration>().invalidate();
            runtime.hidden_since = Some(std::time::Instant::now());
            if previous != 0 {
                runtime.previous_window = previous;
            }
        });
    }
    set_all_muted(app, true);
    hide_all_tabs(app);
    let _ = window.set_fullscreen(false);
    let _ = window.hide();
    // 菜单弹层窗口跟随主窗口一起收起，避免悬浮残留。
    if let Some(menu) = app.get_webview_window("menu") {
        let _ = menu.hide();
    }
    if let Some(popup) = app.get_webview_window("extension-popup") {
        let _ = popup.hide();
    }
    restore_foreground_window(previous);
    emit_snapshot(app);
}

pub fn show_window(app: &AppHandle) {
    let Some(window) = app.get_window("main") else {
        return;
    };
    let was_visible = app
        .try_state::<AppState>()
        .and_then(|state| {
            state
                .inner
                .lock()
                .ok()
                .map(|runtime| runtime.window_visible)
        })
        .unwrap_or(false);
    let locked = app
        .try_state::<AppState>()
        .and_then(|state| {
            state
                .inner
                .lock()
                .ok()
                .map(|runtime| runtime.locked || runtime.first_run)
        })
        .unwrap_or(true);
    let previous = capture_foreground_window(window.hwnd().ok().map(|value| value.0 as isize));
    if let Some(state) = app.try_state::<AppState>() {
        let _ = state.mutate_runtime(|runtime| {
            runtime.window_visible = true;
            runtime.hidden_since = None;
            if previous != 0 {
                runtime.previous_window = previous;
            }
        });
    }
    let _ = window.show();
    let _ = window.unminimize();
    force_foreground(&window);
    if locked {
        // 锁屏界面可见时，后台标签仍必须保持静音。
        hide_all_tabs(app);
        set_all_muted(app, true);
    } else {
        set_all_muted(app, false);
        show_active_tab(app);
    }
    if !was_visible && !locked {
        // 每次从隐藏状态呼出都把输入焦点交给地址栏，保证热键后的第一步可直接输入。
        if let Some(webview) = app.get_webview("main") {
            let _ = webview.set_focus();
        }
        let _ = app.emit("focus-address", ());
    }
    emit_snapshot(app);
}

pub fn check_auto_lock(app: &AppHandle) {
    let should_lock = app
        .try_state::<AppState>()
        .and_then(|state| {
            state.inner.lock().ok().map(|runtime| {
                !runtime.window_visible
                    && !runtime.locked
                    && runtime.data.settings.password_hash.is_some()
                    && runtime.data.settings.auto_lock_after_hide_seconds > 0
                    && runtime.hidden_since.is_some_and(|since| {
                        since.elapsed()
                            >= std::time::Duration::from_secs(
                                runtime.data.settings.auto_lock_after_hide_seconds as u64,
                            )
                    })
            })
        })
        .unwrap_or(false);
    if should_lock {
        lock_app(app);
    }
}

pub fn lock_app(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        let should_lock = state
            .inner
            .lock()
            .map(|runtime| runtime.data.settings.password_hash.is_some())
            .unwrap_or(false);
        if should_lock {
            let _ = state.mutate_runtime(|runtime| {
                runtime.locked = true;
                app.state::<PopupGeneration>().invalidate();
                runtime.shell_mode = true;
                runtime.hidden_since = None;
            });
            // 锁屏 UI 在 main WebView 里，必须先扩回满幅再显示。
            let _ = crate::browser::set_shell_expanded(app, true);
            hide_all_tabs(app);
            set_all_muted(app, true);
            if let Some(popup) = app.get_webview_window("extension-popup") {
                let _ = popup.hide();
            }
            let _ = app.emit("open-section", "lock");
            emit_snapshot(app);
        }
    }
}

pub fn lock_on_system_lock(app: &AppHandle) {
    let enabled = app
        .try_state::<AppState>()
        .and_then(|state| {
            state
                .inner
                .lock()
                .ok()
                .map(|runtime| runtime.data.settings.lock_on_system_lock)
        })
        .unwrap_or(false);
    if enabled {
        lock_app(app);
    }
}

pub fn quit_app(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        let _ = state.mutate_runtime(|runtime| runtime.quitting = true);
    }
    app.exit(0);
}

#[cfg(windows)]
pub fn install_session_lock_listener(app: &AppHandle) -> Result<(), String> {
    use windows::Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::RemoteDesktop::{WTSRegisterSessionNotification, NOTIFY_FOR_THIS_SESSION},
        UI::WindowsAndMessaging::{
            CallWindowProcW, SetWindowLongPtrW, GWLP_WNDPROC, WM_WTSSESSION_CHANGE,
        },
    };

    static APP_HANDLE: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
    static PREVIOUS_PROC: std::sync::OnceLock<isize> = std::sync::OnceLock::new();

    unsafe extern "system" fn session_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_WTSSESSION_CHANGE && wparam.0 as u32 == 0x7 {
            if let Some(app) = APP_HANDLE.get() {
                lock_on_system_lock(app);
            }
        }
        let previous = PREVIOUS_PROC.get().copied().unwrap_or_default();
        if previous == 0 {
            LRESULT(0)
        } else {
            let proc = unsafe {
                std::mem::transmute::<
                    isize,
                    unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
                >(previous)
            };
            unsafe { CallWindowProcW(Some(proc), hwnd, msg, wparam, lparam) }
        }
    }

    let window = app
        .get_window("main")
        .ok_or_else(|| "主窗口不存在".to_string())?;
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    let native = windows::Win32::Foundation::HWND(hwnd.0 as *mut _);
    APP_HANDLE.set(app.clone()).ok();
    let previous = unsafe {
        SetWindowLongPtrW(
            native,
            GWLP_WNDPROC,
            session_wnd_proc as *const () as usize as isize,
        )
    };
    PREVIOUS_PROC.set(previous).ok();
    unsafe { WTSRegisterSessionNotification(native, NOTIFY_FOR_THIS_SESSION) }
        .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(not(windows))]
pub fn install_session_lock_listener(_app: &AppHandle) -> Result<(), String> {
    Ok(())
}

#[cfg(windows)]
fn capture_foreground_window(own: Option<isize>) -> isize {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let hwnd = unsafe { GetForegroundWindow() }.0 as isize;
    if own == Some(hwnd) {
        0
    } else {
        hwnd
    }
}

#[cfg(not(windows))]
fn capture_foreground_window(_own: Option<isize>) -> isize {
    0
}

#[cfg(windows)]
fn restore_foreground_window(hwnd: isize) {
    if hwnd == 0 {
        return;
    }
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{
            IsIconic, IsWindow, SetForegroundWindow, ShowWindow, SW_RESTORE,
        },
    };
    let native = HWND(hwnd as *mut _);
    unsafe {
        if IsWindow(Some(native)).as_bool() {
            // 仅在最小化时才 RESTORE；SW_RESTORE 会把最大化窗口还原成普通大小。
            if IsIconic(native).as_bool() {
                let _ = ShowWindow(native, SW_RESTORE);
            }
            let _ = SetForegroundWindow(native);
        }
    }
}

#[cfg(not(windows))]
fn restore_foreground_window(_hwnd: isize) {}

#[cfg(windows)]
fn force_foreground(window: &tauri::Window) {
    use windows::Win32::{
        Foundation::HWND,
        UI::WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE},
    };
    if let Ok(hwnd) = window.hwnd() {
        let native = HWND(hwnd.0 as *mut _);
        unsafe {
            if IsIconic(native).as_bool() {
                let _ = ShowWindow(native, SW_RESTORE);
            }
            let _ = SetForegroundWindow(native);
        }
    }
    let _ = window.set_focus();
}

#[cfg(not(windows))]
fn force_foreground(window: &tauri::Window) {
    let _ = window.set_focus();
}

#[derive(Default)]
pub struct PopupGeneration(Mutex<PopupLifetime>);

#[derive(Default)]
struct PopupLifetime {
    next: u64,
    pending: Option<PopupRequest>,
    active: Option<PopupRequest>,
}

struct PopupRequest {
    generation: u64,
    target: PopupTarget,
    watcher: Option<PopupWatcher>,
}

#[derive(Default)]
struct PopupTarget {
    window: Option<tauri::WebviewWindow>,
    owner: isize,
    main_owner: isize,
    shown: bool,
    #[cfg(windows)]
    script_dialog: Option<PopupScriptDialog>,
}

// 面板被收起、替换或锁定时，让该代次的独立模态框也退出。
#[cfg(windows)]
struct PopupScriptDialog(isize);

#[cfg(windows)]
impl Drop for PopupScriptDialog {
    fn drop(&mut self) {
        use windows::Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE},
        };
        if self.0 != 0 {
            let _ = unsafe {
                PostMessageW(Some(HWND(self.0 as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0))
            };
        }
    }
}

impl PopupLifetime {
    fn slot(&mut self, generation: u64) -> Option<&mut Option<PopupRequest>> {
        if self
            .pending
            .as_ref()
            .is_some_and(|request| request.generation == generation)
        {
            Some(&mut self.pending)
        } else if self
            .active
            .as_ref()
            .is_some_and(|request| request.generation == generation)
        {
            Some(&mut self.active)
        } else {
            None
        }
    }
}

#[cfg(windows)]
struct PopupWatcher(u32);

#[cfg(windows)]
impl Drop for PopupWatcher {
    fn drop(&mut self) {
        use windows::Win32::{
            Foundation::{LPARAM, WPARAM},
            UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT},
        };
        let _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

#[cfg(not(windows))]
struct PopupWatcher;

impl PopupGeneration {
    pub fn begin_request(
        &self,
        windowed: bool,
        watch: impl FnOnce(u64) -> Result<(), String>,
    ) -> u64 {
        let generation = self.request();
        // 监听必须早于异步加载，但监听失败不应阻止用户打开扩展。
        if !windowed {
            if let Err(error) = watch(generation) {
                eprintln!("扩展面板无法监听外部点击：{error}");
            }
        }
        generation
    }

    fn request(&self) -> u64 {
        let mut lifetime = self.0.lock().unwrap();
        lifetime.next = lifetime.next.wrapping_add(1);
        let generation = lifetime.next;
        // 校验尚未完成，现有面板保留自己的监听和收起能力。
        lifetime.pending = Some(PopupRequest {
            generation,
            target: PopupTarget::default(),
            watcher: None,
        });
        generation
    }

    pub fn replace_previous(
        &self,
        generation: u64,
        destroy_previous: impl FnOnce() -> Result<(), String>,
    ) -> Result<bool, String> {
        if !self.activate(generation) {
            return Ok(false);
        }
        // destroy 可能触发旧窗口的回调，必须在释放生命周期锁之后执行。
        destroy_previous()?;
        Ok(true)
    }

    fn activate(&self, generation: u64) -> bool {
        let mut lifetime = self.0.lock().unwrap();
        if !lifetime
            .pending
            .as_ref()
            .is_some_and(|request| request.generation == generation)
        {
            return false;
        }
        lifetime.active = lifetime.pending.take();
        true
    }

    #[cfg(windows)]
    fn register_watcher(&self, generation: u64, watcher: PopupWatcher) -> bool {
        let mut lifetime = self.0.lock().unwrap();
        let Some(Some(request)) = lifetime.slot(generation) else {
            return false;
        };
        request.watcher = Some(watcher);
        true
    }

    fn update_target(&self, generation: u64, update: impl FnOnce(&mut PopupTarget)) -> bool {
        let mut lifetime = self.0.lock().unwrap();
        let Some(Some(request)) = lifetime.slot(generation) else {
            return false;
        };
        update(&mut request.target);
        true
    }

    pub fn attach(&self, generation: u64, popup: &tauri::WebviewWindow) -> Result<bool, String> {
        #[cfg(windows)]
        let owner = root_owner(popup.hwnd().map_err(|e| e.to_string())?);
        #[cfg(not(windows))]
        let owner = 0;
        Ok(self.update_target(generation, |target| {
            target.owner = owner;
            target.window = Some(popup.clone());
        }))
    }

    pub fn show(
        &self,
        generation: u64,
        popup: &tauri::WebviewWindow,
        focus: bool,
    ) -> tauri::Result<()> {
        let mut lifetime = self.0.lock().unwrap();
        let Some(Some(request)) = lifetime.slot(generation) else {
            return Ok(());
        };
        // 首显和取消用同一把锁，避免在检查通过后被点外事件作废。
        popup.show()?;
        request.target.shown = true;
        drop(lifetime);
        if focus {
            let _ = popup.set_focus();
        }
        Ok(())
    }

    fn dismiss(
        &self,
        generation: u64,
        owner: isize,
        foreground: bool,
    ) -> Option<tauri::WebviewWindow> {
        let mut lifetime = self.0.lock().unwrap();
        let slot = lifetime.slot(generation)?;
        let target = &slot.as_ref()?.target;
        #[cfg(windows)]
        if target.script_dialog.is_some() {
            return None;
        }
        if !popup_target_is_outside(owner, target, foreground) {
            return None;
        }
        slot.take()?.target.window
    }

    fn can_show(&self, generation: u64, visible: bool, locked: bool) -> bool {
        visible && !locked && self.0.lock().unwrap().slot(generation).is_some()
    }

    fn invalidate(&self) {
        let mut lifetime = self.0.lock().unwrap();
        lifetime.pending.take();
        lifetime.active.take();
    }

    pub fn finish_setup(
        &self,
        generation: u64,
        result: Result<(), String>,
        can_show: impl FnOnce() -> bool,
        destroy: impl FnOnce(),
    ) -> Result<(), String> {
        if result.is_err() {
            let still_current = can_show();
            self.cancel(generation);
            destroy();
            // 已被用户收起的面板仍需清理，但不再报告过期错误。
            if !still_current {
                return Ok(());
            }
        }
        result
    }

    pub fn cancel(&self, generation: u64) -> bool {
        self.take(generation).is_some()
    }

    fn take(&self, generation: u64) -> Option<PopupTarget> {
        self.0
            .lock()
            .unwrap()
            .slot(generation)?
            .take()
            .map(|request| request.target)
    }
}

pub fn popup_can_show(app: &AppHandle, generation: u64) -> bool {
    let state = app.state::<AppState>();
    state.inner.lock().is_ok_and(|runtime| {
        app.state::<PopupGeneration>().can_show(
            generation,
            runtime.window_visible,
            runtime.locked || runtime.first_run || runtime.quitting,
        )
    })
}

pub struct PopupPresentation {
    // 加载期样式和内容尚未到齐，不能让过渡尺寸影响首显排版；显示后再接受测量。
    first_show: Option<(f64, f64)>,
    // 隐藏期最后一次测量。就绪时优先按它首显，避免先闪一帧兜底大窗再收缩。
    measured: Option<(f64, f64)>,
    // 用户拖过（或已有记忆）后，尺寸归用户所有，页面测量不再改窗口。
    manual: bool,
    // 系统拖动期间暂停自动调整，避免和鼠标争夺尺寸。
    dragging: bool,
    windowed: bool,
    loaded: bool,
}

impl PopupPresentation {
    pub fn new(size: (f64, f64), manual: bool, windowed: bool) -> Self {
        Self {
            first_show: Some(size),
            measured: None,
            // 普通窗口的尺寸由用户控制，即使没有历史尺寸也不跟随页面收缩。
            manual: manual || windowed,
            dragging: false,
            windowed,
            loaded: false,
        }
    }

    pub fn loaded(&mut self) {
        self.loaded = true;
    }

    fn measure(&mut self, size: (f64, f64)) -> Option<(f64, f64)> {
        if self.manual || self.dragging {
            return None;
        }
        if self.first_show.is_some() {
            // 首显前只记录，不立即改窗口：隐藏期改尺寸会打断页面排版。
            self.measured = Some(size);
            None
        } else {
            Some(size)
        }
    }

    fn first_show_size(&mut self, eligible: bool) -> Option<(f64, f64)> {
        if !self.loaded {
            return None;
        }
        let size = self
            .first_show
            .take()
            .map(|fallback| self.measured.take().unwrap_or(fallback));
        size.filter(|_| eligible)
    }

    fn start_drag(&mut self) {
        self.dragging = true;
    }

    /// 结束一次系统拖动：真正改变尺寸才转为手动并返回待保存的逻辑宽高。
    fn finish_drag(&mut self, size: Option<(f64, f64)>) -> Option<(f64, f64)> {
        self.dragging = false;
        size.map(|size| {
            self.manual = true;
            size
        })
    }
}

pub fn show_prepared_popup(
    popup: &tauri::WebviewWindow,
    anchor: PopupPlacement,
    generation: u64,
    presentation: &std::sync::Arc<std::sync::Mutex<PopupPresentation>>,
) {
    let eligible = popup_can_show(popup.app_handle(), generation);
    let prepared = presentation.lock().ok().and_then(|mut state| {
        let (manual, windowed) = (state.manual, state.windowed);
        state
            .first_show_size(eligible)
            .map(|size| (size, manual, windowed))
    });
    let Some((size, manual, windowed)) = prepared else {
        return;
    };
    let resize = if windowed {
        popup.center().map_err(|error| error.to_string())
    } else {
        resize_extension_popup(popup, anchor, size, manual)
    };
    if let Err(error) = resize.and_then(|_| {
        popup
            .state::<PopupGeneration>()
            .show(generation, popup, windowed)
            .map_err(|e| e.to_string())
    }) {
        eprintln!("扩展面板显示失败：{error}");
        let _ = popup.destroy();
    }
}

#[cfg(windows)]
pub async fn install_popup_resize(
    popup: &tauri::WebviewWindow,
    extension_id: String,
    generation: u64,
    presentation: std::sync::Arc<std::sync::Mutex<PopupPresentation>>,
) -> Result<(), String> {
    let window = popup.clone();
    crate::popup_resize::install(popup, move |event| {
        use crate::popup_resize::ResizeEvent;
        let size = match event {
            ResizeEvent::Started => {
                if let Ok(mut state) = presentation.lock() {
                    state.start_drag();
                }
                None
            }
            ResizeEvent::Finished(size) => presentation
                .lock()
                .ok()
                .and_then(|mut state| state.finish_drag(size)),
        };
        let Some((width, height)) = size else {
            return;
        };
        if !popup_can_show(window.app_handle(), generation) {
            return;
        }
        let size = crate::state::PopupSize { width, height };
        if !size.valid() {
            return;
        }
        let app = window.app_handle().clone();
        let extension_id = extension_id.clone();
        // 写盘放到窗口消息之外，避免拖动结束时阻塞原生消息循环。
        tauri::async_runtime::spawn(async move {
            if !popup_can_show(&app, generation) {
                return;
            }
            let data_dir = match app.path().app_data_dir() {
                Ok(path) => path,
                Err(_) => return,
            };
            let result = app.state::<AppState>().mutate_result(|runtime| {
                // 卸载后的晚到回调不能重新创建尺寸记录。
                if !data_dir
                    .join("Extensions")
                    .join(&extension_id)
                    .join("manifest.json")
                    .is_file()
                {
                    return Ok(());
                }
                runtime
                    .data
                    .settings
                    .extension_popup_sizes
                    .insert(extension_id, size);
                Ok(())
            });
            if let Err(error) = result {
                eprintln!("扩展面板尺寸保存失败：{error}");
            } else {
                crate::browser::emit_snapshot(&app);
            }
        });
    })
    .await
}

#[derive(serde::Deserialize)]
pub struct PopupAnchor {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl PopupAnchor {
    pub fn resolve(self, main: &tauri::Window) -> Result<PopupPlacement, String> {
        let scale = main.scale_factor().map_err(|e| e.to_string())?;
        let origin = main.inner_position().map_err(|e| e.to_string())?;
        let inner = main.inner_size().map_err(|e| e.to_string())?;
        self.to_screen(origin, inner, scale)
            .ok_or_else(|| "触发按钮位置无效".into())
    }

    fn to_screen(
        self,
        origin: tauri::PhysicalPosition<i32>,
        inner: tauri::PhysicalSize<u32>,
        scale: f64,
    ) -> Option<PopupPlacement> {
        if ![self.left, self.top, self.right, self.bottom, scale]
            .iter()
            .all(|value| value.is_finite())
            || scale <= 0.0
        {
            return None;
        }
        // 先裁到客户区，再把按钮四边换算到屏幕物理坐标。
        let left = (self.left * scale).clamp(0.0, inner.width as f64) + origin.x as f64;
        let right = (self.right * scale).clamp(0.0, inner.width as f64) + origin.x as f64;
        let top = (self.top * scale).clamp(0.0, inner.height as f64) + origin.y as f64;
        let bottom = (self.bottom * scale).clamp(0.0, inner.height as f64) + origin.y as f64;
        (left < right && top < bottom).then_some(PopupPlacement {
            left,
            top,
            right,
            bottom,
        })
    }
}

#[derive(Clone, Copy)]
pub struct PopupPlacement {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl PopupPlacement {
    fn monitor_point(self) -> (f64, f64) {
        // Windows 按整数像素选屏，向下取整避免负坐标中心点被截到相邻屏。
        (
            ((self.left + self.right) / 2.0).floor(),
            ((self.top + self.bottom) / 2.0).floor(),
        )
    }
}

/// 按钮和工作区使用物理坐标，只有内容尺寸乘目标屏 DPI。
fn popup_layout(
    anchor: PopupPlacement,
    work: (f64, f64, f64, f64),
    content: (f64, f64),
    scale: f64,
) -> Option<(f64, f64, f64, f64)> {
    if ![work.0, work.1, work.2, work.3, content.0, content.1, scale]
        .iter()
        .all(|v| v.is_finite())
        || content.0 <= 0.0
        || content.1 <= 0.0
        || scale <= 0.0
        || work.2 <= 0.0
        || work.3 <= 0.0
    {
        return None;
    }
    // 先取整尺寸再决定位置，避免分数 DPI 下两次舍入把右缘或下缘推出工作区。
    let width = (content.0.clamp(120.0, 16384.0) * scale)
        .round()
        .min(work.2);
    let height = (content.1.clamp(60.0, 16384.0) * scale).round().min(work.3);
    let x = (anchor.right - width).clamp(work.0, work.0 + work.2 - width);
    let below = anchor.bottom + 4.0 * scale;
    let y = if below + height <= work.1 + work.3 {
        below
    } else {
        anchor.top - height - 4.0 * scale
    };
    Some((x, y.clamp(work.1, work.1 + work.3 - height), width, height))
}

pub fn resize_extension_popup(
    popup: &tauri::WebviewWindow,
    anchor: PopupPlacement,
    content: (f64, f64),
    manual: bool,
) -> Result<(), String> {
    let content = popup_content_limit(content, manual);
    let (x, y) = anchor.monitor_point();
    let monitor = popup
        .monitor_from_point(x, y)
        .map_err(|e| e.to_string())?
        .or(popup.current_monitor().map_err(|e| e.to_string())?)
        .ok_or("无法确定扩展面板显示器")?;
    let area = monitor.work_area();
    let (x, y, w, h) = popup_layout(
        anchor,
        (
            area.position.x as f64,
            area.position.y as f64,
            area.size.width as f64,
            area.size.height as f64,
        ),
        content,
        monitor.scale_factor(),
    )
    .ok_or("无效面板尺寸")?;
    let (x, y) = (x.round() as i32, y.round() as i32);
    let (width, height) = (w.round() as u32, h.round() as u32);
    #[cfg(windows)]
    {
        return apply_popup_bounds(popup, x, y, width, height);
    }
    #[cfg(not(windows))]
    {
        popup
            .set_position(tauri::PhysicalPosition::new(x, y))
            .map_err(|e| e.to_string())?;
        popup
            .set_size(tauri::PhysicalSize::new(width, height))
            .map_err(|e| e.to_string())
    }
}

/// 按目标客户区尺寸摆放弹窗。
///
/// set_inner_size 依赖 AdjustWindowRect 按窗口样式推算边框，无边框窗口会被算成零，
/// 实际 DWM 仍保留一圈不可见边框，客户区比目标小（实测少 24×14 物理像素），
/// 固定宽度的扩展页面因此多出一条横向滚动条。这里直接量出当前边框再加到外框上。
#[cfg(windows)]
fn apply_popup_bounds(
    popup: &tauri::WebviewWindow,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    use windows::Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::ClientToScreen,
        UI::WindowsAndMessaging::{
            GetClientRect, GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER,
        },
    };
    let hwnd = HWND(popup.hwnd().map_err(|e| e.to_string())?.0 as *mut _);
    let mut outer = RECT::default();
    let mut client = RECT::default();
    let mut client_origin = POINT::default();
    unsafe {
        GetWindowRect(hwnd, &mut outer).map_err(|e| e.to_string())?;
        GetClientRect(hwnd, &mut client).map_err(|e| e.to_string())?;
        ClientToScreen(hwnd, &mut client_origin)
            .ok()
            .map_err(|e| e.to_string())?;
    }
    let frame_width = (outer.right - outer.left) - (client.right - client.left);
    let frame_height = (outer.bottom - outer.top) - (client.bottom - client.top);
    // 调用方给的是客户区左上角：外框要往左/上退掉边框，否则整窗会按边框宽度右移下移。
    let frame_left = client_origin.x - outer.left;
    let frame_top = client_origin.y - outer.top;
    let target = RECT {
        left: x - frame_left,
        top: y - frame_top,
        right: x - frame_left + width as i32 + frame_width,
        bottom: y - frame_top + height as i32 + frame_height,
    };
    // 内容重报同一尺寸很常见，窗口几何没变时不再发 SetWindowPos，避免多余的 WM_SIZE 和重绘。
    if outer == target {
        return Ok(());
    }
    unsafe {
        SetWindowPos(
            hwnd,
            None,
            target.left,
            target.top,
            width as i32 + frame_width,
            height as i32 + frame_height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .map_err(|e| e.to_string())
}

/// 自动模式沿用 Chromium 扩展弹窗的 800×600 CSS px 上限；手动尺寸只受工作区约束。
fn popup_content_limit(content: (f64, f64), manual: bool) -> (f64, f64) {
    if manual {
        content
    } else {
        (content.0.min(800.0), content.1.min(600.0))
    }
}

#[cfg(windows)]
pub async fn install_popup_messages(
    popup: &tauri::WebviewWindow,
    expected: url::Url,
    anchor: PopupPlacement,
    generation: u64,
    presentation: std::sync::Arc<std::sync::Mutex<PopupPresentation>>,
) -> Result<(), String> {
    use webview2_com::{take_pwstr, WebMessageReceivedEventHandler};
    use windows::core::PWSTR;
    let window = popup.clone();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    popup
        .with_webview(move |platform| {
            let result = (|| -> windows::core::Result<()> {
                unsafe {
                    let core = platform.controller().CoreWebView2()?;
                    let handler =
                        WebMessageReceivedEventHandler::create(Box::new(move |sender, args| {
                            let (Some(sender), Some(args)) = (sender, args) else {
                                return Ok(());
                            };
                            let mut source = PWSTR::null();
                            args.Source(&mut source)?;
                            let source = take_pwstr(source);
                            let mut current = PWSTR::null();
                            sender.Source(&mut current)?;
                            let current = take_pwstr(current);
                            // 来源由 WebView2 提供而非消息自报；导航到其它页面后旧页面不能再控制宿主。
                            if !popup_can_show(window.app_handle(), generation)
                                || !popup_document_matches(&expected, &source, &current)
                            {
                                return Ok(());
                            }
                            let mut message = PWSTR::null();
                            // Wry 先读同一事件，必须用字符串；这里仍只接受自己的尺寸格式。
                            if args.TryGetWebMessageAsString(&mut message).is_err() {
                                return Ok(());
                            }
                            let message = take_pwstr(message);
                            if let Some(size) = popup_message_size(&message) {
                                let resize = presentation
                                    .lock()
                                    .ok()
                                    .and_then(|mut state| state.measure(size));
                                if let Some(size) = resize {
                                    if let Err(error) =
                                        resize_extension_popup(&window, anchor, size, false)
                                    {
                                        eprintln!("扩展面板调整大小失败：{error}");
                                    }
                                }
                                show_prepared_popup(&window, anchor, generation, &presentation);
                            }
                            Ok(())
                        }));
                    let mut token = 0;
                    core.add_WebMessageReceived(&handler, &mut token)?;
                    // 调用方若已放弃配置，撤销刚挂上的桥接监听。
                    if tx.send(Ok(())).is_err() {
                        core.remove_WebMessageReceived(token)?;
                    }
                    Ok(())
                }
            })();
            if let Err(error) = result {
                let _ = tx.send(Err(error.to_string()));
            }
        })
        .map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || rx.recv().map_err(|e| e.to_string())?)
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(windows)]
mod popup_dialogs {
    use super::{popup_can_show, popup_document_matches, PopupGeneration, PopupScriptDialog};
    use std::{cell::RefCell, collections::HashMap};
    use tauri::{AppHandle, Manager, WebviewWindow};
    use webview2_com::{
        take_pwstr, Microsoft::Web::WebView2::Win32::*, ScriptDialogOpeningEventHandler,
    };
    use windows::{
        core::{HSTRING, PCWSTR, PWSTR},
        Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            UI::WindowsAndMessaging::*,
        },
    };

    thread_local! {
        static QUEUED_DIALOGS: RefCell<HashMap<usize, Box<dyn FnOnce()>>> = RefCell::default();
    }

    unsafe extern "system" fn dispatch_dialog(_: HWND, _: u32, id: usize, _: u32) {
        let _ = KillTimer(None, id);
        let open = QUEUED_DIALOGS.with(|queue| queue.borrow_mut().remove(&id));
        if let Some(open) = open {
            open();
        }
    }

    const MESSAGE_ID: i32 = 1000;
    const INPUT_ID: i32 = 1001;
    const EM_SETSEL: u32 = 0x00B1;

    struct Dialog<'a> {
        app: &'a AppHandle,
        generation: u64,
        message: String,
        default_text: Option<String>,
        result: Option<HSTRING>,
    }

    // DLU 随系统字体和 DPI 调整。长消息在独立区域滚动，按钮不参与滚动。
    fn dialog_template(input: bool, cancel: bool) -> Vec<u32> {
        fn string(words: &mut Vec<u16>, text: &str) {
            words.extend(text.encode_utf16().chain([0]));
        }

        let mut words = Vec::new();
        let style = (DS_CENTER | DS_MODALFRAME | DS_SETFONT | DS_NOIDLEMSG) as u32
            | (WS_POPUP | WS_CAPTION | WS_SYSMENU).0;
        words.extend([style as u16, (style >> 16) as u16, 0, 0]);
        words.extend([
            2 + u16::from(input) + u16::from(cancel),
            0,
            0,
            250,
            if input { 132 } else { 110 },
            0,
            0,
        ]);
        string(&mut words, "扩展面板");
        words.push(9);
        string(&mut words, "Microsoft YaHei UI");

        let mut item = |style: u32, rect: [u16; 4], id: i32, class: u16, label: &str| {
            // Win32 要求整份模板和每个控件头都从 DWORD 边界开始。
            if words.len() % 2 != 0 {
                words.push(0);
            }
            let style = style | (WS_CHILD | WS_VISIBLE).0;
            words.extend([style as u16, (style >> 16) as u16, 0, 0]);
            words.extend(rect);
            words.extend([id as u16, 0xffff, class]);
            string(&mut words, label);
            words.push(0);
        };
        item(
            WS_VSCROLL.0 | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32,
            [8, 8, 234, 72],
            MESSAGE_ID,
            0x81,
            "",
        );
        if input {
            item(
                (WS_BORDER | WS_TABSTOP).0 | ES_AUTOHSCROLL as u32,
                [8, 86, 234, 14],
                INPUT_ID,
                0x81,
                "",
            );
        }
        let button_y = if input { 110 } else { 88 };
        item(
            WS_TABSTOP.0 | BS_DEFPUSHBUTTON as u32,
            [if cancel { 134 } else { 192 }, button_y, 50, 14],
            IDOK.0,
            0x80,
            "确定",
        );
        if cancel {
            item(
                WS_TABSTOP.0 | BS_PUSHBUTTON as u32,
                [192, button_y, 50, 14],
                IDCANCEL.0,
                0x80,
                "取消",
            );
        }
        if words.len() % 2 != 0 {
            words.push(0);
        }
        words
            .chunks_exact(2)
            .map(|word| u32::from(word[0]) | (u32::from(word[1]) << 16))
            .collect()
    }

    unsafe extern "system" fn dialog_proc(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> isize {
        if message == WM_INITDIALOG {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, lparam.0);
            let state = &*(lparam.0 as *const Dialog<'_>);
            if !state
                .app
                .state::<PopupGeneration>()
                .update_target(state.generation, |target| {
                    if let Some(dialog) = &mut target.script_dialog {
                        dialog.0 = hwnd.0 as isize;
                    }
                })
            {
                let _ = EndDialog(hwnd, 0);
                return 1;
            }
            let _ = SetDlgItemTextW(hwnd, MESSAGE_ID, &HSTRING::from(&state.message));
            if let Some(text) = &state.default_text {
                let _ = SetDlgItemTextW(hwnd, INPUT_ID, &HSTRING::from(text));
                if let Ok(edit) = GetDlgItem(Some(hwnd), INPUT_ID) {
                    SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
            }
            return 1;
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Dialog<'_>;
        match message {
            WM_COMMAND if (wparam.0 as u16) == IDOK.0 as u16 && !ptr.is_null() => {
                if let Ok(edit) = GetDlgItem(Some(hwnd), INPUT_ID) {
                    let mut text = vec![0; GetWindowTextLengthW(edit) as usize + 1];
                    let len = GetWindowTextW(edit, &mut text) as usize;
                    // Some(空文本) 是确认，和取消时不调用 Accept 有不同语义。
                    (*ptr).result = Some(HSTRING::from_wide(&text[..len]));
                }
                let _ = EndDialog(hwnd, 1);
                1
            }
            WM_COMMAND if (wparam.0 as u16) == IDCANCEL.0 as u16 => {
                let _ = EndDialog(hwnd, 0);
                1
            }
            WM_CLOSE => {
                let _ = EndDialog(hwnd, 0);
                1
            }
            WM_NCDESTROY if !ptr.is_null() => {
                let state = &*ptr;
                state
                    .app
                    .state::<PopupGeneration>()
                    .update_target(state.generation, |target| {
                        if let Some(dialog) = &mut target.script_dialog {
                            dialog.0 = 0;
                        }
                    });
                0
            }
            _ => 0,
        }
    }

    unsafe fn open_dialog(
        owner: HWND,
        args: ICoreWebView2ScriptDialogOpeningEventArgs,
        mut dialog: Dialog<'_>,
        alert: bool,
    ) -> windows::core::Result<()> {
        let generation = dialog.generation;
        let lifetime = dialog.app.state::<PopupGeneration>();
        if !popup_can_show(dialog.app, generation) {
            return Ok(());
        }
        let mut started = false;
        lifetime.update_target(generation, |target| {
            if target.script_dialog.is_none() {
                target.script_dialog = Some(PopupScriptDialog(0));
                started = true;
            }
        });
        if !started {
            return Ok(());
        }
        let template = dialog_template(dialog.default_text.is_some(), !alert);
        let instance = GetWindowLongPtrW(owner, GWLP_HINSTANCE);
        let result = DialogBoxIndirectParamW(
            Some(windows::Win32::Foundation::HINSTANCE(instance as *mut _)),
            template.as_ptr().cast(),
            Some(owner),
            Some(dialog_proc),
            LPARAM(&mut dialog as *mut Dialog<'_> as isize),
        );
        lifetime.update_target(generation, |target| {
            target.script_dialog = None;
        });
        if result == -1 {
            return Err(windows::core::Error::from_win32());
        }
        if popup_can_show(dialog.app, generation) && (alert || result == 1) {
            if let Some(text) = dialog.result {
                args.SetResultText(PCWSTR::from_raw(text.as_ptr()))?;
            }
            args.Accept()?;
        }
        Ok(())
    }

    pub async fn install(
        popup: &WebviewWindow,
        expected: url::Url,
        generation: u64,
    ) -> Result<(), String> {
        let owner = popup.hwnd().map_err(|e| e.to_string())?.0 as isize;
        let app = popup.app_handle().clone();
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        popup
            .with_webview(move |platform| unsafe {
                let result = (|| -> windows::core::Result<()> {
                    let core = platform.controller().CoreWebView2()?;
                    let settings = core.Settings()?;
                    let handler =
                        ScriptDialogOpeningEventHandler::create(Box::new(move |sender, args| {
                            let (Some(sender), Some(args)) = (sender, args) else {
                                return Ok(());
                            };
                            let mut uri = PWSTR::null();
                            args.Uri(&mut uri)?;
                            let uri = take_pwstr(uri);
                            let mut source = PWSTR::null();
                            sender.Source(&mut source)?;
                            if !popup_document_matches(&expected, &uri, &take_pwstr(source)) {
                                return Ok(());
                            }
                            let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT;
                            args.Kind(&mut kind)?;
                            let message = if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD {
                                "离开此扩展页面？未保存的更改可能会丢失。".into()
                            } else {
                                let mut text = PWSTR::null();
                                args.Message(&mut text)?;
                                take_pwstr(text)
                            };
                            let default_text = if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT {
                                let mut text = PWSTR::null();
                                args.DefaultText(&mut text)?;
                                Some(take_pwstr(text))
                            } else {
                                None
                            };
                            // 模态循环必须在 WebView2 回调返回后启动，COM 对象仍留在 UI 线程。
                            let deferral = args.GetDeferral()?;
                            let id = SetTimer(None, 0, 0, Some(dispatch_dialog));
                            if id == 0 {
                                deferral.Complete()?;
                                return Err(windows::core::Error::from_win32());
                            }
                            let app = app.clone();
                            QUEUED_DIALOGS.with(|queue| {
                                queue.borrow_mut().insert(
                                    id,
                                    Box::new(move || {
                                        let result = open_dialog(
                                            HWND(owner as *mut _),
                                            args,
                                            Dialog {
                                                app: &app,
                                                generation,
                                                message,
                                                default_text,
                                                result: None,
                                            },
                                            kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT,
                                        );
                                        let complete = deferral.Complete();
                                        if let Err(error) = result.and(complete) {
                                            eprintln!("扩展面板脚本对话框失败：{error}");
                                        }
                                    }),
                                )
                            });
                            Ok(())
                        }));
                    let mut token = 0;
                    core.add_ScriptDialogOpening(&handler, &mut token)?;
                    // 注册成功后再关闭默认 UI。任何初始化错误都由调用方关闭该面板。
                    if let Err(error) = settings.SetAreDefaultScriptDialogsEnabled(false) {
                        let _ = core.remove_ScriptDialogOpening(token);
                        return Err(error);
                    }
                    Ok(())
                })();
                let _ = tx.send(result.map_err(|error| error.to_string()));
            })
            .map_err(|error| error.to_string())?;
        tauri::async_runtime::spawn_blocking(move || {
            rx.recv().map_err(|error| error.to_string())?
        })
        .await
        .map_err(|error| error.to_string())?
    }
}

#[cfg(windows)]
pub use popup_dialogs::install as install_popup_dialogs;

pub fn popup_load_ready(
    expected: &url::Url,
    url: &url::Url,
    event: tauri::webview::PageLoadEvent,
) -> bool {
    event == tauri::webview::PageLoadEvent::Finished
        && popup_document_matches(expected, url.as_str(), url.as_str())
}

pub fn popup_document_matches(expected: &url::Url, source: &str, current: &str) -> bool {
    let normalized = |value: &str| {
        url::Url::parse(value).ok().map(|mut u| {
            u.set_fragment(None);
            u
        })
    };
    let mut expected = expected.clone();
    expected.set_fragment(None);
    expected.scheme() == "chrome-extension"
        && normalized(source).as_ref() == Some(&expected)
        && normalized(current).as_ref() == Some(&expected)
}

fn popup_message_size(message: &str) -> Option<(f64, f64)> {
    if message.len() > 256 {
        return None;
    }
    let value: serde_json::Value = serde_json::from_str(message).ok()?;
    if value.get("kind")?.as_str()? != "size" {
        return None;
    }
    let (w, h) = (
        value.get("width")?.as_f64()?,
        value.get("height")?.as_f64()?,
    );
    (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0).then_some((w, h))
}

fn popup_target_is_outside(owner: isize, target: &PopupTarget, foreground: bool) -> bool {
    owner != 0
        && owner != target.owner
        && !(foreground && !target.shown && owner == target.main_owner)
}

#[cfg(windows)]
fn root_owner(hwnd: windows::Win32::Foundation::HWND) -> isize {
    use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GA_ROOTOWNER};
    unsafe { GetAncestor(hwnd, GA_ROOTOWNER).0 as isize }
}

#[cfg(windows)]
pub fn watch_popup_outside_clicks(main: &tauri::Window, generation: u64) -> Result<(), String> {
    use std::cell::RefCell;
    use windows::Win32::{
        Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            WindowsAndMessaging::*,
        },
    };

    struct WatchedPopup {
        generation: u64,
        app: AppHandle,
    }

    impl WatchedPopup {
        fn consider(&self, owner: isize, foreground: bool) {
            // 先在监听线程取消首显，不能等到 UI 线程处理 hide 才作废请求。
            if let Some(popup) =
                self.app
                    .state::<PopupGeneration>()
                    .dismiss(self.generation, owner, foreground)
            {
                let _ = self.app.run_on_main_thread(move || {
                    let _ = popup.hide();
                });
            }
        }
    }

    thread_local! {
        static POPUP: RefCell<Option<WatchedPopup>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn foreground_changed(
        _hook: HWINEVENTHOOK,
        _event: u32,
        foreground: HWND,
        _object: i32,
        _child: i32,
        _event_thread: u32,
        _event_time: u32,
    ) {
        POPUP.with(|slot| {
            if let Some(popup) = slot.borrow().as_ref() {
                popup.consider(root_owner(foreground), true);
            }
        });
    }

    unsafe extern "system" fn mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        if code >= 0
            && matches!(
                w.0 as u32,
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
            )
        {
            POPUP.with(|slot| {
                if let Some(popup) = slot.borrow().as_ref() {
                    let data = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
                    popup.consider(root_owner(unsafe { WindowFromPoint(data.pt) }), false);
                }
            });
        }
        unsafe { CallNextHookEx(None, code, w, l) }
    }

    let app = main.app_handle().clone();
    let hwnd = main.hwnd().map_err(|e| e.to_string())?;
    // 保留主窗的初始焦点交接，不把已经切走的外部窗口误当作起始窗口。
    let main_owner = root_owner(hwnd);
    let lifetime = app.state::<PopupGeneration>();
    if !lifetime.update_target(generation, |target| {
        target.main_owner = main_owner;
    }) {
        return Ok(());
    }
    let hwnd = hwnd.0 as isize;
    let app_for_hook = app.clone();
    let (tx, rx) = std::sync::mpsc::sync_channel::<Result<PopupWatcher, String>>(1);
    std::thread::Builder::new()
        .spawn(move || unsafe {
            let hwnd = HWND(hwnd as *mut _);
            let mut msg = MSG::default();
            // 先建消息队列，收起时才能可靠地投递 WM_QUIT。
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            let module = HINSTANCE(GetWindowLongPtrW(hwnd, GWLP_HINSTANCE) as *mut _);
            let mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), Some(module), 0);
            let foreground_hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(foreground_changed),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            if foreground_hook.is_invalid() {
                eprintln!("扩展面板无法监听前台窗口切换");
            }
            if let Err(error) = &mouse_hook {
                eprintln!("扩展面板无法监听外部点击：{error}");
            }
            if foreground_hook.is_invalid() && mouse_hook.is_err() {
                let _ = tx.send(Err("前台窗口与鼠标监听均未安装".into()));
                return;
            }
            POPUP.with(|slot| {
                *slot.borrow_mut() = Some(WatchedPopup {
                    generation,
                    app: app_for_hook,
                });
            });
            if tx.send(Ok(PopupWatcher(GetCurrentThreadId()))).is_ok() {
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
            }
            if let Ok(mouse_hook) = mouse_hook {
                let _ = UnhookWindowsHookEx(mouse_hook);
            }
            if !foreground_hook.is_invalid() {
                let _ = UnhookWinEvent(foreground_hook);
            }
        })
        .map_err(|e| e.to_string())?;
    let watcher = rx.recv().map_err(|e| e.to_string())??;
    if lifetime.register_watcher(generation, watcher) {
        // 监听就绪后复核一次，覆盖命令入队到监听安装之间已经发生的切窗。
        let owner = root_owner(unsafe { GetForegroundWindow() });
        let mut state = lifetime.0.lock().unwrap();
        let active_owner = state.active.as_ref().map(|request| request.target.owner);
        if let Some(slot) = state.slot(generation) {
            if owner != active_owner.unwrap_or_default()
                && slot
                    .as_ref()
                    .is_some_and(|request| popup_target_is_outside(owner, &request.target, true))
            {
                slot.take();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod popup_tests {
    use super::*;

    #[test]
    fn popup_waits_for_the_expected_extension_document_to_finish() {
        use tauri::webview::PageLoadEvent::{Finished, Started};
        let page = url::Url::parse("chrome-extension://abc/popup.html").unwrap();
        let blank = url::Url::parse("about:blank").unwrap();
        assert!(!popup_load_ready(&page, &blank, Finished));
        assert!(!popup_load_ready(&page, &page, Started));
        assert!(popup_load_ready(&page, &page, Finished));
    }

    #[test]
    fn popup_watches_during_preparation_and_tolerates_missing_hooks() {
        let lifetime = PopupGeneration::default();
        let mut watched = None;
        let first = lifetime.begin_request(false, |id| {
            watched = Some(id);
            assert!(lifetime.can_show(id, true, false));
            Err("监听不可用".into())
        });
        assert_eq!(watched, Some(first));
        assert!(lifetime.activate(first));
        let next = lifetime.begin_request(true, |_| panic!("普通窗口不监听点外"));
        assert!(lifetime.can_show(first, true, false));
        assert!(lifetime.can_show(next, true, false));
        lifetime.invalidate();
        for id in [first, next] {
            assert!(!lifetime.can_show(id, true, false));
        }
    }

    #[test]
    fn popup_reopens_fresh_only_when_the_replacement_is_current() {
        let lifetime = PopupGeneration::default();
        let first = lifetime.request();
        assert!(lifetime.activate(first));
        let stale = lifetime.request();
        let next = lifetime.request();
        assert!(!lifetime
            .replace_previous(stale, || panic!("过期请求不能销毁当前面板"))
            .unwrap());
        assert!(lifetime.can_show(first, true, false));
        let mut destroyed = false;
        assert!(lifetime
            .replace_previous(next, || {
                destroyed = true;
                // 旧窗口的销毁事件可能同步回调，不应取消替代它的新窗口。
                assert!(!lifetime.cancel(first));
                Ok(())
            })
            .unwrap());
        assert!(destroyed);
        assert!(lifetime.can_show(next, true, false));
    }

    #[test]
    fn popup_setup_error_destroys_only_the_failed_window_and_silences_stale_errors() {
        let lifetime = PopupGeneration::default();
        for current in [true, false] {
            let id = lifetime.request();
            assert!(lifetime.activate(id));
            if !current {
                lifetime.cancel(id);
            }
            let mut destroyed = false;
            let result = lifetime.finish_setup(
                id,
                Err("初始化失败".into()),
                || lifetime.can_show(id, true, false),
                || destroyed = true,
            );
            assert!(destroyed);
            assert!(!lifetime.can_show(id, true, false));
            assert_eq!(result.is_err(), current);
        }
        let id = lifetime.request();
        lifetime
            .finish_setup(id, Ok(()), || true, || panic!("成功时不能销毁面板"))
            .unwrap();
        assert!(lifetime.can_show(id, true, false));
    }

    #[test]
    fn popup_first_show_prefers_measured_size_and_only_shows_once() {
        let fallback = (800.0, 600.0);
        let mut popup = PopupPresentation::new(fallback, false, false);
        // 加载完成前的测量只缓存，不改窗口。
        assert_eq!(popup.measure((240.0, 180.0)), None);
        assert_eq!(popup.measure((330.0, 210.0)), None);
        assert_eq!(popup.first_show_size(true), None);
        popup.loaded();
        // 就绪后按最后一次隐藏期测量首显，而不是先闪一帧兜底大窗。
        assert_eq!(popup.first_show_size(true), Some((330.0, 210.0)));
        // 之后页面测量直接更新窗口。
        assert_eq!(popup.measure((400.0, 260.0)), Some((400.0, 260.0)));
        assert_eq!(popup.first_show_size(true), None);
        // 未量到内容时退回兜底尺寸。
        let mut unmeasured = PopupPresentation::new(fallback, false, false);
        unmeasured.loaded();
        assert_eq!(unmeasured.first_show_size(true), Some(fallback));
        // 请求在显示前失效则不再出现。
        let mut cancelled = PopupPresentation::new(fallback, false, false);
        cancelled.loaded();
        assert_eq!(cancelled.first_show_size(false), None);
        assert_eq!(cancelled.first_show_size(true), None);
    }

    #[test]
    fn popup_manual_or_dragging_size_is_not_overwritten_by_page() {
        let fallback = (800.0, 600.0);
        let mut manual = PopupPresentation::new((520.0, 420.0), true, false);
        manual.loaded();
        assert_eq!(manual.measure((330.0, 210.0)), None);
        assert_eq!(manual.first_show_size(true), Some((520.0, 420.0)));

        let mut dragged = PopupPresentation::new(fallback, false, false);
        dragged.loaded();
        assert_eq!(dragged.first_show_size(true), Some(fallback));
        dragged.start_drag();
        assert_eq!(dragged.measure((330.0, 210.0)), None);
        // 单纯移动或取消拖动不改变尺寸，也不转手动。
        assert_eq!(dragged.finish_drag(None), None);
        assert_eq!(dragged.measure((330.0, 210.0)), Some((330.0, 210.0)));
        // 真正改变尺寸才保存并接管后续测量。
        dragged.start_drag();
        assert_eq!(
            dragged.finish_drag(Some((610.0, 480.0))),
            Some((610.0, 480.0))
        );
        assert_eq!(dragged.measure((330.0, 210.0)), None);
    }

    #[test]
    fn ordinary_window_keeps_initial_and_remembered_size_despite_page_measurements() {
        for size in [(800.0, 600.0), (520.0, 420.0)] {
            let mut window = PopupPresentation::new(size, false, true);
            assert_eq!(window.measure((480.0, 240.0)), None);
            window.loaded();
            assert_eq!(window.first_show_size(true), Some(size));
            assert_eq!(window.measure((1200.0, 900.0)), None);
            window.start_drag();
            assert_eq!(
                window.finish_drag(Some((610.0, 480.0))),
                Some((610.0, 480.0))
            );
            assert_eq!(window.measure((480.0, 240.0)), None);
        }
    }

    #[test]
    fn popup_auto_size_uses_chromium_content_limit() {
        assert_eq!(popup_content_limit((480.0, 300.0), false), (480.0, 300.0));
        assert_eq!(popup_content_limit((1200.0, 900.0), false), (800.0, 600.0));
        // 手动尺寸可以超过自动上限。
        assert_eq!(popup_content_limit((1200.0, 900.0), true), (1200.0, 900.0));
    }

    #[test]
    fn popup_only_shows_for_the_current_unlocked_visible_request() {
        let lifetime = PopupGeneration::default();
        let replaced = lifetime.request();
        let current = lifetime.request();
        assert!(!lifetime.activate(replaced));
        assert!(lifetime.activate(current));
        assert!(!lifetime.cancel(replaced));
        assert!(!lifetime.can_show(current, false, false));
        assert!(!lifetime.can_show(current, true, true));
        assert!(lifetime.can_show(current, true, false));

        lifetime.invalidate();
        // 解锁或重新显示主窗口后，已经收起的请求仍然无效。
        assert!(!lifetime.can_show(current, true, false));
    }

    #[test]
    fn popup_loading_cancel_before_or_after_activation_prevents_late_show() {
        let lifetime = PopupGeneration::default();
        for (activate, owner, foreground) in [(false, 200, true), (true, 100, false)] {
            let pending = lifetime.request();
            lifetime.update_target(pending, |target| target.main_owner = 100);
            if activate {
                assert!(lifetime.activate(pending));
            }
            lifetime.dismiss(pending, 100, true);
            assert!(lifetime.can_show(pending, true, false));
            lifetime.dismiss(pending, owner, foreground);
            assert!(!lifetime.can_show(pending, true, false));
            assert!(!lifetime.activate(pending));
        }
    }

    #[test]
    fn popup_keeps_owned_dialogs_and_still_closes_after_an_invalid_request() {
        let lifetime = PopupGeneration::default();
        let active = lifetime.request();
        assert!(lifetime.activate(active));
        lifetime.update_target(active, |target| {
            target.owner = 100;
            target.shown = true;
        });
        let invalid = lifetime.request();
        assert!(lifetime.cancel(invalid));
        for foreground in [false, true] {
            lifetime.dismiss(active, 100, foreground);
            assert!(lifetime.can_show(active, true, false));
        }
        lifetime.dismiss(active, 200, true);
        assert!(!lifetime.can_show(active, true, false));
    }

    #[cfg(windows)]
    #[test]
    fn popup_script_dialog_keeps_its_panel_until_the_dialog_ends() {
        let lifetime = PopupGeneration::default();
        let active = lifetime.request();
        assert!(lifetime.activate(active));
        lifetime.update_target(active, |target| {
            target.owner = 100;
            target.shown = true;
            // 用空句柄验证状态转换，避免单元测试向宿主窗口发送关闭消息。
            target.script_dialog = Some(PopupScriptDialog(0));
        });
        for foreground in [false, true] {
            lifetime.dismiss(active, 200, foreground);
            assert!(lifetime.can_show(active, true, false));
        }
        lifetime.update_target(active, |target| target.script_dialog = None);
        lifetime.dismiss(active, 200, false);
        assert!(!lifetime.can_show(active, true, false));

        let next = lifetime.request();
        assert!(lifetime.activate(next));
        lifetime.update_target(next, |target| {
            target.script_dialog = Some(PopupScriptDialog(0));
        });
        lifetime.invalidate();
        assert!(!lifetime.can_show(next, true, false));
        assert!(!lifetime.update_target(active, |_| panic!("旧代次不能操作新面板")));
    }

    #[cfg(windows)]
    #[test]
    fn popup_stops_its_watcher_on_hide_and_accepts_a_watcher_on_reopen() {
        use std::{sync::mpsc, thread, time::Duration};
        use windows::Win32::{System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::*};

        fn watcher() -> (PopupWatcher, mpsc::Receiver<()>) {
            let (ready, thread_id) = mpsc::sync_channel(1);
            let (stopped, done) = mpsc::sync_channel(1);
            thread::spawn(move || unsafe {
                let mut msg = MSG::default();
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                ready.send(GetCurrentThreadId()).unwrap();
                assert_eq!(GetMessageW(&mut msg, None, 0, 0).0, 0);
                assert_eq!(msg.message, WM_QUIT);
                stopped.send(()).unwrap();
            });
            (PopupWatcher(thread_id.recv().unwrap()), done)
        }

        let lifetime = PopupGeneration::default();
        let first = lifetime.request();
        let (first_watcher, first_done) = watcher();
        assert!(lifetime.register_watcher(first, first_watcher));
        lifetime.invalidate();
        first_done.recv_timeout(Duration::from_secs(3)).unwrap();

        let (late_watcher, late_done) = watcher();
        assert!(!lifetime.register_watcher(first, late_watcher));
        late_done.recv_timeout(Duration::from_secs(3)).unwrap();

        let reopened = lifetime.request();
        let (next_watcher, next_done) = watcher();
        assert!(lifetime.register_watcher(reopened, next_watcher));
        assert!(!lifetime.cancel(first));
        assert!(lifetime.can_show(reopened, true, false));
        assert!(lifetime.cancel(reopened));
        next_done.recv_timeout(Duration::from_secs(3)).unwrap();
    }

    #[test]
    fn popup_bridge_rejects_other_documents_and_malformed_sizes() {
        let expected = url::Url::parse("chrome-extension://abc/popup.html").unwrap();
        assert!(popup_document_matches(
            &expected,
            "chrome-extension://abc/popup.html#tab",
            expected.as_str()
        ));
        for source in [
            "about:blank",
            "https://example.test/popup.html",
            "chrome-extension://other/popup.html",
            "chrome-extension://abc/other.html",
        ] {
            assert!(!popup_document_matches(
                &expected,
                source,
                expected.as_str()
            ));
            assert!(!popup_document_matches(
                &expected,
                expected.as_str(),
                source
            ));
        }
        for message in [
            r#"{"kind":"size","width":-1,"height":10}"#,
            r#"{"kind":"dialog","width":10,"height":10}"#,
            r#"{"kind":"size","width":"10","height":10}"#,
            "not json",
        ] {
            assert!(popup_message_size(message).is_none());
        }
        assert_eq!(
            popup_message_size(r#"{"kind":"size","width":320,"height":240}"#),
            Some((320.0, 240.0))
        );
    }

    #[test]
    fn popup_flips_from_button_top_and_prefers_below_when_it_fits() {
        let anchor = PopupPlacement {
            left: -50.0,
            top: 818.0,
            right: -10.0,
            bottom: 850.0,
        };
        let work = (-1920.0, 0.0, 1920.0, 1040.0);
        assert_eq!(
            popup_layout(anchor, work, (400.0, 600.0), 1.0),
            Some((-410.0, 214.0, 400.0, 600.0))
        );
        assert_eq!(
            popup_layout(anchor, work, (400.0, 90.0), 1.0),
            Some((-410.0, 854.0, 400.0, 90.0))
        );
    }

    #[test]
    fn popup_picks_button_interior_at_a_monitor_seam() {
        let anchor: PopupAnchor =
            serde_json::from_str(r#"{"left":32,"top":16,"right":64,"bottom":40}"#).unwrap();
        let placement = anchor
            .to_screen(
                tauri::PhysicalPosition::new(-96, 0),
                tauri::PhysicalSize::new(900, 600),
                1.5,
            )
            .unwrap();
        assert_eq!(placement.right, 0.0);
        assert_eq!(placement.monitor_point(), (-24.0, 42.0));
        let narrow = PopupPlacement {
            left: -1.0,
            right: 0.0,
            ..placement
        };
        assert_eq!(narrow.monitor_point().0, -1.0);
    }

    #[test]
    fn popup_uses_physical_work_area_and_target_dpi() {
        let layout = popup_layout(
            PopupPlacement {
                left: 3760.0,
                top: 60.0,
                right: 3800.0,
                bottom: 100.0,
            },
            (1920.0, 0.0, 1920.0, 1080.0),
            (400.0, 9000.0),
            2.0,
        )
        .unwrap();
        assert_eq!(layout, (3000.0, 0.0, 800.0, 1080.0));
    }

    #[test]
    fn popup_fractional_dpi_stays_inside_right_work_area_edge() {
        let (x, _, width, _) = popup_layout(
            PopupPlacement {
                left: 1880.0,
                top: 60.0,
                right: 1920.0,
                bottom: 100.0,
            },
            (0.0, 0.0, 1920.0, 1080.0),
            (241.0, 201.0),
            1.5,
        )
        .unwrap();
        // 与窗口 API 相同，物理位置与尺寸分别以整数传入。
        assert_eq!(x.round() + width.round(), 1920.0);
    }

    #[test]
    fn popup_rejects_non_finite_and_non_positive_content() {
        let anchor = PopupPlacement {
            left: 0.0,
            top: 0.0,
            right: 20.0,
            bottom: 20.0,
        };
        for size in [
            (f64::NAN, 20.0),
            (20.0, f64::INFINITY),
            (0.0, 20.0),
            (-1.0, 20.0),
        ] {
            assert!(popup_layout(anchor, (0.0, 0.0, 1920.0, 1080.0), size, 1.0).is_none());
        }
    }
}
