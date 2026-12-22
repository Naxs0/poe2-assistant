//! Small pieces of Windows used in several places.
use std::path::PathBuf;
use windows::Win32::Foundation::{HANDLE, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Shell::{CSIDL_PERSONAL, SHGFP_TYPE_CURRENT, SHGetFolderPathW};
use windows::core::PCWSTR;

pub fn wide(t: &str) -> Vec<u16> {
    t.encode_utf16().chain([0]).collect()
}

pub fn from_wide(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

/// The user's Documents folder, wherever it is.
pub fn documents() -> PathBuf {
    let mut b = [0u16; 260];
    let _ = unsafe { SHGetFolderPathW(None, CSIDL_PERSONAL as i32, None, SHGFP_TYPE_CURRENT.0 as u32, &mut b) };
    PathBuf::from(from_wide(&b))
}

const UNICODE_TEXT: u32 = 13;

/// The copied text, Some("") if it is not a text, or None if another program is using the clipboard.
pub fn clipboard(owner: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let mut t = String::new();
        if let Ok(h) = GetClipboardData(UNICODE_TEXT) {
            let h = windows::Win32::Foundation::HGLOBAL(h.0);
            let p = GlobalLock(h) as *const u16;
            if !p.is_null() {
                t = from_wide(std::slice::from_raw_parts(p, (GlobalSize(h) / 2).min(20_000)));
                let _ = GlobalUnlock(h);
            }
        }
        let _ = CloseClipboard();
        Some(t)
    }
}

/// Leaves a text in the clipboard, to paste it in the search box of the passive tree.
pub fn copy(text: &str) -> bool {
    let b = wide(text);
    for _ in 0..10 {
        unsafe {
            if OpenClipboard(None).is_ok() {
                let mut ok = false;
                if let Ok(h) = GlobalAlloc(GMEM_MOVEABLE, b.len() * 2) {
                    let p = GlobalLock(h) as *mut u16;
                    if !p.is_null() {
                        std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
                        let _ = GlobalUnlock(h);
                        let _ = EmptyClipboard();
                        ok = SetClipboardData(UNICODE_TEXT, Some(HANDLE(h.0))).is_ok();
                    }
                }
                let _ = CloseClipboard();
                return ok;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    false
}

/// Gives Windows back the memory of a program that is resting. It comes back by itself when it is needed: waking up takes 15-25 ms more.
pub fn rest(program: Option<&std::process::Child>) {
    use std::os::windows::io::AsRawHandle;
    let h = program.map(|p| HANDLE(p.as_raw_handle())).unwrap_or_else(|| unsafe { GetCurrentProcess() });
    let _ = unsafe { SetProcessWorkingSetSize(h, usize::MAX, usize::MAX) };
}

/// Without use for this long, a program is resting.
pub const REST: std::time::Duration = std::time::Duration::from_secs(10);

pub fn pcwstr(b: &[u16]) -> PCWSTR {
    PCWSTR(b.as_ptr())
}
