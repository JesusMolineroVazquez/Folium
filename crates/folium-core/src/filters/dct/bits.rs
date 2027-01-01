//! Los bits de un JPEG y sus tablas de Huffman.
use super::ZZ;

/// Con cuántos bits se mira la tabla que da de una vez el símbolo y el número que lleva detrás.
const DE_UNA: u32 = 10;
/// En esa tabla: aquí se acaba el bloque.
const FIN: u32 = 1 << 12;

pub(super) struct Huff {
    // 9 bits: valor << 8 | longitud
    rap: [u16; 512],
    maxc: [i32; 18],
    off: [i32; 17],
    v: Vec<u8>,
    /// Para los coeficientes que no son el primero: valor << 16 | `FIN` | ceros por delante << 8 | bits gastados. Cero si no cabe.
    junto: [u32; 1 << DE_UNA],
}
impl Huff {
    pub(super) fn new(c: &[u8], v: &[u8]) -> Huff {
        let mut h = Huff { rap: [0; 512], maxc: [-1; 18], off: [0; 17], v: v.to_vec(), junto: [0; 1 << DE_UNA] };
        let (mut cod, mut k) = (0i32, 0i32);
        for l in 1..=16 {
            h.off[l] = k - cod;
            for _ in 0..c[l - 1] {
                if l <= 9 && (k as usize) < v.len() {
                    let i = (cod as usize) << (9 - l);
                    for x in i..(i + (1 << (9 - l))).min(512) {
                        h.rap[x] = (v[k as usize] as u16) << 8 | l as u16;
                    }
                }
                cod += 1;
                k += 1;
            }
            h.maxc[l] = if c[l - 1] > 0 { cod - 1 } else { -1 };
            cod <<= 1;
        }
        for (x, j) in h.junto.iter_mut().enumerate() {
            let e = h.rap[x >> (DE_UNA - 9)] as u32;
            let (l, r, s) = (e & 255, e >> 12, e >> 8 & 15);
            if e == 0 || l + s > DE_UNA {
                continue;
            }
            if s > 0 {
                let v = extiende((x as u32 >> (DE_UNA - l - s) & ((1 << s) - 1)) as i32, s);
                *j = (v as u32) << 16 | r << 8 | (l + s);
            } else if r != 15 {
                *j = FIN | l;
            }
        }
        h
    }
}

#[inline(always)]
fn extiende(v: i32, s: u32) -> i32 {
    if v < 1 << (s - 1) { v - (1 << s) + 1 } else { v }
}

#[derive(Clone)]
pub(super) struct Bits<'a> {
    pub(super) d: &'a [u8],
    pub(super) p: usize,
    b: u64,
    pub(super) n: u32,
    /// Se ha llegado a una marca o al final: lo que falte son ceros.
    pub(super) marca: bool,
    /// Cuántos de esos ceros se han puesto.
    relleno: u32,
}
impl<'a> Bits<'a> {
    pub(super) fn new(d: &'a [u8], p: usize) -> Bits<'a> {
        Bits { d, p, b: 0, n: 0, marca: false, relleno: 0 }
    }
    /// Ya se ha leído más de lo que había.
    #[inline(always)]
    pub(super) fn agotado(&self) -> bool {
        self.n < self.relleno
    }
    /// En qué bit del fichero va, se haya cargado de él lo que se haya cargado. Nada si ya no quedan.
    pub(super) fn sitio(d: &[u8], mut p: usize, n: u32) -> usize {
        let bytes = n.div_ceil(8);
        for _ in 0..bytes {
            p -= if p >= 2 && d[p - 1] == 0 && d[p - 2] == 0xff { 2 } else { 1 };
        }
        p * 8 + (bytes * 8 - n) as usize
    }
    pub(super) fn relleno(&self) -> bool {
        self.relleno > 0
    }
    #[inline(always)]
    fn llena(&mut self) {
        if let Some(t) = self.d.get(self.p..self.p + 8) {
            let x = u64::from_be_bytes(t.try_into().unwrap());
            // si no hay ningún 0xff, de golpe
            if !hay_ff(x) {
                let k = (64 - self.n) >> 3;
                if k > 0 {
                    self.b |= x >> (64 - 8 * k) << (64 - 8 * k) >> self.n;
                    self.n += 8 * k;
                    self.p += k as usize;
                }
                return;
            }
        }
        self.llena_despacio();
    }
    #[inline(never)]
    fn llena_despacio(&mut self) {
        while self.n <= 56 {
            let mut x = 0;
            if !self.marca {
                match self.d.get(self.p) {
                    None => self.marca = true,
                    Some(0xff) => {
                        let mut q = self.p + 1;
                        while self.d.get(q) == Some(&0xff) {
                            q += 1;
                        }
                        if self.d.get(q) == Some(&0) {
                            x = 0xff;
                            self.p = q + 1;
                        } else {
                            self.marca = true;
                        }
                    }
                    Some(&c) => {
                        x = c;
                        self.p += 1;
                    }
                }
            }
            self.relleno += 8 * self.marca as u32;
            self.b |= (x as u64) << (56 - self.n);
            self.n += 8;
        }
    }
    #[inline(always)]
    fn saca(&mut self, n: u32) -> i32 {
        let v = (self.b >> 32 >> (32 - n)) as i32;
        self.b <<= n;
        self.n -= n;
        v
    }
    #[inline(always)]
    pub(super) fn bits(&mut self, n: u32) -> i32 {
        if self.n < n {
            self.llena();
        }
        self.saca(n)
    }
    #[inline(always)]
    pub(super) fn ext(&mut self, s: u32) -> i32 {
        if s == 0 {
            return 0;
        }
        extiende(self.bits(s), s)
    }
    #[inline(always)]
    pub(super) fn huff(&mut self, h: &Huff) -> u8 {
        if self.n < 16 {
            self.llena();
        }
        let e = h.rap[(self.b >> 55) as usize];
        if e != 0 {
            self.saca((e & 255) as u32);
            return (e >> 8) as u8;
        }
        let v = (self.b >> 48) as i32;
        for l in 10..=16usize {
            let c = v >> (16 - l);
            if c <= h.maxc[l] {
                self.saca(l as u32);
                return h.v.get((c + h.off[l]) as usize).copied().unwrap_or(0);
            }
        }
        self.saca(16);
        0
    }
    /// Un bloque entero de un JPEG secuencial. El que llega está a ceros.
    #[inline(always)]
    pub(super) fn bloque(&mut self, bl: &mut [i16; 64], hd: &Huff, ha: &Huff, pred: &mut i32) {
        // un símbolo y su número nunca pasan de 31 bits
        if self.n < 32 {
            self.llena();
        }
        let t = self.huff(hd) as u32 & 15;
        *pred = pred.wrapping_add(self.ext(t));
        bl[0] = *pred as i16;
        let mut k = 1;
        while k < 64 {
            if self.n < 32 {
                self.llena();
            }
            let e = ha.junto[(self.b >> (64 - DE_UNA)) as usize];
            if e != 0 {
                let l = e & 255;
                self.b <<= l;
                self.n -= l;
                if e & FIN != 0 {
                    return;
                }
                k += (e >> 8 & 15) as usize;
                if k > 63 {
                    return;
                }
                bl[(ZZ[k] & 63) as usize] = (e >> 16) as i16;
                k += 1;
                continue;
            }
            let rs = self.huff(ha);
            let (r, s) = ((rs >> 4) as usize, (rs & 15) as u32);
            if s == 0 {
                if r != 15 {
                    return;
                }
                k += 16;
                continue;
            }
            k += r;
            let v = self.ext(s);
            if k > 63 {
                return;
            }
            bl[(ZZ[k] & 63) as usize] = v as i16;
            k += 1;
        }
    }
}
#[inline(always)]
fn hay_ff(x: u64) -> bool {
    // los bytes de `!x` que son cero, es decir, los 0xff de `x`
    let y = !x;
    y.wrapping_sub(0x0101_0101_0101_0101) & !y & 0x8080_8080_8080_8080 != 0
}
