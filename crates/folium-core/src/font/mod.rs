//! Fuentes de PDF: qué glifo, con qué avance y con qué contorno sale cada código.
use crate::doc::Doc;
use crate::geom::{M, Rect};
use crate::obj::{Dict, Obj, Stream};
use crate::path::Path;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

mod cff;
mod cmap;
mod compuesta;
mod encoding;
pub(crate) mod formas;
mod programa;
mod repuesto;
mod simple;
mod sistema;
mod truetype;
mod type1;

use cff::Cff;
use cmap::CMap;
use encoding as cod;
use repuesto::{Familia, NO_SIMBOLICA, SIMBOLICA, de_casa, descriptor, familia, pelado, por_nombre, sin_prefijo, suplente};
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
    /// Una de la norma y, para las letras que no tiene, una de casa: sus glifos van a partir de `OTRA`.
    Dos(Box<(Cff, TrueType)>),
}
/// Más glifos de los que caben en una fuente.
const OTRA: u32 = 1 << 20;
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
            Prog::Dos(d) if g >= OTRA => (d.1.contorno(g - OTRA), d.1.ancho(g - OTRA)),
            Prog::Dos(d) => {
                let (p, a) = d.0.contorno(g);
                (p, Some(a))
            }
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
    /// Lo de `mancha()`, cuando ya se ha mirado.
    mancha: OnceLock<f64>,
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
            mancha: OnceLock::new(),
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
        self.t3 = Some(Tipo3 { procs, matriz: m, recursos: doc.at(d, "Resources") });
    }

    /// La cadena en trozos por los que se puede partir, para no tener de una vez todas las letras de una que mida cien megas.
    pub fn trozos<'a>(&self, s: &'a [u8]) -> std::slice::Chunks<'a, u8> {
        s.chunks(if let Modo::Simple(_) = &self.modo { 4096 } else { s.len().max(1) })
    }
    /// Las 256 letras, si cada byte es una.
    pub fn tabla(&self) -> Option<&[Letra; 256]> {
        match &self.modo {
            Modo::Simple(t) => Some(t),
            Modo::Compuesta(_) => None,
        }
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
    /// Lo que mide, como mucho, la caja de una letra de cuerpo 1. Infinito si habría que mirar demasiadas.
    pub fn mancha(&self) -> f64 {
        let mide = |l: &Letra| {
            let c = self.glifo(l.gid).caja;
            if c.vacio() { 0.0 } else { c.w() * c.h() * l.ex.abs() as f64 }
        };
        *self.mancha.get_or_init(|| self.tabla().map_or(f64::INFINITY, |t| t.iter().map(mide).fold(0.0, f64::max)))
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
