//! Dejar texto, un fichero o una imagen en el portapapeles.
use crate::api::*;
use std::path::Path;
use std::time::Duration;

pub fn pon(v: H, t: &str) {
    let t: Vec<u8> = t.replace('\n', "\r\n").encode_utf16().filter(|c| *c != 0).chain([0]).flat_map(u16::to_le_bytes).collect();
    deja(v, 13, &t);
}
/// El fichero entero, como cuando se copia desde una carpeta.
pub fn pon_fichero(v: H, r: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    // dónde empiezan los nombres, un punto que no se usa, y que van en UTF-16; detrás, cada nombre con su cero y otro al final
    let mut t = [20u32, 0, 0, 0, 1].map(u32::to_le_bytes).concat();
    t.extend(r.as_os_str().encode_wide().chain([0, 0]).flat_map(u16::to_le_bytes));
    deja(v, 15, &t)
}
/// Una imagen de cuatro bytes por punto, azul primero y de arriba abajo.
pub fn pon_imagen(v: H, w: usize, h: usize, px: &[u8], ppp: f64) -> bool {
    let m = (ppp / 0.0254) as u32;
    let mut t = [40u32, w as u32, h as u32, 1 | 32 << 16, 0, (w * h * 4) as u32, m, m, 0, 0].map(u32::to_le_bytes).concat();
    // van de abajo arriba
    px.chunks_exact(w * 4).rev().for_each(|f| t.extend_from_slice(f));
    deja(v, 8, &t)
}
fn deja(v: H, que: u32, t: &[u8]) -> bool {
    unsafe {
        // otro programa lo puede tener cogido un momento
        if !(0..10).any(|_| {
            let r = OpenClipboard(v) != 0;
            if !r {
                std::thread::sleep(Duration::from_millis(10));
            }
            r
        }) {
            return false;
        }
        EmptyClipboard();
        let mut bien = false;
        let h = GlobalAlloc(2, t.len());
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u8;
            // SAFETY: se han pedido justo esos bytes
            std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len());
            GlobalUnlock(h);
            bien = !SetClipboardData(que, h).is_null();
            if !bien {
                GlobalFree(h);
            }
        }
        CloseClipboard();
        bien
    }
}
