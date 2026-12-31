//! Lo que se ve en la ventana: qué parte del documento, a qué tamaño, y cómo se compone con las teselas hechas.
use crate::libro::Libro;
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
}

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
            let (l, m, a) = (Arc::downgrade(&libro), medidas.clone(), avisa.clone());
            std::thread::spawn(move || {
                let mut v = Vec::with_capacity(n);
                for i in 0..n {
                    // si se ha cerrado el documento, se deja
                    let Some(l) = l.upgrade() else { return };
                    let (w, h) = l.medidas(i);
                    v.push((w as f32, h as f32));
                }
                *m.lock().unwrap() = Some(v);
                a();
            });
        }
        let taller = Taller::nuevo(libro.clone(), tope, Box::new(move || avisa()));
        Vista { libro, taller, plano, medidas, w: 1, h: 1, escala: normal, normal, ajuste: Ajuste::Ancho, x: 0.0, y: 0.0, noche: false }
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
            pide.extend(ks);
        }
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
        entero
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
