//! Уведомления Windows, свежие скидки и новости: сбор и показ.
use crate::feed::{self, Card};
use crate::feed_ui::{self as view, Hit};
use crate::win::{self, wide};
use crate::{net, pacer, settings};
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void, CString};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct Loaded {
    deals: Vec<Card>,
    news: Vec<Card>,
    covers: Vec<(String, u32, u32, Vec<u8>)>,
    announce: bool,
}

static FETCHED: Mutex<Option<Loaded>> = Mutex::new(None);
static LOADING: AtomicBool = AtomicBool::new(false);

struct Toast {
    card: Card,
    born: Instant,
    life: f32,
}

#[derive(Default)]
struct State {
    toasts: Vec<Toast>,
    waiting: Vec<(Card, f32)>, // не мешаем игре на весь экран
    inbox: Vec<Card>,
    deals: Vec<Card>,
    news: Vec<Card>,
    images: view::Images,
    unread: bool,
    tab: usize,
    scroll: usize,
    since: i64,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static TOASTS: Cell<isize> = const { Cell::new(0) };
    static CENTER: Cell<isize> = const { Cell::new(0) };
    static TOAST_HOVER: Cell<Option<usize>> = const { Cell::new(None) };
    static HOVER: Cell<Option<Hit>> = const { Cell::new(None) };
    static CLOSED: Cell<Option<Instant>> = const { Cell::new(None) };
    static REFETCH: Cell<Option<Instant>> = const { Cell::new(None) };
}

// ---------- загрузка из интернета ----------

/// Грузит скидки и новости в фоне. `announce` — показать карточки, когда придут.
pub fn fetch(announce: bool) {
    if LOADING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        // сразу после включения ПК сети может ещё не быть — пробуем несколько раз
        for attempt in 0..10 {
            let deals = unsafe { net::get("store.steampowered.com", "/api/featuredcategories?l=russian", "") }
                .map_or_else(Vec::new, |b| feed::deals(&b));
            let news = unsafe { net::get("rss.stopgame.ru", "/rss_news.xml", "") }
                .map_or_else(Vec::new, |b| feed::news(&String::from_utf8_lossy(&b)));
            if !deals.is_empty() || !news.is_empty() || attempt == 9 {
                let covers = covers(&deals);
                if let Ok(mut f) = FETCHED.lock() {
                    *f = Some(Loaded { deals, news, covers, announce });
                }
                break;
            }
            std::thread::sleep(std::time::Duration::from_secs(20));
        }
        LOADING.store(false, Ordering::SeqCst);
    });
}

fn covers(deals: &[Card]) -> Vec<(String, u32, u32, Vec<u8>)> {
    deals
        .iter()
        .take(12)
        .filter_map(|d| {
            let (host, path) = feed::image_address(&d.image)?;
            let data = unsafe { net::get(host, path, "") }?;
            let (w, h, pixels) = feed::jpeg(&data)?;
            Some((d.image.clone(), w, h, pixels))
        })
        .collect()
}

fn summary(deals: &[Card], news: &[Card]) -> Vec<Card> {
    let mut out = Vec::new();
    if let Some(top) = deals.first() {
        let big = deals.iter().filter(|d| d.title != top.title).take(2).map(|d| d.title.as_str()).collect::<Vec<_>>();
        let mut card = top.clone();
        card.title = format!("{} — {}", top.title, top.body.split_whitespace().next().unwrap_or(""));
        card.body = if big.is_empty() { top.body.clone() } else { format!("Ещё скидки: {}", big.join(", ")) };
        card.link = String::new();
        out.push(card);
    }
    if let Some(first) = news.first() {
        let mut card = first.clone();
        card.title = "Свежие новости".into();
        card.body = first.title.clone();
        out.push(card);
    }
    out
}

// ---------- база уведомлений Windows ----------

type Db = *mut c_void;
type Stmt = *mut c_void;

/// Читает новые уведомления системной библиотекой winsqlite3 (только чтение).
/// Возвращает (время, программа, XML).
unsafe fn read_toasts(since: i64) -> Option<Vec<(i64, String, String)>> {
    let lib = LoadLibraryW(wide("winsqlite3.dll").as_ptr());
    if lib.is_null() {
        return None;
    }
    macro_rules! func {
        ($name:literal, $ty:ty) => {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(GetProcAddress(lib, concat!($name, "\0").as_ptr())?)
        };
    }
    let open = func!("sqlite3_open_v2", unsafe extern "system" fn(*const c_char, *mut Db, i32, *const c_char) -> i32);
    let prepare = func!("sqlite3_prepare_v2", unsafe extern "system" fn(Db, *const c_char, i32, *mut Stmt, *mut *const c_char) -> i32);
    let bind = func!("sqlite3_bind_int64", unsafe extern "system" fn(Stmt, i32, i64) -> i32);
    let step = func!("sqlite3_step", unsafe extern "system" fn(Stmt) -> i32);
    let int = func!("sqlite3_column_int64", unsafe extern "system" fn(Stmt, i32) -> i64);
    let blob = func!("sqlite3_column_blob", unsafe extern "system" fn(Stmt, i32) -> *const u8);
    let size = func!("sqlite3_column_bytes", unsafe extern "system" fn(Stmt, i32) -> i32);
    let finalize = func!("sqlite3_finalize", unsafe extern "system" fn(Stmt) -> i32);
    let close = func!("sqlite3_close", unsafe extern "system" fn(Db) -> i32);

    let dir = std::env::var_os("LOCALAPPDATA")?;
    let path = std::path::Path::new(&dir).join(r"Microsoft\Windows\Notifications\wpndatabase.db");
    let path = CString::new(path.to_str()?).ok()?;
    let mut db: Db = null_mut();
    if open(path.as_ptr(), &mut db, 1, null()) != 0 {
        close(db);
        return None;
    }
    let sql = c"SELECT n.ArrivalTime, h.PrimaryId, n.Payload FROM Notification n \
        JOIN NotificationHandler h ON h.RecordId = n.HandlerId \
        WHERE n.Type = 'toast' AND n.ArrivalTime > ?1 ORDER BY n.ArrivalTime DESC LIMIT 5";
    let mut st: Stmt = null_mut();
    let mut out = None;
    if prepare(db, sql.as_ptr(), -1, &mut st, null_mut()) == 0 {
        bind(st, 1, since);
        let mut rows = Vec::new();
        let text = |st: Stmt, i: i32| {
            let p = blob(st, i);
            let n = size(st, i).max(0) as usize;
            if p.is_null() { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).into_owned() }
        };
        while step(st) == 100 {
            rows.push((int(st, 0), text(st, 1), text(st, 2)));
        }
        rows.reverse();
        out = Some(rows);
        finalize(st);
    }
    close(db);
    out
}

/// Запоминает, что уже было, чтобы не показывать старое.
pub unsafe fn start() {
    let latest = read_toasts(0).and_then(|r| r.last().map(|x| x.0)).unwrap_or(0);
    STATE.with_borrow_mut(|s| s.since = latest);
    REFETCH.set(Some(Instant::now()));
    if win::config().news {
        fetch(true);
    }
}

/// Раз в секунду: новые уведомления и пришедшие новости.
pub unsafe fn poll() {
    let c = win::config();
    let mut new = Vec::new();
    if c.notify {
        let since = STATE.with_borrow(|s| s.since);
        for (time, app, xml) in read_toasts(since).unwrap_or_default() {
            STATE.with_borrow_mut(|s| s.since = s.since.max(time));
            if let Some(card) = feed::toast(&app, &xml) {
                STATE.with_borrow_mut(|s| {
                    s.inbox.insert(0, card.clone());
                    s.inbox.truncate(30);
                    s.unread = true;
                });
                new.push((card, 7.0));
            }
        }
    }
    if let Some(f) = FETCHED.lock().ok().and_then(|mut f| f.take()) {
        if f.announce {
            new.extend(summary(&f.deals, &f.news).into_iter().map(|c| (c, 14.0)));
        }
        STATE.with_borrow_mut(|s| {
            for (url, w, h, pixels) in f.covers {
                if let Some(pm) = tiny_skia::IntSize::from_wh(w, h).and_then(|size| tiny_skia::Pixmap::from_vec(pixels, size)) {
                    s.images.insert(url, pm);
                }
            }
            // при неудаче оставляем то, что было
            if !f.deals.is_empty() {
                s.deals = f.deals;
            }
            if !f.news.is_empty() {
                s.news = f.news;
            }
        });
        paint_center();
    }
    // обновляем каждые три часа
    if c.news && REFETCH.get().is_some_and(|t| t.elapsed().as_secs() > 3 * 3600) {
        REFETCH.set(Some(Instant::now()));
        fetch(false);
    }
    if !new.is_empty() {
        STATE.with_borrow_mut(|s| s.waiting.extend(new));
        win::redraw();
        paint_center();
    }
    release();
}

/// Показывает отложенные карточки, если никто не играет на весь экран.
unsafe fn release() {
    if STATE.with_borrow(|s| s.waiting.is_empty()) || win::fullscreen_now() {
        return;
    }
    STATE.with_borrow_mut(|s| {
        while s.toasts.len() < 3 && !s.waiting.is_empty() {
            let (card, life) = s.waiting.remove(0);
            s.toasts.push(Toast { card, born: Instant::now(), life });
        }
        // очередь не копим бесконечно
        let extra = s.waiting.len().saturating_sub(5);
        s.waiting.drain(..extra);
    });
    show_toasts();
}

pub fn unread() -> bool {
    STATE.with_borrow(|s| s.unread)
}

// ---------- всплывающие карточки ----------

unsafe fn window(class: &str, proc: WNDPROC, ex: u32) -> HWND {
    let instance = GetModuleHandleW(null());
    let class = wide(class);
    let mut wc: WNDCLASSW = std::mem::zeroed();
    wc.lpfnWndProc = proc;
    wc.hInstance = instance;
    wc.hCursor = LoadCursorW(null_mut(), IDC_HAND);
    wc.lpszClassName = class.as_ptr();
    RegisterClassW(&wc);
    let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | ex;
    CreateWindowExW(ex, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), instance, null())
}

/// Место окна рядом с панелью: (x, y, панель слева?).
unsafe fn beside(anchor: RECT, w: i32, h: i32) -> (i32, i32, bool) {
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let at = POINT { x: anchor.left, y: anchor.top };
    GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut mi);
    let work = mi.rcWork;
    let right = anchor.right + 4 + w <= work.right;
    let x = if right { anchor.right + 4 } else { anchor.left - 4 - w };
    let y = anchor.top.min(work.bottom - h).max(work.top);
    (x, y, right)
}

unsafe fn show_toasts() {
    if TOASTS.get() == 0 {
        TOASTS.set(window("SidebarToasts", Some(toast_proc), WS_EX_NOACTIVATE) as isize);
    }
    let hwnd = TOASTS.get() as HWND;
    if hwnd.is_null() {
        return;
    }
    pacer::start(hwnd, 1); // выезд — каждый кадр
    paint_toasts(hwnd);
    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
}

unsafe fn paint_toasts(hwnd: HWND) {
    let anchor = win::panel_rect();
    let dark = win::is_dark(&win::config());
    let s = GetDpiForWindow(hwnd) as f32 / 96.0;
    STATE.with_borrow(|st| {
        if st.toasts.is_empty() {
            return;
        }
        settings::with_fonts(|fonts| {
            let cards: Vec<(&Card, f32)> =
                st.toasts.iter().map(|t| (&t.card, 1.0 - t.born.elapsed().as_secs_f32() / t.life)).collect();
            let pm = view::toasts(s, dark, fonts, &cards, &st.images, TOAST_HOVER.get());
            let (x, y, right) = beside(anchor, pm.width() as i32, pm.height() as i32);
            // свежая стопка выезжает из-за панели
            let youngest = st.toasts.iter().map(|t| t.born.elapsed().as_secs_f32()).fold(f32::MAX, f32::min);
            let q = 1.0 - (1.0 - (youngest / 0.35).min(1.0)).powi(3);
            let slide = ((1.0 - q) * 40.0 * s) as i32;
            SetWindowPos(hwnd, HWND_TOPMOST, if right { x - slide } else { x + slide }, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            win::present(hwnd, &pm);
        });
    });
}

unsafe fn toast_under(hwnd: HWND, lp: LPARAM) -> Option<(usize, bool)> {
    let s = GetDpiForWindow(hwnd) as f32 / 96.0;
    let x = (lp & 0xffff) as i16 as f32 / s;
    let y = ((lp >> 16) & 0xffff) as i16 as f32 / s;
    view::toast_hit(STATE.with_borrow(|st| st.toasts.len()), x, y)
}

fn leave(hwnd: HWND) {
    unsafe {
        pacer::stop(hwnd, 1);
        KillTimer(hwnd, 1);
        ShowWindow(hwnd, SW_HIDE);
    }
}

unsafe extern "system" fn toast_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            let empty = STATE.with_borrow_mut(|st| {
                // пока курсор на карточке, время не идёт
                if let Some(t) = TOAST_HOVER.get().and_then(|i| st.toasts.get_mut(i)) {
                    t.born = Instant::now() - std::time::Duration::from_secs_f32(0.4);
                }
                st.toasts.retain(|t| t.born.elapsed().as_secs_f32() < t.life);
                st.toasts.is_empty()
            });
            if empty {
                leave(hwnd);
            } else {
                paint_toasts(hwnd);
                // выехали — дальше хватит редкого таймера для полоски времени
                if STATE.with_borrow(|st| st.toasts.iter().all(|t| t.born.elapsed().as_secs_f32() > 0.4)) {
                    pacer::stop(hwnd, 1);
                    SetTimer(hwnd, 1, 33, None);
                } else {
                    pacer::done(hwnd, 1);
                }
            }
            0
        }
        WM_MOUSEMOVE => {
            let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut track);
            TOAST_HOVER.set(toast_under(hwnd, lp).map(|h| h.0));
            0
        }
        WM_MOUSELEAVE => {
            TOAST_HOVER.set(None);
            0
        }
        WM_LBUTTONUP => {
            if let Some((i, cross)) = toast_under(hwnd, lp) {
                let card = STATE.with_borrow_mut(|st| (i < st.toasts.len()).then(|| st.toasts.remove(i).card));
                TOAST_HOVER.set(None);
                if let (Some(card), false) = (card, cross) {
                    if card.link.is_empty() {
                        open_center(win::panel_rect(), tab_of(&card));
                    } else {
                        win::run_verb("open", &card.link, "");
                    }
                }
                if STATE.with_borrow(|st| st.toasts.is_empty()) {
                    leave(hwnd);
                } else {
                    paint_toasts(hwnd);
                }
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn tab_of(card: &Card) -> usize {
    match card.source.as_str() {
        "Скидки Steam" => 1,
        "Новости игр" => 2,
        _ => 0,
    }
}

// ---------- окно «Уведомления и новости» ----------

pub fn is_open() -> bool {
    CENTER.get() != 0
}

fn shown(s: &State) -> &[Card] {
    match s.tab {
        1 => &s.deals,
        2 => &s.news,
        _ => &s.inbox,
    }
}

pub unsafe fn toggle(anchor: RECT) {
    // клик по той же кнопке сначала закрывает окно потерей фокуса — не открываем заново
    if is_open() || CLOSED.get().is_some_and(|t| t.elapsed().as_millis() < 300) {
        close();
        CLOSED.set(None);
        return;
    }
    let tab = if unread() { 0 } else { 1 };
    open_center(anchor, tab);
}

pub unsafe fn open_center(anchor: RECT, tab: usize) {
    close();
    let hwnd = window("SidebarFeed", Some(center_proc), 0);
    if hwnd.is_null() {
        return;
    }
    CENTER.set(hwnd as isize);
    HOVER.set(None);
    STATE.with_borrow_mut(|s| {
        s.tab = tab;
        s.scroll = 0;
        if tab == 0 {
            s.unread = false;
        }
    });
    if STATE.with_borrow(|s| s.deals.is_empty() && s.news.is_empty()) {
        fetch(false);
    }
    win::redraw();
    SetWindowPos(hwnd, HWND_TOPMOST, anchor.left, anchor.top, 0, 0, SWP_NOSIZE);
    let s = GetDpiForWindow(hwnd) as f32 / 96.0;
    let (x, y, _) = beside(anchor, (view::W * s) as i32, (view::H * s) as i32);
    SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE);
    paint_center();
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
}

pub unsafe fn close() {
    let hwnd = CENTER.get() as HWND;
    if !hwnd.is_null() {
        DestroyWindow(hwnd);
    }
}

unsafe fn paint_center() {
    let hwnd = CENTER.get() as HWND;
    if hwnd.is_null() {
        return;
    }
    let dark = win::is_dark(&win::config());
    let s = GetDpiForWindow(hwnd) as f32 / 96.0;
    STATE.with_borrow(|st| {
        settings::with_fonts(|fonts| {
            let loading = LOADING.load(Ordering::SeqCst);
            win::present(hwnd, &view::center(s, dark, fonts, st.tab, shown(st), st.scroll, HOVER.get(), loading, &st.images));
        });
    });
}

unsafe fn center_under(hwnd: HWND, lp: LPARAM) -> Option<Hit> {
    let s = GetDpiForWindow(hwnd) as f32 / 96.0;
    let x = (lp & 0xffff) as i16 as f32 / s;
    let y = ((lp >> 16) & 0xffff) as i16 as f32 / s;
    STATE.with_borrow(|st| view::hit(x, y, st.tab, st.scroll, shown(st).len()))
}

unsafe extern "system" fn center_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let hit = center_under(hwnd, lp);
            if hit != HOVER.get() {
                HOVER.set(hit);
                paint_center();
            }
            0
        }
        WM_MOUSEWHEEL => {
            let up = (((wp >> 16) & 0xffff) as i16) > 0;
            STATE.with_borrow_mut(|st| {
                let max = shown(st).len().saturating_sub(view::VISIBLE);
                st.scroll = if up { st.scroll.saturating_sub(1) } else { (st.scroll + 1).min(max) };
            });
            paint_center();
            0
        }
        WM_LBUTTONUP => {
            match center_under(hwnd, lp) {
                Some(Hit::Close) => close(),
                Some(Hit::Tab(t)) => {
                    STATE.with_borrow_mut(|st| {
                        st.tab = t;
                        st.scroll = 0;
                        if t == 0 {
                            st.unread = false;
                        }
                    });
                    win::redraw();
                    paint_center();
                }
                Some(Hit::Row(i)) => {
                    let link = STATE.with_borrow(|st| shown(st).get(i).map(|c| c.link.clone()));
                    if let Some(link) = link.filter(|l| !l.is_empty()) {
                        win::run_verb("open", &link, "");
                        close();
                    }
                }
                Some(Hit::Refresh) => {
                    fetch(false);
                    paint_center();
                }
                Some(Hit::Clear) => {
                    STATE.with_borrow_mut(|st| {
                        st.inbox.clear();
                        st.scroll = 0;
                        st.unread = false;
                    });
                    win::redraw();
                    paint_center();
                }
                None => {}
            }
            0
        }
        WM_KEYDOWN if wp as u16 == VK_ESCAPE => {
            close();
            0
        }
        WM_ACTIVATE if wp & 0xffff == WA_INACTIVE as usize => {
            CLOSED.set(Some(Instant::now()));
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            0
        }
        WM_DESTROY => {
            CENTER.set(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
