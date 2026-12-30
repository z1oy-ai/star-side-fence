//! Окно мини-группы: горизонтальное меню рядом с кнопкой.
use crate::pacer;
use crate::group_ui::{self as view, Cell, Hit, Picture};
use crate::win::{self, wide, Loaded};
use crate::{folder, settings, ui};
use std::cell::{Cell as Slot, RefCell};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct State {
    index: usize,
    all: Rc<Vec<Loaded>>,
    scale: f32,
    from_right: bool, // меню выехало влево от панели
    open: f32,
    hover: Option<usize>,
    glow: (f32, f32),
    tick: Instant,
    scroll: usize,
    back: Option<tiny_skia::Pixmap>, // снимок под окном для «стекла»
    anchor: RECT,
    away: Option<Instant>, // курсор ушёл
}

thread_local! {
    static WINDOW: Slot<isize> = const { Slot::new(0) };
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static CLOSED: Slot<Option<(u32, usize)>> = const { Slot::new(None) };
    static MENU: Slot<bool> = const { Slot::new(false) }; // открыто контекстное меню
}

fn current() -> HWND {
    WINDOW.get() as HWND
}

pub unsafe fn close() {
    if !current().is_null() {
        DestroyWindow(current());
    }
}

/// Открывает меню группы `index` рядом с кнопкой `anchor`.
pub unsafe fn toggle(index: usize, anchor: RECT) {
    let same = STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.index == index));
    let just = CLOSED.get().is_some_and(|(t, i)| i == index && GetTickCount().wrapping_sub(t) < 300);
    close();
    if same || just {
        CLOSED.set(None);
        return;
    }
    show(index, anchor, false);
}

pub fn is_open() -> bool {
    STATE.with_borrow(|s| s.is_some())
}

/// Открытие наведением: без захвата фокуса, закрывается, когда курсор уходит.
pub unsafe fn hover_open(index: usize, anchor: RECT) {
    if STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.index == index)) {
        return;
    }
    close();
    show(index, anchor, true);
}

unsafe fn show(index: usize, anchor: RECT, by_hover: bool) {
    let all = win::loaded();
    let Some(group) = all.get(index) else { return };
    let cells = (group.children.len() + 1).min(view::VISIBLE); // последняя — «добавить»
    let glassy = group.item.style == 3;

    let instance = GetModuleHandleW(null());
    let class = wide("SidebarGroup");
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = instance;
    wc.hCursor = LoadCursorW(null_mut(), IDC_HAND);
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | if by_hover { WS_EX_NOACTIVATE } else { 0 },
        class.as_ptr(), class.as_ptr(), WS_POPUP,
        anchor.left, anchor.top, 1, 1,
        null_mut(), null_mut(), instance, null(),
    );
    if hwnd.is_null() {
        return;
    }
    WINDOW.set(hwnd as isize);

    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
    let work = mi.rcWork;
    let full = view::width(cells) + view::PAD * 2.0;
    let dpi = GetDpiForWindow(hwnd) as f32 / 96.0;
    let scale = (dpi * win::config().size / 100.0).min((work.right - work.left) as f32 / full);
    let (w, h) = ((full * scale) as i32, ((view::H + view::PAD * 2.0) * scale) as i32);
    let from_right = anchor.right + w > work.right;
    let x = if from_right { anchor.left - w } else { anchor.right }.max(work.left);
    let y = ((anchor.top + anchor.bottom - h) / 2).min(work.bottom - h).max(work.top);

    // окно ещё не показано, поэтому под ним видно только чужое
    let (pw, ph) = (((full) * scale).round() as i32, ((view::H + view::PAD * 2.0) * scale).round() as i32);
    let back = if glassy { win::capture(x, y, pw, ph) } else { None };
    STATE.set(Some(State { index, all: all.clone(), scale, from_right, open: 0.0, hover: None, glow: (0.0, 0.0), tick: Instant::now(), scroll: 0, back, anchor, away: None }));
    SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE);
    repaint(hwnd);
    if by_hover {
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(hwnd, 2, 60, None);
    } else {
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
    pacer::start(hwnd, 1);
}

unsafe fn repaint(hwnd: HWND) {
    STATE.with_borrow(|s| {
        let Some(s) = s else { return };
        let Some(group) = s.all.get(s.index) else { return };
        settings::with_fonts(|fonts| {
            let lead = match &group.image {
                Some(img) => Picture::Image(img),
                None => Picture::Glyph(group.item.glyph().unwrap_or(23)),
            };
            let (skip, take) = window(group, s.scroll);
            let mut cells: Vec<Cell> = group
                .children
                .iter()
                .skip(skip)
                .take(take)
                .map(|c| Cell {
                    picture: match &c.image {
                        Some(img) => Picture::Image(img),
                        None => Picture::Glyph(c.item.glyph().unwrap_or_else(|| ui::default_glyph(&c.item))),
                    },
                    label: c.item.title(),
                })
                .collect();
            let tail = if group.item.path.is_empty() { (2, "Добавить") } else { (7, "Настроить") };
            cells.push(Cell { picture: Picture::Glyph(tail.0), label: tail.1.into() });
            let c = win::config();
            let glass = s.back.as_ref().map(|b| {
                let mut g = win::glass_of(&c);
                g.material = g.material.max(1);
                (g, b)
            });
            let more = (skip > 0, skip + take < group.children.len());
            let pm = view::render(s.scale, win::config().round / 100.0, group.item.style, fonts, &lead, &cells, s.glow, s.open, s.from_right, glass, more, &group.item.look);
            win::present(hwnd, &pm);
        });
    });
}

/// Какие пункты сейчас видны: (пропустить, взять).
fn window(group: &Loaded, scroll: usize) -> (usize, usize) {
    let take = group.children.len().min(view::VISIBLE - 1);
    (scroll.min(group.children.len() - take), take)
}

fn under(s: &State, lp: LPARAM) -> Hit {
    let n = s.all.get(s.index).map_or(0, |g| window(g, s.scroll).1 + 1);
    let x = (lp & 0xffff) as i16 as f32 / s.scale;
    let y = ((lp >> 16) & 0xffff) as i16 as f32 / s.scale;
    view::hit(n, x, y)
}

/// Прямоугольник ячейки на экране — рядом с ним откроется окошко папки.
unsafe fn cell_rect(hwnd: HWND, i: usize) -> RECT {
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut r);
    let scale = STATE.with_borrow(|s| s.as_ref().map_or(1.0, |s| s.scale));
    let left = r.left + (view::cell_x(i as f32) * scale) as i32;
    RECT {
        left,
        right: left + (view::CELL * scale) as i32,
        top: r.top + (view::PAD * scale) as i32,
        bottom: r.top + ((view::PAD + view::H) * scale) as i32,
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            if msg == WM_MOUSEMOVE {
                let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut track);
            }
            STATE.with_borrow_mut(|s| {
                if let Some(s) = s {
                    let hover = match under(s, lp) {
                        Hit::Cell(i) if msg == WM_MOUSEMOVE => Some(i),
                        _ => None,
                    };
                    if hover != s.hover {
                        if let (Some(i), true) = (hover, s.glow.1 < 0.05) {
                            s.glow.0 = i as f32; // появляется сразу на месте
                        }
                        s.hover = hover;
                        s.tick = Instant::now();
                        pacer::start(hwnd, 1);
                    }
                }
            });
            0
        }
        WM_TIMER if wp == 2 => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(hwnd, &mut r);
            let inside = |r: &RECT| p.x >= r.left - 6 && p.x < r.right + 6 && p.y >= r.top - 6 && p.y < r.bottom + 6;
            let gone = STATE.with_borrow_mut(|s| {
                let Some(s) = s else { return false };
                if MENU.get() || inside(&r) || inside(&s.anchor) {
                    s.away = None;
                    return false;
                }
                s.away.get_or_insert_with(Instant::now).elapsed().as_millis() > 320
            });
            if gone {
                close();
            }
            0
        }
        WM_TIMER => {
            let done = STATE.with_borrow_mut(|s| {
                let Some(s) = s else { return true };
                let now = Instant::now();
                let dt = (now - s.tick).as_secs_f32().min(0.05);
                s.tick = now;
                let c = win::config();
                let off = c.anim == crate::config::Anim::Off;
                s.open = if off { 1.0 } else { (s.open + dt * c.speed / 0.32).min(1.0) };
                let k = if off { 1.0 } else { (dt * 16.0 * c.speed).min(1.0) };
                let want = if s.hover.is_some() { 1.0 } else { 0.0 };
                if let Some(i) = s.hover {
                    s.glow.0 += (i as f32 - s.glow.0) * k;
                }
                s.glow.1 += (want - s.glow.1) * k;
                let done = s.open >= 1.0
                    && (s.glow.1 - want).abs() < 0.01
                    && s.hover.is_none_or(|i| (s.glow.0 - i as f32).abs() < 0.01);
                if done {
                    s.glow.1 = want;
                }
                done
            });
            repaint(hwnd);
            if done {
                pacer::stop(hwnd, 1);
            } else {
                pacer::done(hwnd, 1);
            }
            0
        }
        WM_LBUTTONUP => {
            let found = STATE.with_borrow(|s| {
                let s = s.as_ref()?;
                let (skip, take) = window(s.all.get(s.index)?, s.scroll);
                Some((under(s, lp), s.index, (skip, take), s.all.clone()))
            });
            match found {
                Some((Hit::Lead, ..)) => close(),
                Some((Hit::Cell(i), group, n, all)) => {
                    if i == n.1 {
                        close();
                        settings::open_group(group);
                    } else {
                        let rect = cell_rect(hwnd, i);
                        close();
                        win::launch(&all[group].children[n.0 + i].item, rect);
                    }
                }
                _ => {}
            }
            0
        }
        WM_MOUSEWHEEL => {
            let up = (((wp >> 16) & 0xffff) as i16) > 0;
            STATE.with_borrow_mut(|s| {
                if let Some(s) = s {
                    if let Some(g) = s.all.get(s.index) {
                        let (now, take) = window(g, s.scroll);
                        let max = g.children.len() - take;
                        s.scroll = if up { now.saturating_sub(1) } else { (now + 1).min(max) };
                    }
                }
            });
            repaint(hwnd);
            0
        }
        WM_RBUTTONUP => {
            let found = STATE.with_borrow(|s| {
                let s = s.as_ref()?;
                let g = s.all.get(s.index)?;
                let (skip, take) = window(g, s.scroll);
                let entry = match under(s, lp) {
                    Hit::Cell(i) if i < take && !g.item.path.is_empty() => Some(g.children[skip + i].item.path.clone()),
                    _ => None,
                };
                Some((s.index, g.item.path.clone(), entry))
            });
            if let Some((index, source, entry)) = found {
                match entry {
                    // сервер или игра: id — хвост адреса
                    Some(url) => {
                        let id = url.rsplit('/').next().unwrap_or("").to_string();
                        MENU.set(true);
                        let choice = win::popup(hwnd, &[(1, "В начало списка"), (2, "Скрыть"), (3, "Настроить группу")]);
                        MENU.set(false);
                        match choice {
                            1 => {
                                close();
                                win::move_first(&source, &id);
                            }
                            2 => {
                                close();
                                win::hide_entry(&source, &id);
                            }
                            3 => {
                                close();
                                settings::open_group(index);
                            }
                            _ => {}
                        }
                    }
                    None => {
                        MENU.set(true);
                        let choice = win::popup(hwnd, &[(1, "Настроить группу")]);
                        MENU.set(false);
                        if choice == 1 {
                            close();
                            settings::open_group(index);
                        }
                    }
                }
            }
            0
        }
        WM_KEYDOWN if wp as u16 == VK_ESCAPE => {
            close();
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xffff) as u32 == WA_INACTIVE {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            0
        }
        WM_DESTROY => {
            if let Some(s) = STATE.take() {
                CLOSED.set(Some((GetTickCount(), s.index)));
            }
            WINDOW.set(0);
            folder::refresh_theme();
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
