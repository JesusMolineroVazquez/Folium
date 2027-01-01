//! Trazados: curvas a segmentos, contornos de trazo y guiones.
use crate::geom::{IRect, M, Rect};
use crate::lista::{caja32, de32};
use std::cell::Cell;
use std::sync::OnceLock;

mod aristas;
mod trazo;

pub use aristas::{Aristas, Seg};
pub use trazo::{Guion, Tapado, Trazo, caja_trazo, contorno};

pub const MUEVE: u8 = 0;
pub const LINEA: u8 = 1;
pub const CURVA: u8 = 2;
pub const CIERRA: u8 = 3;
/// Un subtrazado de tantas órdenes ya no se mira entero cada vez, sino por pedazos.
const LARGO: usize = 128;
/// Las listas de trabajo de más puntos que estos no se guardan.
const GUARDA: usize = 1 << 16;
/// Las órdenes de un rectángulo, que lleva cuatro puntos.
pub const RECTANGULO: [u8; 5] = [MUEVE, LINEA, LINEA, LINEA, CIERRA];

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
        Path { ops: RECTANGULO.to_vec(), p: vec![(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)] }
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
        Tz { ops: &self.ops, p: &self.p, bloques: &[], cajas: None, base: 0 }
    }
}

/// Un trazado prestado: los de una página van todos seguidos en dos listas.
#[derive(Clone, Copy, Debug)]
pub struct Tz<'a> {
    pub ops: &'a [u8],
    pub p: &'a [(f64, f64)],
    /// Los trazados enormes, por trozos con su caja; vacío en los demás.
    pub bloques: &'a [Bloque],
    /// Si sale de una lista, las cajas de sus puntos, todos ellos, y cuál es el primero de aquí.
    pub cajas: Option<(&'a Cajas, &'a [(f64, f64)])>,
    pub base: usize,
}
/// La caja de cada `Cajas::DE` puntos seguidos de una lista: así las líneas de miles de puntos no se recorren enteras en cada trozo que
/// se pinta. Se calculan la primera vez que hacen falta.
#[derive(Default, Debug)]
pub struct Cajas(OnceLock<Vec<[f32; 4]>>);
impl Cajas {
    const DE: usize = 32;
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
            // los larguísimos suelen ser lo último que hay
            if i == o + LARGO && !self.ops[i..].contains(&MUEVE) {
                return (self.ops.len(), self.p.len());
            }
        }
        (i, j)
    }
    /// La caja de los puntos de `a` a `b`, o una algo mayor.
    fn caja(&self, a: usize, b: usize) -> Rect {
        let mut r = Rect::NADA;
        match self.cajas {
            Some((c, todos)) if b - a >= Cajas::DE => {
                let v = c.0.get_or_init(|| {
                    let caja = |v: &[(f64, f64)]| {
                        let (mut r, mut raro) = (Rect::NADA, false);
                        for q in v {
                            r.mas(q.0, q.1);
                            raro |= !(q.0.abs() < 1e30 && q.1.abs() < 1e30);
                        }
                        // un número imposible está en todas partes
                        if raro { [-1e30, -1e30, 1e30, 1e30] } else { caja32(&r) }
                    };
                    todos.chunks(Cajas::DE).map(caja).collect()
                });
                for c in &v[(self.base + a) / Cajas::DE..=(self.base + b - 1) / Cajas::DE] {
                    r = r.une(&de32(c));
                }
            }
            _ => self.p[a..b].iter().for_each(|q| r.mas(q.0, q.1)),
        }
        r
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
                let c = if q.0 - a.0 >= LARGO {
                    self.caja(a.1, q.1)
                } else {
                    let mut c = Rect::NADA;
                    for p in &self.p[a.1..q.1] {
                        c.mas(p.0, p.1);
                    }
                    c
                };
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
        Tz { ops: &self.ops[a.0..b.0], p: &self.p[a.1..b.1], bloques: &[], base: self.base + a.1, ..*self }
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
        thread_local! {
            /// En un plano hay cientos de miles de líneas de dos puntos, y pedir memoria para cada una cuesta tanto como dibujarla.
            static LISTAS: Cell<(Vec<(f64, f64)>, Vec<bool>)> = const { Cell::new((vec![], vec![])) };
        }
        // `esq`: qué puntos son esquinas de verdad (los de dentro de una curva, no)
        let (mut v, mut esq) = LISTAS.take();
        v.clear();
        esq.clear();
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
        if v.capacity() <= GUARDA {
            LISTAS.set((v, esq));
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
        // casi siempre hay un tramo torcido enseguida, y así no se copia nada
        let (mut i, mut u) = (0, (0.0, 0.0));
        for o in self.ops {
            if *o == CIERRA {
                continue;
            }
            let q = m.ap(self.p[i].0, self.p[i].1);
            i += 1;
            if *o == LINEA && (q.0 - u.0).abs() > 1e-3 * z && (q.1 - u.1).abs() > 1e-3 * z && i > 1 {
                return None;
            }
            u = q;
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

/// Cuántas rayas seguidas, paralelas y a la misma distancia hacen un rayado.
const SEGUIDAS: usize = 5;
/// Una raya: a qué altura va, y dónde empieza y acaba.
type Raya = (f64, f64, f64);
/// Lo que separa a una raya de la anterior. Infinito si no van una al lado de otra: una línea inclinada puede venir en escalones.
fn separa(a: &Raya, b: &Raya) -> f64 {
    let corta = (a.2 - a.1).min(b.2 - b.1);
    if a.2.min(b.2) - a.1.max(b.1) >= 0.5 * corta { b.0 - a.0 } else { f64::INFINITY }
}
/// Lo que separa a unas rayas que van todas hacia el mismo lado y más o menos a la misma distancia. Los filetes dobles de una tabla,
/// que van y vuelven, no son un rayado, ni las marcas de una regla de logaritmos.
fn parejas(d: &[f64]) -> Option<f64> {
    let (a, b) = d.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |r, x| (r.0.min(*x), r.1.max(*x)));
    let (a, b) = if b < 0.0 { (-b, -a) } else { (a, b) };
    (a > 0.0 && b <= 1.5 * a).then_some(b)
}
/// De los trazos de una página (por dónde empiezan, con qué grosor y su trazado), los que son rayados derechos y a qué distancia va una
/// raya de la siguiente, en orden. Un rayado puede venir en un solo trazo o en muchos de una raya cada uno.
pub fn pasos<'a>(trazos: impl Iterator<Item = (u32, u32, Tz<'a>)>) -> Vec<(u32, f32)> {
    let mut o: Vec<(u32, f32)> = vec![];
    // las últimas rayas, de qué trazo es cada una y lo que la separa de la anterior, y la última
    let mut u = [(0u32, f64::INFINITY); SEGUIDAS];
    let (mut como, mut ult): (_, Option<Raya>) = (None, None);
    let (mut v, mut d): (Vec<Raya>, Vec<f64>) = (vec![], vec![]);
    for (id, grosor, t) in trazos {
        let Some(tumbada) = t.rayas(&mut v) else { continue };
        if v.len() >= SEGUIDAS {
            d.clear();
            d.extend(v.windows(2).map(|w| separa(&w[0], &w[1])));
            // alguna puede saltar, de una parte del rayado a otra
            let juntas = d.windows(SEGUIDAS - 1).filter(|w| parejas(w).is_some()).count();
            if 2 * juntas >= d.len() + 2 - SEGUIDAS {
                let m = d.len() / 2;
                o.push((id, d.select_nth_unstable_by(m, |a, b| a.abs().total_cmp(&b.abs())).1.abs() as f32));
            }
            como = None;
            continue;
        }
        if como != Some((grosor, tumbada)) {
            como = Some((grosor, tumbada));
            ult = None;
        }
        for y in &v {
            if ult.is_some_and(|x| x.0 == y.0) {
                continue;
            }
            u.rotate_left(1);
            u[SEGUIDAS - 1] = (id, ult.map_or(f64::INFINITY, |x| separa(&x, y)));
            ult = Some(*y);
            let Some(p) = parejas(&std::array::from_fn::<f64, { SEGUIDAS - 1 }, _>(|i| u[i + 1].1)) else { continue };
            for x in &u {
                if o.last().is_none_or(|e| e.0 < x.0) {
                    o.push((x.0, p as f32));
                }
            }
        }
    }
    o
}
impl Tz<'_> {
    /// Si son solo rayas sueltas, todas tumbadas o todas de pie, las apunta, menos las que siguen a la misma altura que la
    /// anterior, y dice si son tumbadas.
    fn rayas(&self, v: &mut Vec<Raya>) -> Option<bool> {
        v.clear();
        if self.ops.len() > RAYAS || self.ops.len() != self.p.len() || self.ops.len() % 2 != 0 || self.p.is_empty() {
            return None;
        }
        let tumbada = (self.p[0].1 - self.p[1].1).abs() < (self.p[0].0 - self.p[1].0).abs();
        for (o, p) in self.ops.chunks_exact(2).zip(self.p.chunks_exact(2)) {
            let ((a, x0), (b, x1)) = if tumbada { ((p[0].1, p[0].0), (p[1].1, p[1].0)) } else { (p[0], p[1]) };
            if o != [MUEVE, LINEA] || (a - b).abs() > 1e-3 {
                return None;
            }
            if v.last().is_none_or(|x| x.0 != a) {
                v.push((a, x0.min(x1), x0.max(x1)));
            }
        }
        Some(tumbada)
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

