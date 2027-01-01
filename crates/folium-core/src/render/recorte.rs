//! Lo que dejan pasar los recortes y las máscaras.
use super::*;

/// Lo que deja pasar el recorte en vigor.
#[derive(Clone)]
pub(super) struct Recorte {
    /// Rectángulo exacto, en píxeles.
    pub(super) r: Rect,
    pub(super) ir: IRect,
    pub(super) m: Option<Rc<Masc>>,
    /// Lleva dentro una máscara blanda: lo que deja pasar ya no es la parte del píxel que se ocupa.
    pub(super) suave: bool,
}

#[derive(Clone)]
pub(super) struct Masc {
    pub(super) r: IRect,
    pub(super) d: Vec<f32>,
    /// De cada fila: desde dónde y hasta dónde deja pasar algo, y desde dónde y hasta dónde lo deja pasar todo. Vacío si no se sabe.
    pub(super) f: Vec<[i32; 4]>,
}

impl Masc {
    pub(super) fn de(r: IRect, d: Vec<f32>) -> Masc {
        let f = d.chunks_exact(r.w().max(1)).map(|c| {
            let Some(a) = c.iter().position(|v| *v > 0.0) else { return [0; 4] };
            let b = c.iter().rposition(|v| *v > 0.0).unwrap() + 1;
            let (p, q) = llena(&c[a..b]);
            [a, b, a + p, a + q].map(|x| x as i32)
        });
        Masc { r, f: f.collect(), d }
    }
}

impl Recorte {
    pub(super) fn de(r: IRect) -> Recorte {
        Recorte { r: r.f(), ir: r, m: None, suave: false }
    }
    /// Multiplica `c`, que empieza en (x, y), por el recorte.
    #[inline]
    pub(super) fn aplica(&self, y: i32, x: i32, c: &mut [f32]) {
        let ky = (self.r.y1.min(y as f64 + 1.0) - self.r.y0.max(y as f64)) as f32;
        if ky < 0.9999 {
            let ky = ky.max(0.0);
            for v in c.iter_mut() {
                *v *= ky;
            }
        }
        let x1 = x + c.len() as i32;
        if self.r.x0 > x as f64 {
            for (i, v) in c.iter_mut().enumerate() {
                let k = (x as f64 + i as f64 + 1.0 - self.r.x0) as f32;
                if k >= 1.0 {
                    break;
                }
                *v *= k.max(0.0);
            }
        }
        if self.r.x1 < x1 as f64 {
            for (i, v) in c.iter_mut().enumerate().rev() {
                let k = (self.r.x1 - (x as f64 + i as f64)) as f32;
                if k >= 1.0 {
                    break;
                }
                *v *= k.max(0.0);
            }
        }
        if let Some(m) = &self.m {
            let w = m.r.w();
            let i = (y - m.r.y0) as usize * w + (x - m.r.x0) as usize;
            for (v, k) in c.iter_mut().zip(&m.d[i..i + (x1 - x) as usize]) {
                *v *= k;
            }
        }
    }
}

/// El primer tramo del todo cubierto: desde qué posición y hasta cuál.
#[inline]
fn llena(c: &[f32]) -> (usize, usize) {
    let Some(a) = c.iter().position(|v| *v == 1.0) else { return (0, 0) };
    if c[c.len() - 1] == 1.0 && c[a..].iter().all(|v| *v == 1.0) {
        return (a, c.len());
    }
    (a, a + c[a..].iter().position(|v| *v != 1.0).unwrap())
}

pub(super) fn nodo_caja(r: &Rect) -> Nodo {
    Nodo { padre: 0, que: Clip::Rect(*r), caja: *r, hasta: 0 }
}

impl<'a> Pintor<'a> {
    pub(super) fn recorte(&mut self, l: &Lista, k: u32, i: u32, m: &M, base: &Recorte, clips: &mut Vec<(u32, Recorte)>) -> Recorte {
        if k == 0 {
            return base.clone();
        }
        // se busca hacia arriba el primero que ya esté hecho
        let mut cadena = vec![];
        let mut n = k;
        let mut r = loop {
            if n == 0 {
                break base.clone();
            }
            if let Some(p) = clips.iter().rposition(|c| c.0 == n) {
                // si nadie más lo va a usar, se cambia sobre él mismo
                if n != k && l.clips[n as usize - 1].hasta <= i {
                    break clips.remove(p).1;
                }
                break clips[p].1.clone();
            }
            cadena.push(n);
            n = l.clips[n as usize - 1].padre;
        };
        for n in cadena.into_iter().rev() {
            if !r.ir.vacio() {
                r = self.recorta(r, &l.clips[n as usize - 1], m);
            }
            // los de en medio de la cadena, solo si harán falta
            if n == k || l.clips[n as usize - 1].hasta > i {
                if clips.len() >= 8 {
                    clips.remove(0);
                }
                clips.push((n, r.clone()));
            }
        }
        r
    }
    pub(super) fn recorta(&mut self, a: Recorte, n: &Nodo, m: &M) -> Recorte {
        let vacio = Recorte { r: Rect::NADA, ir: IRect::NADA, m: None, suave: false };
        let c = n.caja.con(m);
        if c.vacio() {
            return vacio;
        }
        let (p, par);
        let tmp;
        match &n.que {
            Clip::Rect(r) if m.recta() => {
                let q = a.r.corta(&r.con(m));
                if q.vacio() || q.w() <= 0.0 || q.h() <= 0.0 {
                    return vacio;
                }
                return Recorte { ir: a.ir.corta(&q.enteros()), r: q, ..a };
            }
            Clip::Rect(r) => {
                tmp = Path::rect(r);
                (p, par) = (&tmp, false);
            }
            Clip::Path(q, e) => (p, par) = (q, *e),
        }
        let ir = a.ir.corta(&p.caja().con(m).enteros());
        if ir.vacio() {
            return vacio;
        }
        self.cubre(p.t(), m, par, false, ir);
        let Some(rc) = a.m else {
            let w = ir.w();
            let mut d = vec![0.0; ir.area()];
            let mut f = Vec::with_capacity(ir.h());
            for y in 0..ir.h() {
                let (x0, x1, c) = self.cob.fila(y);
                if x0 < x1 {
                    d[y * w + x0..y * w + x1].copy_from_slice(c);
                    let (p, q) = llena(c);
                    f.push([x0 as i32, x1 as i32, (x0 + p) as i32, (x0 + q) as i32]);
                } else {
                    f.push([0; 4]);
                }
            }
            return Recorte { ir, m: Some(Rc::new(Masc { r: ir, d, f })), ..a };
        };
        // sobre la que había: solo cambia lo que el trazado nuevo no cubre entero
        let mut k = Rc::try_unwrap(rc).unwrap_or_else(|rc| (*rc).clone());
        let w = k.r.w();
        if k.f.is_empty() {
            k.f = k.d.chunks_exact(w).map(|_| [0, w as i32, 0, 0]).collect();
        }
        let dx = ir.x0 - k.r.x0;
        for y in 0..ir.h() {
            let j = y + (ir.y0 - k.r.y0) as usize;
            let (x0, x1, c) = self.cob.fila(y);
            let fila = &mut k.d[j * w..(j + 1) * w];
            let [oa, ob, ola, olb] = k.f[j];
            let (na, nb) = (x0 as i32 + dx, x1 as i32 + dx);
            let (a, b) = (oa.max(na), ob.min(nb));
            if x0 >= x1 || a >= b {
                fila[oa as usize..ob as usize].fill(0.0);
                k.f[j] = [0; 4];
                continue;
            }
            fila[oa as usize..a as usize].fill(0.0);
            fila[b as usize..ob as usize].fill(0.0);
            let (p, q) = llena(c);
            let (la, lb) = (na + p as i32, na + q as i32);
            for (p, q) in [(a, la.min(b)), (lb.max(a), b)] {
                if p < q {
                    for (v, c) in fila[p as usize..q as usize].iter_mut().zip(&c[(p - na) as usize..]) {
                        *v *= c;
                    }
                }
            }
            let (la, lb) = (la.max(ola), lb.min(olb));
            k.f[j] = [a, b, la.min(lb.max(la)), lb.max(la)];
        }
        Recorte { ir, m: Some(Rc::new(k)), r: a.r, suave: a.suave }
    }
    /// Multiplica el recorte por una máscara blanda.
    pub(super) fn con_mascara(&mut self, rec: &Recorte, ms: &Mascara, m: &M, r: IRect) -> Recorte {
        let mt = ms.m.por(m);
        // vista desde formularios distintos, la misma cambia en los últimos decimales
        let (f, q) = (|x: f64| x as f32 as f64, |x: f64| (x * 1024.0).round());
        let clave = (ms.id, clave_m(&M::new(f(mt.a), f(mt.b), f(mt.c), f(mt.d), q(mt.e), q(mt.f))));
        let hecha = self.masc.iter().find(|x| x.0 == clave && r.dentro(&x.1.r)).map(|x| x.1.clone());
        let k = match hecha {
            Some(k) => k,
            None => {
                let mut c = self.capa(rec.ir);
                let bal = std::mem::replace(&mut self.baldosa, usize::MAX);
                let cmyk = std::mem::replace(&mut self.cmyk, ms.l.cmyk == Some(true));
                c.cmyk = self.cmyk;
                self.lista(&ms.l, &mt, &Recorte::de(rec.ir), &mut c);
                (self.baldosa, self.cmyk) = (bal, cmyk);
                let luz = |c: &[f32]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
                let lf = luz(&ms.fondo);
                let d = c
                    .px
                    .iter()
                    .map(|p| {
                        let v = if ms.luz { luz(p) + lf * (1.0 - p[3]) } else { p[3] };
                        match &ms.tr {
                            Some(t) => {
                                let x = v.clamp(0.0, 1.0) * 255.0;
                                let i = (x as usize).min(254);
                                t[i] + (t[i + 1] - t[i]) * (x - i as f32)
                            }
                            None => v,
                        }
                    })
                    .collect();
                self.suelta(c);
                let k = Rc::new(Masc { r: rec.ir, d, f: vec![] });
                if self.masc.len() >= 4 {
                    self.masc.remove(0);
                }
                self.masc.push((clave, k.clone()));
                k
            }
        };
        // se junta con la del recorte
        let mut d = Vec::with_capacity(r.area());
        for y in r.y0..r.y1 {
            let i = (y - k.r.y0) as usize * k.r.w() + (r.x0 - k.r.x0) as usize;
            let f = &k.d[i..i + r.w()];
            match &rec.m {
                Some(q) => {
                    let j = (y - q.r.y0) as usize * q.r.w() + (r.x0 - q.r.x0) as usize;
                    d.extend(f.iter().zip(&q.d[j..]).map(|(a, b)| a * b));
                }
                None => d.extend_from_slice(f),
            }
        }
        Recorte { r: rec.r, ir: r, m: Some(Rc::new(Masc { r, d, f: vec![] })), suave: true }
    }
}
