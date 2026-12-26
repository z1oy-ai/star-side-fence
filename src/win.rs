use crate::config::{Anim, Config, Theme};
use crate::items::{self, Item, Kind};
use crate::{draw, folder, settings, shell};
use std::rc::Rc;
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
use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, ShellExecuteW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TIMER: usize = 1;
const BASE_SIZE: f32 = 0.75; // «100%» на ползунке

#[derive(Default)]
struct State {
    scale: f32,
    t: f32,
    open: bool,
    hover: Option<usize>,
    glow: [f32; draw::MAX],
    pressed: Option<usize>,
    drag_from: Option<(POINT, POINT)>, // курсор и окно в момент нажатия
    dragged: bool,
    tick: Option<Instant>, // идёт анимация
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static CONFIG: Cell<Option<Config>> = const { Cell::new(None) };
    static PANEL: Cell<isize> = const { Cell::new(0) };
    static ITEMS: RefCell<Option<Rc<Vec<Loaded>>>> = const { RefCell::new(None) };
}

fn data_file(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| std::path::Path::new(&d).join(name))
}

/// Своя кнопка вместе с уже загруженной картинкой.
struct Loaded {
    item: Item,
    image: Option<tiny_skia::Pixmap>,
}

fn load(item: Item) -> Loaded {
    let custom = (!item.icon.is_empty()).then(|| shell::load_image(&item.icon)).flatten();
    let image = custom.or_else(|| match item.kind {
        Kind::Folder => None, // белый значок папки в стиле панели
        Kind::File => shell::load_image(&item.path).or_else(|| shell::system_icon(&item.path, false, 64)),
    });
    Loaded { item, image }
}

fn loaded() -> Rc<Vec<Loaded>> {
    if let Some(v) = ITEMS.with_borrow(|v| v.clone()) {
        return v;
    }
    let text = data_file("sidebar_items.txt").and_then(|f| std::fs::read_to_string(f).ok());
    let v = Rc::new(items::from_text(&text.unwrap_or_default()).into_iter().map(load).collect::<Vec<_>>());
    ITEMS.set(Some(v.clone()));
    v
}

fn count() -> usize {
    draw::BUILTIN + loaded().len()
}

pub fn items() -> Vec<Item> {
    loaded().iter().map(|l| l.item.clone()).collect()
}

pub fn set_items(list: Vec<Item>) {
    if let Some(f) = data_file("sidebar_items.txt") {
        let _ = std::fs::write(f, items::to_text(&list));
    }
    ITEMS.set(Some(Rc::new(list.into_iter().map(load).collect())));
    set_config(config(), false); // пересчитать размер и перерисовать
    unsafe { settings::refresh() };
}

pub fn add_item(item: Item) {
    let mut list = items();
    if list.len() < items::MAX_CUSTOM {
        list.push(item);
        set_items(list);
    }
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

/// Масштаб панели: DPI × базовый размер × ползунок, но не выше экрана.
unsafe fn panel_scale(hwnd: HWND) -> f32 {
    let want = GetDpiForWindow(hwnd) as f32 / 96.0 * BASE_SIZE * config().size / 100.0;
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return want;
    }
    let need = draw::size(1.0, count(), config().spacing).1 as f32;
    want.min((mi.rcWork.bottom - mi.rcWork.top) as f32 / need)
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

pub fn run_verb(verb: &str, target: &str, args: &str) -> bool {
    let (verb, file, a) = (wide(verb), wide(target), wide(args));
    let ap = if args.is_empty() { null() } else { a.as_ptr() };
    // программы запускаем из их собственной папки: многим играм это важно
    let path = std::path::Path::new(target);
    let dir = path.is_absolute().then(|| path.parent()).flatten().map(|d| wide(&d.to_string_lossy()));
    let dp = dir.as_ref().map_or(null(), |d| d.as_ptr());
    let r = unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), ap, dp, SW_SHOWNORMAL) };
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
pub unsafe fn popup(hwnd: HWND, entries: &[(usize, &str)]) -> usize {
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
    let (w, h) = draw::size(scale, count(), config().spacing);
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
    let custom = loaded();
    let mut faces: Vec<draw::Face> = (0..draw::BUILTIN).map(draw::Face::Glyph).collect();
    faces.extend(custom.iter().map(|l| match &l.image {
        Some(img) => draw::Face::Image(img),
        None => draw::Face::Glyph(if l.item.kind == Kind::Folder { 3 } else { 5 }),
    }));
    let pm = draw::render(st.scale, &draw::Frame {
        faces: &faces,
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
    for i in 0..draw::MAX {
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
    draw::hit(x, y, st.open && st.t >= 1.0, count(), config().spacing)
}

/// Прямоугольник кнопки `i` на экране (по ширине — всей панели).
unsafe fn anchor(hwnd: HWND, i: usize) -> RECT {
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut r);
    let s = STATE.with_borrow(|st| st.scale);
    let (_, cy) = draw::center(i, config().spacing);
    RECT {
        left: r.left + (draw::PAD * s) as i32,
        right: r.left + ((draw::PAD + draw::W) * s) as i32,
        top: r.top + ((cy - draw::BTN_R) * s) as i32,
        bottom: r.top + ((cy + draw::BTN_R) * s) as i32,
    }
}

unsafe fn open_custom(hwnd: HWND, i: usize) {
    let list = items();
    let Some(item) = list.get(i - draw::BUILTIN) else { return };
    if item.kind == Kind::Folder && config().in_app && std::path::Path::new(&item.path).is_dir() {
        folder::toggle((&item.path).into(), anchor(hwnd, i));
    } else {
        folder::close();
        shell(&item.path);
    }
}

unsafe fn pick_and_add(owner: HWND, kind: Kind) {
    let path = match kind {
        Kind::Folder => shell::pick_folder(owner),
        Kind::File => shell::pick_file(owner, false),
    };
    if let Some(path) = path {
        add_item(Item { kind, path, icon: String::new() });
    }
}

unsafe fn custom_menu(hwnd: HWND, n: usize) {
    let mut list = items();
    let Some(item) = list.get(n).cloned() else { return };
    let mut entries = vec![(1, "Сменить значок"), (2, "Значок по умолчанию"), (3, "Показать в проводнике"), (4, "Убрать с панели")];
    if item.kind == Kind::File {
        entries.insert(0, (5, "Открыть от имени администратора"));
    }
    match popup(hwnd, &entries) {
        1 => {
            if let Some(icon) = shell::pick_file(hwnd, true) {
                list[n].icon = icon;
                set_items(list);
            }
        }
        2 => {
            list[n].icon.clear();
            set_items(list);
        }
        3 => shell::reveal(std::path::Path::new(&item.path)),
        4 => {
            list.remove(n);
            set_items(list);
        }
        5 => {
            run_verb("runas", &item.path, "");
        }
        _ => {}
    }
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
                    st.hover = None;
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
            match clicked {
                Some(0) => folder::close(),
                // встроенный «Проводник» тоже слушается настройки
                Some(3) if config().in_app => {
                    if let Some(home) = std::env::var_os("USERPROFILE") {
                        folder::toggle(home.into(), anchor(hwnd, 3));
                    }
                }
                Some(i) if i >= draw::BUILTIN => open_custom(hwnd, i),
                Some(i) => action(i),
                None => {}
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
        WM_DROPFILES => {
            // перетащили файлы или папки на панель
            let drop = wp as HDROP;
            let paths = shell::drop_paths(drop);
            DragFinish(drop);
            for p in paths {
                let kind = if p.is_dir() { Kind::Folder } else { Kind::File };
                add_item(Item { kind, path: p.to_string_lossy().into_owned(), icon: String::new() });
            }
            0
        }
        WM_RBUTTONUP => {
            match STATE.with_borrow(|st| button_at(st, lp)) {
                Some(i) if i >= draw::BUILTIN => custom_menu(hwnd, i - draw::BUILTIN),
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
                    let mut list = vec![(1, "Закрыть")];
                    if loaded().len() < items::MAX_CUSTOM {
                        list.splice(0..0, [(2, "Добавить папку"), (3, "Добавить программу или файл")]);
                    }
                    match popup(hwnd, &list) {
                        1 => {
                            DestroyWindow(hwnd);
                        }
                        2 => pick_and_add(hwnd, Kind::Folder),
                        3 => pick_and_add(hwnd, Kind::File),
                        _ => {}
                    }
                }
            }
            0
        }
        WM_SETTINGCHANGE => {
            // в Windows переключили тему
            STATE.with_borrow(|st| repaint(hwnd, st));
            settings::refresh();
            folder::refresh_theme();
            0
        }
        WM_DPICHANGED => {
            STATE.with_borrow_mut(|st| {
                st.scale = panel_scale(hwnd);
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

        CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32); // для диалогов и значков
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

        loaded(); // значки грузим заранее, а не во время отрисовки
        let scale = panel_scale(hwnd);
        let (x, y) = load_pos().unwrap_or_else(|| {
            let h = draw::size(scale, count(), config().spacing).1 as i32;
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
        DragAcceptFiles(hwnd, 1);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if folder::edit_key(&msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
