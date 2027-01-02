//! Простые HTTPS-запросы средствами Windows.
use crate::win::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinHttp::*;

/// HTTPS GET. Сертификат сервера проверяет сама Windows.
pub unsafe fn get(host: &str, path: &str, headers: &str) -> Option<Vec<u8>> {
    request("GET", host, path, headers, "")
}

/// HTTPS POST с обычной формой.
pub unsafe fn post(host: &str, path: &str, form: &str) -> Option<Vec<u8>> {
    request("POST", host, path, "Content-Type: application/x-www-form-urlencoded", form)
}

unsafe fn request(verb: &str, host: &str, path: &str, headers: &str, body_out: &str) -> Option<Vec<u8>> {
    let agent = wide("StarSideFence (https://github.com/z1oy-ai/star-side-fence, 1.0)");
    let session = WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, null(), null(), 0);
    if session.is_null() {
        return None;
    }
    let (host, path, verb) = (wide(host), wide(path), wide(verb));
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
        if WinHttpSendRequest(req, hp, hl, body_out.as_ptr() as *const _, body_out.len() as u32, body_out.len() as u32, 0) != 0 && WinHttpReceiveResponse(req, null_mut()) != 0 {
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
