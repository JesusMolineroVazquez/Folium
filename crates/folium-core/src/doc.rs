//! El documento: tablas de referencias, objetos, páginas y reparación de ficheros rotos.
use crate::crypt::{Crypt, Method};
use crate::data::Data;
use crate::filters::{self, Params};
use crate::obj::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, RwLock};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Ent {
    #[default]
    Nada,
    Libre,
    Off(u64, u16),
    En(u32, u32),
}

/// Los números de objeto altos van aparte, para que un «/Size 4000000000» no reserve memoria.
#[derive(Default)]
struct Xref {
    v: Vec<Ent>,
    lejos: HashMap<u32, Ent>,
}
const CERCA: usize = 1 << 23;
impl Xref {
    fn get(&self, n: u32) -> Ent {
        if (n as usize) < CERCA {
            self.v.get(n as usize).copied().unwrap_or_default()
        } else {
            self.lejos.get(&n).copied().unwrap_or_default()
        }
    }
    fn set(&mut self, n: u32, e: Ent, pisa: bool) {
        let i = n as usize;
        if i < CERCA {
            if i >= self.v.len() {
                // crecer de golpe: los números suelen venir seguidos
                self.v.resize((i + 1).max(self.v.len() * 3 / 2).min(CERCA), Ent::Nada);
            }
            if pisa || self.v[i] == Ent::Nada {
                self.v[i] = e;
            }
        } else if pisa || !self.lejos.contains_key(&n) {
            self.lejos.insert(n, e);
        }
    }
    fn todos(&self) -> impl Iterator<Item = (u32, Ent)> + '_ {
        self.v.iter().enumerate().map(|(i, e)| (i as u32, *e)).chain(self.lejos.iter().map(|(k, e)| (*k, *e)))
    }
}

struct ObjStm {
    d: Vec<u8>,
    dir: Vec<(u32, u32)>,
    /// Los que ocupan demasiado no se guardan: solo sus objetos, ya leídos.
    leidos: HashMap<u32, Obj>,
}
/// Cuántos objetos leídos se recuerdan.
const OBJETOS: usize = 1 << 17;
const STM_GRANDE: usize = 8 << 20;

pub struct Doc {
    data: Data,
    base: usize,
    xref: RwLock<Xref>,
    cache: RwLock<crate::rapido::Mapa<u32, Obj>>,
    stms: Mutex<HashMap<u32, Arc<ObjStm>>>,
    crypt: Option<Crypt>,
    pub trailer: Dict,
    paginas: std::sync::OnceLock<Paginas>,
    reparado: std::sync::atomic::AtomicBool,
    /// Dónde hay un `endstream`, si ha hecho falta buscarlos.
    finales: std::sync::OnceLock<Vec<usize>>,
    /// Datos derivados (fuentes, imágenes, forms compilados...) que se guardan con el documento.
    pub cachés: crate::cache::Caches,
}

enum Paginas {
    Lista(Vec<Pagina>),
    /// Un documento con muchas páginas: se busca cada página con los /Count y, si alguno no cuadra, se pasa a `respaldo`.
    Arbol {
        n: usize,
        respaldo: std::sync::OnceLock<Vec<Pagina>>,
    },
}

#[derive(Clone, Debug, Default)]
pub struct Pagina {
    pub dict: Arc<Dict>,
    pub id: u32,
    pub recursos: Obj,
    pub mediabox: Obj,
    pub cropbox: Obj,
    pub rotate: Obj,
}

thread_local! {
    static EN_CURSO: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

const MUCHAS: i64 = 64;

impl Doc {
    pub fn open(data: Data, pass: &[u8]) -> Result<Doc, String> {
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
            finales: Default::default(),
            cachés: Default::default(),
        };
        let mut bien = false;
        if let Some(t) = doc.leer_xref() {
            doc.trailer = t;
            doc.preparar_cifrado(pass)?;
            bien = doc.raiz_vale();
        }
        if !bien {
            doc.reparar();
            doc.preparar_cifrado(pass)?;
            if !doc.raiz_vale() {
                doc.buscar_raiz();
            }
            if !doc.raiz_vale() && doc.sueltas().is_empty() {
                return Err("no es un PDF, o está demasiado dañado".into());
            }
        }
        Ok(doc)
    }

    /// El primer `endstream` a partir de `p`.
    fn endstream(&self, p: usize) -> Option<usize> {
        let v = self.finales.get_or_init(|| {
            let (d, mut v, mut p) = (self.d(), vec![], 0);
            while let Some(i) = find(d, b"endstream", p) {
                v.push(i);
                p = i + 9;
            }
            v
        });
        v.get(v.partition_point(|x| *x < p)).copied()
    }
    fn d(&self) -> &[u8] {
        &self.data[self.base..]
    }
    pub fn bytes(&self) -> &[u8] {
        &self.data
    }

    fn preparar_cifrado(&mut self, pass: &[u8]) -> Result<(), String> {
        self.crypt = None;
        let e = self.resolve(self.trailer.get("Encrypt"));
        let Some(enc) = e.as_dict() else { return Ok(()) };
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
            return Err("cifrado no estándar".into());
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

    // ---- referencias cruzadas ----

    fn leer_xref(&self) -> Option<Dict> {
        let d = self.d();
        let cola = d.len().saturating_sub(4096);
        let p = cola + rfind(&d[cola..], b"startxref")?;
        let mut lx = Lexer::new(d, p + 9);
        let Tok::Int(mut off) = lx.next() else { return None };
        let mut vistos = HashSet::new();
        let mut trailer: Option<Dict> = None;
        let mut pendientes = vec![];
        loop {
            if off < 0 || !vistos.insert(off) {
                match pendientes.pop() {
                    Some(o) => {
                        off = o;
                        continue;
                    }
                    None => break,
                }
            }
            let t = match self.seccion(off as usize) {
                Some(t) => t,
                None if trailer.is_none() => return None,
                None => {
                    // una sección anterior rota: mejor reconstruir
                    return None;
                }
            };
            if let Some(p) = t.get("Prev").int() {
                pendientes.push(p);
            }
            if let Some(x) = t.get("XRefStm").int() {
                pendientes.push(x);
            }
            match &mut trailer {
                None => trailer = Some(t),
                Some(tr) => {
                    for (k, v) in t.iter() {
                        let k = String::from_utf8_lossy(k);
                        if !tr.has(&k) && matches!(&*k, "Root" | "Encrypt" | "ID" | "Info") {
                            tr.set(&k, v.clone());
                        }
                    }
                }
            }
            match pendientes.pop() {
                Some(o) => off = o,
                None => break,
            }
        }
        let t = trailer?;
        if t.get("Root").is_null() {
            return None;
        }
        Some(t)
    }

    fn seccion(&self, off: usize) -> Option<Dict> {
        let d = self.d();
        if off >= d.len() {
            return None;
        }
        let mut lx = Lexer::new(d, off);
        lx.skip_ws();
        if d[lx.p..].starts_with(b"xref") {
            lx.p += 4;
            self.tabla(&mut lx)
        } else {
            let Tok::Int(n) = lx.next() else { return None };
            let Tok::Int(g) = lx.next() else { return None };
            let Tok::Key(b"obj") = lx.next() else { return None };
            let o = self.objeto_en(&mut lx, (n as u32, g as u16), false);
            let s = o.as_stream()?;
            self.xref_stream(s)?;
            Some((*s.dict).clone())
        }
    }

    fn tabla(&self, lx: &mut Lexer) -> Option<Dict> {
        let d = lx.d;
        let mut x = self.xref.write().unwrap();
        loop {
            let p0 = {
                lx.skip_ws();
                lx.p
            };
            match lx.next() {
                Tok::Key(k) if k.starts_with(b"trailer") => {
                    lx.p = p0 + 7;
                    break;
                }
                Tok::Int(ini) => {
                    let Tok::Int(n) = lx.next() else { return None };
                    if ini < 0 || n < 0 {
                        return None;
                    }
                    let mut ini = ini as u64;
                    for i in 0..n as u64 {
                        lx.skip_ws();
                        let p = lx.p;
                        // lo normal: 20 bytes fijos
                        let (a, g, t, sig) = if p + 18 <= d.len() && d[p + 10] == b' ' && d[p + 16] == b' ' && d[p..p + 10].iter().all(|c| c.is_ascii_digit()) {
                            let a = d[p..p + 10].iter().fold(0u64, |a, c| a * 10 + (c - b'0') as u64);
                            let g = d[p + 11..p + 16].iter().fold(0u64, |a, c| a * 10 + c.wrapping_sub(b'0') as u64 % 10);
                            (a, g, d[p + 17], p + 18)
                        } else {
                            let Tok::Int(a) = lx.next() else {
                                lx.p = p;
                                break;
                            };
                            let Tok::Int(g) = lx.next() else {
                                lx.p = p;
                                break;
                            };
                            let Tok::Key(k) = lx.next() else {
                                lx.p = p;
                                break;
                            };
                            if k != b"n" && k != b"f" {
                                lx.p = p;
                                break;
                            }
                            (a.max(0) as u64, g.max(0) as u64, k[0], lx.p)
                        };
                        lx.p = sig;
                        // el fallo típico: la tabla empieza en 1 cuando la primera entrada es la 0
                        if i == 0 && ini == 1 && t == b'f' && g == 65535 && a == 0 {
                            ini = 0;
                        }
                        let num = ini + i;
                        if num > u32::MAX as u64 {
                            break;
                        }
                        let e = if t == b'n' { Ent::Off(a, g as u16) } else { Ent::Libre };
                        x.set(num as u32, e, false);
                    }
                }
                _ => return None,
            }
        }
        drop(x);
        match lx.object() {
            Obj::Dict(d) => Some((*d).clone()),
            _ => None,
        }
    }

    fn xref_stream(&self, s: &Arc<Stream>) -> Option<()> {
        let b = self.decodifica(s, false);
        let w: Vec<usize> = s.dict.get("W").as_array()?.iter().map(|o| o.int().unwrap_or(0).clamp(0, 8) as usize).collect();
        if w.len() < 3 {
            return None;
        }
        let size = s.dict.get("Size").int().unwrap_or(0);
        let idx: Vec<i64> = match s.dict.get("Index").as_array() {
            Some(a) => a.iter().map(|o| o.int().unwrap_or(0)).collect(),
            None => vec![0, size],
        };
        let n = w[0] + w[1] + w[2];
        if n == 0 {
            return None;
        }
        let campo = |r: &[u8]| r.iter().fold(0u64, |a, &c| a << 8 | c as u64);
        let mut it = b.chunks_exact(n);
        let mut x = self.xref.write().unwrap();
        for par in idx.chunks_exact(2) {
            for i in 0..par[1].max(0) {
                let Some(r) = it.next() else { return Some(()) };
                let t = if w[0] == 0 { 1 } else { campo(&r[..w[0]]) };
                let a = campo(&r[w[0]..w[0] + w[1]]);
                let g = campo(&r[w[0] + w[1]..n]);
                let num = par[0] + i;
                if !(0..=u32::MAX as i64).contains(&num) {
                    break;
                }
                let e = match t {
                    0 => Ent::Libre,
                    1 => Ent::Off(a, g as u16),
                    2 => Ent::En(a as u32, g as u32),
                    _ => continue,
                };
                x.set(num as u32, e, false);
            }
        }
        Some(())
    }

    /// Recorre el fichero entero buscando «n g obj».
    fn reparar(&mut self) {
        self.reparado = true.into();
        self.cache.write().unwrap().clear();
        self.stms.lock().unwrap().clear();
        let viejo = std::mem::take(&mut self.trailer);
        let mut x = Xref::default();
        let mut trailer = Dict::new();
        let mut objstms = vec![];
        let mut leido = 0;
        {
            let d = self.d();
            let mut p = 0;
            while p < d.len() {
                let c = d[p];
                let inicio = p == 0 || !(d[p - 1].is_ascii_alphanumeric());
                if c.is_ascii_digit() && inicio {
                    if let Some((n, g, q)) = cabecera(d, p) {
                        x.set(n, Ent::Off(p as u64, g), true);
                        // se salta el contenido de los streams, que puede llevar cualquier cosa
                        let mut lx = Lexer::new(d, q);
                        lx.skip_ws();
                        if d[lx.p..].starts_with(b"<<") {
                            lx.p += 2;
                            let dic = lx.dict_rest(0);
                            lx.skip_ws();
                            if d[lx.p..].starts_with(b"stream") {
                                if dic.get("Type").is_name("ObjStm") {
                                    objstms.push(n);
                                }
                                if dic.get("Type").is_name("XRef") || dic.has("Root") {
                                    for (k, v) in dic.iter() {
                                        let k = String::from_utf8_lossy(k);
                                        if matches!(&*k, "Root" | "Encrypt" | "ID" | "Info") {
                                            trailer.set(&k, v.clone());
                                        }
                                    }
                                }
                                let s0 = lx.p + 6;
                                let largo = dic.get("Length").int().unwrap_or(0).max(0) as usize;
                                let mut fin = None;
                                if largo > 0 && s0 + largo < d.len() {
                                    let v = &d[s0 + largo..(s0 + largo + 32).min(d.len())];
                                    fin = find(v, b"endstream", 0).map(|i| s0 + largo + i);
                                }
                                p = match fin.or_else(|| self.endstream(s0)) {
                                    Some(e) => e + 9,
                                    None => s0,
                                };
                                continue;
                            }
                            p = lx.p.max(q);
                            continue;
                        }
                        p = q;
                        continue;
                    }
                    while p < d.len() && d[p].is_ascii_digit() {
                        p += 1;
                    }
                    continue;
                }
                if c == b't' && d[p..].starts_with(b"trailer") {
                    let mut lx = Lexer::new(d, p + 7);
                    lx.skip_ws();
                    let de = lx.p;
                    let o = if d[de..].starts_with(b"<<") && leido < 4 * d.len() + (1 << 20) { lx.object() } else { Obj::Null };
                    leido += lx.p - de;
                    if let Obj::Dict(t) = o {
                        for (k, v) in t.iter() {
                            let k = String::from_utf8_lossy(k);
                            if matches!(&*k, "Root" | "Encrypt" | "ID" | "Info") && !v.is_null() {
                                trailer.set(&k, v.clone());
                            }
                        }
                    }
                    p += 7;
                    continue;
                }
                p += 1;
            }
        }
        for (k, v) in viejo.iter() {
            let k = String::from_utf8_lossy(k);
            if matches!(&*k, "Root" | "Encrypt" | "ID" | "Info") && !trailer.has(&k) {
                trailer.set(&k, v.clone());
            }
        }
        *self.xref.write().unwrap() = x;
        self.trailer = trailer;
        // El contenido de los object streams; con cifrado hace falta la clave, que aún no está.
        if self.trailer.has("Encrypt") {
            let _ = self.preparar_cifrado(b"");
        }
        for n in objstms {
            if let Some(s) = self.objstm(n) {
                let mut x = self.xref.write().unwrap();
                for (i, (num, _)) in s.dir.iter().enumerate() {
                    let pisa = !matches!(x.get(*num), Ent::Off(..));
                    x.set(*num, Ent::En(n, i as u32), pisa);
                }
            }
        }
        self.cache.write().unwrap().clear();
    }

    fn buscar_raiz(&mut self) {
        let nums: Vec<u32> = self.xref.read().unwrap().todos().filter(|e| !matches!(e.1, Ent::Nada | Ent::Libre)).map(|e| e.0).collect();
        let mut paginas = None;
        for n in nums {
            let o = self.get(n);
            if let Some(d) = o.as_dict() {
                if d.get("Type").is_name("Catalog") && self.resolve(d.get("Pages")).as_dict().is_some() {
                    self.trailer.set("Root", Obj::Ref(n, 0));
                }
                if d.get("Type").is_name("Pages") && !d.has("Parent") {
                    paginas = Some(n);
                }
            }
        }
        if !self.raiz_vale() {
            if let Some(p) = paginas {
                let mut r = Dict::new();
                r.set("Type", Obj::name("Catalog"));
                r.set("Pages", Obj::Ref(p, 0));
                self.trailer.set("Root", Obj::Dict(Arc::new(r)));
            }
        }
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

    pub fn get(&self, n: u32) -> Obj {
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

    /// La tabla decía que estaba en un sitio y no está: se busca su cabecera cerca y, si no, por todo el fichero.
    fn rescate(&self, n: u32) -> Obj {
        if self.reparado.load(std::sync::atomic::Ordering::Relaxed) {
            return Obj::Null;
        }
        let d = self.d();
        static VECES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        if VECES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) > 200 {
            return Obj::Null;
        }
        let aguja = format!("{n} ");
        let mut p = 0;
        let mut ultimo = None;
        while let Some(i) = find(d, aguja.as_bytes(), p) {
            p = i + 1;
            if i > 0 && d[i - 1].is_ascii_digit() {
                continue;
            }
            if let Some((m, g, q)) = cabecera(d, i) {
                if m == n {
                    ultimo = Some((q, g));
                }
            }
        }
        match ultimo {
            Some((q, g)) => self.objeto_en(&mut Lexer::new(d, q), (n, g), true),
            None => Obj::Null,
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

    /// Sigue las referencias hasta llegar a un objeto de verdad.
    pub fn resolve(&self, o: &Obj) -> Obj {
        let mut o = o.clone();
        for _ in 0..32 {
            match o {
                Obj::Ref(n, _) => o = self.get(n),
                _ => return o,
            }
        }
        Obj::Null
    }
    pub fn at(&self, d: &Dict, k: &str) -> Obj {
        self.resolve(d.get(k))
    }
    /// La primera de dos claves (la larga y la abreviada).
    pub fn at2(&self, d: &Dict, k: &str, k2: &str) -> Obj {
        let o = self.at(d, k);
        if o.is_null() {
            self.at(d, k2)
        } else {
            o
        }
    }
    pub fn nums(&self, o: &Obj) -> Option<Vec<f64>> {
        let o = self.resolve(o);
        let a = o.as_array()?;
        Some(a.iter().map(|x| self.resolve(x).num().unwrap_or(0.0)).collect())
    }

    // ---- streams ----

    pub fn crudo<'a>(&'a self, s: &'a Stream) -> &'a [u8] {
        match &s.raw {
            Raw::File(p, n) => self.data.get(*p..*p + *n).unwrap_or(&[]),
            Raw::Mem(v) => v,
        }
    }
    /// Los filtros y sus parámetros.
    pub fn filtros(&self, dic: &Dict) -> Vec<(Name, Params)> {
        let f = self.at2(dic, "Filter", "F");
        let p = self.at2(dic, "DecodeParms", "DP");
        let par = |o: &Obj| -> Params {
            let o = self.resolve(o);
            Params::new(self, o.as_dict())
        };
        match &f {
            Obj::Name(n) => {
                let p0 = match &p {
                    Obj::Array(a) => a.first().cloned().unwrap_or_default(),
                    o => o.clone(),
                };
                vec![(n.clone(), par(&p0))]
            }
            Obj::Array(a) => a
                .iter()
                .take(64)
                .enumerate()
                .filter_map(|(i, n)| {
                    let n = self.resolve(n);
                    let Obj::Name(n) = n else { return None };
                    let q = match &p {
                        Obj::Array(b) => b.get(i).cloned().unwrap_or_default(),
                        Obj::Dict(_) if a.len() == 1 => p.clone(),
                        _ => Obj::Null,
                    };
                    Some((n, par(&q)))
                })
                .collect(),
            _ => vec![],
        }
    }
    /// Los bytes tal y como estaban antes de cifrarlos.
    pub fn descifrado<'a>(&'a self, s: &'a Stream, fs: &mut Vec<(Name, Params)>) -> std::borrow::Cow<'a, [u8]> {
        let raw = self.crudo(s);
        let Some(c) = &self.crypt else {
            fs.retain(|f| &*f.0 != b"Crypt");
            return raw.into();
        };
        if matches!(s.raw, Raw::Mem(_)) || s.dict.get("Type").is_name("XRef") {
            return raw.into();
        }
        let mut m = c.stm;
        if s.dict.get("Type").is_name("Metadata") && !c.cifra_metadatos {
            m = Method::None;
        }
        if let Some(i) = fs.iter().position(|f| &*f.0 == b"Crypt") {
            m = c.metodo(&fs[i].1.nombre_cifrado);
            fs.remove(i);
        }
        if m == Method::None {
            return raw.into();
        }
        c.descifra(m, s.id, raw).into()
    }
    fn decodifica(&self, s: &Stream, descifra: bool) -> Vec<u8> {
        let mut fs = self.filtros(&s.dict);
        let raw = if descifra { self.descifrado(s, &mut fs) } else { self.crudo(s).into() };
        let mut v: Option<Vec<u8>> = None;
        for (n, p) in &fs {
            let ent = v.as_deref().unwrap_or(&raw);
            v = Some(filters::aplica(self, n, p, ent, filters::TOPE));
        }
        v.unwrap_or_else(|| raw.into_owned())
    }
    /// Como `stream`, pero deja de descomprimir cuando ya está lo que hacía falta. `basta` mira lo que hay y dice hasta dónde seguir
    /// (lo que ya hay o menos, si es suficiente).
    pub fn stream_hasta(&self, s: &Stream, mut basta: impl FnMut(&[u8]) -> usize) -> Vec<u8> {
        let mut fs = self.filtros(&s.dict);
        let raw = self.descifrado(s, &mut fs);
        match &fs[..] {
            [(n, p)] if p.predictor < 2 && (&**n == b"FlateDecode" || &**n == b"Fl") => {
                let mut inf = filters::flate::Inflater::new(&raw);
                let mut o = vec![];
                let mut tope = 1 << 16;
                while inf.sigue(&mut o, tope) == filters::flate::Estado::Sigue && o.len() < filters::TOPE {
                    tope = basta(&o).min(filters::TOPE);
                    if tope <= o.len() {
                        return o;
                    }
                }
                if o.is_empty() { self.stream(s) } else { o }
            }
            _ => self.stream(s),
        }
    }
    pub fn stream(&self, s: &Stream) -> Vec<u8> {
        self.decodifica(s, true)
    }
    /// Aplica los filtros hasta llegar a uno de imagen, que devuelve sin aplicar.
    pub fn stream_imagen<'a>(&'a self, s: &'a Stream, tope: usize) -> (std::borrow::Cow<'a, [u8]>, Option<(Name, Params)>) {
        let mut fs = self.filtros(&s.dict);
        let mut b = self.descifrado(s, &mut fs);
        let n = fs.len();
        for (i, (nom, p)) in fs.into_iter().enumerate() {
            if filters::de_imagen(&nom) && i + 1 == n {
                return (b, Some((nom, p)));
            }
            let t = if i + 1 == n { tope } else { filters::TOPE };
            b = filters::aplica(self, &nom, &p, &b, t).into();
        }
        (b, None)
    }

    // ---- páginas ----

    fn raiz_paginas(&self) -> Obj {
        let r = self.resolve(self.trailer.get("Root"));
        r.as_dict().map(|r| r.get("Pages").clone()).unwrap_or_default()
    }
    fn listar_o_sueltas(&self) -> Vec<Pagina> {
        let v = self.listar();
        if v.is_empty() {
            self.sueltas()
        } else {
            v
        }
    }
    fn arbol_vale(&self, raiz: &Obj, d: &Dict, n: i64) -> bool {
        if d.get("Type").is_name("Page") {
            return false;
        }
        let kids = self.at(d, "Kids");
        let Some(k) = kids.as_array() else { return false };
        if k.is_empty() || k.len() > n as usize {
            return false;
        }
        let root_id = if let Obj::Ref(id, _) = raiz { *id } else { 0 };
        if k.len() <= 64 {
            let mut suma = 0i64;
            for x in k.iter() {
                if root_id != 0 && matches!(x, Obj::Ref(id, _) if *id == root_id) {
                    return false;
                }
                let o = self.resolve(x);
                let Some(hd) = o.as_dict() else { return false };
                let c = if !hd.get("Type").is_name("Page") && self.at(hd, "Kids").as_array().is_some() {
                    let c = self.at(hd, "Count").int().unwrap_or(-1);
                    if c <= 0 {
                        return false;
                    }
                    c
                } else if hd.get("Type").is_name("Pages") && !hd.has("Contents") && !hd.has("MediaBox") {
                    return false;
                } else {
                    1
                };
                suma = suma.saturating_add(c);
            }
            return suma == n;
        }
        if root_id != 0 && (matches!(k.first(), Some(Obj::Ref(id, _)) if *id == root_id) || matches!(k.last(), Some(Obj::Ref(id, _)) if *id == root_id)) {
            return false;
        }
        true
    }
    fn paginas(&self) -> &Paginas {
        self.paginas.get_or_init(|| {
            let raiz = self.raiz_paginas();
            let r = self.resolve(&raiz);
            if let Some(d) = r.as_dict() {
                let n = self.at(d, "Count").int().unwrap_or(0);
                if n > MUCHAS && (n as usize) < self.d().len() && self.arbol_vale(&raiz, d, n) {
                    return Paginas::Arbol { n: n as usize, respaldo: Default::default() };
                }
            }
            Paginas::Lista(self.listar_o_sueltas())
        })
    }
    pub fn num_paginas(&self) -> usize {
        match self.paginas() {
            Paginas::Lista(v) => v.len(),
            Paginas::Arbol { n, respaldo } => respaldo.get().map_or(*n, |v| v.len()),
        }
    }
    fn hereda(&self, d: &Dict, de: &Pagina) -> Pagina {
        let h = |k: &str, v: &Obj| if d.get(k).is_null() { v.clone() } else { d.get(k).clone() };
        Pagina {
            dict: Default::default(),
            id: 0,
            recursos: h("Resources", &de.recursos),
            mediabox: h("MediaBox", &de.mediabox),
            cropbox: h("CropBox", &de.cropbox),
            rotate: h("Rotate", &de.rotate),
        }
    }
    fn listar(&self) -> Vec<Pagina> {
        let mut out = vec![];
        let mut vistos = HashSet::new();
        let mut pila = vec![(self.raiz_paginas(), Pagina::default())];
        while let Some((r, h)) = pila.pop() {
            let id = if let Obj::Ref(n, _) = r { n } else { 0 };
            let o = self.resolve(&r);
            let Some(d) = o.as_dict() else {
                continue;
            };
            let kids = self.at(d, "Kids");
            match kids.as_array() {
                Some(k) if !d.get("Type").is_name("Page") => {
                    if id != 0 && !vistos.insert(id) {
                        continue;
                    }
                    let h2 = self.hereda(d, &h);
                    for x in k.iter().rev() {
                        pila.push((x.clone(), h2.clone()));
                    }
                }
                _ => {
                    if d.get("Type").is_name("Pages") && !d.has("Contents") && !d.has("MediaBox") {
                        continue;
                    }
                    let mut p = self.hereda(d, &h);
                    p.dict = d.clone();
                    p.id = id;
                    out.push(p);
                    if out.len() > 4_000_000 {
                        break;
                    }
                }
            }
        }
        out
    }
    /// Sin árbol que valga, cualquier objeto que diga ser una página.
    fn sueltas(&self) -> Vec<Pagina> {
        let nums: Vec<u32> = self.xref.read().unwrap().todos().filter(|e| !matches!(e.1, Ent::Nada | Ent::Libre)).map(|e| e.0).collect();
        let mut v = vec![];
        for n in nums {
            let o = self.get(n);
            if let Obj::Dict(d) = &o {
                if d.get("Type").is_name("Page") {
                    let mut p = Pagina::default();
                    // lo heredado, subiendo por /Parent
                    let mut cadena = vec![d.clone()];
                    while cadena.len() < 32 {
                        let q = self.at(cadena.last().unwrap(), "Parent");
                        match q.as_dict() {
                            Some(q) => cadena.push(q.clone()),
                            None => break,
                        }
                    }
                    for q in cadena.iter().rev() {
                        p = self.hereda(q, &p);
                    }
                    p.dict = d.clone();
                    p.id = n;
                    v.push(p);
                }
            }
        }
        v
    }
    pub fn pagina(&self, i: usize) -> Option<Pagina> {
        match self.paginas() {
            Paginas::Lista(v) => v.get(i).cloned(),
            Paginas::Arbol { n, respaldo } => {
                if let Some(v) = respaldo.get() {
                    return v.get(i).cloned();
                }
                if i < *n {
                    if let Some(p) = self.por_cuenta(i) {
                        return Some(p);
                    }
                } else if *n > 20_000 {
                    return None;
                }
                respaldo.get_or_init(|| self.listar_o_sueltas()).get(i).cloned()
            }
        }
    }
    /// Pasa por todas las páginas sin volver a empezar desde la raíz con cada una, hasta que `f` diga que no.
    pub fn cada_pagina(&self, mut f: impl FnMut(usize, &Pagina) -> bool) {
        match self.paginas() {
            Paginas::Lista(v) => {
                v.iter().enumerate().all(|(i, p)| f(i, p));
                return;
            }
            Paginas::Arbol { respaldo, .. } => {
                if let Some(v) = respaldo.get() {
                    v.iter().enumerate().all(|(i, p)| f(i, p));
                    return;
                }
            }
        }
        // de cada nodo abierto, sus hijos, por cuál va y lo que heredan
        let mut pila: Vec<(Obj, usize, Pagina)> = vec![];
        let mut vistos = HashSet::new();
        let mut i = 0;
        let mut nodo = Some((self.raiz_paginas(), Pagina::default()));
        loop {
            if let Some((r, h)) = nodo.take() {
                let id = if let Obj::Ref(n, _) = r { n } else { 0 };
                let o = self.resolve(&r);
                if let Some(d) = o.as_dict() {
                    let mut p = self.hereda(d, &h);
                    let kids = self.at(d, "Kids");
                    if kids.as_array().is_none() || d.get("Type").is_name("Page") {
                        if !(d.get("Type").is_name("Pages") && !d.has("Contents") && !d.has("MediaBox")) {
                            p.dict = d.clone();
                            p.id = id;
                            if !f(i, &p) {
                                return;
                            }
                            i += 1;
                        }
                    } else if (id == 0 || vistos.insert(id)) && pila.len() < 1000 {
                        pila.push((kids, 0, p));
                    }
                }
            }
            let Some(u) = pila.last_mut() else { return };
            match u.0.as_array().and_then(|k| k.get(u.1)) {
                Some(x) => {
                    u.1 += 1;
                    nodo = Some((x.clone(), u.2.clone()));
                }
                None => {
                    pila.pop();
                }
            }
        }
    }
    fn por_cuenta(&self, i: usize) -> Option<Pagina> {
        let mut quedan = i as i64;
        let mut nodo = self.raiz_paginas();
        let mut h = Pagina::default();
        let mut vistos = HashSet::new();
        'baja: loop {
            let id = if let Obj::Ref(n, _) = nodo { n } else { 0 };
            if id != 0 && !vistos.insert(id) {
                return None;
            }
            let o = self.resolve(&nodo);
            let d = o.as_dict()?;
            let kids = self.at(d, "Kids");
            let h2 = self.hereda(d, &h);
            let Some(k) = kids.as_array().filter(|_| !d.get("Type").is_name("Page")) else {
                if d.get("Type").is_name("Pages") && !d.has("Contents") && !d.has("MediaBox") {
                    return None;
                }
                let mut p = h2;
                p.dict = d.clone();
                p.id = id;
                return if quedan == 0 { Some(p) } else { None };
            };
            h = h2;
            for x in k.iter() {
                let o = self.resolve(x);
                let hd = o.as_dict()?;
                let c = if !hd.get("Type").is_name("Page") && self.at(hd, "Kids").as_array().is_some() {
                    let c = self.at(hd, "Count").int().unwrap_or(-1);
                    if c < 0 {
                        return None;
                    }
                    c
                } else if hd.get("Type").is_name("Pages") && !hd.has("Contents") && !hd.has("MediaBox") {
                    return None;
                } else {
                    1
                };
                if quedan < c {
                    nodo = x.clone();
                    continue 'baja;
                }
                quedan -= c;
            }
            return None;
        }
    }
    pub fn catalogo(&self) -> Arc<Dict> {
        self.resolve(self.trailer.get("Root")).as_dict().cloned().unwrap_or_default()
    }
}

/// «n g obj» en `p`: el número, la generación y dónde acaba.
fn cabecera(d: &[u8], mut p: usize) -> Option<(u32, u16, usize)> {
    let num = |p: &mut usize| -> Option<u64> {
        let p0 = *p;
        let mut n = 0u64;
        while *p < d.len() && d[*p].is_ascii_digit() && *p - p0 < 12 {
            n = n * 10 + (d[*p] - b'0') as u64;
            *p += 1;
        }
        if *p == p0 {
            None
        } else {
            Some(n)
        }
    };
    let blancos = |p: &mut usize| {
        let p0 = *p;
        while *p < d.len() && is_space(d[*p]) {
            *p += 1;
        }
        *p > p0
    };
    let n = num(&mut p)?;
    if !blancos(&mut p) {
        return None;
    }
    let g = num(&mut p)?;
    blancos(&mut p);
    if !d[p..].starts_with(b"obj") || n > u32::MAX as u64 {
        return None;
    }
    Some((n as u32, g.min(65535) as u16, p + 3))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arma_pdf(objs: &[(u32, String)]) -> Doc {
        let mut out = Vec::from(&b"%PDF-1.5\n"[..]);
        let max_id = objs.iter().map(|(id, _)| *id).max().unwrap_or(1);
        let mut offs = vec![0usize; max_id as usize + 1];
        for (id, body) in objs {
            offs[*id as usize] = out.len();
            out.extend_from_slice(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", max_id + 1).as_bytes());
        for off in &offs[1..] {
            if *off > 0 {
                out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
            } else {
                out.extend_from_slice(b"0000000000 65535 f \n");
            }
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", max_id + 1).as_bytes());
        Doc::open(Data::Vec(out), b"").expect("abrir pdf de prueba")
    }

    fn pdf_arbol(grupos: usize, por_grupo: usize, count_raiz: Option<usize>, count_interno: Option<(usize, usize)>, ciclo: bool) -> Doc {
        let mut objs = vec![(1, "<< /Type /Catalog /Pages 2 0 R >>".to_string())];
        let mut nid = 3u32;
        let mut kids_raiz = Vec::new();
        if ciclo {
            kids_raiz.push("2 0 R".to_string());
        }
        for g in 0..grupos {
            let gid = nid;
            nid += 1;
            let mut kids_g = Vec::new();
            for _ in 0..por_grupo {
                let pid = nid;
                nid += 1;
                objs.push((pid, format!("<< /Type /Page /Parent {gid} 0 R >>")));
                kids_g.push(format!("{pid} 0 R"));
            }
            let c = count_interno.filter(|(idx, _)| *idx == g).map_or(por_grupo, |(_, v)| v);
            objs.push((gid, format!("<< /Type /Pages /Parent 2 0 R /Count {c} /Kids [{}] >>", kids_g.join(" "))));
            kids_raiz.push(format!("{gid} 0 R"));
        }
        let cr = count_raiz.unwrap_or(grupos * por_grupo);
        objs.push((2, format!("<< /Type /Pages /Count {cr} /MediaBox [0 0 612 792] /Kids [{}] >>", kids_raiz.join(" "))));
        arma_pdf(&objs)
    }

    #[test]
    fn arbol_perezoso_y_respaldos() {
        // 1. Árbol sano de 150 páginas (> MUCHAS=64): usa Paginas::Arbol y coincide con listar()
        let doc = pdf_arbol(15, 10, None, None, false);
        assert!(matches!(doc.paginas(), Paginas::Arbol { n: 150, .. }));
        assert_eq!(doc.num_paginas(), 150);
        let todas = doc.listar();
        for &i in &[0, 9, 10, 75, 149] {
            let p = doc.pagina(i).unwrap();
            assert_eq!(p.id, todas[i].id);
            assert!(!p.mediabox.is_null());
        }
        assert!(doc.pagina(150).is_none());

        // 2. /Count mentiroso en la raíz (dice 200 pero los hijos suman 100): cae a Lista
        let doc = pdf_arbol(10, 10, Some(200), None, false);
        assert!(matches!(doc.paginas(), Paginas::Lista(_)));
        assert_eq!(doc.num_paginas(), 100);
        assert!(doc.pagina(99).is_some());
        assert!(doc.pagina(100).is_none());

        // 3. /Count mentiroso en nodo interno (raíz=100 cuadra con suma de hijos: 50+50, pero cada hijo solo tiene 10 hojas)
        let doc = pdf_arbol(2, 10, Some(100), Some((0, 50)), false);
        // Al pedir página 15, por_cuenta falla en el nodo interno y respalda con listar() (20 páginas reales)
        let p = doc.pagina(15).expect("respaldo debe encontrar página 15");
        assert_eq!(p.id, doc.listar()[15].id);
        assert_eq!(doc.num_paginas(), 20);
        assert!(doc.pagina(20).is_none());

        // 4. Ciclo en /Kids con /Count alto: no se cuelga y devuelve las 100 páginas reales
        let doc = pdf_arbol(10, 10, Some(100), None, true);
        assert_eq!(doc.num_paginas(), 100);
        assert!(doc.pagina(0).is_some());
        assert!(doc.pagina(99).is_some());
    }
}

