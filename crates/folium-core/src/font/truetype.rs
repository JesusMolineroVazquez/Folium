//! Fuentes TrueType y el envoltorio de OpenType: tablas, `cmap`, `post` y contornos de `glyf`.
use crate::path::Path;
use std::collections::HashMap;
use std::ops::Range;

#[inline]
fn u8_(d: &[u8], p: usize) -> usize {
    d.get(p).copied().unwrap_or(0) as usize
}
#[inline]
fn u16_(d: &[u8], p: usize) -> usize {
    u8_(d, p) << 8 | u8_(d, p + 1)
}
#[inline]
fn i16_(d: &[u8], p: usize) -> i32 {
    u16_(d, p) as u16 as i16 as i32
}
#[inline]
fn u32_(d: &[u8], p: usize) -> usize {
    u16_(d, p) << 16 | u16_(d, p + 2)
}

pub struct TrueType {
    d: Vec<u8>,
    tablas: HashMap<[u8; 4], Range<usize>>,
    pub upem: f64,
    pub n: usize,
    loca_largo: bool,
    n_hm: usize,
    /// Subtablas de `cmap`: plataforma, codificación y dónde empieza.
    pub cmaps: Vec<(u16, u16, usize)>,
    nombres: std::sync::OnceLock<HashMap<Vec<u8>, u32>>,
}

/// ¿Es un fichero sfnt? Devuelve dónde empieza la fuente pedida (las colecciones llevan varias).
fn arranque(d: &[u8], indice: usize) -> Option<usize> {
    match d.get(..4)? {
        b"ttcf" => {
            let n = u32_(d, 8);
            Some(u32_(d, 12 + 4 * indice.min(n.saturating_sub(1))))
        }
        [0, 1, 0, 0] | b"true" | b"OTTO" | [0, 2, 0, 0] => Some(0),
        _ => None,
    }
}

/// Hasta dónde llegan las tablas de una fuente, mirando solo la cabecera.
pub fn largo(d: &[u8]) -> Option<usize> {
    if !matches!(d.get(..4)?, [0, 1, 0, 0] | b"true" | b"OTTO") {
        return None;
    }
    let n = u16_(d, 4);
    if n == 0 || d.len() < 12 + 16 * n {
        return None;
    }
    (0..n).map(|i| u32_(d, 12 + 16 * i + 8).checked_add(u32_(d, 12 + 16 * i + 12))).try_fold(0, |a, b| Some(a.max(b?)))
}
impl TrueType {
    pub fn new(d: Vec<u8>, indice: usize) -> Option<TrueType> {
        let ini = arranque(&d, indice)?;
        let nt = u16_(&d, ini + 4);
        let mut tablas = HashMap::new();
        for i in 0..nt {
            let p = ini + 12 + 16 * i;
            let Some(tag) = d.get(p..p + 4) else { break };
            let (o, l) = (u32_(&d, p + 8), u32_(&d, p + 12));
            if o >= d.len() {
                continue;
            }
            let fin = (o + l).min(d.len());
            tablas.entry([tag[0], tag[1], tag[2], tag[3]]).or_insert(o..fin);
        }
        let util = tablas.values().map(|r| r.end).max().unwrap_or(0);
        let mut d = d;
        if util + (1 << 16) < d.len() {
            d.truncate(util);
            d.shrink_to_fit();
        }
        let mut f = TrueType { d, tablas, upem: 1000.0, n: 0, loca_largo: false, n_hm: 0, cmaps: vec![], nombres: Default::default() };
        let head = f.t(b"head").to_vec();
        if head.len() >= 52 {
            f.upem = u16_(&head, 18) as f64;
            f.loca_largo = i16_(&head, 50) != 0;
        }
        if f.upem < 1.0 {
            // tablas descolocadas: no hay fuente que valga
            return None;
        }
        let loca = f.t(b"loca").len();
        f.n = u16_(f.t(b"maxp"), 4);
        let por_loca = |largo: bool| (loca / if largo { 4 } else { 2 }).saturating_sub(1);
        if f.n == 0 {
            f.n = por_loca(f.loca_largo);
        }
        // hay subconjuntos cuyo `head` miente sobre el tamaño de los índices
        if loca > 0 {
            let largo = f.loca_largo;
            let crece = |l: &[u8]| (1..=f.n.min(64)).all(|i| 4 * i + 4 > l.len() || u32_(l, 4 * i) >= u32_(l, 4 * i - 4));
            if largo && por_loca(true) + 1 < f.n && por_loca(false) >= f.n && !crece(f.t(b"loca")) {
                f.loca_largo = false;
            } else if !largo && por_loca(true) >= f.n && {
                // en formato corto crecería siempre; si no lo hace, es largo
                let l = f.t(b"loca");
                (1..=f.n.min(64)).any(|i| u16_(l, 2 * i) < u16_(l, 2 * i - 2)) && (1..=f.n.min(64)).all(|i| u32_(l, 4 * i) >= u32_(l, 4 * i - 4))
            } {
                f.loca_largo = true;
            }
        }
        f.n_hm = u16_(f.t(b"hhea"), 34);
        let cm = f.t(b"cmap");
        let mut v = vec![];
        for i in 0..u16_(cm, 2) {
            let p = 4 + 8 * i;
            if p + 8 > cm.len() {
                break;
            }
            let o = u32_(cm, p + 4);
            if o < cm.len() {
                v.push((u16_(cm, p) as u16, u16_(cm, p + 2) as u16, o));
            }
        }
        f.cmaps = v;
        if f.t(b"glyf").is_empty() && f.t(b"CFF ").is_empty() {
            return None;
        }
        Some(f)
    }
    pub fn t(&self, n: &[u8; 4]) -> &[u8] {
        self.tablas.get(n).map_or(&[], |r| &self.d[r.clone()])
    }
    /// Los datos CFF, si es OpenType con contornos de PostScript.
    pub fn cff(&self) -> Option<&[u8]> {
        let c = self.t(b"CFF ");
        (!c.is_empty() && self.t(b"glyf").is_empty()).then_some(c)
    }
    pub fn cmap(&self, plat: u16, cod: u16) -> Option<usize> {
        self.cmaps.iter().find(|c| c.0 == plat && c.1 == cod).map(|c| c.2)
    }
    /// La subtabla más completa de Unicode.
    pub fn unicode(&self) -> Option<usize> {
        for (p, c) in [(3, 10), (0, 6), (0, 4), (3, 1), (0, 3), (0, 2), (0, 1), (0, 0)] {
            if let Some(o) = self.cmap(p, c) {
                return Some(o);
            }
        }
        None
    }
    /// De cada glifo, una letra que lo usa.
    pub fn al_reves(&self) -> HashMap<u32, u32> {
        let mut m = HashMap::new();
        if let Some(o) = self.unicode() {
            for c in (32..0xD800).chain(0xF900..0xFFFE) {
                let g = self.busca(o, c);
                if g != 0 {
                    m.entry(g).or_insert(c);
                }
            }
        }
        if m.is_empty() {
            if let Some(o) = self.cmap(1, 0) {
                for (c, n) in super::encoding::tabla(super::encoding::MAC).iter().enumerate() {
                    if let (g @ 1.., Some(u)) = (self.busca(o, c as u32), super::encoding::unicode(n.as_bytes())) {
                        m.entry(g).or_insert(u);
                    }
                }
            }
        }
        m
    }
    /// Glifo de un código en la subtabla que empieza en `o`; 0 si no está.
    pub fn busca(&self, o: usize, c: u32) -> u32 {
        let t = &self.t(b"cmap")[o..];
        let c = c as usize;
        (match u16_(t, 0) {
            0 if c < 256 => u8_(t, 6 + c),
            2 => {
                let (a, b) = (c >> 8 & 255, c & 255);
                let k = u16_(t, 6 + 2 * a) / 8;
                if c > 255 && k == 0 || c <= 255 && u16_(t, 6 + 2 * b) != 0 {
                    return 0;
                }
                let s = 518 + 8 * k;
                let (prim, n, d, ro) = (u16_(t, s), u16_(t, s + 2), i16_(t, s + 4), u16_(t, s + 6));
                if b < prim || b >= prim + n {
                    return 0;
                }
                match u16_(t, s + 6 + ro + 2 * (b - prim)) {
                    0 => 0,
                    g => (g as i32 + d) as u16 as usize,
                }
            }
            4 => {
                if c > 0xFFFF {
                    return 0;
                }
                let n = u16_(t, 6) / 2;
                let (fin, ini, del, ran) = (14, 16 + 2 * n, 16 + 4 * n, 16 + 6 * n);
                // los segmentos deberían ir ordenados, pero no siempre lo están
                let (mut a, mut b) = (0, n);
                while a < b {
                    let k = (a + b) / 2;
                    if u16_(t, fin + 2 * k) < c {
                        a = k + 1
                    } else {
                        b = k
                    }
                }
                let vale = |k: usize| k < n && u16_(t, ini + 2 * k) <= c && c <= u16_(t, fin + 2 * k);
                if !vale(a) {
                    match (0..n.min(4096)).find(|k| vale(*k)) {
                        Some(k) => a = k,
                        None => return 0,
                    }
                }
                let (i, d, r) = (u16_(t, ini + 2 * a), u16_(t, del + 2 * a), u16_(t, ran + 2 * a));
                if r == 0 || r == 0xFFFF {
                    (c + d) & 0xFFFF
                } else {
                    match u16_(t, ran + 2 * a + r + 2 * (c - i)) {
                        0 => 0,
                        g => (g + d) & 0xFFFF,
                    }
                }
            }
            6 => {
                let (p, n) = (u16_(t, 6), u16_(t, 8));
                if c >= p && c < p + n {
                    u16_(t, 10 + 2 * (c - p))
                } else {
                    0
                }
            }
            10 => {
                let (p, n) = (u32_(t, 12), u32_(t, 16));
                if c >= p && c < p + n {
                    u16_(t, 20 + 2 * (c - p))
                } else {
                    0
                }
            }
            f @ (12 | 13) => {
                let n = u32_(t, 12).min(t.len() / 12);
                let (mut a, mut b) = (0, n);
                while a < b {
                    let k = (a + b) / 2;
                    if u32_(t, 16 + 12 * k + 4) < c {
                        a = k + 1
                    } else {
                        b = k
                    }
                }
                let p = 16 + 12 * a;
                if a < n && u32_(t, p) <= c {
                    u32_(t, p + 8) + if f == 12 { c - u32_(t, p) } else { 0 }
                } else {
                    0
                }
            }
            _ => 0,
        }) as u32
    }
    pub fn nombre(&self, n: &[u8]) -> Option<u32> {
        self.nombres().get(n).copied()
    }
    /// Nombres de los glifos, de la tabla `post`.
    pub fn nombres(&self) -> &HashMap<Vec<u8>, u32> {
        self.nombres
            .get_or_init(|| {
                let t = self.t(b"post");
                let mut m = HashMap::new();
                let std = super::encoding::mac_glifos();
                match u32_(t, 0) {
                    0x10000 => {
                        for (i, n) in std.iter().enumerate() {
                            m.entry(n.as_bytes().to_vec()).or_insert(i as u32);
                        }
                    }
                    0x20000 => {
                        let n = u16_(t, 32);
                        let mut propios = vec![];
                        let mut p = 34 + 2 * n;
                        while p < t.len() {
                            let l = u8_(t, p);
                            propios.push(t.get(p + 1..p + 1 + l).unwrap_or(&[]));
                            p += 1 + l;
                        }
                        for i in 0..n {
                            let k = u16_(t, 34 + 2 * i);
                            let nom = if k < 258 { std.get(k).map(|s| s.as_bytes()) } else { propios.get(k - 258).copied() };
                            if let Some(nom) = nom.filter(|x| !x.is_empty()) {
                                m.entry(nom.to_vec()).or_insert(i as u32);
                            }
                        }
                    }
                    _ => {}
                }
                m
            })
    }
    /// Avance en unidades de em.
    pub fn ancho(&self, g: u32) -> Option<f64> {
        let h = self.t(b"hmtx");
        if self.n_hm == 0 || h.is_empty() {
            return None;
        }
        let k = (g as usize).min(self.n_hm - 1);
        Some(u16_(h, 4 * k) as f64 / self.upem)
    }
    fn trozo(&self, g: usize) -> Option<&[u8]> {
        let l = self.t(b"loca");
        let (a, b) = if self.loca_largo {
            if 4 * g + 4 > l.len() {
                return None;
            }
            (u32_(l, 4 * g), if 4 * g + 8 > l.len() { usize::MAX } else { u32_(l, 4 * g + 4) })
        } else {
            if 2 * g + 2 > l.len() {
                return None;
            }
            (2 * u16_(l, 2 * g), if 2 * g + 4 > l.len() { usize::MAX } else { 2 * u16_(l, 2 * g + 2) })
        };
        let t = self.t(b"glyf");
        if a >= t.len() || b == a {
            return None;
        }
        // hay subconjuntos con los glifos desordenados: entonces no se sabe dónde acaba
        let b = if b < a { usize::MAX } else { b };
        Some(&t[a..b.min(t.len())])
    }
    pub fn contorno(&self, g: u32) -> Path {
        let mut p = Path::default();
        let mut cuantos = 0;
        self.glifo(g as usize, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], 0, &mut cuantos, &mut p);
        let k = 1.0 / self.upem;
        for q in &mut p.p {
            *q = (q.0 * k, q.1 * k);
        }
        p
    }
    fn glifo(&self, g: usize, m: [f64; 6], prof: usize, cuantos: &mut usize, out: &mut Path) {
        *cuantos += 1;
        if prof > 8 || *cuantos > 512 {
            return;
        }
        let Some(d) = self.trozo(g) else { return };
        let nc = i16_(d, 0);
        if nc < 0 {
            let mut p = 10;
            loop {
                if p + 4 > d.len() {
                    return;
                }
                let (fl, gi) = (u16_(d, p), u16_(d, p + 2));
                p += 4;
                let (a1, a2);
                if fl & 1 != 0 {
                    (a1, a2) = (i16_(d, p), i16_(d, p + 2));
                    p += 4;
                } else {
                    (a1, a2) = (u8_(d, p) as u8 as i8 as i32, u8_(d, p + 1) as u8 as i8 as i32);
                    p += 2;
                }
                let f = |p: usize| i16_(d, p) as f64 / 16384.0;
                let mut c = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                if fl & 8 != 0 {
                    c[0] = f(p);
                    c[3] = c[0];
                    p += 2;
                } else if fl & 0x40 != 0 {
                    (c[0], c[3]) = (f(p), f(p + 2));
                    p += 4;
                } else if fl & 0x80 != 0 {
                    (c[0], c[1], c[2], c[3]) = (f(p), f(p + 2), f(p + 4), f(p + 6));
                    p += 8;
                }
                if fl & 2 != 0 {
                    (c[4], c[5]) = (a1 as f64, a2 as f64);
                    if fl & 0x800 != 0 {
                        c[4] *= c[0].hypot(c[1]);
                        c[5] *= c[2].hypot(c[3]);
                    }
                }
                let mm = [
                    c[0] * m[0] + c[1] * m[2],
                    c[0] * m[1] + c[1] * m[3],
                    c[2] * m[0] + c[3] * m[2],
                    c[2] * m[1] + c[3] * m[3],
                    c[4] * m[0] + c[5] * m[2] + m[4],
                    c[4] * m[1] + c[5] * m[3] + m[5],
                ];
                self.glifo(gi, mm, prof + 1, cuantos, out);
                if fl & 0x20 == 0 {
                    return;
                }
            }
        }
        let nc = nc as usize;
        if nc == 0 {
            return;
        }
        let np = u16_(d, 10 + 2 * (nc - 1)) + 1;
        let mut p = 10 + 2 * nc;
        p += 2 + u16_(d, p);
        if p >= d.len() || np > 8 * d.len() {
            return;
        }
        let mut fl = Vec::with_capacity(np);
        while fl.len() < np {
            let Some(&f) = d.get(p) else { return };
            p += 1;
            fl.push(f);
            if f & 8 != 0 {
                let r = u8_(d, p);
                p += 1;
                for _ in 0..r {
                    if fl.len() < np {
                        fl.push(f);
                    }
                }
            }
        }
        let mut lee = |corto: u8, igual: u8| {
            let mut v = 0i32;
            let mut r = Vec::with_capacity(np);
            for &f in &fl {
                if f & corto != 0 {
                    let x = u8_(d, p) as i32;
                    p += 1;
                    v += if f & igual != 0 { x } else { -x };
                } else if f & igual == 0 {
                    v += i16_(d, p);
                    p += 2;
                }
                r.push(v);
            }
            r
        };
        let xs = lee(2, 16);
        let ys = lee(4, 32);
        let pt = |i: usize| {
            let (x, y) = (xs[i] as f64, ys[i] as f64);
            (x * m[0] + y * m[2] + m[4], x * m[1] + y * m[3] + m[5])
        };
        let med = |a: (f64, f64), b: (f64, f64)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let mut ini = 0;
        for c in 0..nc {
            let fin = u16_(d, 10 + 2 * c);
            if fin < ini || fin >= np {
                continue;
            }
            let n = fin - ini + 1;
            let en = |k: usize| ini + k % n;
            if n >= 2 {
                let dentro = |i: usize| fl[i] & 1 != 0;
                // arranca en un punto de la curva, o en la mitad entre dos de control
                let (s, p0) = match (0..n).find(|k| dentro(ini + k)) {
                    Some(k) => (k + 1, pt(ini + k)),
                    None => (1, med(pt(ini), pt(en(1)))),
                };
                let total = if (0..n).any(|k| dentro(ini + k)) { n - 1 } else { n };
                out.mueve(p0.0, p0.1);
                let mut act = p0;
                let mut ctrl: Option<(f64, f64)> = None;
                let cuad = |out: &mut Path, a: (f64, f64), c: (f64, f64), b: (f64, f64)| {
                    let f = |a: f64, c: f64| a + (c - a) * (2.0 / 3.0);
                    out.curva((f(a.0, c.0), f(a.1, c.1)), (f(b.0, c.0), f(b.1, c.1)), b);
                };
                for k in 0..total {
                    let i = en(s + k);
                    let q = pt(i);
                    if dentro(i) {
                        match ctrl.take() {
                            Some(c) => cuad(out, act, c, q),
                            None => out.linea(q.0, q.1),
                        }
                        act = q;
                    } else {
                        if let Some(c) = ctrl {
                            let m = med(c, q);
                            cuad(out, act, c, m);
                            act = m;
                        }
                        ctrl = Some(q);
                    }
                }
                if let Some(c) = ctrl {
                    cuad(out, act, c, p0);
                }
                out.cierra();
            }
            ini = fin + 1;
        }
    }
    /// Los nombres con los que la fuente se da a conocer.
    pub fn nombre_familia(&self) -> Vec<String> {
        let t = self.t(b"name");
        let base = u16_(t, 4);
        let mut r = vec![];
        for i in 0..u16_(t, 2) {
            let p = 6 + 12 * i;
            if !matches!(u16_(t, p + 6), 1 | 4 | 6) {
                continue;
            }
            let (l, o) = (u16_(t, p + 8), base + u16_(t, p + 10));
            let Some(s) = t.get(o..o + l) else { continue };
            r.push(if u16_(t, p) == 1 {
                String::from_utf8_lossy(s).into_owned()
            } else {
                String::from_utf16_lossy(&s.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>())
            });
        }
        r
    }
}
