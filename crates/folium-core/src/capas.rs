//! Capas opcionales: qué está apagado.
use crate::doc::Doc;
use crate::obj::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Capas opcionales: qué está apagado.
pub struct Capas {
    off: HashSet<u32>,
    /// Lo ya consultado, por objeto o por diccionario directo.
    sabidas: std::cell::RefCell<HashMap<(u32, usize), bool>>,
}

impl Capas {
    pub fn new(doc: &Doc) -> Capas {
        let mut off = HashSet::new();
        let cat = doc.catalogo();
        let p = doc.at(&cat, "OCProperties");
        if let Some(p) = p.as_dict() {
            let d = doc.at(p, "D");
            let vacio = Arc::new(Dict::new());
            let d = d.as_dict().unwrap_or(&vacio);
            let refs = |o: Obj| -> Vec<u32> { o.as_array().map(|a| a.iter().filter_map(|x| if let Obj::Ref(n, _) = x { Some(*n) } else { None }).collect()).unwrap_or_default() };
            if doc.at(d, "BaseState").is_name("OFF") {
                off.extend(refs(doc.at(p, "OCGs")));
                for r in refs(doc.at(d, "ON")) {
                    off.remove(&r);
                }
            }
            off.extend(refs(doc.at(d, "OFF")));
            // lo que se enciende o apaga solo, según para qué se use
            for u in doc.at(d, "AS").as_array().map(|a| a.to_vec()).unwrap_or_default() {
                let u = doc.resolve(&u);
                let Some(u) = u.as_dict() else { continue };
                if !doc.at(u, "Event").is_name("View") {
                    continue;
                }
                for r in refs(doc.at(u, "OCGs")) {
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
