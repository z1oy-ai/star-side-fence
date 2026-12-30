//! Ровные кадры для анимаций: по одному на обновление экрана (вместо неровных таймеров Windows).
//! Окну приходит обычный WM_TIMER с заданным номером; обработав его, оно зовёт `done`.
use std::sync::{Condvar, Mutex, Once};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_TIMER};

struct Entry {
    hwnd: isize,
    id: usize,
    last: Instant,
    pending: bool, // прошлый кадр ещё не нарисован — новый не шлём
}

static LIST: Mutex<Vec<Entry>> = Mutex::new(Vec::new());
static WAKE: Condvar = Condvar::new();
static THREAD: Once = Once::new();

pub fn start(hwnd: HWND, id: usize) {
    THREAD.call_once(|| {
        std::thread::spawn(run);
    });
    let Ok(mut list) = LIST.lock() else { return };
    if !list.iter().any(|e| e.hwnd == hwnd as isize && e.id == id) {
        list.push(Entry { hwnd: hwnd as isize, id, last: Instant::now(), pending: false });
        WAKE.notify_one();
    }
}

pub fn stop(hwnd: HWND, id: usize) {
    if let Ok(mut list) = LIST.lock() {
        list.retain(|e| e.hwnd != hwnd as isize || e.id != id);
    }
}

pub fn done(hwnd: HWND, id: usize) {
    if let Ok(mut list) = LIST.lock() {
        if let Some(e) = list.iter_mut().find(|e| e.hwnd == hwnd as isize && e.id == id) {
            e.pending = false;
        }
    }
}

fn run() {
    loop {
        {
            // пока анимаций нет, поток спит
            let Ok(list) = LIST.lock() else { return };
            if WAKE.wait_while(list, |l| l.is_empty()).is_err() {
                return;
            }
        }
        let before = Instant::now();
        let ok = unsafe { DwmFlush() } >= 0;
        // монитор спит или DWM не ждёт — не крутимся вхолостую
        if !ok || before.elapsed() < Duration::from_millis(2) {
            std::thread::sleep(Duration::from_millis(7));
        }
        let Ok(mut list) = LIST.lock() else { return };
        list.retain_mut(|e| {
            // если окно так и не ответило (скрыто или закрыто), пробуем снова через четверть секунды
            if e.pending && e.last.elapsed() < Duration::from_millis(250) {
                return true;
            }
            e.pending = true;
            e.last = Instant::now();
            unsafe { PostMessageW(e.hwnd as HWND, WM_TIMER, e.id, 0) != 0 }
        });
    }
}
