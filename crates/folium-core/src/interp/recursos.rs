//! Lo que se busca por su nombre en los recursos: estados gráficos, máscaras, degradados, mosaicos y fuentes.
use super::*;
use crate::function::Funcion;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

impl<'a, 'b> Interp<'a, 'b> {
    pub(super) fn recurso(&self, cat: &str, n: &[u8]) -> Obj {
        let c = conocido(self.c.doc, &self.res, cat);
        c.as_dict().map(|d| d.get_b(n).clone()).unwrap_or_default()
    }
    pub(super) fn estado_ext(&mut self, e: &Arc<Dict>) {
        let doc = self.c.doc;
        for (k, v) in e.iter() {
            if self.c.lector.is_some() && &**k != b"Font" {
                continue;
            }
            let r = doc.resolve(v);
            let n = r.num();
            self.l.suyo |= matches!(&**k, b"CA" | b"ca" | b"BM" | b"SMask");
            match (&**k, n) {
                (b"LW", Some(n)) => Arc::make_mut(&mut self.gs.trazo).ancho = n.abs(),
                (b"LC", Some(n)) => Arc::make_mut(&mut self.gs.trazo).remate = (n as u8).min(2),
                (b"LJ", Some(n)) => Arc::make_mut(&mut self.gs.trazo).union = (n as u8).min(2),
                (b"ML", Some(n)) => Arc::make_mut(&mut self.gs.trazo).inglete = n,
                (b"CA", Some(n)) => self.gs.as_ = n.clamp(0.0, 1.0) as f32,
                (b"ca", Some(n)) => self.gs.af = n.clamp(0.0, 1.0) as f32,
                (b"D", _) => {
                    if let Some(a) = r.as_array() {
                        if let (Some(Obj::Array(g)), f) = (a.first().map(|g| doc.resolve(g)), a.get(1).and_then(|f| doc.resolve(f).num())) {
                            if self.c.guiones.len() > 1000 {
                                self.c.guiones.clear();
                            }
                            let haz = || Guion::new(g.iter().map(|x| doc.resolve(x).num().unwrap_or(0.0)));
                            let g = self.c.guiones.entry(Arc::as_ptr(&g) as usize).or_insert_with(|| (g.clone(), haz())).1.clone();
                            let t = Arc::make_mut(&mut self.gs.trazo);
                            t.guion = g;
                            t.fase = f.unwrap_or(0.0);
                        }
                    }
                }
                (b"TK", _) => self.gs.tk = r.bool().unwrap_or(true),
                (b"BM", _) => {
                    self.gs.bm = match &r {
                        Obj::Array(a) => a.iter().find_map(|o| doc.resolve(o).as_name().and_then(Mezcla::de)).unwrap_or_default(),
                        o => o.as_name().and_then(Mezcla::de).unwrap_or_default(),
                    }
                }
                (b"Font", _) => {
                    if let Some(a) = r.as_array() {
                        if a.len() >= 2 {
                            self.gs.fuente = Some(self.fuente(&a[0]));
                            self.gs.cuerpo = doc.resolve(&a[1]).num().unwrap_or(0.0);
                        }
                    }
                }
                (b"SMask", _) => {
                    self.gs.masc = match &r {
                        Obj::Dict(d) => self.mascara(d),
                        _ => None,
                    }
                }
                _ => {}
            }
        }
    }
    fn mascara(&mut self, d: &Arc<Dict>) -> Option<Arc<Mascara>> {
        let doc = self.c.doc;
        let g = doc.at(d, "G");
        let s = g.as_stream()?.clone();
        let luz = !doc.at(d, "S").is_name("Alpha");
        let ctm = self.gs.ctm;
        let mut h = DefaultHasher::new();
        (Arc::as_ptr(d) as usize, s.id.0, luz).hash(&mut h);
        huella_m(&ctm, &mut h);
        let clave = h.finish();
        if let Some(m) = self.c.mascaras.get(&clave).filter(|_| s.id.0 != 0) {
            return Some(m.clone());
        }
        let m = doc.matriz(&s.dict).por(&ctm);
        let l = self.compila(&s, Gs::new())?;
        let mut fondo = [0.0; 3];
        if luz {
            let gr = doc.at(&s.dict, "Group");
            let res = doc.at(&s.dict, "Resources");
            let cs = gr.as_dict().and_then(|g| Cs::new(doc, g.get("CS"), &res));
            match (doc.nums(&doc.at(d, "BC")), cs) {
                (Some(b), Some(cs)) => fondo = cs.rgb(&b),
                (Some(b), None) => {
                    fondo = match b.len() {
                        1 => Cs::Gris.rgb(&b),
                        3 => Cs::Rgb.rgb(&b),
                        4 => Cs::Cmyk.rgb(&b),
                        _ => fondo,
                    }
                }
                (None, Some(cs)) => fondo = cs.rgb(&cs.inicial()),
                _ => {}
            }
        }
        let tr = doc.at(d, "TR");
        let tr = if tr.is_null() || tr.is_name("Identity") {
            None
        } else {
            Funcion::new(doc, &tr).map(|f| {
                Box::new(std::array::from_fn(|i| {
                    let mut o = [0.0; crate::function::MAX_SAL];
                    f.eval(&[i as f64 / 255.0], &mut o[..f.salidas.clamp(1, crate::function::MAX_SAL)]);
                    o[0].clamp(0.0, 1.0) as f32
                }))
            })
        };
        let r = Arc::new(Mascara { l, m, luz, fondo, tr, id: nuevo_id() });
        self.c.mascaras.insert(clave, r.clone());
        Some(r)
    }
    pub(super) fn degradado(&mut self, o: &Obj) -> Option<Arc<Degradado>> {
        let id = if let Obj::Ref(n, _) = o { *n } else { 0 };
        if id != 0 {
            if let Some(s) = self.c.degradados.get(&id) {
                return s.clone();
            }
        }
        let s = Degradado::new(self.c.doc, o, &self.res).map(Arc::new);
        if id != 0 {
            self.c.degradados.insert(id, s.clone());
        }
        s
    }
    pub(super) fn patron(&mut self, o: &Obj, color: crate::color::Rgb) -> Option<Tinta> {
        let doc = self.c.doc;
        let r = doc.resolve(o);
        let d = r.as_dict()?.clone();
        let m = doc.matriz(&d);
        if doc.at(&d, "PatternType").int() == Some(2) {
            let s = self.degradado(d.get("Shading"))?;
            if let Obj::Dict(e) = doc.at(&d, "ExtGState") {
                // trae su estado gráfico: se pinta como con `sh`, en un grupo que se ve con lo de debajo (11.6.7)
                let mut i = Interp::new(self.c, Gs::new(), Obj::Null);
                i.estado_ext(&e);
                let est = i.estado(i.gs.af, i.gs.bm, i.gs.masc.clone());
                if !i.l.estados[est as usize].llano() {
                    i.emite(Que::Degradado { s, m: Box::new(M::ID), fondo: true }, Rect::TODO, est);
                    return Some(Tinta::Mosaico(Arc::new(Mosaico { l: i.fin(), m, caja: Rect::TODO, px: 0.0, py: 0.0 })));
                }
            }
            return Some(Tinta::Degradado(s, m));
        }
        let s = r.as_stream()?;
        let caja = doc.caja(&d, "BBox")?;
        let paso = |k: &str, def: f64| doc.at(&d, k).num().filter(|x| *x != 0.0 && x.is_finite()).unwrap_or(def).abs();
        let (px, py) = (paso("XStep", caja.w()), paso("YStep", caja.h()));
        let mut gs = Gs::new();
        let sin_color = doc.at(&d, "PaintType").int() == Some(2);
        if sin_color {
            gs.f.tinta = Tinta::Color(color);
            gs.s.tinta = Tinta::Color(color);
        }
        let h = gs.huella(&self.res, d.has("Resources"));
        let clave = (s.id.0 as u64 | 1 << 40, h);
        let l = match self.c.formas.get(&clave).filter(|_| s.id.0 != 0) {
            Some(l) => l.clone(),
            None => {
                if self.c.en_curso.contains(&clave.0) && s.id.0 != 0 || self.c.en_curso.len() > 2000 {
                    return None;
                }
                self.c.en_curso.push(clave.0);
                let b = doc.stream(s);
                let res = if d.has("Resources") { doc.at(&d, "Resources") } else { self.res.clone() };
                let mut i = Interp::new(self.c, gs, res);
                // el recorte de la caja lo hace quien dibuja las celdas, con cada una ya entera
                i.sin_color = sin_color;
                i.corre(&b);
                let l = i.fin();
                self.c.en_curso.pop();
                self.c.formas.insert(clave, l.clone());
                l
            }
        };
        if l.items.is_empty() || px <= 0.0 || py <= 0.0 {
            return Some(Tinta::Nada);
        }
        Some(Tinta::Mosaico(Arc::new(Mosaico { l, m, caja, px, py })))
    }
    pub(super) fn fuente(&mut self, o: &Obj) -> Arc<Fuente> {
        let doc = self.c.doc;
        let id = if let Obj::Ref(n, _) = o { *n } else { 0 };
        if id != 0 {
            if let Some(f) = doc.cachés.fuentes.lock().unwrap().get(&id) {
                return f.clone();
            }
        }
        let r = doc.resolve(o);
        let d = r.as_dict().cloned().unwrap_or_default();
        let dir = Arc::as_ptr(&d) as usize;
        if id == 0 {
            if let Some((_, f)) = self.c.directas.get(&dir) {
                return f.clone();
            }
        }
        let f = Arc::new(Fuente::new(doc, &d));
        if id != 0 {
            doc.cachés.fuentes.lock().unwrap().insert(id, f.clone());
        } else {
            self.c.directas.insert(dir, (d, f.clone()));
        }
        f
    }
}
