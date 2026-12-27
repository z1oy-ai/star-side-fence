//! Окошко папки рядом с кнопкой панели.
use crate::folder_ui::{self as view, Entry, Hit};
use crate::items::{Item, Kind};
use crate::win::{self, wide};
use crate::{settings, shell};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Controls::EM_SETSEL;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const MAX_ENTRIES: usize = 500;

struct State {
    root: PathBuf,
    dir: PathBuf,
    entries: Vec<Entry>,
    scroll: usize,
    hover: Hit,
    scale: f32,
}

thread_local! {
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    static BUSY: Cell<bool> = const { Cell::new(false) };  // открыт диалог — не закрываться
    static EDIT: Cell<isize> = const { Cell::new(0) };
    static RENAMING: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static CLOSED: Cell<Option<(u32, u64)>> = const { Cell::new(None) };
}

fn current() -> HWND {
    WINDOW.get() as HWND
}

fn key(p: &std::path::Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    p.hash(&mut h);
    h.finish()
}

fn read(dir: &std::path::Path) -> Vec<Entry> {
    let mut v: Vec<Entry> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            use std::os::windows::fs::MetadataExt;
            let meta = e.metadata().ok()?;
            // скрытые и системные не показываем, как в проводнике по умолчанию
            if meta.file_attributes() & 0x6 != 0 {
                return None;
            }
            Some(Entry { name: e.file_name().to_string_lossy().into_owned(), dir: e.path().is_dir(), icon: None })
        })
        .take(MAX_ENTRIES)
        .collect();
    v.sort_by_key(|e| (!e.dir, e.name.to_lowercase()));
    for e in &mut v {
        e.icon = shell::system_icon(&dir.join(&e.name).to_string_lossy(), e.dir, 40);
    }
    v
}

/// Перечитывает папку и перерисовывает окно.
unsafe fn show(dir: PathBuf, keep_scroll: bool) {
    cancel_rename();
    let entries = read(&dir);
    STATE.with_borrow_mut(|s| {
        if let Some(s) = s {
            let max = entries.len().saturating_sub(view::VISIBLE);
            s.scroll = if keep_scroll { s.scroll.min(max) } else { 0 };
            s.dir = dir;
            s.entries = entries;
            s.hover = Hit::Empty;
        }
    });
    InvalidateRect(current(), null(), 0);
}

pub fn is_open() -> bool {
    !current().is_null()
}

pub unsafe fn close() {
    let hwnd = current();
    if !hwnd.is_null() {
        DestroyWindow(hwnd);
    }
}

pub unsafe fn refresh_theme() {
    if !current().is_null() {
        InvalidateRect(current(), null(), 0);
    }
}

/// Открывает окошко рядом с кнопкой; `anchor` — центр кнопки и ширина панели на экране.
pub unsafe fn toggle(dir: PathBuf, anchor: RECT) {
    let same = STATE.with_borrow(|s| s.as_ref().is_some_and(|s| s.root == dir));
    // клик по той же кнопке сначала закрывает окно потерей фокуса — не открываем заново
    let just_closed = CLOSED.get().is_some_and(|(t, k)| k == key(&dir) && GetTickCount().wrapping_sub(t) < 300);
    close();
    if same || just_closed {
        CLOSED.set(None);
        return;
    }
    let instance = GetModuleHandleW(null());
    let class = wide("SidebarFolder");
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = instance;
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);

    let hwnd = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
        class.as_ptr(), class.as_ptr(),
        WS_POPUP | WS_CLIPCHILDREN,
        anchor.left, anchor.top, 10, 10,
        null_mut(), null_mut(), instance, null(),
    );
    if hwnd.is_null() {
        return;
    }
    WINDOW.set(hwnd as isize);
    let round: i32 = 2;
    DwmSetWindowAttribute(hwnd, 33, &round as *const i32 as *const _, 4);

    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut mi);
    let work = mi.rcWork;
    let dpi = GetDpiForWindow(hwnd) as f32 / 96.0;
    let scale = dpi.min((work.bottom - work.top) as f32 / view::H);
    let (w, h) = ((view::W * scale).round() as i32, (view::H * scale).round() as i32);
    // справа от панели, а если не влезает — слева
    let x = if anchor.right + 8 + w <= work.right { anchor.right + 8 } else { anchor.left - 8 - w };
    let cy = (anchor.top + anchor.bottom) / 2;
    let y = (cy - (44.0 * scale) as i32).min(work.bottom - h).max(work.top);

    STATE.set(Some(State { root: dir.clone(), dir: dir.clone(), entries: Vec::new(), scroll: 0, hover: Hit::Empty, scale }));
    SetWindowPos(hwnd, HWND_TOPMOST, x.max(work.left), y, w, h, 0);
    show(dir, false);
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
}

unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    let dark = win::is_dark(&win::config());
    STATE.with_borrow(|s| {
        let Some(s) = s else { return };
        settings::with_fonts(|fonts| {
            let title = s.dir.file_name().map_or_else(|| s.dir.display().to_string(), |n| n.to_string_lossy().into_owned());
            let pm = view::render(s.scale, dark, fonts, &title, s.dir != s.root, &s.entries, s.scroll, s.hover);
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

unsafe fn under(lp: LPARAM) -> Hit {
    STATE.with_borrow(|s| {
        s.as_ref().map_or(Hit::Empty, |s| {
            let x = (lp & 0xffff) as i16 as f32 / s.scale;
            let y = ((lp >> 16) & 0xffff) as i16 as f32 / s.scale;
            view::hit(x, y, s.scroll, s.entries.len())
        })
    })
}

fn entry(i: usize) -> Option<(PathBuf, bool)> {
    STATE.with_borrow(|s| {
        let s = s.as_ref()?;
        let e = s.entries.get(i)?;
        Some((s.dir.join(&e.name), e.dir))
    })
}

fn folder() -> Option<PathBuf> {
    STATE.with_borrow(|s| s.as_ref().map(|s| s.dir.clone()))
}

unsafe fn open_entry(i: usize) {
    if let Some((path, dir)) = entry(i) {
        if dir {
            show(path, false);
        } else {
            win::run_verb("open", &path.to_string_lossy(), "");
            close();
        }
    }
}

unsafe fn go_back() {
    let parent = STATE.with_borrow(|s| {
        let s = s.as_ref()?;
        (s.dir != s.root).then(|| s.dir.parent().map(|p| p.to_path_buf())).flatten()
    });
    if let Some(p) = parent {
        show(p, false);
    }
}

unsafe fn paste(hwnd: HWND) {
    let Some(dir) = folder() else { return };
    if let Some((paths, cut)) = shell::clipboard_get(hwnd) {
        BUSY.set(true);
        shell::transfer(hwnd, &paths, &dir, cut);
        BUSY.set(false);
        show(dir, true);
    }
}

unsafe fn new_folder() {
    let Some(dir) = folder() else { return };
    let mut name = "Новая папка".to_string();
    let mut n = 2;
    while dir.join(&name).exists() {
        name = format!("Новая папка ({n})");
        n += 1;
    }
    if std::fs::create_dir(dir.join(&name)).is_ok() {
        show(dir, true);
        let i = STATE.with_borrow_mut(|s| {
            let s = s.as_mut()?;
            let i = s.entries.iter().position(|e| e.name == name)?;
            s.scroll = i.saturating_sub(view::VISIBLE - 1).max(s.scroll.min(i));
            Some(i)
        });
        if let Some(i) = i {
            start_rename(current(), i);
        }
    }
}

unsafe fn start_rename(hwnd: HWND, i: usize) {
    cancel_rename();
    let Some((path, _)) = entry(i) else { return };
    let Some((row, s)) = STATE.with_borrow(|st| st.as_ref().map(|st| (i.saturating_sub(st.scroll), st.scale))) else { return };
    let (x, y, w, h) = view::name_rect(row);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (class, text) = (wide("EDIT"), wide(&name));
    let edit = CreateWindowExW(
        0, class.as_ptr(), text.as_ptr(),
        WS_CHILD | WS_VISIBLE | WS_BORDER | ES_AUTOHSCROLL as u32,
        (x * s) as i32, (y * s) as i32, (w * s) as i32, (h * s) as i32,
        hwnd, null_mut(), GetModuleHandleW(null()), null(),
    );
    if edit.is_null() {
        return;
    }
    SendMessageW(edit, WM_SETFONT, GetStockObject(DEFAULT_GUI_FONT) as WPARAM, 1);
    // выделяем имя без расширения
    let stem = name.rfind('.').filter(|&p| p > 0).map_or(name.len(), |p| p);
    SendMessageW(edit, EM_SETSEL, 0, name[..stem].encode_utf16().count() as LPARAM);
    EDIT.set(edit as isize);
    RENAMING.set(Some(path));
    SetFocus(edit);
}

unsafe fn cancel_rename() {
    RENAMING.set(None);
    let edit = EDIT.replace(0) as HWND;
    if !edit.is_null() {
        DestroyWindow(edit);
    }
}

unsafe fn finish_rename() {
    let edit = EDIT.get() as HWND;
    let Some(old) = RENAMING.take() else { return };
    let mut buf = [0u16; 260];
    let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
    let name = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
    cancel_rename();
    let name = name.trim();
    // только имя: без разделителей пути
    if !name.is_empty() && name != ".." && name != "." && !name.contains(['\\', '/', ':']) {
        let new = old.with_file_name(name);
        // не затираем существующий файл (смена только регистра разрешена)
        let same = new.to_string_lossy().to_lowercase() == old.to_string_lossy().to_lowercase();
        if same || !new.exists() {
            let _ = std::fs::rename(&old, &new);
        }
    }
    if let Some(dir) = folder() {
        show(dir, true);
    }
}

unsafe fn context_menu(hwnd: HWND, hit: Hit) {
    if let Hit::Row(i) = hit {
        let Some((path, dir)) = entry(i) else { return };
        let exe = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("bat"));
        let mut list: Vec<(usize, &str)> = vec![(1, "Открыть")];
        if exe {
            list.push((2, "Открыть от имени администратора"));
        }
        list.extend([(3, "Показать в проводнике"), (4, "Копировать"), (5, "Вырезать"), (6, "Переименовать"), (7, "Удалить в корзину"), (8, "Добавить на панель")]);
        match win::popup(hwnd, &list) {
            1 => open_entry(i),
            2 => {
                win::run_verb("runas", &path.to_string_lossy(), "");
            }
            3 => shell::reveal(&path),
            4 => shell::clipboard_put(hwnd, &path, false),
            5 => shell::clipboard_put(hwnd, &path, true),
            6 => start_rename(hwnd, i),
            7 => {
                BUSY.set(true);
                shell::recycle(hwnd, &path);
                BUSY.set(false);
                if let Some(d) = folder() {
                    show(d, true);
                }
            }
            8 => {
                let kind = if dir { Kind::Folder } else { Kind::File };
                win::add_item(Item::new(kind, path.to_string_lossy()));
            }
            _ => {}
        }
    } else {
        match win::popup(hwnd, &[(1, "Вставить"), (2, "Создать папку"), (3, "Открыть в проводнике"), (4, "Обновить")]) {
            1 => paste(hwnd),
            2 => new_folder(),
            3 => {
                if let Some(d) = folder() {
                    win::run_verb("open", &d.to_string_lossy(), "");
                }
            }
            4 => {
                if let Some(d) = folder() {
                    show(d, true);
                }
            }
            _ => {}
        }
    }
}

/// Enter и Esc в поле переименования (вызывается из цикла сообщений).
pub unsafe fn edit_key(msg: &MSG) -> bool {
    let edit = EDIT.get() as HWND;
    if edit.is_null() || msg.hwnd != edit || msg.message != WM_KEYDOWN {
        return false;
    }
    match msg.wParam as u16 {
        VK_RETURN => finish_rename(),
        VK_ESCAPE => cancel_rename(),
        _ => return false,
    }
    true
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            let hit = under(lp);
            let changed = STATE.with_borrow_mut(|s| {
                s.as_mut().is_some_and(|s| std::mem::replace(&mut s.hover, hit) != hit)
            });
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_MOUSEWHEEL => {
            cancel_rename();
            let delta = ((wp >> 16) & 0xffff) as i16;
            STATE.with_borrow_mut(|s| {
                if let Some(s) = s {
                    let max = s.entries.len().saturating_sub(view::VISIBLE);
                    s.scroll = if delta > 0 { s.scroll.saturating_sub(3) } else { (s.scroll + 3).min(max) };
                    s.hover = Hit::Empty;
                }
            });
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_LBUTTONUP => {
            if !EDIT.get().eq(&0) {
                finish_rename();
                return 0;
            }
            match under(lp) {
                Hit::Close => close(),
                Hit::Back => go_back(),
                Hit::Row(i) => open_entry(i),
                Hit::Empty => {}
            }
            0
        }
        WM_RBUTTONUP => {
            cancel_rename();
            let hit = under(lp);
            context_menu(hwnd, hit);
            0
        }
        WM_KEYDOWN => {
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            match wp as u16 {
                VK_ESCAPE => close(),
                VK_BACK => go_back(),
                VK_F5 => {
                    if let Some(d) = folder() {
                        show(d, true);
                    }
                }
                0x56 if ctrl => paste(hwnd), // Ctrl+V
                _ => {}
            }
            0
        }
        WM_ACTIVATE => {
            if (wp & 0xffff) as u32 == WA_INACTIVE && !BUSY.get() {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            0
        }
        WM_DESTROY => {
            if let Some(s) = STATE.take() {
                CLOSED.set(Some((GetTickCount(), key(&s.root))));
            }
            WINDOW.set(0);
            EDIT.set(0);
            RENAMING.set(None);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
