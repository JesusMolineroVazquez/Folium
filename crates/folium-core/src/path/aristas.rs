//! Los lados de lo que se rellena, listos para el `raster`.
use super::*;

/// Un segmento listo para rellenar.
#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    /// Cuántas veces está.
    pub n: i32,
}

/// Recoge segmentos y descarta los que no pueden tocar `r`.
pub struct Aristas {
    pub v: Vec<Seg>,
    pub r: Rect,
    pub caja: Rect,
    /// En trazados con millones de puntos, los últimos vistos: los que se repiten se apuntan una sola vez.
    vistos: Vec<Seg>,
    /// Donde se pintan directamente las piezas de un trazo que tiene muchísimas.
    pub tapado: Option<Tapado>,
    /// La memoria para lo anterior.
    pub hueco: Vec<u64>,
}

impl Aristas {
    pub fn new(r: Rect) -> Self {
        Aristas { v: vec![], r, caja: Rect::NADA, vistos: vec![], tapado: None, hueco: vec![] }
    }
    #[inline(always)]
    pub fn seg(&mut self, a: (f64, f64), b: (f64, f64)) {
        let r = &self.r;
        // los de la izquierda cuentan para saber si se está dentro; los demás de fuera, no
        if a.1 == b.1 || (a.1 <= r.y0 && b.1 <= r.y0) || (a.1 >= r.y1 && b.1 >= r.y1) || (a.0 >= r.x1 && b.0 >= r.x1) {
            return;
        }
        if !((a.0 + a.1 + b.0 + b.1).is_finite()) {
            return;
        }
        let (mut a, mut b) = (a, b);
        // recorte vertical, para no perder precisión con coordenadas enormes
        if a.1.min(b.1) < r.y0 - 4.0 || a.1.max(b.1) > r.y1 + 4.0 {
            let k = (b.0 - a.0) / (b.1 - a.1);
            let c = |p: (f64, f64)| {
                let y = p.1.clamp(r.y0 - 1.0, r.y1 + 1.0);
                if y == p.1 {
                    p
                } else {
                    (a.0 + (y - a.1) * k, y)
                }
            };
            let (p, q) = (c(a), c(b));
            a = p;
            b = q;
        }
        self.caja.mas(a.0, a.1);
        self.caja.mas(b.0, b.1);
        let s = Seg { x0: a.0, y0: a.1, x1: b.0, y1: b.1, n: 1 };
        if self.vistos.is_empty() {
            self.v.push(s);
        } else {
            self.repetido(s);
        }
    }
    #[inline(never)]
    fn repetido(&mut self, s: Seg) {
        let mut h = 0u64;
        for x in [s.x0, s.y0, s.x1, s.y1] {
            h = (h.rotate_left(23) ^ x.to_bits()).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
        let o = &mut self.vistos[(h >> 48) as usize];
        if o.n != 0 && (o.x0, o.y0, o.x1, o.y1) == (s.x0, s.y0, s.x1, s.y1) {
            o.n += 1;
            return;
        }
        let v = std::mem::replace(o, s);
        if v.n != 0 {
            self.v.push(v);
        }
    }
    pub fn poli(&mut self, p: &[(f64, f64)]) {
        if p.len() < 2 {
            return;
        }
        for w in p.windows(2) {
            self.seg(w[0], w[1]);
        }
        self.seg(p[p.len() - 1], p[0]);
    }
    /// Un polígono de un trazo, siempre girando en el mismo sentido.
    pub(super) fn convexo(&mut self, p: &[(f64, f64)]) {
        let mut a = 0.0;
        let o = p[0];
        for w in p.windows(2) {
            a += (w[0].0 - o.0) * (w[1].1 - o.1) - (w[1].0 - o.0) * (w[0].1 - o.1);
        }
        if a >= 0.0 {
            for w in p.windows(2) {
                self.seg(w[0], w[1]);
            }
            self.seg(p[p.len() - 1], o);
        } else {
            for w in p.windows(2) {
                self.seg(w[1], w[0]);
            }
            self.seg(o, p[p.len() - 1]);
        }
    }
    pub fn relleno(&mut self, p: Tz, m: &M, tol: f64) {
        if p.ops.len() > 1 << 20 {
            self.vistos = vec![Seg { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0, n: 0 }; 1 << 16];
            self.relleno_visible(p, m, tol);
            for s in std::mem::take(&mut self.vistos) {
                if s.n != 0 {
                    self.v.push(s);
                }
            }
        } else {
            self.relleno_visible(p, m, tol);
        }
    }
    fn relleno_visible(&mut self, p: Tz, m: &M, tol: f64) {
        // lo cerrado que no toca la caja no cambia nada, ni siquiera lo de la izquierda
        let vis = self.r.crece(1.0);
        p.visibles(m, &vis, |t| self.relleno_(t, m, tol));
    }
    fn relleno_(&mut self, p: Tz, m: &M, tol: f64) {
        let mut i = 0;
        let mut ini = (0.0, 0.0);
        let mut u = (0.0, 0.0);
        for &o in p.ops {
            match o {
                MUEVE => {
                    self.seg(u, ini);
                    ini = m.ap(p.p[i].0, p.p[i].1);
                    u = ini;
                    i += 1;
                }
                LINEA => {
                    let q = m.ap(p.p[i].0, p.p[i].1);
                    i += 1;
                    self.seg(u, q);
                    u = q;
                }
                CURVA => {
                    let [a, b, c] = [p.p[i], p.p[i + 1], p.p[i + 2]].map(|p| m.ap(p.0, p.1));
                    i += 3;
                    let r = &self.r;
                    let (y0, y1) = (u.1.min(a.1).min(b.1).min(c.1), u.1.max(a.1).max(b.1).max(c.1));
                    if y1 <= r.y0 || y0 >= r.y1 || u.0.min(a.0).min(b.0).min(c.0) >= r.x1 {
                        u = c;
                        continue;
                    }
                    if u.0.max(a.0).max(b.0).max(c.0) <= r.x0 {
                        // toda a la izquierda: solo importa de qué altura a qué altura va
                        self.seg(u, c);
                        u = c;
                        continue;
                    }
                    let mut v = u;
                    aplana(u, a, b, c, tol, &mut |q| {
                        self.seg(v, q);
                        v = q;
                    });
                    u = c;
                }
                _ => {
                    self.seg(u, ini);
                    u = ini;
                }
            }
        }
        self.seg(u, ini);
    }
}
