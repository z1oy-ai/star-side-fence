use crate::config::{Anim, Config, Theme};
use crate::items::{self, Item, Kind};
use crate::ui::View;
use crate::glass::Glass;
use crate::{actions, hide, notify, pacer, sources, tray, update};
use windows_sys::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use crate::{draw, folder, group, settings, shell, tip};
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
const TIMER_FX: usize = 2; // прилипание, капля и «живое» стекло
const TIMER_HOVER: usize = 3; // задержка перед открытием наведением
const TIMER_UPDATE: usize = 4;
const TIMER_FEED: usize = 6; // уведомления и новости
const WM_UPDATE: u32 = WM_APP + 2;
const TIMER_HIDE: usize = 5;
const WM_ACCOUNT: u32 = WM_APP + 4;
const WM_ADD_GEAR: u32 = WM_APP + 5;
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
    fx: Option<Instant>,   // прошлый такт эффектов
    pull: (f32, f32),      // сдвиг окна к курсору, пиксели
    drop: draw::Drop,
    speed: f32,            // скорость капли
    seen: u64,             // отпечаток снимка под окном
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static CONFIG: Cell<Option<Config>> = const { Cell::new(None) };
    static PANEL: Cell<isize> = const { Cell::new(0) };
    static START: Cell<Option<Instant>> = const { Cell::new(None) };
    static RESIZING: Cell<bool> = const { Cell::new(false) };
    static MENU: Cell<bool> = const { Cell::new(false) };
    static MANUAL: Cell<bool> = const { Cell::new(false) }; // спрятана из трея
    static SHOW_UNTIL: Cell<Option<Instant>> = const { Cell::new(None) }; // показана из трея
    static STAR: std::cell::RefCell<Option<(String, Option<Rc<tiny_skia::Pixmap>>)>> = const { std::cell::RefCell::new(None) };
    static BACK: Cell<Option<tiny_skia::Pixmap>> = const { Cell::new(None) };
    static BASE: Cell<(i32, i32)> = const { Cell::new((0, 0)) }; // место без прилипания
    static GLASS_OK: Cell<bool> = const { Cell::new(true) };
    static DOCK_LEFT: Cell<bool> = const { Cell::new(true) };
    static ITEMS: RefCell<Option<Rc<Vec<Loaded>>>> = const { RefCell::new(None) };
}

pub fn data_file(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("APPDATA").map(|d| std::path::Path::new(&d).join(name))
}

/// Кнопка вместе с уже загруженной картинкой.
pub struct Loaded {
    pub item: Item,
    pub image: Option<tiny_skia::Pixmap>,
    pub children: Vec<Loaded>,
}

fn load(item: Item) -> Loaded {
    let own = !item.icon.is_empty() && item.glyph().is_none();
    let custom = own.then(|| shell::load_image(&item.icon)).flatten();
    let image = custom.or_else(|| match item.kind {
        Kind::File if item.glyph().is_none() => {
            shell::load_image(&item.path).or_else(|| shell::system_icon(&item.path, false, 64))
        }
        Kind::Action if item.path == "account" && item.glyph().is_none() => {
            data_file(crate::auth::AVATAR).and_then(|f| shell::load_image(&f.to_string_lossy()))
        }
        _ => None,
    });
    let list = if item.kind == Kind::Group && !item.path.is_empty() {
        source_items(&item.path)
    } else {
        item.children.clone()
    };
    let children = list.into_iter().map(load).collect();
    Loaded { item, image, children }
}

fn read(name: &str) -> String {
    data_file(name).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default()
}

fn hidden(source: &str) -> Vec<String> {
    read(&format!("sidebar_{source}_hidden.txt")).lines().map(str::to_string).collect()
}

fn write(name: &str, text: &str) {
    if let Some(f) = data_file(name) {
        let _ = std::fs::write(f, text);
    }
}

/// Установленные игры из всех библиотек Steam.
fn steam_games() -> Vec<sources::Entry> {
    let key = wide("Software\\Valve\\Steam");
    let value = wide("SteamPath");
    let mut buf = [0u16; 260];
    let mut size = size_of_val(&buf) as u32;
    let ok = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, null_mut(), buf.as_mut_ptr() as *mut _, &mut size)
    };
    if ok != 0 {
        return Vec::new();
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(0);
    let root = std::path::PathBuf::from(String::from_utf16_lossy(&buf[..end]));
    let libs = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut dirs: Vec<std::path::PathBuf> = sources::vdf(&libs, "path").into_iter().map(Into::into).collect();
    if dirs.is_empty() {
        dirs.push(root);
    }
    let mut games = Vec::new();
    for dir in dirs {
        for file in std::fs::read_dir(dir.join("steamapps")).into_iter().flatten().flatten() {
            if !file.file_name().to_string_lossy().starts_with("appmanifest_") {
                continue;
            }
            let text = std::fs::read_to_string(file.path()).unwrap_or_default();
            let first = |k| sources::vdf(&text, k).into_iter().next();
            if let (Some(id), Some(name)) = (first("appid"), first("name")) {
                // служебный пакет, а не игра
                if id != "228980" && id.bytes().all(|b| b.is_ascii_digit()) {
                    games.push(sources::Entry { id, name });
                }
            }
        }
    }
    games.sort_by_key(|g| g.name.to_lowercase());
    games.dedup_by(|a, b| a.id == b.id);
    games
}

/// Игры Steam в порядке пользователя.
fn entries() -> Vec<sources::Entry> {
    let mut list = steam_games();
    let order: Vec<String> = read("sidebar_steam_first.txt").lines().map(str::to_string).collect();
    list.sort_by_key(|e| order.iter().position(|id| *id == e.id).unwrap_or(usize::MAX));
    list
}

fn source_items(source: &str) -> Vec<Item> {
    if source == "steam" { sources::items(&entries(), &hidden(source)) } else { Vec::new() }
}

fn known(source: &str) -> bool {
    source == "steam"
}

pub fn move_first(source: &str, id: &str) {
    if !known(source) {
        return;
    }
    let name = format!("sidebar_{source}_first.txt");
    let mut order: Vec<String> = read(&name).lines().filter(|l| *l != id).map(str::to_string).collect();
    order.insert(0, id.to_string());
    write(&name, &order.join("\n"));
    reload();
}

pub fn hide_entry(source: &str, id: &str) {
    if !known(source) {
        return;
    }
    let mut list = hidden(source);
    list.push(id.to_string());
    write(&format!("sidebar_{source}_hidden.txt"), &list.join("\n"));
    reload();
}

pub fn unhide(source: &str) {
    if known(source) {
        write(&format!("sidebar_{source}_hidden.txt"), "");
        reload();
    }
}

/// Перечитать кнопки и списки с диска.
pub fn reload() {
    let list = items();
    set_items(list);
}

static NOTIFY: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// Из потока входа: есть результат.
pub fn notify_account() {
    let hwnd = NOTIFY.load(std::sync::atomic::Ordering::SeqCst) as HWND;
    if !hwnd.is_null() {
        unsafe { PostMessageW(hwnd, WM_ACCOUNT, 0, 0) };
    }
}

/// Меню кнопки «Профиль».
unsafe fn account_menu() {
    let hwnd = PANEL.get() as HWND;
    match crate::auth::account() {
        None => match popup(hwnd, &[(1, "Войти через Google"), (2, "Войти через Steam")]) {
            1 => crate::auth::login(crate::auth::Provider::Google),
            2 => crate::auth::login(crate::auth::Provider::Steam),
            _ => {}
        },
        Some(a) => {
            let who = format!("{} ({})", a.name, a.provider).replace('&', "&&");
            if popup(hwnd, &[(1, &who), (2, "Выйти")]) == 2 {
                crate::auth::logout();
                reload();
            }
        }
    }
}

/// Из потока обновления: есть новости.
pub fn notify_update() {
    let hwnd = NOTIFY.load(std::sync::atomic::Ordering::SeqCst) as HWND;
    if !hwnd.is_null() {
        unsafe { PostMessageW(hwnd, WM_UPDATE, 0, 0) };
    }
}

pub fn loaded() -> Rc<Vec<Loaded>> {
    if let Some(v) = ITEMS.with_borrow(|v| v.clone()) {
        return v;
    }
    let text = data_file("sidebar_items.txt").and_then(|f| std::fs::read_to_string(f).ok());
    let list = text.map_or_else(items::defaults, |t| items::from_text(&t));
    let v = Rc::new(list.into_iter().map(load).collect::<Vec<_>>());
    ITEMS.set(Some(v.clone()));
    v
}

fn count() -> usize {
    1 + loaded().len()
}

pub fn items() -> Vec<Item> {
    loaded().iter().map(|l| l.item.clone()).collect()
}

/// Картинки для строк списка в настройках; в редакторе группы последней идёт её значок.
pub fn images(view: View) -> Vec<Option<tiny_skia::Pixmap>> {
    let all = loaded();
    match view {
        View::Group(g) => all.get(g).map_or_else(Vec::new, |l| {
            l.children.iter().map(|c| c.image.clone()).chain([l.image.clone()]).collect()
        }),
        _ => all.iter().map(|l| l.image.clone()).collect(),
    }
}

pub fn set_items(list: Vec<Item>) {
    if let Some(f) = data_file("sidebar_items.txt") {
        let _ = std::fs::write(f, items::to_text(&list));
    }
    unsafe {
        group::close();
        folder::close();
    }
    ITEMS.set(Some(Rc::new(list.into_iter().map(load).collect())));
    set_config(config(), false); // пересчитать размер и перерисовать
    unsafe { settings::refresh() };
}

pub fn add_item(item: Item) {
    let mut list = items();
    if list.len() < items::MAX_ITEMS {
        list.push(item);
        set_items(list);
    }
}

/// Значок вместо звезды: пусто, «glyph:N» или путь к файлу.
pub fn star() -> (String, Option<Rc<tiny_skia::Pixmap>>) {
    STAR.with_borrow_mut(|s| {
        s.get_or_insert_with(|| {
            let icon = read("sidebar_star.txt").trim().to_string();
            let image = (!icon.is_empty() && !icon.starts_with("glyph:"))
                .then(|| shell::load_image(&icon).map(Rc::new))
                .flatten();
            (icon, image)
        })
        .clone()
    })
}

pub fn set_star(icon: &str) {
    write("sidebar_star.txt", icon);
    STAR.set(None);
    set_config(config(), false);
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
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut r);
        let base = BASE.get();
        let (x, y) = clamp(base.0, base.1, st.scale);
        st.pull = (0.0, 0.0);
        apply_glass(hwnd, &c);
        repaint(hwnd, st);
        Some((x, y))
    });
    if let Some((x, y)) = target {
        unsafe { place(hwnd, x, y) };
    }
    // высокой панели нужна своя кнопка настроек внизу; добавляем один раз, после выхода отсюда
    if c.tall && read("sidebar_gear.txt").is_empty() {
        unsafe { PostMessageW(hwnd, WM_ADD_GEAR, 0, 0) };
    }
}

/// Раскладка высокой панели под рабочую область монитора.
unsafe fn relayout(monitor: HMONITOR, scale: f32) {
    let c = config();
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if !(c.dock && c.tall) || GetMonitorInfoW(monitor, &mut mi) == 0 {
        draw::layout(0.0, 0);
        return;
    }
    let work = (mi.rcWork.bottom - mi.rcWork.top) as f32;
    let tall = work * c.length / 100.0 / scale - draw::PAD * 2.0;
    let pinned = loaded()
        .iter()
        .enumerate()
        .filter(|(_, l)| l.item.kind == Kind::Action && (l.item.path == "account" || l.item.path == "app_settings"))
        .fold(0u64, |mask, (i, _)| mask | 1 << (i + 1).min(63));
    // не короче, чем нужно кнопкам: иначе нижние наезжают на верхние
    let least = draw::content(count(), c.spacing) + draw::GRIP * 2.0;
    draw::layout(tall.floor().max(least), pinned);
}

/// Курсор на нижнем конце раскрытой высокой панели (координаты клиентской области).
fn on_grip(st: &State, lp: LPARAM) -> bool {
    let c = config();
    if !(c.dock && c.tall && st.open && st.t >= 1.0) {
        return false;
    }
    let x = (lp & 0xffff) as i16 as f32 / st.scale;
    let y = ((lp >> 16) & 0xffff) as i16 as f32 / st.scale;
    let end = draw::PAD + draw::h_open(count(), c.spacing);
    (draw::PAD..draw::PAD + draw::W).contains(&x) && (end - 14.0..end + 6.0).contains(&y)
}

/// Тянут за конец: новая высота по положению курсора.
unsafe fn resize_to(cursor_y: i32) {
    let hwnd = PANEL.get() as HWND;
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return;
    }
    let work = mi.rcWork;
    // панель стоит по центру, поэтому конец уходит от середины на половину высоты
    let half = cursor_y - (work.top + work.bottom) / 2;
    let mut c = config();
    let length = (200.0 * half as f32 / (work.bottom - work.top) as f32).clamp(35.0, 100.0).round();
    if length != c.length {
        c.length = length;
        set_config(c, false);
    }
}

unsafe fn move_window(hwnd: HWND, x: i32, y: i32) {
    SetWindowPos(hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
}

/// Ставит панель на место (без сдвига к курсору).
unsafe fn place(hwnd: HWND, x: i32, y: i32) {
    BASE.set((x, y));
    move_window(hwnd, x, y);
}

pub fn glass_of(c: &Config) -> Glass {
    Glass { material: c.glass, blur: c.blur / 100.0, tint: c.tint / 100.0, refract: c.refract / 100.0, dark: is_dark(c) }
}

/// Стеклу нужно видеть, что под панелью, — поэтому окно исключается из захвата экрана.
unsafe fn apply_glass(hwnd: HWND, c: &Config) {
    let want = if c.glass > 0 { 0x11 } else { 0 }; // WDA_EXCLUDEFROMCAPTURE
    let ok = SetWindowDisplayAffinity(hwnd, want) != 0;
    GLASS_OK.set(ok || c.glass == 0);
}

/// Снимок прямоугольника экрана.
pub unsafe fn capture(x: i32, y: i32, w: i32, h: i32) -> Option<tiny_skia::Pixmap> {
    let mut out = tiny_skia::Pixmap::new(w as u32, h as u32)?;
    let screen = GetDC(null_mut());
    let (mem, bmp, old) = match bitmap(&out) {
        Some(v) => v,
        None => {
            ReleaseDC(null_mut(), screen);
            return None;
        }
    };
    let mut ds: DIBSECTION = std::mem::zeroed();
    let ok = BitBlt(mem, 0, 0, w, h, screen, x, y, SRCCOPY) != 0
        && GetObjectW(bmp, size_of::<DIBSECTION>() as i32, &mut ds as *mut _ as *mut _) != 0;
    if ok {
        GdiFlush();
        let src = std::slice::from_raw_parts(ds.dsBm.bmBits as *const u8, (w * h * 4) as usize);
        for (d, s) in out.data_mut().chunks_exact_mut(4).zip(src.chunks_exact(4)) {
            d.copy_from_slice(&[s[2], s[1], s[0], 255]);
        }
    }
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteDC(mem);
    ReleaseDC(null_mut(), screen);
    ok.then_some(out)
}

/// Снимок под панелью, если включено стекло.
unsafe fn backdrop(hwnd: HWND, scale: f32) -> Option<tiny_skia::Pixmap> {
    let c = config();
    if c.glass == 0 || !GLASS_OK.get() {
        return None;
    }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut r);
    let (w, h) = draw::size(scale, count(), c.spacing);
    capture(r.left, r.top, w as i32, h as i32)
}

fn fingerprint(pm: &tiny_skia::Pixmap) -> u64 {
    pm.data().iter().step_by(13).fold(0xcbf29ce484222325, |h, &b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

/// Окно чужой программы: видимые границы и есть ли заголовок. Служебные окна не в счёт.
unsafe fn app_window(hwnd: HWND) -> Option<(hide::Area, bool)> {
    if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
        return None;
    }
    let mut pid = 0;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == std::process::id() {
        return None;
    }
    let mut name = [0u16; 64];
    let n = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
    let class = String::from_utf16_lossy(&name[..n]);
    if ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&class.as_str()) {
        return None;
    }
    // скрытые системой (другой рабочий стол, спящие приложения)
    let mut cloaked = 0u32;
    DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as *mut _, 4);
    if cloaked != 0 {
        return None;
    }
    // видимые границы окна, без невидимой рамки и тени
    let mut r: RECT = std::mem::zeroed();
    let size = size_of::<RECT>() as u32;
    if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut _ as *mut _, size) != 0 {
        GetWindowRect(hwnd, &mut r);
    }
    let titled = GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
    Some(([r.left, r.top, r.right, r.bottom], titled))
}

/// Залезает ли на панель какое-нибудь обычное окно.
unsafe fn covered(panel: hide::Area) -> bool {
    struct Search(hide::Area, bool);
    unsafe extern "system" fn each(hwnd: HWND, data: LPARAM) -> i32 {
        let search = &mut *(data as *mut Search);
        // оверлеи и прозрачные служебные окна не считаются
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let service = ex & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) != 0;
        if !service && GetWindowTextLengthW(hwnd) > 0 {
            if let Some((area, _)) = app_window(hwnd) {
                search.1 |= hide::overlaps(area, search.0);
            }
        }
        !search.1 as i32
    }
    let mut search = Search(panel, false);
    EnumWindows(Some(each), &mut search as *mut _ as LPARAM);
    search.1
}

/// Прячет или возвращает панель.
unsafe fn auto_hide(hwnd: HWND) {
    let c = config();
    let shown = IsWindowVisible(hwnd) != 0;
    let mut want = MANUAL.get();
    // после «Показать» из трея даём несколько секунд, чтобы дотянуться до панели
    let asked = SHOW_UNTIL.get().is_some_and(|t| t > Instant::now());
    // пока открыто своё меню или окошко, панель не убираем
    if !want && !asked && c.hide > 0 && !MENU.get() && !group::is_open() && !folder::is_open() && !notify::is_open() {
        let base = BASE.get();
        let (s, t, busy) = STATE.with_borrow(|st| (st.scale, st.t, st.drag_from.is_some()));
        if busy {
            return;
        }
        let height = draw::height(t, c.anim, c.star_anim != 0, count(), c.spacing);
        let left = base.0 + (draw::PAD * s) as i32;
        let top = base.1 + (draw::PAD * s) as i32;
        let panel = [left, top, left + (draw::W * s) as i32, top + (height * s) as i32];
        let mut cur = POINT { x: 0, y: 0 };
        GetCursorPos(&mut cur);
        // когда панель уже показана, область чуть шире — чтобы не мигала
        let m = if shown { (40.0 * s) as i32 } else { (8.0 * s) as i32 };
        let near = hide::overlaps([cur.x, cur.y, cur.x + 1, cur.y + 1], [panel[0] - m, panel[1] - m, panel[2] + m, panel[3] + m]);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
        let m = mi.rcMonitor;
        let screen = [m.left, m.top, m.right, m.bottom];
        want = hide::fullscreen(app_window(GetForegroundWindow()), screen)
            || (c.hide == 2 && !near && covered(panel));
    }
    if want && shown {
        tip::hide();
        group::close();
        folder::close();
        KillTimer(hwnd, TIMER_HOVER);
        ShowWindow(hwnd, SW_HIDE);
    } else if !want && !shown {
        STATE.with_borrow_mut(|st| {
            st.hover = None;
            st.pressed = None;
        });
        STATE.with_borrow(|st| repaint(hwnd, st));
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

/// Один раз добавляет на панель кнопку с колокольчиком.
fn add_feed_button() {
    if !read("sidebar_feed.txt").is_empty() {
        return;
    }
    write("sidebar_feed.txt", "1");
    if loaded().len() < items::MAX_ITEMS {
        add_item(Item::new(Kind::Action, "feed"));
    }
}

/// Один раз добавляет на панель кнопку чата Claude.
fn add_claude_button() {
    if !read("sidebar_claude.txt").is_empty() {
        return;
    }
    write("sidebar_claude.txt", "1");
    if loaded().len() < items::MAX_ITEMS {
        add_item(Item::new(Kind::Action, "claude"));
    }
}

/// Один раз добавляет на панель кнопку профиля.
fn add_account_button() {
    if !read("sidebar_account_button.txt").is_empty() {
        return;
    }
    write("sidebar_account_button.txt", "1");
    if loaded().len() < items::MAX_ITEMS {
        add_item(Item::new(Kind::Action, "account"));
    }
}

/// Прямоугольник самой панели (без тени) на экране.
pub unsafe fn panel_rect() -> RECT {
    let (s, t) = STATE.with_borrow(|st| (st.scale, st.t));
    let c = config();
    let base = BASE.get();
    let height = draw::height(t, c.anim, c.star_anim != 0, count(), c.spacing);
    let (left, top) = (base.0 + (draw::PAD * s) as i32, base.1 + (draw::PAD * s) as i32);
    RECT { left, top, right: left + (draw::W * s) as i32, bottom: top + (height * s) as i32 }
}

/// Перерисовать панель (например, появился значок непрочитанного).
pub unsafe fn redraw() {
    let hwnd = PANEL.get() as HWND;
    if !hwnd.is_null() {
        STATE.with_borrow(|st| repaint(hwnd, st));
    }
}

/// Открыта ли сейчас игра или видео на весь экран.
pub unsafe fn fullscreen_now() -> bool {
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(PANEL.get() as HWND, MONITOR_DEFAULTTONEAREST), &mut mi);
    let m = mi.rcMonitor;
    hide::fullscreen(app_window(GetForegroundWindow()), [m.left, m.top, m.right, m.bottom])
}

unsafe fn tray_menu(hwnd: HWND) {
    let toggle = if IsWindowVisible(hwnd) != 0 { "Спрятать панель" } else { "Показать панель" };
    match popup(hwnd, &[(1, toggle), (5, "Уведомления и новости"), (2, "Настройки"), (3, "Проверить обновления"), (4, "Закрыть")]) {
        1 => tray_toggle(hwnd),
        2 => settings::open(),
        3 => update::check(true),
        5 => notify::open_center(panel_rect(), 0),
        4 => {
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

unsafe fn tray_toggle(hwnd: HWND) {
    let visible = IsWindowVisible(hwnd) != 0;
    MANUAL.set(visible);
    if visible {
        tip::hide();
        group::close();
        folder::close();
        ShowWindow(hwnd, SW_HIDE);
    } else {
        STATE.with_borrow(|st| repaint(hwnd, st));
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SHOW_UNTIL.set(Some(Instant::now() + std::time::Duration::from_secs(5)));
    }
}

/// Такт эффектов: тянемся к курсору, двигаем каплю, следим за фоном.
unsafe fn effects(hwnd: HWND) -> bool {
    if IsWindowVisible(hwnd) == 0 {
        return false;
    }
    let c = config();
    let mut cur = POINT { x: 0, y: 0 };
    GetCursorPos(&mut cur);
    let base = BASE.get();
    let next = STATE.with_borrow_mut(|st| {
        if st.drag_from.is_some() {
            return None;
        }
        let s = st.scale;
        let k = c.magnet / 100.0;
        // ближайшая к курсору точка панели
        let left = base.0 as f32 + draw::PAD * s;
        let right = left + draw::W * s;
        let top = base.1 as f32 + draw::PAD * s;
        let bottom = top + draw::height(st.t, c.anim, c.star_anim != 0, count(), c.spacing) * s;
        let (px, py) = (cur.x as f32, cur.y as f32);
        let (nx, ny) = (px.clamp(left, right), py.clamp(top, bottom));
        let near = ((px - nx).powi(2) + (py - ny).powi(2)).sqrt() < 70.0 * s;
        let limit = 12.0 * s * k;
        let want = if near && k > 0.0 {
            let x = (px - nx) * 0.3 + (nx - (left + right) / 2.0) * 0.2;
            let y = (py - ny) * 0.3;
            (
                if c.dock { 0.0 } else { (x * k * 2.0).clamp(-limit, limit) },
                if c.dock && c.tall { 0.0 } else { (y * k * 2.0).clamp(-limit, limit) },
            )
        } else {
            (0.0, 0.0)
        };
        // f — сколько «обычных тактов» по 25 мс прошло с прошлого кадра
        let time = Instant::now();
        let f = st.fx.map_or(1.0, |t| (time - t).as_secs_f32() / 0.025).clamp(0.05, 2.0);
        st.fx = Some(time);
        let old = (st.pull.0.round() as i32, st.pull.1.round() as i32);
        let ease = 1.0 - 0.72f32.powf(f);
        st.pull.0 += (want.0 - st.pull.0) * ease;
        st.pull.1 += (want.1 - st.pull.1) * ease;
        let now = (st.pull.0.round() as i32, st.pull.1.round() as i32);

        // капля под курсором
        let mut dirty = false;
        let target = st.hover.filter(|&i| i > 0 && st.t >= 1.0 && k > 0.0);
        let before = st.drop;
        if let Some(i) = target {
            let (cx, cy) = draw::center(i, c.spacing);
            let lx = (px - (base.0 + now.0) as f32) / s;
            let ly = (py - (base.1 + now.1) as f32) / s;
            let goal = cy + (ly - cy) * 0.4 * k;
            if st.drop.alpha < 0.05 {
                st.drop.y = goal;
                st.speed = 0.0;
            }
            st.speed = (st.speed + (goal - st.drop.y) * 0.2 * f) * 0.68f32.powf(f);
            st.drop.y += st.speed * f;
            st.drop.x = cx + (lx - cx) * 0.18 * k;
            st.drop.alpha = (st.drop.alpha + 0.2 * f).min(1.0);
        } else {
            st.speed *= 0.6f32.powf(f);
            st.drop.alpha = (st.drop.alpha - 0.15 * f).max(0.0);
        }
        st.drop.stretch = (st.speed.abs() * 1.6).min(16.0);
        dirty |= c.star_idle > 0;
        if (before.y - st.drop.y).abs() > 0.1 || (before.x - st.drop.x).abs() > 0.1 || before.alpha != st.drop.alpha {
            dirty = true;
        }
        let pulling = (want.0 - st.pull.0).abs() > 0.3 || (want.1 - st.pull.1).abs() > 0.3;
        // во время открытия панель и так перерисовывается каждый кадр
        let active = st.tick.is_none() && (dirty || pulling || old != now);
        Some((old != now, (base.0 + now.0, base.1 + now.1), dirty && st.tick.is_none(), active))
    });
    let Some((moved, to, mut dirty, active)) = next else { return false };
    if moved {
        move_window(hwnd, to.0, to.1);
        dirty |= c.glass > 0;
    }
    let scale = STATE.with_borrow(|st| st.scale);
    if let Some(back) = backdrop(hwnd, scale) {
        let print = fingerprint(&back);
        STATE.with_borrow_mut(|st| {
            dirty |= st.seen != print;
            st.seen = print;
        });
    }
    if dirty {
        STATE.with_borrow(|st| repaint(hwnd, st));
    }
    active
}

/// Масштаб панели: DPI × базовый размер × ползунок, но не выше экрана.
unsafe fn panel_scale(hwnd: HWND) -> f32 {
    let want = GetDpiForWindow(hwnd) as f32 / 96.0 * BASE_SIZE * config().size / 100.0;
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return want;
    }
    // по кнопкам, а не по высоте панели: иначе «во всю высоту» уменьшала бы саму себя
    draw::layout(0.0, 0);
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

fn builtin(i: usize) {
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

/// Запускает кнопку (не группу). `at` — где она на экране.
pub unsafe fn launch(item: &Item, at: RECT) {
    let in_app = config().in_app;
    match item.kind {
        Kind::Builtin => match item.builtin() {
            // встроенный «Проводник» тоже слушается настройки
            Some(3) if in_app => {
                if let Some(home) = std::env::var_os("USERPROFILE") {
                    folder::toggle(home.into(), at);
                }
            }
            Some(n) => builtin(n),
            None => {}
        },
        Kind::Folder if in_app && std::path::Path::new(&item.path).is_dir() => folder::toggle((&item.path).into(), at),
        Kind::Folder | Kind::File | Kind::Link => {
            shell(&item.path);
        }
        Kind::Action if item.path == "feed" => notify::toggle(at),
        Kind::Action if item.path == "account" => account_menu(),
        Kind::Action if item.path == "app_settings" => settings::open(),
        Kind::Action if item.path == "claude" => crate::claude::toggle(),
        Kind::Action => actions::run(&item.path),
        Kind::Group => {}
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
    MENU.set(true);
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null());
    DestroyMenu(menu);
    MENU.set(false);
    cmd as usize
}

fn load_pos() -> Option<(i32, i32)> {
    let text = std::fs::read_to_string(pos_file()?).ok()?;
    let (x, y) = text.trim().split_once(' ')?;
    Some((x.parse().ok()?, y.parse().ok()?))
}

/// Держит раскрытую панель целиком в рабочей области ближайшего монитора.
unsafe fn clamp(x: i32, y: i32, scale: f32) -> (i32, i32) {
    let mon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
    relayout(mon, scale);
    let (w, h) = draw::size(scale, count(), config().spacing);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(mon, &mut mi) == 0 {
        return (x, y);
    }
    let r = mi.rcWork;
    let c = config();
    let y = if c.dock && c.tall {
        // высокая панель стоит по центру экрана
        let body = (draw::h_open(count(), c.spacing) + draw::PAD * 2.0) * scale;
        r.top + ((r.bottom - r.top - body as i32) / 2).max(0)
    } else {
        y.min(r.bottom - h as i32).max(r.top)
    };
    if config().dock {
        // прилипаем к тому краю, к которому панель ближе
        let left = x + (w as i32) / 2 < (r.left + r.right) / 2;
        DOCK_LEFT.set(left);
        let pad = (draw::PAD * scale).round() as i32;
        let body = ((draw::PAD + draw::W) * scale).round() as i32;
        return (if left { r.left - pad } else { r.right - body }, y);
    }
    (x.min(r.right - w as i32).max(r.left), y)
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
    relayout(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), st.scale);
    let all = loaded();
    let (icon, image) = star();
    let own = icon.strip_prefix("glyph:").and_then(|n| n.parse().ok()).map(draw::Face::Line);
    let mut faces = vec![own.or(image.as_deref().map(draw::Face::Image)).unwrap_or(draw::Face::Glyph(0))];
    faces.extend(all.iter().map(|l| {
        if let Some(n) = l.item.glyph() {
            draw::Face::Line(n)
        } else if let Some(img) = &l.image {
            draw::Face::Image(img)
        } else if let Some(n) = l.item.builtin() {
            draw::Face::Glyph(n)
        } else {
            match l.item.kind {
                Kind::Folder => draw::Face::Glyph(3),
                Kind::File => draw::Face::Glyph(5),
                _ => draw::Face::Line(crate::ui::default_glyph(&l.item)),
            }
        }
    }));
    let back = match BACK.take() {
        Some(b) if st.tick.is_some() && b.width() == draw::size(st.scale, count(), c.spacing).0 => Some(b),
        _ => backdrop(hwnd, st.scale),
    };
    let pm = draw::render(st.scale, &draw::Frame {
        glass: back.as_ref().map(|b| (glass_of(&c), b)),
        drop: (c.magnet > 0.0).then_some(st.drop),
        round: c.round / 100.0,
        dock: c.dock.then(|| DOCK_LEFT.get()),
        faces: &faces,
        t: st.t,
        anim: c.anim,
        dark: is_dark(&c),
        star_anim: c.star_anim,
        star_idle: c.star_idle,
        badge: notify::unread(),
        phase: START.get().map_or(0.0, |t| t.elapsed().as_secs_f32()),
        zoom: c.zoom / 100.0,
        step: c.spacing,
        opacity: c.opacity / 100.0,
        hover: st.glow,
        pressed: st.pressed,
    });
    present(hwnd, &pm);
    BACK.set(back.filter(|_| st.tick.is_some()));
}

/// Показывает картинку в «слоёном» окне с прозрачностью.
pub unsafe fn present(hwnd: HWND, pm: &tiny_skia::Pixmap) {
    if let Some((mem, bmp, old)) = bitmap(pm) {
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
        pacer::start(hwnd, TIMER);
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

/// Подсказка с названием кнопки — только у панели, пристыкованной к краю.
/// Кнопка под курсором — группа, открывающаяся наведением?
fn hover_group(hover: Option<usize>) -> bool {
    hover.filter(|&i| i > 0).is_some_and(|i| {
        loaded().get(i - 1).is_some_and(|l| l.item.kind == Kind::Group && l.item.look.hover)
    })
}

unsafe fn show_tip(hwnd: HWND, hover: Option<usize>) {
    let c = config();
    let name = hover.filter(|&i| i > 0).and_then(|i| loaded().get(i - 1).map(|l| (i, l.item.title())));
    match name {
        Some((i, title)) if c.dock => tip::show(&title, anchor(hwnd, i), DOCK_LEFT.get(), is_dark(&c)),
        _ => tip::hide(),
    }
}

/// Меню «какую группу создать».
pub unsafe fn choose_group(hwnd: HWND) -> Option<Item> {
    let n = popup(hwnd, &[(1, "Пустая группа"), (3, "Игры Steam")]);
    let (source, name, icon) = match n {
        1 => ("", "", "glyph:23"),
        3 => ("steam", "Steam", "glyph:9"),
        _ => return None,
    };
    let mut g = Item::new(Kind::Group, source);
    g.name = name.into();
    g.icon = icon.into();
    g.style = 3;
    Some(g)
}

unsafe fn star_menu(hwnd: HWND) {
    let mut list = vec![(1, "Настройки"), (7, "Уведомления и новости")];
    if loaded().len() < items::MAX_ITEMS {
        list.extend([(2, "Новая мини-группа"), (3, "Добавить папку"), (4, "Добавить программу или файл")]);
    }
    list.extend([(6, "Проверить обновления"), (5, "Закрыть")]);
    match popup(hwnd, &list) {
        1 => settings::open(),
        7 => notify::open_center(panel_rect(), 0),
        2 => {
            if let Some(g) = choose_group(hwnd) {
                let index = loaded().len();
                add_item(g);
                settings::open_group(index);
            }
        }
        3 => {
            if let Some(path) = shell::pick_folder(hwnd) {
                add_item(Item::new(Kind::Folder, path));
            }
        }
        4 => {
            if let Some(path) = shell::pick_file(hwnd, false) {
                add_item(Item::new(Kind::File, path));
            }
        }
        5 => {
            DestroyWindow(hwnd);
        }
        6 => update::check(true),
        _ => {}
    }
}

unsafe fn item_menu(hwnd: HWND, n: usize) {
    let mut list = items();
    let Some(item) = list.get(n).cloned() else { return };
    let admin = (1, "Открыть от имени администратора");
    let mut entries = match (item.kind, item.builtin()) {
        (Kind::Group, _) => vec![(2, "Настроить группу")],
        (Kind::File, _) => vec![admin, (3, "Показать в проводнике")],
        (Kind::Folder, _) => vec![(3, "Показать в проводнике")],
        (_, Some(3)) => vec![admin],
        (_, Some(4)) => vec![admin, (4, "Настройки")],
        _ => vec![],
    };
    entries.extend([(5, "Изменить значок"), (6, "Убрать с панели")]);
    match popup(hwnd, &entries) {
        1 => match item.builtin() {
            Some(3) => {
                run_verb("runas", "explorer.exe", "/separate,");
            }
            Some(4) => {
                run_verb("runas", "taskmgr.exe", "");
            }
            _ => {
                run_verb("runas", &item.path, "");
            }
        },
        2 => settings::open_group(n),
        3 => shell::reveal(std::path::Path::new(&item.path)),
        4 => settings::open(),
        5 => settings::open_picker((None, n)),
        6 => {
            list.remove(n);
            set_items(list);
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
            let base = BASE.get();
            SetCapture(hwnd);
            if STATE.with_borrow(|st| button_at(st, lp).is_none() && on_grip(st, lp)) {
                RESIZING.set(true);
                return 0;
            }
            STATE.with_borrow_mut(|st| {
                st.pressed = button_at(st, lp);
                st.drag_from = Some((cursor, POINT { x: base.0, y: base.1 }));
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
            if RESIZING.get() {
                SetCursor(LoadCursorW(null_mut(), IDC_SIZENS));
                resize_to(cursor.y);
                return 0;
            }
            let mut return_tip = None;
            let target = STATE.with_borrow_mut(|st| {
                if let Some((from, win)) = st.drag_from {
                    let (dx, dy) = (cursor.x - from.x, cursor.y - from.y);
                    if st.dragged || dx.abs() > 5 || dy.abs() > 5 {
                        st.dragged = true;
                        st.pressed = None;
                        tip::hide();
                        let was = DOCK_LEFT.get();
                        let to = clamp(win.x + dx, win.y + dy, st.scale);
                        st.pull = (0.0, 0.0);
                        if was != DOCK_LEFT.get() {
                            repaint(hwnd, st);
                        }
                        return Some(to);
                    }
                }
                let hover = button_at(st, lp);
                if hover != st.hover {
                    st.hover = hover;
                    animate(hwnd, st);
                    return_tip = Some(hover);
                }
                None
            });
            if let Some((x, y)) = target {
                place(hwnd, x, y);
                if config().glass > 0 {
                    STATE.with_borrow(|st| repaint(hwnd, st));
                }
            }
            if let Some(hover) = return_tip {
                if hover_group(hover) {
                    tip::hide();
                    SetTimer(hwnd, TIMER_HOVER, 150, None);
                } else {
                    KillTimer(hwnd, TIMER_HOVER);
                    show_tip(hwnd, hover);
                }
            }
            0
        }
        WM_SETCURSOR if (lp & 0xffff) as u32 == HTCLIENT => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            ScreenToClient(hwnd, &mut p);
            let at = ((p.y as u32) << 16 | (p.x as u32 & 0xffff)) as LPARAM;
            if STATE.with_borrow(|st| button_at(st, at).is_none() && on_grip(st, at)) {
                SetCursor(LoadCursorW(null_mut(), IDC_SIZENS));
                1
            } else {
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        WM_LBUTTONUP if RESIZING.get() => {
            RESIZING.set(false);
            ReleaseCapture();
            set_config(config(), true);
            0
        }
        WM_ADD_GEAR => {
            if read("sidebar_gear.txt").is_empty() {
                write("sidebar_gear.txt", "1");
                if loaded().len() < items::MAX_ITEMS {
                    add_item(Item::new(Kind::Action, "app_settings"));
                }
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
            tip::hide();
            if dragged {
                let base = BASE.get();
                if let Some(f) = pos_file() {
                    let _ = std::fs::write(f, format!("{} {}", base.0, base.1));
                }
            }
            match clicked {
                Some(0) => {
                    group::close();
                    folder::close();
                }
                Some(i) => {
                    let all = loaded();
                    if let Some(l) = all.get(i - 1) {
                        let at = anchor(hwnd, i);
                        if l.item.kind == Kind::Group {
                            folder::close();
                            if l.item.look.hover {
                                group::hover_open(i - 1, at);
                            } else {
                                group::toggle(i - 1, at);
                            }
                        } else {
                            group::close();
                            launch(&l.item, at);
                        }
                    }
                }
                None => {}
            }
            0
        }
        WM_MOUSELEAVE => {
            KillTimer(hwnd, TIMER_HOVER);
            tip::hide();
            STATE.with_borrow_mut(|st| {
                st.hover = None;
                animate(hwnd, st);
            });
            0
        }
        WM_TIMER if wp == TIMER_HIDE => {
            auto_hide(hwnd);
            0
        }
        WM_TIMER if wp == TIMER_FX => {
            // пока что-то движется, кадры идут вместе с экраном, иначе — редкая проверка
            if effects(hwnd) {
                pacer::start(hwnd, TIMER_FX);
                pacer::done(hwnd, TIMER_FX);
            } else {
                pacer::stop(hwnd, TIMER_FX);
            }
            0
        }
        WM_TIMER if wp == TIMER_FEED => {
            notify::poll();
            0
        }
        WM_TIMER if wp == TIMER_UPDATE => {
            // первый раз — вскоре после запуска, дальше раз в 6 часов
            SetTimer(hwnd, TIMER_UPDATE, 6 * 60 * 60 * 1000, None);
            update::check(false);
            0
        }
        WM_ACCOUNT => {
            if let Some(result) = crate::auth::take() {
                reload();
                let (text, icon) = match result {
                    Ok(t) => (t, MB_ICONINFORMATION),
                    Err(t) => (t, MB_ICONWARNING),
                };
                let flags = icon | MB_TOPMOST | MB_SETFOREGROUND;
                MessageBoxW(null_mut(), wide(&text).as_ptr(), wide("Star Side Fence").as_ptr(), flags);
            }
            0
        }
        WM_UPDATE => {
            update::handle();
            0
        }
        WM_TIMER if wp == TIMER_HOVER => {
            KillTimer(hwnd, TIMER_HOVER);
            let now = STATE.with_borrow(|st| st.hover.filter(|_| st.drag_from.is_none()));
            if let (true, Some(i)) = (hover_group(now), now) {
                folder::close();
                group::hover_open(i - 1, anchor(hwnd, i));
            }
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
                pacer::stop(hwnd, TIMER);
            } else {
                pacer::done(hwnd, TIMER);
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
                add_item(Item::new(kind, p.to_string_lossy()));
            }
            0
        }
        WM_RBUTTONUP => {
            tip::hide();
            match STATE.with_borrow(|st| button_at(st, lp)) {
                Some(i) if i > 0 => item_menu(hwnd, i - 1),
                _ => star_menu(hwnd),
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
        tray::WM_TRAY => {
            match (lp & 0xffff) as u32 {
                WM_LBUTTONUP => tray_toggle(hwnd),
                WM_RBUTTONUP => tray_menu(hwnd),
                _ => {}
            }
            0
        }
        m if m >= 0xC000 && m == tray::restarted() => {
            tray::add(hwnd);
            0
        }
        WM_DESTROY => {
            tray::remove(hwnd);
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
        place(hwnd, x, y);
        let scale = panel_scale(hwnd); // мог смениться монитор
        apply_glass(hwnd, &config());
        STATE.with_borrow_mut(|st| {
            st.scale = scale;
            repaint(hwnd, st);
        });
        PANEL.set(hwnd as isize);
        NOTIFY.store(hwnd as isize, std::sync::atomic::Ordering::SeqCst);
        DragAcceptFiles(hwnd, 1);
        SetTimer(hwnd, TIMER_FX, 25, None);
        SetTimer(hwnd, TIMER_HIDE, 200, None);
        tray::add(hwnd);
        START.set(Some(Instant::now()));
        // остатки убранного меню серверов Discord
        for name in ["sidebar_discord.tsv", "sidebar_discord_app.txt", "sidebar_discord_first.txt", "sidebar_discord_hidden.txt"] {
            if let Some(f) = data_file(name) {
                let _ = std::fs::remove_file(f);
            }
        }
        if let Some(dir) = data_file("sidebar_cache") {
            let _ = std::fs::remove_dir_all(dir.join("discord"));
        }
        SetTimer(hwnd, TIMER_UPDATE, 8000, None);
        SetTimer(hwnd, TIMER_FEED, 1000, None);
        add_feed_button();
        add_claude_button();
        add_account_button();
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        notify::start();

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
