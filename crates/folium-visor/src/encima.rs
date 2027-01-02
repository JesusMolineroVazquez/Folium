//! Lo que se pone encima de las páginas: se cambia el documento y se olvida lo que se hubiera leído de lo que cambia.
use crate::libro::{a_salvo, Libro};
use folium_core::anota::{anotaciones, Anotacion, Escala, Hecho, Punto};
use folium_core::capas::{self, Capa};
use folium_core::doc::Doc;
use folium_core::escribe::TODAS;
use folium_core::firma;
use folium_core::formulario::{self, campos, Campo, Valor};
use folium_core::hoja::con_pila;
use std::collections::HashMap;
use std::sync::Arc;

/// Lo que se puede tocar de una página.
#[derive(Default)]
pub struct Encima {
    pub notas: Vec<Anotacion>,
    pub campos: Vec<Campo>,
}
/// Cuántas veces ha cambiado cada página, y cuántas lo han hecho todas a la vez.
#[derive(Default)]
pub struct Versiones {
    una: HashMap<usize, u32>,
    todas: u32,
}
const ENCIMAS: usize = 64;

impl Libro {
    /// Cuántas veces ha cambiado una página desde que se abrió.
    pub fn version(&self, i: usize) -> u32 {
        let v = self.versiones.lock().unwrap();
        v.todas + v.una.get(&i).copied().unwrap_or(0)
    }
    /// Lo que se puede tocar de una página, si ya se ha leído.
    pub fn encima_hecho(&self, i: usize) -> Option<Arc<Encima>> {
        self.encima.lock().unwrap().iter().find(|e| e.0 == i).map(|e| e.1.clone())
    }
    pub fn encima(&self, i: usize) -> Arc<Encima> {
        if let Some(e) = self.encima_hecho(i) {
            return e;
        }
        let version = self.version(i);
        let e = Arc::new(a_salvo(|| con_pila(|| Encima { notas: anotaciones(&self.doc, i), campos: campos(&self.doc, i) })).unwrap_or_default());
        let mut v = self.encima.lock().unwrap();
        if version == self.version(i) && v.iter().all(|x| x.0 != i) {
            v.push_back((i, e.clone()));
        }
        if v.len() > ENCIMAS {
            v.pop_front();
        }
        e
    }
    fn cambian(&self, paginas: &[usize]) {
        {
            let mut v = self.versiones.lock().unwrap();
            for p in paginas {
                match *p {
                    TODAS => v.todas += 1,
                    p => *v.una.entry(p).or_default() += 1,
                }
            }
        }
        for p in paginas {
            self.olvida(if *p == TODAS { None } else { Some(*p) });
        }
    }
    /// Pone, cambia o quita algo con una de las órdenes de `folium_core::anota`, y dice cuál es. Nada si no se ha podido.
    pub fn cambia(&self, f: impl FnOnce(&Doc) -> Option<Hecho> + Send) -> Option<u64> {
        let h = a_salvo(|| con_pila(|| f(&self.doc))).flatten()?;
        self.cambian(&h.paginas);
        Some(h.id)
    }
    /// Rellena un campo. Falso si no se puede.
    pub fn rellena(&self, id: u32, v: &Valor) -> bool {
        self.pasa(|d| formulario::rellena(d, id, v)).is_some()
    }
    pub fn deshace(&self) -> Option<Vec<usize>> {
        self.pasa(|d| d.deshace())
    }
    pub fn rehace(&self) -> Option<Vec<usize>> {
        self.pasa(|d| d.rehace())
    }
    /// A qué escala está lo que hay en ese punto: la que se haya dicho, la que traiga la página o la de lo último que se midió en ella.
    pub fn escala_en(&self, i: usize, p: Punto) -> Option<Escala> {
        let dicha = self.escalas.lock().unwrap().get(&i).cloned();
        dicha.or_else(|| a_salvo(|| Escala::de_pagina(&self.doc, i, Some(p))).flatten())
    }
    pub fn pon_escala(&self, i: usize, e: Escala) {
        self.escalas.lock().unwrap().insert(i, e);
    }
    /// Las capas que se pueden encender y apagar.
    pub fn capas(&self) -> Vec<Capa> {
        a_salvo(|| capas::capas(&self.doc)).unwrap_or_default()
    }
    /// Enciende o apaga una. Falso si no se puede.
    pub fn pon_capa(&self, id: u32, puesta: bool) -> bool {
        let si = a_salvo(|| capas::pon_capa(&self.doc, id, puesta)).unwrap_or(false);
        if si {
            // lo escrito en una capa apagada ni se busca ni se copia
            self.cambian(&[TODAS]);
            self.aligera();
        }
        si
    }
    /// Las páginas que han cambiado una a una desde que se abrió, y cuántas veces lo han hecho todas.
    pub(crate) fn cambiadas(&self) -> (HashMap<usize, u32>, u32) {
        let v = self.versiones.lock().unwrap();
        (v.una.clone(), v.todas)
    }
    /// Recupera los cambios que no se llegaron a guardar.
    pub fn aplica(&self, borrador: &[u8]) -> bool {
        self.pasa(|d| d.aplica(borrador)).is_some()
    }
    /// Las firmas que trae el fichero, comprobadas. Con uno muy grande tarda.
    pub fn firmas(&self) -> Vec<firma::Firma> {
        a_salvo(|| con_pila(|| firma::firmas(&self.doc))).unwrap_or_default()
    }
    /// ¿Trae alguna?
    pub fn firmado(&self) -> bool {
        a_salvo(|| firma::hay(&self.doc)).unwrap_or(false)
    }
    /// Lo que deja hacer quien lo certificó: 1, nada; 2, rellenar y firmar; 3, también poner notas.
    pub fn permiso(&self) -> Option<u8> {
        a_salvo(|| firma::permiso(&self.doc)).flatten()
    }
    fn pasa(&self, f: impl FnOnce(&Doc) -> Option<Vec<usize>> + Send) -> Option<Vec<usize>> {
        let v = a_salvo(|| con_pila(|| f(&self.doc))).flatten()?;
        self.cambian(&v);
        Some(v)
    }
}
