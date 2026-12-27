//! Список серверов через официальный вход Discord (OAuth2, только право `guilds`).
//! Токен используется один раз и никуда не сохраняется.
use crate::sources::{self, Entry};
use crate::win::{self, wide};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

pub const PORT: u16 = 53682;
pub const REDIRECT: &str = "http://127.0.0.1:53682/";

static STATUS: Mutex<String> = Mutex::new(String::new());
static BUSY: AtomicBool = AtomicBool::new(false);

pub fn status() -> String {
    STATUS.lock().map(|s| s.clone()).unwrap_or_default()
}

fn say(text: &str) {
    if let Ok(mut s) = STATUS.lock() {
        *s = text.to_string();
    }
    win::notify();
}

pub fn client_id() -> Option<String> {
    let id = std::fs::read_to_string(win::data_file("sidebar_discord_app.txt")?).ok()?;
    let id = id.trim();
    valid_id(id).then(|| id.to_string())
}

fn valid_id(id: &str) -> bool {
    (15..=22).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit())
}

pub fn set_client_id(text: &str) -> bool {
    let id = text.trim();
    let Some(file) = win::data_file("sidebar_discord_app.txt") else { return false };
    let ok = valid_id(id) && std::fs::write(file, id).is_ok();
    say(if ok { "Application ID сохранён. Теперь «Подключить»." } else { "В буфере не Application ID (это число из 17–20 цифр)." });
    ok
}

pub fn connect() {
    let Some(id) = client_id() else {
        say("Сначала вставьте Application ID.");
        return;
    };
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let Ok(listener) = TcpListener::bind(("127.0.0.1", PORT)) else {
        BUSY.store(false, Ordering::SeqCst);
        say("Порт 53682 занят другой программой.");
        return;
    };
    // случайное значение, чтобы принять ответ только на наш запрос
    let state = {
        use std::hash::{BuildHasher, Hasher};
        let random = || std::collections::hash_map::RandomState::new().build_hasher().finish();
        format!("{:016x}{:016x}", random(), random())
    };
    let url = format!(
        "https://discord.com/oauth2/authorize?response_type=token&client_id={id}&scope=guilds&state={state}&redirect_uri=http%3A%2F%2F127.0.0.1%3A{PORT}%2F"
    );
    say("Подтвердите доступ в открывшемся браузере…");
    win::run_verb("open", &url, "");
    std::thread::spawn(move || {
        let result = wait_token(&listener, &state).ok_or("Ответ от Discord не пришёл.").and_then(|t| fetch(&t));
        match result {
            Ok(n) => say(&format!("Готово: серверов — {n}.")),
            Err(e) => say(e),
        }
        BUSY.store(false, Ordering::SeqCst);
    });
}

fn request(stream: &mut TcpStream) -> Option<(String, String)> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    let mut data = Vec::new();
    let mut buf = [0u8; 1024];
    while data.len() < 8192 {
        let n = stream.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&data);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let len = head
                .lines()
                .filter_map(|l| l.split_once(':'))
                .find(|h| h.0.eq_ignore_ascii_case("content-length"))
                .and_then(|h| h.1.trim().parse::<usize>().ok())
                .unwrap_or(0);
            if body.len() >= len {
                return Some((head.to_string(), body.to_string()));
            }
        }
    }
    None
}

fn wait_token(listener: &TcpListener, state: &str) -> Option<String> {
    const PAGE: &str = "<!doctype html><meta charset=utf-8><title>Star Side Fence</title>\
<body style='font:18px Segoe UI;background:#1e1d23;color:#eee;text-align:center;padding-top:20vh'><p id=m>Подключаю…</p>\
<script>var h=location.hash.slice(1);history.replaceState(null,'','/');\
fetch('/token',{method:'POST',body:h}).then(r=>{document.getElementById('m').textContent=r.ok?'Готово, вкладку можно закрыть.':'Не получилось, попробуйте ещё раз.'})</script>";
    listener.set_nonblocking(true).ok()?;
    let until = Instant::now() + Duration::from_secs(180);
    while Instant::now() < until {
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        let Some((head, body)) = request(&mut stream) else { continue };
        let host = format!("Host: 127.0.0.1:{PORT}");
        if !head.lines().any(|l| l.eq_ignore_ascii_case(&host)) {
            continue;
        }
        let token = head.starts_with("POST /token ").then(|| sources::token(&body, state)).flatten();
        let (code, page) = match (&token, head.starts_with("GET ")) {
            (Some(_), _) => ("200 OK", ""),
            (None, true) => ("200 OK", PAGE),
            _ => ("400 Bad Request", ""),
        };
        let answer = format!(
            "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}",
            page.len()
        );
        let _ = stream.write_all(answer.as_bytes());
        if token.is_some() {
            return token;
        }
    }
    None
}

/// HTTPS GET. Сертификат сервера проверяет сама Windows.
pub unsafe fn get(host: &str, path: &str, headers: &str) -> Option<Vec<u8>> {
    let agent = wide("StarSideFence (https://github.com/z1oy-ai/star-side-fence, 0.7)");
    let session = WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
    if session.is_null() {
        return None;
    }
    let (host, path, verb) = (wide(host), wide(path), wide("GET"));
    let connect = WinHttpConnect(session, host.as_ptr(), 443, 0);
    let req = if connect.is_null() {
        null_mut()
    } else {
        WinHttpOpenRequest(connect, verb.as_ptr(), path.as_ptr(), null(), null(), null(), WINHTTP_FLAG_SECURE)
    };
    let mut out = None;
    if !req.is_null() {
        let h = wide(headers);
        let (hp, hl) = if headers.is_empty() { (null(), 0) } else { (h.as_ptr(), u32::MAX) };
        if WinHttpSendRequest(req, hp, hl, null(), 0, 0, 0) != 0 && WinHttpReceiveResponse(req, null_mut()) != 0 {
            let (mut status, mut size) = (0u32, 4u32);
            WinHttpQueryHeaders(
                req, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, null(),
                &mut status as *mut u32 as *mut _, &mut size, null_mut(),
            );
            let mut body = Vec::new();
            let mut buf = [0u8; 8192];
            let mut read = 0u32;
            while status == 200 && WinHttpReadData(req, buf.as_mut_ptr() as *mut _, buf.len() as u32, &mut read) != 0 {
                if read == 0 {
                    out = Some(body);
                    break;
                }
                body.extend_from_slice(&buf[..read as usize]);
                if body.len() > 64 << 20 {
                    break;
                }
            }
        }
        WinHttpCloseHandle(req);
    }
    if !connect.is_null() {
        WinHttpCloseHandle(connect);
    }
    WinHttpCloseHandle(session);
    out
}

fn fetch(token: &str) -> Result<usize, &'static str> {
    let auth = format!("Authorization: Bearer {token}");
    let body = unsafe { get("discord.com", "/api/v10/users/@me/guilds", &auth) }.ok_or("Discord не отдал список серверов.")?;
    let guilds = sources::parse_guilds(&String::from_utf8_lossy(&body)).ok_or("Непонятный ответ Discord.")?;
    let dir = win::data_file("sidebar_cache").ok_or("Нет папки APPDATA.")?.join("discord");
    std::fs::create_dir_all(&dir).map_err(|_| "Не удалось создать папку для значков.")?;
    say("Скачиваю значки серверов…");
    let list: Vec<Entry> = guilds
        .into_iter()
        .map(|(id, name, hash)| {
            let icon = hash
                .and_then(|h| unsafe { get("cdn.discordapp.com", &format!("/icons/{id}/{h}.png?size=128"), "") })
                .and_then(|png| {
                    let file = dir.join(format!("{id}.png"));
                    std::fs::write(&file, png).ok()?;
                    Some(file.to_string_lossy().into_owned())
                })
                .unwrap_or_default();
            Entry { id, name, icon }
        })
        .collect();
    let file = win::data_file("sidebar_discord.tsv").ok_or("Нет папки APPDATA.")?;
    std::fs::write(file, sources::to_text(&list)).map_err(|_| "Не удалось сохранить список.")?;
    Ok(list.len())
}

/// Обновляет окна после смены списка.
pub fn post(hwnd: windows_sys::Win32::Foundation::HWND, msg: u32) {
    unsafe {
        PostMessageW(hwnd, msg, 0, 0);
    }
}
