//! Lo que se ve en la ventana: qué parte del documento, a qué tamaño, y cómo se compone con las teselas hechas.
use crate::busca::{Busqueda, Marcha, Vez};
use crate::lector::Lector;
use crate::libro::{Libro, Sitio};
use crate::plano::Plano;
use crate::taller::{en_pixeles, Clave, Taller, Tesela, LADO};
use std::sync::{Arc, Mutex};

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
}

/// De qué va marcado cada píxel.
const SELECCION: u8 = 1;
const HALLADO: u8 = 2;
const ACTUAL: u8 = 3;

const FONDO: u32 = 0xFFE4E5E8;
const FONDO_NOCHE: u32 = 0xFF17181A;

impl Vista {
    /// `normal`, los píxeles por punto del 100 %; `avisa` se llama desde otros hilos cuando hay algo nuevo que enseñar.
    pub fn nueva(libro: Arc<Libro>, normal: f64, tope: usize, avisa: Arc<dyn Fn() + Send + Sync>) -> Vista {
        let n = libro.paginas();
        let plano = Plano::nuevo(n, libro.medidas(0));
        let medidas = Arc::new(Mutex::new(None));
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
        Vista { lector, avisa, sel: None, base: None, busqueda: None, actual: None, espera: false, marcas: vec![], libro, taller, plano, medidas, w: 1, h: 1, escala: normal, normal, ajuste: Ajuste::Ancho, x: 0.0, y: 0.0, noche: false }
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
        let m = if f == 0.0 { crate::plano::HUECO * self.escala } else { 0.0 };
        self.vuelve((i, f, m));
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

    // ---- seleccionar ----

    /// La página que hay en un punto de la ventana, o la más cercana, y qué punto de ella es.
    fn punto(&self, x: f64, y: f64) -> (usize, f64, f64) {
        let (x, y) = ((self.x + x) / self.escala, (self.y + y) / self.escala);
        let i = self.plano.en(y);
        let e = self.plano.esquina(i);
        (i, x - e.0, y - e.1)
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

    // ---- buscar ----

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
    /// Qué número hace la que se enseña, y cómo va la búsqueda.
    pub fn cuenta(&self) -> Option<(usize, Marcha)> {
        let b = self.busqueda.as_ref()?;
        Some((self.actual.map_or(0, |v| b.numero(v)), b.marcha()))
    }
    fn ensena(&mut self, v: Vez) {
        self.actual = Some(v);
        let Some((a, b)) = self.busqueda.as_ref().and_then(|b| b.en(v.0)).and_then(|h| h.get(v.1).copied()) else { return };
        let t = self.libro.texto(v.0);
        let q = t.cajas(a as usize, b as usize);
        let Some(q) = q.first() else { return };
        let (px, py) = self.plano.esquina(v.0);
        let ex = |k: usize| q.iter().skip(k).step_by(2).fold((f32::MAX, f32::MIN), |m, x| (m.0.min(*x), m.1.max(*x)));
        let ((x0, x1), (y0, y1)) = (ex(0), ex(1));
        let e = self.escala;
        let (x0, x1) = ((px + x0 as f64) * e - self.x, (px + x1 as f64) * e - self.x);
        let (y0, y1) = ((py + y0 as f64) * e - self.y, (py + y1 as f64) * e - self.y);
        let (w, h) = (self.w as f64, self.h as f64);
        // si ya se ve bien, no se mueve nada
        let dx = if x0 >= 0.03 * w && x1 <= 0.97 * w { 0.0 } else { ((x0 + x1) / 2.0 - w / 2.0).min(x0 - 0.05 * w) };
        let dy = if y0 >= 0.12 * h && y1 <= 0.9 * h { 0.0 } else { (y0 + y1) / 2.0 - 0.4 * h };
        self.desplaza(dx, dy);
    }

    // ---- dibujar ----

    /// Las páginas que se ven y dónde caen en la ventana: (página, x, y, ancho, alto).
    pub fn visibles(&self) -> Vec<(usize, i64, i64, usize, usize)> {
        let mut v = vec![];
        let mut i = self.plano.en(self.y / self.escala);
        while i < self.paginas() {
            let q = self.caja(i);
            if q.2 >= self.h as i64 {
                break;
            }
            v.push(q);
            i += 1;
        }
        v
    }
    fn caja(&self, i: usize) -> (usize, i64, i64, usize, usize) {
        let (px, py) = self.plano.esquina(i);
        let (w, h) = en_pixeles(self.plano.medidas(i), self.escala);
        (i, (px * self.escala - self.x).round() as i64, (py * self.escala - self.y).round() as i64, w, h)
    }
    /// Las teselas que tocan la ventana, agrandada `margen` píxeles por arriba y por abajo.
    fn teselas(&self, (i, x, y, w, h): (usize, i64, i64, usize, usize), margen: i64, v: &mut Vec<Clave>) {
        let l = LADO as i64;
        let (x0, x1) = ((-x).max(0) / l, (self.w as i64 - x).min(w as i64));
        let (y0, y1) = ((-y - margen).max(0) / l, (self.h as i64 + margen - y).min(h as i64));
        for ty in y0..(y1.max(0) + l - 1) / l {
            for tx in x0..(x1.max(0) + l - 1) / l {
                v.push(Clave { pagina: i as u32, escala: self.escala.to_bits(), x: tx as u16, y: ty as u16 });
            }
        }
    }
    /// Pinta la ventana en `sal` (azul, verde, rojo y opacidad) con lo que haya, y pide lo que falte. Verdadero si ya está todo.
    pub fn pinta(&mut self, sal: &mut [u32]) -> bool {
        self.pon_al_dia();
        let (w, h) = (self.w, self.h);
        if sal.len() < w * h {
            return true;
        }
        let sal = &mut sal[..w * h];
        sal.fill(if self.noche { FONDO_NOCHE } else { FONDO });
        let ven = self.visibles();
        let mut pide = vec![];
        let mut entero = true;
        for q in &ven {
            let mut ks = vec![];
            self.teselas(*q, 0, &mut ks);
            let hechas: Vec<_> = ks.iter().map(|k| self.taller.toma(k)).collect();
            if hechas.iter().any(|t| t.is_none()) {
                entero = false;
                self.papel(sal, q);
                for (k, t) in self.taller.otras(q.0 as u32, self.escala.to_bits()) {
                    self.estira(sal, q, &k, &t);
                }
            }
            for (k, t) in ks.iter().zip(&hechas) {
                if let Some(t) = t {
                    self.pon(sal, q.1 + (k.x as usize * LADO) as i64, q.2 + (k.y as usize * LADO) as i64, t);
                }
            }
            let l = LADO as i64;
            let lejos = |k: &Clave| (2 * (q.1 + k.x as i64 * l) + l - w as i64).abs() + (2 * (q.2 + k.y as i64 * l) + l - h as i64).abs();
            pide.extend(ks.into_iter().map(|k| (lejos(&k), k)));
        }
        // primero lo del centro, que es donde se mira
        pide.sort_by_key(|p| p.0);
        let mut pide: Vec<Clave> = pide.into_iter().map(|p| p.1).collect();
        // las de al lado, por si se sigue avanzando
        if let (Some(a), Some(b)) = (ven.first(), ven.last()) {
            let m = self.h as i64;
            for q in &ven {
                self.teselas(*q, m, &mut pide);
            }
            for i in [Some(b.0 + 1), a.0.checked_sub(1), Some(b.0 + 2)].into_iter().flatten().filter(|i| *i < self.paginas()) {
                self.teselas(self.caja(i), m, &mut pide);
            }
        }
        self.taller.pide(&pide);
        self.lector.pide(ven.iter().map(|q| q.0));
        self.marca_letras(sal, &ven);
        entero
    }
    /// Colorea lo seleccionado y lo encontrado.
    fn marca_letras(&mut self, sal: &mut [u32], ven: &[(usize, i64, i64, usize, usize)]) {
        let sel = self.seleccion();
        if sel.is_none() && self.busqueda.is_none() {
            return;
        }
        let mut m = std::mem::take(&mut self.marcas);
        m.clear();
        m.resize(self.w * self.h, 0);
        let mut algo = false;
        for &(i, x, y, w, h) in ven {
            // lo que aún no se ha leído saldrá cuando se lea
            let Some(t) = self.libro.texto_hecho(i) else { continue };
            let d = self.plano.medidas(i);
            let (kx, ky) = (w as f64 / d.0, h as f64 / d.1);
            let mut pon = |a: usize, b: usize, c: u8| {
                for q in t.cajas(a, b) {
                    algo = true;
                    let q: [(f64, f64); 4] = std::array::from_fn(|k| (x as f64 + q[2 * k] as f64 * kx, y as f64 + q[2 * k + 1] as f64 * ky));
                    rellena(&mut m, self.w, self.h, &q, c);
                }
            };
            if let Some(v) = self.busqueda.as_ref().and_then(|b| b.en(i)) {
                for (k, (a, b)) in v.iter().enumerate() {
                    if self.actual != Some((i, k)) {
                        pon(*a as usize, *b as usize, HALLADO);
                    }
                }
                if let Some((a, b)) = self.actual.filter(|c| c.0 == i).and_then(|c| v.get(c.1)) {
                    pon(*a as usize, *b as usize, ACTUAL);
                }
            }
            if let Some((a, b)) = sel.filter(|(a, b)| (a.0..=b.0).contains(&i)) {
                pon(if a.0 == i { a.1 } else { 0 }, if b.0 == i { b.1 } else { usize::MAX }, SELECCION);
            }
        }
        if algo {
            // como un rotulador: de día oscurece el papel y de noche lo aclara
            let c: [[u32; 3]; 3] = if self.noche { [[0x26, 0x4F, 0x86], [0x5C, 0x4C, 0x00], [0xA0, 0x55, 0x00]] } else { [[0x9E, 0xC7, 0xFF], [0xFF, 0xE4, 0x66], [0xFF, 0xA6, 0x3D]] };
            let gira = if self.noche { 0xFF } else { 0 };
            for (o, k) in sal.iter_mut().zip(&m) {
                if *k != 0 {
                    let c = &c[*k as usize - 1];
                    let f = |s: u32, c: u32| (((*o >> s & 255) ^ gira) * (c ^ gira) / 255 ^ gira) << s;
                    *o = 0xFF000000 | f(16, c[0]) | f(8, c[1]) | f(0, c[2]);
                }
            }
        }
        self.marcas = m;
    }
    /// La página en blanco.
    fn papel(&self, sal: &mut [u32], &(_, x, y, w, h): &(usize, i64, i64, usize, usize)) {
        let c = if self.noche { 0xFF000000 } else { 0xFFFFFFFF };
        let (x0, x1) = (x.max(0), (x + w as i64).min(self.w as i64));
        if x0 < x1 {
            for y in y.max(0)..(y + h as i64).min(self.h as i64) {
                sal[y as usize * self.w..][x0 as usize..x1 as usize].fill(c);
            }
        }
    }
    fn pon(&self, sal: &mut [u32], x: i64, y: i64, t: &Tesela) {
        let (x0, x1) = (x.max(0), (x + t.w as i64).min(self.w as i64));
        if x0 >= x1 {
            return;
        }
        let gira = if self.noche { 0x00FFFFFF } else { 0 };
        for yy in y.max(0)..(y + t.h as i64).min(self.h as i64) {
            let f = &t.px[((yy - y) as usize * t.w + (x0 - x) as usize) * 4..];
            for (o, p) in sal[yy as usize * self.w..][x0 as usize..x1 as usize].iter_mut().zip(f.as_chunks::<4>().0) {
                *o = u32::from_le_bytes(*p) ^ gira;
            }
        }
    }
    /// Una tesela de otra escala, estirada a la de ahora.
    fn estira(&self, sal: &mut [u32], &(i, x, y, w, h): &(usize, i64, i64, usize, usize), k: &Clave, t: &Tesela) {
        let (ow, oh) = en_pixeles(self.plano.medidas(i), f64::from_bits(k.escala));
        let (kx, ky) = (w as f64 / ow as f64, h as f64 / oh as f64);
        let (tx, ty) = (x as f64 + (k.x as usize * LADO) as f64 * kx, y as f64 + (k.y as usize * LADO) as f64 * ky);
        let (x0, x1) = (tx.round().max(0.0) as i64, ((tx + t.w as f64 * kx).round() as i64).min(self.w as i64));
        let (y0, y1) = (ty.round().max(0.0) as i64, ((ty + t.h as f64 * ky).round() as i64).min(self.h as i64));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let gira = if self.noche { 0x00FFFFFF } else { 0 };
        let cols: Vec<u32> = (x0..x1).map(|x| (((x as f64 + 0.5 - tx) / kx) as usize).min(t.w - 1) as u32).collect();
        let px = t.px.as_chunks::<4>().0;
        for yy in y0..y1 {
            let f = &px[(((yy as f64 + 0.5 - ty) / ky) as usize).min(t.h - 1) * t.w..][..t.w];
            for (o, c) in sal[yy as usize * self.w..][x0 as usize..x1 as usize].iter_mut().zip(&cols) {
                *o = u32::from_le_bytes(f[*c as usize]) ^ gira;
            }
        }
    }
}

/// Rellena un cuadrilátero convexo.
fn rellena(m: &mut [u8], w: usize, h: usize, q: &[(f64, f64); 4], c: u8) {
    let (y0, y1) = q.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
    for y in (y0.round().max(0.0) as usize)..(y1.round().clamp(0.0, h as f64) as usize) {
        let v = (y as f64 + 0.5).clamp(y0, y1);
        let (mut a, mut b) = (f64::MAX, f64::MIN);
        for i in 0..4 {
            let (p, r) = (q[i], q[(i + 1) % 4]);
            if p.1.min(r.1) <= v && v <= p.1.max(r.1) {
                let xs = if p.1 == r.1 { [p.0, r.0] } else { [p.0 + (r.0 - p.0) * (v - p.1) / (r.1 - p.1); 2] };
                for x in xs {
                    a = a.min(x);
                    b = b.max(x);
                }
            }
        }
        let (a, b) = (a.round().clamp(0.0, w as f64) as usize, b.round().clamp(0.0, w as f64) as usize);
        if a < b {
            m[y * w..][a..b].fill(c);
        }
    }
}
