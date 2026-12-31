//! Trazados: curvas a segmentos, contornos de trazo y guiones.
use crate::geom::{IRect, Rect, M};

pub const MUEVE: u8 = 0;
pub const LINEA: u8 = 1;
pub const CURVA: u8 = 2;
pub const CIERRA: u8 = 3;

#[derive(Clone, Default, Debug)]
pub struct Path {
    pub ops: Vec<u8>,
    pub p: Vec<(f64, f64)>,
}
impl Path {
    pub fn mueve(&mut self, x: f64, y: f64) {
        // dos `m` seguidos: vale el último
        if self.ops.last() == Some(&MUEVE) {
            *self.p.last_mut().unwrap() = (x, y);
            return;
        }
        self.ops.push(MUEVE);
        self.p.push((x, y));
    }
    pub fn linea(&mut self, x: f64, y: f64) {
        self.ops.push(LINEA);
        self.p.push((x, y));
    }
    pub fn curva(&mut self, a: (f64, f64), b: (f64, f64), c: (f64, f64)) {
        self.ops.push(CURVA);
        self.p.extend_from_slice(&[a, b, c]);
    }
    /// Cierra un contorno de una letra; si solo tiene un punto, no es nada y se quita.
    pub fn cierra_glifo(&mut self) {
        if self.ops.last() == Some(&MUEVE) {
            self.ops.pop();
            self.p.pop();
        } else {
            self.cierra();
        }
    }
    pub fn cierra(&mut self) {
        if !matches!(self.ops.last(), None | Some(&CIERRA)) {
            self.ops.push(CIERRA);
        }
    }
    pub fn vacio(&self) -> bool {
        self.ops.is_empty()
    }
    pub fn caja(&self) -> Rect {
        let mut r = Rect::NADA;
        for p in &self.p {
            r.mas(p.0, p.1);
        }
        r
    }
    pub fn rect(r: &Rect) -> Path {
        Path { ops: vec![MUEVE, LINEA, LINEA, LINEA, CIERRA], p: vec![(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)] }
    }
    pub fn con(&self, m: &M) -> Path {
        Path { ops: self.ops.clone(), p: self.p.iter().map(|p| m.ap(p.0, p.1)).collect() }
    }
    pub fn junta(&mut self, o: &Path, m: &M) {
        self.ops.extend_from_slice(&o.ops);
        self.p.extend(o.p.iter().map(|p| m.ap(p.0, p.1)));
    }
    #[inline]
    pub fn t(&self) -> Tz<'_> {
        Tz { ops: &self.ops, p: &self.p, bloques: &[] }
    }
}

/// Un trazado prestado: los de una página van todos seguidos en dos listas.
#[derive(Clone, Copy, Debug)]
pub struct Tz<'a> {
    pub ops: &'a [u8],
    pub p: &'a [(f64, f64)],
    /// Los trazados enormes, por trozos con su caja; vacío en los demás.
    pub bloques: &'a [Bloque],
}
/// Unos cuantos subtrazados seguidos: dónde acaban y la caja que los envuelve.
#[derive(Clone, Copy, Debug)]
pub struct Bloque {
    pub o: u32,
    pub p: u32,
    pub caja: Rect,
}
impl<'a> Tz<'a> {
    /// El subtrazado que empieza en (o, p): dónde acaba.
    #[inline(always)]
    fn sub(&self, o: usize, p: usize) -> (usize, usize) {
        let (mut i, mut j) = (o, p);
        while i < self.ops.len() {
            j += match self.ops[i] {
                MUEVE if i > o => break,
                MUEVE | LINEA => 1,
                CURVA => 3,
                _ => 0,
            };
            i += 1;
        }
        (i, j)
    }
    pub fn en_bloques(&self) -> Vec<Bloque> {
        let mut v = vec![];
        let (mut o, mut p, mut n, mut caja) = (0, 0, 0, Rect::NADA);
        while o < self.ops.len() {
            let (o2, p2) = self.sub(o, p);
            for q in &self.p[p..p2] {
                caja.mas(q.0, q.1);
            }
            (o, p, n) = (o2, p2, n + 1);
            if n == 64 || o == self.ops.len() {
                v.push(Bloque { o: o as u32, p: p as u32, caja });
                (n, caja) = (0, Rect::NADA);
            }
        }
        v
    }
    /// Los subtrazados que, pasados por `m`, pueden tocar `vis`; los que van seguidos, juntos.
    fn visibles(&self, m: &M, vis: &Rect, mut f: impl FnMut(Tz<'a>)) {
        if self.ops.len() < 64 {
            f(*self);
            return;
        }
        let fuera = |c: &Rect| {
            let c = c.con(m);
            c.x1 < vis.x0 || c.x0 > vis.x1 || c.y1 < vis.y0 || c.y0 > vis.y1
        };
        let mut de = (0, 0);
        let mut hasta = de;
        let todo = [Bloque { o: self.ops.len() as u32, p: self.p.len() as u32, caja: Rect::TODO }];
        for b in if self.bloques.is_empty() { &todo[..] } else { self.bloques } {
            let fin = (b.o as usize, b.p as usize);
            let mut a = hasta;
            hasta = fin;
            if !self.bloques.is_empty() && fuera(&b.caja) {
                if de.0 < a.0 {
                    f(self.trozo(de, a));
                }
                de = fin;
                continue;
            }
            while a.0 < fin.0 {
                let q = self.sub(a.0, a.1);
                let mut c = Rect::NADA;
                for p in &self.p[a.1..q.1] {
                    c.mas(p.0, p.1);
                }
                if fuera(&c) {
                    if de.0 < a.0 {
                        f(self.trozo(de, a));
                    }
                    de = q;
                }
                a = q;
            }
        }
        if de.0 < hasta.0 {
            f(self.trozo(de, hasta));
        }
    }
    fn trozo(&self, a: (usize, usize), b: (usize, usize)) -> Tz<'a> {
        Tz { ops: &self.ops[a.0..b.0], p: &self.p[a.1..b.1], bloques: &[] }
    }
    /// Si es un solo rectángulo derecho, cuál.
    pub fn como_rect(&self) -> Option<Rect> {
        let n = self.p.len();
        if !(4..=5).contains(&n) || self.ops.len() < n || self.ops[0] != MUEVE || self.ops[1..n].iter().any(|o| *o != LINEA) {
            return None;
        }
        if self.ops.len() > n + 1 || (self.ops.len() == n + 1 && self.ops[n] != CIERRA) {
            return None;
        }
        let p = self.p;
        if n == 5 && p[4] != p[0] {
            return None;
        }
        let a = p[0].0 == p[1].0 && p[1].1 == p[2].1 && p[2].0 == p[3].0 && p[3].1 == p[0].1;
        let b = p[0].1 == p[1].1 && p[1].0 == p[2].0 && p[2].1 == p[3].1 && p[3].0 == p[0].0;
        if a || b {
            Some(Rect::new(p[0].0.min(p[2].0), p[0].1.min(p[2].1), p[0].0.max(p[2].0), p[0].1.max(p[2].1)))
        } else {
            None
        }
    }
    /// Recorre los subtrazados ya aplanados: puntos y si se cierra. `tol` en las unidades de llegada.
    pub fn polilineas(&self, m: &M, tol: f64, mut f: impl FnMut(&[(f64, f64)], bool, &[bool])) {
        let mut v: Vec<(f64, f64)> = vec![];
        // qué puntos son esquinas de verdad (los de dentro de una curva, no)
        let mut esq: Vec<bool> = vec![];
        let mut i = 0;
        let mut ini = (0.0, 0.0);
        let mut suelto = true;
        for &o in self.ops {
            match o {
                MUEVE => {
                    if !v.is_empty() {
                        f(&v, false, &esq);
                    }
                    v.clear();
                    esq.clear();
                    let p = self.p[i];
                    i += 1;
                    ini = m.ap(p.0, p.1);
                    v.push(ini);
                    esq.push(true);
                    suelto = false;
                }
                LINEA => {
                    if suelto {
                        v.push(ini);
                        esq.push(true);
                        suelto = false;
                    }
                    let p = self.p[i];
                    i += 1;
                    v.push(m.ap(p.0, p.1));
                    esq.push(true);
                }
                CURVA => {
                    if suelto {
                        v.push(ini);
                        esq.push(true);
                        suelto = false;
                    }
                    let [a, b, c] = [self.p[i], self.p[i + 1], self.p[i + 2]].map(|p| m.ap(p.0, p.1));
                    i += 3;
                    let p0 = *v.last().unwrap();
                    aplana(p0, a, b, c, tol, &mut |q| {
                        v.push(q);
                        esq.push(false);
                    });
                    *esq.last_mut().unwrap() = true;
                }
                _ => {
                    if !suelto {
                        f(&v, true, &esq);
                        v.clear();
                        esq.clear();
                        suelto = true;
                    }
                }
            }
        }
        if !v.is_empty() {
            f(&v, false, &esq);
        }
    }
}

/// Una raya más fina que un píxel (de lado `z`), derecha y no muy corta, ocupa entero el píxel por el que pasa: repartida entre dos
/// se quedaría en un gris que casi no se ve. Nada si `q` no es una raya así.
pub fn raya(q: &Rect, z: f64) -> Option<Rect> {
    let (w, h) = (q.w(), q.h());
    let k = |a: f64, b: f64| ((a + b) * 0.5 / z).floor() * z;
    if h < z && w >= 2.0 * z {
        let y = k(q.y0, q.y1);
        Some(Rect::new(q.x0, y, q.x1, y + z))
    } else if w < z && h >= 2.0 * z {
        let x = k(q.x0, q.x1);
        Some(Rect::new(x, q.y0, x + z, q.y1))
    } else {
        None
    }
}
/// Hasta cuántos pasos se miran uno a uno para buscar rayas.
const RAYAS: usize = 4096;
impl Tz<'_> {
    /// Un relleno que lleva rayas, ya en el dispositivo y con ellas ajustadas. `m` lleva rectángulos derechos a rectángulos derechos.
    pub fn con_rayas(&self, m: &M, z: f64) -> Option<Path> {
        if self.ops.len() > RAYAS || self.ops.len() < 4 {
            return None;
        }
        let mut o: Option<Path> = None;
        let mut a = (0, 0);
        while a.0 < self.ops.len() {
            let b = self.sub(a.0, a.1);
            let t = self.trozo(a, b);
            if let Some(q) = t.como_rect().and_then(|q| raya(&q.con(m), z)) {
                let o = o.get_or_insert_with(|| self.trozo((0, 0), a).copia(m));
                // en el mismo sentido en que estaba
                let g = |i: usize| m.ap(t.p[i].0, t.p[i].1);
                let (p0, p1, p2) = (g(0), g(1), g(2));
                let mut r = Path::rect(&q);
                if (p1.0 - p0.0) * (p2.1 - p1.1) - (p1.1 - p0.1) * (p2.0 - p1.0) < 0.0 {
                    r.p.reverse();
                }
                o.junta(&r, &M::ID);
            } else if let Some(o) = &mut o {
                o.junta(&t.copia(m), &M::ID);
            }
            a = b;
        }
        o
    }
    fn copia(&self, m: &M) -> Path {
        Path { ops: self.ops.to_vec(), p: self.p.iter().map(|p| m.ap(p.0, p.1)).collect() }
    }
    /// Un trazo fino hecho solo de tramos derechos, en el dispositivo y llevado al centro de los píxeles.
    pub fn al_centro(&self, m: &M, z: f64) -> Option<Path> {
        if self.ops.len() > RAYAS || self.ops.contains(&CURVA) {
            return None;
        }
        let mut o = self.copia(m);
        let c = |v: f64| ((v / z).floor() + 0.5) * z;
        let mut a = (0, 0);
        while a.0 < self.ops.len() {
            let b = self.sub(a.0, a.1);
            let v = self.trozo(a, b).copia(m).p;
            let n = v.len();
            let w = &mut o.p[a.1..b.1];
            let vuelta = self.ops[b.0 - 1] == CIERRA;
            for i in 0..if vuelta { n } else { n - 1 } {
                let j = (i + 1) % n;
                let (dx, dy) = ((v[i].0 - v[j].0).abs(), (v[i].1 - v[j].1).abs());
                if dy <= 1e-3 * z {
                    let y = c((v[i].1 + v[j].1) * 0.5);
                    (w[i].1, w[j].1) = (y, y);
                }
                if dx <= 1e-3 * z {
                    let x = c((v[i].0 + v[j].0) * 0.5);
                    (w[i].0, w[j].0) = (x, x);
                } else if dy > 1e-3 * z {
                    return None;
                }
            }
            a = b;
        }
        Some(o)
    }
}

/// Los puntos de una cúbica después del primero.
#[inline]
pub fn aplana(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), tol: f64, f: &mut impl FnMut((f64, f64))) {
    let d1 = (p0.0 - 2.0 * p1.0 + p2.0).hypot(p0.1 - 2.0 * p1.1 + p2.1);
    let d2 = (p1.0 - 2.0 * p2.0 + p3.0).hypot(p1.1 - 2.0 * p2.1 + p3.1);
    let n = (0.75 * d1.max(d2) / tol).sqrt().ceil();
    if !(n > 1.0) {
        f(p3);
        return;
    }
    let n = n.min(512.0) as usize;
    let h = 1.0 / n as f64;
    // diferencias hacia delante
    let c = (3.0 * (p1.0 - p0.0), 3.0 * (p1.1 - p0.1));
    let b = (3.0 * (p2.0 - 2.0 * p1.0 + p0.0), 3.0 * (p2.1 - 2.0 * p1.1 + p0.1));
    let a = (p3.0 - p0.0 - c.0 - b.0, p3.1 - p0.1 - c.1 - b.1);
    for i in 1..n {
        let t = i as f64 * h;
        f((((a.0 * t + b.0) * t + c.0) * t + p0.0, ((a.1 * t + b.1) * t + c.1) * t + p0.1));
    }
    f(p3);
}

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
    fn convexo(&mut self, p: &[(f64, f64)]) {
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

#[derive(Clone, Debug, PartialEq)]
pub struct Trazo {
    pub ancho: f64,
    pub remate: u8,
    pub union: u8,
    pub inglete: f64,
    pub guion: Vec<f64>,
    pub fase: f64,
    /// Es el borde de una letra.
    pub letra: bool,
}
impl Default for Trazo {
    fn default() -> Self {
        Trazo { ancho: 1.0, remate: 0, union: 0, inglete: 10.0, guion: vec![], fase: 0.0, letra: false }
    }
}

/// Contorno de un trazo. `mp` lleva los puntos de `p` al dispositivo, y `m` va del espacio del usuario (donde el grosor es uniforme) al del
/// dispositivo.
/// Devuelve la parte de tinta con la que hay que pintar (menos de 1 si los guiones son más finos que un píxel).
pub fn contorno(p: Tz, mp: &M, t: &Trazo, m: &M, minimo: f64, out: &mut Aristas) -> f64 {
    let (smax, smin) = m.estira();
    if smax <= 0.0 || !smax.is_finite() {
        return 1.0;
    }
    let mut ancho = t.ancho.abs();
    let mut opac = 1.0;
    if ancho * smax < minimo {
        ancho = minimo / smax;
    }
    // si el estiramiento es igual en todas las direcciones, se trabaja ya en píxeles
    let inv = if m.conforme() || smin <= smax * 1e-6 { None } else { m.inv() };
    let conf = inv.is_none();
    let (mu, md, esc) = match inv {
        None => (*mp, M::ID, smax),
        Some(i) => (mp.por(&i), *m, 1.0),
    };
    let r = ancho * esc / 2.0;
    let tol = 0.1 / if conf { 1.0 } else { smax };
    let tol_disco = tol;
    let mut guion: Vec<f64> = t.guion.iter().map(|g| g.max(0.0) * esc).collect();
    let mut total: f64 = guion.iter().sum();
    if guion.iter().any(|g| !g.is_finite()) || !(total > 0.0) {
        guion.clear();
    }
    if guion.len() % 2 == 1 {
        guion.extend_from_within(..);
        total *= 2.0;
    }
    if !guion.is_empty() {
        let px = total * if conf { 1.0 } else { smax };
        if px < 0.12 * (guion.len() / 2) as f64 {
            // guiones que no se ven: la línea entera, con la parte de tinta que le toca
            let mut tinta: f64 = guion.iter().step_by(2).sum();
            if t.remate != 0 {
                tinta = (tinta + 2.0 * r * (guion.len() / 2) as f64).min(total);
            }
            opac = tinta / total;
            guion.clear();
        }
    }
    // en un trazo tan fino, lo que añade una esquina no llega a una milésima de píxel
    let rp = ancho * smax / 2.0;
    let hilo = rp * rp * if t.union == 0 { t.inglete.max(1.0) } else { 1.0 } < 1e-3 && guion.is_empty();
    let cos2 = (2.0 * Trazador::paso(tol_disco, r)).min(3.0).cos();
    let mut s = Trazador { r, t, md, id: conf, tol: tol_disco, hilo, cos2, out, m: Memoria::default() };
    // lo que se ve, en el espacio de trabajo
    let vis = {
        let g = r * t.inglete.max(1.5) + 2.0 / if conf { 1.0 } else { smin.max(1e-12) };
        if conf {
            s.out.r.crece(g)
        } else {
            match md.inv() {
                Some(i) => s.out.r.con(&i).crece(g),
                None => Rect::TODO,
            }
        }
    };
    let fase = t.fase * esc;
    let mut n = 0;
    p.visibles(&mu, &vis, |t| n += t.p.len());
    if n > MUCHAS_PIEZAS {
        let v = std::mem::take(&mut s.out.hueco);
        s.out.tapado = Some(Tapado::new(s.out.r.enteros(), v));
    }
    p.visibles(&mu, &vis, |t| {
        t.polilineas(&mu, tol, |v, cerrado, esq| {
            if guion.is_empty() {
                s.poli(v, cerrado, esq);
            } else {
                guiones(v, cerrado, esq, &guion, total, fase, &vis, &mut |v, c, e| s.poli(v, c, e));
            }
        })
    });
    opac
}

/// ¿Puede verse algo del segmento? Devuelve los parámetros entre los que cruza la caja.
fn cruza(a: (f64, f64), b: (f64, f64), r: &Rect) -> Option<(f64, f64)> {
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, d, lo, hi) in [(a.0, b.0 - a.0, r.x0, r.x1), (a.1, b.1 - a.1, r.y0, r.y1)] {
        if d == 0.0 {
            if p < lo || p > hi {
                return None;
            }
        } else {
            let (u, v) = ((lo - p) / d, (hi - p) / d);
            t0 = t0.max(u.min(v));
            t1 = t1.min(u.max(v));
        }
    }
    if t0 <= t1 {
        Some((t0, t1))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn guiones(v: &[(f64, f64)], cerrado: bool, esq: &[bool], g: &[f64], total: f64, fase: f64, vis: &Rect, f: &mut impl FnMut(&[(f64, f64)], bool, &[bool])) {
    let mut pts: Vec<(f64, f64)> = v.to_vec();
    let mut es = esq.to_vec();
    if cerrado && v.len() > 1 && v[0] != v[v.len() - 1] {
        pts.push(v[0]);
        es.push(true);
    }
    // de los tramos larguísimos se aparta lo que no se ve: con números tan grandes, sumar un guion no movería la cuenta
    if pts.windows(2).any(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1) > 1e6 * total) {
        let g = 4.0 * total + 0.01 * (vis.w() + vis.h());
        let v2 = vis.crece(g);
        let (mut q, mut e) = (vec![pts[0]], vec![es.first().copied().unwrap_or(true)]);
        for (k, w) in pts.windows(2).enumerate() {
            let (a, b) = (w[0], w[1]);
            if (b.0 - a.0).hypot(b.1 - a.1) > 1e6 * total {
                if let Some((t0, t1)) = cruza(a, b, &v2) {
                    for t in [t0, t1] {
                        if t > 0.0 && t < 1.0 {
                            q.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                            e.push(false);
                        }
                    }
                }
            }
            q.push(b);
            e.push(es.get(k + 1).copied().unwrap_or(true));
        }
        (pts, es) = (q, e);
    }
    // de la fase al guion por el que se empieza
    let busca = |x: f64| -> (usize, f64) {
        let mut q = x.rem_euclid(total);
        let mut i = 0;
        // un guion de largo cero en el que se cae justo es un punto
        while q > g[i] || q == g[i] && (q > 0.0 || i % 2 == 1) {
            q -= g[i];
            i += 1;
            if i == g.len() {
                i = 0;
                if q <= 0.0 {
                    q = 0.0;
                    break;
                }
            }
        }
        (i, g[i] - q)
    };
    let (mut i, mut falta) = busca(fase);
    let mut act: Vec<(f64, f64)> = vec![];
    let mut ae: Vec<bool> = vec![];
    if i % 2 == 0 {
        act.push(pts[0]);
        ae.push(true);
    }
    // el primer guion de un trazado cerrado se une con el último
    let mut primero: Option<(Vec<(f64, f64)>, Vec<bool>)> = None;
    let empieza_dentro = i % 2 == 0;
    let mut es_primero = empieza_dentro;
    let mut corto = false; // se saltó algún trozo: ya no se puede unir
    if pts.iter().all(|p| *p == pts[0]) {
        if empieza_dentro {
            f(v, cerrado, esq);
        }
        return;
    }
    let mut dist = 0.0; // recorrido hasta el principio del segmento
    for (k, w) in pts.windows(2).enumerate() {
        let (a, b) = (w[0], w[1]);
        let largo = (b.0 - a.0).hypot(b.1 - a.1);
        if !(largo > 0.0) {
            continue;
        }
        if !largo.is_finite() {
            return;
        }
        let mut x = 0.0;
        let mut hasta = largo;
        // solo la parte visible, si hay muchos guiones fuera
        if largo > 64.0 * total {
            match cruza(a, b, vis) {
                None => {
                    x = largo;
                }
                Some((t0, t1)) => {
                    let (u0, u1) = (t0 * largo - total, t1 * largo + total);
                    if u0 > 2.0 * total {
                        x = u0;
                    }
                    if u1 < largo - 2.0 * total {
                        hasta = u1;
                    }
                }
            }
            if x > 0.0 {
                if act.len() > 1 && !es_primero {
                    f(&act, false, &ae);
                } else if act.len() == 1 && !es_primero {
                    // guion que empezaba justo aquí, fuera de la vista
                }
                corto = true;
                es_primero = false;
                act.clear();
                ae.clear();
                let (j, fa) = busca(fase + dist + x);
                i = j;
                falta = fa;
                if i % 2 == 0 {
                    act.push((a.0 + (b.0 - a.0) * x / largo, a.1 + (b.1 - a.1) * x / largo));
                    ae.push(true);
                }
            }
        }
        while hasta - x > falta {
            x += falta;
            let p = (a.0 + (b.0 - a.0) * x / largo, a.1 + (b.1 - a.1) * x / largo);
            if i % 2 == 0 {
                if act.is_empty() {
                    act.push(p);
                    ae.push(true);
                }
                if act.len() == 1 && g[i] == 0.0 {
                    // guion de largo cero: un punto, con la dirección de la línea
                    let e = 1e-7 * (1.0 + a.0.abs() + a.1.abs());
                    act.push((act[0].0 + (b.0 - a.0) / largo * e, act[0].1 + (b.1 - a.1) / largo * e));
                    ae.push(true);
                } else {
                    act.push(p);
                    ae.push(true);
                }
                if es_primero && cerrado {
                    primero = Some((std::mem::take(&mut act), std::mem::take(&mut ae)));
                } else {
                    f(&act, false, &ae);
                }
                es_primero = false;
                act.clear();
                ae.clear();
            } else {
                act.clear();
                ae.clear();
                act.push(p);
                ae.push(true);
            }
            i = (i + 1) % g.len();
            falta = g[i];
        }
        if hasta < largo {
            // lo que sigue no se ve: se cierra lo abierto y se salta
            if act.len() > 1 {
                f(&act, false, &ae);
            }
            corto = true;
            act.clear();
            ae.clear();
            let (j, fa) = busca(fase + dist + largo);
            i = j;
            falta = fa;
            if i % 2 == 0 {
                act.push(b);
                ae.push(true);
            }
        } else {
            falta -= hasta - x;
            if i % 2 == 0 {
                act.push(b);
                ae.push(es[k + 1]);
            }
        }
        dist += largo;
    }
    if i % 2 == 0 && act.len() > 1 {
        if es_primero && !corto && cerrado {
            // un solo guion da la vuelta entera
            f(&act, false, &ae);
            return;
        }
        if let (Some((p, e)), false) = (&primero, corto) {
            ae.pop();
            ae.push(es[0]);
            act.extend_from_slice(&p[1..]);
            ae.extend_from_slice(&e[1..]);
            f(&act, false, &ae);
            return;
        }
        f(&act, false, &ae);
    }
    if let Some((p, e)) = primero {
        f(&p, false, &e);
    }
}

/// Con más puntos que estos a la vista en una baldosa, las piezas de un trazo se pintan una a una en un mapa de bits.
const MUCHAS_PIEZAS: usize = 30_000;

/// Como `hypot`, que tarda cinco veces más por si los números son extremos.
#[inline(always)]
fn largo(x: f64, y: f64) -> f64 {
    let q = x * x + y * y;
    if q > 1e-200 && q < 1e200 { q.sqrt() } else { x.hypot(y) }
}
/// `f64::min` y `f64::max` se cuidan de los NaN, y eso cuesta.
#[inline(always)]
fn menor(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}
#[inline(always)]
fn mayor(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// La unión de muchísimas piezas convexas: cada una se pinta en un mapa de bits con 8 líneas por píxel y 64 columnas. Lo que tarda
/// solo depende de cuántas son, no de cómo se crucen.
pub struct Tapado {
    pub r: IRect,
    pub d: Vec<u64>,
}
impl Tapado {
    pub const LINEAS: usize = 8;
    fn new(r: IRect, mut d: Vec<u64>) -> Self {
        d.clear();
        d.resize(r.area() * Self::LINEAS, 0);
        Tapado { r, d }
    }
    fn convexo(&mut self, v: &[P]) {
        let (ox, oy) = (self.r.x0 as f64, self.r.y0 as f64);
        let (mut y0, mut y1, mut x0, mut x1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for p in v {
            y0 = menor(y0, p.1);
            y1 = mayor(y1, p.1);
            x0 = menor(x0, p.0);
            x1 = mayor(x1, p.0);
        }
        let h = self.r.h() * Self::LINEAS;
        const L: f64 = Tapado::LINEAS as f64;
        if !(x1 > ox && x0 < self.r.x1 as f64 && (x1 - x0 + y1 - y0).is_finite()) {
            return;
        }
        // las líneas pasan por (i + 0,5) / 8; al convertir a entero, lo negativo se queda en cero
        let linea = |y: f64| (((y - oy) * L + 0.5) as usize).min(h);
        let (a, b) = (linea(y0), linea(y1));
        if a >= b {
            return;
        }
        if let [p, q, s, t] = v {
            // lo más corriente: un rectángulo derecho
            if p.0 == q.0 && q.1 == s.1 && s.0 == t.0 && t.1 == p.1 || p.1 == q.1 && q.0 == s.0 && s.1 == t.1 && t.0 == p.0 {
                self.pinta(a, (a..b).map(|_| (x0, x1)));
                return;
            }
        }
        let mut poco = [(f64::MAX, f64::MIN); 24];
        let mut mucho = vec![];
        let corte = if b - a <= poco.len() {
            &mut poco[..b - a]
        } else {
            mucho.resize(b - a, (f64::MAX, f64::MIN));
            &mut mucho[..]
        };
        let mut p = v[v.len() - 1];
        for &q in v {
            let (s, t) = if p.1 < q.1 { (p, q) } else { (q, p) };
            p = q;
            let (i, j) = (linea(s.1), linea(t.1));
            if i >= j {
                continue;
            }
            let k = (t.0 - s.0) / (t.1 - s.1);
            for i in i..j {
                let x = s.0 + (oy + (i as f64 + 0.5) * (1.0 / L) - s.1) * k;
                let c = &mut corte[i - a];
                c.0 = menor(c.0, x);
                c.1 = mayor(c.1, x);
            }
        }
        self.pinta(a, corte.iter().copied());
    }
    /// Un tramo en cada línea, desde la `a`.
    #[inline(always)]
    fn pinta(&mut self, a: usize, v: impl Iterator<Item = (f64, f64)>) {
        let (w, ox) = (self.r.w(), self.r.x0 as f64);
        let col = |x: f64| (((x - ox) * 64.0 + 0.5) as usize).min(w * 64);
        for (f, (x0, x1)) in self.d[a * w..].chunks_exact_mut(w).zip(v) {
            let (u, v) = (col(x0), col(x1));
            if u >= v {
                continue;
            }
            let (i, j) = (u / 64, (v - 1) / 64);
            let (m, n) = (!0u64 << (u % 64), !0u64 >> (63 - (v - 1) % 64));
            if i == j {
                f[i] |= m & n;
            } else {
                f[i] |= m;
                f[i + 1..j].fill(!0);
                f[j] |= n;
            }
        }
    }
}

struct Trazador<'a, 'b> {
    r: f64,
    t: &'b Trazo,
    md: M,
    id: bool,
    tol: f64,
    hilo: bool,
    /// El coseno del giro que cabe en un arco de dos trozos.
    cos2: f64,
    out: &'a mut Aristas,
    m: Memoria,
}
type P = (f64, f64);
/// Listas que se vuelven a usar de un subtrazado a otro.
#[derive(Default)]
struct Memoria {
    p: Vec<P>,
    e: Vec<bool>,
    dir: Vec<P>,
    lar: Vec<f64>,
    izq: Vec<P>,
    der: Vec<P>,
}
impl Trazador<'_, '_> {
    fn pon(&mut self, v: &mut [P]) {
        if !self.id {
            for p in v.iter_mut() {
                *p = self.md.ap(p.0, p.1);
            }
        }
        match &mut self.out.tapado {
            Some(t) => t.convexo(v),
            None => self.out.convexo(v),
        }
    }
    /// Una tira: los puntos de un borde y, de vuelta, los del otro.
    fn tira(&mut self, v: &mut [P]) {
        let n = v.len();
        if n <= 4 || self.out.tapado.is_none() {
            return self.pon(v);
        }
        for i in 0..n / 2 - 1 {
            self.pon(&mut [v[i], v[i + 1], v[n - 2 - i], v[n - 1 - i]]);
        }
    }
    fn paso(tol: f64, r: f64) -> f64 {
        2.0 * (1.0 - (tol / r).min(1.0)).acos().max(0.05)
    }
    fn arco(&mut self, c: P, a0: f64, giro: f64) {
        let r = self.r;
        let paso = Self::paso(self.tol, r);
        let n = ((giro.abs() / paso).ceil() as usize).clamp(2, 200);
        let mut v = Vec::with_capacity(n + 2);
        let entero = giro.abs() > 6.28;
        if !entero {
            v.push(c);
        }
        for i in 0..n + !entero as usize {
            let (s, k) = (a0 + giro * i as f64 / n as f64).sin_cos();
            v.push((c.0 + r * k, c.1 + r * s));
        }
        self.pon(&mut v);
    }
    /// Un punto suelto: solo se ve con remate redondo (ISO 32000-1, 8.5.3.2).
    fn punto(&mut self, p: P) {
        if self.t.remate == 1 {
            self.arco(p, 0.0, std::f64::consts::TAU);
        }
    }
    fn union(&mut self, p: P, d1: P, d2: P, esquina: bool) {
        if self.hilo {
            return;
        }
        let r = self.r;
        let cruz = d1.0 * d2.1 - d1.1 * d2.0;
        let cos = d1.0 * d2.0 + d1.1 * d2.1;
        if cruz.abs() < 1e-9 && cos > 0.0 {
            return;
        }
        let lado = if cruz > 0.0 { -1.0 } else { 1.0 };
        let tipo = if esquina { self.t.union } else { 1 };
        if tipo == 1 {
            // si el arco no se separa de su cuerda más de la tolerancia, la cuerda vale
            if cos > -0.99 && r * (1.0 - ((1.0 + cos) / 2.0).sqrt()) <= self.tol {
                let n1 = (-d1.1 * r * lado, d1.0 * r * lado);
                let n2 = (-d2.1 * r * lado, d2.0 * r * lado);
                self.pon(&mut [p, (p.0 + n1.0, p.1 + n1.1), (p.0 + n2.0, p.1 + n2.1)]);
                return;
            }
            if cos > self.cos2 && (esquina || cos < 0.955) {
                // un arco de dos trozos: el punto del medio sale sin trigonometría
                let n1 = (-d1.1 * r * lado, d1.0 * r * lado);
                let n2 = (-d2.1 * r * lado, d2.0 * r * lado);
                let k = 1.0 / (2.0 + 2.0 * cos).sqrt();
                self.pon(&mut [p, (p.0 + n1.0, p.1 + n1.1), (p.0 + (n1.0 + n2.0) * k, p.1 + (n1.1 + n2.1) * k), (p.0 + n2.0, p.1 + n2.1)]);
                return;
            }
            let a = (d1.0 * lado).atan2(-d1.1 * lado);
            let giro = -lado * cruz.abs().atan2(cos);
            // dentro de una curva suave basta con un triángulo
            if giro.abs() < 0.3 && !esquina {
                let n1 = (-d1.1 * r * lado, d1.0 * r * lado);
                let n2 = (-d2.1 * r * lado, d2.0 * r * lado);
                self.pon(&mut [p, (p.0 + n1.0, p.1 + n1.1), (p.0 + n2.0, p.1 + n2.1)]);
                return;
            }
            self.arco(p, a, giro);
            return;
        }
        let n1 = (-d1.1 * r * lado, d1.0 * r * lado);
        let n2 = (-d2.1 * r * lado, d2.0 * r * lado);
        let mitad = ((1.0 + cos) / 2.0).max(0.0).sqrt();
        if tipo == 0 && mitad > 1e-9 && 1.0 / mitad <= self.t.inglete.max(1.0) + 1e-9 {
            let k = 1.0 / (1.0 + cos);
            self.pon(&mut [
                p,
                (p.0 + n1.0, p.1 + n1.1),
                (p.0 + (n1.0 + n2.0) * k, p.1 + (n1.1 + n2.1) * k),
                (p.0 + n2.0, p.1 + n2.1),
            ]);
        } else {
            self.pon(&mut [p, (p.0 + n1.0, p.1 + n1.1), (p.0 + n2.0, p.1 + n2.1)]);
        }
    }
    fn poli(&mut self, v: &[P], cerrado: bool, esq: &[bool]) {
        let mut m = std::mem::take(&mut self.m);
        self.poli_con(v, cerrado, esq, &mut m);
        self.m = m;
    }
    fn poli_con(&mut self, v: &[P], cerrado: bool, esq: &[bool], m: &mut Memoria) {
        let r = self.r;
        let Memoria { p, e, dir, lar, izq, der } = m;
        for v in [&mut *p, dir, izq, der] {
            v.clear();
        }
        e.clear();
        lar.clear();
        // sin puntos repetidos
        for (q, s) in v.iter().zip(esq) {
            if p.last() != Some(q) {
                if !(q.0.is_finite() && q.1.is_finite()) {
                    return;
                }
                p.push(*q);
                e.push(*s);
            } else if *s {
                *e.last_mut().unwrap() = true;
            }
        }
        if cerrado && p.len() > 1 && p[0] == p[p.len() - 1] {
            p.pop();
            e.pop();
            e[0] = true;
        }
        if p.len() == 1 {
            // un `m` suelto no pinta nada; con `h` o una línea nula, un punto
            if v.len() > 1 || cerrado {
                self.punto(p[0]);
            }
            return;
        }
        if p.is_empty() {
            return;
        }
        let n = p.len();
        let ns = if cerrado { n } else { n - 1 };
        for i in 0..ns {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let l = largo(b.0 - a.0, b.1 - a.1);
            dir.push(((b.0 - a.0) / l, (b.1 - a.1) / l));
            lar.push(l);
        }
        // Tiras: mientras el giro es suave, los dos bordes van seguidos y no hay que unir pieza a pieza.
        let suave = |i: usize, j: usize| -> Option<P> {
            // de la dirección i a la j, en el punto que comparten
            let (a, b) = (dir[i], dir[j]);
            let cos = a.0 * b.0 + a.1 * b.1;
            let cruz = (a.0 * b.1 - a.1 * b.0).abs();
            if cos < 0.95 {
                return None;
            }
            let avance = r * cruz / (1.0 + cos);
            if avance > lar[i] * 0.5 || avance > lar[j] * 0.5 {
                return None;
            }
            let k = r / (1.0 + cos);
            Some((-(a.1 + b.1) * k, (a.0 + b.0) * k))
        };
        for i in 0..ns {
            let (mut a, mut b) = (p[i], p[(i + 1) % n]);
            let d = dir[i];
            if self.t.remate == 2 && !cerrado {
                if i == 0 {
                    a = (a.0 - d.0 * r, a.1 - d.1 * r);
                }
                if i == ns - 1 {
                    b = (b.0 + d.0 * r, b.1 + d.1 * r);
                }
            }
            let nn = (-d.1 * r, d.0 * r);
            if izq.is_empty() {
                izq.push((a.0 + nn.0, a.1 + nn.1));
                der.push((a.0 - nn.0, a.1 - nn.1));
            }
            let hay_sig = i + 1 < ns || cerrado;
            let j = (i + 1) % ns.max(1);
            if i + 1 < ns && izq.len() < 24 {
                if let Some(o) = suave(i, j) {
                    izq.push((b.0 + o.0, b.1 + o.1));
                    der.push((b.0 - o.0, b.1 - o.1));
                    continue;
                }
            }
            izq.push((b.0 + nn.0, b.1 + nn.1));
            der.push((b.0 - nn.0, b.1 - nn.1));
            der.reverse();
            izq.append(der);
            self.tira(izq);
            izq.clear();
            if hay_sig {
                self.union(b, d, dir[j], e[(i + 1) % n]);
            }
        }
        if !cerrado && self.t.remate == 1 && !self.hilo {
            let a = dir[0];
            self.arco(p[0], a.0.atan2(-a.1), std::f64::consts::PI);
            let b = dir[ns - 1];
            self.arco(p[n - 1], (-b.0).atan2(b.1), std::f64::consts::PI);
        }
    }
}

/// La caja de lo que ocupa un trazo.
pub fn caja_trazo(p: &Rect, t: &Trazo, m: &M) -> Rect {
    let (s, _) = m.estira();
    let k = if t.union == 0 { t.inglete.max(1.5) } else { 1.5 };
    p.crece(t.ancho.abs() * s * k / 2.0 + 1.0)
}

pub fn irect_de(r: &IRect) -> Rect {
    r.f()
}
