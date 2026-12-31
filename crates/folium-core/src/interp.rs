//! Intérprete de contenidos: convierte los operadores de la página en una `Lista`.
use crate::texto::{Armador, Suelta, Texto};
use crate::cinta::{self, Cinta, Hecho, Orden};
use crate::color::Cs;
use crate::doc::{Doc, Pagina};
use crate::filters::flate::{Estado as EstZ, Inflater};
use crate::filters::Params;
use crate::font::{Fuente, Letra, NADA};
use crate::freno;
use crate::function::Funcion;
use crate::geom::{Rect, M};
use crate::image;
use crate::lista::*;
use crate::obj::*;
use crate::path::{caja_trazo, Path, Trazo};
use crate::shading::Degradado;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

static N: AtomicUsize = AtomicUsize::new(1);
fn nuevo_id() -> usize {
    N.fetch_add(1, Ordering::Relaxed)
}

/// Lo que comparten la página y todo lo que cuelga de ella.
pub struct Comun<'a> {
    doc: &'a Doc,
    formas: HashMap<(u64, u64), Arc<Lista>>,
    mascaras: HashMap<u64, Arc<Mascara>>,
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
/// Lo que hace falta para sacar el texto de una página en vez de dibujarla.
struct Lector {
    base: M,
    armador: Armador,
    /// Letras que han pasado, aunque caigan fuera de la página.
    vistas: usize,
    /// Los formularios en los que no hay letras, y los bytes de los demás que ya se han leído.
    mudos: HashSet<u32>,
    gasto: usize,
}
const GASTO: usize = 1 << 29;
/// Los operadores que cambian el texto o su sitio.
fn de_texto(k: &[u8]) -> bool {
    matches!(
        k,
        b"q" | b"Q" | b"cm" | b"gs" | b"Do" | b"BMC" | b"BDC" | b"EMC" | b"BT" | b"Tc" | b"Tw" | b"Tz" | b"TL" | b"Ts" | b"Tr" | b"Tf" | b"Td" | b"TD" | b"Tm" | b"T*" | b"Tj" | b"'" | b"\"" | b"TJ"
    )
}

#[derive(Clone)]
struct Color {
    cs: Arc<Cs>,
    tinta: Tinta,
}
#[derive(Clone)]
struct Gs {
    ctm: M,
    clip: u32,
    f: Color,
    s: Color,
    trazo: Arc<Trazo>,
    af: f32,
    as_: f32,
    bm: Mezcla,
    masc: Option<Arc<Mascara>>,
    fuente: Option<Arc<Fuente>>,
    cuerpo: f64,
    tc: f64,
    tw: f64,
    th: f64,
    tl: f64,
    alza: f64,
    modo: i64,
    /// `TK`: las letras que se pisan dentro de un objeto de texto no se suman.
    tk: bool,
}
impl Gs {
    fn new() -> Gs {
        let negro = Color { cs: Cs::gris(), tinta: Tinta::Color([0.0; 3]) };
        Gs {
            ctm: M::ID,
            clip: 0,
            f: negro.clone(),
            s: negro,
            trazo: Arc::new(Trazo::default()),
            af: 1.0,
            as_: 1.0,
            bm: Mezcla::Normal,
            masc: None,
            fuente: None,
            cuerpo: 0.0,
            tc: 0.0,
            tw: 0.0,
            th: 1.0,
            tl: 0.0,
            alza: 0.0,
            modo: 0,
            tk: true,
        }
    }
    /// Todo lo que hereda un formulario, resumido en un número.
    fn huella(&self, res: &Obj, propio: bool) -> u64 {
        let mut h = DefaultHasher::new();
        for c in [&self.f, &self.s] {
            (Arc::as_ptr(&c.cs) as usize).hash(&mut h);
            huella_tinta(&c.tinta, &mut h);
        }
        let t = &self.trazo;
        for x in [t.ancho, t.inglete, t.fase, self.cuerpo, self.tc, self.tw, self.th, self.tl, self.alza, self.af as f64, self.as_ as f64] {
            x.to_bits().hash(&mut h);
        }
        for x in &t.guion {
            x.to_bits().hash(&mut h);
        }
        (t.remate, t.union, self.bm as u8, self.modo, self.tk).hash(&mut h);
        self.masc.as_ref().map(|m| m.id).hash(&mut h);
        self.fuente.as_ref().map(|f| f.id).hash(&mut h);
        if !propio {
            res.as_dict().map(|d| Arc::as_ptr(d) as usize).hash(&mut h);
        }
        h.finish()
    }
}
fn huella_m(m: &M, h: &mut DefaultHasher) {
    for x in [m.a, m.b, m.c, m.d, m.e, m.f] {
        x.to_bits().hash(h);
    }
}
fn huella_tinta(t: &Tinta, h: &mut DefaultHasher) {
    match t {
        Tinta::Color(c) => c.map(|x| x.to_bits()).hash(h),
        Tinta::Mosaico(p) => {
            1.hash(h);
            p.l.id.hash(h);
            huella_m(&p.m, h);
        }
        Tinta::Degradado(s, m) => {
            2.hash(h);
            (Arc::as_ptr(s) as usize).hash(h);
            huella_m(m, h);
        }
        Tinta::Nada => 3.hash(h),
    }
}

/// Capas opcionales: qué está apagado.
struct Capas {
    off: HashSet<u32>,
    /// Lo ya consultado, por objeto o por diccionario directo.
    sabidas: std::cell::RefCell<HashMap<(u32, usize), bool>>,
}
impl Capas {
    fn new(doc: &Doc) -> Capas {
        let mut off = HashSet::new();
        let cat = doc.catalogo();
        let p = doc.at(&cat, "OCProperties");
        if let Some(p) = p.as_dict() {
            let d = doc.at(p, "D");
            let vacio = Arc::new(Dict::new());
            let d = d.as_dict().unwrap_or(&vacio);
            let refs = |o: Obj| -> Vec<u32> { o.as_array().map(|a| a.iter().filter_map(|x| if let Obj::Ref(n, _) = x { Some(*n) } else { None }).collect()).unwrap_or_default() };
            if doc.at(d, "BaseState").is_name("OFF") {
                off.extend(refs(doc.at(p, "OCGs")));
                for r in refs(doc.at(d, "ON")) {
                    off.remove(&r);
                }
            }
            off.extend(refs(doc.at(d, "OFF")));
            // lo que se enciende o apaga solo, según para qué se use
            for u in doc.at(d, "AS").as_array().map(|a| a.to_vec()).unwrap_or_default() {
                let u = doc.resolve(&u);
                let Some(u) = u.as_dict() else { continue };
                if !doc.at(u, "Event").is_name("View") {
                    continue;
                }
                for r in refs(doc.at(u, "OCGs")) {
                    let o = doc.get(r);
                    let v = o.as_dict().map(|o| doc.at(o, "Usage")).and_then(|u| u.as_dict().map(|u| doc.at(u, "View"))).and_then(|v| v.as_dict().map(|v| doc.at(v, "ViewState")));
                    match v.as_ref().and_then(|v| v.as_name()) {
                        Some(b"OFF") => {
                            off.insert(r);
                        }
                        Some(b"ON") => {
                            off.remove(&r);
                        }
                        _ => {}
                    }
                }
            }
        }
        Capas { off, sabidas: Default::default() }
    }
    fn visible(&self, doc: &Doc, o: &Obj) -> bool {
        if o.is_null() {
            return true;
        }
        let id = if let Obj::Ref(n, _) = o { Some(*n) } else { None };
        if id.is_some_and(|n| self.off.contains(&n)) {
            return false;
        }
        let r = doc.resolve(o);
        let Some(d) = r.as_dict() else { return true };
        if !doc.at(d, "Type").is_name("OCMD") {
            return true;
        }
        let k = (id.unwrap_or(0), if id.is_some() { 0 } else { Arc::as_ptr(d) as usize });
        self.recuerda(k, || self.condicion(doc, d))
    }
    /// Una consulta se hace una vez; mientras se hace, la que se pregunte a sí misma cuenta como visible.
    fn recuerda(&self, k: (u32, usize), f: impl FnOnce() -> bool) -> bool {
        if let Some(v) = self.sabidas.borrow().get(&k) {
            return *v;
        }
        self.sabidas.borrow_mut().insert(k, true);
        let v = f();
        self.sabidas.borrow_mut().insert(k, v);
        v
    }
    fn condicion(&self, doc: &Doc, d: &Arc<Dict>) -> bool {
        if let Some(v) = doc.at(d, "VE").as_array() {
            return self.expr(doc, v, 0);
        }
        let g = d.get("OCGs");
        let lista: Vec<Obj> = match doc.resolve(g) {
            Obj::Array(a) => a.iter().filter(|x| !doc.resolve(x).is_null()).cloned().collect(),
            Obj::Null => vec![],
            _ => vec![g.clone()],
        };
        if lista.is_empty() {
            return true;
        }
        let mut on = lista.iter().map(|g| self.visible(doc, g));
        match doc.at(d, "P").as_name() {
            Some(b"AllOn") => on.all(|x| x),
            Some(b"AnyOff") => on.any(|x| !x),
            Some(b"AllOff") => on.all(|x| !x),
            _ => on.any(|x| x),
        }
    }
    fn expr(&self, doc: &Doc, v: &[Obj], prof: usize) -> bool {
        let Some(op) = v.first().map(|o| doc.resolve(o)) else { return true };
        if prof > 64 {
            return true;
        }
        let mut r = v[1..].iter().map(|o| match doc.resolve(o) {
            Obj::Array(a) => match o {
                Obj::Ref(n, _) => self.recuerda((*n, 1), || self.expr(doc, &a, prof + 1)),
                _ => self.expr(doc, &a, prof + 1),
            },
            _ => self.visible(doc, o),
        });
        match op.as_name() {
            Some(b"And") => r.all(|x| x),
            Some(b"Or") => r.any(|x| x),
            Some(b"Not") => !r.next().unwrap_or(false),
            _ => true,
        }
    }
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
    i.fin()
}
/// Las letras de una página de ese tamaño; `base` la pone derecha y con la y hacia abajo.
pub fn texto(doc: &Doc, p: &Pagina, base: &M, ancho: f64, alto: f64) -> Texto {
    let mut c = comun(doc);
    c.lector = Some(Box::new(Lector { base: *base, armador: Armador::nuevo(ancho, alto), vistas: 0, mudos: HashSet::new(), gasto: 0 }));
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

/// Los datos de la lista ya acabada.
fn cuenta(mut l: Lista) -> Arc<Lista> {
    let mut r = Rect::NADA;
    let mut peso = 0.0;
    let mut llana = l.estados.iter().all(|e| e.mezcla == Mezcla::Normal);
    let mut vistos = vec![false; l.clips.len()];
    for (n, i) in l.items.iter().enumerate() {
        let mut k = i.clip;
        while k != 0 {
            let c = &mut l.clips[k as usize - 1];
            c.hasta = n as u32;
            // de su padre hay que sacarlo la primera vez
            k = if std::mem::replace(&mut vistos[k as usize - 1], true) { 0 } else { c.padre };
        }
        r = r.une(&de32(&i.caja));
        peso += match &i.que {
            Que::Relleno { t, tinta, .. } | Que::Trazo { t, tinta, .. } => {
                let p = if let Tinta::Mosaico(p) = &l.tintas[*tinta as usize] { p.l.peso } else { 0.0 };
                1.0 + t.np as f64 * 0.05 + p
            }
            Que::Rect { tinta, .. } => {
                let p = if let Tinta::Mosaico(p) = &l.tintas[*tinta as usize] { p.l.peso } else { 0.0 };
                1.2 + p
            }
            Que::Glifos { de, a, .. } => (a - de) as f64,
            Que::Degradado { s, .. } => s.peso(),
            Que::Forma { l, .. } | Que::Grupo { l, .. } => {
                llana &= l.llana;
                1.0 + l.peso
            }
            _ => 2.0,
        };
    }
    let mut bloques = HashMap::new();
    for i in &l.items {
        if let Que::Relleno { t, .. } | Que::Trazo { t, .. } = &i.que {
            if t.no > 4096 {
                bloques.insert(t.o, l.tz(t).en_bloques());
            }
        }
    }
    l.bloques = bloques;
    for e in &l.estados {
        if let Some(m) = &e.masc {
            peso += m.l.peso;
        }
    }
    l.caja = r;
    l.peso = peso;
    l.llana = llana;
    l.id = nuevo_id();
    l.items.shrink_to_fit();
    l.rects.shrink_to_fit();
    l.pts.shrink_to_fit();
    l.ops.shrink_to_fit();
    Arc::new(l)
    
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
        let v: Vec<Arc<crate::obj::Stream>> = match doc.at(&p.dict, "Contents") {
            Obj::Stream(s) => vec![s],
            Obj::Array(a) => a.iter().filter_map(|o| if let Obj::Stream(s) = doc.resolve(o) { Some(s) } else { None }).collect(),
            _ => vec![],
        };
        if crate::cinta::compensa(doc, &v) {
            crate::cinta::Cinta::con(doc, &v, |c| self.corre_cinta(c));
        } else {
            let mut datos: Vec<u8> = vec![];
            for s in &v {
                let b = doc.stream(s);
                if datos.is_empty() {
                    datos = b;
                } else {
                    datos.push(b'\n');
                    datos.extend_from_slice(&b);
                }
            }
            self.corre(&datos);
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

    // ---- salida ----

    fn caja_clip(&self) -> Rect {
        if self.gs.clip == 0 {
            Rect::TODO
        } else {
            self.l.clips[self.gs.clip as usize - 1].caja
        }
    }
    fn estado(&mut self, alfa: f32, bm: Mezcla, masc: Option<Arc<Mascara>>) -> u32 {
        if alfa == 1.0 && bm == Mezcla::Normal && masc.is_none() {
            if let Some(i) = self.est_llano {
                return i;
            }
            let e = Estado { alfa, mezcla: bm, masc: None };
            for (i, x) in self.l.estados.iter().enumerate().rev().take(16) {
                if x.igual(&e) {
                    self.est_llano = Some(i as u32);
                    return i as u32;
                }
            }
            self.l.estados.push(e);
            let i = self.l.estados.len() as u32 - 1;
            self.est_llano = Some(i);
            return i;
        }
        let e = Estado { alfa, mezcla: bm, masc };
        for (i, x) in self.l.estados.iter().enumerate().rev().take(16) {
            if x.igual(&e) {
                return i as u32;
            }
        }
        self.l.estados.push(e);
        self.l.estados.len() as u32 - 1
    }
    fn emite(&mut self, que: Que, caja: Rect, est: u32) {
        let c = caja.corta(&self.caja_clip());
        if c.vacio() || self.n_ocultas > 0 {
            return;
        }
        self.l.items.push(Item { que, clip: self.gs.clip, est, caja: caja32(&c) });
    }
    fn tinta(&mut self, trazo: bool) -> Option<u32> {
        let t = if trazo { &self.gs.s.tinta } else { &self.gs.f.tinta };
        let igual = |a: &Tinta, b: &Tinta| match (a, b) {
            (Tinta::Color(a), Tinta::Color(b)) => a == b,
            (Tinta::Mosaico(a), Tinta::Mosaico(b)) => Arc::ptr_eq(a, b),
            (Tinta::Degradado(a, m), Tinta::Degradado(b, n)) => Arc::ptr_eq(a, b) && m == n,
            _ => false,
        };
        if let Tinta::Nada = t {
            return None;
        }
        for (i, x) in self.l.tintas.iter().enumerate().rev().take(8) {
            if igual(x, t) {
                return Some(i as u32);
            }
        }
        self.l.tintas.push(t.clone());
        Some(self.l.tintas.len() as u32 - 1)
    }
    fn trazo(&mut self) -> u32 {
        let m = self.gs.ctm.lineal();
        if let Some((t, n)) = self.l.trazos.last() {
            if *t == *self.gs.trazo && *n == m {
                return self.l.trazos.len() as u32 - 1;
            }
        }
        self.l.trazos.push(((*self.gs.trazo).clone(), m));
        self.l.trazos.len() as u32 - 1
    }
    /// Pinta `p` (ya en el espacio de la lista).
    fn pinta(&mut self, p: &Path, relleno: Option<bool>, trazo: bool) {
        if p.vacio() || self.n_ocultas > 0 {
            return;
        }
        let junto = relleno.is_some() && trazo && (self.gs.af != 1.0 || self.gs.as_ != 1.0 || self.gs.bm != Mezcla::Normal || self.gs.masc.is_some());
        if junto {
            // relleno y borde cuentan como un solo objeto
            let gs = self.gs.clone();
            let mut i = Interp::new(self.c, gs.clone(), Obj::Null);
            i.gs.clip = 0;
            i.gs.masc = None;
            i.pinta_suelto(p, relleno, false);
            i.pinta_suelto(p, None, true);
            let l = i.fin();
            let caja = l.caja;
            let e = self.estado(1.0, Mezcla::Normal, gs.masc);
            self.emite(Que::Grupo { l, m: Box::new(M::ID), aislado: false, ko: true }, caja, e);
            return;
        }
        if relleno.is_some() {
            self.pinta_suelto(p, relleno, false);
        }
        if trazo {
            self.pinta_suelto(p, None, true);
        }
    }
    fn pinta_suelto(&mut self, p: &Path, relleno: Option<bool>, trazo: bool) {
        let Some(tinta) = self.tinta(trazo) else { return };
        let mut caja = p.caja();
        if trazo {
            caja = caja_trazo(&caja, &self.gs.trazo, &self.gs.ctm);
        }
        if caja.corta(&self.caja_clip()).vacio() {
            return;
        }
        let (bm, masc) = (self.gs.bm, self.gs.masc.clone());
        if let (Some(par), false, true) = (relleno, trazo, self.gs.af == 1.0 && bm == Mezcla::Normal && masc.is_none()) {
            if let Some(r) = p.t().como_rect() {
                return self.rectangulo(r, par, tinta);
            }
        }
        let (t, _) = self.l.mete(p, &M::ID);
        let e = self.estado(if trazo { self.gs.as_ } else { self.gs.af }, bm, masc);
        let que = if trazo { Que::Trazo { t, trazo: self.trazo(), tinta } } else { Que::Relleno { t, par: relleno.unwrap_or(false), tinta, sueltos: false } };
        self.emite(que, caja, e);
    }
    /// Un rectángulo opaco. Los que van seguidos, del mismo color y pegados, se juntan en un solo trazado: sin rendijas entre ellos
    /// y sin repetir trabajo.
    fn rectangulo(&mut self, r: Rect, par: bool, tinta: u32) {
        let caja = r.corta(&self.caja_clip());
        if caja.vacio() || self.n_ocultas > 0 {
            return;
        }
        if let Some((i, n)) = self.rects {
            if i + 1 == self.l.items.len() && n < 200_000 {
                let it = &mut self.l.items[i];
                let c = de32(&it.caja);
                let junto = c.crece(1e-3).corta(&caja);
                if !junto.vacio() && it.clip == self.gs.clip {
                    match &mut it.que {
                        Que::Relleno { t, tinta: t2, .. }
                            if *t2 == tinta && (t.o + t.no) as usize == self.l.ops.len() && (t.p + t.np) as usize == self.l.pts.len() =>
                        {
                            use crate::path::{CIERRA, LINEA, MUEVE};
                            self.l.ops.extend_from_slice(&[MUEVE, LINEA, LINEA, LINEA, CIERRA]);
                            self.l.pts.extend_from_slice(&[(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)]);
                            t.no += 5;
                            t.np += 4;
                            it.caja = caja32(&c.une(&caja));
                            self.rects = Some((i, n + 1));
                            return;
                        }
                        Que::Rect { i: ri, tinta: t2 } if *t2 == tinta => {
                            use crate::path::{CIERRA, LINEA, MUEVE};
                            let r0 = self.l.rects[*ri as usize];
                            if *ri as usize + 1 == self.l.rects.len() {
                                self.l.rects.pop();
                            }
                            let t = Trozo { o: self.l.ops.len() as u32, no: 10, p: self.l.pts.len() as u32, np: 8 };
                            self.l.ops.extend_from_slice(&[MUEVE, LINEA, LINEA, LINEA, CIERRA, MUEVE, LINEA, LINEA, LINEA, CIERRA]);
                            self.l.pts.extend_from_slice(&[
                                (r0.x0, r0.y0), (r0.x1, r0.y0), (r0.x1, r0.y1), (r0.x0, r0.y1),
                                (r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1),
                            ]);
                            it.que = Que::Relleno { t, par: false, tinta, sueltos: true };
                            it.caja = caja32(&c.une(&caja));
                            self.rects = Some((i, n + 1));
                            return;
                        }
                        _ => {}
                    }
                }
            }
        }
        let idx = self.l.rects.len() as u32;
        self.l.rects.push(r);
        let e = self.estado(1.0, Mezcla::Normal, None);
        let _ = par;
        self.l.items.push(Item { que: Que::Rect { i: idx, tinta }, clip: self.gs.clip, est: e, caja: caja32(&caja) });
        self.rects = Some((self.l.items.len() - 1, 1));
    }
    /// Acaba un objeto de texto. Si es translúcido y hay letras que se pisan, cuenta como una sola figura (ISO 32000-1, 9.3.8).
    fn cierra_texto(&mut self) {
        let Some(de) = self.texto.take() else { return };
        if !self.gs.tk || de >= self.l.items.len() {
            return;
        }
        let v = &self.l.items[de..];
        let est = |i: &Item| &self.l.estados[i.est as usize];
        if v.iter().all(|i| est(i).llano()) || v.iter().any(|i| i.clip != v[0].clip) {
            return;
        }
        // ¿se pisa algo?
        let mut cajas: Vec<Rect> = vec![];
        for i in v {
            match &i.que {
                Que::Glifos { f, m, de, a, .. } => {
                    for p in &self.l.letras[*de as usize..*a as usize] {
                        let g = f.glifo(p.gid).caja;
                        let k = p.ex as f64;
                        cajas.push(Rect::new(g.x0 * k, g.y0, g.x1 * k, g.y1).con(&M::new(m[0] as f64, m[1] as f64, m[2] as f64, m[3] as f64, p.x, p.y)));
                    }
                }
                _ => cajas.push(de32(&i.caja)),
            }
        }
        let lejos = if cajas.len() > 1000 { 4 } else { usize::MAX };
        let pisa = cajas.iter().enumerate().any(|(i, a)| {
            cajas[i + 1..].iter().take(lejos).any(|b| {
                let c = a.corta(b);
                !c.vacio() && c.w() > 0.01 * a.w().min(b.w()) && c.h() > 0.01 * a.h().min(b.h())
            })
        });
        if !pisa {
            return;
        }
        let igual = v.iter().all(|i| i.est == v[0].est);
        let (clip, e0) = (v[0].clip, v[0].est);
        let viejos = self.l.items.split_off(de);
        let mut l = Lista::default();
        let (mut et, mut tt, mut rt) = (HashMap::new(), HashMap::new(), HashMap::new());
        let s = &self.l;
        let mut caja = Rect::NADA;
        for mut i in viejos {
            caja = caja.une(&de32(&i.caja));
            i.clip = 0;
            i.est = *et.entry(i.est).or_insert_with(|| {
                l.estados.push(if igual { Estado { alfa: 1.0, mezcla: Mezcla::Normal, masc: None } } else { s.estados[i.est as usize].clone() });
                l.estados.len() as u32 - 1
            });
            let mut tinta = |k: &mut u32, l: &mut Lista| {
                *k = *tt.entry(*k).or_insert_with(|| {
                    l.tintas.push(s.tintas[*k as usize].clone());
                    l.tintas.len() as u32 - 1
                })
            };
            let trozo = |t: &mut Trozo, l: &mut Lista| {
                let z = s.tz(t);
                let n = Trozo { o: l.ops.len() as u32, p: l.pts.len() as u32, ..*t };
                l.ops.extend_from_slice(z.ops);
                l.pts.extend_from_slice(z.p);
                *t = n;
            };
            match &mut i.que {
                Que::Relleno { t, tinta: k, .. } => {
                    trozo(t, &mut l);
                    tinta(k, &mut l);
                }
                Que::Rect { i: ri, tinta: k } => {
                    let n = l.rects.len() as u32;
                    l.rects.push(s.rects[*ri as usize]);
                    *ri = n;
                    tinta(k, &mut l);
                }
                Que::Trazo { t, trazo, tinta: k } => {
                    trozo(t, &mut l);
                    tinta(k, &mut l);
                    *trazo = *rt.entry(*trazo).or_insert_with(|| {
                        l.trazos.push(s.trazos[*trazo as usize].clone());
                        l.trazos.len() as u32 - 1
                    });
                }
                Que::Glifos { de, a, tinta: k, .. } => {
                    let n = l.letras.len() as u32;
                    l.letras.extend_from_slice(&s.letras[*de as usize..*a as usize]);
                    (*de, *a) = (n, n + *a - *de);
                    tinta(k, &mut l);
                }
                Que::Plantilla { tinta: k, .. } => tinta(k, &mut l),
                _ => {}
            }
            l.items.push(i);
        }
        let l = cuenta(l);
        let est = if igual { e0 } else { self.estado(1.0, Mezcla::Normal, None) };
        self.l.items.push(Item { que: Que::Grupo { l, m: Box::new(M::ID), aislado: igual, ko: !igual }, clip, est, caja: caja32(&caja) });
    }
    fn recorta(&mut self, p: Path, par: bool) {
        let padre = self.caja_clip();
        let caja = if p.vacio() { Rect::NADA } else { p.caja() };
        let que = match p.t().como_rect() {
            Some(r) => {
                if r.x0 <= padre.x0 && r.y0 <= padre.y0 && r.x1 >= padre.x1 && r.y1 >= padre.y1 {
                    return;
                }
                Clip::Rect(r)
            }
            None => {
                // recortar dos veces por el mismo sitio no recorta más
                if self.gs.clip != 0 {
                    if let Clip::Path(q, e) = &self.l.clips[self.gs.clip as usize - 1].que {
                        if *e == par && q.ops == p.ops && q.p == p.p {
                            return;
                        }
                    }
                }
                Clip::Path(p, par)
            }
        };
        self.l.clips.push(Nodo { padre: self.gs.clip, que, caja: caja.corta(&padre), hasta: 0 });
        self.gs.clip = self.l.clips.len() as u32;
    }
    fn cierra_path(&mut self, relleno: Option<bool>, trazo: bool) {
        let p = std::mem::take(&mut self.path);
        self.pinta(&p, relleno, trazo);
        if let Some(par) = self.recorte.take() {
            self.recorta(p, par);
        } else {
            // se reaprovecha la memoria
            self.path = p;
            self.path.ops.clear();
            self.path.p.clear();
        }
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
    fn recurso(&self, cat: &str, n: &[u8]) -> Obj {
        let c = conocido(self.c.doc, &self.res, cat);
        c.as_dict().map(|d| d.get_b(n).clone()).unwrap_or_default()
    }
    fn matriz6(&self) -> M {
        let v: Vec<f64> = (0..6).map(|i| self.n(i, 6)).collect();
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
            self.ordenes(h);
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
    fn ordenes(&mut self, h: Hecho) {
        let (mut o0, mut p0) = (0, 0);
        let mut objs = h.objs.into_iter();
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
            self.rectangulo(r, par, tinta);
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
                    let g = a.iter().map(|o| o.num().unwrap_or(0.0)).collect();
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
                        self.emite(Que::Degradado { s, m: Box::new(self.gs.ctm) }, caja, e);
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
                if let Some(p) = self.clip_texto.take() {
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
                if let Some(n) = self.ops.iter().rev().find_map(|o| if let Obj::Name(n) = o { Some(n) } else { None }) {
                    if let Some((_, f)) = self.vistos.fuentes.iter().find(|x| x.0 == *n) {
                        self.gs.fuente = Some(f.clone());
                        return;
                    }
                    let n = n.clone();
                    let o = self.recurso("Font", &n);
                    let f = self.fuente(&o);
                    if self.vistos.fuentes.len() < VISTOS {
                        self.vistos.fuentes.push((n, f.clone()));
                    }
                    self.gs.fuente = Some(f);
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
                self.tm = self.matriz6();
                self.tlm = self.tm;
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

    fn estado_ext(&mut self, e: &Arc<Dict>) {
        let doc = self.c.doc;
        for (k, v) in e.iter() {
            if self.c.lector.is_some() && &**k != b"Font" {
                continue;
            }
            let r = doc.resolve(v);
            let n = r.num();
            match (&**k, n) {
                (b"LW", Some(n)) => Arc::make_mut(&mut self.gs.trazo).ancho = n.abs(),
                (b"LC", Some(n)) => Arc::make_mut(&mut self.gs.trazo).remate = (n as u8).min(2),
                (b"LJ", Some(n)) => Arc::make_mut(&mut self.gs.trazo).union = (n as u8).min(2),
                (b"ML", Some(n)) => Arc::make_mut(&mut self.gs.trazo).inglete = n,
                (b"CA", Some(n)) => self.gs.as_ = n.clamp(0.0, 1.0) as f32,
                (b"ca", Some(n)) => self.gs.af = n.clamp(0.0, 1.0) as f32,
                (b"D", _) => {
                    if let Some(a) = r.as_array() {
                        if let (Some(g), f) = (a.first().and_then(|g| doc.nums(g)), a.get(1).and_then(|f| doc.resolve(f).num())) {
                            let t = Arc::make_mut(&mut self.gs.trazo);
                            t.guion = g;
                            t.fase = f.unwrap_or(0.0);
                        }
                    }
                }
                (b"TK", _) => self.gs.tk = r.bool().unwrap_or(true),
                (b"BM", _) => {
                    self.gs.bm = match &r {
                        Obj::Array(a) => a.iter().find_map(|o| doc.resolve(o).as_name().and_then(Mezcla::de)).unwrap_or_default(),
                        o => o.as_name().and_then(Mezcla::de).unwrap_or_default(),
                    }
                }
                (b"Font", _) => {
                    if let Some(a) = r.as_array() {
                        if a.len() >= 2 {
                            self.gs.fuente = Some(self.fuente(&a[0]));
                            self.gs.cuerpo = doc.resolve(&a[1]).num().unwrap_or(0.0);
                        }
                    }
                }
                (b"SMask", _) => {
                    self.gs.masc = match &r {
                        Obj::Dict(d) => self.mascara(d),
                        _ => None,
                    }
                }
                _ => {}
            }
        }
    }

    fn mascara(&mut self, d: &Arc<Dict>) -> Option<Arc<Mascara>> {
        let doc = self.c.doc;
        let g = doc.at(d, "G");
        let s = g.as_stream()?.clone();
        let luz = !doc.at(d, "S").is_name("Alpha");
        let ctm = self.gs.ctm;
        let mut h = DefaultHasher::new();
        (Arc::as_ptr(d) as usize, s.id.0, luz).hash(&mut h);
        huella_m(&ctm, &mut h);
        let clave = h.finish();
        if let Some(m) = self.c.mascaras.get(&clave).filter(|_| s.id.0 != 0) {
            return Some(m.clone());
        }
        let m = doc.nums(&doc.at(&s.dict, "Matrix")).and_then(|v| M::de(&v)).unwrap_or(M::ID).por(&ctm);
        let l = self.compila(&s, Gs::new(), m)?;
        let mut fondo = [0.0; 3];
        if luz {
            let gr = doc.at(&s.dict, "Group");
            let res = doc.at(&s.dict, "Resources");
            let cs = gr.as_dict().and_then(|g| Cs::new(doc, g.get("CS"), &res));
            match (doc.nums(&doc.at(d, "BC")), cs) {
                (Some(b), Some(cs)) => fondo = cs.rgb(&b),
                (Some(b), None) => {
                    fondo = match b.len() {
                        1 => Cs::Gris.rgb(&b),
                        3 => Cs::Rgb.rgb(&b),
                        4 => Cs::Cmyk.rgb(&b),
                        _ => fondo,
                    }
                }
                // una máscara CMYK en la que no se pinta nada no tapa: así lo hacen todos
                (None, Some(cs)) if matches!(*cs, Cs::Cmyk) && l.items.is_empty() => fondo = [1.0; 3],
                (None, Some(cs)) => fondo = cs.rgb(&cs.inicial()),
                _ => {}
            }
        }
        let tr = doc.at(d, "TR");
        let tr = if tr.is_null() || tr.is_name("Identity") {
            None
        } else {
            Funcion::new(doc, &tr).map(|f| {
                Box::new(std::array::from_fn(|i| {
                    let mut o = [0.0; crate::function::MAX_SAL];
                    f.eval(&[i as f64 / 255.0], &mut o[..f.salidas.clamp(1, crate::function::MAX_SAL)]);
                    o[0].clamp(0.0, 1.0) as f32
                }))
            })
        };
        let r = Arc::new(Mascara { l, m, luz, fondo, tr, id: nuevo_id() });
        self.c.mascaras.insert(clave, r.clone());
        Some(r)
    }

    fn degradado(&mut self, o: &Obj) -> Option<Arc<Degradado>> {
        let id = if let Obj::Ref(n, _) = o { *n } else { 0 };
        if id != 0 {
            if let Some(s) = self.c.degradados.get(&id) {
                return s.clone();
            }
        }
        let s = Degradado::new(self.c.doc, o, &self.res).map(Arc::new);
        if id != 0 {
            self.c.degradados.insert(id, s.clone());
        }
        s
    }

    fn patron(&mut self, o: &Obj, color: crate::color::Rgb) -> Option<Tinta> {
        let doc = self.c.doc;
        let r = doc.resolve(o);
        let d = r.as_dict()?.clone();
        let m = doc.nums(&doc.at(&d, "Matrix")).and_then(|v| M::de(&v)).unwrap_or(M::ID);
        if doc.at(&d, "PatternType").int() == Some(2) {
            let s = self.degradado(d.get("Shading"))?;
            return Some(Tinta::Degradado(s, m));
        }
        let s = r.as_stream()?;
        let caja = doc.nums(&doc.at(&d, "BBox")).and_then(|v| Rect::de(&v))?;
        let paso = |k: &str, def: f64| doc.at(&d, k).num().filter(|x| *x != 0.0 && x.is_finite()).unwrap_or(def).abs();
        let (px, py) = (paso("XStep", caja.w()), paso("YStep", caja.h()));
        let mut gs = Gs::new();
        let sin_color = doc.at(&d, "PaintType").int() == Some(2);
        if sin_color {
            gs.f.tinta = Tinta::Color(color);
            gs.s.tinta = Tinta::Color(color);
        }
        let h = gs.huella(&self.res, d.has("Resources"));
        let clave = (s.id.0 as u64 | 1 << 40, h);
        let l = match self.c.formas.get(&clave).filter(|_| s.id.0 != 0) {
            Some(l) => l.clone(),
            None => {
                if self.c.en_curso.contains(&clave.0) && s.id.0 != 0 || self.c.en_curso.len() > 2000 {
                    return None;
                }
                self.c.en_curso.push(clave.0);
                let b = doc.stream(s);
                let res = if d.has("Resources") { doc.at(&d, "Resources") } else { self.res.clone() };
                let mut i = Interp::new(self.c, gs, res);
                // el recorte de la caja lo hace quien dibuja las celdas, con cada una ya entera
                i.sin_color = sin_color;
                i.corre(&b);
                let l = i.fin();
                self.c.en_curso.pop();
                self.c.formas.insert(clave, l.clone());
                l
            }
        };
        if l.items.is_empty() || px <= 0.0 || py <= 0.0 {
            return Some(Tinta::Nada);
        }
        Some(Tinta::Mosaico(Arc::new(Mosaico { l, m, caja, px, py })))
    }

    fn fuente(&mut self, o: &Obj) -> Arc<Fuente> {
        let doc = self.c.doc;
        let id = if let Obj::Ref(n, _) = o { *n } else { 0 };
        if id != 0 {
            if let Some(f) = doc.cachés.fuentes.lock().unwrap().get(&id) {
                return f.clone();
            }
        }
        let r = doc.resolve(o);
        let d = r.as_dict().cloned().unwrap_or_default();
        let dir = Arc::as_ptr(&d) as usize;
        if id == 0 {
            if let Some((_, f)) = self.c.directas.get(&dir) {
                return f.clone();
            }
        }
        let f = Arc::new(Fuente::new(doc, &d));
        if id != 0 {
            doc.cachés.fuentes.lock().unwrap().insert(id, f.clone());
        } else {
            self.c.directas.insert(dir, (d, f.clone()));
        }
        f
    }

    // ---- XObjects ----

    fn objeto(&mut self, s: &Arc<Stream>) {
        let doc = self.c.doc;
        if self.n_ocultas > 0 || s.dict.has("OC") && !self.c.capas.visible(doc, s.dict.get("OC")) {
            return;
        }
        let sub = doc.at(&s.dict, "Subtype");
        if sub.is_name("Image") {
            if self.c.lector.is_some() {
                return;
            }
            let clave = (s.id.0, crate::color::marca(doc, &self.res));
            let r = match self.c.imagenes.get(&clave).filter(|_| s.id.0 != 0) {
                Some(r) => r.clone(),
                None => {
                    let r = image::Ref::new(doc, s, &self.res).map(Arc::new);
                    self.c.imagenes.insert(clave, r.clone());
                    r
                }
            };
            if let Some(r) = r {
                self.imagen(r);
            }
        } else if sub.is_name("Form") || s.dict.has("BBox") {
            self.forma(s, None);
        }
    }
    fn imagen(&mut self, r: Arc<image::Ref>) {
        let caja = Rect::new(0.0, 0.0, 1.0, 1.0).con(&self.gs.ctm);
        let e = self.estado(self.gs.af, self.gs.bm, self.gs.masc.clone().filter(|_| !r.manda_la_suya()));
        let m = Box::new(self.gs.ctm);
        // las que miden menos de un píxel se ensanchan al dibujar, así que la caja va con holgura
        let caja = caja.crece(1e-6 * (caja.w() + caja.h()));
        if r.plantilla {
            let Some(tinta) = self.tinta(false) else { return };
            self.emite(Que::Plantilla { r, m, tinta }, caja, e);
        } else if !self.sin_color {
            self.emite(Que::Imagen { r, m }, caja, e);
        }
    }
    /// Los colores que son patrones están atados al espacio de quien los puso.
    fn rebasa(gs: &mut Gs, m: &M) {
        let Some(inv) = m.inv() else { return };
        for c in [&mut gs.f, &mut gs.s] {
            c.tinta = match &c.tinta {
                Tinta::Mosaico(p) => Tinta::Mosaico(Arc::new(Mosaico { l: p.l.clone(), m: p.m.por(&inv), ..**p })),
                Tinta::Degradado(s, n) => Tinta::Degradado(s.clone(), n.por(&inv)),
                t => t.clone(),
            };
        }
    }
    /// Interpreta un formulario (una vez por cada estado heredado distinto).
    fn compila(&mut self, s: &Arc<Stream>, gs: Gs, _m: M) -> Option<Arc<Lista>> {
        let doc = self.c.doc;
        let propio = s.dict.has("Resources");
        let clave = (s.id.0 as u64, gs.huella(&self.res, propio));
        if s.id.0 != 0 {
            if let Some(l) = self.c.formas.get(&clave) {
                return Some(l.clone());
            }
            if self.c.en_curso.contains(&clave.0) {
                return None;
            }
        }
        if self.c.en_curso.len() > 2000 {
            return None;
        }
        self.c.en_curso.push(clave.0);
        let b = doc.stream(s);
        let res = if propio { doc.at(&s.dict, "Resources") } else { self.res.clone() };
        let caja = doc.nums(&doc.at(&s.dict, "BBox")).and_then(|v| Rect::de(&v));
        let sin_color = self.sin_color;
        let mut i = Interp::new(self.c, gs, res);
        i.sin_color = sin_color;
        if let Some(c) = caja {
            i.recorta(Path::rect(&c), false);
        }
        i.corre(&b);
        let l = i.fin();
        self.c.en_curso.pop();
        if s.id.0 != 0 {
            self.c.formas.insert(clave, l.clone());
        }
        Some(l)
    }
    fn forma(&mut self, s: &Arc<Stream>, matriz: Option<M>) {
        let doc = self.c.doc;
        let m = matriz.unwrap_or_else(|| doc.nums(&doc.at(&s.dict, "Matrix")).and_then(|v| M::de(&v)).unwrap_or(M::ID)).por(&self.gs.ctm);
        if self.c.lector.is_some() {
            return self.lee_forma(s, m);
        }
        let gr = doc.at(&s.dict, "Group");
        let gr = gr.as_dict().filter(|g| doc.at(g, "S").is_name("Transparency"));
        let mut gs = self.gs.clone();
        gs.ctm = M::ID;
        gs.clip = 0;
        gs.masc = None;
        Self::rebasa(&mut gs, &m);
        let (af, bm, masc) = (self.gs.af, self.gs.bm, self.gs.masc.clone());
        if gr.is_some() {
            (gs.af, gs.as_, gs.bm) = (1.0, 1.0, Mezcla::Normal);
        }
        let Some(l) = self.compila(s, gs, m) else { return };
        if l.items.is_empty() {
            return;
        }
        let caja = l.caja.con(&m);
        let b = Box::new(m);
        match gr {
            Some(g) => {
                let aislado = doc.at(g, "I").bool().unwrap_or(false);
                let ko = doc.at(g, "K").bool().unwrap_or(false);
                let e = self.estado(af, bm, masc);
                let directo = self.l.estados[e as usize].llano() && !ko && (!aislado || l.llana);
                let que = if directo { Que::Forma { l, m: b } } else { Que::Grupo { l, m: b, aislado, ko } };
                self.emite(que, caja, e);
            }
            None => {
                let e = self.estado(1.0, Mezcla::Normal, masc.clone());
                let que = if masc.is_some() { Que::Grupo { l, m: b, aislado: false, ko: false } } else { Que::Forma { l, m: b } };
                self.emite(que, caja, e);
            }
        }
    }

    // ---- texto ----

    fn salto(&mut self, x: f64, y: f64) {
        self.tlm = M::tras(x, y).por(&self.tlm);
        self.tm = self.tlm;
    }
    #[inline]
    fn avanza(&mut self, x: f64, y: f64) {
        self.tm.e += x * self.tm.a + y * self.tm.c;
        self.tm.f += x * self.tm.b + y * self.tm.d;
    }
    fn muestra_ultimo(&mut self) {
        if let (Some(Obj::Str(s)), Some(f)) = (self.ops.pop(), self.gs.fuente.clone()) {
            self.muestra(&f, &s);
        }
    }
    /// Lo de `muestra`, cuando lo que se quiere son las letras.
    fn lee(&mut self, f: &Fuente, s: &[u8]) {
        let (cuerpo, th, tc, tw) = (self.gs.cuerpo, self.gs.th, self.gs.tc, self.gs.tw);
        let oculto = self.n_ocultas > 0;
        let mut letras = std::mem::take(&mut self.vistos.letras);
        letras.clear();
        for s in f.trozos(s) {
            f.letras(s, |l| letras.push(l));
            let Some(lec) = &mut self.c.lector else { return };
            lec.vistas += letras.len();
            let calla = oculto || lec.armador.lleno() || lec.vistas > 8 * crate::texto::TOPE;
            for l in letras.drain(..) {
                let esp = tc + if l.n == 1 && l.cod == 32 || f.t3.is_some() && l.cod == 32 { tw } else { 0.0 };
                if !calla {
                    let m = self.tm.por(&self.gs.ctm);
                    let av = l.ancho * cuerpo;
                    let (v, dir, tras) = if f.vertical { (m.vec(0.0, av), m.vec(0.0, -1.0), esp) } else { (m.vec(av * th, 0.0), m.vec(cuerpo * th, 0.0), esp * th) };
                    let tras = m.vec(if f.vertical { 0.0 } else { tras }, if f.vertical { tras } else { 0.0 });
                    let largo = v.0.hypot(v.1);
                    // hacia donde se lee: negativo si se arrima a la siguiente
                    let tras = if largo > 0.0 { (tras.0 * v.0 + tras.1 * v.1) / largo } else { 0.0 };
                    let alto = if f.vertical { m.vec(cuerpo, 0.0) } else { m.vec(0.0, cuerpo * f.em) };
                    let mut s = Suelta { c: ' ', p: m.ap(0.0, self.gs.alza), av: v, dir, alto, sube: f.sube, baja: f.baja, tras };
                    // las ligaduras se reparten el ancho
                    let mut cs = [' '; 16];
                    let mut n = 0;
                    f.texto(&l, |c| {
                        if n < 16 {
                            cs[n] = c;
                            n += 1;
                        }
                    });
                    // y en árabe y en hebreo la primera es la de la derecha
                    if n > 1 && crate::texto::es_rtl(cs[0]) {
                        cs[..n].reverse();
                    }
                    let k = n.max(1) as f64;
                    s.av = (v.0 / k, v.1 / k);
                    for (i, c) in cs[..n].iter().enumerate() {
                        s.c = *c;
                        s.tras = if i + 1 == n { tras } else { 0.0 };
                        lec.armador.pon(&s);
                        s.p.0 += s.av.0;
                        s.p.1 += s.av.1;
                    }
                }
                let (x, y) = if f.vertical { (0.0, l.ancho * cuerpo + esp) } else { ((l.ancho * cuerpo + esp) * th, 0.0) };
                self.tm.e += x * self.tm.a + y * self.tm.c;
                self.tm.f += x * self.tm.b + y * self.tm.d;
            }
        }
        self.vistos.letras = letras;
    }
    fn lee_forma(&mut self, s: &Arc<Stream>, m: M) {
        let doc = self.c.doc;
        let clave = s.id.0 as u64;
        let Some(l) = &self.c.lector else { return };
        let antes = l.vistas;
        if l.gasto > GASTO || l.armador.lleno() || self.c.en_curso.len() > 2000 || clave != 0 && (l.mudos.contains(&s.id.0) || self.c.en_curso.contains(&clave)) {
            return;
        }
        let b = doc.stream(s);
        let res = if s.dict.has("Resources") { doc.at(&s.dict, "Resources") } else { self.res.clone() };
        let gs = Gs { ctm: m, ..self.gs.clone() };
        self.c.en_curso.push(clave);
        Interp::new(self.c, gs, res).corre(&b);
        self.c.en_curso.pop();
        if let Some(l) = &mut self.c.lector {
            l.gasto += b.len() + 256;
            if l.vistas == antes && clave != 0 {
                l.mudos.insert(s.id.0);
            }
        }
    }
    fn muestra(&mut self, f: &Arc<Fuente>, s: &[u8]) {
        if self.c.lector.is_some() {
            return self.lee(f, s);
        }
        let (cuerpo, th, tc, tw) = (self.gs.cuerpo, self.gs.th, self.gs.tc, self.gs.tw);
        let modo = if self.n_ocultas > 0 { 3 } else { self.gs.modo };
        // del glifo (1 = cuerpo) a la lista, sin la posición
        let base = M::new(cuerpo * th, 0.0, 0.0, cuerpo, 0.0, self.gs.alza);
        let lin = base.por(&self.tm).por(&self.gs.ctm);
        let mut letras = std::mem::take(&mut self.vistos.letras);
        letras.clear();
        if f.t3.is_some() {
            for s in f.trozos(s) {
                f.letras(s, |l| letras.push(l));
                for l in letras.drain(..) {
                    // la norma dice que el modo no cuenta aquí (9.3.6), pero todos los lectores esconden el texto invisible
                    if modo != 3 {
                        self.glifo_t3(f, l);
                    }
                    self.avanza((l.ancho * cuerpo + tc + if l.cod == 32 { tw } else { 0.0 }) * th, 0.0);
                }
            }
            self.vistos.letras = letras;
            return;
        }
        let rellena = matches!(modo, 0 | 2 | 4 | 6);
        let traza = matches!(modo, 1 | 2 | 5 | 6);
        let recorta = modo >= 4;
        let de = self.l.letras.len();
        let mut caja = Rect::NADA;
        let m32 = [lin.a as f32, lin.b as f32, lin.c as f32, lin.d as f32];
        let llano = rellena && !traza && !recorta && !f.vertical;
        for s in f.trozos(s) {
            f.letras(s, |l| letras.push(l));
            for l in letras.drain(..) {
                if llano && l.vert == (0.0, 0.0) {
                    // casi siempre es así, y es lo mismo que abajo
                    if l.gid != NADA {
                        if let Some(g) = self.vistos.caja(f, l.gid) {
                            let (x, y) = self.gs.ctm.ap(self.gs.alza * self.tm.c + self.tm.e, self.gs.alza * self.tm.d + self.tm.f);
                            let ex = l.ex as f64;
                            let (x0, x1) = (g.x0 * ex, g.x1 * ex);
                            let (ax, bx, ay, by) = (lin.a * x0, lin.a * x1, lin.b * x0, lin.b * x1);
                            let (cx, dx, cy, dy) = (lin.c * g.y0, lin.c * g.y1, lin.d * g.y0, lin.d * g.y1);
                            if g.x0 <= g.x1 && g.y0 <= g.y1 {
                                caja.mas(x + ax.min(bx) + cx.min(dx), y + ay.min(by) + cy.min(dy));
                                caja.mas(x + ax.max(bx) + cx.max(dx), y + ay.max(by) + cy.max(dy));
                            }
                            self.l.letras.push(Pos { gid: l.gid, ex: l.ex, x, y });
                        }
                    }
                    let esp = tc + if l.n == 1 && l.cod == 32 { tw } else { 0.0 };
                    self.avanza((l.ancho * cuerpo + esp) * th, 0.0);
                    continue;
                }
                // origen del glifo, en la lista
                let (vx, vy) = (l.vert.0 as f64, l.vert.1 as f64);
                let p = M::new(1.0, 0.0, 0.0, 1.0, -vx * cuerpo * th, self.gs.alza - vy * cuerpo).por(&self.tm);
                let (x, y) = self.gs.ctm.ap(p.e, p.f);
                if l.gid != NADA && modo != 3 {
                    let g = f.glifo(l.gid);
                    if !g.path.vacio() {
                        let ex = l.ex as f64;
                        if traza || recorta {
                            let mg = M::new(lin.a * ex, lin.b * ex, lin.c, lin.d, x, y);
                            let q = g.path.con(&mg);
                            if traza {
                                Arc::make_mut(&mut self.gs.trazo).letra = true;
                                self.pinta(&q, if rellena { Some(false) } else { None }, true);
                                Arc::make_mut(&mut self.gs.trazo).letra = false;
                            }
                            if recorta {
                                self.clip_texto.get_or_insert_with(Path::default).junta(&q, &M::ID);
                            }
                        }
                        if rellena && !traza {
                            let b = Rect::new(g.caja.x0 * ex, g.caja.y0, g.caja.x1 * ex, g.caja.y1).con(&M { e: x, f: y, ..lin });
                            caja = caja.une(&b);
                            self.l.letras.push(Pos { gid: l.gid, ex: l.ex, x, y });
                        }
                    }
                }
                let esp = tc + if l.n == 1 && l.cod == 32 { tw } else { 0.0 };
                if f.vertical {
                    self.avanza(0.0, l.ancho * cuerpo + esp);
                } else {
                    self.avanza((l.ancho * cuerpo + esp) * th, 0.0);
                }
            }
        }
        self.vistos.letras = letras;
        if recorta && self.clip_texto.is_none() {
            self.clip_texto = Some(Path::default());
        }
        let a = self.l.letras.len();
        if a == de {
            return;
        }
        let visible = !caja.corta(&self.caja_clip()).vacio();
        let Some(tinta) = self.tinta(false).filter(|_| visible) else {
            self.l.letras.truncate(de);
            return;
        };
        let e = self.estado(self.gs.af, self.gs.bm, self.gs.masc.clone());
        let c = caja32(&caja.corta(&self.caja_clip()));
        if let Some(Item { que: Que::Glifos { f: f2, m, de: d2, a: a2, tinta: t2 }, clip, est, caja }) = self.l.items.last_mut() {
            if Arc::ptr_eq(f, f2) && *m == m32 && *a2 as usize == de && *t2 == tinta && *clip == self.gs.clip && *est == e && a - (*d2 as usize) < 300 {
                *a2 = a as u32;
                for i in 0..2 {
                    caja[i] = caja[i].min(c[i]);
                    caja[i + 2] = caja[i + 2].max(c[i + 2]);
                }
                return;
            }
        }
        self.l.items.push(Item { que: Que::Glifos { f: f.clone(), m: m32, de: de as u32, a: a as u32, tinta }, clip: self.gs.clip, est: e, caja: c });
    }
    fn glifo_t3(&mut self, f: &Arc<Fuente>, l: Letra) {
        let t = f.t3.as_ref().unwrap();
        let Some(s) = t.procs.get(&(l.cod as u8)) else { return };
        let base = M::new(self.gs.cuerpo * self.gs.th, 0.0, 0.0, self.gs.cuerpo, 0.0, self.gs.alza);
        let m = t.matriz.por(&base).por(&self.tm).por(&self.gs.ctm);
        let mut gs = self.gs.clone();
        gs.ctm = M::ID;
        gs.clip = 0;
        gs.masc = None;
        gs.modo = 0;
        (gs.af, gs.as_, gs.bm) = (1.0, 1.0, Mezcla::Normal);
        Self::rebasa(&mut gs, &m);
        let clave = ((f.id as u64) << 8 | l.cod as u64 & 255 | 1 << 50, gs.huella(&self.res, !t.recursos.is_null()));
        let lista = match self.c.formas.get(&clave) {
            Some(l) => l.clone(),
            None => {
                if self.c.en_curso.contains(&clave.0) || self.c.en_curso.len() > 2000 {
                    return;
                }
                self.c.en_curso.push(clave.0);
                let b = self.c.doc.stream(s);
                let res = if t.recursos.is_null() { self.res.clone() } else { t.recursos.clone() };
                let mut i = Interp::new(self.c, gs, res);
                i.corre(&b);
                let l = i.fin();
                self.c.en_curso.pop();
                self.c.formas.insert(clave, l.clone());
                l
            }
        };
        if lista.items.is_empty() {
            return;
        }
        let e = self.estado(self.gs.af, self.gs.bm, self.gs.masc.clone());
        let caja = lista.caja.con(&m);
        let b = Box::new(m);
        let que = if self.l.estados[e as usize].llano() { Que::Forma { l: lista, m: b } } else { Que::Grupo { l: lista, m: b, aislado: false, ko: false } };
        self.emite(que, caja, e);
    }

    // ---- imágenes en línea ----

    fn en_linea(&mut self, lx: &mut Lexer) {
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
                // (si ya se sabía dónde acababan y aquí está, no hay duda)
                if desde > ini && q <= desde + 2 || sig.iter().all(|c| matches!(c, 9 | 10 | 12 | 13 | 32..=126) || *c == 0) {
                    let f = if q > ini && is_space(d[q - 1]) && q > desde { q - 1 } else { q };
                    return Some((f, q + 2));
                }
            }
            p = q + 1;
        }
        None
    }

    // ---- anotaciones ----

    fn anotaciones(&mut self, p: &Pagina) {
        let doc = self.c.doc;
        let a = doc.at(&p.dict, "Annots");
        for o in a.as_array().map(|a| a.to_vec()).unwrap_or_default() {
            let o = doc.resolve(&o);
            let Some(d) = o.as_dict() else { continue };
            let fl = doc.at(d, "F").int().unwrap_or(0);
            if fl & (2 | 32) != 0 || doc.at(d, "Subtype").is_name("Popup") || d.has("OC") && !self.c.capas.visible(doc, d.get("OC")) {
                continue;
            }
            let ap = doc.at(d, "AP");
            let Some(ap) = ap.as_dict() else { continue };
            let n = match doc.at(ap, "N") {
                Obj::Dict(e) => match doc.at(d, "AS").as_name() {
                    Some(s) => doc.resolve(e.get_b(s)),
                    None => Obj::Null,
                },
                o => o,
            };
            let Some(s) = n.as_stream() else { continue };
            let Some(r) = doc.nums(&doc.at(d, "Rect")).and_then(|v| Rect::de(&v)) else { continue };
            let Some(b) = doc.nums(&doc.at(&s.dict, "BBox")).and_then(|v| Rect::de(&v)) else { continue };
            let m = doc.nums(&doc.at(&s.dict, "Matrix")).and_then(|v| M::de(&v)).unwrap_or(M::ID);
            let t = b.con(&m);
            let (sx, sy) = (if t.w() > 0.0 { r.w() / t.w() } else { 1.0 }, if t.h() > 0.0 { r.h() / t.h() } else { 1.0 });
            let a = M::new(sx, 0.0, 0.0, sy, r.x0 - t.x0 * sx, r.y0 - t.y0 * sy);
            self.gs = self.gs_nuevo();
            if s.dict.has("OC") && !self.c.capas.visible(doc, s.dict.get("OC")) {
                continue;
            }
            self.res = Obj::Null;
            self.vistos = Vistos::default();
            self.forma(s, Some(m.por(&a)));
        }
    }
}

