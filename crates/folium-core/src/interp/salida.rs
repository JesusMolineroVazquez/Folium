//! Lo que se va poniendo en la lista: trazados, recortes y objetos de texto.
use super::*;
use crate::path::{RECTANGULO, caja_trazo};

/// Los datos de la lista ya acabada.
pub(crate) fn cuenta(mut l: Lista) -> Arc<Lista> {
    let mut r = Rect::NADA;
    let mut peso = 0.0;
    let mut llana = l.estados.iter().all(|e| e.mezcla == Mezcla::Normal);
    let mut vistos = vec![false; l.clips.len()];
    for (n, i) in l.items.iter().enumerate() {
        let mut k = i.clip;
        while k != 0 {
            let c = &mut l.clips[k as usize - 1];
            c.hasta = n as u32;
            // de su padre hay que sacarlo la primera vez
            k = if std::mem::replace(&mut vistos[k as usize - 1], true) { 0 } else { c.padre };
        }
        r = r.une(&de32(&i.caja));
        peso += match &i.que {
            Que::Relleno { t, tinta, .. } | Que::Trazo { t, tinta, .. } => {
                let p = if let Tinta::Mosaico(p) = &l.tintas[*tinta as usize] { p.l.peso } else { 0.0 };
                1.0 + t.np as f64 * 0.05 + p
            }
            Que::Rect { tinta, .. } => {
                let p = if let Tinta::Mosaico(p) = &l.tintas[*tinta as usize] { p.l.peso } else { 0.0 };
                1.2 + p
            }
            Que::Glifos { de, a, .. } => (a - de) as f64,
            Que::Degradado { s, .. } => s.peso(),
            Que::Forma { l, .. } | Que::Grupo { l, .. } => {
                llana &= l.llana;
                1.0 + l.peso
            }
            _ => 2.0,
        };
    }
    let mut bloques = HashMap::new();
    for i in &l.items {
        if let Que::Relleno { t, .. } | Que::Trazo { t, .. } = &i.que {
            if t.no > 4096 {
                bloques.insert(t.o, l.tz(t).en_bloques());
            }
        }
    }
    l.bloques = bloques;
    for e in &l.estados {
        if let Some(m) = &e.masc {
            peso += m.l.peso;
        }
    }
    l.caja = r;
    l.peso = peso;
    l.llana = llana;
    l.id = nuevo_id();
    l.items.shrink_to_fit();
    l.rects.shrink_to_fit();
    l.pts.shrink_to_fit();
    l.ops.shrink_to_fit();
    Arc::new(l)
    
}

impl<'a, 'b> Interp<'a, 'b> {
    pub(super) fn caja_clip(&self) -> Rect {
        if self.gs.clip == 0 {
            Rect::TODO
        } else {
            self.l.clips[self.gs.clip as usize - 1].caja
        }
    }
    pub(super) fn estado(&mut self, alfa: f32, bm: Mezcla, masc: Option<Arc<Mascara>>) -> u32 {
        if alfa == 1.0 && bm == Mezcla::Normal && masc.is_none() {
            if let Some(i) = self.est_llano {
                return i;
            }
            let e = Estado { alfa, mezcla: bm, masc: None };
            for (i, x) in self.l.estados.iter().enumerate().rev().take(16) {
                if x.igual(&e) {
                    self.est_llano = Some(i as u32);
                    return i as u32;
                }
            }
            self.l.estados.push(e);
            let i = self.l.estados.len() as u32 - 1;
            self.est_llano = Some(i);
            return i;
        }
        let e = Estado { alfa, mezcla: bm, masc };
        for (i, x) in self.l.estados.iter().enumerate().rev().take(16) {
            if x.igual(&e) {
                return i as u32;
            }
        }
        self.l.estados.push(e);
        self.l.estados.len() as u32 - 1
    }
    pub(super) fn emite(&mut self, que: Que, caja: Rect, est: u32) {
        let c = caja.corta(&self.caja_clip());
        if c.vacio() || self.n_ocultas > 0 {
            return;
        }
        self.l.items.push(Item { que, clip: self.gs.clip, est, caja: caja32(&c) });
    }
    pub(super) fn tinta(&mut self, trazo: bool) -> Option<u32> {
        let t = if trazo { &self.gs.s.tinta } else { &self.gs.f.tinta };
        let igual = |a: &Tinta, b: &Tinta| match (a, b) {
            (Tinta::Color(a), Tinta::Color(b)) => a == b,
            (Tinta::Mosaico(a), Tinta::Mosaico(b)) => Arc::ptr_eq(a, b),
            (Tinta::Degradado(a, m), Tinta::Degradado(b, n)) => Arc::ptr_eq(a, b) && m == n,
            _ => false,
        };
        if let Tinta::Nada = t {
            return None;
        }
        for (i, x) in self.l.tintas.iter().enumerate().rev().take(8) {
            if igual(x, t) {
                return Some(i as u32);
            }
        }
        self.l.tintas.push(t.clone());
        Some(self.l.tintas.len() as u32 - 1)
    }
    pub(super) fn trazo(&mut self) -> u32 {
        let m = self.gs.ctm.lineal();
        if let Some((t, n)) = self.l.trazos.last() {
            if *t == *self.gs.trazo && *n == m {
                return self.l.trazos.len() as u32 - 1;
            }
        }
        self.l.trazos.push(((*self.gs.trazo).clone(), m));
        self.l.trazos.len() as u32 - 1
    }
    /// Pinta `p` (ya en el espacio de la lista).
    pub(super) fn pinta(&mut self, p: &Path, relleno: Option<bool>, trazo: bool) {
        if p.vacio() || self.n_ocultas > 0 {
            return;
        }
        let junto = relleno.is_some() && trazo && (self.gs.af != 1.0 || self.gs.as_ != 1.0 || self.gs.bm != Mezcla::Normal || self.gs.masc.is_some());
        if junto {
            // relleno y borde cuentan como un solo objeto
            let gs = self.gs.clone();
            let mut i = Interp::new(self.c, gs.clone(), Obj::Null);
            i.gs.clip = 0;
            i.gs.masc = None;
            i.pinta_suelto(p, relleno, false);
            i.pinta_suelto(p, None, true);
            let l = i.fin();
            let caja = l.caja;
            let e = self.estado(1.0, Mezcla::Normal, gs.masc);
            self.emite(Que::Grupo { l, m: Box::new(M::ID), aislado: false, ko: true }, caja, e);
            return;
        }
        if relleno.is_some() {
            self.pinta_suelto(p, relleno, false);
        }
        if trazo {
            self.pinta_suelto(p, None, true);
        }
    }
    fn pinta_suelto(&mut self, p: &Path, relleno: Option<bool>, trazo: bool) {
        let Some(tinta) = self.tinta(trazo) else { return };
        let mut caja = p.caja();
        if trazo {
            caja = caja_trazo(&caja, &self.gs.trazo, &self.gs.ctm);
        }
        if caja.corta(&self.caja_clip()).vacio() {
            return;
        }
        let (bm, masc) = (self.gs.bm, self.gs.masc.clone());
        if relleno.is_some() && !trazo && self.gs.af == 1.0 && bm == Mezcla::Normal && masc.is_none() {
            if let Some(r) = p.t().como_rect() {
                return self.rectangulo(r, tinta);
            }
        }
        let (t, _) = self.l.mete(p, &M::ID);
        let e = self.estado(if trazo { self.gs.as_ } else { self.gs.af }, bm, masc);
        let que = if trazo { Que::Trazo { t, trazo: self.trazo(), tinta } } else { Que::Relleno { t, par: relleno.unwrap_or(false), tinta, sueltos: false } };
        self.emite(que, caja, e);
    }
    /// Un rectángulo opaco. Los que van seguidos, del mismo color y pegados, se juntan en un solo trazado: sin rendijas entre ellos
    /// y sin repetir trabajo.
    pub(super) fn rectangulo(&mut self, r: Rect, tinta: u32) {
        let caja = r.corta(&self.caja_clip());
        if caja.vacio() || self.n_ocultas > 0 {
            return;
        }
        if let Some((i, n)) = self.rects {
            if i + 1 == self.l.items.len() && n < 200_000 {
                let it = &mut self.l.items[i];
                let c = de32(&it.caja);
                let junto = c.crece(1e-3).corta(&caja);
                if !junto.vacio() && it.clip == self.gs.clip {
                    match &mut it.que {
                        Que::Relleno { t, tinta: t2, .. }
                            if *t2 == tinta && (t.o + t.no) as usize == self.l.ops.len() && (t.p + t.np) as usize == self.l.pts.len() =>
                        {
                            self.l.ops.extend_from_slice(&RECTANGULO);
                            self.l.pts.extend_from_slice(&[(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)]);
                            t.no += 5;
                            t.np += 4;
                            it.caja = caja32(&c.une(&caja));
                            self.rects = Some((i, n + 1));
                            return;
                        }
                        Que::Rect { i: ri, tinta: t2 } if *t2 == tinta => {
                            let r0 = self.l.rects[*ri as usize];
                            if *ri as usize + 1 == self.l.rects.len() {
                                self.l.rects.pop();
                            }
                            let t = Trozo { o: self.l.ops.len() as u32, no: 10, p: self.l.pts.len() as u32, np: 8 };
                            self.l.ops.extend_from_slice(&RECTANGULO);
                            self.l.ops.extend_from_slice(&RECTANGULO);
                            self.l.pts.extend_from_slice(&[
                                (r0.x0, r0.y0), (r0.x1, r0.y0), (r0.x1, r0.y1), (r0.x0, r0.y1),
                                (r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1),
                            ]);
                            it.que = Que::Relleno { t, par: false, tinta, sueltos: true };
                            it.caja = caja32(&c.une(&caja));
                            self.rects = Some((i, n + 1));
                            return;
                        }
                        _ => {}
                    }
                }
            }
        }
        let idx = self.l.rects.len() as u32;
        self.l.rects.push(r);
        let e = self.estado(1.0, Mezcla::Normal, None);
        self.l.items.push(Item { que: Que::Rect { i: idx, tinta }, clip: self.gs.clip, est: e, caja: caja32(&caja) });
        self.rects = Some((self.l.items.len() - 1, 1));
    }
    /// Acaba un objeto de texto. Si es translúcido y hay letras que se pisan, cuenta como una sola figura (ISO 32000-1, 9.3.8).
    pub(super) fn cierra_texto(&mut self) {
        let Some(de) = self.texto.take() else { return };
        if !self.gs.tk || de >= self.l.items.len() {
            return;
        }
        let v = &self.l.items[de..];
        let est = |i: &Item| &self.l.estados[i.est as usize];
        // una letra que se rellena y se traza es un grupo que lleva la opacidad dentro
        let por_dentro = |i: &Item| matches!(i.que, Que::Grupo { ko: true, .. });
        if v.iter().all(|i| est(i).llano() && !por_dentro(i)) || v.iter().any(|i| i.clip != v[0].clip) {
            return;
        }
        // ¿se pisa algo?
        let mut cajas: Vec<Rect> = vec![];
        for i in v {
            match &i.que {
                Que::Glifos { f, m, de, a, .. } => {
                    for p in &self.l.letras[*de as usize..*a as usize] {
                        let g = f.glifo(p.gid).caja;
                        let k = p.ex as f64;
                        cajas.push(Rect::new(g.x0 * k, g.y0, g.x1 * k, g.y1).con(&M::new(m[0] as f64, m[1] as f64, m[2] as f64, m[3] as f64, p.x, p.y)));
                    }
                }
                _ => cajas.push(de32(&i.caja)),
            }
        }
        let lejos = if cajas.len() > 1000 { 4 } else { usize::MAX };
        let pisa = cajas.iter().enumerate().any(|(i, a)| {
            cajas[i + 1..].iter().take(lejos).any(|b| {
                let c = a.corta(b);
                !c.vacio() && c.w() > 0.01 * a.w().min(b.w()) && c.h() > 0.01 * a.h().min(b.h())
            })
        });
        if !pisa {
            return;
        }
        let igual = v.iter().all(|i| i.est == v[0].est && !por_dentro(i));
        let (clip, e0) = (v[0].clip, v[0].est);
        let viejos = self.l.items.split_off(de);
        let mut l = Lista::default();
        let (mut et, mut tt, mut rt) = (HashMap::new(), HashMap::new(), HashMap::new());
        let s = &self.l;
        let mut caja = Rect::NADA;
        for mut i in viejos {
            caja = caja.une(&de32(&i.caja));
            i.clip = 0;
            i.est = *et.entry(i.est).or_insert_with(|| {
                l.estados.push(if igual { Estado { alfa: 1.0, mezcla: Mezcla::Normal, masc: None } } else { s.estados[i.est as usize].clone() });
                l.estados.len() as u32 - 1
            });
            let mut tinta = |k: &mut u32, l: &mut Lista| {
                *k = *tt.entry(*k).or_insert_with(|| {
                    l.tintas.push(s.tintas[*k as usize].clone());
                    l.tintas.len() as u32 - 1
                })
            };
            let trozo = |t: &mut Trozo, l: &mut Lista| {
                let z = s.tz(t);
                let n = Trozo { o: l.ops.len() as u32, p: l.pts.len() as u32, ..*t };
                l.ops.extend_from_slice(z.ops);
                l.pts.extend_from_slice(z.p);
                *t = n;
            };
            match &mut i.que {
                Que::Relleno { t, tinta: k, .. } => {
                    trozo(t, &mut l);
                    tinta(k, &mut l);
                }
                Que::Rect { i: ri, tinta: k } => {
                    let n = l.rects.len() as u32;
                    l.rects.push(s.rects[*ri as usize]);
                    *ri = n;
                    tinta(k, &mut l);
                }
                Que::Trazo { t, trazo, tinta: k } => {
                    trozo(t, &mut l);
                    tinta(k, &mut l);
                    *trazo = *rt.entry(*trazo).or_insert_with(|| {
                        l.trazos.push(s.trazos[*trazo as usize].clone());
                        l.trazos.len() as u32 - 1
                    });
                }
                Que::Glifos { de, a, tinta: k, .. } => {
                    let n = l.letras.len() as u32;
                    l.letras.extend_from_slice(&s.letras[*de as usize..*a as usize]);
                    (*de, *a) = (n, n + *a - *de);
                    tinta(k, &mut l);
                }
                Que::Plantilla { tinta: k, .. } => tinta(k, &mut l),
                _ => {}
            }
            l.items.push(i);
        }
        let l = cuenta(l);
        let est = if igual { e0 } else { self.estado(1.0, Mezcla::Normal, None) };
        self.l.items.push(Item { que: Que::Grupo { l, m: Box::new(M::ID), aislado: igual, ko: !igual }, clip, est, caja: caja32(&caja) });
    }
    pub(super) fn recorta(&mut self, p: Path, par: bool) {
        let padre = self.caja_clip();
        let caja = if p.vacio() { Rect::NADA } else { p.caja() };
        let que = match p.t().como_rect() {
            Some(r) => {
                if r.x0 <= padre.x0 && r.y0 <= padre.y0 && r.x1 >= padre.x1 && r.y1 >= padre.y1 {
                    return;
                }
                Clip::Rect(r)
            }
            None => {
                // recortar dos veces por el mismo sitio no recorta más
                if self.gs.clip != 0 {
                    if let Clip::Path(q, e) = &self.l.clips[self.gs.clip as usize - 1].que {
                        if *e == par && q.ops == p.ops && q.p == p.p {
                            return;
                        }
                    }
                }
                Clip::Path(p, par)
            }
        };
        self.l.clips.push(Nodo { padre: self.gs.clip, que, caja: caja.corta(&padre), hasta: 0 });
        self.gs.clip = self.l.clips.len() as u32;
    }
    pub(super) fn cierra_path(&mut self, relleno: Option<bool>, trazo: bool) {
        let p = std::mem::take(&mut self.path);
        self.pinta(&p, relleno, trazo);
        if let Some(par) = self.recorte.take() {
            self.recorta(p, par);
        } else {
            // se reaprovecha la memoria
            self.path = p;
            self.path.ops.clear();
            self.path.p.clear();
        }
    }
}
