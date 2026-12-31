//! CMaps: de los bytes de una cadena a códigos y CID, y de códigos a Unicode.
use crate::filters::flate;
use crate::obj::{Lexer, Obj, Tok};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Default, Clone)]
pub struct CMap {
    /// Rangos de códigos válidos: bytes, primero y último.
    pub espacios: Vec<(u8, u32, u32)>,
    /// Con muchos espacios: los que solo cambian en el último byte, por orden, y los demás; de cada largo.
    indice: Option<Box<[(Vec<(u32, u32)>, Vec<(u32, u32)>); 4]>>,
    /// El largo más corto que cuadra con cada primer byte.
    cortos: Option<Box<[u8; 256]>>,
    /// Por número de bytes, ordenados por el primero: desde, hasta, CID.
    rangos: [Vec<(u32, u32, u32)>; 4],
    /// Lo que se pone cuando un código no tiene CID: bytes, desde, hasta, CID.
    sin_letra: Vec<(u8, u32, u32, u32)>,
    pub vertical: bool,
    pub base: Option<Arc<CMap>>,
    /// `Identity`: dos bytes, CID = código.
    pub identidad: bool,
    /// A Unicode (`bfchar`, `bfrange`).
    pub uni: HashMap<u32, u32>,
    /// Los códigos que son varias letras a la vez.
    pub varias: HashMap<u32, Box<str>>,
}

impl CMap {
    pub fn identidad(vertical: bool) -> CMap {
        CMap { identidad: true, vertical, espacios: vec![(2, 0, 0xFFFF)], ..Default::default() }
    }
    /// Uno de los de Adobe, que Folium lleva dentro.
    pub fn conocido(n: &str) -> Option<Arc<CMap>> {
        static HECHOS: OnceLock<Mutex<HashMap<String, Option<Arc<CMap>>>>> = OnceLock::new();
        match n {
            "Identity-H" => return Some(Arc::new(CMap::identidad(false))),
            "Identity-V" => return Some(Arc::new(CMap::identidad(true))),
            _ => {}
        }
        let h = HECHOS.get_or_init(Default::default);
        if let Some(c) = h.lock().unwrap().get(n) {
            return c.clone();
        }
        let c = Self::saca(n).map(Arc::new);
        h.lock().unwrap().insert(n.to_string(), c.clone());
        c
    }
    fn saca(n: &str) -> Option<CMap> {
        static D: &[u8] = include_bytes!("../../datos/cmaps.bin");
        let u32_ = |p: usize| u32::from_be_bytes([D[p], D[p + 1], D[p + 2], D[p + 3]]) as usize;
        let (cuantos, lind) = (u32_(0), u32_(4));
        let mut p = 8;
        for _ in 0..cuantos {
            let l = D[p] as usize;
            let nom = &D[p + 1..p + 1 + l];
            p += 1 + l;
            if nom == n.as_bytes() {
                let (o, l) = (u32_(p), u32_(p + 4));
                return Self::compacto(&flate::zlib(&D[8 + lind + o..8 + lind + o + l], 1 << 24));
            }
            p += 8;
        }
        None
    }
    fn compacto(d: &[u8]) -> Option<CMap> {
        let mut c = CMap { vertical: *d.first()? == 1, ..Default::default() };
        let l = d[1] as usize;
        let mut p = 2 + l;
        if l > 0 {
            c.base = CMap::conocido(std::str::from_utf8(&d[2..2 + l]).ok()?);
        }
        let mut v = || {
            let (mut n, mut s) = (0u32, 0);
            while let Some(b) = d.get(p) {
                p += 1;
                n |= ((b & 127) as u32) << s;
                s += 7;
                if b & 128 == 0 {
                    break;
                }
            }
            n
        };
        let ne = v();
        let mut esp = vec![];
        for _ in 0..ne {
            esp.push((v() as u8, v(), v()));
        }
        c.espacios = esp;
        for r in &mut c.rangos {
            let n = v();
            let (mut ant, mut pc) = (0u32, 0i64);
            for _ in 0..n {
                let a = ant + v();
                let z = a + v();
                let k = v();
                let cid = pc + if k & 1 != 0 { -((k >> 1) as i64) } else { (k >> 1) as i64 };
                r.push((a, z, cid as u32));
                ant = z;
                pc = cid + (z - a) as i64;
            }
        }
        Some(c)
    }
    /// Lee un CMap de un flujo (los que van dentro del PDF y los `ToUnicode`).
    pub fn lee(d: &[u8], base: Option<Arc<CMap>>) -> CMap {
        let mut c = CMap { base, ..Default::default() };
        let mut lx = Lexer::new(d, 0);
        let mut pila: Vec<Obj> = vec![];
        let val = |s: &[u8]| s.iter().take(4).fold(0u32, |a, b| a << 8 | *b as u32);
        let uni = |s: &[u8]| -> u32 {
            match s.len() {
                0 => 0,
                1 => s[0] as u32,
                2 | 3 => (s[0] as u32) << 8 | s[1] as u32,
                _ => {
                    let (a, b) = ((s[0] as u32) << 8 | s[1] as u32, (s[2] as u32) << 8 | s[3] as u32);
                    if (0xD800..0xDC00).contains(&a) && (0xDC00..0xE000).contains(&b) {
                        0x10000 + ((a - 0xD800) << 10) + (b - 0xDC00)
                    } else {
                        a
                    }
                }
            }
        };
        // dos letras o más, si no son las dos mitades de una
        let varias = |s: &[u8]| -> Option<Box<str>> {
            if s.len() < 4 {
                return None;
            }
            let v: Vec<u16> = s.chunks_exact(2).take(16).map(|b| (b[0] as u16) << 8 | b[1] as u16).collect();
            let t: String = char::decode_utf16(v).flatten().filter(|c| *c != '\0').collect();
            (t.chars().count() > 1).then(|| t.into())
        };
        let mut total = 0usize;
        loop {
            match lx.next() {
                Tok::Eof => break,
                Tok::Key(w) => {
                    let s = |i: usize| pila.get(i).and_then(|o| o.as_str());
                    match w {
                        b"usecmap" => {
                            if let Some(n) = pila.last().and_then(|o| o.as_name()).and_then(|n| std::str::from_utf8(n).ok()) {
                                c.base = CMap::conocido(n).or(c.base);
                            }
                        }
                        b"def" => {
                            if pila.len() >= 2 && pila[pila.len() - 2].is_name("WMode") {
                                c.vertical = pila[pila.len() - 1].int() == Some(1);
                            }
                        }
                        b"endcodespacerange" => {
                            for k in (0..pila.len().saturating_sub(1)).step_by(2) {
                                if let (Some(a), Some(b)) = (s(k), s(k + 1)) {
                                    if (1..=4).contains(&a.len()) {
                                        c.espacios.push((a.len() as u8, val(a), val(b)));
                                    }
                                }
                            }
                        }
                        b"endcidrange" => {
                            for k in (0..pila.len().saturating_sub(2)).step_by(3) {
                                if let (Some(a), Some(b), Some(n)) = (s(k), s(k + 1), pila[k + 2].int()) {
                                    if (1..=4).contains(&a.len()) {
                                        c.rangos[a.len() - 1].push((val(a), val(b), n as u32));
                                    }
                                }
                            }
                        }
                        b"endnotdefrange" => {
                            for k in (0..pila.len().saturating_sub(2)).step_by(3) {
                                if let (Some(a), Some(b), Some(n)) = (s(k), s(k + 1), pila[k + 2].int()) {
                                    c.sin_letra.push((a.len() as u8, val(a), val(b), n as u32));
                                }
                            }
                        }
                        b"endnotdefchar" => {
                            for k in (0..pila.len().saturating_sub(1)).step_by(2) {
                                if let (Some(a), Some(n)) = (s(k), pila[k + 1].int()) {
                                    c.sin_letra.push((a.len() as u8, val(a), val(a), n as u32));
                                }
                            }
                        }
                        b"endcidchar" => {
                            for k in (0..pila.len().saturating_sub(1)).step_by(2) {
                                if let (Some(a), Some(n)) = (s(k), pila[k + 1].int()) {
                                    if (1..=4).contains(&a.len()) {
                                        c.rangos[a.len() - 1].push((val(a), val(a), n as u32));
                                    }
                                }
                            }
                        }
                        b"endbfchar" => {
                            for k in (0..pila.len().saturating_sub(1)).step_by(2) {
                                if let (Some(a), Some(b)) = (s(k), s(k + 1)) {
                                    c.uni.insert(val(a), uni(b));
                                    if let Some(t) = varias(b) {
                                        c.varias.insert(val(a), t);
                                    }
                                }
                            }
                        }
                        b"endbfrange" => {
                            for k in (0..pila.len().saturating_sub(2)).step_by(3) {
                                let (Some(a), Some(b)) = (s(k), s(k + 1)) else { continue };
                                let (a, b) = (val(a), val(b));
                                match &pila[k + 2] {
                                    Obj::Array(v) => {
                                        for (i, o) in v.iter().enumerate() {
                                            if let Some(u) = o.as_str() {
                                                c.uni.insert(a.wrapping_add(i as u32), uni(u));
                                                if let Some(t) = varias(u) {
                                                    c.varias.insert(a.wrapping_add(i as u32), t);
                                                }
                                            }
                                        }
                                    }
                                    o => {
                                        if let Some(u) = o.as_str() {
                                            if let Some(t) = varias(u) {
                                                // la que cambia es la última
                                                let mut c0: Vec<char> = t.chars().collect();
                                                let z = c0.pop().unwrap_or(' ') as u32;
                                                for i in 0..=b.saturating_sub(a).min(255) {
                                                    let fin = char::from_u32(z + i).unwrap_or(' ');
                                                    c.varias.insert(a + i, c0.iter().copied().chain([fin]).collect::<String>().into());
                                                }
                                            }
                                            let u = uni(u);
                                            total += b.saturating_sub(a) as usize;
                                            if total < 1 << 20 {
                                                for i in 0..=b.saturating_sub(a) {
                                                    c.uni.insert(a + i, u.wrapping_add(i));
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                    pila.clear();
                }
                t => {
                    if pila.len() < 1 << 20 {
                        pila.push(lx.object_from(t, 0));
                    }
                }
            }
        }
        c.indexa();
        for r in &mut c.rangos {
            // si se repiten, manda el último
            r.reverse();
            r.sort_by_key(|x| x.0);
        }
        c
    }
    fn indexa(&mut self) {
        if self.espacios.len() < 32 {
            return;
        }
        let mut t: [(Vec<(u32, u32)>, Vec<(u32, u32)>); 4] = Default::default();
        let mut co = [0u8; 256];
        for &(l, a, b) in &self.espacios {
            let k = 8 * (l as u32 - 1);
            for c in (a >> k & 255)..=(b >> k & 255) {
                let c = &mut co[c as usize];
                *c = if *c == 0 { l } else { l.min(*c) };
            }
            let t = &mut t[l as usize - 1];
            if a >> 8 == b >> 8 {
                if a <= b {
                    t.0.push((a, b));
                }
            } else {
                t.1.push((a, b));
            }
        }
        for t in &mut t {
            t.0.sort_unstable();
            // los que se tocan se juntan
            t.0.dedup_by(|b, a| {
                let junto = b.0 <= a.1;
                if junto {
                    a.1 = a.1.max(b.1);
                }
                junto
            });
            t.1.sort_unstable();
            t.1.dedup();
        }
        self.indice = Some(Box::new(t));
        self.cortos = Some(Box::new(co));
    }
    /// Hay CMaps que solo traen `usecmap` y lo que cambia: los espacios son los de la base.
    fn espacios(&self) -> &[(u8, u32, u32)] {
        if self.espacios.is_empty() {
            if let Some(b) = &self.base {
                return b.espacios();
            }
        }
        &self.espacios
    }
    /// Saca el siguiente código de `s`: su valor y los bytes que ocupa.
    #[inline]
    pub fn siguiente(&self, s: &[u8]) -> (u32, usize) {
        if self.identidad {
            return if s.len() >= 2 { ((s[0] as u32) << 8 | s[1] as u32, 2) } else { (s[0] as u32, s.len()) };
        }
        let esp = self.espacios();
        let mut m = self;
        while let (true, Some(b)) = (m.espacios.is_empty(), &m.base) {
            m = b;
        }
        let ind = m.indice.as_deref();
        let mut v = 0u32;
        for n in 1..=s.len().min(4) {
            v = v << 8 | s[n - 1] as u32;
            // cada byte tiene que caer en su rango
            let cae = |a: u32, b: u32| (0..n).all(|k| (a >> (8 * k) & 255) <= (v >> (8 * k) & 255) && (v >> (8 * k) & 255) <= (b >> (8 * k) & 255));
            let hay = match ind {
                Some(t) => {
                    let t = &t[n - 1];
                    let i = t.0.partition_point(|r| r.0 <= v);
                    i > 0 && v <= t.0[i - 1].1 || t.1.iter().any(|r| cae(r.0, r.1))
                }
                None => esp.iter().any(|(l, a, b)| *l as usize == n && cae(*a, *b)),
            };
            if hay {
                return (v, n);
            }
        }
        // no casa: se consume lo que mida el rango más corto cuyo primer byte cuadre, o el más corto
        if let Some(c) = m.cortos.as_ref().map(|c| c[s[0] as usize]).filter(|c| *c > 0) {
            let n = (c as usize).min(s.len());
            return (s[..n].iter().fold(0, |a, b| a << 8 | *b as u32), n);
        }
        let n = esp
            .iter()
            .filter(|(l, a, b)| {
                let k = 8 * (*l as u32 - 1);
                (a >> k & 255) <= s[0] as u32 && s[0] as u32 <= (b >> k & 255)
            })
            .map(|e| e.0)
            .min()
            .or(esp.iter().map(|e| e.0).min())
            .unwrap_or(if esp.is_empty() { 2 } else { 1 }) as usize;
        let n = n.min(s.len());
        (s[..n].iter().fold(0, |a, b| a << 8 | *b as u32), n)
    }
    /// CID de un código: el suyo o, si no tiene, el que le dé el /notdefrange (ISO 32000-1, 9.7.6.3).
    pub fn cid(&self, c: u32, n: usize) -> Option<u32> {
        self.cid_propio(c, n).or_else(|| {
            let mut m = Some(self);
            while let Some(x) = m {
                if let Some(r) = x.sin_letra.iter().rev().find(|r| r.0 as usize == n && r.1 <= c && c <= r.2) {
                    return Some(r.3);
                }
                m = x.base.as_deref();
            }
            None
        })
    }
    fn cid_propio(&self, c: u32, n: usize) -> Option<u32> {
        if self.identidad {
            return Some(c);
        }
        let r = &self.rangos[n.clamp(1, 4) - 1];
        let k = r.partition_point(|x| x.0 <= c);
        // los rangos se pueden solapar: se mira un poco hacia atrás
        for x in r[..k].iter().rev().take(8) {
            if c <= x.1 {
                return Some(x.2.wrapping_add(c - x.0));
            }
        }
        self.base.as_ref().and_then(|b| b.cid_propio(c, n))
    }
    /// Todas las parejas código → CID, para darles la vuelta.
    pub fn recorre(&self, f: &mut impl FnMut(usize, u32, u32)) {
        if let Some(b) = &self.base {
            b.recorre(f);
        }
        for (n, r) in self.rangos.iter().enumerate() {
            for &(a, z, c) in r {
                for i in 0..=z.saturating_sub(a).min(0xFFFF) {
                    f(n + 1, a + i, c + i);
                }
            }
        }
    }
}

/// CID → Unicode de una de las colecciones de Adobe, sacado del CMap Unicode → CID.
pub fn cid_a_unicode(orden: &str) -> Option<Arc<HashMap<u32, u32>>> {
    static HECHOS: OnceLock<Mutex<HashMap<&'static str, Arc<HashMap<u32, u32>>>>> = OnceLock::new();
    let n = match orden {
        "Japan1" => "UniJIS-UTF16-H",
        "GB1" => "UniGB-UTF16-H",
        "CNS1" => "UniCNS-UTF16-H",
        "Korea1" => "UniKS-UTF16-H",
        "KR" => "UniAKR-UTF16-H",
        _ => return None,
    };
    let h = HECHOS.get_or_init(Default::default);
    if let Some(m) = h.lock().unwrap().get(n) {
        return Some(m.clone());
    }
    let c = CMap::conocido(n)?;
    let mut m = HashMap::new();
    c.recorre(&mut |n, u, cid| {
        let u = if n == 4 { 0x10000 + (((u >> 16) & 0x3FF) << 10) + (u & 0x3FF) } else { u };
        // si hay varios, mejor el que no sea de compatibilidad
        m.entry(cid).and_modify(|x: &mut u32| if (0xF900..0xFB00).contains(x) || *x >= 0x2F800 || (0x2E80..0x2FE0).contains(x) { *x = u }).or_insert(u);
    });
    // las letras latinas de media anchura no salen en esos CMaps
    let media = match orden {
        "Japan1" => 231,
        "GB1" => 814,
        "CNS1" => 13648,
        "Korea1" => 8094,
        _ => 0,
    };
    if media > 0 {
        for i in 0..95 {
            m.entry(media + i).or_insert(0x20 + i);
        }
    }
    let m = Arc::new(m);
    h.lock().unwrap().insert(n, m.clone());
    Some(m)
}
