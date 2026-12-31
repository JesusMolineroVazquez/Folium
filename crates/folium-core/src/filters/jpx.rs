//! JPEG 2000 (ISO 15444-1): el fichero JP2 o el codestream suelto.
use super::arith::{Cx, Mq};

pub struct Jpx {
    pub w: usize,
    pub h: usize,
    /// Un plano por canal, a resolución completa, con sus valores de 0 a 2^bits-1.
    pub canales: Vec<Vec<i32>>,
    pub bits: Vec<u32>,
    pub espacio: Espacio,
    /// Canal de opacidad, si lo dice el fichero.
    pub alfa: Option<usize>,
    pub mitades: u32,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Espacio {
    Gris,
    Rgb,
    Ycc,
    Cmyk,
    Otro,
}
impl Jpx {
    /// Intercalado, a 8 bits por canal.
    pub fn a_bytes(&self) -> Vec<u8> {
        let n = self.canales.len();
        let mut o = vec![0u8; self.w * self.h * n];
        for (i, c) in self.canales.iter().enumerate() {
            let b = self.bits[i];
            for (x, v) in c.iter().enumerate() {
                o[x * n + i] = if b == 8 {
                    *v as u8
                } else if b > 8 {
                    (*v >> (b - 8)) as u8
                } else {
                    (*v * 255 / ((1 << b) - 1).max(1)) as u8
                };
            }
        }
        o
    }
}

type R<T> = Result<T, &'static str>;
const MAL: &str = "JPEG 2000 dañado";

fn be(d: &[u8], p: usize, n: usize) -> R<usize> {
    Ok(d.get(p..p + n).ok_or(MAL)?.iter().fold(0usize, |a, &b| a << 8 | b as usize))
}

#[derive(Clone)]
struct CompSiz {
    prec: u32,
    signo: bool,
    dx: usize,
    dy: usize,
}
#[derive(Clone)]
struct Cod {
    niveles: usize,
    cbw: u32,
    cbh: u32,
    estilo: u8,
    rev: bool,
    prec: Vec<(u32, u32)>,
}
#[derive(Clone)]
struct Qcd {
    estilo: u8,
    guarda: u32,
    pasos: Vec<(u32, u32)>, // exponente, mantisa
}
#[derive(Clone)]
struct CodTile {
    prog: u8,
    capas: usize,
    mct: bool,
    sop: bool,
    eph: bool,
    cod: Vec<Cod>,
    qcd: Vec<Qcd>,
    roi: Vec<u32>,
    poc: Vec<Poc>,
}
#[derive(Clone, Copy)]
struct Poc {
    r0: usize,
    c0: usize,
    l1: usize,
    r1: usize,
    c1: usize,
    prog: u8,
}

struct Siz {
    x1: usize,
    y1: usize,
    x0: usize,
    y0: usize,
    tw: usize,
    th: usize,
    tx0: usize,
    ty0: usize,
    comps: Vec<CompSiz>,
}

/// Árbol de etiquetas (B.10.2).
#[derive(Clone, Default)]
struct Arbol {
    niveles: Vec<(usize, usize, Vec<(u32, u32, bool)>)>, // valor mínimo, límite visto, definitivo
}
impl Arbol {
    fn new(w: usize, h: usize) -> Arbol {
        let mut v = vec![];
        let (mut w, mut h) = (w.max(1), h.max(1));
        loop {
            v.push((w, h, vec![(0, 0, false); w * h]));
            if w * h == 1 {
                break;
            }
            w = w.div_ceil(2);
            h = h.div_ceil(2);
        }
        Arbol { niveles: v }
    }
    /// ¿El valor de la hoja es menor que `lim`? Lee los bits que hagan falta.
    fn menor(&mut self, b: &mut Cab, x: usize, y: usize, lim: u32) -> bool {
        let mut bajo = 0;
        for k in (0..self.niveles.len()).rev() {
            let (w, _, v) = &mut self.niveles[k];
            let e = &mut v[(y >> k) * *w + (x >> k)];
            if e.0 < bajo {
                e.0 = bajo;
            }
            while !e.2 && e.0 < lim {
                if b.bit() == 1 {
                    e.2 = true;
                } else {
                    e.0 += 1;
                }
            }
            bajo = e.0;
            if !e.2 {
                return false;
            }
        }
        bajo < lim
    }
    fn valor(&mut self, b: &mut Cab, x: usize, y: usize) -> u32 {
        let mut l = 1;
        while !self.menor(b, x, y, l) {
            l += 1;
            if l > 80 || b.fin {
                return 80;
            }
        }
        let e = self.niveles[0].2[y * self.niveles[0].0 + x];
        e.0
    }
}

/// Los bits de la cabecera de un paquete, con el relleno tras FF.
struct Cab<'a> {
    d: &'a [u8],
    p: usize,
    b: u8,
    n: u32,
    fin: bool,
}
impl Cab<'_> {
    fn bit(&mut self) -> u32 {
        if self.n == 0 {
            let antes = self.b;
            match self.d.get(self.p) {
                Some(&x) => {
                    self.b = x;
                    self.p += 1;
                }
                None => {
                    self.b = 0;
                    self.fin = true;
                }
            }
            self.n = if antes == 0xff { 7 } else { 8 };
        }
        self.n -= 1;
        (self.b >> self.n) as u32 & 1
    }
    fn bits(&mut self, n: u32) -> u32 {
        (0..n).fold(0, |a, _| a << 1 | self.bit())
    }
    fn acaba(&mut self) {
        if self.b == 0xff {
            self.p += 1;
        }
        self.n = 0;
        self.b = 0;
    }
}

struct Bloque {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    incluido: bool,
    ceros: u32,
    lblock: u32,
    pasadas: u32,
    /// (dónde empieza, dónde acaba, pasadas) de cada trozo
    trozos: Vec<(usize, usize, u32)>,
}
struct Precinto {
    cw: usize,
    ch: usize,
    bloques: Vec<Bloque>,
    inc: Arbol,
    zbp: Arbol,
}
struct Banda {
    orient: u8, // 0 LL, 1 HL, 2 LH, 3 HH
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    prec: Vec<Precinto>,
    mb: u32,
    paso: f32,
}
struct Res {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    ppx: u32,
    ppy: u32,
    pw: usize,
    ph: usize,
    bandas: Vec<Banda>,
}
struct TComp {
    x0: usize,
    y0: usize,
    x1: usize,
    y1: usize,
    res: Vec<Res>,
}

/// `mitades`: cuántas veces se puede partir por dos el tamaño (la imagen lleva dentro sus versiones pequeñas); lo que se haya
/// hecho queda en `Jpx::mitades`.
/// Con `indices`, si lleva paleta se devuelven los índices sin traducir (el PDF ya trae la suya).
pub fn decode(d: &[u8], indices: bool, mitades: u32) -> R<Jpx> {
    let mut paleta: Option<(Vec<Vec<i32>>, Vec<u32>)> = None;
    let mut cmap: Vec<(usize, bool, usize)> = vec![];
    let mut cdef: Vec<(usize, usize, usize)> = vec![];
    let mut espacio = Espacio::Otro;
    let mut cs: Option<&[u8]> = None;
    if d.len() > 12 && &d[4..8] == b"jP  " {
        let mut pila = vec![(0usize, d.len())];
        while let Some((mut p, fin)) = pila.pop() {
            while p + 8 <= fin {
                let mut n = be(d, p, 4)?;
                let t = &d[p + 4..p + 8];
                let mut c = p + 8;
                if n == 1 {
                    n = be(d, p + 8, 8)?;
                    c = p + 16;
                }
                let e = if n == 0 { fin } else { p.saturating_add(n).min(fin) };
                if e < c {
                    break;
                }
                match t {
                    b"jp2h" => {
                        pila.push((e, fin));
                        pila.push((c, e));
                        break;
                    }
                    b"colr" if espacio == Espacio::Otro => {
                        if d.get(c) == Some(&1) {
                            espacio = match be(d, c + 3, 4)? {
                                16 => Espacio::Rgb,
                                17 => Espacio::Gris,
                                18 => Espacio::Ycc,
                                12 => Espacio::Cmyk,
                                _ => Espacio::Otro,
                            };
                        }
                    }
                    b"pclr" => {
                        let ne = be(d, c, 2)?;
                        let nc = be(d, c + 2, 1)?;
                        let bits: Vec<u32> = (0..nc).map(|i| (d.get(c + 3 + i).copied().unwrap_or(7) as u32 & 127) + 1).collect();
                        let mut q = c + 3 + nc;
                        let mut v = vec![vec![0i32; ne]; nc];
                        for i in 0..ne {
                            for k in 0..nc {
                                let nb = bits[k].div_ceil(8) as usize;
                                v[k][i] = be(d, q, nb)? as i32;
                                q += nb;
                            }
                        }
                        paleta = Some((v, bits));
                    }
                    b"cmap" => {
                        let mut q = c;
                        while q + 4 <= e {
                            cmap.push((be(d, q, 2)?, d[q + 2] == 1, d[q + 3] as usize));
                            q += 4;
                        }
                    }
                    b"cdef" => {
                        let n = be(d, c, 2)?;
                        for i in 0..n {
                            let q = c + 2 + 6 * i;
                            if q + 6 > e {
                                break;
                            }
                            cdef.push((be(d, q, 2)?, be(d, q + 2, 2)?, be(d, q + 4, 2)?));
                        }
                    }
                    b"jp2c" => {
                        cs = Some(&d[c..e]);
                    }
                    _ => {}
                }
                p = e;
            }
            if cs.is_some() {
                break;
            }
        }
    }
    let cs = match cs {
        Some(c) => c,
        None => {
            let i = crate::obj::find(d, &[0xff, 0x4f, 0xff, 0x51], 0).ok_or(MAL)?;
            &d[i..]
        }
    };
    let mut im = codestream(cs, mitades)?;
    if let Some((pal, bits)) = paleta.filter(|_| !indices) {
        let m: Vec<(usize, bool, usize)> = if cmap.is_empty() { (0..pal.len()).map(|i| (0, true, i)).collect() } else { cmap };
        let mut c2 = vec![];
        let mut b2 = vec![];
        for (c, usa, k) in m {
            let Some(src) = im.canales.get(c) else { continue };
            if usa && k < pal.len() {
                let p = &pal[k];
                c2.push(src.iter().map(|&v| p.get(v.max(0) as usize).or(p.last()).copied().unwrap_or(0)).collect());
                b2.push(bits[k]);
            } else {
                c2.push(src.clone());
                b2.push(im.bits[c]);
            }
        }
        im.canales = c2;
        im.bits = b2;
    }
    im.espacio = espacio;
    // el orden de los canales de color y la opacidad
    if !cdef.is_empty() {
        im.alfa = cdef.iter().find(|c| c.1 == 1 || c.1 == 2).map(|c| c.0).filter(|&c| c < im.canales.len());
        let mut orden: Vec<(usize, usize)> = cdef.iter().filter(|c| c.1 == 0 && c.2 > 0 && c.2 < 65535).map(|c| (c.2, c.0)).collect();
        orden.sort();
        if orden.len() + im.alfa.is_some() as usize == im.canales.len() && orden.iter().enumerate().any(|(i, o)| o.1 != i) {
            let mut o: Vec<usize> = orden.iter().map(|o| o.1).collect();
            if let Some(a) = im.alfa {
                o.push(a);
                im.alfa = Some(o.len() - 1);
            }
            if o.iter().all(|&i| i < im.canales.len()) {
                im.canales = o.iter().map(|&i| im.canales[i].clone()).collect();
                im.bits = o.iter().map(|&i| im.bits[i]).collect();
            }
        }
    }
    if im.espacio == Espacio::Ycc && im.canales.len() >= 3 && im.bits[..3].iter().all(|&b| b == im.bits[0]) {
        let m = 1i32 << (im.bits[0] - 1);
        let mx = 2 * m - 1;
        for i in 0..im.w * im.h {
            let (y, cb, cr) = (im.canales[0][i] as f32, (im.canales[1][i] - m) as f32, (im.canales[2][i] - m) as f32);
            im.canales[0][i] = ((y + 1.402 * cr).round() as i32).clamp(0, mx);
            im.canales[1][i] = ((y - 0.344136 * cb - 0.714136 * cr).round() as i32).clamp(0, mx);
            im.canales[2][i] = ((y + 1.772 * cb).round() as i32).clamp(0, mx);
        }
        im.espacio = Espacio::Rgb;
    }
    Ok(im)
}

fn lee_cod(d: &[u8], prec: bool) -> R<Cod> {
    let niveles = be(d, 0, 1)?;
    if niveles > 32 {
        return Err(MAL);
    }
    let (cbw, cbh) = (be(d, 1, 1)? as u32 + 2, be(d, 2, 1)? as u32 + 2);
    if cbw > 10 || cbh > 10 || cbw + cbh > 12 {
        return Err(MAL);
    }
    let mut p = vec![(15, 15); niveles + 1];
    if prec {
        for (i, x) in p.iter_mut().enumerate() {
            let v = be(d, 5 + i, 1)? as u32;
            *x = (v & 15, v >> 4);
        }
    }
    Ok(Cod { niveles, cbw, cbh, estilo: be(d, 3, 1)? as u8, rev: be(d, 4, 1)? == 1, prec: p })
}
fn lee_qcd(d: &[u8]) -> R<Qcd> {
    let s = be(d, 0, 1)? as u8;
    let mut pasos = vec![];
    let mut p = 1;
    while p < d.len() {
        if s & 31 == 0 {
            pasos.push((d[p] as u32 >> 3, 0));
            p += 1;
        } else {
            let v = be(d, p, 2).unwrap_or(0) as u32;
            pasos.push((v >> 11, v & 0x7ff));
            p += 2;
        }
    }
    if pasos.is_empty() {
        return Err(MAL);
    }
    Ok(Qcd { estilo: s & 31, guarda: s as u32 >> 5, pasos })
}
fn lee_poc(d: &[u8], nc: usize) -> Vec<Poc> {
    let k = if nc > 256 { 2 } else { 1 };
    let n = 5 + 2 * k;
    d.chunks_exact(n)
        .map(|e| {
            let c1 = be(e, 4 + k, k).unwrap_or(0);
            Poc {
                r0: e[0] as usize,
                c0: be(e, 1, k).unwrap_or(0),
                l1: be(e, 1 + k, 2).unwrap_or(0),
                r1: e[3 + k] as usize,
                c1: if c1 == 0 { 256 } else { c1 },
                prog: e[4 + 2 * k],
            }
        })
        .collect()
}

struct TileDatos<'a> {
    cod: CodTile,
    partes: Vec<&'a [u8]>,
    ppt: Vec<(usize, &'a [u8])>,
}

fn codestream(d: &[u8], mitades: u32) -> R<Jpx> {
    if be(d, 0, 2)? != 0xff4f {
        return Err(MAL);
    }
    let mut p = 2;
    let mut siz: Option<Siz> = None;
    let mut cod: Option<CodTile> = None;
    let mut cod_sueltos: Vec<(usize, Cod)> = vec![];
    let mut qcd: Option<Qcd> = None;
    let mut qcc: Vec<(usize, Qcd)> = vec![];
    let mut rgn: Vec<(usize, u32)> = vec![];
    let mut poc = vec![];
    let mut tiles: std::collections::BTreeMap<usize, TileDatos> = Default::default();
    let mut base: Option<CodTile> = None;
    while p + 4 <= d.len() {
        let m = be(d, p, 2)?;
        if m == 0xffd9 {
            break;
        }
        let n = be(d, p + 2, 2)?;
        let s = d.get(p + 4..p + 2 + n).unwrap_or(&d[(p + 4).min(d.len())..]);
        match m {
            0xff51 => {
                let nc = be(s, 34, 2)?;
                let g = |i: usize| be(s, 2 + 4 * i, 4);
                let mut comps = vec![];
                for i in 0..nc {
                    let v = be(s, 36 + 3 * i, 1)?;
                    comps.push(CompSiz { prec: (v as u32 & 127) + 1, signo: v & 128 != 0, dx: be(s, 37 + 3 * i, 1)?.max(1), dy: be(s, 38 + 3 * i, 1)?.max(1) });
                }
                let z = Siz { x1: g(0)?, y1: g(1)?, x0: g(2)?, y0: g(3)?, tw: g(4)?, th: g(5)?, tx0: g(6)?, ty0: g(7)?, comps };
                if z.x1 <= z.x0 || z.y1 <= z.y0 || z.tw == 0 || z.th == 0 || z.tx0 > z.x0 || z.ty0 > z.y0 || nc == 0 || nc > 64 {
                    return Err(MAL);
                }
                if (z.x1 - z.x0).saturating_mul(z.y1 - z.y0).saturating_mul(nc) >> (2 * mitades) > 1 << 29 || z.comps.iter().any(|c| c.prec > 31) {
                    return Err("JPEG 2000 desmesurado");
                }
                siz = Some(z);
            }
            0xff52 => {
                let f = be(s, 0, 1)?;
                let c = lee_cod(&s[5.min(s.len())..], f & 1 == 1)?;
                let nc = siz.as_ref().ok_or(MAL)?.comps.len();
                cod = Some(CodTile {
                    prog: be(s, 1, 1)? as u8,
                    capas: be(s, 2, 2)?,
                    mct: be(s, 4, 1)? == 1,
                    sop: f & 2 != 0,
                    eph: f & 4 != 0,
                    cod: vec![c; nc],
                    qcd: vec![],
                    roi: vec![0; nc],
                    poc: vec![],
                });
            }
            0xff53 => {
                let k = if siz.as_ref().ok_or(MAL)?.comps.len() > 256 { 2 } else { 1 };
                let c = be(s, 0, k)?;
                let f = be(s, k, 1)?;
                cod_sueltos.push((c, lee_cod(&s[(k + 1).min(s.len())..], f & 1 == 1)?));
            }
            0xff5c => qcd = Some(lee_qcd(s)?),
            0xff5d => {
                let k = if siz.as_ref().ok_or(MAL)?.comps.len() > 256 { 2 } else { 1 };
                qcc.push((be(s, 0, k)?, lee_qcd(&s[k.min(s.len())..])?));
            }
            0xff5e => {
                let k = if siz.as_ref().ok_or(MAL)?.comps.len() > 256 { 2 } else { 1 };
                rgn.push((be(s, 0, k)?, be(s, k + 1, 1)? as u32));
            }
            0xff5f => poc = lee_poc(s, siz.as_ref().ok_or(MAL)?.comps.len()),
            0xff90 => {
                // SOT
                let nc = siz.as_ref().ok_or(MAL)?.comps.len();
                if base.is_none() {
                    let mut b = cod.clone().ok_or(MAL)?;
                    for (c, x) in &cod_sueltos {
                        if *c < nc {
                            b.cod[*c] = x.clone();
                        }
                    }
                    b.qcd = vec![qcd.clone().or(qcc.first().map(|q| q.1.clone())).ok_or(MAL)?; nc];
                    for (c, x) in &qcc {
                        if *c < nc {
                            b.qcd[*c] = x.clone();
                        }
                    }
                    for (c, x) in &rgn {
                        if *c < nc {
                            b.roi[*c] = *x;
                        }
                    }
                    b.poc = poc.clone();
                    base = Some(b);
                }
                let it = be(s, 0, 2)?;
                let psot = be(s, 2, 4)?;
                let fin = if psot == 0 { d.len() } else { (p + psot).min(d.len()) };
                let t = tiles.entry(it).or_insert_with(|| TileDatos { cod: base.clone().unwrap(), partes: vec![], ppt: vec![] });
                p += 2 + n;
                // cabecera de la parte
                let (mut coc_t, mut qcc_t) = (vec![], vec![]);
                let (mut cod_t, mut qcd_t) = (None, None);
                loop {
                    let m = be(d, p, 2)?;
                    if m == 0xff93 {
                        p += 2;
                        break;
                    }
                    let n = be(d, p + 2, 2)?;
                    let s = d.get(p + 4..p + 2 + n).ok_or(MAL)?;
                    let k = if nc > 256 { 2 } else { 1 };
                    match m {
                        0xff52 => {
                            let f = be(s, 0, 1)?;
                            t.cod.prog = be(s, 1, 1)? as u8;
                            t.cod.capas = be(s, 2, 2)?;
                            t.cod.mct = be(s, 4, 1)? == 1;
                            t.cod.sop = f & 2 != 0;
                            t.cod.eph = f & 4 != 0;
                            cod_t = Some(lee_cod(&s[5.min(s.len())..], f & 1 == 1)?);
                        }
                        0xff53 => coc_t.push((be(s, 0, k)?, lee_cod(&s[(k + 1).min(s.len())..], be(s, k, 1)? & 1 == 1)?)),
                        0xff5c => qcd_t = Some(lee_qcd(s)?),
                        0xff5d => qcc_t.push((be(s, 0, k)?, lee_qcd(&s[k.min(s.len())..])?)),
                        0xff5e => {
                            let c = be(s, 0, k)?;
                            if c < nc {
                                t.cod.roi[c] = be(s, k + 1, 1)? as u32;
                            }
                        }
                        0xff5f => t.cod.poc = lee_poc(s, nc),
                        0xff61 => t.ppt.push((be(s, 0, 1)?, &s[1..])),
                        _ => {}
                    }
                    p += 2 + n;
                }
                if let Some(c) = cod_t {
                    t.cod.cod = vec![c; nc];
                }
                for (i, c) in coc_t {
                    if i < nc {
                        t.cod.cod[i] = c;
                    }
                }
                if let Some(q) = qcd_t {
                    t.cod.qcd = vec![q; nc];
                }
                for (i, q) in qcc_t {
                    if i < nc {
                        t.cod.qcd[i] = q;
                    }
                }
                let fin = fin.max(p);
                t.partes.push(&d[p..fin]);
                p = fin;
                continue;
            }
            _ => {}
        }
        p += 2 + n;
    }
    let siz = siz.ok_or(MAL)?;
    let nc = siz.comps.len();
    let e = tiles.iter().flat_map(|t| t.1.cod.cod.iter().map(|c| c.niveles)).min().unwrap_or(0).min(mitades as usize);
    let dc = |v: usize| (v + (1 << e) - 1) >> e;
    let (w, h) = (dc(siz.x1) - dc(siz.x0), dc(siz.y1) - dc(siz.y0));
    if w == 0 || h == 0 || w.saturating_mul(h).saturating_mul(nc) > 1 << 29 {
        return Err("JPEG 2000 desmesurado");
    }
    // planos a la resolución de cada componente
    let dims: Vec<(usize, usize, usize, usize)> = siz
        .comps
        .iter()
        .map(|c| {
            let (x0, y0) = (dc(siz.x0.div_ceil(c.dx)), dc(siz.y0.div_ceil(c.dy)));
            (x0, y0, dc(siz.x1.div_ceil(c.dx)) - x0, dc(siz.y1.div_ceil(c.dy)) - y0)
        })
        .collect();
    let planos: Vec<std::sync::Mutex<Vec<i32>>> = dims.iter().map(|d| std::sync::Mutex::new(vec![0; d.2 * d.3])).collect();
    if tiles.is_empty() {
        return Err(MAL);
    }
    // muchas teselas: una por hilo; pocas: los hilos se reparten cada una por dentro
    let lista: Vec<_> = tiles.iter().collect();
    let (fuera, dentro) = if lista.len() >= 4 && siz.tw.saturating_mul(siz.th) <= 1 << 22 { (crate::hilos().min(lista.len()), 1) } else { (1, crate::hilos()) };
    let sig = std::sync::atomic::AtomicUsize::new(0);
    let trabaja = || {
        while let Some((it, t)) = lista.get(sig.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
            let Ok(v) = tile(&siz, **it, t, e, dentro) else { continue };
            for (c, (tc, dat)) in v.iter().enumerate() {
                let (x0, y0, pw, _) = dims[c];
                let tw = tc.x1 - tc.x0;
                let z = &siz.comps[c];
                let (off, mx) = (1i32 << (z.prec - 1), ((1i64 << z.prec) - 1) as i32);
                let mut pl = planos[c].lock().unwrap();
                for y in tc.y0..tc.y1 {
                    let o = &mut pl[(y - y0) * pw + tc.x0 - x0..][..tw];
                    for (a, b) in o.iter_mut().zip(&dat[(y - tc.y0) * tw..][..tw]) {
                        *a = b.saturating_add(off).clamp(0, mx);
                    }
                }
            }
        }
    };
    if fuera > 1 {
        std::thread::scope(|s| {
            for _ in 0..fuera {
                s.spawn(trabaja);
            }
        });
    } else {
        trabaja();
    }
    let planos: Vec<Vec<i32>> = planos.into_iter().map(|p| p.into_inner().unwrap_or_else(|e| e.into_inner())).collect();
    // a resolución completa
    let mut canales = vec![];
    for (c, pl) in planos.into_iter().enumerate() {
        let (x0, y0, pw, ph) = dims[c];
        let z = &siz.comps[c];
        if z.dx == 1 && z.dy == 1 {
            canales.push(pl);
            continue;
        }
        let mut o = vec![0; w * h];
        if pw > 0 && ph > 0 {
            for y in 0..h {
                let sy = ((y + dc(siz.y0)) / z.dy).saturating_sub(y0).min(ph - 1);
                for x in 0..w {
                    let sx = ((x + dc(siz.x0)) / z.dx).saturating_sub(x0).min(pw - 1);
                    o[y * w + x] = pl[sy * pw + sx];
                }
            }
        }
        canales.push(o);
    }
    let bits = siz.comps.iter().map(|c| c.prec).collect();
    let _ = nc;
    Ok(Jpx { w, h, canales, bits, espacio: Espacio::Otro, alfa: None, mitades: e as u32 })
}

fn tile(siz: &Siz, it: usize, t: &TileDatos, mitades: usize, hilos: usize) -> R<Vec<(TComp, Vec<i32>)>> {
    let ntx = (siz.x1 - siz.tx0).div_ceil(siz.tw);
    let (tp, tq) = (it % ntx, it / ntx);
    let x0 = (siz.tx0 + tp * siz.tw).max(siz.x0);
    let y0 = (siz.ty0 + tq * siz.th).max(siz.y0);
    let x1 = (siz.tx0 + (tp + 1) * siz.tw).min(siz.x1);
    let y1 = (siz.ty0 + (tq + 1) * siz.th).min(siz.y1);
    if x0 >= x1 || y0 >= y1 {
        return Err(MAL);
    }
    let mut comps = vec![];
    for (i, c) in siz.comps.iter().enumerate() {
        comps.push(montar(x0.div_ceil(c.dx), y0.div_ceil(c.dy), x1.div_ceil(c.dx), y1.div_ceil(c.dy), &t.cod.cod[i], &t.cod.qcd[i], c.prec)?);
    }
    let datos: Vec<u8> = t.partes.concat();
    let mut ppt = t.ppt.clone();
    ppt.sort_by_key(|p| p.0);
    let cabeceras: Option<Vec<u8>> = if ppt.is_empty() { None } else { Some(ppt.iter().flat_map(|p| p.1.iter().copied()).collect()) };
    paquetes(siz, &t.cod, &mut comps, &datos, cabeceras.as_deref(), (x0, y0, x1, y1));
    // las resoluciones que no hacen falta se quedan sin descomprimir
    for c in &mut comps {
        let n = c.res.len() - mitades;
        c.res.truncate(n);
        let r = &c.res[n - 1];
        (c.x0, c.y0, c.x1, c.y1) = (r.x0, r.y0, r.x1, r.y1);
    }
    // descomprimir los bloques
    let mut planos: Vec<Plano> = vec![];
    for (i, c) in comps.iter().enumerate() {
        planos.push(componente(c, &t.cod.cod[i], t.cod.roi[i], &datos, hilos));
    }
    let n0 = (comps[0].x1 - comps[0].x0) * (comps[0].y1 - comps[0].y0);
    if t.cod.mct && comps.len() >= 3 && comps[..3].iter().all(|c| (c.x1 - c.x0) * (c.y1 - c.y0) == n0) {
        let (a, r) = planos.split_at_mut(1);
        let (b, c) = r.split_at_mut(1);
        match (&mut a[0], &mut b[0], &mut c[0]) {
            (Plano::I(y), Plano::I(u), Plano::I(v)) => {
                for i in 0..n0 {
                    let g = y[i].wrapping_sub(u[i].wrapping_add(v[i]) >> 2);
                    let r = v[i].wrapping_add(g);
                    let b = u[i].wrapping_add(g);
                    y[i] = r;
                    u[i] = g;
                    v[i] = b;
                }
            }
            (Plano::F(y), Plano::F(u), Plano::F(v)) => {
                for i in 0..n0 {
                    let (yy, cb, cr) = (y[i], u[i], v[i]);
                    y[i] = yy + 1.402 * cr;
                    u[i] = yy - 0.344136 * cb - 0.714136 * cr;
                    v[i] = yy + 1.772 * cb;
                }
            }
            _ => {}
        }
    }
    Ok(comps
        .into_iter()
        .zip(planos)
        .map(|(c, p)| {
            let v = match p {
                Plano::I(v) => v,
                Plano::F(v) => v.into_iter().map(|x| (x + 0.5f32.copysign(x)) as i32).collect(),
            };
            (c, v)
        })
        .collect())
}

fn montar(x0: usize, y0: usize, x1: usize, y1: usize, cod: &Cod, q: &Qcd, prec: u32) -> R<TComp> {
    let nl = cod.niveles;
    let mut res = vec![];
    let mut total = 0usize;
    for r in 0..=nl {
        let e = nl - r;
        let dc = |v: usize, e: usize| if e >= 48 { (v > 0) as usize } else { (v + (1usize << e) - 1) >> e };
        let (rx0, ry0, rx1, ry1) = (dc(x0, e), dc(y0, e), dc(x1, e), dc(y1, e));
        let (ppx, ppy) = cod.prec[r];
        let cuenta = |a: usize, b: usize, p: u32| if b > a { b.div_ceil(1 << p) - (a >> p) } else { 0 };
        let (pw, ph) = (cuenta(rx0, rx1, ppx), cuenta(ry0, ry1, ppy));
        if r > 0 && (ppx == 0 || ppy == 0) {
            return Err(MAL);
        }
        total += pw * ph;
        if total > 1 << 22 {
            return Err(MAL);
        }
        let mut bandas = vec![];
        for o in if r == 0 { 0..1u8 } else { 1..4 } {
            // B-15
            let nb = if r == 0 { nl } else { nl - r + 1 };
            let (xo, yo) = ((o & 1) as usize, (o >> 1) as usize);
            let f = |v: usize, s: usize| {
                if nb == 0 {
                    v
                } else if nb >= 48 {
                    0
                } else {
                    (v + (1 << nb) - 1).saturating_sub(s << (nb - 1)) >> nb
                }
            };
            let (bx0, by0, bx1, by1) = (f(x0, xo), f(y0, yo), f(x1, xo), f(y1, yo));
            // paso de cuantificación
            let ib = if r == 0 { 0 } else { 3 * (r - 1) + o as usize };
            let (ex, man) = if q.estilo == 1 {
                let (e0, m0) = q.pasos[0];
                ((e0 + if r == 0 { 0 } else { 1 }).saturating_sub(r as u32), m0)
            } else {
                *q.pasos.get(ib).unwrap_or(q.pasos.last().unwrap())
            };
            let gan = [0, 1, 1, 2][o as usize];
            let paso = if cod.rev { 1.0 } else { 2f32.powi((prec + gan) as i32 - ex as i32) * (1.0 + man as f32 / 2048.0) };
            let mb = q.guarda + ex.max(1) - 1;
            // precintos y bloques
            let (px, py) = if r == 0 { (ppx, ppy) } else { (ppx - 1, ppy - 1) };
            let (cbw, cbh) = (cod.cbw.min(px), cod.cbh.min(py));
            let mut prec = Vec::with_capacity(pw * ph);
            for j in 0..ph {
                for i in 0..pw {
                    let base = |v: usize, p: u32, k: usize| ((v >> p) + k) << p;
                    let (qx, qy) = if r == 0 { (base(rx0, ppx, i), base(ry0, ppy, j)) } else { (base(rx0, ppx, i) / 2, base(ry0, ppy, j) / 2) };
                    let (ax0, ay0) = (qx.max(bx0), qy.max(by0));
                    let (ax1, ay1) = ((qx + (1 << px)).min(bx1), (qy + (1 << py)).min(by1));
                    if ax0 >= ax1 || ay0 >= ay1 {
                        prec.push(Precinto { cw: 0, ch: 0, bloques: vec![], inc: Arbol::default(), zbp: Arbol::default() });
                        continue;
                    }
                    let (c0, c1) = (ax0 >> cbw, ax1.div_ceil(1 << cbw));
                    let (f0, f1) = (ay0 >> cbh, ay1.div_ceil(1 << cbh));
                    let (cw, ch) = (c1 - c0, f1 - f0);
                    let mut bl = Vec::with_capacity(cw * ch);
                    for y in f0..f1 {
                        for x in c0..c1 {
                            bl.push(Bloque {
                                x0: (x << cbw).max(ax0),
                                y0: (y << cbh).max(ay0),
                                x1: ((x + 1) << cbw).min(ax1),
                                y1: ((y + 1) << cbh).min(ay1),
                                incluido: false,
                                ceros: 0,
                                lblock: 3,
                                pasadas: 0,
                                trozos: vec![],
                            });
                        }
                    }
                    prec.push(Precinto { cw, ch, bloques: bl, inc: Arbol::new(cw, ch), zbp: Arbol::new(cw, ch) });
                }
            }
            bandas.push(Banda { orient: o, x0: bx0, y0: by0, x1: bx1.max(bx0), y1: by1.max(by0), prec, mb, paso });
        }
        res.push(Res { x0: rx0, y0: ry0, x1: rx1, y1: ry1, ppx, ppy, pw, ph, bandas });
    }
    Ok(TComp { x0, y0, x1: x1.max(x0), y1: y1.max(y0), res })
}

struct Lector<'a> {
    d: &'a [u8],
    p: usize,
    cab: Option<(&'a [u8], usize)>,
}

fn paquetes(siz: &Siz, cod: &CodTile, comps: &mut [TComp], d: &[u8], cab: Option<&[u8]>, t: (usize, usize, usize, usize)) {
    let mut l = Lector { d, p: 0, cab: cab.map(|c| (c, 0)) };
    let maxr = comps.iter().map(|c| c.res.len()).max().unwrap_or(0);
    let nc = comps.len();
    let pocs = if cod.poc.is_empty() { vec![Poc { r0: 0, c0: 0, l1: cod.capas, r1: maxr, c1: nc, prog: cod.prog }] } else { cod.poc.clone() };
    // capa por la que va cada precinto
    let mut hecho: std::collections::HashMap<(usize, usize, usize), usize> = Default::default();
    let mut uno = |l: &mut Lector, comps: &mut [TComp], la: usize, r: usize, c: usize, k: usize| -> bool {
        let h = hecho.entry((c, r, k)).or_insert(0);
        if la < *h {
            return true;
        }
        *h = la + 1;
        paquete(l, cod, &mut comps[c].res[r], k, la, &cod.cod[c]).is_some()
    };
    for po in pocs {
        let r1 = po.r1.min(maxr);
        let c1 = po.c1.min(nc);
        let l1 = po.l1.min(cod.capas);
        match po.prog {
            0 | 1 => {
                let (a, b) = if po.prog == 0 { (l1, r1) } else { (r1, l1) };
                for i in if po.prog == 0 { 0 } else { po.r0 }..a {
                    for j in if po.prog == 0 { po.r0 } else { 0 }..b {
                        let (la, r) = if po.prog == 0 { (i, j) } else { (j, i) };
                        for c in po.c0..c1 {
                            if r >= comps[c].res.len() {
                                continue;
                            }
                            for k in 0..comps[c].res[r].pw * comps[c].res[r].ph {
                                if !uno(&mut l, comps, la, r, c, k) {
                                    return;
                                }
                            }
                        }
                    }
                }
            }
            _ => {
                // posiciones de todos los precintos, ordenadas como toca
                let mut v: Vec<(usize, usize, usize, usize, usize, usize)> = vec![];
                for c in po.c0..c1 {
                    let nl = comps[c].res.len();
                    for r in po.r0..r1.min(nl) {
                        let re = &comps[c].res[r];
                        let e = nl - 1 - r;
                        let z = &siz.comps[c];
                        for k in 0..re.pw * re.ph {
                            let (i, j) = (k % re.pw, k / re.pw);
                            let x = if i == 0 { t.0 } else { (((re.x0 >> re.ppx) + i) << re.ppx << e) * z.dx };
                            let y = if j == 0 { t.1 } else { (((re.y0 >> re.ppy) + j) << re.ppy << e) * z.dy };
                            v.push(match po.prog {
                                2 => (r, y, x, c, 0, k),
                                3 => (y, x, c, r, 0, k),
                                _ => (c, y, x, r, 0, k),
                            });
                        }
                    }
                }
                v.sort();
                for e in v {
                    let (r, c) = match po.prog {
                        2 => (e.0, e.3),
                        3 => (e.3, e.2),
                        _ => (e.3, e.0),
                    };
                    for la in 0..l1 {
                        if !uno(&mut l, comps, la, r, c, e.5) {
                            return;
                        }
                    }
                }
            }
        }
    }
}

fn paquete(l: &mut Lector, ct: &CodTile, res: &mut Res, k: usize, capa: usize, cod: &Cod) -> Option<()> {
    if l.p >= l.d.len() {
        return None;
    }
    if l.d[l.p..].starts_with(&[0xff, 0x91]) {
        l.p += 6;
    }
    let _ = ct.sop;
    let (hd, hp) = match l.cab {
        Some((d, p)) => (d, p),
        None => (l.d, l.p),
    };
    let mut b = Cab { d: hd, p: hp, b: 0, n: 0, fin: false };
    let mut lista: Vec<(usize, usize, usize, u32)> = vec![];
    if b.bit() == 1 {
        for (bi, ba) in res.bandas.iter_mut().enumerate() {
            let pr = &mut ba.prec[k];
            for i in 0..pr.cw * pr.ch {
                let (x, y) = (i % pr.cw, i / pr.cw);
                let bl = &mut pr.bloques[i];
                let inc = if bl.incluido {
                    b.bit() == 1
                } else {
                    pr.inc.menor(&mut b, x, y, capa as u32 + 1)
                };
                if !inc {
                    continue;
                }
                if !bl.incluido {
                    bl.incluido = true;
                    bl.ceros = pr.zbp.valor(&mut b, x, y);
                }
                let mut n = if b.bit() == 0 {
                    1
                } else if b.bit() == 0 {
                    2
                } else {
                    match b.bits(2) {
                        3 => match b.bits(5) {
                            31 => 37 + b.bits(7),
                            v => 6 + v,
                        },
                        v => 3 + v,
                    }
                };
                while b.bit() == 1 {
                    bl.lblock += 1;
                    if b.fin {
                        return None;
                    }
                }
                // un trozo por cada terminación
                while n > 0 {
                    let m = hasta_corte(cod.estilo, bl.pasadas).min(n);
                    let nb = bl.lblock + (31 - m.leading_zeros());
                    let largo = b.bits(nb.min(32)) as usize;
                    lista.push((bi, i, largo, m));
                    bl.pasadas += m;
                    n -= m;
                }
                if b.fin {
                    return None;
                }
            }
        }
    }
    b.acaba();
    let mut hp = b.p;
    if hd.get(hp..).is_some_and(|d| d.starts_with(&[0xff, 0x92])) {
        hp += 2;
    }
    match &mut l.cab {
        Some(c) => c.1 = hp,
        None => l.p = hp,
    }
    for (bi, i, largo, m) in lista {
        let ini = l.p.min(l.d.len());
        let fin = (l.p + largo).min(l.d.len());
        res.bandas[bi].prec[k].bloques[i].trozos.push((ini, fin, m));
        l.p += largo;
    }
    Some(())
}

/// Cuántas pasadas quedan hasta la próxima terminación.
fn hasta_corte(estilo: u8, pasadas: u32) -> u32 {
    if estilo & 4 != 0 {
        1
    } else if estilo & 1 != 0 {
        if pasadas < 10 {
            10 - pasadas
        } else if (pasadas - 10) % 3 == 0 {
            2
        } else if (pasadas - 10) % 3 == 1 {
            // dentro de las dos crudas: no debería empezar aquí, pero por si acaso
            1
        } else {
            1
        }
    } else {
        u32::MAX
    }
}

enum Plano {
    I(Vec<i32>),
    F(Vec<f32>),
}

fn componente(c: &TComp, cod: &Cod, roi: u32, d: &[u8], hilos: usize) -> Plano {
    let (w, h) = (c.x1 - c.x0, c.y1 - c.y0);
    let n = w * h;
    // todos los bloques, repartidos entre hilos; cada uno devuelve sus coeficientes
    struct Tarea<'a> {
        b: &'a Bloque,
        ba: &'a Banda,
        ox: usize,
        oy: usize,
    }
    let mut ts = vec![];
    for (r, re) in c.res.iter().enumerate() {
        for ba in &re.bandas {
            // dónde va cada subbanda en el plano: LL arriba a la izquierda
            let (dx, dy) = if r == 0 {
                (0, 0)
            } else {
                let p = &c.res[r - 1];
                (if ba.orient & 1 == 1 { p.x1 - p.x0 } else { 0 }, if ba.orient & 2 == 2 { p.y1 - p.y0 } else { 0 })
            };
            for p in &ba.prec {
                for b in &p.bloques {
                    if !b.trozos.is_empty() {
                        ts.push(Tarea { b, ba, ox: dx + b.x0 - ba.x0, oy: dy + b.y0 - ba.y0 });
                    }
                }
            }
        }
    }
    let nh = if ts.len() > 16 { hilos } else { 1 };
    let sig = std::sync::atomic::AtomicUsize::new(0);
    let sal = std::sync::Mutex::new((if cod.rev { vec![0i32; n] } else { vec![] }, if cod.rev { vec![] } else { vec![0f32; n] }));
    std::thread::scope(|s| {
        let ir = || {
            let mut t1 = T1::default();
            loop {
                let i = sig.fetch_add(4, std::sync::atomic::Ordering::Relaxed);
                if i >= ts.len() {
                    break;
                }
                for t in &ts[i..(i + 4).min(ts.len())] {
                    t1.bloque(t.b, t.ba, cod.estilo, d);
                    let (bw, bh) = (t.b.x1 - t.b.x0, t.b.y1 - t.b.y0);
                    let mut g = sal.lock().unwrap();
                    for y in 0..bh {
                        for x in 0..bw {
                            // el valor lleva un bit de más: el medio del redondeo
                            let (mut m, s) = t1.valor(x, y);
                            if roi > 0 && m >> 1 >= 1u32.checked_shl(roi).unwrap_or(u32::MAX) {
                                m >>= roi;
                            }
                            let i = (t.oy + y) * w + t.ox + x;
                            if i >= n {
                                continue;
                            }
                            if cod.rev {
                                let v = (m >> 1) as i32;
                                g.0[i] = if s { -v } else { v };
                            } else {
                                let v = m as f32 * 0.5 * t.ba.paso;
                                g.1[i] = if s { -v } else { v };
                            }
                        }
                    }
                }
            }
        };
        for _ in 1..nh {
            s.spawn(ir);
        }
        ir();
    });
    let (mut vi, mut vf) = sal.into_inner().unwrap();
    for r in 1..c.res.len() {
        let re = &c.res[r];
        if cod.rev {
            ondicula(&mut vi, w, re, hilos, |l, p| sintesis53(l, p));
        } else {
            ondicula(&mut vf, w, re, hilos, |l, p| sintesis97(l, p));
        }
    }
    if cod.rev {
        Plano::I(vi)
    } else {
        Plano::F(vf)
    }
}

/// Cuántas filas o columnas se hacen a la vez.
const LOTE: usize = 8;

/// Un nivel de la ondícula inversa. `v` tiene las subbandas de este nivel en su esquina.
fn ondicula<T: Copy + Default + Send + Sync>(v: &mut [T], paso: usize, re: &Res, hilos: usize, f: impl Fn(&mut [[T; LOTE]], usize) + Sync) {
    let (w, h) = (re.x1 - re.x0, re.y1 - re.y0);
    if w == 0 || h == 0 {
        return;
    }
    let nh = if w * h > 60_000 { hilos } else { 1 };
    let (px, py) = (re.x0 & 1, re.y0 & 1);
    let f = &f;
    // filas
    let nl = re.x1.div_ceil(2) - re.x0.div_ceil(2);
    let por = h.div_ceil(nh).next_multiple_of(LOTE);
    let v = &mut v[..(h - 1) * paso + w];
    let filas = |tr: &mut [T]| {
        let mut t = vec![[T::default(); LOTE]; w];
        for g in tr.chunks_mut(paso * LOTE) {
            for (k, fila) in g.chunks_mut(paso).enumerate() {
                for (i, x) in fila[..nl].iter().enumerate() {
                    t[2 * i + px][k] = *x;
                }
                for (i, x) in fila[nl..w].iter().enumerate() {
                    t[2 * i + 1 - px][k] = *x;
                }
            }
            f(&mut t, px);
            for (k, fila) in g.chunks_mut(paso).enumerate() {
                for (x, t) in fila[..w].iter_mut().zip(&t) {
                    *x = t[k];
                }
            }
        }
    };
    if nh > 1 {
        std::thread::scope(|s| {
            for tr in v.chunks_mut(por * paso) {
                s.spawn(|| filas(tr));
            }
        });
    } else {
        filas(v);
    }
    // columnas
    let nl = re.y1.div_ceil(2) - re.y0.div_ceil(2);
    struct Todo<T>(*mut T);
    unsafe impl<T> Sync for Todo<T> {}
    let p = &Todo(v.as_mut_ptr());
    let columnas = |x0: usize, x1: usize| {
        let mut t = vec![[T::default(); LOTE]; h];
        for x in (x0..x1).step_by(LOTE) {
            let n = (x1 - x).min(LOTE);
            for y in 0..h {
                let d = if y < nl { 2 * y + py } else { 2 * (y - nl) + 1 - py };
                // SAFETY: (x + n, y) está dentro de `v`, y cada hilo toca solo sus columnas
                t[d][..n].copy_from_slice(unsafe { std::slice::from_raw_parts(p.0.add(y * paso + x), n) });
            }
            f(&mut t, py);
            for (y, t) in t.iter().enumerate() {
                // SAFETY: igual que arriba
                unsafe { std::slice::from_raw_parts_mut(p.0.add(y * paso + x), n) }.copy_from_slice(&t[..n]);
            }
        }
    };
    if nh > 1 {
        let por = w.div_ceil(nh).next_multiple_of(LOTE);
        std::thread::scope(|s| {
            let columnas = &columnas;
            for x in (0..w).step_by(por) {
                s.spawn(move || columnas(x, (x + por).min(w)));
            }
        });
    } else {
        columnas(0, w);
    }
}

/// `t[i] = f(t[i], vecino de antes, vecino de después)` de dos en dos desde `ini`; en los extremos, el otro vecino hace de los dos.
#[inline(always)]
fn alza<T: Copy>(t: &mut [[T; LOTE]], ini: usize, f: impl Fn(T, T, T) -> T) {
    let n = t.len();
    let mut i = ini;
    while i < n {
        let a = t[if i == 0 { 1 } else { i - 1 }];
        let b = t[if i + 1 == n { n - 2 } else { i + 1 }];
        let v = &mut t[i];
        for k in 0..LOTE {
            v[k] = f(v[k], a[k], b[k]);
        }
        i += 2;
    }
}
/// `p`: paridad de la primera muestra (0, par: es de la banda baja).
fn sintesis53(t: &mut [[i32; LOTE]], p: usize) {
    if t.len() == 1 {
        if p == 1 {
            t[0] = t[0].map(|x| x >> 1);
        }
        return;
    }
    alza(t, p, |x, a, b| x.wrapping_sub(a.wrapping_add(b).wrapping_add(2) >> 2));
    alza(t, 1 - p, |x, a, b| x.wrapping_add(a.wrapping_add(b) >> 1));
}
fn sintesis97(t: &mut [[f32; LOTE]], p: usize) {
    if t.len() == 1 {
        if p == 1 {
            t[0] = t[0].map(|x| x * 0.5);
        }
        return;
    }
    const K: f32 = 1.230_174_1;
    for (i, v) in t.iter_mut().enumerate() {
        let k = if i & 1 == p { K } else { 1.0 / K };
        for x in v {
            *x *= k;
        }
    }
    for (ini, c) in [(p, 0.443_506_85f32), (1 - p, 0.882_911_1), (p, -0.052_980_12), (1 - p, -1.586_134_3)] {
        alza(t, ini, |x, a, b| x - c * (a + b));
    }
}

// ---- nivel 1: los planos de bits de cada bloque ----

const SIG: u8 = 1;
const VIS: u8 = 2;
const REF: u8 = 4;
const NEG: u8 = 8;

#[derive(Default)]
struct T1 {
    w: usize,
    h: usize,
    est: Vec<u8>, // con un marco de uno
    /// Qué vecinos de cada uno son ya significativos, un bit cada uno. Con el mismo marco.
    viz: Vec<u8>,
    mag: Vec<u32>,
    bajo: u32, // último plano leído, para el punto medio
    np: Vec<u8>,
}

enum Ent<'a> {
    Mq(Mq<'a>),
    Crudo(Cab<'a>),
}

/// Los vecinos de debajo, que no cuentan en el modo causal.
const ABAJO: u8 = 2 | 64 | 128;
/// El contexto de cada combinación de vecinos, según la orientación de la banda.
fn contextos(o: u8) -> &'static [u8; 256] {
    static T: std::sync::OnceLock<[[u8; 256]; 4]> = std::sync::OnceLock::new();
    &T.get_or_init(|| {
        std::array::from_fn(|o| {
            std::array::from_fn(|b| {
                let q = |m: usize| (b & m).count_ones();
                contexto(o as u8, q(4 | 8), q(1 | 2), q(16 | 32 | 64 | 128)) as u8
            })
        })
    })[o as usize & 3]
}
fn contexto(o: u8, mut h: u32, mut v: u32, d: u32) -> usize {
    if o == 3 {
        let hv = h + v;
        return match d {
            0 => hv.min(2) as usize,
            1 => 3 + hv.min(2) as usize,
            2 => 6 + hv.min(1) as usize,
            _ => 8,
        };
    }
    if o == 1 {
        std::mem::swap(&mut h, &mut v);
    }
    match (h, v, d) {
        (2, _, _) => 8,
        (1, 1.., _) => 7,
        (1, 0, 1..) => 6,
        (1, 0, 0) => 5,
        (0, 2, _) => 4,
        (0, 1, _) => 3,
        (0, 0, d) => d.min(2) as usize,
        _ => 8,
    }
}

impl T1 {
    /// (magnitud × 2 con el medio del redondeo, ¿negativo?)
    fn valor(&self, x: usize, y: usize) -> (u32, bool) {
        let m = self.mag[y * self.w + x];
        let e = self.est[(y + 1) * (self.w + 2) + x + 1];
        if m == 0 {
            return (0, false);
        }
        let b = self.np[y * self.w + x] as u32;
        // el centro del intervalo que queda por debajo del último bit conocido
        (m << 1 | 1 << b.min(31), e & NEG != 0)
    }

    fn bloque(&mut self, b: &Bloque, ba: &Banda, estilo: u8, d: &[u8]) {
        self.w = b.x1 - b.x0;
        self.h = b.y1 - b.y0;
        self.est.clear();
        self.est.resize((self.w + 2) * (self.h + 2), 0);
        self.viz.clear();
        self.viz.resize((self.w + 2) * (self.h + 2), 0);
        self.mag.clear();
        self.mag.resize(self.w * self.h, 0);
        self.np.clear();
        self.np.resize(self.w * self.h, 0);
        self.bajo = 0;
        if ba.mb <= b.ceros || ba.mb - b.ceros > 30 {
            return;
        }
        let mut plano = ba.mb - b.ceros - 1;
        let mut cx = [0u8; 19];
        let inicia = |cx: &mut [Cx; 19]| {
            *cx = [0; 19];
            cx[0] = 4 << 1;
            cx[17] = 3 << 1;
            cx[18] = 46 << 1;
        };
        inicia(&mut cx);
        // se juntan los trozos que comparten terminación
        let mut seg: Vec<(Vec<u8>, u32)> = vec![];
        let mut hechas = 0;
        let mut faltan = 0;
        for &(a, z, n) in &b.trozos {
            if faltan == 0 {
                faltan = hasta_corte(estilo, hechas);
                seg.push((vec![], 0));
            }
            let s = seg.last_mut().unwrap();
            s.0.extend_from_slice(&d[a..z]);
            s.1 += n;
            hechas += n;
            faltan = faltan.saturating_sub(n);
        }
        let mut paso = 2; // la primera pasada es de limpieza
        let mut num = 0;
        for (dat, n) in &seg {
            let crudo = estilo & 1 != 0 && num >= 10 && paso < 2;
            let mut e = if crudo { Ent::Crudo(Cab { d: dat, p: 0, b: 0, n: 0, fin: false }) } else { Ent::Mq(Mq::new(dat)) };
            for _ in 0..*n {
                match paso {
                    0 => self.significancia(&mut e, &mut cx, plano, ba.orient, estilo & 8 != 0),
                    1 => self.refinar(&mut e, &mut cx, plano, estilo & 8 != 0),
                    _ => {
                        if let Ent::Mq(m) = &mut e {
                            self.limpieza(m, &mut cx, plano, ba.orient, estilo & 8 != 0);
                            if estilo & 32 != 0 {
                                for _ in 0..4 {
                                    m.bit(&mut cx[18]);
                                }
                            }
                        }
                    }
                }
                if estilo & 2 != 0 {
                    inicia(&mut cx);
                }
                num += 1;
                paso += 1;
                if paso == 3 {
                    paso = 0;
                    if plano == 0 {
                        return;
                    }
                    plano -= 1;
                }
            }
        }
    }

    /// Marca un coeficiente como significativo y se lo dice a sus vecinos.
    #[inline(always)]
    fn marca(&mut self, i: usize) {
        self.est[i] |= SIG;
        let s = self.w + 2;
        let v = &mut self.viz[i - s - 1..i + s + 2];
        v[0] |= 128;
        v[1] |= 2;
        v[2] |= 64;
        v[s] |= 8;
        v[s + 2] |= 4;
        v[2 * s] |= 32;
        v[2 * s + 1] |= 1;
        v[2 * s + 2] |= 16;
    }
    #[inline(always)]
    fn signo(&mut self, m: &mut Mq, cx: &mut [Cx; 19], i: usize, causal: bool) {
        let s = self.w + 2;
        let e = &self.est;
        let v = |j: usize| -> i32 {
            if e[j] & SIG == 0 {
                0
            } else if e[j] & NEG != 0 {
                -1
            } else {
                1
            }
        };
        let h = (v(i - 1) + v(i + 1)).clamp(-1, 1);
        let ve = (v(i - s) + if causal { 0 } else { v(i + s) }).clamp(-1, 1);
        let (c, x) = match (h, ve) {
            (1, 1) => (13, 0),
            (1, 0) => (12, 0),
            (1, -1) => (11, 0),
            (0, 1) => (10, 0),
            (0, 0) => (9, 0),
            (0, -1) => (10, 1),
            (-1, 1) => (11, 1),
            (-1, 0) => (12, 1),
            _ => (13, 1),
        };
        if m.bit(&mut cx[c]) ^ x == 1 {
            self.est[i] |= NEG;
        }
    }
    fn significancia(&mut self, e: &mut Ent, cx: &mut [Cx; 19], pl: u32, o: u8, vc: bool) {
        let (w, h) = (self.w, self.h);
        let tabla = contextos(o);
        for y0 in (0..h).step_by(4) {
            for x in 0..w {
                for y in y0..(y0 + 4).min(h) {
                    let i = (y + 1) * (w + 2) + x + 1;
                    let mut v = self.viz[i];
                    if v == 0 || self.est[i] & SIG != 0 {
                        continue;
                    }
                    let ca = vc && y == y0 + 3;
                    if ca {
                        v &= !ABAJO;
                        if v == 0 {
                            continue;
                        }
                    }
                    let b = match e {
                        Ent::Mq(m) => m.bit(&mut cx[tabla[v as usize] as usize]),
                        Ent::Crudo(r) => r.bit(),
                    };
                    let j = y * w + x;
                    self.np[j] = pl as u8;
                    if b == 1 {
                        match e {
                            Ent::Mq(m) => self.signo(m, cx, i, ca),
                            Ent::Crudo(r) => {
                                if r.bit() == 1 {
                                    self.est[i] |= NEG;
                                }
                            }
                        }
                        self.mag[j] = 1 << pl;
                        self.marca(i);
                    }
                    self.est[i] |= VIS;
                }
            }
        }
    }
    fn refinar(&mut self, e: &mut Ent, cx: &mut [Cx; 19], pl: u32, vc: bool) {
        let (w, h) = (self.w, self.h);
        for y0 in (0..h).step_by(4) {
            for x in 0..w {
                for y in y0..(y0 + 4).min(h) {
                    let i = (y + 1) * (w + 2) + x + 1;
                    if self.est[i] & (SIG | VIS) != SIG {
                        continue;
                    }
                    let b = match e {
                        Ent::Mq(m) => {
                            let c = if self.est[i] & REF != 0 {
                                16
                            } else {
                                let v = if vc && y == y0 + 3 { self.viz[i] & !ABAJO } else { self.viz[i] };
                                14 + (v != 0) as usize
                            };
                            m.bit(&mut cx[c])
                        }
                        Ent::Crudo(r) => r.bit(),
                    };
                    self.mag[y * w + x] |= b << pl;
                    self.np[y * w + x] = pl as u8;
                    self.est[i] |= REF;
                }
            }
        }
    }
    fn limpieza(&mut self, m: &mut Mq, cx: &mut [Cx; 19], pl: u32, o: u8, vc: bool) {
        let (w, h) = (self.w, self.h);
        let tabla = contextos(o);
        for y0 in (0..h).step_by(4) {
            for x in 0..w {
                let mut y = y0;
                let mut ya = false; // el primero ya se sabe significativo
                if y0 + 4 <= h
                    && (0..4).all(|k| {
                        let i = (y0 + k + 1) * (w + 2) + x + 1;
                        self.est[i] & (SIG | VIS) == 0 && if vc && k == 3 { self.viz[i] & !ABAJO == 0 } else { self.viz[i] == 0 }
                    })
                {
                    if m.bit(&mut cx[17]) == 0 {
                        continue;
                    }
                    let r = m.bit(&mut cx[18]) << 1;
                    let r = r | m.bit(&mut cx[18]);
                    y = y0 + r as usize;
                    ya = true;
                }
                while y < (y0 + 4).min(h) {
                    let i = (y + 1) * (w + 2) + x + 1;
                    if self.est[i] & (SIG | VIS) == 0 {
                        let ca = vc && y == y0 + 3;
                        let b = if ya { 1 } else { m.bit(&mut cx[tabla[if ca { self.viz[i] & !ABAJO } else { self.viz[i] } as usize] as usize]) };
                        if b == 1 {
                            self.signo(m, cx, i, ca);
                            self.mag[y * w + x] = 1 << pl;
                            self.np[y * w + x] = pl as u8;
                            self.marca(i);
                        }
                    }
                    ya = false;
                    y += 1;
                }
            }
        }
        for e in self.est.iter_mut() {
            *e &= !VIS;
        }
    }
}
