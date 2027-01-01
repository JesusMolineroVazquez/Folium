//! Inflate (RFC 1950 y 1951). Si los datos están dañados, devuelve lo que haya salido.
const PRI: u32 = 11;
const PRI_D: u32 = 8;
/// Una entrada de las tablas. Un literal: la marca, `DOS` si detrás cabe otro, los dos bytes desde el bit 8 y los bits que gasta en los
/// ocho de abajo (y, si son dos, lo que gasta el primero desde el bit 24). Lo demás: el valor desde el bit 16, lo que mide el código
/// en los bits 8 a 11 y, abajo, los bits que gasta con los extra. `RARO` son las otras: una subtabla (en el valor, dónde empieza; en
/// lugar del código, cuántos bits mira), el fin o nada.
type E = u32;
const LIT: u32 = 1 << 31;
const DOS: u32 = 1 << 30;
const RARO: u32 = 1 << 15;
const SUB: u32 = RARO | 1 << 14;
const FIN: u32 = RARO | 1 << 13;
const MAL: u32 = RARO;

const BASE_L: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const EXTRA_L: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const BASE_D: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385,
    24577,
];
const EXTRA_D: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Construye la tabla de decodificación. `clase`: 0 longitudes de código, 1 literales y longitudes, 2 distancias.
fn tabla(largos: &[u8], pri: u32, clase: u8, t: &mut Vec<E>) -> bool {
    let mut cuenta = [0u32; 16];
    for &l in largos {
        cuenta[l as usize] += 1;
    }
    cuenta[0] = 0;
    let mut resto: i64 = 1;
    for i in 1..16 {
        resto = resto * 2 - cuenta[i] as i64;
        if resto < 0 {
            return false;
        }
    }
    let maxl = (1..16).rev().find(|&i| cuenta[i] > 0).unwrap_or(1) as u32;
    t.clear();
    t.resize(1 << pri, MAL | 1);
    let mut prim = [0u32; 16];
    let mut c = 0;
    for i in 1..16 {
        c = (c + cuenta[i - 1]) << 1;
        prim[i] = c;
    }
    for (s, &l) in largos.iter().enumerate() {
        if l == 0 {
            continue;
        }
        let l = l as u32;
        let cod = prim[l as usize];
        prim[l as usize] += 1;
        let rev = cod.reverse_bits() >> (32 - l);
        // sin lo que gasta
        let (ent, extra) = match clase {
            0 => ((s as u32) << 16, 0),
            1 => match s {
                0..=255 => (LIT | (s as u32) << 8, 0),
                256 => (FIN, 0),
                257..=285 => ((BASE_L[s - 257] as u32) << 16, EXTRA_L[s - 257] as u32),
                _ => (MAL, 0),
            },
            _ if s < 30 => ((BASE_D[s] as u32) << 16, EXTRA_D[s] as u32),
            _ => (MAL, 0),
        };
        let con = |l: u32| ent + if ent & (LIT | RARO) == 0 { l << 8 | (l + extra) } else { l };
        if l <= pri {
            let mut i = rev as usize;
            while i < 1 << pri {
                t[i] = con(l);
                i += 1 << l;
            }
        } else {
            let bajo = (rev & ((1 << pri) - 1)) as usize;
            let sb = maxl - pri;
            if t[bajo] & SUB != SUB || t[bajo] & LIT != 0 {
                let ini = t.len() as u32;
                t.resize(t.len() + (1 << sb), MAL | 1);
                t[bajo] = SUB | ini << 16 | sb << 8 | pri;
            }
            let ini = (t[bajo] >> 16) as usize;
            let mut i = (rev >> pri) as usize;
            while i < 1 << sb {
                t[ini + i] = con(l - pri);
                i += 1 << (l - pri);
            }
        }
    }
    true
}

/// Junta en una entrada los literales seguidos que caben en lo que se mira de una vez.
fn junta(t: &mut [E]) {
    for i in (0..1usize << PRI).rev() {
        // `t[i >> l]` con menos bits de los que hacen falta puede ser cualquier cosa, pero si su código cabe en los que hay, es ese
        let (a, l) = (t[i], t[i] & 255);
        let b = t[i >> l];
        if a & LIT != 0 && b & LIT != 0 {
            let k = b & 255;
            if l + k <= PRI {
                t[i] = LIT | DOS | l << 24 | (b & 0xFF00) << 8 | a & 0xFF00 | (l + k);
            }
        }
    }
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Estado {
    /// Se llegó al límite pedido: hay más.
    Sigue,
    Fin,
    Error,
}

#[derive(PartialEq)]
enum Fase {
    Cabecera,
    Crudo(usize),
    Bloque,
    Fin,
}

/// Llena el búfer hasta tener al menos 56 bits. Detrás del final hay ceros.
#[inline(always)]
fn recarga(d: &[u8], p: &mut usize, buf: &mut u64, nb: &mut u32) {
    let w = match d.get(*p..*p + 8) {
        Some(w) => u64::from_le_bytes(w.try_into().unwrap()),
        None => cola(d, *p),
    };
    *buf |= w << *nb;
    *p += (63 - *nb as usize) >> 3;
    *nb |= 56;
}
#[cold]
fn cola(d: &[u8], p: usize) -> u64 {
    let mut w = [0; 8];
    let r = &d[p.min(d.len())..];
    w[..r.len()].copy_from_slice(r);
    u64::from_le_bytes(w)
}

pub struct Inflater<'a> {
    d: &'a [u8],
    p: usize,
    buf: u64,
    nb: u32,
    ultimo: bool,
    fase: Fase,
    tl: Vec<E>,
    td: Vec<E>,
}

impl<'a> Inflater<'a> {
    /// `d` empieza en la cabecera zlib (o, si no la hay, directamente en el deflate).
    pub fn new(d: &'a [u8]) -> Self {
        let vale = |p: usize| p + 1 < d.len() && d[p] & 15 == 8 && d[p] >> 4 <= 7 && (d[p] as u32 * 256 + d[p + 1] as u32) % 31 == 0;
        let mut p = 0;
        if vale(0) {
            p = 2;
        } else {
            let q = d.iter().take(4).take_while(|c| matches!(c, b'\r' | b'\n' | b' ')).count();
            if q > 0 && vale(q) {
                p = q + 2;
            } else if d.len() > 2 && d[0] & 15 == 8 {
                p = 2;
            }
        }
        Self::crudo(d, p)
    }
    pub fn crudo(d: &'a [u8], p: usize) -> Self {
        Inflater { d, p, buf: 0, nb: 0, ultimo: false, fase: Fase::Cabecera, tl: vec![], td: vec![] }
    }
    /// ¿Se han gastado más bits de los que había?
    fn pasado(&self) -> bool {
        self.p * 8 - self.nb as usize > self.d.len() * 8
    }
    /// Bytes de la entrada que ya se han gastado, con la suma de comprobación del final.
    pub fn usados(&self) -> usize {
        self.p - (self.nb / 8) as usize + 4
    }
    fn llena(&mut self) {
        recarga(self.d, &mut self.p, &mut self.buf, &mut self.nb);
    }
    #[inline(always)]
    fn bits(&mut self, n: u32) -> Option<u32> {
        if self.nb < n {
            self.llena();
        }
        let v = self.buf as u32 & ((1u64 << n) - 1) as u32;
        self.buf >>= n;
        self.nb -= n;
        (!self.pasado()).then_some(v)
    }

    fn cabecera(&mut self) -> Option<()> {
        self.ultimo = self.bits(1)? == 1;
        match self.bits(2)? {
            0 => {
                let x = self.nb % 8;
                self.bits(x)?;
                let n = self.bits(16)?;
                let c = self.bits(16)?;
                if n != !c & 0xffff {
                    return None;
                }
                self.fase = Fase::Crudo(n as usize);
            }
            1 => {
                let mut l = [8u8; 288];
                l[144..256].fill(9);
                l[256..280].fill(7);
                tabla(&l, PRI, 1, &mut self.tl);
                junta(&mut self.tl);
                tabla(&[5; 32], PRI_D, 2, &mut self.td);
                self.fase = Fase::Bloque;
            }
            2 => {
                let nl = self.bits(5)? as usize + 257;
                let nd = self.bits(5)? as usize + 1;
                let nc = self.bits(4)? as usize + 4;
                const ORD: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut lc = [0u8; 19];
                for &o in &ORD[..nc] {
                    lc[o] = self.bits(3)? as u8;
                }
                let mut tc = vec![];
                if !tabla(&lc, 7, 0, &mut tc) {
                    return None;
                }
                let mut l = [0u8; 320];
                let mut i = 0;
                while i < nl + nd {
                    self.llena();
                    let x = tc[self.buf as usize & 127];
                    if x & RARO != 0 {
                        return None;
                    }
                    self.bits(x & 255)?;
                    let (v, n) = match x >> 16 {
                        16 => (if i == 0 { return None } else { l[i - 1] }, self.bits(2)? + 3),
                        17 => (0, self.bits(3)? + 3),
                        18 => (0, self.bits(7)? + 11),
                        v => (v as u8, 1),
                    };
                    let n = n as usize;
                    if i + n > nl + nd {
                        return None;
                    }
                    l[i..i + n].fill(v);
                    i += n;
                }
                if !tabla(&l[..nl], PRI, 1, &mut self.tl) || !tabla(&l[nl..nl + nd], PRI_D, 2, &mut self.td) {
                    return None;
                }
                junta(&mut self.tl);
                self.fase = Fase::Bloque;
            }
            _ => return None,
        }
        Some(())
    }

    /// Añade a `o` hasta llegar a `limite` bytes (puede pasarse un poco). `o` tiene que conservar los últimos 32 KB.
    pub fn sigue(&mut self, o: &mut Vec<u8>, limite: usize) -> Estado {
        loop {
            match self.fase {
                Fase::Fin => return Estado::Fin,
                Fase::Cabecera => {
                    if self.ultimo {
                        self.fase = Fase::Fin;
                        return Estado::Fin;
                    }
                    if self.cabecera().is_none() {
                        return Estado::Error;
                    }
                }
                Fase::Crudo(n) => {
                    let mut n = n;
                    // lo que ya está en el búfer de bits vuelve a la entrada
                    self.p -= (self.nb / 8) as usize;
                    self.nb = 0;
                    self.buf = 0;
                    let m = n.min(self.d.len() - self.p).min(limite.saturating_sub(o.len()));
                    o.extend_from_slice(&self.d[self.p..self.p + m]);
                    self.p += m;
                    n -= m;
                    if n == 0 {
                        self.fase = Fase::Cabecera;
                    } else {
                        self.fase = Fase::Crudo(n);
                        if self.p >= self.d.len() {
                            return Estado::Error;
                        }
                        return Estado::Sigue;
                    }
                }
                Fase::Bloque => match self.bloque(o, limite) {
                    Estado::Fin => self.fase = Fase::Cabecera,
                    x => return x,
                },
            }
            if o.len() >= limite && self.fase != Fase::Fin {
                if self.fase == Fase::Cabecera && self.ultimo {
                    continue;
                }
                return Estado::Sigue;
            }
        }
    }

    fn bloque(&mut self, o: &mut Vec<u8>, limite: usize) -> Estado {
        // mientras queden de sobra, no hay que mirar si los bits son de verdad
        self.tramo::<false>(o, limite).or_else(|| self.tramo::<true>(o, limite)).unwrap_or(Estado::Error)
    }
    /// Lo de `bloque`. Sin `FINAL`, no devuelve nada si se acerca el final de la entrada.
    #[inline(always)]
    fn tramo<const FINAL: bool>(&mut self, o: &mut Vec<u8>, limite: usize) -> Option<Estado> {
        const MARGEN: usize = 300;
        let d = self.d;
        let (mut p, mut buf, mut nb) = (self.p, self.buf, self.nb);
        let (Some((tl, sl)), Some((td, sd))) = (self.tl.split_first_chunk::<{ 1 << PRI }>(), self.td.split_first_chunk::<{ 1 << PRI_D }>()) else {
            return Some(Estado::Error);
        };
        let mut n = o.len();
        let mut tope = n;
        macro_rules! gasta {
            ($x:expr) => {
                buf >>= $x & 63;
                nb = nb.wrapping_sub($x & 255);
            };
        }
        macro_rules! pasado {
            ($de_mas:expr) => {
                FINAL && p * 8 - nb as usize > d.len() * 8 + $de_mas
            };
        }
        let mut x;
        macro_rules! mira {
            () => {
                recarga(d, &mut p, &mut buf, &mut nb);
                x = tl[buf as usize & ((1 << PRI) - 1)];
            };
        }
        mira!();
        let est = 'f: loop {
            if n >= limite {
                break Some(Estado::Sigue);
            }
            if !FINAL && p + 16 > d.len() {
                break None;
            }
            // de poco en poco: lo que sobra se quita al acabar el bloque, y ponerlo a cero cuesta
            if n + MARGEN > tope {
                tope = (n + 65536).min(limite.saturating_add(2 * MARGEN)).max(n + MARGEN);
                o.resize(tope, 0);
            }
            // tres veces uno o dos literales, y aún quedan bits para una longitud
            for _ in 0..3 {
                if x & LIT == 0 {
                    break;
                }
                gasta!(x);
                if pasado!(0) {
                    if x & DOS != 0 && !pasado!(((x & 255) - (x >> 24 & 15)) as usize) {
                        o[n] = (x >> 8) as u8;
                        n += 1;
                    }
                    break 'f Some(Estado::Error);
                }
                o[n..n + 2].copy_from_slice(&((x >> 8) as u16).to_le_bytes());
                n += 1 + (x >> 30 & 1) as usize;
                x = tl[buf as usize & ((1 << PRI) - 1)];
            }
            if x & LIT != 0 {
                mira!();
                continue;
            }
            if x & RARO != 0 {
                if x & SUB == SUB {
                    gasta!(PRI);
                    x = sl[((x >> 16) as usize - (1 << PRI)) + (buf as usize & ((1 << (x >> 8 & 15)) - 1))];
                    if x & LIT != 0 {
                        gasta!(x);
                        if pasado!(0) {
                            break Some(Estado::Error);
                        }
                        o[n] = (x >> 8) as u8;
                        n += 1;
                        mira!();
                        continue;
                    }
                }
                if x & RARO != 0 {
                    gasta!(x);
                    break Some(if x & FIN == FIN && !pasado!(0) { Estado::Fin } else { Estado::Error });
                }
            }
            // el valor y los bits extra, que van detrás del código
            let vale = |x: u32, buf: u64| (x >> 16) as usize + ((buf & ((1 << (x & 63)) - 1)) >> (x >> 8 & 15)) as usize;
            let largo = vale(x, buf);
            gasta!(x);
            recarga(d, &mut p, &mut buf, &mut nb);
            x = td[buf as usize & ((1 << PRI_D) - 1)];
            if x & RARO != 0 {
                if x & SUB == SUB {
                    gasta!(PRI_D);
                    x = sd[((x >> 16) as usize - (1 << PRI_D)) + (buf as usize & ((1 << (x >> 8 & 15)) - 1))];
                }
                if x & RARO != 0 {
                    break Some(Estado::Error);
                }
            }
            let dist = vale(x, buf);
            gasta!(x);
            if dist > n || pasado!(0) {
                break Some(Estado::Error);
            }
            // lo siguiente se va buscando mientras se copia
            mira!();
            let s = n - dist;
            if dist >= 16 {
                // de 16 en 16, pisando de más: hay margen. Casi siempre basta con dos, y así no hay que adivinar cuántas
                let w = &mut o[s..n + largo.max(16) + 16];
                let mut copia = |k: usize| {
                    let t: [u8; 16] = w[k..k + 16].try_into().unwrap();
                    w[dist + k..dist + k + 16].copy_from_slice(&t);
                };
                copia(0);
                copia(16);
                let mut k = 32;
                while k < largo {
                    copia(k);
                    k += 16;
                }
            } else if dist == 1 {
                let b = o[s];
                o[n..n + largo].fill(b);
            } else {
                for k in 0..largo {
                    o[n + k] = o[s + k];
                }
            }
            n += largo;
        };
        o.truncate(n);
        (self.p, self.buf, self.nb) = (p, buf, nb);
        est
    }
}

pub fn zlib(d: &[u8], tope: usize) -> Vec<u8> {
    let mut o = Vec::with_capacity((d.len() * 4).min(1 << 26).min(tope.saturating_add(600)));
    let mut inf = Inflater::new(d);
    if inf.sigue(&mut o, tope) == Estado::Error && o.is_empty() && d.len() > 2 {
        // quizá venga sin cabecera
        let mut inf = Inflater::crudo(d, 0);
        inf.sigue(&mut o, tope);
    }
    o.truncate(tope);
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fijo_y_crudo() {
        // «hola hola hola» comprimido con zlib
        let z = [0x78, 0xda, 0xcb, 0xc8, 0xcf, 0x49, 0x54, 0xc8, 0x80, 0x11, 0x0, 0x26, 0xfc, 0x5, 0x2d];
        assert_eq!(zlib(&z, 100), b"hola hola hola");
        let c = [0x78, 0x01, 0x01, 0x03, 0x00, 0xfc, 0xff, b'a', b'b', b'c'];
        assert_eq!(zlib(&c, 100), b"abc");
    }
    /// Repeticiones detrás de varios literales largos, en todas las posiciones de la recarga de bits: si la tabla se mira cuando no
    /// quedan bits para el código entero, se lee otra longitud o un fin de bloque que no está.
    #[test]
    fn repeticion_tras_literales_largos() {
        struct Bits(Vec<u8>, u32, u32);
        impl Bits {
            fn pon(&mut self, v: u32, k: u32) {
                self.1 |= v << self.2;
                self.2 += k;
                while self.2 >= 8 {
                    self.0.push(self.1 as u8);
                    self.1 >>= 8;
                    self.2 -= 8;
                }
            }
            /// Un código fijo, que va del bit más alto al más bajo.
            fn codigo(&mut self, c: u32, k: u32) {
                self.pon(c.reverse_bits() >> (32 - k), k);
            }
        }
        let mut x = 1u32;
        let mut azar = |n: u32| {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            (x >> 8) % n
        };
        for ronda in 0..40 {
            let mut z = Bits(vec![0x78, 0x01], 0, 0);
            let mut d: Vec<u8> = vec![];
            // un bloque con códigos propios: los bytes 0 a 15 y las repeticiones, de 5 bits; el fin, de 6; los demás bytes, de 10
            z.pon(0b101, 3);
            z.pon(8, 5);
            z.pon(0, 5);
            z.pon(14, 4);
            for l in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1] {
                z.pon(if matches!(l, 1 | 5 | 6 | 10) { 2 } else { 0 }, 3);
            }
            for i in 0..265 {
                z.codigo(if i < 16 || i > 256 { 1 } else if i == 256 { 2 } else { 3 }, 2);
            }
            z.codigo(0, 2); // una sola distancia, 1, de 1 bit
            for _ in 0..500 {
                for _ in 0..1 + azar(12) {
                    let v = azar(256);
                    d.push(v as u8);
                    if v < 16 {
                        z.codigo(v, 5);
                    } else {
                        z.codigo(784 + v - 16, 10);
                    }
                }
                // de 3 a 10 veces más el último byte
                let l = azar(8);
                z.codigo(16 + l, 5);
                z.codigo(0, 1);
                d.resize(d.len() + 3 + l as usize, d[d.len() - 1]);
            }
            z.codigo(48, 6);
            z.pon(0, 7);
            assert!(zlib(&z.0, d.len() + 10) == d, "ronda {ronda}");
        }
    }
}
