//! Una página lista para dibujar a cualquier tamaño.
use crate::doc::Doc;
use crate::geom::{Rect, M};
use crate::lista::Lista;
use crate::render::{self, Formato};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

pub struct Hoja {
    pub lista: Arc<Lista>,
    /// Medidas en puntos, ya girada.
    pub ancho: f64,
    pub alto: f64,
    /// De puntos de PDF a puntos de pantalla (la y hacia abajo).
    pub base: M,
}

/// Ejecuta `f` con una pila grande: los objetos de un PDF pueden anidarse mucho.
pub fn con_pila<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| match std::thread::Builder::new().stack_size(render::PILA).spawn_scoped(s, f) {
        Ok(h) => match h.join() {
            Ok(v) => v,
            Err(e) => std::panic::resume_unwind(e),
        },
        Err(_) => panic!("no hay memoria para otro hilo"),
    })
}

/// Medidas de una página en puntos y su giro, sin interpretarla.
pub fn medidas(doc: &Doc, i: usize) -> Option<(f64, f64, M)> {
    doc.pagina(i).map(|p| medidas_de(doc, &p))
}

/// Las de todas las páginas de una vez, mientras `sigue` diga que sí.
pub fn medidas_todas(doc: &Doc, sigue: impl Fn() -> bool) -> Vec<(f32, f32)> {
    let n = doc.num_paginas();
    let mut v = Vec::with_capacity(n);
    doc.cada_pagina(|_, p| {
        let (w, h, _) = medidas_de(doc, p);
        v.push((w as f32, h as f32));
        v.len() < n && (v.len() % 256 != 0 || sigue())
    });
    v.resize(n, (612.0, 792.0));
    v
}

fn medidas_de(doc: &Doc, p: &crate::doc::Pagina) -> (f64, f64, M) {
    let caja = |o| doc.nums(o).and_then(|v| Rect::de(&v)).filter(|r| r.w() > 0.0 && r.h() > 0.0);
    let mb = caja(&p.mediabox).unwrap_or(Rect::new(0.0, 0.0, 612.0, 792.0));
    let r = match caja(&p.cropbox) {
        Some(c) => Some(c.corta(&mb)).filter(|r| !r.vacio() && r.w() > 0.0 && r.h() > 0.0).unwrap_or(mb),
        None => mb,
    };
    let u = doc.at(&p.dict, "UserUnit").num().filter(|u| *u > 0.0 && u.is_finite()).unwrap_or(1.0);
    let g = doc.resolve(&p.rotate).num().unwrap_or(0.0);
    let g = ((g / 90.0).round() as i64).rem_euclid(4);
    let (w, h) = (r.w(), r.h());
    let m = M::tras(-r.x0, -r.y0).por(&match g {
        1 => M::new(0.0, 1.0, 1.0, 0.0, 0.0, 0.0),
        2 => M::new(-1.0, 0.0, 0.0, 1.0, w, 0.0),
        3 => M::new(0.0, -1.0, -1.0, 0.0, h, w),
        _ => M::new(1.0, 0.0, 0.0, -1.0, 0.0, h),
    });
    let (w, h) = if g % 2 == 1 { (h, w) } else { (w, h) };
    (w * u, h * u, m.por(&M::esc(u, u)))
}

/// Las letras de una página y dónde están, en puntos de pantalla.
pub fn texto(doc: &Doc, i: usize) -> Option<crate::texto::Texto> {
    let p = doc.pagina(i)?;
    let (ancho, alto, base) = medidas(doc, i)?;
    Some(con_pila(|| crate::interp::texto(doc, &p, &base, ancho, alto)))
}

impl Hoja {
    /// Si `cancela` se enciende mientras se lee, lo leído no vale.
    pub fn new(doc: &Doc, i: usize, cancela: Option<&AtomicBool>) -> Option<Hoja> {
        let p = doc.pagina(i)?;
        let (ancho, alto, base) = medidas(doc, i)?;
        let lista = con_pila(|| crate::interp::pagina(doc, &p, cancela));
        Some(Hoja { lista, ancho, alto, base })
    }
    /// Dibuja la ventana de `w`×`h` píxeles que empieza en (x, y) de la página a escala (`ex`, `ey`).
    #[allow(clippy::too_many_arguments)]
    pub fn dibuja(&self, doc: &Doc, ex: f64, ey: f64, x: f64, y: f64, w: usize, h: usize, sal: &mut [u8], paso: usize, f: Formato, cancela: Option<&AtomicBool>) {
        let m = self.base.por(&M::new(ex, 0.0, 0.0, ey, -x, -y));
        render::dibuja(doc, &self.lista, &m, w, h, sal, paso, f, cancela);
    }
}
