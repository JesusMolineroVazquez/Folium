//! El texto: para dibujarlo y para leerlo.
use super::*;
use crate::texto::{Armador, Suelta};
use std::collections::HashSet;

/// Lo que hace falta para sacar el texto de una página en vez de dibujarla.
pub(super) struct Lector {
    pub(super) base: M,
    pub(super) armador: Armador,
    /// Letras que han pasado, aunque caigan fuera de la página.
    vistas: usize,
    /// Los formularios en los que no hay letras, y los bytes de los demás que ya se han leído.
    mudos: HashSet<u32>,
    gasto: usize,
}
impl Lector {
    pub(super) fn nuevo(base: &M, ancho: f64, alto: f64) -> Lector {
        Lector { base: *base, armador: Armador::nuevo(ancho, alto), vistas: 0, mudos: HashSet::new(), gasto: 0 }
    }
}
const GASTO: usize = 1 << 29;
/// Las veces que se pinta una letra encima de sí misma: a partir de ahí ya no oscurece más.
const ENCIMA: usize = 1 << 14;

/// Una letra de las de un byte, con su avance y su caja ya en la lista: solo falta ponerla en su sitio.
#[derive(Clone, Copy)]
struct Tipo {
    gid: u32,
    ex: f32,
    hecha: bool,
    /// Lo que avanza, en la dirección de la línea.
    av: (f64, f64),
    /// Desde el origen de la letra; al revés si no se pinta.
    caja: Rect,
}
/// Las letras de una fuente, con todo lo demás de lo que dependen: suelen servir para muchas cadenas seguidas.
#[derive(Default)]
pub(super) struct Compuesta {
    fuente: usize,
    con: [f64; 12],
    tipos: Vec<Tipo>,
}

/// Los operadores que cambian el texto o su sitio.
pub(super) fn de_texto(k: &[u8]) -> bool {
    matches!(
        k,
        b"q" | b"Q" | b"cm" | b"gs" | b"Do" | b"BMC" | b"BDC" | b"EMC" | b"BT" | b"Tc" | b"Tw" | b"Tz" | b"TL" | b"Ts" | b"Tr" | b"Tf" | b"Td" | b"TD" | b"Tm" | b"T*" | b"Tj" | b"'" | b"\"" | b"TJ"
    )
}

impl<'a, 'b> Interp<'a, 'b> {
    pub(super) fn salto(&mut self, x: f64, y: f64) {
        self.tlm = M::tras(x, y).por(&self.tlm);
        self.tm = self.tlm;
    }
    /// `Tm`.
    pub(super) fn coloca(&mut self, v: &[f64; 6]) {
        self.tm = M::de(v).unwrap_or(M::ID);
        self.tlm = self.tm;
    }
    #[inline]
    pub(super) fn avanza(&mut self, x: f64, y: f64) {
        self.tm.e += x * self.tm.a + y * self.tm.c;
        self.tm.f += x * self.tm.b + y * self.tm.d;
    }
    pub(super) fn muestra_ultimo(&mut self) {
        if let (Some(Obj::Str(s)), Some(f)) = (self.ops.pop(), self.gs.fuente.clone()) {
            self.muestra(&f, &s);
        }
    }
    pub(super) fn muestra(&mut self, f: &Arc<Fuente>, s: &[u8]) {
        if self.c.lector.is_some() {
            return self.lee(f, s);
        }
        let (cuerpo, th, tc, tw) = (self.gs.cuerpo, self.gs.th, self.gs.tc, self.gs.tw);
        let modo = if self.n_ocultas > 0 { 3 } else { self.gs.modo };
        // del glifo (1 = cuerpo) a la lista, sin la posición
        let base = M::new(cuerpo * th, 0.0, 0.0, cuerpo, 0.0, self.gs.alza);
        let lin = base.por(&self.tm).por(&self.gs.ctm);
        let mut letras = std::mem::take(&mut self.vistos.letras);
        letras.clear();
        if f.t3.is_some() {
            for s in f.trozos(s) {
                f.letras(s, |l| letras.push(l));
                for l in letras.drain(..) {
                    // la norma dice que el modo no cuenta aquí (9.3.6), pero todos los lectores esconden el texto invisible
                    if modo != 3 {
                        self.glifo_t3(f, l);
                    }
                    self.avanza((l.ancho * cuerpo + tc + if l.cod == 32 { tw } else { 0.0 }) * th, 0.0);
                }
            }
            self.vistos.letras = letras;
            return;
        }
        let rellena = matches!(modo, 0 | 2 | 4 | 6);
        let traza = matches!(modo, 1 | 2 | 5 | 6);
        let recorta = modo >= 4;
        let de = self.l.letras.len();
        let mut caja = Rect::NADA;
        let m32 = [lin.a as f32, lin.b as f32, lin.c as f32, lin.d as f32];
        let llano = rellena && !traza && !recorta && !f.vertical;
        // solo si pintar más veces lo mismo acaba por no cambiar nada
        let tope = if matches!(self.gs.bm, Mezcla::Normal) { (ENCIMA as f64 / self.gs.af.clamp(0.01, 1.0) as f64) as usize } else { usize::MAX };
        let (mut previa, mut iguales) = ((NADA, 0.0, 0.0), 0);
        let hecho = llano && tope > 0 && self.pone(f, s, &lin, tope, &mut caja);
        for s in f.trozos(if hecho { &[] } else { s }) {
            f.letras(s, |l| letras.push(l));
            for l in letras.drain(..) {
                if llano && l.vert == (0.0, 0.0) {
                    // casi siempre es así, y es lo mismo que abajo
                    if l.gid != NADA {
                        if let Some(g) = self.vistos.caja(f, l.gid) {
                            let (x, y) = self.gs.ctm.ap(self.gs.alza * self.tm.c + self.tm.e, self.gs.alza * self.tm.d + self.tm.f);
                            let ex = l.ex as f64;
                            let (x0, x1) = (g.x0 * ex, g.x1 * ex);
                            let (ax, bx, ay, by) = (lin.a * x0, lin.a * x1, lin.b * x0, lin.b * x1);
                            let (cx, dx, cy, dy) = (lin.c * g.y0, lin.c * g.y1, lin.d * g.y0, lin.d * g.y1);
                            if g.x0 <= g.x1 && g.y0 <= g.y1 {
                                caja.mas(x + ax.min(bx) + cx.min(dx), y + ay.min(by) + cy.min(dy));
                                caja.mas(x + ax.max(bx) + cx.max(dx), y + ay.max(by) + cy.max(dy));
                            }
                            iguales = if previa == (l.gid, x, y) { iguales + 1 } else { 0 };
                            previa = (l.gid, x, y);
                            if iguales < tope {
                                self.l.letras.push(Pos { gid: l.gid, ex: l.ex, x, y });
                            }
                        }
                    }
                    let esp = tc + if l.n == 1 && l.cod == 32 { tw } else { 0.0 };
                    self.avanza((l.ancho * cuerpo + esp) * th, 0.0);
                    continue;
                }
                // origen del glifo, en la lista
                let (vx, vy) = (l.vert.0 as f64, l.vert.1 as f64);
                let p = M::new(1.0, 0.0, 0.0, 1.0, -vx * cuerpo * th, self.gs.alza - vy * cuerpo).por(&self.tm);
                let (x, y) = self.gs.ctm.ap(p.e, p.f);
                if l.gid != NADA && modo != 3 {
                    let g = f.glifo(l.gid);
                    if !g.path.vacio() {
                        let ex = l.ex as f64;
                        if traza || recorta {
                            let mg = M::new(lin.a * ex, lin.b * ex, lin.c, lin.d, x, y);
                            let q = g.path.con(&mg);
                            if traza {
                                Arc::make_mut(&mut self.gs.trazo).letra = true;
                                self.pinta(&q, if rellena { Some(false) } else { None }, true);
                                Arc::make_mut(&mut self.gs.trazo).letra = false;
                            }
                            if recorta {
                                self.clip_texto.get_or_insert_with(Path::default).junta(&q, &M::ID);
                            }
                        }
                        if rellena && !traza {
                            let b = Rect::new(g.caja.x0 * ex, g.caja.y0, g.caja.x1 * ex, g.caja.y1).con(&M { e: x, f: y, ..lin });
                            caja = caja.une(&b);
                            self.l.letras.push(Pos { gid: l.gid, ex: l.ex, x, y });
                        }
                    }
                }
                let esp = tc + if l.n == 1 && l.cod == 32 { tw } else { 0.0 };
                if f.vertical {
                    self.avanza(0.0, l.ancho * cuerpo + esp);
                } else {
                    self.avanza((l.ancho * cuerpo + esp) * th, 0.0);
                }
            }
        }
        self.vistos.letras = letras;
        let a = self.l.letras.len();
        if a == de {
            return;
        }
        let visible = !caja.corta(&self.caja_clip()).vacio();
        let Some(tinta) = self.tinta(false).filter(|_| visible) else {
            self.l.letras.truncate(de);
            return;
        };
        let e = self.estado(self.gs.af, self.gs.bm, self.gs.masc.clone());
        let c = caja32(&caja.corta(&self.caja_clip()));
        if let Some(Item { que: Que::Glifos { f: f2, m, de: d2, a: a2, tinta: t2 }, clip, est, caja }) = self.l.items.last_mut() {
            if Arc::ptr_eq(f, f2) && *m == m32 && *a2 as usize == de && *t2 == tinta && *clip == self.gs.clip && *est == e && a - (*d2 as usize) < 300 {
                *a2 = a as u32;
                for i in 0..2 {
                    caja[i] = caja[i].min(c[i]);
                    caja[i + 2] = caja[i + 2].max(c[i + 2]);
                }
                return;
            }
        }
        self.l.items.push(Item { que: Que::Glifos { f: f.clone(), m: m32, de: de as u32, a: a as u32, tinta }, clip: self.gs.clip, est: e, caja: c });
    }
    /// Lo que hace `muestra` con cada letra, para las de un byte que solo se rellenan, que son casi todas. Falso si la fuente es de las
    /// otras, y entonces no ha hecho nada.
    fn pone(&mut self, f: &Fuente, s: &[u8], lin: &M, tope: usize, caja: &mut Rect) -> bool {
        let Some(t) = f.tabla() else { return false };
        let (g, tm) = (&self.gs, self.tm);
        let con = [g.cuerpo, g.th, g.tc, g.tw, lin.a, lin.b, lin.c, lin.d, tm.a, tm.b, tm.c, tm.d];
        let (v, k) = &mut self.vistos.compuestas;
        if let Some(i) = v.iter().position(|c| c.fuente == f.id && c.con == con && !c.tipos.is_empty()) {
            *k = i;
        } else {
            *k = (*k + 1) % v.len();
            let c = &mut v[*k];
            (c.fuente, c.con) = (f.id, con);
            c.tipos.clear();
            c.tipos.resize(256, Tipo { gid: NADA, ex: 1.0, hecha: false, av: (0.0, 0.0), caja: Rect::NADA });
        }
        let k = *k;
        let mut comp = std::mem::take(&mut v[k]);
        for c in s {
            let (o, l) = (&mut comp.tipos[*c as usize], &t[*c as usize]);
            if o.hecha {
                continue;
            }
            (o.hecha, o.ex) = (true, l.ex);
            if let Some(g) = self.vistos.caja(f, l.gid).filter(|_| l.gid != NADA) {
                o.gid = l.gid;
                let ex = l.ex as f64;
                let (x0, x1) = (g.x0 * ex, g.x1 * ex);
                let (ax, bx, ay, by) = (lin.a * x0, lin.a * x1, lin.b * x0, lin.b * x1);
                let (cx, dx, cy, dy) = (lin.c * g.y0, lin.c * g.y1, lin.d * g.y0, lin.d * g.y1);
                if g.x0 <= g.x1 && g.y0 <= g.y1 {
                    o.caja = Rect::new(ax.min(bx) + cx.min(dx), ay.min(by) + cy.min(dy), ax.max(bx) + cx.max(dx), ay.max(by) + cy.max(dy));
                }
            }
            let g = &self.gs;
            let esp = g.tc + if l.n == 1 && l.cod == 32 { g.tw } else { 0.0 };
            let x = (l.ancho * g.cuerpo + esp) * g.th;
            o.av = (x * tm.a, x * tm.b);
        }
        let (ctm, sube) = (self.gs.ctm, (self.gs.alza * tm.c, self.gs.alza * tm.d));
        let (mut e, mut f) = (tm.e, tm.f);
        let (mut previa, mut iguales) = ((NADA, 0.0, 0.0), 0);
        self.l.letras.reserve(s.len());
        for c in s {
            let o = &comp.tipos[*c as usize];
            if o.gid != NADA {
                let (x, y) = ctm.ap(sube.0 + e, sube.1 + f);
                caja.mas(x + o.caja.x0, y + o.caja.y0);
                caja.mas(x + o.caja.x1, y + o.caja.y1);
                iguales = if previa == (o.gid, x, y) { iguales + 1 } else { 0 };
                previa = (o.gid, x, y);
                if iguales < tope {
                    self.l.letras.push(Pos { gid: o.gid, ex: o.ex, x, y });
                }
            }
            e += o.av.0;
            f += o.av.1;
        }
        (self.tm.e, self.tm.f) = (e, f);
        self.vistos.compuestas.0[k] = comp;
        true
    }
    fn glifo_t3(&mut self, f: &Arc<Fuente>, l: Letra) {
        let t = f.t3.as_ref().unwrap();
        let Some(s) = t.procs.get(&(l.cod as u8)) else { return };
        let base = M::new(self.gs.cuerpo * self.gs.th, 0.0, 0.0, self.gs.cuerpo, 0.0, self.gs.alza);
        let m = t.matriz.por(&base).por(&self.tm).por(&self.gs.ctm);
        let mut gs = self.gs.clone();
        gs.ctm = M::ID;
        gs.clip = 0;
        gs.masc = None;
        gs.modo = 0;
        (gs.af, gs.as_, gs.bm) = (1.0, 1.0, Mezcla::Normal);
        Self::rebasa(&mut gs, &m);
        let Some(mut lista) = self.compila_t3(f, l.cod as u8, s, gs.clone()) else { return };
        let suyo = lista.suyo;
        if suyo {
            // pone su propia opacidad, fusión o máscara: las de fuera son solo con las que empieza
            (gs.af, gs.as_, gs.bm, gs.masc) = (self.gs.af, self.gs.as_, self.gs.bm, self.masc_dentro(&m));
            let Some(d) = self.compila_t3(f, l.cod as u8, s, gs) else { return };
            lista = d;
        }
        if lista.items.is_empty() {
            return;
        }
        if suyo {
            self.l.suyo = true;
            let (caja, e) = (lista.caja.con(&m), self.estado(1.0, Mezcla::Normal, None));
            self.emite(Que::Forma { l: lista, m: Box::new(m) }, caja, e);
            return;
        }
        let e = self.estado(self.gs.af, self.gs.bm, self.gs.masc.clone());
        let caja = lista.caja.con(&m);
        let b = Box::new(m);
        let que = if self.l.estados[e as usize].llano() { Que::Forma { l: lista, m: b } } else { Que::Grupo { l: lista, m: b, aislado: false, ko: false } };
        self.emite(que, caja, e);
    }
    fn compila_t3(&mut self, f: &Fuente, cod: u8, s: &Stream, gs: Gs) -> Option<Arc<Lista>> {
        let rec = &f.t3.as_ref()?.recursos;
        let clave = ((f.id as u64) << 8 | cod as u64 | 1 << 50, gs.huella(&self.res, !rec.is_null()));
        if let Some(l) = self.c.formas.get(&clave) {
            return Some(l.clone());
        }
        if self.c.en_curso.contains(&clave.0) || self.c.en_curso.len() > 2000 {
            return None;
        }
        self.c.en_curso.push(clave.0);
        let b = self.c.doc.stream(s);
        let res = if rec.is_null() { self.res.clone() } else { rec.clone() };
        let mut i = Interp::new(self.c, gs, res);
        i.corre(&b);
        let l = i.fin();
        self.c.en_curso.pop();
        self.c.formas.insert(clave, l.clone());
        Some(l)
    }
    /// Lo de `muestra`, cuando lo que se quiere son las letras.
    fn lee(&mut self, f: &Fuente, s: &[u8]) {
        let (cuerpo, th, tc, tw) = (self.gs.cuerpo, self.gs.th, self.gs.tc, self.gs.tw);
        let oculto = self.n_ocultas > 0;
        let mut letras = std::mem::take(&mut self.vistos.letras);
        letras.clear();
        for s in f.trozos(s) {
            f.letras(s, |l| letras.push(l));
            let Some(lec) = &mut self.c.lector else { return };
            lec.vistas += letras.len();
            let calla = oculto || lec.armador.lleno() || lec.vistas > 8 * crate::texto::TOPE;
            for l in letras.drain(..) {
                let esp = tc + if l.n == 1 && l.cod == 32 || f.t3.is_some() && l.cod == 32 { tw } else { 0.0 };
                if !calla {
                    let m = self.tm.por(&self.gs.ctm);
                    let av = l.ancho * cuerpo;
                    let (v, dir, tras) = if f.vertical { (m.vec(0.0, av), m.vec(0.0, -1.0), esp) } else { (m.vec(av * th, 0.0), m.vec(cuerpo * th, 0.0), esp * th) };
                    let tras = m.vec(if f.vertical { 0.0 } else { tras }, if f.vertical { tras } else { 0.0 });
                    let largo = v.0.hypot(v.1);
                    // hacia donde se lee: negativo si se arrima a la siguiente
                    let tras = if largo > 0.0 { (tras.0 * v.0 + tras.1 * v.1) / largo } else { 0.0 };
                    let alto = if f.vertical { m.vec(cuerpo, 0.0) } else { m.vec(0.0, cuerpo * f.em) };
                    let mut s = Suelta { c: ' ', p: m.ap(0.0, self.gs.alza), av: v, dir, alto, sube: f.sube, baja: f.baja, tras };
                    // las ligaduras se reparten el ancho
                    let mut cs = [' '; 16];
                    let mut n = 0;
                    f.texto(&l, |c| {
                        if n < 16 {
                            cs[n] = c;
                            n += 1;
                        }
                    });
                    // y en árabe y en hebreo la primera es la de la derecha
                    if n > 1 && crate::texto::es_rtl(cs[0]) {
                        cs[..n].reverse();
                    }
                    let k = n.max(1) as f64;
                    s.av = (v.0 / k, v.1 / k);
                    for (i, c) in cs[..n].iter().enumerate() {
                        s.c = *c;
                        s.tras = if i + 1 == n { tras } else { 0.0 };
                        lec.armador.pon(&s);
                        s.p.0 += s.av.0;
                        s.p.1 += s.av.1;
                    }
                }
                let (x, y) = if f.vertical { (0.0, l.ancho * cuerpo + esp) } else { ((l.ancho * cuerpo + esp) * th, 0.0) };
                self.tm.e += x * self.tm.a + y * self.tm.c;
                self.tm.f += x * self.tm.b + y * self.tm.d;
            }
        }
        self.vistos.letras = letras;
    }
    pub(super) fn lee_forma(&mut self, s: &Arc<Stream>, m: M) {
        let doc = self.c.doc;
        let clave = s.id.0 as u64;
        let Some(l) = &self.c.lector else { return };
        let antes = l.vistas;
        if l.gasto > GASTO || l.armador.lleno() || self.c.en_curso.len() > 2000 || clave != 0 && (l.mudos.contains(&s.id.0) || self.c.en_curso.contains(&clave)) {
            return;
        }
        let b = doc.stream(s);
        let res = if s.dict.has("Resources") { doc.at(&s.dict, "Resources") } else { self.res.clone() };
        let gs = Gs { ctm: m, ..self.gs.clone() };
        self.c.en_curso.push(clave);
        Interp::new(self.c, gs, res).corre(&b);
        self.c.en_curso.pop();
        if let Some(l) = &mut self.c.lector {
            l.gasto += b.len() + 256;
            if l.vistas == antes && clave != 0 {
                l.mudos.insert(s.id.0);
            }
        }
    }
}
