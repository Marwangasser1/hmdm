use windows::Win32::Foundation::{HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, IsClipboardFormatAvailable,
    OpenClipboard,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

/// Win32 `CF_UNICODETEXT` clipboard format identifier (`<winuser.h>`).
const CF_UNICODETEXT: u32 = 13;

/// Hard upper bound on clipboard UTF-16 bytes read (512 KiB = 256 KiB UTF-16 code units).
const MAX_CLIPBOARD_UTF16_BYTES: usize = 512 * 1024;

struct ClipboardOpenGuard;

impl Drop for ClipboardOpenGuard {
    fn drop(&mut self) {
        // SAFETY: Guard is constructed only after `OpenClipboard` succeeds.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

struct GlobalLockGuard {
    handle: HGLOBAL,
}

impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        // SAFETY: Guard is constructed only after `GlobalLock` returns a non-null pointer.
        unsafe {
            let _ = GlobalUnlock(self.handle);
        }
    }
}

/// Returns the current Win32 clipboard sequence number without opening the clipboard.
pub fn clipboard_sequence_number() -> u32 {
    // SAFETY: `GetClipboardSequenceNumber` is a thread-safe Win32 query with no preconditions.
    unsafe { GetClipboardSequenceNumber() }
}

/// Safely reads UTF-16 text (`CF_UNICODETEXT`) from the Windows clipboard.
///
/// Returns `None` gracefully if the clipboard is busy/locked by another process,
/// contains non-text data, is empty, or exceeds the safety byte cap. Never panics.
pub fn read_clipboard_unicode_text() -> Option<String> {
    // SAFETY: All Win32 clipboard & global memory calls are checked for errors and
    // paired with RAII drop guards (`ClipboardOpenGuard`, `GlobalLockGuard`).
    unsafe {
        if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
            return None;
        }
        if OpenClipboard(HWND::default()).is_err() {
            return None;
        }
        let _open_guard = ClipboardOpenGuard;

        let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
        if handle.0.is_null() {
            return None;
        }

        let hglobal = HGLOBAL(handle.0);
        let byte_len = GlobalSize(hglobal);
        if byte_len < 2 || byte_len > MAX_CLIPBOARD_UTF16_BYTES {
            return None;
        }

        let ptr = GlobalLock(hglobal);
        if ptr.is_null() {
            return None;
        }
        let _lock_guard = GlobalLockGuard { handle: hglobal };

        let max_units = byte_len / std::mem::size_of::<u16>();
        let slice = std::slice::from_raw_parts(ptr.cast::<u16>(), max_units);
        decode_utf16_clipboard_slice(slice)
    }
}

fn decode_utf16_clipboard_slice(units: &[u16]) -> Option<String> {
    if units.is_empty() {
        return None;
    }
    let nul_pos = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    if nul_pos == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&units[..nul_pos]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_utf16_stops_at_first_nul_and_supports_arabic() {
        let mut units: Vec<u16> = "https://example.com/ملف.zip".encode_utf16().collect();
        units.push(0);
        units.extend("trailing-garbage".encode_utf16());

        let decoded = decode_utf16_clipboard_slice(&units);
        assert_eq!(decoded.as_deref(), Some("https://example.com/ملف.zip"));
    }

    #[test]
    fn decode_utf16_handles_empty_and_unterminated_buffers() {
        assert_eq!(decode_utf16_clipboard_slice(&[]), None);
        assert_eq!(decode_utf16_clipboard_slice(&[0]), None);

        let no_nul: Vec<u16> = "https://example.com/a.mp4".encode_utf16().collect();
        assert_eq!(
            decode_utf16_clipboard_slice(&no_nul).as_deref(),
            Some("https://example.com/a.mp4")
        );
    }

    #[test]
    fn clipboard_sequence_number_does_not_panic() {
        let _seq = clipboard_sequence_number();
    }
}
