//! Окошко с чатом Claude: claude.ai в режиме приложения Edge, без вкладок и адресной строки.
//! Вход и переписку программа не видит: cookie лежат в отдельном профиле Edge на этом ПК.
use crate::win::{self, wide};
use std::path::PathBuf;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const URL: &str = "https://claude.ai/new";
const SIZE: (i32, i32) = (440, 700);

fn edge() -> Option<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| PathBuf::from(d).join(r"Microsoft\Edge\Application\msedge.exe"))
        .find(|p| p.is_file())
}

fn profile() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"StarSideFence\claude"))
}

/// Уже открытое окно. Edge держит скрытое окно, названное путём своего профиля.
unsafe fn find(profile: &str) -> Option<HWND> {
    let (class, title) = (wide("Chrome_MessageWindow"), wide(profile));
    let owner = FindWindowExW(HWND_MESSAGE, null_mut(), class.as_ptr(), title.as_ptr());
    if owner.is_null() {
        return None;
    }
    let mut search = (0u32, null_mut::<core::ffi::c_void>());
    GetWindowThreadProcessId(owner, &mut search.0);
    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> i32 {
        let search = &mut *(data as *mut (u32, HWND));
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut name = [0u16; 32];
        let n = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
        if pid == search.0
            && IsWindowVisible(hwnd) != 0
            && GetWindowTextLengthW(hwnd) > 0
            && String::from_utf16_lossy(&name[..n]) == "Chrome_WidgetWin_1"
        {
            search.1 = hwnd;
            return 0;
        }
        1
    }
    EnumWindows(Some(each), &mut search as *mut _ as LPARAM);
    (!search.1.is_null()).then_some(search.1)
}

static LOCKING: AtomicBool = AtomicBool::new(false);

/// Держит окно чата одного размера, пока оно открыто. Окно чужое (Edge), поэтому
/// убираем у него тянущуюся рамку и кнопку «развернуть», а если размер всё же изменили, возвращаем.
fn lock_size(profile: String) {
    if LOCKING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut missing = 0;
        // первые 15 секунд ждём, пока окно появится; закрыли — поток уходит
        while missing < 150 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            match unsafe { find(&profile) } {
                Some(hwnd) => {
                    missing = 0;
                    unsafe { fix(hwnd) };
                }
                None => missing += 1,
            }
        }
        LOCKING.store(false, Ordering::SeqCst);
    });
}

unsafe fn fix(hwnd: HWND) {
    if IsIconic(hwnd) != 0 {
        return;
    }
    if IsZoomed(hwnd) != 0 {
        ShowWindow(hwnd, SW_RESTORE);
        return;
    }
    let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
    let fixed = style & !((WS_THICKFRAME | WS_MAXIMIZEBOX) as isize);
    let mut now: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut now);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromRect(&now, MONITOR_DEFAULTTONEAREST), &mut mi);
    let s = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
    let width = (SIZE.0 as f32 * s) as i32;
    let height = ((SIZE.1 as f32 * s) as i32).min(mi.rcWork.bottom - mi.rcWork.top);
    let sized = now.right - now.left == width && now.bottom - now.top == height;
    if fixed == style && sized {
        return;
    }
    SetWindowLongPtrW(hwnd, GWL_STYLE, fixed);
    SetWindowPos(hwnd, null_mut(), 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
}

/// Место рядом с панелью, чтобы окно её не закрывало. В логических точках, как ждёт Edge.
unsafe fn place() -> (i32, i32) {
    let panel = win::panel_rect();
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromRect(&panel, MONITOR_DEFAULTTONEAREST), &mut mi);
    let s = (GetDpiForSystem() as f32 / 96.0).max(1.0);
    let px = |v: i32| (v as f32 * s) as i32;
    let work = mi.rcWork;
    let right_half = panel.left + panel.right > work.left + work.right;
    let x = if right_half { panel.left - px(SIZE.0 + 24) } else { panel.right + px(24) };
    let y = panel.top.min(work.bottom - px(SIZE.1)).max(work.top);
    ((x as f32 / s) as i32, (y as f32 / s) as i32)
}

/// Нажатие на кнопку: открыть чат, показать уже открытый или свернуть, если он и так впереди.
pub unsafe fn toggle() {
    let (Some(edge), Some(profile)) = (edge(), profile()) else {
        // без Edge открываем обычную вкладку браузера
        win::run_verb("open", URL, "");
        return;
    };
    let dir = profile.to_string_lossy();
    if let Some(hwnd) = find(&dir) {
        lock_size(dir.to_string());
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
            SetForegroundWindow(hwnd);
        } else if GetForegroundWindow() == hwnd {
            ShowWindow(hwnd, SW_MINIMIZE);
        } else {
            SetForegroundWindow(hwnd);
        }
        return;
    }
    let (x, y) = place();
    let started = std::process::Command::new(edge)
        .arg(format!("--app={URL}"))
        .arg(format!("--user-data-dir={dir}"))
        .arg(format!("--window-size={},{}", SIZE.0, SIZE.1))
        .arg(format!("--window-position={x},{y}"))
        .args(["--no-first-run", "--no-default-browser-check", "--disable-sync"])
        .spawn();
    if started.is_err() {
        win::run_verb("open", URL, "");
        return;
    }
    lock_size(dir.to_string());
}
