//! Готовые действия: (ключ, название, значок из набора).
pub const ACTIONS: [(&str, &str, usize); 18] = [
    ("app_settings", "Настройки панели", 7),
    ("account", "Профиль", 4),
    ("claude", "Чат Claude", crate::glyphs::AI_CHAT),
    ("feed", "Уведомления и новости", 17),
    ("desktop", "Рабочий стол", 20),
    ("screenshot", "Скриншот", 12),
    ("clipboard", "Буфер обмена", 22),
    ("play", "Пауза / пуск", 18),
    ("next", "Следующий трек", 8),
    ("prev", "Прошлый трек", 8),
    ("mute", "Без звука", 17),
    ("settings", "Параметры", 7),
    ("downloads", "Загрузки", 10),
    ("trash", "Корзина", 13),
    ("lock", "Блокировка", 4),
    ("sleep", "Сон", 21),
    ("restart", "Перезагрузка", 21),
    ("shutdown", "Выключить", 21),
];

pub fn find(id: &str) -> Option<&'static (&'static str, &'static str, usize)> {
    ACTIONS.iter().find(|a| a.0 == id)
}

#[cfg(windows)]
pub fn run(id: &str) {
    use crate::win::{run_verb, wide};
    use windows_sys::Win32::System::Power::SetSuspendState;
    use windows_sys::Win32::System::Shutdown::LockWorkStation;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    fn keys(list: &[u16]) {
        let one = |vk: u16, flags: u32| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
        };
        let mut v: Vec<INPUT> = list.iter().map(|&k| one(k, 0)).collect();
        v.extend(list.iter().rev().map(|&k| one(k, KEYEVENTF_KEYUP)));
        unsafe { SendInput(v.len() as u32, v.as_ptr(), size_of::<INPUT>() as i32) };
    }
    // выключение — только после подтверждения
    fn sure(question: &str) -> bool {
        let (q, t) = (wide(question), wide("Star Side Fence"));
        let flags = MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_TOPMOST;
        unsafe { MessageBoxW(std::ptr::null_mut(), q.as_ptr(), t.as_ptr(), flags) == IDYES }
    }
    let open = |target: &str, args: &str| {
        run_verb("open", target, args);
    };
    match id {
        "desktop" => keys(&[VK_LWIN, 0x44]),
        "clipboard" => keys(&[VK_LWIN, 0x56]),
        "screenshot" => open("ms-screenclip:", ""),
        "play" => keys(&[VK_MEDIA_PLAY_PAUSE]),
        "next" => keys(&[VK_MEDIA_NEXT_TRACK]),
        "prev" => keys(&[VK_MEDIA_PREV_TRACK]),
        "mute" => keys(&[VK_VOLUME_MUTE]),
        "settings" => open("ms-settings:", ""),
        "downloads" => open("explorer.exe", "shell:Downloads"),
        "trash" => open("explorer.exe", "shell:RecycleBinFolder"),
        "lock" => unsafe {
            LockWorkStation();
        },
        "sleep" => unsafe {
            SetSuspendState(false, false, false);
        },
        "restart" if sure("Перезагрузить компьютер?") => open("shutdown.exe", "/r /t 0"),
        "shutdown" if sure("Выключить компьютер?") => open("shutdown.exe", "/s /t 0"),
        _ => {}
    }
}
