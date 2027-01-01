//! Espacios de color. Todo acaba en sRGB.
use crate::doc::Doc;
use crate::function::{Funcion, MAX_SAL};
use crate::obj::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

mod bytes;

pub use bytes::{Bytes, byte};

pub type Rgb = [f32; 3];

#[derive(Debug)]
pub enum Cs {
    Gris,
    Rgb,
    Cmyk,
    CalGris { g: f64 },
    CalRgb { blanco: [f64; 3], g: [f64; 3], m: [f64; 9] },
    Lab { blanco: [f64; 3], rango: [f64; 4] },
    Icc { n: usize, perfil: Perfil, alt: Arc<Cs>, rango: Vec<(f64, f64)> },
    Indexado { max: usize, tabla: Vec<Rgb> },
    Tinta { n: usize, alt: Arc<Cs>, f: Funcion, nada: bool },
    Patron(Option<Arc<Cs>>),
}

#[derive(Debug)]
pub enum Perfil {
    /// Como el espacio del dispositivo con los mismos componentes.
    Igual,
    Matriz { trc: [Vec<f32>; 3], m: [f32; 9] },
    Curva(Vec<f32>),
    Tabla(Box<TablaIcc>),
}
#[derive(Debug)]
pub struct TablaIcc {
    ent: Vec<Vec<f32>>,
    rej: usize,
    /// El cuarto no se usa: así se suman de una vez.
    clut: Vec<[f32; 4]>,
}

fn fix(d: &[u8], p: usize) -> f32 {
    d.get(p..p + 4).map_or(0.0, |b| i32::from_be_bytes(b.try_into().unwrap()) as f32 / 65536.0)
}
fn u32b(d: &[u8], p: usize) -> usize {
    d.get(p..p + 4).map_or(0, |b| u32::from_be_bytes(b.try_into().unwrap()) as usize)
}
fn u16b(d: &[u8], p: usize) -> usize {
    d.get(p..p + 2).map_or(0, |b| u16::from_be_bytes(b.try_into().unwrap()) as usize)
}

/// Una curva de tono como tabla de 1024 valores.
fn curva(d: &[u8]) -> Option<Vec<f32>> {
    let f: Box<dyn Fn(f32) -> f32> = match d.get(..4)? {
        b"curv" => {
            let n = u32b(d, 8);
            if n == 0 {
                Box::new(|x| x)
            } else if n == 1 {
                let g = u16b(d, 12) as f32 / 256.0;
                Box::new(move |x: f32| x.powf(g))
            } else {
                if d.len() < 12 + 2 * n {
                    return None;
                }
                let v: Vec<f32> = (0..n).map(|i| u16b(d, 12 + 2 * i) as f32 / 65535.0).collect();
                Box::new(move |x: f32| {
                    let y = x * (n - 1) as f32;
                    let i = (y as usize).min(n - 2);
                    v[i] + (v[i + 1] - v[i]) * (y - i as f32)
                })
            }
        }
        b"para" => {
            let t = u16b(d, 8);
            let p: Vec<f32> = (0..7).map(|i| fix(d, 12 + 4 * i)).collect();
            let (g, a, b, c, dd, e, f) = (p[0], p[1], p[2], p[3], p[4], p[5], p[6]);
            Box::new(move |x: f32| match t {
                0 => x.powf(g),
                1 => if x >= -b / a { (a * x + b).powf(g) } else { 0.0 },
                2 => if x >= -b / a { (a * x + b).powf(g) + c } else { c },
                3 => if x >= dd { (a * x + b).powf(g) } else { c * x },
                _ => if x >= dd { (a * x + b).powf(g) + e } else { c * x + f },
            })
        }
        _ => return None,
    };
    Some((0..1024).map(|i| f(i as f32 / 1023.0).clamp(0.0, 1.0)).collect())
}
#[inline]
fn mira(t: &[f32], x: f32) -> f32 {
    let y = x.clamp(0.0, 1.0) * 1023.0;
    let i = (y as usize).min(1022);
    t[i] + (t[i + 1] - t[i]) * (y - i as f32)
}

pub fn a_srgb(v: f32) -> f32 {
    if v <= 0.0031308 {
        12.92 * v.max(0.0)
    } else {
        1.055 * v.min(1.0).powf(1.0 / 2.4) - 0.055
    }
}
/// XYZ relativo a D50 a sRGB lineal.
const D50: [f32; 9] = [3.1338561, -1.6168667, -0.4906146, -0.9787684, 1.9161415, 0.0334540, 0.0719453, -0.2289914, 1.4052427];
const D65: [f64; 9] = [3.2404542, -1.5371385, -0.4985314, -0.9692660, 1.8760108, 0.0415560, 0.0556434, -0.2040259, 1.0572252];

fn lab_xyz(l: f64, a: f64, b: f64) -> [f64; 3] {
    let m = (l + 16.0) / 116.0;
    let g = |x: f64| if x >= 6.0 / 29.0 { x * x * x } else { 108.0 / 841.0 * (x - 4.0 / 29.0) };
    [g(m + a / 500.0), g(m), g(m - b / 200.0)]
}

impl Perfil {
    pub fn new(d: &[u8], n: usize) -> Perfil {
        Self::lee(d, n).unwrap_or(Perfil::Igual)
    }
    fn lee(d: &[u8], n: usize) -> Option<Perfil> {
        if d.len() < 132 || d.get(36..40)? != b"acsp" {
            return None;
        }
        let nt = u32b(d, 128).min(200);
        let tag = |k: &[u8]| -> Option<&[u8]> {
            (0..nt).find_map(|i| {
                let e = d.get(132 + 12 * i..144 + 12 * i)?;
                if &e[..4] == k {
                    d.get(u32b(e, 4)..u32b(e, 4).checked_add(u32b(e, 8))?)
                } else {
                    None
                }
            })
        };
        let esp = &d[16..20];
        let lab = &d[20..24] == b"Lab ";
        if n == 3 && esp == b"RGB " {
            if let (Some(r), Some(g), Some(b), Some(tr), Some(tg), Some(tb)) = (tag(b"rXYZ"), tag(b"gXYZ"), tag(b"bXYZ"), tag(b"rTRC"), tag(b"gTRC"), tag(b"bTRC")) {
                let c = [r, g, b].map(|t| [fix(t, 8), fix(t, 12), fix(t, 16)]);
                let mut m = [0f32; 9];
                for i in 0..3 {
                    for j in 0..3 {
                        m[i * 3 + j] = (0..3).map(|k| D50[i * 3 + k] * c[j][k]).sum();
                    }
                }
                let trc = [curva(tr)?, curva(tg)?, curva(tb)?];
                let p = Perfil::Matriz { trc, m };
                // si es casi sRGB, ni se toca
                let casi = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.5, 0.5, 0.5], [0.8, 0.4, 0.2], [0.2, 0.3, 0.7]]
                    .iter()
                    .all(|c| p.rgb(c).iter().zip(c).all(|(a, b)| (a - b).abs() < 0.02));
                return Some(if casi { Perfil::Igual } else { p });
            }
        }
        if n == 1 && esp == b"GRAY" {
            let t = curva(tag(b"kTRC")?)?;
            let v: Vec<f32> = t.iter().map(|x| a_srgb(*x)).collect();
            if v.iter().enumerate().all(|(i, x)| (x - i as f32 / 1023.0).abs() < 0.03) {
                return None;
            }
            return Some(Perfil::Curva(v));
        }
        if (n == 4 && esp == b"CMYK") || (n == 3 && matches!(esp, b"RGB " | b"Lab ")) {
            let t = tag(b"A2B0").or(tag(b"A2B1"))?;
            return tabla_icc(t, n, lab);
        }
        None
    }
    pub fn rgb(&self, c: &[f32]) -> Rgb {
        match self {
            Perfil::Matriz { trc, m } => {
                let l = [mira(&trc[0], c[0]), mira(&trc[1], c[1]), mira(&trc[2], c[2])];
                std::array::from_fn(|i| a_srgb(m[i * 3] * l[0] + m[i * 3 + 1] * l[1] + m[i * 3 + 2] * l[2]))
            }
            Perfil::Curva(t) => [mira(t, c[0]); 3],
            Perfil::Tabla(t) => t.rgb(c),
            Perfil::Igual => [c[0], c[1 % c.len()], c[2 % c.len()]],
        }
    }
}

fn tabla_icc(t: &[u8], n: usize, lab: bool) -> Option<Perfil> {
    let k = t.get(..4)?;
    let (ni, no, g) = (*t.get(8)? as usize, *t.get(9)? as usize, *t.get(10)? as usize);
    if ni != n || no != 3 {
        return None;
    }
    let mut ent = vec![];
    let clut_b: Vec<f32>;
    let sal: Vec<Vec<f32>>;
    let rej;
    let interp = |v: &[f32], x: f32| -> f32 {
        let y = x.clamp(0.0, 1.0) * (v.len() - 1) as f32;
        let i = (y as usize).min(v.len().max(2) - 2);
        v[i] + (v[(i + 1).min(v.len() - 1)] - v[i]) * (y - i as f32)
    };
    let largo = |v: Vec<f32>| -> Vec<f32> { (0..1024).map(|i| interp(&v, i as f32 / 1023.0)).collect() };
    let mut v4 = false;
    if k == b"mft2" || k == b"mft1" {
        let (ne, ns, mut p, b) = if k == b"mft2" { (u16b(t, 48), u16b(t, 50), 52, 2) } else { (256, 256, 48, 1) };
        rej = g;
        let nc = g.checked_pow(n as u32)?.checked_mul(3)?;
        if ne < 2 || ns < 2 || g < 2 || t.len() < p + b * (ne * n + nc + ns * 3) {
            return None;
        }
        let lee = |q: usize| if b == 2 { u16b(t, q) as f32 / 65535.0 } else { t[q] as f32 / 255.0 };
        for i in 0..n {
            ent.push(largo((0..ne).map(|j| lee(p + b * (i * ne + j))).collect()));
        }
        p += b * ne * n;
        clut_b = (0..nc).map(|j| lee(p + b * j)).collect();
        p += b * nc;
        sal = (0..3).map(|i| (0..ns).map(|j| lee(p + b * (i * ns + j))).collect()).collect();
        if k == b"mft1" {
            v4 = true;
        }
    } else if k == b"mAB " {
        v4 = true;
        let (ob, om, _omc, oc, oa) = (u32b(t, 12), u32b(t, 16), u32b(t, 20), u32b(t, 24), u32b(t, 28));
        let _ = om;
        if oc == 0 || oa == 0 {
            return None;
        }
        let curvas = |mut p: usize, n: usize| -> Option<Vec<Vec<f32>>> {
            let mut v = vec![];
            for _ in 0..n {
                let d = t.get(p..)?;
                v.push(curva(d)?);
                let l = if d.starts_with(b"curv") { 12 + 2 * u32b(d, 8) } else { 12 + 4 * [1, 3, 4, 5, 7][u16b(d, 8).min(4)] };
                p += l.next_multiple_of(4);
            }
            Some(v)
        };
        ent = curvas(oa, n)?;
        sal = curvas(ob, 3)?;
        rej = *t.get(oc)? as usize;
        if rej < 2 || (0..n).any(|i| t.get(oc + i) != Some(&(rej as u8))) {
            return None;
        }
        let b = *t.get(oc + 16)? as usize;
        let nc = rej.checked_pow(n as u32)?.checked_mul(3)?;
        if t.len() < oc + 20 + b * nc || !(1..=2).contains(&b) {
            return None;
        }
        clut_b = (0..nc).map(|j| if b == 2 { u16b(t, oc + 20 + 2 * j) as f32 / 65535.0 } else { t[oc + 20 + j] as f32 / 255.0 }).collect();
    } else {
        return None;
    }
    // cada nudo de la rejilla, ya en sRGB
    let clut = clut_b
        .chunks_exact(3)
        .map(|c| {
            let v = [interp(&sal[0], c[0]), interp(&sal[1], c[1]), interp(&sal[2], c[2])];
            let xyz = if lab {
                let e = if v4 { 1.0 } else { 65535.0 / 65280.0 };
                let x = lab_xyz((v[0] * 100.0 * e) as f64, (v[1] * 255.0 * e - 128.0) as f64, (v[2] * 255.0 * e - 128.0) as f64);
                [x[0] as f32 * 0.9642, x[1] as f32, x[2] as f32 * 0.8249]
            } else {
                v.map(|x| x * (1.0 + 32767.0 / 32768.0))
            };
            // compensación del punto negro, como hacen los visores
            let c = |i: usize| a_srgb(D50[i * 3] * xyz[0] + D50[i * 3 + 1] * xyz[1] + D50[i * 3 + 2] * xyz[2]);
            [c(0), c(1), c(2), 0.0]
        })
        .collect();
    Some(Perfil::Tabla(Box::new(TablaIcc { ent, rej, clut })))
}
impl TablaIcc {
    /// En qué casilla cae un valor de un componente, y cuánto pasa de donde empieza.
    fn nudo(&self, i: usize, x: f32) -> (usize, f32) {
        let y = mira(&self.ent[i], x).clamp(0.0, 1.0) * (self.rej - 1) as f32;
        let e = (y as usize).min(self.rej - 2);
        (e, y - e as f32)
    }
    fn rgb(&self, c: &[f32]) -> Rgb {
        let n = self.ent.len();
        let mut i0 = [0usize; 4];
        let mut f = [0f32; 4];
        for i in 0..n {
            (i0[i], f[i]) = self.nudo(i, c[i]);
        }
        let mut o = [0f32; 3];
        for m in 0..1 << n {
            let mut p = 1.0;
            let mut k = 0;
            for i in 0..n {
                let a = m >> i & 1;
                p *= if a == 1 { f[i] } else { 1.0 - f[i] };
                k = k * self.rej + i0[i] + a;
            }
            if p > 0.0 {
                for j in 0..3 {
                    o[j] += p * self.clut[k][j];
                }
            }
        }
        o
    }
}

/// Cuántos colores de la tabla hay entre dos niveles seguidos de cada tinta.
const PASOS: [usize; 4] = [729, 81, 9, 1];
/// Lo que mide la tabla: los 6561 colores y un relleno, para no tener que mirar si se sale.
const TABLA: usize = 8192;

/// 9 niveles de cada tinta, tomados de PDFium: la de imprenta de siempre. El cuarto número no se usa.
fn tabla_cmyk() -> &'static [[f32; 4]; TABLA] {
    static T: std::sync::OnceLock<Box<[[f32; 4]; TABLA]>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let b = crate::filters::flate::zlib(include_bytes!("../datos/cmyk.bin.z"), 1 << 16);
        let mut t = Box::new([[0.0; 4]; TABLA]);
        for (t, p) in t.iter_mut().zip(b.chunks_exact(3)) {
            *t = [p[0], p[1], p[2], 0].map(|x| x as f32 / 255.0);
        }
        t
    })
}
/// El nivel de una tinta y lo que pasa de él.
fn nudo_cmyk(x: f32) -> (usize, f32) {
    let x = x.clamp(0.0, 1.0) * 8.0;
    let e = (x as usize).min(7);
    (e, x - e as f32)
}
/// Lo que hay entre los niveles de la tabla, a partir del color `i`. De cada tinta, los bits de lo que pasa y su paso, juntos en un
/// número (los 32 altos y los 16 bajos) para ordenarlos sin saltos: de mayor a menor bastan cinco puntos en vez de dieciséis.
#[inline(always)]
fn entre_nudos(t: &[[f32; 4]; TABLA], mut i: usize, mut f: [u64; 4]) -> [f32; 4] {
    for (a, b) in [(0, 1), (2, 3), (0, 2), (1, 3), (1, 2)] {
        (f[a], f[b]) = (f[a].max(f[b]), f[a].min(f[b]));
    }
    let mut o = [0.0; 4];
    let mut ant = 1.0;
    for f in f {
        let (x, p) = (f32::from_bits((f >> 32) as u32), &t[i % TABLA]);
        for j in 0..4 {
            o[j] += (ant - x) * p[j];
        }
        ant = x;
        i += f as u16 as usize;
    }
    let p = &t[i % TABLA];
    for j in 0..4 {
        o[j] += ant * p[j];
    }
    o
}
/// CMYK sin perfil.
pub fn cmyk(c: f32, m: f32, y: f32, k: f32) -> Rgb {
    let mut i = 0;
    let mut f = [0; 4];
    for (x, (f, paso)) in [c, m, y, k].into_iter().zip(f.iter_mut().zip(PASOS)) {
        let (e, pasa) = nudo_cmyk(x);
        i += e * paso;
        *f = (pasa.to_bits() as u64) << 32 | paso as u64;
    }
    let o = entre_nudos(tabla_cmyk(), i, f);
    [o[0], o[1], o[2]]
}

/// Las tintas que dan un color, con casi todo el negro que se pueda: lo contrario de `cmyk`. Lo que no se puede imprimir se queda en lo
/// más parecido.
pub fn a_cmyk(c: Rgb) -> [f32; 4] {
    // buscarlas cuesta: se buscan las de los colores de una rejilla, según hacen falta, y lo de en medio sale de las de alrededor
    const N: usize = 33;
    static REJILLA: [AtomicU64; N * N * N] = [const { AtomicU64::new(0) }; N * N * N];
    let (mut i, mut f) = ([0; 3], [0.0; 3]);
    for t in 0..3 {
        let x = c[t].clamp(0.0, 1.0) * (N - 1) as f32;
        i[t] = (x as usize).min(N - 2);
        f[t] = x - i[t] as f32;
    }
    let mut o = [0.0; 4];
    for k in 0..8 {
        let e = [k >> 2, k >> 1 & 1, k & 1];
        let p = (0..3).fold(1.0, |p, t| p * if e[t] == 1 { f[t] } else { 1.0 - f[t] });
        if p == 0.0 {
            continue;
        }
        let n = [i[0] + e[0], i[1] + e[1], i[2] + e[2]];
        let g = &REJILLA[(n[0] * N + n[1]) * N + n[2]];
        let mut v = g.load(Relaxed);
        if v == 0 {
            // de 0 a 65534 cada una, más uno
            v = busca_tintas(n.map(|x| x as f32 / (N - 1) as f32)).iter().fold(0, |v, t| v << 16 | (t * 65534.0 + 1.5) as u64);
            g.store(v, Relaxed);
        }
        for (t, o) in o.iter_mut().enumerate() {
            *o += p * ((v >> (48 - 16 * t) & 0xFFFF) as f32 - 1.0) / 65534.0;
        }
    }
    o
}
fn busca_tintas(c: Rgb) -> [f32; 4] {
    // tanto negro como se pueda sin pasarse en ningún color, y lo que falte, como si cada tinta solo quitara el suyo
    let (mut k, mut paso) = (0.0, 0.5);
    for _ in 0..10 {
        let g = cmyk(0.0, 0.0, 0.0, k + paso);
        if (0..3).all(|i| g[i] >= c[i] - 1e-3) {
            k += paso;
        }
        paso /= 2.0;
    }
    k = if k > 0.998 { 1.0 } else { k };
    let g = cmyk(0.0, 0.0, 0.0, k);
    let t = |i: usize| (1.0 - c[i] / g[i].max(1e-3)).clamp(0.0, 1.0);
    let a = ajusta(c, [t(0), t(1), t(2), k]);
    if a.1 < 1e-4 {
        return a.0;
    }
    // desde otro sitio, por si se ha atascado
    let b = ajusta(c, [1.0 - c[0], 1.0 - c[1], 1.0 - c[2], 0.0]);
    if b.1 < a.1 { b.0 } else { a.0 }
}
/// Las corrige con lo que dan de verdad, moviéndolas lo menos posible (Gauss-Newton). También, lo que les falta.
fn ajusta(c: Rgb, mut t: [f32; 4]) -> ([f32; 4], f32) {
    let da = |t: &[f32; 4]| cmyk(t[0], t[1], t[2], t[3]);
    let falta = |t: &[f32; 4]| std::array::from_fn(|i| c[i] - da(t)[i]);
    let mide = |r: &Rgb| r.iter().map(|x| x * x).sum::<f32>();
    let mut r: Rgb = falta(&t);
    let mut freno = 1e-3;
    for _ in 0..40 {
        if mide(&r) < 1e-6 {
            break;
        }
        // cuánto cambia cada color con cada tinta
        let mut j: [Rgb; 4] = std::array::from_fn(|i| {
            let (mut a, mut b) = (t, t);
            a[i] = (t[i] - 0.02).max(0.0);
            b[i] = (t[i] + 0.02).min(1.0);
            let (x, y) = (da(&a), da(&b));
            std::array::from_fn(|k| (y[k] - x[k]) / (b[i] - a[i]))
        });
        // las que ya no dan más de sí se quedan quietas
        let mut d = [0.0f32; 4];
        for _ in 0..4 {
            let m: [[f32; 3]; 3] = std::array::from_fn(|a| std::array::from_fn(|b| j.iter().map(|j| j[a] * j[b]).sum::<f32>() + if a == b { freno } else { 0.0 }));
            let Some(l) = resuelve(m, r) else { break };
            d = j.map(|j| (0..3).map(|k| j[k] * l[k]).sum());
            let Some(i) = (0..4).find(|i| t[*i] <= 0.0 && d[*i] < 0.0 || t[*i] >= 1.0 && d[*i] > 0.0) else { break };
            j[i] = [0.0; 3];
        }
        let n = std::array::from_fn(|i| (t[i] + d[i]).clamp(0.0, 1.0));
        let q = falta(&n);
        if mide(&q) < mide(&r) {
            (t, r, freno) = (n, q, freno * 0.3);
        } else {
            freno *= 10.0;
        }
    }
    (t, mide(&r))
}
/// Tres ecuaciones con tres incógnitas.
fn resuelve(m: [[f32; 3]; 3], r: Rgb) -> Option<Rgb> {
    let det = |a: Rgb, b: Rgb, c: Rgb| a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
    let d = det(m[0], m[1], m[2]);
    // (la matriz es simétrica: sus filas son sus columnas)
    (d.abs() > 1e-20).then(|| [det(r, m[1], m[2]) / d, det(m[0], r, m[2]) / d, det(m[0], m[1], r) / d])
}

/// Los espacios sin datos son siempre el mismo, para que dos estados iguales se reconozcan.
fn comun(i: usize) -> Arc<Cs> {
    static C: std::sync::OnceLock<[Arc<Cs>; 4]> = std::sync::OnceLock::new();
    C.get_or_init(|| [Cs::Gris, Cs::Rgb, Cs::Cmyk, Cs::Patron(None)].map(Arc::new))[i].clone()
}
/// Lo que distingue unos recursos de otros a la hora de leer un color: los espacios por defecto (0 si no hay).
pub fn marca(doc: &Doc, res: &Obj) -> u64 {
    use std::hash::{Hash, Hasher};
    let r = doc.resolve(res);
    let Some(d) = r.as_dict() else { return 0 };
    let c = doc.at(d, "ColorSpace");
    let Some(c) = c.as_dict() else { return 0 };
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut hay = false;
    for k in ["DefaultGray", "DefaultRGB", "DefaultCMYK"] {
        let v = c.get(k);
        if !v.is_null() {
            hay = true;
            (k, format!("{v:?}")).hash(&mut h);
        }
    }
    if hay {
        h.finish() | 1
    } else {
        0
    }
}

impl Cs {
    pub fn gris() -> Arc<Cs> {
        comun(0)
    }
    pub fn n(&self) -> usize {
        match self {
            Cs::Gris | Cs::CalGris { .. } | Cs::Indexado { .. } => 1,
            Cs::Rgb | Cs::CalRgb { .. } | Cs::Lab { .. } => 3,
            Cs::Cmyk => 4,
            Cs::Icc { n, .. } | Cs::Tinta { n, .. } => *n,
            Cs::Patron(b) => b.as_ref().map_or(0, |b| b.n()),
        }
    }
    pub fn new(doc: &Doc, o: &Obj, res: &Obj) -> Option<Arc<Cs>> {
        Self::rec(doc, o, res, 0)
    }
    /// `res`: los recursos en vigor, por los nombres propios y los espacios por defecto.
    pub fn rec(doc: &Doc, o: &Obj, res: &Obj, prof: usize) -> Option<Arc<Cs>> {
        if prof > 16 {
            return None;
        }
        let id = if let Obj::Ref(n, _) = o { *n } else { 0 };
        let clave = (id, if id != 0 { marca(doc, res) } else { 0 });
        if id != 0 {
            if let Some(c) = doc.cachés.cs.lock().unwrap().get(&clave) {
                return c.clone();
            }
        }
        let r = Self::hacer(doc, &doc.resolve(o), res, prof);
        if id != 0 {
            doc.cachés.cs.lock().unwrap().insert(clave, r.clone());
        }
        r
    }
    fn hacer(doc: &Doc, o: &Obj, res: &Obj, prof: usize) -> Option<Arc<Cs>> {
        let propio = |k: &str| -> Option<Arc<Cs>> {
            if prof > 8 {
                return None;
            }
            let r = doc.resolve(res);
            let c = doc.at(r.as_dict()?, "ColorSpace");
            let v = c.as_dict()?.get(k);
            if v.is_null() || doc.resolve(v).is_name(k) {
                return None;
            }
            Self::rec(doc, v, &Obj::Null, prof + 1)
        };
        if let Some(n) = o.as_name() {
            return match n {
                b"DeviceGray" | b"G" | b"CalGray" => Some(propio("DefaultGray").filter(|c| c.n() == 1).unwrap_or_else(Cs::gris)),
                b"DeviceRGB" | b"RGB" | b"CalRGB" => Some(propio("DefaultRGB").filter(|c| c.n() == 3).unwrap_or_else(|| comun(1))),
                b"DeviceCMYK" | b"CMYK" | b"CalCMYK" => Some(propio("DefaultCMYK").filter(|c| c.n() == 4).unwrap_or_else(|| comun(2))),
                b"Pattern" => Some(comun(3)),
                _ => {
                    let r = doc.resolve(res);
                    let c = doc.at(r.as_dict()?, "ColorSpace");
                    let v = c.as_dict()?.get_b(n).clone();
                    if v.is_null() || doc.resolve(&v).as_name() == Some(n) {
                        return None;
                    }
                    Self::rec(doc, &v, res, prof + 1)
                }
            };
        }
        let a = o.as_array()?;
        let t = doc.resolve(a.first()?);
        let g = |i: usize| a.get(i).cloned().unwrap_or_default();
        let blanco = |d: &Dict| -> [f64; 3] {
            let v = doc.nums(d.get("WhitePoint")).unwrap_or_default();
            if v.len() == 3 && v.iter().all(|x| *x > 0.0) {
                [v[0], v[1], v[2]]
            } else {
                [0.9505, 1.0, 1.089]
            }
        };
        Some(Arc::new(match t.as_name()? {
            b"CalGray" => {
                let d = doc.resolve(&g(1));
                let d = d.as_dict()?;
                Cs::CalGris { g: doc.at(d, "Gamma").num().unwrap_or(1.0) }
            }
            b"CalRGB" => {
                let d = doc.resolve(&g(1));
                let d = d.as_dict()?;
                let gm = doc.nums(d.get("Gamma")).filter(|v| v.len() == 3).unwrap_or(vec![1.0; 3]);
                let m = doc.nums(d.get("Matrix")).filter(|v| v.len() == 9).unwrap_or(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
                Cs::CalRgb { blanco: blanco(d), g: [gm[0], gm[1], gm[2]], m: m.try_into().unwrap() }
            }
            b"Lab" => {
                let d = doc.resolve(&g(1));
                let d = d.as_dict()?;
                let r = doc.nums(d.get("Range")).filter(|v| v.len() == 4).unwrap_or(vec![-100.0, 100.0, -100.0, 100.0]);
                Cs::Lab { blanco: blanco(d), rango: r.try_into().unwrap() }
            }
            b"ICCBased" => {
                let s = doc.resolve(&g(1));
                let s = s.as_stream()?;
                let n = doc.at(&s.dict, "N").int().unwrap_or(0) as usize;
                let alt = s.dict.get("Alternate");
                let alt = if alt.is_null() { None } else { Self::rec(doc, alt, &Obj::Null, prof + 1) };
                let n = if matches!(n, 1 | 3 | 4) { n } else { alt.as_ref().map(|a| a.n()).filter(|n| matches!(n, 1 | 3 | 4))? };
                let disp = Arc::new(match n {
                    1 => Cs::Gris,
                    3 => Cs::Rgb,
                    _ => Cs::Cmyk,
                });
                let perfil = Perfil::new(&doc.stream(s), n);
                let alt = match alt {
                    // sin perfil que valga, el alternativo
                    Some(a) if a.n() == n && !matches!(*a, Cs::Indexado { .. } | Cs::Patron(_)) => a,
                    _ => disp,
                };
                let rango = doc.nums(s.dict.get("Range")).unwrap_or_default().chunks_exact(2).map(|c| (c[0], c[1])).collect();
                Cs::Icc { n, perfil, alt, rango }
            }
            b"Indexed" | b"I" => {
                let base = Self::rec(doc, &g(1), res, prof + 1)?;
                if matches!(*base, Cs::Indexado { .. } | Cs::Patron(_)) {
                    return None;
                }
                let max = doc.resolve(&g(2)).int().unwrap_or(255).clamp(0, 255) as usize;
                let t = doc.resolve(&g(3));
                let b = match &t {
                    Obj::Str(s) => s.to_vec(),
                    Obj::Stream(s) => doc.stream(s),
                    _ => vec![],
                };
                let n = base.n();
                let dec = base.decode_defecto(8);
                let mut tabla = Vec::with_capacity(max + 1);
                let mut c = vec![0.0; n];
                for i in 0..=max {
                    for (j, c) in c.iter_mut().enumerate() {
                        let v = *b.get(i * n + j).unwrap_or(&0) as f64 / 255.0;
                        *c = dec[j].0 + v * (dec[j].1 - dec[j].0);
                    }
                    tabla.push(base.rgb(&c));
                }
                Cs::Indexado { max, tabla }
            }
            k @ (b"Separation" | b"DeviceN") => {
                let nom = doc.resolve(&g(1));
                let (n, nada) = if k == b"DeviceN" {
                    let v = nom.as_array()?;
                    (v.len(), !v.is_empty() && v.iter().all(|x| doc.resolve(x).is_name("None")))
                } else {
                    (1, nom.is_name("None"))
                };
                if n == 0 || n > MAX_SAL {
                    return None;
                }
                let alt = Self::rec(doc, &g(2), res, prof + 1)?;
                let f = Funcion::new(doc, &g(3))?;
                Cs::Tinta { n, alt, f, nada }
            }
            b"Pattern" => Cs::Patron(if a.len() > 1 { Self::rec(doc, &g(1), res, prof + 1) } else { None }),
            _ if a.len() == 1 => return Self::hacer(doc, &t, res, prof + 1),
            _ => return None,
        }))
    }
    pub fn inicial(&self) -> Vec<f64> {
        match self {
            Cs::Cmyk => vec![0.0, 0.0, 0.0, 1.0],
            Cs::Tinta { n, .. } => vec![1.0; *n],
            Cs::Lab { rango, .. } => vec![0.0, 0f64.clamp(rango[0], rango[1].max(rango[0])), 0f64.clamp(rango[2], rango[3].max(rango[2]))],
            Cs::Icc { n, rango, .. } => (0..*n).map(|i| rango.get(i).map_or(0.0, |r| 0f64.max(r.0).min(r.1))).collect(),
            _ => vec![0.0; self.n()],
        }
    }
    pub fn decode_defecto(&self, bpc: usize) -> Vec<(f64, f64)> {
        match self {
            Cs::Indexado { .. } => vec![(0.0, ((1u64 << bpc) - 1) as f64)],
            Cs::Lab { rango, .. } => vec![(0.0, 100.0), (rango[0], rango[1]), (rango[2], rango[3])],
            Cs::Icc { n, rango, .. } if rango.len() == *n => rango.clone(),
            _ => vec![(0.0, 1.0); self.n()],
        }
    }
    pub fn rgb(&self, c: &[f64]) -> Rgb {
        let g = |i: usize| c.get(i).copied().unwrap_or(0.0);
        match self {
            Cs::Gris => [g(0).clamp(0.0, 1.0) as f32; 3],
            Cs::Rgb => std::array::from_fn(|i| g(i).clamp(0.0, 1.0) as f32),
            Cs::Cmyk => cmyk(g(0) as f32, g(1) as f32, g(2) as f32, g(3) as f32),
            Cs::CalGris { g: gm, .. } => [a_srgb(g(0).clamp(0.0, 1.0).powf(*gm) as f32); 3],
            Cs::CalRgb { blanco, g: gm, m } => {
                let v: [f64; 3] = std::array::from_fn(|i| g(i).clamp(0.0, 1.0).powf(gm[i]));
                let xyz: [f64; 3] = std::array::from_fn(|i| m[i] * v[0] + m[3 + i] * v[1] + m[6 + i] * v[2]);
                xyz_srgb(xyz, blanco)
            }
            Cs::Lab { blanco, rango } => {
                let (a, b) = (g(1).max(rango[0]).min(rango[1]), g(2).max(rango[2]).min(rango[3]));
                let x = lab_xyz(g(0).clamp(0.0, 100.0), a, b);
                xyz_srgb([x[0] * blanco[0], x[1] * blanco[1], x[2] * blanco[2]], blanco)
            }
            Cs::Icc { n, perfil, alt, .. } => match perfil {
                Perfil::Igual => alt.rgb(c),
                p => {
                    let v: [f32; 4] = std::array::from_fn(|i| g(i).clamp(0.0, 1.0) as f32);
                    p.rgb(&v[..*n])
                }
            },
            Cs::Indexado { max, tabla } => {
                let i = g(0).max(0.0) as usize;
                tabla[i.min(*max)]
            }
            Cs::Tinta { alt, f, n, .. } => {
                let mut o = [0.0; MAX_SAL];
                let e: Vec<f64> = (0..*n).map(|i| g(i).clamp(0.0, 1.0)).collect();
                f.eval(&e, &mut o[..f.salidas.max(alt.n()).min(MAX_SAL)]);
                alt.rgb(&o[..alt.n()])
            }
            Cs::Patron(_) => [0.0; 3],
        }
    }
    /// ¿Son cuatro tintas de imprenta?
    pub fn es_cmyk(&self) -> bool {
        matches!(self, Cs::Cmyk | Cs::Icc { n: 4, .. })
    }
    /// Separation None: no pinta nada.
    pub fn invisible(&self) -> bool {
        matches!(self, Cs::Tinta { nada: true, .. })
    }
    /// ¿Es RGB (o gris) tal cual, sin conversión?
    pub fn directo(&self) -> Option<usize> {
        match self {
            Cs::Gris => Some(1),
            Cs::Rgb => Some(3),
            Cs::Icc { perfil: Perfil::Igual, alt, .. } => alt.directo(),
            _ => None,
        }
    }
}

/// Con adaptación simple al blanco de sRGB (D65).
fn xyz_srgb(x: [f64; 3], blanco: &[f64; 3]) -> Rgb {
    let w = [0.95047, 1.0, 1.08883];
    let y: [f64; 3] = std::array::from_fn(|i| x[i] / blanco[i] * w[i]);
    std::array::from_fn(|i| a_srgb((D65[i * 3] * y[0] + D65[i * 3 + 1] * y[1] + D65[i * 3 + 2] * y[2]) as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// De tinta a luz, a tinta y otra vez a luz, todo se queda casi igual.
    #[test]
    fn tintas_de_ida_y_vuelta() {
        let (mut peor, mut suma) = (0.0f32, 0.0);
        for i in 0..11 * 11 * 11 * 11 {
            let v = [i % 11, i / 11 % 11, i / 121 % 11, i / 1331].map(|x| x as f32 / 10.0);
            let c = cmyk(v[0], v[1], v[2], v[3]);
            let t = a_cmyk(c);
            let d = cmyk(t[0], t[1], t[2], t[3]);
            let e = (0..3).map(|i| (c[i] - d[i]).abs()).fold(0.0, f32::max);
            peor = peor.max(e);
            suma += e;
        }
        assert!(peor < 0.06 && suma / 14641.0 < 0.005, "{peor} {}", suma / 14641.0);
    }
}
