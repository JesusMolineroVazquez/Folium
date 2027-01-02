//! Lo que se pone encima de una página: subrayados, notas, dibujos, textos, figuras, medidas y firmas a mano. Son anotaciones corrientes, con su aspecto ya
//! dibujado, así que se ven igual en cualquier otro lector.
//!
//! Todo va en puntos de pantalla, como las letras: desde la esquina de arriba de la página, ya derecha.
use crate::doc::{Doc, Pagina};
use crate::escribe::{ahora, azar, dic, fecha, flujo, reales, texto, Obra};
use crate::formulario::Escritura;
use crate::geom::{Rect, M};
use crate::hoja::medidas_de;
use crate::indice::renglones;
use crate::obj::*;
use std::fmt::Write;
use std::sync::Arc;

mod figuras;
mod letrero;
mod medidas;
pub use figuras::{figura, lineas, mide, LETRA};
pub use letrero::{pon_texto, sin_letra, CUERPO};
pub use medidas::{medida, midiendo, totales, Escala};

pub type Punto = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clase {
    Resaltado,
    Subrayado,
    Tachado,
    Nota,
    Dibujo,
    /// Una firma a mano, o un sello.
    Firma,
    /// Un texto escrito encima.
    Letrero,
    Flecha,
    Recuadro,
    /// Un recuadro hecho de arcos, como se señalan los cambios en un plano.
    Nube,
    /// Una medida de un punto a otro, y la de lo que encierran varios.
    Distancia,
    Area,
    /// La de varios tramos seguidos.
    Recorrido,
    /// Un fichero, un polígono...: se puede quitar, pero no cambiar.
    Otra,
}
impl Clase {
    /// ¿Es una medida?
    pub fn mide(self) -> bool {
        matches!(self, Clase::Distancia | Clase::Area | Clase::Recorrido)
    }
}
#[derive(Clone, Debug)]
pub struct Anotacion {
    /// Para decir cuál es. Vale hasta que cambie algo de su página.
    pub id: u64,
    pub clase: Clase,
    /// Lo que ocupa: izquierda, arriba, derecha y abajo.
    pub caja: [f32; 4],
    pub color: Option<[u8; 3]>,
    /// El de su línea. De un texto, lo que mide la letra.
    pub grosor: f32,
    pub texto: String,
    pub autor: String,
    /// De lo que va sobre letras, las esquinas de cada trozo.
    pub trozos: Vec<[f32; 8]>,
    /// De un dibujo o una figura, por dónde pasa cada trazo.
    pub trazos: Vec<Vec<Punto>>,
    /// De una medida, cuánto es en la unidad de su escala: lo largo o, de un área, lo que encierra.
    pub mide: Option<(f64, Escala)>,
    /// Quien la puso no quiere que se toque.
    pub fija: bool,
}
/// Lo que se ha hecho: cuál es y qué páginas se ven distintas.
#[derive(Clone, Debug, PartialEq)]
pub struct Hecho {
    pub id: u64,
    pub paginas: Vec<usize>,
}
/// Cómo se pinta algo nuevo.
#[derive(Clone, Debug, Default)]
pub struct Estilo {
    pub color: [u8; 3],
    /// El de la línea de un dibujo, en puntos. De un texto, lo que mide la letra.
    pub grosor: f32,
    /// Un dibujo que deja ver lo de debajo, como un rotulador.
    pub rotulador: bool,
    pub autor: String,
}

/// Con más que esto no hay quien se aclare.
const MUCHAS: usize = 20_000;
/// Los trazos de un dibujo que se sigue, antes de empezar otro.
const TRAZOS: usize = 200;
/// Lo que mide el icono de una nota.
const ICONO: f64 = 20.0;
/// Las anotaciones escritas dentro de la lista no tienen número: van por su lugar.
const SUELTA: u64 = 1 << 32;

/// Las anotaciones de una página, de abajo arriba. Ni los enlaces ni los campos de un formulario, que van aparte.
pub fn anotaciones(doc: &Doc, pagina: usize) -> Vec<Anotacion> {
    let Some(p) = doc.pagina(pagina) else { return vec![] };
    let base = medidas_de(doc, &p).2;
    let a = doc.at(&p.dict, "Annots");
    let Some(a) = a.as_array() else { return vec![] };
    a.iter().take(MUCHAS).enumerate().filter_map(|(i, o)| lee(doc, &base, id_de(i, o), &doc.resolve(o))).collect()
}
fn id_de(i: usize, o: &Obj) -> u64 {
    if let Obj::Ref(n, _) = o { *n as u64 } else { SUELTA + i as u64 }
}

fn lee(doc: &Doc, base: &M, id: u64, o: &Obj) -> Option<Anotacion> {
    let d = o.as_dict()?;
    let fl = doc.at(d, "F").int().unwrap_or(0);
    let clase = match doc.at(d, "Subtype").as_name()? {
        b"Link" | b"Widget" | b"Popup" => return None,
        b"Highlight" => Clase::Resaltado,
        b"Underline" | b"Squiggly" => Clase::Subrayado,
        b"StrikeOut" => Clase::Tachado,
        b"Text" => Clase::Nota,
        b"Ink" => Clase::Dibujo,
        b"Stamp" => Clase::Firma,
        b"FreeText" if letrero::es(doc, d) => Clase::Letrero,
        s => figuras::clase(doc, d, s),
    };
    // ni lo escondido, ni las respuestas a otra nota
    if fl & (2 | 32) != 0 || d.has("IRT") {
        return None;
    }
    let r = doc.caja(d, "Rect")?.con(base);
    let punto = |v: &[f64]| {
        let p = base.ap(v[0], v[1]);
        [p.0 as f32, p.1 as f32]
    };
    let q = doc.nums(d.get("QuadPoints")).unwrap_or_default();
    let trozos = q.chunks_exact(8).map(|q| derecho([punto(&q[0..]), punto(&q[2..]), punto(&q[4..]), punto(&q[6..])])).collect();
    let mut trazos: Vec<Vec<Punto>> = doc.at(d, "InkList").as_array().map(|a| a.iter().filter_map(|t| Some(doc.nums(t)?.chunks_exact(2).map(punto).collect())).collect()).unwrap_or_default();
    if let Some(mut v) = figuras::puntos(doc, clase, d) {
        if !matches!(clase, Clase::Flecha | Clase::Distancia | Clase::Recorrido) {
            v.push(v[0]);
        }
        trazos = vec![v.iter().map(|p| punto(&[p.0, p.1])).collect()];
    }
    let mide = if clase.mide() { figuras::puntos(doc, clase, d).zip(Escala::de_medida(doc, &doc.at(d, "Measure"))).map(|(v, e)| (medidas::valores(&v, clase, &e).0, e)) } else { None };
    let escala = base.estira().0;
    let (tinta, grosor) = if clase == Clase::Letrero {
        let l = letrero::letra(doc, d);
        (Some(l.0), l.1)
    } else {
        (color(&doc.nums(d.get("C")).unwrap_or_default()), grosor(doc, d))
    };
    Some(Anotacion {
        id,
        clase,
        caja: [r.x0, r.y0, r.x1, r.y1].map(|v| v as f32),
        color: tinta,
        grosor: (grosor * escala) as f32,
        texto: doc.at(d, "Contents").as_str().map(renglones).unwrap_or_default(),
        autor: doc.at(d, "T").as_str().map(renglones).unwrap_or_default(),
        trozos,
        trazos,
        mide,
        fija: fl & (64 | 128) != 0,
    })
}
fn grosor(doc: &Doc, d: &Dict) -> f64 {
    let bs = doc.at(d, "BS");
    let w = bs.as_dict().and_then(|b| doc.at(b, "W").num());
    w.or_else(|| doc.nums(d.get("Border")).and_then(|b| b.get(2).copied())).unwrap_or(1.0).clamp(0.0, 1000.0)
}
fn color(c: &[f64]) -> Option<[u8; 3]> {
    let b = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    match *c {
        [g] => Some([b(g); 3]),
        [r, g, a] => Some([b(r), b(g), b(a)]),
        [c, m, y, k] => Some([b(1.0 - (c + k)), b(1.0 - (m + k)), b(1.0 - (y + k))]),
        _ => None,
    }
}
/// Las cuatro esquinas dando la vuelta. La norma dice un orden, casi todos los programas usan otro, y hay quien usa el de la norma.
fn derecho(q: [Punto; 4]) -> [f32; 8] {
    let area = |v: [Punto; 4]| (0..4).map(|i| v[i][0] * v[(i + 1) % 4][1] - v[(i + 1) % 4][0] * v[i][1]).sum::<f32>().abs();
    let z = [q[0], q[1], q[3], q[2]];
    let v = if area(z) >= area(q) { z } else { q };
    std::array::from_fn(|i| v[i / 2][i % 2])
}

impl Anotacion {
    /// ¿Se señala esta anotación en (x, y), con `holgura` puntos de margen?
    pub fn toca(&self, x: f32, y: f32, holgura: f32) -> bool {
        let c = self.caja;
        if x < c[0] - holgura || x > c[2] + holgura || y < c[1] - holgura || y > c[3] + holgura {
            return false;
        }
        match self.clase {
            // una medida también se coge por lo que dice, que va a su lado
            c if c.mide() && self.trazo_en(x, y, holgura + self.grosor * LETRA * 1.5).is_some() => true,
            Clase::Area => self.encierra(x, y),
            _ if !self.trazos.is_empty() => self.trazo_en(x, y, holgura).is_some(),
            _ if !self.trozos.is_empty() => self.trozos.iter().any(|q| {
                let v = q.as_chunks::<2>().0;
                // por dentro queda siempre al mismo lado
                let lado = |i: usize| (v[(i + 1) % 4][0] - v[i][0]) * (y - v[i][1]) - (v[(i + 1) % 4][1] - v[i][1]) * (x - v[i][0]);
                (0..4).all(|i| lado(i) >= 0.0) || (0..4).all(|i| lado(i) <= 0.0)
            }),
            _ => true,
        }
    }
    fn encierra(&self, x: f32, y: f32) -> bool {
        let Some(t) = self.trazos.first() else { return false };
        t.windows(2).filter(|s| (s[0][1] > y) != (s[1][1] > y) && x < s[0][0] + (y - s[0][1]) / (s[1][1] - s[0][1]) * (s[1][0] - s[0][0])).count() % 2 == 1
    }
    /// Qué trazo del dibujo pasa por ahí.
    pub fn trazo_en(&self, x: f32, y: f32, holgura: f32) -> Option<usize> {
        let r = holgura + self.grosor / 2.0;
        self.trazos.iter().rposition(|t| match &t[..] {
            [p] => (p[0] - x).hypot(p[1] - y) <= r,
            t => t.windows(2).any(|s| a_segmento(s[0], s[1], [x, y]) <= r),
        })
    }
}
fn a_segmento(a: Punto, b: Punto, p: Punto) -> f32 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx * dx + dy * dy;
    let t = if l > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
    (a[0] + t * dx - p[0]).hypot(a[1] + t * dy - p[1])
}

// ---- cómo se dibujan ----

fn n(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}
fn tinta(c: [u8; 3], orden: &str) -> String {
    let c = c.map(|v| n(v as f64 / 255.0));
    format!("{} {} {} {orden}\n", c[0], c[1], c[2])
}
/// Un aspecto que se funde con lo de debajo, o que no.
fn aspecto(obra: &mut Obra, caja: &Rect, m: Option<&M>, multiplica: bool, s: String) -> Obj {
    let mut d = dic! {
        "Type": Obj::name("XObject"), "Subtype": Obj::name("Form"),
        "BBox": reales([caja.x0, caja.y0, caja.x1, caja.y1]),
    };
    if let Some(m) = m {
        d.set("Matrix", reales([m.a, m.b, m.c, m.d, m.e, m.f]));
    }
    let mut res = Dict::new();
    let mut c = String::new();
    if multiplica {
        let gs = dic! { "Type": Obj::name("ExtGState"), "BM": Obj::name("Multiply"), "AIS": Obj::Bool(false) };
        res.set("ExtGState", Obj::Dict(Arc::new(dic! { "G": Obj::Dict(Arc::new(gs)) })));
        c.push_str("/G gs\n");
    }
    d.set("Resources", Obj::Dict(Arc::new(res)));
    obra.nuevo(flujo(d, c + &s))
}
/// Le da a un aspecto recién hecho la fuente con la que está escrito y, si es `suave`, con qué rellenar sin tapar lo de debajo.
fn con_letra(obra: &mut Obra, ap: &Obj, e: &Escritura, suave: bool) {
    if let (Obj::Ref(num, _), Obj::Stream(s)) = (ap, obra.doc.resolve(ap)) {
        let mut d = (*s.dict).clone();
        let mut r = e.recursos();
        if let (true, Some(x)) = (suave, r.as_dict()) {
            let mut x = (**x).clone();
            x.set("ExtGState", Obj::Dict(Arc::new(dic! { "S": Obj::Dict(Arc::new(dic! { "Type": Obj::name("ExtGState"), "ca": Obj::Real(0.12) })) })));
            r = Obj::Dict(Arc::new(x));
        }
        d.set("Resources", r);
        obra.pon(*num, Obj::Stream(Arc::new(Stream { dict: Arc::new(d), ..(*s).clone() })));
    }
}
/// Lo que va sobre las letras. Las esquinas, ya en puntos del documento.
fn sobre_letras(clase: Clase, c: [u8; 3], q: &[[(f64, f64); 4]]) -> (Rect, String) {
    let mut caja = Rect::NADA;
    let mut s = if clase == Clase::Resaltado { tinta(c, "rg") } else { tinta(c, "RG") };
    for v in q {
        let alto = (v[3].0 - v[0].0).hypot(v[3].1 - v[0].1);
        for p in v {
            caja.mas(p.0, p.1);
        }
        if clase == Clase::Resaltado {
            // por los lados, redondeado: un rotulador no acaba en pico
            let k = alto * 0.12;
            let dir = ((v[1].0 - v[0].0), (v[1].1 - v[0].1));
            let l = dir.0.hypot(dir.1).max(1e-9);
            let (ux, uy) = (dir.0 / l * k, dir.1 / l * k);
            let p = |s: &mut String, p: (f64, f64), orden: &str| _ = write!(s, "{} {} {orden} ", n(p.0), n(p.1));
            p(&mut s, v[0], "m");
            p(&mut s, v[1], "l");
            for w in [(v[1].0 + ux, v[1].1 + uy), (v[2].0 + ux, v[2].1 + uy)] {
                caja.mas(w.0, w.1);
                p(&mut s, w, "");
            }
            p(&mut s, v[2], "c");
            p(&mut s, v[3], "l");
            for w in [(v[3].0 - ux, v[3].1 - uy), (v[0].0 - ux, v[0].1 - uy)] {
                caja.mas(w.0, w.1);
                p(&mut s, w, "");
            }
            p(&mut s, v[0], "c");
            s.push_str("h\n");
        } else {
            // a qué altura va la raya, desde abajo: la línea base queda a un quinto
            let f = if clase == Clase::Subrayado { 0.1 } else { 0.42 };
            let a = |a: (f64, f64), b: (f64, f64)| (n(b.0 + (a.0 - b.0) * f), n(b.1 + (a.1 - b.1) * f));
            let (x, y) = (a(v[0], v[3]), a(v[1], v[2]));
            let _ = writeln!(s, "{} w {} {} m {} {} l S", n((alto * 0.065).max(0.5)), x.0, x.1, y.0, y.1);
        }
    }
    if clase == Clase::Resaltado {
        s.push_str("f\n");
    }
    (caja.con(&M::ID), s)
}
/// Una línea suave que pasa por los puntos.
fn curva(s: &mut String, t: &[(f64, f64)]) {
    let Some(a) = t.first() else { return };
    let _ = write!(s, "{} {} m ", n(a.0), n(a.1));
    if t.len() < 3 {
        let b = t.last().unwrap();
        let _ = writeln!(s, "{} {} l", n(b.0), n(b.1));
        return;
    }
    let en = |i: isize| t[i.clamp(0, t.len() as isize - 1) as usize];
    for i in 0..t.len() as isize - 1 {
        let (p, a, b, q) = (en(i - 1), en(i), en(i + 1), en(i + 2));
        let c = (a.0 + (b.0 - p.0) / 6.0, a.1 + (b.1 - p.1) / 6.0);
        let d = (b.0 - (q.0 - a.0) / 6.0, b.1 - (q.1 - a.1) / 6.0);
        let _ = writeln!(s, "{} {} {} {} {} {} c", n(c.0), n(c.1), n(d.0), n(d.1), n(b.0), n(b.1));
    }
}
/// Quita los puntos que están casi encima del anterior: los da el dedo o el ratón, y no dicen nada.
fn aclara(t: &[(f64, f64)], cerca: f64) -> Vec<(f64, f64)> {
    let mut v: Vec<(f64, f64)> = vec![];
    for (i, p) in t.iter().enumerate() {
        if v.last().is_none_or(|u| (u.0 - p.0).hypot(u.1 - p.1) >= cerca) {
            v.push(*p);
        } else if i + 1 == t.len() && v.len() > 1 {
            *v.last_mut().unwrap() = *p;
        }
    }
    v
}
fn dibujo(trazos: &[Vec<(f64, f64)>], e: &Estilo, grosor: f64) -> (Rect, String) {
    let mut caja = Rect::NADA;
    let mut s = tinta(e.color, "RG");
    let _ = writeln!(s, "{} w 1 J 1 j", n(grosor));
    for t in trazos {
        t.iter().for_each(|p| caja.mas(p.0, p.1));
        curva(&mut s, t);
    }
    // de una vez, para que donde se cruzan no se note
    s.push_str("S\n");
    let k = grosor / 2.0 + 1.0;
    (Rect::new(caja.x0 - k, caja.y0 - k, caja.x1 + k, caja.y1 + k), s)
}
/// Una hojita con tres renglones y la esquina doblada, en un cuadro de `ICONO` de lado.
fn nota(c: [u8; 3]) -> String {
    let oscuro = c.map(|v| (v as f64 * 0.45) as u8);
    format!("{}{}1 w 1 j 2 1.5 m 13 1.5 l 18 6.5 l 18 18.5 l 2 18.5 l h B\n13 1.5 m 13 6.5 l 18 6.5 l S\n1.2 w 5 14.5 m 15 14.5 l 5 11 m 15 11 l 5 7.5 m 10.5 7.5 l S\n", tinta(c, "rg"), tinta(oscuro, "RG"))
}

// ---- cambiarlas ----

/// Una página que se puede cambiar: cómo se pasa de sus puntos a los de la pantalla, y al revés.
pub(crate) struct Sobre {
    pub p: Pagina,
    pub a_pantalla: M,
    pub al_papel: M,
    pub escala: f64,
}
pub(crate) fn sobre(doc: &Doc, pagina: usize) -> Option<Sobre> {
    let p = doc.pagina(pagina).filter(|p| p.id != 0)?;
    let m = medidas_de(doc, &p).2;
    Some(Sobre { p, a_pantalla: m, al_papel: m.inv()?, escala: m.estira().0 })
}
impl Sobre {
    pub fn caja(&self, c: [f32; 4]) -> Rect {
        Rect::new(c[0] as f64, c[1] as f64, c[2] as f64, c[3] as f64).con(&self.al_papel)
    }
    pub fn punto(&self, p: Punto) -> (f64, f64) {
        self.al_papel.ap(p[0] as f64, p[1] as f64)
    }
    /// Para un dibujo hecho de pie y con la y hacia arriba: lo deja de pie aunque la página esté tumbada.
    pub fn de_pie(&self) -> M {
        let m = M::new(self.escala, 0.0, 0.0, -self.escala, 0.0, 0.0).por(&self.al_papel.lineal());
        M::new(n(m.a), n(m.b), n(m.c), n(m.d), 0.0, 0.0)
    }
}

fn en_papel(r: &Rect) -> Obj {
    reales([r.x0, r.y0, r.x1, r.y1])
}
fn de_color(c: [u8; 3]) -> Obj {
    reales(c.map(|v| v as f64 / 255.0))
}
/// Lo que llevan todas.
fn comun(sub: &str, p: &Pagina, r: &Rect, e: &Estilo) -> Dict {
    let t = ahora();
    let nm: String = azar().iter().map(|b| format!("{b:02x}")).collect();
    let mut d = dic! {
        "Type": Obj::name("Annot"), "Subtype": Obj::name(sub), "Rect": en_papel(r), "P": Obj::Ref(p.id, 0),
        "F": Obj::Int(4), "C": de_color(e.color), "M": fecha(t), "CreationDate": fecha(t), "NM": texto(&nm),
    };
    if !e.autor.is_empty() {
        d.set("T", texto(&e.autor));
    }
    d
}
fn con_aspecto(mut d: Dict, ap: Obj) -> Obj {
    d.set("AP", Obj::Dict(Arc::new(dic! { "N": ap })));
    Obj::Dict(Arc::new(d))
}
fn pon(mut obra: Obra, pagina: usize, d: Obj) -> Option<Hecho> {
    let r = obra.nuevo(d);
    let id = id_de(0, &r);
    obra.anotaciones(pagina, |v| v.push(r))?;
    Some(Hecho { id, paginas: obra.acaba() })
}

/// Resalta, subraya o tacha las letras que ocupan esos trozos, que son los que da `Texto::cajas`.
pub fn sobre_texto(doc: &Doc, pagina: usize, clase: Clase, trozos: &[[f32; 8]], contenido: &str, e: &Estilo) -> Option<Hecho> {
    let s = sobre(doc, pagina)?;
    let sub = match clase {
        Clase::Resaltado => "Highlight",
        Clase::Subrayado => "Underline",
        Clase::Tachado => "StrikeOut",
        _ => return None,
    };
    if trozos.is_empty() {
        return None;
    }
    let q: Vec<[(f64, f64); 4]> = trozos.iter().map(|q| std::array::from_fn(|i| s.punto([q[2 * i], q[2 * i + 1]]))).collect();
    let (caja, c) = sobre_letras(clase, e.color, &q);
    let mut obra = Obra::nueva(doc);
    let ap = aspecto(&mut obra, &caja, None, clase == Clase::Resaltado, c);
    let mut d = comun(sub, &s.p, &caja, e);
    d.set("QuadPoints", reales(q.iter().flat_map(|v| [v[0], v[1], v[3], v[2]]).flat_map(|p| [p.0, p.1])));
    if !contenido.is_empty() {
        d.set("Contents", texto(contenido));
    }
    pon(obra, pagina, con_aspecto(d, ap))
}
/// Pone una nota con su icono en (x, y).
pub fn pon_nota(doc: &Doc, pagina: usize, x: f32, y: f32, contenido: &str, e: &Estilo) -> Option<Hecho> {
    let s = sobre(doc, pagina)?;
    let (w, h, _) = medidas_de(doc, &s.p);
    let l = ICONO * s.escala;
    let (x, y) = ((x as f64 - l / 2.0).clamp(0.0, (w - l).max(0.0)), (y as f64 - l / 2.0).clamp(0.0, (h - l).max(0.0)));
    let r = Rect::new(x, y, x + l, y + l).con(&s.al_papel);
    let mut obra = Obra::nueva(doc);
    let ap = aspecto(&mut obra, &Rect::new(0.0, 0.0, ICONO, ICONO), Some(&s.de_pie()), false, nota(e.color));
    let mut d = comun("Text", &s.p, &r, e);
    d.set("Name", Obj::name("Note"));
    d.set("Contents", texto(contenido));
    pon(obra, pagina, con_aspecto(d, ap))
}
/// Dibuja a mano. Si se `sigue` otro dibujo que se acaba de hacer igual, los trazos van con él.
pub fn dibuja(doc: &Doc, pagina: usize, trazos: &[Vec<Punto>], e: &Estilo, sigue: Option<u64>) -> Option<Hecho> {
    let s = sobre(doc, pagina)?;
    let grosor = e.grosor.max(0.1) as f64 / s.escala;
    let mut v: Vec<Vec<(f64, f64)>> = trazos.iter().filter(|t| !t.is_empty()).map(|t| aclara(&t.iter().map(|p| s.punto(*p)).collect::<Vec<_>>(), (grosor * 0.3).clamp(0.1, 1.0))).collect();
    if v.is_empty() {
        return None;
    }
    let vieja = sigue.and_then(|id| busca(doc, &s.p, id)).filter(|(_, d)| doc.at(d, "Subtype").is_name("Ink"));
    let antes: Vec<Vec<(f64, f64)>> = vieja.as_ref().map(|(_, d)| lista_de_trazos(doc, d)).unwrap_or_default();
    let mut obra = Obra::nueva(doc);
    if let Some((o, d)) = vieja.filter(|_| antes.len() < TRAZOS) {
        v.splice(0..0, antes);
        let d = redibuja(&mut obra, &d, &v, e, grosor);
        let Obj::Ref(num, _) = o else { return None };
        obra.pon(num, d);
        obra.toca(pagina);
        return Some(Hecho { id: num as u64, paginas: obra.acaba() });
    }
    let mut d = comun("Ink", &s.p, &Rect::NADA, e);
    d.set("BS", Obj::Dict(Arc::new(dic! { "W": Obj::Real(n(grosor)), "S": Obj::name("S") })));
    if e.rotulador {
        // así lo saben otros programas, y nosotros al volver a dibujarlo
        d.set("BM", Obj::name("Multiply"));
    }
    let d = redibuja(&mut obra, &d, &v, e, grosor);
    pon(obra, pagina, d)
}
fn lista_de_trazos(doc: &Doc, d: &Dict) -> Vec<Vec<(f64, f64)>> {
    let a = doc.at(d, "InkList");
    a.as_array().map(|a| a.iter().filter_map(|t| Some(doc.nums(t)?.chunks_exact(2).map(|p| (p[0], p[1])).collect())).collect()).unwrap_or_default()
}
fn redibuja(obra: &mut Obra, d: &Dict, v: &[Vec<(f64, f64)>], e: &Estilo, grosor: f64) -> Obj {
    let (caja, c) = dibujo(v, e, grosor);
    quita_aspecto(obra, d);
    let ap = aspecto(obra, &caja, None, e.rotulador, c);
    let mut d = d.clone();
    d.set("Rect", en_papel(&caja));
    d.set("C", de_color(e.color));
    d.set("InkList", Obj::Array(Arc::new(v.iter().map(|t| reales(t.iter().flat_map(|p| [p.0, p.1]))).collect())));
    con_aspecto(d, ap)
}
fn quita_aspecto(obra: &mut Obra, d: &Dict) {
    if let Some(ap) = obra.doc.at(d, "AP").as_dict() {
        obra.quita(ap.get("N"));
    }
}
/// Pone una firma hecha a mano para que llene `caja`. Los trazos van de 0 a 1, a lo ancho y a lo alto de lo que se firmó.
pub fn firma(doc: &Doc, pagina: usize, trazos: &[Vec<Punto>], caja: [f32; 4], e: &Estilo) -> Option<Hecho> {
    let s = sobre(doc, pagina)?;
    let (w, h) = ((caja[2] - caja[0]) as f64 / s.escala, (caja[3] - caja[1]) as f64 / s.escala);
    if w <= 0.0 || h <= 0.0 || trazos.iter().all(|t| t.is_empty()) {
        return None;
    }
    let c = rubrica(trazos, e, w, h);
    let mut obra = Obra::nueva(doc);
    let ap = aspecto(&mut obra, &Rect::new(0.0, 0.0, w, h), Some(&s.de_pie()), false, c);
    let mut d = comun("Stamp", &s.p, &s.caja(caja), e);
    d.set("Name", Obj::name("Firma"));
    pon(obra, pagina, con_aspecto(d, ap))
}
/// El dibujo de una firma en un cuadro de `w` por `h`, con la y hacia arriba.
pub(crate) fn rubrica(trazos: &[Vec<Punto>], e: &Estilo, w: f64, h: f64) -> String {
    let k = e.grosor.max(0.1) as f64;
    // sin salirse por el grosor de la línea
    let (lx, ly) = ((w - k).max(0.0), (h - k).max(0.0));
    let v: Vec<Vec<(f64, f64)>> = trazos
        .iter()
        .filter(|t| !t.is_empty())
        .map(|t| aclara(&t.iter().map(|p| (k / 2.0 + p[0].clamp(0.0, 1.0) as f64 * lx, h - k / 2.0 - p[1].clamp(0.0, 1.0) as f64 * ly)).collect::<Vec<_>>(), 0.2))
        .collect();
    dibujo(&v, e, k).1
}

/// Una anotación de la página: su sitio en la lista y lo que dice.
fn busca(doc: &Doc, p: &Pagina, id: u64) -> Option<(Obj, Arc<Dict>)> {
    let a = doc.at(&p.dict, "Annots");
    let o = a.as_array()?.iter().enumerate().find(|(i, o)| id_de(*i, o) == id)?.1.clone();
    let d = doc.resolve(&o).as_dict()?.clone();
    Some((o, d))
}
/// Cambia una anotación, esté donde esté escrita.
fn cambia(doc: &Doc, pagina: usize, id: u64, f: impl FnOnce(&mut Obra, &Sobre, &Dict) -> Option<Dict>) -> Option<Hecho> {
    let s = sobre(doc, pagina)?;
    let (o, d) = busca(doc, &s.p, id)?;
    let mut obra = Obra::nueva(doc);
    let mut d = f(&mut obra, &s, &d)?;
    d.set("M", fecha(ahora()));
    let d = Obj::Dict(Arc::new(d));
    match o {
        Obj::Ref(n, _) => {
            obra.pon(n, d);
            obra.toca(pagina);
        }
        _ => obra.anotaciones(pagina, |v| {
            if let Some(x) = v.get_mut((id - SUELTA) as usize) {
                *x = d;
            }
        })?,
    }
    Some(Hecho { id, paginas: obra.acaba() })
}
/// Cambia lo que dice.
pub fn escribe(doc: &Doc, pagina: usize, id: u64, contenido: &str) -> Option<Hecho> {
    cambia(doc, pagina, id, |obra, s, d| {
        let mut d = d.clone();
        d.set("Contents", texto(contenido));
        if doc.at(&d, "Subtype").is_name("FreeText") {
            return if letrero::es(doc, &d) { letrero::rehace(obra, s, &d) } else { None };
        }
        // lo mismo con letras de colores: ya no dice lo mismo
        Some(Dict::from_vec(d.iter().filter(|(k, _)| &***k != b"RC").map(|(k, v)| (k.clone(), v.clone())).collect()))
    })
}
/// Le cambia el color a algo subrayado, a una nota, a un texto, a un dibujo o a una figura.
pub fn pinta(doc: &Doc, pagina: usize, id: u64, color: [u8; 3]) -> Option<Hecho> {
    cambia(doc, pagina, id, |obra, s, d| {
        let a = lee(doc, &s.a_pantalla, id, &Obj::Dict(Arc::new(d.clone())))?;
        let e = Estilo { color, grosor: a.grosor, rotulador: se_funde(doc, d), autor: String::new() };
        if a.clase == Clase::Letrero {
            return letrero::pinta(obra, s, d, color);
        }
        let mut d = d.clone();
        d.set("C", de_color(color));
        let (caja, m, multiplica, c) = match a.clase {
            Clase::Resaltado | Clase::Subrayado | Clase::Tachado => {
                let q: Vec<[(f64, f64); 4]> = a.trozos.iter().map(|q| std::array::from_fn(|i| s.punto([q[2 * i], q[2 * i + 1]]))).collect();
                let (r, c) = sobre_letras(a.clase, color, &q);
                d.set("Rect", en_papel(&r));
                (r, None, a.clase == Clase::Resaltado, c)
            }
            Clase::Nota => (Rect::new(0.0, 0.0, ICONO, ICONO), Some(s.de_pie()), false, nota(color)),
            Clase::Dibujo => {
                let t = lista_de_trazos(doc, &d);
                return Some((**redibuja(obra, &d, &t, &e, grosor(doc, &d)).as_dict()?).clone());
            }
            Clase::Firma | Clase::Letrero | Clase::Otra => return None,
            Clase::Flecha | Clase::Recuadro | Clase::Nube | Clase::Distancia | Clase::Area | Clase::Recorrido => return figuras::rehace(obra, s, &d),
        };
        quita_aspecto(obra, &d);
        let ap = aspecto(obra, &caja, m.as_ref(), multiplica, c);
        Some((**con_aspecto(d, ap).as_dict()?).clone())
    })
}
fn se_funde(doc: &Doc, d: &Dict) -> bool {
    doc.at(d, "BM").is_name("Multiply")
}
/// La lleva a otro sitio, y con otra medida si hace falta. Lo que va sobre letras no se mueve.
pub fn coloca(doc: &Doc, pagina: usize, id: u64, caja: [f32; 4]) -> Option<Hecho> {
    cambia(doc, pagina, id, |obra, s, d| {
        let (r, antes) = (s.caja(caja), doc.caja(d, "Rect")?);
        if d.has("QuadPoints") || !(r.w() > 0.0 && r.h() > 0.0) {
            return None;
        }
        match lee(doc, &s.a_pantalla, id, &Obj::Dict(Arc::new(d.clone())))?.clase {
            Clase::Letrero => return letrero::lleva(obra, s, d, &r),
            Clase::Flecha | Clase::Recuadro | Clase::Nube | Clase::Distancia | Clase::Area | Clase::Recorrido => return figuras::lleva(obra, s, d, &antes, &r),
            Clase::Otra => return None,
            _ => {}
        }
        let mut d = d.clone();
        d.set("Rect", en_papel(&r));
        if d.has("InkList") {
            let (kx, ky) = (r.w() / antes.w().max(1e-9), r.h() / antes.h().max(1e-9));
            let t = lista_de_trazos(doc, &d);
            let lleva = |p: &(f64, f64)| [r.x0 + (p.0 - antes.x0) * kx, r.y0 + (p.1 - antes.y0) * ky];
            d.set("InkList", Obj::Array(Arc::new(t.iter().map(|t| reales(t.iter().flat_map(lleva))).collect())));
        }
        Some(d)
    })
}
/// Lleva a otro sitio un punto de una flecha o de una medida, y deja los demás donde están.
pub fn mueve_punto(doc: &Doc, pagina: usize, id: u64, cual: usize, a: Punto) -> Option<Hecho> {
    cambia(doc, pagina, id, |obra, s, d| figuras::mueve_punto(obra, s, d, cual, a))
}
/// La quita, con su ventanita y las respuestas que tuviera.
pub fn quita(doc: &Doc, pagina: usize, id: u64) -> Option<Hecho> {
    let s = sobre(doc, pagina)?;
    let (o, d) = busca(doc, &s.p, id)?;
    let mut obra = Obra::nueva(doc);
    quita_aspecto(&mut obra, &d);
    obra.quita(&o);
    let num = |o: &Obj| if let Obj::Ref(n, _) = o { Some(*n) } else { None };
    let suya = num(d.get("Popup"));
    obra.anotaciones(pagina, |v| {
        let mut i = 0;
        v.retain(|x| {
            i += 1;
            let cuelga = || {
                let x = doc.resolve(x);
                num(&o).is_some() && x.as_dict().is_some_and(|x| num(x.get("IRT")) == num(&o) || doc.at(x, "Subtype").is_name("Popup") && num(x.get("Parent")) == num(&o))
            };
            id_de(i - 1, x) != id && !(num(x).is_some() && num(x) == suya) && !cuelga()
        });
    })?;
    Some(Hecho { id, paginas: obra.acaba() })
}
/// Borra de un dibujo el trazo que pasa por ahí, o el dibujo si solo tenía ese. Nada si por ahí no pasa ninguno.
pub fn borra_trazo(doc: &Doc, pagina: usize, x: f32, y: f32, holgura: f32) -> Option<Hecho> {
    let a = anotaciones(doc, pagina);
    let (a, k) = a.iter().rev().filter(|a| a.clase == Clase::Dibujo && !a.fija && a.toca(x, y, holgura)).find_map(|a| Some((a, a.trazo_en(x, y, holgura)?)))?;
    if a.trazos.len() < 2 {
        return quita(doc, pagina, a.id);
    }
    cambia(doc, pagina, a.id, |obra, _, d| {
        let mut t = lista_de_trazos(doc, d);
        if k < t.len() {
            t.remove(k);
        }
        let e = Estilo { color: a.color.unwrap_or_default(), rotulador: se_funde(doc, d), ..Default::default() };
        Some((**redibuja(obra, d, &t, &e, grosor(doc, d)).as_dict()?).clone())
    })
}
