use std::{ptr, slice};
use windows_sys::Win32::System::{
    DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
    Memory::{GlobalLock, GlobalSize, GlobalUnlock},
};

const CF_UNICODETEXT: u32 = 13;
const MAX_UTF16_UNITS: usize = 32_768;

pub fn text() -> Option<String> {
    // The clipboard owns the buffer. Copy the text before unlocking it.
    unsafe {
        if OpenClipboard(ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let text = if handle.is_null() {
            None
        } else {
            let size = (GlobalSize(handle) / size_of::<u16>()).min(MAX_UTF16_UNITS);
            let buffer = GlobalLock(handle).cast::<u16>();
            if buffer.is_null() {
                None
            } else {
                let units = slice::from_raw_parts(buffer, size);
                let text = units
                    .iter()
                    .position(|&unit| unit == 0)
                    .and_then(|end| String::from_utf16(&units[..end]).ok());
                GlobalUnlock(handle);
                text
            }
        };
        CloseClipboard();
        text
    }
}
