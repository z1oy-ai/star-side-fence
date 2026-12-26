//! Окошко подсказки. Клики проходят сквозь него.
use crate::win::{self, wide};
use crate::{group_ui, settings};
use std::cell::Cell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

thread_local!(static WINDOW: Cell<isize> = const { Cell::new(0) });

pub unsafe fn hide() {
    let hwnd = WINDOW.get() as HWND;
    if !hwnd.is_null() {
        ShowWindow(hwnd, SW_HIDE);
    }
}

unsafe fn create() -> HWND {
    let instance = GetModuleHandleW(null());
    let class = wide("SidebarTip");
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(DefWindowProcW);
    wc.hInstance = instance;
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    let ex = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    CreateWindowExW(ex, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), instance, null())
}

/// `anchor` — кнопка на экране; `left` — панель у левого края.
pub unsafe fn show(text: &str, anchor: RECT, left: bool, dark: bool) {
    if WINDOW.get() == 0 {
        WINDOW.set(create() as isize);
    }
    let hwnd = WINDOW.get() as HWND;
    if hwnd.is_null() {
        return;
    }
    // сначала переносим на нужный монитор, чтобы узнать его масштаб
    SetWindowPos(hwnd, HWND_TOPMOST, anchor.left, anchor.top, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
    let s = GetDpiForWindow(hwnd) as f32 / 96.0;
    settings::with_fonts(|fonts| {
        let pm = group_ui::tooltip(s, fonts, dark, text, left);
        let (w, h) = (pm.width() as i32, pm.height() as i32);
        let x = if left { anchor.right + 6 } else { anchor.left - 6 - w };
        let y = (anchor.top + anchor.bottom - h) / 2;
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
        win::present(hwnd, &pm);
    });
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
}
