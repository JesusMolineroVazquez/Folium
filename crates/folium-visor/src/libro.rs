//! Un documento abierto, para usarlo desde varios hilos.
use folium_core::doc::Doc;
use folium_core::hoja::{con_pila, medidas, medidas_todas, Hoja};
use folium_core::render::Formato;
use folium_core::texto::Texto;
use std::collections::VecDeque;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

pub struct Libro {
    doc: Doc,
    paginas: usize,
    /// Las últimas páginas leídas, la más reciente al final.
    hojas: Mutex<VecDeque<(usize, Option<Arc<Hoja>>)>>,
    /// Y los últimos textos.
    textos: Mutex<VecDeque<(usize, Arc<Texto>)>>,
}

/// Un sitio entre dos letras del documento: la página y cuántas letras quedan antes.
pub type Sitio = (usize, usize);

/// Cuántas páginas leídas se recuerdan.
const HOJAS: usize = 12;
/// Lo que pueden ocupar los textos que se recuerdan.
const TEXTOS: usize = 32 << 20;

#[derive(Debug)]
pub enum Fallo {
    /// Hace falta una contraseña, o la dada no vale.
    Clave,
    Otro(String),
}

fn a_salvo<T>(f: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(f)).ok()
}

impl Libro {
    pub fn abrir(ruta: &Path, clave: &str) -> Result<Libro, Fallo> {
        let f = std::fs::File::open(ruta).map_err(|e| Fallo::Otro(e.to_string()))?;
        Self::de_fichero(f, clave)
    }
    pub fn de_fichero(f: std::fs::File, clave: &str) -> Result<Libro, Fallo> {
        let d = folium_core::data::desde_fichero(f).map_err(|e| Fallo::Otro(e.to_string()))?;
        let doc = a_salvo(|| con_pila(|| Doc::open(d, clave.as_bytes()))).unwrap_or_else(|| Err("error interno".into()));
        let doc = doc.map_err(|e| if e.contains("contraseña") { Fallo::Clave } else { Fallo::Otro(e) })?;
        let paginas = a_salvo(|| doc.num_paginas()).unwrap_or(0);
        if paginas == 0 {
            return Err(Fallo::Otro("el documento no tiene páginas".into()));
        }
        Ok(Libro { doc, paginas, hojas: Default::default(), textos: Default::default() })
    }
    pub fn paginas(&self) -> usize {
        self.paginas
    }
    pub fn doc(&self) -> &Doc {
        &self.doc
    }
    /// Ancho y alto de una página en puntos, ya girada.
    pub fn medidas(&self, i: usize) -> (f64, f64) {
        a_salvo(|| medidas(&self.doc, i)).flatten().map_or((612.0, 792.0), |m| (m.0, m.1))
    }
    /// Las de todas las páginas, mientras `sigue` diga que sí.
    pub fn todas_las_medidas(&self, sigue: impl Fn() -> bool) -> Vec<(f32, f32)> {
        a_salvo(|| medidas_todas(&self.doc, sigue)).unwrap_or_else(|| vec![(612.0, 792.0); self.paginas])
    }
    /// Una página ya leída, lista para dibujar a cualquier tamaño.
    pub fn hoja(&self, i: usize) -> Option<Arc<Hoja>> {
        {
            let mut v = self.hojas.lock().unwrap();
            if let Some(k) = v.iter().position(|h| h.0 == i) {
                let h = v.remove(k).unwrap();
                v.push_back(h.clone());
                return h.1;
            }
        }
        let h = a_salvo(|| Hoja::new(&self.doc, i)).flatten().map(Arc::new);
        let mut v = self.hojas.lock().unwrap();
        v.push_back((i, h.clone()));
        if v.len() > HOJAS {
            v.pop_front();
        }
        h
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
    /// Lo que hay escrito entre dos sitios, mientras `sigue` diga que sí.
    pub fn escrito(&self, a: Sitio, b: Sitio, sigue: impl Fn() -> bool) -> String {
        let (a, b) = (a.min(b), a.max(b));
        let mut r = String::new();
        for i in a.0..=b.0.min(self.paginas - 1) {
            if !sigue() || r.len() > 256 << 20 {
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
    /// Dibuja en `sal` la ventana de `w`×`h` píxeles que empieza en (x, y) de la página, a `ex` por `ey` píxeles por punto.
    /// Falso si la página no se puede leer.
    #[allow(clippy::too_many_arguments)]
    pub fn dibuja(&self, i: usize, ex: f64, ey: f64, x: f64, y: f64, w: usize, h: usize, sal: &mut [u8], paso: usize, f: Formato, cancela: Option<&AtomicBool>) -> bool {
        let Some(hoja) = self.hoja(i) else { return false };
        a_salvo(|| hoja.dibuja(&self.doc, ex, ey, x, y, w, h, sal, paso, f, cancela)).is_some()
    }
}
