//! Los XObjects (imágenes y formularios) y las anotaciones.
use super::*;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Si el grupo dice en qué espacio se funden sus colores, si es en el de las cuatro tintas.
pub(super) fn espacio(doc: &Doc, d: &Dict) -> Option<bool> {
    let g = doc.at(d, "Group");
    let cs = g.as_dict()?.get("CS");
    if cs.is_null() {
        return None;
    }
    Cs::new(doc, cs, &doc.at(d, "Resources")).map(|c| c.es_cmyk())
}

impl<'a, 'b> Interp<'a, 'b> {
    pub(super) fn objeto(&mut self, s: &Arc<Stream>) {
        let doc = self.c.doc;
        if self.n_ocultas > 0 || s.dict.has("OC") && !self.c.capas.visible(doc, s.dict.get("OC")) {
            return;
        }
        let sub = doc.at(&s.dict, "Subtype");
        if sub.is_name("Image") {
            if self.c.lector.is_some() {
                return;
            }
            let clave = (s.id.0, crate::color::marca(doc, &self.res));
            let r = match self.c.imagenes.get(&clave).filter(|_| s.id.0 != 0) {
                Some(r) => r.clone(),
                None => {
                    let r = image::Ref::new(doc, s, &self.res).map(Arc::new);
                    self.c.imagenes.insert(clave, r.clone());
                    r
                }
            };
            if let Some(r) = r {
                self.imagen(r);
            }
        } else if sub.is_name("Form") || s.dict.has("BBox") {
            self.forma(s, None);
        }
    }
    pub(super) fn imagen(&mut self, r: Arc<image::Ref>) {
        let caja = Rect::new(0.0, 0.0, 1.0, 1.0).con(&self.gs.ctm);
        let e = self.estado(self.gs.af, self.gs.bm, self.gs.masc.clone().filter(|_| !r.manda_la_suya()));
        let m = Box::new(self.gs.ctm);
        // las que miden menos de un píxel se ensanchan al dibujar, así que la caja va con holgura
        let caja = caja.crece(1e-6 * (caja.w() + caja.h()));
        if r.plantilla {
            let Some(tinta) = self.tinta(false) else { return };
            self.emite(Que::Plantilla { r, m, tinta }, caja, e);
        } else if !self.sin_color {
            self.emite(Que::Imagen { r, m }, caja, e);
        }
    }
    /// Los colores que son patrones están atados al espacio de quien los puso.
    pub(super) fn rebasa(gs: &mut Gs, m: &M) {
        let Some(inv) = m.inv() else { return };
        for c in [&mut gs.f, &mut gs.s] {
            c.tinta = match &c.tinta {
                Tinta::Mosaico(p) => Tinta::Mosaico(Arc::new(Mosaico { l: p.l.clone(), m: p.m.por(&inv), ..**p })),
                Tinta::Degradado(s, n) => Tinta::Degradado(s.clone(), n.por(&inv)),
                t => t.clone(),
            };
        }
    }
    /// La máscara en vigor, vista desde dentro de algo que se pone en `m`.
    pub(super) fn masc_dentro(&mut self, m: &M) -> Option<Arc<Mascara>> {
        let (k, inv) = (self.gs.masc.as_ref()?, m.inv()?);
        let n = k.m.por(&inv);
        let mut h = DefaultHasher::new();
        k.id.hash(&mut h);
        huella_m(&n, &mut h);
        Some(self.c.vistas.entry(h.finish()).or_insert_with(|| Arc::new(Mascara { m: n, ..(**k).clone() })).clone())
    }
    /// Interpreta un formulario (una vez por cada estado heredado distinto).
    pub(super) fn compila(&mut self, s: &Arc<Stream>, gs: Gs) -> Option<Arc<Lista>> {
        let doc = self.c.doc;
        let propio = s.dict.has("Resources");
        let clave = (s.id.0 as u64, gs.huella(&self.res, propio));
        if s.id.0 != 0 {
            if let Some(l) = self.c.formas.get(&clave) {
                return Some(l.clone());
            }
            if self.c.en_curso.contains(&clave.0) {
                return None;
            }
        }
        if self.c.en_curso.len() > 2000 {
            return None;
        }
        self.c.en_curso.push(clave.0);
        let b = doc.stream(s);
        let res = if propio { doc.at(&s.dict, "Resources") } else { self.res.clone() };
        let caja = doc.caja(&s.dict, "BBox");
        let sin_color = self.sin_color;
        let mut i = Interp::new(self.c, gs, res);
        i.sin_color = sin_color;
        if let Some(c) = caja {
            i.recorta(Path::rect(&c), false);
        }
        i.corre(&b);
        i.l.cmyk = espacio(doc, &s.dict);
        let l = i.fin();
        self.c.en_curso.pop();
        if s.id.0 != 0 {
            self.c.formas.insert(clave, l.clone());
        }
        Some(l)
    }
    fn forma(&mut self, s: &Arc<Stream>, matriz: Option<M>) {
        let doc = self.c.doc;
        let m = matriz.unwrap_or_else(|| doc.matriz(&s.dict)).por(&self.gs.ctm);
        if self.c.lector.is_some() {
            return self.lee_forma(s, m);
        }
        let gr = doc.at(&s.dict, "Group");
        let gr = gr.as_dict().filter(|g| doc.at(g, "S").is_name("Transparency"));
        let mut gs = self.gs.clone();
        gs.ctm = M::ID;
        gs.clip = 0;
        gs.masc = None;
        Self::rebasa(&mut gs, &m);
        let (af, bm, masc) = (self.gs.af, self.gs.bm, self.gs.masc.clone());
        if gr.is_some() {
            (gs.af, gs.as_, gs.bm) = (1.0, 1.0, Mezcla::Normal);
        }
        let hereda = if gr.is_none() && masc.is_some() { self.masc_dentro(&m).map(|k| Gs { masc: Some(k), ..gs.clone() }) } else { None };
        let Some(mut l) = self.compila(s, gs) else { return };
        // sin ser un grupo, la máscara se aplica a cada cosa por separado, y dentro se puede cambiar; si solo hay una, da lo mismo
        let mut masc = masc;
        if let Some(gs) = hereda.filter(|_| l.suyo || l.items.len() > 1 || matches!(l.items.first(), Some(Item { que: Que::Forma { .. } | Que::Relleno { sueltos: true, .. }, .. }))) {
            let Some(d) = self.compila(s, gs) else { return };
            (l, masc) = (d, None);
        }
        if l.items.is_empty() {
            return;
        }
        let caja = l.caja.con(&m);
        let b = Box::new(m);
        match gr {
            Some(g) => {
                let aislado = doc.at(g, "I").bool().unwrap_or(false);
                let ko = doc.at(g, "K").bool().unwrap_or(false);
                let e = self.estado(af, bm, masc);
                let directo = self.l.estados[e as usize].llano() && !ko && (!aislado || l.llana);
                let que = if directo { Que::Forma { l, m: b } } else { Que::Grupo { l, m: b, aislado, ko } };
                self.emite(que, caja, e);
            }
            None => {
                self.l.suyo |= l.suyo;
                let e = self.estado(1.0, Mezcla::Normal, masc.clone());
                let que = if masc.is_some() { Que::Grupo { l, m: b, aislado: false, ko: false } } else { Que::Forma { l, m: b } };
                self.emite(que, caja, e);
            }
        }
    }
    pub(super) fn anotaciones(&mut self, p: &Pagina) {
        let doc = self.c.doc;
        let a = doc.at(&p.dict, "Annots");
        for o in a.as_array().map(|a| a.to_vec()).unwrap_or_default() {
            let o = doc.resolve(&o);
            let Some(d) = o.as_dict() else { continue };
            let fl = doc.at(d, "F").int().unwrap_or(0);
            if fl & (2 | 32) != 0 || doc.at(d, "Subtype").is_name("Popup") || d.has("OC") && !self.c.capas.visible(doc, d.get("OC")) {
                continue;
            }
            let ap = doc.at(d, "AP");
            let Some(ap) = ap.as_dict() else { continue };
            let n = match doc.at(ap, "N") {
                Obj::Dict(e) => match doc.at(d, "AS").as_name() {
                    Some(s) => doc.resolve(e.get_b(s)),
                    None => Obj::Null,
                },
                o => o,
            };
            let Some(s) = n.as_stream() else { continue };
            let Some(r) = doc.caja(d, "Rect") else { continue };
            let Some(b) = doc.caja(&s.dict, "BBox") else { continue };
            let m = doc.matriz(&s.dict);
            let t = b.con(&m);
            let (sx, sy) = (if t.w() > 0.0 { r.w() / t.w() } else { 1.0 }, if t.h() > 0.0 { r.h() / t.h() } else { 1.0 });
            let a = M::new(sx, 0.0, 0.0, sy, r.x0 - t.x0 * sx, r.y0 - t.y0 * sy);
            self.gs = self.gs_nuevo();
            if s.dict.has("OC") && !self.c.capas.visible(doc, s.dict.get("OC")) {
                continue;
            }
            self.res = Obj::Null;
            self.vistos = Vistos::default();
            self.forma(s, Some(m.por(&a)));
        }
    }
}
