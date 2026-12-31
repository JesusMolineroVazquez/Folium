//! Fuentes Type 1: descifrado de `eexec`, subrutinas y contornos.
use crate::obj::{find, hexval, is_space};
use crate::path::Path;
use std::collections::HashMap;

pub struct Type1 {
    /// Nombres en orden de aparición; el glifo es la posición.
    pub nombres: Vec<Vec<u8>>,
    por_nombre: HashMap<Vec<u8>, u32>,
    formas: Vec<Vec<u8>>,
    subrs: Vec<Vec<u8>>,
    /// Codificación propia; `None` si usa la estándar.
    pub codif: Option<Box<[Vec<u8>; 256]>>,
    pub matriz: [f64; 6],
}

fn descifra(d: &[u8], mut r: u16, salta: usize) -> Vec<u8> {
    let mut o = Vec::with_capacity(d.len());
    for &c in d {
        o.push(c ^ (r >> 8) as u8);
        r = (c as u16).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719);
    }
    o.drain(..salta.min(o.len()));
    o
}
/// Quita las cabeceras de los tramos de un PFB.
fn sin_pfb(d: &[u8]) -> Vec<u8> {
    if d.first() != Some(&0x80) {
        return d.to_vec();
    }
    let mut o = vec![];
    let mut p = 0;
    while p + 6 <= d.len() && d[p] == 0x80 && matches!(d[p + 1], 1 | 2) {
        let n = u32::from_le_bytes([d[p + 2], d[p + 3], d[p + 4], d[p + 5]]) as usize;
        o.extend_from_slice(&d[p + 6..(p + 6 + n).min(d.len())]);
        p += 6 + n;
    }
    o
}

struct Lec<'a> {
    d: &'a [u8],
    p: usize,
}
impl<'a> Lec<'a> {
    fn pal(&mut self) -> Option<&'a [u8]> {
        let d = self.d;
        loop {
            while self.p < d.len() && is_space(d[self.p]) {
                self.p += 1;
            }
            if d.get(self.p) == Some(&b'%') {
                while self.p < d.len() && d[self.p] != b'\n' && d[self.p] != b'\r' {
                    self.p += 1;
                }
                continue;
            }
            break;
        }
        let i = self.p;
        let c = *d.get(i)?;
        self.p += 1;
        if matches!(c, b'[' | b']' | b'{' | b'}' | b'(' | b')') {
            return Some(&d[i..i + 1]);
        }
        while self.p < d.len() && !is_space(d[self.p]) && !matches!(d[self.p], b'[' | b']' | b'{' | b'}' | b'(' | b')' | b'/' | b'%') {
            self.p += 1;
        }
        Some(&d[i..self.p])
    }
    fn num(&mut self) -> Option<i64> {
        std::str::from_utf8(self.pal()?).ok()?.parse().ok()
    }
}

impl Type1 {
    pub fn new(d: &[u8]) -> Option<Type1> {
        let d = sin_pfb(d);
        let ee = find(&d, b"eexec", 0);
        let (claro, cifrado) = match ee {
            Some(e) => {
                let mut p = e + 5;
                while p < d.len() && is_space(d[p]) && p < e + 9 {
                    p += 1;
                }
                (&d[..e], &d[p..])
            }
            None => (&d[..], &d[..0]),
        };
        let hex = cifrado.len() >= 4 && cifrado[..4].iter().all(|c| hexval(*c).is_some() || is_space(*c));
        let priv_ = if ee.is_none() {
            claro.to_vec()
        } else if hex {
            let mut b = Vec::with_capacity(cifrado.len() / 2);
            let mut alto = None;
            for c in cifrado {
                match (hexval(*c), alto) {
                    (Some(v), None) => alto = Some(v),
                    (Some(v), Some(a)) => {
                        b.push(a << 4 | v);
                        alto = None;
                    }
                    _ => {}
                }
            }
            descifra(&b, 55665, 4)
        } else {
            descifra(cifrado, 55665, 4)
        };
        // algunas vienen sin cifrar aunque pongan eexec
        let priv_ = if find(&priv_, b"/CharStrings", 0).is_none() && find(cifrado, b"/CharStrings", 0).is_some() { cifrado.to_vec() } else { priv_ };
        let mut f = Type1 { nombres: vec![], por_nombre: HashMap::new(), formas: vec![], subrs: vec![], codif: None, matriz: [0.001, 0.0, 0.0, 0.001, 0.0, 0.0] };
        if let Some(p) = find(claro, b"/FontMatrix", 0) {
            let mut l = Lec { d: claro, p: p + 11 };
            let mut v = vec![];
            while let Some(t) = l.pal() {
                match t {
                    b"[" | b"{" => {}
                    b"]" | b"}" => break,
                    _ => match std::str::from_utf8(t).ok().and_then(|s| s.parse::<f64>().ok()) {
                        Some(x) => v.push(x),
                        None => break,
                    },
                }
            }
            if v.len() == 6 && v[0] * v[3] - v[1] * v[2] != 0.0 {
                f.matriz = [v[0], v[1], v[2], v[3], v[4], v[5]];
            }
        }
        if let Some(p) = find(claro, b"/Encoding", 0) {
            let mut l = Lec { d: claro, p: p + 9 };
            let t = l.pal().unwrap_or(b"");
            if t != b"StandardEncoding" {
                let mut e: Box<[Vec<u8>; 256]> = Box::new(std::array::from_fn(|_| vec![]));
                if t == b"[" {
                    let mut i = 0;
                    while let Some(t) = l.pal() {
                        if t == b"]" || i > 255 {
                            break;
                        }
                        e[i] = t.strip_prefix(b"/").unwrap_or(t).to_vec();
                        i += 1;
                    }
                } else {
                    while let Some(t) = l.pal() {
                        match t {
                            b"def" | b"readonly" => break,
                            b"dup" => {
                                let c = l.pal().and_then(|s| std::str::from_utf8(s).ok()).and_then(|s| match s.split_once('#') {
                                    Some((b, n)) => i64::from_str_radix(n, b.parse().ok().filter(|b| (2..=36).contains(b))?).ok(),
                                    None => s.parse().ok(),
                                });
                                if let (Some(c), Some(n)) = (c, l.pal()) {
                                    if (0..256).contains(&c) && n.first() == Some(&b'/') {
                                        e[c as usize] = n[1..].to_vec();
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
                f.codif = Some(e);
            }
        }
        let mut leniv = 4usize;
        if let Some(p) = find(&priv_, b"/lenIV", 0) {
            if let Some(n) = (Lec { d: &priv_, p: p + 6 }).num() {
                leniv = if n < 0 { usize::MAX } else { n as usize };
            }
        }
        let saca = |s: &[u8]| if leniv == usize::MAX { s.to_vec() } else { descifra(s, 4330, leniv) };
        let cs = find(&priv_, b"/CharStrings", 0);
        if let Some(p) = find(&priv_, b"/Subrs", 0) {
            let mut l = Lec { d: &priv_, p: p + 6 };
            let n = l.num().unwrap_or(0).clamp(0, 65536) as usize;
            f.subrs = vec![vec![]; n];
            while let Some(t) = l.pal() {
                if t == b"dup" {
                    let (Some(i), Some(n)) = (l.num(), l.num()) else { continue };
                    l.pal(); // RD o -|
                    let a = l.p + 1;
                    let b = a.saturating_add(n.max(0) as usize);
                    if b > priv_.len() {
                        break;
                    }
                    if let Some(s) = f.subrs.get_mut(i.max(0) as usize) {
                        *s = saca(&priv_[a..b]);
                    }
                    l.p = b;
                } else if t == b"/CharStrings" || t == b"/Subrs" || t == b"ND" || t == b"|-" || t == b"def" {
                    break;
                }
            }
        }
        if let Some(p) = cs {
            let mut l = Lec { d: &priv_, p: p + 12 };
            while let Some(t) = l.pal() {
                if t == b"end" && !f.nombres.is_empty() {
                    break;
                }
                if t.first() != Some(&b'/') {
                    continue;
                }
                let i = l.p;
                let Some(n) = l.num() else {
                    l.p = i;
                    continue;
                };
                l.pal();
                let a = l.p + 1;
                let b = a.saturating_add(n.max(0) as usize);
                if b > priv_.len() {
                    break;
                }
                let nom = t[1..].to_vec();
                f.por_nombre.insert(nom.clone(), f.nombres.len() as u32);
                f.nombres.push(nom);
                f.formas.push(saca(&priv_[a..b]));
                l.p = b;
            }
        }
        (!f.nombres.is_empty()).then_some(f)
    }
    pub fn nombre(&self, n: &[u8]) -> Option<u32> {
        self.por_nombre.get(n).copied()
    }
    pub fn nombres(&self) -> &HashMap<Vec<u8>, u32> {
        &self.por_nombre
    }
    pub fn codigo(&self, c: u8) -> Option<u32> {
        match &self.codif {
            Some(e) => self.nombre(&e[c as usize]),
            None => self.nombre(super::encoding::tabla(super::encoding::STD)[c as usize].as_bytes()),
        }
    }
    pub fn contorno(&self, g: u32) -> (Path, f64) {
        let mut v = Maq::default();
        if let Some(c) = self.formas.get(g as usize) {
            self.corre(c, &mut v, 0);
        }
        v.cierra();
        let m = self.matriz;
        for q in &mut v.out.p {
            *q = (q.0 * m[0] + q.1 * m[2] + m[4], q.0 * m[1] + q.1 * m[3] + m[5]);
        }
        (v.out, v.ancho * m[0])
    }
    fn corre(&self, d: &[u8], v: &mut Maq, prof: usize) {
        if prof > 12 {
            return;
        }
        let mut p = 0;
        while p < d.len() && !v.fin {
            v.pasos += 1;
            if v.pasos > 1_000_000 {
                v.fin = true;
            }
            let b = d[p] as i32;
            p += 1;
            let k = |i: usize| d.get(p + i).copied().unwrap_or(0) as i32;
            match b {
                32..=246 => v.s.push((b - 139) as f64),
                247..=250 => {
                    v.s.push(((b - 247) * 256 + k(0) + 108) as f64);
                    p += 1;
                }
                251..=254 => {
                    v.s.push((-(b - 251) * 256 - k(0) - 108) as f64);
                    p += 1;
                }
                255 => {
                    v.s.push((k(0) << 24 | k(1) << 16 | k(2) << 8 | k(3)) as f64);
                    p += 4;
                }
                10 => {
                    let i = v.s.pop().unwrap_or(-1.0);
                    if i >= 0.0 {
                        if let Some(s) = self.subrs.get(i as usize) {
                            self.corre(s, v, prof + 1);
                        }
                    }
                }
                11 => return,
                14 => {
                    v.fin = true;
                    return;
                }
                12 => {
                    let o = k(0);
                    p += 1;
                    match o {
                        6 => {
                            // seac: sesgo del acento, desplazamiento, letra y acento
                            let (asb, ax, ay, bc, ac) = (v.g(0), v.g(1), v.g(2), v.g(3), v.g(4));
                            v.s.clear();
                            let std = super::encoding::tabla(super::encoding::STD);
                            let (an, sb) = (v.ancho, v.sb);
                            for (c, dx, dy) in [(bc, 0.0, 0.0), (ac, sb - asb + ax, ay)] {
                                let g = std.get(c as usize).and_then(|n| self.nombre(n.as_bytes()));
                                if let Some(g) = g.filter(|_| prof < 6) {
                                    let mut w = Maq::default();
                                    self.corre(&self.formas[g as usize], &mut w, prof + 6);
                                    w.cierra();
                                    v.out.junta(&w.out, &crate::geom::M::tras(dx, dy));
                                }
                            }
                            v.ancho = an;
                            v.fin = true;
                            return;
                        }
                        7 => {
                            (v.x, v.y) = (v.g(0), v.g(1));
                            v.sb = v.x;
                            v.ancho = v.g(2);
                            v.s.clear();
                        }
                        12 => {
                            let (b, a) = (v.s.pop().unwrap_or(1.0), v.s.pop().unwrap_or(0.0));
                            v.s.push(if b != 0.0 { a / b } else { 0.0 });
                        }
                        16 => {
                            let (o, n) = (v.s.pop().unwrap_or(0.0) as i32, v.s.pop().unwrap_or(0.0).max(0.0) as usize);
                            let i = v.s.len().saturating_sub(n);
                            let args = v.s.split_off(i);
                            match o {
                                1 => {
                                    v.flex = Some(vec![]);
                                }
                                2 => {}
                                0 => {
                                    let f = v.flex.take().unwrap_or_default();
                                    if f.len() >= 7 {
                                        v.abre();
                                        v.out.curva(f[1], f[2], f[3]);
                                        v.out.curva(f[4], f[5], f[6]);
                                        (v.x, v.y) = f[6];
                                    }
                                    v.ps = vec![v.y, v.x];
                                }
                                3 => v.ps = vec![3.0],
                                _ => v.ps = args.into_iter().rev().collect(),
                            }
                        }
                        17 => {
                            let k = v.ps.pop().unwrap_or(0.0);
                            v.s.push(k);
                        }
                        33 => {
                            let (x, y) = (v.g(0), v.g(1));
                            (v.x, v.y) = (x, y);
                            v.s.clear();
                        }
                        _ => v.s.clear(),
                    }
                }
                13 => {
                    v.x = v.g(0);
                    v.y = 0.0;
                    v.sb = v.x;
                    v.ancho = v.g(1);
                    v.s.clear();
                }
                _ => {
                    let s = std::mem::take(&mut v.s);
                    let g = |i: usize| s.get(i).copied().unwrap_or(0.0);
                    match b {
                        // toman los últimos de la pila, por si sobra algo debajo
                        21 => v.mueve(g(s.len().wrapping_sub(2)), g(s.len().wrapping_sub(1))),
                        22 => v.mueve(g(s.len().wrapping_sub(1)), 0.0),
                        4 => v.mueve(0.0, g(s.len().wrapping_sub(1))),
                        5 => v.linea(g(0), g(1)),
                        6 => v.linea(g(0), 0.0),
                        7 => v.linea(0.0, g(0)),
                        8 => v.curva([g(0), g(1), g(2), g(3), g(4), g(5)]),
                        30 => v.curva([0.0, g(0), g(1), g(2), g(3), 0.0]),
                        31 => v.curva([g(0), 0.0, g(1), g(2), 0.0, g(3)]),
                        9 => v.cierra(),
                        _ => {}
                    }
                }
            }
        }
    }
}

#[derive(Default)]
struct Maq {
    s: Vec<f64>,
    ps: Vec<f64>,
    x: f64,
    y: f64,
    sb: f64,
    ancho: f64,
    out: Path,
    abierto: bool,
    fin: bool,
    flex: Option<Vec<(f64, f64)>>,
    pasos: usize,
}
impl Maq {
    fn g(&self, i: usize) -> f64 {
        self.s.get(i).copied().unwrap_or(0.0)
    }
    fn cierra(&mut self) {
        if self.abierto {
            self.out.cierra_glifo();
            self.abierto = false;
        }
    }
    fn mueve(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
        if let Some(f) = &mut self.flex {
            f.push((self.x, self.y));
            return;
        }
        self.cierra();
        self.out.mueve(self.x, self.y);
        self.abierto = true;
    }
    fn abre(&mut self) {
        if !self.abierto {
            self.out.mueve(self.x, self.y);
            self.abierto = true;
        }
    }
    fn linea(&mut self, dx: f64, dy: f64) {
        self.abre();
        self.x += dx;
        self.y += dy;
        self.out.linea(self.x, self.y);
    }
    fn curva(&mut self, c: [f64; 6]) {
        self.abre();
        let a = (self.x + c[0], self.y + c[1]);
        let b = (a.0 + c[2], a.1 + c[3]);
        (self.x, self.y) = (b.0 + c[4], b.1 + c[5]);
        self.out.curva(a, b, (self.x, self.y));
    }
}
