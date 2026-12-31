//! JPEG: secuencial y progresivo, de 8 y 12 bits, con cualquier submuestreo.
pub struct Jpeg {
    pub w: usize,
    pub h: usize,
    pub n: usize,
    /// Intercalado, 8 bits por componente, ya en RGB o CMYK si el fichero iba en YCC o YCCK.
    pub datos: Vec<u8>,
    pub adobe: bool,
}

const ZZ: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50,
    43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

#[derive(Clone)]
struct Huff {
    // 9 bits: valor << 8 | longitud
    rap: [u16; 512],
    maxc: [i32; 18],
    off: [i32; 17],
    v: Vec<u8>,
}
impl Huff {
    fn new(c: &[u8], v: &[u8]) -> Huff {
        let mut h = Huff { rap: [0; 512], maxc: [-1; 18], off: [0; 17], v: v.to_vec() };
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
        h
    }
}

struct Bits<'a> {
    d: &'a [u8],
    p: usize,
    b: u64,
    n: u32,
    marca: bool,
}
impl Bits<'_> {
    #[inline]
    fn llena(&mut self) {
        if self.n > 56 {
            return;
        }
        if !self.marca && self.p + 8 <= self.d.len() {
            let w = u64::from_be_bytes(self.d[self.p..self.p + 8].try_into().unwrap());
            let z = !w;
            if z.wrapping_sub(0x0101_0101_0101_0101) & !z & 0x8080_8080_8080_8080 == 0 {
                let nb = (64 - self.n) & !7;
                self.b |= (w >> (64 - nb)) << (64 - self.n - nb);
                self.p += (nb >> 3) as usize;
                self.n += nb;
                return;
            }
        }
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
            self.b |= (x as u64) << (56 - self.n);
            self.n += 8;
        }
    }
    #[inline(always)]
    fn bits(&mut self, n: u32) -> i32 {
        if n == 0 {
            return 0;
        }
        if self.n < n {
            self.llena();
        }
        let v = (self.b >> (64 - n)) as i32;
        self.b <<= n;
        self.n -= n;
        v
    }
    #[inline(always)]
    fn ext(&mut self, s: u32) -> i32 {
        if s == 0 {
            return 0;
        }
        let v = self.bits(s);
        if v < 1 << (s - 1) {
            v - (1 << s) + 1
        } else {
            v
        }
    }
    #[inline(always)]
    fn huff(&mut self, h: &Huff) -> u8 {
        if self.n < 16 {
            self.llena();
        }
        let e = h.rap[(self.b >> 55) as usize];
        if e != 0 {
            let l = (e & 255) as u32;
            self.b <<= l;
            self.n -= l;
            return (e >> 8) as u8;
        }
        let v = (self.b >> 48) as i32;
        for l in 10..=16usize {
            let c = v >> (16 - l);
            if c <= h.maxc[l] {
                self.b <<= l;
                self.n -= l as u32;
                return h.v.get((c + h.off[l]) as usize).copied().unwrap_or(0);
            }
        }
        self.b <<= 16;
        self.n -= 16;
        0
    }
}

struct Comp {
    id: u8,
    h: usize,
    v: usize,
    tq: usize,
    /// bloques a lo ancho y a lo alto, con los de relleno
    bw: usize,
    bh: usize,
    dc: usize,
    ac: usize,
    pred: i32,
    co: Vec<i16>,
}

/// Las medidas y componentes, sin descomprimir.
pub fn medidas(d: &[u8]) -> Option<(usize, usize, usize)> {
    let mut p = 0;
    while p + 9 < d.len() {
        if d[p] != 0xff {
            p += 1;
            continue;
        }
        let m = d[p + 1];
        match m {
            0xff => p += 1,
            0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => {
                return Some((d[p + 7] as usize * 256 + d[p + 8] as usize, d[p + 5] as usize * 256 + d[p + 6] as usize, *d.get(p + 9)? as usize));
            }
            0 | 1 | 0xd0..=0xd8 => p += 2,
            _ => p += 2 + (d[p + 2] as usize * 256 + d[p + 3] as usize),
        }
    }
    None
}

pub fn decode(d: &[u8], transform: Option<i64>) -> Option<Jpeg> {
    decode_interno(d, transform, true)
}

fn decode_interno(d: &[u8], transform: Option<i64>, en_linea: bool) -> Option<Jpeg> {
    let mut qt = [[16u16; 64]; 4];
    let mut dc: [Option<Box<Huff>>; 4] = Default::default();
    let mut ac: [Option<Box<Huff>>; 4] = Default::default();
    let mut comps: Vec<Comp> = vec![];
    let (mut w, mut h, mut prec) = (0usize, 0usize, 8u32);
    let mut prog = false;
    let mut dri = 0usize;
    let mut adobe: Option<u8> = None;
    let (mut hm, mut vm) = (1, 1);
    let mut p = 0;
    let mut barridos = 0;
    while p + 4 <= d.len() {
        if d[p] != 0xff {
            p += 1;
            continue;
        }
        let m = d[p + 1];
        if matches!(m, 0xff) {
            p += 1;
            continue;
        }
        if matches!(m, 0 | 1 | 0xd0..=0xd8) {
            p += 2;
            continue;
        }
        if m == 0xd9 {
            if barridos > 0 {
                break;
            }
            p += 2;
            continue;
        }
        let n = d[p + 2] as usize * 256 + d[p + 3] as usize;
        let s = &d[(p + 4).min(d.len())..(p + 2 + n.max(2)).min(d.len())];
        p += 2 + n.max(2);
        match m {
            0xdb => {
                let mut i = 0;
                while i < s.len() {
                    let (pq, tq) = (s[i] >> 4, (s[i] & 3) as usize);
                    i += 1;
                    for k in 0..64 {
                        let v = if pq > 0 {
                            i += 2;
                            *s.get(i - 2)? as u16 * 256 + *s.get(i - 1)? as u16
                        } else {
                            i += 1;
                            match s.get(i - 1) {
                                Some(v) => *v as u16,
                                None => break,
                            }
                        };
                        qt[tq][ZZ[k] as usize] = v;
                    }
                }
            }
            0xc4 => {
                let mut i = 0;
                while i + 17 <= s.len() {
                    let (tc, th) = (s[i] >> 4, (s[i] & 3) as usize);
                    let c = &s[i + 1..i + 17];
                    let n: usize = c.iter().map(|x| *x as usize).sum();
                    let v = &s[i + 17..(i + 17 + n).min(s.len())];
                    let t = Some(Box::new(Huff::new(c, v)));
                    if tc == 0 {
                        dc[th] = t
                    } else {
                        ac[th] = t
                    }
                    i += 17 + n;
                }
            }
            0xc0..=0xc2 => {
                if !comps.is_empty() {
                    continue;
                }
                if s.len() < 6 {
                    return None;
                }
                prog = m == 0xc2;
                prec = s[0] as u32;
                h = s[1] as usize * 256 + s[2] as usize;
                w = s[3] as usize * 256 + s[4] as usize;
                let nc = s[5] as usize;
                if h == 0 {
                    h = buscar_dnl(d).unwrap_or(0);
                }
                if w == 0 || h == 0 || nc == 0 || nc > 4 || s.len() < 6 + 3 * nc || (prec != 8 && prec != 12) {
                    return None;
                }
                for k in 0..nc {
                    let e = &s[6 + 3 * k..];
                    let (ch, cv) = ((e[1] >> 4).clamp(1, 4) as usize, (e[1] & 15).clamp(1, 4) as usize);
                    hm = hm.max(ch);
                    vm = vm.max(cv);
                    comps.push(Comp { id: e[0], h: ch, v: cv, tq: (e[2] & 3) as usize, bw: 0, bh: 0, dc: 0, ac: 0, pred: 0, co: vec![] });
                }
                let mw = w.div_ceil(8 * hm);
                let mh = h.div_ceil(8 * vm);
                for c in comps.iter_mut() {
                    c.bw = mw * c.h;
                    c.bh = mh * c.v;
                }
            }
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => return None,
            0xdd => dri = *s.first()? as usize * 256 + *s.get(1)? as usize,
            0xee => {
                if s.len() >= 12 && s.starts_with(b"Adobe") {
                    adobe = Some(s[11]);
                }
            }
            0xda => {
                if comps.is_empty() || s.is_empty() {
                    return None;
                }
                let ns = s[0] as usize;
                if s.len() < 1 + 2 * ns + 3 || ns == 0 {
                    continue;
                }
                let mut cs = vec![];
                for k in 0..ns {
                    let id = s[1 + 2 * k];
                    let i = comps.iter().position(|c| c.id == id).unwrap_or(k.min(comps.len() - 1));
                    comps[i].dc = (s[2 + 2 * k] >> 4 & 3) as usize;
                    comps[i].ac = (s[2 + 2 * k] & 3) as usize;
                    if !cs.contains(&i) {
                        cs.push(i);
                    }
                }
                let t = &s[1 + 2 * ns..];
                let (ss, se, ah, al) = (t[0] as usize, (t[1] as usize).min(63), t[2] >> 4, t[2] & 15);
                let mut b = Bits { d, p, b: 0, n: 0, marca: false };
                if en_linea && !prog && barridos == 0 && cs.len() == comps.len() && (cs.len() > 1 || (comps[0].h == 1 && comps[0].v == 1)) {
                    let ycc = es_ycc(&comps, adobe, transform);
                    let datos = decodifica_en_linea(&mut b, &mut comps, &cs, &qt, &dc, &ac, dri, (w, h, hm, vm), prec - 8, ycc);
                    return Some(Jpeg { w, h, n: comps.len(), datos, adobe: adobe.is_some() });
                }
                for c in comps.iter_mut() {
                    if c.co.is_empty() {
                        c.co = vec![0; c.bw * c.bh * 64];
                    }
                }
                let (ss, se) = if prog { (ss.min(63), se) } else { (0, 63) };
                barrido(&mut b, &mut comps, &cs, &dc, &ac, prog, ss, se, ah as u32, al as u32, dri, (w, h, hm, vm));
                p = b.p;
                barridos += 1;
                if barridos > 2000 {
                    break;
                }
            }
            _ => {}
        }
    }
    if comps.is_empty() || barridos == 0 {
        return None;
    }
    let n = comps.len();
    let des = prec - 8;
    let avx2 = hay_avx2();
    // cada componente a su plano
    let planos: Vec<(Vec<u8>, usize)> = comps
        .iter_mut()
        .map(|c| {
            let paso = c.bw * 8;
            let mut o = vec![0u8; paso * c.bh * 8];
            let q: [i32; 64] = std::array::from_fn(|i| qt[c.tq][i] as i32);
            let q = &q;
            let co = &c.co;
            let bw = c.bw;
            let tarea = |by0: usize, o: &mut [u8]| {
                idct_plano(co, by0, bw, q, o, paso, des, avx2);
            };
            let nh = if c.bw * c.bh > 2000 { crate::hilos() } else { 1 };
            if nh > 1 {
                let por = c.bh.div_ceil(nh);
                std::thread::scope(|s| {
                    for (k, tr) in o.chunks_mut(por * paso * 8).enumerate() {
                        let tarea = &tarea;
                        s.spawn(move || tarea(k * por, tr));
                    }
                });
            } else {
                tarea(0, &mut o);
            }
            c.co = vec![];
            (o, paso)
        })
        .collect();
    let ycc = es_ycc(&comps, adobe, transform);
    let mut datos = vec![0u8; w * h * n];
    let comps = &comps;
    let planos = &planos;
    let filas = |y0: usize, sal: &mut [u8]| {
        let mut tmp: Vec<Vec<u8>> = vec![vec![0; w + 16]; n];
        for (k, f) in sal.chunks_exact_mut(w * n).enumerate() {
            let y = y0 + k;
            for i in 0..n {
                let c = &comps[i];
                ampliar(&planos[i].0, planos[i].1, (w * c.h).div_ceil(hm), (h * c.v).div_ceil(vm), y, (hm, c.h), (vm, c.v), &mut tmp[i][..w]);
            }
            convierte_fila(n, w, ycc, &tmp, f);
        }
    };
    let nh = if w * h > 200_000 { crate::hilos() } else { 1 };
    if nh > 1 {
        let por = h.div_ceil(nh);
        std::thread::scope(|s| {
            for (k, tr) in datos.chunks_mut(por * w * n).enumerate() {
                let filas = &filas;
                s.spawn(move || filas(k * por, tr));
            }
        });
    } else {
        filas(0, &mut datos);
    }
    Some(Jpeg { w, h, n, datos, adobe: adobe.is_some() })
}

fn es_ycc(comps: &[Comp], adobe: Option<u8>, transform: Option<i64>) -> bool {
    match (comps.len(), adobe, transform) {
        (3, Some(t), _) => t != 0,
        (4, Some(t), _) => t == 2,
        (3, None, Some(t)) => t != 0,
        (4, None, Some(t)) => t != 0,
        (3, None, None) => !(comps[0].id == b'R' && comps[1].id == b'G' && comps[2].id == b'B'),
        _ => false,
    }
}

fn convierte_fila(n: usize, w: usize, ycc: bool, tmp: &[Vec<u8>], f: &mut [u8]) {
    match n {
        1 => f.copy_from_slice(&tmp[0][..w]),
        3 if ycc => {
            let (a, b, c) = (&tmp[0][..w], &tmp[1][..w], &tmp[2][..w]);
            const N: usize = 16;
            let mut t = [[0u8; N]; 3];
            for (((o, a), b), c) in f.chunks_mut(3 * N).zip(a.chunks(N)).zip(b.chunks(N)).zip(c.chunks(N)) {
                if a.len() == N {
                    // de 16 en 16, con vectores
                    let (a, b, c): (&[u8; N], &[u8; N], &[u8; N]) = (a.try_into().unwrap(), b.try_into().unwrap(), c.try_into().unwrap());
                    let [r, g, z] = &mut t;
                    for x in 0..N {
                        (r[x], g[x], z[x]) = ycc_rgb(a[x], b[x], c[x]);
                    }
                    for (x, o) in o.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                        *o = [t[0][x], t[1][x], t[2][x]];
                    }
                } else {
                    for (x, o) in o.chunks_exact_mut(3).enumerate() {
                        let (r, g, z) = ycc_rgb(a[x], b[x], c[x]);
                        o.copy_from_slice(&[r, g, z]);
                    }
                }
            }
        }
        4 if ycc => {
            for (x, o) in f.chunks_exact_mut(4).enumerate() {
                let (r, g, bl) = ycc_rgb(tmp[0][x], tmp[1][x], tmp[2][x]);
                // Adobe guarda la tinta invertida: el YCCK da ya los valores «invertidos» de CMY
                o[0] = 255 - r;
                o[1] = 255 - g;
                o[2] = 255 - bl;
                o[3] = tmp[3][x];
            }
        }
        _ => {
            for (x, o) in f.chunks_exact_mut(n).enumerate() {
                for i in 0..n {
                    o[i] = tmp[i][x];
                }
            }
        }
    }
}

/// Decodifica un JPEG secuencial de un solo barrido por tiras de filas de MCU, solapando Huffman con IDCT + conversión.
#[allow(clippy::too_many_arguments)]
fn decodifica_en_linea(
    b: &mut Bits, comps: &mut [Comp], cs: &[usize], qt: &[[u16; 64]; 4], dc: &[Option<Box<Huff>>; 4], ac: &[Option<Box<Huff>>; 4], dri: usize,
    (w, h, hm, vm): (usize, usize, usize, usize), des: u32, ycc: bool,
) -> Vec<u8> {
    let n = comps.len();
    let mw = w.div_ceil(8 * hm);
    let mh = h.div_ceil(8 * vm);
    let mut datos = vec![0u8; w * h * n];
    if mh == 0 || mw == 0 {
        return datos;
    }
    let avx2 = hay_avx2();
    let vacia = Box::new(Huff::new(&[0; 16], &[]));
    let qs: Vec<[i32; 64]> = comps.iter().map(|c| std::array::from_fn(|i| qt[c.tq][i] as i32)).collect();
    let bws: Vec<usize> = comps.iter().map(|c| c.bw).collect();
    let chs: Vec<usize> = comps.iter().map(|c| c.h).collect();
    let cvs: Vec<usize> = comps.iter().map(|c| c.v).collect();
    let pasos: Vec<usize> = comps.iter().map(|c| c.bw * 8).collect();
    let pws: Vec<usize> = comps.iter().map(|c| (w * c.h).div_ceil(hm)).collect();
    let phs: Vec<usize> = comps.iter().map(|c| (h * c.v).div_ceil(vm)).collect();
    let banda = if mw * mh > 2048 && crate::hilos() > 1 { 16 } else { 1 };
    let ns = mh.div_ceil(banda);

    let mut co_a: Vec<Vec<[i16; 64]>> = comps.iter().map(|c| vec![[0i16; 64]; c.bw * c.v * banda]).collect();
    let mut co_b: Vec<Vec<[i16; 64]>> = if ns >= 2 && banda > 1 {
        comps.iter().map(|c| vec![[0i16; 64]; c.bw * c.v * banda]).collect()
    } else {
        vec![]
    };
    let mut cur: Vec<Vec<u8>> = comps.iter().enumerate().map(|(i, c)| vec![128u8; pasos[i] * c.v * 8 * banda]).collect();
    let mut sig: Vec<Vec<u8>> = comps.iter().enumerate().map(|(i, c)| vec![128u8; pasos[i] * c.v * 8 * banda]).collect();
    let mut prev: Vec<Vec<u8>> = pasos.iter().map(|&p| vec![128u8; p]).collect();
    let mut tmp: Vec<Vec<u8>> = vec![vec![0; w + 16]; n];
    for c in comps.iter_mut() {
        c.pred = 0;
    }
    let mut quedan = dri;
    let mut acabado = false;

    let lee_co = |b: &mut Bits, comps: &mut [Comp], quedan: &mut usize, acabado: &mut bool, nm: usize, co_tira: &mut [Vec<[i16; 64]>]| -> bool {
        if *acabado {
            return true;
        }
        for i in 0..n {
            let len = bws[i] * cvs[i] * nm;
            co_tira[i][..len].fill([0i16; 64]);
        }
        'filas: for ry in 0..nm {
            for mx in 0..mw {
                if dri > 0 && *quedan == 0 {
                    if !salta_reinicio(b) {
                        *acabado = true;
                        break 'filas;
                    }
                    *quedan = dri;
                    for c in comps.iter_mut() {
                        c.pred = 0;
                    }
                }
                *quedan = quedan.wrapping_sub(1);
                if b.marca && b.n == 0 && dri == 0 {
                    *acabado = true;
                    break 'filas;
                }
                for &i in cs {
                    let c = &mut comps[i];
                    let hd = dc[c.dc].as_ref().unwrap_or(&vacia);
                    let ha = ac[c.ac].as_ref().unwrap_or(&vacia);
                    let bw = c.bw;
                    let (ch, cv) = (c.h, c.v);
                    let base_v = ry * cv;
                    for v in 0..cv {
                        for u in 0..ch {
                            let bl = &mut co_tira[i][(base_v + v) * bw + mx * ch + u];
                            let t = b.huff(hd) as u32 & 15;
                            c.pred = c.pred.wrapping_add(b.ext(t));
                            bl[0] = c.pred as i16;
                            let mut k = 1;
                            while k < 64 {
                                let rs = b.huff(ha);
                                let (r, s) = ((rs >> 4) as usize, (rs & 15) as u32);
                                if s == 0 {
                                    if r != 15 {
                                        break;
                                    }
                                    k += 16;
                                    continue;
                                }
                                k += r;
                                let val = b.ext(s);
                                if k > 63 {
                                    break;
                                }
                                bl[ZZ[k] as usize] = val as i16;
                                k += 1;
                            }
                        }
                    }
                }
            }
        }
        false
    };

    let corre_idct = |co_tira: &[Vec<[i16; 64]>], nm: usize, vacio: bool, dest: &mut [Vec<u8>]| {
        for i in 0..n {
            let len_o = pasos[i] * cvs[i] * 8 * nm;
            if vacio {
                dest[i][..len_o].fill(128);
            } else {
                let len_c = bws[i] * cvs[i] * nm;
                idct_tira(&co_tira[i][..len_c], bws[i], &qs[i], &mut dest[i][..len_o], pasos[i], des, avx2);
            }
        }
    };

    let emite_tira = |my0: usize, nm: usize, prev: &[Vec<u8>], cur: &[Vec<u8>], sig: &[Vec<u8>], tmp: &mut [Vec<u8>], sal: &mut [u8]| {
        let y0 = my0 * 8 * vm;
        let y1 = ((my0 + nm) * 8 * vm).min(h);
        for (k, fila_sal) in sal.chunks_exact_mut(w * n).enumerate().take(y1 - y0) {
            let y = y0 + k;
            for i in 0..n {
                let (ch, cv) = (chs[i], cvs[i]);
                let paso = pasos[i];
                let ph = phs[i];
                let base = my0 * 8 * cv;
                let fin = (my0 + nm) * 8 * cv;
                let fila_de = |req: usize| -> &[u8] {
                    let r = req.min(ph - 1);
                    if r < base {
                        &prev[i]
                    } else if r >= fin {
                        &sig[i][..paso]
                    } else {
                        &cur[i][(r - base) * paso..][..paso]
                    }
                };
                ampliar_fila(fila_de, paso, pws[i], y, (hm, ch), (vm, cv), &mut tmp[i][..w]);
            }
            convierte_fila(n, w, ycc, tmp, fila_sal);
        }
    };

    let nm0 = mh.min(banda);
    let v0 = lee_co(b, comps, &mut quedan, &mut acabado, nm0, &mut co_a);
    corre_idct(&co_a, nm0, v0, &mut cur);
    if ns == 1 {
        emite_tira(0, nm0, &prev, &cur, &cur, &mut tmp, &mut datos);
        return datos;
    }

    if banda == 1 {
        for my in 0..mh {
            if my + 1 < mh {
                let v = lee_co(b, comps, &mut quedan, &mut acabado, 1, &mut co_a);
                corre_idct(&co_a, 1, v, &mut sig);
            }
            let y0 = my * 8 * vm;
            let y1 = ((my + 1) * 8 * vm).min(h);
            emite_tira(my, 1, &prev, &cur, &sig, &mut tmp, &mut datos[y0 * w * n..y1 * w * n]);
            if my + 1 < mh {
                for i in 0..n {
                    let paso = pasos[i];
                    let ultima = (8 * cvs[i] - 1) * paso;
                    prev[i].copy_from_slice(&cur[i][ultima..ultima + paso]);
                }
                std::mem::swap(&mut cur, &mut sig);
            }
        }
        return datos;
    }

    // Pipeline por tiras de `banda` filas de MCU: mientras el hilo principal hace Huffman de la tira s+1,
    // el hilo auxiliar hace IDCT de s y emite s-1. Si no se puede crear hilo, se ejecuta en línea.
    let mut nm_a = (mh - banda).min(banda);
    let mut vac_a = lee_co(b, comps, &mut quedan, &mut acabado, nm_a, &mut co_a);
    for s in 1..ns {
        let my0_p = (s - 1) * banda;
        let y0_p = my0_p * 8 * vm;
        let y1_p = ((my0_p + banda) * 8 * vm).min(h);
        let sal_p = &mut datos[y0_p * w * n..y1_p * w * n];
        let hay_sig = s + 1 < ns;
        let nm_b = if hay_sig { (mh - (s + 1) * banda).min(banda) } else { 0 };
        let mut vac_b = false;

        let mut hecho = false;
        if hay_sig {
            std::thread::scope(|sc| {
                let sig_m = &mut sig;
                let prev_m = &mut prev;
                let tmp_m = &mut tmp;
                let sal_m = &mut *sal_p;
                let co_ref = &co_a;
                let cur_ref = &cur;
                let pasos_ref = &pasos;
                let cvs_ref = &cvs;
                let corre_idct_ref = &corre_idct;
                let emite_tira_ref = &emite_tira;
                if std::thread::Builder::new()
                    .spawn_scoped(sc, move || {
                        corre_idct_ref(co_ref, nm_a, vac_a, sig_m);
                        emite_tira_ref(my0_p, banda, prev_m, cur_ref, sig_m, tmp_m, sal_m);
                        for i in 0..n {
                            let paso = pasos_ref[i];
                            let ultima = (8 * cvs_ref[i] * banda - 1) * paso;
                            prev_m[i].copy_from_slice(&cur_ref[i][ultima..ultima + paso]);
                        }
                    })
                    .is_ok()
                {
                    hecho = true;
                    vac_b = lee_co(b, comps, &mut quedan, &mut acabado, nm_b, &mut co_b);
                }
            });
        }
        if !hecho {
            corre_idct(&co_a, nm_a, vac_a, &mut sig);
            emite_tira(my0_p, banda, &prev, &cur, &sig, &mut tmp, sal_p);
            for i in 0..n {
                let paso = pasos[i];
                let ultima = (8 * cvs[i] * banda - 1) * paso;
                prev[i].copy_from_slice(&cur[i][ultima..ultima + paso]);
            }
            if hay_sig {
                vac_b = lee_co(b, comps, &mut quedan, &mut acabado, nm_b, &mut co_b);
            }
        }
        std::mem::swap(&mut cur, &mut sig);
        std::mem::swap(&mut co_a, &mut co_b);
        nm_a = nm_b;
        vac_a = vac_b;
    }
    let ult = (ns - 1) * banda;
    let nm_u = mh - ult;
    let y0_u = ult * 8 * vm;
    emite_tira(ult, nm_u, &prev, &cur, &cur, &mut tmp, &mut datos[y0_u * w * n..]);
    datos
}

fn salta_reinicio(b: &mut Bits) -> bool {
    b.b = 0;
    b.n = 0;
    b.marca = false;
    let mut q = b.p;
    loop {
        match (b.d.get(q), b.d.get(q + 1)) {
            (Some(0xff), Some(0xd0..=0xd7)) => {
                b.p = q + 2;
                return true;
            }
            (Some(0xff), Some(0 | 0xff)) | (Some(_), Some(_)) if !(b.d[q] == 0xff && !matches!(b.d[q + 1], 0 | 0xff)) => q += 1,
            _ => {
                b.p = q;
                return false;
            }
        }
    }
}

/// El alto, cuando la cabecera dice 0, viene en un segmento DNL detrás del primer barrido.
fn buscar_dnl(d: &[u8]) -> Option<usize> {
    d.windows(6).find(|v| v[0] == 0xff && v[1] == 0xdc && v[2] == 0 && v[3] == 4).map(|v| v[4] as usize * 256 + v[5] as usize)
}

#[inline(always)]
fn ycc_rgb(y: u8, cb: u8, cr: u8) -> (u8, u8, u8) {
    let y = (y as i32) << 16;
    let (cb, cr) = (cb as i32 - 128, cr as i32 - 128);
    let r = (y + 91881 * cr + 32768) >> 16;
    let g = (y - 22554 * cb - 46802 * cr + 32768) >> 16;
    let b = (y + 116130 * cb + 32768) >> 16;
    (r.clamp(0, 255) as u8, g.clamp(0, 255) as u8, b.clamp(0, 255) as u8)
}

/// La fila `y` de un plano submuestreado, interpolada como libjpeg («fancy upsampling») si es la mitad.
#[allow(clippy::too_many_arguments)]
fn ampliar(pl: &[u8], paso: usize, pw: usize, ph: usize, y: usize, (hm, ch): (usize, usize), (vm, cv): (usize, usize), o: &mut [u8]) {
    let fila = |y: usize| &pl[y.min(ph - 1) * paso..][..paso];
    ampliar_fila(fila, paso, pw, y, (hm, ch), (vm, cv), o);
}

#[allow(clippy::too_many_arguments)]
fn ampliar_fila<'a>(fila: impl Fn(usize) -> &'a [u8], paso: usize, pw: usize, y: usize, (hm, ch): (usize, usize), (vm, cv): (usize, usize), o: &mut [u8]) {
    let w = o.len();
    if vm == cv && hm == ch {
        o.copy_from_slice(&fila(y)[..w]);
        return;
    }
    let doble_v = vm == 2 * cv;
    let sy = y * cv / vm;
    if hm == 2 * ch {
        let a = fila(sy);
        // fila vecina
        let b = if doble_v {
            if y % 2 == 0 {
                fila(sy.saturating_sub(1))
            } else {
                fila(sy + 1)
            }
        } else {
            a
        };
        let m = |x: usize| 3 * a[x] as u32 + b[x] as u32;
        // lo de dentro, de ocho en ocho
        let (mut o, mut de) = (o, 0);
        const N: usize = 8;
        if w > 2 {
            let (p, r) = o.split_at_mut(2);
            p[0] = (3 * m(0) + m(0) + 8 >> 4) as u8;
            p[1] = (3 * m(0) + m(1.min(pw - 1)) + 7 >> 4) as u8;
            (o, de) = (r, 1);
            while o.len() >= 2 * N && de + N < pw {
                let v = |k: usize| -> [u16; N] {
                    let (a, b): (&[u8; N], &[u8; N]) = (a[k..k + N].try_into().unwrap(), b[k..k + N].try_into().unwrap());
                    std::array::from_fn(|i| 3 * a[i] as u16 + b[i] as u16)
                };
                let (z, m, d) = (v(de - 1), v(de), v(de + 1));
                let i: [u8; N] = std::array::from_fn(|k| (3 * m[k] + z[k] + 8 >> 4) as u8);
                let j: [u8; N] = std::array::from_fn(|k| (3 * m[k] + d[k] + 7 >> 4) as u8);
                let (p, r) = o.split_at_mut(2 * N);
                for (p, (i, j)) in p.as_chunks_mut::<2>().0.iter_mut().zip(i.into_iter().zip(j)) {
                    *p = [i, j];
                }
                (o, de) = (r, de + N);
            }
        }
        for (x, v) in o.iter_mut().enumerate() {
            let x = x + 2 * de;
            let sx = (x / 2).min(pw - 1);
            let vx = if x % 2 == 0 { sx.saturating_sub(1) } else { (sx + 1).min(pw - 1) };
            *v = ((3 * m(sx) + m(vx) + if x % 2 == 0 { 8 } else { 7 }) >> 4) as u8;
        }
        return;
    }
    if hm == ch && doble_v {
        let a = fila(sy);
        let b = if y % 2 == 0 { fila(sy.saturating_sub(1)) } else { fila(sy + 1) };
        for (x, v) in o.iter_mut().enumerate() {
            *v = ((3 * a[x] as u32 + b[x] as u32 + 2) >> 2) as u8;
        }
        return;
    }
    let a = fila(sy);
    for (x, v) in o.iter_mut().enumerate() {
        *v = a[(x * ch / hm).min(paso - 1)];
    }
}

#[allow(clippy::too_many_arguments)]
fn barrido(
    b: &mut Bits, comps: &mut [Comp], cs: &[usize], dc: &[Option<Box<Huff>>; 4], ac: &[Option<Box<Huff>>; 4], prog: bool, ss: usize, se: usize, ah: u32,
    al: u32, dri: usize, (w, h, hm, vm): (usize, usize, usize, usize),
) {
    let solo = cs.len() == 1;
    let (mx, my) = if solo {
        let c = &comps[cs[0]];
        ((w * c.h).div_ceil(8 * hm), (h * c.v).div_ceil(8 * vm))
    } else {
        (w.div_ceil(8 * hm), h.div_ceil(8 * vm))
    };
    let vacia = Box::new(Huff::new(&[0; 16], &[]));
    let mut eob = 0i32;
    let mut quedan = dri;
    for c in comps.iter_mut() {
        c.pred = 0;
    }
    let total = mx * my;
    let mut m = 0;
    while m < total {
        if dri > 0 && quedan == 0 {
            // reinicio
            b.b = 0;
            b.n = 0;
            b.marca = false;
            // busca la marca RSTn; si la que hay es otra, se acaba
            let mut q = b.p;
            loop {
                match (b.d.get(q), b.d.get(q + 1)) {
                    (Some(0xff), Some(0xd0..=0xd7)) => {
                        b.p = q + 2;
                        break;
                    }
                    (Some(0xff), Some(0 | 0xff)) | (Some(_), Some(_)) if !(b.d[q] == 0xff && !matches!(b.d[q + 1], 0 | 0xff)) => q += 1,
                    _ => {
                        b.p = q;
                        return;
                    }
                }
            }
            quedan = dri;
            eob = 0;
            for c in comps.iter_mut() {
                c.pred = 0;
            }
        }
        quedan = quedan.wrapping_sub(1);
        if b.marca && b.n == 0 && dri == 0 {
            return;
        }
        for &i in cs {
            let c = &mut comps[i];
            let hd = dc[c.dc].as_ref().unwrap_or(&vacia);
            let ha = ac[c.ac].as_ref().unwrap_or(&vacia);
            let (nx, ny) = if solo { (1, 1) } else { (c.h, c.v) };
            for v in 0..ny {
                for u in 0..nx {
                    let (bx, by) = if solo { (m % mx, m / mx) } else { (m % mx * c.h + u, m / mx * c.v + v) };
                    let k = (by * c.bw + bx) * 64;
                    let Some(bl) = c.co.get_mut(k..k + 64) else { continue };
                    let bl: &mut [i16; 64] = bl.try_into().unwrap();
                    if !prog {
                        let t = b.huff(hd) as u32 & 15;
                        c.pred = c.pred.wrapping_add(b.ext(t));
                        bl[0] = c.pred as i16;
                        let mut k = 1;
                        while k < 64 {
                            let rs = b.huff(ha);
                            let (r, s) = ((rs >> 4) as usize, (rs & 15) as u32);
                            if s == 0 {
                                if r != 15 {
                                    break;
                                }
                                k += 16;
                                continue;
                            }
                            k += r;
                            let v = b.ext(s);
                            if k > 63 {
                                break;
                            }
                            bl[ZZ[k] as usize] = v as i16;
                            k += 1;
                        }
                    } else if ss == 0 {
                        if ah == 0 {
                            let t = b.huff(hd) as u32 & 15;
                            c.pred = c.pred.wrapping_add(b.ext(t));
                            bl[0] = (c.pred << al) as i16;
                        } else if b.bits(1) == 1 {
                            bl[0] |= 1 << al;
                        }
                    } else if ah == 0 {
                        if eob > 0 {
                            eob -= 1;
                            continue;
                        }
                        let mut k = ss;
                        while k <= se {
                            let rs = b.huff(ha);
                            let (r, s) = ((rs >> 4) as u32, (rs & 15) as u32);
                            if s == 0 {
                                if r < 15 {
                                    eob = (1 << r) - 1;
                                    if r > 0 {
                                        eob += b.bits(r);
                                    }
                                    break;
                                }
                                k += 16;
                                continue;
                            }
                            k += r as usize;
                            let v = b.ext(s);
                            if k > 63 {
                                break;
                            }
                            bl[ZZ[k] as usize] = (v << al) as i16;
                            k += 1;
                        }
                    } else {
                        refina(b, bl, ha, ss, se, al, &mut eob);
                    }
                }
            }
        }
        m += 1;
    }
}

fn refina(b: &mut Bits, bl: &mut [i16; 64], ha: &Huff, ss: usize, se: usize, al: u32, eob: &mut i32) {
    let (p1, m1) = (1i16 << al, -1i16 << al);
    let mut k = ss;
    let corrige = |b: &mut Bits, c: &mut i16| {
        if b.bits(1) == 1 && *c & p1 == 0 {
            *c += if *c >= 0 { p1 } else { m1 };
        }
    };
    if *eob == 0 {
        while k <= se {
            let rs = b.huff(ha);
            let (mut r, s) = ((rs >> 4) as i32, rs & 15);
            let mut v = 0;
            if s == 0 {
                if r < 15 {
                    *eob = 1 << r;
                    if r > 0 {
                        *eob += b.bits(r as u32);
                    }
                    break;
                }
            } else {
                v = if b.bits(1) == 1 { p1 } else { m1 };
            }
            while k <= se {
                let c = &mut bl[ZZ[k] as usize];
                if *c != 0 {
                    corrige(b, c);
                } else {
                    if r == 0 {
                        if v != 0 {
                            *c = v;
                        }
                        k += 1;
                        break;
                    }
                    r -= 1;
                }
                k += 1;
            }
        }
    }
    if *eob > 0 {
        while k <= se {
            let c = &mut bl[ZZ[k] as usize];
            if *c != 0 {
                corrige(b, c);
            }
            k += 1;
        }
        *eob -= 1;
    }
}

#[inline]
fn hay_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        is_x86_feature_detected!("avx2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

/// La IDCT entera exacta de libjpeg (jidctint), sobre un plano completo de bloques.
#[allow(clippy::too_many_arguments)]
fn idct_plano(co: &[i16], by0: usize, bw: usize, q: &[i32; 64], o: &mut [u8], paso: usize, des: u32, avx2: bool) {
    #[cfg(target_arch = "x86_64")]
    if avx2 {
        #[target_feature(enable = "avx2")]
        fn con_avx2(co: &[i16], by0: usize, bw: usize, q: &[i32; 64], o: &mut [u8], paso: usize, des: u32) {
            for (k, fila) in o.chunks_exact_mut(paso * 8).enumerate() {
                for bx in 0..bw {
                    let i = ((by0 + k) * bw + bx) * 64;
                    idct_(co[i..i + 64].try_into().unwrap(), q, &mut fila[bx * 8..], paso, des);
                }
            }
        }
        // SAFETY: `avx2` se ha comprobado con `is_x86_feature_detected!("avx2")`
        return unsafe { con_avx2(co, by0, bw, q, o, paso, des) };
    }
    let _ = avx2;
    for (k, fila) in o.chunks_exact_mut(paso * 8).enumerate() {
        for bx in 0..bw {
            let i = ((by0 + k) * bw + bx) * 64;
            idct_(co[i..i + 64].try_into().unwrap(), q, &mut fila[bx * 8..], paso, des);
        }
    }
}

/// La IDCT entera exacta de libjpeg (jidctint), sobre una tira de bloques de una fila de MCU.
fn idct_tira(co: &[[i16; 64]], bw: usize, q: &[i32; 64], o: &mut [u8], paso: usize, des: u32, avx2: bool) {
    #[cfg(target_arch = "x86_64")]
    if avx2 {
        #[target_feature(enable = "avx2")]
        fn con_avx2(co: &[[i16; 64]], bw: usize, q: &[i32; 64], o: &mut [u8], paso: usize, des: u32) {
            for (v, fila) in o.chunks_exact_mut(paso * 8).enumerate() {
                let row = &co[v * bw..(v + 1) * bw];
                for (bx, bl) in row.iter().enumerate() {
                    idct_(bl, q, &mut fila[bx * 8..], paso, des);
                }
            }
        }
        // SAFETY: `avx2` se ha comprobado con `is_x86_feature_detected!("avx2")`
        return unsafe { con_avx2(co, bw, q, o, paso, des) };
    }
    let _ = avx2;
    for (v, fila) in o.chunks_exact_mut(paso * 8).enumerate() {
        let row = &co[v * bw..(v + 1) * bw];
        for (bx, bl) in row.iter().enumerate() {
            idct_(bl, q, &mut fila[bx * 8..], paso, des);
        }
    }
}
#[inline(always)]
fn idct_(c: &[i16; 64], q: &[i32; 64], o: &mut [u8], paso: usize, des: u32) {
    const F: [i32; 12] = [2446, 4433, 6270, 7373, 9633, 12299, 15137, 16069, 16819, 20995, 25172, 0];
    let med = 128 << des;
    if c[1..].iter().all(|&x| x == 0) {
        let v = ((((c[0] as i32).wrapping_mul(q[0]) + 4) >> 3) + med >> des).clamp(0, 255) as u8;
        for f in 0..8 {
            o[f * paso..f * paso + 8].fill(v);
        }
        return;
    }
    // las ocho columnas a la vez, se traspone y otra vez
    let mut v: [V8; 8] = std::array::from_fn(|y| std::array::from_fn(|x| (c[y * 8 + x] as i32).wrapping_mul(q[y * 8 + x])));
    mariposa(&mut v, &F, 11);
    let mut v: [V8; 8] = std::array::from_fn(|y| std::array::from_fn(|x| v[x][y]));
    mariposa(&mut v, &F, 18);
    if des == 0 {
        for v in &mut v {
            for x in v {
                *x = (*x + med).clamp(0, 255);
            }
        }
    } else {
        for x in v.as_flattened_mut() {
            *x = (*x + med >> des).clamp(0, 255);
        }
    }
    for (y, f) in o.chunks_mut(paso).take(8).enumerate() {
        let f: &mut [u8; 8] = (&mut f[..8]).try_into().unwrap();
        *f = std::array::from_fn(|x| v[x][y] as u8);
    }
}

type V8 = [i32; 8];
#[inline(always)]
fn mas(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| a[i].wrapping_add(b[i]))
}
#[inline(always)]
fn menos(a: V8, b: V8) -> V8 {
    std::array::from_fn(|i| a[i].wrapping_sub(b[i]))
}
#[inline(always)]
fn por(a: V8, k: i32) -> V8 {
    std::array::from_fn(|i| a[i].wrapping_mul(k))
}
/// La transformada de ocho puntos de libjpeg («islow»), en ocho series a la vez.
#[inline(always)]
fn mariposa(v: &mut [V8; 8], f: &[i32; 12], s: u32) {
    let z1 = por(mas(v[2], v[6]), f[1]);
    let t2 = menos(z1, por(v[6], f[6]));
    let t3 = mas(z1, por(v[2], f[2]));
    let t0 = por(mas(v[0], v[4]), 1 << 13);
    let t1 = por(menos(v[0], v[4]), 1 << 13);
    let a = [mas(t0, t3), mas(t1, t2), menos(t1, t2), menos(t0, t3)];
    let (z0, z1, z2, z3) = (v[7], v[5], v[3], v[1]);
    let (s3, s4) = (mas(z0, z2), mas(z1, z3));
    let z5 = por(mas(s3, s4), f[4]);
    let s1 = por(mas(z0, z3), -f[3]);
    let s2 = por(mas(z1, z2), -f[9]);
    let s3 = mas(por(s3, -f[7]), z5);
    let s4 = mas(por(s4, -3196), z5);
    let b = [
        mas(mas(por(z3, f[5]), s1), s4),
        mas(mas(por(z2, f[10]), s2), s3),
        mas(mas(por(z1, f[8]), s2), s4),
        mas(mas(por(z0, f[0]), s1), s3),
    ];
    let r = 1i32 << (s - 1);
    for i in 0..4 {
        v[i] = std::array::from_fn(|k| a[i][k].wrapping_add(b[i][k]).wrapping_add(r) >> s);
        v[7 - i] = std::array::from_fn(|k| a[i][k].wrapping_sub(b[i][k]).wrapping_add(r) >> s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Construye un JPEG secuencial válido con tabla Huffman simple y coeficientes pseudoaleatorios (DC+AC).
    fn jpeg_prueba(w: usize, h: usize, comps: &[(u8, u8, u8)], truncar: Option<usize>) -> Vec<u8> {
        let mut out = vec![0xff, 0xd8]; // SOI
        // DQT (tabla 0)
        out.extend_from_slice(&[0xff, 0xdb, 0x00, 0x43, 0x00]);
        for k in 0..64 {
            out.push(((k % 7) + 4) as u8);
        }
        // SOF0
        let sof_len = (8 + 3 * comps.len()) as u16;
        out.extend_from_slice(&[0xff, 0xc0]);
        out.extend_from_slice(&sof_len.to_be_bytes());
        out.push(8);
        out.extend_from_slice(&(h as u16).to_be_bytes());
        out.extend_from_slice(&(w as u16).to_be_bytes());
        out.push(comps.len() as u8);
        for &(id, sh, sv) in comps {
            out.extend_from_slice(&[id, (sh << 4) | sv, 0]);
        }
        // DHT DC 0: 16 símbolos de 4 bits (0..15)
        out.extend_from_slice(&[0xff, 0xc4, 0x00, 35, 0x00]);
        out.extend_from_slice(&[0, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        for s in 0..16u8 {
            out.push(s);
        }
        // DHT AC 0: 0x00 (EOB, 1 bit '0'), 0x01 (run=0, size=1, 2 bits '10'), 0x11 (run=1, size=1, 2 bits '11')
        out.extend_from_slice(&[0xff, 0xc4, 0x00, 22, 0x10]);
        out.extend_from_slice(&[1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&[0x00, 0x01, 0x11]);
        // SOS
        let sos_len = (6 + 2 * comps.len()) as u16;
        out.extend_from_slice(&[0xff, 0xda]);
        out.extend_from_slice(&sos_len.to_be_bytes());
        out.push(comps.len() as u8);
        for &(id, _, _) in comps {
            out.extend_from_slice(&[id, 0x00]);
        }
        out.extend_from_slice(&[0x00, 0x3f, 0x00]);

        // Flujo de bits determinista con coeficientes DC y AC variados
        let mut bitbuf = 0u32;
        let mut nbits = 0u32;
        let mut scan = Vec::new();
        let mut emit = |val: u32, len: u32| {
            bitbuf = (bitbuf << len) | (val & ((1 << len) - 1));
            nbits += len;
            while nbits >= 8 {
                nbits -= 8;
                let byte = ((bitbuf >> nbits) & 0xff) as u8;
                scan.push(byte);
                if byte == 0xff {
                    scan.push(0x00);
                }
            }
        };
        let hm = comps.iter().map(|c| c.1 as usize).max().unwrap();
        let vm = comps.iter().map(|c| c.2 as usize).max().unwrap();
        let mw = w.div_ceil(8 * hm);
        let mh = h.div_ceil(8 * vm);
        let mut rng = 0x1234_5678u32;
        for _ in 0..mh * mw {
            for &(_, sh, sv) in comps {
                for _ in 0..(sh as usize * sv as usize) {
                    rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                    // DC size=3 (símbolo 3 en 4 bits = 0011) + 3 bits de valor
                    emit(3, 4);
                    emit((rng >> 24) & 7, 3);
                    // 2 coeficientes AC + EOB
                    emit(0b10, 2); // 0x01
                    emit((rng >> 20) & 1, 1);
                    emit(0b11, 2); // 0x11
                    emit((rng >> 19) & 1, 1);
                    emit(0b0, 1); // EOB
                }
            }
        }
        drop(emit);
        if nbits > 0 {
            let byte = (((bitbuf << (8 - nbits)) | ((1 << (8 - nbits)) - 1)) & 0xff) as u8;
            scan.push(byte);
            if byte == 0xff {
                scan.push(0x00);
            }
        }
        if let Some(lim) = truncar {
            scan.truncate(lim.min(scan.len()));
        }
        out.extend_from_slice(&scan);
        out.extend_from_slice(&[0xff, 0xd9]); // EOI
        out
    }

    #[test]
    fn en_linea_identico_a_planos() {
        let casos: &[(usize, usize, &[(u8, u8, u8)], Option<usize>)] = &[
            (37, 29, &[(1, 2, 2), (2, 1, 1), (3, 1, 1)], None), // 4:2:0 impar, varias filas MCU
            (37, 29, &[(1, 2, 1), (2, 1, 1), (3, 1, 1)], None), // 4:2:2 impar
            (37, 29, &[(1, 1, 1), (2, 1, 1), (3, 1, 1)], None), // 4:4:4 impar
            (25, 19, &[(1, 1, 1)], None),                       // gris
            (37, 29, &[(1, 2, 2), (2, 1, 1), (3, 1, 1)], Some(18)), // truncado
            (533, 521, &[(1, 2, 2), (2, 1, 1), (3, 1, 1)], None),   // grande (>2048 MCU, pipeline banda=16)
        ];
        for &(w, h, comps, trunc) in casos {
            let jpg = jpeg_prueba(w, h, comps, trunc);
            let a = decode_interno(&jpg, None, true).expect("streaming");
            let b = decode_interno(&jpg, None, false).expect("planos");
            assert_eq!((a.w, a.h, a.n), (b.w, b.h, b.n));
            assert_eq!(a.datos, b.datos, "diferencia en {w}x{h} comps={comps:?} trunc={trunc:?}");
        }
    }
}

