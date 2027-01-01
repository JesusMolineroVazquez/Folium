//! Los contenidos enormes se interpretan en cadena: un hilo descomprime y corta en bloques, otros los trocean en órdenes con sus
//! operandos y el que interpreta las recibe ya hechas y en su sitio.
//!
//! Los bloques se cortan en un salto de línea sin mirar qué hay alrededor. Si resulta que era el medio de una cadena, de una lista o
//! de una imagen, el bloque dice hasta dónde vale, y desde ahí se sigue de otra manera.
use crate::doc::Doc;
use crate::filters::{self, flate};
use crate::obj::{Lexer, Obj, Stream, Tok};
use crate::path::{Path, CIERRA, CURVA, LINEA, MUEVE};
use std::collections::{BTreeMap, VecDeque};
use std::ops::Range;
use std::sync::{Arc, Condvar, Mutex};

const BLOQUE: usize = 256 << 10;
/// Con menos que esto, comprimido, no compensa.
const MINIMO: usize = 128 << 10;
const VENTANA: usize = 32 << 10;
/// Operandos seguidos sin operador: más, solo si es basura.
pub const OPERANDOS: usize = 4096;

pub enum Orden {
    /// Trozo de trazado que empieza por `m` o `re`: hasta dónde llega en las listas del bloque, el punto actual y el inicial.
    Traza { o: u32, p: u32, act: (f64, f64), ini: (f64, f64) },
    /// Un solo rectángulo que se rellena enseguida (`x y w h re f`).
    Rect { x: f64, y: f64, w: f64, h: f64, par: bool },
    /// Un objeto de texto con una sola cadena: el siguiente de `Hecho::letreros`.
    Letrero,
    /// Operador, y cuántos operandos lleva.
    Op { k: [u8; 4], n: u32 },
}

/// `BT /fuente cuerpo Tf a b c d e f Tm (cadena) Tj ET`, o con `x y Td`, o con `[(cadena)] TJ`. Hay páginas con un millón.
pub struct Letrero {
    /// Dónde están en el bloque.
    pub fuente: Range<usize>,
    pub cadena: Range<usize>,
    pub cuerpo: f64,
    pub sitio: Sitio,
}
pub enum Sitio {
    Tm([f64; 6]),
    Td(f64, f64),
}

/// Un bloque ya troceado.
#[derive(Default)]
pub struct Hecho {
    pub ordenes: Vec<Orden>,
    pub objs: Vec<Obj>,
    pub path: Path,
    pub letreros: Vec<Letrero>,
    /// Si el bloque no vale entero, desde qué byte hay que volver a leerlo.
    pub corte: Option<Corte>,
}
#[derive(Clone, Copy)]
pub struct Corte {
    pub en: usize,
    /// Puede que con el bloque siguiente ya valga.
    pub sigue: bool,
}

pub struct Bloque {
    d: Vec<u8>,
    de: usize,
    a: usize,
}
impl Bloque {
    pub fn datos(&self) -> &[u8] {
        &self.d[self.de..self.a]
    }
}

#[inline(always)]
fn empuja_rect([x, y, w, h]: [f64; 4], hi: &mut Hecho, traza: &mut Option<(usize, (f64, f64), (f64, f64))>) {
    let (ops, p) = (&mut hi.path.ops, &mut hi.path.p);
    let t = traza.get_or_insert((ops.len(), (0.0, 0.0), (0.0, 0.0)));
    if ops.len() > t.0 && ops.last() == Some(&MUEVE) {
        p.pop();
    } else {
        ops.push(MUEVE);
    }
    p.push((x, y));
    ops.extend_from_slice(&[LINEA, LINEA, LINEA, CIERRA]);
    p.extend_from_slice(&[(x + w, y), (x + w, y + h), (x, y + h)]);
    (t.1, t.2) = ((x, y), (x, y));
}

/// Lo que hay detrás de un `BT`, si es un letrero. Si no lo es, el lector no se sabe por dónde queda.
fn letrero(lx: &mut Lexer) -> Option<Letrero> {
    let d = lx.d;
    let tecla = |lx: &mut Lexer, k: &[u8]| matches!(lx.next(), Tok::Key(q) if q == k).then_some(());
    let numero = |t: Tok| match t {
        Tok::Int(i) => Some(i as f64),
        Tok::Real(r) => Some(r),
        _ => None,
    };
    lx.skip_ws();
    if d.get(lx.p) != Some(&b'/') {
        return None;
    }
    let de = lx.p + 1;
    lx.p = de + d[de..].iter().position(|c| !crate::obj::is_regular(*c) || *c == b'#')?;
    let fuente = de..lx.p;
    let cuerpo = numero(lx.next())?;
    tecla(lx, b"Tf")?;
    let (mut v, mut n) = ([0.0; 6], 0);
    let sitio = loop {
        match lx.next() {
            Tok::Key(b"Tm") if n == 6 => break Sitio::Tm(v),
            Tok::Key(b"Td") if n == 2 => break Sitio::Td(v[0], v[1]),
            t if n < 6 => v[n] = numero(t)?,
            _ => return None,
        }
        n += 1;
    };
    lx.skip_ws();
    let lista = d.get(lx.p) == Some(&b'[');
    if lista {
        lx.p += 1;
        lx.skip_ws();
    }
    if d.get(lx.p) != Some(&b'(') {
        return None;
    }
    // sin nada que haya que traducir
    let de = lx.p + 1;
    let a = de + d[de..].iter().position(|c| matches!(c, b')' | b'(' | b'\\' | b'\r'))?;
    if d[a] != b')' {
        return None;
    }
    lx.p = a + 1;
    if lista {
        matches!(lx.next(), Tok::ArrClose).then_some(())?;
    }
    tecla(lx, if lista { b"TJ" } else { b"Tj" })?;
    tecla(lx, b"ET")?;
    Some(Letrero { fuente, cadena: de..a, cuerpo, sitio })
}

pub fn trocea(d: &[u8]) -> Hecho {
    let mut h = Hecho::default();
    let mut lx = Lexer::new(d, 0);
    // el trazado que se está juntando: dónde empieza, el punto actual y el inicial
    let mut traza: Option<(usize, (f64, f64), (f64, f64))> = None;
    let mut rect_pend: Option<[f64; 4]> = None;
    // operandos que aún no son de nadie, y hasta dónde está todo en orden
    let (mut pend, mut bien) = (0usize, 0usize);
    macro_rules! cierra {
        () => {
            if let Some(rp) = rect_pend.take() {
                empuja_rect(rp, &mut h, &mut traza);
            }
            if let Some((_, act, ini)) = traza.take() {
                h.ordenes.push(Orden::Traza { o: h.path.ops.len() as u32, p: h.path.p.len() as u32, act, ini });
            }
        };
    }
    loop {
        let t = lx.next();
        match t {
            Tok::Eof => break,
            Tok::Int(i) => h.objs.push(Obj::Int(i)),
            Tok::Real(r) => h.objs.push(Obj::Real(r)),
            Tok::Key(b"BI") => {
                h.corte = Some(Corte { en: bien, sigue: false });
                break;
            }
            Tok::Key(b"BT") if h.objs.len() == pend => {
                cierra!();
                let p = lx.p;
                if let Some(l) = letrero(&mut lx) {
                    h.letreros.push(l);
                    h.ordenes.push(Orden::Letrero);
                } else {
                    lx.p = p;
                    h.ordenes.push(Orden::Op { k: *b"BT\0\0", n: 0 });
                }
                bien = lx.p;
            }
            Tok::Key(k) => {
                let n = h.objs.len() - pend;
                match k {
                    b"true" => h.objs.push(Obj::Bool(true)),
                    b"false" => h.objs.push(Obj::Bool(false)),
                    b"null" => h.objs.push(Obj::Null),
                    _ => {
                        if n == 0 {
                            if let Some(rp) = rect_pend.take() {
                                if matches!(k, b"f" | b"F" | b"f*") {
                                    h.ordenes.push(Orden::Rect { x: rp[0], y: rp[1], w: rp[2], h: rp[3], par: k == b"f*" });
                                    bien = lx.p;
                                    continue;
                                }
                                empuja_rect(rp, &mut h, &mut traza);
                            }
                        } else if let Some(rp) = rect_pend.take() {
                            empuja_rect(rp, &mut h, &mut traza);
                        }
                        if traza.is_none() && k == b"re" && n >= 4 {
                            let mut v = [0.0f64; 4];
                            let mut ok = true;
                            for (dst, o) in v.iter_mut().zip(&h.objs[h.objs.len() - 4..]) {
                                match o {
                                    Obj::Int(i) => *dst = *i as f64,
                                    Obj::Real(r) => *dst = *r,
                                    _ => {
                                        ok = false;
                                        break;
                                    }
                                }
                            }
                            if ok {
                                h.objs.truncate(pend);
                                rect_pend = Some(v);
                                bien = lx.p;
                                continue;
                            }
                        }
                        if !traza_con(k, &mut h, pend, &mut traza) {
                            cierra!();
                            let mut c = [0u8; 4];
                            if k.len() <= 4 {
                                c[..k.len()].copy_from_slice(k);
                            }
                            h.ordenes.push(Orden::Op { k: c, n: n as u32 });
                            pend = h.objs.len();
                        }
                        bien = lx.p;
                        continue;
                    }
                }
            }
            t @ (Tok::Str(_) | Tok::Name(_) | Tok::ArrOpen | Tok::DictOpen) => {
                let o = lx.object_from(t, 0);
                h.objs.push(o);
                if lx.p >= d.len() {
                    h.corte = Some(Corte { en: bien, sigue: true });
                    break;
                }
            }
            _ => {}
        }
        if h.objs.len() - pend > OPERANDOS {
            h.corte = Some(Corte { en: bien, sigue: false });
            break;
        }
    }
    if h.corte.is_some() {
        h.objs.truncate(pend);
    }
    cierra!();
    h
}

/// Si `k` es un operador de trazado con sus números y se puede hacer sin saber nada de lo anterior, lo añade.
#[inline(always)]
#[allow(clippy::type_complexity)]
fn traza_con(k: &[u8], h: &mut Hecho, pend: usize, traza: &mut Option<(usize, (f64, f64), (f64, f64))>) -> bool {
    let n = match k {
        b"m" | b"l" => 2,
        b"c" => 6,
        b"v" | b"y" | b"re" => 4,
        b"h" => 0,
        _ => return false,
    };
    if h.objs.len() - pend < n || (traza.is_none() && !matches!(k, b"m" | b"re")) {
        return false;
    }
    let mut v = [0.0f64; 6];
    let de = h.objs.len() - n;
    for (v, o) in v.iter_mut().zip(&h.objs[de..]) {
        match o {
            Obj::Int(i) => *v = *i as f64,
            Obj::Real(r) => *v = *r,
            _ => return false,
        }
    }
    h.objs.truncate(pend);
    let (ops, p) = (&mut h.path.ops, &mut h.path.p);
    let t = traza.get_or_insert((ops.len(), (0.0, 0.0), (0.0, 0.0)));
    // dos `m` seguidos: vale el último
    let mueve = |ops: &mut Vec<u8>, p: &mut Vec<(f64, f64)>, q| {
        if ops.len() > t.0 && ops.last() == Some(&MUEVE) {
            p.pop();
        } else {
            ops.push(MUEVE);
        }
        p.push(q);
    };
    let q = (v[0], v[1]);
    match k {
        b"m" => {
            mueve(ops, p, q);
            (t.1, t.2) = (q, q);
        }
        b"l" => {
            ops.push(LINEA);
            p.push(q);
            t.1 = q;
        }
        b"re" => {
            let (x, y, w, h) = (v[0], v[1], v[2], v[3]);
            mueve(ops, p, q);
            ops.extend_from_slice(&[LINEA, LINEA, LINEA, CIERRA]);
            p.extend_from_slice(&[(x + w, y), (x + w, y + h), (x, y + h)]);
            (t.1, t.2) = (q, q);
        }
        b"h" => {
            if ops.last() != Some(&CIERRA) {
                ops.push(CIERRA);
            }
            t.1 = t.2;
        }
        _ => {
            let c = match k {
                b"c" => [q, (v[2], v[3]), (v[4], v[5])],
                b"v" => [t.1, q, (v[2], v[3])],
                _ => [q, (v[2], v[3]), (v[2], v[3])],
            };
            ops.push(CURVA);
            p.extend_from_slice(&c);
            t.1 = c[2];
        }
    }
    true
}

/// ¿Compensa? Lo que ocupan los contenidos sin descomprimir.
pub fn compensa(doc: &Doc, v: &[Arc<Stream>]) -> bool {
    crate::freno::hilos() > 1 && v.iter().map(|s| doc.crudo(s).len()).sum::<usize>() >= MINIMO
}

/// Los contenidos seguidos, separados por un salto de línea y cortados en bloques. Para cuando `f` dice que no quiere más.
fn corta(doc: &Doc, v: &[Arc<Stream>], mut f: impl FnMut(Bloque) -> bool) {
    let mut cola: Vec<u8> = vec![];
    let mut total = 0;
    for s in v {
        let mut fs = doc.filtros(&s.dict);
        let raw = doc.descifrado(s, &mut fs);
        let simple = matches!(&fs[..], [(n, p)] if p.predictor < 2 && (&**n == b"FlateDecode" || &**n == b"Fl"));
        if raw.len() < 32 << 10 || !simple {
            drop(raw);
            let b = doc.stream(s);
            if cola.is_empty() && total == 0 {
                cola = b;
            } else {
                cola.extend_from_slice(&b);
            }
            cola.push(b'\n');
            if cola.len() >= BLOQUE {
                total += cola.len();
                let d = std::mem::take(&mut cola);
                // puede ser grande de una vez
                let mut de = 0;
                while de < d.len() {
                    let a = d.len().min(de + BLOQUE);
                    let a = d[a - 1..].iter().position(|c| *c == b'\n').map_or(d.len(), |i| a + i);
                    if !f(Bloque { d: d[de..a].to_vec(), de: 0, a: a - de }) {
                        return;
                    }
                    de = a;
                }
            }
            continue;
        }
        if !cola.is_empty() {
            total += cola.len();
            let a = cola.len();
            if !f(Bloque { d: std::mem::take(&mut cola), de: 0, a }) {
                return;
            }
        }
        let mut inf = flate::Inflater::new(&raw);
        let mut o: Vec<u8> = Vec::with_capacity(BLOQUE + 2048);
        // desde dónde está sin entregar, hasta dónde se ha buscado por dónde cortar, y cuánto ha salido de este contenido
        let (mut de, mut visto, mut sale) = (0, 0, 0);
        loop {
            let antes = o.len();
            let e = inf.sigue(&mut o, antes + (de + BLOQUE).saturating_sub(antes).max(BLOQUE / 4).min(filters::TOPE - sale));
            sale += o.len() - antes;
            if sale == 0 {
                // no se entiende: quizá sin cabecera
                o = doc.stream(s);
                break;
            }
            if e != flate::Estado::Sigue || sale >= filters::TOPE {
                break;
            }
            // también un comentario se acaba en el salto de línea
            let Some(i) = o[visto..].iter().rposition(|c| matches!(c, b'\n' | b'\r')) else {
                visto = o.len();
                continue;
            };
            let a = visto + i + 1;
            let resto = o.len() - a;
            let guarda = resto.max(VENTANA).min(o.len());
            let mut n = Vec::with_capacity(guarda + BLOQUE + 2048);
            n.extend_from_slice(&o[o.len() - guarda..]);
            total += a - de;
            if !f(Bloque { d: std::mem::replace(&mut o, n), de, a }) {
                return;
            }
            de = o.len() - resto;
            visto = o.len();
        }
        cola = if de == 0 { o } else { o.split_off(de) };
        cola.push(b'\n');
    }
    if !cola.is_empty() {
        let a = cola.len();
        f(Bloque { d: cola, de: 0, a });
    }
}

#[derive(Default)]
struct Estado {
    crudos: VecDeque<(usize, Bloque)>,
    hechos: BTreeMap<usize, (Bloque, Hecho)>,
    /// Cuántos se han entregado ya, y cuántos hay en total cuando se sabe.
    van: usize,
    total: Option<usize>,
    /// Ya no hacen falta más, o ya no hace falta trocearlos.
    basta: bool,
    enteros: bool,
}
pub struct Cinta {
    e: Mutex<Estado>,
    cv: Condvar,
    hilos: usize,
}
/// Si un hilo se cae, los demás no se quedan esperando.
struct Aviso<'a>(&'a Cinta);
impl Drop for Aviso<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.basta();
        }
    }
}
impl Cinta {
    /// Pone a trabajar los hilos y llama a `f`, que va pidiendo los bloques.
    pub fn con<R>(doc: &Doc, v: &[Arc<Stream>], f: impl FnOnce(&Cinta) -> R) -> R {
        let c = Cinta { e: Mutex::default(), cv: Condvar::new(), hilos: (crate::freno::hilos() - 1).clamp(1, 6) };
        std::thread::scope(|s| {
            s.spawn(|| {
                let _a = Aviso(&c);
                let mut n = 0;
                corta(doc, v, |b| {
                    let mut e = c.e.lock().unwrap();
                    while !e.basta && n >= e.van + 4 * c.hilos + 4 {
                        e = c.cv.wait(e).unwrap();
                    }
                    if e.basta {
                        return false;
                    }
                    e.crudos.push_back((n, b));
                    n += 1;
                    c.cv.notify_all();
                    true
                });
                c.e.lock().unwrap().total = Some(n);
                c.cv.notify_all();
            });
            for _ in 0..c.hilos {
                s.spawn(|| {
                    let _a = Aviso(&c);
                    c.trabaja();
                });
            }
            let _a = Aviso(&c);
            let r = f(&c);
            c.basta();
            r
        })
    }
    fn basta(&self) {
        if let Ok(mut e) = self.e.lock() {
            e.basta = true;
        }
        self.cv.notify_all();
    }
    fn trabaja(&self) {
        let mut e = self.e.lock().unwrap();
        loop {
            if e.basta {
                return;
            }
            let Some((n, b)) = e.crudos.pop_front() else {
                if e.total.is_some() {
                    return;
                }
                e = self.cv.wait(e).unwrap();
                continue;
            };
            let enteros = e.enteros;
            drop(e);
            let h = if enteros { Hecho::default() } else { trocea(b.datos()) };
            e = self.e.lock().unwrap();
            e.hechos.insert(n, (b, h));
            self.cv.notify_all();
        }
    }
    /// El bloque que toca, ya troceado.
    pub fn toma(&self) -> Option<(Bloque, Hecho)> {
        let mut e = self.e.lock().unwrap();
        loop {
            let van = e.van;
            if let Some(b) = e.hechos.remove(&van) {
                e.van += 1;
                self.cv.notify_all();
                return Some(b);
            }
            if e.basta || e.total.is_some_and(|t| van >= t) {
                return None;
            }
            e = self.cv.wait(e).unwrap();
        }
    }
    /// Todo lo que queda, sin trocear, detrás de `d`.
    pub fn resto(&self, mut d: Vec<u8>) -> Vec<u8> {
        self.e.lock().unwrap().enteros = true;
        while let Some((b, _)) = self.toma() {
            d.extend_from_slice(b.datos());
        }
        d
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn junta_los_trazados() {
        let h = trocea(b"1 0 0 RG 9 9 m 0 0 m 1 0 l 2 3 4 5 v h 1 1 2 2 re S 7");
        assert!(h.corte.is_none());
        assert_eq!(h.path.ops, [MUEVE, LINEA, CURVA, CIERRA, MUEVE, LINEA, LINEA, LINEA, CIERRA]);
        assert_eq!(h.path.p[..5], [(0.0, 0.0), (1.0, 0.0), (1.0, 0.0), (2.0, 3.0), (4.0, 5.0)]);
        assert!(matches!(h.ordenes[..], [Orden::Op { n: 3, .. }, Orden::Traza { o: 9, p: 9, act: (1.0, 1.0), ini: (1.0, 1.0) }, Orden::Op { n: 0, .. }]));
        // el 7 es del bloque siguiente
        assert_eq!(h.objs.len(), 4);
    }
    #[test]
    fn avisa_de_lo_que_queda_a_medias() {
        let h = trocea(b"0 g\n(hola\n");
        let c = h.corte.unwrap();
        assert_eq!((c.en, c.sigue, h.ordenes.len(), h.objs.len()), (3, true, 1, 1));
        let h = trocea(b"q\nBI /W 1 ID x EI Q\n");
        let c = h.corte.unwrap();
        assert_eq!((c.en, c.sigue, h.ordenes.len()), (1, false, 1));
        // una línea sin su `m`: que lo resuelva quien sepa qué había antes
        assert!(matches!(trocea(b"1 2 l\n").ordenes[..], [Orden::Op { n: 2, .. }]));
    }
    #[test]
    fn saca_los_letreros() {
        let d = b"BT /F1 9. Tf 1 0 0 1 20 30 Tm (ab c) Tj ET BT/F1 9 Tf 2 3 Td [(x) ]TJ\nET 0 g";
        let h = trocea(d);
        assert!(matches!(h.ordenes[..], [Orden::Letrero, Orden::Letrero, Orden::Op { n: 1, .. }]));
        let [a, b] = &h.letreros[..] else { panic!() };
        assert_eq!((&d[a.fuente.clone()], &d[a.cadena.clone()], a.cuerpo), (&b"F1"[..], &b"ab c"[..], 9.0));
        assert!(matches!(a.sitio, Sitio::Tm([1.0, 0.0, 0.0, 1.0, 20.0, 30.0])) && matches!(b.sitio, Sitio::Td(2.0, 3.0)));
        // los que llevan algo más, como siempre
        for d in ["BT /F1 9 Tf 1 0 0 1 20 30 Tm (a\\)b) Tj ET", "BT /F1 9 Tf 2 3 Td (a) Tj (b) Tj ET", "BT 1 Tr /F1 9 Tf 2 3 Td (a) Tj ET", "BT /F1 9 Tf 2 3 Td [(a) 20 (b)] TJ ET"] {
            let h = trocea(d.as_bytes());
            assert!(h.letreros.is_empty() && h.ordenes.len() >= 5, "{d}");
        }
    }
}
