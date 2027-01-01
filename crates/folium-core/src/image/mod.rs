//! Imágenes: de los datos del PDF a píxeles RGB o gris de 8 bits, con su opacidad.
use crate::color::Cs;
use crate::doc::Doc;
use crate::filters::flate::{Estado, Inflater};
use crate::filters::{self, Params, ccitt, dct, jbig2, jpx};
use crate::obj::{Obj, Stream};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

mod salida;

use salida::Salida;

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
    /// Lo reducida que se pidió.
    pedida: (usize, usize),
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
    let bloque = h2.div_ceil(if w * h > 1 << 20 { crate::freno::hilos() } else { 1 });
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
/// Lo más que ocupa una imagen ya descomprimida. Si da para más, se reduce aunque se vea muy ampliada.
const TOPE: usize = filters::TOPE;
/// Lo que tienen a mano entre todas las páginas que se están dibujando.
static A_MANO: AtomicUsize = AtomicUsize::new(0);

impl Drop for Ref {
    fn drop(&mut self) {
        if let Some(i) = self.hecha.get_mut().ok().and_then(|i| i.take()) {
            A_MANO.fetch_sub(i.bytes(), Relaxed);
        }
    }
}

/// Lo que hay que reducir, además, para que quepa.
fn acota(w: usize, h: usize, n: usize, mut red: (usize, usize)) -> (usize, usize) {
    while w.div_ceil(red.0).saturating_mul(h.div_ceil(red.1)).saturating_mul(n) > TOPE {
        if w / red.0 >= h / red.1 {
            red.0 *= 2;
        } else {
            red.1 *= 2;
        }
    }
    red
}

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
    /// La imagen que dice lo opaca que es cada parte de esta, si la trae aparte.
    pub fn opacidad(&self) -> Option<&Arc<Ref>> {
        self.smask.as_ref().or(self.mascara.as_ref())
    }
    /// ¿Puede ser una foto? No, si solo tiene dos colores o si uno de ellos no se pinta.
    pub fn con_tonos(&self) -> bool {
        !self.plantilla && self.bpc > 1 && self.clave.is_none()
    }
    /// ¿Trae máscara blanda? Entonces la del estado gráfico no cuenta (11.6.5.3).
    pub fn manda_la_suya(&self) -> bool {
        self.smask_dentro || self.s.dict.has("SMask") && self.smask.is_some()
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
        let mut i = self.descomprime(doc, red, tw, th, recta);
        i.pedida = red;
        let i = Arc::new(i);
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
        A_MANO.fetch_add(i.bytes(), Relaxed);
        if let Some(v) = self.hecha.lock().unwrap().replace(i.clone()) {
            A_MANO.fetch_sub(v.bytes(), Relaxed);
        }
        i
    }
    fn ya(&self, doc: &Doc, red: (usize, usize)) -> Option<Arc<Imagen>> {
        let vale = |i: &Arc<Imagen>| i.pedida.0 <= red.0 && i.pedida.1 <= red.1;
        if let Some(i) = self.hecha.lock().unwrap().as_ref().filter(|i| vale(i)) {
            return Some(i.clone());
        }
        if self.id.0 != 0 {
            return doc.cachés.imagenes.lock().unwrap().get(&self.id).filter(|i| vale(i)).cloned();
        }
        None
    }
    /// ¿Lo tapa todo? Nada de lo que trae dice que tenga partes transparentes.
    pub fn opaca(&self) -> bool {
        !self.plantilla && !self.smask_dentro && self.opacidad().is_none() && self.clave.is_none() && !self.es_jpx()
    }
    fn es_jpx(&self) -> bool {
        match self.s.dict.get("Filter") {
            Obj::Array(a) => a.iter().any(|f| f.is_name("JPXDecode")),
            o => o.is_name("JPXDecode"),
        }
    }
    fn reduccion(&self, tw: f64, th: f64, recta: bool) -> (usize, usize) {
        // las JPEG 2000 cuestan mucho y se pueden pedir a menor tamaño
        let jpx = self.es_jpx();
        // con muchas grandes a la vez, ninguna se guarda con más detalle del que se ve
        let llenas = A_MANO.load(Relaxed) > 2 * CACHE;
        if self.w.saturating_mul(self.h) < if jpx || llenas { 1 << 21 } else { GRANDE } {
            return (1, 1);
        }
        // Girada se vuelve a reducir hasta dejar dos por píxel. Derecha, cuantos más queden menos se nota que los bordes de los
        // bloques no coincidan con los de los píxeles; y si pueden coincidir, que coincidan.
        let k = |n: usize, t: f64| {
            let q = n as f64 / t.max(1.0);
            if jpx || !recta {
                return ((q / 2.0).floor() as usize).clamp(1, 4096);
            }
            let k = ((if llenas { q } else { q / 4.0 }).floor() as usize).clamp(1, 4096);
            let e = q.round();
            if (q - e).abs() * t > 0.5 {
                return k;
            }
            (k / 2 + 1..=k).rev().find(|k| e as usize % k == 0).unwrap_or(k)
        };
        acota(self.w, self.h, self.cs.as_ref().map_or(1, |c| c.n()).min(3), (k(self.w, tw), k(self.h, th)))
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
        let nada = || (Imagen { red: (1, 1), n: 1, ..Default::default() }, None);
        let tope = fila(w, nc, bpc).saturating_mul(h).max(64);
        let (b, filtro) = doc.stream_imagen(&self.s, tope);
        let mut alfa_dentro = None;
        let datos: std::borrow::Cow<[u8]> = match filtro {
            None => b,
            Some((n, p)) => match &*n {
                b"DCTDecode" | b"DCT" => {
                    let Some((jw, jh, n)) = dct::medidas(&b) else { return nada() };
                    (w, h, bpc) = (jw, jh, 8);
                    if cs.as_ref().map_or(0, |c| c.n()) != n {
                        cs = Some(Arc::new(match n {
                            1 => Cs::Gris,
                            3 => Cs::Rgb,
                            _ => Cs::Cmyk,
                        }));
                    }
                    red = acota(w, h, n.min(3), red);
                    if red != (1, 1) {
                        // se reduce según sale
                        let cs = cs.unwrap();
                        let mut sal = Salida::new(w, h, red, self, &cs, n, 8);
                        let Some(_) = dct::decode(&b, p.color_transform, Some(&mut |f| f.chunks_exact(w * n).for_each(|f| sal.fila(f)))) else { return nada() };
                        return sal.fin();
                    }
                    let Some(d) = dct::decode(&b, p.color_transform, None) else { return nada() };
                    d.into()
                }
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
                    Err(_) => return nada(),
                },
                b"JBIG2Decode" => {
                    let g = filters::globales(doc, &p);
                    match jbig2::decode(&b, g.as_deref()) {
                        Ok(m) => {
                            (w, h, bpc) = (m.w, m.h, 1);
                            m.empaquetado(true).into()
                        }
                        Err(_) => return nada(),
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
        if datos.is_empty() {
            return nada();
        }
        let cs = cs.unwrap_or(gris);
        let nc = cs.n().max(1);
        red = acota(w, h, nc.min(3), red);
        let paso = fila(w, nc, bpc).max(1);
        let copia = red == (1, 1);
        if copia {
            // en paralelo, por bloques de filas
            let sal = Salida::new(w, h, red, self, &cs, nc, bpc);
            let mut r = sal.todo(datos, paso);
            if alfa_dentro.is_some() {
                r.1 = alfa_dentro;
            }
            r.0.red = (1 << mitades, 1 << mitades);
            return r;
        }
        let mut sal = Salida::new(w, h, red, self, &cs, nc, bpc);
        datos.chunks(paso).take(h).for_each(|f| sal.fila(f));
        let mut r = sal.fin();
        if alfa_dentro.is_some() {
            r.1 = alfa_dentro;
        }
        r.0.red = (r.0.red.0 << mitades, r.0.red.1 << mitades);
        r
    }
}

/// Deshace la mezcla con el color `m` con la que venía ya la imagen (11.6.5.3).
fn quita_matte(im: &mut Imagen, a: &Plano, m: [f32; 3]) {
    if a.w != im.w || a.h != im.h {
        return;
    }
    let (n, bloque) = (im.n, a.px.len().div_ceil(4 * crate::freno::hilos()).max(1 << 14));
    let hilos = if a.px.len() > 100_000 { crate::freno::hilos() } else { 1 };
    crate::pool::reparte(hilos, im.px.chunks_mut(bloque * n).zip(a.px.chunks(bloque)).collect(), |(p, a)| if n == 1 { sin_matte::<1>(p, a, &m) } else { sin_matte::<3>(p, a, &m) });
}
fn sin_matte<const N: usize>(px: &mut [u8], a: &[u8], m: &[f32; 3]) {
    for (p, a) in px.as_chunks_mut::<N>().0.iter_mut().zip(a) {
        if *a == 0 || *a == 255 {
            continue;
        }
        let k = 255.0 / *a as f32;
        for i in 0..N {
            let m = m[i] * 255.0;
            p[i] = crate::color::byte(m + (p[i] as f32 - m) * k);
        }
    }
}

/// Va descomprimiendo y entrega las filas que haya, ya sin predictor.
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
            return;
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
