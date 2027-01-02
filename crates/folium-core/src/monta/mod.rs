//! Hacer un documento nuevo con páginas de otros y con fotos: unir, ordenar, quitar y sacar páginas.
//!
//! Cada página se lleva tal cual, sin volver a comprimir nada, con lo que necesita: letras, imágenes, notas, campos, capas y las entradas
//! del índice que iban a ella. Lo que solo usaban las que se quedan fuera no va: no se puede recuperar del fichero nuevo. Tampoco van las
//! firmas, que dicen que nadie ha cambiado el documento, ni la contraseña.
use crate::capas::{apagadas, refs};
use crate::doc::Doc;
use crate::escribe::{ahora, azar, dic, en_bytes, fecha, reales, texto};
use crate::hoja::medidas_de;
use crate::indice::{lee_indice, renglones, Destino};
use crate::obj::*;
use std::collections::HashSet;
use std::io::{self, Write};
use std::sync::Arc;

mod copia;
mod foto;
use copia::Copia;
pub use foto::Foto;

/// Una página del documento nuevo. `giro`: cuartos de vuelta de más hacia la derecha.
#[derive(Clone, Copy)]
pub enum Pieza<'a> {
    Pagina { doc: &'a Doc, pagina: usize, giro: u8 },
    Foto { foto: &'a Foto, giro: u8 },
}

/// Los objetos según se escriben.
struct Fabrica<'w> {
    sale: &'w mut dyn Write,
    largo: u64,
    /// Dónde está cada objeto, desde el 1.
    sitios: Vec<u64>,
}
impl Fabrica<'_> {
    fn pon(&mut self, b: &[u8]) -> io::Result<()> {
        self.largo += b.len() as u64;
        self.sale.write_all(b)
    }
    /// Un número que aún no usa nadie.
    fn numero(&mut self) -> u32 {
        self.sitios.push(0);
        self.sitios.len() as u32
    }
    fn objeto(&mut self, n: u32, o: &Obj, datos: Option<&[u8]>) -> io::Result<()> {
        self.sitios[n as usize - 1] = self.largo;
        let mut s = format!("{n} 0 obj\n").into_bytes();
        en_bytes(&mut s, o, None);
        if let Some(d) = datos {
            s.extend_from_slice(b"\nstream\n");
            self.pon(&s)?;
            self.pon(d)?;
            s = b"\nendstream".to_vec();
        }
        s.extend_from_slice(b"\nendobj\n");
        self.pon(&s)
    }
    fn nuevo(&mut self, d: Dict) -> io::Result<Obj> {
        let n = self.numero();
        self.objeto(n, &Obj::Dict(Arc::new(d)), None)?;
        Ok(Obj::Ref(n, 0))
    }
    fn acaba(&mut self, raiz: Obj, info: Obj) -> io::Result<()> {
        let aqui = self.largo;
        let mut s = format!("xref\n0 {}\n0000000000 65535 f \n", self.sitios.len() + 1);
        for p in &self.sitios {
            // lo que se pidió y no se llegó a escribir queda libre
            s += &if *p == 0 { "0000000000 65535 f \n".to_string() } else { format!("{p:010} 00000 n \n") };
        }
        let id = Obj::Str(Arc::from(azar()));
        let t = dic! { "Size": Obj::Int(self.sitios.len() as i64 + 1), "Root": raiz, "Info": info, "ID": Obj::Array(Arc::new(vec![id.clone(), id])) };
        let mut b = s.into_bytes();
        b.extend_from_slice(b"trailer\n");
        en_bytes(&mut b, &Obj::Dict(Arc::new(t)), None);
        b.extend_from_slice(format!("\nstartxref\n{aqui}\n%%EOF\n").as_bytes());
        self.pon(&b)?;
        self.sale.flush()
    }
}
fn lista(v: Vec<Obj>) -> Obj {
    Obj::Array(Arc::new(v))
}
fn hay(d: &Dict) -> bool {
    d.iter().next().is_some()
}

/// Cuántas páginas cuelgan de cada rama.
const RAMA: usize = 100;

/// Escribe en `sale` un documento con esas páginas, en ese orden. `sigue` dice cuántas van, y si hay que dejarlo.
pub fn monta(piezas: &[Pieza], sale: &mut (dyn Write + Send), sigue: &(dyn Fn(usize) -> bool + Sync)) -> io::Result<()> {
    crate::hoja::con_pila(|| hazlo(piezas, sale, sigue))
}
fn hazlo(piezas: &[Pieza], sale: &mut dyn Write, sigue: &dyn Fn(usize) -> bool) -> io::Result<()> {
    if piezas.is_empty() {
        return Err(io::Error::other("un documento tiene que tener alguna página"));
    }
    let mut f = Fabrica { sale, largo: 0, sitios: vec![] };
    f.pon(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n")?;
    // los números de las páginas, antes que nada: se llevan unas a otras
    let numeros: Vec<u32> = piezas.iter().map(|_| f.numero()).collect();
    let ramas: Vec<u32> = (0..piezas.len().div_ceil(RAMA)).map(|_| f.numero()).collect();
    // una copia de cada documento; si una página va dos veces, la segunda es de otra copia, que no compartan ni notas ni campos
    let mut copias: Vec<Copia> = vec![];
    let mut de = vec![0; piezas.len()];
    for (i, p) in piezas.iter().enumerate() {
        let Pieza::Pagina { doc, pagina, .. } = p else { continue };
        let k = copias.iter().position(|c| std::ptr::eq(c.doc, *doc) && !c.lleva(*pagina)).unwrap_or_else(|| {
            copias.push(Copia::nueva(doc));
            copias.len() - 1
        });
        copias[k].apunta(*pagina, numeros[i])?;
        de[i] = k;
    }
    let mut nombres = HashSet::new();
    copias.iter_mut().for_each(|c| c.nombra(&mut nombres));
    for (i, p) in piezas.iter().enumerate() {
        if !sigue(i) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let rama = Obj::Ref(ramas[i / RAMA], 0);
        match p {
            Pieza::Pagina { pagina, giro, .. } => copias[de[i]].pagina(&mut f, *pagina, numeros[i], rama, *giro)?,
            Pieza::Foto { foto, giro } => foto.pagina(&mut f, numeros[i], rama, *giro)?,
        }
    }
    let raiz = f.numero();
    for (r, v) in ramas.iter().zip(numeros.chunks(RAMA)) {
        let d = dic! { "Type": Obj::name("Pages"), "Parent": Obj::Ref(raiz, 0), "Count": Obj::Int(v.len() as i64), "Kids": lista(v.iter().map(|n| Obj::Ref(*n, 0)).collect()) };
        f.objeto(*r, &Obj::Dict(Arc::new(d)), None)?;
    }
    let d = dic! { "Type": Obj::name("Pages"), "Count": Obj::Int(numeros.len() as i64), "Kids": lista(ramas.iter().map(|n| Obj::Ref(*n, 0)).collect()) };
    f.objeto(raiz, &Obj::Dict(Arc::new(d)), None)?;

    let mut cat = dic! { "Type": Obj::name("Catalog"), "Pages": Obj::Ref(raiz, 0) };
    if let Some(o) = indice(&mut f, &copias)? {
        cat.set("Outlines", o);
    }
    if let Some(o) = formulario(&mut f, &mut copias)? {
        cat.set("AcroForm", o);
    }
    if let Some(o) = capas(&mut copias, &mut f) {
        cat.set("OCProperties", o);
    }
    let mut info = dic! { "Producer": texto("Folium"), "ModDate": fecha(ahora()) };
    if let Some(c) = copias.first_mut() {
        let suyo = c.doc.catalogo();
        for k in ["Lang", "ViewerPreferences", "OutputIntents"] {
            if suyo.has(k) {
                cat.set(k, c.traduce(&mut f, suyo.get(k)));
            }
        }
        // los ficheros que lleve dentro, solo si van todas sus páginas: quien saca una no espera mandar lo demás
        let nombres = c.doc.at(&suyo, "Names").as_dict().map(|n| n.get("EmbeddedFiles").clone()).unwrap_or_default();
        if !nombres.is_null() && c.entero() {
            let n = c.traduce(&mut f, &nombres);
            cat.set("Names", Obj::Dict(Arc::new(dic! { "EmbeddedFiles": n })));
        }
        if let Some(d) = c.doc.at(c.doc.trailer(), "Info").as_dict() {
            for k in ["Title", "Author", "Subject", "Keywords"] {
                if let Some(t) = c.doc.at(d, k).as_str().map(renglones).filter(|t| !t.is_empty()) {
                    info.set(k, texto(&t));
                }
            }
        }
    }
    for c in &mut copias {
        c.escribe_lo_pendiente(&mut f)?;
    }
    let (cat, info) = (f.nuevo(cat)?, f.nuevo(info)?);
    f.acaba(cat, info)
}

/// El índice: de cada documento, las entradas que van a alguna de sus páginas, con las de las que cuelgan.
fn indice(f: &mut Fabrica, copias: &[Copia]) -> io::Result<Option<Obj>> {
    struct Entrada {
        titulo: String,
        nivel: usize,
        abierta: bool,
        destino: Option<Obj>,
    }
    let mut v: Vec<Entrada> = vec![];
    for (i, c) in copias.iter().enumerate() {
        // la segunda copia de un documento es de páginas repetidas
        if copias[..i].iter().any(|o| std::ptr::eq(o.doc, c.doc)) {
            continue;
        }
        let todas = lee_indice(c.doc);
        let va = |d: &Option<Destino>| match d {
            Some(Destino::Aqui(s)) => c.numero(s.pagina).map(|n| {
                let punto = s.x.is_some() || s.y.is_some();
                let p = c.doc.pagina(s.pagina).and_then(|p| medidas_de(c.doc, &p).2.inv()).filter(|_| punto);
                match p.map(|m| m.ap(s.x.unwrap_or(0.0) as f64, s.y.unwrap_or(0.0) as f64)) {
                    Some(p) => lista(vec![Obj::Ref(n, 0), Obj::name("XYZ"), crate::escribe::real(p.0), crate::escribe::real(p.1), Obj::Int(0)]),
                    None => lista(vec![Obj::Ref(n, 0), Obj::name("Fit")]),
                }
            }),
            _ => None,
        };
        // de abajo arriba: una que no va a ningún sitio se queda si debajo hay alguna que sí
        let mut suyas: Vec<Entrada> = vec![];
        let mut hace_falta = usize::MAX;
        for e in todas.into_iter().rev() {
            let destino = va(&e.destino);
            if hace_falta != usize::MAX && e.nivel < hace_falta || destino.is_some() {
                hace_falta = if e.nivel == 0 { usize::MAX } else { e.nivel };
                suyas.push(Entrada { titulo: e.titulo, nivel: e.nivel, abierta: e.abierta, destino });
            }
        }
        v.extend(suyas.into_iter().rev());
    }
    if v.is_empty() {
        return Ok(None);
    }
    let raiz = f.numero();
    let n: Vec<u32> = v.iter().map(|_| f.numero()).collect();
    let mut d: Vec<Dict> = vec![Dict::new(); v.len()];
    let mut arriba = dic! { "Type": Obj::name("Outlines") };
    // la última de cada nivel que sigue abierta
    let mut pila: Vec<usize> = vec![];
    let mut hijas = vec![0i64; v.len()];
    let mut primeras = 0;
    for i in 0..v.len() {
        let hermana = pila.iter().rposition(|k| v[*k].nivel >= v[i].nivel).map(|_| {
            while pila.len() > 1 && v[pila[pila.len() - 2]].nivel >= v[i].nivel {
                pila.pop();
            }
            pila.pop().unwrap()
        });
        let madre = pila.last().copied();
        if let Some(h) = hermana {
            d[h].set("Next", Obj::Ref(n[i], 0));
            d[i].set("Prev", Obj::Ref(n[h], 0));
        }
        match madre {
            Some(m) => hijas[m] += 1,
            None => primeras += 1,
        }
        let m = madre.map_or(&mut arriba, |m| &mut d[m]);
        if !m.has("First") {
            m.set("First", Obj::Ref(n[i], 0));
        }
        m.set("Last", Obj::Ref(n[i], 0));
        d[i].set("Parent", Obj::Ref(madre.map_or(raiz, |m| n[m]), 0));
        pila.push(i);
    }
    arriba.set("Count", Obj::Int(primeras));
    f.objeto(raiz, &Obj::Dict(Arc::new(arriba)), None)?;
    for (i, e) in v.into_iter().enumerate() {
        let mut o = std::mem::take(&mut d[i]);
        o.set("Title", texto(&e.titulo));
        if let Some(t) = e.destino {
            o.set("Dest", t);
        }
        if hijas[i] > 0 {
            o.set("Count", Obj::Int(if e.abierta { hijas[i] } else { -hijas[i] }));
        }
        f.objeto(n[i], &Obj::Dict(Arc::new(o)), None)?;
    }
    Ok(Some(Obj::Ref(raiz, 0)))
}
/// Los campos que salen en alguna página.
fn formulario(f: &mut Fabrica, copias: &mut [Copia]) -> io::Result<Option<Obj>> {
    let mut campos = vec![];
    let (mut d, mut letras) = (Dict::new(), Dict::new());
    for c in copias {
        let suyos = c.campos(f);
        if suyos.is_empty() {
            continue;
        }
        campos.extend(suyos);
        let cat = c.doc.catalogo();
        let Some(a) = c.doc.at(&cat, "AcroForm").as_dict().cloned() else { continue };
        for k in ["DA", "Q", "NeedAppearances"] {
            if a.has(k) && !d.has(k) {
                let o = c.traduce(f, a.get(k));
                d.set(k, o);
            }
        }
        let suyas = c.doc.at(&a, "DR").as_dict().map(|r| c.doc.at(r, "Font")).unwrap_or_default();
        for (k, o) in suyas.as_dict().iter().flat_map(|s| s.iter()) {
            let k = String::from_utf8_lossy(k);
            if !letras.has(&k) {
                let o = c.traduce(f, o);
                letras.set(&k, o);
            }
        }
    }
    if campos.is_empty() {
        return Ok(None);
    }
    d.set("Fields", lista(campos));
    if hay(&letras) {
        d.set("DR", Obj::Dict(Arc::new(dic! { "Font": Obj::Dict(Arc::new(letras)) })));
    }
    f.nuevo(d).map(Some)
}
/// Lo mismo sin las capas que se han quedado fuera, ni los grupos que se quedan con solo el título.
fn sin_huecos(o: &Obj) -> Option<Obj> {
    match o {
        Obj::Null => None,
        Obj::Array(a) => {
            let v: Vec<Obj> = a.iter().filter_map(sin_huecos).collect();
            v.iter().any(|o| !matches!(o, Obj::Str(_))).then(|| lista(v))
        }
        Obj::Dict(d) => Some(Obj::Dict(Arc::new(Dict::from_vec(d.iter().filter_map(|(k, o)| Some((k.clone(), sin_huecos(o)?))).collect())))),
        o => Some(o.clone()),
    }
}
/// Las capas de todos, encendidas o apagadas como las quería cada documento.
fn capas(copias: &mut [Copia], f: &mut Fabrica) -> Option<Obj> {
    let (mut todas, mut off, mut orden) = (vec![], vec![], vec![]);
    let mut mas: [(&str, Vec<Obj>); 3] = [("Locked", vec![]), ("RBGroups", vec![]), ("AS", vec![])];
    for c in copias {
        let p = c.doc.at(&c.doc.catalogo(), "OCProperties");
        let Some(p) = p.as_dict() else { continue };
        // solo las que usa alguna de las páginas que van
        let suyas: Vec<u32> = refs(&c.doc.at(p, "OCGs")).into_iter().filter(|n| c.ya(*n)).collect();
        if suyas.is_empty() {
            continue;
        }
        c.solo_estas(refs(&c.doc.at(p, "OCGs")));
        let apaga = apagadas(c.doc, p);
        for n in &suyas {
            let o = c.traduce(f, &Obj::Ref(*n, 0));
            if apaga.contains(n) {
                off.push(o.clone());
            }
            todas.push(o);
        }
        let d = c.doc.at(p, "D").as_dict().cloned().unwrap_or_default();
        let mut junta = |k: &str, v: &mut Vec<Obj>| {
            if let Some(a) = c.doc.at(&d, k).as_array() {
                v.extend(a.iter().filter_map(|o| sin_huecos(&c.traduce(f, o))));
            }
        };
        junta("Order", &mut orden);
        for (k, v) in &mut mas {
            junta(k, v);
        }
    }
    if todas.is_empty() {
        return None;
    }
    let mut d = dic! { "OFF": lista(off), "Order": lista(orden) };
    for (k, v) in mas {
        if !v.is_empty() {
            d.set(k, lista(v));
        }
    }
    Some(Obj::Dict(Arc::new(dic! { "OCGs": lista(todas), "D": Obj::Dict(Arc::new(d)) })))
}

impl Foto {
    fn pagina(&self, f: &mut Fabrica, n: u32, rama: Obj, giro: u8) -> io::Result<()> {
        let i = f.numero();
        f.objeto(i, &Obj::Dict(Arc::new(self.dic())), Some(&self.jpeg))?;
        let (w, h, m) = self.hoja();
        let s = format!("q {} {} {} {} {} {} cm /F Do Q", m.a, m.b, m.c, m.d, m.e, m.f);
        let c = f.numero();
        f.objeto(c, &Obj::Dict(Arc::new(dic! { "Length": Obj::Int(s.len() as i64) })), Some(s.as_bytes()))?;
        let x = Obj::Dict(Arc::new(dic! { "F": Obj::Ref(i, 0) }));
        let d = dic! {
            "Type": Obj::name("Page"), "Parent": rama, "MediaBox": reales([0.0, 0.0, w, h]), "Contents": Obj::Ref(c, 0),
            "Resources": Obj::Dict(Arc::new(dic! { "XObject": x })), "Rotate": Obj::Int(giro as i64 % 4 * 90),
        };
        f.objeto(n, &Obj::Dict(Arc::new(d)), None)
    }
}
