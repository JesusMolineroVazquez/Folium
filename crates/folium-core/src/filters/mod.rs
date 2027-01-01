//! Los filtros de los streams.
use crate::doc::Doc;
use crate::obj::{hexval, is_space, Dict, Stream};
use std::sync::Arc;

pub mod arith;
pub mod ccitt;
pub mod dct;
pub mod flate;
pub mod jbig2;
pub mod jpx;

/// Lo más que puede salir de un filtro: una bomba de descompresión se queda aquí.
#[cfg(target_pointer_width = "64")]
pub const TOPE: usize = if cfg!(target_os = "android") { 256 << 20 } else { 1 << 30 };
#[cfg(not(target_pointer_width = "64"))]
pub const TOPE: usize = 128 << 20;

#[derive(Clone, Debug, Default)]
pub struct Params {
    pub predictor: i64,
    pub colors: usize,
    pub bpc: usize,
    pub columns: usize,
    pub early: bool,
    pub k: i64,
    pub rows: usize,
    pub ccitt_columns: usize,
    pub byte_align: bool,
    pub black_is1: bool,
    pub end_of_block: bool,
    pub color_transform: Option<i64>,
    pub globals: Option<Arc<Stream>>,
    pub nombre_cifrado: Vec<u8>,
}

impl Params {
    pub fn new(doc: &Doc, d: Option<&Arc<Dict>>) -> Params {
        let vacio = Arc::new(Dict::new());
        let d = d.unwrap_or(&vacio);
        let i = |k: &str, def: i64| doc.at(d, k).int().unwrap_or(def);
        let b = |k: &str, def: bool| doc.at(d, k).bool().unwrap_or(def);
        Params {
            predictor: i("Predictor", 1),
            colors: i("Colors", 1).clamp(1, 64) as usize,
            bpc: i("BitsPerComponent", 8).clamp(1, 32) as usize,
            columns: i("Columns", 1).clamp(1, 1 << 28) as usize,
            early: i("EarlyChange", 1) != 0,
            k: i("K", 0),
            rows: i("Rows", 0).clamp(0, 1 << 20) as usize,
            ccitt_columns: i("Columns", 1728).clamp(1, 1 << 20) as usize,
            byte_align: b("EncodedByteAlign", false),
            black_is1: b("BlackIs1", false),
            end_of_block: b("EndOfBlock", true),
            color_transform: doc.at(d, "ColorTransform").int(),
            globals: doc.at(d, "JBIG2Globals").as_stream().cloned(),
            nombre_cifrado: doc.at(d, "Name").as_name().unwrap_or(b"Identity").to_vec(),
        }
    }
}

pub fn de_imagen(n: &[u8]) -> bool {
    matches!(n, b"DCTDecode" | b"DCT" | b"JPXDecode" | b"JBIG2Decode" | b"CCITTFaxDecode" | b"CCF")
}

/// Lo común de varias imágenes JBIG2. Nunca va comprimido como imagen, y si lo dice puede ser por citarse a sí mismo.
pub fn globales(doc: &Doc, p: &Params) -> Option<Vec<u8>> {
    let g = p.globals.as_ref()?;
    if doc.filtros(&g.dict).iter().any(|f| de_imagen(&f.0)) {
        return None;
    }
    Some(doc.stream(g))
}

pub fn aplica(doc: &Doc, n: &[u8], p: &Params, d: &[u8], tope: usize) -> Vec<u8> {
    match n {
        b"FlateDecode" | b"Fl" => prediccion(p, flate::zlib(d, tope_pred(p, tope))),
        b"LZWDecode" | b"LZW" => prediccion(p, lzw(d, p.early, tope_pred(p, tope))),
        b"ASCII85Decode" | b"A85" => ascii85(d),
        b"ASCIIHexDecode" | b"AHx" => asciihex(d),
        b"RunLengthDecode" | b"RL" => run_length(d, tope),
        b"DCTDecode" | b"DCT" => dct::decode(d, p.color_transform, None).unwrap_or_default(),
        b"CCITTFaxDecode" | b"CCF" => ccitt::decode(d, p, 0),
        b"JBIG2Decode" => {
            let g = globales(doc, p);
            jbig2::decode(d, g.as_deref()).map(|b| b.empaquetado(true)).unwrap_or_default()
        }
        b"JPXDecode" => jpx::decode(d, false, 0).map(|i| i.a_bytes()).unwrap_or_default(),
        _ => d.to_vec(),
    }
}

fn tope_pred(p: &Params, tope: usize) -> usize {
    if p.predictor >= 10 {
        // un byte más por fila
        let fila = (p.columns.saturating_mul(p.colors).saturating_mul(p.bpc)).div_ceil(8).max(1);
        tope.saturating_add(tope / fila + 1)
    } else {
        tope
    }
}

pub fn ascii85(d: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(d.len() / 5 * 4 + 4);
    let mut g = [0u32; 5];
    let mut n = 0;
    let mut p = 0;
    // «<~» al principio, como en PostScript
    while p < d.len() && is_space(d[p]) {
        p += 1;
    }
    if d[p..].starts_with(b"<~") {
        p += 2;
    }
    for &c in &d[p..] {
        match c {
            b'!'..=b'u' => {
                g[n] = (c - b'!') as u32;
                n += 1;
                if n == 5 {
                    let v = g.iter().fold(0u32, |a, x| a.wrapping_mul(85).wrapping_add(*x));
                    o.extend_from_slice(&v.to_be_bytes());
                    n = 0;
                }
            }
            b'z' if n == 0 => o.extend_from_slice(&[0; 4]),
            b'~' => break,
            _ => {}
        }
    }
    if n > 1 {
        for x in g.iter_mut().skip(n) {
            *x = 84;
        }
        let v = g.iter().fold(0u32, |a, x| a.wrapping_mul(85).wrapping_add(*x));
        o.extend_from_slice(&v.to_be_bytes()[..n - 1]);
    }
    o
}

pub fn asciihex(d: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(d.len() / 2);
    let mut a = None;
    for &c in d {
        if c == b'>' {
            break;
        }
        if let Some(h) = hexval(c) {
            match a.take() {
                Some(x) => o.push(x << 4 | h),
                None => a = Some(h),
            }
        }
    }
    if let Some(x) = a {
        o.push(x << 4);
    }
    o
}

pub fn run_length(d: &[u8], tope: usize) -> Vec<u8> {
    let mut o = vec![];
    let mut p = 0;
    while p < d.len() && o.len() < tope {
        let n = d[p] as usize;
        p += 1;
        if n < 128 {
            let e = (p + n + 1).min(d.len());
            o.extend_from_slice(&d[p..e]);
            p = e;
        } else if n > 128 {
            if p >= d.len() {
                break;
            }
            o.resize(o.len() + 257 - n, d[p]);
            p += 1;
        } else {
            break;
        }
    }
    o
}

pub fn lzw(d: &[u8], early: bool, tope: usize) -> Vec<u8> {
    lzw_hasta(d, early, tope).0
}
/// También, cuántos bytes ocupaban los datos, si traían su final.
pub fn lzw_hasta(d: &[u8], early: bool, tope: usize) -> (Vec<u8>, Option<usize>) {
    let mut fin = None;
    let mut o: Vec<u8> = Vec::with_capacity(d.len() * 3);
    // cada código es un trozo de lo ya escrito
    let mut tab: Vec<(u32, u32)> = Vec::with_capacity(4096);
    let (mut buf, mut nb, mut p) = (0u32, 0u32, 0usize);
    let mut ancho = 9u32;
    let mut prev: Option<(u32, u32)> = None;
    let e = early as usize;
    loop {
        while nb < ancho && p < d.len() {
            buf = buf << 8 | d[p] as u32;
            nb += 8;
            p += 1;
        }
        if nb < ancho || o.len() >= tope {
            break;
        }
        nb -= ancho;
        let c = (buf >> nb) as usize & ((1 << ancho) - 1);
        buf &= (1 << nb) - 1;
        if c == 256 {
            tab.clear();
            ancho = 9;
            prev = None;
            continue;
        }
        if c == 257 {
            fin = Some(p);
            break;
        }
        let ini = o.len() as u32;
        if c < 256 {
            o.push(c as u8);
        } else if let Some(&(s, n)) = tab.get(c - 258) {
            for i in 0..n {
                let b = o[(s + i) as usize];
                o.push(b);
            }
        } else if let Some((s, n)) = prev {
            for i in 0..n {
                let b = o[(s + i) as usize];
                o.push(b);
            }
            let b = o[s as usize];
            o.push(b);
        } else {
            break;
        }
        if let Some((s, n)) = prev {
            // el anterior más el primer byte de este, que va justo detrás
            if tab.len() < 4096 - 258 {
                tab.push((s, n + 1));
            }
        }
        prev = Some((ini, o.len() as u32 - ini));
        ancho = match tab.len() + 258 + e {
            x if x >= 2048 => 12,
            x if x >= 1024 => 11,
            x if x >= 512 => 10,
            _ => 9,
        };
    }
    (o, fin)
}

pub fn prediccion(p: &Params, mut d: Vec<u8>) -> Vec<u8> {
    if p.predictor <= 1 {
        return d;
    }
    let bits = p.colors * p.bpc;
    let bpp = bits.div_ceil(8).max(1);
    let fila = (p.columns.saturating_mul(bits)).div_ceil(8).max(1);
    if p.predictor == 2 {
        for f in d.chunks_mut(fila) {
            tiff(f, p.colors, p.bpc);
        }
        return d;
    }
    // PNG: se deshace en el sitio; la salida nunca adelanta a la entrada
    let n = d.len().div_ceil(fila + 1);
    let mut w = 0;
    for i in 0..n {
        let r = i * (fila + 1);
        let t = d[r];
        let m = (d.len() - r - 1).min(fila);
        d.copy_within(r + 1..r + 1 + m, w);
        let (antes, resto) = d.split_at_mut(w);
        let arriba = if i > 0 { &antes[w - fila..] } else { &[][..] };
        png_fila(t, &mut resto[..m], arriba, bpp);
        w += m;
        if m < fila {
            break;
        }
    }
    d.truncate(w);
    d
}

/// Deshace el filtro de una fila PNG. `arriba` vacía es una fila de ceros.
pub fn png_fila(t: u8, f: &mut [u8], arriba: &[u8], bpp: usize) {
    let n = f.len();
    match t {
        1 => match bpp {
            3 => sub_fijo::<3>(f),
            4 => sub_fijo::<4>(f),
            _ => {
                for i in bpp..n {
                    f[i] = f[i].wrapping_add(f[i - bpp]);
                }
            }
        },
        2 => {
            for (a, b) in f.iter_mut().zip(arriba) {
                *a = a.wrapping_add(*b);
            }
        }
        3 => {
            if arriba.is_empty() {
                for i in bpp..n {
                    f[i] = f[i].wrapping_add(f[i - bpp] / 2);
                }
            } else {
                for i in 0..n.min(bpp) {
                    f[i] = f[i].wrapping_add(arriba[i] / 2);
                }
                let arriba = &arriba[..n];
                for i in bpp..n {
                    f[i] = f[i].wrapping_add(((f[i - bpp] as u16 + arriba[i] as u16) / 2) as u8);
                }
            }
        }
        4 => {
            if arriba.is_empty() {
                for i in bpp..n {
                    f[i] = f[i].wrapping_add(f[i - bpp]);
                }
            } else {
                for i in 0..n.min(bpp) {
                    f[i] = f[i].wrapping_add(arriba[i]);
                }
                match bpp {
                    1 => paeth::<1>(f, arriba),
                    3 => paeth::<3>(f, arriba),
                    4 => paeth::<4>(f, arriba),
                    _ => {
                        for i in bpp..n {
                            f[i] = f[i].wrapping_add(pt(f[i - bpp] as i32, arriba[i] as i32, arriba[i - bpp] as i32));
                        }
                    }
                }
            }
        }
        _ => {}
    }
}
#[inline(always)]
fn pt(a: i32, b: i32, c: i32) -> u8 {
    let (pa, pb, pc) = ((b - c).abs(), (a - c).abs(), (a + b - 2 * c).abs());
    let x = if pb <= pc { b } else { c };
    (if pa <= pb && pa <= pc { a } else { x }) as u8
}
fn sub_fijo<const B: usize>(f: &mut [u8]) {
    let mut a = [0u8; B];
    for p in f.chunks_exact_mut(B) {
        for k in 0..B {
            a[k] = a[k].wrapping_add(p[k]);
            p[k] = a[k];
        }
    }
    let n = f.len();
    for i in n - n % B..n {
        if i >= B {
            f[i] = f[i].wrapping_add(f[i - B]);
        }
    }
}
fn paeth<const B: usize>(f: &mut [u8], arriba: &[u8]) {
    let n = f.len().min(arriba.len());
    if n < B {
        return;
    }
    let mut a: [i32; B] = std::array::from_fn(|k| f[k] as i32);
    let mut c: [i32; B] = std::array::from_fn(|k| arriba[k] as i32);
    let mut it = f[B..n].chunks_exact_mut(B);
    for (p, u) in (&mut it).zip(arriba[B..n].chunks_exact(B)) {
        for k in 0..B {
            let b = u[k] as i32;
            let v = p[k].wrapping_add(pt(a[k], b, c[k]));
            p[k] = v;
            a[k] = v as i32;
            c[k] = b;
        }
    }
    for i in n - (n % B)..n {
        f[i] = f[i].wrapping_add(pt(f[i - B] as i32, arriba[i] as i32, arriba[i - B] as i32));
    }
}

pub fn tiff(f: &mut [u8], colors: usize, bpc: usize) {
    match bpc {
        8 => {
            for i in colors..f.len() {
                f[i] = f[i].wrapping_add(f[i - colors]);
            }
        }
        16 => {
            for i in colors..f.len() / 2 {
                let a = u16::from_be_bytes([f[2 * i], f[2 * i + 1]]);
                let j = i - colors;
                let b = u16::from_be_bytes([f[2 * j], f[2 * j + 1]]);
                f[2 * i..2 * i + 2].copy_from_slice(&a.wrapping_add(b).to_be_bytes());
            }
        }
        1 | 2 | 4 => {
            let n = f.len() * 8 / bpc;
            let m = (1u8 << bpc) - 1;
            let mut prev = vec![0u8; colors];
            for i in 0..n {
                let s = 8 - bpc - (i * bpc) % 8;
                let b = i * bpc / 8;
                let v = (f[b] >> s & m).wrapping_add(prev[i % colors]) & m;
                f[b] = f[b] & !(m << s) | v << s;
                prev[i % colors] = v;
            }
        }
        _ => {}
    }
}
