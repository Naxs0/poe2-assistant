//! The few pages the program reads (prices, guides, official names), with the client that comes with Windows.
use crate::win::{from_wide, pcwstr, wide};
use windows::Win32::Networking::WinHttp::*;

pub struct Reply {
    pub status: u32,
    pub body: Vec<u8>,
}

struct Handle(*mut std::ffi::c_void);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

const AGENT: &str = "poe2-assistant (+https://github.com/Naxs0/poe2-assistant)";
const LIMIT: usize = 15_000_000;

/// Reads a page. An error is a page that could not be reached; any answer of the page itself comes in `status`.
pub fn get(url: &str, seconds: i32) -> Result<Reply, String> {
    let (scheme, rest) = url.split_once("://").ok_or("not a link")?;
    let secure = scheme.eq_ignore_ascii_case("https");
    let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, route) = rest.split_at(cut);
    let route = route.split('#').next().unwrap_or("");
    let route = if route.starts_with('/') { route.to_string() } else { format!("/{route}") };
    let (host, port) = match host.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().map_err(|_| "bad port")?),
        None => (host, if secure { 443 } else { 80 }),
    };
    let fail = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
    let open = |h: *mut std::ffi::c_void, what: &str| if h.is_null() { Err(fail(what)) } else { Ok(Handle(h)) };
    unsafe {
        let session = open(WinHttpOpen(pcwstr(&wide(AGENT)), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0), "open")?;
        let ms = seconds * 1000;
        let _ = WinHttpSetTimeouts(session.0, ms, ms, ms, ms);
        let all = (WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE).to_ne_bytes();
        let _ = WinHttpSetOption(Some(session.0), WINHTTP_OPTION_DECOMPRESSION, Some(&all));
        let place = open(WinHttpConnect(session.0, pcwstr(&wide(host)), port, 0), "connect")?;
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let ask = open(WinHttpOpenRequest(place.0, pcwstr(&wide("GET")), pcwstr(&wide(&route)), None, None, std::ptr::null(), flags), "request")?;
        let accept: Vec<u16> = "Accept: */*\r\n".encode_utf16().collect();
        WinHttpSendRequest(ask.0, Some(&accept), None, 0, 0, 0).map_err(|_| fail("send"))?;
        WinHttpReceiveResponse(ask.0, std::ptr::null_mut()).map_err(|_| fail("receive"))?;
        let mut code = [0u16; 16];
        let mut size = std::mem::size_of_val(&code) as u32;
        WinHttpQueryHeaders(ask.0, WINHTTP_QUERY_STATUS_CODE, None, Some(code.as_mut_ptr().cast()), &mut size, std::ptr::null_mut()).map_err(|_| fail("status"))?;
        let status = from_wide(&code).trim().parse().unwrap_or(0);
        let (mut body, mut part) = (Vec::new(), vec![0u8; 64 * 1024]);
        loop {
            let mut read = 0;
            WinHttpReadData(ask.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read).map_err(|_| fail("read"))?;
            if read == 0 || body.len() >= LIMIT {
                break;
            }
            body.extend_from_slice(&part[..read as usize]);
        }
        body.truncate(LIMIT);
        Ok(Reply { status, body })
    }
}

/// A text as part of an address.
pub fn quote(t: &str) -> String {
    let mut r = String::new();
    for b in t.bytes() {
        match b {
            b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'.' | b'-' | b'~' | b'/' => r.push(b as char),
            _ => r.push_str(&format!("%{b:02X}")),
        }
    }
    r
}
