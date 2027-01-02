//! El árbol de páginas.
use super::*;
use std::collections::HashSet;

pub(super) enum Paginas {
    Lista(Vec<Pagina>),
    /// Un documento enorme: se busca cada página con los /Count.
    Arbol(usize),
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Pagina {
    pub dict: Arc<Dict>,
    pub id: u32,
    pub recursos: Obj,
    pub mediabox: Obj,
    pub cropbox: Obj,
    pub rotate: Obj,
}
const MUCHAS: i64 = 20_000;

/// ¿Es la primera vez que se pasa por este nodo? Puede estar escrito dentro de la lista de su padre, sin número; entonces cuenta la lista
/// de sus hijos, si lo tiene.
pub(crate) fn nuevo(d: &Dict, id: u32, vistos: &mut HashSet<u32>) -> bool {
    let nodo = id == 0 || vistos.insert(id);
    nodo && if let Obj::Ref(k, _) = d.get("Kids") { vistos.insert(*k) } else { true }
}

impl Doc {
    fn raiz_paginas(&self) -> Obj {
        let r = self.resolve(self.trailer.get("Root"));
        r.as_dict().map(|r| r.get("Pages").clone()).unwrap_or_default()
    }
    fn paginas(&self) -> &Paginas {
        self.paginas.get_or_init(|| {
            let r = self.resolve(&self.raiz_paginas());
            let n = r.as_dict().and_then(|d| self.at(d, "Count").int()).unwrap_or(0);
            if n > MUCHAS && (n as usize) < self.d().len() {
                return Paginas::Arbol(n as usize);
            }
            let mut v = self.listar();
            if v.is_empty() {
                v = self.sueltas();
            }
            Paginas::Lista(v)
        })
    }
    pub fn num_paginas(&self) -> usize {
        match self.paginas() {
            Paginas::Lista(v) => v.len(),
            Paginas::Arbol(n) => *n,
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
                    if !nuevo(d, id, &mut vistos) {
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
    pub(super) fn sueltas(&self) -> Vec<Pagina> {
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
    pub(crate) fn pagina(&self, i: usize) -> Option<Pagina> {
        let mut p = self.del_arbol(i)?;
        // puede haber cambiado desde que se hizo la lista
        if let Some(Obj::Dict(d)) = (p.id != 0).then(|| self.cambios.mira(p.id)).flatten() {
            p.dict = d;
        }
        Some(p)
    }
    fn del_arbol(&self, i: usize) -> Option<Pagina> {
        match self.paginas() {
            Paginas::Lista(v) => v.get(i).cloned(),
            Paginas::Arbol(n) => {
                if i >= *n {
                    return None;
                }
                self.por_cuenta(i)
            }
        }
    }
    /// Pasa por todas las páginas sin volver a empezar desde la raíz con cada una, hasta que `f` diga que no.
    pub(crate) fn cada_pagina(&self, mut f: impl FnMut(usize, &Pagina) -> bool) {
        if let Paginas::Lista(v) = self.paginas() {
            v.iter().enumerate().all(|(i, p)| f(i, p));
            return;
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
                    if kids.as_array().is_none() {
                        p.dict = d.clone();
                        p.id = id;
                        if !f(i, &p) {
                            return;
                        }
                        i += 1;
                    } else if nuevo(d, id, &mut vistos) && pila.len() < 1000 {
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
    /// Qué página es un objeto, desde 0.
    pub(crate) fn numero_de(&self, id: u32) -> Option<usize> {
        let m = self.numeros.get_or_init(|| {
            let mut m = HashMap::new();
            self.cada_pagina(|i, p| {
                if p.id != 0 {
                    // si una página sale dos veces, se va a la primera
                    m.entry(p.id).or_insert(i as u32);
                }
                true
            });
            m
        });
        m.get(&id).map(|i| *i as usize)
    }
    fn por_cuenta(&self, i: usize) -> Option<Pagina> {
        let mut quedan = i as i64;
        let mut nodo = self.raiz_paginas();
        let mut h = Pagina::default();
        let mut vistos = HashSet::new();
        'baja: loop {
            let id = if let Obj::Ref(n, _) = nodo { n } else { 0 };
            let o = self.resolve(&nodo);
            let d = o.as_dict()?;
            if !nuevo(d, id, &mut vistos) {
                return None;
            }
            let kids = self.at(d, "Kids");
            let h2 = self.hereda(d, &h);
            let Some(k) = kids.as_array() else {
                let mut p = h2;
                p.dict = d.clone();
                p.id = id;
                return if quedan == 0 { Some(p) } else { None };
            };
            h = h2;
            for x in k.iter() {
                let o = self.resolve(x);
                let Some(hd) = o.as_dict() else { continue };
                let c = if hd.has("Kids") { self.at(hd, "Count").int().unwrap_or(0).max(0) } else { 1 };
                if quedan < c {
                    nodo = x.clone();
                    continue 'baja;
                }
                quedan -= c;
            }
            return None;
        }
    }
}
