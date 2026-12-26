//! Окно настроек.
use crate::config::Config;
use crate::ui;
use crate::win::{self, wide};
use std::cell::Cell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static HOVER: Cell<Option<ui::Click>> = const { Cell::new(None) };
}

fn current() -> HWND {
    WINDOW.get() as HWND
}

pub unsafe fn refresh() {
    let hwnd = current();
    if !hwnd.is_null() {
        let dark = win::is_dark(&win::config()) as i32;
        // 20 = DWMWA_USE_IMMERSIVE_DARK_MODE: тёмный заголовок окна
        DwmSetWindowAttribute(hwnd, 20, &dark as *const i32 as *const _, 4);
        InvalidateRect(hwnd, null(), 0);
    }
}

pub unsafe fn open() {
    if !current().is_null() {
        ShowWindow(current(), SW_RESTORE);
        SetForegroundWindow(current());
        return;
    }
    let instance = GetModuleHandleW(null());
    let class = wide("SidebarSettings");
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = instance;
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc); // повторная регистрация просто не сработает

    let title = wide("Настройки");
    let hwnd = CreateWindowExW(
        WS_EX_TOPMOST,
        class.as_ptr(),
        title.as_ptr(),
        WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
        CW_USEDEFAULT, CW_USEDEFAULT, 100, 100,
        null_mut(), null_mut(), instance, null(),
    );
    if hwnd.is_null() {
        return;
    }
    WINDOW.set(hwnd as isize);
    let dpi = GetDpiForWindow(hwnd);
    let s = dpi as f32 / 96.0;
    let mut r = RECT { left: 0, top: 0, right: (ui::W * s).round() as i32, bottom: (ui::H * s).round() as i32 };
    AdjustWindowRectExForDpi(&mut r, WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX, 0, WS_EX_TOPMOST, dpi);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
    let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2;
    SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOZORDER);
    refresh();
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
}

unsafe fn text(dc: HDC, s: f32, t: &str, rect: (f32, f32, f32, f32), color: u32, bold: bool, center: bool) {
    let face = wide("Segoe UI");
    let font = CreateFontW(
        -(15.0 * s).round() as i32, 0, 0, 0,
        if bold { 600 } else { 400 },
        0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, face.as_ptr(),
    );
    let old = SelectObject(dc, font);
    SetTextColor(dc, color);
    let (x, y, w, h) = rect;
    let mut r = RECT {
        left: (x * s) as i32,
        top: (y * s) as i32,
        right: ((x + w) * s) as i32,
        bottom: ((y + h) * s) as i32,
    };
    let t = wide(t);
    let flags = DT_SINGLELINE | DT_VCENTER | if center { DT_CENTER } else { DT_LEFT };
    DrawTextW(dc, t.as_ptr(), -1, &mut r, flags);
    SelectObject(dc, old);
    DeleteObject(font);
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    let s = GetDpiForWindow(hwnd) as f32 / 96.0;
    let cfg: Config = win::config();
    let dark = win::is_dark(&cfg);
    let pm = ui::render(s, dark, &cfg, HOVER.get());
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    if let Some((mem, bmp, old)) = win::bitmap(&pm) {
        SetBkMode(mem, TRANSPARENT as i32);
        // цвета в GDI идут в порядке 0x00BBGGRR
        let main = if dark { 0x00F2EEF0 } else { 0x00281E20 };
        for l in ui::labels() {
            text(mem, s, l.text, (l.x, l.y, 300.0, 24.0), main, l.bold, false);
        }
        for it in ui::items(&cfg) {
            let (x, y, w, h) = it.rect;
            if ui::is_toggle(it.click) {
                text(mem, s, it.label, (x + 14.0, y, w - 70.0, h), main, false, false);
            } else {
                let color = if it.on { 0x00FFFFFF } else { main };
                text(mem, s, it.label, it.rect, color, false, true);
            }
        }
        BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
    }
    EndPaint(hwnd, &ps);
}

unsafe fn item_at(hwnd: HWND, lp: LPARAM) -> Option<ui::Click> {
    let s = GetDpiForWindow(hwnd) as f32 / 96.0;
    let px = (lp & 0xffff) as i16 as f32 / s;
    let py = ((lp >> 16) & 0xffff) as i16 as f32 / s;
    ui::items(&win::config())
        .into_iter()
        .find(|i| {
            let (x, y, w, h) = i.rect;
            px >= x && px < x + w && py >= y && py < y + h
        })
        .map(|i| i.click)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            let h = item_at(hwnd, lp);
            if h != HOVER.get() {
                HOVER.set(h);
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            if let Some(click) = item_at(hwnd, lp) {
                let mut cfg = win::config();
                ui::apply(&mut cfg, click);
                win::set_config(cfg);
                refresh();
            }
            0
        }
        WM_KEYDOWN if wp as u16 == VK_ESCAPE => {
            DestroyWindow(hwnd);
            0
        }
        WM_DESTROY => {
            WINDOW.set(0);
            HOVER.set(None);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
