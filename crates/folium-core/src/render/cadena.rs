//! Muchos recortes seguidos, cada uno dentro del anterior, y tras cada uno un color que llena lo que queda.
//!
//! Multiplicar las coberturas no sirve: los bordes de dos recortes que casi coinciden no son independientes, y tras unos cuantos se
//! comen píxeles que aún se ven. Aquí se lleva la cuenta exacta de lo que queda, en varias líneas por fila de píxeles; lo que un
//! recorte deja fuera se queda para siempre con el último color, así que cada punto se escribe una sola vez.
use super::*;
use crate::path::Aristas;

/// Líneas por fila de píxeles.
const LINEAS: usize = 8;
/// Con menos recortes seguidos no merece la pena.
const MINIMO: usize = 8;
/// Lo que se puede apartar de una curva la línea que la imita, en píxeles.
const FINURA: f64 = 0.03;
/// Los recortes con más órdenes que estas van por el camino de siempre, que no apunta todos los cortes a la vez.
const ORDENES: usize = 2000;

/// Lo que queda de un trozo de página tras los recortes que se llevan hechos.
struct Resto {
    r: IRect,
    /// De cada línea, de dónde a dónde queda, en píxeles desde `r.x0`.
    v: Vec<Vec<(f32, f32)>>,
    /// Las líneas en las que queda algo están entre estas dos.
    de: usize,
    a: usize,
    /// El último color, si ya hay alguno.
    color: Option<Rgb>,
    /// De cada píxel, lo que ya tiene color para siempre, y cuánto es.
    hecho: Vec<Px>,
    // para no pedir memoria en cada recorte
    cuantos: Vec<u32>,
    cortes: Vec<(f32, i32)>,
    dentro: Vec<(f32, f32)>,
    nuevo: Vec<(f32, f32)>,
}

/// Suma a una fila de píxeles lo que se pinta en una línea, de `a` a `b`.
#[inline(always)]
fn apunta(fila: &mut [Px], a: f32, b: f32, c: &Rgb) {
    const P: f32 = 1.0 / LINEAS as f32;
    let mut pon = |i: usize, k: f32| {
        let (p, k) = (&mut fila[i], k * P);
        p[0] += c[0] * k;
        p[1] += c[1] * k;
        p[2] += c[2] * k;
        p[3] += k;
    };
    let (i, j) = (a as usize, b as usize);
    if i == j {
        pon(i, b - a);
        return;
    }
    pon(i, (i + 1) as f32 - a);
    for x in i + 1..j {
        pon(x, 1.0);
    }
    if b > j as f32 {
        pon(j, b - j as f32);
    }
}

impl Resto {
    /// Lo que deja pasar un rectángulo.
    fn nuevo(r: IRect, q: &Rect) -> Resto {
        let (w, n) = (r.w(), r.h() * LINEAS);
        let mut o = Resto { r, v: vec![vec![(0.0, w as f32)]; n], de: 0, a: n, color: None, hecho: vec![[0.0; 4]; r.area()], cuantos: vec![], cortes: vec![], dentro: vec![], nuevo: vec![] };
        o.rect(q);
        o
    }
    /// La primera línea por debajo de `y`.
    fn linea(&self, y: f64) -> usize {
        ((y - self.r.y0 as f64) * LINEAS as f64 - 0.5).ceil().clamp(0.0, self.v.len() as f64) as usize
    }
    /// En la línea `i` solo queda lo que esté en `dentro`, que va en orden.
    fn deja(&mut self, i: usize, dentro: &[(f32, f32)]) {
        let w = self.r.w();
        let fila = &mut self.hecho[i / LINEAS * w..][..w];
        let v = &mut self.v[i];
        if let ([(a, b)], [(c, d)]) = (&mut v[..], dentro) {
            // lo corriente: un tramo, y otro que le quita algo por las puntas
            let (x, y) = (a.max(*c), b.min(*d));
            if x < y {
                if let Some(k) = &self.color {
                    if *a < x {
                        apunta(fila, *a, x, k);
                    }
                    if y < *b {
                        apunta(fila, y, *b, k);
                    }
                }
                (*a, *b) = (x, y);
                return;
            }
        }
        self.nuevo.clear();
        let mut j = 0;
        for &(a, b) in v.iter() {
            let mut x = a;
            while j < dentro.len() && dentro[j].1 <= a {
                j += 1;
            }
            let mut n = j;
            while n < dentro.len() && dentro[n].0 < b {
                let (c, d) = (dentro[n].0.max(a), dentro[n].1.min(b));
                if let (true, Some(k)) = (x < c, &self.color) {
                    apunta(fila, x, c, k);
                }
                if c < d {
                    self.nuevo.push((c, d));
                }
                x = d;
                n += 1;
            }
            if let (true, Some(k)) = (x < b, &self.color) {
                apunta(fila, x, b, k);
            }
        }
        v.clear();
        v.extend_from_slice(&self.nuevo);
    }
    /// Quita las líneas que no están entre `a` y `b`, y las de las puntas en las que ya no queda nada.
    fn entre(&mut self, a: usize, b: usize) {
        for i in (self.de..a.min(self.a)).chain(b.max(self.de)..self.a) {
            self.deja(i, &[]);
        }
        self.de = self.de.max(a);
        self.a = self.a.min(b);
        while self.de < self.a && self.v[self.de].is_empty() {
            self.de += 1;
        }
        while self.de < self.a && self.v[self.a - 1].is_empty() {
            self.a -= 1;
        }
    }
    fn vacio(&self) -> bool {
        self.de >= self.a
    }
    fn rect(&mut self, q: &Rect) {
        self.entre(self.linea(q.y0), self.linea(q.y1));
        let w = self.r.w() as f64;
        let x = |x: f64| (x - self.r.x0 as f64).clamp(0.0, w) as f32;
        let (a, b) = (x(q.x0), x(q.x1));
        for i in self.de..self.a {
            self.deja(i, &[(a, b)][..(a < b) as usize]);
        }
        self.entre(0, self.v.len());
    }
    /// Recorta con un trazado.
    fn recorta(&mut self, segs: &[crate::path::Seg], par: bool) {
        // primero, cuántos lados cortan cada línea
        let n = self.v.len();
        let tramo = |s: &Self, q: &crate::path::Seg| (s.linea(q.y0.min(q.y1)).max(s.de), s.linea(q.y0.max(q.y1)).min(s.a));
        self.cuantos.clear();
        self.cuantos.resize(n + 2, 0);
        for s in segs {
            let (a, b) = tramo(self, s);
            if a < b {
                self.cuantos[a + 1] = self.cuantos[a + 1].wrapping_add(1);
                self.cuantos[b + 1] = self.cuantos[b + 1].wrapping_sub(1);
            }
        }
        let (mut vivos, mut total) = (0u32, 0u32);
        for c in &mut self.cuantos[1..] {
            vivos = vivos.wrapping_add(*c);
            // por ahora, dónde empiezan los suyos
            *c = total;
            total += vivos;
        }
        self.cortes.resize(total as usize, (0.0, 0));
        let w = self.r.w() as f64;
        for s in segs {
            let (a, b) = tramo(self, s);
            let k = (s.x1 - s.x0) / (s.y1 - s.y0);
            let signo = if s.y0 < s.y1 { s.n } else { -s.n };
            let (x0, y0) = (s.x0 - self.r.x0 as f64, s.y0 - self.r.y0 as f64);
            for i in a..b {
                let y = (i as f64 + 0.5) * (1.0 / LINEAS as f64);
                let c = &mut self.cuantos[i + 1];
                self.cortes[*c as usize] = ((x0 + (y - y0) * k).clamp(0.0, w) as f32, signo);
                *c += 1;
            }
        }
        let (mut cortes, mut dentro) = (std::mem::take(&mut self.cortes), std::mem::take(&mut self.dentro));
        for i in self.de..self.a {
            if self.v[i].is_empty() {
                continue;
            }
            let c = &mut cortes[self.cuantos[i] as usize..self.cuantos[i + 1] as usize];
            if c.len() > 24 {
                c.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            } else {
                for i in 1..c.len() {
                    let x = c[i];
                    let mut j = i;
                    while j > 0 && c[j - 1].0 > x.0 {
                        c[j] = c[j - 1];
                        j -= 1;
                    }
                    c[j] = x;
                }
            }
            dentro.clear();
            let esta = |n: i32| if par { n & 1 != 0 } else { n != 0 };
            let (mut n, mut ini) = (0, 0.0);
            for &(x, s) in c.iter() {
                let antes = esta(n);
                n += s;
                match (antes, esta(n)) {
                    (false, true) => ini = x,
                    (true, false) if x > ini => dentro.push((ini, x)),
                    _ => {}
                }
            }
            // los lados de más allá del borde derecho no llegan aquí
            if esta(n) && ini < w as f32 {
                dentro.push((ini, w as f32));
            }
            self.deja(i, &dentro);
        }
        (self.cortes, self.dentro) = (cortes, dentro);
        self.entre(0, n);
    }
    /// Lo que queda, como recorte corriente.
    fn recorte(&self) -> Recorte {
        let r = self.r;
        let w = r.w();
        let mut d = vec![[0.0; 4]; r.area()];
        for (i, v) in self.v.iter().enumerate() {
            for &(a, b) in v {
                apunta(&mut d[i / LINEAS * w..][..w], a, b, &[0.0; 3]);
            }
        }
        let d: Vec<f32> = d.iter().map(|p| if p[3] > 0.9995 { 1.0 } else { p[3] }).collect();
        Recorte { r: r.f(), ir: r, m: Some(Rc::new(Masc::de(r, d))), suave: false }
    }
}

/// El color, si es un relleno liso y opaco que llena todo lo que deja su recorte.
fn lleno(l: &Lista, it: &Item, m: &M, r: &Rect) -> Option<Rgb> {
    let (tinta, q) = match &it.que {
        Que::Rect { i, tinta } => (*tinta, l.rects[*i as usize]),
        Que::Relleno { t, tinta, .. } if it.clip != 0 => (*tinta, l.tz(t).como_rect()?),
        _ => return None,
    };
    let Tinta::Color(c) = &l.tintas[tinta as usize] else { return None };
    if it.clip == 0 || !l.estados[it.est as usize].llano() {
        return None;
    }
    let (q, c0) = (q.con(m), l.clips[it.clip as usize - 1].caja.con(m).corta(r));
    (q.x0 <= c0.x0 && q.y0 <= c0.y0 && q.x1 >= c0.x1 && q.y1 >= c0.y1).then_some(*c)
}

fn corto(n: &Nodo) -> bool {
    match &n.que {
        Clip::Rect(_) => true,
        Clip::Path(p, _) => p.ops.len() <= ORDENES,
    }
}

impl Pintor<'_> {
    /// Si en `n` empieza una cadena de recortes, la pinta entera. Devuelve hasta dónde se ha mirado, y si se ha pintado.
    pub(super) fn cadena(&mut self, l: &Lista, v: impl ExactSizeIterator<Item = u32> + Clone, m: &M, base: &Recorte, capa: &mut Capa, clips: &mut Vec<(u32, Recorte)>) -> (usize, bool) {
        if base.m.is_some() || capa.ko || capa.forma.is_some() || capa.borde.is_some() || !m.recta() || v.len() < MINIMO {
            return (1, false);
        }
        let r = base.r.corta(&base.ir.f());
        // hasta dónde llega: cada recorte tiene que salir del anterior
        let (mut largo, mut pasos, mut ultimo) = (0, 0, None);
        for i in v.clone() {
            let it = &l.items[i as usize];
            if lleno(l, it, m, &r).is_none() {
                break;
            }
            if let Some(u) = ultimo {
                let mut k = it.clip;
                let mut t = 0;
                while k != u && k != 0 && t < 16 && corto(&l.clips[k as usize - 1]) {
                    k = l.clips[k as usize - 1].padre;
                    t += 1;
                }
                if k != u {
                    break;
                }
                pasos += t;
            }
            ultimo = Some(it.clip);
            largo += 1;
        }
        let mirado = largo.max(1);
        if pasos < MINIMO {
            return (mirado, false);
        }
        // y lo que hay por encima, que hay que hacerlo entero
        let mut nodos = vec![];
        let mut k = l.items[v.clone().next().unwrap() as usize].clip;
        while k != 0 {
            nodos.push(k);
            if nodos.len() > MINIMO + 4 * pasos || !corto(&l.clips[k as usize - 1]) {
                return (mirado, false);
            }
            k = l.clips[k as usize - 1].padre;
        }
        capa.vuelca();
        let mut resto = Resto::nuevo(base.ir, &base.r);
        let mut hecho = 0;
        for i in v.take(largo) {
            let it = &l.items[i as usize];
            let mut k = it.clip;
            while k != hecho && hecho != 0 {
                nodos.push(k);
                k = l.clips[k as usize - 1].padre;
            }
            if freno::para(self.cx.cancela) {
                break;
            }
            while let Some(k) = nodos.pop() {
                self.estrecha(&mut resto, &l.clips[k as usize - 1], m);
            }
            hecho = it.clip;
            if resto.vacio() {
                break;
            }
            resto.color = lleno(l, it, m, &r);
            ultimo = Some(i);
        }
        // el siguiente puede ir dentro del mismo recorte
        if let Some(i) = ultimo {
            if !resto.vacio() && l.clips[hecho as usize - 1].hasta > i {
                clips.push((hecho, resto.recorte()));
            }
        }
        resto.entre(0, 0);
        let w = capa.r.w();
        for y in 0..resto.r.h() {
            let j = (resto.r.y0 - capa.r.y0) as usize + y;
            let i = j * w + (resto.r.x0 - capa.r.x0) as usize;
            capa.olvida(i, resto.r.w());
            let fila = &mut capa.px[i..];
            for (p, h) in fila.iter_mut().zip(&resto.hecho[y * resto.r.w()..][..resto.r.w()]) {
                let k = (1.0 - h[3]).max(0.0);
                for t in 0..4 {
                    p[t] = p[t] * k + h[t];
                }
            }
        }
        (mirado, true)
    }
    fn estrecha(&mut self, resto: &mut Resto, n: &Nodo, m: &M) {
        if resto.vacio() {
            return;
        }
        match &n.que {
            Clip::Rect(q) => resto.rect(&q.con(m)),
            Clip::Path(p, par) => {
                let mut a = Aristas::new(resto.r.f());
                a.v = std::mem::take(&mut self.segs);
                a.v.clear();
                a.relleno(p.t(), m, FINURA);
                resto.recorta(&a.v, *par);
                self.segs = a.v;
            }
        }
    }
}
