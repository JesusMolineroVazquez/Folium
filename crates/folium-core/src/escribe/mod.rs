//! Cambiar un documento y guardarlo.
//!
//! Lo que había en el fichero no se toca nunca: los objetos nuevos y los cambiados se escriben detrás, con otra tabla de referencias que
//! dice dónde están, como manda la norma para las actualizaciones. Así no se puede estropear el original, y lo que estuviera firmado
//! sigue firmado. Mientras no se guarda, los cambios están en memoria, por encima de lo que dice el fichero (`Doc::get` los mira antes),
//! y cada uno se puede deshacer.
use crate::crypt::{md5, Crypt, Method};
use crate::doc::Doc;
use crate::obj::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

mod cola;
pub(crate) use cola::escribe as en_bytes;

/// Cuando no se sabe qué páginas cambian, todas.
pub const TODAS: usize = usize::MAX;

/// Un objeto con su generación.
type Puesto = (u16, Obj);

/// Lo que cambia una orden: cada objeto, cómo estaba y cómo queda.
struct Paso {
    id: u64,
    v: Vec<(u32, Option<Puesto>, Option<Puesto>)>,
    paginas: Vec<usize>,
}
#[derive(Default)]
struct Estado {
    v: BTreeMap<u32, Puesto>,
    /// El primer número que no usaba el documento, y el primero que no usa nadie. Cero si aún no se ha mirado.
    nuevo: u32,
    libre: u32,
    /// Los del documento que se han cambiado alguna vez.
    tocados: BTreeSet<u32>,
    pasos: Vec<Paso>,
    /// Cuántos pasos están hechos; los demás se han deshecho.
    hechos: usize,
    ultimo: u64,
    /// El último paso que había al guardar.
    guardado: u64,
}
impl Estado {
    fn pon(&mut self, n: u32, o: Option<Puesto>) -> Option<Puesto> {
        if n < self.nuevo {
            self.tocados.insert(n);
        }
        match o {
            Some(o) => self.v.insert(n, o),
            None => self.v.remove(&n),
        }
    }
    fn paso(&self) -> u64 {
        self.hechos.checked_sub(1).map_or(0, |i| self.pasos[i].id)
    }
}
/// Los cambios de un documento.
#[derive(Default)]
pub(crate) struct Cambios {
    hay: AtomicBool,
    e: RwLock<Estado>,
    /// Las órdenes van de una en una.
    turno: Mutex<()>,
}
impl Cambios {
    /// El objeto `n`, si se ha cambiado.
    #[inline]
    pub(crate) fn mira(&self, n: u32) -> Option<Obj> {
        if !self.hay.load(Ordering::Relaxed) {
            return None;
        }
        self.e.read().unwrap().v.get(&n).map(|x| x.1.clone())
    }
}

/// Una orden a medias. Si no se llega a `acaba`, todo queda como estaba.
pub(crate) struct Obra<'a> {
    pub doc: &'a Doc,
    antes: Vec<(u32, Option<Puesto>)>,
    paginas: Vec<usize>,
    _turno: MutexGuard<'a, ()>,
}
impl<'a> Obra<'a> {
    pub fn nueva(doc: &'a Doc) -> Obra<'a> {
        let turno = doc.cambios.turno.lock().unwrap_or_else(|e| e.into_inner());
        let mut e = doc.cambios.e.write().unwrap();
        if e.libre == 0 {
            e.nuevo = doc.primer_libre();
            e.libre = e.nuevo;
        }
        drop(e);
        doc.cambios.hay.store(true, Ordering::Relaxed);
        Obra { doc, antes: vec![], paginas: vec![], _turno: turno }
    }
    fn cambia(&mut self, n: u32, o: Option<Puesto>) {
        let antes = self.doc.cambios.e.write().unwrap().pon(n, o);
        if self.antes.iter().all(|a| a.0 != n) {
            self.antes.push((n, antes));
        }
    }
    /// Cambia un objeto del documento, o uno de los nuevos.
    pub fn pon(&mut self, n: u32, o: Obj) {
        let g = self.doc.generacion(n);
        self.cambia(n, Some((g, o)));
    }
    /// Añade un objeto y da su referencia. Un número nunca se usa dos veces, que las cachés van por él.
    pub fn nuevo(&mut self, o: Obj) -> Obj {
        let n = {
            let mut e = self.doc.cambios.e.write().unwrap();
            e.libre += 1;
            e.libre - 1
        };
        let o = match o {
            Obj::Stream(s) => Obj::Stream(Arc::new(Stream { id: (n, 0), ..(*s).clone() })),
            o => o,
        };
        self.cambia(n, Some((0, o)));
        Obj::Ref(n, 0)
    }
    /// Quita un objeto al que ya no lleva nada. Los del documento se quedan donde están.
    pub fn quita(&mut self, o: &Obj) {
        if let Obj::Ref(n, _) = o {
            if *n >= self.doc.cambios.e.read().unwrap().nuevo {
                self.cambia(*n, None);
            }
        }
    }
    /// Apunta que una página se ve distinta.
    pub fn toca(&mut self, pagina: usize) {
        if !self.paginas.contains(&pagina) {
            self.paginas.push(pagina);
        }
    }
    /// Cambia la lista de anotaciones de una página. Nada si no es un objeto aparte, y entonces no se puede cambiar.
    pub fn anotaciones(&mut self, pagina: usize, f: impl FnOnce(&mut Vec<Obj>)) -> Option<()> {
        let p = self.doc.pagina(pagina).filter(|p| p.id != 0)?;
        let a = p.dict.get("Annots");
        let mut v = self.doc.resolve(a).as_array().map(|a| a.to_vec()).unwrap_or_default();
        f(&mut v);
        let v = Obj::Array(Arc::new(v));
        match a {
            Obj::Ref(n, _) if self.doc.get(*n).as_array().is_some() => self.pon(*n, v),
            _ => {
                let mut d = (*p.dict).clone();
                d.set("Annots", v);
                self.pon(p.id, Obj::Dict(Arc::new(d)));
            }
        }
        self.toca(pagina);
        Some(())
    }
    /// Da por hecha la orden y dice qué páginas cambian.
    pub fn acaba(mut self) -> Vec<usize> {
        let antes = std::mem::take(&mut self.antes);
        let paginas = std::mem::take(&mut self.paginas);
        let mut e = self.doc.cambios.e.write().unwrap();
        let v = antes.into_iter().map(|(n, a)| (n, a, e.v.get(&n).cloned())).collect();
        let n = e.hechos;
        e.pasos.truncate(n);
        e.ultimo += 1;
        let id = e.ultimo;
        e.pasos.push(Paso { id, v, paginas: paginas.clone() });
        e.hechos += 1;
        paginas
    }
}
impl Drop for Obra<'_> {
    fn drop(&mut self) {
        let mut e = self.doc.cambios.e.write().unwrap();
        for (n, o) in self.antes.drain(..).rev() {
            e.pon(n, o);
        }
    }
}

impl Doc {
    /// ¿Hay cambios que no están en el fichero?
    pub fn sin_guardar(&self) -> bool {
        let e = self.cambios.e.read().unwrap();
        e.paso() != e.guardado
    }
    /// Lo que hay ahora ya está en el fichero.
    pub fn guardado(&self) {
        let mut e = self.cambios.e.write().unwrap();
        e.guardado = e.paso();
    }
    pub fn puede_deshacer(&self) -> bool {
        self.cambios.e.read().unwrap().hechos > 0
    }
    pub fn puede_rehacer(&self) -> bool {
        let e = self.cambios.e.read().unwrap();
        e.hechos < e.pasos.len()
    }
    /// Deshace lo último y dice qué páginas cambian. Nada si no hay qué deshacer.
    pub fn deshace(&self) -> Option<Vec<usize>> {
        self.vuelve(true)
    }
    pub fn rehace(&self) -> Option<Vec<usize>> {
        self.vuelve(false)
    }
    fn vuelve(&self, atras: bool) -> Option<Vec<usize>> {
        let _turno = self.cambios.turno.lock().unwrap_or_else(|e| e.into_inner());
        let mut e = self.cambios.e.write().unwrap();
        let i = if atras { e.hechos.checked_sub(1)? } else { e.hechos };
        let p = e.pasos.get(i)?;
        let paginas = p.paginas.clone();
        let v: Vec<_> = p.v.iter().map(|(n, a, b)| (*n, if atras { a } else { b }.clone())).collect();
        for (n, o) in v {
            e.pon(n, o);
        }
        e.hechos = if atras { i } else { i + 1 };
        Some(paginas)
    }
}

/// Dieciséis bytes que no se pueden adivinar. El sistema da una clave al azar a cada tabla de la biblioteca de Rust, y de ahí salen.
pub(crate) fn azar() -> [u8; 16] {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let uno = || {
        let mut h = RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_nanos()));
        h.finish().to_le_bytes()
    };
    let mut r = [0; 16];
    r[..8].copy_from_slice(&uno());
    r[8..].copy_from_slice(&uno());
    r
}

/// Un diccionario escrito a mano.
macro_rules! dic {
    ($($k:literal: $v:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut d = $crate::obj::Dict::new();
        $(d.set($k, $v);)*
        d
    }};
}
pub(crate) use dic;

pub(crate) fn real(v: f64) -> Obj {
    let v = (v * 1000.0).round() / 1000.0;
    if v == v.trunc() && v.abs() < 1e9 { Obj::Int(v as i64) } else { Obj::Real(v) }
}
pub(crate) fn reales(v: impl IntoIterator<Item = f64>) -> Obj {
    Obj::Array(Arc::new(v.into_iter().map(real).collect()))
}
/// Un texto como los escribe PDF: con letras corrientes tal cual y, si no, en UTF-16.
pub(crate) fn texto(t: &str) -> Obj {
    let b = if t.bytes().all(|c| (32..127).contains(&c) || matches!(c, b'\n' | b'\r' | b'\t')) {
        t.as_bytes().to_vec()
    } else {
        [0xFE, 0xFF].into_iter().chain(t.encode_utf16().flat_map(u16::to_be_bytes)).collect()
    };
    Obj::Str(Arc::from(b))
}
/// Un contenido nuevo.
pub(crate) fn flujo(mut d: Dict, contenido: String) -> Obj {
    d.set("Length", Obj::Int(contenido.len() as i64));
    Obj::Stream(Arc::new(Stream { dict: Arc::new(d), raw: Raw::Mem(Arc::new(contenido.into_bytes())), id: (0, 0) }))
}
/// El año, el mes, el día, la hora, el minuto y el segundo de un momento, en segundos desde 1970 y en hora universal.
pub(crate) fn fecha_de(s: i64) -> [i64; 6] {
    let (dia, seg) = (s.div_euclid(86400), s.rem_euclid(86400));
    // los años empiezan en marzo: así el día que sobra va al final
    let z = dia + 719_468;
    let era = z.div_euclid(146_097);
    let d = z.rem_euclid(146_097);
    let a = (d - d / 1460 + d / 36524 - d / 146_096) / 365;
    let d = d - (365 * a + a / 4 - a / 100);
    let m = (5 * d + 2) / 153;
    let mes = if m < 10 { m + 3 } else { m - 9 };
    [a + era * 400 + (mes <= 2) as i64, mes, d - (153 * m + 2) / 5 + 1, seg / 3600, seg / 60 % 60, seg % 60]
}
pub(crate) fn ahora() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64)
}
/// Como escribe PDF las fechas.
pub(crate) fn fecha(s: i64) -> Obj {
    let [a, m, d, h, n, s] = fecha_de(s);
    texto(&format!("D:{a:04}{m:02}{d:02}{h:02}{n:02}{s:02}Z"))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn fechas() {
        assert_eq!(fecha_de(0), [1970, 1, 1, 0, 0, 0]);
        assert_eq!(fecha_de(951_782_400), [2000, 2, 29, 0, 0, 0]);
        assert_eq!(fecha_de(1_798_934_399), [2027, 1, 2, 23, 59, 59]);
        assert_eq!(fecha_de(4_107_542_400), [2100, 3, 1, 0, 0, 0]);
    }
    #[test]
    fn azares() {
        assert_ne!(azar(), azar());
    }
}
