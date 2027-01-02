//! Вход через Google и Steam. Браузер возвращает ответ на 127.0.0.1, пароль программа не видит.
//! Сохраняются только имя, почта и аватарка — никаких токенов.

pub const GOOGLE_ID: &str = "299886238907-605n291ro3k1gf629ai8cstsubhqlpre.apps.googleusercontent.com";
const STEAM_OPENID: &str = "https://steamcommunity.com/openid/login";

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub provider: String,
    pub name: String,
    pub email: String,
}

impl Account {
    pub fn to_text(&self) -> String {
        let one = |s: &str| s.replace(['\r', '\n'], " ");
        format!("{}\n{}\n{}\n", one(&self.provider), one(&self.name), one(&self.email))
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let mut l = text.lines().map(str::to_string);
        let (provider, name) = (l.next()?, l.next()?);
        (!name.is_empty()).then(|| Account { provider, name, email: l.next().unwrap_or_default() })
    }
}

/// Кодирование для адресов и форм.
pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%')
            .then(|| b.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(if b[i] == b'+' { b' ' } else { b[i] });
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn form(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", encode(k), encode(v))).collect::<Vec<_>>().join("&")
}

/// Параметры из первой строки запроса «GET /?a=1&b=2 HTTP/1.1».
pub fn query(request: &str) -> Vec<(String, String)> {
    let path = request.lines().next().unwrap_or("").split(' ').nth(1).unwrap_or("");
    let Some((_, q)) = path.split_once('?') else { return Vec::new() };
    q.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (decode(k), decode(v))).collect()
}

pub fn value<'a>(q: &'a [(String, String)], key: &str) -> &'a str {
    q.iter().find(|p| p.0 == key).map_or("", |p| &p.1)
}

/// base64 для адресов, без «=».
pub fn base64url(data: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for c in data.chunks(3) {
        let n = c.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..=c.len() {
            out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

fn unbase64url(s: &str) -> Option<Vec<u8>> {
    let (mut acc, mut bits, mut out) = (0u32, 0, Vec::new());
    for c in s.bytes().filter(|&c| c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' => 62,
            b'_' => 63,
            _ => return None,
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// Проверочный код PKCE → то, что уходит в адрес.
pub fn challenge(verifier: &str) -> String {
    use sha2::{Digest, Sha256};
    base64url(&Sha256::digest(verifier.as_bytes()))
}

pub fn google_url(redirect: &str, state: &str, verifier: &str) -> String {
    let q = form(&[
        ("client_id", GOOGLE_ID),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", "openid profile email"),
        ("state", state),
        ("code_challenge", &challenge(verifier)),
        ("code_challenge_method", "S256"),
        ("prompt", "select_account"),
    ]);
    format!("https://accounts.google.com/o/oauth2/v2/auth?{q}")
}

/// Разбор ответа Google с токеном. Он получен напрямую от Google по HTTPS,
/// поэтому подпись отдельно не проверяется. Возвращает (аккаунт, адрес аватарки).
pub fn google_account(body: &[u8]) -> Option<(Account, String)> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    let payload = v["id_token"].as_str()?.split('.').nth(1)?;
    let c: serde_json::Value = serde_json::from_slice(&unbase64url(payload)?).ok()?;
    if c["aud"].as_str() != Some(GOOGLE_ID) {
        return None;
    }
    let text = |k: &str| c[k].as_str().unwrap_or("").to_string();
    let email = text("email");
    let name = Some(text("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| email.clone());
    (!name.is_empty()).then(|| (Account { provider: "Google".into(), name, email }, text("picture")))
}

pub fn steam_url(return_to: &str, realm: &str) -> String {
    let any = "http://specs.openid.net/auth/2.0/identifier_select";
    let q = form(&[
        ("openid.ns", "http://specs.openid.net/auth/2.0"),
        ("openid.mode", "checkid_setup"),
        ("openid.return_to", return_to),
        ("openid.realm", realm),
        ("openid.identity", any),
        ("openid.claimed_id", any),
    ]);
    format!("{STEAM_OPENID}?{q}")
}

/// Проверяет ответ Steam до запроса подтверждения: (SteamID, форма для проверки).
pub fn steam_check(q: &[(String, String)], return_to: &str) -> Option<(String, String)> {
    if value(q, "openid.mode") != "id_res"
        || value(q, "openid.return_to") != return_to
        || value(q, "openid.op_endpoint") != STEAM_OPENID
    {
        return None;
    }
    // подпись должна покрывать то, чему мы верим
    let signed: Vec<&str> = value(q, "openid.signed").split(',').collect();
    if !["claimed_id", "return_to", "op_endpoint", "response_nonce"].iter().all(|f| signed.contains(f)) {
        return None;
    }
    let id = value(q, "openid.claimed_id").strip_prefix("https://steamcommunity.com/openid/id/")?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let pairs: Vec<(&str, &str)> = q
        .iter()
        .filter(|p| p.0.starts_with("openid."))
        .map(|p| (p.0.as_str(), if p.0 == "openid.mode" { "check_authentication" } else { p.1.as_str() }))
        .collect();
    Some((id.to_string(), form(&pairs)))
}

/// Ник и аватарка из открытой страницы профиля.
pub fn steam_profile(xml: &str) -> (String, String) {
    let field = |name: &str| {
        let start = xml.find(&format!("<{name}>")).map(|p| p + name.len() + 2);
        let text = start.and_then(|s| xml[s..].find(&format!("</{name}>")).map(|e| &xml[s..s + e])).unwrap_or("");
        let text = text.trim();
        text.strip_prefix("<![CDATA[").and_then(|t| t.strip_suffix("]]>")).unwrap_or(text).to_string()
    };
    let name = Some(field("steamID")).filter(|n| !n.is_empty()).unwrap_or_else(|| "Игрок Steam".into());
    (name, field("avatarMedium"))
}

/// Аватарки берём только с серверов картинок Google и Steam.
pub fn avatar_allowed(host: &str) -> bool {
    host.ends_with(".googleusercontent.com") || host.ends_with(".steamstatic.com")
}

#[cfg(windows)]
pub use imp::{account, login, logout, take, Provider, AVATAR};

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::net;
    use crate::win::{self, data_file};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};
    use windows_sys::Win32::Security::Cryptography::{BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG};

    pub const AVATAR: &str = "sidebar_avatar.png";
    const ACCOUNT: &str = "sidebar_account.txt";

    #[derive(Clone, Copy)]
    pub enum Provider {
        Google,
        Steam,
    }

    type Outcome = Result<(Account, Option<Pixmap>), String>;
    static RESULT: Mutex<Option<Outcome>> = Mutex::new(None);
    /// Растёт с каждой новой попыткой: старая, увидев это, тихо завершается.
    static ATTEMPT: AtomicU32 = AtomicU32::new(0);

    pub fn account() -> Option<Account> {
        Account::from_text(&std::fs::read_to_string(data_file(ACCOUNT)?).ok()?)
    }

    pub fn logout() {
        ATTEMPT.fetch_add(1, Ordering::SeqCst);
        for name in [ACCOUNT, AVATAR] {
            if let Some(f) = data_file(name) {
                let _ = std::fs::remove_file(f);
            }
        }
    }

    /// В потоке окна: сохраняет пришедший результат. Ok — приветствие, Err — причина.
    pub fn take() -> Option<Result<String, String>> {
        let outcome = RESULT.lock().ok()?.take()?;
        Some(outcome.map(|(a, avatar)| {
            logout();
            if let (Some(pm), Some(f)) = (avatar, data_file(AVATAR)) {
                let _ = pm.save_png(f);
            }
            if let Some(f) = data_file(ACCOUNT) {
                let _ = std::fs::write(f, a.to_text());
            }
            format!("Вы вошли через {}: {}", a.provider, a.name)
        }))
    }

    fn random() -> Option<String> {
        let mut b = [0u8; 32];
        let ok = unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), 32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        (ok == 0).then(|| base64url(&b))
    }

    pub fn login(provider: Provider) {
        let mine = ATTEMPT.fetch_add(1, Ordering::SeqCst) + 1;
        std::thread::spawn(move || {
            let outcome = run(provider, mine);
            if ATTEMPT.load(Ordering::SeqCst) != mine {
                return;
            }
            if let Ok(mut r) = RESULT.lock() {
                *r = Some(outcome);
            }
            win::notify_account();
        });
    }

    /// Ждёт, пока браузер вернётся на наш адрес с нужным `state`.
    fn wait(server: &TcpListener, state: &str, mine: u32) -> Result<Vec<(String, String)>, String> {
        let until = Instant::now() + Duration::from_secs(180);
        while Instant::now() < until && ATTEMPT.load(Ordering::SeqCst) == mine {
            let Ok((mut stream, _)) = server.accept() else {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut data = Vec::new();
            let mut buf = [0u8; 4096];
            while !data.windows(4).any(|w| w == b"\r\n\r\n") && data.len() < 16384 {
                match stream.read(&mut buf) {
                    Ok(n) if n > 0 => data.extend_from_slice(&buf[..n]),
                    _ => break,
                }
            }
            let q = query(&String::from_utf8_lossy(&data));
            let ours = value(&q, "state") == state;
            let text = if ours { "Готово! Вернитесь в Star Side Fence, эту вкладку можно закрыть." } else { "Нет такой страницы." };
            let page = format!("<!doctype html><meta charset=utf-8><title>Star Side Fence</title><body style='font:18px Segoe UI;text-align:center;margin-top:20vh'>{text}");
            let head = format!("HTTP/1.1 {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", if ours { "200 OK" } else { "404 Not Found" }, page.len());
            let _ = stream.write_all((head + &page).as_bytes());
            if ours {
                return Ok(q);
            }
        }
        Err("Время входа вышло. Попробуйте ещё раз.".into())
    }

    fn open(url: &str) -> Result<(), String> {
        win::run_verb("open", url, "").then_some(()).ok_or_else(|| "Не удалось открыть браузер.".into())
    }

    fn run(provider: Provider, mine: u32) -> Outcome {
        let secret = option_env!("GOOGLE_CLIENT_SECRET").unwrap_or("");
        if matches!(provider, Provider::Google) && secret.is_empty() {
            return Err("В этой сборке вход через Google не настроен.".into());
        }
        let fail = || "Не получилось войти. Проверьте интернет и попробуйте ещё раз.".to_string();
        let server = TcpListener::bind("127.0.0.1:0").map_err(|_| fail())?;
        server.set_nonblocking(true).map_err(|_| fail())?;
        let redirect = format!("http://127.0.0.1:{}", server.local_addr().map_err(|_| fail())?.port());
        let state = random().ok_or_else(fail)?;
        let (account, picture) = match provider {
            Provider::Google => {
                let verifier = random().ok_or_else(fail)?;
                open(&google_url(&redirect, &state, &verifier))?;
                let q = wait(&server, &state, mine)?;
                let code = value(&q, "code");
                if code.is_empty() {
                    return Err("Вход отменён.".into());
                }
                let body = form(&[
                    ("client_id", GOOGLE_ID),
                    ("client_secret", secret),
                    ("code", code),
                    ("code_verifier", &verifier),
                    ("grant_type", "authorization_code"),
                    ("redirect_uri", &redirect),
                ]);
                let answer = unsafe { net::post("oauth2.googleapis.com", "/token", &body) }.ok_or_else(fail)?;
                google_account(&answer).ok_or_else(fail)?
            }
            Provider::Steam => {
                let return_to = format!("{redirect}/?state={state}");
                open(&steam_url(&return_to, &format!("{redirect}/")))?;
                let q = wait(&server, &state, mine)?;
                let (id, check) = steam_check(&q, &return_to).ok_or("Вход отменён.")?;
                let answer = unsafe { net::post("steamcommunity.com", "/openid/login", &check) }.ok_or_else(fail)?;
                if !String::from_utf8_lossy(&answer).lines().any(|l| l == "is_valid:true") {
                    return Err("Steam не подтвердил вход.".into());
                }
                let xml = unsafe { net::get("steamcommunity.com", &format!("/profiles/{id}/?xml=1"), "") }.unwrap_or_default();
                let (name, picture) = steam_profile(&String::from_utf8_lossy(&xml));
                (Account { provider: "Steam".into(), name, email: String::new() }, picture)
            }
        };
        Ok((account, avatar(&picture)))
    }

    /// Скачивает аватарку и обрезает её по кругу.
    fn avatar(url: &str) -> Option<Pixmap> {
        let (host, path) = crate::feed::image_address(url)?;
        if !avatar_allowed(host) {
            return None;
        }
        let data = unsafe { net::get(host, path, "") }?;
        let picture = Pixmap::decode_png(&data).ok().or_else(|| {
            let (w, h, pixels) = crate::feed::jpeg(&data)?;
            Pixmap::from_vec(pixels, tiny_skia::IntSize::from_wh(w, h)?)
        })?;
        let mut round = Pixmap::new(96, 96)?;
        let mut paint = Paint::default();
        paint.anti_alias = true;
        let k = 96.0 / picture.width().min(picture.height()) as f32;
        paint.shader = tiny_skia::Pattern::new(
            picture.as_ref(),
            tiny_skia::SpreadMode::Pad,
            tiny_skia::FilterQuality::Bicubic,
            1.0,
            Transform::from_scale(k, k),
        );
        round.fill_path(&PathBuilder::from_circle(48.0, 48.0, 48.0)?, &paint, FillRule::Winding, Transform::identity(), None);
        Some(round)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce() {
        // пример из RFC 7636
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1r1wW1gFWFOEjXk"), "ORSQXuokF2ltctu7BEhmdV7T_d5UVUFxzB-nFWu-c2Y");
        assert_eq!(base64url(b"hello"), "aGVsbG8");
        assert_eq!(unbase64url("aGVsbG8").unwrap(), b"hello");
    }

    #[test]
    fn google() {
        let claims = format!(r#"{{"aud":"{GOOGLE_ID}","name":"Аня","email":"a@b.c"}}"#);
        let body = format!(r#"{{"id_token":"x.{}.y"}}"#, base64url(claims.as_bytes()));
        assert_eq!(google_account(body.as_bytes()).unwrap().0.name, "Аня");
        let other = format!(r#"{{"id_token":"x.{}.y"}}"#, base64url(br#"{"aud":"other","name":"z"}"#));
        assert!(google_account(other.as_bytes()).is_none());
    }

    #[test]
    fn steam() {
        let back = "http://127.0.0.1:5/?state=s";
        let line = format!(
            "GET /?{} HTTP/1.1\r\n",
            form(&[
                ("state", "s"),
                ("openid.mode", "id_res"),
                ("openid.return_to", back),
                ("openid.op_endpoint", STEAM_OPENID),
                ("openid.signed", "signed,op_endpoint,claimed_id,return_to,response_nonce"),
                ("openid.claimed_id", "https://steamcommunity.com/openid/id/7656"),
            ])
        );
        let q = query(&line);
        let (id, check) = steam_check(&q, back).unwrap();
        assert_eq!(id, "7656");
        assert!(check.contains("openid.mode=check_authentication") && !check.contains("state=s&"));
        assert!(steam_check(&q, "http://127.0.0.1:6/").is_none());
        assert_eq!(steam_profile("<steamID><![CDATA[Кот]]></steamID>").0, "Кот");
    }

    #[test]
    fn account_file() {
        let a = Account { provider: "Steam".into(), name: "a\nb".into(), email: String::new() };
        assert_eq!(Account::from_text(&a.to_text()).unwrap().name, "a b");
    }
}
