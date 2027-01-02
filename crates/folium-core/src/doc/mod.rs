//! El documento: tablas de referencias, objetos, páginas y reparación de ficheros rotos.
use crate::crypt::Crypt;
use crate::data::Data;
use crate::geom::{M, Rect};
use crate::obj::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, RwLock};

pub(crate) mod paginas;
mod reparar;
mod streams;
mod xref;

use paginas::Paginas;
pub(crate) use paginas::Pagina;
use xref::{Ent, Xref};

struct ObjStm {
    d: Vec<u8>,
    dir: Vec<(u32, u32)>,
    /// Los que ocupan demasiado no se guardan: solo sus objetos, ya leídos.
    leidos: HashMap<u32, Obj>,
}
/// Cuántos objetos leídos se recuerdan.
const OBJETOS: usize = 1 << 17;
const STM_GRANDE: usize = 8 << 20;

/// Por qué no se puede abrir un documento.
#[derive(Clone, Debug, PartialEq)]
pub enum Fallo {
    /// Hace falta una contraseña, o la dada no vale.
    Clave,
    Otro(String),
}
impl std::fmt::Display for Fallo {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Fallo::Clave => f.write_str("hace falta una contraseña, o la dada no vale"),
            Fallo::Otro(e) => f.write_str(e),
        }
    }
}

pub struct Doc {
    data: Data,
    base: usize,
    xref: RwLock<Xref>,
    cache: RwLock<crate::rapido::Mapa<u32, Obj>>,
    stms: Mutex<HashMap<u32, Arc<ObjStm>>>,
    crypt: Option<Crypt>,
    trailer: Dict,
    paginas: std::sync::OnceLock<Paginas>,
    reparado: std::sync::atomic::AtomicBool,
    /// Cuántos objetos se han buscado por todo el fichero.
    rescates: std::sync::atomic::AtomicUsize,
    /// Dónde hay un `endstream`, si ha hecho falta buscarlos.
    finales: std::sync::OnceLock<Vec<usize>>,
    /// Qué número de página tiene cada objeto, y los sitios con nombre: solo si se sigue un enlace.
    numeros: std::sync::OnceLock<HashMap<u32, u32>>,
    nombres: std::sync::OnceLock<crate::indice::Nombres>,
    /// Datos derivados (fuentes, imágenes, forms compilados...) que se guardan con el documento.
    pub(crate) cachés: crate::cache::Caches,
    /// Lo que se ha cambiado y aún no está en el fichero.
    pub(crate) cambios: crate::escribe::Cambios,
    /// Las capas que se han encendido o apagado, y cómo están.
    pub(crate) a_mano: RwLock<HashMap<u32, bool>>,
}

thread_local! {
    static EN_CURSO: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

impl Doc {
    pub fn open(data: Data, pass: &[u8]) -> Result<Doc, Fallo> {
        Doc::abre_con(data, pass, None)
    }
    /// El mismo documento cuando solo tenía sus primeros `n` bytes: lo que había antes de las últimas veces que se guardó.
    pub(crate) fn recorta(&self, n: usize) -> Option<Doc> {
        Doc::abre_con(Data::Vec(self.data.get(..n)?.to_vec()), b"", self.crypt.as_ref()).ok()
    }
    /// `hecho`: cómo se descifra, si ya se sabe.
    fn abre_con(data: Data, pass: &[u8], hecho: Option<&Crypt>) -> Result<Doc, Fallo> {
        let base = find(&data[..data.len().min(4096)], b"%PDF-", 0).unwrap_or(0);
        let mut doc = Doc {
            data,
            base,
            xref: Default::default(),
            cache: Default::default(),
            stms: Default::default(),
            crypt: None,
            trailer: Dict::new(),
            paginas: Default::default(),
            reparado: false.into(),
            rescates: 0.into(),
            finales: Default::default(),
            numeros: Default::default(),
            nombres: Default::default(),
            cachés: Default::default(),
            cambios: Default::default(),
            a_mano: Default::default(),
        };
        let mut bien = false;
        if let Some(t) = doc.leer_xref() {
            doc.trailer = t;
            doc.preparar_cifrado(pass, hecho)?;
            bien = doc.raiz_vale();
        }
        if !bien {
            doc.reparar();
            doc.preparar_cifrado(pass, hecho)?;
            if !doc.raiz_vale() {
                doc.buscar_raiz();
            }
            if !doc.raiz_vale() && doc.sueltas().is_empty() {
                return Err(Fallo::Otro("no es un PDF, o está demasiado dañado".into()));
            }
        }
        Ok(doc)
    }

    fn d(&self) -> &[u8] {
        &self.data[self.base..]
    }

    fn preparar_cifrado(&mut self, pass: &[u8], hecho: Option<&Crypt>) -> Result<(), Fallo> {
        self.crypt = None;
        let e = self.resolve(self.trailer.get("Encrypt"));
        let Some(enc) = e.as_dict() else { return Ok(()) };
        if let Some(c) = hecho {
            self.cache.write().unwrap().clear();
            self.stms.lock().unwrap().clear();
            self.crypt = Some(c.clone());
            return Ok(());
        }
        // sus valores pueden ser indirectos
        fn hondo(doc: &Doc, d: &Dict, prof: u32) -> Dict {
            let mut o = Dict::new();
            for (k, v) in d.iter().take(100) {
                // de diccionarios solo hacen falta los filtros de /CF
                let v = match doc.resolve(v) {
                    Obj::Dict(e) if prof == 1 || prof == 0 && &**k == b"CF" => Obj::Dict(Arc::new(hondo(doc, &e, prof + 1))),
                    Obj::Dict(_) | Obj::Array(_) => continue,
                    v => v,
                };
                o.set(&String::from_utf8_lossy(k), v);
            }
            o
        }
        let enc2 = hondo(self, enc, 0);
        if !enc2.get("Filter").is_null() && !enc2.get("Filter").is_name("Standard") {
            return Err(Fallo::Otro("cifrado no estándar".into()));
        }
        let id = self.resolve(self.trailer.get("ID"));
        let id0 = id.as_array().and_then(|a| a.first().map(|o| self.resolve(o)));
        let id0 = id0.as_ref().and_then(|o| o.as_str()).unwrap_or(&[]).to_vec();
        let c = Crypt::new(&enc2, &id0, pass)?;
        self.cache.write().unwrap().clear();
        self.stms.lock().unwrap().clear();
        self.crypt = Some(c);
        Ok(())
    }

    fn raiz_vale(&self) -> bool {
        let r = self.resolve(self.trailer.get("Root"));
        let Some(r) = r.as_dict() else { return false };
        let p = self.resolve(r.get("Pages"));
        p.as_dict().is_some_and(|p| p.has("Kids") || p.has("Count") || p.get("Type").is_name("Page")) && self.primera_vale()
    }
    /// Que la primera página se pueda leer: si no, la tabla apunta a otro sitio.
    fn primera_vale(&self) -> bool {
        let r = self.resolve(self.trailer.get("Root"));
        let mut n = r.as_dict().map(|r| self.resolve(r.get("Pages"))).unwrap_or_default();
        for _ in 0..64 {
            let Some(d) = n.as_dict().cloned() else { return false };
            let k = self.resolve(d.get("Kids"));
            match k.as_array() {
                Some(k) if !k.is_empty() => {
                    let hijo = k.iter().map(|o| self.resolve(o)).find(|o| o.as_dict().is_some());
                    match hijo {
                        Some(h) => n = h,
                        None => return false,
                    }
                }
                _ => return true,
            }
        }
        true
    }

    // ---- objetos ----

    /// El cuerpo de un objeto, justo después de `obj`.
    fn objeto_en(&self, lx: &mut Lexer, id: (u32, u16), descifra: bool) -> Obj {
        let o = lx.object();
        let Obj::Dict(dic) = o else {
            return match &self.crypt {
                Some(c) if descifra => c.descifra_obj(id, o),
                _ => o,
            };
        };
        lx.skip_ws();
        let d = lx.d;
        let mut o = Obj::Dict(dic.clone());
        if d[lx.p..].starts_with(b"stream") {
            let mut s0 = lx.p + 6;
            while s0 < d.len() && d[s0] == b' ' {
                s0 += 1;
            }
            if d[s0..].starts_with(b"\r\n") {
                s0 += 2;
            } else if s0 < d.len() && (d[s0] == b'\n' || d[s0] == b'\r') {
                s0 += 1;
            }
            let largo = self.resolve(dic.get("Length")).int().unwrap_or(-1);
            let mut n = None;
            if largo >= 0 && (largo as u64) <= (d.len() - s0) as u64 {
                let e = s0 + largo as usize;
                let mut q = e;
                while q < d.len() && is_space(d[q]) && q < e + 8 {
                    q += 1;
                }
                if d[q..].starts_with(b"endstream") || d[q..].starts_with(b"endobj") {
                    n = Some(largo as usize);
                }
            }
            let n = n.unwrap_or_else(|| {
                let e = self.endstream(s0).or_else(|| find(d, b"endobj", s0)).unwrap_or(d.len());
                let mut e = e;
                if e > s0 && d[e - 1] == b'\n' {
                    e -= 1;
                }
                if e > s0 && d[e - 1] == b'\r' {
                    e -= 1;
                }
                e - s0
            });
            o = Obj::Stream(Arc::new(Stream { dict: dic, raw: Raw::File(self.base + s0, n), id }));
        }
        match &self.crypt {
            Some(c) if descifra => c.descifra_obj(id, o),
            _ => o,
        }
    }

    pub(crate) fn get(&self, n: u32) -> Obj {
        if let Some(o) = self.cambios.mira(n) {
            return o;
        }
        if let Some(o) = self.cache.read().unwrap().get(&n) {
            return o.clone();
        }
        // una referencia que se pide a sí misma mientras se lee
        let ciclo = EN_CURSO.with(|e| {
            let mut e = e.borrow_mut();
            if e.contains(&n) || e.len() > 64 {
                true
            } else {
                e.push(n);
                false
            }
        });
        if ciclo {
            return Obj::Null;
        }
        let o = self.cargar(n);
        EN_CURSO.with(|e| e.borrow_mut().pop());
        let mut c = self.cache.write().unwrap();
        // con documentos de millones de objetos se empieza de nuevo: quien use uno lo conserva
        if c.len() >= OBJETOS {
            c.clear();
        }
        c.insert(n, o.clone());
        o
    }

    fn cargar(&self, n: u32) -> Obj {
        let e = self.xref.read().unwrap().get(n);
        match e {
            Ent::Nada | Ent::Libre => Obj::Null,
            Ent::Off(off, _) => {
                let d = self.d();
                if off as usize >= d.len() {
                    return self.rescate(n);
                }
                let mut lx = Lexer::new(d, off as usize);
                if let (Tok::Int(a), Tok::Int(g), Tok::Key(k)) = (lx.next(), lx.next(), lx.next()) {
                    if a == n as i64 && k.starts_with(b"obj") {
                        lx.p -= k.len() - 3;
                        // lo que cifra el propio /Encrypt no va cifrado
                        let cif = !matches!(self.trailer.get("Encrypt"), Obj::Ref(m, _) if *m == n);
                        return self.objeto_en(&mut lx, (n, g as u16), cif);
                    }
                }
                self.rescate(n)
            }
            Ent::En(s, i) => {
                let Some(st) = self.objstm(s) else { return Obj::Null };
                if st.d.is_empty() {
                    return st.leidos.get(&n).cloned().unwrap_or_default();
                }
                let k = match st.dir.get(i as usize) {
                    Some(e) if e.0 == n => Some(e.1),
                    _ => st.dir.iter().find(|e| e.0 == n).map(|e| e.1),
                };
                let Some(off) = k else { return Obj::Null };
                Lexer::new(&st.d, off as usize).object()
            }
        }
    }

    fn objstm(&self, n: u32) -> Option<Arc<ObjStm>> {
        if let Some(s) = self.stms.lock().unwrap().get(&n) {
            return Some(s.clone());
        }
        // un object stream no puede estar dentro de otro
        if let Ent::En(..) = self.xref.read().unwrap().get(n) {
            return None;
        }
        let o = self.get(n);
        let s = o.as_stream()?;
        let cuantos = self.resolve(s.dict.get("N")).int().unwrap_or(0).max(0) as usize;
        let first = self.resolve(s.dict.get("First")).int().unwrap_or(0).max(0) as usize;
        let indice = |d: &[u8]| {
            let mut dir = Vec::with_capacity(cuantos.min(d.len() / 2 + 1));
            let mut lx = Lexer::new(d, 0);
            for _ in 0..cuantos {
                let (Tok::Int(a), Tok::Int(b)) = (lx.next(), lx.next()) else { break };
                dir.push((a as u32, (first as u64 + b.max(0) as u64).min(u32::MAX as u64) as u32));
            }
            dir
        };
        // si detrás del último objeto solo hay relleno, no se descomprime
        let d = self.stream_hasta(s, |d| {
            let sigue = d.len() * 4;
            let u = indice(d).iter().map(|e| e.1).max().unwrap_or(0) as usize;
            if d.len() < 1 << 20 || first > d.len() || u >= d.len() {
                return sigue;
            }
            let mut lx = Lexer::new(d, u);
            lx.object();
            if lx.lleno || lx.p + 64 < d.len() { 0 } else { sigue }
        });
        let dir = indice(&d);
        let mut leidos = HashMap::new();
        let mut d = d;
        if d.len() > STM_GRANDE {
            for (n, p) in &dir {
                leidos.entry(*n).or_insert_with(|| Lexer::new(&d, *p as usize).object());
            }
            d = vec![];
        }
        let st = Arc::new(ObjStm { d, dir, leidos });
        self.stms.lock().unwrap().insert(n, st.clone());
        Some(st)
    }

    // ---- lo que hace falta para escribir ----

    /// El fichero tal como se abrió.
    pub(crate) fn original(&self) -> &[u8] {
        &self.data
    }
    /// Lo que hay antes de `%PDF-`: los sitios se cuentan desde ahí.
    pub(crate) fn base(&self) -> usize {
        self.base
    }
    pub(crate) fn trailer(&self) -> &Dict {
        &self.trailer
    }
    pub(crate) fn cifrado(&self) -> Option<&Crypt> {
        self.crypt.as_ref()
    }
    pub(crate) fn generacion(&self, n: u32) -> u16 {
        if let Ent::Off(_, g) = self.xref.read().unwrap().get(n) { g } else { 0 }
    }
    /// El primer número que no es de ningún objeto, ni de ninguno al que se llame aunque no esté.
    pub(crate) fn primer_libre(&self) -> u32 {
        let n = self.xref.read().unwrap().todos().filter(|e| e.1 != Ent::Nada).map(|e| e.0).max().unwrap_or(0).saturating_add(1);
        // el tamaño que dice tener puede ser un disparate
        let dice = self.trailer.get("Size").int().and_then(|s| u32::try_from(s).ok()).filter(|s| *s < n.saturating_add(1 << 20));
        n.max(dice.unwrap_or(0))
    }
    /// Dónde está cada objeto: en qué sitio y con qué generación o, si está dentro de otro, en cuál y qué lugar ocupa.
    pub(crate) fn cada_sitio(&self, mut f: impl FnMut(u32, Result<(u64, u16), (u32, u32)>)) {
        for (n, e) in self.xref.read().unwrap().todos() {
            match e {
                Ent::Off(p, g) => f(n, Ok((p, g))),
                Ent::En(s, i) => f(n, Err((s, i))),
                Ent::Nada | Ent::Libre => {}
            }
        }
    }
    /// Lo que hay que repetir en el final del fichero y, si sus tablas valen, si la última es un objeto y dónde empieza.
    pub(crate) fn final_del_fichero(&self) -> (Dict, Option<(bool, u64)>) {
        let mut t = Dict::new();
        for k in ["Root", "Info", "ID", "Encrypt"] {
            if self.trailer.has(k) {
                t.set(k, self.trailer.get(k).clone());
            }
        }
        if self.reparado.load(std::sync::atomic::Ordering::Relaxed) {
            return (t, None);
        }
        let d = self.d();
        let sitio = || {
            let cola = d.len().saturating_sub(4096);
            let Tok::Int(p) = Lexer::new(d, cola + rfind(&d[cola..], b"startxref")? + 9).next() else { return None };
            let mut lx = Lexer::new(d, usize::try_from(p).ok()?.min(d.len()));
            lx.skip_ws();
            Some((!d[lx.p..].starts_with(b"xref"), p as u64))
        };
        (t, sitio())
    }

    /// Sigue las referencias hasta llegar a un objeto de verdad.
    pub(crate) fn resolve(&self, o: &Obj) -> Obj {
        let mut o = o.clone();
        for _ in 0..32 {
            match o {
                Obj::Ref(n, _) => o = self.get(n),
                _ => return o,
            }
        }
        Obj::Null
    }
    pub(crate) fn at(&self, d: &Dict, k: &str) -> Obj {
        self.resolve(d.get(k))
    }
    /// La primera de dos claves (la larga y la abreviada).
    pub(crate) fn at2(&self, d: &Dict, k: &str, k2: &str) -> Obj {
        let o = self.at(d, k);
        if o.is_null() {
            self.at(d, k2)
        } else {
            o
        }
    }
    pub(crate) fn nums(&self, o: &Obj) -> Option<Vec<f64>> {
        let o = self.resolve(o);
        let a = o.as_array()?;
        Some(a.iter().map(|x| self.resolve(x).num().unwrap_or(0.0)).collect())
    }

    /// Cuatro números que hacen un rectángulo.
    pub(crate) fn caja(&self, d: &Dict, k: &str) -> Option<Rect> {
        self.nums(d.get(k)).and_then(|v| Rect::de(&v))
    }
    /// La matriz de un formulario o de un patrón; sin ella, la que no cambia nada.
    pub(crate) fn matriz(&self, d: &Dict) -> M {
        self.nums(d.get("Matrix")).and_then(|v| M::de(&v)).unwrap_or(M::ID)
    }
    /// Suelta las imágenes ya descomprimidas, que es lo que más ocupa. Si hacen falta otra vez, se vuelven a leer.
    pub fn aligera(&self) {
        self.cachés.imagenes.lock().unwrap().clear();
    }
    /// ¿Está cifrado? Con contraseña o sin ella.
    pub fn esta_cifrado(&self) -> bool {
        self.crypt.is_some()
    }
    /// El sitio que tiene ese nombre, o nada.
    pub(crate) fn nombre(&self, n: &[u8]) -> Obj {
        self.nombres.get_or_init(|| crate::indice::nombres(self)).get(n).map(|o| self.resolve(o)).unwrap_or_default()
    }
    pub(crate) fn catalogo(&self) -> Arc<Dict> {
        self.resolve(self.trailer.get("Root")).as_dict().cloned().unwrap_or_default()
    }
}
