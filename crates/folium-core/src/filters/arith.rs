//! El decodificador aritmético MQ, que comparten JBIG2 y JPEG 2000.
const QE: [(u16, u8, u8, u8); 47] = [
    (0x5601, 1, 1, 1), (0x3401, 2, 6, 0), (0x1801, 3, 9, 0), (0x0AC1, 4, 12, 0), (0x0521, 5, 29, 0), (0x0221, 38, 33, 0), (0x5601, 7, 6, 1),
    (0x5401, 8, 14, 0), (0x4801, 9, 14, 0), (0x3801, 10, 14, 0), (0x3001, 11, 17, 0), (0x2401, 12, 18, 0), (0x1C01, 13, 20, 0),
    (0x1601, 29, 21, 0), (0x5601, 15, 14, 1), (0x5401, 16, 14, 0), (0x5101, 17, 15, 0), (0x4801, 18, 16, 0), (0x3801, 19, 17, 0),
    (0x3401, 20, 18, 0), (0x3001, 21, 19, 0), (0x2801, 22, 19, 0), (0x2401, 23, 20, 0), (0x2201, 24, 21, 0), (0x1C01, 25, 22, 0),
    (0x1801, 26, 23, 0), (0x1601, 27, 24, 0), (0x1401, 28, 25, 0), (0x1201, 29, 26, 0), (0x1101, 30, 27, 0), (0x0AC1, 31, 28, 0),
    (0x09C1, 32, 29, 0), (0x08A1, 33, 30, 0), (0x0521, 34, 31, 0), (0x0441, 35, 32, 0), (0x02A1, 36, 33, 0), (0x0221, 37, 34, 0),
    (0x0141, 38, 35, 0), (0x0111, 39, 36, 0), (0x0085, 40, 37, 0), (0x0049, 41, 38, 0), (0x0025, 42, 39, 0), (0x0015, 43, 40, 0),
    (0x0009, 44, 41, 0), (0x0005, 45, 42, 0), (0x0001, 45, 43, 0), (0x5601, 46, 46, 0),
];

/// Un contexto: índice de estado << 1 | símbolo más probable.
pub type Cx = u8;

pub struct Mq<'a> {
    d: &'a [u8],
    p: usize,
    c: u32,
    a: u32,
    ct: u32,
}
impl<'a> Mq<'a> {
    pub fn new(d: &'a [u8]) -> Self {
        let mut m = Mq { d, p: 0, c: 0, a: 0, ct: 0 };
        m.c = (m.b(0) as u32) << 16;
        m.bytein();
        m.c <<= 7;
        m.ct -= 7;
        m.a = 0x8000;
        m
    }
    #[inline]
    fn b(&self, i: usize) -> u8 {
        *self.d.get(i).unwrap_or(&0xff)
    }
    fn bytein(&mut self) {
        if self.b(self.p) == 0xff {
            if self.b(self.p + 1) > 0x8f {
                self.c += 0xff00;
                self.ct = 8;
            } else {
                self.p += 1;
                self.c += (self.b(self.p) as u32) << 9;
                self.ct = 7;
            }
        } else {
            self.p += 1;
            self.c += (self.b(self.p) as u32) << 8;
            self.ct = 8;
        }
    }
    /// Si ya no queda nada que leer (para cortar datos truncados).
    pub fn agotado(&self) -> bool {
        self.p > self.d.len() + 2
    }
    #[inline(always)]
    pub fn bit(&mut self, cx: &mut Cx) -> u32 {
        let (qe, nm, nl, sw) = QE[(*cx >> 1) as usize];
        let qe = qe as u32;
        let mps = *cx & 1;
        self.a -= qe;
        let d;
        if (self.c >> 16) < qe {
            // intercambio en el lado LPS
            if self.a < qe {
                d = mps;
                *cx = nm << 1 | mps;
            } else {
                d = 1 - mps;
                *cx = nl << 1 | (mps ^ sw);
            }
            self.a = qe;
        } else {
            self.c -= qe << 16;
            if self.a & 0x8000 != 0 {
                return mps as u32;
            }
            if self.a < qe {
                d = 1 - mps;
                *cx = nl << 1 | (mps ^ sw);
            } else {
                d = mps;
                *cx = nm << 1 | mps;
            }
        }
        loop {
            if self.ct == 0 {
                self.bytein();
            }
            self.a <<= 1;
            self.c <<= 1;
            self.ct -= 1;
            if self.a & 0x8000 != 0 {
                break;
            }
        }
        d as u32
    }
}
