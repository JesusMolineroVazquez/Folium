//! Fuentes CFF (Type 1C, CIDFontType0C) y sus contornos de Type 2.
use crate::path::Path;
use std::collections::HashMap;

pub struct Cff {
    d: Vec<u8>,
    glifos: Vec<(u32, u32)>,
    gsubr: Vec<(u32, u32)>,
    /// Un diccionario privado por cada FD (uno solo si no es CID).
    fds: Vec<Fd>,
    fdsel: Vec<u8>,
    pub cid: bool,
    /// Por glifo: SID del nombre o CID.
    carta: Vec<u16>,
    por_cid: HashMap<u16, u32>,
    cadenas: Vec<(u32, u32)>,
    codif: Codif,
    pub matriz: [f64; 6],
    nombres: std::sync::OnceLock<HashMap<Vec<u8>, u32>>,
}
enum Codif {
    Estandar,
    Experta,
    Propia(Box<[u16; 256]>),
}
#[derive(Default, Clone)]
struct Fd {
    subr: Vec<(u32, u32)>,
    matriz: Option<[f64; 6]>,
    defecto: f64,
    nominal: f64,
}

fn n16(d: &[u8], p: usize) -> usize {
    (d.get(p).copied().unwrap_or(0) as usize) << 8 | d.get(p + 1).copied().unwrap_or(0) as usize
}
/// Un INDEX: dónde está cada elemento, y dónde termina todo.
fn indice(d: &[u8], p: usize) -> Option<(Vec<(u32, u32)>, usize)> {
    if p + 2 > d.len() {
        return None;
    }
    let n = n16(d, p);
    if n == 0 {
        return Some((vec![], p + 2));
    }
    let sz = *d.get(p + 2)? as usize;
    if !(1..=4).contains(&sz) {
        return None;
    }
    let off = |i: usize| (0..sz).fold(0usize, |a, k| a << 8 | d.get(p + 3 + i * sz + k).copied().unwrap_or(0) as usize);
    let base = p + 3 + (n + 1) * sz - 1;
    if base > d.len() {
        return None;
    }
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (base + off(i), base + off(i + 1));
        if a <= b && b <= d.len() {
            v.push((a as u32, b as u32));
        } else if a < d.len() && b > d.len() {
            v.push((a as u32, d.len() as u32));
        } else {
            v.push((0, 0));
        }
    }
    Some((v, (base + off(n)).min(d.len())))
}
fn dicc(d: &[u8]) -> HashMap<u16, Vec<f64>> {
    let mut m = HashMap::new();
    let mut pila = vec![];
    let mut p = 0;
    while p < d.len() {
        let b = d[p] as i32;
        p += 1;
        match b {
            0..=21 => {
                let mut op = b as u16;
                if b == 12 {
                    op = 1200 + d.get(p).copied().unwrap_or(0) as u16;
                    p += 1;
                }
                m.insert(op, std::mem::take(&mut pila));
            }
            28 => {
                pila.push(n16(d, p) as u16 as i16 as f64);
                p += 2;
            }
            29 => {
                pila.push(((n16(d, p) << 16 | n16(d, p + 2)) as u32 as i32) as f64);
                p += 4;
            }
            30 => {
                let mut s = String::new();
                'num: while let Some(&b) = d.get(p) {
                    p += 1;
                    for k in [b >> 4, b & 15] {
                        match k {
                            0..=9 => s.push((b'0' + k) as char),
                            10 => s.push('.'),
                            11 => s.push('E'),
                            12 => s.push_str("E-"),
                            14 => s.push('-'),
                            _ => break 'num,
                        }
                    }
                }
                pila.push(s.parse().unwrap_or(0.0));
            }
            32..=246 => pila.push((b - 139) as f64),
            247..=250 => {
                pila.push(((b - 247) * 256 + d.get(p).copied().unwrap_or(0) as i32 + 108) as f64);
                p += 1;
            }
            251..=254 => {
                pila.push((-(b - 251) * 256 - d.get(p).copied().unwrap_or(0) as i32 - 108) as f64);
                p += 1;
            }
            _ => {}
        }
    }
    m
}

impl Cff {
    pub fn new(d: Vec<u8>) -> Option<Cff> {
        // hay ficheros con basura delante de la cabecera
        let ini = (0..d.len().min(64)).find(|i| d[*i] == 1 && d.get(i + 1).is_some_and(|x| *x <= 5) && d.get(i + 2).is_some_and(|x| *x >= 4) && d.get(i + 3).is_some_and(|x| (1..=4).contains(x)))?;
        let d = if ini > 0 { d[ini..].to_vec() } else { d };
        let (_, p) = indice(&d, d[2] as usize)?;
        let (tops, p) = indice(&d, p)?;
        let (cadenas, p) = indice(&d, p)?;
        let gsubr = indice(&d, p).map(|x| x.0).unwrap_or_default();
        let t0 = tops.first()?;
        let top = dicc(&d[t0.0 as usize..t0.1 as usize]);
        let n1 = |k: u16| top.get(&k).and_then(|v| v.last()).copied();
        let (glifos, _) = indice(&d, n1(17)? as usize)?;
        let n = glifos.len();
        let mat = |m: &HashMap<u16, Vec<f64>>| m.get(&1207).filter(|v| v.len() >= 6 && (v[0] * v[3] - v[1] * v[2]) != 0.0).map(|v| [v[0], v[1], v[2], v[3], v[4], v[5]]);
        let privado = |m: &HashMap<u16, Vec<f64>>| -> Fd {
            let mut f = Fd { matriz: mat(m), ..Default::default() };
            if let Some(v) = m.get(&18).filter(|v| v.len() >= 2) {
                let (l, o) = (v[0].max(0.0) as usize, v[1].max(0.0) as usize);
                if o < d.len() {
                    let pr = dicc(&d[o..(o + l).min(d.len())]);
                    let g = |k: u16| pr.get(&k).and_then(|v| v.last()).copied();
                    f.defecto = g(20).unwrap_or(0.0);
                    f.nominal = g(21).unwrap_or(0.0);
                    if let Some(s) = g(19) {
                        f.subr = indice(&d, o + s.max(0.0) as usize).map(|x| x.0).unwrap_or_default();
                    }
                }
            }
            f
        };
        let cid = top.contains_key(&1230);
        let mut fds = vec![];
        let mut fdsel = vec![0u8; n];
        if let Some(o) = n1(1236) {
            if let Some((v, _)) = indice(&d, o as usize) {
                for r in v {
                    fds.push(privado(&dicc(&d[r.0 as usize..r.1 as usize])));
                }
            }
            if let Some(o) = n1(1237) {
                let o = o as usize;
                match d.get(o) {
                    Some(0) => {
                        for (g, f) in fdsel.iter_mut().enumerate() {
                            *f = d.get(o + 1 + g).copied().unwrap_or(0);
                        }
                    }
                    Some(3) => {
                        for i in 0..n16(&d, o + 1) {
                            let p = o + 3 + 3 * i;
                            let (a, f, b) = (n16(&d, p), d.get(p + 2).copied().unwrap_or(0), n16(&d, p + 3));
                            if a < b.min(n) {
                                fdsel[a..b.min(n)].fill(f);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        if fds.is_empty() {
            fds.push(privado(&top));
            fds[0].matriz = None;
        }
        let mut carta = vec![0u16; n];
        match n1(15).unwrap_or(0.0) as usize {
            k @ 0..=2 if !cid => {
                for (i, c) in carta.iter_mut().enumerate() {
                    *c = match k {
                        0 => i as u16,
                        1 => super::encoding::sid_experto(false, i),
                        _ => super::encoding::sid_experto(true, i),
                    };
                }
            }
            0..=2 => {
                for (i, c) in carta.iter_mut().enumerate() {
                    *c = i as u16;
                }
            }
            o => {
                let f = d.get(o).copied().unwrap_or(0);
                let mut p = o + 1;
                let mut g = 1;
                while g < n && p < d.len() {
                    let s = n16(&d, p);
                    p += 2;
                    let mut k = 0;
                    if f == 1 {
                        k = d.get(p).copied().unwrap_or(0) as usize;
                        p += 1;
                    } else if f == 2 {
                        k = n16(&d, p);
                        p += 2;
                    }
                    for j in 0..=k {
                        if g < n {
                            carta[g] = (s + j) as u16;
                            g += 1;
                        }
                    }
                }
            }
        }
        let mut por_cid = HashMap::new();
        if cid {
            for (g, c) in carta.iter().enumerate() {
                por_cid.entry(*c).or_insert(g as u32);
            }
        }
        let codif = match n1(16).unwrap_or(0.0) as usize {
            0 => Codif::Estandar,
            1 => Codif::Experta,
            o => {
                let mut e = Box::new([0u16; 256]);
                let f = d.get(o).copied().unwrap_or(0);
                let k = d.get(o + 1).copied().unwrap_or(0) as usize;
                let mut p = o + 2;
                if f & 127 == 0 {
                    for i in 0..k {
                        if let Some(c) = d.get(p + i) {
                            e[*c as usize] = (i + 1) as u16;
                        }
                    }
                    p += k;
                } else {
                    let mut g = 1;
                    for _ in 0..k {
                        let (a, l) = (d.get(p).copied().unwrap_or(0) as usize, d.get(p + 1).copied().unwrap_or(0) as usize);
                        p += 2;
                        for c in a..=a + l {
                            if c < 256 {
                                e[c] = g;
                            }
                            g += 1;
                        }
                    }
                }
                if f & 128 != 0 {
                    for i in 0..d.get(p).copied().unwrap_or(0) as usize {
                        let (c, s) = (d.get(p + 1 + 3 * i).copied().unwrap_or(0), n16(&d, p + 2 + 3 * i) as u16);
                        if let Some(g) = carta.iter().position(|x| *x == s) {
                            e[c as usize] = g as u16;
                        }
                    }
                }
                Codif::Propia(e)
            }
        };
        let propia = mat(&top);
        let matriz = propia.unwrap_or(if cid && fds.iter().any(|f| f.matriz.is_some()) { [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] } else { [0.001, 0.0, 0.0, 0.001, 0.0, 0.0] });
        Some(Cff { d, glifos, gsubr, fds, fdsel, cid, carta, por_cid, cadenas, codif, matriz, nombres: Default::default() })
    }
    pub fn n(&self) -> usize {
        self.glifos.len()
    }
    pub fn de_cid(&self, c: u32) -> Option<u32> {
        if self.cid {
            self.por_cid.get(&(c as u16)).copied()
        } else {
            ((c as usize) < self.n()).then_some(c)
        }
    }
    fn sid(&self, s: u16) -> &[u8] {
        let std = super::encoding::cff_cadenas();
        if (s as usize) < std.len() {
            return std[s as usize].as_bytes();
        }
        self.cadenas.get(s as usize - std.len()).map_or(&[], |r| &self.d[r.0 as usize..r.1 as usize])
    }
    pub fn nombre(&self, n: &[u8]) -> Option<u32> {
        if self.cid {
            return None;
        }
        self.nombres().get(n).copied()
    }
    pub fn nombres(&self) -> &HashMap<Vec<u8>, u32> {
        self.nombres
            .get_or_init(|| {
                let mut m = HashMap::new();
                for (g, s) in self.carta.iter().enumerate() {
                    m.entry(self.sid(*s).to_vec()).or_insert(g as u32);
                }
                m
            })
    }
    /// Glifo de un código según la codificación que trae la fuente.
    pub fn codigo(&self, c: u8) -> u32 {
        match &self.codif {
            Codif::Propia(e) => e[c as usize] as u32,
            Codif::Estandar => self.nombre(super::encoding::tabla(super::encoding::STD)[c as usize].as_bytes()).unwrap_or(0),
            Codif::Experta => self.nombre(super::encoding::tabla(super::encoding::EXPERTA)[c as usize].as_bytes()).unwrap_or(0),
        }
    }
    /// Contorno en unidades de em, y el avance que declara.
    pub fn contorno(&self, g: u32) -> (Path, f64) {
        let mut v = Maq::default();
        let fd = self.fds.get(self.fdsel.get(g as usize).copied().unwrap_or(0) as usize).or(self.fds.first()).unwrap();
        v.ancho = fd.defecto;
        self.ejecuta(g, fd, &mut v, 0);
        v.cierra();
        let a = self.matriz;
        let m = match fd.matriz {
            // hay fuentes que repiten la misma matriz en los dos sitios
            Some(b) if a[0].abs() < 0.01 && b[0].abs() < 0.01 && b[0] != 0.0 => b,
            // lo normal es que se multipliquen
            Some(b) => [
                b[0] * a[0] + b[1] * a[2],
                b[0] * a[1] + b[1] * a[3],
                b[2] * a[0] + b[3] * a[2],
                b[2] * a[1] + b[3] * a[3],
                b[4] * a[0] + b[5] * a[2] + a[4],
                b[4] * a[1] + b[5] * a[3] + a[5],
            ],
            None => a,
        };
        for q in &mut v.out.p {
            *q = (q.0 * m[0] + q.1 * m[2] + m[4], q.0 * m[1] + q.1 * m[3] + m[5]);
        }
        (v.out, v.ancho * m[0])
    }
    fn ejecuta(&self, g: u32, fd: &Fd, v: &mut Maq, prof: usize) {
        if let Some(r) = self.glifos.get(g as usize) {
            v.fin = false;
            self.corre(&self.d[r.0 as usize..r.1 as usize], fd, v, prof);
        }
    }
    fn corre(&self, d: &[u8], fd: &Fd, v: &mut Maq, prof: usize) {
        if prof > 12 {
            return;
        }
        let mut p = 0;
        while p < d.len() && !v.fin {
            v.pasos += 1;
            if v.pasos > 2_000_000 {
                v.fin = true;
                return;
            }
            let b = d[p] as i32;
            p += 1;
            match b {
                28 => {
                    v.mete(n16(d, p) as u16 as i16 as f64);
                    p += 2;
                }
                32..=246 => v.mete((b - 139) as f64),
                247..=250 => {
                    v.mete(((b - 247) * 256 + d.get(p).copied().unwrap_or(0) as i32 + 108) as f64);
                    p += 1;
                }
                251..=254 => {
                    v.mete((-(b - 251) * 256 - d.get(p).copied().unwrap_or(0) as i32 - 108) as f64);
                    p += 1;
                }
                255 => {
                    v.mete((n16(d, p) << 16 | n16(d, p + 2)) as u32 as i32 as f64 / 65536.0);
                    p += 4;
                }
                1 | 3 | 18 | 23 => {
                    v.ancho_si(v.s.len() % 2 == 1, fd);
                    v.tallos += v.s.len() / 2;
                    v.s.clear();
                }
                19 | 20 => {
                    v.ancho_si(v.s.len() % 2 == 1, fd);
                    v.tallos += v.s.len() / 2;
                    v.s.clear();
                    p += v.tallos.div_ceil(8);
                }
                21 => {
                    v.ancho_si(v.s.len() > 2, fd);
                    let n = v.s.len();
                    if n >= 2 {
                        v.mueve(v.s[n - 2], v.s[n - 1]);
                    }
                    v.s.clear();
                }
                22 | 4 => {
                    v.ancho_si(v.s.len() > 1, fd);
                    if let Some(k) = v.s.last().copied() {
                        if b == 22 {
                            v.mueve(k, 0.0)
                        } else {
                            v.mueve(0.0, k)
                        }
                    }
                    v.s.clear();
                }
                5 => {
                    let s = std::mem::take(&mut v.s);
                    for c in s.chunks_exact(2) {
                        v.linea(c[0], c[1]);
                    }
                }
                6 | 7 => {
                    let mut h = b == 6;
                    for k in std::mem::take(&mut v.s) {
                        if h {
                            v.linea(k, 0.0)
                        } else {
                            v.linea(0.0, k)
                        }
                        h = !h;
                    }
                }
                8 => {
                    let s = std::mem::take(&mut v.s);
                    for c in s.chunks_exact(6) {
                        v.curva([c[0], c[1], c[2], c[3], c[4], c[5]]);
                    }
                }
                24 => {
                    let s = std::mem::take(&mut v.s);
                    if s.len() >= 2 {
                        let k = (s.len() - 2) / 6 * 6;
                        for c in s[..k].chunks_exact(6) {
                            v.curva([c[0], c[1], c[2], c[3], c[4], c[5]]);
                        }
                        v.linea(s[k], s[k + 1]);
                    }
                }
                25 => {
                    let s = std::mem::take(&mut v.s);
                    if s.len() >= 6 {
                        let k = (s.len() - 6) / 2 * 2;
                        for c in s[..k].chunks_exact(2) {
                            v.linea(c[0], c[1]);
                        }
                        v.curva([s[k], s[k + 1], s[k + 2], s[k + 3], s[k + 4], s[k + 5]]);
                    }
                }
                26 | 27 => {
                    let s = std::mem::take(&mut v.s);
                    let mut r = &s[..];
                    let mut extra = 0.0;
                    if r.len() % 4 == 1 {
                        extra = r[0];
                        r = &r[1..];
                    }
                    for c in r.chunks_exact(4) {
                        if b == 26 {
                            v.curva([extra, c[0], c[1], c[2], 0.0, c[3]]);
                        } else {
                            v.curva([c[0], extra, c[1], c[2], c[3], 0.0]);
                        }
                        extra = 0.0;
                    }
                }
                30 | 31 => {
                    let s = std::mem::take(&mut v.s);
                    let mut h = b == 31;
                    let mut r = &s[..];
                    while r.len() >= 4 {
                        let u = if r.len() == 5 { r[4] } else { 0.0 };
                        if h {
                            v.curva([r[0], 0.0, r[1], r[2], u, r[3]]);
                        } else {
                            v.curva([0.0, r[0], r[1], r[2], r[3], u]);
                        }
                        h = !h;
                        r = &r[4..];
                    }
                }
                10 | 29 => {
                    let t = if b == 10 { &fd.subr } else { &self.gsubr };
                    let sesgo = if t.len() < 1240 {
                        107
                    } else if t.len() < 33900 {
                        1131
                    } else {
                        32768
                    };
                    let k = v.s.pop().unwrap_or(0.0) as i64 + sesgo;
                    if let Some(r) = usize::try_from(k).ok().and_then(|k| t.get(k)) {
                        self.corre(&self.d[r.0 as usize..r.1 as usize], fd, v, prof + 1);
                    }
                }
                11 => return,
                14 => {
                    let n = v.s.len();
                    v.ancho_si(n == 1 || n == 5, fd);
                    if v.s.len() >= 4 {
                        // `seac`: una letra y su acento
                        let k = v.s.len() - 4;
                        let (ax, ay, bc, ac) = (v.s[k], v.s[k + 1], v.s[k + 2], v.s[k + 3]);
                        v.s.clear();
                        v.cierra();
                        let an = v.ancho;
                        let std = super::encoding::tabla(super::encoding::STD);
                        for (c, x, y) in [(bc, 0.0, 0.0), (ac, ax, ay)] {
                            let g = std.get(c as usize).and_then(|n| self.nombre(n.as_bytes()));
                            if let Some(g) = g.filter(|_| prof < 6) {
                                (v.x, v.y, v.tallos, v.con_ancho) = (x, y, 0, false);
                                v.s.clear();
                                self.ejecuta(g, fd, v, prof + 6);
                                v.cierra();
                            }
                        }
                        v.ancho = an;
                    }
                    v.fin = true;
                    return;
                }
                12 => {
                    let o = d.get(p).copied().unwrap_or(0);
                    p += 1;
                    v.escape(o);
                }
                _ => v.s.clear(),
            }
        }
    }
}

/// El estado de la máquina de Type 2.
#[derive(Default)]
struct Maq {
    s: Vec<f64>,
    x: f64,
    y: f64,
    out: Path,
    abierto: bool,
    tallos: usize,
    con_ancho: bool,
    ancho: f64,
    fin: bool,
    pasos: usize,
    mem: Vec<f64>,
}
impl Maq {
    fn mete(&mut self, k: f64) {
        if self.s.len() < 513 {
            self.s.push(k);
        }
    }
    fn ancho_si(&mut self, hay: bool, fd: &Fd) {
        if !self.con_ancho {
            self.con_ancho = true;
            if hay && !self.s.is_empty() {
                self.ancho = fd.nominal + self.s.remove(0);
            }
        }
    }
    fn cierra(&mut self) {
        if self.abierto {
            self.out.cierra_glifo();
            self.abierto = false;
        }
    }
    fn mueve(&mut self, dx: f64, dy: f64) {
        self.cierra();
        self.x += dx;
        self.y += dy;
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
        self.x = b.0 + c[4];
        self.y = b.1 + c[5];
        self.out.curva(a, b, (self.x, self.y));
    }
    fn escape(&mut self, o: u8) {
        let s = &mut self.s;
        let mut saca = || s.pop().unwrap_or(0.0);
        match o {
            3 | 4 | 10 | 11 | 12 | 15 | 24 => {
                let (b, a) = (saca(), saca());
                let r = match o {
                    3 => (a != 0.0 && b != 0.0) as u8 as f64,
                    4 => (a != 0.0 || b != 0.0) as u8 as f64,
                    10 => a + b,
                    11 => a - b,
                    12 => {
                        if b != 0.0 {
                            a / b
                        } else {
                            0.0
                        }
                    }
                    15 => (a == b) as u8 as f64,
                    _ => a * b,
                };
                self.s.push(r);
            }
            5 | 9 | 14 | 26 => {
                let a = saca();
                self.s.push(match o {
                    5 => (a == 0.0) as u8 as f64,
                    9 => a.abs(),
                    14 => -a,
                    _ => a.max(0.0).sqrt(),
                });
            }
            18 => {
                saca();
            }
            20 => {
                let (i, v) = (saca(), saca());
                if (0.0..64.0).contains(&i) {
                    self.mem.resize(64, 0.0);
                    self.mem[i as usize] = v;
                }
            }
            21 => {
                let i = saca();
                self.s.push(self.mem.get(i.max(0.0) as usize).copied().unwrap_or(0.0));
            }
            22 => {
                let (d, c, b, a) = (saca(), saca(), saca(), saca());
                self.s.push(if c <= d { a } else { b });
            }
            23 => self.s.push(0.5),
            27 => {
                let a = saca();
                self.s.extend([a, a]);
            }
            28 => {
                let (b, a) = (saca(), saca());
                self.s.extend([b, a]);
            }
            29 => {
                let i = saca().max(0.0) as usize;
                let n = self.s.len();
                if i < n {
                    self.s.push(self.s[n - 1 - i]);
                }
            }
            30 => {
                let (j, n) = (saca() as i64, saca() as i64);
                let l = self.s.len();
                if n > 0 && n as usize <= l {
                    self.s[l - n as usize..].rotate_right(j.rem_euclid(n) as usize);
                }
            }
            34..=37 => {
                let s = std::mem::take(&mut self.s);
                let g = |i: usize| s.get(i).copied().unwrap_or(0.0);
                match o {
                    34 => {
                        self.curva([g(0), 0.0, g(1), g(2), g(3), 0.0]);
                        self.curva([g(4), 0.0, g(5), -g(2), g(6), 0.0]);
                    }
                    35 => {
                        self.curva([g(0), g(1), g(2), g(3), g(4), g(5)]);
                        self.curva([g(6), g(7), g(8), g(9), g(10), g(11)]);
                    }
                    36 => {
                        self.curva([g(0), g(1), g(2), g(3), g(4), 0.0]);
                        self.curva([g(5), 0.0, g(6), g(7), g(8), -(g(1) + g(3) + g(7))]);
                    }
                    _ => {
                        let (dx, dy) = (g(0) + g(2) + g(4) + g(6) + g(8), g(1) + g(3) + g(5) + g(7) + g(9));
                        self.curva([g(0), g(1), g(2), g(3), g(4), g(5)]);
                        if dx.abs() > dy.abs() {
                            self.curva([g(6), g(7), g(8), g(9), g(10), -dy]);
                        } else {
                            self.curva([g(6), g(7), g(8), g(9), -dx, g(10)]);
                        }
                    }
                }
            }
            _ => self.s.clear(),
        }
    }
}
