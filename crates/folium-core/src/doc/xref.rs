//! Las tablas de referencias cruzadas: dónde está cada objeto.
use super::*;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Ent {
    #[default]
    Nada,
    Libre,
    Off(u64, u16),
    En(u32, u32),
}

/// Los números de objeto altos van aparte, para que un «/Size 4000000000» no reserve memoria.
#[derive(Default)]
pub(super) struct Xref {
    v: Vec<Ent>,
    lejos: HashMap<u32, Ent>,
}
const CERCA: usize = 1 << 23;

impl Xref {
    pub(super) fn get(&self, n: u32) -> Ent {
        if (n as usize) < CERCA {
            self.v.get(n as usize).copied().unwrap_or_default()
        } else {
            self.lejos.get(&n).copied().unwrap_or_default()
        }
    }
    pub(super) fn set(&mut self, n: u32, e: Ent, pisa: bool) {
        let i = n as usize;
        if i < CERCA {
            if i >= self.v.len() {
                // crecer de golpe: los números suelen venir seguidos
                self.v.resize((i + 1).max(self.v.len() * 3 / 2).min(CERCA), Ent::Nada);
            }
            if pisa || self.v[i] == Ent::Nada {
                self.v[i] = e;
            }
        } else if pisa || !self.lejos.contains_key(&n) {
            self.lejos.insert(n, e);
        }
    }
    pub(super) fn todos(&self) -> impl Iterator<Item = (u32, Ent)> + '_ {
        self.v.iter().enumerate().map(|(i, e)| (i as u32, *e)).chain(self.lejos.iter().map(|(k, e)| (*k, *e)))
    }
}

impl Doc {
    pub(super) fn leer_xref(&self) -> Option<Dict> {
        let d = self.d();
        let cola = d.len().saturating_sub(4096);
        let p = cola + rfind(&d[cola..], b"startxref")?;
        let mut lx = Lexer::new(d, p + 9);
        let Tok::Int(mut off) = lx.next() else { return None };
        let mut vistos = HashSet::new();
        let mut trailer: Option<Dict> = None;
        let mut pendientes = vec![];
        loop {
            if off < 0 || !vistos.insert(off) {
                match pendientes.pop() {
                    Some(o) => {
                        off = o;
                        continue;
                    }
                    None => break,
                }
            }
            let t = match self.seccion(off as usize) {
                Some(t) => t,
                None if trailer.is_none() => return None,
                None => {
                    // una sección anterior rota: mejor reconstruir
                    return None;
                }
            };
            if let Some(p) = t.get("Prev").int() {
                pendientes.push(p);
            }
            if let Some(x) = t.get("XRefStm").int() {
                pendientes.push(x);
            }
            match &mut trailer {
                None => trailer = Some(t),
                Some(tr) => {
                    for (k, v) in t.iter() {
                        let k = String::from_utf8_lossy(k);
                        if !tr.has(&k) && matches!(&*k, "Root" | "Encrypt" | "ID" | "Info") {
                            tr.set(&k, v.clone());
                        }
                    }
                }
            }
            match pendientes.pop() {
                Some(o) => off = o,
                None => break,
            }
        }
        let t = trailer?;
        if t.get("Root").is_null() {
            return None;
        }
        Some(t)
    }
    fn seccion(&self, off: usize) -> Option<Dict> {
        let d = self.d();
        if off >= d.len() {
            return None;
        }
        let mut lx = Lexer::new(d, off);
        lx.skip_ws();
        if d[lx.p..].starts_with(b"xref") {
            lx.p += 4;
            self.tabla(&mut lx)
        } else {
            let Tok::Int(n) = lx.next() else { return None };
            let Tok::Int(g) = lx.next() else { return None };
            let Tok::Key(b"obj") = lx.next() else { return None };
            let o = self.objeto_en(&mut lx, (n as u32, g as u16), false);
            let s = o.as_stream()?;
            self.xref_stream(s)?;
            Some((*s.dict).clone())
        }
    }
    fn tabla(&self, lx: &mut Lexer) -> Option<Dict> {
        let d = lx.d;
        let mut x = self.xref.write().unwrap();
        loop {
            let p0 = {
                lx.skip_ws();
                lx.p
            };
            match lx.next() {
                Tok::Key(k) if k.starts_with(b"trailer") => {
                    lx.p = p0 + 7;
                    break;
                }
                Tok::Int(ini) => {
                    let Tok::Int(n) = lx.next() else { return None };
                    if ini < 0 || n < 0 {
                        return None;
                    }
                    let mut ini = ini as u64;
                    for i in 0..n as u64 {
                        lx.skip_ws();
                        let p = lx.p;
                        // lo normal: 20 bytes fijos
                        let (a, g, t, sig) = if p + 18 <= d.len() && d[p + 10] == b' ' && d[p + 16] == b' ' && d[p..p + 10].iter().all(|c| c.is_ascii_digit()) {
                            let a = d[p..p + 10].iter().fold(0u64, |a, c| a * 10 + (c - b'0') as u64);
                            let g = d[p + 11..p + 16].iter().fold(0u64, |a, c| a * 10 + c.wrapping_sub(b'0') as u64 % 10);
                            (a, g, d[p + 17], p + 18)
                        } else {
                            let Tok::Int(a) = lx.next() else {
                                lx.p = p;
                                break;
                            };
                            let Tok::Int(g) = lx.next() else {
                                lx.p = p;
                                break;
                            };
                            let Tok::Key(k) = lx.next() else {
                                lx.p = p;
                                break;
                            };
                            if k != b"n" && k != b"f" {
                                lx.p = p;
                                break;
                            }
                            (a.max(0) as u64, g.max(0) as u64, k[0], lx.p)
                        };
                        lx.p = sig;
                        // el fallo típico: la tabla empieza en 1 cuando la primera entrada es la 0
                        if i == 0 && ini == 1 && t == b'f' && g == 65535 && a == 0 {
                            ini = 0;
                        }
                        let num = ini + i;
                        if num > u32::MAX as u64 {
                            break;
                        }
                        let e = if t == b'n' { Ent::Off(a, g as u16) } else { Ent::Libre };
                        x.set(num as u32, e, false);
                    }
                }
                _ => return None,
            }
        }
        drop(x);
        match lx.object() {
            Obj::Dict(d) => Some((*d).clone()),
            _ => None,
        }
    }
    fn xref_stream(&self, s: &Arc<Stream>) -> Option<()> {
        let b = self.decodifica(s, false);
        let w: Vec<usize> = s.dict.get("W").as_array()?.iter().map(|o| o.int().unwrap_or(0).clamp(0, 8) as usize).collect();
        if w.len() < 3 {
            return None;
        }
        let size = s.dict.get("Size").int().unwrap_or(0);
        let idx: Vec<i64> = match s.dict.get("Index").as_array() {
            Some(a) => a.iter().map(|o| o.int().unwrap_or(0)).collect(),
            None => vec![0, size],
        };
        let n = w[0] + w[1] + w[2];
        if n == 0 {
            return None;
        }
        let campo = |r: &[u8]| r.iter().fold(0u64, |a, &c| a << 8 | c as u64);
        let mut it = b.chunks_exact(n);
        let mut x = self.xref.write().unwrap();
        for par in idx.chunks_exact(2) {
            for i in 0..par[1].max(0) {
                let Some(r) = it.next() else { return Some(()) };
                let t = if w[0] == 0 { 1 } else { campo(&r[..w[0]]) };
                let a = campo(&r[w[0]..w[0] + w[1]]);
                let g = campo(&r[w[0] + w[1]..n]);
                let num = par[0] + i;
                if !(0..=u32::MAX as i64).contains(&num) {
                    break;
                }
                let e = match t {
                    0 => Ent::Libre,
                    1 => Ent::Off(a, g as u16),
                    2 => Ent::En(a as u32, g as u32),
                    _ => continue,
                };
                x.set(num as u32, e, false);
            }
        }
        Some(())
    }
}
