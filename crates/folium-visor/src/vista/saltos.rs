//! Ir de un sitio a otro del documento: el índice, los enlaces y volver a donde se estaba.
use super::*;
use folium_core::indice::{Destino, Entrada, Sitio as Lugar};

/// Cuántos saltos se recuerdan.
const SALTOS: usize = 100;
/// Lo que se deja por encima del sitio al que se va, en puntos.
const AIRE: f64 = 12.0;

impl Vista {
    /// El índice. Nada mientras no se haya leído; vacío si no lo hay.
    pub fn indice(&self) -> Option<&[Entrada]> {
        self.indice.get().map(|v| &v[..])
    }
    /// El renglón del índice por el que va la lectura.
    pub fn entrada_actual(&self) -> Option<usize> {
        let (i, f, _) = self.ancla((AIRE + 2.0) * self.normal);
        let (w, h) = self.plano.medidas(i);
        self.entrada_en(i, self.mira(i).de(self.libro.medidas(i), w / 2.0, f * h).1)
    }
    /// El renglón que manda en un punto de una página.
    fn entrada_en(&self, pagina: usize, y: f64) -> Option<usize> {
        let lugar = |e: &Entrada| match &e.destino {
            Some(Destino::Aqui(s)) => Some((s.pagina, s.y.unwrap_or(0.0))),
            _ => None,
        };
        let aqui = (pagina, y as f32);
        let mut r: Option<(usize, (usize, f32))> = None;
        for (k, e) in self.indice()?.iter().enumerate() {
            if let Some(l) = lugar(e).filter(|l| *l <= aqui) {
                if r.is_none_or(|r| l >= r.1) {
                    r = Some((k, l));
                }
            }
        }
        r.map(|r| r.0)
    }
    /// A dónde lleva lo que hay en un punto de la ventana, si es un enlace y la página ya se ha leído.
    pub fn enlace(&self, x: f64, y: f64) -> Option<Destino> {
        let (i, px, py) = self.punto(x, y);
        let (px, py) = (px as f32, py as f32);
        let v = self.libro.enlaces_hechos(i)?;
        let dentro = v.iter().filter(|e| e.caja[0] <= px && px <= e.caja[2] && e.caja[1] <= py && py <= e.caja[3]);
        // si hay uno dentro de otro, el pequeño
        let area = |c: &[f32; 4]| (c[2] - c[0]) * (c[3] - c[1]);
        dentro.min_by(|a, b| area(&a.caja).total_cmp(&area(&b.caja))).map(|e| e.destino.clone())
    }
    /// Va a un sitio y recuerda dónde se estaba.
    pub fn sigue(&mut self, s: &Lugar) {
        self.apunta_salto();
        self.ve_a_lugar(s);
    }
    /// Va a una página y recuerda dónde se estaba.
    pub fn salta_a(&mut self, i: usize) {
        self.apunta_salto();
        self.ve_a(i);
    }
    /// Lo que hay justo arriba de la ventana.
    fn donde(&self) -> (usize, f64) {
        let c = self.ancla(0.0);
        (c.0, self.sin_recorte(c.0, c.1))
    }
    fn apunta_salto(&mut self) {
        self.adelante.clear();
        let m = self.donde();
        if self.atras.last() != Some(&m) {
            self.atras.push(m);
        }
        if self.atras.len() > SALTOS {
            self.atras.remove(0);
        }
    }
    fn ve_a_lugar(&mut self, s: &Lugar) {
        let i = s.pagina.min(self.paginas() - 1);
        let (w, h) = self.plano.medidas(i);
        let (px, py) = self.mira(i).a(self.libro.medidas(i), s.x.unwrap_or(0.0) as f64, s.y.unwrap_or(0.0) as f64);
        // de lado, lo que era la altura es la anchura
        let (hay_x, hay_y) = if self.giro % 2 == 1 { (s.y.is_some(), s.x.is_some()) } else { (s.x.is_some(), s.y.is_some()) };
        // con la página entera a la vista no hay nada que afinar
        if hay_y && self.ajuste != Ajuste::Pagina && py > AIRE {
            self.vuelve((i, py / h, AIRE * self.normal));
        } else {
            self.ve_a(i);
        }
        // de lado, solo si no se ve
        if hay_x && (0.0..=w).contains(&px) {
            let x = (self.plano.esquina(i).0 + px) * self.escala - self.x;
            if x < 0.0 || x > self.w as f64 * 0.9 {
                self.desplaza(x - AIRE * self.normal, 0.0);
            }
        }
    }
    pub fn hay_atras(&self) -> bool {
        !self.atras.is_empty()
    }
    pub fn hay_adelante(&self) -> bool {
        !self.adelante.is_empty()
    }
    /// Vuelve a donde se estaba antes del último salto.
    pub fn atras(&mut self) {
        if let Some((i, f)) = self.atras.pop() {
            self.adelante.push(self.donde());
            self.ve_justo((i, self.con_recorte(i, f), 0.0));
        }
    }
    /// Deshace el volver.
    pub fn adelante(&mut self) {
        if let Some((i, f)) = self.adelante.pop() {
            self.atras.push(self.donde());
            self.ve_justo((i, self.con_recorte(i, f), 0.0));
        }
    }
}
