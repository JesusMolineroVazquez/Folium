//! Lo que se ve en la ventana: qué parte del documento, a qué tamaño, y cómo se compone con las teselas hechas.
use crate::busca::{Busqueda, Vez};
use crate::lector::Lector;
use crate::libro::{Libro, Sitio};
use crate::plano::Plano;
use crate::taller::Taller;
use folium_core::indice::Entrada;
use std::sync::{Arc, Mutex, OnceLock};

mod letras;
mod pinta;
mod saltos;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ajuste {
    /// La página ocupa el ancho de la ventana.
    Ancho,
    /// La página entera cabe en la ventana.
    Pagina,
    Libre,
}

pub struct Vista {
    pub libro: Arc<Libro>,
    taller: Taller,
    plano: Plano,
    /// Las medidas de verdad, cuando estén todas.
    medidas: Arc<Mutex<Option<Vec<(f32, f32)>>>>,
    w: usize,
    h: usize,
    /// Píxeles por punto.
    escala: f64,
    /// Lo que valdría 100 %.
    pub normal: f64,
    ajuste: Ajuste,
    /// Lo desplazado, en píxeles.
    x: f64,
    y: f64,
    pub noche: bool,
    lector: Lector,
    avisa: Arc<dyn Fn() + Send + Sync>,
    /// Lo seleccionado: donde se empezó y donde se va.
    sel: Option<(Sitio, Sitio)>,
    /// Lo que se cogió de primeras, si fue una palabra o una línea: no se suelta al estirar.
    base: Option<(Sitio, Sitio)>,
    busqueda: Option<Busqueda>,
    /// La que se está enseñando.
    actual: Option<Vez>,
    /// Aún no se sabe cuál es la primera.
    espera: bool,
    marcas: Vec<u8>,
    /// El índice, en cuanto se haya leído.
    indice: Arc<OnceLock<Vec<Entrada>>>,
    /// Por dónde se iba antes de cada salto, y lo que se ha deshecho.
    atras: Vec<(usize, f64)>,
    adelante: Vec<(usize, f64)>,
}

impl Vista {
    /// `normal`, los píxeles por punto del 100 %; `avisa` se llama desde otros hilos cuando hay algo nuevo que enseñar.
    pub fn nueva(libro: Arc<Libro>, normal: f64, tope: usize, avisa: Arc<dyn Fn() + Send + Sync>) -> Vista {
        let n = libro.paginas();
        let plano = Plano::nuevo(n, libro.medidas(0));
        let medidas = Arc::new(Mutex::new(None));
        let indice: Arc<OnceLock<Vec<Entrada>>> = Default::default();
        {
            // el índice no espera a las medidas, que tardan más
            let (l, n, a) = (libro.clone(), indice.clone(), avisa.clone());
            std::thread::spawn(move || {
                let _ = n.set(l.indice());
                a();
            });
        }
        {
            // las páginas pueden ser un millón: se miden aparte
            let (l, m, a) = (libro.clone(), medidas.clone(), avisa.clone());
            std::thread::spawn(move || {
                // si aquí queda el único que lo usa, es que se ha cerrado
                let v = l.todas_las_medidas(|| Arc::strong_count(&l) > 1);
                *m.lock().unwrap() = Some(v);
                a();
            });
        }
        let a = avisa.clone();
        let taller = Taller::nuevo(libro.clone(), tope, Box::new(move || a()));
        let lector = Lector::nuevo(libro.clone(), avisa.clone());
        Vista { lector, avisa, sel: None, base: None, busqueda: None, actual: None, espera: false, marcas: vec![], indice, atras: vec![], adelante: vec![], libro, taller, plano, medidas, w: 1, h: 1, escala: normal, normal, ajuste: Ajuste::Ancho, x: 0.0, y: 0.0, noche: false }
    }

    /// ¿Queda algo por dibujar?
    pub fn ocupada(&self) -> bool {
        self.taller.ocupado()
    }

    // ---- dónde estamos ----

    pub fn paginas(&self) -> usize {
        self.plano.paginas()
    }
    /// La página que ocupa el centro de la ventana, desde 0.
    pub fn pagina(&self) -> usize {
        self.plano.en((self.y + self.h as f64 * 0.4) / self.escala)
    }
    pub fn escala(&self) -> f64 {
        self.escala
    }
    pub fn ajuste(&self) -> Ajuste {
        self.ajuste
    }
    /// Lo desplazado y lo que mide todo, en píxeles: (x, y, ancho, alto).
    pub fn recorrido(&self) -> (f64, f64, f64, f64) {
        let t = self.plano.total();
        (self.x, self.y, t.0 * self.escala, t.1 * self.escala)
    }
    fn tope_escala(&self) -> (f64, f64) {
        (self.normal * 0.05, self.normal * 64.0)
    }
    fn acota(&mut self) {
        let (_, _, w, h) = self.recorrido();
        let (vw, vh) = (self.w as f64, self.h as f64);
        // lo que cabe entero se centra
        self.x = if w <= vw { (w - vw) / 2.0 } else { self.x.clamp(0.0, w - vw) }.round();
        self.y = if h <= vh { (h - vh) / 2.0 } else { self.y.clamp(0.0, h - vh) }.round();
    }

    // ---- moverse ----

    pub fn medida(&mut self, w: usize, h: usize) {
        if (w, h) != (self.w, self.h) {
            let c = self.ancla(0.0);
            (self.w, self.h) = (w.max(1), h.max(1));
            self.reajusta(c);
        }
    }
    pub fn ajusta(&mut self, a: Ajuste) {
        let c = self.ancla(0.0);
        self.ajuste = a;
        self.reajusta(c);
    }
    /// Qué página y qué parte de ella está a `y` píxeles del borde de arriba.
    fn ancla(&self, y: f64) -> (usize, f64, f64) {
        let v = (self.y + y) / self.escala;
        let i = self.plano.en(v);
        (i, (v - self.plano.esquina(i).1) / self.plano.medidas(i).1, y)
    }
    fn vuelve(&mut self, (i, f, y): (usize, f64, f64)) {
        let (_, py) = self.plano.esquina(i);
        self.y = (py + f * self.plano.medidas(i).1) * self.escala - y;
        self.acota();
    }
    fn reajusta(&mut self, c: (usize, f64, f64)) {
        let t = self.plano.total();
        let (vw, vh) = (self.w as f64, self.h as f64);
        let e = match self.ajuste {
            Ajuste::Ancho => vw / t.0,
            Ajuste::Pagina => {
                let m = self.plano.medidas(c.0);
                (vw / t.0).min(vh / (m.1 + 2.0 * crate::plano::HUECO))
            }
            Ajuste::Libre => self.escala,
        };
        let l = self.tope_escala();
        // un documento descomunal también tiene que caber
        self.escala = if self.ajuste == Ajuste::Libre { e.clamp(l.0, l.1) } else { e };
        self.vuelve(c);
    }
    pub fn desplaza(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
        self.acota();
    }
    /// Amplía `k` veces dejando quieto el punto (cx, cy) de la ventana.
    pub fn amplia(&mut self, k: f64, cx: f64, cy: f64) {
        let l = self.tope_escala();
        let e = (self.escala * k).clamp(l.0.min(self.escala), l.1.max(self.escala));
        let k = e / self.escala;
        self.ajuste = Ajuste::Libre;
        self.escala = e;
        self.x = (self.x + cx) * k - cx;
        self.y = (self.y + cy) * k - cy;
        self.acota();
    }
    /// Deja la página `i` arriba del todo.
    pub fn ve_a(&mut self, i: usize) {
        self.ve_a_punto(i.min(self.paginas() - 1), 0.0);
    }
    /// Deja arriba la parte `f`, de 0 a 1, de la página `i`.
    pub fn ve_a_punto(&mut self, i: usize, f: f64) {
        if self.ajuste == Ajuste::Pagina {
            self.reajusta((i, f, 0.0));
        }
        // lo mismo que se descuenta en `marca`: si no, cada vez que se abriera se habría movido un poco
        self.vuelve((i, f, crate::plano::HUECO * self.escala));
    }
    /// Por dónde va la lectura, para recordarlo: la página y qué parte de ella.
    pub fn marca(&self) -> (usize, f64) {
        let c = self.ancla(crate::plano::HUECO * self.escala);
        (c.0, c.1.clamp(0.0, 1.0))
    }
    /// Si ya se saben las medidas de todas las páginas, las coloca sin que se mueva lo que se está viendo.
    pub fn pon_al_dia(&mut self) {
        let m = self.medidas.lock().unwrap().take();
        if let Some(m) = m {
            let c = self.ancla(0.0);
            self.plano = Plano::de(m);
            self.reajusta(c);
        }
        if self.espera {
            if let Some(v) = self.busqueda.as_ref().and_then(|b| b.primera()) {
                self.espera = false;
                self.ensena(v);
            }
        }
    }
}

