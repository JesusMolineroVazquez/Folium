//! Imágenes: de los datos del PDF a píxeles RGB o gris de 8 bits, con su opacidad.
use crate::color::Cs;
use crate::doc::Doc;
use crate::filters::flate::{Estado, Inflater};
use crate::filters::{self, ccitt, dct, jbig2, jpx, Params};
use crate::obj::{Obj, Stream};
use std::sync::{Arc, Mutex};

/// Un plano de 8 bits.
#[derive(Debug, Default)]
pub struct Plano {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
    reducido: Mutex<Option<(usize, usize, Arc<Plano>)>>,
}
impl Plano {
    pub fn new(w: usize, h: usize, px: Vec<u8>) -> Plano {
        Plano { w, h, px, reducido: Default::default() }
    }
    pub fn a_menos(&self, kx: usize, ky: usize) -> Arc<Plano> {
        let mut c = self.reducido.lock().unwrap();
        if let Some((x, y, i)) = c.as_ref() {
            if (*x, *y) == (kx, ky) {
                return i.clone();
            }
        }
        let (w, h, px) = promedia(self.w, self.h, 1, &self.px, kx, ky);
        let i = Arc::new(Plano::new(w, h, px));
        *c = Some((kx, ky, i.clone()));
        i
    }
}
#[derive(Debug, Default)]
pub struct Imagen {
    pub w: usize,
    pub h: usize,
    /// 1 (gris, o cobertura si es una plantilla) o 3.
    pub n: usize,
    pub px: Vec<u8>,
    pub alfa: Option<Arc<Plano>>,
    /// Cuántos píxeles de la original hay en cada uno de estos.
    pub red: (usize, usize),
    /// La última versión reducida, para dibujarla girada y pequeña.
    reducida: Mutex<Option<(usize, usize, Arc<Imagen>)>>,
}
impl Imagen {
    /// Promediando de `kx` en `kx` y de `ky` en `ky`.
    pub fn a_menos(&self, kx: usize, ky: usize) -> Arc<Imagen> {
        let mut c = self.reducida.lock().unwrap();
        if let Some((x, y, i)) = c.as_ref() {
            if (*x, *y) == (kx, ky) {
                return i.clone();
            }
        }
        let (w, h, px) = promedia(self.w, self.h, self.n, &self.px, kx, ky);
        let i = Arc::new(Imagen { w, h, n: self.n, px, ..Default::default() });
        *c = Some((kx, ky, i.clone()));
        i
    }
    fn bytes(&self) -> usize {
        self.px.len() + self.alfa.as_ref().map_or(0, |a| a.px.len())
    }
}

fn promedia(w: usize, h: usize, n: usize, px: &[u8], kx: usize, ky: usize) -> (usize, usize, Vec<u8>) {
    let (w2, h2) = (w.div_ceil(kx), h.div_ceil(ky));
    let mut o = vec![0u8; w2 * h2 * n];
    if w * h == 0 {
        return (w2, h2, o);
    }
    let bloque = h2.div_ceil(if w * h > 1 << 20 { crate::hilos() } else { 1 });
    std::thread::scope(|s| {
        for (b, o) in o.chunks_mut(bloque * w2 * n).enumerate() {
            let mut corre = move || {
                let mut suma = vec![0u32; w2 * n];
                for (j, o) in o.chunks_exact_mut(w2 * n).enumerate() {
                    let y = (b * bloque + j) * ky;
                    let filas = ky.min(h - y);
                    suma.fill(0);
                    for f in px[y * w * n..(y + filas) * w * n].chunks_exact(w * n) {
                        for (s, p) in suma.chunks_exact_mut(n).zip(f.chunks(kx * n)) {
                            for q in p.chunks_exact(n) {
                                for i in 0..n {
                                    s[i] += q[i] as u32;
                                }
                            }
                        }
                    }
                    for (x, (o, s)) in o.iter_mut().zip(&suma).enumerate() {
                        let k = (kx.min(w - x / n * kx) * filas) as u32;
                        *o = ((s + k / 2) / k) as u8;
                    }
                }
            };
            if bloque >= h2 {
                corre();
            } else {
                s.spawn(corre);
            }
        }
    });
    (w2, h2, o)
}

/// Una imagen del documento, sin descomprimir todavía.
pub struct Ref {
    pub s: Arc<Stream>,
    /// El objeto y la marca de `color::marca`.
    pub id: (u32, u64),
    pub w: usize,
    pub h: usize,
    pub plantilla: bool,
    cs: Option<Arc<Cs>>,
    bpc: usize,
    decode: Option<Vec<f64>>,
    smask: Option<Arc<Ref>>,
    mascara: Option<Arc<Ref>>,
    clave: Option<Vec<i64>>,
    matte: Option<Vec<f64>>,
    smask_dentro: bool,
    hecha: Mutex<Option<Arc<Imagen>>>,
    /// Mientras un hilo la descomprime, los demás esperan en vez de repetir el trabajo.
    turno: Mutex<()>,
}

/// A partir de aquí, si se va a ver pequeña, se reduce mientras se descomprime.
pub const GRANDE: usize = 1 << 25;
#[cfg(target_os = "android")]
const CACHE: usize = 160 << 20;
#[cfg(not(target_os = "android"))]
const CACHE: usize = 700 << 20;

impl Ref {
    pub fn new(doc: &Doc, s: &Arc<Stream>, res: &Obj) -> Option<Ref> {
        Self::rec(doc, s, res, false, 0)
    }
    fn rec(doc: &Doc, s: &Arc<Stream>, res: &Obj, es_mascara: bool, prof: usize) -> Option<Ref> {
        let d = &s.dict;
        let plantilla = doc.at2(d, "ImageMask", "IM").bool().unwrap_or(false) || es_mascara && prof == 2;
        let w = doc.at2(d, "Width", "W").num().unwrap_or(0.0).max(0.0) as usize;
        let h = doc.at2(d, "Height", "H").num().unwrap_or(0.0).max(0.0) as usize;
        if w > 1 << 26 || h > 1 << 26 {
            return None;
        }
        let ocs = if d.has("ColorSpace") { d.get("ColorSpace").clone() } else { d.get("CS").clone() };
        let cs = if plantilla || ocs.is_null() { None } else { Cs::new(doc, &ocs, res) };
        let bpc = if plantilla { 1 } else { doc.at2(d, "BitsPerComponent", "BPC").int().unwrap_or(8) };
        let bpc = if matches!(bpc, 1 | 2 | 4 | 8 | 16) { bpc as usize } else { 8 };
        let mut r = Ref {
            s: s.clone(),
            id: (s.id.0, if cs.is_some() { crate::color::marca(doc, res) } else { 0 }),
            w,
            h,
            plantilla,
            cs,
            bpc,
            decode: doc.nums(&doc.at2(d, "Decode", "D")),
            smask: None,
            mascara: None,
            clave: None,
            matte: None,
            smask_dentro: doc.at(d, "SMaskInData").int().unwrap_or(0) > 0,
            hecha: Mutex::new(None),
            turno: Mutex::new(()),
        };
        if prof == 0 && !plantilla {
            if let Some(m) = doc.at(d, "SMask").as_stream() {
                r.matte = doc.nums(&doc.at(&m.dict, "Matte"));
                r.smask = Self::rec(doc, m, &Obj::Null, true, 1).map(Arc::new);
            }
            match doc.at(d, "Mask") {
                // una máscara que no dice ImageMask es un gris cualquiera: vale como máscara blanda
                Obj::Stream(m) if r.smask.is_none() && m.dict.has("ColorSpace") && !doc.at2(&m.dict, "ImageMask", "IM").bool().unwrap_or(false) => {
                    r.smask = Self::rec(doc, &m, &Obj::Null, true, 1).map(Arc::new)
                }
                Obj::Stream(m) if r.smask.is_none() => r.mascara = Self::rec(doc, &m, &Obj::Null, true, 2).map(Arc::new),
                Obj::Array(v) if r.smask.is_none() => r.clave = Some(v.iter().map(|o| doc.resolve(o).num().unwrap_or(0.0) as i64).collect()),
                _ => {}
            }
        }
        Some(r)
    }
    /// ¿Trae máscara blanda? Entonces la del estado gráfico no cuenta (11.6.5.3).
    pub fn manda_la_suya(&self) -> bool {
        self.smask_dentro || self.s.dict.has("SMask") && self.smask.is_some()
    }
    /// ¿Lleva opacidad propia?
    pub fn con_alfa(&self) -> bool {
        self.smask.is_some() || self.mascara.is_some() || self.clave.is_some() || self.smask_dentro
    }
    /// Los píxeles, sabiendo que se va a ver a unos `tw`×`th`, y si derecha o girada.
    pub fn carga(&self, doc: &Doc, tw: f64, th: f64, recta: bool) -> Arc<Imagen> {
        let red = self.reduccion(tw, th, recta);
        if let Some(i) = self.ya(doc, red) {
            return i;
        }
        let _t = self.turno.lock();
        if let Some(i) = self.ya(doc, red) {
            return i;
        }
        let i = Arc::new(self.descomprime(doc, red, tw, th, recta));
        if self.id.0 != 0 {
            let mut c = doc.cachés.imagenes.lock().unwrap();
            let mut total: usize = c.values().map(|i| i.bytes()).sum::<usize>() + i.bytes();
            if total > CACHE {
                c.retain(|_, v| {
                    if total > CACHE / 2 {
                        total -= v.bytes();
                        return false;
                    }
                    true
                });
            }
            c.insert(self.id, i.clone());
        }
        // aunque se vacíe la caché, mientras se dibuja esta página sigue a mano
        *self.hecha.lock().unwrap() = Some(i.clone());
        i
    }
    fn ya(&self, doc: &Doc, red: (usize, usize)) -> Option<Arc<Imagen>> {
        let vale = |i: &Arc<Imagen>| i.red.0 <= red.0 && i.red.1 <= red.1;
        if let Some(i) = self.hecha.lock().unwrap().as_ref().filter(|i| vale(i)) {
            return Some(i.clone());
        }
        if self.id.0 != 0 {
            return doc.cachés.imagenes.lock().unwrap().get(&self.id).filter(|i| vale(i)).cloned();
        }
        None
    }
    fn reduccion(&self, tw: f64, th: f64, recta: bool) -> (usize, usize) {
        // las JPEG 2000 cuestan mucho y se pueden pedir a menor tamaño
        let jpx = match self.s.dict.get("Filter") {
            Obj::Array(a) => a.iter().any(|f| f.is_name("JPXDecode")),
            o => o.is_name("JPXDecode"),
        };
        if self.w.saturating_mul(self.h) < if jpx { 1 << 21 } else { GRANDE } {
            return (1, 1);
        }
        // Girada se vuelve a reducir hasta dejar dos por píxel. Derecha, cuantos más queden menos se nota que los bordes de los
        // bloques no coincidan con los de los píxeles; y si pueden coincidir, que coincidan.
        let k = |n: usize, t: f64| {
            let q = n as f64 / t.max(1.0);
            if jpx || !recta {
                return ((q / 2.0).floor() as usize).clamp(1, 4096);
            }
            let k = ((q / 4.0).floor() as usize).clamp(1, 4096);
            let e = q.round();
            if (q - e).abs() * t > 0.5 {
                return k;
            }
            (k / 2 + 1..=k).rev().find(|k| e as usize % k == 0).unwrap_or(k)
        };
        (k(self.w, tw), k(self.h, th))
    }

    fn descomprime(&self, doc: &Doc, red: (usize, usize), tw: f64, th: f64, recta: bool) -> Imagen {
        let (mut im, clave) = self.color(doc, red);
        if self.plantilla {
            return im;
        }
        if let Some(a) = clave {
            im.alfa = Some(Arc::new(a));
        }
        if let Some(m) = self.smask.as_ref().or(self.mascara.as_ref()) {
            let a = m.carga(doc, tw, th, recta);
            if a.w > 0 && a.h > 0 {
                let px = if a.n == 1 { a.px.clone() } else { a.px.chunks_exact(3).map(|p| ((p[0] as u32 * 77 + p[1] as u32 * 151 + p[2] as u32 * 28) >> 8) as u8).collect() };
                let a = Plano::new(a.w, a.h, px);
                if let (Some(m), Some(cs)) = (&self.matte, &self.cs) {
                    quita_matte(&mut im, &a, cs.rgb(m));
                }
                im.alfa = Some(Arc::new(a));
            }
        }
        im
    }

    /// Solo el color (y la opacidad que venga en los mismos datos).
    fn color(&self, doc: &Doc, red: (usize, usize)) -> (Imagen, Option<Plano>) {
        let mut red = red;
        let mut mitades = 0;
        let gris: Arc<Cs> = Cs::gris();
        let (mut w, mut h, mut bpc) = (self.w, self.h, self.bpc);
        let mut cs = self.cs.clone();
        let nc = cs.as_ref().map_or(1, |c| c.n()).max(1);
        // Flate a secas y enorme: fila a fila
        let mut fs = doc.filtros(&self.s.dict);
        let crudo = doc.descifrado(&self.s, &mut fs);
        let fila = |w: usize, n: usize, b: usize| (w * n * b).div_ceil(8);
        if fs.len() == 1 && matches!(&*fs[0].0, b"FlateDecode" | b"Fl") && fila(w, nc, bpc).saturating_mul(h) > GRANDE && (red.0 > 1 || red.1 > 1) {
            let mut sal = Salida::new(w, h, red, self, cs.as_ref().unwrap_or(&gris), nc, bpc);
            por_filas(&crudo, &fs[0].1, fila(w, nc, bpc), h, |f| sal.fila(f));
            return sal.fin();
        }
        drop(crudo);
        let tope = fila(w, nc, bpc).saturating_mul(h).max(64);
        let (b, filtro) = doc.stream_imagen(&self.s, tope);
        let mut alfa_dentro = None;
        let datos: std::borrow::Cow<[u8]> = match filtro {
            None => b,
            Some((n, p)) => match &*n {
                b"DCTDecode" | b"DCT" => match dct::decode(&b, p.color_transform) {
                    Some(j) => {
                        (w, h, bpc) = (j.w, j.h, 8);
                        if cs.as_ref().map_or(0, |c| c.n()) != j.n {
                            cs = Some(Arc::new(match j.n {
                                1 => Cs::Gris,
                                3 => Cs::Rgb,
                                _ => Cs::Cmyk,
                            }));
                        }
                        j.datos.into()
                    }
                    None => return (Imagen { red: (1, 1), n: 1, ..Default::default() }, None),
                },
                b"JPXDecode" => match {
                    let ind = matches!(cs.as_deref(), Some(Cs::Indexado { .. }));
                    jpx::decode(&b, ind, if ind { 0 } else { red.0.min(red.1).ilog2() })
                } {
                    Ok(j) => {
                        (w, h, bpc) = (j.w, j.h, 8);
                        mitades = j.mitades;
                        red = ((red.0 >> mitades).max(1), (red.1 >> mitades).max(1));
                        let nt = j.canales.len();
                        let mut b = j.a_bytes();
                        let mut n = nt;
                        let ia = j.alfa.or(if self.smask_dentro && (nt == 2 || nt == 4) { Some(nt - 1) } else { None });
                        let quiere = cs.as_ref().map(|c| c.n());
                        if let Some(ia) = ia.filter(|_| quiere != Some(nt)) {
                            if self.smask_dentro {
                                alfa_dentro = Some(Plano::new(w, h, b.chunks_exact(nt).map(|p| p[ia]).collect()));
                            }
                            b = b.chunks_exact(nt).flat_map(|p| p.iter().enumerate().filter(|(i, _)| *i != ia).map(|(_, v)| *v)).collect();
                            n -= 1;
                        }
                        if let Some(q) = quiere.filter(|q| *q < n) {
                            b = b.chunks_exact(n).flat_map(|p| p[..q].iter().copied()).collect();
                            n = q;
                        }
                        if quiere != Some(n) {
                            cs = Some(Arc::new(match (n, j.espacio) {
                                (1 | 2, _) => Cs::Gris,
                                (3, _) => Cs::Rgb,
                                (4, _) => Cs::Cmyk,
                                _ => Cs::Rgb,
                            }));
                            let k = cs.as_ref().unwrap().n();
                            if k != n {
                                b = b.chunks_exact(n).flat_map(|p| (0..k).map(|i| p.get(i).copied().unwrap_or(0))).collect();
                            }
                        }
                        // en un espacio indexado lo que vale es el índice, sin estirar
                        if let Some(Cs::Indexado { .. }) = cs.as_deref() {
                            b = j.canales[0].iter().map(|v| *v as u8).collect();
                        }
                        b.into()
                    }
                    Err(_) => return (Imagen { red: (1, 1), n: 1, ..Default::default() }, None),
                },
                b"JBIG2Decode" => {
                    let g = filters::globales(doc, &p);
                    match jbig2::decode(&b, g.as_deref()) {
                        Ok(m) => {
                            (w, h, bpc) = (m.w, m.h, 1);
                            m.empaquetado(true).into()
                        }
                        Err(_) => return (Imagen { red: (1, 1), n: 1, ..Default::default() }, None),
                    }
                }
                b"CCITTFaxDecode" | b"CCF" => {
                    let col = p.ccitt_columns;
                    let r = ccitt::decode(&b, &p, h);
                    let (a, z) = (col.div_ceil(8), w.div_ceil(8));
                    if a != z && a > 0 {
                        let mut o = Vec::with_capacity(z * h);
                        for f in r.chunks(a) {
                            for i in 0..z {
                                o.push(f.get(i).copied().unwrap_or(255));
                            }
                        }
                        o.into()
                    } else {
                        r.into()
                    }
                }
                _ => b,
            },
        };
        let cs = cs.unwrap_or(gris);
        let nc = cs.n().max(1);
        let paso = fila(w, nc, bpc).max(1);
        let copia = red == (1, 1);
        if copia {
            // en paralelo, por bloques de filas
            let sal = Salida::new(w, h, red, self, &cs, nc, bpc);
            let mut r = sal.todo(&datos, paso);
            if alfa_dentro.is_some() {
                r.1 = alfa_dentro;
            }
            r.0.red = (1 << mitades, 1 << mitades);
            return r;
        }
        let mut sal = Salida::new(w, h, red, self, &cs, nc, bpc);
        for y in 0..h {
            let f = datos.get(y * paso..).unwrap_or(&[]);
            sal.fila(&f[..f.len().min(paso)]);
        }
        let mut r = sal.fin();
        if alfa_dentro.is_some() {
            r.1 = alfa_dentro;
        }
        r.0.red = (r.0.red.0 << mitades, r.0.red.1 << mitades);
        r
    }
}

fn quita_matte(im: &mut Imagen, a: &Plano, m: [f32; 3]) {
    if a.w != im.w || a.h != im.h {
        return;
    }
    let n = im.n;
    for (p, a) in im.px.chunks_exact_mut(n).zip(&a.px) {
        if *a == 0 {
            continue;
        }
        let k = 255.0 / *a as f32;
        for i in 0..n {
            let m = m[i] * 255.0;
            p[i] = (m + (p[i] as f32 - m) * k).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Va descomprimiendo y entrega las filas ya sin predictor.
fn por_filas(d: &[u8], p: &Params, fila: usize, h: usize, mut f: impl FnMut(&[u8])) {
    let mut inf = Inflater::new(d);
    let png = p.predictor >= 10;
    let paso = fila + png as usize;
    let bpp = (p.colors * p.bpc).div_ceil(8).max(1);
    let lote = (paso * 4).max(1 << 18);
    let mut o: Vec<u8> = Vec::with_capacity(lote * 2 + 70_000);
    let mut pos = 0;
    let mut ant = vec![0u8; fila];
    let mut act = vec![0u8; fila];
    let mut y = 0;
    let mut acaba = false;
    while y < h {
        if o.len() - pos < paso && !acaba {
            // se conservan los 32 KB que puede necesitar el descompresor
            let corta = pos.min(o.len().saturating_sub(32768));
            if corta > 0 {
                o.drain(..corta);
                pos -= corta;
            }
            let lim = o.len() + lote;
            acaba = inf.sigue(&mut o, lim) != Estado::Sigue;
            continue;
        }
        let hay = (o.len() - pos).min(paso);
        if hay == 0 {
            f(&[]);
            y += 1;
            continue;
        }
        let t = &o[pos..pos + hay];
        pos += hay;
        if png {
            let k = hay - 1;
            act[..k].copy_from_slice(&t[1..]);
            act[k..].fill(0);
            filters::png_fila(t[0], &mut act, &ant, bpp);
            f(&act);
            std::mem::swap(&mut ant, &mut act);
        } else if p.predictor == 2 {
            act[..hay].copy_from_slice(t);
            act[hay..].fill(0);
            filters::tiff(&mut act, p.colors, p.bpc);
            f(&act);
        } else {
            f(t);
        }
        y += 1;
    }
}

/// Cómo se pasa de muestras a color.
enum Conv {
    /// Ya están en gris o RGB de 8 bits.
    Igual,
    /// Un componente: tabla.
    Tabla(Box<[[u8; 3]; 256]>),
    /// Cada componente por su tabla (RGB con `Decode`).
    PorCanal(Vec<[u8; 256]>),
    General(Vec<[f32; 256]>),
}
struct Salida<'a> {
    w: usize,
    h: usize,
    red: (usize, usize),
    r: &'a Ref,
    cs: &'a Cs,
    nc: usize,
    bpc: usize,
    conv: Conv,
    /// Componentes que salen.
    n: usize,
    sw: usize,
    sh: usize,
    y: usize,
    suma: Vec<u32>,
    suma_a: Vec<u32>,
    px: Vec<u8>,
    alfa: Vec<u8>,
    tmp: Vec<u8>,
    tmp_a: Vec<u8>,
    muestras: Vec<u8>,
    memo: Memo,
}
impl<'a> Salida<'a> {
    fn new(w: usize, h: usize, red: (usize, usize), r: &'a Ref, cs: &'a Cs, nc: usize, bpc: usize) -> Self {
        let maxv = if bpc >= 8 { 255.0 } else { ((1usize << bpc) - 1) as f64 };
        let def = cs.decode_defecto(bpc.min(8));
        let dec: Vec<(f64, f64)> = match &r.decode {
            Some(d) if d.len() >= 2 * nc => (0..nc).map(|i| (d[2 * i], d[2 * i + 1])).collect(),
            _ => (0..nc).map(|i| def.get(i).copied().unwrap_or((0.0, 1.0))).collect(),
        };
        let val = |i: usize, v: usize| dec[i].0 + (v as f64).min(maxv) * (dec[i].1 - dec[i].0) / maxv;
        let b8 = |x: f32| (x * 255.0).round().clamp(0.0, 255.0) as u8;
        let (conv, n);
        if r.plantilla {
            let inv = dec[0].0 > dec[0].1;
            conv = Conv::Tabla(Box::new(std::array::from_fn(|v| if (v & 1 == 0) != inv { [255; 3] } else { [0; 3] })));
            n = 1;
        } else if nc == 1 {
            let t: Box<[[u8; 3]; 256]> = Box::new(std::array::from_fn(|v| cs.rgb(&[val(0, v)]).map(b8)));
            n = if t.iter().all(|c| c[0] == c[1] && c[1] == c[2]) { 1 } else { 3 };
            conv = if n == 1 && bpc >= 8 && t.iter().enumerate().all(|(i, c)| c[0] as usize == i) { Conv::Igual } else { Conv::Tabla(t) };
        } else {
            n = 3;
            let normal = bpc >= 8 && dec.iter().all(|d| *d == (0.0, 1.0));
            conv = if cs.directo() == Some(3) {
                if normal {
                    Conv::Igual
                } else {
                    Conv::PorCanal((0..3).map(|i| std::array::from_fn(|v| b8(val(i, v) as f32))).collect())
                }
            } else {
                Conv::General((0..nc).map(|i| std::array::from_fn(|v| val(i, v) as f32)).collect())
            };
        }
        let (sw, sh) = (w.div_ceil(red.0), h.div_ceil(red.1));
        let hay_a = r.clave.is_some();
        Salida {
            w,
            h,
            red,
            r,
            cs,
            nc,
            bpc,
            conv,
            n,
            sw,
            sh,
            y: 0,
            suma: vec![0; if red == (1, 1) { 0 } else { sw * n }],
            suma_a: vec![0; if red == (1, 1) || !hay_a { 0 } else { sw }],
            px: vec![],
            alfa: vec![],
            tmp: vec![],
            tmp_a: vec![],
            muestras: vec![],
            memo: Memo::default(),
        }
    }
    /// Una fila, de bytes a color.
    fn convierte(&self, f: &[u8], muestras: &mut Vec<u8>, o: &mut [u8], a: Option<&mut [u8]>, memo: &mut Memo) {
        let (w, nc) = (self.w, self.nc);
        let falta = if self.r.plantilla { 0xFF } else { 0 };
        let total = w * nc;
        // muestras de un byte
        let m: &[u8] = if self.bpc == 8 && f.len() >= total {
            &f[..total]
        } else {
            muestras.clear();
            muestras.resize(total, if self.bpc < 8 { falta & ((1 << self.bpc) - 1) } else { falta });
            match self.bpc {
                8 => muestras[..f.len().min(total)].copy_from_slice(&f[..f.len().min(total)]),
                16 => {
                    for (d, s) in muestras.iter_mut().zip(f.chunks_exact(2)) {
                        *d = s[0];
                    }
                }
                1 => {
                    for (d, s) in muestras.chunks_mut(8).zip(f) {
                        for (i, d) in d.iter_mut().enumerate() {
                            *d = s >> (7 - i) & 1;
                        }
                    }
                }
                b => {
                    let k = 8 / b;
                    for (d, s) in muestras.chunks_mut(k).zip(f) {
                        for (i, d) in d.iter_mut().enumerate() {
                            *d = s >> (8 - b * (i + 1)) & ((1 << b) - 1) as u8;
                        }
                    }
                }
            }
            muestras
        };
        match &self.conv {
            Conv::Igual => o.copy_from_slice(m),
            Conv::Tabla(t) => {
                if self.n == 1 {
                    for (d, s) in o.iter_mut().zip(m) {
                        *d = t[*s as usize][0];
                    }
                } else {
                    for (d, s) in o.chunks_exact_mut(3).zip(m) {
                        d.copy_from_slice(&t[*s as usize]);
                    }
                }
            }
            Conv::PorCanal(t) => {
                for (d, s) in o.chunks_exact_mut(3).zip(m.chunks_exact(3)) {
                    for i in 0..3 {
                        d[i] = t[i][s[i] as usize];
                    }
                }
            }
            Conv::General(t) => {
                let mut v = vec![0f64; nc];
                memo.0.resize(4096, (0, [0; 3]));
                for (d, s) in o.chunks_exact_mut(3).zip(m.chunks_exact(nc)) {
                    let mut calc = || {
                        for i in 0..nc {
                            v[i] = t[i][s[i] as usize] as f64;
                        }
                        self.cs.rgb(&v).map(|x| (x * 255.0).round().clamp(0.0, 255.0) as u8)
                    };
                    let c = if nc <= 4 {
                        let k = s.iter().fold(0u32, |a, b| a << 8 | *b as u32);
                        let i = (k.wrapping_mul(0x9E37_79B1) >> 20) as usize;
                        let e = &mut memo.0[i];
                        if e.0 != k as u64 + 1 {
                            *e = (k as u64 + 1, calc());
                        }
                        e.1
                    } else {
                        calc()
                    };
                    d.copy_from_slice(&c);
                }
            }
        }
        if let (Some(a), Some(k)) = (a, &self.r.clave) {
            let corre = if self.bpc == 16 { 8 } else { 0 };
            for (a, s) in a.iter_mut().zip(m.chunks_exact(nc)) {
                let tapa = k.len() >= 2 * nc && (0..nc).all(|i| (s[i] as i64) >= k[2 * i] >> corre && (s[i] as i64) <= k[2 * i + 1] >> corre);
                *a = if tapa { 0 } else { 255 };
            }
        }
    }
    /// Todas las filas a la vez, sin reducir.
    fn todo(self, d: &[u8], paso: usize) -> (Imagen, Option<Plano>) {
        let (w, h, n) = (self.w, self.h, self.n);
        let con_a = self.r.clave.is_some();
        let mut px = vec![0u8; w * h * n];
        let mut al = vec![0u8; if con_a { w * h } else { 0 }];
        if w * h > 0 {
            let hilos = if w * h > 100_000 { crate::hilos() } else { 1 };
            let bloque = h.div_ceil(hilos).max(1);
            std::thread::scope(|s| {
                let mut al = &mut al[..];
                for (i, o) in px.chunks_mut(bloque * w * n).enumerate() {
                    let k = if con_a { o.len() / n } else { 0 };
                    let (a, r) = std::mem::take(&mut al).split_at_mut(k);
                    al = r;
                    let yo = &self;
                    let mut corre = move || {
                        let mut memo = Memo::default();
                        let mut ms = vec![];
                        for (j, o) in o.chunks_mut(w * n).enumerate() {
                            let f = d.get((i * bloque + j) * paso..).unwrap_or(&[]);
                            let a = if con_a { Some(&mut a[j * w..(j + 1) * w]) } else { None };
                            yo.convierte(&f[..f.len().min(paso)], &mut ms, o, a, &mut memo);
                        }
                    };
                    if hilos == 1 {
                        corre()
                    } else {
                        s.spawn(corre);
                    }
                }
            });
        }
        (Imagen { w, h, n, px, alfa: None, red: (1, 1), ..Default::default() }, con_a.then_some(Plano::new(w, h, al)))
    }
    /// Añade una fila, promediando con sus vecinas.
    fn fila(&mut self, f: &[u8]) {
        if self.y >= self.h {
            return;
        }
        let (w, n) = (self.w, self.n);
        let mut o = std::mem::take(&mut self.tmp);
        let mut a = std::mem::take(&mut self.tmp_a);
        let mut ms = std::mem::take(&mut self.muestras);
        o.resize(w * n, 0);
        let con_a = self.r.clave.is_some();
        a.resize(if con_a { w } else { 0 }, 0);
        let mut memo = std::mem::take(&mut self.memo);
        self.convierte(f, &mut ms, &mut o, if con_a { Some(&mut a) } else { None }, &mut memo);
        self.memo = memo;
        let kx = self.red.0;
        if n == 1 {
            for (s, p) in self.suma.iter_mut().zip(o.chunks(kx)) {
                *s += p.iter().map(|x| *x as u32).sum::<u32>();
            }
        } else {
            for (s, p) in self.suma.chunks_exact_mut(3).zip(o.chunks(3 * kx)) {
                let mut t = [0u32; 3];
                for q in p.chunks_exact(3) {
                    for i in 0..3 {
                        t[i] += q[i] as u32;
                    }
                }
                for i in 0..3 {
                    s[i] += t[i];
                }
            }
        }
        for (s, p) in self.suma_a.iter_mut().zip(a.chunks(kx)) {
            *s += p.iter().map(|x| *x as u32).sum::<u32>();
        }
        (self.tmp, self.tmp_a, self.muestras) = (o, a, ms);
        self.y += 1;
        if self.y % self.red.1 == 0 || self.y == self.h {
            let filas = if self.y % self.red.1 == 0 { self.red.1 } else { self.y % self.red.1 };
            let cols = |x: usize| kx.min(w - x * kx);
            for x in 0..self.sw {
                let k = (cols(x) * filas) as u32;
                for i in 0..n {
                    self.px.push(((self.suma[x * n + i] + k / 2) / k) as u8);
                }
                if con_a {
                    self.alfa.push(((self.suma_a[x] + k / 2) / k) as u8);
                }
            }
            self.suma.fill(0);
            self.suma_a.fill(0);
        }
    }
    fn fin(self) -> (Imagen, Option<Plano>) {
        let a = self.r.clave.is_some().then(|| Plano::new(self.sw, self.sh, self.alfa));
        (Imagen { w: self.sw, h: self.sh, n: self.n, px: self.px, alfa: None, red: self.red, ..Default::default() }, a)
    }
}
/// Los últimos colores convertidos.
#[derive(Default)]
struct Memo(Vec<(u64, [u8; 3])>);
