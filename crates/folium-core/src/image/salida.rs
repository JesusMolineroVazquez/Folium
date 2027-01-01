//! De las muestras descomprimidas a píxeles, fila a fila y reduciendo por el camino si hace falta.
use super::*;
use crate::color::Bytes;
use std::borrow::Cow;

/// Cómo se pasa de muestras a color.
enum Conv<'a> {
    /// Ya están en gris o RGB de 8 bits.
    Igual,
    /// Un componente: tabla.
    Tabla(Box<[[u8; 3]; 256]>),
    /// Cada componente por su tabla (RGB con `Decode`).
    PorCanal(Vec<[u8; 256]>),
    /// Lo que se sabe hacer por filas.
    Filas(Bytes<'a>),
    General(Vec<[f32; 256]>),
}

pub(super) struct Salida<'a> {
    w: usize,
    h: usize,
    red: (usize, usize),
    pub(super) r: &'a Ref,
    pub(super) cs: &'a Cs,
    nc: usize,
    bpc: usize,
    conv: Conv<'a>,
    /// Componentes que salen.
    n: usize,
    sw: usize,
    sh: usize,
    y: usize,
    suma: Vec<u32>,
    suma_a: Vec<u32>,
    pub(super) px: Vec<u8>,
    alfa: Vec<u8>,
    tmp: Vec<u8>,
    tmp_a: Vec<u8>,
    muestras: Vec<u8>,
    memo: Memo,
}

impl<'a> Salida<'a> {
    pub(super) fn new(w: usize, h: usize, red: (usize, usize), r: &'a Ref, cs: &'a Cs, nc: usize, bpc: usize) -> Self {
        let maxv = if bpc >= 8 { 255.0 } else { ((1usize << bpc) - 1) as f64 };
        let def = cs.decode_defecto(bpc.min(8));
        let dec: Vec<(f64, f64)> = match &r.decode {
            // en JPEG 2000 no cuenta, salvo que sea una máscara (7.4.9)
            Some(d) if d.len() >= 2 * nc && (r.plantilla || !r.es_jpx()) => (0..nc).map(|i| (d[2 * i], d[2 * i + 1])).collect(),
            _ => (0..nc).map(|i| def.get(i).copied().unwrap_or((0.0, 1.0))).collect(),
        };
        let val = |i: usize, v: usize| dec[i].0 + (v as f64).min(maxv) * (dec[i].1 - dec[i].0) / maxv;
        let b8 = |x: f32| (x * 255.0).round().clamp(0.0, 255.0) as u8;
        let (conv, n);
        if r.plantilla {
            let inv = dec[0].0 > dec[0].1;
            conv = Conv::Tabla(Box::new(std::array::from_fn(|v| if (v & 1 == 0) != inv { [255; 3] } else { [0; 3] })));
            n = 1;
        } else if nc == 1 {
            let t: Box<[[u8; 3]; 256]> = Box::new(std::array::from_fn(|v| cs.rgb(&[val(0, v)]).map(b8)));
            n = if t.iter().all(|c| c[0] == c[1] && c[1] == c[2]) { 1 } else { 3 };
            conv = if n == 1 && bpc >= 8 && t.iter().enumerate().all(|(i, c)| c[0] as usize == i) { Conv::Igual } else { Conv::Tabla(t) };
        } else {
            n = 3;
            let normal = bpc >= 8 && dec.iter().all(|d| *d == (0.0, 1.0));
            conv = if cs.directo() == Some(3) {
                if normal {
                    Conv::Igual
                } else {
                    Conv::PorCanal((0..3).map(|i| std::array::from_fn(|v| b8(val(i, v) as f32))).collect())
                }
            } else {
                let t: Vec<[f32; 256]> = (0..nc).map(|i| std::array::from_fn(|v| val(i, v) as f32)).collect();
                match cs.por_bytes(&t) {
                    Some(b) => Conv::Filas(b),
                    None => Conv::General(t),
                }
            };
        }
        let (sw, sh) = (w.div_ceil(red.0), h.div_ceil(red.1));
        let hay_a = r.clave.is_some();
        Salida {
            w,
            h,
            red,
            r,
            cs,
            nc,
            bpc,
            conv,
            n,
            sw,
            sh,
            y: 0,
            suma: vec![0; if red == (1, 1) { 0 } else { sw * n }],
            suma_a: vec![0; if red == (1, 1) || !hay_a { 0 } else { sw }],
            px: vec![],
            alfa: vec![],
            tmp: vec![],
            tmp_a: vec![],
            muestras: vec![],
            memo: Memo::default(),
        }
    }
    /// Una fila, de bytes a color.
    fn convierte(&self, f: &[u8], muestras: &mut Vec<u8>, o: &mut [u8], a: Option<&mut [u8]>, memo: &mut Memo) {
        let (w, nc) = (self.w, self.nc);
        let falta = if self.r.plantilla { 0xFF } else { 0 };
        let total = w * nc;
        // muestras de un byte
        let m: &[u8] = if self.bpc == 8 && f.len() >= total {
            &f[..total]
        } else {
            muestras.clear();
            muestras.resize(total, if self.bpc < 8 { falta & ((1 << self.bpc) - 1) } else { falta });
            match self.bpc {
                8 => muestras[..f.len().min(total)].copy_from_slice(&f[..f.len().min(total)]),
                16 => {
                    for (d, s) in muestras.iter_mut().zip(f.chunks_exact(2)) {
                        *d = s[0];
                    }
                }
                1 => {
                    for (d, s) in muestras.chunks_mut(8).zip(f) {
                        for (i, d) in d.iter_mut().enumerate() {
                            *d = s >> (7 - i) & 1;
                        }
                    }
                }
                b => {
                    let k = 8 / b;
                    for (d, s) in muestras.chunks_mut(k).zip(f) {
                        for (i, d) in d.iter_mut().enumerate() {
                            *d = s >> (8 - b * (i + 1)) & ((1 << b) - 1) as u8;
                        }
                    }
                }
            }
            muestras
        };
        match &self.conv {
            Conv::Igual => o.copy_from_slice(m),
            Conv::Tabla(t) => {
                if self.n == 1 {
                    for (d, s) in o.iter_mut().zip(m) {
                        *d = t[*s as usize][0];
                    }
                } else {
                    for (d, s) in o.chunks_exact_mut(3).zip(m) {
                        d.copy_from_slice(&t[*s as usize]);
                    }
                }
            }
            Conv::PorCanal(t) => {
                for (d, s) in o.chunks_exact_mut(3).zip(m.chunks_exact(3)) {
                    for i in 0..3 {
                        d[i] = t[i][s[i] as usize];
                    }
                }
            }
            Conv::Filas(b) => b.fila(m, o),
            Conv::General(t) => {
                let mut v = vec![0f64; nc];
                memo.0.resize(4096, (0, [0; 3]));
                for (d, s) in o.chunks_exact_mut(3).zip(m.chunks_exact(nc)) {
                    let mut calc = || {
                        for i in 0..nc {
                            v[i] = t[i][s[i] as usize] as f64;
                        }
                        self.cs.rgb(&v).map(|x| (x * 255.0).round().clamp(0.0, 255.0) as u8)
                    };
                    let c = if nc <= 4 {
                        let k = s.iter().fold(0u32, |a, b| a << 8 | *b as u32);
                        let i = (k.wrapping_mul(0x9E37_79B1) >> 20) as usize;
                        let e = &mut memo.0[i];
                        if e.0 != k as u64 + 1 {
                            *e = (k as u64 + 1, calc());
                        }
                        e.1
                    } else {
                        calc()
                    };
                    d.copy_from_slice(&c);
                }
            }
        }
        if let (Some(a), Some(k)) = (a, &self.r.clave) {
            let dentro = |i: usize, v: i64| v >= k[2 * i] && v <= k[2 * i + 1];
            if k.len() < 2 * nc {
                a.fill(255);
            } else if self.bpc == 16 {
                // con los dos bytes: el color se queda con el alto, pero la clave los mira enteros
                let v = |j: usize| (f.get(2 * j).copied().unwrap_or(0) as i64) << 8 | f.get(2 * j + 1).copied().unwrap_or(0) as i64;
                for (x, a) in a.iter_mut().enumerate() {
                    *a = if (0..nc).all(|i| dentro(i, v(x * nc + i))) { 0 } else { 255 };
                }
            } else {
                for (a, s) in a.iter_mut().zip(m.chunks_exact(nc)) {
                    *a = if (0..nc).all(|i| dentro(i, s[i] as i64)) { 0 } else { 255 };
                }
            }
        }
    }
    /// Todas las filas a la vez, sin reducir.
    pub(super) fn todo(self, d: Cow<[u8]>, paso: usize) -> (Imagen, Option<Plano>) {
        let (w, h, n) = (self.w, self.h, self.n);
        let con_a = self.r.clave.is_some();
        if matches!(self.conv, Conv::Igual) && self.bpc == 8 && !con_a && d.len() >= w * h * n {
            // ya están como se quieren
            let mut px = d.into_owned();
            px.truncate(w * h * n);
            return (Imagen { w, h, n, px, alfa: None, red: (1, 1), ..Default::default() }, None);
        }
        let mut px = vec![0u8; w * h * n];
        let mut al = vec![0u8; if con_a { w * h } else { 0 }];
        if w * h > 0 {
            let hilos = if w * h > 100_000 { crate::freno::hilos() } else { 1 };
            let bloque = h.div_ceil(hilos).max(1);
            let mut al = &mut al[..];
            let mut partes = vec![];
            for (i, o) in px.chunks_mut(bloque * w * n).enumerate() {
                let (a, r) = std::mem::take(&mut al).split_at_mut(if con_a { o.len() / n } else { 0 });
                al = r;
                partes.push((i * bloque, o, a));
            }
            crate::pool::reparte(hilos, partes, |(y, o, a)| {
                let mut memo = Memo::default();
                let mut ms = vec![];
                for (j, o) in o.chunks_mut(w * n).enumerate() {
                    let f = d.get((y + j) * paso..).unwrap_or(&[]);
                    let a = if con_a { Some(&mut a[j * w..(j + 1) * w]) } else { None };
                    self.convierte(&f[..f.len().min(paso)], &mut ms, o, a, &mut memo);
                }
            });
        }
        (Imagen { w, h, n, px, alfa: None, red: (1, 1), ..Default::default() }, con_a.then_some(Plano::new(w, h, al)))
    }
    /// Añade una fila, promediando con sus vecinas.
    pub(super) fn fila(&mut self, f: &[u8]) {
        self.filas(f, 1);
    }
    /// La misma fila `veces` veces, sin pasar de las que hacen falta para la siguiente que sale.
    fn filas(&mut self, f: &[u8], veces: usize) {
        if self.y >= self.h {
            return;
        }
        let (w, n) = (self.w, self.n);
        let mut o = std::mem::take(&mut self.tmp);
        let mut a = std::mem::take(&mut self.tmp_a);
        let mut ms = std::mem::take(&mut self.muestras);
        o.resize(w * n, 0);
        let con_a = self.r.clave.is_some();
        a.resize(if con_a { w } else { 0 }, 0);
        let mut memo = std::mem::take(&mut self.memo);
        self.convierte(f, &mut ms, &mut o, if con_a { Some(&mut a) } else { None }, &mut memo);
        self.memo = memo;
        let kx = self.red.0;
        if n == 1 {
            for (s, p) in self.suma.iter_mut().zip(o.chunks(kx)) {
                *s += p.iter().map(|x| *x as u32).sum::<u32>() * veces as u32;
            }
        } else {
            for (s, p) in self.suma.chunks_exact_mut(3).zip(o.chunks(3 * kx)) {
                let mut t = [0u32; 3];
                for q in p.chunks_exact(3) {
                    for i in 0..3 {
                        t[i] += q[i] as u32;
                    }
                }
                for i in 0..3 {
                    s[i] += t[i] * veces as u32;
                }
            }
        }
        for (s, p) in self.suma_a.iter_mut().zip(a.chunks(kx)) {
            *s += p.iter().map(|x| *x as u32).sum::<u32>() * veces as u32;
        }
        (self.tmp, self.tmp_a, self.muestras) = (o, a, ms);
        self.y += veces;
        if self.y % self.red.1 == 0 || self.y == self.h {
            let filas = if self.y % self.red.1 == 0 { self.red.1 } else { self.y % self.red.1 };
            let cols = |x: usize| kx.min(w - x * kx);
            for x in 0..self.sw {
                let k = (cols(x) * filas) as u32;
                for i in 0..n {
                    self.px.push(((self.suma[x * n + i] + k / 2) / k) as u8);
                }
                if con_a {
                    self.alfa.push(((self.suma_a[x] + k / 2) / k) as u8);
                }
            }
            self.suma.fill(0);
            self.suma_a.fill(0);
        }
    }
    /// Las filas que faltan, sin datos, son todas iguales.
    pub(super) fn fin(mut self) -> (Imagen, Option<Plano>) {
        if self.y == 0 {
            // no había nada
            return (Imagen { red: (1, 1), n: 1, ..Default::default() }, None);
        }
        if self.y < self.h && self.y % self.red.1 > 0 {
            self.filas(&[], (self.red.1 - self.y % self.red.1).min(self.h - self.y));
        }
        if self.y < self.h {
            let (de, de_a) = (self.px.len(), self.alfa.len());
            self.filas(&[], self.red.1.min(self.h - self.y));
            let mas = self.h.div_ceil(self.red.1) - self.y.div_ceil(self.red.1);
            let (f, a) = (self.px[de..].to_vec(), self.alfa[de_a..].to_vec());
            for _ in 0..mas {
                self.px.extend_from_slice(&f);
                self.alfa.extend_from_slice(&a);
            }
        }
        let a = self.r.clave.is_some().then(|| Plano::new(self.sw, self.sh, self.alfa));
        (Imagen { w: self.sw, h: self.sh, n: self.n, px: self.px, alfa: None, red: self.red, ..Default::default() }, a)
    }
}

/// Los últimos colores convertidos.
#[derive(Default)]
struct Memo(Vec<(u64, [u8; 3])>);
