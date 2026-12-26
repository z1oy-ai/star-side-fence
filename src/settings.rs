//! Окно настроек: без системной рамки, всё рисуется в `ui`.
use crate::config::Slider;
use crate::items::{Item, Kind};
use crate::shell;
use crate::ui::{self, Hit};
use crate::win::{self, wide};
use std::cell::{Cell, OnceCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

thread_local! {
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static TAB: Cell<usize> = const { Cell::new(0) };
    static HOVER: Cell<Option<Hit>> = const { Cell::new(None) };
    static DRAG: Cell<Option<Slider>> = const { Cell::new(None) };
    static PRESSED: Cell<Option<Hit>> = const { Cell::new(None) };
    static FONTS: OnceCell<Option<ui::Fonts>> = const { OnceCell::new() };
}

fn current() -> HWND {
    WINDOW.get() as HWND
}

fn load_fonts() -> Option<ui::Fonts> {
    let dir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
    let dir = std::path::Path::new(&dir).join("Fonts");
    let load = |names: &[&str]| {
        names
            .iter()
            .filter_map(|n| std::fs::read(dir.join(n)).ok())
            .find_map(|data| ab_glyph::FontVec::try_from_vec(data).ok())
    };
    Some(ui::Fonts {
        regular: load(&["segoeui.ttf", "arial.ttf"])?,
        bold: load(&["seguisb.ttf", "segoeuib.ttf", "arialbd.ttf"])?,
    })
}

/// Шрифты общие для настроек и окошка папки.
pub fn with_fonts(f: impl FnOnce(&ui::Fonts)) {
    FONTS.with(|c| {
        if let Some(fonts) = c.get_or_init(load_fonts) {
            f(fonts)
        }
    });
}

/// Масштаб и логический размер окна. Если окно меньше макета — сжимаем.
unsafe fn metrics(hwnd: HWND) -> (f32, f32, f32) {
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut r);
    let (pw, ph) = (r.right as f32, r.bottom as f32);
    let dpi = GetDpiForWindow(hwnd) as f32 / 96.0;
    let s = dpi.min(pw / ui::W).min(ph / ui::H).max(0.3);
    (s, pw / s, ph / s)
}

pub unsafe fn refresh() {
    let hwnd = current();
    if !hwnd.is_null() {
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe fn work_area(hwnd: HWND) -> (RECT, RECT) {
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
    (mi.rcWork, mi.rcMonitor)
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
        0,
        class.as_ptr(),
        title.as_ptr(),
        WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
        0, 0, 100, 100,
        null_mut(), null_mut(), instance, null(),
    );
    if hwnd.is_null() {
        return;
    }
    WINDOW.set(hwnd as isize);
    // скруглённые углы в Windows 11 (DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND)
    let round: i32 = 2;
    DwmSetWindowAttribute(hwnd, 33, &round as *const i32 as *const _, 4);

    let s = GetDpiForWindow(hwnd) as f32 / 96.0;
    let (area, _) = work_area(hwnd);
    let (aw, ah) = ((area.right - area.left) as f32, (area.bottom - area.top) as f32);
    let fit = s.min(aw / ui::W).min(ah / ui::H);
    let (w, h) = ((ui::W * fit).round() as i32, (ui::H * fit).round() as i32);
    let x = area.left + (area.right - area.left - w) / 2;
    let y = area.top + (area.bottom - area.top - h) / 2;
    SetWindowPos(hwnd, HWND_TOP, x, y, w, h, 0);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    let (s, w, h) = metrics(hwnd);
    let cfg = win::config();
    let items = win::items();
    with_fonts(|fonts| {
        let pm = ui::render(w, h, s, win::is_dark(&cfg), &cfg, TAB.get(), &items, HOVER.get(), fonts);
        if let Some((mem, bmp, old)) = win::bitmap(&pm) {
            BitBlt(dc, 0, 0, pm.width() as i32, pm.height() as i32, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp);
            DeleteDC(mem);
        }
    });
    EndPaint(hwnd, &ps);
}

/// Курсор в логических координатах и что под ним.
unsafe fn under(hwnd: HWND, lp: LPARAM) -> (f32, f32, Option<Hit>) {
    let (s, w, _) = metrics(hwnd);
    let px = (lp & 0xffff) as i16 as f32 / s;
    let py = ((lp >> 16) & 0xffff) as i16 as f32 / s;
    (px, w, ui::hit(w, TAB.get(), win::items().len(), px, py))
}

unsafe fn slide(hwnd: HWND, slider: Slider, w: f32, px: f32) {
    let mut cfg = win::config();
    cfg.set(slider, ui::value_at(w, slider, px));
    if cfg != win::config() {
        win::set_config(cfg, false);
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => {
            // заголовок (кроме кружков) тащит окно
            let mut p = POINT { x: (lp & 0xffff) as i16 as i32, y: ((lp >> 16) & 0xffff) as i16 as i32 };
            ScreenToClient(hwnd, &mut p);
            let (s, w, _) = metrics(hwnd);
            let (x, y) = (p.x as f32 / s, p.y as f32 / s);
            if y < ui::TITLE_H && ui::hit(w, TAB.get(), win::items().len(), x, y).is_none() {
                HTCAPTION as LRESULT
            } else {
                HTCLIENT as LRESULT
            }
        }
        WM_GETMINMAXINFO => {
            // без рамки окно развернулось бы поверх панели задач
            let info = &mut *(lp as *mut MINMAXINFO);
            let (work, monitor) = work_area(hwnd);
            info.ptMaxPosition = POINT { x: work.left - monitor.left, y: work.top - monitor.top };
            info.ptMaxSize = POINT { x: work.right - work.left, y: work.bottom - work.top };
            0
        }
        WM_SIZE => {
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
            let (px, w, hit) = under(hwnd, lp);
            if let Some(slider) = DRAG.get() {
                slide(hwnd, slider, w, px);
            } else if hit != HOVER.get() {
                HOVER.set(hit);
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            HOVER.set(None);
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONDOWN => {
            let (px, w, hit) = under(hwnd, lp);
            PRESSED.set(hit);
            if let Some(Hit::Slider(slider)) = hit {
                DRAG.set(Some(slider));
                SetCapture(hwnd);
                slide(hwnd, slider, w, px);
            }
            0
        }
        WM_LBUTTONUP => {
            if DRAG.get().is_some() {
                ReleaseCapture(); // сохранение — в WM_CAPTURECHANGED
                return 0;
            }
            let (_, _, hit) = under(hwnd, lp);
            let pressed = PRESSED.take();
            match hit.filter(|h| pressed == Some(*h)) {
                Some(Hit::Close) => {
                    DestroyWindow(hwnd);
                }
                Some(Hit::Minimize) => {
                    ShowWindow(hwnd, SW_MINIMIZE);
                }
                Some(Hit::Maximize) => {
                    ShowWindow(hwnd, if IsZoomed(hwnd) != 0 { SW_RESTORE } else { SW_MAXIMIZE });
                }
                Some(Hit::Tab(t)) => {
                    TAB.set(t);
                    InvalidateRect(hwnd, null(), 0);
                }
                Some(Hit::AddFolder) => {
                    if let Some(path) = shell::pick_folder(hwnd) {
                        win::add_item(Item { kind: Kind::Folder, path, icon: String::new() });
                    }
                }
                Some(Hit::AddFile) => {
                    if let Some(path) = shell::pick_file(hwnd, false) {
                        win::add_item(Item { kind: Kind::File, path, icon: String::new() });
                    }
                }
                Some(Hit::ChangeIcon(i)) => {
                    if let Some(icon) = shell::pick_file(hwnd, true) {
                        let mut list = win::items();
                        if let Some(item) = list.get_mut(i) {
                            item.icon = icon;
                            win::set_items(list);
                        }
                    }
                }
                Some(Hit::Remove(i)) => {
                    let mut list = win::items();
                    if i < list.len() {
                        list.remove(i);
                        win::set_items(list);
                    }
                }
                Some(Hit::Reset) => {
                    // сбрасываем внешний вид, способ открытия папок не трогаем
                    let cfg = crate::config::Config { in_app: win::config().in_app, ..Default::default() };
                    win::set_config(cfg, true);
                    InvalidateRect(hwnd, null(), 0);
                }
                Some(other) => {
                    let mut cfg = win::config();
                    ui::apply(&mut cfg, other);
                    win::set_config(cfg, true);
                    InvalidateRect(hwnd, null(), 0);
                }
                None => {}
            }
            0
        }
        WM_CAPTURECHANGED => {
            if DRAG.take().is_some() {
                win::set_config(win::config(), true);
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
            DRAG.set(None);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
