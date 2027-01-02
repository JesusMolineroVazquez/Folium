//! Lo que se ve sin ningún documento abierto: los últimos, con su portada y por dónde iba cada uno.
use super::pintor::{Pintor, CENTRO, IZQUIERDA, PUNTOS};
use super::tema::tema;
use crate::api::*;
use crate::idioma::{di, t};
use crate::recientes::{carpeta, Recientes};
use folium_core::hoja::Formato;
use folium_visor::libro::Libro;
use folium_visor::mira::Mira;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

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
    /// Lo pinta en una imagen que ya tiene su fondo.
    pub fn pinta(&mut self, p: &mut Pintor, rec: &Recientes, noche: bool) {
        let (k, w, h, c) = (p.k, p.z.w, p.z.h, tema(noche));
        let n = rec.v.len().min(CUANTOS);
        if n == 0 {
            p.texto(t("Arrastra aquí un PDF o ábrelo con Ctrl+O"), 17.0, 400, c.floja, RECT { x0: 0, y0: 0, x1: w as i32, y1: h as i32 }, CENTRO);
            return;
        }
        let x0 = ficha(0, k, w as i32).x0;
        p.texto(t("Seguir leyendo"), 26.0, 700, c.letra, RECT { x0, y0: p.e(18.0), x1: w as i32, y1: p.e(52.0) }, IZQUIERDA);
        p.texto(t("O arrastra aquí un PDF, o ábrelo con Ctrl+O"), 13.0, 400, c.floja, RECT { x0, y0: p.e(50.0), x1: w as i32, y1: p.e(70.0) }, IZQUIERDA);
        for (i, u) in rec.v.iter().take(n).enumerate() {
            let r = ficha(i, k, w as i32);
            if r.y0 > h as i32 {
                break;
            }
            let caja = RECT { y1: r.y0 + p.e(ALTO), ..r };
            let si = self.encima == Some(i);
            let g = if si { p.e(4.0).max(2) } else { 1 };
            p.redonda(RECT { x0: caja.x0 - g, y0: caja.y0 - g, x1: caja.x1 + g, y1: caja.y1 + g }, if si { 4.0 } else { 0.0 }, if si { c.acento } else { c.raya }, 255);
            p.caja(caja, if noche { c.hueco } else { c.papel });
            if let Some(d) = self.portadas.entry(u.ruta.clone()).or_insert_with(|| lee(&u.ruta)) {
                unsafe { GdiFlush() };
                estira(p.z.px(), w, h, &caja, d);
            }
            let y = r.y0 + p.e(ALTO + 7.0);
            let nombre = u.ruta.file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned());
            // en una línea y, si no cabe, con puntos
            p.texto(&nombre, 13.5, 600, c.letra, RECT { y0: y, y1: y + p.e(20.0), ..r }, IZQUIERDA | PUNTOS);
            let t = if u.paginas > 0 { di("Página {} de {}", &[&(u.leyendo + 1), &u.paginas]) } else { di("Página {}", &[&(u.leyendo + 1)]) };
            p.texto(&t, 12.5, 400, c.floja, RECT { y0: y + p.e(20.0), y1: y + p.e(38.0), ..r }, IZQUIERDA | PUNTOS);
            if u.paginas > 1 {
                let y = y + p.e(44.0);
                let hasta = |x1: i32| RECT { x0: r.x0, y0: y, x1, y1: y + p.e(3.0) };
                let (todo, leido) = (hasta(r.x1), hasta(r.x0 + ((r.x1 - r.x0) as f64 * (u.leyendo as f64 / (u.paginas - 1) as f64).min(1.0)) as i32));
                p.caja(todo, c.raya);
                p.caja(leido, c.acento);
            }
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
pub fn letrero(p: &mut Pintor, t: &str, (x, y): (i32, i32), a_la_derecha: bool, max: i32, noche: bool) {
    let c = tema(noche);
    let w = (p.mide(t, 13.5, 400) + p.e(24.0)).min(max);
    let x = if a_la_derecha { x - w } else { x };
    let r = RECT { x0: x, y0: y, x1: x + w, y1: y + p.e(30.0) };
    p.redonda(r, 6.0, c.aviso, 255);
    p.texto(t, 13.5, 400, c.en_aviso, RECT { x0: r.x0 + p.e(12.0), x1: r.x1 - p.e(12.0), ..r }, IZQUIERDA | PUNTOS);
}
