//! Una foto que ocupa una página entera.
use crate::escribe::dic;
use crate::filters::dct;
use crate::geom::M;
use crate::obj::*;
use std::sync::Arc;

/// Un JPEG, que va al documento tal cual.
pub struct Foto {
    pub(super) jpeg: Vec<u8>,
    w: usize,
    h: usize,
    colores: usize,
    /// Las tintas van al revés, como las escribe Photoshop.
    al_reves: bool,
    /// Cómo se cogió la cámara, de 1 a 8 como lo dice EXIF.
    postura: u8,
}
/// Un folio, en puntos.
const FOLIO: (f64, f64) = (595.28, 841.89);

impl Foto {
    /// Nada si no es un JPEG.
    pub fn de_jpeg(jpeg: Vec<u8>) -> Option<Foto> {
        if !jpeg.starts_with(&[0xFF, 0xD8]) {
            return None;
        }
        let (w, h, colores) = dct::medidas(&jpeg).filter(|m| m.2 != 2)?;
        let mut al_reves = false;
        let mut postura = 1;
        let mut p = 2;
        // las cabeceras, hasta que empieza la imagen
        while let Some([0xFF, m, a, b]) = jpeg.get(p..p + 4).and_then(|v| v.first_chunk::<4>()) {
            if *m == 0xDA {
                break;
            }
            let n = (*a as usize) << 8 | *b as usize;
            let d = jpeg.get(p + 4..p + 2 + n.max(2)).unwrap_or(&[]);
            match m {
                0xE1 if d.starts_with(b"Exif\0\0") => postura = orientacion(&d[6..]).unwrap_or(1),
                0xEE if d.starts_with(b"Adobe") => al_reves = colores == 4,
                _ => {}
            }
            p += 2 + n.max(2);
        }
        Some(Foto { jpeg, w, h, colores, al_reves, postura })
    }
    /// Lo que mide derecha, en píxeles.
    pub fn medidas(&self) -> (usize, usize) {
        if self.postura > 4 { (self.h, self.w) } else { (self.w, self.h) }
    }
    /// Lo que mide su página, en puntos y sin girarla.
    pub fn pagina_de(&self) -> (f64, f64) {
        let m = self.hoja();
        (m.0, m.1)
    }
    pub(super) fn dic(&self) -> Dict {
        let mut d = dic! {
            "Type": Obj::name("XObject"), "Subtype": Obj::name("Image"), "Width": Obj::Int(self.w as i64), "Height": Obj::Int(self.h as i64),
            "BitsPerComponent": Obj::Int(8), "ColorSpace": Obj::name(["DeviceGray", "DeviceRGB", "DeviceCMYK"][(self.colores.max(2) - 2).min(2)]),
            "Filter": Obj::name("DCTDecode"), "Length": Obj::Int(self.jpeg.len() as i64),
        };
        if self.colores == 1 {
            d.set("ColorSpace", Obj::name("DeviceGray"));
        }
        if self.al_reves {
            d.set("Decode", Obj::Array(Arc::new([1, 0, 1, 0, 1, 0, 1, 0].map(Obj::Int).to_vec())));
        }
        d
    }
    /// La página, que es como la foto y cabe en un folio, y la matriz que la llena dejándola derecha.
    pub(super) fn hoja(&self) -> (f64, f64, M) {
        let (w, h) = self.medidas();
        let (w, h) = (w as f64, h as f64);
        let folio = if w > h { (FOLIO.1, FOLIO.0) } else { FOLIO };
        let k = (folio.0 / w).min(folio.1 / h);
        let dos = |v: f64| (v * k * 100.0).round() / 100.0;
        let (w, h) = (dos(w).max(1.0), dos(h).max(1.0));
        let m = match self.postura {
            2 => M::new(-w, 0.0, 0.0, h, w, 0.0),
            3 => M::new(-w, 0.0, 0.0, -h, w, h),
            4 => M::new(w, 0.0, 0.0, -h, 0.0, h),
            5 => M::new(0.0, -h, -w, 0.0, w, h),
            6 => M::new(0.0, -h, w, 0.0, 0.0, h),
            7 => M::new(0.0, h, w, 0.0, 0.0, 0.0),
            8 => M::new(0.0, h, -w, 0.0, w, 0.0),
            _ => M::new(w, 0.0, 0.0, h, 0.0, 0.0),
        };
        (w, h, m)
    }
}
/// La etiqueta 0x112 de la primera tabla de EXIF.
fn orientacion(d: &[u8]) -> Option<u8> {
    let menor = match d.get(..2)? {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let dos = |p: usize| d.get(p..p + 2).map(|b| if menor { b[0] as usize | (b[1] as usize) << 8 } else { (b[0] as usize) << 8 | b[1] as usize });
    let cuatro = |p: usize| if menor { Some(dos(p)? | dos(p + 2)? << 16) } else { Some(dos(p)? << 16 | dos(p + 2)?) };
    let t = cuatro(4)?;
    let n = dos(t)?;
    let p = (0..n.min(1000)).map(|i| t + 2 + i * 12).find(|p| dos(*p) == Some(0x112))?;
    dos(p + 8).filter(|v| (1..=8).contains(v)).map(|v| v as u8)
}
