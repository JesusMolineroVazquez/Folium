//! Las imágenes escritas dentro del contenido.
use super::*;
use crate::filters::Params;
use crate::filters::flate::{Estado as EstZ, Inflater};

impl<'a, 'b> Interp<'a, 'b> {
    pub(super) fn en_linea(&mut self, lx: &mut Lexer) {
        let mut d = Dict::new();
        loop {
            match lx.next() {
                Tok::Name(k) => {
                    let t = lx.next();
                    if let Tok::Key(b"ID") = t {
                        break;
                    }
                    let v = lx.object_from(t, 0);
                    let k = match &*k {
                        b"BPC" => "BitsPerComponent",
                        b"CS" => "ColorSpace",
                        b"D" => "Decode",
                        b"DP" => "DecodeParms",
                        b"F" => "Filter",
                        b"H" => "Height",
                        b"IM" => "ImageMask",
                        b"I" => "Interpolate",
                        b"W" => "Width",
                        o => std::str::from_utf8(o).unwrap_or("?"),
                    };
                    d.set(k, v);
                }
                Tok::Key(b"ID") => break,
                Tok::Eof => return,
                _ => {}
            }
        }
        // un solo blanco detrás de ID (o CR LF)
        if lx.d.get(lx.p) == Some(&b'\r') && lx.d.get(lx.p + 1) == Some(&b'\n') {
            lx.p += 2;
        } else if lx.d.get(lx.p).is_some_and(|c| is_space(*c)) {
            lx.p += 1;
        }
        let ini = lx.p;
        // el espacio de color puede ser un nombre de los recursos
        if let Some(n) = d.get("ColorSpace").as_name().map(|n| n.to_vec()) {
            let r = self.recurso("ColorSpace", &n);
            if !r.is_null() && !matches!(&n[..], b"DeviceGray" | b"DeviceRGB" | b"DeviceCMYK" | b"G" | b"RGB" | b"CMYK") {
                d.set("ColorSpace", r);
            }
        }
        let doc = self.c.doc;
        let fs = doc.filtros(&d);
        let minimo = self.minimo_en_linea(&d, &fs, &lx.d[ini..]);
        let fin = Self::busca_ei(lx.d, ini, ini + minimo);
        let datos = &lx.d[ini..fin.0];
        lx.p = fin.1;
        let s = Arc::new(Stream { dict: Arc::new(d), raw: Raw::Mem(Arc::new(datos.to_vec())), id: (0, 0) });
        if self.n_ocultas > 0 || self.c.lector.is_some() {
            return;
        }
        if let Some(r) = image::Ref::new(doc, &s, &self.res) {
            self.imagen(Arc::new(r));
        }
    }
    /// Cuántos bytes de datos hay seguro, para no confundir un «EI» de dentro con el final.
    fn minimo_en_linea(&self, d: &Dict, fs: &[(Name, Params)], b: &[u8]) -> usize {
        let doc = self.c.doc;
        match fs.first().map(|f| &*f.0) {
            None => {
                let i = |k: &str| doc.at(d, k).int().unwrap_or(0).max(0) as usize;
                let masc = doc.at(d, "ImageMask").bool().unwrap_or(false);
                let n = if masc { 1 } else { Cs::new(doc, d.get("ColorSpace"), &self.res).map_or(1, |c| c.n()) };
                let bpc = if masc { 1 } else { i("BitsPerComponent").max(1) };
                (i("Width").saturating_mul(n).saturating_mul(bpc)).div_ceil(8).saturating_mul(i("Height")).min(b.len())
            }
            Some(b"FlateDecode" | b"Fl") => {
                let mut z = Inflater::new(b);
                let mut o = vec![];
                loop {
                    let l = o.len() + (1 << 20);
                    match z.sigue(&mut o, l) {
                        EstZ::Sigue if o.len() < 1 << 28 => {
                            let q = o.len().saturating_sub(32768);
                            o.drain(..q);
                        }
                        EstZ::Fin => return z.usados().min(b.len()),
                        _ => return 0,
                    }
                }
            }
            Some(b"LZWDecode" | b"LZW") => crate::filters::lzw_hasta(b, fs[0].1.early, 1 << 28).1.unwrap_or(0),
            Some(b"ASCIIHexDecode" | b"AHx") => b.iter().position(|c| *c == b'>').map_or(0, |p| p + 1),
            Some(b"ASCII85Decode" | b"A85") => find(b, b"~>", 0).map_or(0, |p| p + 2),
            Some(b"RunLengthDecode" | b"RL") => {
                let mut p = 0;
                while p < b.len() && b[p] != 128 {
                    p += if b[p] < 128 { b[p] as usize + 2 } else { 2 };
                }
                (p + 1).min(b.len())
            }
            Some(b"DCTDecode" | b"DCT") => {
                // de marca en marca hasta el final de la imagen
                let mut p = 2;
                while p + 4 <= b.len() {
                    if b[p] != 0xFF {
                        p += 1;
                        continue;
                    }
                    match b[p + 1] {
                        0xD9 => return p + 2,
                        0 | 1 | 0xD0..=0xD8 | 0xFF => p += if b[p + 1] == 0xFF { 1 } else { 2 },
                        _ => p += 2 + ((b[p + 2] as usize) << 8 | b[p + 3] as usize),
                    }
                }
                0
            }
            _ => 0,
        }
    }
    /// Dónde acaban los datos y dónde sigue el contenido.
    fn busca_ei(d: &[u8], ini: usize, desde: usize) -> (usize, usize) {
        for pegado in [false, true] {
            if let Some(r) = Self::busca_ei_(d, ini, desde, pegado) {
                return r;
            }
        }
        (d.len(), d.len())
    }
    /// Con `pegado`, el «EI» puede ir justo detrás de los datos, sin blanco.
    fn busca_ei_(d: &[u8], ini: usize, desde: usize, pegado: bool) -> Option<(usize, usize)> {
        let mut p = desde.min(d.len());
        while let Some(q) = find(d, b"EI", p) {
            let antes = pegado || q == ini || q == desde || is_space(d[q - 1]);
            let detras = d.get(q + 2).is_none_or(|c| is_space(*c) || *c == b'Q');
            if antes && detras {
                // lo que venga tiene que parecer contenido, no datos
                let sig = &d[(q + 2).min(d.len())..(q + 34).min(d.len())];
                // en un comentario puede poner cualquier cosa
                let mut comenta = false;
                let contenido = sig.iter().all(|c| {
                    comenta = (comenta || *c == b'%') && !matches!(c, 10 | 13);
                    comenta || matches!(c, 9 | 10 | 12 | 13 | 32..=126) || *c == 0
                });
                // (si ya se sabía dónde acababan y aquí está, no hay duda)
                if desde > ini && q <= desde + 2 || contenido {
                    let f = if q > ini && is_space(d[q - 1]) && q > desde { q - 1 } else { q };
                    return Some((f, q + 2));
                }
            }
            p = q + 1;
        }
        None
    }
}
