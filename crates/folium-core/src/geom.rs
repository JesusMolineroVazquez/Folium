//! Matrices y rectángulos.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct M {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}
impl Default for M {
    fn default() -> Self {
        M::ID
    }
}
impl M {
    pub const ID: M = M { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };
    pub const fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64) -> M {
        M { a, b, c, d, e, f }
    }
    pub fn de(v: &[f64]) -> Option<M> {
        if v.len() < 6 || v[..6].iter().any(|x| !x.is_finite()) {
            return None;
        }
        Some(M::new(v[0], v[1], v[2], v[3], v[4], v[5]))
    }
    /// Primero `self` y después `n`.
    #[inline]
    pub fn por(&self, n: &M) -> M {
        M {
            a: self.a * n.a + self.b * n.c,
            b: self.a * n.b + self.b * n.d,
            c: self.c * n.a + self.d * n.c,
            d: self.c * n.b + self.d * n.d,
            e: self.e * n.a + self.f * n.c + n.e,
            f: self.e * n.b + self.f * n.d + n.f,
        }
    }
    #[inline(always)]
    pub fn ap(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y + self.e, self.b * x + self.d * y + self.f)
    }
    /// Solo la parte lineal.
    #[inline(always)]
    pub fn vec(&self, x: f64, y: f64) -> (f64, f64) {
        (self.a * x + self.c * y, self.b * x + self.d * y)
    }
    pub fn det(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }
    pub fn inv(&self) -> Option<M> {
        let k = self.det();
        if k == 0.0 || !k.is_finite() {
            return None;
        }
        let r = M {
            a: self.d / k,
            b: -self.b / k,
            c: -self.c / k,
            d: self.a / k,
            e: (self.c * self.f - self.d * self.e) / k,
            f: (self.b * self.e - self.a * self.f) / k,
        };
        if [r.a, r.b, r.c, r.d, r.e, r.f].iter().all(|x| x.is_finite()) {
            Some(r)
        } else {
            None
        }
    }
    pub fn lineal(&self) -> M {
        M { e: 0.0, f: 0.0, ..*self }
    }
    pub fn tras(x: f64, y: f64) -> M {
        M::new(1.0, 0.0, 0.0, 1.0, x, y)
    }
    pub fn esc(x: f64, y: f64) -> M {
        M::new(x, 0.0, 0.0, y, 0.0, 0.0)
    }
    /// Factor medio de escala.
    pub fn escala(&self) -> f64 {
        self.det().abs().sqrt()
    }
    /// El mayor y el menor estiramiento.
    pub fn estira(&self) -> (f64, f64) {
        let s = self.a * self.a + self.b * self.b + self.c * self.c + self.d * self.d;
        let k = self.det();
        let q = (s * s - 4.0 * k * k).max(0.0).sqrt();
        (((s + q) / 2.0).max(0.0).sqrt(), ((s - q) / 2.0).max(0.0).sqrt())
    }
    /// ¿Conserva los ángulos? Entonces un trazo es igual de grueso en todas las direcciones.
    pub fn conforme(&self) -> bool {
        self.casi_conforme(1e-6)
    }
    pub fn casi_conforme(&self, tol: f64) -> bool {
        let m = self.a.abs() + self.b.abs() + self.c.abs() + self.d.abs();
        let e = tol * m;
        ((self.a - self.d).abs() <= e && (self.b + self.c).abs() <= e) || ((self.a + self.d).abs() <= e && (self.b - self.c).abs() <= e)
    }
    /// ¿Lleva rectángulos derechos a rectángulos derechos?
    pub fn recta(&self) -> bool {
        let m = (self.a.abs() + self.b.abs() + self.c.abs() + self.d.abs()) * 1e-9;
        (self.b.abs() <= m && self.c.abs() <= m) || (self.a.abs() <= m && self.d.abs() <= m)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
impl Default for Rect {
    fn default() -> Self {
        Rect::NADA
    }
}
impl Rect {
    pub const NADA: Rect = Rect { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
    pub const TODO: Rect = Rect { x0: -1e30, y0: -1e30, x1: 1e30, y1: 1e30 };
    pub const fn new(x0: f64, y0: f64, x1: f64, y1: f64) -> Rect {
        Rect { x0, y0, x1, y1 }
    }
    /// De cuatro números de PDF, en cualquier orden.
    pub fn de(v: &[f64]) -> Option<Rect> {
        if v.len() < 4 || v[..4].iter().any(|x| !x.is_finite()) {
            return None;
        }
        Some(Rect { x0: v[0].min(v[2]), y0: v[1].min(v[3]), x1: v[0].max(v[2]), y1: v[1].max(v[3]) })
    }
    #[inline(always)]
    pub fn mas(&mut self, x: f64, y: f64) {
        // con NaN no crece
        if x < self.x0 {
            self.x0 = x;
        }
        if x > self.x1 {
            self.x1 = x;
        }
        if y < self.y0 {
            self.y0 = y;
        }
        if y > self.y1 {
            self.y1 = y;
        }
    }
    pub fn une(&self, o: &Rect) -> Rect {
        Rect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    pub fn corta(&self, o: &Rect) -> Rect {
        Rect { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }
    pub fn vacio(&self) -> bool {
        !(self.x0 <= self.x1 && self.y0 <= self.y1)
    }
    pub fn w(&self) -> f64 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f64 {
        self.y1 - self.y0
    }
    pub fn crece(&self, k: f64) -> Rect {
        Rect { x0: self.x0 - k, y0: self.y0 - k, x1: self.x1 + k, y1: self.y1 + k }
    }
    /// La caja que envuelve al transformado.
    pub fn con(&self, m: &M) -> Rect {
        if self.vacio() {
            return Rect::NADA;
        }
        let mut r = Rect::NADA;
        for (x, y) in [(self.x0, self.y0), (self.x1, self.y0), (self.x0, self.y1), (self.x1, self.y1)] {
            let p = m.ap(x, y);
            r.mas(p.0, p.1);
        }
        r
    }
    /// Hacia fuera, hasta los múltiplos de `z`.
    pub fn en_pasos(&self, z: f64) -> Rect {
        let e = 1e-6 * z;
        Rect::new(((self.x0 + e) / z).floor() * z, ((self.y0 + e) / z).floor() * z, ((self.x1 - e) / z).ceil() * z, ((self.y1 - e) / z).ceil() * z)
    }
    pub fn enteros(&self) -> IRect {
        if self.vacio() {
            return IRect::NADA;
        }
        const L: f64 = 1e9;
        IRect {
            x0: self.x0.clamp(-L, L).floor() as i32,
            y0: self.y0.clamp(-L, L).floor() as i32,
            x1: self.x1.clamp(-L, L).ceil() as i32,
            y1: self.y1.clamp(-L, L).ceil() as i32,
        }
    }
}

/// Píxeles: de x0 (incluido) a x1 (excluido).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}
impl IRect {
    pub const NADA: IRect = IRect { x0: 0, y0: 0, x1: 0, y1: 0 };
    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> IRect {
        IRect { x0, y0, x1, y1 }
    }
    pub fn corta(&self, o: &IRect) -> IRect {
        let r = IRect { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) };
        if r.x0 >= r.x1 || r.y0 >= r.y1 {
            IRect::NADA
        } else {
            r
        }
    }
    pub fn vacio(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
    #[inline(always)]
    pub fn w(&self) -> usize {
        (self.x1 - self.x0).max(0) as usize
    }
    #[inline(always)]
    pub fn h(&self) -> usize {
        (self.y1 - self.y0).max(0) as usize
    }
    pub fn area(&self) -> usize {
        self.w() * self.h()
    }
    pub fn f(&self) -> Rect {
        Rect::new(self.x0 as f64, self.y0 as f64, self.x1 as f64, self.y1 as f64)
    }
    pub fn dentro(&self, o: &IRect) -> bool {
        self.x0 >= o.x0 && self.y0 >= o.y0 && self.x1 <= o.x1 && self.y1 <= o.y1
    }
}
