//! JBIG2 (ISO 14492) entero: regiones genéricas, de refinamiento, de texto y de semitono, con Huffman o aritmética.
use super::arith::{Cx, Mq};
use super::ccitt;
use std::collections::HashMap;
use std::sync::Arc;

type R<T> = Result<T, &'static str>;

#[derive(Clone, Debug, PartialEq)]
pub struct Bm {
    pub w: usize,
    pub h: usize,
    /// Un byte por píxel: 1 es negro.
    pub d: Vec<u8>,
}
const MAX_PX: usize = 1 << 28;
impl Bm {
    fn new(w: usize, h: usize, v: u8) -> R<Bm> {
        if w.saturating_mul(h) > MAX_PX {
            return Err("imagen JBIG2 desmesurada");
        }
        Ok(Bm { w, h, d: vec![v; w * h] })
    }
    #[inline(always)]
    fn px(&self, x: i64, y: i64) -> u8 {
        if x < 0 || y < 0 || x >= self.w as i64 || y >= self.h as i64 {
            0
        } else {
            self.d[y as usize * self.w + x as usize]
        }
    }
    /// Un bit por píxel. Con `inv`, 1 es blanco, como espera PDF.
    pub fn empaquetado(&self, inv: bool) -> Vec<u8> {
        let paso = self.w.div_ceil(8);
        let mut o = vec![0u8; paso * self.h];
        let x = inv as u8;
        for (f, s) in o.chunks_exact_mut(paso.max(1)).zip(self.d.chunks_exact(self.w.max(1))) {
            for (b, p) in f.iter_mut().zip(s.chunks(8)) {
                let mut v = 0;
                for (i, q) in p.iter().enumerate() {
                    v |= (q ^ x) << (7 - i);
                }
                *b = v;
            }
        }
        o
    }
    fn desde_bits(b: &[u8], w: usize, h: usize) -> R<Bm> {
        let mut o = Bm::new(w, h, 0)?;
        let paso = w.div_ceil(8);
        for y in 0..h {
            for x in 0..w {
                o.d[y * w + x] = b.get(y * paso + x / 8).map_or(0, |v| v >> (7 - x % 8) & 1);
            }
        }
        Ok(o)
    }
    fn pega(&mut self, s: &Bm, x: i64, y: i64, op: u8) {
        for sy in 0..s.h as i64 {
            let ty = y + sy;
            if ty < 0 || ty >= self.h as i64 {
                continue;
            }
            let x0 = x.max(0);
            let x1 = (x + s.w as i64).min(self.w as i64);
            if x0 >= x1 {
                continue;
            }
            let t = &mut self.d[ty as usize * self.w + x0 as usize..ty as usize * self.w + x1 as usize];
            let s = &s.d[sy as usize * s.w + (x0 - x) as usize..];
            for (a, b) in t.iter_mut().zip(s) {
                *a = match op {
                    0 => *a | b,
                    1 => *a & b,
                    2 => *a ^ b,
                    3 => 1 ^ *a ^ b,
                    _ => *b,
                };
            }
        }
    }
}

struct Lee<'a> {
    d: &'a [u8],
    p: usize,
}
impl<'a> Lee<'a> {
    fn u8(&mut self) -> R<u8> {
        self.p += 1;
        self.d.get(self.p - 1).copied().ok_or("JBIG2 cortado")
    }
    fn u16(&mut self) -> R<u16> {
        Ok((self.u8()? as u16) << 8 | self.u8()? as u16)
    }
    fn u32(&mut self) -> R<u32> {
        Ok((self.u16()? as u32) << 16 | self.u16()? as u32)
    }
    fn i8(&mut self) -> R<i64> {
        Ok(self.u8()? as i8 as i64)
    }
    fn resto(&self) -> &'a [u8] {
        self.d.get(self.p..).unwrap_or(&[])
    }
}

// ---- Huffman ----

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tipo {
    Normal,
    Bajo,
    Alto,
    Oob,
}
#[derive(Clone, Debug)]
struct Linea {
    bajo: i32,
    pref: u8,
    rango: u8,
    tipo: Tipo,
    cod: u32,
}
#[derive(Debug)]
struct Tabla(Vec<Linea>);
impl Tabla {
    fn new(mut v: Vec<Linea>) -> Tabla {
        let m = v.iter().map(|l| l.pref).max().unwrap_or(0) as usize;
        let mut cuenta = vec![0u32; m + 2];
        for l in &v {
            cuenta[l.pref as usize] += 1;
        }
        cuenta[0] = 0;
        let mut c = 0u32;
        for n in 1..=m {
            c = c.wrapping_add(cuenta[n - 1]) << 1;
            let mut k = c;
            for l in v.iter_mut().filter(|l| l.pref as usize == n) {
                l.cod = k;
                k = k.wrapping_add(1);
            }
        }
        v.retain(|l| l.pref > 0);
        v.sort_by_key(|l| l.pref);
        Tabla(v)
    }
    fn estandar(n: usize) -> Arc<Tabla> {
        // (bajo, prefijo, rango); el final: bajo infinito, alto infinito y OOB
        type F = (i32, u8, u8);
        let (n1, bajo, alto, oob): (&[F], Option<(i32, u8)>, Option<(i32, u8)>, Option<u8>) = match n {
            1 => (&[(0, 1, 4), (16, 2, 8), (272, 3, 16)], None, Some((65808, 3)), None),
            2 => (&[(0, 1, 0), (1, 2, 0), (2, 3, 0), (3, 4, 3), (11, 5, 6)], None, Some((75, 6)), Some(6)),
            3 => (&[(-256, 8, 8), (0, 1, 0), (1, 2, 0), (2, 3, 0), (3, 4, 3), (11, 5, 6)], Some((-257, 8)), Some((75, 7)), Some(6)),
            4 => (&[(1, 1, 0), (2, 2, 0), (3, 3, 0), (4, 4, 3), (12, 5, 6)], None, Some((76, 5)), None),
            5 => (&[(-255, 7, 8), (1, 1, 0), (2, 2, 0), (3, 3, 0), (4, 4, 3), (12, 5, 6)], Some((-256, 7)), Some((76, 6)), None),
            6 => (
                &[(-2048, 5, 10), (-1024, 4, 9), (-512, 4, 8), (-256, 4, 7), (-128, 5, 6), (-64, 5, 5), (-32, 4, 5), (0, 2, 7), (128, 3, 7), (256, 3, 8), (512, 4, 9), (1024, 4, 10)],
                Some((-2049, 6)),
                Some((2048, 6)),
                None,
            ),
            7 => (
                &[(-1024, 4, 9), (-512, 3, 8), (-256, 4, 7), (-128, 5, 6), (-64, 5, 5), (-32, 4, 5), (0, 4, 5), (32, 5, 5), (64, 5, 6), (128, 4, 7), (256, 3, 8), (512, 3, 9), (1024, 3, 10)],
                Some((-1025, 5)),
                Some((2048, 5)),
                None,
            ),
            8 => (
                &[(-15, 8, 3), (-7, 9, 1), (-5, 8, 1), (-3, 9, 0), (-2, 7, 0), (-1, 4, 0), (0, 2, 1), (2, 5, 0), (3, 6, 0), (4, 3, 4), (20, 6, 1), (22, 4, 4), (38, 4, 5), (70, 5, 6), (134, 5, 7), (262, 6, 7), (390, 7, 8), (646, 6, 10)],
                Some((-16, 9)),
                Some((1670, 9)),
                Some(2),
            ),
            9 => (
                &[(-31, 8, 4), (-15, 9, 2), (-11, 8, 2), (-7, 9, 1), (-5, 7, 1), (-3, 4, 1), (-1, 3, 1), (1, 3, 1), (3, 5, 1), (5, 6, 1), (7, 3, 5), (39, 6, 2), (43, 4, 5), (75, 4, 6), (139, 5, 7), (267, 5, 8), (523, 6, 8), (779, 7, 9), (1291, 6, 11)],
                Some((-32, 9)),
                Some((3339, 9)),
                Some(2),
            ),
            10 => (
                &[(-21, 7, 4), (-5, 8, 0), (-4, 7, 0), (-3, 5, 0), (-2, 2, 2), (2, 5, 0), (3, 6, 0), (4, 7, 0), (5, 8, 0), (6, 2, 6), (70, 5, 5), (102, 6, 5), (134, 6, 6), (198, 6, 7), (326, 6, 8), (582, 6, 9), (1094, 6, 10), (2118, 7, 11)],
                Some((-22, 8)),
                Some((4166, 8)),
                Some(2),
            ),
            11 => (
                &[(1, 1, 0), (2, 2, 1), (4, 4, 0), (5, 4, 1), (7, 5, 1), (9, 5, 2), (13, 6, 2), (17, 7, 2), (21, 7, 3), (29, 7, 4), (45, 7, 5), (77, 7, 6)],
                None,
                Some((141, 7)),
                None,
            ),
            12 => (
                &[(1, 1, 0), (2, 2, 0), (3, 3, 1), (5, 5, 0), (6, 5, 1), (8, 6, 1), (10, 7, 0), (11, 7, 1), (13, 7, 2), (17, 7, 3), (25, 7, 4), (41, 8, 5)],
                None,
                Some((73, 8)),
                None,
            ),
            13 => (
                &[(1, 1, 0), (2, 3, 0), (3, 4, 0), (4, 5, 0), (5, 4, 1), (7, 3, 3), (15, 6, 1), (17, 6, 2), (21, 6, 3), (29, 6, 4), (45, 6, 5), (77, 7, 6)],
                None,
                Some((141, 7)),
                None,
            ),
            14 => (&[(-2, 3, 0), (-1, 3, 0), (0, 1, 0), (1, 3, 0), (2, 3, 0)], None, None, None),
            _ => (
                &[(-24, 7, 4), (-8, 6, 2), (-4, 5, 1), (-2, 4, 0), (-1, 3, 0), (0, 1, 0), (1, 3, 0), (2, 4, 0), (3, 5, 1), (5, 6, 2), (9, 7, 4)],
                Some((-25, 7)),
                Some((25, 7)),
                None,
            ),
        };
        let mut v: Vec<Linea> = n1.iter().map(|&(b, p, r)| Linea { bajo: b, pref: p, rango: r, tipo: Tipo::Normal, cod: 0 }).collect();
        if let Some((b, p)) = bajo {
            v.push(Linea { bajo: b, pref: p, rango: 32, tipo: Tipo::Bajo, cod: 0 });
        }
        if let Some((b, p)) = alto {
            v.push(Linea { bajo: b, pref: p, rango: 32, tipo: Tipo::Alto, cod: 0 });
        }
        if let Some(p) = oob {
            v.push(Linea { bajo: 0, pref: p, rango: 0, tipo: Tipo::Oob, cod: 0 });
        }
        Arc::new(Tabla::new(v))
    }
}

struct Bits<'a> {
    d: &'a [u8],
    p: usize,
}
impl Bits<'_> {
    fn bit(&mut self) -> R<u32> {
        let b = *self.d.get(self.p >> 3).ok_or("JBIG2 cortado")?;
        let v = b >> (7 - (self.p & 7)) & 1;
        self.p += 1;
        Ok(v as u32)
    }
    fn bits(&mut self, n: u32) -> R<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            v = v << 1 | self.bit()?;
        }
        Ok(v)
    }
    fn alinea(&mut self) {
        self.p = self.p.next_multiple_of(8);
    }
    fn lee(&mut self, t: &Tabla) -> R<Option<i32>> {
        let mut c = 0u32;
        let mut n = 0u8;
        for l in &t.0 {
            while n < l.pref {
                c = c << 1 | self.bit()?;
                n += 1;
            }
            if c == l.cod {
                return Ok(match l.tipo {
                    Tipo::Oob => None,
                    Tipo::Bajo => Some(l.bajo.wrapping_sub(self.bits(32)? as i32)),
                    _ => Some(l.bajo.wrapping_add(self.bits(l.rango as u32)? as i32)),
                });
            }
        }
        Err("código Huffman desconocido")
    }
}

// ---- enteros aritméticos ----

#[derive(Clone)]
struct CtxInt([Cx; 512]);
impl CtxInt {
    fn new() -> Self {
        CtxInt([0; 512])
    }
    fn lee(&mut self, m: &mut Mq) -> Option<i32> {
        let mut prev = 1usize;
        let mut bit = |m: &mut Mq| {
            let b = m.bit(&mut self.0[prev]);
            prev = if prev < 256 { prev << 1 | b as usize } else { ((prev << 1 | b as usize) & 511) | 256 };
            b
        };
        let s = bit(m);
        let (n, base) = if bit(m) == 0 {
            (2, 0u32)
        } else if bit(m) == 0 {
            (4, 4)
        } else if bit(m) == 0 {
            (6, 20)
        } else if bit(m) == 0 {
            (8, 84)
        } else if bit(m) == 0 {
            (12, 340)
        } else {
            (32, 4436)
        };
        let mut v = 0u32;
        for _ in 0..n {
            v = v << 1 | bit(m);
        }
        let v = v.wrapping_add(base);
        if s == 0 {
            Some(v as i32)
        } else if v > 0 {
            Some((v as i32).wrapping_neg())
        } else {
            None
        }
    }
}
fn lee_iaid(cx: &mut [Cx], n: u32, m: &mut Mq) -> u32 {
    let mut prev = 1usize;
    for _ in 0..n {
        prev = prev << 1 | m.bit(&mut cx[prev]) as usize;
    }
    (prev - (1 << n)) as u32
}

// ---- región genérica ----

#[derive(Clone, Debug)]
struct Generica {
    w: usize,
    h: usize,
    plantilla: u8,
    tpgd: bool,
    ext: bool,
    at: Vec<(i64, i64)>,
}
fn at_defecto(t: u8) -> Vec<(i64, i64)> {
    match t {
        0 => vec![(3, -1), (-3, -1), (2, -2), (-2, -2)],
        1 => vec![(3, -1)],
        _ => vec![(2, -1)],
    }
}
/// Los píxeles del contexto, del bit 0 en adelante.
fn vecinos(g: &Generica) -> Vec<(i64, i64)> {
    let a = &g.at;
    match g.plantilla {
        0 if g.ext => vec![
            (-1, 0), (-2, 0), a[8], a[9], a[0], a[1], a[2], (0, -1), a[3], a[4], a[10], a[11], a[5], a[6], a[7], (1, -1),
        ],
        0 => vec![
            (-1, 0), (-2, 0), (-3, 0), (-4, 0), a[0], (2, -1), (1, -1), (0, -1), (-1, -1), (-2, -1), a[1], a[2], (1, -2), (0, -2), (-1, -2), a[3],
        ],
        1 => vec![(-1, 0), (-2, 0), (-3, 0), a[0], (2, -1), (1, -1), (0, -1), (-1, -1), (-2, -1), (2, -2), (1, -2), (0, -2), (-1, -2)],
        2 => vec![(-1, 0), (-2, 0), a[0], (1, -1), (0, -1), (-1, -1), (-2, -1), (1, -2), (0, -2), (-1, -2)],
        _ => vec![(-1, 0), (-2, 0), (-3, 0), (-4, 0), a[0], (1, -1), (0, -1), (-1, -1), (-2, -1), (-3, -1)],
    }
}
const CX_GEN: usize = 1 << 16;

fn generica(m: &mut Mq, cx: &mut [Cx], g: &Generica, salta: Option<&Bm>) -> R<Bm> {
    let mut b = Bm::new(g.w, g.h, 0)?;
    let v = vecinos(g);
    let cp = match g.plantilla {
        0 => 0x9B25,
        1 => 0x0795,
        2 => 0x00E5,
        _ => 0x0195,
    };
    let mut ltp = 0;
    let rapido = salta.is_none() && !g.ext && g.at == at_defecto(g.plantilla);
    let w = g.w;
    // con tres columnas de margen a cada lado, sin comprobar bordes
    let mut f: [Vec<u8>; 3] = std::array::from_fn(|_| vec![0u8; w + 8]);
    for y in 0..g.h {
        if g.tpgd {
            ltp ^= m.bit(&mut cx[cp]);
            if ltp == 1 {
                if y > 0 {
                    b.d.copy_within((y - 1) * w..y * w, y * w);
                }
                if rapido {
                    f.rotate_left(1);
                    let (a, c) = f.split_at_mut(2);
                    c[0].copy_from_slice(&a[1]);
                }
                continue;
            }
        }
        if m.agotado() {
            break;
        }
        if rapido {
            // f[0]: y-2, f[1]: y-1, f[2]: la actual; el píxel x está en x+4
            f.rotate_left(1);
            let [r2, r1, r0] = &mut f;
            r0.fill(0);
            let (mut a, mut c) = (0usize, 0usize);
            let mut d: usize;
            match g.plantilla {
                0 => {
                    // y-2: x-2..x+2 (5 bits); y-1: x-3..x+3 (7 bits); y: x-4..x-1
                    c = (r2[4] as usize) << 1 | r2[5] as usize;
                    d = (r1[4] as usize) << 2 | (r1[5] as usize) << 1 | r1[6] as usize;
                    for x in 0..w {
                        c = (c << 1 | r2[x + 6] as usize) & 31;
                        d = (d << 1 | r1[x + 7] as usize) & 127;
                        // el orden de los bits es el de `vecinos`
                        let i = a | (d & 1) << 4 | (d >> 1 & 31) << 5 | (d >> 6) << 10 | (c & 1) << 11 | (c >> 1 & 7) << 12 | (c >> 4) << 15;
                        let v = m.bit(&mut cx[i]) as usize;
                        r0[x + 4] = v as u8;
                        a = (a << 1 | v) & 15;
                    }
                }
                1 => {
                    c = (r2[4] as usize) << 1 | r2[5] as usize;
                    d = (r1[4] as usize) << 2 | (r1[5] as usize) << 1 | r1[6] as usize;
                    for x in 0..w {
                        c = (c << 1 | r2[x + 6] as usize) & 15;
                        d = (d << 1 | r1[x + 7] as usize) & 63;
                        let i = a | d << 3 | c << 9;
                        let v = m.bit(&mut cx[i]) as usize;
                        r0[x + 4] = v as u8;
                        a = (a << 1 | v) & 7;
                    }
                }
                2 => {
                    c = r2[4] as usize;
                    d = (r1[4] as usize) << 1 | r1[5] as usize;
                    for x in 0..w {
                        c = (c << 1 | r2[x + 5] as usize) & 7;
                        d = (d << 1 | r1[x + 6] as usize) & 31;
                        let i = a | d << 2 | c << 7;
                        let v = m.bit(&mut cx[i]) as usize;
                        r0[x + 4] = v as u8;
                        a = (a << 1 | v) & 3;
                    }
                }
                _ => {
                    d = (r1[4] as usize) << 1 | r1[5] as usize;
                    for x in 0..w {
                        d = (d << 1 | r1[x + 6] as usize) & 63;
                        let i = a | d << 4;
                        let v = m.bit(&mut cx[i]) as usize;
                        r0[x + 4] = v as u8;
                        a = (a << 1 | v) & 15;
                    }
                }
            }
            let _ = (a, c, d);
            b.d[y * w..(y + 1) * w].copy_from_slice(&r0[4..4 + w]);
            // lo de fuera por la derecha es blanco
            r0[4 + w..].fill(0);
            continue;
        }
        for x in 0..w {
            if salta.is_some_and(|s| s.px(x as i64, y as i64) == 1) {
                continue;
            }
            let mut i = 0;
            for (k, &(dx, dy)) in v.iter().enumerate() {
                i |= (b.px(x as i64 + dx, y as i64 + dy) as usize) << k;
            }
            b.d[y * w + x] = m.bit(&mut cx[i]) as u8;
        }
    }
    Ok(b)
}

fn refinamiento(m: &mut Mq, cx: &mut [Cx], w: usize, h: usize, t: u8, ref_: &Bm, dx: i64, dy: i64, tpgr: bool, at: &[(i64, i64)]) -> R<Bm> {
    let mut b = Bm::new(w, h, 0)?;
    let mut ltp = 0;
    for y in 0..h as i64 {
        if tpgr {
            ltp ^= m.bit(&mut cx[if t == 0 { 0x100 } else { 0x080 }]);
        }
        if m.agotado() {
            break;
        }
        for x in 0..w as i64 {
            let r = |a: i64, c: i64| ref_.px(x - dx + a, y - dy + c) as usize;
            if ltp == 1 {
                let v = r(0, 0);
                if (-1..=1).all(|c| (-1..=1).all(|a| r(a, c) == v)) {
                    b.d[y as usize * w + x as usize] = v as u8;
                    continue;
                }
            }
            let p = |a: i64, c: i64| b.px(x + a, y + c) as usize;
            let i = if t == 0 {
                p(-1, 0)
                    | p(1, -1) << 1
                    | p(0, -1) << 2
                    | p(at[0].0, at[0].1) << 3
                    | r(1, 1) << 4
                    | r(0, 1) << 5
                    | r(-1, 1) << 6
                    | r(1, 0) << 7
                    | r(0, 0) << 8
                    | r(-1, 0) << 9
                    | r(1, -1) << 10
                    | r(0, -1) << 11
                    | r(at[1].0, at[1].1) << 12
            } else {
                p(-1, 0) | p(1, -1) << 1 | p(0, -1) << 2 | p(-1, -1) << 3 | r(1, 1) << 4 | r(0, 1) << 5 | r(1, 0) << 6 | r(0, 0) << 7 | r(-1, 0) << 8 | r(0, -1) << 9
            };
            b.d[y as usize * w + x as usize] = m.bit(&mut cx[i]) as u8;
        }
    }
    Ok(b)
}

// ---- texto ----

struct Texto<'a> {
    huff: bool,
    refina: bool,
    w: usize,
    h: usize,
    n: u32,
    tira: i32,
    log_tira: u32,
    simbolos: &'a [Arc<Bm>],
    bits_id: u32,
    fondo: u8,
    op: u8,
    transp: bool,
    esquina: u8,
    ds_offset: i32,
    rt: u8,
    rat: Vec<(i64, i64)>,
    tablas: Option<TablasTexto>,
    ids: Option<Tabla>,
}
struct TablasTexto {
    fs: Arc<Tabla>,
    ds: Arc<Tabla>,
    dt: Arc<Tabla>,
    rdw: Arc<Tabla>,
    rdh: Arc<Tabla>,
    rdx: Arc<Tabla>,
    rdy: Arc<Tabla>,
    rsize: Arc<Tabla>,
}
struct CtxTexto {
    dt: CtxInt,
    fs: CtxInt,
    ds: CtxInt,
    it: CtxInt,
    ri: CtxInt,
    rdw: CtxInt,
    rdh: CtxInt,
    rdx: CtxInt,
    rdy: CtxInt,
    id: Vec<Cx>,
}
impl CtxTexto {
    fn new(bits: u32) -> R<Self> {
        if bits > 24 {
            return Err("demasiados símbolos");
        }
        let c = CtxInt::new;
        Ok(CtxTexto { dt: c(), fs: c(), ds: c(), it: c(), ri: c(), rdw: c(), rdh: c(), rdx: c(), rdy: c(), id: vec![0; 1 << (bits + 1)] })
    }
}
enum Fuente<'a, 'b> {
    H(&'b mut Bits<'a>),
    A(&'b mut Mq<'a>, &'b mut CtxTexto),
}

fn texto(t: &Texto, mut f: Fuente, gr: &mut [Cx]) -> R<Bm> {
    let mut b = Bm::new(t.w, t.h, t.fondo)?;
    macro_rules! lee {
        ($campo:ident) => {
            match &mut f {
                Fuente::H(h) => h.lee(&t.tablas.as_ref().unwrap().$campo)?,
                Fuente::A(m, c) => c.$campo.lee(m),
            }
        };
    }
    let mal = "texto JBIG2 dañado";
    let mut stript = (lee!(dt).ok_or(mal)? as i64) * -(t.tira as i64);
    let mut firsts = 0i64;
    let mut n = 0;
    while n < t.n {
        stript += lee!(dt).ok_or(mal)? as i64 * t.tira as i64;
        firsts += lee!(fs).ok_or(mal)? as i64;
        let mut curs = firsts;
        let mut primero = true;
        loop {
            if !primero {
                match lee!(ds) {
                    None => break,
                    Some(d) => curs += d as i64 + t.ds_offset as i64,
                }
            }
            primero = false;
            if n >= t.n {
                // sobra un símbolo: el fichero no pone el OOB final
                break;
            }
            let curt = if t.tira == 1 {
                0
            } else {
                match &mut f {
                    Fuente::H(h) => h.bits(t.log_tira)? as i64,
                    Fuente::A(m, c) => c.it.lee(m).ok_or(mal)? as i64,
                }
            };
            let ti = stript + curt;
            let id = match &mut f {
                Fuente::H(h) => h.lee(t.ids.as_ref().unwrap())?.ok_or(mal)? as u32,
                Fuente::A(m, c) => lee_iaid(&mut c.id, t.bits_id, m),
            };
            let s = t.simbolos.get(id as usize).ok_or("símbolo que no existe")?.clone();
            let ri = t.refina
                && match &mut f {
                    Fuente::H(h) => h.bit()? == 1,
                    Fuente::A(m, c) => c.ri.lee(m) == Some(1),
                };
            let s = if ri {
                let dw = lee!(rdw).ok_or(mal)?;
                let dh = lee!(rdh).ok_or(mal)?;
                let dx = lee!(rdx).ok_or(mal)?;
                let dy = lee!(rdy).ok_or(mal)?;
                let w = s.w as i64 + dw as i64;
                let h = s.h as i64 + dh as i64;
                if w < 0 || h < 0 || w > 1 << 20 || h > 1 << 20 {
                    return Err(mal);
                }
                let gx = (dw >> 1) as i64 + dx as i64;
                let gy = (dh >> 1) as i64 + dy as i64;
                let r = match &mut f {
                    Fuente::H(hb) => {
                        let z = hb.lee(&t.tablas.as_ref().unwrap().rsize)?.ok_or(mal)?.max(0) as usize;
                        hb.alinea();
                        let ini = (hb.p / 8).min(hb.d.len());
                        let fin = if z == 0 { hb.d.len() } else { (ini + z).min(hb.d.len()) };
                        let mut m = Mq::new(&hb.d[ini..fin]);
                        let r = refinamiento(&mut m, gr, w as usize, h as usize, t.rt, &s, gx, gy, false, &t.rat)?;
                        hb.p = (ini + z) * 8;
                        r
                    }
                    Fuente::A(m, _) => refinamiento(m, gr, w as usize, h as usize, t.rt, &s, gx, gy, false, &t.rat)?,
                };
                Arc::new(r)
            } else {
                s
            };
            let (w, h) = (s.w as i64, s.h as i64);
            // esquina: 0 abajo-izq, 1 arriba-izq, 2 abajo-der, 3 arriba-der
            if !t.transp && t.esquina > 1 {
                curs += w - 1;
            } else if t.transp && t.esquina & 1 == 0 {
                curs += h - 1;
            }
            let (x, y) = if !t.transp {
                match t.esquina {
                    1 => (curs, ti),
                    3 => (curs - w + 1, ti),
                    0 => (curs, ti - h + 1),
                    _ => (curs - w + 1, ti - h + 1),
                }
            } else {
                match t.esquina {
                    1 => (ti, curs),
                    3 => (ti - w + 1, curs),
                    0 => (ti, curs - h + 1),
                    _ => (ti - w + 1, curs - h + 1),
                }
            };
            b.pega(&s, x, y, t.op);
            if !t.transp && t.esquina <= 1 {
                curs += w - 1;
            } else if t.transp && t.esquina & 1 == 1 {
                curs += h - 1;
            }
            n += 1;
        }
    }
    Ok(b)
}

// ---- segmentos ----

struct Seg<'a> {
    num: u32,
    tipo: u8,
    refs: Vec<u32>,
    d: &'a [u8],
    sin_largo: bool,
}
struct DicSim {
    sim: Vec<Arc<Bm>>,
    gb: Option<(Vec<Cx>, u8, Vec<(i64, i64)>)>,
    gr: Option<Vec<Cx>>,
}
enum Hecho {
    Sim(Arc<DicSim>),
    Pat(Vec<Arc<Bm>>),
    Tab(Arc<Tabla>),
    Img(Bm),
}

struct Region {
    w: usize,
    h: usize,
    x: i64,
    y: i64,
    op: u8,
}
fn region(l: &mut Lee) -> R<Region> {
    let (w, h, x, y) = (l.u32()? as usize, l.u32()? as usize, l.u32()? as i32 as i64, l.u32()? as i32 as i64);
    let op = l.u8()? & 7;
    Ok(Region { w, h, x, y, op })
}

fn segmentos<'a>(d: &'a [u8], out: &mut Vec<Seg<'a>>) {
    let mut l = Lee { d, p: 0 };
    // con cabecera de fichero, aunque en PDF no toca
    let mut azar = false;
    if d.starts_with(&[0x97, 0x4a, 0x42, 0x32, 0x0d, 0x0a, 0x1a, 0x0a]) {
        l.p = 8;
        let f = l.u8().unwrap_or(0);
        azar = f & 1 == 0;
        if f & 2 == 0 {
            l.p += 4;
        }
    }
    let mut largos = vec![];
    let ini = out.len();
    while l.p < d.len() {
        let mut leer = || -> R<(Seg<'a>, usize)> {
            let num = l.u32()?;
            let fl = l.u8()?;
            let mut n = l.u8()? as usize;
            let mut cuantos = n >> 5;
            if cuantos == 7 {
                l.p -= 1;
                cuantos = (l.u32()? & 0x1fffffff) as usize;
                l.p += (cuantos + 1).div_ceil(8);
            }
            n = 0;
            let _ = n;
            if cuantos > d.len() {
                return Err("");
            }
            let mut refs = vec![];
            for _ in 0..cuantos {
                refs.push(if num <= 256 {
                    l.u8()? as u32
                } else if num <= 65536 {
                    l.u16()? as u32
                } else {
                    l.u32()?
                });
            }
            if fl & 0x40 != 0 {
                l.u32()?;
            } else {
                l.u8()?;
            }
            let largo = l.u32()?;
            Ok((Seg { num, tipo: fl & 63, refs, d: &[], sin_largo: largo == u32::MAX }, largo as usize))
        };
        let Ok((mut s, largo)) = leer() else { break };
        if azar {
            let fin = s.tipo == 51;
            largos.push(largo);
            out.push(s);
            if fin {
                break;
            }
            continue;
        }
        let resto = l.resto();
        let largo = if s.sin_largo { largo_desconocido(resto) } else { largo };
        s.d = &resto[..largo.min(resto.len())];
        l.p += largo.min(resto.len());
        out.push(s);
    }
    if azar {
        for (s, n) in out[ini..].iter_mut().zip(largos) {
            let resto = l.resto();
            let n = if s.sin_largo { largo_desconocido(resto) } else { n }.min(resto.len());
            s.d = &resto[..n];
            l.p += n;
        }
    }
}
/// Una región genérica sin longitud acaba en 00 00 (MMR) o FF AC, más cuatro bytes con las filas.
fn largo_desconocido(d: &[u8]) -> usize {
    if d.len() < 18 {
        return d.len();
    }
    let fin: [u8; 2] = if d[17] & 1 == 1 { [0, 0] } else { [0xff, 0xac] };
    match crate::obj::find(d, &fin, 18) {
        Some(i) => i + 6,
        None => d.len(),
    }
}

pub fn decode(d: &[u8], globales: Option<&[u8]>) -> Result<Bm, &'static str> {
    let mut segs = vec![];
    if let Some(g) = globales {
        segmentos(g, &mut segs);
    }
    segmentos(d, &mut segs);
    let mut pag: Option<Bm> = None;
    let mut sin_alto = false;
    let mut op_pag = 0u8;
    let mut puede_otro = false;
    let mut fondo = 0u8;
    let mut hechos: HashMap<u32, Hecho> = HashMap::new();
    for s in &segs {
        let r = (|| -> R<()> {
            match s.tipo {
                48 => {
                    let mut l = Lee { d: s.d, p: 0 };
                    let (w, h) = (l.u32()? as usize, l.u32()? as usize);
                    l.p += 8;
                    let f = l.u8()?;
                    let st = l.u16()?;
                    fondo = f >> 2 & 1;
                    op_pag = f >> 3 & 3;
                    puede_otro = f & 0x40 != 0;
                    sin_alto = h == 0xffffffff;
                    let h = if sin_alto { (st & 0x7fff) as usize } else { h };
                    pag = Some(Bm::new(w, h, fondo)?);
                }
                50 => {
                    let mut l = Lee { d: s.d, p: 0 };
                    let y = l.u32()? as usize + 1;
                    if let (true, Some(p)) = (sin_alto, &mut pag) {
                        if p.w.saturating_mul(y) <= MAX_PX && y > p.h {
                            p.d.resize(p.w * y, fondo);
                            p.h = y;
                        }
                    }
                }
                0 => {
                    let x = dic_simbolos(s, &hechos)?;
                    hechos.insert(s.num, Hecho::Sim(Arc::new(x)));
                }
                16 => {
                    let x = dic_patrones(s)?;
                    hechos.insert(s.num, Hecho::Pat(x));
                }
                53 => {
                    let x = tabla_propia(s)?;
                    hechos.insert(s.num, Hecho::Tab(Arc::new(x)));
                }
                4 | 6 | 7 | 20 | 22 | 23 | 36 | 38 | 39 | 40 | 42 | 43 => {
                    let (r, b) = match s.tipo {
                        4..=7 => region_texto(s, &hechos)?,
                        20..=23 => region_semitono(s, &hechos)?,
                        36..=39 => region_generica(s)?,
                        _ => region_refina(s, &hechos, pag.as_ref())?,
                    };
                    if matches!(s.tipo, 4 | 20 | 36 | 40) {
                        hechos.insert(s.num, Hecho::Img(b));
                    } else {
                        let p = pag.as_mut().ok_or("falta la página")?;
                        if sin_alto {
                            let y = (r.y.max(0) as usize).saturating_add(b.h);
                            if y > p.h && p.w.saturating_mul(y) <= MAX_PX {
                                p.d.resize(p.w * y, fondo);
                                p.h = y;
                            }
                        }
                        let _ = (op_pag, puede_otro);
                        p.pega(&b, r.x, r.y, r.op);
                    }
                }
                _ => {}
            }
            Ok(())
        })();
        if let Err(e) = r {
            if pag.is_none() {
                return Err(e);
            }
        }
    }
    pag.ok_or("JBIG2 sin página")
}

fn lee_at(l: &mut Lee, n: usize) -> R<Vec<(i64, i64)>> {
    (0..n).map(|_| Ok((l.i8()?, l.i8()?))).collect()
}

fn region_generica(s: &Seg) -> R<(Region, Bm)> {
    let mut l = Lee { d: s.d, p: 0 };
    let mut r = region(&mut l)?;
    let f = l.u8()?;
    if s.sin_largo && s.d.len() >= 4 {
        let c = &s.d[s.d.len() - 4..];
        r.h = r.h.min(u32::from_be_bytes(c.try_into().unwrap()) as usize);
    }
    if f & 1 == 1 {
        let paso = r.w.div_ceil(8);
        if paso.saturating_mul(r.h) > MAX_PX {
            return Err("imagen JBIG2 desmesurada");
        }
        let mut o = vec![0; paso * r.h];
        ccitt::mmr(l.resto(), r.w as u32, r.h as u32, &mut o, paso);
        let b = Bm::desde_bits(&o, r.w, r.h)?;
        return Ok((r, b));
    }
    let t = f >> 1 & 3;
    let ext = t == 0 && f & 0x10 != 0;
    let at = lee_at(&mut l, if ext { 12 } else if t == 0 { 4 } else { 1 })?;
    let g = Generica { w: r.w, h: r.h, plantilla: t, tpgd: f & 8 != 0, ext, at };
    let mut m = Mq::new(l.resto());
    let b = generica(&mut m, &mut vec![0; CX_GEN], &g, None)?;
    Ok((r, b))
}

fn region_refina(s: &Seg, h: &HashMap<u32, Hecho>, pag: Option<&Bm>) -> R<(Region, Bm)> {
    let mut l = Lee { d: s.d, p: 0 };
    let r = region(&mut l)?;
    let f = l.u8()?;
    let t = f & 1;
    let at = if t == 0 { lee_at(&mut l, 2)? } else { vec![] };
    let mut m = Mq::new(l.resto());
    let mut cx = vec![0; 1 << 13];
    let ref_ = s.refs.iter().rev().find_map(|n| match h.get(n) {
        Some(Hecho::Img(b)) => Some(b),
        _ => None,
    });
    let b = match ref_ {
        Some(b) => refinamiento(&mut m, &mut cx, r.w, r.h, t, b, 0, 0, f & 2 != 0, &at)?,
        None => refinamiento(&mut m, &mut cx, r.w, r.h, t, pag.ok_or("falta la página")?, -r.x, -r.y, f & 2 != 0, &at)?,
    };
    Ok((r, b))
}

fn dic_patrones(s: &Seg) -> R<Vec<Arc<Bm>>> {
    let mut l = Lee { d: s.d, p: 0 };
    let f = l.u8()?;
    let (w, h) = (l.u8()? as usize, l.u8()? as usize);
    let n = l.u32()? as usize + 1;
    let tw = n.saturating_mul(w);
    if tw.saturating_mul(h) > MAX_PX || w == 0 || h == 0 {
        return Err("patrones desmesurados");
    }
    let b = if f & 1 == 1 {
        let paso = tw.div_ceil(8);
        let mut o = vec![0; paso * h];
        ccitt::mmr(l.resto(), tw as u32, h as u32, &mut o, paso);
        Bm::desde_bits(&o, tw, h)?
    } else {
        let t = f >> 1 & 3;
        let mut at = at_defecto(t);
        at[0] = (-(w as i64), 0);
        let g = Generica { w: tw, h, plantilla: t, tpgd: false, ext: false, at };
        generica(&mut Mq::new(l.resto()), &mut vec![0; CX_GEN], &g, None)?
    };
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        let mut p = Bm::new(w, h, 0)?;
        for y in 0..h {
            p.d[y * w..(y + 1) * w].copy_from_slice(&b.d[y * tw + i * w..y * tw + (i + 1) * w]);
        }
        v.push(Arc::new(p));
    }
    Ok(v)
}

fn region_semitono(s: &Seg, hechos: &HashMap<u32, Hecho>) -> R<(Region, Bm)> {
    let mut l = Lee { d: s.d, p: 0 };
    let r = region(&mut l)?;
    let f = l.u8()?;
    let (gw, gh) = (l.u32()? as usize, l.u32()? as usize);
    let (gx, gy) = (l.u32()? as i32 as i64, l.u32()? as i32 as i64);
    let (rx, ry) = (l.u16()? as i64, l.u16()? as i64);
    let pats = s
        .refs
        .iter()
        .find_map(|n| match hechos.get(n) {
            Some(Hecho::Pat(p)) => Some(p),
            _ => None,
        })
        .ok_or("semitono sin patrones")?;
    let (pw, ph) = (pats[0].w as i64, pats[0].h as i64);
    let mmr = f & 1 == 1;
    let t = f >> 1 & 3;
    if gw.saturating_mul(gh) > MAX_PX / 8 {
        return Err("semitono desmesurado");
    }
    let mut b = Bm::new(r.w, r.h, f >> 7)?;
    let sitio = |m: i64, n: i64| ((gx + m * ry + n * rx) >> 8, (gy + m * rx - n * ry) >> 8);
    let salta = if f & 8 != 0 {
        let mut k = Bm::new(gw, gh, 0)?;
        for m in 0..gh {
            for n in 0..gw {
                let (x, y) = sitio(m as i64, n as i64);
                if x + pw <= 0 || x >= r.w as i64 || y + ph <= 0 || y >= r.h as i64 {
                    k.d[m * gw + n] = 1;
                }
            }
        }
        Some(k)
    } else {
        None
    };
    let bpp = if pats.len() <= 1 { 0 } else { usize::BITS - (pats.len() - 1).leading_zeros() };
    let mut at = at_defecto(t);
    at[0] = (if t <= 1 { 3 } else { 2 }, -1);
    let g = Generica { w: gw, h: gh, plantilla: t, tpgd: false, ext: false, at };
    let mut gris = vec![0u32; gw * gh];
    let mut prev: Option<Bm> = None;
    let datos = l.resto();
    let mut m = Mq::new(datos);
    let mut cx = vec![0; CX_GEN];
    let mut p = 0;
    for _ in 0..bpp {
        let mut pl = if mmr {
            let paso = gw.div_ceil(8);
            let mut o = vec![0; paso * gh];
            p += ccitt::mmr(datos.get(p..).unwrap_or(&[]), gw as u32, gh as u32, &mut o, paso);
            Bm::desde_bits(&o, gw, gh)?
        } else {
            generica(&mut m, &mut cx, &g, salta.as_ref())?
        };
        if let Some(q) = &prev {
            for (a, b) in pl.d.iter_mut().zip(&q.d) {
                *a ^= b;
            }
        }
        for (v, b) in gris.iter_mut().zip(&pl.d) {
            *v = *v << 1 | *b as u32;
        }
        prev = Some(pl);
    }
    for m in 0..gh {
        for n in 0..gw {
            let (x, y) = sitio(m as i64, n as i64);
            let i = (gris[m * gw + n] as usize).min(pats.len() - 1);
            b.pega(&pats[i], x, y, f >> 4 & 7);
        }
    }
    Ok((r, b))
}

fn tabla_propia(s: &Seg) -> R<Tabla> {
    let mut l = Lee { d: s.d, p: 0 };
    let f = l.u8()?;
    let (lo, hi) = (l.u32()? as i32, l.u32()? as i32);
    let (ps, rs) = ((f >> 1 & 7) as u32 + 1, (f >> 4 & 7) as u32 + 1);
    let mut b = Bits { d: l.resto(), p: 0 };
    let mut v = vec![];
    let mut c = lo as i64;
    while c < hi as i64 {
        let p = b.bits(ps)? as u8;
        let r = b.bits(rs)? as u8;
        v.push(Linea { bajo: c as i32, pref: p, rango: r, tipo: Tipo::Normal, cod: 0 });
        c += 1i64 << r.min(32);
        if v.len() > 1 << 16 {
            return Err("tabla desmesurada");
        }
    }
    v.push(Linea { bajo: lo.wrapping_sub(1), pref: b.bits(ps)? as u8, rango: 32, tipo: Tipo::Bajo, cod: 0 });
    v.push(Linea { bajo: c as i32, pref: b.bits(ps)? as u8, rango: 32, tipo: Tipo::Alto, cod: 0 });
    if f & 1 == 1 {
        v.push(Linea { bajo: 0, pref: b.bits(ps)? as u8, rango: 0, tipo: Tipo::Oob, cod: 0 });
    }
    Ok(Tabla::new(v))
}

/// Reparte las tablas que trae el fichero, en el orden en que se piden.
struct Propias<'a> {
    v: Vec<&'a Arc<Tabla>>,
    i: usize,
}
impl<'a> Propias<'a> {
    fn new(s: &Seg, h: &'a HashMap<u32, Hecho>) -> Self {
        let v = s
            .refs
            .iter()
            .filter_map(|n| match h.get(n) {
                Some(Hecho::Tab(t)) => Some(t),
                _ => None,
            })
            .collect();
        Propias { v, i: 0 }
    }
    fn elige(&mut self, sel: u16, est: &[usize]) -> R<Arc<Tabla>> {
        match est.get(sel as usize) {
            Some(&n) => Ok(Tabla::estandar(n)),
            None => {
                self.i += 1;
                self.v.get(self.i - 1).map(|t| (*t).clone()).ok_or("falta una tabla Huffman")
            }
        }
    }
}

fn simbolos_de(s: &Seg, h: &HashMap<u32, Hecho>) -> Vec<Arc<Bm>> {
    let mut v = vec![];
    for n in &s.refs {
        if let Some(Hecho::Sim(d)) = h.get(n) {
            v.extend(d.sim.iter().cloned());
        }
    }
    v
}
fn bits_para(n: usize) -> u32 {
    if n <= 1 {
        0
    } else {
        usize::BITS - (n - 1).leading_zeros()
    }
}

fn region_texto(s: &Seg, hechos: &HashMap<u32, Hecho>) -> R<(Region, Bm)> {
    let mut l = Lee { d: s.d, p: 0 };
    let r = region(&mut l)?;
    let f = l.u16()?;
    let huff = f & 1 == 1;
    let refina = f & 2 != 0;
    let fh = if huff { l.u16()? } else { 0 };
    let rt = (f >> 15) as u8;
    let rat = if refina && rt == 0 { lee_at(&mut l, 2)? } else { vec![] };
    let n = l.u32()?;
    let sim = simbolos_de(s, hechos);
    let mut pr = Propias::new(s, hechos);
    let tablas = if huff {
        Some(TablasTexto {
            fs: pr.elige(fh & 3, &[6, 7])?,
            ds: pr.elige(fh >> 2 & 3, &[8, 9, 10])?,
            dt: pr.elige(fh >> 4 & 3, &[11, 12, 13])?,
            rdw: pr.elige(fh >> 6 & 3, &[14, 15])?,
            rdh: pr.elige(fh >> 8 & 3, &[14, 15])?,
            rdx: pr.elige(fh >> 10 & 3, &[14, 15])?,
            rdy: pr.elige(fh >> 12 & 3, &[14, 15])?,
            rsize: pr.elige(fh >> 14 & 1, &[1])?,
        })
    } else {
        None
    };
    let mut bits = Bits { d: l.resto(), p: 0 };
    let ids = if huff { Some(tabla_ids(&mut bits, sim.len())?) } else { None };
    let mut dso = (f >> 10 & 31) as i32;
    if dso > 15 {
        dso -= 32;
    }
    let t = Texto {
        huff,
        refina,
        w: r.w,
        h: r.h,
        n,
        tira: 1 << (f >> 2 & 3),
        log_tira: (f >> 2 & 3) as u32,
        simbolos: &sim,
        bits_id: bits_para(sim.len()),
        fondo: (f >> 9 & 1) as u8,
        op: (f >> 7 & 3) as u8,
        transp: f & 0x40 != 0,
        esquina: (f >> 4 & 3) as u8,
        ds_offset: dso,
        rt,
        rat,
        tablas,
        ids,
    };
    let mut gr = vec![0; 1 << 13];
    let b = if t.huff {
        texto(&t, Fuente::H(&mut bits), &mut gr)?
    } else {
        let mut m = Mq::new(l.resto());
        let mut c = CtxTexto::new(t.bits_id)?;
        texto(&t, Fuente::A(&mut m, &mut c), &mut gr)?
    };
    Ok((r, b))
}

/// Los códigos de los símbolos van con longitudes comprimidas (7.4.3.1.7).
fn tabla_ids(b: &mut Bits, n: usize) -> R<Tabla> {
    let mut v = vec![];
    for i in 0..35 {
        v.push(Linea { bajo: i, pref: b.bits(4)? as u8, rango: 0, tipo: Tipo::Normal, cod: 0 });
    }
    let t = Tabla::new(v);
    let mut largos: Vec<u8> = vec![];
    while largos.len() < n {
        let c = b.lee(&t)?.ok_or("")?;
        let (x, k) = match c {
            32 => (*largos.last().ok_or("longitudes mal")?, b.bits(2)? + 3),
            33 => (0, b.bits(3)? + 3),
            34 => (0, b.bits(7)? + 11),
            c => (c as u8, 1),
        };
        for _ in 0..k {
            largos.push(x);
        }
    }
    largos.truncate(n);
    b.alinea();
    Ok(Tabla::new(largos.iter().enumerate().map(|(i, &p)| Linea { bajo: i as i32, pref: p, rango: 0, tipo: Tipo::Normal, cod: 0 }).collect()))
}

fn dic_simbolos(s: &Seg, hechos: &HashMap<u32, Hecho>) -> R<DicSim> {
    let mal = "diccionario JBIG2 dañado";
    let mut l = Lee { d: s.d, p: 0 };
    let f = l.u16()?;
    let huff = f & 1 == 1;
    let refagg = f & 2 != 0;
    let t = (f >> 10 & 3) as u8;
    let rt = (f >> 12 & 1) as u8;
    let mut at = if huff { vec![] } else { lee_at(&mut l, if t == 0 { 4 } else { 1 })? };
    let rat = if refagg && rt == 0 { lee_at(&mut l, 2)? } else { vec![] };
    let nex = l.u32()? as usize;
    let nnew = l.u32()? as usize;
    let mut sim = simbolos_de(s, hechos);
    let nin = sim.len();
    if nnew > s.d.len().saturating_mul(64) + 64 {
        return Err("demasiados símbolos");
    }
    let mut pr = Propias::new(s, hechos);
    let tab = if huff {
        Some((pr.elige(f >> 2 & 3, &[4, 5])?, pr.elige(f >> 4 & 3, &[2, 3])?, pr.elige(f >> 6 & 1, &[1])?, pr.elige(f >> 7 & 1, &[1])?))
    } else {
        None
    };
    let mut gb = vec![0; if huff { 0 } else { CX_GEN }];
    let mut gr = vec![0; if refagg { 1 << 13 } else { 0 }];
    if f & 0x100 != 0 {
        // contextos heredados del último diccionario al que se refiere
        let d = s.refs.iter().rev().find_map(|n| match hechos.get(n) {
            Some(Hecho::Sim(d)) => Some(d),
            _ => None,
        });
        if let Some(d) = d {
            if let (Some((c, t2, a2)), false) = (&d.gb, huff) {
                if *t2 == t {
                    gb = c.clone();
                    at = a2.clone();
                }
            }
            if let (Some(c), true) = (&d.gr, refagg) {
                gr = c.clone();
            }
        }
    }
    let datos = l.resto();
    let mut bits = Bits { d: datos, p: 0 };
    let mut mq = Mq::new(datos);
    let idb = if huff { bits_para(nin + nnew).max(1) } else { bits_para(nin + nnew) };
    let mut ct = CtxTexto::new(idb)?;
    let (mut iadh, mut iadw, mut iaex, mut iaai) = (CtxInt::new(), CtxInt::new(), CtxInt::new(), CtxInt::new());
    let mut alto = 0i64;
    let mut area = 0usize;
    while sim.len() < nin + nnew {
        let dh = match &tab {
            Some(t) => bits.lee(&t.0)?,
            None => iadh.lee(&mut mq),
        }
        .ok_or(mal)?;
        alto += dh as i64;
        let mut ancho = 0i64;
        let mut total = 0i64;
        let mut anchos = vec![];
        if !(0..=1 << 20).contains(&alto) {
            return Err(mal);
        }
        loop {
            let dw = match &tab {
                Some(t) => bits.lee(&t.1)?,
                None => iadw.lee(&mut mq),
            };
            let Some(dw) = dw else { break };
            if sim.len() + anchos.len() >= nin + nnew {
                break;
            }
            ancho += dw as i64;
            total += ancho;
            if !(0..=1 << 20).contains(&ancho) {
                return Err(mal);
            }
            let (w, h) = (ancho as usize, alto as usize);
            area = area.saturating_add(w * h);
            if area > MAX_PX {
                return Err("símbolos desmesurados");
            }
            if huff && !refagg {
                anchos.push(w);
                continue;
            }
            let b = if !refagg {
                let g = Generica { w, h, plantilla: t, tpgd: false, ext: false, at: at.clone() };
                generica(&mut mq, &mut gb, &g, None)?
            } else {
                let n = match &tab {
                    Some(t) => bits.lee(&t.3)?,
                    None => iaai.lee(&mut mq),
                }
                .ok_or(mal)?;
                if n == 1 {
                    // un solo símbolo refinado
                    if huff {
                        let id = bits.bits(idb)? as usize;
                        let t15 = Tabla::estandar(15);
                        let dx = bits.lee(&t15)?.ok_or(mal)? as i64;
                        let dy = bits.lee(&t15)?.ok_or(mal)? as i64;
                        let z = bits.lee(&Tabla::estandar(1))?.ok_or(mal)?.max(0) as usize;
                        bits.alinea();
                        let ini = (bits.p / 8).min(datos.len());
                        let fin = if z == 0 { datos.len() } else { (ini + z).min(datos.len()) };
                        let mut m = Mq::new(&datos[ini..fin]);
                        let b = refinamiento(&mut m, &mut gr, w, h, rt, sim.get(id).ok_or(mal)?, dx, dy, false, &rat)?;
                        bits.p = (ini + z) * 8;
                        b
                    } else {
                        let id = lee_iaid(&mut ct.id, idb, &mut mq) as usize;
                        let dx = ct.rdx.lee(&mut mq).ok_or(mal)? as i64;
                        let dy = ct.rdy.lee(&mut mq).ok_or(mal)? as i64;
                        refinamiento(&mut mq, &mut gr, w, h, rt, sim.get(id).ok_or(mal)?, dx, dy, false, &rat)?
                    }
                } else {
                    let tx = Texto {
                        huff,
                        refina: true,
                        w,
                        h,
                        n: n.max(0) as u32,
                        tira: 1,
                        log_tira: 0,
                        simbolos: &sim,
                        bits_id: idb,
                        fondo: 0,
                        op: 0,
                        transp: false,
                        esquina: 1,
                        ds_offset: 0,
                        rt,
                        rat: rat.clone(),
                        tablas: huff.then(|| TablasTexto {
                            fs: Tabla::estandar(6),
                            ds: Tabla::estandar(8),
                            dt: Tabla::estandar(11),
                            rdw: Tabla::estandar(15),
                            rdh: Tabla::estandar(15),
                            rdx: Tabla::estandar(15),
                            rdy: Tabla::estandar(15),
                            rsize: Tabla::estandar(1),
                        }),
                        ids: huff.then(|| {
                            let v = (0..(nin + nnew) as i32).map(|i| Linea { bajo: i, pref: idb as u8, rango: 0, tipo: Tipo::Normal, cod: 0 });
                            Tabla::new(v.collect())
                        }),
                    };
                    if huff {
                        texto(&tx, Fuente::H(&mut bits), &mut gr)?
                    } else {
                        texto(&tx, Fuente::A(&mut mq, &mut ct), &mut gr)?
                    }
                }
            };
            sim.push(Arc::new(b));
        }
        if huff && !refagg {
            let z = bits.lee(&tab.as_ref().unwrap().2)?.ok_or(mal)?.max(0) as usize;
            bits.alinea();
            let ini = (bits.p / 8).min(datos.len());
            let (tw, h) = (total as usize, alto as usize);
            let paso = tw.div_ceil(8);
            if paso.saturating_mul(h) > MAX_PX {
                return Err("símbolos desmesurados");
            }
            let col = if z == 0 {
                let n = paso * h;
                let b = Bm::desde_bits(&datos[ini..(ini + n).min(datos.len())], tw, h)?;
                bits.p = (ini + n) * 8;
                b
            } else {
                let mut o = vec![0; paso * h];
                ccitt::mmr(&datos[ini..(ini + z).min(datos.len())], tw as u32, h as u32, &mut o, paso);
                bits.p = (ini + z) * 8;
                Bm::desde_bits(&o, tw, h)?
            };
            let mut x = 0;
            for w in anchos {
                let mut b = Bm::new(w, h, 0)?;
                for y in 0..h {
                    b.d[y * w..(y + 1) * w].copy_from_slice(&col.d[y * tw + x..y * tw + x + w]);
                }
                x += w;
                sim.push(Arc::new(b));
            }
        }
        if mq.agotado() && !huff {
            return Err(mal);
        }
    }
    // qué símbolos se exportan, por carreras
    let mut ex = Vec::with_capacity(nex.min(sim.len()));
    let mut i = 0;
    let mut si = false;
    let t1 = Tabla::estandar(1);
    let mut ceros = 0;
    while i < sim.len() {
        let n = if huff { bits.lee(&t1)? } else { iaex.lee(&mut mq) }.ok_or(mal)?.max(0) as usize;
        ceros = if n == 0 { ceros + 1 } else { 0 };
        if i + n > sim.len() || ceros > 4 {
            return Err(mal);
        }
        if si {
            ex.extend(sim[i..i + n].iter().cloned());
        }
        i += n;
        si = !si;
    }
    let guarda = f & 0x200 != 0;
    Ok(DicSim { sim: ex, gb: (guarda && !huff).then_some((gb, t, at)), gr: (guarda && refagg).then_some(gr) })
}
