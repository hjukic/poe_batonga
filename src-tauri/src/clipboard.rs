//! Copies text to the system clipboard, for pasting in the game: the vendor regexes the panel
//! shows in town (`copy_text`). Nothing is typed or pasted into the game; the player pastes.
//!
//! Linux: `wl-copy` (wl-clipboard), which also serves the clipboard to XWayland, where the game
//! runs under Proton; the overlay's layer surface never has the keyboard focus a Wayland
//! clipboard owner needs. Windows: the Win32 clipboard.

/// Puts `text` on the clipboard.
#[cfg(target_os = "linux")]
pub fn copy(text: &str) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new("wl-copy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("wl-copy: {error}"))?;
    child.stdin.take().ok_or("wl-copy: no input")?.write_all(text.as_bytes()).map_err(|error| format!("wl-copy: {error}"))?;
    // wl-copy forks a server that holds the text and returns.
    let status = child.wait().map_err(|error| format!("wl-copy: {error}"))?;
    if status.success() { Ok(()) } else { Err(format!("wl-copy: {status}")) }
}

/// Puts `text` on the clipboard.
#[cfg(target_os = "windows")]
pub fn copy(text: &str) -> Result<(), String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    // Another program may hold the clipboard for a moment.
    let mut opened = false;
    for _ in 0..10 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            opened = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if !opened {
        return Err("the clipboard is busy".into());
    }
    let result = unsafe {
        EmptyClipboard();
        let memory = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2);
        if memory.is_null() {
            Err("no memory for the clipboard".to_string())
        } else {
            let target = GlobalLock(memory) as *mut u16;
            if target.is_null() {
                GlobalFree(memory);
                Err("the clipboard's memory could not be locked".to_string())
            } else {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
                GlobalUnlock(memory);
                // Owned by the clipboard once set; freed here only when that failed.
                if SetClipboardData(CF_UNICODETEXT, memory).is_null() {
                    GlobalFree(memory);
                    Err("the clipboard refused the text".to_string())
                } else {
                    Ok(())
                }
            }
        }
    };
    unsafe { CloseClipboard() };
    result
}

/// Puts `text` on the clipboard: not on this system.
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn copy(_text: &str) -> Result<(), String> {
    Err("copying is not supported on this system".into())
}
