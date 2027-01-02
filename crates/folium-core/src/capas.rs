//! Capas opcionales: cuáles hay, cuáles están apagadas, y encenderlas y apagarlas.
use crate::doc::Doc;
use crate::obj::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Lo que está apagado mientras se lee una página.
pub(crate) struct Capas {
    off: HashSet<u32>,
    /// Lo ya consultado, por objeto o por diccionario directo.
    sabidas: std::cell::RefCell<HashMap<(u32, usize), bool>>,
}

/// Una capa de las que se pueden encender y apagar, o el título de un grupo de ellas.
#[derive(Clone, Debug, PartialEq)]
pub struct Capa {
    /// Su número, o cero si es un título.
    pub id: u32,
    pub nombre: String,
    /// Dentro de cuántas está.
    pub nivel: u8,
    pub puesta: bool,
    /// El documento no deja tocarla.
    pub fija: bool,
}

pub(crate) fn refs(o: &Obj) -> Vec<u32> {
    o.as_array().map(|a| a.iter().filter_map(|x| if let Obj::Ref(n, _) = x { Some(*n) } else { None }).collect()).unwrap_or_default()
}
/// Las que apaga el documento, sin contar lo que se haya tocado luego.
pub(crate) fn apagadas(doc: &Doc, p: &Dict) -> HashSet<u32> {
    let mut off = HashSet::new();
    let d = doc.at(p, "D");
    let vacio = Arc::new(Dict::new());
    let d = d.as_dict().unwrap_or(&vacio);
    if doc.at(d, "BaseState").is_name("OFF") {
        off.extend(refs(&doc.at(p, "OCGs")));
        for r in refs(&doc.at(d, "ON")) {
            off.remove(&r);
        }
    }
    off.extend(refs(&doc.at(d, "OFF")));
    // lo que se enciende o apaga solo, según para qué se use
    for u in doc.at(d, "AS").as_array().map(|a| a.to_vec()).unwrap_or_default() {
        let u = doc.resolve(&u);
        let Some(u) = u.as_dict() else { continue };
        if !doc.at(u, "Event").is_name("View") {
            continue;
        }
        for r in refs(&doc.at(u, "OCGs")) {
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
    off
}
/// Con más que estas no hay quien se aclare.
const MUCHAS: usize = 10_000;

/// Las capas del documento en el orden en que quiere enseñarlas.
pub fn capas(doc: &Doc) -> Vec<Capa> {
    let p = doc.at(&doc.catalogo(), "OCProperties");
    let Some(p) = p.as_dict() else { return vec![] };
    let off = Capas::new(doc).off;
    let d = doc.at(p, "D").as_dict().cloned().unwrap_or_default();
    let fijas: HashSet<u32> = refs(&doc.at(&d, "Locked")).into_iter().collect();
    let una = |n: u32, nivel: u8| {
        let o = doc.get(n);
        let nombre = doc.at(o.as_dict()?, "Name").as_str().map(crate::indice::renglones).unwrap_or_default();
        Some(Capa { id: n, nombre, nivel, puesta: !off.contains(&n), fija: fijas.contains(&n) })
    };
    let mut v = vec![];
    let mut vistas = HashSet::new();
    ordena(doc, &doc.at(&d, "Order"), 0, &mut |c| {
        match c {
            Ok((n, nivel)) if vistas.insert(n) => v.extend(una(n, nivel)),
            Ok(_) => {}
            Err((nombre, nivel)) => v.push(Capa { id: 0, nombre, nivel, puesta: true, fija: true }),
        }
        v.len() < MUCHAS
    });
    if vistas.is_empty() {
        v = refs(&doc.at(p, "OCGs")).into_iter().filter(|n| vistas.insert(*n)).take(MUCHAS).filter_map(|n| una(n, 0)).collect();
    }
    v
}
/// Recorre la lista: cada capa con su nivel, o el título de un grupo. Falso si ya basta.
fn ordena(doc: &Doc, o: &Obj, nivel: u8, f: &mut impl FnMut(Result<(u32, u8), (String, u8)>) -> bool) -> bool {
    let Some(a) = o.as_array() else { return true };
    let titulo = a.first().is_some_and(|t| matches!(doc.resolve(t), Obj::Str(_)));
    // debajo del título va lo demás, y debajo de una capa, la lista que la sigue
    let (dentro, mut tras_capa) = (nivel + titulo as u8, false);
    for x in a.iter() {
        let sigue = match (x, doc.resolve(x)) {
            (_, l @ Obj::Array(_)) => nivel > 30 || ordena(doc, &l, dentro + tras_capa as u8, f),
            (_, Obj::Str(t)) => f(Err((crate::indice::renglones(&t), nivel))),
            (Obj::Ref(n, _), Obj::Dict(_)) => f(Ok((*n, dentro))),
            _ => continue,
        };
        tras_capa = matches!(x, Obj::Ref(..)) && doc.resolve(x).as_dict().is_some();
        if !sigue {
            return false;
        }
    }
    true
}
/// Enciende o apaga una capa mientras el documento esté abierto: el fichero no cambia. Falso si no se puede.
pub fn pon_capa(doc: &Doc, id: u32, puesta: bool) -> bool {
    let p = doc.at(&doc.catalogo(), "OCProperties");
    let Some(p) = p.as_dict() else { return false };
    let d = doc.at(p, "D").as_dict().cloned().unwrap_or_default();
    if !refs(&doc.at(p, "OCGs")).contains(&id) || refs(&doc.at(&d, "Locked")).contains(&id) {
        return false;
    }
    let mut a_mano = doc.a_mano.write().unwrap();
    if puesta {
        // de algunos grupos solo puede verse una
        for g in doc.at(&d, "RBGroups").as_array().map(|a| a.to_vec()).unwrap_or_default() {
            let g = refs(&doc.resolve(&g));
            if g.contains(&id) {
                a_mano.extend(g.into_iter().map(|n| (n, false)));
            }
        }
    }
    a_mano.insert(id, puesta);
    true
}

impl Capas {
    pub(crate) fn new(doc: &Doc) -> Capas {
        let mut off = HashSet::new();
        if let Some(p) = doc.at(&doc.catalogo(), "OCProperties").as_dict() {
            off = apagadas(doc, p);
            for (n, puesta) in doc.a_mano.read().unwrap().iter() {
                if *puesta {
                    off.remove(n);
                } else {
                    off.insert(*n);
                }
            }
        }
        Capas { off, sabidas: Default::default() }
    }
    pub fn visible(&self, doc: &Doc, o: &Obj) -> bool {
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
