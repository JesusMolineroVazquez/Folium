//! Lo que se ve en la ventana: qué parte del documento, a qué tamaño, y cómo se compone con las teselas hechas.
use crate::busca::{Busqueda, Vez};
use crate::lector::Lector;
use crate::libro::{Libro, Sitio};
use crate::margenes::{Caja, Recortes};
use crate::mira::Mira;
use crate::plano::{Plano, Reparto, HUECO};
use crate::taller::Taller;
use folium_core::anota::Punto;
use folium_core::enganche::Enganche;
use folium_core::indice::Entrada;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

mod encima;
mod figuras;
mod hueco;
mod letras;
mod pinta;
mod saltos;
pub use figuras::puntas;
pub use hueco::{grosor_de_mano, Rubrica};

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
    /// Lo que miden las páginas enteras y derechas.
    originales: Vec<(f32, f32)>,
    reparto: Reparto,
    /// Cuartos de vuelta hacia la derecha.
    giro: u8,
    /// Si se recortan los márgenes, quién mira por dónde, y por dónde va cada página.
    recortes: Option<Recortes>,
    cajas: Vec<Option<Caja>>,
    /// Solo se ve una fila: se pasa de una a otra en vez de ir seguidas.
    de_una: bool,
    /// Cuál, si es así.
    fila: usize,
    /// Las páginas que llevan una cinta puesta.
    pub marcadas: Vec<usize>,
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
    trazos: Vec<encima::Trazo>,
    dibujo: Option<encima::Dibujo>,
    figura: Option<figuras::Figura>,
    /// Lo que se va a medir se engancha a las esquinas y a las líneas del plano.
    pub iman: bool,
    /// A qué se engancharía el primer punto, y la página que se está leyendo para saberlo.
    apuntado: Option<(usize, Punto, Enganche)>,
    leyendo: Arc<AtomicUsize>,
    hueco: Option<hueco::Hueco>,
    /// Lo elegido para moverlo: en qué página y qué ocupa.
    pub marco: Option<(usize, [f32; 4])>,
    /// Se puede mover, pero no cambiar de tamaño.
    pub marco_fijo: bool,
    /// Los puntos que se le pueden mover a lo que tiene el marco.
    pub puntas: Option<(usize, Vec<Punto>)>,
    /// Si se señalan los campos que se pueden rellenar.
    pub campos: bool,
}

impl Vista {
    /// `normal`, los píxeles por punto del 100 %; `avisa` se llama desde otros hilos cuando hay algo nuevo que enseñar.
    pub fn nueva(libro: Arc<Libro>, normal: f64, tope: usize, avisa: Arc<dyn Fn() + Send + Sync>) -> Vista {
        let n = libro.paginas();
        let primera = libro.medidas(0);
        let plano = Plano::nuevo(n, primera);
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
        Vista { lector, avisa, sel: None, base: None, busqueda: None, actual: None, espera: false, marcas: vec![], indice, atras: vec![], adelante: vec![], libro, taller, plano, originales: vec![(primera.0 as f32, primera.1 as f32); n], reparto: Reparto::default(), giro: 0, recortes: None, cajas: vec![], de_una: false, fila: 0, marcadas: vec![], medidas, w: 1, h: 1, escala: normal, normal, ajuste: Ajuste::Ancho, x: 0.0, y: 0.0, noche: false, trazos: vec![], dibujo: None, figura: None, iman: true, apuntado: None, leyendo: Arc::new(AtomicUsize::new(usize::MAX)), puntas: None, hueco: None, marco: None, marco_fijo: false, campos: true }
    }

    /// Deja de verse, o se vuelve a ver: mientras no se vea no dibuja nada, y solo puede guardar `tope` bytes de lo dibujado.
    pub fn descansa(&self, tope: usize) {
        self.taller.pide(&[]);
        self.taller.pide_minis(&[]);
        self.taller.pon_tope(tope);
        self.libro.aligera();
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
        self.en((self.y + self.h as f64 * 0.4) / self.escala)
    }
    /// La primera página de la fila que hay a esa altura del plano, de las que se pueden ver ahora.
    fn en(&self, y: f64) -> usize {
        if self.de_una {
            self.plano.de_fila(self.fila).start
        } else {
            self.plano.en(y)
        }
    }
    /// Las páginas que van en la misma fila que la que se ve.
    pub fn juntas(&self) -> std::ops::Range<usize> {
        self.plano.de_fila(self.plano.fila(self.pagina()))
    }
    /// Cómo se está viendo una página.
    fn mira(&self, i: usize) -> Mira {
        Mira::nueva(self.giro, self.cajas.get(i).copied().flatten())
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
    /// Para la barra de desplazamiento: por dónde se va, lo que se ve y cuánto hay, en píxeles o en filas.
    pub fn barra(&self) -> (f64, f64, f64) {
        if self.de_una {
            (self.fila as f64, 1.0, self.plano.filas() as f64)
        } else {
            (self.y, self.h as f64, self.plano.total().1 * self.escala)
        }
    }
    /// Va a donde se ha llevado la barra.
    pub fn a_barra(&mut self, p: f64) {
        if self.de_una {
            let f = (p.round().max(0.0) as usize).min(self.plano.filas() - 1);
            if f != self.fila {
                self.ve_a(self.plano.de_fila(f).start);
            }
        } else {
            self.desplaza(0.0, p - self.y);
        }
    }
    fn tope_escala(&self) -> (f64, f64) {
        (self.normal * 0.05, self.normal * 64.0)
    }
    fn acota(&mut self) {
        let (_, _, w, _) = self.recorrido();
        let (vw, vh) = (self.w as f64, self.h as f64);
        let (y0, y1) = self.topes();
        // lo que cabe entero se centra
        self.x = if w <= vw { (w - vw) / 2.0 } else { self.x.clamp(0.0, w - vw) }.round();
        self.y = if y1 - y0 <= vh { (y0 + y1 - vh) / 2.0 } else { self.y.clamp(y0, y1 - vh) }.round();
    }
    /// Dónde empieza y dónde acaba lo que se puede recorrer, en píxeles.
    fn topes(&self) -> (f64, f64) {
        if self.de_una {
            let t = self.plano.tramo(self.fila);
            ((t.0 - HUECO) * self.escala, (t.1 + HUECO) * self.escala)
        } else {
            (0.0, self.plano.total().1 * self.escala)
        }
    }
    /// Yendo de una en una, ya no queda nada que ver de esta hacia ese lado.
    pub fn al_borde(&self, abajo: bool) -> bool {
        let (y0, y1) = self.topes();
        let vh = self.h as f64;
        self.de_una && (y1 - y0 <= vh + 1.0 || if abajo { self.y + vh >= y1 - 1.0 } else { self.y <= y0 + 1.0 })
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
        let i = self.en(v);
        (i, (v - self.plano.esquina(i).1) / self.plano.medidas(i).1, y)
    }
    fn vuelve(&mut self, (i, f, y): (usize, f64, f64)) {
        let (_, py) = self.plano.esquina(i);
        self.fila = self.plano.fila(i);
        self.y = (py + f * self.plano.medidas(i).1) * self.escala - y;
        self.acota();
    }
    fn reajusta(&mut self, c: (usize, f64, f64)) {
        let t = self.plano.total();
        let (vw, vh) = (self.w as f64, self.h as f64);
        let e = match self.ajuste {
            Ajuste::Ancho => vw / t.0,
            Ajuste::Pagina => {
                let (y0, y1) = self.plano.tramo(self.plano.fila(c.0));
                (vw / t.0).min(vh / (y1 - y0 + 2.0 * HUECO))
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
        let i = i.min(self.paginas() - 1);
        self.ve_justo((i, 0.0, 0.0));
        self.vuelve((i, 0.0, HUECO * self.escala));
    }
    /// Deja arriba la parte `f`, de 0 a 1, de la página `i`, contando con los márgenes aunque no se vean.
    pub fn ve_a_punto(&mut self, i: usize, f: f64) {
        let i = i.min(self.paginas() - 1);
        self.ve_justo((i, self.con_recorte(i, f), 0.0));
        // lo mismo que se descuenta en `marca`: si no, cada vez que se abriera se habría movido un poco
        self.vuelve((i, self.con_recorte(i, f), HUECO * self.escala));
    }
    /// Va ahí, a su tamaño si se ajusta a la página.
    fn ve_justo(&mut self, c: (usize, f64, f64)) {
        if self.ajuste == Ajuste::Pagina {
            self.reajusta(c);
        }
        self.vuelve(c);
    }
    /// Pasa a las páginas que van después, o antes. Falso si no las hay.
    pub fn pasa(&mut self, adelante: bool) -> bool {
        let r = self.juntas();
        let i = if adelante { Some(r.end).filter(|i| *i < self.paginas()) } else { r.start.checked_sub(1) };
        // de dos en dos, a la primera de las dos
        let i = i.map(|i| self.plano.de_fila(self.plano.fila(i)).start);
        self.ve_a(i.unwrap_or(r.start));
        i.is_some()
    }
    /// Baja hasta el final de lo que se puede ver.
    pub fn al_final(&mut self) {
        self.y = f64::MAX;
        self.acota();
    }
    /// Por dónde va la lectura, para recordarlo: la página y qué parte de ella.
    pub fn marca(&self) -> (usize, f64) {
        let c = self.ancla(HUECO * self.escala);
        (c.0, self.sin_recorte(c.0, c.1.clamp(0.0, 1.0)))
    }
    /// Si se ha ampliado a mano, cuánto, y qué parte de lo ancho de la página queda en medio: con `marca`, para volver al mismo sitio.
    pub fn zoom(&self) -> Option<(f64, f64)> {
        let i = self.marca().0;
        let medio = (self.x + self.w as f64 / 2.0) / self.escala - self.plano.esquina(i).0;
        (self.ajuste == Ajuste::Libre).then(|| (self.escala / self.normal, medio / self.plano.medidas(i).0))
    }
    /// Vuelve a donde dijeron `marca` y `zoom`.
    pub fn vuelve_a(&mut self, i: usize, f: f64, zoom: Option<(f64, f64)>) {
        let i = i.min(self.paginas() - 1);
        if let Some((z, _)) = zoom.filter(|z| z.0.is_finite() && z.1.is_finite()) {
            let l = self.tope_escala();
            self.ajuste = Ajuste::Libre;
            self.escala = (z * self.normal).clamp(l.0, l.1);
        }
        self.ve_a_punto(i, f);
        if let Some((_, lado)) = zoom.filter(|z| z.1.is_finite()) {
            self.x = (self.plano.esquina(i).0 + lado * self.plano.medidas(i).0) * self.escala - self.w as f64 / 2.0;
            self.acota();
        }
    }
    /// De la parte de lo que se ve de una página, a la de la página con sus márgenes.
    fn sin_recorte(&self, i: usize, f: f64) -> f64 {
        self.de_mirar(i, self.mira(i), Mira::nueva(self.giro, None), f)
    }
    fn con_recorte(&self, i: usize, f: f64) -> f64 {
        self.de_mirar(i, Mira::nueva(self.giro, None), self.mira(i), f)
    }
    fn de_mirar(&self, i: usize, a: Mira, b: Mira, f: f64) -> f64 {
        // lo de fuera de la página sigue fuera
        if a == b || f <= 0.0 || f >= 1.0 {
            f
        } else {
            a.pasa(&b, self.libro.medidas(i), f).clamp(0.0, 1.0)
        }
    }

    // ---- cómo se ven ----

    /// Vuelve a colocar las páginas tras cambiar algo, sin que se mueva lo que se está viendo.
    fn recoloca(&mut self, cambia: impl FnOnce(&mut Self)) {
        let c = self.ancla(0.0);
        self.recoloca_en(c, cambia);
    }
    fn recoloca_en(&mut self, (i, f, y): (usize, f64, f64), cambia: impl FnOnce(&mut Self)) {
        let antes = self.mira(i);
        cambia(self);
        let ve = |v: &Self, i: usize, m: &(f32, f32)| {
            let m = v.mira(i).medidas((m.0 as f64, m.1 as f64));
            (m.0 as f32, m.1 as f32)
        };
        let medidas = self.originales.iter().enumerate().map(|(i, m)| ve(self, i, m)).collect();
        self.plano = Plano::de(medidas, self.reparto);
        let ahora = self.mira(i);
        // girada ya no tiene arriba lo mismo: se empieza por el principio
        let f = if antes.giro != ahora.giro { -HUECO / self.plano.medidas(i).1 } else { self.de_mirar(i, antes, ahora, f) };
        self.reajusta((i, f, y));
    }
    pub fn giro(&self) -> u8 {
        self.giro
    }
    /// Cuartos de vuelta hacia la derecha.
    pub fn gira(&mut self, giro: u8) {
        if giro % 4 != self.giro {
            self.recoloca(|v| v.giro = giro % 4);
        }
    }
    pub fn reparto(&self) -> Reparto {
        self.reparto
    }
    pub fn reparte(&mut self, r: Reparto) {
        if r != self.reparto {
            // lo que queda quieto es la página que se dice que se ve, no la que asoma por arriba
            let c = self.ancla(self.h as f64 * 0.4);
            self.recoloca_en(c, |v| v.reparto = r);
        }
    }
    pub fn de_una(&self) -> bool {
        self.de_una
    }
    /// De una en una (o de dos en dos), en vez de todas seguidas.
    pub fn pon_de_una(&mut self, si: bool) {
        if si != self.de_una {
            let i = self.pagina();
            self.de_una = si;
            self.ve_a(i);
        }
    }
    pub fn recorta(&self) -> bool {
        self.recortes.is_some()
    }
    /// Quita los márgenes de las páginas, en cuanto se sepa por dónde.
    pub fn pon_recorte(&mut self, si: bool) {
        if si && self.recortes.is_none() {
            self.recortes = Some(Recortes::nuevos(self.libro.clone(), self.avisa.clone()));
        } else if !si && self.recortes.is_some() {
            self.recoloca(|v| {
                v.recortes = None;
                v.cajas.clear();
            });
        }
    }
    /// Si ya se saben las medidas de todas las páginas, las coloca sin que se mueva lo que se está viendo.
    pub fn pon_al_dia(&mut self) {
        let m = self.medidas.lock().unwrap().take();
        let cajas = self.recortes.as_ref().is_some_and(|r| r.nuevo());
        if m.is_some() || cajas {
            self.recoloca(|v| {
                if let Some(m) = m {
                    v.originales = m;
                }
                if let Some(r) = &v.recortes {
                    v.cajas = r.cajas(v.originales.iter().map(|m| (m.0 as f64, m.1 as f64)));
                }
            });
        }
        if self.espera {
            if let Some(v) = self.busqueda.as_ref().and_then(|b| b.primera()) {
                self.espera = false;
                self.ensena(v);
            }
        }
    }
}

