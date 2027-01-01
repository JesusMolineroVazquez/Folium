//! Relleno de polígonos con la cobertura de cada píxel.
//!
//! Cada fila de píxeles se parte en bandas entre los extremos de las aristas. Si en una banda no se cruzan, la cobertura es el área
//! exacta; si se cruzan (o hay muchísimas), se calcula en varias líneas horizontales, exactas a lo ancho.
use crate::geom::IRect;
use crate::path::{Seg, Tapado};

/// Cobertura de un trozo de página, de 0 a 1.
#[derive(Default)]
pub struct Cob {
    pub r: IRect,
    pub d: Vec<f32>,
    /// De qué a qué columna hay algo en cada fila (relativas a r.x0).
    pub filas: Vec<(u32, u32)>,
}
impl Cob {
    pub fn prepara(&mut self, r: IRect) {
        self.r = r;
        let n = r.area();
        if self.d.len() < n {
            self.d.resize(n, 0.0);
        }
        self.filas.clear();
        self.filas.resize(r.h(), (0, 0));
    }
    pub fn de_bits(&mut self, t: &Tapado) {
        const N: usize = Tapado::LINEAS;
        self.prepara(t.r);
        let w = t.r.w();
        for (y, v) in t.d.chunks_exact(w * N).enumerate() {
            let o = &mut self.d[y * w..][..w];
            let (mut a, mut b) = (w, 0);
            for (x, o) in o.iter_mut().enumerate() {
                let c: u32 = (0..N).map(|k| v[k * w + x].count_ones()).sum();
                *o = c as f32 * (1.0 / (64 * N) as f32);
                if c > 0 {
                    a = a.min(x);
                    b = x + 1;
                }
            }
            if a < b {
                self.filas[y] = (a as u32, b as u32);
            }
        }
    }
    #[inline(always)]
    pub fn fila(&self, y: usize) -> (usize, usize, &[f32]) {
        let (a, b) = self.filas[y];
        let w = self.r.w();
        (a as usize, b as usize, &self.d[y * w + a as usize..y * w + (b.max(a)) as usize])
    }
}

#[derive(Clone, Copy)]
struct Ar {
    y0: f64,
    y1: f64,
    x0: f64,
    k: f64,
    s: i32,
}
impl Ar {
    #[inline(always)]
    fn x(&self, y: f64) -> f64 {
        self.x0 + (y - self.y0) * self.k
    }
}

#[derive(Default)]
pub struct Raster {
    ar: Vec<Ar>,
    ar_tmp: Vec<Ar>,
    vivas: Vec<Ar>,
    dif: Vec<f32>,
    cor: Vec<(f32, i32)>,
    cor2: Vec<(f32, i32)>,
    ord: Vec<(f64, f64, i32)>,
    ev: Vec<f64>,
    cubos: Vec<u32>,
}

impl Raster {
    /// Rellena `segs` dentro de `r`.
    pub fn rellena(&mut self, segs: &[Seg], par: bool, r: IRect, out: &mut Cob) {
        out.prepara(r);
        let (w, h) = (r.w(), r.h());
        if w == 0 || h == 0 || segs.is_empty() {
            return;
        }
        if simple(segs, r).is_some_and(|giro| self.simple(segs, giro, r, out)) {
            return;
        }
        self.cualquiera(segs, par, r, out);
    }
    /// Una figura que no se cruza, de pocas filas: cada arista suma lo suyo, sin buscar las demás. Falso si no es de pocas filas.
    fn simple(&mut self, segs: &[Seg], giro: f64, r: IRect, out: &mut Cob) -> bool {
        let (w, h, ox, oy) = (r.w(), r.h(), r.x0 as f64, r.y0 as f64);
        let (mut a, mut b) = (f64::MAX, f64::MIN);
        for s in segs {
            a = a.min(s.y0.min(s.y1));
            b = b.max(s.y0.max(s.y1));
        }
        let (a, b) = ((a - oy).max(0.0) as usize, ((b - oy).max(0.0).ceil() as usize).min(h));
        if b > a + if segs.len() <= 8 { 64 } else { 12 } {
            return false;
        }
        self.dif.clear();
        self.dif.resize(w + 2, 0.0);
        for y in a..b {
            let (yt, yb) = (y as f64, (y + 1) as f64);
            let mut lim = (usize::MAX, 0usize);
            for s in segs {
                let (p, q, v) = if s.y0 < s.y1 { ((s.x0, s.y0), (s.x1, s.y1), giro) } else { ((s.x1, s.y1), (s.x0, s.y0), -giro) };
                let (y0, y1) = (p.1 - oy, q.1 - oy);
                let (ya, yb) = (if y0 > yt { y0 } else { yt }, if y1 < yb { y1 } else { yb });
                if ya < yb {
                    let k = (q.0 - p.0) / (y1 - y0);
                    let x = |y: f64| p.0 - ox + (y - y0) * k;
                    arista(&mut self.dif, x(ya), x(yb), (yb - ya) * v, w as f64, &mut lim);
                }
            }
            self.fila(y, lim, w, out);
        }
        true
    }
    fn cualquiera(&mut self, segs: &[Seg], par: bool, r: IRect, out: &mut Cob) {
        let (w, h) = (r.w(), r.h());
        let (ox, oy) = (r.x0 as f64, r.y0 as f64);
        let hf = h as f64;
        self.ar.clear();
        self.ar.reserve(segs.len());
        for s in segs {
            let (a, b, d) = if s.y0 < s.y1 { ((s.x0, s.y0), (s.x1, s.y1), s.n) } else { ((s.x1, s.y1), (s.x0, s.y0), -s.n) };
            let (y0, y1) = (a.1 - oy, b.1 - oy);
            if y1 <= 0.0 || y0 >= hf || y0 == y1 {
                continue;
            }
            let k = (b.0 - a.0) / (y1 - y0);
            self.ar.push(Ar { y0, y1, x0: a.0 - ox, k, s: d });
        }
        if self.ar.is_empty() {
            return;
        }
        // por filas, con un reparto en cubos: ordenar un millón de aristas cuesta
        if self.ar.len() > 1 {
            if self.ar.len() > 64 {
                self.cubos.clear();
                self.cubos.resize(h + 1, 0);
                let f = |a: &Ar| (a.y0.max(0.0) as usize).min(h - 1);
                for a in &self.ar {
                    self.cubos[f(a) + 1] += 1;
                }
                for i in 0..h {
                    self.cubos[i + 1] += self.cubos[i];
                }
                self.ar_tmp.resize(self.ar.len(), self.ar[0]);
                for a in &self.ar {
                    let c = &mut self.cubos[f(a)];
                    self.ar_tmp[*c as usize] = *a;
                    *c += 1;
                }
                std::mem::swap(&mut self.ar, &mut self.ar_tmp);
            } else {
                self.ar.sort_unstable_by(|a, b| a.y0.total_cmp(&b.y0));
            }
        }
        self.vivas.clear();
        self.dif.clear();
        self.dif.resize(w + 2, 0.0);
        let mut sig = 0;
        let wf = w as f64;
        let mut y = (self.ar[0].y0.max(0.0)) as usize;
        while y < h {
            let (yt, yb) = (y as f64, (y + 1) as f64);
            self.vivas.retain(|a| a.y1 > yt);
            while sig < self.ar.len() && self.ar[sig].y0 < yb {
                if self.ar[sig].y1 > yt {
                    self.vivas.push(self.ar[sig]);
                }
                sig += 1;
            }
            if self.vivas.is_empty() {
                if sig >= self.ar.len() {
                    break;
                }
                y = (self.ar[sig].y0 as usize).max(y + 1);
                continue;
            }
            let mut lim = (usize::MAX, 0usize);
            self.banda(yt, yb, par, wf, &mut lim);
            self.fila(y, lim, w, out);
            y += 1;
        }
    }

    /// Una fila acabada: de diferencias a cobertura.
    fn fila(&mut self, y: usize, lim: (usize, usize), w: usize, out: &mut Cob) {
        if lim.0 >= w {
            return;
        }
        let a = lim.0;
        let b = (lim.1 + 1).min(w);
        let o = &mut out.d[y * w..(y + 1) * w];
        let mut s = 0.0f32;
        for i in a..b {
            s += self.dif[i];
            self.dif[i] = 0.0;
            o[i] = if s > 0.9995 { 1.0 } else { s.max(0.0) };
        }
        let mut fin = b;
        s += self.dif[b];
        for x in &mut self.dif[b..(lim.1 + 2).min(w + 2)] {
            *x = 0.0;
        }
        if s > 0.0005 && b < w {
            o[b..w].fill(s.min(1.0));
            fin = w;
        }
        out.filas[y] = (a as u32, fin as u32);
    }

    fn banda(&mut self, yt: f64, yb: f64, par: bool, w: f64, lim: &mut (usize, usize)) {
        let n = self.vivas.len();
        if n > 400 {
            let k = if n > 60_000 {
                4
            } else if n > 6000 {
                8
            } else {
                16
            };
            self.muestras(yt, yb, k, par, w, lim);
            return;
        }
        // extremos dentro de la fila
        self.ev.clear();
        for a in &self.vivas {
            if a.y0 > yt {
                self.ev.push(a.y0);
            }
            if a.y1 < yb {
                self.ev.push(a.y1);
            }
        }
        if self.ev.is_empty() {
            self.tramo(yt, yb, par, w, lim);
            return;
        }
        if self.ev.len() > 1 {
            self.ev.sort_unstable_by(f64::total_cmp);
        }
        let ev = std::mem::take(&mut self.ev);
        if ev.len() > 24 {
            self.muestras(yt, yb, 16, par, w, lim);
        } else {
            let mut a = yt;
            for &b in ev.iter().chain([&yb]) {
                if b - a > 1e-7 {
                    self.tramo(a, b, par, w, lim);
                    a = b;
                }
            }
        }
        self.ev = ev;
    }

    /// Una banda en la que todas las aristas vivas van de arriba abajo.
    fn tramo(&mut self, ya: f64, yb: f64, par: bool, w: f64, lim: &mut (usize, usize)) {
        let mut v = std::mem::take(&mut self.ord);
        v.clear();
        let ym = (ya + yb) * 0.5;
        for a in &self.vivas {
            if a.y0 <= ym && a.y1 >= ym {
                v.push((a.x(ya), a.x(yb), a.s));
            }
        }
        // orden por el medio
        if v.len() == 2 {
            if v[0].0 + v[0].1 > v[1].0 + v[1].1 {
                v.swap(0, 1);
            }
        } else if v.len() <= 16 {
            for i in 1..v.len() {
                let x = v[i];
                let xm = x.0 + x.1;
                let mut j = i;
                while j > 0 && v[j - 1].0 + v[j - 1].1 > xm {
                    v[j] = v[j - 1];
                    j -= 1;
                }
                v[j] = x;
            }
        } else {
            v.sort_unstable_by(|a, b| (a.0 + a.1).total_cmp(&(b.0 + b.1)));
        }
        let cruzan = v.windows(2).any(|p| p[0].0 > p[1].0 + 1e-6 || p[0].1 > p[1].1 + 1e-6);
        if cruzan {
            self.ord = v;
            let k = ((yb - ya) * 16.0).ceil().max(2.0) as usize;
            self.muestras(ya, yb, k, par, w, lim);
            return;
        }
        let mut c = 0i32;
        let dy = yb - ya;
        for &(x0, x1, s) in &v {
            let antes = if par { c & 1 != 0 } else { c != 0 };
            c += s;
            let ahora = if par { c & 1 != 0 } else { c != 0 };
            if antes != ahora {
                let k = if ahora { dy } else { -dy };
                arista(&mut self.dif, x0, x1, k, w, lim);
            }
        }
        self.ord = v;
    }

    /// Ordena los cortes por x. Cuando son muchos, primero por columnas y luego dentro de cada una, que quedan pocos.
    fn ordena(&mut self, cor: &mut [(f32, i32)], w: f64) {
        if cor.len() < 96 {
            if cor.len() > 1 {
                cor.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            }
            return;
        }
        // van de -1 a w + 1; con el NaN se queda en la primera
        let n = w as usize + 3;
        let col = |x: f32| ((x + 1.0) as usize).min(n - 1);
        self.cubos.clear();
        self.cubos.resize(n + 1, 0);
        for c in cor.iter() {
            self.cubos[col(c.0) + 1] += 1;
        }
        for i in 0..n {
            self.cubos[i + 1] += self.cubos[i];
        }
        self.cor2.clear();
        self.cor2.extend_from_slice(cor);
        for c in &self.cor2 {
            let k = &mut self.cubos[col(c.0)];
            cor[*k as usize] = *c;
            *k += 1;
        }
        let mut de = 0;
        for &a in &self.cubos[..n] {
            let v = &mut cor[de..a as usize];
            if v.len() > 24 {
                v.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            } else {
                for i in 1..v.len() {
                    let x = v[i];
                    let mut j = i;
                    while j > 0 && v[j - 1].0 > x.0 {
                        v[j] = v[j - 1];
                        j -= 1;
                    }
                    v[j] = x;
                }
            }
            de = a as usize;
        }
    }

    fn muestras(&mut self, ya: f64, yb: f64, k: usize, par: bool, w: f64, lim: &mut (usize, usize)) {
        let mut cor = std::mem::take(&mut self.cor);
        let paso = (yb - ya) / k as f64;
        let p = paso as f32;
        for i in 0..k {
            let y = ya + (i as f64 + 0.5) * paso;
            cor.clear();
            for a in &self.vivas {
                if a.y0 <= y && a.y1 > y {
                    cor.push((a.x(y).clamp(-1.0, w + 1.0) as f32, a.s));
                }
            }
            self.ordena(&mut cor, w);
            let mut c = 0;
            let mut ini = 0f32;
            for &(x, s) in &cor {
                let antes = if par { c & 1 != 0 } else { c != 0 };
                c += s;
                let ahora = if par { c & 1 != 0 } else { c != 0 };
                if !antes && ahora {
                    ini = x;
                } else if antes && !ahora && x > ini {
                    vertical(&mut self.dif, ini.max(0.0), p, w as f32, lim);
                    vertical(&mut self.dif, x, -p, w as f32, lim);
                }
            }
            // las aristas de más allá del borde derecho no llegan aquí
            if if par { c & 1 != 0 } else { c != 0 } {
                vertical(&mut self.dif, ini.max(0.0), p, w as f32, lim);
            }
        }
        self.cor = cor;
    }
}

/// Si `segs` es el contorno de una sola figura pequeña que no se cruza, hacia dónde gira (1 o -1). Puede faltar lo que no cambia nada en
/// `r`. Solo se reconocen las que dan una vuelta alrededor de su centro sin volver atrás, que son casi todas.
fn simple(segs: &[Seg], r: IRect) -> Option<f64> {
    if !(2..=32).contains(&segs.len()) {
        return None;
    }
    let r = r.f();
    let (mut cx, mut cy) = (0.0, 0.0);
    for s in segs {
        cx += s.x0;
        cy += s.y0;
    }
    let n = 1.0 / segs.len() as f64;
    let (cx, cy) = (cx * n, cy * n);
    let (mut mas, mut menos, mut cambios) = (false, false, 0);
    let mut lado = |x0: f64, y0: f64, x1: f64, y1: f64| {
        let cruz = (x0 - cx) * (y1 - cy) - (y0 - cy) * (x1 - cx);
        mas |= !(cruz < 0.0);
        menos |= !(cruz > 0.0);
        cambios += ((y0 >= cy) != (y1 >= cy)) as u32;
    };
    let mut u = segs[segs.len() - 1];
    for s in segs {
        if s.n != 1 {
            return None;
        }
        // lo que falta entre una y otra
        let (x0, y0, x1, y1) = (u.x1, u.y1, s.x0, s.y0);
        if x0 != x1 || y0 != y1 {
            if !(y0 == y1 || y0 <= r.y0 && y1 <= r.y0 || y0 >= r.y1 && y1 >= r.y1 || x0 >= r.x1 && x1 >= r.x1) {
                return None;
            }
            lado(x0, y0, x1, y1);
        }
        lado(s.x0, s.y0, s.x1, s.y1);
        u = *s;
    }
    (mas != menos && cambios == 2).then_some(if mas { -1.0 } else { 1.0 })
}

/// A partir de x, `v` más de cobertura.
#[inline(always)]
fn vertical(d: &mut [f32], x: f32, v: f32, w: f32, lim: &mut (usize, usize)) {
    if x >= w {
        return;
    }
    let x = x.max(0.0);
    let i = x as usize;
    let f = x - i as f32;
    d[i] += v * (1.0 - f);
    d[i + 1] += v * f;
    lim.0 = lim.0.min(i);
    lim.1 = lim.1.max(i);
}

/// A la derecha de una arista que va de x0 a x1 en una banda, `v` más de cobertura; en los píxeles que cruza, el área.
#[inline(always)]
fn arista(d: &mut [f32], x0: f64, x1: f64, v: f64, w: f64, lim: &mut (usize, usize)) {
    let (a, b) = if x0 < x1 { (x0, x1) } else { (x1, x0) };
    if a >= w {
        return;
    }
    if b <= 0.0 {
        d[0] += v as f32;
        lim.0 = 0;
        return;
    }
    let i = a.max(0.0) as usize;
    if a >= 0.0 && b <= (i + 1) as f64 {
        // en un solo píxel
        let f = (a + b) * 0.5 - i as f64;
        d[i] += (v * (1.0 - f)) as f32;
        d[i + 1] += (v * f) as f32;
        lim.0 = lim.0.min(i);
        lim.1 = lim.1.max(i);
        return;
    }
    // cobertura acumulada: lo que queda a la derecha de la arista en cada píxel
    let k = 1.0 / (b - a);
    let j = (b.min(w).ceil() as usize).min(w as usize);
    let area = |x: f64| -> f64 {
        // integral de la parte ya cruzada hasta x
        let t = (x.min(b) - a).max(0.0);
        t * t * 0.5 * k + (x - b).max(0.0)
    };
    let mut ant = area(i as f64);
    let mut prev = 0.0;
    for x in i..j {
        let s = area((x + 1) as f64);
        let c = s - ant;
        d[x] += (v * (c - prev)) as f32;
        prev = c;
        ant = s;
    }
    d[j] += (v * (1.0 - prev)) as f32;
    lim.0 = lim.0.min(i);
    lim.1 = lim.1.max(j.min(w as usize - 1));
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::geom::M;
    use crate::path::{contorno, Aristas, Path, Trazo};

    /// Un trazo con muchísimas piezas se pinta de otra manera, y tiene que salir lo mismo.
    #[test]
    fn el_mapa_de_bits_da_lo_mismo() {
        let r = IRect::new(3, 5, 103, 69);
        let mut p = Path::default();
        for i in 0..9000 {
            let (x, y) = ((i * 37 % 1009) as f64 * 0.11, (i * 53 % 907) as f64 * 0.08);
            p.mueve(x, y);
            p.linea(x + 0.9, y + 0.1);
            p.linea(x + 0.7, y + 0.8);
            p.cierra();
        }
        // finos y con más borde que figura, con cada clase de esquina
        for (ancho, union) in [(0.12, 1), (0.12, 0), (0.5, 1), (0.9, 0), (0.9, 1), (0.9, 2)] {
            let t = Trazo { ancho, union, ..Trazo::default() };
            let hace = |veces: usize| {
                let mut q = Path::default();
                (0..veces).for_each(|_| q.junta(&p, &M::ID));
                let mut a = Aristas::new(r.f());
                contorno(q.t(), &M::ID, &t, &M::ID, 0.0, &mut a);
                let mut c = Cob::default();
                match &a.tapado {
                    Some(t) => c.de_bits(t),
                    None => Raster::default().rellena(&a.v, false, r, &mut c),
                }
                (a.tapado.is_some(), c.d)
            };
            let ((no, a), (si, b)) = (hace(1), hace(2));
            assert!(!no && si);
            let peor = a.iter().zip(&b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(peor < 0.05, "{ancho} {union}: {peor}");
        }
    }
    /// Las figuras pequeñas que no se cruzan van por otro camino, también las que se salen por un lado.
    #[test]
    fn las_figuras_simples_dan_lo_mismo() {
        let mut x = 7u32;
        let mut azar = |a: f64, b: f64| {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            a + (b - a) * (x >> 8) as f64 / (1 << 24) as f64
        };
        let r = IRect::new(4, 9, 14, 17);
        let mut simples = 0;
        for i in 0..2000 {
            let n = 3 + i % 9;
            let (cx, cy, tam) = (azar(2.0, 16.0), azar(7.0, 19.0), azar(0.1, 5.0));
            let mut p = Path::default();
            for k in 0..n {
                let g = (k as f64 + azar(0.0, 0.8)) * if i % 2 == 0 { 1.0 } else { -1.0 } * std::f64::consts::TAU / n as f64;
                let q = (cx + g.cos() * tam * azar(0.4, 1.0), cy + g.sin() * tam);
                if k == 0 { p.mueve(q.0, q.1) } else { p.linea(q.0, q.1) }
            }
            p.cierra();
            let mut a = Aristas::new(r.f());
            a.relleno(p.t(), &M::ID, 0.1);
            simples += simple(&a.v, r).is_some() as u32;
            let (mut c, mut d) = (Cob::default(), Cob::default());
            Raster::default().rellena(&a.v, false, r, &mut c);
            d.prepara(r);
            if !a.v.is_empty() {
                Raster::default().cualquiera(&a.v, false, r, &mut d);
            }
            let peor = c.d.iter().zip(&d.d).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(peor < 1e-3, "{i}: {peor}");
        }
        assert!(simples > 1000, "{simples}");
    }
}
