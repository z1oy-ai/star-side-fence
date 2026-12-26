use crate::config::{Anim, Config, Theme};
use crate::{draw, settings};
use std::cell::{Cell, RefCell};
use std::time::Instant;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TIMER: usize = 1;
const BASE_SIZE: f32 = 0.75; // «100%» на ползунке

#[derive(Default)]
struct State {
    scale: f32,
    t: f32,
    open: bool,
    hover: Option<usize>,
    glow: [f32; draw::COUNT],
    pressed: Option<usize>,
    drag_from: Option<(POINT, POINT)>, // курсор и окно в момент нажатия
    dragged: bool,
    tick: Option<Instant>, // идёт анимация
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static CONFIG: Cell<Option<Config>> = const { Cell::new(None) };
    static PANEL: Cell<isize> = const { Cell::new(0) };
}

fn data_file(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| std::path::Path::new(&d).join(name))
}

pub fn config() -> Config {
    CONFIG.get().unwrap_or_else(|| {
        let c = data_file("sidebar_settings.txt")
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|t| Config::from_text(&t))
            .unwrap_or_default();
        CONFIG.set(Some(c));
        c
    })
}

/// Применяет настройки сразу; на диск пишет только при `save`,
/// чтобы не записывать файл на каждое движение ползунка.
pub fn set_config(c: Config, save: bool) {
    CONFIG.set(Some(c));
    if save {
        if let Some(f) = data_file("sidebar_settings.txt") {
            let _ = std::fs::write(f, c.to_text());
        }
    }
    let hwnd = PANEL.get() as HWND;
    let target = STATE.with_borrow_mut(|st| unsafe {
        st.scale = panel_scale(hwnd);
        repaint(hwnd, st);
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        let (x, y) = clamp(r.left, r.top, st.scale);
        (x != r.left || y != r.top).then_some((x, y))
    });
    if let Some((x, y)) = target {
        unsafe { SetWindowPos(hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    }
}

/// Масштаб панели: DPI экрана × базовый размер × ползунок «Размер».
unsafe fn panel_scale(hwnd: HWND) -> f32 {
    GetDpiForWindow(hwnd) as f32 / 96.0 * BASE_SIZE * config().size / 100.0
}

/// Тёмная ли сейчас тема (с учётом «как в системе»).
pub fn is_dark(c: &Config) -> bool {
    match c.theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::System => {
            let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
            let value = wide("AppsUseLightTheme");
            let mut light: u32 = 1;
            let mut size = 4u32;
            unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_DWORD,
                    null_mut(), &mut light as *mut u32 as *mut _, &mut size,
                );
            }
            light == 0
        }
    }
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn shell(target: &str) -> bool {
    run_verb("open", target, "")
}

fn run_verb(verb: &str, target: &str, args: &str) -> bool {
    let (verb, file, a) = (wide(verb), wide(target), wide(args));
    let ap = if args.is_empty() { null() } else { a.as_ptr() };
    let r = unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), ap, null(), SW_SHOWNORMAL) };
    r as isize > 32
}

fn action(i: usize) {
    match i {
        1 => {
            shell("https://calendar.google.com");
        }
        2 => {
            // приложение Discord, а если не установлено — веб-версия
            if !shell("discord://") {
                shell("https://discord.com/app");
            }
        }
        3 => {
            shell("explorer.exe");
        }
        4 => {
            shell("taskmgr.exe");
        }
        _ => {}
    }
}

fn pos_file() -> Option<std::path::PathBuf> {
    data_file("sidebar_pos.txt")
}

/// Меню по правой кнопке. Возвращает номер пункта или 0.
unsafe fn popup(hwnd: HWND, entries: &[(usize, &str)]) -> usize {
    let menu = CreatePopupMenu();
    for &(id, label) in entries {
        let label = wide(label);
        AppendMenuW(menu, MF_STRING, id, label.as_ptr());
    }
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null());
    DestroyMenu(menu);
    cmd as usize
}

fn load_pos() -> Option<(i32, i32)> {
    let text = std::fs::read_to_string(pos_file()?).ok()?;
    let (x, y) = text.trim().split_once(' ')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

/// Держит раскрытую панель целиком в рабочей области ближайшего монитора.
unsafe fn clamp(x: i32, y: i32, scale: f32) -> (i32, i32) {
    let (w, h) = draw::size(scale, config().spacing);
    let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(mon, &mut mi) == 0 {
        return (x, y);
    }
    let r = mi.rcWork;
    (
        x.min(r.right - w as i32).max(r.left),
        y.min(r.bottom - h as i32).max(r.top),
    )
}

/// Переносит картинку в GDI-битмап: (контекст, битмап, прежний объект).
pub unsafe fn bitmap(pm: &tiny_skia::Pixmap) -> Option<(HDC, HBITMAP, HGDIOBJ)> {
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let mem = CreateCompatibleDC(null_mut());
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let bmp = CreateDIBSection(mem, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() {
        DeleteDC(mem);
        return None;
    }
    let out = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
    for (d, s) in out.chunks_exact_mut(4).zip(pm.data().chunks_exact(4)) {
        d.copy_from_slice(&[s[2], s[1], s[0], s[3]]); // RGBA -> BGRA
    }
    let old = SelectObject(mem, bmp);
    Some((mem, bmp, old))
}

unsafe fn repaint(hwnd: HWND, st: &State) {
    let c = config();
    let pm = draw::render(st.scale, &draw::Frame {
        t: st.t,
        anim: c.anim,
        dark: is_dark(&c),
        spin: c.spin,
        zoom: c.zoom / 100.0,
        step: c.spacing,
        opacity: c.opacity / 100.0,
        hover: st.glow,
        pressed: st.pressed,
    });
    if let Some((mem, bmp, old)) = bitmap(&pm) {
        let size = SIZE { cx: pm.width() as i32, cy: pm.height() as i32 };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(hwnd, null_mut(), null(), &size, mem, &src, 0, &blend, ULW_ALPHA);
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
    }
}

/// Запускает таймер анимации, если он ещё не идёт.
unsafe fn animate(hwnd: HWND, st: &mut State) {
    if st.tick.is_none() {
        st.tick = Some(Instant::now());
        SetTimer(hwnd, TIMER, 10, None);
    }
}

/// Один шаг анимации. true — всё доехало.
fn advance(st: &mut State, dt: f32) -> bool {
    let c = config();
    let target = if st.open { 1.0 } else { 0.0 };
    let step = if c.anim == Anim::Off { 1.0 } else { dt / c.duration() };
    st.t = if st.open { (st.t + step).min(1.0) } else { (st.t - step).max(0.0) };
    let mut done = st.t == target;
    for i in 0..draw::COUNT {
        let want = if st.hover == Some(i) { 1.0 } else { 0.0 };
        let step = if c.anim == Anim::Off { 1.0 } else { dt * 7.0 * c.speed };
        st.glow[i] = if want > st.glow[i] { (st.glow[i] + step).min(want) } else { (st.glow[i] - step).max(want) };
        done &= st.glow[i] == want;
    }
    done
}

/// Кнопка под курсором (координаты клиентской области).
fn button_at(st: &State, lp: LPARAM) -> Option<usize> {
    let x = (lp & 0xffff) as i16 as f32 / st.scale;
    let y = ((lp >> 16) & 0xffff) as i16 as f32 / st.scale;
    draw::hit(x, y, st.open && st.t >= 1.0, config().spacing)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Вызовы WinAPI, которые могут повторно войти в wndproc, делаются вне borrow_mut.
    match msg {
        WM_LBUTTONDOWN => {
            let mut cursor = POINT { x: 0, y: 0 };
            let mut rect: RECT = std::mem::zeroed();
            GetCursorPos(&mut cursor);
            GetWindowRect(hwnd, &mut rect);
            SetCapture(hwnd);
            STATE.with_borrow_mut(|st| {
                st.pressed = button_at(st, lp);
                st.drag_from = Some((cursor, POINT { x: rect.left, y: rect.top }));
                st.dragged = false;
                repaint(hwnd, st);
            });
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
            let mut cursor = POINT { x: 0, y: 0 };
            GetCursorPos(&mut cursor);
            let target = STATE.with_borrow_mut(|st| {
                if let Some((from, win)) = st.drag_from {
                    let (dx, dy) = (cursor.x - from.x, cursor.y - from.y);
                    if st.dragged || dx.abs() > 5 || dy.abs() > 5 {
                        st.dragged = true;
                        st.pressed = None;
                        return Some(clamp(win.x + dx, win.y + dy, st.scale));
                    }
                }
                let hover = button_at(st, lp);
                if hover != st.hover {
                    st.hover = hover;
                    animate(hwnd, st);
                }
                None
            });
            if let Some((x, y)) = target {
                SetWindowPos(hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            0
        }
        WM_LBUTTONUP => {
            let (clicked, dragged) = STATE.with_borrow_mut(|st| {
                let under = button_at(st, lp);
                let clicked = st.pressed.take().filter(|&i| under == Some(i));
                st.drag_from = None;
                if clicked == Some(0) {
                    st.open = !st.open;
                    animate(hwnd, st);
                }
                repaint(hwnd, st);
                (clicked, st.dragged)
            });
            ReleaseCapture();
            if dragged {
                let mut rect: RECT = std::mem::zeroed();
                GetWindowRect(hwnd, &mut rect);
                if let Some(f) = pos_file() {
                    let _ = std::fs::write(f, format!("{} {}", rect.left, rect.top));
                }
            }
            if let Some(i) = clicked {
                action(i);
            }
            0
        }
        WM_MOUSELEAVE => {
            STATE.with_borrow_mut(|st| {
                st.hover = None;
                animate(hwnd, st);
            });
            0
        }
        WM_TIMER => {
            let done = STATE.with_borrow_mut(|st| {
                let now = Instant::now();
                let dt = st.tick.map_or(0.0, |t| (now - t).as_secs_f32()).min(0.05);
                st.tick = Some(now);
                let done = advance(st, dt);
                if done {
                    st.tick = None;
                }
                repaint(hwnd, st);
                done
            });
            if done {
                KillTimer(hwnd, TIMER);
            }
            0
        }
        WM_RBUTTONUP => {
            match STATE.with_borrow(|st| button_at(st, lp)) {
                Some(3) => {
                    if popup(hwnd, &[(1, "Открыть от имени администратора")]) == 1 {
                        run_verb("runas", "explorer.exe", "/separate,");
                    }
                }
                Some(4) => match popup(hwnd, &[(1, "Открыть от имени администратора"), (2, "Настройки")]) {
                    1 => {
                        run_verb("runas", "taskmgr.exe", "");
                    }
                    2 => settings::open(),
                    _ => {}
                },
                _ => {
                    if popup(hwnd, &[(1, "Закрыть")]) == 1 {
                        DestroyWindow(hwnd);
                    }
                }
            }
            0
        }
        WM_SETTINGCHANGE => {
            // в Windows переключили тему
            STATE.with_borrow(|st| repaint(hwnd, st));
            settings::refresh();
            0
        }
        WM_DPICHANGED => {
            STATE.with_borrow_mut(|st| {
                st.scale = (wp & 0xffff) as f32 / 96.0 * BASE_SIZE * config().size / 100.0;
                repaint(hwnd, st);
            });
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub fn run() {
    unsafe {
        // только одна копия программы
        let name = wide("Local\\sidebar_widget_single");
        CreateMutexW(null(), 0, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let instance = GetModuleHandleW(null());
        let class = wide("SidebarWidget");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = instance;
        wc.hCursor = LoadCursorW(null_mut(), IDC_HAND);
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            class.as_ptr(),
            WS_POPUP,
            0, 0, 1, 1,
            null_mut(), null_mut(), instance, null(),
        );
        if hwnd.is_null() {
            return;
        }

        let scale = panel_scale(hwnd);
        let (x, y) = load_pos().unwrap_or_else(|| {
            let h = draw::size(scale, config().spacing).1 as i32;
            (16, (GetSystemMetrics(SM_CYSCREEN) - h) / 2)
        });
        let (x, y) = clamp(x, y, scale);
        SetWindowPos(hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        let scale = panel_scale(hwnd); // мог смениться монитор
        STATE.with_borrow_mut(|st| {
            st.scale = scale;
            repaint(hwnd, st);
        });
        PANEL.set(hwnd as isize);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
