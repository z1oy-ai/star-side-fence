//! Всё, что берём у оболочки Windows: значки, диалоги, буфер обмена, операции с файлами.
use crate::win::{wide, run_verb};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use tiny_skia::Pixmap;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CF_HDROP: u32 = 15;

fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Значок Windows в картинку.
unsafe fn icon_pixmap(icon: HICON, side: u32) -> Option<Pixmap> {
    let mem = CreateCompatibleDC(null_mut());
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = side as i32;
    bi.bmiHeader.biHeight = -(side as i32);
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    let mut bits = null_mut();
    let bmp = CreateDIBSection(mem, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() {
        DeleteDC(mem);
        return None;
    }
    let old = SelectObject(mem, bmp);
    DrawIconEx(mem, 0, 0, icon, side as i32, side as i32, 0, null_mut(), DI_NORMAL);
    GdiFlush();
    let src = std::slice::from_raw_parts(bits as *const u8, (side * side * 4) as usize);
    let mut pm = Pixmap::new(side, side)?;
    // у старых значков без альфа-канала считаем непрозрачным всё нарисованное
    let flat = src.chunks_exact(4).all(|p| p[3] == 0);
    for (d, s) in pm.data_mut().chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let a = if !flat { s[3] } else if s[..3] != [0, 0, 0] { 255 } else { 0 };
        d.copy_from_slice(&[s[2].min(a), s[1].min(a), s[0].min(a), a]);
    }
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteDC(mem);
    Some(pm)
}

/// Значок, который Windows показывает для этого пути.
pub fn system_icon(path: &str, dir: bool, side: u32) -> Option<Pixmap> {
    unsafe {
        let p = wide(path);
        let mut info: SHFILEINFOW = std::mem::zeroed();
        let attr = if dir { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
        let ok = SHGetFileInfoW(p.as_ptr(), attr, &mut info, size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
        if ok == 0 || info.hIcon.is_null() {
            return None;
        }
        let out = icon_pixmap(info.hIcon, side);
        DestroyIcon(info.hIcon);
        out
    }
}

/// Крупная картинка для кнопки панели из PNG, ICO, EXE или DLL.
pub fn load_image(path: &str) -> Option<Pixmap> {
    if path.to_lowercase().ends_with(".png") {
        return Pixmap::load_png(path).ok();
    }
    unsafe {
        let p = wide(path);
        if p.len() > 260 {
            return None;
        }
        let mut icon: HICON = null_mut();
        let mut id = 0u32;
        let n = PrivateExtractIconsW(p.as_ptr(), 0, 128, 128, &mut icon, &mut id, 1, 0);
        if n == 0 || n == u32::MAX || icon.is_null() {
            return None;
        }
        let out = icon_pixmap(icon, 128);
        DestroyIcon(icon);
        out
    }
}

pub fn pick_file(owner: HWND, images: bool) -> Option<String> {
    let filter: Vec<u16> = if images {
        "Значки и картинки (*.png;*.ico;*.exe)\0*.png;*.ico;*.exe;*.dll\0\0"
    } else {
        "Все файлы\0*.*\0Программы\0*.exe;*.lnk;*.bat\0\0"
    }
    .encode_utf16()
    .collect();
    let mut buf = [0u16; 1024];
    unsafe {
        let mut of: OPENFILENAMEW = std::mem::zeroed();
        of.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        of.hwndOwner = owner;
        of.lpstrFilter = filter.as_ptr();
        of.lpstrFile = buf.as_mut_ptr();
        of.nMaxFile = buf.len() as u32;
        // ярлык добавляем как ярлык, а не то, на что он ссылается
        of.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_NODEREFERENCELINKS;
        (GetOpenFileNameW(&mut of) != 0).then(|| from_wide(&buf))
    }
}

pub fn pick_folder(owner: HWND) -> Option<String> {
    let title = wide("Выберите папку");
    unsafe {
        let mut bi: BROWSEINFOW = std::mem::zeroed();
        bi.hwndOwner = owner;
        bi.lpszTitle = title.as_ptr();
        bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut buf = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr());
        CoTaskMemFree(pidl as *const _);
        (ok != 0).then(|| from_wide(&buf))
    }
}

fn double_null(paths: &[PathBuf]) -> Vec<u16> {
    let mut v = Vec::new();
    for p in paths {
        v.extend(p.to_string_lossy().encode_utf16());
        v.push(0);
    }
    v.push(0);
    v
}

unsafe fn file_op(owner: HWND, func: u32, from: &[PathBuf], to: Option<&Path>, flags: u32) {
    let from = double_null(from);
    let to = to.map(|t| double_null(&[t.to_path_buf()]));
    let mut op: SHFILEOPSTRUCTW = std::mem::zeroed();
    op.hwnd = owner;
    op.wFunc = func;
    op.pFrom = from.as_ptr();
    op.pTo = to.as_ref().map_or(null(), |t| t.as_ptr());
    op.fFlags = flags as u16;
    SHFileOperationW(&mut op);
}

/// Удаление в корзину; если в корзину нельзя, Windows переспросит.
pub fn recycle(owner: HWND, path: &Path) {
    unsafe { file_op(owner, FO_DELETE, &[path.to_path_buf()], None, FOF_ALLOWUNDO | FOF_WANTNUKEWARNING) }
}

/// Копирование или перемещение в папку. Замену файлов Windows спрашивает сама.
pub fn transfer(owner: HWND, from: &[PathBuf], into: &Path, cut: bool) {
    let flags = FOF_ALLOWUNDO | if cut { 0 } else { FOF_RENAMEONCOLLISION };
    unsafe { file_op(owner, if cut { FO_MOVE } else { FO_COPY }, from, Some(into), flags) }
}

unsafe fn global(bytes: &[u8]) -> HANDLE {
    let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
    if !h.is_null() {
        let p = GlobalLock(h);
        if !p.is_null() {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), p as *mut u8, bytes.len());
            GlobalUnlock(h);
        }
    }
    h
}

/// Кладёт файл в буфер так, что его можно вставить и в проводнике.
pub fn clipboard_put(owner: HWND, path: &Path, cut: bool) {
    let mut data = Vec::new();
    data.extend_from_slice(&20u32.to_le_bytes()); // DROPFILES.pFiles
    data.extend_from_slice(&[0u8; 12]); // pt, fNC
    data.extend_from_slice(&1u32.to_le_bytes()); // fWide
    for c in double_null(&[path.to_path_buf()]) {
        data.extend_from_slice(&c.to_le_bytes());
    }
    let effect = wide("Preferred DropEffect");
    unsafe {
        if OpenClipboard(owner) == 0 {
            return;
        }
        EmptyClipboard();
        SetClipboardData(CF_HDROP, global(&data));
        let value: u32 = if cut { 2 } else { 5 };
        SetClipboardData(RegisterClipboardFormatW(effect.as_ptr()), global(&value.to_le_bytes()));
        CloseClipboard();
    }
}

/// Пути из HDROP (буфер обмена или перетаскивание).
pub unsafe fn drop_paths(drop: HDROP) -> Vec<PathBuf> {
    let n = DragQueryFileW(drop, u32::MAX, null_mut(), 0);
    (0..n)
        .map(|i| {
            let mut buf = [0u16; 1024];
            DragQueryFileW(drop, i, buf.as_mut_ptr(), buf.len() as u32);
            PathBuf::from(from_wide(&buf))
        })
        .collect()
}

/// (пути, это «вырезать»)
pub fn clipboard_get(owner: HWND) -> Option<(Vec<PathBuf>, bool)> {
    let effect = wide("Preferred DropEffect");
    unsafe {
        if OpenClipboard(owner) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_HDROP);
        let paths = if h.is_null() { Vec::new() } else { drop_paths(h as HDROP) };
        let e = GetClipboardData(RegisterClipboardFormatW(effect.as_ptr()));
        let mut cut = false;
        if !e.is_null() && GlobalSize(e) >= 4 {
            let p = GlobalLock(e) as *const u32;
            if !p.is_null() {
                cut = p.read_unaligned() & 2 != 0;
                GlobalUnlock(e);
            }
        }
        CloseClipboard();
        (!paths.is_empty()).then_some((paths, cut))
    }
}

pub fn reveal(path: &Path) {
    run_verb("open", "explorer.exe", &format!("/select,\"{}\"", path.display()));
}

/// Текст из буфера обмена.
pub fn clipboard_text(owner: HWND) -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(owner) == 0 {
            return None;
        }
        let h = GetClipboardData(CF_UNICODETEXT);
        let mut out = None;
        if !h.is_null() {
            let p = GlobalLock(h) as *const u16;
            if !p.is_null() {
                let max = GlobalSize(h) / 2;
                let buf = std::slice::from_raw_parts(p, max.min(4096));
                out = Some(from_wide(buf));
                GlobalUnlock(h);
            }
        }
        CloseClipboard();
        out
    }
}

/// Адрес сайта из буфера. Только http и https, без пробелов.
pub fn clipboard_link(owner: HWND) -> Option<String> {
    let text = clipboard_text(owner)?;
    let t = text.trim();
    if t.is_empty() || t.contains(char::is_whitespace) || !t.contains('.') || t.contains('\\') {
        return None;
    }
    if t.starts_with("http://") || t.starts_with("https://") {
        Some(t.to_string())
    } else if t.contains(':') {
        None
    } else {
        Some(format!("https://{t}"))
    }
}

pub fn copy_text(owner: HWND, text: &str) {
    const CF_UNICODETEXT: u32 = 13;
    let bytes: Vec<u8> = wide(text).iter().flat_map(|c| c.to_le_bytes()).collect();
    unsafe {
        if OpenClipboard(owner) != 0 {
            EmptyClipboard();
            SetClipboardData(CF_UNICODETEXT, global(&bytes));
            CloseClipboard();
        }
    }
}

const POPULAR: [&str; 34] = [
    "discord", "steam", "telegram", "whatsapp", "chrome", "firefox", "edge", "yandex", "opera", "brave", "spotify",
    "яндекс музыка", "obs studio", "visual studio code", "intellij", "pycharm", "rustrover", "blockbench", "blender",
    "photoshop", "figma", "epic games", "battle.net", "roblox", "minecraft", "prism", "curseforge", "modrinth",
    "vlc", "zoom", "notion", "obsidian", "word", "excel",
];

fn walk(dir: &std::path::Path, depth: u8, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth < 3 {
                walk(&path, depth + 1, out);
            }
            continue;
        }
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase());
        let Some(name) = path.file_stem().map(|n| n.to_string_lossy().into_owned()) else { continue };
        let low = name.to_lowercase();
        let junk = ["uninstall", "удал", "readme", "help", "wordpad"].iter().any(|w| low.contains(w));
        if ext.as_deref() == Some("lnk") && !junk && POPULAR.iter().any(|p| low.contains(p)) {
            out.push((name, path.to_string_lossy().into_owned()));
        }
    }
}

/// Популярные программы из меню «Пуск» (и Prism Launcher из своей папки).
pub fn find_apps() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for var in ["APPDATA", "ProgramData"] {
        if let Some(base) = std::env::var_os(var) {
            walk(&std::path::Path::new(&base).join("Microsoft/Windows/Start Menu/Programs"), 0, &mut out);
        }
    }
    // сборки лаунчера часто ставятся без ярлыка
    if !out.iter().any(|a| a.0.to_lowercase().contains("prism")) {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            for dir in ["Programs/PrismLauncher", "PrismLauncher"] {
                let exe = std::path::Path::new(&local).join(dir).join("prismlauncher.exe");
                if exe.is_file() {
                    out.push(("Prism Launcher".into(), exe.to_string_lossy().into_owned()));
                    break;
                }
            }
        }
    }
    out.sort_by_key(|a| a.0.to_lowercase());
    out.dedup_by_key(|a| a.0.to_lowercase());
    out.truncate(40);
    out
}
