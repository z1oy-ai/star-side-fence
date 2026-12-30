//! Обновление из релизов GitHub: проверка версии, скачивание установщика, сверка SHA-256.

pub const REPO: &str = "z1oy-ai/star-side-fence";
pub const SETUP: &str = "StarSideFence-Setup.exe";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub path: String, // путь на github.com
    pub sha256: String,
}

fn parts(v: &str) -> Option<[u32; 3]> {
    let mut it = v.trim_start_matches('v').split('.');
    let mut out = [0; 3];
    for x in &mut out {
        *x = it.next()?.parse().ok()?;
    }
    it.next().is_none().then_some(out)
}

pub fn newer(candidate: &str, current: &str) -> bool {
    matches!((parts(candidate), parts(current)), (Some(a), Some(b)) if a > b)
}

/// Разбирает ответ `/releases/latest`. Принимает только установщик из своего репозитория.
pub fn parse(json: &str) -> Option<Release> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let tag = v.get("tag_name")?.as_str()?;
    parts(tag)?;
    let asset = v.get("assets")?.as_array()?.iter().find(|a| a.get("name").and_then(|n| n.as_str()) == Some(SETUP))?;
    let url = asset.get("browser_download_url")?.as_str()?;
    let path = url.strip_prefix("https://github.com")?;
    if !path.starts_with(&format!("/{REPO}/releases/download/")) {
        return None;
    }
    let sha = asset.get("digest")?.as_str()?.strip_prefix("sha256:")?;
    (sha.len() == 64).then(|| Release {
        version: tag.trim_start_matches('v').to_string(),
        path: path.to_string(),
        sha256: sha.to_lowercase(),
    })
}

#[cfg(windows)]
pub use imp::{check, handle};

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::net;
    use crate::win::{self, wide};
    use sha2::{Digest, Sha256};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    enum Outcome {
        Found(Release, bool),
        Latest,
        Failed(&'static str),
        Ready(std::path::PathBuf),
    }

    static RESULT: Mutex<Option<Outcome>> = Mutex::new(None);
    static BUSY: AtomicBool = AtomicBool::new(false);
    static ASKING: AtomicBool = AtomicBool::new(false);
    static SKIPPED: Mutex<String> = Mutex::new(String::new());

    fn finish(outcome: Outcome) {
        if let Ok(mut r) = RESULT.lock() {
            *r = Some(outcome);
        }
        BUSY.store(false, Ordering::SeqCst);
        win::notify_update();
    }

    /// `manual` — спросил сам пользователь: тогда отвечаем и «нового нет».
    pub fn check(manual: bool) {
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::spawn(move || {
            let path = format!("/repos/{REPO}/releases/latest");
            let release = unsafe { net::get("api.github.com", &path, "Accept: application/vnd.github+json") }
                .and_then(|body| parse(&String::from_utf8_lossy(&body)));
            let outcome = match release {
                Some(r) if newer(&r.version, env!("CARGO_PKG_VERSION")) => Outcome::Found(r, manual),
                Some(_) if manual => Outcome::Latest,
                None if manual => Outcome::Failed("Не удалось проверить обновления. Есть ли интернет?"),
                _ => {
                    BUSY.store(false, Ordering::SeqCst);
                    return;
                }
            };
            finish(outcome);
        });
    }

    fn download(r: Release) {
        if BUSY.swap(true, Ordering::SeqCst) {
            return;
        }
        std::thread::spawn(move || {
            let file = std::env::temp_dir().join(format!("StarSideFence-Setup-{}.exe", r.version));
            let outcome = match unsafe { net::get("github.com", &r.path, "") } {
                Some(data) if format!("{:x}", Sha256::digest(&data)) == r.sha256 => match std::fs::write(&file, data) {
                    Ok(()) => Outcome::Ready(file),
                    Err(_) => Outcome::Failed("Не удалось сохранить установщик."),
                },
                Some(_) => Outcome::Failed("Скачанный файл повреждён, обновление отменено."),
                None => Outcome::Failed("Не удалось скачать обновление."),
            };
            finish(outcome);
        });
    }

    /// Без окна-владельца: иначе панель не отвечает, пока вопрос открыт.
    /// Так он ещё и виден на панели задач и выходит вперёд.
    unsafe fn ask(text: &str, flags: u32) -> i32 {
        let flags = flags | MB_TOPMOST | MB_SETFOREGROUND;
        MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide("Star Side Fence").as_ptr(), flags)
    }

    /// Вызывается в потоке окна, когда фоновая работа что-то принесла.
    pub unsafe fn handle() {
        if ASKING.swap(true, Ordering::SeqCst) {
            return;
        }
        let outcome = RESULT.lock().ok().and_then(|mut r| r.take());
        match outcome {
            Some(Outcome::Found(r, manual)) => {
                let skipped = SKIPPED.lock().is_ok_and(|s| *s == r.version);
                if manual || !skipped {
                    let text = format!(
                        "Вышла версия {} (у вас {}).\n\nОбновить сейчас? Windows попросит разрешение, программа перезапустится сама.",
                        r.version,
                        env!("CARGO_PKG_VERSION")
                    );
                    if ask(&text, MB_YESNO | MB_ICONINFORMATION) == IDYES {
                        download(r);
                    } else if let Ok(mut s) = SKIPPED.lock() {
                        *s = r.version;
                    }
                }
            }
            Some(Outcome::Latest) => {
                let text = format!("У вас последняя версия ({}).", env!("CARGO_PKG_VERSION"));
                ask(&text, MB_ICONINFORMATION);
            }
            Some(Outcome::Failed(text)) => {
                ask(text, MB_ICONWARNING);
            }
            // установщик сам попросит права и закроет старую программу
            Some(Outcome::Ready(file)) => {
                if !win::run_verb("open", &file.to_string_lossy(), "/SILENT /SP- /SUPPRESSMSGBOXES /NORESTART") {
                    ask("Не удалось запустить установщик.", MB_ICONWARNING);
                }
            }
            None => {}
        }
        ASKING.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(newer("v0.10.0", "0.9.9"));
        assert!(!newer("0.9.0", "0.9.0"));
        assert!(!newer("abc", "0.1.0"));
    }

    #[test]
    fn release() {
        let json = |url: &str| {
            format!(r#"{{"tag_name":"v1.0.0","assets":[{{"name":"{SETUP}","browser_download_url":"{url}","digest":"sha256:{}"}}]}}"#, "a".repeat(64))
        };
        let good = format!("https://github.com/{REPO}/releases/download/v1.0.0/{SETUP}");
        assert_eq!(parse(&json(&good)).unwrap().version, "1.0.0");
        assert!(parse(&json("https://github.com/other/repo/releases/download/v1/x.exe")).is_none());
        assert!(parse(&json("https://evil.example/x.exe")).is_none());
    }
}
