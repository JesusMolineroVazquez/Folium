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
                    c.co = vec![0; c.bw * c.bh * 64];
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
                for (k, fila) in o.chunks_exact_mut(paso * 8).enumerate() {
                    for bx in 0..bw {
                        let i = ((by0 + k) * bw + bx) * 64;
                        idct(co[i..i + 64].try_into().unwrap(), q, &mut fila[bx * 8..], paso, des);
                    }
                }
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
    let ycc = match (n, adobe, transform) {
        (3, Some(t), _) => t != 0,
        (4, Some(t), _) => t == 2,
        (3, None, Some(t)) => t != 0,
        (4, None, Some(t)) => t != 0,
        (3, None, None) => !(comps[0].id == b'R' && comps[1].id == b'G' && comps[2].id == b'B'),
        _ => false,
    };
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
            match n {
                1 => f.copy_from_slice(&tmp[0][..w]),
                3 if ycc => {
                    let (a, b, c) = (&tmp[0][..w], &tmp[1][..w], &tmp[2][..w]);
                    for (x, o) in f.chunks_exact_mut(3).enumerate() {
                        let (r, g, bl) = ycc_rgb(a[x], b[x], c[x]);
                        o[0] = r;
                        o[1] = g;
                        o[2] = bl;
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
    let w = o.len();
    let fila = |y: usize| &pl[y.min(ph - 1) * paso..][..paso];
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
        for (x, v) in o.iter_mut().enumerate() {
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

/// La IDCT entera exacta de libjpeg (jidctint).
#[inline]
fn idct(c: &[i16; 64], q: &[i32; 64], o: &mut [u8], paso: usize, des: u32) {
    const F: [i32; 12] = [2446, 4433, 6270, 7373, 9633, 12299, 15137, 16069, 16819, 20995, 25172, 0];
    let med = 128 << des;
    if c[1..].iter().all(|&x| x == 0) {
        let v = ((((c[0] as i32).wrapping_mul(q[0]) + 4) >> 3) + med >> des).clamp(0, 255) as u8;
        for f in 0..8 {
            o[f * paso..f * paso + 8].fill(v);
        }
        return;
    }
    let mut t = [0i32; 64];
    #[inline(always)]
    fn paso1(v: [i32; 8], sh0: u32) -> ([i32; 4], [i32; 4], u32) {
        let z1 = (v[2].wrapping_add(v[6])).wrapping_mul(F[1]);
        let t2 = z1.wrapping_sub(v[6].wrapping_mul(F[6]));
        let t3 = z1.wrapping_add(v[2].wrapping_mul(F[2]));
        let t0 = v[0].wrapping_add(v[4]) << 13;
        let t1 = v[0].wrapping_sub(v[4]) << 13;
        let a = [t0.wrapping_add(t3), t1.wrapping_add(t2), t1.wrapping_sub(t2), t0.wrapping_sub(t3)];
        let (z0, z1b, z2, z3) = (v[7], v[5], v[3], v[1]);
        let mut s1 = z0.wrapping_add(z3);
        let mut s2 = z1b.wrapping_add(z2);
        let mut s3 = z0.wrapping_add(z2);
        let mut s4 = z1b.wrapping_add(z3);
        let z5 = s3.wrapping_add(s4).wrapping_mul(F[4]);
        let a0 = z0.wrapping_mul(F[0]);
        let a1 = z1b.wrapping_mul(F[8]);
        let a2 = z2.wrapping_mul(F[10]);
        let a3 = z3.wrapping_mul(F[5]);
        s1 = s1.wrapping_mul(-F[3]);
        s2 = s2.wrapping_mul(-F[9]);
        s3 = s3.wrapping_mul(-F[7]).wrapping_add(z5);
        s4 = s4.wrapping_mul(-3196).wrapping_add(z5);
        (
            a,
            [
                a3.wrapping_add(s1).wrapping_add(s4),
                a2.wrapping_add(s2).wrapping_add(s3),
                a1.wrapping_add(s2).wrapping_add(s4),
                a0.wrapping_add(s1).wrapping_add(s3),
            ],
            sh0,
        )
    }
    for x in 0..8 {
        let v: [i32; 8] = std::array::from_fn(|y| (c[y * 8 + x] as i32).wrapping_mul(q[y * 8 + x]));
        let (a, b, s) = paso1(v, 11);
        let r = 1 << (s - 1);
        for i in 0..4 {
            t[i * 8 + x] = a[i].wrapping_add(b[i]).wrapping_add(r) >> s;
            t[(7 - i) * 8 + x] = a[i].wrapping_sub(b[i]).wrapping_add(r) >> s;
        }
    }
    for y in 0..8 {
        let v: [i32; 8] = std::array::from_fn(|x| t[y * 8 + x]);
        let (a, b, s) = paso1(v, 18);
        let r = 1 << (s - 1);
        let f = &mut o[y * paso..y * paso + 8];
        for i in 0..4 {
            f[i] = ((a[i].wrapping_add(b[i]).wrapping_add(r) >> s) + med >> des).clamp(0, 255) as u8;
            f[7 - i] = ((a[i].wrapping_sub(b[i]).wrapping_add(r) >> s) + med >> des).clamp(0, 255) as u8;
        }
    }
}
