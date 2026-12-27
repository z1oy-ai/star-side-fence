//! Значок в трее: показать/спрятать панель, настройки, выход.
use crate::win::wide;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{LoadIconW, RegisterWindowMessageW, WM_APP};

pub const WM_TRAY: u32 = WM_APP + 3;

unsafe fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = std::mem::zeroed();
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d
}

pub unsafe fn add(hwnd: HWND) {
    let mut d = data(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = LoadIconW(GetModuleHandleW(std::ptr::null()), std::ptr::without_provenance(1));
    let tip = wide("Star Side Fence");
    d.szTip[..tip.len()].copy_from_slice(&tip);
    Shell_NotifyIconW(NIM_ADD, &d);
}

pub unsafe fn remove(hwnd: HWND) {
    Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
}

/// Сообщение о перезапуске проводника: значок надо добавить заново.
pub unsafe fn restarted() -> u32 {
    RegisterWindowMessageW(wide("TaskbarCreated").as_ptr())
}
