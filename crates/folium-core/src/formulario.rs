//! Rellenar formularios (AcroForm).
//!
//! Cada cuadro de una página es un widget, que es a la vez una anotación y el campo, o cuelga de él. Al cambiar un valor se cambia el
//! campo y se vuelve a dibujar el aspecto de todos sus cuadros, para que se vea igual en cualquier lector. Los guiones que traiga el
//! documento (cuentas, comprobaciones) no se ejecutan.
use crate::anota::sobre;
use crate::doc::Doc;
use crate::escribe::{dic, flujo, reales, texto, Obra, TODAS};
use crate::font::{Fuente, NADA};
use crate::geom::{Rect, M};
use crate::hoja::medidas_de;
use crate::indice::renglones;
use crate::obj::*;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq)]
pub enum Tipo {
    Texto {
        /// Con varios renglones.
        varios: bool,
        clave: bool,
        /// Lo más que cabe, en letras.
        tope: Option<usize>,
    },
    Casilla,
    /// Un botón redondo: de los de su grupo solo puede haber uno puesto.
    Redondo {
        /// Se puede quitar sin poner otro.
        suelta: bool,
    },
    Lista {
        opciones: Vec<String>,
        elegidas: Vec<usize>,
        varias: bool,
        /// También se puede escribir algo que no está.
        libre: bool,
    },
    Firma {
        firmada: bool,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Campo {
    pub id: u32,
    /// Lo que ocupa, en puntos de pantalla: izquierda, arriba, derecha y abajo.
    pub caja: [f32; 4],
    /// El que explica qué hay que poner o, si no lo trae, el de dentro.
    pub nombre: String,
    pub tipo: Tipo,
    pub valor: String,
    /// Una casilla o un botón redondo que está puesto.
    pub puesto: bool,
    /// No se puede cambiar.
    pub fijo: bool,
    pub obligatorio: bool,
    /// Lo que miden las letras, en puntos de pantalla.
    pub letra: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Valor<'a> {
    Texto(&'a str),
    Puesto(bool),
    Elegidas(&'a [usize]),
}

const MUCHOS: usize = 20_000;

/// Lo que dice un campo, aunque lo diga uno de los que tiene por encima.
fn hereda(doc: &Doc, d: &Dict, k: &str) -> Obj {
    let mut d = Arc::new(d.clone());
    for _ in 0..32 {
        let v = doc.at(&d, k);
        if !v.is_null() {
            return v;
        }
        match doc.at(&d, "Parent").as_dict() {
            Some(p) => d = p.clone(),
            None => break,
        }
    }
    Obj::Null
}
/// El campo al que pertenece un cuadro: él mismo, si tiene nombre, o el primero por encima que lo tenga.
pub(crate) fn campo_de(doc: &Doc, id: u32) -> (u32, Arc<Dict>) {
    let suyo = doc.get(id).as_dict().cloned().unwrap_or_default();
    let (mut n, mut d) = (id, suyo.clone());
    for _ in 0..32 {
        if d.has("T") {
            return (n, d);
        }
        let Obj::Ref(p, _) = d.get("Parent") else { break };
        let Some(q) = doc.get(*p).as_dict().cloned() else { break };
        (n, d) = (*p, q);
    }
    (id, suyo)
}
/// Los cuadros de un campo, y entre ellos `este`.
fn cuadros(doc: &Doc, n: u32, d: &Dict, este: u32) -> Vec<u32> {
    if n == este {
        return vec![n];
    }
    let de = |a: &Obj| -> Vec<u32> { a.as_array().map(|a| a.iter().take(MUCHOS).filter_map(|o| if let Obj::Ref(n, _) = o { Some(*n) } else { None }).collect()).unwrap_or_default() };
    let mut v = de(&doc.at(d, "Kids"));
    if !v.contains(&este) {
        // el campo no los nombra: los que dicen ser suyos en la misma página
        if let Obj::Ref(p, _) = doc.get(este).as_dict().map(|d| d.get("P").clone()).unwrap_or_default() {
            v.extend(doc.get(p).as_dict().map(|p| de(&doc.at(p, "Annots"))).unwrap_or_default());
        }
        v.push(este);
    }
    v.sort_unstable();
    v.dedup();
    v.retain(|w| *w == este || doc.get(*w).as_dict().is_some_and(|d| !d.has("T") && matches!(d.get("Parent"), Obj::Ref(p, _) if *p == n)));
    v
}
fn nombre_entero(doc: &Doc, d: &Dict) -> String {
    let mut v = vec![];
    let mut d = Arc::new(d.clone());
    for _ in 0..32 {
        if let Some(t) = doc.at(&d, "T").as_str() {
            v.push(renglones(t));
        }
        match doc.at(&d, "Parent").as_dict() {
            Some(p) => d = p.clone(),
            None => break,
        }
    }
    v.reverse();
    v.join(".")
}
/// Las opciones de una lista: lo que se guarda y lo que se ve.
fn opciones(doc: &Doc, d: &Dict) -> Vec<(Obj, String)> {
    let o = hereda(doc, d, "Opt");
    let t = |o: &Obj| o.as_str().map(renglones).unwrap_or_default();
    let una = |o: &Obj| {
        let o = doc.resolve(o);
        match o.as_array() {
            Some(a) => {
                let (g, v) = (a.first().map(|o| doc.resolve(o)).unwrap_or_default(), a.get(1).map(|o| doc.resolve(o)).unwrap_or_default());
                let v = if v.is_null() { t(&g) } else { t(&v) };
                (g, v)
            }
            None => (o.clone(), t(&o)),
        }
    };
    o.as_array().map(|a| a.iter().take(MUCHOS).map(una).collect()).unwrap_or_default()
}
/// El nombre que tiene una casilla cuando está puesta.
fn nombre_puesta(doc: &Doc, d: &Dict) -> Option<Name> {
    let ap = doc.at(d, "AP");
    let ap = ap.as_dict()?;
    ["N", "D"].iter().find_map(|k| match doc.at(ap, k) {
        Obj::Dict(n) => n.iter().map(|e| e.0.clone()).find(|k| &**k != b"Off"),
        _ => None,
    })
}
fn valor(doc: &Doc, d: &Dict) -> Vec<String> {
    let uno = |o: &Obj| match doc.resolve(o) {
        Obj::Str(s) => Some(renglones(&s)),
        Obj::Name(s) => Some(String::from_utf8_lossy(&s).into_owned()),
        // un texto muy largo puede ir aparte
        Obj::Stream(s) => Some(renglones(&doc.stream(&s))),
        _ => None,
    };
    match hereda(doc, d, "V") {
        Obj::Array(a) => a.iter().filter_map(uno).collect(),
        o => uno(&o).into_iter().collect(),
    }
}

/// ¿Tiene el documento algo que rellenar o que firmar?
pub fn hay(doc: &Doc) -> bool {
    doc.at(&doc.catalogo(), "AcroForm").as_dict().is_some_and(|f| doc.at(f, "Fields").as_array().is_some_and(|a| !a.is_empty()))
}
/// Los campos que hay en una página, en el orden en que están escritos.
pub fn campos(doc: &Doc, pagina: usize) -> Vec<Campo> {
    let Some(p) = doc.pagina(pagina) else { return vec![] };
    let base = medidas_de(doc, &p).2;
    let a = doc.at(&p.dict, "Annots");
    let Some(a) = a.as_array() else { return vec![] };
    a.iter().take(MUCHOS).filter_map(|o| if let Obj::Ref(n, _) = o { lee(doc, &base, *n) } else { None }).collect()
}
fn lee(doc: &Doc, base: &M, id: u32) -> Option<Campo> {
    let o = doc.get(id);
    let d = o.as_dict()?;
    if !doc.at(d, "Subtype").is_name("Widget") || doc.at(d, "F").int().unwrap_or(0) & (2 | 32) != 0 {
        return None;
    }
    let ff = hereda(doc, d, "Ff").int().unwrap_or(0);
    let bit = |n: u32| ff & (1 << (n - 1)) != 0;
    let v = valor(doc, d);
    let mut valor = v.first().cloned().unwrap_or_default();
    let mut puesto = false;
    let tipo = match hereda(doc, d, "FT").as_name()? {
        b"Tx" => Tipo::Texto { varios: bit(13), clave: bit(14), tope: hereda(doc, d, "MaxLen").int().and_then(|n| usize::try_from(n).ok()) },
        // los que solo hacen algo al pulsarlos no se rellenan
        b"Btn" if bit(17) => return None,
        b"Btn" => {
            puesto = doc.at(d, "AS").as_name().is_some_and(|s| s != b"Off");
            if bit(16) { Tipo::Redondo { suelta: !bit(15) } } else { Tipo::Casilla }
        }
        b"Ch" => {
            let o = opciones(doc, d);
            let t = |o: &Obj| o.as_str().map(renglones).unwrap_or_default();
            let elegidas: Vec<usize> = o.iter().enumerate().filter(|(_, (g, l))| v.contains(&t(g)) || v.contains(l)).map(|(i, _)| i).collect();
            if let [i, ..] = elegidas[..] {
                valor = o[i].1.clone();
            }
            Tipo::Lista { opciones: o.into_iter().map(|o| o.1).collect(), elegidas, varias: bit(22) && !bit(18), libre: bit(18) && bit(19) }
        }
        b"Sig" => Tipo::Firma { firmada: hereda(doc, d, "V").as_dict().is_some() },
        _ => return None,
    };
    let r = doc.caja(d, "Rect")?.con(base);
    let rotulo = hereda(doc, d, "TU").as_str().map(renglones).filter(|t| !t.trim().is_empty());
    let estilo = Letra::de(doc, d);
    let escala = base.estira().0;
    let alto = doc.caja(d, "Rect")?.h();
    Some(Campo {
        id,
        caja: [r.x0, r.y0, r.x1, r.y1].map(|v| v as f32),
        nombre: rotulo.unwrap_or_else(|| nombre_entero(doc, d)),
        tipo,
        valor,
        puesto,
        fijo: bit(1) || doc.at(d, "F").int().unwrap_or(0) & 64 != 0,
        obligatorio: bit(2),
        letra: (if estilo.cuerpo > 0.0 { estilo.cuerpo } else { (alto * 0.7).clamp(4.0, 12.0) } * escala) as f32,
    })
}

// ---- cambiar ----

/// Rellena un campo y dice qué páginas cambian. Nada si no se puede.
pub fn rellena(doc: &Doc, id: u32, v: &Valor) -> Option<Vec<usize>> {
    let (n, campo) = campo_de(doc, id);
    let suyos = cuadros(doc, n, &campo, id);
    let cuadro = doc.get(id);
    let cuadro = cuadro.as_dict()?;
    let mut nuevo = (*campo).clone();
    let mut obra = Obra::nueva(doc);
    let tipo = hereda(doc, cuadro, "FT");
    let ff = hereda(doc, cuadro, "Ff").int().unwrap_or(0);
    // lo que se ve en cada cuadro
    enum Que {
        Texto(String),
        Estado(Name),
    }
    let que = match (tipo.as_name()?, v) {
        (b"Tx", Valor::Texto(t)) => {
            let tope = hereda(doc, cuadro, "MaxLen").int().map_or(usize::MAX, |n| n.max(0) as usize);
            let varios = ff & (1 << 12) != 0;
            let t: String = t.replace("\r\n", "\n").chars().map(|c| if c == '\n' && !varios { ' ' } else { c }).take(tope).collect();
            nuevo.set("V", texto(&t));
            Que::Texto(t)
        }
        (b"Ch", v) => {
            let o = opciones(doc, cuadro);
            let (guarda, ve, i): (Vec<Obj>, String, Vec<usize>) = match v {
                Valor::Texto(t) => match o.iter().position(|x| x.1 == *t) {
                    Some(i) => (vec![o[i].0.clone()], t.to_string(), vec![i]),
                    None => (vec![texto(t)], t.to_string(), vec![]),
                },
                Valor::Elegidas(i) => {
                    let i: Vec<usize> = i.iter().copied().filter(|i| *i < o.len()).collect();
                    (i.iter().map(|i| o[*i].0.clone()).collect(), i.first().map_or(String::new(), |i| o[*i].1.clone()), i)
                }
                Valor::Puesto(_) => return None,
            };
            nuevo.set("V", match &guarda[..] {
                [] => Obj::Null,
                [uno] => uno.clone(),
                v => Obj::Array(Arc::new(v.to_vec())),
            });
            nuevo.set("I", Obj::Array(Arc::new(i.iter().map(|i| Obj::Int(*i as i64)).collect())));
            Que::Texto(ve)
        }
        (b"Btn", Valor::Puesto(si)) => {
            let nombre = nombre_puesta(doc, cuadro).unwrap_or_else(|| Arc::from(&b"Yes"[..]));
            let e = if *si { nombre } else { Arc::from(&b"Off"[..]) };
            nuevo.set("V", Obj::Name(e.clone()));
            Que::Estado(e)
        }
        _ => return None,
    };
    let redondo = ff & (1 << 15) != 0;
    // si se llaman igual, van juntos solo cuando lo pide el campo
    let a_una = ff & (1 << 25) != 0;
    let nuevo = Arc::new(nuevo);
    if !suyos.contains(&n) {
        obra.pon(n, Obj::Dict(nuevo.clone()));
    }
    for &w in &suyos {
        let mut d = if w == n { (*nuevo).clone() } else { (**doc.get(w).as_dict()?).clone() };
        if w != n {
            // alguno trae el valor repetido, y mandaría el de antes
            d = Dict::from_vec(d.iter().filter(|(k, _)| !matches!(&***k, b"V" | b"I")).map(|(k, v)| (k.clone(), v.clone())).collect());
        }
        let ap = doc.at(&d, "AP");
        let mut ap = ap.as_dict().map(|a| (**a).clone()).unwrap_or_default();
        match &que {
            Que::Estado(e) => {
                let suyo = nombre_puesta(doc, &d);
                if suyo.is_none() {
                    // sin aspecto no se vería la marca
                    let si = marca(doc, &mut obra, &d, redondo, true);
                    let no = marca(doc, &mut obra, &d, redondo, false);
                    let mut a = Dict::new();
                    a.set("Yes", si);
                    a.set("Off", no);
                    ap.set("N", Obj::Dict(Arc::new(a)));
                    d.set("AP", Obj::Dict(Arc::new(ap)));
                }
                let si = suyo.unwrap_or_else(|| Arc::from(&b"Yes"[..])) == *e && (!redondo || a_una || w == id);
                d.set("AS", Obj::Name(if si { e.clone() } else { Arc::from(&b"Off"[..]) }));
            }
            Que::Texto(t) => {
                let Some(o) = aspecto(doc, &mut obra, &d, t) else { continue };
                obra.quita(ap.get("N"));
                d.set("AP", Obj::Dict(Arc::new(dic! { "N": o })));
            }
        }
        obra.pon(w, Obj::Dict(Arc::new(d)));
    }
    sin_xfa(doc, &mut obra);
    for p in paginas(doc, &suyos) {
        obra.toca(p);
    }
    Some(obra.acaba())
}
/// En qué páginas están esos cuadros.
fn paginas(doc: &Doc, suyos: &[u32]) -> Vec<usize> {
    let v: Option<Vec<usize>> = suyos.iter().map(|w| if let Obj::Ref(p, _) = doc.get(*w).as_dict()?.get("P") { doc.numero_de(*p) } else { None }).collect();
    v.unwrap_or_else(|| vec![TODAS])
}
/// Cambia el diccionario del formulario, que puede estar escrito dentro del catálogo.
pub(crate) fn cambia_formulario(doc: &Doc, obra: &mut Obra, f: impl FnOnce(&mut Dict)) -> Option<()> {
    let cat = doc.catalogo();
    let a = cat.get("AcroForm").clone();
    let mut d = doc.resolve(&a).as_dict().map(|d| (**d).clone()).unwrap_or_else(|| dic! { "Fields": Obj::Array(Default::default()) });
    f(&mut d);
    let d = Obj::Dict(Arc::new(d));
    match a {
        Obj::Ref(n, _) => obra.pon(n, d),
        _ => {
            let Obj::Ref(n, _) = doc.trailer().get("Root") else { return None };
            let mut c = (*cat).clone();
            c.set("AcroForm", d);
            obra.pon(*n, Obj::Dict(Arc::new(c)));
        }
    }
    Some(())
}
/// Algunos formularios van escritos dos veces, y la otra (XFA) se quedaría con lo de antes: los programas que la entienden le harían caso.
fn sin_xfa(doc: &Doc, obra: &mut Obra) {
    if doc.at(&doc.catalogo(), "AcroForm").as_dict().is_some_and(|f| f.has("XFA")) {
        cambia_formulario(doc, obra, |d| *d = Dict::from_vec(d.iter().filter(|(k, _)| &***k != b"XFA").map(|(k, v)| (k.clone(), v.clone())).collect()));
    }
}

// ---- cómo se ve ----

/// Con qué letra se escribe en un campo: lo dice `/DA`.
pub(crate) struct Letra {
    fuente: String,
    pub cuerpo: f64,
    /// Lo demás, que es el color.
    pub color: String,
}
impl Letra {
    pub fn de(doc: &Doc, d: &Dict) -> Letra {
        let mut da = hereda(doc, d, "DA");
        if da.as_str().is_none() {
            da = doc.at(&doc.catalogo(), "AcroForm").as_dict().map(|f| doc.at(f, "DA")).unwrap_or_default();
        }
        let da = da.as_str().unwrap_or(b"").to_vec();
        let mut r = Letra { fuente: "Helv".into(), cuerpo: 0.0, color: "0 g".into() };
        let mut lx = Lexer::new(&da, 0);
        let mut pila: Vec<Obj> = vec![];
        loop {
            match lx.next() {
                Tok::Eof => break,
                Tok::Key(b"Tf") => {
                    if let [.., Obj::Name(f), c] = &pila[..] {
                        r.fuente = String::from_utf8_lossy(f).into_owned();
                        r.cuerpo = c.num().unwrap_or(0.0).clamp(0.0, 500.0);
                    }
                    pila.clear();
                }
                Tok::Key(k @ (b"g" | b"rg" | b"k")) => {
                    let v: Vec<String> = pila.iter().filter_map(|o| o.num()).map(|v| v.to_string()).collect();
                    if v.len() == [1, 3, 4][[b"g".as_slice(), b"rg", b"k"].iter().position(|x| *x == k).unwrap()] {
                        r.color = format!("{} {}", v.join(" "), String::from_utf8_lossy(k));
                    }
                    pila.clear();
                }
                Tok::Key(_) => pila.clear(),
                t => pila.push(lx.object_from(t, 0)),
            }
            if pila.len() > 64 {
                break;
            }
        }
        r
    }
}
/// Una fuente para escribir: qué código tiene cada letra y cuánto avanza, con cuerpo uno.
pub(crate) struct Escritura {
    /// Con qué nombre se pide, y su objeto.
    pub nombre: String,
    objeto: Obj,
    codigos: HashMap<char, (u8, f64)>,
}
impl Escritura {
    /// La del campo, si tiene todas las letras de `t`; si no, una de las de siempre que se le parezca.
    fn para(doc: &Doc, obra: &mut Obra, l: &Letra, t: &str) -> Escritura {
        let dr = doc.at(&doc.catalogo(), "AcroForm").as_dict().map(|f| doc.at(f, "DR")).unwrap_or_default();
        let fuentes = dr.as_dict().map(|d| doc.at(d, "Font")).unwrap_or_default();
        let suya = fuentes.as_dict().map(|d| d.get(&l.fuente).clone()).unwrap_or_default();
        let mut base = l.fuente.clone();
        if let Some(d) = doc.resolve(&suya).as_dict() {
            base = doc.at(d, "BaseFont").as_name().map_or(base, |n| String::from_utf8_lossy(n).into_owned());
            let codigos = codigos(doc, d);
            if t.chars().all(|c| c.is_whitespace() || codigos.contains_key(&c)) {
                return Escritura { nombre: l.fuente.clone(), objeto: suya, codigos };
            }
        }
        let b = base.to_lowercase();
        let (negrita, cursiva) = (b.contains("bold") || b.contains("negrita") || matches!(&*base, "HeBo" | "TiBo" | "CoBo"), b.contains("italic") || b.contains("oblique"));
        let nombre = if b.contains("cour") || b.starts_with("co") || b.contains("mono") {
            ["Courier", "Courier-Bold", "Courier-Oblique", "Courier-BoldOblique"]
        } else if b.contains("times") || b.starts_with("ti") || b.contains("serif") && !b.contains("sans") {
            ["Times-Roman", "Times-Bold", "Times-Italic", "Times-BoldItalic"]
        } else {
            ["Helvetica", "Helvetica-Bold", "Helvetica-Oblique", "Helvetica-BoldOblique"]
        }[negrita as usize + 2 * cursiva as usize];
        Escritura::corriente(doc, obra, nombre)
    }
    /// Una de las catorce que tienen todos los lectores.
    pub(crate) fn corriente(doc: &Doc, obra: &mut Obra, nombre: &str) -> Escritura {
        let d = dic! { "Type": Obj::name("Font"), "Subtype": Obj::name("Type1"), "BaseFont": Obj::name(nombre), "Encoding": Obj::name("WinAnsiEncoding") };
        let codigos = codigos(doc, &d);
        Escritura { nombre: "Fol".into(), objeto: obra.nuevo(Obj::Dict(Arc::new(d))), codigos }
    }
    fn letra(&self, c: char) -> (u8, f64) {
        let c = if c == '\t' || c == '\u{A0}' { ' ' } else { c };
        *self.codigos.get(&c).or_else(|| self.codigos.get(if c == ' ' { &'-' } else { &'?' })).unwrap_or(&(b' ', 0.3))
    }
    pub(crate) fn ancho(&self, t: &str) -> f64 {
        t.chars().map(|c| self.letra(c).1).sum()
    }
    /// `(…) Tj`
    pub(crate) fn pinta(&self, s: &mut String, t: &str) {
        s.push('<');
        for c in t.chars() {
            let _ = write!(s, "{:02X}", self.letra(c).0);
        }
        s.push_str("> Tj\n");
    }
    pub(crate) fn recursos(&self) -> Obj {
        let mut f = Dict::new();
        f.set(&self.nombre, self.objeto.clone());
        Obj::Dict(Arc::new(dic! { "Font": Obj::Dict(Arc::new(f)) }))
    }
}
fn codigos(doc: &Doc, d: &Dict) -> HashMap<char, (u8, f64)> {
    let f = Fuente::new(doc, d);
    let mut r = HashMap::new();
    let Some(t) = f.tabla() else { return r };
    for c in (32..=255u8).rev() {
        let l = &t[c as usize];
        if l.gid == NADA || l.gid == 0 && c != b' ' {
            continue;
        }
        let mut s = String::new();
        f.texto(l, |c| s.push(c));
        let mut v = s.chars();
        if let (Some(u), None) = (v.next(), v.next()) {
            r.insert(u, (c, l.ancho));
        }
    }
    r
}

/// Lo que mide un cuadro puesto de pie, la matriz que lo tumba y el fondo con su marco.
struct Cuadro {
    w: f64,
    h: f64,
    m: Option<M>,
    borde: f64,
    fondo: String,
}
fn cuadro(doc: &Doc, d: &Dict) -> Option<Cuadro> {
    let r = doc.caja(d, "Rect")?;
    let mk = doc.at(d, "MK");
    let mk = mk.as_dict().cloned().unwrap_or_default();
    let giro = (doc.at(&mk, "R").int().unwrap_or(0) / 90).rem_euclid(4);
    let (w, h) = if giro % 2 == 1 { (r.h(), r.w()) } else { (r.w(), r.h()) };
    let m = match giro {
        1 => Some(M::new(0.0, 1.0, -1.0, 0.0, r.w(), 0.0)),
        2 => Some(M::new(-1.0, 0.0, 0.0, -1.0, r.w(), r.h())),
        3 => Some(M::new(0.0, -1.0, 1.0, 0.0, 0.0, r.h())),
        _ => None,
    };
    let color = |k: &str, orden: [&str; 3]| {
        let c = doc.nums(mk.get(k)).unwrap_or_default();
        let i = [1, 3, 4].iter().position(|n| *n == c.len())?;
        Some(c.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" ") + " " + orden[i])
    };
    let bs = doc.at(d, "BS");
    let bs = bs.as_dict();
    let dice = bs.and_then(|b| doc.at(b, "W").num()).or_else(|| doc.nums(d.get("Border")).and_then(|b| b.get(2).copied()));
    let marco = color("BC", ["G", "RG", "K"]);
    let borde = dice.unwrap_or(1.0).clamp(0.0, w.min(h) / 2.0);
    let mut f = String::new();
    if let Some(c) = color("BG", ["g", "rg", "k"]) {
        let _ = writeln!(f, "{c} 0 0 {w} {h} re f");
    }
    if let Some(c) = marco.filter(|_| borde > 0.0) {
        let k = borde / 2.0;
        let raya = bs.is_some_and(|b| doc.at(b, "S").is_name("U"));
        if bs.is_some_and(|b| doc.at(b, "S").is_name("D")) {
            f.push_str("[3] 0 d ");
        }
        let _ = if raya { writeln!(f, "{c} {borde} w 0 {k} m {w} {k} l S") } else { writeln!(f, "{c} {borde} w {k} {k} {} {} re S", w - borde, h - borde) };
    }
    Some(Cuadro { w, h, m, borde, fondo: if f.is_empty() { f } else { format!("q\n{f}Q\n") } })
}
fn forma(c: &Cuadro, res: Obj) -> Dict {
    let mut d = dic! { "Type": Obj::name("XObject"), "Subtype": Obj::name("Form"), "BBox": reales([0.0, 0.0, c.w, c.h]), "Resources": res };
    if let Some(m) = c.m {
        d.set("Matrix", reales([m.a, m.b, m.c, m.d, m.e, m.f]));
    }
    d
}

/// Cuánto sube y cuánto baja una letra, con cuerpo uno, y lo que hay de un renglón al otro.
const SUBE: f64 = 0.74;
pub(crate) const BAJA: f64 = 0.21;
pub(crate) const PASO: f64 = 1.16;

/// Parte un texto en renglones que quepan en `ancho`, contado en cuerpos.
pub(crate) fn parte(e: &Escritura, t: &str, ancho: f64) -> Vec<String> {
    let mut v = vec![];
    for r in t.split('\n') {
        let mut linea = String::new();
        let mut w = 0.0;
        for p in r.split_inclusive(' ') {
            let a = e.ancho(p.trim_end());
            if w + a > ancho && !linea.is_empty() {
                v.push(std::mem::take(&mut linea));
                w = 0.0;
            }
            // una palabra que no cabe ni sola se corta
            for c in p.chars() {
                let a = e.letra(c).1;
                if w + a > ancho && c != ' ' && !linea.is_empty() {
                    v.push(std::mem::take(&mut linea));
                    w = 0.0;
                }
                linea.push(c);
                w += a;
            }
        }
        v.push(linea);
    }
    v
}

/// El aspecto de un campo con ese texto.
fn aspecto(doc: &Doc, obra: &mut Obra, d: &Dict, t: &str) -> Option<Obj> {
    let c = cuadro(doc, d)?;
    let l = Letra::de(doc, d);
    let ff = hereda(doc, d, "Ff").int().unwrap_or(0);
    let bit = |n: u32| ff & (1 << (n - 1)) != 0;
    let es_texto = hereda(doc, d, "FT").is_name("Tx");
    let lista = !es_texto && !bit(18);
    let varios = es_texto && bit(13);
    let t = if es_texto && bit(14) { "*".repeat(t.chars().count()) } else { t.to_string() };
    let ops = if lista { opciones(doc, d) } else { vec![] };
    let todo = if lista { ops.iter().map(|o| &o.1[..]).collect::<String>() } else { t.clone() };
    let e = Escritura::para(doc, obra, &l, &todo);
    let aire = (2.0 * c.borde).max(2.0);
    let (w, h) = ((c.w - 2.0 * aire).max(1.0), (c.h - 2.0 * c.borde).max(1.0));
    let lado = match hereda(doc, d, "Q").int() {
        Some(1) => 0.5,
        Some(2) => 1.0,
        _ => 0.0,
    };
    let mut s = String::new();
    let peine = hereda(doc, d, "MaxLen").int().filter(|n| es_texto && bit(25) && !varios && !bit(14) && (1..1000).contains(n));
    let cabe = (h / (SUBE + BAJA)).min(h * 0.9);
    if lista {
        let k = if l.cuerpo > 0.0 { l.cuerpo } else { 12.0 };
        let sel: Vec<usize> = doc.nums(&hereda(doc, d, "I")).unwrap_or_default().iter().map(|v| *v as usize).collect();
        let elegida = |i: usize, o: &str| if sel.is_empty() { o == t && !t.is_empty() } else { sel.contains(&i) };
        // se empieza por donde se vea la primera elegida
        let caben = ((h / (k * PASO)) as usize).max(1);
        let primera = ops.iter().enumerate().position(|(i, o)| elegida(i, &o.1)).unwrap_or(0);
        let tope = if primera < caben { 0 } else { primera };
        for (j, (i, o)) in ops.iter().enumerate().skip(tope).take(caben + 1).enumerate() {
            let y = c.h - c.borde - (j + 1) as f64 * k * PASO;
            if elegida(i, &o.1) {
                let _ = writeln!(s, "0.6 0.757 0.855 rg {} {y} {} {} re f", c.borde, c.w - 2.0 * c.borde, k * PASO);
            }
            let _ = write!(s, "BT {} /{} {k} Tf {aire} {} Td ", l.color, e.nombre, y + BAJA * k);
            e.pinta(&mut s, &o.1);
            s.push_str("ET\n");
        }
    } else if let Some(n) = peine {
        let paso = c.w / n as f64;
        let k = if l.cuerpo > 0.0 { l.cuerpo } else { cabe.min(paso * 1.2).clamp(4.0, 12.0f64.max(cabe * 0.8)) };
        let y = (c.h - (SUBE + BAJA) * k) / 2.0 + BAJA * k;
        let m = t.chars().count().min(n as usize);
        let de = ((n as usize - m) as f64 * lado).floor();
        let _ = writeln!(s, "BT {} /{} {k} Tf", l.color, e.nombre);
        for (i, x) in t.chars().take(n as usize).enumerate() {
            let x0 = (de + i as f64 + 0.5) * paso - e.letra(x).1 * k / 2.0;
            let _ = write!(s, "1 0 0 1 {x0} {y} Tm ");
            e.pinta(&mut s, &x.to_string());
        }
        s.push_str("ET\n");
    } else if varios {
        let mut k = if l.cuerpo > 0.0 { l.cuerpo } else { 12.0 };
        let mut v = parte(&e, &t, w / k);
        while l.cuerpo == 0.0 && k > 4.0 && v.len() as f64 * k * PASO > h - aire {
            k -= 0.5;
            v = parte(&e, &t, w / k);
        }
        let _ = writeln!(s, "BT {} /{} {k} Tf", l.color, e.nombre);
        for (i, r) in v.iter().enumerate() {
            let x = aire + (w - e.ancho(r.trim_end()) * k) * lado;
            let y = c.h - aire - SUBE * k - i as f64 * k * PASO;
            if y < -k {
                break;
            }
            let _ = write!(s, "1 0 0 1 {x} {y} Tm ");
            e.pinta(&mut s, r);
        }
        s.push_str("ET\n");
    } else if !t.is_empty() {
        let a = e.ancho(&t);
        let k = if l.cuerpo > 0.0 { l.cuerpo } else { cabe.min(w / a.max(1e-6)).clamp(4.0, 12.0f64.max(cabe * 0.8)) };
        let x = aire + ((w - a * k) * lado).max(0.0);
        let y = (c.h - (SUBE + BAJA) * k) / 2.0 + BAJA * k;
        let _ = write!(s, "BT {} /{} {k} Tf {x} {y} Td ", l.color, e.nombre);
        e.pinta(&mut s, &t);
        s.push_str("ET\n");
    }
    let (b, bw, bh) = (c.borde, c.w - 2.0 * c.borde, c.h - 2.0 * c.borde);
    let s = format!("{}/Tx BMC\nq {b} {b} {bw} {bh} re W n\n{s}Q\nEMC\n", c.fondo);
    Some(obra.nuevo(flujo(forma(&c, e.recursos()), s)))
}
/// Una casilla que no traía dibujo: su marco y, si está puesta, un aspa o un punto.
fn marca(doc: &Doc, obra: &mut Obra, d: &Dict, redondo: bool, puesta: bool) -> Obj {
    let c = cuadro(doc, d).unwrap_or(Cuadro { w: 10.0, h: 10.0, m: None, borde: 0.0, fondo: String::new() });
    let l = c.w.min(c.h);
    let (x, y) = (c.w / 2.0, c.h / 2.0);
    let mut s = c.fondo.clone();
    if puesta {
        let r = l * 0.24;
        let _ = if redondo {
            writeln!(s, "{} w 1 J {x} {y} m {x} {y} l S", 2.0 * r)
        } else {
            writeln!(s, "{} w 1 J 1 j {} {} m {} {} l {} {} l S", l * 0.12, x - r, y, x - r * 0.2, y - r * 0.8, x + r, y + r)
        };
    }
    obra.nuevo(flujo(forma(&c, Obj::Dict(Default::default())), s))
}

/// Añade a la página un campo de firma que ocupa `caja`, y da su objeto.
pub(crate) fn campo_de_firma(doc: &Doc, obra: &mut Obra, pagina: usize, caja: Option<[f32; 4]>) -> Option<u32> {
    let s = sobre(doc, pagina)?;
    let r = caja.map_or(Rect::new(0.0, 0.0, 0.0, 0.0), |c| s.caja(c));
    // un nombre que no tenga nadie
    let f = doc.at(&doc.catalogo(), "AcroForm");
    let usados: Vec<String> = f
        .as_dict()
        .and_then(|f| doc.at(f, "Fields").as_array().map(|a| a.iter().filter_map(|o| doc.resolve(o).as_dict().and_then(|d| doc.at(d, "T").as_str().map(renglones))).collect()))
        .unwrap_or_default();
    let nombre = (1..).map(|i| format!("Firma{i}")).find(|n| !usados.contains(n))?;
    let d = dic! {
        "Type": Obj::name("Annot"), "Subtype": Obj::name("Widget"), "FT": Obj::name("Sig"), "T": texto(&nombre),
        "Rect": reales([r.x0, r.y0, r.x1, r.y1]), "P": Obj::Ref(s.p.id, 0), "F": Obj::Int(132),
    };
    let w = obra.nuevo(Obj::Dict(Arc::new(d)));
    let Obj::Ref(n, _) = w else { return None };
    obra.anotaciones(pagina, |v| v.push(w.clone()))?;
    // puede que la lista de campos vaya en un objeto aparte
    let lista = f.as_dict().map(|f| f.get("Fields").clone()).unwrap_or_default();
    let mut v = doc.resolve(&lista).as_array().map(|a| a.to_vec()).unwrap_or_default();
    v.push(w);
    let v = Obj::Array(Arc::new(v));
    if let (Obj::Ref(l, _), true) = (&lista, doc.resolve(&lista).as_array().is_some()) {
        obra.pon(*l, v);
        return Some(n);
    }
    cambia_formulario(doc, obra, |d| d.set("Fields", v))?;
    Some(n)
}
