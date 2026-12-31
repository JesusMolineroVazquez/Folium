//! Degradados de los siete tipos.
use crate::color::{Cs, Rgb};
use crate::doc::Doc;
use crate::function::{Funcion, MAX_SAL};
use crate::geom::{IRect, Rect, M};
use crate::obj::Obj;
use std::sync::Arc;

pub struct Degradado {
    pub fondo: Option<Rgb>,
    pub caja: Option<Rect>,
    tipo: Tipo,
    cs: Arc<Cs>,
}
const PASOS: usize = 2048;
enum Tipo {
    Funcion { f: Funcion, dom: [f64; 4], m: M },
    Axial { p: [f64; 4], ext: [bool; 2], tabla: Vec<Rgb> },
    Radial { p: [f64; 6], ext: [bool; 2], tabla: Vec<Rgb> },
    Malla { v: Vec<Vert>, t: Vec<[u32; 3]>, parches: Vec<Parche>, tabla: Option<(Vec<Rgb>, f64, f64)>, color: Interp },
}
/// Qué se interpola entre vértices.
#[derive(Clone, Copy, PartialEq)]
enum Interp {
    Rgb,
    /// Componentes del espacio de color, que se convierten en cada píxel.
    Comp,
    /// Un solo valor que pasa por la función.
    Tabla,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Vert {
    x: f64,
    y: f64,
    c: [f32; 4],
}
struct Parche {
    /// Puntos de control [fila][columna].
    p: [[(f64, f64); 4]; 4],
    /// Colores de las esquinas (0,0) (0,3) (3,3) (3,0).
    c: [[f32; 4]; 4],
    caja: Rect,
}

fn tabla(f: &Funcion, cs: &Cs, a: f64, b: f64) -> Vec<Rgb> {
    let n = f.salidas.max(cs.n()).clamp(1, MAX_SAL);
    (0..=PASOS)
        .map(|i| {
            let mut o = [0.0; MAX_SAL];
            f.eval(&[a + (b - a) * i as f64 / PASOS as f64], &mut o[..n]);
            cs.rgb(&o[..cs.n().max(1)])
        })
        .collect()
}

struct Bits<'a> {
    d: &'a [u8],
    p: usize,
}
impl Bits<'_> {
    fn hay(&self, n: usize) -> bool {
        self.p + n <= self.d.len() * 8
    }
    fn lee(&mut self, n: usize) -> u32 {
        let mut v = 0u64;
        let mut q = n;
        while q > 0 {
            let b = self.d.get(self.p / 8).copied().unwrap_or(0) as u64;
            let libres = 8 - self.p % 8;
            let k = q.min(libres);
            v = v << k | (b >> (libres - k)) & ((1 << k) - 1);
            self.p += k;
            q -= k;
        }
        v as u32
    }
    fn alinea(&mut self) {
        self.p = self.p.div_ceil(8) * 8;
    }
}

impl Degradado {
    pub fn new(doc: &Doc, o: &Obj, res: &Obj) -> Option<Degradado> {
        let o = doc.resolve(o);
        let d = o.as_dict()?.clone();
        let cs = Cs::new(doc, if d.has("ColorSpace") { d.get("ColorSpace") } else { d.get("CS") }, res)?;
        if let Cs::Patron(_) = *cs {
            return None;
        }
        let nums = |k: &str| doc.nums(&doc.at(&d, k));
        let fondo = nums("Background").map(|c| cs.rgb(&c));
        let caja = nums("BBox").and_then(|v| Rect::de(&v));
        let f = d.has("Function").then(|| Funcion::new(doc, d.get("Function"))).flatten();
        let ext = match doc.at(&d, "Extend").as_array() {
            Some(a) => [0, 1].map(|i| a.get(i).and_then(|o| doc.resolve(o).bool()).unwrap_or(false)),
            None => [false; 2],
        };
        let tipo = match doc.at(&d, "ShadingType").int()? {
            1 => {
                let dom = nums("Domain").filter(|v| v.len() >= 4).unwrap_or(vec![0.0, 1.0, 0.0, 1.0]);
                let m = nums("Matrix").and_then(|v| M::de(&v)).unwrap_or(M::ID);
                Tipo::Funcion { f: f?, dom: [dom[0], dom[1], dom[2], dom[3]], m }
            }
            k @ (2 | 3) => {
                let c = nums("Coords")?;
                let dom = nums("Domain").filter(|v| v.len() >= 2).unwrap_or(vec![0.0, 1.0]);
                let t = match f {
                    Some(f) => tabla(&f, &cs, dom[0], dom[1]),
                    None => return None,
                };
                if k == 2 {
                    Tipo::Axial { p: c.get(..4)?.try_into().ok()?, ext, tabla: t }
                } else {
                    Tipo::Radial { p: c.get(..6)?.try_into().ok()?, ext, tabla: t }
                }
            }
            k @ 4..=7 => {
                let s = o.as_stream()?;
                let datos = doc.stream(s);
                let i = |k: &str| doc.at(&d, k).int().unwrap_or(0).clamp(0, 32) as usize;
                let (bc, bk, bf) = (i("BitsPerCoordinate"), i("BitsPerComponent"), i("BitsPerFlag"));
                let dec = nums("Decode")?;
                let nc = if f.is_some() { 1 } else { cs.n() };
                if bc == 0 || bk == 0 || dec.len() < 4 + 2 * nc {
                    return None;
                }
                let color = if f.is_some() {
                    Interp::Tabla
                } else if cs.directo() == Some(3) || nc > 4 {
                    Interp::Rgb
                } else {
                    Interp::Comp
                };
                let mut b = Bits { d: &datos, p: 0 };
                let maxc = ((1u64 << bc) - 1) as f64;
                let maxk = ((1u64 << bk) - 1) as f64;
                let punto = |b: &mut Bits| {
                    let x = b.lee(bc) as f64 / maxc;
                    let y = b.lee(bc) as f64 / maxc;
                    (dec[0] + x * (dec[1] - dec[0]), dec[2] + y * (dec[3] - dec[2]))
                };
                let tinta = |b: &mut Bits| -> [f32; 4] {
                    let v: Vec<f64> = (0..nc).map(|i| dec[4 + 2 * i] + b.lee(bk) as f64 / maxk * (dec[5 + 2 * i] - dec[4 + 2 * i])).collect();
                    if color == Interp::Rgb {
                        let c = cs.rgb(&v);
                        [c[0], c[1], c[2], 0.0]
                    } else {
                        std::array::from_fn(|i| v.get(i).copied().unwrap_or(0.0) as f32)
                    }
                };
                let mut v: Vec<Vert> = vec![];
                let mut t: Vec<[u32; 3]> = vec![];
                let mut parches = vec![];
                match k {
                    4 => {
                        let bits = bf + 2 * bc + nc * bk;
                        let mut cola: Vec<u32> = vec![];
                        let mut faltan = 0;
                        while b.hay(bits) {
                            let fl = b.lee(bf) & 3;
                            let (x, y) = punto(&mut b);
                            let c = tinta(&mut b);
                            b.alinea();
                            let i = v.len() as u32;
                            v.push(Vert { x, y, c });
                            if faltan > 0 {
                                cola.push(i);
                                faltan -= 1;
                            } else if fl == 0 || cola.len() < 3 {
                                cola = vec![i];
                                faltan = 2;
                            } else if fl == 1 {
                                cola = vec![cola[1], cola[2], i];
                            } else {
                                cola = vec![cola[0], cola[2], i];
                            }
                            if faltan == 0 && cola.len() == 3 {
                                t.push([cola[0], cola[1], cola[2]]);
                            }
                        }
                    }
                    5 => {
                        let w = doc.at(&d, "VerticesPerRow").int().unwrap_or(0).max(0) as usize;
                        if w < 2 {
                            return None;
                        }
                        while b.hay(2 * bc + nc * bk) {
                            let (x, y) = punto(&mut b);
                            let c = tinta(&mut b);
                            b.alinea();
                            v.push(Vert { x, y, c });
                        }
                        for f in 1..v.len() / w {
                            for c in 1..w {
                                let q = (f * w + c) as u32;
                                let w = w as u32;
                                t.push([q - w - 1, q - w, q - 1]);
                                t.push([q - w, q - 1, q]);
                            }
                        }
                    }
                    _ => {
                        let np = if k == 6 { 12 } else { 16 };
                        let mut ant: Option<([(f64, f64); 12], [[f32; 4]; 4])> = None;
                        while b.hay(bf + 8) {
                            let fl = b.lee(bf) & 3;
                            let mut q = [(0.0, 0.0); 16];
                            let mut c = [[0f32; 4]; 4];
                            let mut de = 0;
                            let mut dc = 0;
                            if let (1..=3, Some((ap, ac))) = (fl, &ant) {
                                // comparte un lado con el anterior
                                let j = fl as usize;
                                for i in 0..4 {
                                    q[i] = ap[(3 * j + i) % 12];
                                }
                                c[0] = ac[j];
                                c[1] = ac[(j + 1) % 4];
                                de = 4;
                                dc = 2;
                            } else if fl != 0 {
                                break;
                            }
                            if !b.hay((np - de) * 2 * bc + (4 - dc) * nc * bk) {
                                break;
                            }
                            for q in &mut q[de..np] {
                                *q = punto(&mut b);
                            }
                            for c in &mut c[dc..] {
                                *c = tinta(&mut b);
                            }
                            b.alinea();
                            let mut o = [(0.0, 0.0); 12];
                            o.copy_from_slice(&q[..12]);
                            ant = Some((o, c));
                            parches.push(Parche::new(&q, c, k == 7));
                        }
                    }
                }
                let (t0, t1) = (dec[4], dec[5]);
                let tb = f.map(|f| (tabla(&f, &cs, t0, t1), t0, t1));
                Tipo::Malla { v, t, parches, tabla: tb, color }
            }
            _ => return None,
        };
        Some(Degradado { fondo, caja, tipo, cs })
    }

    /// Pinta `r` (en píxeles) en `o`, premultiplicado. `m` va del espacio del degradado al del dispositivo.
    pub fn pinta(&self, m: &M, r: IRect, o: &mut [[f32; 4]], con_fondo: bool) {
        let fondo = match self.fondo.filter(|_| con_fondo) {
            Some(c) => [c[0], c[1], c[2], 1.0],
            None => [0.0; 4],
        };
        o.fill(fondo);
        let w = r.w();
        let Some(inv) = m.inv() else { return };
        let limite = self.caja.filter(|c| !c.vacio());
        match &self.tipo {
            Tipo::Funcion { f, dom, m: mf } => {
                self.por_funcion(f, dom, m, mf, r, o);
            }
            Tipo::Axial { p, ext, tabla } => {
                let (dx, dy) = (p[2] - p[0], p[3] - p[1]);
                let l = dx * dx + dy * dy;
                if l == 0.0 {
                    return;
                }
                // t es lineal en la página
                let tx = (inv.a * dx + inv.b * dy) / l;
                let ty = (inv.c * dx + inv.d * dy) / l;
                let t0 = ((inv.e - p[0]) * dx + (inv.f - p[1]) * dy) / l;
                for (j, f) in o.chunks_exact_mut(w).enumerate() {
                    let b = t0 + ty * (r.y0 as f64 + j as f64 + 0.5) + tx * (r.x0 as f64 + 0.5);
                    for (i, q) in f.iter_mut().enumerate() {
                        let t = b + tx * i as f64;
                        if t < 0.0 && !ext[0] || t > 1.0 && !ext[1] || t.is_nan() {
                            continue;
                        }
                        let c = tabla[(t.clamp(0.0, 1.0) * PASOS as f64 + 0.5) as usize];
                        *q = [c[0], c[1], c[2], 1.0];
                    }
                }
            }
            Tipo::Radial { p, ext, tabla } => {
                let [x0, y0, r0, x1, y1, r1] = *p;
                let (cx, cy, dr) = (x1 - x0, y1 - y0, r1 - r0);
                let a = cx * cx + cy * cy - dr * dr;
                let vale = |t: f64| r0 + t * dr >= 0.0 && (t >= 0.0 || ext[0]) && (t <= 1.0 || ext[1]);
                for (j, f) in o.chunks_exact_mut(w).enumerate() {
                    for (i, q) in f.iter_mut().enumerate() {
                        let (x, y) = inv.ap(r.x0 as f64 + i as f64 + 0.5, r.y0 as f64 + j as f64 + 0.5);
                        let (px, py) = (x - x0, y - y0);
                        let b = px * cx + py * cy + r0 * dr;
                        let c = px * px + py * py - r0 * r0;
                        let t = if a.abs() < 1e-12 * (cx * cx + cy * cy + dr * dr) {
                            if b == 0.0 {
                                continue;
                            }
                            c / (2.0 * b)
                        } else {
                            let d = b * b - a * c;
                            if d < 0.0 {
                                continue;
                            }
                            let s = d.sqrt();
                            let (u, v) = ((b + s) / a, (b - s) / a);
                            let (u, v) = if u > v { (u, v) } else { (v, u) };
                            if vale(u) {
                                u
                            } else {
                                v
                            }
                        };
                        if !vale(t) {
                            continue;
                        }
                        let c = tabla[(t.clamp(0.0, 1.0) * PASOS as f64 + 0.5) as usize];
                        *q = [c[0], c[1], c[2], 1.0];
                    }
                }
            }
            Tipo::Malla { v, t, parches, .. } => {
                let rf = r.f();
                for t in t {
                    let q = [v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]].map(|v| {
                        let (x, y) = m.ap(v.x, v.y);
                        Vert { x, y, c: v.c }
                    });
                    self.triangulo(&q, r, o);
                }
                for p in parches {
                    let c = p.caja.con(m);
                    if c.x1 < rf.x0 || c.x0 > rf.x1 || c.y1 < rf.y0 || c.y0 > rf.y1 {
                        continue;
                    }
                    let n = ((c.w().max(c.h()) / 6.0).ceil() as usize).clamp(4, 48);
                    let ber = |t: f64| {
                        let s = 1.0 - t;
                        [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t]
                    };
                    let mut g = Vec::with_capacity((n + 1) * (n + 1));
                    for i in 0..=n {
                        let u = i as f64 / n as f64;
                        let bu = ber(u);
                        for j in 0..=n {
                            let v = j as f64 / n as f64;
                            let bv = ber(v);
                            let (mut x, mut y) = (0.0, 0.0);
                            for a in 0..4 {
                                for b in 0..4 {
                                    let k = bu[a] * bv[b];
                                    x += p.p[a][b].0 * k;
                                    y += p.p[a][b].1 * k;
                                }
                            }
                            let (x, y) = m.ap(x, y);
                            let (u, v) = (u as f32, v as f32);
                            let c = std::array::from_fn(|k| (1.0 - u) * ((1.0 - v) * p.c[0][k] + v * p.c[1][k]) + u * ((1.0 - v) * p.c[3][k] + v * p.c[2][k]));
                            g.push(Vert { x, y, c });
                        }
                    }
                    for i in 0..n {
                        for j in 0..n {
                            let q = i * (n + 1) + j;
                            let (a, b, c, d) = (g[q], g[q + 1], g[q + n + 1], g[q + n + 2]);
                            self.triangulo(&[a, b, c], r, o);
                            self.triangulo(&[b, c, d], r, o);
                        }
                    }
                }
            }
        }
        if let Some(c) = limite {
            // fuera de su caja no pinta (el fondo tampoco)
            for (j, f) in o.chunks_exact_mut(w).enumerate() {
                for (i, q) in f.iter_mut().enumerate() {
                    let (x, y) = inv.ap(r.x0 as f64 + i as f64 + 0.5, r.y0 as f64 + j as f64 + 0.5);
                    if x < c.x0 || x > c.x1 || y < c.y0 || y > c.y1 {
                        *q = [0.0; 4];
                    }
                }
            }
        }
    }

    fn color(&self, c: [f32; 4]) -> [f32; 4] {
        if let Tipo::Malla { tabla, color, .. } = &self.tipo {
            let r = match (color, tabla) {
                (Interp::Tabla, Some((t, a, b))) => {
                    let x = if a == b { 0.0 } else { (c[0] as f64 - a) / (b - a) };
                    t[(x.clamp(0.0, 1.0) * PASOS as f64 + 0.5) as usize]
                }
                (Interp::Comp, _) => self.cs.rgb(&c.map(|x| x as f64)[..self.cs.n().min(4)]),
                _ => [c[0], c[1], c[2]],
            };
            return [r[0], r[1], r[2], 1.0];
        }
        [0.0; 4]
    }
    fn triangulo(&self, v: &[Vert; 3], r: IRect, o: &mut [[f32; 4]]) {
        let (x0, x1) = (v[0].x.min(v[1].x).min(v[2].x), v[0].x.max(v[1].x).max(v[2].x));
        let (y0, y1) = (v[0].y.min(v[1].y).min(v[2].y), v[0].y.max(v[1].y).max(v[2].y));
        if !(x1 >= r.x0 as f64 && x0 <= r.x1 as f64 && y1 >= r.y0 as f64 && y0 <= r.y1 as f64) {
            return;
        }
        let det = (v[1].x - v[0].x) * (v[2].y - v[0].y) - (v[2].x - v[0].x) * (v[1].y - v[0].y);
        if det == 0.0 || !det.is_finite() {
            return;
        }
        let w = r.w();
        let ya = ((y0 - 0.5).ceil() as i64).max(r.y0 as i64);
        let yb = ((y1 - 0.5).floor() as i64).min(r.y1 as i64 - 1);
        for y in ya..=yb {
            let cy = y as f64 + 0.5;
            // de qué a qué x corta la línea al triángulo
            let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
            for i in 0..3 {
                let (p, q) = (&v[i], &v[(i + 1) % 3]);
                if (p.y <= cy) != (q.y <= cy) || p.y == cy {
                    let x = if p.y == q.y { p.x } else { p.x + (cy - p.y) * (q.x - p.x) / (q.y - p.y) };
                    a = a.min(x);
                    b = b.max(x);
                }
            }
            if a > b {
                continue;
            }
            // un pelo de más, para que no queden rendijas entre triángulos
            let xa = ((a - 0.5 - 1e-6).ceil() as i64).max(r.x0 as i64);
            let xb = ((b - 0.5 + 1e-6).floor() as i64).min(r.x1 as i64 - 1);
            for x in xa..=xb {
                let cx = x as f64 + 0.5;
                let l1 = (((cx - v[0].x) * (v[2].y - v[0].y) - (v[2].x - v[0].x) * (cy - v[0].y)) / det).clamp(0.0, 1.0) as f32;
                let l2 = (((v[1].x - v[0].x) * (cy - v[0].y) - (cx - v[0].x) * (v[1].y - v[0].y)) / det).clamp(0.0, 1.0) as f32;
                let l0 = 1.0 - l1 - l2;
                let c = std::array::from_fn(|k| l0 * v[0].c[k] + l1 * v[1].c[k] + l2 * v[2].c[k]);
                o[(y - r.y0 as i64) as usize * w + (x - r.x0 as i64) as usize] = self.color(c);
            }
        }
    }
    fn por_funcion(&self, f: &Funcion, dom: &[f64; 4], m: &M, mf: &M, r: IRect, o: &mut [[f32; 4]]) {
        let Some(inv_m) = inv_limpia(m) else { return };
        let Some(inv_mf) = inv_lin_limpia(mf) else { return };
        let n = f.salidas.max(self.cs.n()).clamp(1, MAX_SAL);
        let nc = self.cs.n().max(1);
        // por cuadros de píxeles vecinos, que suelen costar parecido
        const L: usize = 20;
        let (w, h) = (r.w(), r.h());
        let mut mem = Default::default();
        let mut x = [vec![0.0; L * L], vec![0.0; L * L]];
        let mut sitio = [0usize; L * L];
        let mut v = vec![0.0; n * L * L];
        for by in (0..h).step_by(L) {
            for bx in (0..w).step_by(L) {
                let mut k = 0;
                for j in by..(by + L).min(h) {
                    let y = r.y0 as f64 + j as f64 + 0.5;
                    for i in bx..(bx + L).min(w) {
                        let (px, py) = inv_m.ap(r.x0 as f64 + i as f64 + 0.5, y);
                        let p = inv_mf.vec(px - mf.e, py - mf.f);
                        if p.0 < dom[0] || p.0 > dom[1] || p.1 < dom[2] || p.1 > dom[3] {
                            continue;
                        }
                        (x[0][k], x[1][k], sitio[k]) = (p.0, p.1, j * w + i);
                        k += 1;
                    }
                }
                if k == 0 {
                    continue;
                }
                f.eval_lote(&mut x, k, &mut v[..n * k], &mut mem);
                for (i, q) in sitio[..k].iter().enumerate() {
                    let c: [f64; MAX_SAL] = std::array::from_fn(|j| if j < n { v[j * k + i] } else { 0.0 });
                    let c = self.cs.rgb(&c[..nc]);
                    o[*q] = [c[0], c[1], c[2], 1.0];
                }
            }
        }
    }
    /// Lo que cuesta pintar cada píxel, a ojo.
    pub fn peso(&self) -> f64 {
        match &self.tipo {
            Tipo::Malla { t, parches, .. } => 4.0 + t.len() as f64 + 50.0 * parches.len() as f64,
            _ => 4.0,
        }
    }
}

impl Parche {
    fn new(q: &[(f64, f64); 16], c: [[f32; 4]; 4], tensor: bool) -> Parche {
        // los doce del borde van en el sentido en que los da el fichero
        let mut p = [[(0.0, 0.0); 4]; 4];
        for (k, (i, j)) in [(0, 0), (0, 1), (0, 2), (0, 3), (1, 3), (2, 3), (3, 3), (3, 2), (3, 1), (3, 0), (2, 0), (1, 0)].into_iter().enumerate() {
            p[i][j] = q[k];
        }
        if tensor {
            p[1][1] = q[12];
            p[1][2] = q[13];
            p[2][2] = q[14];
            p[2][1] = q[15];
        } else {
            // Coons: los de dentro salen de los del borde
            let f = |a: [((f64, f64), f64); 8]| {
                let mut r = (0.0, 0.0);
                for (q, k) in a {
                    r.0 += q.0 * k / 9.0;
                    r.1 += q.1 * k / 9.0;
                }
                r
            };
            let g = p;
            p[1][1] = f([(g[0][0], -4.0), (g[0][1], 6.0), (g[1][0], 6.0), (g[0][3], -2.0), (g[3][0], -2.0), (g[3][1], 3.0), (g[1][3], 3.0), (g[3][3], -1.0)]);
            p[1][2] = f([(g[0][3], -4.0), (g[0][2], 6.0), (g[1][3], 6.0), (g[0][0], -2.0), (g[3][3], -2.0), (g[3][2], 3.0), (g[1][0], 3.0), (g[3][0], -1.0)]);
            p[2][1] = f([(g[3][0], -4.0), (g[3][1], 6.0), (g[2][0], 6.0), (g[3][3], -2.0), (g[0][0], -2.0), (g[0][1], 3.0), (g[2][3], 3.0), (g[0][3], -1.0)]);
            p[2][2] = f([(g[3][3], -4.0), (g[3][2], 6.0), (g[2][3], 6.0), (g[3][0], -2.0), (g[0][3], -2.0), (g[0][2], 3.0), (g[2][0], 3.0), (g[0][0], -1.0)]);
        }
        let mut caja = Rect::NADA;
        for f in &p {
            for q in f {
                caja.mas(q.0, q.1);
            }
        }
        Parche { p, c, caja }
    }
}

/// Inversa que evita multiplicar por el determinante en matrices derechas (sin redondeo extra en la traslación).
fn inv_limpia(m: &M) -> Option<M> {
    let r = if m.b == 0.0 && m.c == 0.0 {
        if m.a == 0.0 || m.d == 0.0 {
            return None;
        }
        M::new(1.0 / m.a, 0.0, 0.0, 1.0 / m.d, -m.e / m.a, -m.f / m.d)
    } else if m.a == 0.0 && m.d == 0.0 {
        if m.b == 0.0 || m.c == 0.0 {
            return None;
        }
        M::new(0.0, 1.0 / m.c, 1.0 / m.b, 0.0, -m.f / m.b, -m.e / m.c)
    } else {
        return m.inv();
    };
    [r.a, r.b, r.c, r.d, r.e, r.f].iter().all(|x| x.is_finite()).then_some(r)
}

/// Parte lineal de la inversa de `m`, sin pasar por `det()` cuando es derecha.
fn inv_lin_limpia(m: &M) -> Option<M> {
    let r = if m.b == 0.0 && m.c == 0.0 {
        if m.a == 0.0 || m.d == 0.0 {
            return None;
        }
        M::new(1.0 / m.a, 0.0, 0.0, 1.0 / m.d, 0.0, 0.0)
    } else if m.a == 0.0 && m.d == 0.0 {
        if m.b == 0.0 || m.c == 0.0 {
            return None;
        }
        M::new(0.0, 1.0 / m.c, 1.0 / m.b, 0.0, 0.0, 0.0)
    } else {
        let k = m.det();
        if k == 0.0 || !k.is_finite() {
            return None;
        }
        M::new(m.d / k, -m.b / k, -m.c / k, m.a / k, 0.0, 0.0)
    };
    [r.a, r.b, r.c, r.d].iter().all(|x| x.is_finite()).then_some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inversa_dos_pasos_sin_deriva() {
        // 1000 pt -> 1008 px: M::inv() daba f = 999.9999999999999 por dividir por det = -1.008^2
        let ex = 1008.0 / 1000.0;
        let m = M::new(ex, 0.0, 0.0, -ex, 0.0, 1000.0 * ex);
        let im = inv_limpia(&m).unwrap();
        assert_eq!(im.f, 1000.0);
        assert_eq!(im.e, 0.0);

        // Rotación 90° (a=0, d=0): x' = c*y + e, y' = b*x + f
        let rot = M::new(0.0, 2.0, -4.0, 0.0, 100.0, 200.0);
        let ir = inv_limpia(&rot).unwrap();
        let (x, y) = rot.ap(7.5, -3.25);
        let (rx, ry) = ir.ap(x, y);
        assert!((rx - 7.5).abs() < 1e-12 && (ry + 3.25).abs() < 1e-12);
        let irl = inv_lin_limpia(&rot).unwrap();
        let (lx, ly) = irl.vec(x - rot.e, y - rot.f);
        assert!((lx - 7.5).abs() < 1e-12 && (ly + 3.25).abs() < 1e-12);

        // Singular debe devolver None
        assert!(inv_limpia(&M::new(0.0, 0.0, 0.0, 1.0, 0.0, 0.0)).is_none());
        assert!(inv_lin_limpia(&M::new(0.0, 1.0, 0.0, 0.0, 0.0, 0.0)).is_none());
    }
}

