//! Lo que se ve sin ningún documento abierto: los últimos, con su portada y por dónde iba cada uno.
use crate::api::*;
use crate::idioma::{di, t};
use crate::recientes::{carpeta, Recientes};
use folium_core::hoja::Formato;
use folium_visor::libro::Libro;
use folium_visor::mira::Mira;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

/// Cuántos se enseñan, como mucho.
pub const CUANTOS: usize = 12;
/// Medidas sin escalar: el hueco de la portada, lo que va debajo y lo que se deja entre fichas.
const ANCHO: f64 = 150.0;
const ALTO: f64 = 196.0;
const PIE: f64 = 62.0;
const AIRE: f64 = 22.0;
const TITULO: f64 = 84.0;
/// El lado mayor de las portadas que se guardan.
const LADO: f64 = 420.0;

pub struct Portada {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

#[derive(Default)]
pub struct Inicio {
    portadas: HashMap<PathBuf, Option<Portada>>,
    /// La ficha que tiene el ratón encima.
    pub encima: Option<usize>,
}

/// Dónde se guarda la portada de un documento.
fn sitio(r: &Path) -> Option<PathBuf> {
    // FNV-1a: no cambia de una versión a otra
    let h = r.to_string_lossy().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    Some(carpeta()?.join("portadas").join(format!("{h:016x}.px")))
}
pub fn olvida_portada(r: &Path) {
    if let Some(s) = sitio(r) {
        let _ = std::fs::remove_file(s);
    }
}
/// Dibuja la primera página y la guarda, si no lo está ya. Tarda lo que tarde la página.
pub fn guarda_portada(l: &Libro, r: &Path) {
    let Some(s) = sitio(r) else { return };
    let cuando = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if cuando(&s).is_some_and(|a| cuando(r).is_none_or(|b| a >= b)) {
        return;
    }
    let (w, h) = l.medidas(0);
    let k = LADO / w.max(h);
    let (pw, ph) = (((w * k) as usize).max(1), ((h * k) as usize).max(1));
    let mut px = vec![255u8; pw * ph * 3];
    if !l.dibuja(0, &Mira::default(), pw as f64 / w, ph as f64 / h, 0.0, 0.0, pw, ph, &mut px, pw * 3, Formato::Rgb, None, None) {
        return;
    }
    let mut d = [pw as u32, ph as u32].map(|v| v.to_le_bytes()).concat();
    d.append(&mut px);
    let _ = std::fs::create_dir_all(s.parent().unwrap());
    let n = s.with_extension("nuevo");
    if std::fs::write(&n, d).is_ok() {
        let _ = std::fs::rename(&n, &s);
    }
}
fn lee(r: &Path) -> Option<Portada> {
    let d = std::fs::read(sitio(r)?).ok()?;
    let n = |i: usize| Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize);
    let (w, h) = (n(0)?, n(4)?);
    let vale = (1..=2000).contains(&w) && (1..=2000).contains(&h) && d.len() == 8 + w * h * 3;
    vale.then(|| Portada { w, h, px: d[8..].to_vec() })
}

/// La ficha `i`, en píxeles: la portada entera con su pie.
fn ficha(i: usize, k: f64, w: i32) -> RECT {
    let e = |x: f64| (x * k) as i32;
    let n = columnas(k, w) as i32;
    let paso = e(ANCHO + AIRE);
    let x0 = ((w - n * paso + e(AIRE)) / 2).max(e(AIRE) / 2) + i as i32 % n * paso;
    let y0 = e(TITULO) + i as i32 / n * e(ALTO + PIE + AIRE);
    RECT { x0, y0, x1: x0 + e(ANCHO), y1: y0 + e(ALTO + PIE) }
}
fn columnas(k: f64, w: i32) -> usize {
    ((w as f64 / k - AIRE) / (ANCHO + AIRE)).clamp(1.0, 6.0) as usize
}

impl Inicio {
    /// Hay portadas nuevas.
    pub fn olvida(&mut self) {
        self.portadas.clear();
        self.encima = None;
    }
    /// La ficha que hay en un punto.
    pub fn en(&self, rec: &Recientes, k: f64, w: i32, x: i32, y: i32) -> Option<usize> {
        (0..rec.v.len().min(CUANTOS)).find(|i| {
            let r = ficha(*i, k, w);
            (r.x0..r.x1).contains(&x) && (r.y0..r.y1).contains(&y)
        })
    }
    /// Lo pinta en una imagen de `w`×`h` que ya tiene su fondo.
    pub fn pinta(&mut self, dc: H, px: &mut [u32], (w, h): (usize, usize), rec: &Recientes, k: f64, noche: bool) {
        let e = |x: f64| (x * k).round() as i32;
        let (papel, borde, letra, floja) = if noche { (0x2A2C2E, 0x3A3D40, 0xF0F0F0, 0xA8A8A8) } else { (0xFFFFFF, 0xD4D6DA, 0x202020, 0x6A6A6A) };
        let n = rec.v.len().min(CUANTOS);
        for (i, u) in rec.v.iter().take(n).enumerate() {
            let r = ficha(i, k, w as i32);
            let caja = RECT { y1: r.y0 + e(ALTO), ..r };
            let g = if self.encima == Some(i) { e(3.0).max(2) } else { 1 };
            let fuera = RECT { x0: caja.x0 - g, y0: caja.y0 - g, x1: caja.x1 + g, y1: caja.y1 + g };
            llena(px, w, h, &fuera, if self.encima == Some(i) { 0x2F8F7B } else { borde });
            llena(px, w, h, &caja, papel);
            if let Some(p) = self.portadas.entry(u.ruta.clone()).or_insert_with(|| lee(&u.ruta)) {
                estira(px, w, h, &caja, p);
            }
        }
        unsafe {
            GdiFlush();
            SetBkMode(dc, 1);
            let pon = |t: &str, px: f64, peso: i32, color: u32, mut r: RECT, como: u32| {
                let f = CreateFontW(-e(px), 0, 0, 0, peso, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
                let viejo = SelectObject(dc, f);
                SetTextColor(dc, color);
                DrawTextW(dc, ancho(t).as_ptr(), -1, &mut r, como);
                SelectObject(dc, viejo);
                DeleteObject(f);
            };
            let x0 = ficha(0, k, w as i32).x0;
            pon(t("Seguir leyendo"), 26.0, 600, letra, RECT { x0, y0: e(18.0), x1: w as i32, y1: e(52.0) }, 0x824);
            pon(t("O arrastra aquí un PDF, o ábrelo con Ctrl+O"), 13.0, 400, floja, RECT { x0, y0: e(50.0), x1: w as i32, y1: e(70.0) }, 0x824);
            for (i, u) in rec.v.iter().take(n).enumerate() {
                let r = ficha(i, k, w as i32);
                if r.y0 > h as i32 {
                    break;
                }
                let y = r.y0 + e(ALTO + 7.0);
                let nombre = u.ruta.file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                // en una línea y, si no cabe, con puntos
                pon(&nombre, 13.5, 600, letra, RECT { y0: y, y1: y + e(20.0), ..r }, 0x8824);
                let t = if u.paginas > 0 { di("Página {} de {}", &[&(u.leyendo + 1), &u.paginas]) } else { di("Página {}", &[&(u.leyendo + 1)]) };
                pon(&t, 12.5, 400, floja, RECT { y0: y + e(20.0), y1: y + e(38.0), ..r }, 0x8824);
                if u.paginas > 1 {
                    let y = y + e(44.0);
                    let raya = |x1: i32, c: u32| {
                        let p = CreateSolidBrush(c);
                        FillRect(dc, &RECT { x0: r.x0, y0: y, x1, y1: y + e(3.0) }, p);
                        DeleteObject(p);
                    };
                    raya(r.x1, if noche { 0x3A3634 } else { 0xDCD8D6 });
                    raya(r.x0 + ((r.x1 - r.x0) as f64 * (u.leyendo as f64 / (u.paginas - 1) as f64).min(1.0)) as i32, 0x7B8F2F);
                }
            }
        }
    }
}

fn llena(px: &mut [u32], w: usize, h: usize, r: &RECT, c: u32) {
    let (x0, x1) = (r.x0.clamp(0, w as i32) as usize, r.x1.clamp(0, w as i32) as usize);
    for y in r.y0.clamp(0, h as i32) as usize..r.y1.clamp(0, h as i32) as usize {
        if x0 < x1 {
            px[y * w..][x0..x1].fill(c);
        }
    }
}
/// La portada, a lo ancho de la caja y desde arriba, o entera si es apaisada. Cada píxel, la media de los que le tocan.
fn estira(px: &mut [u32], w: usize, h: usize, c: &RECT, p: &Portada) {
    let (cw, ch) = ((c.x1 - c.x0) as f64, (c.y1 - c.y0) as f64);
    let k = cw / p.w as f64;
    let y0 = c.y0 + ((ch - p.h as f64 * k).max(0.0) / 2.0) as i32;
    let y1 = (y0 + (p.h as f64 * k) as i32).min(c.y1).min(h as i32);
    for y in y0.max(0)..y1 {
        let a = (((y - y0) as f64 / k) as usize).min(p.h - 1);
        let b = (((y - y0 + 1) as f64 / k).ceil() as usize).clamp(a + 1, p.h);
        for x in c.x0.max(0)..c.x1.min(w as i32) {
            let i = (((x - c.x0) as f64 / k) as usize).min(p.w - 1);
            let j = (((x - c.x0 + 1) as f64 / k).ceil() as usize).clamp(i + 1, p.w);
            let mut s = [0u32; 3];
            for yy in a..b {
                for q in p.px[(yy * p.w + i) * 3..(yy * p.w + j) * 3].as_chunks::<3>().0 {
                    (0..3).for_each(|t| s[t] += q[t] as u32);
                }
            }
            let n = ((b - a) * (j - i)) as u32;
            px[y as usize * w + x as usize] = s[0] / n << 16 | s[1] / n << 8 | s[2] / n;
        }
    }
}

/// Un letrero encima de lo dibujado, para decir algo un momento. Su borde de la izquierda, o el de la derecha, cae en `x`.
pub fn letrero(dc: H, t: &str, (x, y): (i32, i32), a_la_derecha: bool, max: i32, k: f64, noche: bool) {
    let e = |x: f64| (x * k).round() as i32;
    unsafe {
        let f = CreateFontW(-e(13.5), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
        let viejo = SelectObject(dc, f);
        let t = ancho(t);
        let mut r = RECT::default();
        DrawTextW(dc, t.as_ptr(), -1, &mut r, 0xC20);
        let w = (r.x1 + e(20.0)).min(max);
        let x = if a_la_derecha { x - w } else { x };
        let (fondo, letra) = if noche { (0x4A4644, 0xF0F0F0) } else { (0x302C2A, 0xFFFFFF) };
        let p = CreateSolidBrush(fondo);
        let mut r = RECT { x0: x, y0: y, x1: x + w, y1: y + e(28.0) };
        FillRect(dc, &r, p);
        DeleteObject(p);
        (r.x0, r.x1) = (r.x0 + e(10.0), r.x1 - e(10.0));
        SetBkMode(dc, 1);
        SetTextColor(dc, letra);
        // en una línea, tal cual y con puntos si no cabe
        DrawTextW(dc, t.as_ptr(), -1, &mut r, 0x8824);
        SelectObject(dc, if viejo.is_null() { null_mut() } else { viejo });
        DeleteObject(f);
    }
}
