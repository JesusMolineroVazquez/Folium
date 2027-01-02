//! Varios documentos en la misma ventana: el que se ve y los que esperan.
use crate::api::*;
use crate::app::{self, abre, cierra_barra, nombre, App, TOPE};
use crate::apuntes::Marca;
use crate::{anotar, campos, organiza};
use folium_visor::vista::Vista;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Un documento abierto que no es el que se ve.
pub struct Guardado {
    vista: Vista,
    ruta: PathBuf,
    clave: String,
    fecha: Option<SystemTime>,
    marcas: Vec<Marca>,
    con_portada: bool,
    avisado: bool,
}
/// Lo que pueden ocupar las teselas de cada uno de esos: para lo que se ve al volver.
const TOPE_QUIETO: usize = 48 << 20;

/// Cuándo se cambió un fichero por última vez.
pub fn fecha(r: &Path) -> Option<SystemTime> {
    std::fs::metadata(r).and_then(|m| m.modified()).ok()
}

impl App {
    /// Cada documento abierto: cómo se llama, y si le faltan cambios por guardar.
    pub fn pestanas(&self) -> Vec<(String, bool)> {
        let una = |r: &Path, v: &Vista| (nombre(r), v.libro.sin_guardar());
        self.abiertos.iter().map(|g| match g {
            Some(g) => una(&g.ruta, &g.vista),
            None => self.vista.as_ref().map_or_else(Default::default, |v| una(&self.ruta, v)),
        }).collect()
    }
    /// La pestaña de un fichero, si está abierto, y si en el disco ya no es el que se abrió.
    pub fn abierto(&self, r: &Path) -> Option<(usize, bool)> {
        let i = self.abiertos.iter().position(|g| match g {
            Some(g) => g.ruta == r,
            None => self.vista.is_some() && self.ruta == r,
        })?;
        let (antes, cambios) = match &self.abiertos[i] {
            Some(g) => (g.fecha, g.vista.libro.sin_guardar()),
            None => (self.fecha, self.vista.as_ref().is_some_and(|v| v.libro.sin_guardar())),
        };
        Some((i, !cambios && fecha(r) != antes))
    }
    pub fn ruta_de(&self, i: usize) -> Option<PathBuf> {
        Some(self.abiertos.get(i)?.as_ref().map_or_else(|| self.ruta.clone(), |g| g.ruta.clone()))
    }
    /// Aparta el documento que se ve: su sitio queda en blanco.
    pub fn aparta(&mut self) {
        self.guarda();
        let avisado = self.anotar.avisado;
        if let Some(mut vista) = self.vista.take() {
            vista.busca("");
            vista.deja_trazo();
            vista.deja_figura();
            vista.deja_hueco();
            vista.marco = None;
            vista.descansa(TOPE_QUIETO);
            let g = Guardado { vista, ruta: std::mem::take(&mut self.ruta), clave: std::mem::take(&mut self.clave), fecha: self.fecha, marcas: std::mem::take(&mut self.marcas), con_portada: self.con_portada, avisado };
            self.abiertos[self.cual] = Some(g);
        }
        self.limpia();
    }
    /// Enseña el que esperaba en la pestaña `i`.
    fn saca(&mut self, i: usize) {
        let Some(g) = self.abiertos.get_mut(i).and_then(|g| g.take()) else { return };
        self.cual = i;
        (self.ruta, self.clave, self.fecha, self.marcas, self.con_portada) = (g.ruta, g.clave, g.fecha, g.marcas, g.con_portada);
        self.anotar.avisado = g.avisado;
        let mut v = g.vista;
        // lo que haya cambiado mientras tanto en la ventana
        v.descansa(TOPE);
        v.normal = self.normal;
        v.noche = self.ajustes.noche;
        v.reparte(self.reparto());
        v.pon_de_una(self.ajustes.de_una);
        v.pon_al_dia();
        self.capas = v.libro.capas();
        self.vista = Some(v);
        self.guarda();
        self.al_dia();
    }
    pub fn cambia_a(&mut self, i: usize) {
        if i != self.cual && i < self.abiertos.len() {
            self.aparta();
            self.saca(i);
        }
    }
    /// Cierra el que se ve y enseña el de al lado, si lo hay.
    pub fn cierra(&mut self) {
        self.guarda();
        if self.vista.take().is_some() {
            self.abiertos.remove(self.cual);
        }
        self.clave.clear();
        self.marcas.clear();
        self.limpia();
        if self.abiertos.is_empty() {
            self.cual = 0;
            self.al_dia();
        } else {
            self.saca(self.cual.min(self.abiertos.len() - 1));
        }
    }
}

/// Deja lo que se estuviera haciendo, antes de pasar a otro documento.
fn recoge() {
    campos::acaba(true);
    cierra_barra();
}
pub fn ve_a(v: H, i: usize) {
    if app::con(|a| a.cual != i) == Some(true) && organiza::sale(v) {
        recoge();
        app::con(|a| a.cambia_a(i));
    }
}
/// Pasa a la de al lado; de la última, a la primera.
pub fn pasa(v: H, adelante: bool) {
    if let Some((i, n)) = app::con(|a| (a.cual, a.abiertos.len())).filter(|x| x.1 > 1) {
        ve_a(v, (i + if adelante { 1 } else { n - 1 }) % n);
    }
}
/// Cierra una, preguntando antes si hay cambios. Falso si se prefiere seguir con ella.
pub fn cierra(v: H, i: usize) -> bool {
    let Some((cual, n)) = app::con(|a| (a.cual, a.abiertos.len())) else { return false };
    let hay = app::con(|a| a.pestanas().get(i).is_some_and(|p| p.1)) == Some(true);
    // si hay que preguntar, que se vea por cuál
    if hay || i == cual {
        if !organiza::sale(v) {
            return false;
        }
        ve_a(v, i);
        if !anotar::se_deja(v) {
            return false;
        }
        recoge();
        app::con(|a| a.cierra());
        // y otra vez a donde se estaba
        if i != cual && n > 1 {
            ve_a(v, cual - (i < cual) as usize);
        }
    } else {
        app::con(|a| {
            a.abiertos.remove(i);
            a.cual -= (i < a.cual) as usize;
            a.al_dia();
        });
    }
    true
}
pub fn cierra_las_demas(v: H, i: usize) {
    let n = app::con(|a| a.abiertos.len()).unwrap_or(0);
    for j in (0..n).rev().filter(|j| *j != i) {
        if !cierra(v, j) {
            return;
        }
    }
}
/// Antes de cerrar la ventana: pregunta por los cambios de cada una. Falso si se prefiere seguir.
pub fn se_dejan(v: H) -> bool {
    if !organiza::sale(v) {
        return false;
    }
    for i in 0..app::con(|a| a.abiertos.len()).unwrap_or(0) {
        if app::con(|a| a.pestanas()[i].1) == Some(true) {
            ve_a(v, i);
            if !anotar::se_deja(v) {
                return false;
            }
        }
    }
    true
}
/// ¿Le faltan a alguna cambios por guardar?
pub fn sin_guardar() -> bool {
    app::con(|a| a.pestanas().iter().any(|p| p.1)) == Some(true)
}
/// La abre en una ventana aparte, para ver dos documentos a la vez.
pub fn a_otra_ventana(v: H, i: usize) {
    let Some(Some(r)) = app::con(|a| a.ruta_de(i)) else { return };
    if !cierra(v, i) {
        return;
    }
    let bien = std::env::current_exe().is_ok_and(|e| std::process::Command::new(e).arg("--aparte").arg(&r).spawn().is_ok());
    if !bien {
        abre(v, r, String::new());
    }
}

