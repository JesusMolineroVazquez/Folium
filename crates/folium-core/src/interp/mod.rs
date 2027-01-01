//! Intérprete de contenidos: convierte los operadores de la página en una `Lista`.
use crate::capas::Capas;
use crate::cinta::{self, Cinta, Hecho, Orden, Sitio};
use crate::color::Cs;
use crate::doc::{Doc, Pagina};
use crate::font::{Fuente, Letra, NADA};
use crate::geom::{M, Rect};
use crate::lista::*;
use crate::obj::*;
use crate::path::{Guion, Path};
use crate::shading::Degradado;
use crate::texto::Texto;
use crate::{freno, image};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

mod en_linea;
mod estado;
mod letras;
mod objetos;
mod recursos;
mod salida;

use estado::{Color, Gs, huella_m};
use letras::{Lector, de_texto};
pub(crate) use salida::cuenta;

static N: AtomicUsize = AtomicUsize::new(1);
fn nuevo_id() -> usize {
    N.fetch_add(1, Ordering::Relaxed)
}

/// Lo que comparten la página y todo lo que cuelga de ella.
pub struct Comun<'a> {
    doc: &'a Doc,
    formas: HashMap<(u64, u64), Arc<Lista>>,
    mascaras: HashMap<u64, Arc<Mascara>>,
    /// Las mismas, vistas desde los formularios.
    vistas: HashMap<u64, Arc<Mascara>>,
    /// Los guiones de los estados gráficos, por la lista de la que salen, que se guarda para que no haya otra en su sitio.
    guiones: HashMap<usize, (Arc<Vec<Obj>>, Option<Arc<Guion>>)>,
    imagenes: HashMap<(u32, u64), Option<Arc<image::Ref>>>,
    degradados: HashMap<u32, Option<Arc<Degradado>>>,
    capas: Capas,
    en_curso: Vec<u64>,
    /// Las fuentes escritas dentro de los recursos, por la dirección de su diccionario.
    directas: HashMap<usize, (Arc<Dict>, Arc<Fuente>)>,
    /// Y los espacios de color.
    espacios: HashMap<usize, (Obj, Option<Arc<Cs>>)>,
    /// Si no se quiere el dibujo, sino las letras.
    lector: Option<Box<Lector>>,
    /// Se enciende si la página ya no hace falta.
    cancela: Option<&'a AtomicBool>,
}

struct Interp<'a, 'b> {
    c: &'b mut Comun<'a>,
    l: Lista,
    gs: Gs,
    pila: Vec<Gs>,
    res: Obj,
    path: Path,
    /// Punto actual en el espacio del usuario.
    act: (f64, f64),
    ini: (f64, f64),
    recorte: Option<bool>,
    tm: M,
    tlm: M,
    clip_texto: Option<Path>,
    /// Desde qué elemento va el objeto de texto que está abierto.
    texto: Option<usize>,
    /// El último relleno, si es de rectángulos y se le pueden sumar más.
    rects: Option<(usize, u32)>,
    ocultas: Vec<bool>,
    n_ocultas: usize,
    /// Dentro de un glifo `d1` o de un mosaico sin color no se puede cambiar el color.
    sin_color: bool,
    ops: Vec<Obj>,
    est_llano: Option<u32>,
    vistos: Vistos,
}

/// Lo que ya se ha buscado por su nombre en los recursos de este contenido: hay páginas que lo piden un millón de veces.
#[derive(Default)]
struct Vistos {
    fuentes: Vec<(Name, Arc<Fuente>)>,
    espacios: Vec<(Name, Arc<Cs>)>,
    /// Gris, RGB y CMYK.
    basicos: [Option<Arc<Cs>>; 3],
    /// Las cajas de los últimos glifos: fuente, glifo y caja (nada si está vacío).
    cajas: Vec<(usize, u32, Option<Rect>)>,
    letras: Vec<Letra>,
    /// Las últimas, y por cuál se sigue.
    compuestas: ([letras::Compuesta; 4], usize),
}
const VISTOS: usize = 64;
const CAJAS: usize = 512;
impl Vistos {
    fn caja(&mut self, f: &Fuente, g: u32) -> Option<Rect> {
        if self.cajas.is_empty() {
            self.cajas.resize(CAJAS, (0, NADA, None));
        }
        let c = &mut self.cajas[(g as usize ^ f.id.wrapping_mul(101)) % CAJAS];
        if (c.0, c.1) != (f.id, g) || g == NADA {
            let gl = f.glifo(g);
            *c = (f.id, g, (!gl.path.vacio()).then_some(gl.caja));
        }
        c.2
    }
}

/// La lista de una página, en puntos de PDF (sin girar).
/// Si `cancela` se enciende a medias, da lo que lleve.
pub fn pagina(doc: &Doc, p: &Pagina, cancela: Option<&AtomicBool>) -> Arc<Lista> {
    let mut c = comun(doc);
    c.cancela = cancela;
    let mut i = Interp::new(&mut c, Gs::new(), doc.resolve(&p.recursos));
    i.contenido(p);
    i.l.cmyk = objetos::espacio(doc, &p.dict);
    i.fin()
}
/// Las letras de una página de ese tamaño; `base` la pone derecha y con la y hacia abajo.
pub fn texto(doc: &Doc, p: &Pagina, base: &M, ancho: f64, alto: f64) -> Texto {
    let mut c = comun(doc);
    c.lector = Some(Box::new(Lector::nuevo(base, ancho, alto)));
    let mut i = Interp::new(&mut c, Gs::new(), doc.resolve(&p.recursos));
    i.gs.ctm = *base;
    i.contenido(p);
    drop(i);
    c.lector.map(|l| l.armador.acaba()).unwrap_or_default()
}
fn comun(doc: &Doc) -> Comun<'_> {
    Comun {
        doc,
        formas: HashMap::new(),
        mascaras: HashMap::new(),
        vistas: HashMap::new(),
        guiones: HashMap::new(),
        imagenes: HashMap::new(),
        degradados: HashMap::new(),
        capas: Capas::new(doc),
        en_curso: vec![],
        directas: HashMap::new(),
        espacios: HashMap::new(),
        lector: None,
        cancela: None,
    }
}

fn conocido(d: &Doc, o: &Obj, clave: &str) -> Obj {
    o.as_dict().map(|r| d.at(r, clave)).unwrap_or_default()
}

/// Unos contenidos de más de esto no se juntan en memoria.
const MUCHO: usize = 1 << 28;

/// De los contenidos que una página cita muchas veces, quita los que no llevan más que espacios.
fn sin_relleno(doc: &Doc, v: &mut Vec<Arc<crate::obj::Stream>>) {
    let clave = |s: &Arc<crate::obj::Stream>| if s.id.0 != 0 { s.id.0 as usize } else { Arc::as_ptr(s) as usize };
    let mut veces: HashMap<usize, (usize, bool)> = HashMap::new();
    for s in v.iter() {
        veces.entry(clave(s)).or_default().0 += 1;
    }
    for s in v.iter() {
        let n = veces.get_mut(&clave(s)).unwrap();
        if n.0 > 8 {
            *n = (0, doc.en_blanco(s));
        }
    }
    v.retain(|s| !veces[&clave(s)].1);
}

impl<'a, 'b> Interp<'a, 'b> {
    fn new(c: &'b mut Comun<'a>, gs: Gs, res: Obj) -> Self {
        Interp {
            c,
            l: Lista::default(),
            gs,
            pila: vec![],
            res,
            path: Path::default(),
            act: (0.0, 0.0),
            ini: (0.0, 0.0),
            recorte: None,
            tm: M::ID,
            tlm: M::ID,
            clip_texto: None,
            texto: None,
            rects: None,
            ocultas: vec![],
            n_ocultas: 0,
            sin_color: false,
            ops: vec![],
            est_llano: None,
            vistos: Vistos::default(),
        }
    }
    /// El contenido de la página y sus anotaciones.
    fn contenido(&mut self, p: &Pagina) {
        let doc = self.c.doc;
        let mut v: Vec<Arc<crate::obj::Stream>> = match doc.at(&p.dict, "Contents") {
            Obj::Stream(s) => vec![s],
            Obj::Array(a) => a.iter().filter_map(|o| if let Obj::Stream(s) = doc.resolve(o) { Some(s) } else { None }).collect(),
            _ => vec![],
        };
        sin_relleno(doc, &mut v);
        let mut datos: Vec<u8> = vec![];
        let junto = !crate::cinta::compensa(doc, &v)
            && v.iter().all(|s| {
                let b = doc.stream(s);
                if datos.is_empty() {
                    datos = b;
                } else {
                    datos.push(b'\n');
                    datos.extend_from_slice(&b);
                }
                v.len() == 1 || datos.len() < MUCHO
            });
        if junto {
            self.corre(&datos);
        } else {
            // en cadena no hace falta tenerlo todo a la vez
            drop(datos);
            crate::cinta::Cinta::con(doc, &v, |c| self.corre_cinta(c));
        }
        self.pila.clear();
        self.gs = self.gs_nuevo();
        self.anotaciones(p);
    }
    fn gs_nuevo(&self) -> Gs {
        let mut g = Gs::new();
        if let Some(l) = &self.c.lector {
            g.ctm = l.base;
        }
        g
    }
    fn fin(mut self) -> Arc<Lista> {
        self.cierra_texto();
        cuenta(self.l)
    }

    // ---- operandos y recursos ----

    /// Operando `k` de los `n` últimos.
    #[inline]
    fn n(&self, k: usize, n: usize) -> f64 {
        let l = self.ops.len();
        if l < n {
            return self.ops.get(k).and_then(|o| o.num()).unwrap_or(0.0);
        }
        self.ops[l - n + k].num().unwrap_or(0.0)
    }
    fn numeros(&self) -> Vec<f64> {
        self.ops.iter().filter_map(|o| o.num()).collect()
    }
    fn matriz6(&self) -> M {
        let v: [f64; 6] = std::array::from_fn(|i| self.n(i, 6));
        M::de(&v).unwrap_or(M::ID)
    }

    // ---- el bucle ----

    fn corre(&mut self, d: &[u8]) {
        let mut lx = Lexer::new(d, 0);
        loop {
            match lx.next() {
                Tok::Eof => break,
                Tok::Int(i) => self.ops.push(Obj::Int(i)),
                Tok::Real(r) => self.ops.push(Obj::Real(r)),
                Tok::Key(b"BI") => {
                    self.ops.clear();
                    self.en_linea(&mut lx);
                }
                Tok::Key(_) if freno::para_de_leer(self.c.cancela) => break,
                Tok::Key(k) => {
                    match k {
                        b"true" => self.ops.push(Obj::Bool(true)),
                        b"false" => self.ops.push(Obj::Bool(false)),
                        b"null" => self.ops.push(Obj::Null),
                        _ => {
                            self.operador(k);
                            self.ops.clear();
                        }
                    }
                }
                t @ (Tok::Str(_) | Tok::Name(_) | Tok::ArrOpen | Tok::DictOpen) => {
                    let o = lx.object_from(t, 0);
                    self.ops.push(o);
                }
                _ => {}
            }
            if self.ops.len() > 4096 {
                self.ops.drain(..2048);
            }
        }
        self.ops.clear();
    }

    /// Lo mismo, con los datos ya troceados por otros hilos.
    fn corre_cinta(&mut self, c: &Cinta) {
        // lo que ha quedado a medias del bloque anterior
        let mut cola: Vec<u8> = vec![];
        while let Some((b, mut h)) = c.toma() {
            if freno::para_de_leer(self.c.cancela) {
                return;
            }
            let mut d = std::borrow::Cow::Borrowed(b.datos());
            if !cola.is_empty() {
                cola.extend_from_slice(b.datos());
                d = std::mem::take(&mut cola).into();
                h = cinta::trocea(&d);
            }
            let corte = h.corte;
            self.ordenes(h, &d);
            if let Some(k) = corte {
                let r = &d[k.en..];
                if k.sigue && r.len() < 1 << 20 {
                    cola = r.to_vec();
                } else {
                    let r = c.resto(r.to_vec());
                    self.corre(&r);
                    return;
                }
            }
        }
        self.corre(&cola);
    }
    /// Las órdenes de un bloque, que se ha sacado de `d`.
    fn ordenes(&mut self, h: Hecho, d: &[u8]) {
        let (mut o0, mut p0) = (0, 0);
        let mut objs = h.objs.into_iter();
        let mut letreros = h.letreros.into_iter();
        for x in h.ordenes {
            match x {
                Orden::Traza { o, p, act, ini } => {
                    let (o, p) = (o as usize, p as usize);
                    if self.c.lector.is_some() {
                        self.ops.clear();
                        continue;
                    }
                    // dos `m` seguidos: vale el último
                    if self.path.ops.last() == Some(&crate::path::MUEVE) {
                        self.path.ops.pop();
                        self.path.p.pop();
                    }
                    self.path.ops.extend_from_slice(&h.path.ops[o0..o]);
                    let m = self.gs.ctm;
                    self.path.p.extend(h.path.p[p0..p].iter().map(|q| m.ap(q.0, q.1)));
                    (self.act, self.ini) = (act, ini);
                    (o0, p0) = (o, p);
                    self.ops.clear();
                }
                Orden::Rect { x, y, w, h, par } => {
                    self.rect_rapido(x, y, w, h, par);
                    self.ops.clear();
                }
                Orden::Letrero => {
                    let Some(l) = letreros.next() else { continue };
                    self.ops.clear();
                    self.operador(b"BT");
                    self.gs.cuerpo = l.cuerpo;
                    self.pon_fuente(&d[l.fuente]);
                    match l.sitio {
                        Sitio::Tm(v) => self.coloca(&v),
                        Sitio::Td(x, y) => self.salto(x, y),
                    }
                    if let Some(f) = self.gs.fuente.clone() {
                        self.muestra(&f, &d[l.cadena]);
                    }
                    self.operador(b"ET");
                }
                Orden::Op { k, n } => {
                    self.ops.extend(objs.by_ref().take(n as usize));
                    let l = k.iter().position(|c| *c == 0).unwrap_or(4);
                    self.operador(&k[..l]);
                    self.ops.clear();
                }
            }
        }
        // operandos cuyo operador viene en el bloque siguiente
        self.ops.extend(objs);
        if self.ops.len() > cinta::OPERANDOS {
            self.ops.drain(..cinta::OPERANDOS / 2);
        }
    }
    fn pon_fuente(&mut self, n: &[u8]) {
        if let Some((_, f)) = self.vistos.fuentes.iter().find(|x| *x.0 == *n) {
            self.gs.fuente = Some(f.clone());
            return;
        }
        let o = self.recurso("Font", n);
        let f = self.fuente(&o);
        if self.vistos.fuentes.len() < VISTOS {
            self.vistos.fuentes.push((n.into(), f.clone()));
        }
        self.gs.fuente = Some(f);
    }
    fn rect_rapido(&mut self, x: f64, y: f64, w: f64, h: f64, par: bool) {
        if self.c.lector.is_some() {
            return;
        }
        if self.path.vacio() && self.recorte.is_none() && self.gs.ctm.recta() && self.gs.af == 1.0 && self.gs.bm == Mezcla::Normal && self.gs.masc.is_none() {
            self.act = (x, y);
            self.ini = self.act;
            if self.n_ocultas > 0 {
                return;
            }
            let Some(tinta) = self.tinta(false) else { return };
            let m = self.gs.ctm;
            let p0 = m.ap(x, y);
            let p1 = m.ap(x + w, y + h);
            let r = Rect::new(p0.0.min(p1.0), p0.1.min(p1.1), p0.0.max(p1.0), p0.1.max(p1.1));
            self.rectangulo(r, tinta);
            return;
        }
        let m = self.gs.ctm;
        for (i, (px, py)) in [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].into_iter().enumerate() {
            let q = m.ap(px, py);
            if i == 0 {
                self.path.mueve(q.0, q.1);
            } else {
                self.path.linea(q.0, q.1);
            }
        }
        self.path.cierra();
        self.act = (x, y);
        self.ini = self.act;
        self.cierra_path(Some(par), false);
    }

    fn operador(&mut self, k: &[u8]) {
        if freno::para_de_leer(self.c.cancela) || self.c.lector.is_some() && !de_texto(k) {
            return;
        }
        match k {
            // trazados
            b"m" => {
                let (x, y) = (self.n(0, 2), self.n(1, 2));
                let q = self.gs.ctm.ap(x, y);
                self.path.mueve(q.0, q.1);
                self.act = (x, y);
                self.ini = self.act;
            }
            b"l" => {
                let (x, y) = (self.n(0, 2), self.n(1, 2));
                self.linea(x, y);
            }
            b"c" => {
                let v: [f64; 6] = std::array::from_fn(|i| self.n(i, 6));
                self.curva((v[0], v[1]), (v[2], v[3]), (v[4], v[5]));
            }
            b"v" => {
                let v: [f64; 4] = std::array::from_fn(|i| self.n(i, 4));
                self.curva(self.act, (v[0], v[1]), (v[2], v[3]));
            }
            b"y" => {
                let v: [f64; 4] = std::array::from_fn(|i| self.n(i, 4));
                self.curva((v[0], v[1]), (v[2], v[3]), (v[2], v[3]));
            }
            b"h" => {
                self.path.cierra();
                self.act = self.ini;
            }
            b"re" => {
                let [x, y, w, h]: [f64; 4] = std::array::from_fn(|i| self.n(i, 4));
                let m = self.gs.ctm;
                for (i, (x, y)) in [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].into_iter().enumerate() {
                    let q = m.ap(x, y);
                    if i == 0 {
                        self.path.mueve(q.0, q.1)
                    } else {
                        self.path.linea(q.0, q.1)
                    }
                }
                self.path.cierra();
                self.act = (x, y);
                self.ini = self.act;
            }
            b"S" => self.cierra_path(None, true),
            b"s" => {
                self.path.cierra();
                self.cierra_path(None, true)
            }
            b"f" | b"F" => self.cierra_path(Some(false), false),
            b"f*" => self.cierra_path(Some(true), false),
            b"B" => self.cierra_path(Some(false), true),
            b"B*" => self.cierra_path(Some(true), true),
            b"b" => {
                self.path.cierra();
                self.cierra_path(Some(false), true)
            }
            b"b*" => {
                self.path.cierra();
                self.cierra_path(Some(true), true)
            }
            b"n" => self.cierra_path(None, false),
            b"W" => self.recorte = Some(false),
            b"W*" => self.recorte = Some(true),
            // estado
            b"q" => {
                if self.pila.len() < 1 << 20 {
                    self.pila.push(self.gs.clone())
                }
            }
            b"Q" => {
                if let Some(g) = self.pila.pop() {
                    self.gs = g;
                }
            }
            b"cm" => {
                let m = self.matriz6();
                self.gs.ctm = m.por(&self.gs.ctm);
            }
            b"w" => {
                let w = self.n(0, 1).abs();
                Arc::make_mut(&mut self.gs.trazo).ancho = w;
            }
            b"J" => {
                let v = self.n(0, 1) as u8;
                Arc::make_mut(&mut self.gs.trazo).remate = v.min(2);
            }
            b"j" => {
                let v = self.n(0, 1) as u8;
                Arc::make_mut(&mut self.gs.trazo).union = v.min(2);
            }
            b"M" => {
                let v = self.n(0, 1);
                Arc::make_mut(&mut self.gs.trazo).inglete = v;
            }
            b"d" => {
                let fase = self.ops.last().and_then(|o| o.num()).unwrap_or(0.0);
                if let Some(a) = self.ops.iter().find_map(|o| o.as_array()) {
                    let g = Guion::new(a.iter().map(|o| o.num().unwrap_or(0.0)));
                    let t = Arc::make_mut(&mut self.gs.trazo);
                    t.guion = g;
                    t.fase = fase;
                }
            }
            b"gs" => {
                if let Some(n) = self.ops.last().and_then(|o| o.as_name()) {
                    let e = self.c.doc.resolve(&self.recurso("ExtGState", n));
                    if let Some(e) = e.as_dict() {
                        self.estado_ext(&e.clone());
                    }
                }
            }
            b"i" | b"ri" => {}
            // color
            b"g" | b"rg" | b"k" | b"G" | b"RG" | b"K" => {
                let t = k[0].is_ascii_uppercase();
                let (n, nc) = match k[0] | 32 {
                    b'g' => ("DeviceGray", 1),
                    b'r' => ("DeviceRGB", 3),
                    _ => ("DeviceCMYK", 4),
                };
                if self.sin_color {
                    return;
                }
                let v: [f64; 4] = std::array::from_fn(|i| if i < nc { self.n(i, nc) } else { 0.0 });
                let hecho = &mut self.vistos.basicos[nc / 2];
                if hecho.is_none() {
                    *hecho = Cs::new(self.c.doc, &Obj::name(n), &self.res);
                }
                if let Some(cs) = hecho.clone() {
                    let tinta = Tinta::Color(cs.rgb(&v[..nc]));
                    self.pon(t, Color { cs, tinta });
                }
            }
            b"cs" | b"CS" => {
                if self.sin_color {
                    return;
                }
                if let Some(o) = self.ops.last().cloned() {
                    let nombre = if let Obj::Name(n) = &o { Some(n.clone()) } else { None };
                    if let Some((_, cs)) = nombre.as_ref().and_then(|n| self.vistos.espacios.iter().find(|x| x.0 == *n)) {
                        let cs = cs.clone();
                        self.pon_espacio(k[0] == b'C', cs);
                        return;
                    }
                    let o = match o.as_name() {
                        Some(n) => {
                            let r = self.recurso("ColorSpace", n);
                            if r.is_null() || matches!(n, b"DeviceGray" | b"DeviceRGB" | b"DeviceCMYK" | b"Pattern") {
                                o
                            } else {
                                r
                            }
                        }
                        None => o,
                    };
                    let cs = match &o {
                        Obj::Array(a) => {
                            let k = Arc::as_ptr(a) as usize;
                            match self.c.espacios.get(&k) {
                                Some((_, c)) => c.clone(),
                                None => {
                                    let c = Cs::new(self.c.doc, &o, &self.res);
                                    self.c.espacios.insert(k, (o.clone(), c.clone()));
                                    c
                                }
                            }
                        }
                        o => Cs::new(self.c.doc, o, &self.res),
                    };
                    if let Some(cs) = cs {
                        if let Some(n) = nombre.filter(|_| self.vistos.espacios.len() < VISTOS) {
                            self.vistos.espacios.push((n, cs.clone()));
                        }
                        self.pon_espacio(k[0] == b'C', cs);
                    }
                }
            }
            b"sc" | b"scn" | b"SC" | b"SCN" => {
                if self.sin_color {
                    return;
                }
                let t = k[0] == b'S';
                let cs = if t { self.gs.s.cs.clone() } else { self.gs.f.cs.clone() };
                let tinta = if let Cs::Patron(base) = &*cs {
                    let Some(n) = self.ops.last().and_then(|o| o.as_name()) else { return };
                    let o = self.recurso("Pattern", n);
                    let v = self.numeros();
                    let c = base.as_ref().map(|b| b.rgb(&v)).unwrap_or([0.0; 3]);
                    self.patron(&o, c).unwrap_or(Tinta::Nada)
                } else if let Some(n) = self.ops.last().and_then(|o| o.as_name()) {
                    // sin haber puesto antes el espacio /Pattern
                    let o = self.recurso("Pattern", n);
                    match self.patron(&o, [0.0; 3]) {
                        Some(t) => t,
                        None => return,
                    }
                } else if cs.invisible() {
                    Tinta::Nada
                } else {
                    Tinta::Color(cs.rgb(&self.numeros()))
                };
                self.pon(t, Color { cs, tinta });
            }
            b"sh" => {
                if let Some(n) = self.ops.last().and_then(|o| o.as_name()) {
                    let o = self.recurso("Shading", n);
                    if let Some(s) = self.degradado(&o) {
                        let e = self.estado(self.gs.af, self.gs.bm, self.gs.masc.clone());
                        let mut caja = self.caja_clip();
                        if let Some(b) = &s.caja {
                            caja = caja.corta(&b.con(&self.gs.ctm));
                        }
                        self.emite(Que::Degradado { s, m: Box::new(self.gs.ctm), fondo: false }, caja, e);
                    }
                }
            }
            // objetos
            b"Do" => {
                if let Some(n) = self.ops.last().and_then(|o| o.as_name()) {
                    let o = self.recurso("XObject", n);
                    if let Obj::Stream(s) = self.c.doc.resolve(&o) {
                        self.objeto(&s);
                    }
                }
            }
            // contenido marcado
            b"BMC" | b"BDC" => {
                let mut ve = true;
                if k == b"BDC" && self.ops.first().is_some_and(|o| o.is_name("OC")) {
                    let o = match self.ops.get(1) {
                        Some(Obj::Name(n)) => self.recurso("Properties", n),
                        Some(o) => o.clone(),
                        None => Obj::Null,
                    };
                    ve = self.c.capas.visible(self.c.doc, &o);
                }
                self.ocultas.push(!ve);
                self.n_ocultas += !ve as usize;
            }
            b"EMC" => {
                if self.ocultas.pop() == Some(true) {
                    self.n_ocultas -= 1;
                }
            }
            b"MP" | b"DP" | b"BX" | b"EX" => {}
            b"d0" => {}
            b"d1" => {
                // solo da la forma: también los trazos salen del color del texto
                self.sin_color = true;
                self.gs.s = self.gs.f.clone();
            }
            // texto
            b"BT" => {
                self.tm = M::ID;
                self.tlm = M::ID;
                self.cierra_texto();
                self.texto = Some(self.l.items.len());
            }
            b"ET" => {
                self.cierra_texto();
                // si ninguna letra tenía dibujo, no se recorta nada (9.3.6)
                if let Some(p) = self.clip_texto.take().filter(|p| !p.vacio()) {
                    self.recorta(p, false);
                }
            }
            b"Tc" => self.gs.tc = self.n(0, 1),
            b"Tw" => self.gs.tw = self.n(0, 1),
            b"Tz" => self.gs.th = self.n(0, 1) / 100.0,
            b"TL" => self.gs.tl = self.n(0, 1),
            b"Ts" => self.gs.alza = self.n(0, 1),
            b"Tr" => self.gs.modo = (self.n(0, 1) as i64).clamp(0, 7),
            b"Tf" => {
                self.gs.cuerpo = self.n(1, 2);
                if let Some(n) = self.ops.iter().rev().find_map(|o| if let Obj::Name(n) = o { Some(n.clone()) } else { None }) {
                    self.pon_fuente(&n);
                }
            }
            b"Td" => {
                let (x, y) = (self.n(0, 2), self.n(1, 2));
                self.salto(x, y);
            }
            b"TD" => {
                let (x, y) = (self.n(0, 2), self.n(1, 2));
                self.gs.tl = -y;
                self.salto(x, y);
            }
            b"Tm" => {
                let v = std::array::from_fn(|i| self.n(i, 6));
                self.coloca(&v);
            }
            b"T*" => self.salto(0.0, -self.gs.tl),
            b"Tj" => self.muestra_ultimo(),
            b"'" => {
                self.salto(0.0, -self.gs.tl);
                self.muestra_ultimo();
            }
            b"\"" => {
                self.gs.tw = self.n(0, 3);
                self.gs.tc = self.n(1, 3);
                self.salto(0.0, -self.gs.tl);
                self.muestra_ultimo();
            }
            b"TJ" => {
                if let Some(Obj::Array(a)) = self.ops.last().cloned() {
                    let Some(f) = self.gs.fuente.clone() else { return };
                    for o in a.iter() {
                        match o {
                            Obj::Str(s) => self.muestra(&f, s),
                            o => {
                                if let Some(n) = o.num() {
                                    let t = -n / 1000.0 * self.gs.cuerpo;
                                    if f.vertical {
                                        self.avanza(0.0, t)
                                    } else {
                                        self.avanza(t * self.gs.th, 0.0)
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn linea(&mut self, x: f64, y: f64) {
        let q = self.gs.ctm.ap(x, y);
        if self.path.vacio() {
            // falta el `m`: se empieza aquí
            self.path.mueve(q.0, q.1);
            self.ini = (x, y);
        } else {
            self.path.linea(q.0, q.1);
        }
        self.act = (x, y);
    }
    fn curva(&mut self, a: (f64, f64), b: (f64, f64), c: (f64, f64)) {
        let m = self.gs.ctm;
        let [a, b, q] = [a, b, c].map(|p| m.ap(p.0, p.1));
        if self.path.vacio() {
            self.path.mueve(a.0, a.1);
            self.ini = c;
        }
        self.path.curva(a, b, q);
        self.act = c;
    }
    /// Un espacio de color recién puesto, con su color inicial.
    fn pon_espacio(&mut self, trazo: bool, cs: Arc<Cs>) {
        let tinta = match &*cs {
            Cs::Patron(_) => Tinta::Nada,
            c if c.invisible() => Tinta::Nada,
            c => Tinta::Color(c.rgb(&c.inicial())),
        };
        self.pon(trazo, Color { cs, tinta });
    }
    fn pon(&mut self, trazo: bool, c: Color) {
        if trazo {
            self.gs.s = c
        } else {
            self.gs.f = c
        }
    }
}
