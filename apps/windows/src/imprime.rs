//! Imprimir: se elige la impresora en el diálogo de Windows y cada página se dibuja a la resolución del papel, a franjas y en otro
//! hilo, para no parar la ventana.
use crate::api::*;
use folium_core::hoja::Formato;
use folium_visor::libro::Libro;
use folium_visor::mira::Mira;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Más puntos por pulgada que estos no se notan.
const PPP: i32 = 600;
/// El alto de cada franja, en puntos de la impresora.
const FRANJA: i32 = 512;

/// La página por la que va y cuántas son; nada si no se está imprimiendo.
pub static VA: Mutex<Option<(usize, usize)>> = Mutex::new(None);
static CANCELA: AtomicBool = AtomicBool::new(false);
/// Cómo ha acabado: las páginas que se han mandado, o nada si la impresora no ha querido.
pub static ACABADO: Mutex<Option<Option<usize>>> = Mutex::new(None);
/// Las impresiones que hay en marcha, para no cerrar a medias.
static VIVAS: AtomicUsize = AtomicUsize::new(0);

pub fn en_marcha() -> bool {
    VIVAS.load(Ordering::Acquire) > 0
}
pub fn cancela() {
    CANCELA.store(true, Ordering::Relaxed);
}

/// Pregunta a qué impresora y qué páginas: la tinta con que se dibuja, y desde y hasta cuál. `actual` es la que se está viendo.
pub fn pregunta(v: H, paginas: usize, actual: usize) -> Option<(H, usize, usize)> {
    unsafe {
        let mut d: PRINTDLGW = std::mem::zeroed();
        d.tam = std::mem::size_of::<PRINTDLGW>() as u32;
        d.v = v;
        // que dé con qué dibujar, sin «selección», y que de las copias se ocupe la impresora
        d.opciones = 0x100 | 0x4 | 0x40000;
        let tope = paginas.min(0xFFFF) as u16;
        (d.min, d.max) = (1, tope);
        let aqui = (actual + 1).min(tope as usize) as u16;
        (d.desde, d.hasta, d.copias) = (aqui, aqui, 1);
        let bien = PrintDlgW(&mut d) != 0;
        for h in [d.modo, d.nombres] {
            if !h.is_null() {
                GlobalFree(h);
            }
        }
        if !bien || d.dc.is_null() {
            return None;
        }
        let (a, b) = if d.opciones & 2 != 0 { (d.desde.min(d.hasta), d.desde.max(d.hasta)) } else { (1, 0) };
        Some(if b == 0 { (d.dc, 0, paginas - 1) } else { (d.dc, a.max(1) as usize - 1, (b.max(1) as usize).min(paginas) - 1) })
    }
}

/// Manda las páginas de `a` a `b`. Cada vez que empieza una, y al acabar, llama a `avisa`.
pub fn manda(l: Arc<Libro>, dc: H, nombre: String, a: usize, b: usize, giro: u8, avisa: impl Fn() + Send + 'static) {
    let dc = dc as usize;
    CANCELA.store(false, Ordering::Relaxed);
    VIVAS.fetch_add(1, Ordering::AcqRel);
    *VA.lock().unwrap() = Some((0, b - a + 1));
    std::thread::spawn(move || {
        let dc = dc as H;
        let r = unsafe { imprime(&l, dc, &nombre, a, b, giro, &avisa) };
        unsafe { DeleteDC(dc) };
        *VA.lock().unwrap() = None;
        *ACABADO.lock().unwrap() = Some(r);
        VIVAS.fetch_sub(1, Ordering::AcqRel);
        avisa();
    });
}

unsafe fn imprime(l: &Libro, dc: H, nombre: &str, a: usize, b: usize, giro: u8, avisa: &dyn Fn()) -> Option<usize> {
    let n = ancho(nombre);
    let d = DOCINFOW { tam: std::mem::size_of::<DOCINFOW>() as i32, nombre: n.as_ptr(), salida: std::ptr::null(), tipo: std::ptr::null(), modo: 0 };
    if StartDocW(dc, &d) <= 0 {
        return None;
    }
    let papel = Papel::de(dc);
    for (k, i) in (a..=b).enumerate() {
        *VA.lock().unwrap() = Some((k + 1, b - a + 1));
        avisa();
        if StartPage(dc) <= 0 {
            AbortDoc(dc);
            return None;
        }
        let bien = pagina(l, dc, i, giro, &papel);
        if CANCELA.load(Ordering::Relaxed) {
            AbortDoc(dc);
            return Some(0);
        }
        if !bien || EndPage(dc) <= 0 {
            AbortDoc(dc);
            return None;
        }
    }
    (EndDoc(dc) > 0).then_some(b - a + 1)
}

/// La hoja de papel, en puntos de la impresora: lo que mide, dónde empieza lo que se puede imprimir y cuánto es, y los puntos por
/// pulgada.
struct Papel {
    w: i32,
    h: i32,
    x: i32,
    y: i32,
    util: (i32, i32),
    ppp: (i32, i32),
}
impl Papel {
    unsafe fn de(dc: H) -> Papel {
        let q = |i: i32| GetDeviceCaps(dc, i);
        let util = (q(8).max(1), q(10).max(1));
        Papel { w: q(110).max(util.0), h: q(111).max(util.1), x: q(112), y: q(113), util, ppp: (q(88).max(36), q(90).max(36)) }
    }
}

/// Dónde cae una página de `m` puntos: si cabe, a su tamaño y en el centro del papel; si no, lo más grande que quepa en lo que se
/// puede imprimir. Izquierda, arriba, ancho y alto, contando desde donde se puede imprimir.
fn sitio(m: (f64, f64), p: &Papel) -> (i32, i32, i32, i32) {
    let (w, h) = (m.0 / 72.0 * p.ppp.0 as f64, m.1 / 72.0 * p.ppp.1 as f64);
    let (pw, ph) = (p.w as f64, p.h as f64);
    if w <= pw * 1.01 && h <= ph * 1.01 {
        return (((pw - w) / 2.0).round() as i32 - p.x, ((ph - h) / 2.0).round() as i32 - p.y, w.round().max(1.0) as i32, h.round().max(1.0) as i32);
    }
    // los puntos por pulgada pueden no ser los mismos a lo ancho que a lo alto
    let k = (p.util.0 as f64 / w).min(p.util.1 as f64 / h);
    let (w, h) = ((w * k).floor().max(1.0), (h * k).floor().max(1.0));
    (((p.util.0 as f64 - w) / 2.0) as i32, ((p.util.1 as f64 - h) / 2.0) as i32, w as i32, h as i32)
}

unsafe fn pagina(l: &Libro, dc: H, i: usize, giro: u8, p: &Papel) -> bool {
    let m = l.medidas(i);
    let ve = Mira::nueva(giro, None).medidas(m);
    // tumbada en un papel de pie, o al revés, se gira para que aproveche
    let giro = if (ve.0 > ve.1) != (p.w > p.h) && (ve.0 - ve.1).abs() > 1.0 { giro + 1 } else { giro };
    let mira = Mira::nueva(giro, None);
    let m = mira.medidas(m);
    let (x, y, w, h) = sitio(m, p);
    // las impresoras de muchos puntos los ponen de varios en varios
    let r = (p.ppp.0.max(p.ppp.1) + PPP - 1) / PPP;
    let (x0, x1) = (x.max(0), (x + w).min(p.util.0));
    let (y0, y1) = (y.max(0), (y + h).min(p.util.1));
    if x0 >= x1 {
        return true;
    }
    let bw = ((x1 - x0 + r - 1) / r) as usize;
    let (ex, ey) = (w as f64 / r as f64 / m.0, h as f64 / r as f64 / m.1);
    let mut px = vec![];
    let mut f = y0;
    while f < y1 {
        let alto = (FRANJA * r).min(y1 - f);
        let bh = ((alto + r - 1) / r) as usize;
        px.clear();
        px.resize(bw * bh * 4, 255u8);
        l.dibuja(i, &mira, ex, ey, (x0 - x) as f64 / r as f64, (f - y) as f64 / r as f64, bw, bh, &mut px, bw * 4, Formato::Bgra, Some(&CANCELA), None);
        if CANCELA.load(Ordering::Relaxed) {
            return true;
        }
        if let Some((bits, datos)) = ligera(&px, bw) {
            let mut b = ConPaleta { c: BITMAPINFO { tam: 40, w: bw as i32, h: -(bh as i32), planos: 1, bits, ..Default::default() }, mas: [0; 255] };
            if bits == 8 {
                b.c.usados = 256;
                b.c.colores = [0];
                b.mas = std::array::from_fn(|i| (i as u32 + 1) * 0x10101);
            }
            // -1 es que no ha podido
            if StretchDIBits(dc, x0, f, bw as i32 * r, bh as i32 * r, 0, 0, bw as i32, bh as i32, datos.as_ptr(), &b.c, 0, 0x00CC0020) == -1 {
                return false;
            }
        }
        f += alto;
    }
    true
}
#[repr(C)]
struct ConPaleta {
    c: BITMAPINFO,
    mas: [u32; 255],
}
/// Lo mismo ocupando menos: nada si está en blanco, un byte por punto si no tiene color, y tres si lo tiene. Las filas, de cuatro en
/// cuatro bytes.
fn ligera(px: &[u8], w: usize) -> Option<(u16, Vec<u8>)> {
    let p = px.as_chunks::<4>().0;
    if p.iter().all(|p| p[..3] == [255; 3]) {
        return None;
    }
    let gris = p.iter().all(|p| p[0].abs_diff(p[1]) < 3 && p[1].abs_diff(p[2]) < 3);
    let n = if gris { 1 } else { 3 };
    let paso = (w * n).next_multiple_of(4);
    let mut r = vec![0u8; paso * (p.len() / w)];
    for (s, f) in r.chunks_exact_mut(paso).zip(p.chunks_exact(w)) {
        for (s, p) in s.chunks_exact_mut(n).zip(f) {
            s.copy_from_slice(if gris { &p[1..2] } else { &p[..3] });
        }
    }
    Some((n as u16 * 8, r))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn donde_cae() {
        // un A4 de 600 puntos por pulgada con un margen de 100 que no se imprime
        let p = Papel { w: 4961, h: 7016, x: 100, y: 100, util: (4761, 6816), ppp: (600, 600) };
        assert_eq!(sitio((595.3, 841.9), &p), (-100, -100, 4961, 7016));
        let (x, y, w, h) = sitio((300.0, 300.0), &p);
        assert_eq!((w, h), (2500, 2500));
        assert!((x + 100 + 1250 - 2480).abs() <= 1 && (y + 100 + 1250 - 3508).abs() <= 1);
        // un plano se encoge hasta lo que se puede imprimir
        let (x, y, w, h) = sitio((2384.0, 3370.0), &p);
        assert!(x >= 0 && y >= 0 && w <= 4761 && h <= 6816 && (w == 4761 || h == 6816 || h == 6815));
    }
    #[test]
    fn ocupa_menos() {
        assert!(ligera(&[255; 16], 2).is_none());
        let mut p = [255u8; 24];
        p[..3].fill(10);
        assert_eq!(ligera(&p, 3), Some((8, vec![10, 255, 255, 0, 255, 255, 255, 0])));
        p[2] = 200;
        let (b, v) = ligera(&p, 3).unwrap();
        assert_eq!((b, v.len(), &v[..4]), (24, 24, &[10, 10, 200, 255][..]));
    }
}
