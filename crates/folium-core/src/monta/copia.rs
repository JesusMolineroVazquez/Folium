//! Llevarse de un documento unas páginas y todo lo que usan.
use super::*;
use std::collections::HashMap;

/// Lo que se va llevando de un documento.
pub(super) struct Copia<'a> {
    pub doc: &'a Doc,
    /// Las páginas que van: el número nuevo de cada una, por su lugar y por su objeto.
    van: HashMap<usize, u32>,
    objetos: HashMap<u32, u32>,
    /// Los demás objetos, con su número nuevo, y los que aún hay que escribir.
    ya: HashMap<u32, u32>,
    pendientes: Vec<u32>,
    /// Los campos del formulario que salen en alguna de ellas, con aquellos de los que cuelgan, y los de más arriba por orden.
    campos: HashSet<u32>,
    raices: Vec<u32>,
    /// El nombre nuevo de los que chocaban.
    nombres: HashMap<u32, String>,
    /// De estos objetos solo van los que ya iban.
    cerrados: HashSet<u32>,
}
/// Lo que se puede anidar un objeto dentro de otro.
const HONDO: usize = 200;
/// Cuánto se sube desde un campo, por si alguno cuelga de sí mismo.
const SUBE: usize = 50;

fn num(o: &Obj) -> Option<u32> {
    if let Obj::Ref(n, _) = o { Some(*n) } else { None }
}

impl<'a> Copia<'a> {
    pub fn nueva(doc: &'a Doc) -> Copia<'a> {
        Copia { doc, van: HashMap::new(), objetos: HashMap::new(), ya: HashMap::new(), pendientes: vec![], campos: HashSet::new(), raices: vec![], nombres: HashMap::new(), cerrados: HashSet::new() }
    }
    pub fn lleva(&self, pagina: usize) -> bool {
        self.van.contains_key(&pagina)
    }
    /// ¿Van todas sus páginas?
    pub fn entero(&self) -> bool {
        self.van.len() == self.doc.num_paginas()
    }
    pub fn numero(&self, pagina: usize) -> Option<u32> {
        self.van.get(&pagina).copied()
    }
    /// ¿Hace falta ese objeto para alguna de las páginas ya escritas?
    pub fn ya(&self, n: u32) -> bool {
        self.ya.contains_key(&n)
    }
    /// De estos, a partir de ahora, ninguno más.
    pub fn solo_estas(&mut self, v: Vec<u32>) {
        self.cerrados.extend(v);
    }
    /// Esa página va a ir, con ese número.
    pub fn apunta(&mut self, pagina: usize, n: u32) -> io::Result<()> {
        let p = self.doc.pagina(pagina).ok_or_else(|| io::Error::other("esa página no está"))?;
        self.van.insert(pagina, n);
        if p.id != 0 {
            self.objetos.insert(p.id, n);
        }
        let a = self.doc.at(&p.dict, "Annots");
        for o in a.as_array().iter().flat_map(|a| a.iter()) {
            let (Some(mut k), Some(mut d)) = (num(o), self.doc.resolve(o).as_dict().cloned()) else { continue };
            if !self.doc.at(&d, "Subtype").is_name("Widget") {
                continue;
            }
            // hasta el de más arriba
            for _ in 0..SUBE {
                let nuevo = self.campos.insert(k);
                let madre = num(d.get("Parent")).and_then(|m| Some((m, self.doc.get(m).as_dict()?.clone())));
                let Some(m) = madre.filter(|_| nuevo) else {
                    if nuevo {
                        self.raices.push(k);
                    }
                    break;
                };
                (k, d) = m;
            }
        }
        Ok(())
    }
    /// Escribe la página `i` con el número `n`, colgando de `rama`.
    pub fn pagina(&mut self, f: &mut Fabrica, i: usize, n: u32, rama: Obj, giro: u8) -> io::Result<()> {
        let p = self.doc.pagina(i).ok_or_else(|| io::Error::other("esa página no está"))?;
        // ni a quién pertenece, ni los hilos de artículos, ni la estructura, ni lo que guardan otros programas para ellos
        let fuera = |k: &[u8]| matches!(k, b"Parent" | b"B" | b"StructParents" | b"PieceInfo" | b"Resources" | b"MediaBox" | b"CropBox" | b"Rotate");
        let mut d = dic! { "Type": Obj::name("Page"), "Parent": rama };
        for (k, o) in p.dict.iter().filter(|(k, _)| !fuera(k)) {
            let o = self.traduce(f, o);
            d.set(&String::from_utf8_lossy(k), o);
        }
        for (k, o) in [("Resources", &p.recursos), ("MediaBox", &p.mediabox), ("CropBox", &p.cropbox)] {
            if !o.is_null() {
                let o = self.traduce(f, o);
                d.set(k, o);
            }
        }
        if p.recursos.is_null() {
            d.set("Resources", Obj::Dict(Default::default()));
        }
        let g = (self.doc.resolve(&p.rotate).num().unwrap_or(0.0) / 90.0).round() as i64 + giro as i64;
        d.set("Rotate", Obj::Int(g.rem_euclid(4) * 90));
        f.objeto(n, &Obj::Dict(Arc::new(d)), None)?;
        self.escribe_lo_pendiente(f)
    }
    /// El mismo objeto con los números nuevos. Los que hacen falta se apuntan para escribirlos.
    pub fn traduce(&mut self, f: &mut Fabrica, o: &Obj) -> Obj {
        self.baja(f, o, 0)
    }
    fn baja(&mut self, f: &mut Fabrica, o: &Obj, prof: usize) -> Obj {
        if prof > HONDO {
            return Obj::Null;
        }
        match o {
            Obj::Ref(n, _) => self.referencia(f, *n),
            Obj::Array(a) => lista(a.iter().map(|x| self.baja(f, x, prof + 1)).collect()),
            Obj::Dict(d) => Obj::Dict(Arc::new(self.diccionario(f, d, prof))),
            o => o.clone(),
        }
    }
    fn referencia(&mut self, f: &mut Fabrica, n: u32) -> Obj {
        if let Some(k) = self.objetos.get(&n).or_else(|| self.ya.get(&n)) {
            return Obj::Ref(*k, 0);
        }
        if self.cerrados.contains(&n) {
            return Obj::Null;
        }
        let o = self.doc.get(n);
        // lo que se queda fuera no puede entrar por detrás
        let fuera = o.as_dict().is_some_and(|d| ["Page", "Pages", "Catalog", "StructTreeRoot", "StructElem"].iter().any(|t| d.get("Type").is_name(t)));
        if o.is_null() || fuera || self.doc.numero_de(n).is_some() {
            return Obj::Null;
        }
        let k = f.numero();
        self.ya.insert(n, k);
        self.pendientes.push(n);
        Obj::Ref(k, 0)
    }
    fn diccionario(&mut self, f: &mut Fabrica, d: &Dict, prof: usize) -> Dict {
        let mut r = Dict::new();
        let salta = self.doc.at(d, "S").is_name("GoTo");
        for (k, o) in d.iter() {
            let v = match &**k {
                b"Dest" => self.destino(d.get("Dest")),
                b"D" if salta => self.destino(o),
                b"StructParent" | b"StructParents" => Obj::Null,
                _ => self.baja(f, o, prof + 1),
            };
            // las listas de sitios tienen que seguir teniendo los mismos
            if !v.is_null() || o.is_null() {
                r.set(&String::from_utf8_lossy(k), v);
            }
        }
        r
    }
    /// A dónde lleva un enlace: con su página si va, y si no a ningún sitio. Los nombres se quedan en el documento de antes.
    fn destino(&self, o: &Obj) -> Obj {
        let mut o = self.doc.resolve(o);
        for _ in 0..8 {
            o = match &o {
                Obj::Name(n) => self.doc.nombre(n),
                Obj::Str(s) => self.doc.nombre(s),
                Obj::Dict(d) => self.doc.at(d, "D"),
                _ => break,
            };
        }
        let Some(v) = o.as_array() else { return Obj::Null };
        let pagina = match v.first() {
            Some(Obj::Ref(n, _)) => self.objetos.get(n).copied(),
            Some(Obj::Int(i)) => usize::try_from(*i).ok().and_then(|i| self.numero(i)),
            _ => None,
        };
        let Some(p) = pagina else { return Obj::Null };
        lista(std::iter::once(Obj::Ref(p, 0)).chain(v[1..].iter().map(|o| self.doc.resolve(o)).filter(|o| matches!(o, Obj::Name(_) | Obj::Int(_) | Obj::Real(_) | Obj::Null))).collect())
    }
    pub fn escribe_lo_pendiente(&mut self, f: &mut Fabrica) -> io::Result<()> {
        while let Some(n) = self.pendientes.pop() {
            let k = self.ya[&n];
            match self.doc.get(n) {
                Obj::Stream(s) => {
                    let mut filtros = self.doc.filtros(&s.dict);
                    let antes = filtros.len();
                    let b = self.doc.descifrado(&s, &mut filtros);
                    let mut d = (*s.dict).clone();
                    if filtros.len() != antes {
                        self.sin_cifra(&mut d);
                    }
                    let mut d = self.diccionario(f, &d, 0);
                    d.set("Length", Obj::Int(b.len() as i64));
                    f.objeto(k, &Obj::Dict(Arc::new(d)), Some(&b))?;
                }
                Obj::Dict(d) if self.campos.contains(&n) => {
                    let d = self.campo(n, &d);
                    let d = self.diccionario(f, &d, 0);
                    f.objeto(k, &Obj::Dict(Arc::new(d)), None)?;
                }
                o => {
                    let o = self.baja(f, &o, 0);
                    f.objeto(k, &o, None)?;
                }
            }
        }
        Ok(())
    }
    /// El filtro que dice cómo va cifrado ya no vale.
    fn sin_cifra(&self, d: &mut Dict) {
        let Some(v) = self.doc.at(d, "Filter").as_array().cloned() else {
            d.set("Filter", Obj::Null);
            d.set("DecodeParms", Obj::Null);
            return;
        };
        let p = self.doc.at(d, "DecodeParms").as_array().cloned();
        let se_quedan: Vec<usize> = (0..v.len()).filter(|i| !self.doc.resolve(&v[*i]).is_name("Crypt")).collect();
        d.set("Filter", lista(se_quedan.iter().map(|i| v[*i].clone()).collect()));
        if let Some(p) = p {
            d.set("DecodeParms", lista(se_quedan.iter().map(|i| p.get(*i).cloned().unwrap_or_default()).collect()));
        }
    }
    /// Un campo sin los hijos que no van y sin firma.
    fn campo(&self, n: u32, d: &Dict) -> Dict {
        let mut d = d.clone();
        if let Some(k) = self.doc.at(&d, "Kids").as_array() {
            d.set("Kids", lista(k.iter().filter(|o| num(o).is_some_and(|n| self.campos.contains(&n))).cloned().collect()));
        }
        if self.doc.at(&d, "FT").is_name("Sig") || self.doc.at(&d, "V").as_dict().is_some_and(|v| v.has("ByteRange")) {
            d = Dict::from_vec(d.iter().filter(|(k, _)| &***k != b"V" && &***k != b"Lock").map(|(k, v)| (k.clone(), v.clone())).collect());
        }
        if let Some(t) = self.nombres.get(&n) {
            d.set("T", texto(t));
        }
        d
    }
    /// Dos campos con el mismo nombre serían el mismo: si otro documento ya lo usaba, se le pone un número detrás.
    pub fn nombra(&mut self, usados: &mut HashSet<String>) {
        let mut suyos = vec![];
        for n in &self.raices {
            let t = self.doc.get(*n).as_dict().and_then(|d| self.doc.at(d, "T").as_str().map(renglones)).unwrap_or_default();
            if usados.contains(&t) {
                let otro = (2..).map(|i| format!("{t}_{i}")).find(|t| !usados.contains(t) && !suyos.contains(t)).unwrap_or_default();
                self.nombres.insert(*n, otro.clone());
                suyos.push(otro);
            } else {
                suyos.push(t);
            }
        }
        usados.extend(suyos);
    }
    /// Los campos de más arriba.
    pub fn campos(&mut self, f: &mut Fabrica) -> Vec<Obj> {
        let raices = std::mem::take(&mut self.raices);
        raices.iter().map(|n| self.referencia(f, *n)).filter(|o| !o.is_null()).collect()
    }
}
