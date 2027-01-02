//! A qué esquina o a qué línea de la página se ha querido apuntar, para medir un plano sin atinar al píxel.
//!
//! Se mira en la página ya interpretada, sin guardar nada aparte: solo lo que pasa cerca del punto.
use crate::geom::{Rect, M};
use crate::hoja::Hoja;
use crate::lista::{de32, Lista, Que, Tinta, Trozo, CAJON};
use crate::path::{CIERRA, CURVA, LINEA, MUEVE};

/// A qué se ha enganchado un punto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enganche {
    /// Donde acaba una línea, o donde se cruzan dos.
    Esquina,
    /// A lo largo de una línea.
    Linea,
}
type P = (f64, f64);
struct Seg {
    a: P,
    b: P,
    /// Si sus extremos son de verdad, y no de una curva hecha a trozos.
    puntas: (bool, bool),
}
/// En una trama muy apretada no hay quien apunte a nada.
const MUCHOS: usize = 4000;
/// Con más líneas que estas cerca del punto no se buscan los cruces de todas con todas.
const CRUCES: usize = 200;
const TROZOS: usize = 12;

impl Hoja {
    /// Lo que hay a menos de `r` puntos de `p`, en puntos de pantalla. Las esquinas van antes que las líneas; y a lo largo de una línea,
    /// si se viene `desde` otro punto, lo que quede derecho con él o a escuadra con la línea.
    pub fn engancha(&self, p: [f32; 2], r: f32, desde: Option<[f32; 2]>) -> Option<([f32; 2], Enganche)> {
        let (p, r) = ((p[0] as f64, p[1] as f64), r as f64);
        let mut v = vec![];
        recoge(self.lista(), self.base(), &Rect::new(p.0 - r, p.1 - r, p.0 + r, p.1 + r), &mut v, 0);
        // solo las que pasan de verdad por el redondel
        let mut v: Vec<(f64, Seg)> = v.into_iter().map(|s| (lejos(p, al(&s, p)), s)).filter(|s| s.0 <= r).collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut mejor: Option<(f64, P)> = None;
        let mut prueba = |q: P| {
            let d = lejos(p, q);
            if d <= r && mejor.is_none_or(|m| d < m.0) {
                mejor = Some((d, q));
            }
        };
        for (_, s) in &v {
            if s.puntas.0 {
                prueba(s.a);
            }
            if s.puntas.1 {
                prueba(s.b);
            }
        }
        for (i, (_, s)) in v.iter().take(CRUCES).enumerate() {
            v.iter().take(i).filter_map(|(_, t)| cruce(s, t)).for_each(&mut prueba);
        }
        let sale = |q: P, e| Some(([q.0 as f32, q.1 as f32], e));
        if let Some((_, q)) = mejor {
            return sale(q, Enganche::Esquina);
        }
        let (_, s) = v.first()?;
        let q = al(s, p);
        let Some(o) = desde.map(|d| (d[0] as f64, d[1] as f64)) else { return sale(q, Enganche::Linea) };
        // a escuadra, en la misma vertical o en la misma horizontal
        let raya = |u: P| cruce(s, &Seg { a: o, b: (o.0 + u.0, o.1 + u.1), puntas: (false, false) });
        let largo = lejos(o, p) + r;
        let pie = Some(al(s, o));
        let recto = [pie, raya((largo, 0.0)), raya((-largo, 0.0)), raya((0.0, largo)), raya((0.0, -largo))];
        let recto = recto.into_iter().flatten().filter(|c| lejos(*c, p) <= r * 0.8).min_by(|a, b| lejos(*a, p).total_cmp(&lejos(*b, p)));
        sale(recto.unwrap_or(q), Enganche::Linea)
    }
}
fn lejos(a: P, b: P) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
/// El punto de un segmento que está más cerca.
fn al(s: &Seg, p: P) -> P {
    let d = (s.b.0 - s.a.0, s.b.1 - s.a.1);
    let l = d.0 * d.0 + d.1 * d.1;
    let t = if l > 0.0 { (((p.0 - s.a.0) * d.0 + (p.1 - s.a.1) * d.1) / l).clamp(0.0, 1.0) } else { 0.0 };
    (s.a.0 + t * d.0, s.a.1 + t * d.1)
}
fn cruce(s: &Seg, t: &Seg) -> Option<P> {
    let (u, w) = ((s.b.0 - s.a.0, s.b.1 - s.a.1), (t.b.0 - t.a.0, t.b.1 - t.a.1));
    let det = u.0 * w.1 - u.1 * w.0;
    // las casi paralelas se cruzan en cualquier parte
    if det.abs() <= 0.02 * u.0.hypot(u.1) * w.0.hypot(w.1) {
        return None;
    }
    let o = (t.a.0 - s.a.0, t.a.1 - s.a.1);
    let (a, b) = ((o.0 * w.1 - o.1 * w.0) / det, (o.0 * u.1 - o.1 * u.0) / det);
    ((0.0..=1.0).contains(&a) && (0.0..=1.0).contains(&b)).then(|| (s.a.0 + a * u.0, s.a.1 + a * u.1))
}

fn toca(a: &Rect, b: &Rect) -> bool {
    a.x0 <= b.x1 && a.x1 >= b.x0 && a.y0 <= b.y1 && a.y1 >= b.y0
}
/// Las líneas de la lista que pasan por `ven`, que va en puntos de pantalla, como salen ellas con `m`.
fn recoge(l: &Lista, m: &M, ven: &Rect, v: &mut Vec<Seg>, prof: usize) {
    let Some(al_reves) = m.inv().filter(|_| prof < 12) else { return };
    let ve = ven.con(&al_reves);
    let se_ve = |t: u32| !matches!(l.tintas.get(t as usize), Some(Tinta::Nada));
    for (k, c) in l.cajones().iter().enumerate() {
        if !toca(&de32(c), &ve) {
            continue;
        }
        for it in l.items.iter().skip(k * CAJON).take(CAJON) {
            let recortado = it.clip > 0 && l.clips.get(it.clip as usize - 1).is_some_and(|c| !toca(&c.caja, &ve));
            if v.len() >= MUCHOS || recortado || !toca(&de32(&it.caja), &ve) {
                continue;
            }
            match &it.que {
                Que::Trazo { t, tinta, .. } | Que::Relleno { t, tinta, .. } if se_ve(*tinta) => camino(l, t, matches!(it.que, Que::Relleno { .. }), m, ven, v),
                Que::Rect { i, tinta } if se_ve(*tinta) => {
                    let r = &l.rects[*i as usize];
                    let q = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(|p| m.ap(p.0, p.1));
                    (0..4).for_each(|i| mete(v, ven, q[i], q[(i + 1) % 4], (true, true)));
                }
                Que::Forma { l, m: suya } | Que::Grupo { l, m: suya, .. } => recoge(l, &suya.por(m), ven, v, prof + 1),
                _ => {}
            }
        }
    }
}
fn mete(v: &mut Vec<Seg>, ven: &Rect, a: P, b: P, puntas: (bool, bool)) {
    if a != b && a.0.min(b.0) <= ven.x1 && a.0.max(b.0) >= ven.x0 && a.1.min(b.1) <= ven.y1 && a.1.max(b.1) >= ven.y0 {
        v.push(Seg { a, b, puntas });
    }
}
fn camino(l: &Lista, t: &Trozo, relleno: bool, m: &M, ven: &Rect, v: &mut Vec<Seg>) {
    let z = l.tz(t);
    let (mut k, mut ini, mut u) = (0, (0.0, 0.0), (0.0, 0.0));
    for o in z.ops {
        match *o {
            MUEVE => {
                if relleno {
                    mete(v, ven, u, ini, (true, true));
                }
                u = m.ap(z.p[k].0, z.p[k].1);
                ini = u;
                k += 1;
            }
            LINEA => {
                let p = m.ap(z.p[k].0, z.p[k].1);
                mete(v, ven, u, p, (true, true));
                u = p;
                k += 1;
            }
            CURVA => {
                let [b, c, d] = std::array::from_fn(|i| m.ap(z.p[k + i].0, z.p[k + i].1));
                let a = u;
                for i in 1..=TROZOS {
                    let t = i as f64 / TROZOS as f64;
                    let s = 1.0 - t;
                    let f = |a: f64, b: f64, c: f64, d: f64| s * s * s * a + 3.0 * s * s * t * b + 3.0 * s * t * t * c + t * t * t * d;
                    let p = (f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1));
                    mete(v, ven, u, p, (i == 1, i == TROZOS));
                    u = p;
                }
                k += 3;
            }
            CIERRA => {
                mete(v, ven, u, ini, (true, true));
                u = ini;
            }
            _ => {}
        }
        if v.len() >= MUCHOS {
            return;
        }
    }
    if relleno {
        mete(v, ven, u, ini, (true, true));
    }
}
