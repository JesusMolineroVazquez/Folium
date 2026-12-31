//! Fuentes de PDF: qué glifo, con qué avance y con qué contorno sale cada código.
pub mod cff;
pub mod cmap;
pub mod formas;
pub mod encoding;
pub mod sistema;
pub mod truetype;
pub mod type1;

use crate::doc::Doc;
use crate::geom::{Rect, M};
use crate::obj::{Dict, Obj, Stream};
use crate::path::Path;
use cff::Cff;
use cmap::CMap;
use encoding as cod;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use truetype::TrueType;
use type1::Type1;

/// Glifo que no se dibuja.
pub const NADA: u32 = u32::MAX;

/// Un código ya resuelto.
#[derive(Clone, Copy, Debug)]
pub struct Letra {
    pub gid: u32,
    /// Avance en unidades de texto (1 = el cuerpo de la letra).
    pub ancho: f64,
    /// Estirado horizontal, para las fuentes de repuesto que no miden lo mismo.
    pub ex: f32,
    pub cod: u32,
    /// Bytes que ocupaba.
    pub n: u8,
    /// En vertical, del origen horizontal al vertical.
    pub vert: (f32, f32),
}
impl Default for Letra {
    fn default() -> Self {
        Letra { gid: NADA, ancho: 0.0, ex: 1.0, cod: 0, n: 1, vert: (0.0, 0.0) }
    }
}

/// Contorno de un glifo, con el cuerpo de la letra como unidad.
pub struct Glifo {
    pub path: Path,
    pub caja: Rect,
}

pub enum Prog {
    Nada,
    Tt(TrueType),
    Cff(Cff),
    T1(Type1),
}
impl Prog {
    /// Reconoce el formato por lo que hay dentro, no por la clave con que venía.
    pub fn new(d: Vec<u8>, indice: usize) -> Option<Prog> {
        let c = d.get(..4)?;
        if matches!(c, [0, 1, 0, 0] | b"true" | b"OTTO" | b"ttcf" | [0, 2, 0, 0]) {
            let t = TrueType::new(d, indice)?;
            return Some(match t.cff().and_then(|c| Cff::new(c.to_vec())) {
                Some(c) if t.cmaps.is_empty() || t.cff().is_some() => {
                    // el `cmap` de fuera solo hace falta en las del sistema, que se abren aparte
                    Prog::Cff(c)
                }
                _ => Prog::Tt(t),
            });
        }
        if c[0] == 0x80 || c.starts_with(b"%!") {
            return Type1::new(&d).map(Prog::T1);
        }
        if let Some(p) = crate::obj::find(&d[..d.len().min(1024)], b"%!", 0) {
            if let Some(t) = Type1::new(&d[p..]) {
                return Some(Prog::T1(t));
            }
        }
        if let Some(c) = Cff::new(d.clone()) {
            return Some(Prog::Cff(c));
        }
        Type1::new(&d).map(Prog::T1)
    }
    fn contorno(&self, g: u32) -> (Path, Option<f64>) {
        match self {
            Prog::Nada => (Path::default(), None),
            Prog::Tt(t) => (t.contorno(g), t.ancho(g)),
            Prog::Cff(c) => {
                let (p, a) = c.contorno(g);
                (p, Some(a))
            }
            Prog::T1(t) => {
                let (p, a) = t.contorno(g);
                (p, Some(a))
            }
        }
    }
    fn ancho(&self, g: u32) -> Option<f64> {
        match self {
            Prog::Tt(t) => t.ancho(g),
            _ => self.contorno(g).1,
        }
    }
}

pub struct Tipo3 {
    pub procs: HashMap<u8, Arc<Stream>>,
    pub matriz: M,
    pub recursos: Obj,
    pub id: u32,
}

enum Modo {
    Simple(Box<[Letra; 256]>),
    Compuesta(Box<Cid>),
}
struct Cid {
    cmap: Arc<CMap>,
    a_gid: AGid,
    anchos: crate::rapido::Mapa<u32, f32>,
    dw: f64,
    w2: HashMap<u32, (f32, f32, f32)>,
    dw2: (f64, f64),
    /// Fuente de repuesto: estira para cuadrar.
    repuesto: bool,
    /// La colección de Adobe a la que pertenecen los CID.
    orden: String,
}
enum AGid {
    Igual,
    Tabla(Vec<u8>),
    /// Por el CID de la propia fuente.
    Cff,
    /// Con una fuente del sistema: CID → Unicode → glifo.
    Unicode(Option<Arc<HashMap<u32, u32>>>, usize),
}

pub struct Fuente {
    /// Distinto en cada fuente, para las cachés de glifos.
    pub id: usize,
    pub prog: Prog,
    modo: Modo,
    pub vertical: bool,
    pub t3: Option<Tipo3>,
    a_uni: Option<CMap>,
    unis: Option<Box<[u32; 256]>>,
    simbolo: bool,
    /// De glifo a letra, cuando no hay otra manera de saberlo.
    al_reves: OnceLock<HashMap<u32, u32>>,
    /// Hasta dónde llegan las letras por arriba y por abajo de la línea, con el cuerpo como unidad.
    pub sube: f64,
    pub baja: f64,
    /// El alto de la letra por cada unidad de cuerpo: uno, menos en las de tipo 3.
    pub em: f64,
    contornos: Mutex<crate::rapido::Mapa<u32, Arc<Glifo>>>,
    /// Los 256 primeros glifos, sin cerrojo entre hilos.
    rapidos: Box<[OnceLock<Arc<Glifo>>; 256]>,
    /// Inclinación fingida.
    inclina: bool,
}

struct Desc {
    flags: i64,
    nombre: String,
    prog: Option<Prog>,
    falta: f64,
    negrita: bool,
    cursiva: bool,
    sube: f64,
    baja: f64,
}
const FIJA: i64 = 1;
const SERIF: i64 = 2;
const SIMBOLICA: i64 = 4;
const NO_SIMBOLICA: i64 = 32;
const CURSIVA: i64 = 64;
const NEGRITA: i64 = 1 << 18;

fn descriptor(doc: &Doc, d: &Dict, nombre: String) -> Desc {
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
fn sin_prefijo(n: &str) -> &str {
    match n.split_once('+') {
        Some((a, b)) if a.len() == 6 => b,
        _ => n,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Familia {
    Sans,
    Serif,
    Mono,
    Simbolo,
    Dingbats,
}
fn familia(d: &Desc) -> (Familia, bool) {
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
fn de_casa(f: Familia, negrita: bool, cursiva: bool) -> Prog {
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
fn por_nombre(p: &Prog, n: &str) -> Option<u32> {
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

impl Fuente {
    pub fn new(doc: &Doc, d: &Dict) -> Fuente {
        static N: AtomicUsize = AtomicUsize::new(1);
        let sub = doc.at(d, "Subtype");
        let nombre = doc.at(d, "BaseFont").as_name().map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
        let nombre = sin_prefijo(&nombre).to_string();
        let a_uni = doc.at(d, "ToUnicode").as_stream().map(|s| CMap::lee(&doc.stream(s), None));
        let mut f = Fuente {
            id: N.fetch_add(1, Ordering::Relaxed),
            prog: Prog::Nada,
            modo: Modo::Simple(Box::new([Letra::default(); 256])),
            vertical: false,
            t3: None,
            a_uni,
            unis: None,
            simbolo: false,
            al_reves: OnceLock::new(),
            sube: 0.9,
            baja: -0.22,
            em: 1.0,
            contornos: Default::default(),
            rapidos: Box::new(std::array::from_fn(|_| OnceLock::new())),
            inclina: false,
        };
        if sub.is_name("Type0") || doc.at(d, "DescendantFonts").as_array().is_some() {
            f.compuesta(doc, d, nombre);
        } else if sub.is_name("Type3") {
            f.tipo3(doc, d);
        } else {
            f.simple(doc, d, nombre, sub.is_name("TrueType"));
        }
        f
    }

    /// Nombres de la codificación: la de partida (si se dice cuál) y los cambios.
    fn codificacion(doc: &Doc, d: &Dict) -> (Option<usize>, Vec<Option<String>>, bool) {
        let conocida = |o: &Obj| match o.as_name() {
            Some(b"WinAnsiEncoding") => Some(cod::WIN),
            Some(b"MacRomanEncoding") => Some(cod::MAC),
            Some(b"StandardEncoding") => Some(cod::STD),
            Some(b"MacExpertEncoding") => Some(cod::MACEXPERTA),
            _ => None,
        };
        let e = doc.at(d, "Encoding");
        let mut dif = vec![None; 256];
        let mut hay = false;
        let mut base = conocida(&e);
        if let Some(e) = e.as_dict() {
            base = conocida(&doc.at(e, "BaseEncoding"));
            let mut c = 0i64;
            for o in doc.at(e, "Differences").as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
                match doc.resolve(o) {
                    Obj::Name(n) => {
                        if (0..256).contains(&c) {
                            dif[c as usize] = Some(String::from_utf8_lossy(&n).into_owned());
                            hay = true;
                        }
                        c += 1;
                    }
                    o => {
                        if let Some(n) = o.int() {
                            c = n;
                        }
                    }
                }
            }
        }
        (base, dif, hay)
    }

    fn anchos(doc: &Doc, d: &Dict, falta: f64) -> Option<Vec<Option<f64>>> {
        let w = doc.at(d, "Widths");
        let w = w.as_array()?;
        let i = doc.at(d, "FirstChar").int().unwrap_or(0);
        let mut v = vec![Some(falta); 256];
        for (k, o) in w.iter().enumerate() {
            let c = i + k as i64;
            if (0..256).contains(&c) {
                v[c as usize] = Some(doc.resolve(o).num().unwrap_or(falta));
            }
        }
        Some(v)
    }

    /// Fuentes chinas de Windows sin incrustar, con el nombre en GBK: los códigos también lo están, de dos en dos bytes.
    fn en_gbk(&self, doc: &Doc, d: &Dict) -> bool {
        // 黑体, 宋体, 楷体, 仿宋, 隶书, 幼圆
        const NOMBRES: [&[u8]; 6] = [b"\xba\xda\xcc\xe5", b"\xcb\xce\xcc\xe5", b"\xbf\xac\xcc\xe5", b"\xb7\xc2\xcb\xce", b"\xc1\xa5\xca\xe9", b"\xd3\xd7\xd4\xb2"];
        let o = doc.at(d, "BaseFont");
        let Some(n) = o.as_name() else { return false };
        let fd = doc.at(d, "FontDescriptor");
        let trae = fd.as_dict().is_some_and(|f| ["FontFile", "FontFile2", "FontFile3"].iter().any(|k| f.has(k)));
        !trae && NOMBRES.iter().any(|x| n.windows(x.len()).any(|w| w == *x))
    }
    fn gbk(&mut self, doc: &Doc, d: &Dict) -> bool {
        let (Some(cmap), Some(uni)) = (CMap::conocido("GBK-EUC-H"), cmap::cid_a_unicode("GB1")) else { return false };
        let Some(p) = sistema::cjk("GB1", false) else { return false };
        let o = match &p {
            Prog::Tt(t) => t.unicode().unwrap_or(usize::MAX),
            _ => usize::MAX,
        };
        let an = Self::anchos(doc, d, 0.0);
        let mut anchos = crate::rapido::Mapa::default();
        for c in 0x20..0x7Fu32 {
            if let (Some(Some(w)), Some(cid)) = (an.as_ref().map(|a| a[c as usize]), cmap.cid(c, 1)) {
                anchos.insert(cid, w as f32);
            }
        }
        self.prog = p;
        self.modo = Modo::Compuesta(Box::new(Cid { cmap, a_gid: AGid::Unicode(Some(uni), o), anchos, dw: 1000.0, w2: HashMap::new(), dw2: (880.0, -1000.0), repuesto: true, orden: "GB1".into() }));
        true
    }

    fn simple(&mut self, doc: &Doc, d: &Dict, nombre: String, dice_tt: bool) {
        if self.en_gbk(doc, d) && self.gbk(doc, d) {
            return;
        }
        let mut ds = descriptor(doc, d, nombre);
        (self.sube, self.baja) = (ds.sube, ds.baja);
        self.simbolo = ds.nombre.starts_with("Symbol");
        let (base, dif, hay_dif) = Self::codificacion(doc, d);
        let anchos = Self::anchos(doc, d, ds.falta);
        let mut let_ = Box::new([Letra::default(); 256]);
        let propio = ds.prog.is_some();
        let (fam, seguro) = familia(&ds);
        let prog = match ds.prog.take() {
            Some(p) => p,
            None => {
                let l = ds.nombre.to_ascii_lowercase();
                let rara = ["narrow", "condensed", "black", "light", "medium", "unicode", "rounded"].iter().any(|k| l.contains(k));
                let sis = if seguro && !rara { None } else { sistema::por_nombre(&ds.nombre) };
                sis.unwrap_or_else(|| de_casa(fam, ds.negrita, ds.cursiva))
            }
        };
        // los nombres que salen de la codificación del PDF
        let base_nom = base.or(if propio {
            None
        } else {
            Some(match fam {
                Familia::Simbolo => cod::SIMBOLO,
                Familia::Dingbats => cod::DINGBATS,
                _ if dice_tt && ds.flags & NO_SIMBOLICA == 0 => cod::WIN,
                _ => cod::STD,
            })
        });
        let base_nom = match (propio, fam) {
            // Symbol y ZapfDingbats solo entienden sus propios nombres
            (false, Familia::Simbolo) => Some(cod::SIMBOLO),
            (false, Familia::Dingbats) => Some(cod::DINGBATS),
            _ => base_nom,
        };
        let nom = |c: usize| -> Option<&str> {
            if let Some(n) = &dif[c] {
                return Some(n.as_str());
            }
            base_nom.map(|b| cod::tabla(b)[c]).filter(|n| *n != ".notdef")
        };
        let mut unis = Box::new([0u32; 256]);
        for c in 0..256 {
            // las que salen de la codificación de la propia fuente se miran luego en ella
            unis[c] = nom(c).or_else(|| (!propio).then(|| cod::tabla(cod::STD)[c])).and_then(|n| cod::unicode(n.as_bytes()).or_else(|| cod::dingbat(n))).unwrap_or(0);
        }
        let simb = ds.flags & SIMBOLICA != 0;
        let no_simb = ds.flags & NO_SIMBOLICA != 0;
        match &prog {
            Prog::Tt(t) => {
                let gl = if propio { Self::tt_embebida(t, base, hay_dif, simb, no_simb, &dif) } else { Self::tt_casa(t, &nom) };
                for c in 0..256 {
                    let_[c].gid = gl[c];
                }
            }
            Prog::Cff(_) | Prog::T1(_) => {
                for c in 0..256 {
                    let interna = || match &prog {
                        Prog::Cff(f) if f.cid => f.de_cid(c as u32).unwrap_or(0),
                        Prog::Cff(f) => f.codigo(c as u8),
                        Prog::T1(t) => t.codigo(c as u8).or(t.nombre(b".notdef")).unwrap_or(NADA),
                        _ => 0,
                    };
                    let_[c].gid = match nom(c) {
                        Some(n) if !matches!(&prog, Prog::Cff(f) if f.cid) => match por_nombre(&prog, n) {
                            Some(g) => g,
                            // nombres inventados: `g12`, `G5`…: a falta de otra cosa, la codificación propia
                            None if propio && dif[c].is_none() => interna(),
                            None if n == ".notdef" => NADA,
                            None => por_nombre(&prog, ".notdef").filter(|_| propio).unwrap_or(NADA),
                        },
                        _ if propio => interna(),
                        _ => NADA,
                    };
                }
            }
            Prog::Nada => {}
        }
        for c in 0..256 {
            let l = &mut let_[c];
            l.cod = c as u32;
            let suyo = || if l.gid == NADA { None } else { prog.ancho(l.gid) };
            match &anchos {
                Some(w) => {
                    l.ancho = w[c].unwrap_or(0.0) / 1000.0;
                    if !propio && l.gid != NADA && l.ancho > 0.0 {
                        if let Some(s) = suyo().filter(|s| *s > 0.0) {
                            let k = l.ancho / s;
                            if k < 0.98 {
                                l.ex = k.max(0.3) as f32;
                            }
                        }
                    }
                }
                None => l.ancho = suyo().unwrap_or(ds.falta / 1000.0),
            }
        }
        self.prog = prog;
        self.unis = Some(unis);
        self.modo = Modo::Simple(let_);
    }

    /// Una TrueType de repuesto se consulta siempre por Unicode.
    fn tt_casa<'a>(t: &TrueType, nom: &impl Fn(usize) -> Option<&'a str>) -> [u32; 256] {
        let mut g = [NADA; 256];
        let u = t.unicode();
        for (c, g) in g.iter_mut().enumerate() {
            let Some(n) = nom(c) else { continue };
            let Some(mut k) = cod::unicode(n.as_bytes()) else { continue };
            if k == 0xAD {
                k = 0x2D;
            }
            let r = u.map_or(0, |u| t.busca(u, k));
            if r != 0 {
                *g = r;
            } else if let Some(r) = t.nombre(n.as_bytes()) {
                *g = r;
            }
        }
        g
    }

    /// Las reglas de la norma para TrueType, con las costumbres de los lectores corrientes donde la norma calla.
    fn tt_embebida(t: &TrueType, base: Option<usize>, hay_dif: bool, _simb: bool, no_simb: bool, dif: &[Option<String>]) -> [u32; 256] {
        let mut g = [0u32; 256];
        let ms_uni = t.cmap(3, 1).or(t.cmap(3, 10));
        let ms_sim = t.cmap(3, 0);
        let mac = t.cmap(1, 0);
        let sim = |o: usize, c: usize| [0xF000u32, 0xF100, 0xF200, 0].iter().map(|p| t.busca(o, p + c as u32)).find(|g| *g != 0).unwrap_or(0);
        let por_nombres = base.is_some() && !hay_dif || no_simb || base.is_some() && ms_sim.is_none();
        if por_nombres {
            let b = base.unwrap_or(cod::STD);
            let mac_de: HashMap<&str, usize> = cod::tabla(cod::MAC).iter().enumerate().rev().map(|(i, n)| (*n, i)).collect();
            for c in 0..256 {
                let n = match &dif[c] {
                    Some(n) => n.as_str(),
                    None => cod::tabla(b)[c],
                };
                if n == ".notdef" && dif[c].is_none() {
                    g[c] = ms_uni.or(mac).or(ms_sim).map_or(0, |o| t.busca(o, c as u32));
                    continue;
                }
                let u = cod::unicode(n.as_bytes());
                let mut k = 0;
                if let Some(o) = ms_uni {
                    if let Some(u) = u {
                        k = t.busca(o, u);
                        if k == 0 {
                            // letras que tienen dos sitios en Unicode
                            let otro = match u {
                                0xA0 => 0x20,
                                0xAD => 0x2D,
                                0x2126 => 0x3A9,
                                0x3A9 => 0x2126,
                                0x2206 => 0x394,
                                0x394 => 0x2206,
                                0xB5 => 0x3BC,
                                0x3BC => 0xB5,
                                0x2215 => 0x2044,
                                0x2219 => 0xB7,
                                _ => 0,
                            };
                            if otro != 0 {
                                k = t.busca(o, otro);
                            }
                        }
                    }
                } else if let Some(o) = ms_sim {
                    k = sim(o, c);
                }
                if k == 0 {
                    if let (Some(o), Some(m)) = (mac, mac_de.get(n)) {
                        k = t.busca(o, *m as u32);
                    }
                }
                if k == 0 {
                    k = t.nombre(n.as_bytes()).unwrap_or(0);
                }
                if k == 0 && ms_uni.is_none() {
                    if let (Some(o), Some(u)) = (t.unicode(), u) {
                        k = t.busca(o, u);
                    }
                }
                if k == 0 && u.is_none() {
                    // `gid123`, `g45`: el número del glifo
                    if let Some(x) = cod::numero(n.as_bytes()).filter(|x| (*x as usize) < t.n && (n.starts_with('g') || n.starts_with("cid") || n.starts_with("glyph"))) {
                        k = x;
                    }
                }
                if k == 0 {
                    if let Some(o) = ms_uni.filter(|_| u.is_none()).or(ms_sim) {
                        k = sim(o, c);
                    }
                }
                g[c] = k;
            }
            if g.iter().any(|g| *g != 0) {
                return g;
            }
        }
        for o in [ms_sim, mac] {
            let Some(o) = o else { continue };
            for c in 0..256 {
                g[c] = if Some(o) == ms_sim { sim(o, c) } else { t.busca(o, c as u32) };
            }
            if g.iter().any(|g| *g != 0) {
                // lo que falte en la tabla se busca por el nombre
                for c in 0..256 {
                    if let (0, Some(n)) = (g[c], &dif[c]) {
                        g[c] = t.nombre(n.as_bytes()).or(cod::unicode(n.as_bytes()).and_then(|u| ms_uni.map(|o| t.busca(o, u)))).unwrap_or(0);
                    }
                }
                return g;
            }
        }
        if let Some(o) = t.unicode().or(t.cmaps.first().map(|c| c.2)) {
            for c in 0..256 {
                let n = dif[c].as_deref().unwrap_or(cod::tabla(base.unwrap_or(cod::STD))[c]);
                g[c] = cod::unicode(n.as_bytes()).map_or(0, |u| t.busca(o, u));
                if g[c] == 0 {
                    g[c] = sim(o, c);
                }
            }
            if g.iter().any(|g| *g != 0) {
                return g;
            }
        }
        for c in 0..256 {
            g[c] = dif[c].as_ref().and_then(|n| t.nombre(n.as_bytes())).unwrap_or(if c < t.n { c as u32 } else { 0 });
        }
        g
    }

    fn tipo3(&mut self, doc: &Doc, d: &Dict) {
        let (base, dif, _) = Self::codificacion(doc, d);
        let cp = doc.at(d, "CharProcs");
        let cp = cp.as_dict().cloned().unwrap_or_default();
        let m = doc.nums(&doc.at(d, "FontMatrix")).and_then(|v| M::de(&v)).unwrap_or(M::new(0.001, 0.0, 0.0, 0.001, 0.0, 0.0));
        let an = Self::anchos(doc, d, 0.0).unwrap_or(vec![None; 256]);
        let mut let_ = Box::new([Letra::default(); 256]);
        let mut procs = HashMap::new();
        for c in 0..256usize {
            let_[c].cod = c as u32;
            let_[c].gid = c as u32;
            let_[c].ancho = m.vec(an[c].unwrap_or(0.0), 0.0).0;
            if let Some(n) = dif[c].as_deref().or(base.map(|b| cod::tabla(b)[c])) {
                if let Some(s) = doc.at(&cp, n).as_stream() {
                    procs.insert(c as u8, s.clone());
                }
            }
        }
        self.unis = Some(Box::new(std::array::from_fn(|c| dif[c].as_deref().or(Some(cod::tabla(base.unwrap_or(cod::STD))[c])).and_then(|n| cod::unicode(n.as_bytes())).unwrap_or(0))));
        // cada una tiene sus medidas: el alto sale de la caja, que muchas traen en blanco, o de lo anchas que son
        let v: Vec<f64> = let_.iter().map(|l| l.ancho.abs()).filter(|a| *a > 0.0).collect();
        let ancho = v.iter().sum::<f64>() / v.len().max(1) as f64;
        let caja = doc.nums(&doc.at(d, "FontBBox")).and_then(|v| Rect::de(&v)).map(|b| (m.vec(0.0, b.y0).1, m.vec(0.0, b.y1).1));
        let (y0, y1) = caja.map_or((0.0, 0.0), |(a, b)| (a.min(b).min(0.0), a.max(b)));
        if y1 > 0.0 && (ancho == 0.0 || (0.7..6.0).contains(&((y1 - y0) / ancho))) {
            self.em = (y1 - y0) / 1.12;
            (self.sube, self.baja) = (y1 / self.em, y0 / self.em);
        } else if ancho > 0.0 {
            self.em = 1.9 * ancho;
        }
        self.modo = Modo::Simple(let_);
        self.t3 = Some(Tipo3 { procs, matriz: m, recursos: doc.at(d, "Resources"), id: self.id as u32 });
    }

    fn compuesta(&mut self, doc: &Doc, d: &Dict, nombre: String) {
        let ds = doc.at(d, "DescendantFonts");
        let df = match &ds {
            Obj::Array(a) => a.first().map(|o| doc.resolve(o)).unwrap_or_default(),
            o => o.clone(),
        };
        let df = df.as_dict().cloned().unwrap_or_default();
        let e = doc.at(d, "Encoding");
        let cmap = match &e {
            Obj::Name(n) => std::str::from_utf8(n).ok().and_then(CMap::conocido),
            Obj::Stream(s) => Some(Arc::new(cmap_de(doc, s, 0))),
            _ => None,
        }
        .unwrap_or_else(|| Arc::new(CMap::identidad(e.as_name().is_some_and(|n| n.ends_with(b"-V")))));
        self.vertical = cmap.vertical;
        let nd = doc.at(&df, "BaseFont").as_name().map(|n| sin_prefijo(&String::from_utf8_lossy(n)).to_string()).filter(|n| !n.is_empty()).unwrap_or(nombre);
        let mut desc = descriptor(doc, &df, nd);
        (self.sube, self.baja) = (desc.sube, desc.baja);
        self.simbolo = desc.nombre.starts_with("Symbol");
        let si = doc.at(&df, "CIDSystemInfo");
        let orden = si.as_dict().and_then(|s| doc.at(s, "Ordering").as_str().map(|s| String::from_utf8_lossy(s).into_owned())).unwrap_or_default();
        let mapa = doc.at(&df, "CIDToGIDMap");
        let tipo2 = doc.at(&df, "Subtype").is_name("CIDFontType2");
        let mut repuesto = false;
        let a_gid = match desc.prog.take() {
            Some(p) => {
                self.prog = p;
                match (&self.prog, mapa.as_stream()) {
                    (_, Some(s)) if tipo2 || !matches!(&self.prog, Prog::Cff(c) if c.cid) => AGid::Tabla(doc.stream(s)),
                    (Prog::Cff(c), _) if c.cid && !tipo2 => AGid::Cff,
                    (Prog::Cff(c), _) if c.cid => AGid::Cff,
                    _ => AGid::Igual,
                }
            }
            None => {
                repuesto = true;
                let uni = cmap::cid_a_unicode(&orden);
                let cjk = uni.is_some();
                let (fam, _) = familia(&desc);
                let sis = if cjk { sistema::cjk(&orden, fam == Familia::Serif || desc.nombre.contains("Min") || desc.nombre.contains("Song") || desc.nombre.contains("Ming")) } else { sistema::por_nombre(&desc.nombre) };
                let p = sis.unwrap_or_else(|| de_casa(fam, desc.negrita, desc.cursiva));
                let o = match &p {
                    Prog::Tt(t) => t.unicode().unwrap_or(usize::MAX),
                    _ => usize::MAX,
                };
                self.prog = p;
                AGid::Unicode(uni, o)
            }
        };
        let mut anchos = crate::rapido::Mapa::default();
        if let Some(w) = doc.at(&df, "W").as_array() {
            let mut i = 0;
            while i + 1 < w.len() {
                let Some(a) = doc.resolve(&w[i]).int() else {
                    i += 1;
                    continue;
                };
                match doc.resolve(&w[i + 1]) {
                    Obj::Array(v) => {
                        for (k, x) in v.iter().enumerate() {
                            if let Some(x) = doc.resolve(x).num() {
                                anchos.insert((a + k as i64) as u32, x as f32);
                            }
                        }
                        i += 2;
                    }
                    b => {
                        let Some(x) = w.get(i + 2).and_then(|x| doc.resolve(x).num()) else { break };
                        let b = b.int().unwrap_or(a);
                        for c in a..=b.min(a + 0xFFFF) {
                            anchos.insert(c as u32, x as f32);
                        }
                        i += 3;
                    }
                }
            }
        }
        let mut w2 = HashMap::new();
        if let Some(w) = doc.at(&df, "W2").as_array() {
            let mut i = 0;
            let n = |k: usize| w.get(k).and_then(|x| doc.resolve(x).num()).unwrap_or(0.0) as f32;
            while i + 1 < w.len() {
                let a = n(i) as i64;
                match doc.resolve(&w[i + 1]) {
                    Obj::Array(v) => {
                        let v: Vec<f32> = v.iter().map(|x| doc.resolve(x).num().unwrap_or(0.0) as f32).collect();
                        for (k, t) in v.chunks_exact(3).enumerate() {
                            w2.insert((a + k as i64) as u32, (t[0], t[1], t[2]));
                        }
                        i += 2;
                    }
                    b => {
                        let b = b.int().unwrap_or(a);
                        for c in a..=b.min(a + 0xFFFF) {
                            w2.insert(c as u32, (n(i + 2), n(i + 3), n(i + 4)));
                        }
                        i += 5;
                    }
                }
            }
        }
        let dw2 = doc.nums(&doc.at(&df, "DW2")).filter(|v| v.len() >= 2).map_or((880.0, -1000.0), |v| (v[0], v[1]));
        self.modo = Modo::Compuesta(Box::new(Cid { cmap, a_gid, anchos, dw: doc.at(&df, "DW").num().unwrap_or(1000.0), w2, dw2, repuesto, orden }));
    }

    /// Recorre una cadena letra a letra.
    /// La cadena en trozos por los que se puede partir, para no tener de una vez todas las letras de una que mida cien megas.
    pub fn trozos<'a>(&self, s: &'a [u8]) -> std::slice::Chunks<'a, u8> {
        s.chunks(if let Modo::Simple(_) = &self.modo { 4096 } else { s.len().max(1) })
    }
    pub fn letras(&self, s: &[u8], mut f: impl FnMut(Letra)) {
        match &self.modo {
            Modo::Simple(t) => {
                for c in s {
                    f(t[*c as usize]);
                }
            }
            Modo::Compuesta(c) => {
                let mut r = s;
                while !r.is_empty() {
                    let (v, n) = c.cmap.siguiente(r);
                    let n = n.max(1);
                    r = &r[n.min(r.len())..];
                    f(self.cid(c, v, n));
                }
            }
        }
    }
    fn cid(&self, c: &Cid, v: u32, n: usize) -> Letra {
        let cid = c.cmap.cid(v, n).unwrap_or(0);
        let w = c.anchos.get(&cid).map_or(c.dw, |w| *w as f64) / 1000.0;
        let mut l = Letra { cod: v, n: n as u8, ancho: w, ..Default::default() };
        l.gid = match &c.a_gid {
            AGid::Igual => cid,
            AGid::Tabla(t) => match t.get(2 * cid as usize..2 * cid as usize + 2) {
                Some(b) => (b[0] as u32) << 8 | b[1] as u32,
                None => 0,
            },
            AGid::Cff => match &self.prog {
                Prog::Cff(f) => f.de_cid(cid).unwrap_or(0),
                _ => cid,
            },
            AGid::Unicode(m, o) => {
                let u = self
                    .a_uni
                    .as_ref()
                    .and_then(|m| m.uni.get(&v).copied())
                    .or_else(|| m.as_ref().and_then(|m| m.get(&cid).copied()))
                    .or(if m.is_none() { Some(v) } else { None });
                match (&self.prog, u) {
                    (Prog::Tt(t), Some(u)) if *o != usize::MAX => match t.busca(*o, u) {
                        0 => NADA,
                        g => g,
                    },
                    _ => NADA,
                }
            }
        };
        if c.repuesto && l.gid != NADA && w > 0.0 {
            if let Some(s) = self.prog.ancho(l.gid).filter(|s| *s > 0.0) {
                if w / s < 0.98 {
                    l.ex = (w / s).max(0.3) as f32;
                }
            }
        }
        if self.vertical {
            let (w1, vx, vy) = c.w2.get(&cid).map_or((c.dw2.1, w * 500.0, c.dw2.0), |t| (t.0 as f64, t.1 as f64, t.2 as f64));
            l.ancho = w1 / 1000.0;
            l.vert = ((vx / 1000.0) as f32, (vy / 1000.0) as f32);
        }
        l
    }

    pub fn glifo(&self, g: u32) -> Arc<Glifo> {
        let haz = || {
            let mut p = if g == NADA { Path::default() } else { self.prog.contorno(g).0 };
            if self.inclina {
                for q in &mut p.p {
                    q.0 += q.1 * 0.2126;
                }
            }
            let caja = p.caja();
            Arc::new(Glifo { path: p, caja })
        };
        if (g as usize) < 256 {
            return self.rapidos[g as usize].get_or_init(haz).clone();
        }
        if let Some(p) = self.contornos.lock().unwrap().get(&g) {
            return p.clone();
        }
        let p = haz();
        let mut c = self.contornos.lock().unwrap();
        if c.len() > 20_000 {
            c.clear();
        }
        c.insert(g, p.clone());
        p
    }
    /// Las letras de un código, para buscar y copiar.
    pub fn texto(&self, l: &Letra, mut f: impl FnMut(char)) {
        let dicho = self.a_uni.as_ref().and_then(|m| m.uni.get(&l.cod)).copied();
        if let Some(t) = self.a_uni.as_ref().and_then(|m| m.varias.get(&l.cod)) {
            t.chars().for_each(f);
            return;
        }
        // lo de uso privado no le sirve a nadie
        let sirve = |u: &u32| *u >= 32 && !(0xE000..0xF900).contains(u) && *u != 0xFFFD;
        if matches!(dicho, Some(9..=13)) {
            return f(' ');
        }
        let suyo = |u: u32| match (u, self.simbolo) {
            // las viñetas de Word
            (0xF0B7, _) => Some(0x2022),
            (0xF0A7, false) => Some(0x25AA),
            (0xF020..=0xF0FF, true) => cod::unicode(cod::tabla(cod::SIMBOLO)[u as usize & 255].as_bytes()),
            (0xE000..=0xF8FF, _) => Some(u),
            _ => None,
        };
        let Some(c) = dicho.filter(sirve).or_else(|| dicho.and_then(suyo)).or_else(|| Some(self.unicode(l)).filter(sirve)).and_then(char::from_u32) else {
            // no se sabe cuál es, pero ahí hay una
            if matches!(self.modo, Modo::Compuesta(_)) && l.gid != NADA && l.gid != 0 {
                f(if self.glifo(l.gid).path.vacio() { ' ' } else { char::REPLACEMENT_CHARACTER });
            }
            return;
        };
        match crate::texto::desliga(c) {
            "" => f(c),
            t => t.chars().for_each(f),
        }
    }
    /// Lo que se puede saber sin el `ToUnicode`.
    fn unicode(&self, l: &Letra) -> u32 {
        match (&self.modo, &self.unis) {
            (Modo::Simple(_), Some(u)) => match u[l.cod as usize & 255] {
                0 => match self.al_reves().get(&l.gid) {
                    Some(u) => *u,
                    None if l.cod >= 32 => cod::unicode(cod::tabla(cod::WIN)[l.cod as usize & 255].as_bytes()).unwrap_or(0),
                    None => 0,
                },
                u => u,
            },
            (Modo::Compuesta(c), _) => {
                let cid = c.cmap.cid(l.cod, l.n as usize);
                if let Some(m) = cmap::cid_a_unicode(&c.orden) {
                    return cid.and_then(|c| m.get(&c)).copied().unwrap_or(0);
                }
                if matches!(c.a_gid, AGid::Unicode(None, _)) {
                    return l.cod;
                }
                match (self.al_reves().get(&l.gid), &c.a_gid) {
                    (Some(u), _) => *u,
                    // si trae su propia tabla de glifos, los códigos suelen ser ya las letras
                    (None, AGid::Tabla(_)) => l.cod,
                    _ => 0,
                }
            }
            _ => 0,
        }
    }
    /// De glifo a letra, según el programa de la fuente.
    fn al_reves(&self) -> &HashMap<u32, u32> {
        self.al_reves.get_or_init(|| {
            let (mut m, nombres) = match &self.prog {
                Prog::Tt(t) => (t.al_reves(), t.nombres()),
                Prog::Cff(c) if !c.cid => (HashMap::new(), c.nombres()),
                Prog::T1(t) => (HashMap::new(), t.nombres()),
                _ => return HashMap::new(),
            };
            if m.is_empty() {
                for (n, g) in nombres {
                    if let Some(u) = cod::unicode(n) {
                        m.entry(*g).and_modify(|x: &mut u32| *x = u.min(*x)).or_insert(u);
                    }
                }
            }
            m
        })
    }
}

/// El CMap de un flujo, con los que llama por `/UseCMap`, que a su vez pueden llamar a otros.
fn cmap_de(doc: &Doc, s: &Stream, hondo: u32) -> CMap {
    let base = match doc.at(&s.dict, "UseCMap") {
        Obj::Name(n) => std::str::from_utf8(&n).ok().and_then(CMap::conocido),
        Obj::Stream(b) if hondo < 16 => Some(Arc::new(cmap_de(doc, &b, hondo + 1))),
        _ => None,
    };
    let mut c = CMap::lee(&doc.stream(s), base);
    if let Some(v) = doc.at(&s.dict, "WMode").int() {
        c.vertical = v == 1;
    }
    c
}
