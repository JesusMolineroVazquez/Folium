//! Qué fuente se usa cuando el documento no lleva la suya.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Familia {
    Sans,
    Serif,
    Mono,
    Simbolo,
    Dingbats,
}

pub(super) fn familia(d: &Desc) -> (Familia, bool) {
    let l: String = d.nombre.to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    let tiene = |v: &[&str]| v.iter().any(|k| l.contains(k));
    if l == "symbol" || l.starts_with("symbol") && !l.contains("neu") {
        return (Familia::Simbolo, true);
    }
    if tiene(&["zapfdingbats", "dingbats", "webdings"]) {
        return (Familia::Dingbats, true);
    }
    if tiene(&["courier", "consol", "typewriter", "monospace", "monaco", "menlo", "lettergothic", "ocrb", "mono"]) && !tiene(&["monotype"]) {
        return (Familia::Mono, true);
    }
    if tiene(&["arial", "helvetica", "sans", "calibri", "verdana", "tahoma", "univers", "frutiger", "futura", "myriad", "trebuchet", "segoe", "gothic", "swiss", "roboto", "gill"]) {
        return (Familia::Sans, true);
    }
    if tiene(&["times", "serif", "georgia", "garamond", "roman", "cambria", "palatino", "bookman", "century", "minion", "antiqua", "bodoni", "caslon", "baskerville", "charter", "nimbusrom", "cmr", "cmb", "cmti"]) {
        return (Familia::Serif, true);
    }
    if d.flags & FIJA != 0 {
        return (Familia::Mono, false);
    }
    if d.flags & SERIF != 0 {
        return (Familia::Serif, false);
    }
    (Familia::Sans, false)
}

/// Las fuentes que Folium lleva dentro para cuando el PDF no trae la suya.
pub(super) fn de_casa(f: Familia, negrita: bool, cursiva: bool) -> Prog {
    macro_rules! d {
        ($n:literal) => {
            include_bytes!(concat!("../../datos/", $n)) as &[u8]
        };
    }
    let z = match (f, negrita, cursiva) {
        (Familia::Simbolo, ..) => return Prog::new(d!("FoxitSymbol.cff").to_vec(), 0).unwrap_or(Prog::Nada),
        (Familia::Dingbats, ..) => return Prog::new(d!("FoxitDingbats.cff").to_vec(), 0).unwrap_or(Prog::Nada),
        (Familia::Sans, false, false) => d!("FoliumSans.ttf.z"),
        (Familia::Sans, true, false) => d!("FoliumSansB.ttf.z"),
        (Familia::Sans, false, true) => d!("FoliumSansI.ttf.z"),
        (Familia::Sans, true, true) => d!("FoliumSansBI.ttf.z"),
        (Familia::Serif, false, false) => d!("FoliumSerif.ttf.z"),
        (Familia::Serif, true, false) => d!("FoliumSerifB.ttf.z"),
        (Familia::Serif, false, true) => d!("FoliumSerifI.ttf.z"),
        (Familia::Serif, true, true) => d!("FoliumSerifBI.ttf.z"),
        (Familia::Mono, false, false) => d!("FoliumMono.ttf.z"),
        (Familia::Mono, true, false) => d!("FoliumMonoB.ttf.z"),
        (Familia::Mono, false, true) => d!("FoliumMonoI.ttf.z"),
        (Familia::Mono, true, true) => d!("FoliumMonoBI.ttf.z"),
    };
    Prog::new(crate::filters::flate::zlib(z, 1 << 20), 0).unwrap_or(Prog::Nada)
}

/// Glifo de un nombre en una fuente PostScript, probando los sinónimos.
pub(super) fn por_nombre(p: &Prog, n: &str) -> Option<u32> {
    let f = |n: &[u8]| match p {
        Prog::Cff(c) => c.nombre(n),
        Prog::T1(t) => t.nombre(n),
        Prog::Tt(t) => t.nombre(n),
        Prog::Nada => None,
    };
    if let Some(g) = f(n.as_bytes()) {
        return Some(g);
    }
    let u = cod::unicode(n.as_bytes())?;
    if u == 0xA0 {
        return f(b"space");
    }
    if u == 0xAD {
        return f(b"hyphen");
    }
    if let Some(g) = cod::nombre(u).and_then(|m| f(m.as_bytes())) {
        return Some(g);
    }
    f(format!("uni{u:04X}").as_bytes()).or_else(|| match u {
        0x2126 => f(b"Omega").or(f(b"Ohm")),
        0x2206 => f(b"Delta").or(f(b"increment")),
        0xB5 => f(b"mu").or(f(b"mu1")),
        _ => None,
    })
}

pub(super) fn sin_prefijo(n: &str) -> &str {
    match n.split_once('+') {
        Some((a, b)) if a.len() == 6 => b,
        _ => n,
    }
}
const FIJA: i64 = 1;
const SERIF: i64 = 2;
pub(super) const SIMBOLICA: i64 = 4;
pub(super) const NO_SIMBOLICA: i64 = 32;
const CURSIVA: i64 = 64;
const NEGRITA: i64 = 1 << 18;

pub(super) struct Desc {
    pub(super) flags: i64,
    pub(super) nombre: String,
    pub(super) prog: Option<Prog>,
    pub(super) falta: f64,
    pub(super) negrita: bool,
    pub(super) cursiva: bool,
    pub(super) sube: f64,
    pub(super) baja: f64,
}

pub(super) fn descriptor(doc: &Doc, d: &Dict, nombre: String) -> Desc {
    let fd = doc.at(d, "FontDescriptor");
    let hay = fd.as_dict().cloned();
    let fd = hay.clone().unwrap_or_default();
    let mut prog = None;
    for k in ["FontFile3", "FontFile2", "FontFile"] {
        if let Some(s) = doc.at(&fd, k).as_stream() {
            // lo que venga detrás de la última tabla no hace falta
            let d = doc.stream_hasta(s, |d| truetype::largo(d).unwrap_or(usize::MAX));
            prog = Prog::new(d, 0);
            if prog.is_some() {
                break;
            }
        }
    }
    let l = nombre.to_ascii_lowercase();
    let flags = doc.at(&fd, "Flags").int().unwrap_or(if hay.is_none() { 0 } else { NO_SIMBOLICA });
    let peso = doc.at(&fd, "FontWeight").num().filter(|p| *p >= 100.0);
    let grueso = match peso {
        Some(p) => p >= 600.0,
        None => doc.at(&fd, "StemV").num().unwrap_or(0.0) >= 140.0,
    };
    let negrita = ["bold", "black", "heavy", "demi"].iter().any(|k| l.contains(k)) || flags & NEGRITA != 0 || grueso;
    let cursiva = ["italic", "oblique", "slanted", "kursiv"].iter().any(|k| l.contains(k)) || l.ends_with("-it") || flags & CURSIVA != 0 || doc.at(&fd, "ItalicAngle").num().unwrap_or(0.0).abs() > 0.5;
    let mide = |k: &str, a: f64, b: f64, si_no: f64| doc.at(&fd, k).num().map(|v| v.abs() / 1000.0).filter(|v| (a..=b).contains(v)).unwrap_or(si_no);
    let (sube, baja) = (mide("Ascent", 0.6, 1.2, 0.9), -mide("Descent", 0.1, 0.5, 0.22));
    Desc { flags, nombre, prog, falta: doc.at(&fd, "MissingWidth").num().unwrap_or(0.0), negrita, cursiva, sube, baja }
}
