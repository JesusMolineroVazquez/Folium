//! Funciones PDF: muestreadas, exponenciales, cosidas y PostScript.
use crate::doc::Doc;
use crate::obj::*;
use crate::ps::Prog;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Debug)]
pub struct Funcion {
    dominio: Vec<(f64, f64)>,
    rango: Vec<(f64, f64)>,
    tipo: Tipo,
    pub salidas: usize,
}
#[derive(Debug)]
enum Tipo {
    Muestras { tam: Vec<usize>, enc: Vec<(f64, f64)>, dec: Vec<(f64, f64)>, v: Vec<f32> },
    Exp { c0: Vec<f64>, c1: Vec<f64>, n: f64 },
    Cosida { f: Vec<Arc<Funcion>>, lim: Vec<f64>, enc: Vec<(f64, f64)> },
    Ps(Arc<Prog>),
    /// Varias funciones de una salida.
    Lista(Vec<Arc<Funcion>>),
    Identidad,
    /// Otra, que también usan más.
    Misma(Arc<Funcion>),
}

fn pares(v: Option<Vec<f64>>) -> Vec<(f64, f64)> {
    v.unwrap_or_default().chunks_exact(2).map(|c| (c[0], c[1])).collect()
}
#[inline]
fn acota(x: f64, r: (f64, f64)) -> f64 {
    if x.is_nan() {
        return r.0;
    }
    x.max(r.0).min(r.1)
}
fn interp(x: f64, a: (f64, f64), b: (f64, f64)) -> f64 {
    if a.1 == a.0 {
        b.0
    } else {
        b.0 + (x - a.0) * (b.1 - b.0) / (a.1 - a.0)
    }
}

pub const MAX_SAL: usize = 32;

impl Funcion {
    pub fn new(doc: &Doc, o: &Obj) -> Option<Funcion> {
        let f = Self::rec(doc, o, 0, &mut HashMap::new())?;
        Some(Arc::try_unwrap(f).unwrap_or_else(|f| Funcion { dominio: vec![], rango: vec![], salidas: f.salidas, tipo: Tipo::Misma(f) }))
    }
    /// Cada función se carga una vez, aunque la citen muchas.
    fn rec(doc: &Doc, o: &Obj, prof: usize, ya: &mut HashMap<u32, Option<Arc<Funcion>>>) -> Option<Arc<Funcion>> {
        let Obj::Ref(n, _) = o else { return Self::carga(doc, o, prof, ya).map(Arc::new) };
        if let Some(f) = ya.get(n) {
            return f.clone();
        }
        // la que se cite a sí misma no vale
        ya.insert(*n, None);
        let f = Self::carga(doc, o, prof, ya).map(Arc::new);
        ya.insert(*n, f.clone());
        f
    }
    fn carga(doc: &Doc, o: &Obj, prof: usize, ya: &mut HashMap<u32, Option<Arc<Funcion>>>) -> Option<Funcion> {
        if prof > 32 {
            return None;
        }
        let o = doc.resolve(o);
        if let Some(a) = o.as_array() {
            if a.len() > MAX_SAL {
                return None;
            }
            let f: Option<Vec<Arc<Funcion>>> = a.iter().map(|x| Self::rec(doc, x, prof + 1, ya)).collect();
            let f = f?;
            let salidas = f.len();
            return Some(Funcion { dominio: vec![], rango: vec![], tipo: Tipo::Lista(f), salidas });
        }
        if o.is_name("Identity") {
            return Some(Funcion { dominio: vec![], rango: vec![], tipo: Tipo::Identidad, salidas: 1 });
        }
        let d = o.as_dict()?;
        let dominio = pares(doc.nums(d.get("Domain")));
        let rango = pares(doc.nums(d.get("Range")));
        if dominio.is_empty() || dominio.len() > 32 || rango.len() > MAX_SAL {
            return None;
        }
        let tipo = match doc.at(d, "FunctionType").int()? {
            0 => {
                let tam: Vec<usize> = doc.nums(d.get("Size"))?.iter().map(|x| x.max(1.0).min(1e7) as usize).collect();
                if tam.len() != dominio.len() || rango.is_empty() || tam.len() > 16 {
                    return None;
                }
                let bps = doc.at(d, "BitsPerSample").int()? as usize;
                if !matches!(bps, 1 | 2 | 4 | 8 | 12 | 16 | 24 | 32) {
                    return None;
                }
                let n = tam.iter().try_fold(rango.len(), |a, b| a.checked_mul(*b)).filter(|n| *n <= 1 << 26)?;
                let b = doc.stream(o.as_stream()?);
                let mx = ((1u64 << bps) - 1) as f64;
                let mut v = Vec::with_capacity(n);
                for i in 0..n {
                    let mut x = 0u64;
                    match bps {
                        8 => x = *b.get(i).unwrap_or(&0) as u64,
                        16 | 24 | 32 => {
                            let k = bps / 8;
                            for j in 0..k {
                                x = x << 8 | *b.get(i * k + j).unwrap_or(&0) as u64;
                            }
                        }
                        _ => {
                            for j in 0..bps {
                                let p = i * bps + j;
                                x = x << 1 | (*b.get(p / 8).unwrap_or(&0) >> (7 - p % 8) & 1) as u64;
                            }
                        }
                    }
                    v.push((x as f64 / mx) as f32);
                }
                let mut enc = pares(doc.nums(d.get("Encode")));
                if enc.len() != tam.len() {
                    enc = tam.iter().map(|t| (0.0, (*t - 1) as f64)).collect();
                }
                let mut dec = pares(doc.nums(d.get("Decode")));
                if dec.len() != rango.len() {
                    dec = rango.clone();
                }
                Tipo::Muestras { tam, enc, dec, v }
            }
            2 => {
                let c0 = doc.nums(d.get("C0")).unwrap_or(vec![0.0]);
                let mut c1 = doc.nums(d.get("C1")).unwrap_or(vec![1.0]);
                if c0.is_empty() || c0.len() > MAX_SAL {
                    return None;
                }
                c1.resize(c0.len(), 0.0);
                Tipo::Exp { c0, c1, n: doc.at(d, "N").num().unwrap_or(1.0) }
            }
            3 => {
                let a = doc.at(d, "Functions");
                let f: Option<Vec<Arc<Funcion>>> = a.as_array()?.iter().map(|x| Self::rec(doc, x, prof + 1, ya)).collect();
                let f = f?;
                if f.is_empty() {
                    return None;
                }
                let mut lim = doc.nums(d.get("Bounds")).unwrap_or_default();
                lim.resize(f.len() - 1, dominio[0].1);
                let mut enc = pares(doc.nums(d.get("Encode")));
                enc.resize(f.len(), (0.0, 1.0));
                Tipo::Cosida { f, lim, enc }
            }
            4 => {
                let s = o.as_stream()?;
                let b = doc.stream(s);
                Tipo::Ps(Arc::new(Prog::new(&b, &dominio, rango.len())?))
            }
            _ => return None,
        };
        let salidas = match &tipo {
            Tipo::Exp { c0, .. } => c0.len(),
            Tipo::Cosida { f, .. } => f[0].salidas,
            _ => rango.len(),
        };
        if salidas == 0 {
            return None;
        }
        Some(Funcion { dominio, rango, tipo, salidas })
    }
    pub fn entradas(&self) -> usize {
        match &self.tipo {
            Tipo::Lista(f) => f.first().map_or(1, |f| f.entradas()),
            Tipo::Identidad => 1,
            Tipo::Misma(f) => f.entradas(),
            _ => self.dominio.len(),
        }
    }
    /// El programa PostScript, si es lo único que hay.
    pub fn ps(&self) -> Option<(&Arc<Prog>, &[(f64, f64)], &[(f64, f64)])> {
        match &self.tipo {
            Tipo::Ps(p) => Some((p, &self.dominio, &self.rango)),
            Tipo::Misma(f) => f.ps(),
            _ => None,
        }
    }
    /// Muchos puntos a la vez, si se puede: `x`, los de cada entrada; `o`, `n` seguidos de cada salida.
    pub fn eval_lote(&self, x: &mut [Vec<f64>], n: usize, o: &mut [f64], mem: &mut crate::vm::Memoria) {
        match &self.tipo {
            Tipo::Misma(f) => f.eval_lote(x, n, o, mem),
            Tipo::Lista(f) if f.iter().all(|f| f.salidas == 1) => {
                for (f, o) in f.iter().zip(o.chunks_mut(n)) {
                    f.eval_lote(&mut x.to_vec(), n, o, mem);
                }
            }
            Tipo::Ps(p) if p.plano.is_some() && x.len() <= 32 => {
                for (x, d) in x.iter_mut().zip(&self.dominio) {
                    for v in &mut x[..n] {
                        *v = acota(*v, *d);
                    }
                }
                let c = p.plano.as_ref().unwrap();
                let ns = self.rango.len();
                let mut t = vec![];
                let mut de = 0;
                while de < n {
                    let k = c.lote.min(n - de);
                    let v: [&[f64]; 32] = std::array::from_fn(|i| x.get(i).map_or(&[][..], |x| &x[de..de + k]));
                    t.resize(ns * k, 0.0);
                    c.eval(&v[..x.len()], k, &mut t, mem);
                    for (j, r) in self.rango.iter().enumerate() {
                        for (a, b) in o[j * n + de..j * n + de + k].iter_mut().zip(&t[j * k..]) {
                            *a = acota(*b, *r);
                        }
                    }
                    de += k;
                }
            }
            _ => {
                let mut e = [0.0; 32];
                let mut s = [0.0; MAX_SAL];
                for i in 0..n {
                    for (e, x) in e.iter_mut().zip(x.iter()) {
                        *e = x[i];
                    }
                    self.eval(&e[..x.len().min(32)], &mut s[..self.salidas.clamp(1, MAX_SAL)]);
                    for j in 0..self.salidas {
                        o[j * n + i] = s[j];
                    }
                }
            }
        }
    }
    pub fn partes(&self) -> Option<&[Arc<Funcion>]> {
        match &self.tipo {
            Tipo::Lista(f) => Some(f),
            Tipo::Misma(f) => f.partes(),
            _ => None,
        }
    }
    /// Si cada función solo da un valor, cuántas hay.
    pub fn eval(&self, x: &[f64], o: &mut [f64]) {
        match &self.tipo {
            Tipo::Misma(f) => return f.eval(x, o),
            Tipo::Lista(f) => {
                let mut t = [0.0; MAX_SAL];
                for (f, o) in f.iter().zip(o.iter_mut()) {
                    f.eval(x, &mut t[..f.salidas.clamp(1, MAX_SAL)]);
                    *o = t[0];
                }
                return;
            }
            Tipo::Identidad => {
                for (a, b) in o.iter_mut().zip(x) {
                    *a = *b;
                }
                return;
            }
            _ => {}
        }
        let mut e = [0.0; 32];
        let n = self.dominio.len();
        for i in 0..n {
            e[i] = acota(x.get(i).copied().unwrap_or(0.0), self.dominio[i]);
        }
        let e = &e[..n];
        match &self.tipo {
            Tipo::Muestras { tam, enc, dec, v } => {
                let ns = self.rango.len();
                let mut i0 = [0usize; 16];
                let mut fr = [0.0f64; 16];
                for i in 0..n {
                    let y = acota(interp(e[i], self.dominio[i], enc[i]), (0.0, (tam[i] - 1) as f64));
                    let k = (y.floor() as usize).min(tam[i].saturating_sub(2));
                    i0[i] = k;
                    fr[i] = y - k as f64;
                }
                // las entradas que caen justo en una muestra no hacen falta mezclarlas
                let mut base = 0;
                let mut paso = 1;
                let mut ejes = [(0.0f64, 0usize); 16];
                let mut ne = 0;
                for i in 0..n {
                    base += i0[i] * paso;
                    if fr[i] > 0.0 && tam[i] > 1 {
                        ejes[ne] = (fr[i], paso);
                        ne += 1;
                    }
                    paso *= tam[i];
                }
                let ejes = &mut ejes[..ne];
                let mut s = [0.0f64; MAX_SAL];
                let mut suma = |k: usize, p: f64| {
                    for (s, v) in s.iter_mut().zip(&v[k * ns..(k + 1) * ns]) {
                        *s += p * *v as f64;
                    }
                };
                if ne <= 8 {
                    for m in 0..1usize << ne {
                        let (mut p, mut k) = (1.0, base);
                        for (i, (f, paso)) in ejes.iter().enumerate() {
                            if m >> i & 1 == 1 {
                                p *= f;
                                k += paso;
                            } else {
                                p *= 1.0 - f;
                            }
                        }
                        suma(k, p);
                    }
                } else {
                    // con tantas tintas hay demasiadas esquinas: se va de una a la opuesta por los ejes, del que más pesa al que menos
                    ejes.sort_by(|a, b| b.0.total_cmp(&a.0));
                    let (mut k, mut ant) = (base, 1.0);
                    for (f, paso) in ejes.iter() {
                        suma(k, ant - f);
                        ant = *f;
                        k += paso;
                    }
                    suma(k, ant);
                }
                for (j, o) in o.iter_mut().enumerate().take(ns) {
                    *o = dec[j].0 + s[j] * (dec[j].1 - dec[j].0);
                }
            }
            Tipo::Exp { c0, c1, n } => {
                let p = if *n == 1.0 { e[0] } else { e[0].powf(*n) };
                for (i, o) in o.iter_mut().enumerate().take(c0.len()) {
                    *o = c0[i] + p * (c1[i] - c0[i]);
                }
            }
            Tipo::Cosida { f, lim, enc } => {
                let x = e[0];
                let k = lim.iter().take_while(|l| x >= **l).count().min(f.len() - 1);
                // el último trozo incluye su extremo; si los trozos del final están vacíos, vale el último que no lo esté
                let a = if k == 0 { self.dominio[0].0 } else { lim[k - 1] };
                let b = if k == f.len() - 1 { self.dominio[0].1 } else { lim[k] };
                let y = interp(x, (a, b), enc[k]);
                f[k].eval(&[y], o);
            }
            Tipo::Ps(p) => {
                p.eval(e, o);
            }
            _ => {}
        }
        for (o, r) in o.iter_mut().zip(&self.rango) {
            *o = acota(*o, *r);
        }
    }
}
