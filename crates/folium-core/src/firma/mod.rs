//! Firmas con certificado: comprobar las que trae un documento y preparar otras nuevas.
//!
//! La clave privada no pasa por aquí. El motor prepara lo que hay que firmar, lo firma quien la guarda (Windows o Android) y el motor
//! comprueba el resultado y lo mete en su sitio. Si un certificado es de fiar también lo dice el sistema, que es quien tiene la lista
//! de las autoridades; aquí solo se mira si la firma es de ese certificado y si el documento es el que se firmó.
mod cert;
mod cms;
mod der;
mod num;

use crate::anota::{rubrica, sobre, Estilo, Punto};
use crate::doc::Doc;
use crate::escribe::{dic, fecha_de, flujo, reales, texto, Obra, TODAS};
use crate::formulario::{cambia_formulario, campo_de_firma, parte, Escritura};
use crate::indice::renglones;
use crate::obj::*;
use cert::Cert;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Estado {
    /// Lo firmado está como se firmó, y la firma es de su certificado.
    Intacta,
    /// Lo firmado se ha cambiado, o la firma no es de quien dice.
    Alterada,
    /// Está hecha de una forma que no se entiende.
    NoSeSabe,
}
/// Lo que se ha añadido al documento después de firmarlo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Despues {
    Nada,
    /// Notas, campos rellenos u otras firmas; las páginas siguen igual.
    Encima,
    /// Las páginas ya no son las que se firmaron.
    Paginas,
}
#[derive(Clone, Debug)]
pub struct Firma {
    /// El nombre de su campo.
    pub campo: String,
    pub pagina: Option<usize>,
    pub estado: Estado,
    pub despues: Despues,
    /// De quién es y quién se lo certifica, según el certificado.
    pub quien: String,
    pub emisor: String,
    /// Entre qué momentos vale el certificado, en segundos desde 1970.
    pub vale: Option<(i64, i64)>,
    /// El momento que dice quien firmó, y el de un sello de tiempo, si lo trae y es bueno.
    pub hora: Option<i64>,
    pub sello: Option<i64>,
    /// No es de una persona: solo da fe de la hora.
    pub solo_hora: bool,
    pub motivo: String,
    pub lugar: String,
    /// El certificado de quien firma y los de quienes se lo dieron, para que el sistema diga si son de fiar.
    pub cadena: Vec<Vec<u8>>,
    /// Cuántos bytes del fichero cubre: hasta ahí llega el documento que se firmó.
    pub hasta: usize,
}

/// Los segundos desde 1970 de una fecha.
fn segundos(a: i64, m: i64, d: i64, h: i64, n: i64, s: i64) -> i64 {
    let (a, m) = if m <= 2 { (a - 1, m + 9) } else { (a, m - 3) };
    let era = a.div_euclid(400);
    let x = a.rem_euclid(400);
    let dias = era * 146_097 + x * 365 + x / 4 - x / 100 + (153 * m + 2) / 5 + d - 1 - 719_468;
    dias * 86400 + h * 3600 + n * 60 + s
}
/// El momento que dice una fecha de PDF: `D:20270102123400+01'00'`.
fn momento(t: &[u8]) -> Option<i64> {
    let t = t.strip_prefix(b"D:").unwrap_or(t);
    let n = |i: usize, l: usize| std::str::from_utf8(t.get(i..i + l)?).ok()?.parse::<i64>().ok();
    let s = segundos(n(0, 4)?, n(4, 2).unwrap_or(1), n(6, 2).unwrap_or(1), n(8, 2).unwrap_or(0), n(10, 2).unwrap_or(0), n(12, 2).unwrap_or(0));
    let fuera = n(15, 2).unwrap_or(0) * 3600 + n(18, 2).unwrap_or(0) * 60;
    Some(match t.get(14) {
        Some(b'+') => s - fuera,
        Some(b'-') => s + fuera,
        _ => s,
    })
}

/// Los campos de firma ya firmados, con su nombre: el objeto del campo y lo que dice la firma.
fn firmados(doc: &Doc) -> Vec<(u32, String, Arc<Dict>)> {
    let mut v = vec![];
    let mut vistos = HashSet::new();
    let f = doc.at(&doc.catalogo(), "AcroForm");
    let f = f.as_dict().map(|f| doc.at(f, "Fields")).unwrap_or_default();
    let mut pila: Vec<(Obj, String, bool)> = f.as_array().map(|a| a.iter().rev().map(|o| (o.clone(), String::new(), false)).collect()).unwrap_or_default();
    while let Some((o, de, firma)) = pila.pop() {
        let Obj::Ref(n, _) = o else { continue };
        if !vistos.insert(n) || vistos.len() > 100_000 {
            continue;
        }
        let Some(d) = doc.get(n).as_dict().cloned() else { continue };
        let nombre = match doc.at(&d, "T").as_str().map(renglones) {
            Some(t) if de.is_empty() => t,
            Some(t) => format!("{de}.{t}"),
            None => de,
        };
        let firma = doc.at(&d, "FT").as_name().map_or(firma, |t| t == b"Sig");
        if let (true, Some(s)) = (firma, doc.at(&d, "V").as_dict()) {
            v.push((n, nombre, s.clone()));
        } else if let Some(k) = doc.at(&d, "Kids").as_array() {
            pila.extend(k.iter().rev().map(|o| (o.clone(), nombre.clone(), firma)));
        }
    }
    v
}
/// ¿Hay alguna firma? Si la hay, cualquier cambio se nota.
pub fn hay(doc: &Doc) -> bool {
    !firmados(doc).is_empty()
}
/// Lo que deja hacer la firma de quien certificó el documento: 1, nada; 2, rellenar y firmar; 3, también poner notas.
pub fn permiso(doc: &Doc) -> Option<u8> {
    let p = doc.at(&doc.catalogo(), "Perms");
    let s = doc.at(p.as_dict()?, "DocMDP");
    let r = doc.at(s.as_dict()?, "Reference");
    r.as_array()?.iter().find_map(|r| {
        let r = doc.resolve(r);
        let t = doc.at(r.as_dict()?, "TransformParams");
        Some(doc.at(t.as_dict()?, "P").int().filter(|p| (1..=3).contains(p)).unwrap_or(2) as u8)
    })
}

/// Comprueba todas las firmas del fichero, de la primera a la última. Lo que esté cambiado sin guardar no cuenta.
pub fn firmas(doc: &Doc) -> Vec<Firma> {
    let mut v: Vec<Firma> = firmados(doc).into_iter().map(|(n, campo, s)| una(doc, n, campo, &s)).collect();
    v.sort_by_key(|f| f.hasta);
    // qué ha pasado desde cada una
    let todo = doc.original().len();
    for f in &mut v {
        if f.estado == Estado::Intacta && f.hasta < todo {
            let resto = &doc.original()[f.hasta..];
            f.despues = if resto.iter().all(|b| is_space(*b) || *b == 0) { Despues::Nada } else { que_cambio(doc, f.hasta) };
        }
    }
    v
}
fn una(doc: &Doc, n: u32, campo: String, s: &Dict) -> Firma {
    let d = doc.original();
    let t = |k: &str| doc.at(s, k).as_str().map(renglones).unwrap_or_default();
    let mut suya = doc.get(n);
    if let Some(k) = suya.as_dict().and_then(|d| doc.at(d, "Kids").as_array().and_then(|k| k.first().cloned())) {
        suya = doc.resolve(&k);
    }
    let pagina = suya.as_dict().and_then(|d| if let Obj::Ref(p, _) = d.get("P") { doc.numero_de(*p) } else { None });
    let sub = doc.at(s, "SubFilter");
    let solo_hora = sub.is_name("ETSI.RFC3161");
    let mut f = Firma {
        campo,
        pagina,
        estado: Estado::NoSeSabe,
        despues: Despues::Nada,
        quien: t("Name"),
        emisor: String::new(),
        vale: None,
        hora: doc.at(s, "M").as_str().and_then(momento),
        sello: None,
        solo_hora,
        motivo: t("Reason"),
        lugar: t("Location"),
        cadena: vec![],
        hasta: d.len(),
    };
    // los dos trozos que se firman: lo de antes y lo de después de la firma, y nada más
    let r: Vec<usize> = doc.nums(s.get("ByteRange")).unwrap_or_default().iter().map(|v| *v as usize).collect();
    let bien = match r[..] {
        [0, a, b, l] if a < b && b.checked_add(l).is_some_and(|f| f <= d.len()) => Some((a, b, b + l)),
        _ => None,
    };
    let Some((a, b, fin)) = bien else {
        f.estado = Estado::Alterada;
        return f;
    };
    f.hasta = fin;
    let hueco = &d[a..b];
    let mut lx = Lexer::new(hueco, 0);
    let o = lx.object();
    lx.skip_ws();
    let c = doc.at(s, "Contents");
    let c = c.as_str().unwrap_or_default();
    // en el hueco no puede haber otra cosa que la firma, y tiene que ser la que dice el documento
    let limpia = hueco[0] == b'<' && lx.p == hueco.len() && o.as_str() == Some(c);
    let sobre = cms::mira(c, &[&d[..a], &d[b..fin]], solo_hora);
    f.estado = if limpia { Estado::NoSeSabe } else { Estado::Alterada };
    let Some(sobre) = sobre else { return f };
    if limpia {
        f.estado = sobre.estado;
    }
    f.sello = sobre.sello;
    f.hora = if solo_hora { sobre.sello } else { sobre.hora.or(f.hora) };
    if let Some(c) = sobre.cadena.first().and_then(|c| Cert::lee(c)) {
        f.quien = c.nombre();
        f.emisor = c.de();
        f.vale = Some((c.desde, c.hasta));
    }
    f.cadena = sobre.cadena;
    f
}

/// Compara el documento que se firmó, que son los primeros `hasta` bytes, con el de ahora.
fn que_cambio(doc: &Doc, hasta: usize) -> Despues {
    // con ficheros enormes no se mira: se dice lo peor
    if hasta > 400 << 20 {
        return Despues::Paginas;
    }
    let Some(antes) = doc.recorta(hasta) else { return Despues::Paginas };
    if antes.num_paginas() != doc.num_paginas() {
        return Despues::Paginas;
    }
    let sitios = |d: &Doc| {
        let mut m = HashMap::new();
        d.cada_sitio(|n, s| {
            m.insert(n, s);
        });
        m
    };
    let (a, b) = (sitios(&antes), sitios(doc));
    // un objeto que está en el mismo sitio es el mismo, salvo que esté dentro de otro que haya cambiado
    let igual_sitio = |n: u32| match (a.get(&n), b.get(&n)) {
        (Some(Err((x, i))), Some(Err((y, j)))) => x == y && i == j && a.get(x) == b.get(x),
        (x, y) => x == y,
    };
    let mut vistos = HashSet::new();
    let mut pila: Vec<(Obj, Obj)> = vec![];
    for i in 0..doc.num_paginas() {
        let (Some(p), Some(q)) = (antes.pagina(i), doc.pagina(i)) else { return Despues::Paginas };
        let sin = |d: &Dict| Obj::Dict(Arc::new(Dict::from_vec(d.iter().filter(|(k, _)| !matches!(&***k, b"Annots" | b"Parent" | b"LastModified" | b"Tabs")).map(|(k, v)| (k.clone(), v.clone())).collect())));
        pila.push((sin(&p.dict), sin(&q.dict)));
        for (x, y) in [(p.recursos, q.recursos), (p.mediabox, q.mediabox), (p.cropbox, q.cropbox), (p.rotate, q.rotate)] {
            pila.push((x, y));
        }
        while let Some((x, y)) = pila.pop() {
            let ok = match (&x, &y) {
                (Obj::Ref(n, _), Obj::Ref(m, _)) if n == m => {
                    if vistos.insert(*n) {
                        let (o, p) = (antes.get(*n), doc.get(*n));
                        // aunque él no haya cambiado, puede que sí algo de lo que usa
                        match (&o, &p) {
                            (Obj::Stream(s), Obj::Stream(t)) => {
                                pila.push((Obj::Dict(s.dict.clone()), Obj::Dict(t.dict.clone())));
                                igual_sitio(*n) || antes.stream(s)[..] == doc.stream(t)[..]
                            }
                            _ => {
                                pila.push((o, p));
                                true
                            }
                        }
                    } else {
                        true
                    }
                }
                (Obj::Ref(..), _) | (_, Obj::Ref(..)) => {
                    pila.push((antes.resolve(&x), doc.resolve(&y)));
                    true
                }
                (Obj::Array(v), Obj::Array(w)) => {
                    pila.extend(v.iter().cloned().zip(w.iter().cloned()));
                    v.len() == w.len()
                }
                (Obj::Dict(v), Obj::Dict(w)) => {
                    // por ahí se vuelve a las páginas y a los comentarios
                    let v: Vec<_> = v.iter().filter(|(k, _)| !matches!(&***k, b"Parent" | b"StructParents" | b"StructParent")).collect();
                    let w: Vec<_> = w.iter().filter(|(k, _)| !matches!(&***k, b"Parent" | b"StructParents" | b"StructParent")).collect();
                    pila.extend(v.iter().zip(&w).map(|(a, b)| (a.1.clone(), b.1.clone())));
                    v.len() == w.len() && v.iter().zip(&w).all(|(a, b)| a.0 == b.0)
                }
                (Obj::Stream(_), _) | (_, Obj::Stream(_)) => false,
                _ => format!("{x:?}") == format!("{y:?}"),
            };
            if !ok {
                return Despues::Paginas;
            }
        }
    }
    Despues::Encima
}

// ---- firmar ----

/// Cómo se quiere firmar.
#[derive(Default)]
pub struct Pedido<'a> {
    /// El certificado de quien firma y, detrás, los que haya de quienes se lo dieron.
    pub cadena: &'a [Vec<u8>],
    /// Un campo de firma vacío que ya traiga el documento, para firmar en él.
    pub campo: Option<u32>,
    /// Dónde se ve: la página y el cuadro, en puntos de pantalla. Sin esto la firma vale igual, pero no se ve.
    pub sitio: Option<(usize, [f32; 4])>,
    /// Lo que se escribe en el cuadro.
    pub letrero: &'a str,
    /// La firma a mano que se pone al lado, con los trazos de 0 a 1, y cuánto mide de ancho por cada punto de alto.
    pub mano: Option<(&'a [Vec<Punto>], f32, &'a Estilo)>,
    pub motivo: &'a str,
    pub lugar: &'a str,
    /// El momento, en segundos desde 1970, y los minutos que va por delante la hora de aquí.
    pub hora: i64,
    pub huso: i32,
}
/// Una firma a la que solo le falta la firma.
pub struct Firmando {
    cola: Vec<u8>,
    /// Dónde va la firma en la cola, y cuántos bytes caben.
    hueco: (usize, usize),
    cadena: Vec<Vec<u8>>,
    atributos: Vec<u8>,
}

/// Lo que cabe además de los certificados.
const SITIO: usize = 4096;

/// Lo que se enseña de un certificado.
#[derive(Clone, Debug)]
pub struct Certificado {
    pub quien: String,
    pub emisor: String,
    /// Entre qué momentos vale, en segundos desde 1970.
    pub vale: (i64, i64),
}
pub fn certificado(der: &[u8]) -> Option<Certificado> {
    Cert::lee(der).map(|c| Certificado { quien: c.nombre(), emisor: c.de(), vale: (c.desde, c.hasta) })
}
/// El año, el mes, el día, la hora, el minuto y el segundo de un momento, a `huso` minutos por delante de la hora universal.
pub fn fecha(s: i64, huso: i32) -> [i64; 6] {
    fecha_de(s + huso as i64 * 60)
}
/// Prepara la firma de todo el documento, con los cambios que tenga sin guardar. El documento se queda como estaba.
pub fn prepara(doc: &Doc, p: &Pedido) -> Result<Firmando, String> {
    let cert = p.cadena.first().and_then(|c| Cert::lee(c)).ok_or("el certificado no se entiende")?;
    let cadena: Vec<Vec<u8>> = p.cadena.iter().filter_map(|c| Cert::lee(c).map(|c| c.todo.to_vec())).collect();
    let cabe = cadena.iter().map(|c| c.len()).sum::<usize>() + SITIO;
    let mut obra = Obra::nueva(doc);
    let [a, m, d, h, n, s] = fecha_de(p.hora + p.huso as i64 * 60);
    let huso = format!("{}{:02}'{:02}'", if p.huso < 0 { '-' } else { '+' }, p.huso.abs() / 60, p.huso.abs() % 60);
    const MUCHO: i64 = 9_999_999_999;
    let mut v = dic! {
        "Type": Obj::name("Sig"), "Filter": Obj::name("Adobe.PPKLite"), "SubFilter": Obj::name("ETSI.CAdES.detached"),
        "ByteRange": Obj::Array(Arc::new(vec![Obj::Int(0), Obj::Int(MUCHO), Obj::Int(MUCHO), Obj::Int(MUCHO)])),
        "Contents": Obj::Str(Arc::from(vec![0; cabe])),
        "M": texto(&format!("D:{a:04}{m:02}{d:02}{h:02}{n:02}{s:02}{huso}")), "Name": texto(&cert.nombre()),
    };
    for (k, t) in [("Reason", p.motivo), ("Location", p.lugar)] {
        if !t.is_empty() {
            v.set(k, texto(t));
        }
    }
    let v = obra.nuevo(Obj::Dict(Arc::new(v)));
    let Obj::Ref(numero, _) = v else { unreachable!() };
    let w = match p.campo {
        Some(w) => w,
        None => campo_de_firma(doc, &mut obra, p.sitio.map_or(0, |s| s.0), p.sitio.map(|s| s.1)).ok_or("en esa página no se puede firmar")?,
    };
    // el valor es del campo, que puede estar por encima del cuadro
    let (n, campo) = crate::formulario::campo_de(doc, w);
    if doc.at(&campo, "V").as_dict().is_some() {
        return Err("ahí ya hay una firma".into());
    }
    let mut campo = (*campo).clone();
    campo.set("V", v);
    obra.pon(n, Obj::Dict(Arc::new(campo)));
    let mut cuadro = doc.get(w).as_dict().ok_or("no hay dónde firmar")?.as_ref().clone();
    // que se imprima, y que no se pueda mover
    cuadro.set("F", Obj::Int(doc.at(&cuadro, "F").int().unwrap_or(0) & !2 | 132));
    let o = aspecto(doc, &mut obra, &cuadro, p);
    cuadro.set("AP", Obj::Dict(Arc::new(dic! { "N": o })));
    obra.pon(w, Obj::Dict(Arc::new(cuadro)));
    cambia_formulario(doc, &mut obra, |d| d.set("SigFlags", Obj::Int(3))).ok_or("el documento no tiene dónde apuntar la firma")?;
    obra.toca(TODAS);

    let mut cola = doc.cola(0);
    drop(obra);
    // dónde han quedado los huecos
    let desde = find(&cola, format!("\n{numero} 0 obj\n").as_bytes(), 0).or_else(|| cola.starts_with(format!("{numero} 0 obj\n").as_bytes()).then_some(0)).ok_or("no se encuentra el hueco")?;
    let rango = format!("[0 {MUCHO} {MUCHO} {MUCHO}]");
    let r = find(&cola, rango.as_bytes(), desde).ok_or("no se encuentra el hueco")?;
    let c = find(&cola, b"/Contents<", r).ok_or("no se encuentra el hueco")? + 9;
    let fin = c + 2 + cabe * 2;
    let largo = doc.largo();
    let bueno = format!("[0 {} {} {}]", largo + c, largo + fin, cola.len() - fin);
    cola[r..r + rango.len()].copy_from_slice(format!("{bueno:<w$}", w = rango.len()).as_bytes());
    let resumen = crate::crypt::sha256_de(&[doc.original(), &cola[..c], &cola[fin..]]);
    let atributos = cms::atributos(&resumen, &cert);
    Ok(Firmando { cola, hueco: (c + 1, cabe), cadena, atributos })
}
impl Firmando {
    /// Lo que hay que firmar, con SHA-256 y, si la clave es RSA, con el relleno de siempre (PKCS#1 v1.5).
    pub fn por_firmar(&self) -> &[u8] {
        &self.atributos
    }
    /// Su resumen, para quien firma resúmenes.
    pub fn resumen(&self) -> [u8; 32] {
        crate::crypt::sha256(&self.atributos)
    }
    /// ¿Es la clave de una curva? Entonces la firma son dos números.
    pub fn es_curva(&self) -> bool {
        Cert::lee(&self.cadena[0]).is_some_and(|c| c.es_curva())
    }
    /// Pone la firma y da lo que hay que escribir detrás del fichero original. Las de curva valen como las da Android, en ASN.1, y como
    /// las da Windows, con los dos números seguidos.
    pub fn acaba(mut self, firma: &[u8]) -> Result<Vec<u8>, String> {
        let cert = Cert::lee(&self.cadena[0]).ok_or("el certificado no se entiende")?;
        let mut firma = firma.to_vec();
        let es_asn1 = der::lee(&firma).is_some_and(|(d, r)| d.tag == der::SECUENCIA && r.is_empty() && d.hijos().count() == 2);
        if cert.es_curva() && !es_asn1 {
            let (r, s) = firma.split_at(firma.len() / 2);
            let n = |b: &[u8]| {
                let b = &b[b.iter().position(|x| *x != 0).unwrap_or(b.len())..];
                der::pon(der::ENTERO, &[if b.first().is_none_or(|x| *x > 127) { &[0] } else { &[] }, b])
            };
            firma = der::pon(der::SECUENCIA, &[&n(r), &n(s)]);
        }
        let alg = cms::algoritmo(&cert);
        let alg = der::lee(&alg).unwrap().0;
        if cert.comprueba(&alg, cert::Resumen::Sha256, &self.resumen(), &firma) == Some(false) {
            return Err("la firma no es de ese certificado".into());
        }
        let s = cms::cierra(&self.atributos, &firma, &cert, &self.cadena);
        let (c, cabe) = self.hueco;
        if s.len() > cabe {
            return Err("la firma no cabe".into());
        }
        let mut h = String::with_capacity(s.len() * 2);
        s.iter().for_each(|b| _ = write!(h, "{b:02X}"));
        self.cola[c..c + h.len()].copy_from_slice(h.as_bytes());
        Ok(self.cola)
    }
}

/// Lo que se ve de una firma: a la izquierda la hecha a mano, si la hay, y lo demás con letras.
fn aspecto(doc: &Doc, obra: &mut Obra, cuadro: &Dict, p: &Pedido) -> Obj {
    let vacio = |obra: &mut Obra| obra.nuevo(flujo(dic! { "Type": Obj::name("XObject"), "Subtype": Obj::name("Form"), "BBox": reales([0.0; 4]) }, String::new()));
    let pagina = p.sitio.map(|s| s.0).or_else(|| if let Obj::Ref(n, _) = cuadro.get("P") { doc.numero_de(*n) } else { None });
    let Some(s) = sobre(doc, pagina.unwrap_or(0)) else { return vacio(obra) };
    let Some(r) = doc.caja(cuadro, "Rect").map(|r| r.con(&s.a_pantalla)) else { return vacio(obra) };
    let (w, h) = (r.w() / s.escala, r.h() / s.escala);
    if w < 2.0 || h < 2.0 {
        return vacio(obra);
    }
    let mut c = String::new();
    let mut x = 0.0;
    let hay_letras = !p.letrero.trim().is_empty();
    if let Some((trazos, forma, e)) = p.mano {
        // media caja como mucho, sin deformarla
        let tope = if hay_letras { w * 0.45 } else { w };
        let forma = (forma as f64).clamp(0.05, 50.0);
        let (mw, mh) = if tope / forma <= h { (tope, tope / forma) } else { (h * forma, h) };
        let _ = writeln!(c, "q 1 0 0 1 {:.3} {:.3} cm\n{}Q", (tope - mw) / 2.0, (h - mh) / 2.0, rubrica(trazos, e, mw, mh));
        x = tope + 4.0;
    }
    let mut res = Obj::Dict(Default::default());
    if hay_letras {
        let e = Escritura::corriente(doc, obra, "Helvetica");
        let ancho = (w - x - 2.0).max(4.0);
        // crece con el recuadro, mientras no haya que partir ningún renglón más
        let (mut k, suyos) = (24.0f64, p.letrero.trim().lines().count());
        let mut v = parte(&e, p.letrero.trim(), ancho / k);
        while k > 2.0 && (k > 10.0 && v.len() > suyos || v.len() as f64 * k * 1.2 > h - 2.0 || v.iter().any(|r| e.ancho(r.trim_end()) * k > ancho)) {
            k -= 0.25;
            v = parte(&e, p.letrero.trim(), ancho / k);
        }
        let arriba = (h + v.len() as f64 * k * 1.2) / 2.0 - k * 0.9;
        let _ = writeln!(c, "BT 0.1 g /{} {k} Tf {} TL {:.3} {arriba:.3} Td", e.nombre, k * 1.2, x + 1.0);
        for r in v {
            e.pinta(&mut c, r.trim_end());
            c.push_str("T*\n");
        }
        c.push_str("ET\n");
        res = e.recursos();
    }
    let m = s.de_pie();
    let d = dic! {
        "Type": Obj::name("XObject"), "Subtype": Obj::name("Form"), "BBox": reales([0.0, 0.0, w, h]),
        "Matrix": reales([m.a, m.b, m.c, m.d, 0.0, 0.0]), "Resources": res,
    };
    obra.nuevo(flujo(d, c))
}

#[cfg(test)]
mod pruebas;
#[cfg(test)]
mod momentos {
    use super::*;
    #[test]
    fn fechas() {
        assert_eq!(momento(b"D:19700101010000+01'00'"), Some(0));
        assert_eq!(momento(b"D:20000229"), Some(951_782_400));
        assert_eq!(momento(b"20270102235959Z"), Some(1_798_934_399));
        assert_eq!(momento(b"D:ayer"), None);
        for s in [0, 951_782_400, 4_107_542_400, 1_798_934_399] {
            let [a, m, d, h, n, x] = fecha_de(s);
            assert_eq!(segundos(a, m, d, h, n, x), s);
        }
    }
}
