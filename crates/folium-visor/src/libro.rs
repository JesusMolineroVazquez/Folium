//! Un documento abierto, para usarlo desde varios hilos.
use folium_core::anota::{Escala, Punto};
use folium_core::enganche::Enganche;
use folium_core::data::Data;
use folium_core::doc::Doc;
pub use folium_core::doc::Fallo;
use folium_core::indice::{self, Enlace, Entrada};
use crate::mira::Mira;
use folium_core::hoja::{con_pila, medidas, medidas_todas, Formato, Hoja, M};
use folium_core::monta::{monta, Foto, Pieza};
use folium_core::texto::Texto;
use std::collections::{HashMap, VecDeque};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub struct Libro {
    pub(crate) doc: Doc,
    paginas: usize,
    /// Las últimas páginas leídas, la más reciente al final.
    hojas: Mutex<VecDeque<(usize, Option<Arc<Hoja>>, usize)>>,
    /// Y los últimos textos.
    textos: Mutex<VecDeque<(usize, Arc<Texto>)>>,
    /// Y los enlaces de las últimas.
    enlaces: Mutex<VecDeque<(usize, Arc<Vec<Enlace>>)>>,
    /// Lo que se puede tocar de las últimas: notas, dibujos y campos.
    pub(crate) encima: Mutex<VecDeque<(usize, Arc<crate::encima::Encima>)>>,
    pub(crate) versiones: Mutex<crate::encima::Versiones>,
    pub(crate) disco: Mutex<crate::guardar::Disco>,
    /// La escala que se ha dicho para medir en cada página.
    pub(crate) escalas: Mutex<HashMap<usize, Escala>>,
    /// Y cómo se dice la de la última que se ha mirado, con la versión que tenía.
    pub(crate) dicha: Mutex<Option<(usize, u32, Option<String>)>>,
    /// La última página en la que se ha buscado a qué engancharse.
    iman: Mutex<Option<(usize, Arc<Hoja>)>>,
}

/// Un sitio entre dos letras del documento: la página y cuántas letras quedan antes.
pub type Sitio = (usize, usize);

/// Cuántas páginas leídas se recuerdan, y cuánto pueden ocupar entre todas.
const HOJAS: usize = 12;
const BYTES_HOJAS: usize = if cfg!(target_os = "android") { 64 << 20 } else { 512 << 20 };
/// Lo que pueden ocupar los textos que se recuerdan.
const TEXTOS: usize = 32 << 20;
/// De cuántas páginas se recuerdan los enlaces.
const ENLACES: usize = 64;

pub(crate) fn a_salvo<T>(f: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(f)).ok()
}

impl Libro {
    pub fn abrir(ruta: &Path, clave: &str) -> Result<Libro, Fallo> {
        let f = std::fs::File::open(ruta).map_err(|e| Fallo::Otro(e.to_string()))?;
        Self::de_fichero(f, clave)
    }
    pub fn de_fichero(f: std::fs::File, clave: &str) -> Result<Libro, Fallo> {
        let d = folium_core::data::desde_fichero(f).map_err(|e| Fallo::Otro(e.to_string()))?;
        Self::de_datos(d, clave)
    }
    /// Una foto en JPEG, como un documento de una página. Nada si no se entiende.
    pub fn de_foto(jpeg: Vec<u8>) -> Option<Libro> {
        let foto = a_salvo(|| Foto::de_jpeg(jpeg)).flatten()?;
        let mut v = vec![];
        monta(&[Pieza::Foto { foto: &foto, giro: 0 }], &mut v, &|_| true).ok()?;
        Self::de_datos(Data::Vec(v), "").ok()
    }
    fn de_datos(d: Data, clave: &str) -> Result<Libro, Fallo> {
        let doc = a_salvo(|| con_pila(|| Doc::open(d, clave.as_bytes()))).unwrap_or_else(|| Err(Fallo::Otro("error interno".into())))?;
        let paginas = a_salvo(|| doc.num_paginas()).unwrap_or(0);
        if paginas == 0 {
            return Err(Fallo::Otro("el documento no tiene páginas".into()));
        }
        Ok(Libro { doc, paginas, hojas: Default::default(), textos: Default::default(), enlaces: Default::default(), encima: Default::default(), versiones: Default::default(), disco: Default::default(), escalas: Default::default(), dicha: Default::default(), iman: Default::default() })
    }
    pub fn paginas(&self) -> usize {
        self.paginas
    }
    pub fn doc(&self) -> &Doc {
        &self.doc
    }
    /// Ancho y alto de una página en puntos, ya girada.
    pub fn medidas(&self, i: usize) -> (f64, f64) {
        a_salvo(|| medidas(&self.doc, i)).flatten().unwrap_or((612.0, 792.0))
    }
    /// Las de todas las páginas, mientras `sigue` diga que sí.
    pub fn todas_las_medidas(&self, sigue: impl Fn() -> bool) -> Vec<(f32, f32)> {
        a_salvo(|| medidas_todas(&self.doc, sigue)).unwrap_or_else(|| vec![(612.0, 792.0); self.paginas])
    }
    /// Una página ya leída, lista para dibujar a cualquier tamaño. Nada si no se entiende o si `cancela` se enciende antes.
    pub fn hoja(&self, i: usize, cancela: Option<&AtomicBool>) -> Option<Arc<Hoja>> {
        self.hoja_y(i, true, cancela)
    }
    /// Si no se `guarda`, las que se recuerdan siguen siendo las mismas: para mirar por encima muchas páginas.
    fn hoja_y(&self, i: usize, guarda: bool, cancela: Option<&AtomicBool>) -> Option<Arc<Hoja>> {
        {
            let mut v = self.hojas.lock().unwrap();
            if let Some(k) = v.iter().position(|h| h.0 == i) {
                let h = v.remove(k).unwrap();
                v.push_back(h.clone());
                return h.1;
            }
        }
        if folium_core::freno::mediada() {
            self.aligera();
        }
        let version = self.version(i);
        let h = a_salvo(|| Hoja::new(&self.doc, i, cancela)).flatten().map(Arc::new);
        if cancela.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return None;
        }
        if !guarda || version != self.version(i) {
            return h;
        }
        let bytes = h.as_ref().map_or(0, |h| h.bytes());
        let mut v = self.hojas.lock().unwrap();
        v.push_back((i, h.clone(), bytes));
        while v.len() > HOJAS || v.len() > 1 && v.iter().map(|h| h.2).sum::<usize>() > BYTES_HOJAS {
            v.pop_front();
        }
        h
    }
    /// Olvida cómo se ve una página que ha cambiado; sin decir cuál, todas. Los enlaces no cambian nunca, y las
    /// letras solo con las capas.
    pub(crate) fn olvida(&self, i: Option<usize>) {
        let otra = |j: usize| i.is_some_and(|i| i != j);
        self.hojas.lock().unwrap().retain(|h| otra(h.0));
        self.encima.lock().unwrap().retain(|e| otra(e.0));
    }
    /// A qué esquina o línea del plano se apunta, a menos de `r` puntos de `p`. Nada tampoco si la página aún no se ha leído: eso lo dice
    /// `iman_listo`, y lo arregla `prepara_iman`.
    pub fn engancha(&self, i: usize, p: Punto, r: f32, desde: Option<Punto>) -> Option<(Punto, Enganche)> {
        let h = self.hoja_iman(i)?;
        a_salvo(|| h.engancha(p, r, desde)).flatten()
    }
    pub fn iman_listo(&self, i: usize) -> bool {
        self.hoja_iman(i).is_some()
    }
    /// Lee la página si hace falta. Puede tardar.
    pub fn prepara_iman(&self, i: usize) {
        if let Some(h) = self.hoja(i, None) {
            *self.iman.lock().unwrap() = Some((i, h));
        }
    }
    /// La de ahora o, mientras se vuelve a leer porque se le ha puesto algo, la de antes: las líneas del plano son las mismas.
    fn hoja_iman(&self, i: usize) -> Option<Arc<Hoja>> {
        let hecha = self.hojas.lock().unwrap().iter().find(|h| h.0 == i).and_then(|h| h.1.clone());
        let mut v = self.iman.lock().unwrap();
        if let Some(h) = hecha {
            *v = Some((i, h));
        }
        v.as_ref().filter(|h| h.0 == i).map(|h| h.1.clone())
    }
    /// Suelta lo que solo se guarda para ir más deprisa.
    pub fn aligera(&self) {
        *self.iman.lock().unwrap() = None;
        self.hojas.lock().unwrap().clear();
        self.textos.lock().unwrap().clear();
        self.doc.aligera();
    }
    /// El índice. Vacío si no lo trae. Puede tardar.
    pub fn indice(&self) -> Vec<Entrada> {
        a_salvo(|| indice::indice(&self.doc)).unwrap_or_default()
    }
    /// Los enlaces de una página, si ya se han leído.
    pub fn enlaces_hechos(&self, i: usize) -> Option<Arc<Vec<Enlace>>> {
        self.enlaces.lock().unwrap().iter().find(|e| e.0 == i).map(|e| e.1.clone())
    }
    /// Los enlaces de una página. Con documentos enormes, los primeros pueden tardar.
    pub fn enlaces(&self, i: usize) -> Arc<Vec<Enlace>> {
        if let Some(e) = self.enlaces_hechos(i) {
            return e;
        }
        let e = Arc::new(a_salvo(|| indice::enlaces(&self.doc, i)).unwrap_or_default());
        let mut v = self.enlaces.lock().unwrap();
        if v.iter().all(|x| x.0 != i) {
            v.push_back((i, e.clone()));
        }
        if v.len() > ENLACES {
            v.pop_front();
        }
        e
    }
    /// Las letras de una página, si ya se han leído.
    pub fn texto_hecho(&self, i: usize) -> Option<Arc<Texto>> {
        let mut v = self.textos.lock().unwrap();
        let k = v.iter().position(|t| t.0 == i)?;
        let t = v.remove(k).unwrap();
        v.push_back(t.clone());
        Some(t.1)
    }
    /// Las letras de una página y dónde están.
    pub fn texto(&self, i: usize) -> Arc<Texto> {
        if let Some(t) = self.texto_hecho(i) {
            return t;
        }
        let t = self.texto_de_paso(i);
        let mut v = self.textos.lock().unwrap();
        if v.iter().all(|t| t.0 != i) {
            v.push_back((i, t.clone()));
        }
        while v.len() > 1 && v.iter().map(|t| t.1.bytes()).sum::<usize>() > TEXTOS {
            v.pop_front();
        }
        t
    }
    /// Lo mismo, sin guardarlo para luego.
    pub fn texto_de_paso(&self, i: usize) -> Arc<Texto> {
        let ya = self.textos.lock().unwrap().iter().find(|t| t.0 == i).map(|t| t.1.clone());
        ya.unwrap_or_else(|| Arc::new(a_salvo(|| folium_core::hoja::texto(&self.doc, i)).flatten().unwrap_or_default()))
    }
    /// Lo que hay escrito entre dos sitios, hasta que pase de `tope` bytes y mientras `sigue` diga que sí.
    pub fn escrito(&self, a: Sitio, b: Sitio, tope: usize, sigue: impl Fn() -> bool) -> String {
        let (a, b) = (a.min(b), a.max(b));
        let mut r = String::new();
        for i in a.0..=b.0.min(self.paginas - 1) {
            if !sigue() || r.len() > tope {
                break;
            }
            let t = self.texto_de_paso(i);
            if i > a.0 {
                r.push('\n');
            }
            r.push_str(&t.cadena(if i == a.0 { a.1 } else { 0 }, if i == b.0 { b.1 } else { usize::MAX }));
        }
        r
    }
    /// Dibuja en `sal` la ventana de `w`×`h` píxeles que empieza en (x, y) de la página mirada con `mira`, a `ex` por `ey` píxeles por
    /// punto. Falso si la página no se puede leer. `cancela` lo deja a medias; `leyendo`, solo mientras se lee la página, que luego vale
    /// para cualquier otro trozo.
    #[allow(clippy::too_many_arguments)]
    pub fn dibuja(&self, i: usize, mira: &Mira, ex: f64, ey: f64, x: f64, y: f64, w: usize, h: usize, sal: &mut [u8], paso: usize, f: Formato, cancela: Option<&AtomicBool>, leyendo: Option<&AtomicBool>) -> bool {
        let Some(hoja) = self.hoja(i, leyendo) else { return false };
        let m = self.a_pixeles(i, mira, ex, ey, x, y);
        a_salvo(|| hoja.dibuja_con(&self.doc, &m, w, h, sal, paso, f, cancela)).is_some()
    }
    fn a_pixeles(&self, i: usize, mira: &Mira, ex: f64, ey: f64, x: f64, y: f64) -> M {
        mira.matriz(self.medidas(i)).por(&M::new(ex, 0.0, 0.0, ey, -x, -y))
    }
    /// La página entera, en `w`×`h` píxeles y sin recordarla para luego: es para verla en pequeño.
    #[allow(clippy::too_many_arguments)]
    pub fn miniatura(&self, i: usize, mira: &Mira, w: usize, h: usize, noche: bool, sal: &mut [u8], paso: usize, f: Formato, cancela: Option<&AtomicBool>) -> bool {
        let Some(hoja) = self.hoja_y(i, false, cancela) else {
            if noche {
                de_papel(w, h, sal, paso);
            }
            return false;
        };
        let m = mira.medidas(self.medidas(i));
        let m = self.a_pixeles(i, mira, w as f64 / m.0, h as f64 / m.1, 0.0, 0.0);
        a_salvo(|| {
            hoja.dibuja_con(&self.doc, &m, w, h, sal, paso, f, cancela);
            if noche {
                hoja.anochece_con(&self.doc, &m, w, h, sal, paso, f, cancela);
            }
        })
        .is_some()
    }
    /// Hace de noche lo que `dibuja` ha dejado en `sal`, con las mismas medidas.
    #[allow(clippy::too_many_arguments)]
    pub fn anochece(&self, i: usize, mira: &Mira, ex: f64, ey: f64, x: f64, y: f64, w: usize, h: usize, sal: &mut [u8], paso: usize, f: Formato, cancela: Option<&AtomicBool>) -> bool {
        match self.hoja(i, None) {
            Some(hoja) => {
                let m = self.a_pixeles(i, mira, ex, ey, x, y);
                a_salvo(|| hoja.anochece_con(&self.doc, &m, w, h, sal, paso, f, cancela)).is_some()
            }
            None => {
                de_papel(w, h, sal, paso);
                true
            }
        }
    }
}

/// Una página que no se entiende sigue siendo papel, también de noche.
fn de_papel(w: usize, h: usize, sal: &mut [u8], paso: usize) {
    for f in sal.chunks_mut(paso).take(h) {
        f[..w * 4].as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[..3].fill(folium_core::hoja::PAPEL_NOCHE));
    }
}
