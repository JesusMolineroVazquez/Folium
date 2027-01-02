//! Seleccionar y buscar.
use super::*;
use crate::busca::Marcha;

impl Vista {
    /// La página que hay en un punto de la ventana, o la más cercana, y qué punto de ella es, como si se viera entera y derecha.
    pub(super) fn punto(&self, x: f64, y: f64) -> (usize, f64, f64) {
        let (x, y) = ((self.x + x) / self.escala, (self.y + y) / self.escala);
        let i = self.plano.al_lado(self.en(y), x);
        let e = self.plano.esquina(i);
        let (x, y) = self.mira(i).de(self.libro.medidas(i), x - e.0, y - e.1);
        (i, x, y)
    }
    /// La letra que hay ahí, si la página ya se ha leído.
    fn letra(&self, x: f64, y: f64) -> Option<Sitio> {
        let (i, x, y) = self.punto(x, y);
        let t = self.libro.texto_hecho(i)?;
        t.letra_en(x, y, 3.0 * self.normal / self.escala).map(|k| (i, k))
    }
    pub fn hay_letra(&self, x: f64, y: f64) -> bool {
        self.letra(x, y).is_some()
    }
    fn sitio(&self, x: f64, y: f64) -> Sitio {
        let (i, x, y) = self.punto(x, y);
        (i, self.libro.texto(i).hueco_en(x, y))
    }
    /// Empieza a seleccionar.
    pub fn coge(&mut self, x: f64, y: f64) {
        let s = self.sitio(x, y);
        self.sel = Some((s, s));
        self.base = None;
    }
    /// Selecciona la palabra, o la línea, que hay en ese punto.
    pub fn coge_mas(&mut self, x: f64, y: f64, linea: bool) -> bool {
        let Some((i, k)) = self.letra(x, y) else { return false };
        let t = self.libro.texto(i);
        let (a, b) = if linea { t.linea(k) } else { t.palabra(k) };
        self.sel = Some(((i, a), (i, b)));
        self.base = self.sel;
        true
    }
    /// Lleva la selección hasta ese punto.
    pub fn estira_hasta(&mut self, x: f64, y: f64) {
        let s = self.sitio(x, y);
        if let Some(q) = &mut self.sel {
            *q = match self.base {
                // de palabra en palabra se vuelve por donde se vino
                Some((a, b)) => {
                    if s < a {
                        (b, s)
                    } else {
                        (a, s.max(b))
                    }
                }
                None => (q.0, s),
            };
        }
    }
    pub fn coge_todo(&mut self) {
        self.sel = Some(((0, 0), (self.paginas() - 1, usize::MAX)));
        self.base = None;
    }
    pub fn suelta(&mut self) {
        self.sel = None;
        self.base = None;
    }
    /// Lo seleccionado, de principio a fin.
    pub fn seleccion(&self) -> Option<(Sitio, Sitio)> {
        self.sel.map(|(a, b)| (a.min(b), a.max(b))).filter(|(a, b)| a != b)
    }
    /// Busca desde la página que se está viendo. Sin nada que buscar, lo deja.
    pub fn busca(&mut self, que: &str) {
        self.actual = None;
        self.busqueda = None;
        self.espera = !que.trim().is_empty();
        if self.espera {
            // taparía lo encontrado
            self.suelta();
            self.busqueda = Some(Busqueda::nueva(self.libro.clone(), que, self.pagina(), self.avisa.clone()));
        }
    }
    /// Pasa a la siguiente o a la anterior.
    pub fn salta(&mut self, adelante: bool) {
        let Some(b) = &self.busqueda else { return };
        let v = match self.actual {
            Some(v) => b.otra(v, adelante),
            None => b.primera(),
        };
        if let Some(v) = v {
            self.espera = false;
            self.ensena(v);
        }
    }
    /// Las que se han encontrado, con su frase.
    pub fn encontradas(&self) -> Vec<(Vez, [String; 3])> {
        self.busqueda.as_ref().map(|b| b.lista()).unwrap_or_default()
    }
    /// La que se está enseñando.
    pub fn actual(&self) -> Option<Vez> {
        self.actual
    }
    /// Enseña una de ellas.
    pub fn ve_a_vez(&mut self, v: Vez) {
        self.espera = false;
        self.ensena(v);
    }
    /// Qué número hace la que se enseña, y cómo va la búsqueda.
    pub fn cuenta(&self) -> Option<(usize, Marcha)> {
        let b = self.busqueda.as_ref()?;
        Some((self.actual.map_or(0, |v| b.numero(v)), b.marcha()))
    }
    pub(super) fn ensena(&mut self, v: Vez) {
        self.actual = Some(v);
        let Some((a, b)) = self.busqueda.as_ref().and_then(|b| b.en(v.0)).and_then(|h| h.get(v.1).copied()) else { return };
        let t = self.libro.texto(v.0);
        let q = t.cajas(a as usize, b as usize);
        let Some(q) = q.first() else { return };
        if self.de_una && self.plano.fila(v.0) != self.fila {
            self.ve_a(v.0);
        }
        let (px, py) = self.plano.esquina(v.0);
        let (m, d) = (self.mira(v.0).matriz(self.libro.medidas(v.0)), (f64::MAX, f64::MIN));
        let ((x0, x1), (y0, y1)) = q.as_chunks::<2>().0.iter().map(|p| m.ap(p[0] as f64, p[1] as f64)).fold((d, d), |r, p| ((r.0 .0.min(p.0), r.0 .1.max(p.0)), (r.1 .0.min(p.1), r.1 .1.max(p.1))));
        let e = self.escala;
        let (x0, x1) = ((px + x0) * e - self.x, (px + x1) * e - self.x);
        let (y0, y1) = ((py + y0) * e - self.y, (py + y1) * e - self.y);
        let (w, h) = (self.w as f64, self.h as f64);
        // si ya se ve bien, no se mueve nada
        let dx = if x0 >= 0.03 * w && x1 <= 0.97 * w { 0.0 } else { ((x0 + x1) / 2.0 - w / 2.0).min(x0 - 0.05 * w) };
        let dy = if y0 >= 0.12 * h && y1 <= 0.9 * h { 0.0 } else { (y0 + y1) / 2.0 - 0.4 * h };
        self.desplaza(dx, dy);
    }
}
