//! 无标题栏扩展窗口的原生边缘拖动；调用方负责启用 resizable。
//!
//! install 必须异步 await，不能在 UI/WebView2 回调中 block_on 或同步等待。
//! on_resize 在窗口线程同步执行，应只更新短状态或投递任务，不能阻塞或 panic。
//! 仅处理父 HWND 收到的命中测试；WebView2 子窗口覆盖边缘时可能收不到消息。

#![cfg(windows)]

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};
use windows::Win32::{
    Foundation::{
        GetLastError, SetLastError, ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    },
    Graphics::Gdi::ScreenToClient,
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{
        CallWindowProcW, DefWindowProcW, GetClientRect, GetWindowLongPtrW,
        GetWindowThreadProcessId, IsZoomed, SetWindowLongPtrW, GWLP_WNDPROC, GWL_STYLE, HTBOTTOM,
        HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, WM_DPICHANGED,
        WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_NCDESTROY, WM_NCHITTEST, WS_THICKFRAME,
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ResizeEvent {
    /// 进入系统移动/缩放循环；单纯程序调整尺寸不会触发。
    Started,
    /// Some 为改变后的逻辑客户区尺寸；取消、未改变、读取失败或销毁为 None。
    Finished(Option<(f64, f64)>),
}

struct Context {
    previous: isize,
    scale: Cell<f64>,
    dragging: Cell<bool>,
    initial_size: Cell<Option<(i32, i32)>>,
    on_resize: Box<dyn Fn(ResizeEvent) + Send + Sync>,
}

thread_local! {
    // 不占用 Tao 的 GWLP_USERDATA，也不把不同弹窗的旧过程混在全局单例里。
    static WINDOWS: RefCell<HashMap<isize, Rc<Context>>> = RefCell::default();
}

/// 从任意线程发起安装；重复安装同一 HWND 返回错误，保留首次回调。
/// 窗口销毁时自动清理，调用方不需要保存句柄或主动卸载。
pub async fn install(
    window: &tauri::WebviewWindow,
    on_resize: impl Fn(ResizeEvent) + Send + Sync + 'static,
) -> Result<(), String> {
    let target = window.clone();
    let (tx, mut rx) = tauri::async_runtime::channel(1);
    // 只回传一次安装结果；异步 recv 不会堵住负责安装的窗口线程。
    window
        .run_on_main_thread(move || {
            let result = (|| {
                let hwnd = HWND(target.hwnd().map_err(|e| e.to_string())?.0 as *mut _);
                let scale = target.scale_factor().map_err(|e| e.to_string())?;
                install_on_window_thread(hwnd, scale, Box::new(on_resize))
            })();
            let _ = tx.try_send(result);
        })
        .map_err(|e| e.to_string())?;
    rx.recv()
        .await
        .ok_or_else(|| "窗口线程未返回拖动监听安装结果".to_string())?
}

fn install_on_window_thread(
    hwnd: HWND,
    scale: f64,
    on_resize: Box<dyn Fn(ResizeEvent) + Send + Sync>,
) -> Result<(), String> {
    if !scale.is_finite() || scale <= 0.0 {
        return Err("窗口缩放比例无效".into());
    }
    if unsafe { GetWindowThreadProcessId(hwnd, None) } != unsafe { GetCurrentThreadId() } {
        return Err("拖动监听必须在 HWND 所属线程安装".into());
    }
    let key = hwnd.0 as isize;
    if WINDOWS.with(|windows| windows.borrow().contains_key(&key)) {
        return Err("此窗口已安装拖动监听".into());
    }
    let proc = wnd_proc as *const () as usize as isize;
    let current = unsafe { GetWindowLongPtrW(hwnd, GWLP_WNDPROC) };
    if current == 0 || current == proc {
        return Err("无法取得窗口原始消息过程".into());
    }
    let previous = unsafe {
        SetLastError(ERROR_SUCCESS);
        SetWindowLongPtrW(hwnd, GWLP_WNDPROC, proc)
    };
    if previous == 0 {
        let error = unsafe { GetLastError() };
        return Err(format!("安装窗口拖动监听失败：Win32 {}", error.0));
    }
    WINDOWS.with(|windows| {
        windows.borrow_mut().insert(
            key,
            Rc::new(Context {
                previous,
                scale: Cell::new(scale),
                dragging: Cell::new(false),
                initial_size: Cell::new(None),
                on_resize,
            }),
        );
    });
    Ok(())
}

fn client_size(hwnd: HWND) -> Option<(i32, i32)> {
    let mut rect = RECT::default();
    unsafe { GetClientRect(hwnd, &mut rect) }.ok()?;
    let size = (rect.right - rect.left, rect.bottom - rect.top);
    (size.0 > 0 && size.1 > 0).then_some(size)
}

fn notify(context: &Context, event: ResizeEvent) {
    // 外部回调的 panic 不能穿过 Win32 的 FFI 边界。
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (context.on_resize)(event)))
        .is_err()
    {
        eprintln!("窗口拖动监听回调发生 panic");
    }
}

fn edge_hit(width: i32, height: i32, x: i32, y: i32, border: i32) -> Option<u32> {
    if x < 0 || y < 0 || x >= width || y >= height {
        return None;
    }
    let horizontal = if x < border {
        -1
    } else if x >= width - border {
        1
    } else {
        0
    };
    let vertical = if y < border {
        -1
    } else if y >= height - border {
        1
    } else {
        0
    };
    match (horizontal, vertical) {
        (-1, -1) => Some(HTTOPLEFT),
        (1, -1) => Some(HTTOPRIGHT),
        (-1, 1) => Some(HTBOTTOMLEFT),
        (1, 1) => Some(HTBOTTOMRIGHT),
        (-1, 0) => Some(HTLEFT),
        (1, 0) => Some(HTRIGHT),
        (0, -1) => Some(HTTOP),
        (0, 1) => Some(HTBOTTOM),
        _ => None,
    }
}

fn hit_test(hwnd: HWND, lparam: LPARAM, scale: f64) -> Option<u32> {
    if unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32 & WS_THICKFRAME.0 == 0
        || unsafe { IsZoomed(hwnd) }.as_bool()
    {
        return None;
    }
    // 屏幕坐标有负值，不能把 LPARAM 的两个半字直接当无符号数。
    let mut point = POINT {
        x: lparam.0 as i16 as i32,
        y: (lparam.0 >> 16) as i16 as i32,
    };
    unsafe { ScreenToClient(hwnd, &mut point) }.ok().ok()?;
    let (width, height) = client_size(hwnd)?;
    edge_hit(width, height, point.x, point.y, (6.0 * scale).ceil() as i32)
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // 先克隆 Rc、释放 RefCell 借用；转发和回调都可能同步重入本过程。
    let context = WINDOWS.with(|windows| windows.borrow().get(&(hwnd.0 as isize)).cloned());
    let Some(context) = context else {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };
    match message {
        WM_NCHITTEST => {
            if let Some(hit) = hit_test(hwnd, lparam, context.scale.get()) {
                return LRESULT(hit as isize);
            }
        }
        WM_DPICHANGED => {
            let dpi = (wparam.0 & 0xffff) as u32;
            if dpi != 0 {
                // 后续命中和完成尺寸使用新显示器 DPI，不在 WndProc 内调用 Tauri getter。
                context.scale.set(f64::from(dpi) / 96.0);
            }
        }
        WM_ENTERSIZEMOVE if !context.dragging.replace(true) => {
            context.initial_size.set(client_size(hwnd));
            notify(&context, ResizeEvent::Started);
        }
        _ => {}
    }
    let previous = unsafe {
        std::mem::transmute::<isize, unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>(
            context.previous,
        )
    };
    let result = unsafe { CallWindowProcW(Some(previous), hwnd, message, wparam, lparam) };
    if message == WM_NCDESTROY {
        // 原过程销毁期间仍可重入；转发完成后才释放逐 HWND 上下文。
        WINDOWS.with(|windows| {
            windows.borrow_mut().remove(&(hwnd.0 as isize));
        });
        if context.dragging.replace(false) {
            notify(&context, ResizeEvent::Finished(None));
        }
    } else if message == WM_EXITSIZEMOVE && context.dragging.replace(false) {
        // 不监听 WM_SIZE：程序自动调整也会发它，无法代表一次真实系统拖动。
        let initial = context.initial_size.take();
        let size = initial
            .zip(client_size(hwnd))
            .and_then(|(initial, current)| {
                (initial != current).then(|| {
                    let scale = context.scale.get();
                    (f64::from(current.0) / scale, f64::from(current.1) / scale)
                })
            });
        notify(&context, ResizeEvent::Finished(size));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_edges_corners_and_outside() {
        for (x, y, expected) in [
            (0, 0, Some(HTTOPLEFT)),
            (99, 0, Some(HTTOPRIGHT)),
            (0, 79, Some(HTBOTTOMLEFT)),
            (99, 79, Some(HTBOTTOMRIGHT)),
            (0, 40, Some(HTLEFT)),
            (99, 40, Some(HTRIGHT)),
            (50, 0, Some(HTTOP)),
            (50, 79, Some(HTBOTTOM)),
            (6, 6, None),
            (93, 73, None),
            (-1, 40, None),
            (100, 40, None),
            (50, -1, None),
            (50, 80, None),
        ] {
            assert_eq!(edge_hit(100, 80, x, y, 6), expected, "{x}, {y}");
        }
        assert_eq!(edge_hit(100, 80, 8, 40, 9), Some(HTLEFT));
        assert_eq!(edge_hit(100, 80, 9, 40, 9), None);
    }
}
