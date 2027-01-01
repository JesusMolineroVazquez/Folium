//! De una línea con grosor a la figura que ocupa: remates, uniones y guiones.
use super::*;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub struct Trazo {
    pub ancho: f64,
    pub remate: u8,
    pub union: u8,
    pub inglete: f64,
    /// Nada si es una línea seguida.
    pub guion: Option<Arc<Guion>>,
    pub fase: f64,
    /// Es el borde de una letra.
    pub letra: bool,
}

/// Un patrón de guiones y huecos. Hay listas de un millón, así que se prepara una vez y se comparte.
#[derive(Debug, PartialEq)]
pub struct Guion {
    /// Siempre son pares.
    g: Vec<f64>,
    /// Lo que va sumando la lista hasta cada uno, si es larga.
    suma: Vec<f64>,
    total: f64,
    /// La parte de los guiones.
    tinta: f64,
}
impl Eq for Guion {}

impl Guion {
    /// Con más que estos, el guion por el que se empieza no se busca uno a uno.
    const LARGO: usize = 64;
    /// Nada si la lista no sirve: con algún número imposible o todo ceros.
    pub fn new(v: impl Iterator<Item = f64>) -> Option<Arc<Guion>> {
        let mut g: Vec<f64> = v.map(|g| g.max(0.0)).collect();
        if g.len() % 2 == 1 {
            g.extend_from_within(..);
        }
        let total: f64 = g.iter().sum();
        if !(total > 0.0) || !total.is_finite() {
            return None;
        }
        let tinta = g.iter().step_by(2).sum();
        let mut a = 0.0;
        let suma = if g.len() > Self::LARGO { g.iter().map(|g| (a, a += g).0).collect() } else { vec![] };
        Some(Arc::new(Guion { g, suma, total, tinta }))
    }
    pub fn huella(&self, h: &mut impl std::hash::Hasher) {
        h.write_usize(self.g.len());
        // de las larguísimas basta con unos cuantos y las sumas
        self.g.iter().step_by(1 + self.g.len() / 4096).chain([&self.total, &self.tinta]).for_each(|x| h.write_u64(x.to_bits()));
    }
    /// El guion en el que cae `x`, medido en `esc`, y lo que le falta para acabar.
    fn busca(&self, x: f64, esc: f64) -> (usize, f64) {
        let mut q = x.rem_euclid(self.total * esc);
        let mut i = 0;
        if !self.suma.is_empty() {
            i = self.suma.partition_point(|s| s * esc < q).saturating_sub(1);
            q -= self.suma[i] * esc;
        }
        // un guion de largo cero en el que se cae justo es un punto
        while q > self.g[i] * esc || q == self.g[i] * esc && (q > 0.0 || i % 2 == 1) {
            q -= self.g[i] * esc;
            i += 1;
            if i == self.g.len() {
                i = 0;
                if q <= 0.0 {
                    q = 0.0;
                    break;
                }
            }
        }
        (i, self.g[i] * esc - q)
    }
}

impl Default for Trazo {
    fn default() -> Self {
        Trazo { ancho: 1.0, remate: 0, union: 0, inglete: 10.0, guion: None, fase: 0.0, letra: false }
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
    let mut guion = t.guion.as_deref();
    if let Some(g) = guion {
        let (total, pares) = (g.total * esc, (g.g.len() / 2) as f64);
        let px = total * if conf { 1.0 } else { smax };
        if px < 0.12 * pares && p.largo(&mu) * pares / total > SUELTOS * (p.ops.iter().filter(|o| **o == MUEVE).count() as f64 + 64.0) {
            // guiones que no se ven: la línea entera, con la parte de tinta que le toca
            let mut tinta = g.tinta * esc;
            if t.remate != 0 {
                tinta = (tinta + 2.0 * r * pares).min(total);
            }
            opac = tinta / total;
            guion = None;
        }
    }
    // en un trazo tan fino, lo que añade una esquina no llega a una milésima de píxel
    let rp = ancho * smax / 2.0;
    let hilo = rp * rp * if t.union == 0 { t.inglete.max(1.0) } else { 1.0 } < 1e-3 && guion.is_none();
    let cos2 = (2.0 * Trazador::paso(tol_disco, r)).min(3.0).cos();
    let mut s = Trazador { r, t, md, id: conf, tol: tol_disco, hilo, cos2, out, m: MEMORIA.take() };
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
    if p.p.len() > MUCHAS_PIEZAS {
        p.visibles(&mu, &vis, |t| n += t.p.len());
    }
    if n > MUCHAS_PIEZAS {
        let v = std::mem::take(&mut s.out.hueco);
        s.out.tapado = Some(Tapado::new(s.out.r.enteros(), v));
    }
    let aros = conf && !hilo && guion.is_none() && s.out.tapado.is_some();
    let suelto = |s: &mut Trazador, t: Tz| {
        if guion.is_none() && t.ops.len() >= LARGO {
            return t.a_la_vista(&mu, &vis, |t| t.polilineas(&mu, tol, |v, cerrado, esq| s.poli(v, cerrado, esq)));
        }
        t.polilineas(&mu, tol, |v, cerrado, esq| match guion {
            None => s.poli(v, cerrado, esq),
            Some(g) => guiones(v, cerrado, esq, g, esc, fase, &vis, &mut |v, c, e| s.poli(v, c, e)),
        })
    };
    p.visibles(&mu, &vis, |t| {
        if !aros {
            return suelto(&mut s, t);
        }
        // lo que va seguido y no son aros, junto
        let (mut de, mut a) = ((0, 0), (0, 0));
        while a.0 < t.ops.len() {
            let b = t.sub(a.0, a.1);
            if s.aro(t.trozo(a, b), &mu) {
                if de.0 < a.0 {
                    suelto(&mut s, t.trozo(de, a));
                }
                de = b;
            }
            a = b;
        }
        suelto(&mut s, t.trozo(de, a));
    });
    if s.m.p.capacity() <= GUARDA {
        MEMORIA.set(s.m);
    }
    opac
}

/// Cada subtrazado empieza el patrón de nuevo. Si en cada uno, de media, no caben más guiones que estos, no da lo mismo pintarlos que
/// pintar la línea entera con menos tinta, y tampoco cuesta tanto.
const SUELTOS: f64 = 32.0;

/// Las órdenes de cada pedazo de un subtrazado de más de `LARGO`.
const PEDAZO: usize = 32;

impl Tz<'_> {
    /// Más o menos, lo que mide.
    fn largo(&self, m: &M) -> f64 {
        let (mut i, mut s) = (0, 0.0);
        for o in self.ops {
            let n = match *o {
                CURVA => 3,
                CIERRA => 0,
                _ => 1,
            };
            if *o != MUEVE && i > 0 {
                for w in self.p[i - 1..i + n].windows(2) {
                    let (a, b) = (m.ap(w[0].0, w[0].1), m.ap(w[1].0, w[1].1));
                    s += (b.0 - a.0).hypot(b.1 - a.1);
                }
            }
            i += n;
        }
        s
    }
    /// Los subtrazados, y de los largos, como las curvas de nivel de un plano, solo los pedazos que pueden tocar `vis`. Se cortan donde no
    /// se ve: los remates que salen de más quedan fuera.
    fn a_la_vista(&self, m: &M, vis: &Rect, mut f: impl FnMut(Tz)) {
        let Some(vis) = m.inv().map(|i| vis.con(&i)).filter(|v| v.w().is_finite() && v.h().is_finite()) else { return f(*self) };
        let (mut de, mut a) = ((0, 0), (0, 0));
        while a.0 < self.ops.len() {
            let b = self.sub(a.0, a.1);
            if b.0 - a.0 >= LARGO && self.ops[a.0] == MUEVE && !self.ops[a.0..b.0 - 1].contains(&CIERRA) {
                let t = self.trozo(a, b);
                if let Some(v) = t.pedazos(&vis) {
                    if de.0 < a.0 {
                        f(self.trozo(de, a));
                    }
                    de = b;
                    v.iter().for_each(|p| f(p.t()));
                }
            }
            a = b;
        }
        if de.0 < a.0 {
            f(self.trozo(de, a));
        }
    }
    /// Lo que se ve de un solo subtrazado: cada pedazo empieza y acaba en un punto de otro que no se ve, o en los
    /// de verdad. `vis` va en las unidades de sus puntos. Nada si se ve todo.
    fn pedazos(&self, vis: &Rect) -> Option<Vec<Path>> {
        let cerrado = self.ops[self.ops.len() - 1] == CIERRA;
        let n = self.ops.len() - cerrado as usize;
        // dónde empiezan los puntos de cada pedazo; el primero de la lista es el del `m`
        let mut v: Vec<(usize, usize, bool)> = vec![];
        let (mut i, mut j) = (1, 1);
        while i < n {
            let (i0, j0) = (i, j);
            i = (i + PEDAZO).min(n);
            j += self.ops[i0..i].iter().map(|o| if *o == CURVA { 3 } else { 1 }).sum::<usize>();
            let c = self.caja(j0 - 1, j);
            v.push((i0, j0, !(c.x1 < vis.x0 || c.x0 > vis.x1 || c.y1 < vis.y0 || c.y0 > vis.y1)));
        }
        let k = v.len();
        let fin = |q: usize| v.get(q + 1).map_or((n, j), |p| (p.0, p.1));
        // se ve todo, o hay algún número imposible: como si no se hubiera mirado
        if v.iter().all(|p| p.2) || (0..k).any(|q| v[q].2 && self.p[v[q].1 - 1..fin(q).1].iter().any(|p| !(p.0 + p.1).is_finite())) {
            return None;
        }
        let (pf, pi) = (self.p[j - 1], self.p[0]);
        let cierre = cerrado.then(|| {
            let r = Rect::new(menor(pf.0, pi.0), menor(pf.1, pi.1), mayor(pf.0, pi.0), mayor(pf.1, pi.1));
            !(r.x1 < vis.x0 || r.x0 > vis.x1 || r.y1 < vis.y0 || r.y0 > vis.y1)
        });
        // lo que da la vuelta se empieza a mirar por donde no se ve
        let ini = if cerrado { v.iter().position(|p| !p.2).unwrap() } else { 0 };
        let mut o: Vec<Path> = vec![];
        let mut sigue = false;
        for q in ini..ini + k {
            let q = q % k;
            if q == 0 && ini > 0 {
                // de la última al `m`
                if cierre == Some(true) {
                    if !sigue {
                        o.push(Path { ops: vec![MUEVE], p: vec![pf] });
                    }
                    let p = o.last_mut().unwrap();
                    p.linea(pi.0, pi.1);
                    sigue = true;
                } else {
                    sigue = false;
                }
            }
            let (i0, j0, ve) = v[q];
            if !ve {
                sigue = false;
                continue;
            }
            let (i1, j1) = fin(q);
            if !sigue {
                o.push(Path { ops: vec![MUEVE], p: vec![self.p[j0 - 1]] });
            }
            let p = o.last_mut().unwrap();
            p.ops.extend_from_slice(&self.ops[i0..i1]);
            p.p.extend_from_slice(&self.p[j0..j1]);
            sigue = true;
        }
        if cierre == Some(true) && ini == 0 {
            if !sigue {
                o.push(Path { ops: vec![MUEVE], p: vec![pf] });
            }
            o.last_mut().unwrap().linea(pi.0, pi.1);
        }
        Some(o)
    }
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
fn guiones(v: &[(f64, f64)], cerrado: bool, esq: &[bool], gu: &Guion, esc: f64, fase: f64, vis: &Rect, f: &mut impl FnMut(&[(f64, f64)], bool, &[bool])) {
    let (total, pares) = (gu.total * esc, gu.g.len());
    let g = |i: usize| gu.g[i] * esc;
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
    let busca = |x: f64| gu.busca(x, esc);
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
                if act.len() == 1 && g(i) == 0.0 {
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
            i = (i + 1) % pares;
            falta = g(i);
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
    pub(super) fn new(r: IRect, mut d: Vec<u64>) -> Self {
        d.clear();
        d.resize(r.area() * Self::LINEAS, 0);
        Tapado { r, d }
    }
    fn convexo(&mut self, v: &[P]) {
        self.aro(v, &[]);
    }
    /// Un polígono convexo y, si hay, su hueco: los puntos en los que `a·x + b·y > c` para todos los `(a, b, c)`.
    #[inline(always)]
    fn aro(&mut self, v: &[P], hueco: &[(f64, f64, f64)]) {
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
        if let ([p, q, s, t], []) = (v, hueco) {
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
        if hueco.is_empty() {
            return self.pinta(a, corte.iter().copied());
        }
        // lo que queda a cada lado del hueco, o la línea entera
        let mut otro = [(0.0, 0.0); 24];
        let mut otros = vec![];
        let otro = if b - a <= otro.len() {
            &mut otro[..b - a]
        } else {
            otros.resize(b - a, (0.0, 0.0));
            &mut otros[..]
        };
        for (i, (c, o)) in corte.iter_mut().zip(otro.iter_mut()).enumerate() {
            let y = oy + ((a + i) as f64 + 0.5) * (1.0 / L);
            let (mut u, mut w) = *c;
            for &(a, b, c) in hueco {
                let c = c - b * y;
                if a > 0.0 {
                    u = mayor(u, c / a);
                } else if a < 0.0 {
                    w = menor(w, c / a);
                } else if if b > 0.0 { c >= 0.0 } else { c > 0.0 } {
                    w = f64::MIN;
                }
            }
            if u < w {
                *o = (w, c.1);
                c.1 = u;
            }
        }
        self.pinta(a, corte.iter().copied());
        self.pinta(a, otro.iter().copied());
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

thread_local! {
    static MEMORIA: Cell<Memoria> = Cell::default();
}
/// Listas que se vuelven a usar de un subtrazado a otro, y de un trazo a otro.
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
    /// El borde de un polígono pequeño, cerrado y convexo, de una vez: por fuera es otro polígono convexo, y por dentro queda lo que esté a
    /// más de `r` de todos los lados. Falso si no es una figura así, y entonces no ha pintado nada.
    fn aro(&mut self, t: Tz, m: &M) -> bool {
        const N: usize = 6;
        let n = t.p.len();
        if !(3..=N).contains(&n) || t.ops.len() != n + 1 || t.ops[n] != CIERRA || t.ops.contains(&CURVA) {
            return false;
        }
        let (r, mut p, mut k) = (self.r, [(0.0, 0.0); N], 0);
        for q in t.p {
            let q = m.ap(q.0, q.1);
            if k == 0 || p[k - 1] != q {
                p[k] = q;
                k += 1;
            }
        }
        if k > 1 && p[0] == p[k - 1] {
            k -= 1;
        }
        if k < 3 {
            return false;
        }
        let p = &p[..k];
        let sig = |i: usize| if i + 1 < k { i + 1 } else { 0 };
        let mut dir = [(0.0, 0.0); N];
        for i in 0..k {
            let (a, b) = (p[i], p[sig(i)]);
            let l = largo(b.0 - a.0, b.1 - a.1);
            dir[i] = ((b.0 - a.0) / l, (b.1 - a.1) / l);
        }
        let (mut fuera, mut f, mut lado) = ([(0.0, 0.0); 3 * N], 0, 0.0);
        let (mut hueco, mut h) = ([(0.0, 0.0, 0.0); N], 0);
        let mut vueltas = 0;
        for i in 0..k {
            let j = sig(i);
            let (d1, d2, q) = (dir[i], dir[j], p[j]);
            let cruz = d1.0 * d2.1 - d1.1 * d2.0;
            let cos = d1.0 * d2.0 + d1.1 * d2.1;
            if cruz.abs() < 1e-9 && cos > 0.0 {
                continue;
            }
            // siempre hacia el mismo lado, y sin dar más de una vuelta
            let s = if cruz > 0.0 { -1.0 } else { 1.0 };
            vueltas += (d1.1 < 0.0 && d2.1 >= 0.0) as u8 + (d1.1 >= 0.0 && d2.1 < 0.0) as u8;
            if !(cruz.abs() > 1e-6) || lado * s < 0.0 {
                return false;
            }
            lado = s;
            let n1 = (-d1.1 * r * s, d1.0 * r * s);
            let n2 = (-d2.1 * r * s, d2.0 * r * s);
            let mitad = ((1.0 + cos) / 2.0).max(0.0).sqrt();
            let medio = match self.t.union {
                1 if r * (1.0 - mitad) <= self.tol => None,
                1 if cos > self.cos2 => Some(1.0 / (2.0 + 2.0 * cos).sqrt()),
                1 => return false,
                0 if 1.0 / mitad <= self.t.inglete.max(1.0) + 1e-9 => Some(1.0 / (1.0 + cos)),
                _ => None,
            };
            fuera[f] = (q.0 + n1.0, q.1 + n1.1);
            f += 1;
            if let Some(k) = medio {
                fuera[f] = (q.0 + (n1.0 + n2.0) * k, q.1 + (n1.1 + n2.1) * k);
                f += 1;
            }
            fuera[f] = (q.0 + n2.0, q.1 + n2.1);
            f += 1;
            // hacia dentro, desde el lado que acaba aquí
            let (a, b) = (d1.1 * s, -d1.0 * s);
            hueco[h] = (a, b, a * q.0 + b * q.1 + r);
            h += 1;
        }
        if h < 3 || vueltas != 2 {
            return false;
        }
        // si entre un lado y lo que queda más lejos no caben dos bordes, no hay hueco
        let lleno = |&(a, b, c): &(f64, f64, f64)| p.iter().all(|p| a * p.0 + b * p.1 <= c + r);
        if hueco[..h].iter().any(lleno) {
            h = 0;
        }
        match &mut self.out.tapado {
            Some(t) => t.aro(&fuera[..f], &hueco[..h]),
            None => return false,
        }
        true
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
