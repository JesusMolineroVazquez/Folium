//! Las fotos que se pasan a PDF. Un JPEG va tal cual; lo demás lo lee Windows y se guarda como JPEG.
use crate::api::*;
use std::ffi::c_void;
use std::path::Path;
use std::ptr::{null, null_mut};

#[repr(C)]
struct GUID(u32, u16, u16, [u8; 8]);
#[repr(C)]
struct ENTRADA {
    version: u32,
    avisa: *const c_void,
    a: i32,
    b: i32,
}
/// Una sola opción: la calidad.
#[repr(C)]
struct OPCIONES {
    n: usize,
    cual: GUID,
    valores: u32,
    tipo: u32,
    valor: *const u32,
}
#[link(name = "gdiplus")]
extern "system" {
    fn GdiplusStartup(t: *mut usize, e: *const ENTRADA, s: H) -> i32;
    fn GdiplusShutdown(t: usize);
    fn GdipCreateBitmapFromFile(f: *const u16, b: *mut H) -> i32;
    fn GdipCreateBitmapFromScan0(w: i32, h: i32, paso: i32, f: i32, px: *const u8, b: *mut H) -> i32;
    fn GdipGetImageWidth(i: H, w: *mut u32) -> i32;
    fn GdipGetImageHeight(i: H, h: *mut u32) -> i32;
    fn GdipImageGetFrameCount(i: H, d: *const GUID, n: *mut u32) -> i32;
    fn GdipImageSelectActiveFrame(i: H, d: *const GUID, k: u32) -> i32;
    fn GdipGetImageGraphicsContext(i: H, g: *mut H) -> i32;
    fn GdipGraphicsClear(g: H, c: u32) -> i32;
    fn GdipDrawImageRectI(g: H, i: H, x: i32, y: i32, w: i32, h: i32) -> i32;
    fn GdipSaveImageToFile(i: H, f: *const u16, c: *const GUID, o: *const OPCIONES) -> i32;
    fn GdipDeleteGraphics(g: H) -> i32;
    fn GdipDisposeImage(i: H) -> i32;
}
const JPEG: GUID = GUID(0x557CF401, 0x1A04, 0x11D3, [0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E]);
const HOJAS: GUID = GUID(0x7462DC86, 0x6180, 0x4C7E, [0x8E, 0x3F, 0xEE, 0x73, 0x33, 0xA7, 0xA4, 0x83]);
/// Más hojas que estas no tiene ningún fax.
const TOPE: u32 = 500;

/// Las que se sabe leer.
pub const TIPOS: &str = "*.jpg;*.jpeg;*.jpe;*.jfif;*.png;*.bmp;*.gif;*.tif;*.tiff";
pub fn es_foto(r: &Path) -> bool {
    let e = r.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    TIPOS.split(';').any(|t| t[2..] == e)
}
/// Cada foto del fichero en JPEG: un TIFF puede traer varias. Vacío si no se entiende.
pub fn lee(r: &Path) -> Vec<Vec<u8>> {
    match std::fs::read(r) {
        Ok(d) if d.starts_with(&[0xFF, 0xD8]) => vec![d],
        Ok(_) => unsafe { convierte(r) },
        Err(_) => vec![],
    }
}
unsafe fn convierte(r: &Path) -> Vec<Vec<u8>> {
    let mut t = 0;
    if GdiplusStartup(&mut t, &ENTRADA { version: 1, avisa: null(), a: 0, b: 0 }, null_mut()) != 0 {
        return vec![];
    }
    let mut v = vec![];
    let mut i = null_mut();
    if GdipCreateBitmapFromFile(ancho(&r.display().to_string()).as_ptr(), &mut i) == 0 {
        let mut n = 1;
        GdipImageGetFrameCount(i, &HOJAS, &mut n);
        for k in 0..n.clamp(1, TOPE) {
            if n > 1 {
                GdipImageSelectActiveFrame(i, &HOJAS, k);
            }
            v.extend(una(i));
        }
        GdipDisposeImage(i);
    }
    GdiplusShutdown(t);
    v
}
/// La pinta sobre blanco, que un JPEG no tiene transparencias, y la guarda.
unsafe fn una(i: H) -> Option<Vec<u8>> {
    let (mut w, mut h) = (0, 0);
    GdipGetImageWidth(i, &mut w);
    GdipGetImageHeight(i, &mut h);
    if w == 0 || h == 0 || w > 30_000 || h > 30_000 {
        return None;
    }
    let (mut b, mut g) = (null_mut(), null_mut());
    if GdipCreateBitmapFromScan0(w as i32, h as i32, 0, 0x21808, null(), &mut b) != 0 {
        return None;
    }
    let sitio = std::env::temp_dir().join(format!("folium-{}.jpg", std::process::id()));
    let mut bien = GdipGetImageGraphicsContext(b, &mut g) == 0;
    if bien {
        GdipGraphicsClear(g, 0xFFFFFFFF);
        bien = GdipDrawImageRectI(g, i, 0, 0, w as i32, h as i32) == 0;
        GdipDeleteGraphics(g);
        let calidad = 92u32;
        let o = OPCIONES { n: 1, cual: GUID(0x1D5BE4B5, 0xFA4A, 0x452D, [0x9C, 0xDD, 0x5D, 0xB3, 0x51, 0x05, 0xE7, 0xEB]), valores: 1, tipo: 4, valor: &calidad };
        bien = bien && GdipSaveImageToFile(b, ancho(&sitio.display().to_string()).as_ptr(), &JPEG, &o) == 0;
    }
    GdipDisposeImage(b);
    let d = std::fs::read(&sitio).ok().filter(|_| bien);
    let _ = std::fs::remove_file(sitio);
    d
}
