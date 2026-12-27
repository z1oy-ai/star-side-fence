//! Окно настроек: без системной рамки, всё рисуется в `ui`.
use crate::config::Slider;
use crate::actions::ACTIONS;
use crate::discord;
use crate::items::{self, Item, Kind, BUILTINS};
use crate::ui::{self, Addr, Hit, View};
use crate::win::{self, wide};
use crate::shell;
use std::cell::{Cell, OnceCell, RefCell};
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
    static VIEW: Cell<View> = const { Cell::new(View::Main) };
    static SCROLL: Cell<usize> = const { Cell::new(0) };
    static HOVER: Cell<Option<Hit>> = const { Cell::new(None) };
    static DRAG: Cell<Option<Slider>> = const { Cell::new(None) };
    static PRESSED: Cell<Option<(Hit, f32)>> = const { Cell::new(None) };
    static MOVING: Cell<Option<(usize, usize)>> = const { Cell::new(None) };
    static EDITING: RefCell<Option<(Addr, String)>> = const { RefCell::new(None) };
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

/// Шрифты общие для настроек, окошка папки и мини-групп.
pub fn with_fonts(f: impl FnOnce(&ui::Fonts)) {
    FONTS.with(|c| {
        if let Some(fonts) = c.get_or_init(load_fonts) {
            f(fonts)
        }
    });
}

/// Собирает состояние экрана и отдаёт его в `f`.
fn with_state<R>(f: impl FnOnce(&ui::State) -> R) -> R {
    let items = win::items();
    let editing = EDITING.with_borrow(|e| e.clone());
    let status = discord::status();
    f(&ui::State {
        tab: TAB.get(),
        view: VIEW.get(),
        scroll: SCROLL.get(),
        items: &items,
        editing: editing.as_ref().map(|(a, t)| (*a, t.as_str())),
        drag: MOVING.get(),
        status: &status,
    })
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

fn go(view: View) {
    VIEW.set(view);
    SCROLL.set(0);
    HOVER.set(None);
    unsafe { refresh() };
}

unsafe fn work_area(hwnd: HWND) -> (RECT, RECT) {
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
    (mi.rcWork, mi.rcMonitor)
}

/// Сразу открывает редактор мини-группы.
pub unsafe fn open_group(index: usize) {
    open();
    TAB.set(1);
    go(View::Group(index));
}

/// Открывает выбор значка для кнопки.
pub unsafe fn open_picker(addr: Addr) {
    open();
    TAB.set(1);
    go(View::Picker(addr));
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
    VIEW.set(View::Main);
    SCROLL.set(0);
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
    let images = win::images(VIEW.get());
    with_state(|st| {
        with_fonts(|fonts| {
            let pm = ui::render(w, h, s, win::is_dark(&cfg), &cfg, st, &images, HOVER.get(), fonts);
            if let Some((mem, bmp, old)) = win::bitmap(&pm) {
                BitBlt(dc, 0, 0, pm.width() as i32, pm.height() as i32, mem, 0, 0, SRCCOPY);
                SelectObject(mem, old);
                DeleteObject(bmp);
                DeleteDC(mem);
            }
        });
    });
    EndPaint(hwnd, &ps);
}

/// Курсор в логических координатах и что под ним.
unsafe fn under(hwnd: HWND, lp: LPARAM) -> (f32, f32, f32, Option<Hit>) {
    let (s, w, _) = metrics(hwnd);
    let px = (lp & 0xffff) as i16 as f32 / s;
    let py = ((lp >> 16) & 0xffff) as i16 as f32 / s;
    (px, py, w, with_state(|st| ui::hit(w, st, px, py)))
}

unsafe fn slide(hwnd: HWND, slider: Slider, w: f32, px: f32) {
    let mut cfg = win::config();
    cfg.set(slider, ui::value_at(w, slider, px));
    if cfg != win::config() {
        win::set_config(cfg, false);
        InvalidateRect(hwnd, null(), 0);
    }
}

fn item_at(list: &mut [Item], (group, i): Addr) -> Option<&mut Item> {
    match group {
        Some(g) => list.get_mut(g)?.children.get_mut(i),
        None => list.get_mut(i),
    }
}

/// Меняет список, в котором сейчас находимся (панель или группа).
fn change_list(f: impl FnOnce(&mut Vec<Item>)) {
    let mut all = win::items();
    match VIEW.get() {
        View::Group(g) => {
            if let Some(group) = all.get_mut(g) {
                f(&mut group.children);
            }
        }
        _ => f(&mut all),
    }
    win::set_items(all);
}

fn change_item(addr: Addr, f: impl FnOnce(&mut Item)) {
    let mut all = win::items();
    if let Some(item) = item_at(&mut all, addr) {
        f(item);
        win::set_items(all);
    }
}

fn commit_name() {
    if let Some((addr, text)) = EDITING.take() {
        change_item(addr, |i| i.name = text.trim().to_string());
        unsafe { refresh() };
    }
}

fn add(item: Item) {
    let limit = if matches!(VIEW.get(), View::Group(_)) { items::MAX_GROUP } else { items::MAX_ITEMS };
    let mut at = None;
    change_list(|l| {
        if l.len() < limit {
            l.push(item);
            at = Some(l.len() - 1);
        }
    });
    // показываем добавленное
    if at.is_some() {
        with_state(|st| SCROLL.set(ui::max_scroll(st)));
    }
}

unsafe fn click(hwnd: HWND, hit: Hit) {
    match hit {
        Hit::Close => {
            DestroyWindow(hwnd);
        }
        Hit::Minimize => {
            ShowWindow(hwnd, SW_MINIMIZE);
        }
        Hit::Maximize => {
            ShowWindow(hwnd, if IsZoomed(hwnd) != 0 { SW_RESTORE } else { SW_MAXIMIZE });
        }
        Hit::Tab(t) => {
            TAB.set(t);
            go(View::Main);
        }
        Hit::Back => {
            let to = match VIEW.get() {
                View::Picker((Some(g), _)) => View::Group(g),
                View::Picker((None, i)) if win::items().get(i).is_some_and(|x| x.kind == Kind::Group) => View::Group(i),
                _ => View::Main,
            };
            go(to);
        }
        Hit::NewGroup => {
            let index = win::items().len();
            if let Some(group) = win::choose_group(hwnd) {
                add(group);
                if win::items().len() > index {
                    go(View::Group(index));
                }
            }
        }
        Hit::Portal => {
            win::run_verb("open", "https://discord.com/developers/applications", "");
        }
        Hit::CopyRedirect => shell::copy_text(hwnd, discord::REDIRECT),
        Hit::PasteId => {
            discord::set_client_id(&shell::clipboard_text(hwnd).unwrap_or_default());
        }
        Hit::Connect => discord::connect(),
        Hit::Unhide => {
            if let View::Group(g) = VIEW.get() {
                if let Some(source) = win::items().get(g).map(|i| i.path.clone()) {
                    win::unhide(&source);
                    go(View::Group(g));
                }
            }
        }
        Hit::AddFile => {
            if let Some(path) = shell::pick_file(hwnd, false) {
                add(Item::new(Kind::File, path));
            }
        }
        Hit::AddFolder => {
            if let Some(path) = shell::pick_folder(hwnd) {
                add(Item::new(Kind::Folder, path));
            }
        }
        Hit::AddLink => match shell::clipboard_link(hwnd) {
            Some(url) => add(Item::new(Kind::Link, url)),
            None => {
                let text = wide("Сначала скопируйте адрес сайта (например, youtube.com), а потом нажмите «+ Ссылка».");
                let title = wide("Ссылка");
                MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION);
            }
        },
        Hit::AddBuiltin => {
            let mut list: Vec<(usize, &str)> = BUILTINS.to_vec();
            list.extend(ACTIONS.iter().enumerate().map(|(i, a)| (100 + i, a.1)));
            let n = win::popup(hwnd, &list);
            if n >= 100 {
                add(Item::new(Kind::Action, ACTIONS[n - 100].0));
            } else if n != 0 {
                add(Item::new(Kind::Builtin, n.to_string()));
            }
        }
        Hit::Icon(addr) => go(View::Picker(addr)),
        Hit::Rename(addr) => {
            let name = item_at(&mut win::items(), addr).map(|i| i.title());
            EDITING.set(name.map(|n| (addr, n)));
        }
        Hit::Edit(i) => go(View::Group(i)),
        Hit::Remove(i) => {
            change_list(|l| {
                if i < l.len() {
                    l.remove(i);
                }
            });
            with_state(|st| SCROLL.set(SCROLL.get().min(ui::max_scroll(st))));
        }
        Hit::Style(n) => {
            if let View::Group(g) = VIEW.get() {
                change_item((None, g), |i| i.style = n);
            }
        }
        Hit::Glyph(_) | Hit::IconFile | Hit::IconDefault => {
            let View::Picker(addr) = VIEW.get() else { return };
            let icon = match hit {
                Hit::Glyph(n) => format!("glyph:{n}"),
                Hit::IconFile => match shell::pick_file(hwnd, true) {
                    Some(path) => path,
                    None => return,
                },
                _ => String::new(),
            };
            change_item(addr, |i| i.icon = icon);
            click(hwnd, Hit::Back);
        }
        Hit::Reset => {
            // сбрасываем внешний вид, способ открытия папок не трогаем
            let cfg = crate::config::Config { in_app: win::config().in_app, ..Default::default() };
            win::set_config(cfg, true);
        }
        Hit::Theme(_) | Hit::Anim(_) | Hit::Spin | Hit::Mode(_) | Hit::Dock(_) | Hit::Material(_) => {
            let mut cfg = win::config();
            ui::apply(&mut cfg, hit);
            win::set_config(cfg, true);
        }
        Hit::Slider(_) | Hit::Row(_) => {}
    }
    refresh();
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
            if y < ui::TITLE_H && with_state(|st| ui::hit(w, st, x, y)).is_none() {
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
            let (px, py, w, hit) = under(hwnd, lp);
            if let Some(slider) = DRAG.get() {
                slide(hwnd, slider, w, px);
                return 0;
            }
            // нажали на строку и потянули — переставляем
            let group = match VIEW.get() {
                View::Group(g) => Some(g),
                _ => None,
            };
            let grabbed = match PRESSED.get() {
                Some((Hit::Row(i), y)) => Some((i, y)),
                Some((Hit::Rename((g, i)), y)) if g == group => Some((i, y)),
                _ => None,
            };
            if let Some((i, from_y)) = grabbed {
                if MOVING.get().is_some() || (py - from_y).abs() > 6.0 {
                    let to = with_state(|st| ui::drop_row(st, py));
                    MOVING.set(Some((i, to)));
                    SetCapture(hwnd);
                    refresh();
                    return 0;
                }
            }
            if hit != HOVER.get() {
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
        WM_MOUSEWHEEL => {
            let up = (((wp >> 16) & 0xffff) as i16) > 0;
            let max = with_state(|st| ui::max_scroll(st));
            SCROLL.set(if up { SCROLL.get().saturating_sub(1) } else { (SCROLL.get() + 1).min(max) });
            HOVER.set(None);
            refresh();
            0
        }
        WM_LBUTTONDOWN => {
            let (px, py, w, hit) = under(hwnd, lp);
            commit_name();
            PRESSED.set(hit.map(|h| (h, py)));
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
            let pressed = PRESSED.take();
            if let Some((from, to)) = MOVING.take() {
                ReleaseCapture();
                change_list(|l| items::shift(l, from, to));
                refresh();
                return 0;
            }
            let (_, _, _, hit) = under(hwnd, lp);
            if let Some(hit) = hit.filter(|h| pressed.is_some_and(|p| p.0 == *h)) {
                click(hwnd, hit);
            }
            0
        }
        WM_CAPTURECHANGED => {
            if DRAG.take().is_some() {
                win::set_config(win::config(), true);
            }
            if MOVING.take().is_some() {
                PRESSED.set(None);
                refresh();
            }
            0
        }
        // набор имени кнопки или группы
        WM_CHAR => {
            let ch = wp as u32;
            if ch == 13 {
                commit_name();
                return 0;
            }
            let paste = (ch == 22).then(|| shell::clipboard_text(hwnd)).flatten();
            EDITING.with_borrow_mut(|e| {
                let Some((_, text)) = e else { return };
                if ch == 8 {
                    text.pop();
                } else if let Some(p) = paste {
                    text.extend(p.chars().filter(|c| !c.is_control()));
                } else if let Some(c) = char::from_u32(ch).filter(|c| !c.is_control()) {
                    text.push(c);
                }
                *text = text.chars().take(40).collect();
            });
            refresh();
            0
        }
        WM_KEYDOWN if wp as u16 == VK_ESCAPE => {
            if EDITING.take().is_some() {
                refresh();
            } else {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            commit_name();
            WINDOW.set(0);
            HOVER.set(None);
            DRAG.set(None);
            MOVING.set(None);
            PRESSED.set(None);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
