//! El sobre en que va una firma (CMS): quién firma, qué dice haber firmado y con qué certificados.
use super::cert::{oid, Cert, Resumen};
use super::der::*;
use super::Estado;

pub struct Sobre {
    pub estado: Estado,
    /// El certificado de quien firma y, detrás, los de quienes se lo dieron, hasta donde lleguen los que vienen.
    pub cadena: Vec<Vec<u8>>,
    /// La hora que dice quien firma.
    pub hora: Option<i64>,
    /// La de un tercero que da fe, si vale.
    pub sello: Option<i64>,
    /// Lo que lleva dentro, si lo lleva.
    dentro: Option<Vec<u8>>,
}

/// Mira la firma `c` de los bytes de `partes`. Nada si no hay quien la entienda.
pub fn mira(c: &[u8], partes: &[&[u8]], sello_suelto: bool) -> Option<Sobre> {
    abre(c, partes, if sello_suelto { 2 } else { 1 })
}
/// `clase`: 0, un sello que va en otra firma; 1, una firma; 2, un sello del documento.
fn abre(c: &[u8], partes: &[&[u8]], clase: u8) -> Option<Sobre> {
    let c = lee(c)?.0;
    if c.hijo(0)?.c != oid::FIRMADOS {
        return None;
    }
    let s = c.hijo(1)?.dentro()?;
    let mut v = s.hijos().skip(2);
    let contenido = v.next()?;
    let dentro = contenido.hijo(1).and_then(|d| d.dentro()).map(|d| d.bytes());
    let mut certs = vec![];
    let mut quien = None;
    for d in v {
        match d.tag {
            0xA0 => certs.extend(d.hijos().filter(|c| c.tag == SECUENCIA).filter_map(|c| Cert::lee(c.todo))),
            CONJUNTO => quien = d.hijo(0),
            _ => {}
        }
    }
    let mut v = quien?.hijos().skip(1).peekable();
    let sid = v.next()?;
    let r = v.next()?;
    let atributos = v.next_if(|d| d.tag == 0xA0);
    let alg = v.next()?;
    let firma = v.next()?.bytes();
    let sueltos = v.next();

    let suyo = certs.iter().find(|c| {
        if sid.tag == SECUENCIA {
            sid.hijo(0).is_some_and(|e| e.todo == c.emisor.todo) && sid.hijo(1).is_some_and(|n| n.c == c.serie.c)
        } else {
            c.id.is_some_and(|i| i == sid.bytes())
        }
    });
    let mut cadena = vec![];
    let mut ultimo = suyo;
    while let Some(c) = ultimo.filter(|_| cadena.len() < 10) {
        cadena.push(c.todo.to_vec());
        ultimo = certs.iter().find(|d| d.sujeto.todo == c.emisor.todo && !cadena.iter().any(|x| x == d.todo));
    }
    let un = |a: &Option<Dato>, o: &[u8]| a.and_then(|a| a.hijos().find(|a| a.hijo(0).is_some_and(|x| x.c == o))?.hijo(1)?.hijo(0).map(|d| d.todo.to_vec()));
    let hora = un(&atributos, oid::HORA).and_then(|d| momento(&lee(&d)?.0));
    let mut sobre = Sobre { estado: Estado::NoSeSabe, cadena, hora, sello: None, dentro };
    let (Some(r), Some(suyo)) = (r.hijo(0).and_then(|o| Resumen::de_oid(o.c)), suyo) else { return Some(sobre) };

    // lo que se resumió: los bytes del documento o, si la firma lleva algo dentro, eso, que a su vez dice el resumen de los bytes
    let (resumen, llevado) = match (&sobre.dentro, clase) {
        (Some(d), 1) => (r.de(&[d]), *d == Resumen::Sha1.de(partes)),
        (Some(d), _) => (r.de(&[d]), sellado(d, partes).is_some()),
        (None, 1) => (r.de(partes), true),
        (None, _) => return None,
    };
    let bien = match atributos {
        Some(a) => {
            let dice = un(&Some(a), oid::RESUMEN).and_then(|d| lee(&d).map(|d| d.0.bytes()));
            // y que el certificado sea el que dijo usar
            let cert = un(&Some(a), oid::CERTIFICADO_V2).is_none_or(|d| certificado_v2(&d, suyo.todo) != Some(false));
            let mut t = a.todo.to_vec();
            t[0] = CONJUNTO;
            let firmado = r.de(&[&t]);
            if dice.as_ref() != Some(&resumen) || !cert { Some(false) } else { suyo.comprueba(&alg, r, &firmado, &firma) }
        }
        None => suyo.comprueba(&alg, r, &resumen, &firma),
    };
    sobre.estado = match bien {
        Some(true) if llevado => Estado::Intacta,
        Some(_) => Estado::Alterada,
        None => Estado::NoSeSabe,
    };
    sobre.sello = match clase {
        1 => un(&sueltos, oid::SELLO).and_then(|s| abre(&s, &[&firma], 0)).filter(|s| s.estado == Estado::Intacta).and_then(|s| s.sello),
        _ => sobre.dentro.as_ref().and_then(|d| sellado(d, partes)),
    };
    Some(sobre)
}
/// La hora de un sello, si es de esos bytes.
fn sellado(d: &[u8], partes: &[&[u8]]) -> Option<i64> {
    let d = lee(d)?.0;
    let h = d.hijo(2)?;
    let r = Resumen::de_oid(h.hijo(0)?.hijo(0)?.c)?;
    if h.hijo(1)?.c != r.de(partes) {
        return None;
    }
    momento(&d.hijo(4)?)
}
fn certificado_v2(d: &[u8], cert: &[u8]) -> Option<bool> {
    let c = lee(d)?.0.hijo(0)?.hijo(0)?;
    let a = c.hijo(0)?;
    let (r, h) = if a.tag == SECUENCIA { (Resumen::de_oid(a.hijo(0)?.c)?, c.hijo(1)?) } else { (Resumen::Sha256, a) };
    Some(h.c == r.de(&[cert]))
}

/// Lo que de verdad se firma: el resumen del documento y el certificado con que se hace, en un conjunto.
pub fn atributos(resumen: &[u8], cert: &Cert) -> Vec<u8> {
    let uno = |o: &[u8], v: &[u8]| pon(SECUENCIA, &[&pon(OID, &[o]), &pon(CONJUNTO, &[v])]);
    let emisor = pon(SECUENCIA, &[&pon(0xA4, &[cert.emisor.todo])]);
    let id = pon(SECUENCIA, &[&pon(BYTES, &[&Resumen::Sha256.de(&[cert.todo])]), &pon(SECUENCIA, &[&emisor, cert.serie.todo])]);
    conjunto(
        CONJUNTO,
        vec![
            uno(oid::QUE_ES, &pon(OID, &[oid::DATOS])),
            uno(oid::RESUMEN, &pon(BYTES, &[resumen])),
            uno(oid::CERTIFICADO_V2, &pon(SECUENCIA, &[&pon(SECUENCIA, &[&id])])),
        ],
    )
}
/// Cómo se firma con la clave de un certificado: siempre con SHA-256.
pub fn algoritmo(cert: &Cert) -> Vec<u8> {
    if cert.es_curva() {
        pon(SECUENCIA, &[&pon(OID, &[oid::ECDSA_SHA256])])
    } else {
        pon(SECUENCIA, &[&pon(OID, &[oid::RSA_SHA256]), &pon(NULO, &[])])
    }
}
/// El sobre entero, para meterlo en el documento.
pub fn cierra(atributos: &[u8], firma: &[u8], cert: &Cert, cadena: &[Vec<u8>]) -> Vec<u8> {
    let resumen = pon(SECUENCIA, &[&pon(OID, &[oid::SHA256]), &pon(NULO, &[])]);
    let mut a = atributos.to_vec();
    a[0] = 0xA0;
    let quien = pon(
        SECUENCIA,
        &[&pon(ENTERO, &[&[1]]), &pon(SECUENCIA, &[cert.emisor.todo, cert.serie.todo]), &resumen, &a, &algoritmo(cert), &pon(BYTES, &[firma])],
    );
    let s = pon(
        SECUENCIA,
        &[
            &pon(ENTERO, &[&[1]]),
            &pon(CONJUNTO, &[&resumen]),
            &pon(SECUENCIA, &[&pon(OID, &[oid::DATOS])]),
            &conjunto(0xA0, cadena.to_vec()),
            &pon(CONJUNTO, &[&quien]),
        ],
    );
    pon(SECUENCIA, &[&pon(OID, &[oid::FIRMADOS]), &pon(0xA0, &[&s])])
}
