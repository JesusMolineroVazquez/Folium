//! Una página lista para dibujar a cualquier tamaño.
use crate::doc::Doc;
use crate::geom::Rect;
pub use crate::geom::M;
use crate::lista::Lista;
use crate::noche::{self, Queda};
use crate::render;
pub use crate::render::Formato;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, OnceLock};

/// De qué color es el papel de noche, en gris.
pub const PAPEL_NOCHE: u8 = noche::PAPEL as u8;
pub use crate::noche::de_golpe;

pub struct Hoja {
    lista: Arc<Lista>,
    /// Medidas en puntos, ya girada.
    pub ancho: f64,
    pub alto: f64,
    /// De puntos de PDF a puntos de pantalla (la y hacia abajo).
    base: M,
    /// Lo que no cambia de noche, en cuanto haya hecho falta saberlo.
    queda: OnceLock<Queda>,
}

/// Ejecuta `f` con una pila grande: los objetos de un PDF pueden anidarse mucho.
pub fn con_pila<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    crate::pool::con_pila(f)
}

/// Ancho y alto de una página en puntos, ya girada, sin interpretarla.
pub fn medidas(doc: &Doc, i: usize) -> Option<(f64, f64)> {
    doc.pagina(i).map(|p| medidas_de(doc, &p)).map(|m| (m.0, m.1))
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

/// Ancho, alto y la matriz que lleva de puntos de PDF a puntos de pantalla.
pub(crate) fn medidas_de(doc: &Doc, p: &crate::doc::Pagina) -> (f64, f64, M) {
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
    let (ancho, alto, base) = medidas_de(doc, &p);
    Some(con_pila(|| crate::interp::texto(doc, &p, &base, ancho, alto)))
}

impl Hoja {
    pub(crate) fn lista(&self) -> &Lista {
        &self.lista
    }
    pub(crate) fn base(&self) -> &M {
        &self.base
    }
    /// Lo que ocupa en memoria, más o menos.
    pub fn bytes(&self) -> usize {
        self.lista.bytes()
    }
    /// Si `cancela` se enciende mientras se lee, lo leído no vale.
    pub fn new(doc: &Doc, i: usize, cancela: Option<&AtomicBool>) -> Option<Hoja> {
        let p = doc.pagina(i)?;
        let (ancho, alto, base) = medidas_de(doc, &p);
        let lista = con_pila(|| crate::interp::pagina(doc, &p, cancela));
        Some(Hoja { lista, ancho, alto, base, queda: OnceLock::new() })
    }
    /// Dibuja la ventana de `w`×`h` píxeles que empieza en (x, y) de la página a escala (`ex`, `ey`).
    #[allow(clippy::too_many_arguments)]
    pub fn dibuja(&self, doc: &Doc, ex: f64, ey: f64, x: f64, y: f64, w: usize, h: usize, sal: &mut [u8], paso: usize, f: Formato, cancela: Option<&AtomicBool>) {
        self.dibuja_con(doc, &M::new(ex, 0.0, 0.0, ey, -x, -y), w, h, sal, paso, f, cancela);
    }
    /// Lo mismo con cualquier matriz de puntos de pantalla a píxeles: así sale girada o solo un trozo.
    #[allow(clippy::too_many_arguments)]
    pub fn dibuja_con(&self, doc: &Doc, m: &M, w: usize, h: usize, sal: &mut [u8], paso: usize, f: Formato, cancela: Option<&AtomicBool>) {
        render::dibuja(doc, &self.lista, &self.base.por(m), w, h, sal, paso, f, cancela);
    }
    /// Hace de noche lo que `dibuja_con` acaba de dejar en `sal`, con las mismas medidas. Las fotos se quedan como están.
    #[allow(clippy::too_many_arguments)]
    pub fn anochece_con(&self, doc: &Doc, m: &M, w: usize, h: usize, sal: &mut [u8], paso: usize, f: Formato, cancela: Option<&AtomicBool>) {
        if self.queda.get().is_none() {
            let Some(q) = noche::mira(doc, &self.lista, &self.base, self.ancho, self.alto, cancela) else { return };
            let _ = self.queda.set(q);
        }
        let Some(q) = self.queda.get() else { return };
        noche::aplica(doc, q, &self.base.por(m), w, h, sal, paso, f, cancela);
    }
}
