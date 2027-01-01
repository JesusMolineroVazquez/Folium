//! Pintar lo cubierto por un trazado, un rectángulo o una capa.
use super::*;
use crate::path::{Aristas, contorno};

/// Con menos píxeles que estos de una raya a la siguiente, un rayado se ve como un tono, y las rayas van con el grosor que tienen: a
/// píxel entero cada una, saldría casi macizo.
const APRETADO: f64 = 4.0;

impl<'a> Pintor<'a> {
    /// Cobertura de un trazado relleno, en `self.cob`.
    pub(super) fn cubre(&mut self, p: crate::path::Tz, m: &M, par: bool, sueltos: bool, r: IRect) {
        let mut a = Aristas::new(r.f());
        a.v = std::mem::take(&mut self.segs);
        a.v.clear();
        match if sueltos && self.exacto == 0 && m.recta() { p.con_rayas(m, self.menudo) } else { None } {
            Some(p) => a.relleno(p.t(), &M::ID, 0.1),
            None => a.relleno(p, m, 0.1),
        }
        self.ras.rellena(&a.v, par, r, &mut self.cob);
        self.segs = a.v;
    }
    /// Cobertura de un trazo. `paso` dice, si es de un rayado, a qué distancia va una raya de la siguiente.
    pub(super) fn cubre_trazo(&mut self, p: crate::path::Tz, mp: &M, t: &Trazo, m: &M, r: IRect, paso: impl Fn() -> Option<f32>) -> (f32, bool) {
        let mut a = Aristas::new(r.f());
        a.v = std::mem::take(&mut self.segs);
        a.hueco = std::mem::take(&mut self.bits);
        a.v.clear();
        let (e, z) = (m.estira().0, self.menudo);
        let ancho = t.ancho.abs() * e;
        // tan fina que es como si no tuviera grosor: siempre va a un píxel
        let nada = 0.01 * z;
        let fino = if ancho < z && self.exacto == 0 && !t.letra && m.casi_conforme(0.02) { p.al_centro(mp, z) } else { None };
        let fino = fino.filter(|_| ancho < nada || paso().is_none_or(|d| d as f64 * mp.estira().0 >= APRETADO * z));
        let raya = fino.is_some();
        let o = match fino {
            Some(p) => {
                // los puntos ya van en píxeles; los guiones, en las unidades de antes
                let (u, t) = (M::new(e, 0.0, 0.0, e, 0.0, 0.0), Trazo { ancho: z / e, ..t.clone() });
                contorno(p.t(), &M::ID, &t, &u, 0.0, &mut a)
            }
            None => contorno(p, mp, t, m, if ancho < nada { z } else { 0.0 }, &mut a),
        };
        match a.tapado {
            Some(t) => {
                self.cob.de_bits(&t);
                self.bits = t.d;
            }
            None => {
                self.ras.rellena(&a.v, false, r, &mut self.cob);
                self.bits = a.hueco;
            }
        }
        self.segs = a.v;
        (o as f32, raya)
    }
    /// Un relleno liso y opaco de todo lo que deja el recorte: se pinta el borde, y lo de dentro queda pendiente.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn perezoso(&mut self, l: &Lista, it: &Item, m: &M, rec: &Recorte, r: IRect, est: &Estado, capa: &mut Capa) -> bool {
        let Some(k) = &rec.m else { return false };
        let (tinta, qr) = match &it.que {
            Que::Rect { i, tinta } => (*tinta, Some(l.rects[*i as usize])),
            Que::Relleno { t, tinta, .. } => (*tinta, l.tz(t).como_rect()),
            _ => return false,
        };
        let Tinta::Color(c) = &l.tintas[tinta as usize] else { return false };
        if k.f.is_empty() || !est.llano() || capa.ko || capa.forma.is_some() || capa.juntas.is_some() || capa.borde.is_some() || !m.recta() {
            return false;
        }
        let Some(q) = qr else { return false };
        let (q, f) = (q.con(m).corta(&rec.r), r.f());
        if q.x0 > f.x0 || q.y0 > f.y0 || q.x1 < f.x1 || q.y1 < f.y1 {
            return false;
        }
        let w = capa.r.w();
        if capa.pend.is_empty() {
            capa.pend.resize(capa.r.h(), (0, 0, [0.0; 3]));
        }
        let s = [c[0], c[1], c[2], 1.0];
        for y in r.y0..r.y1 {
            // de la máscara a la capa
            let dx = k.r.x0 - capa.r.x0;
            let mf = &k.d[(y - k.r.y0) as usize * k.r.w()..];
            let [a, b, la, lb] = k.f[(y - k.r.y0) as usize].map(|x| x + dx);
            let (ra, rb) = (r.x0 - capa.r.x0, r.x1 - capa.r.x0);
            let (a, b) = (a.max(ra), b.min(rb));
            if a >= b {
                continue;
            }
            let (la, lb) = (la.clamp(a, b), lb.clamp(a, b));
            let j = (y - capa.r.y0) as usize;
            let fila = &mut capa.px[j * w..(j + 1) * w];
            let p = &mut capa.pend[j];
            // lo que estaba pendiente y no se tapa del todo
            let v = [p.2[0], p.2[1], p.2[2], 1.0];
            let (x, y) = if la < lb { (la, lb) } else { (p.1, p.1) };
            for (i, f) in [(p.0, p.1.min(x)), (p.0.max(y), p.1)] {
                if i < f {
                    fila[i as usize..f as usize].fill(v);
                }
            }
            *p = if la < lb { (la, lb, *c) } else { (0, 0, *c) };
            let (x, y) = if la < lb { (la, lb) } else { (b, b) };
            for (i, f) in [(a, x), (y, b)] {
                if i < f {
                    for (p, k) in fila[i as usize..f as usize].iter_mut().zip(&mf[(i - dx) as usize..]) {
                        for t in 0..4 {
                            p[t] += (s[t] - p[t]) * k;
                        }
                    }
                }
            }
        }
        true
    }
    /// Pinta la cobertura que hay en `self.cob`.
    pub(super) fn pinta_cob(&mut self, rec: &Recorte, t: &Tinta, m: &M, est: &Estado, opac: f32, capa: &mut Capa) {
        let cob = std::mem::take(&mut self.cob);
        let tapa = |s: &mut Self, src: &Fuente, capa: &mut Capa| {
            let mut fila = std::mem::take(&mut s.fila);
            for j in 0..cob.r.h() {
                let (a, b, c) = cob.fila(j);
                if a >= b {
                    continue;
                }
                let (y, x) = (cob.r.y0 + j as i32, cob.r.x0 + a as i32);
                fila.clear();
                fila.extend_from_slice(c);
                rec.aplica(y, x, &mut fila);
                compon(capa, rec, y, x, &fila, src, est.alfa * opac, est.mezcla);
            }
            s.fila = fila;
        };
        match t {
            Tinta::Color(c) => tapa(self, &Fuente::Solido(*c), capa),
            Tinta::Nada => {}
            _ => {
                // solo se calcula el fondo donde haga falta
                let mut r = IRect::new(i32::MAX, i32::MAX, i32::MIN, i32::MIN);
                for j in 0..cob.r.h() {
                    let (a, b, _) = cob.fila(j);
                    if a < b {
                        let y = cob.r.y0 + j as i32;
                        r = IRect::new(r.x0.min(cob.r.x0 + a as i32), r.y0.min(y), r.x1.max(cob.r.x0 + b as i32), y + 1);
                    }
                }
                if r.x0 < r.x1 {
                    let c = self.relleno_raro(t, m, r, capa);
                    tapa(self, &Fuente::Capa(&c), capa);
                    self.suelta(c);
                }
            }
        }
        self.cob = cob;
    }
    /// Pinta el rectángulo del recorte.
    pub(super) fn pinta_rect(&mut self, rec: &Recorte, r: IRect, t: &Tinta, m: &M, est: &Estado, capa: &mut Capa) {
        let r = r.corta(&rec.r.enteros());
        if r.vacio() {
            return;
        }
        if let Tinta::Color(c) = t {
            if rec.m.is_none() && est.llano() && !capa.ko && capa.forma.is_none() && capa.juntas.is_none() && capa.borde.is_none() {
                let s = [c[0], c[1], c[2], 1.0];
                let w = capa.r.w();
                let ix0 = (rec.r.x0.ceil() as i32).clamp(r.x0, r.x1);
                let ix1 = (rec.r.x1.floor() as i32).clamp(ix0, r.x1);
                for y in r.y0..r.y1 {
                    let ky = (rec.r.y1.min(y as f64 + 1.0) - rec.r.y0.max(y as f64)) as f32;
                    let ky = if ky < 0.9999 { ky.max(0.0) } else { 1.0 };
                    if ky == 0.0 {
                        continue;
                    }
                    let base = (y - capa.r.y0) as usize * w;
                    let px = &mut capa.px[base..base + w];
                    for x in r.x0..ix0 {
                        let mut k = ky;
                        if rec.r.x0 > x as f64 {
                            k *= (x as f64 + 1.0 - rec.r.x0).max(0.0) as f32;
                        }
                        if rec.r.x1 < x as f64 + 1.0 {
                            k *= (rec.r.x1 - x as f64).max(0.0) as f32;
                        }
                        capa.medios += (k > 0.004 && k < 0.996) as u64;
                        let p = &mut px[(x - capa.r.x0) as usize];
                        for t in 0..4 {
                            p[t] += (s[t] - p[t]) * k;
                        }
                    }
                    if ix0 < ix1 {
                        let seg = &mut px[(ix0 - capa.r.x0) as usize..(ix1 - capa.r.x0) as usize];
                        if ky == 1.0 {
                            seg.fill(s);
                        } else {
                            if ky > 0.004 && ky < 0.996 {
                                capa.medios += (ix1 - ix0) as u64;
                            }
                            for p in seg {
                                for t in 0..4 {
                                    p[t] += (s[t] - p[t]) * ky;
                                }
                            }
                        }
                    }
                    for x in ix1..r.x1 {
                        let mut k = ky;
                        if rec.r.x0 > x as f64 {
                            k *= (x as f64 + 1.0 - rec.r.x0).max(0.0) as f32;
                        }
                        if rec.r.x1 < x as f64 + 1.0 {
                            k *= (rec.r.x1 - x as f64).max(0.0) as f32;
                        }
                        capa.medios += (k > 0.004 && k < 0.996) as u64;
                        let p = &mut px[(x - capa.r.x0) as usize];
                        for t in 0..4 {
                            p[t] += (s[t] - p[t]) * k;
                        }
                    }
                }
                return;
            }
        }
        let tmp;
        let src = match t {
            Tinta::Nada => return,
            Tinta::Color(c) => {
                tmp = None;
                Fuente::Solido(*c)
            }
            _ => {
                tmp = Some(self.relleno_raro(t, m, r, capa));
                Fuente::Capa(tmp.as_ref().unwrap())
            }
        };
        let mut fila = std::mem::take(&mut self.fila);
        for y in r.y0..r.y1 {
            fila.clear();
            fila.resize(r.w(), 1.0);
            rec.aplica(y, r.x0, &mut fila);
            compon(capa, rec, y, r.x0, &fila, &src, est.alfa, est.mezcla);
        }
        self.fila = fila;
        if let Some(c) = tmp {
            self.suelta(c);
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pinta_capa(&mut self, rec: &Recorte, r: IRect, c: &Capa, alfa: f32, bm: Mezcla, capa: &mut Capa) {
        let r = r.corta(&c.r).corta(&rec.r.enteros());
        if r.vacio() {
            return;
        }
        let src = Fuente::Capa(c);
        let mut fila = std::mem::take(&mut self.fila);
        for y in r.y0..r.y1 {
            fila.clear();
            fila.resize(r.w(), 1.0);
            rec.aplica(y, r.x0, &mut fila);
            compon(capa, rec, y, r.x0, &fila, &src, alfa, bm);
        }
        self.fila = fila;
    }
}
