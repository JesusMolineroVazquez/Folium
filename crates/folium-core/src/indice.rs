//! A dónde se puede ir desde un documento: su índice y los enlaces de cada página.
use crate::doc::{Doc, Pagina};
use crate::geom::Rect;
use crate::hoja::{con_pila, medidas_de};
use crate::obj::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Un punto de una página, en puntos de pantalla desde su esquina de arriba. Lo que el documento no dice se queda sin decir.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sitio {
    pub pagina: usize,
    pub x: Option<f32>,
    pub y: Option<f32>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Destino {
    Aqui(Sitio),
    /// Una dirección de internet o de correo. Nunca otra cosa: un documento no puede abrir programas ni ficheros.
    Fuera(String),
}
/// Un renglón del índice.
#[derive(Clone, Debug, PartialEq)]
pub struct Entrada {
    pub titulo: String,
    /// 0, los de más arriba.
    pub nivel: usize,
    /// Si el documento quiere que se vean los que cuelgan de él.
    pub abierta: bool,
    pub destino: Option<Destino>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Enlace {
    /// Lo que ocupa en la página, en puntos de pantalla: izquierda, arriba, derecha y abajo.
    pub caja: [f32; 4],
    pub destino: Destino,
}

/// Con más que esto no hay quien se aclare, o el documento está hecho con mala idea.
const ENTRADAS: usize = 50_000;
const NIVELES: usize = 32;
const ENLACES: usize = 20_000;
const NOMBRES: usize = 1 << 20;

pub type Nombres = HashMap<Arc<[u8]>, Obj>;

/// El índice del documento, en el orden en que se lee. Vacío si no lo trae.
pub fn indice(doc: &Doc) -> Vec<Entrada> {
    con_pila(|| lee_indice(doc))
}
/// Los enlaces de una página.
pub fn enlaces(doc: &Doc, i: usize) -> Vec<Enlace> {
    con_pila(|| doc.pagina(i).map(|p| lee_enlaces(doc, i, &p)).unwrap_or_default())
}

pub(crate) fn lee_indice(doc: &Doc) -> Vec<Entrada> {
    let mut v = vec![];
    let raiz = doc.at(&doc.catalogo(), "Outlines");
    let Some(raiz) = raiz.as_dict() else { return v };
    let mut vistos = HashSet::new();
    let mut pila = vec![(raiz.get("First").clone(), 0)];
    while let Some((o, nivel)) = pila.pop() {
        // los índices rotos pueden dar vueltas
        if let Obj::Ref(n, _) = o {
            if !vistos.insert(n) {
                continue;
            }
        }
        let o = doc.resolve(&o);
        let Some(d) = o.as_dict() else { continue };
        if v.len() >= ENTRADAS {
            break;
        }
        v.push(Entrada {
            titulo: doc.at(d, "Title").as_str().map(cadena).unwrap_or_default(),
            nivel,
            abierta: doc.at(d, "Count").int().unwrap_or(0) > 0,
            destino: destino(doc, d, None),
        });
        pila.push((d.get("Next").clone(), nivel));
        if nivel + 1 < NIVELES {
            pila.push((d.get("First").clone(), nivel + 1));
        }
    }
    v
}

fn lee_enlaces(doc: &Doc, i: usize, p: &Pagina) -> Vec<Enlace> {
    let a = doc.at(&p.dict, "Annots");
    let Some(a) = a.as_array() else { return vec![] };
    let (ancho, alto, base) = medidas_de(doc, p);
    let hoja = Rect::new(0.0, 0.0, ancho, alto);
    let uno = |o: &Obj| {
        let o = doc.resolve(o);
        let d = o.as_dict()?;
        let sub = doc.at(d, "Subtype");
        // escondidos, no
        if !(sub.is_name("Link") || sub.is_name("Widget")) || doc.at(d, "F").int().unwrap_or(0) & (2 | 32) != 0 {
            return None;
        }
        let r = doc.caja(d, "Rect")?.con(&base).corta(&hoja);
        if r.vacio() || r.w() <= 0.0 || r.h() <= 0.0 {
            return None;
        }
        Some(Enlace { caja: [r.x0, r.y0, r.x1, r.y1].map(|x| x as f32), destino: destino(doc, d, Some(i))? })
    };
    a.iter().take(ENLACES).filter_map(uno).collect()
}

/// A dónde lleva un renglón del índice o un enlace de la página `desde`.
fn destino(doc: &Doc, d: &Dict, desde: Option<usize>) -> Option<Destino> {
    let directo = doc.at(d, "Dest");
    if !directo.is_null() {
        return sitio(doc, directo).map(Destino::Aqui);
    }
    let a = doc.at(d, "A");
    let a = a.as_dict()?;
    let s = doc.at(a, "S");
    match s.as_name()? {
        b"GoTo" => sitio(doc, doc.at(a, "D")).map(Destino::Aqui),
        b"URI" => direccion(doc.at(a, "URI").as_str()?).map(Destino::Fuera),
        b"Named" => {
            let (i, n) = (desde?, doc.num_paginas());
            let pagina = match doc.at(a, "N").as_name()? {
                b"NextPage" => (i + 1).min(n - 1),
                b"PrevPage" => i.saturating_sub(1),
                b"FirstPage" => 0,
                b"LastPage" => n - 1,
                _ => return None,
            };
            Some(Destino::Aqui(Sitio { pagina, x: None, y: None }))
        }
        // ni otros ficheros, ni programas, ni guiones
        _ => None,
    }
}

fn sitio(doc: &Doc, mut o: Obj) -> Option<Sitio> {
    // un nombre puede llevar a otro, pero no para siempre
    for _ in 0..8 {
        o = match &o {
            Obj::Name(n) => doc.nombre(n),
            Obj::Str(s) => doc.nombre(s),
            Obj::Dict(d) => doc.at(d, "D"),
            Obj::Array(v) => return en_pagina(doc, v),
            _ => return None,
        };
    }
    None
}

fn en_pagina(doc: &Doc, v: &[Obj]) -> Option<Sitio> {
    let pagina = match v.first()? {
        Obj::Ref(n, _) => match doc.get(*n) {
            // hay quien pone el número de página en un objeto aparte
            Obj::Int(i) => usize::try_from(i).ok()?,
            _ => doc.numero_de(*n)?,
        },
        o => usize::try_from(o.int()?).ok()?,
    };
    if pagina >= doc.num_paginas() {
        return None;
    }
    let n = |i: usize| v.get(i).and_then(|o| doc.resolve(o).num()).filter(|x| x.is_finite());
    let (x, y) = match v.get(1).map(|o| doc.resolve(o)).as_ref().and_then(|o| o.as_name()) {
        Some(b"XYZ") => (n(2), n(3)),
        Some(b"FitH" | b"FitBH") => (None, n(2)),
        Some(b"FitV" | b"FitBV") => (n(2), None),
        Some(b"FitR") => (n(2), n(5)),
        _ => (None, None),
    };
    let nada = Sitio { pagina, x: None, y: None };
    if x.is_none() && y.is_none() {
        return Some(nada);
    }
    let p = doc.pagina(pagina)?;
    let (ancho, alto, base) = medidas_de(doc, &p);
    let q = base.ap(x.unwrap_or(0.0), y.unwrap_or(0.0));
    // en una página tumbada, lo que era la altura es ahora el ancho
    let (hay_x, hay_y) = if base.a == 0.0 { (y.is_some(), x.is_some()) } else { (x.is_some(), y.is_some()) };
    Some(Sitio { pagina, x: hay_x.then_some(q.0.clamp(0.0, ancho) as f32), y: hay_y.then_some(q.1.clamp(0.0, alto) as f32) })
}

/// Todos los sitios con nombre. Los árboles traen límites para buscar deprisa, pero a menudo mal: se leen enteros una vez.
pub(crate) fn nombres(doc: &Doc) -> Nombres {
    let mut r = Nombres::new();
    let cat = doc.catalogo();
    if let Some(n) = doc.at(&cat, "Names").as_dict() {
        let mut vistos = HashSet::new();
        let mut pila = vec![n.get("Dests").clone()];
        while let Some(o) = pila.pop() {
            let id = if let Obj::Ref(n, _) = o { n } else { 0 };
            let o = doc.resolve(&o);
            let Some(d) = o.as_dict() else { continue };
            if !crate::doc::paginas::nuevo(d, id, &mut vistos) {
                continue;
            }
            if let Some(k) = doc.at(d, "Kids").as_array() {
                pila.extend(k.iter().rev().cloned());
            }
            if let Some(v) = doc.at(d, "Names").as_array() {
                for p in v.chunks_exact(2) {
                    if let Obj::Str(s) = doc.resolve(&p[0]) {
                        r.entry(s).or_insert_with(|| p[1].clone());
                    }
                }
            }
            if r.len() > NOMBRES || pila.len() > NOMBRES {
                break;
            }
        }
    }
    // los de antes de PDF 1.2
    if let Some(d) = doc.at(&cat, "Dests").as_dict() {
        for (k, v) in d.iter() {
            r.entry(k.clone()).or_insert_with(|| v.clone());
        }
    }
    r
}

/// Solo páginas de internet y correo.
fn direccion(b: &[u8]) -> Option<String> {
    let t = String::from_utf8_lossy(b);
    let t = t.trim_matches(|c: char| c.is_whitespace() || c.is_control());
    let mut r = String::with_capacity(t.len());
    for c in t.chars() {
        match c {
            ' ' => r.push_str("%20"),
            '"' => r.push_str("%22"),
            '<' => r.push_str("%3C"),
            '>' => r.push_str("%3E"),
            c if c.is_control() => {}
            c => r.push(c),
        }
    }
    let empieza = |p: &str| r.get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p)) && r.len() > p.len();
    if empieza("http://") || empieza("https://") || empieza("mailto:") {
        Some(r)
    } else if empieza("www.") {
        Some(format!("http://{r}"))
    } else {
        None
    }
}

/// Un texto del documento en una sola línea.
fn cadena(b: &[u8]) -> String {
    let t = descodifica(b);
    let limpio: String = t.chars().map(|c| if c.is_control() { ' ' } else { c }).filter(|c| !matches!(c, '\u{FEFF}' | '\u{200B}')).collect();
    limpio.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Lo mismo con sus renglones, que acaban siempre en `\n`.
pub(crate) fn renglones(b: &[u8]) -> String {
    let t = descodifica(b).replace("\r\n", "\n").replace('\r', "\n");
    t.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}
/// Las letras de un texto del documento: UTF-16, UTF-8 o la codificación propia de PDF.
fn descodifica(b: &[u8]) -> String {
    let dos = |f: fn([u8; 2]) -> u16| {
        let v = b[2..].as_chunks::<2>().0.iter().map(|p| f(*p));
        let mut dentro = false;
        // entre dos escapes va el idioma, que no se lee
        let v: Vec<u16> = v.filter(|c| if *c == 0x1B { dentro = !dentro; false } else { !dentro }).collect();
        String::from_utf16_lossy(&v)
    };
    match b {
        [0xFE, 0xFF, ..] => dos(u16::from_be_bytes),
        [0xFF, 0xFE, ..] => dos(u16::from_le_bytes),
        [0xEF, 0xBB, 0xBF, r @ ..] => String::from_utf8_lossy(r).into_owned(),
        _ => match std::str::from_utf8(b) {
            // hay programas que escriben UTF-8 sin avisar, y no se confunde con nada
            Ok(t) => t.to_string(),
            Err(_) => b.iter().map(|c| letra(*c)).collect(),
        },
    }
}
/// PDFDocEncoding: como Latin-1 salvo estas.
fn letra(c: u8) -> char {
    const A: [char; 8] = ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'];
    const B: [char; 33] = [
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚', '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž', ' ', '€',
    ];
    match c {
        0x18..=0x1F => A[c as usize - 0x18],
        0x80..=0xA0 => B[c as usize - 0x80],
        c => c as char,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn textos() {
        assert_eq!(cadena(b"Cap\xEDtulo 1 \x84 El\r\n principio"), "Capítulo 1 — El principio");
        assert_eq!(cadena(b"\xFE\xFF\x00A\x00\xF1\x00o"), "Año");
        assert_eq!(cadena(b"\xFF\xFEA\x00\xF1\x00o\x00"), "Año");
        assert_eq!(cadena(b"\xFE\xFF\x00\x1B\x00e\x00s\x00\x1B\x00S\x00\xED"), "Sí");
        assert_eq!(cadena("Año".as_bytes()), "Año");
    }
    #[test]
    fn direcciones() {
        assert_eq!(direccion(b" https://a.es/b c "), Some("https://a.es/b%20c".into()));
        assert_eq!(direccion(b"WWW.a.es"), Some("http://WWW.a.es".into()));
        assert_eq!(direccion(b"mailto:a@b.es"), Some("mailto:a@b.es".into()));
        for m in [&b"file:///C:/Windows/System32/calc.exe"[..], b"javascript:alert(1)", b"calc.exe", b"\\\\malo\\cosa", b"https://", b"", b"intent://x"] {
            assert_eq!(direccion(m), None);
        }
    }
}
