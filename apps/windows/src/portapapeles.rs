//! Dejar texto en el portapapeles.
use crate::api::*;
use std::time::Duration;

pub fn pon(v: H, t: &str) {
    let t: Vec<u16> = t.replace('\n', "\r\n").encode_utf16().filter(|c| *c != 0).chain([0]).collect();
    unsafe {
        // otro programa lo puede tener cogido un momento
        if !(0..10).any(|_| {
            let r = OpenClipboard(v) != 0;
            if !r {
                std::thread::sleep(Duration::from_millis(10));
            }
            r
        }) {
            return;
        }
        EmptyClipboard();
        let h = GlobalAlloc(2, t.len() * 2);
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u16;
            // SAFETY: se han pedido justo esos bytes
            std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len());
            GlobalUnlock(h);
            if SetClipboardData(13, h).is_null() {
                GlobalFree(h);
            }
        }
        CloseClipboard();
    }
}
