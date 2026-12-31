//! CCITT grupos 3 y 4 (T.4 y T.6). También lo usa JBIG2 para sus regiones MMR.
use super::Params;
use std::sync::OnceLock;

// (código en texto, longitud de la carrera)
const BLANCAS: &[(&str, u16)] = &[
    ("00110101", 0), ("000111", 1), ("0111", 2), ("1000", 3), ("1011", 4), ("1100", 5), ("1110", 6), ("1111", 7), ("10011", 8),
    ("10100", 9), ("00111", 10), ("01000", 11), ("001000", 12), ("000011", 13), ("110100", 14), ("110101", 15), ("101010", 16),
    ("101011", 17), ("0100111", 18), ("0001100", 19), ("0001000", 20), ("0010111", 21), ("0000011", 22), ("0000100", 23),
    ("0101000", 24), ("0101011", 25), ("0010011", 26), ("0100100", 27), ("0011000", 28), ("00000010", 29), ("00000011", 30),
    ("00011010", 31), ("00011011", 32), ("00010010", 33), ("00010011", 34), ("00010100", 35), ("00010101", 36), ("00010110", 37),
    ("00010111", 38), ("00101000", 39), ("00101001", 40), ("00101010", 41), ("00101011", 42), ("00101100", 43), ("00101101", 44),
    ("00000100", 45), ("00000101", 46), ("00001010", 47), ("00001011", 48), ("01010010", 49), ("01010011", 50), ("01010100", 51),
    ("01010101", 52), ("00100100", 53), ("00100101", 54), ("01011000", 55), ("01011001", 56), ("01011010", 57), ("01011011", 58),
    ("01001010", 59), ("01001011", 60), ("00110010", 61), ("00110011", 62), ("00110100", 63), ("11011", 64), ("10010", 128),
    ("010111", 192), ("0110111", 256), ("00110110", 320), ("00110111", 384), ("01100100", 448), ("01100101", 512), ("01101000", 576),
    ("01100111", 640), ("011001100", 704), ("011001101", 768), ("011010010", 832), ("011010011", 896), ("011010100", 960),
    ("011010101", 1024), ("011010110", 1088), ("011010111", 1152), ("011011000", 1216), ("011011001", 1280), ("011011010", 1344),
    ("011011011", 1408), ("010011000", 1472), ("010011001", 1536), ("010011010", 1600), ("011000", 1664), ("010011011", 1728),
];
const NEGRAS: &[(&str, u16)] = &[
    ("0000110111", 0), ("010", 1), ("11", 2), ("10", 3), ("011", 4), ("0011", 5), ("0010", 6), ("00011", 7), ("000101", 8),
    ("000100", 9), ("0000100", 10), ("0000101", 11), ("0000111", 12), ("00000100", 13), ("00000111", 14), ("000011000", 15),
    ("0000010111", 16), ("0000011000", 17), ("0000001000", 18), ("00001100111", 19), ("00001101000", 20), ("00001101100", 21),
    ("00000110111", 22), ("00000101000", 23), ("00000010111", 24), ("00000011000", 25), ("000011001010", 26), ("000011001011", 27),
    ("000011001100", 28), ("000011001101", 29), ("000001101000", 30), ("000001101001", 31), ("000001101010", 32), ("000001101011", 33),
    ("000011010010", 34), ("000011010011", 35), ("000011010100", 36), ("000011010101", 37), ("000011010110", 38), ("000011010111", 39),
    ("000001101100", 40), ("000001101101", 41), ("000011011010", 42), ("000011011011", 43), ("000001010100", 44), ("000001010101", 45),
    ("000001010110", 46), ("000001010111", 47), ("000001100100", 48), ("000001100101", 49), ("000001010010", 50), ("000001010011", 51),
    ("000000100100", 52), ("000000110111", 53), ("000000111000", 54), ("000000100111", 55), ("000000101000", 56), ("000001011000", 57),
    ("000001011001", 58), ("000000101011", 59), ("000000101100", 60), ("000001011010", 61), ("000001100110", 62), ("000001100111", 63),
    ("0000001111", 64), ("000011001000", 128), ("000011001001", 192), ("000001011011", 256), ("000000110011", 320), ("000000110100", 384),
    ("000000110101", 448), ("0000001101100", 512), ("0000001101101", 576), ("0000001001010", 640), ("0000001001011", 704),
    ("0000001001100", 768), ("0000001001101", 832), ("0000001110010", 896), ("0000001110011", 960), ("0000001110100", 1024),
    ("0000001110101", 1088), ("0000001110110", 1152), ("0000001110111", 1216), ("0000001010010", 1280), ("0000001010011", 1344),
    ("0000001010100", 1408), ("0000001010101", 1472), ("0000001011010", 1536), ("0000001011011", 1600), ("0000001100100", 1664),
    ("0000001100101", 1728),
];
const COMUNES: &[(&str, u16)] = &[
    ("00000001000", 1792), ("00000001100", 1856), ("00000001101", 1920), ("000000010010", 1984), ("000000010011", 2048),
    ("000000010100", 2112), ("000000010101", 2176), ("000000010110", 2240), ("000000010111", 2304), ("000000011100", 2368),
    ("000000011101", 2432), ("000000011110", 2496), ("000000011111", 2560),
];

/// Índice: 13 bits. Valor: carrera << 4 | bits; 0 si no hay código.
fn tablas() -> &'static [Vec<u16>; 2] {
    static T: OnceLock<[Vec<u16>; 2]> = OnceLock::new();
    T.get_or_init(|| {
        let hacer = |c: &[(&str, u16)]| {
            let mut t = vec![0u16; 1 << 13];
            for (s, r) in c.iter().chain(COMUNES) {
                let l = s.len();
                let v = usize::from_str_radix(s, 2).unwrap() << (13 - l);
                for x in &mut t[v..v + (1 << (13 - l))] {
                    *x = r << 4 | l as u16;
                }
            }
            t
        };
        [hacer(BLANCAS), hacer(NEGRAS)]
    })
}

pub struct Bits<'a> {
    pub d: &'a [u8],
    pub p: usize, // en bits
}
impl Bits<'_> {
    #[inline]
    fn ver(&self, n: usize) -> u32 {
        let i = self.p >> 3;
        let mut v = 0u64;
        for k in 0..5 {
            v = v << 8 | *self.d.get(i + k).unwrap_or(&0) as u64;
        }
        ((v << (24 + (self.p & 7)) >> 32) as u32) >> (32 - n)
    }
    fn fin(&self) -> bool {
        self.p >= self.d.len() * 8
    }
    fn carrera(&mut self, negra: usize) -> Option<usize> {
        let t = &tablas()[negra];
        let mut n = 0;
        loop {
            let e = t[self.ver(13) as usize];
            if e == 0 {
                return None;
            }
            self.p += (e & 15) as usize;
            let r = (e >> 4) as usize;
            n += r;
            if r < 64 {
                return Some(n);
            }
            if self.fin() {
                return None;
            }
        }
    }
}

/// Lee una fila en dos dimensiones. `ref_` y `cur` son las posiciones de los cambios de color.
/// Devuelve false si está rota (lo leído hasta ahí vale).
fn fila_2d(b: &mut Bits, ref_: &[u32], cur: &mut Vec<u32>, w: u32) -> Option<bool> {
    let mut a0: i64 = -1;
    let mut color = 0usize;
    let mut ri = 0usize; // primer cambio de la referencia que puede servir
    loop {
        // b1: el primer cambio a la derecha de a0 y de color contrario al actual
        while ri > 0 && ref_.get(ri - 1).is_some_and(|&x| x as i64 > a0) {
            ri -= 1;
        }
        while ri < ref_.len() && (ref_[ri] as i64) <= a0 {
            ri += 1;
        }
        if ri % 2 != color {
            ri += 1;
        }
        let b1 = ref_.get(ri).copied().unwrap_or(w).min(w);
        let b2 = ref_.get(ri + 1).copied().unwrap_or(w).min(w);
        let v = b.ver(7);
        let (nb, dif) = if v & 0x40 != 0 {
            (1, Some(0i64))
        } else if v >> 4 == 0b011 {
            (3, Some(1))
        } else if v >> 4 == 0b010 {
            (3, Some(-1))
        } else if v >> 4 == 0b001 {
            // horizontal
            b.p += 3;
            let r1 = b.carrera(color)? as i64;
            let r2 = b.carrera(1 - color)? as i64;
            let x = a0.max(0) + r1;
            let y = x + r2;
            cur.push(x.min(w as i64) as u32);
            cur.push(y.min(w as i64) as u32);
            a0 = y;
            if a0 >= w as i64 {
                return Some(true);
            }
            continue;
        } else if v >> 3 == 0b0001 {
            b.p += 4;
            a0 = b2 as i64;
            if a0 >= w as i64 {
                return Some(true);
            }
            continue;
        } else if v >> 1 == 0b000011 {
            (6, Some(2))
        } else if v >> 1 == 0b000010 {
            (6, Some(-2))
        } else if v == 0b0000011 {
            (7, Some(3))
        } else if v == 0b0000010 {
            (7, Some(-3))
        } else {
            return None;
        };
        b.p += nb;
        let a1 = (b1 as i64 + dif.unwrap()).clamp(a0.max(0), w as i64);
        cur.push(a1 as u32);
        color ^= 1;
        a0 = a1;
        if a0 >= w as i64 {
            return Some(true);
        }
        if b.fin() {
            return None;
        }
    }
}

fn fila_1d(b: &mut Bits, cur: &mut Vec<u32>, w: u32) -> Option<bool> {
    let mut x = 0usize;
    let mut color = 0;
    while x < w as usize {
        x += b.carrera(color)?;
        cur.push(x.min(w as usize) as u32);
        color ^= 1;
    }
    Some(true)
}

/// Pinta de negro (1) los tramos impares.
fn pinta(cur: &[u32], w: u32, fila: &mut [u8]) {
    let mut i = 0;
    while i < cur.len() {
        let a = cur[i].min(w) as usize;
        let z = cur.get(i + 1).copied().unwrap_or(w).min(w) as usize;
        poner(fila, a, z);
        i += 2;
    }
}
/// Pone a 1 los bits [a, z).
pub fn poner(f: &mut [u8], a: usize, z: usize) {
    if a >= z {
        return;
    }
    let (i, j) = (a / 8, z / 8);
    let ma = 0xffu8 >> (a % 8);
    let mz = !(0xffu32 >> (z % 8)) as u8;
    if i == j {
        f[i] |= ma & mz;
    } else {
        f[i] |= ma;
        f[i + 1..j].fill(0xff);
        if mz != 0 {
            f[j] |= mz;
        }
    }
}

/// MMR de JBIG2: grupo 4 sin alinear, con 1 = negro. Devuelve los bytes usados.
pub fn mmr(d: &[u8], w: u32, h: u32, sal: &mut [u8], paso: usize) -> usize {
    let mut b = Bits { d, p: 0 };
    let mut ref_ = vec![];
    let mut cur = vec![];
    for y in 0..h as usize {
        cur.clear();
        if fila_2d(&mut b, &ref_, &mut cur, w).is_none() {
            break;
        }
        pinta(&cur, w, &mut sal[y * paso..(y + 1) * paso]);
        std::mem::swap(&mut ref_, &mut cur);
    }
    if b.ver(24) == 0x001001 {
        b.p += 24;
    }
    b.p.div_ceil(8)
}

/// `alto`: el que dice la imagen, si se sabe.
pub fn decode(d: &[u8], p: &Params, alto: usize) -> Vec<u8> {
    let w = p.ccitt_columns as u32;
    let paso = (w as usize).div_ceil(8);
    let max = if p.rows > 0 { p.rows } else { alto };
    let mut b = Bits { d, p: 0 };
    let mut o: Vec<u8> = Vec::new();
    let mut ref_: Vec<u32> = vec![];
    let mut cur: Vec<u32> = vec![];
    let mut filas = 0usize;
    let mut fallos = 0;
    while !b.fin() && (max == 0 || filas < max) && o.len() < super::TOPE {
        cur.clear();
        let bien = if p.k < 0 {
            if p.byte_align {
                b.p = b.p.next_multiple_of(8);
            }
            // EOFB
            if b.ver(12) == 1 {
                if b.ver(24) == 0x001001 || p.end_of_block {
                    break;
                }
                b.p += 12;
                continue;
            }
            fila_2d(&mut b, &ref_, &mut cur, w)
        } else {
            // EOL opcional, con relleno de ceros delante
            let mut eols = 0;
            loop {
                let q = b.p;
                let mut ceros = 0;
                while !b.fin() && b.ver(1) == 0 {
                    b.p += 1;
                    ceros += 1;
                }
                if ceros >= 11 && !b.fin() {
                    b.p += 1;
                    eols += 1;
                    if p.k > 0 {
                        // el bit de etiqueta va detrás
                        if b.ver(12) == 0 || b.ver(13) >> 0 & 0xfff == 1 {
                            b.p += 1;
                            continue;
                        }
                    }
                    if eols >= 6 {
                        break;
                    }
                } else {
                    b.p = q;
                    break;
                }
            }
            if eols > 1 && p.end_of_block {
                break;
            }
            if eols == 0 && p.byte_align {
                b.p = b.p.next_multiple_of(8);
            }
            let una = if p.k > 0 {
                b.p += 1;
                b.p > 0 && {
                    let q = b.p - 1;
                    b.d.get(q / 8).is_some_and(|x| x >> (7 - q % 8) & 1 == 1)
                }
            } else {
                true
            };
            if una {
                fila_1d(&mut b, &mut cur, w)
            } else {
                fila_2d(&mut b, &ref_, &mut cur, w)
            }
        };
        if bien.is_none() {
            fallos += 1;
            if p.k < 0 || fallos > 100 {
                if p.k < 0 && !cur.is_empty() {
                    o.resize((filas + 1) * paso, 0);
                    pinta(&cur, w, &mut o[filas * paso..]);
                }
                break;
            }
            // en grupo 3 se busca el siguiente EOL
            while !b.fin() && b.ver(12) != 1 {
                b.p += 1;
            }
            if b.fin() {
                break;
            }
        }
        o.resize((filas + 1) * paso, 0);
        pinta(&cur, w, &mut o[filas * paso..]);
        filas += 1;
        std::mem::swap(&mut ref_, &mut cur);
    }
    if max > 0 && max.saturating_mul(paso) <= super::TOPE {
        o.resize(max * paso, 0);
    }
    if !p.black_is1 {
        for x in o.iter_mut() {
            *x = !*x;
        }
    }
    o
}
