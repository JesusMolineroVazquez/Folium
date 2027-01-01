//! Las letras, con su caché.
use super::*;
use crate::font::Fuente as Letras;
use std::sync::OnceLock;

/// Cobertura de un glifo ya dibujado.
pub(super) struct CobGlifo {
    x: i32,
    y: i32,
    w: usize,
    pub(super) d: Vec<u8>,
}
pub(super) type ClaveGlifo = (usize, u32, [u32; 4], u32, u8);

struct CacheGlifos {
    m: [Mutex<(crate::rapido::Mapa<ClaveGlifo, Arc<CobGlifo>>, usize)>; 16],
}

fn glifos() -> &'static CacheGlifos {
    static C: OnceLock<CacheGlifos> = OnceLock::new();
    C.get_or_init(|| CacheGlifos { m: std::array::from_fn(|_| Default::default()) })
}

/// Lo más que ocupa cada una de las 16 partes de la caché de glifos.
const TOPE_GLIFOS: usize = 2 << 20;
const MIOS: usize = 1024;

impl<'a> Pintor<'a> {
    /// Letras mucho más pequeñas que un píxel: cada una deja su tinta en el píxel en el que cae. Solas no se ven, pero miles sí, y
    /// redondeadas de una en una se perderían. No si alguna es mucho más grande que su cuerpo.
    #[allow(clippy::too_many_arguments)]
    fn motas(&mut self, f: &Arc<Letras>, l: &M, v: &[Pos], src: &Fuente, m: &M, est: &Estado, rec: &Recorte, r: IRect, capa: &mut Capa) -> bool {
        let mide = (l.a * l.d - l.b * l.c).abs() as f32;
        // ni todas juntas llegan a mover un píxel
        if mide * v.len() as f32 <= 1e-7 {
            return true;
        }
        // la tinta y el centro de las últimas letras, que casi siempre se repiten
        let mut vistas = [(u32::MAX, 0.0f32, (0.0f64, 0.0f64)); 64];
        let mut motas = std::mem::take(&mut self.motas);
        motas.clear();
        for p in v {
            let d = &mut vistas[p.gid as usize % 64];
            if d.0 != p.gid {
                let g = f.glifo(p.gid);
                let c = g.caja.con(l);
                if c.w() > 0.5 || c.h() > 0.5 {
                    return false;
                }
                *d = (p.gid, g.tinta() * mide, if c.vacio() { (0.0, 0.0) } else { ((c.x0 + c.x1) / 2.0, (c.y0 + c.y1) / 2.0) });
            }
            let q = m.ap(p.x, p.y);
            let (x, y) = (q.0 + d.2.0, q.1 + d.2.1);
            if !(x >= r.x0 as f64 && x < r.x1 as f64 && y >= r.y0 as f64 && y < r.y1 as f64) {
                continue;
            }
            let (x, y, k) = (x.floor() as i32, y.floor() as i32, d.1 * p.ex.abs());
            match motas.last_mut() {
                Some(u) if (u.0, u.1) == (x, y) => u.2 += k,
                _ => motas.push((x, y, k)),
            }
        }
        for (x, y, k) in &motas {
            // como si se hubieran puesto una a una
            let mut k = [-(-k).exp_m1()];
            rec.aplica(*y, *x, &mut k);
            compon(capa, rec, *y, *x, &k, src, est.alfa, est.mezcla);
        }
        self.motas = motas;
        true
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn glifos(&mut self, f: &Arc<Letras>, ml: &[f32; 4], v: &[Pos], t: &Tinta, m: &M, est: &Estado, rec: &Recorte, r: IRect, capa: &mut Capa) {
        let l = M::new(ml[0] as f64, ml[1] as f64, ml[2] as f64, ml[3] as f64, 0.0, 0.0).por(&m.lineal());
        let (g, _) = l.estira();
        if !(g > 0.0) || !g.is_finite() {
            return;
        }
        let solido = if let Tinta::Color(c) = t { Some(*c) } else { None };
        if g > 160.0 || solido.is_none() {
            for p in v {
                let gl = f.glifo(p.gid);
                let q = m.ap(p.x, p.y);
                let k = p.ex as f64;
                let mt = M::new(l.a * k, l.b * k, l.c, l.d, q.0, q.1);
                let c = gl.caja.con(&mt).enteros().corta(&r);
                if !c.vacio() {
                    self.cubre(gl.path.t(), &mt, false, false, c);
                    self.pinta_cob(rec, t, m, est, 1.0, capa);
                }
            }
            return;
        }
        let src = Fuente::Solido(solido.unwrap());
        if g < 0.25 && self.motas(f, &l, v, &src, m, est, rec, r, capa) {
            return;
        }
        let lm = [l.a, l.b, l.c, l.d].map(|x| (x as f32).to_bits());
        let mut fila = std::mem::take(&mut self.fila);
        let mut mios = std::mem::take(&mut self.mios);
        mios.resize(MIOS, None);
        const Q: f64 = 4.0;
        for p in v {
            let q = m.ap(p.x, p.y);
            if !(q.0 > -1e8 && q.0 < 1e8 && q.1 > -1e8 && q.1 < 1e8) {
                continue;
            }
            let (qx, qy) = ((q.0 * Q).round(), (q.1 * Q).round());
            let (ex, ey) = ((qx / Q).floor(), (qy / Q).floor());
            let (fx, fy) = (qx - ex * Q, qy - ey * Q);
            let clave: ClaveGlifo = (f.id, p.gid, lm, p.ex.to_bits(), (fx * Q + fy) as u8);
            // primero los que acaba de usar este hilo, sin esperar a los demás
            let mio = &mut mios[(p.gid as usize ^ f.id.wrapping_mul(37) ^ (clave.4 as usize) << 6) % MIOS];
            let vale = mio.as_ref().is_some_and(|m| m.0 == clave);
            if !vale {
                let parte = &glifos().m[(p.gid as usize ^ f.id ^ clave.4 as usize) & 15];
                let hecho = parte.lock().unwrap().0.get(&clave).cloned();
                let g = match hecho {
                    Some(g) => g,
                    None => {
                        let gl = f.glifo(p.gid);
                        let k = p.ex as f64;
                        let mt = M::new(l.a * k, l.b * k, l.c, l.d, fx / Q, fy / Q);
                        let c = gl.caja.con(&mt).enteros();
                        let mut d = vec![0u8; c.area()];
                        if c.area() > 0 {
                            self.cubre(gl.path.t(), &mt, false, false, c);
                            for y in 0..c.h() {
                                let (a, b, k) = self.cob.fila(y);
                                for (o, k) in d[y * c.w() + a..y * c.w() + b.max(a)].iter_mut().zip(k) {
                                    *o = (k * 255.0 + 0.5) as u8;
                                }
                            }
                        }
                        // si no llega a verse nada, no hay nada que poner
                        let w = if d.iter().all(|x| *x == 0) { 0 } else { c.w() };
                        let g = Arc::new(CobGlifo { x: c.x0, y: c.y0, w, d });
                        let mut h = parte.lock().unwrap();
                        h.1 += g.d.len() + 128;
                        if h.1 > TOPE_GLIFOS {
                            h.0.clear();
                            h.1 = g.d.len() + 128;
                        }
                        h.0.insert(clave, g.clone());
                        g
                    }
                };
                *mio = Some((clave, g));
            }
            let g = &mio.as_ref().unwrap().1;
            if g.w == 0 {
                continue;
            }
            let (x, y) = (g.x + ex as i32, g.y + ey as i32);
            let c = IRect::new(x, y, x + g.w as i32, y + (g.d.len() / g.w) as i32).corta(&r);
            if c.vacio() {
                continue;
            }
            for yy in c.y0..c.y1 {
                let i = (yy - y) as usize * g.w + (c.x0 - x) as usize;
                fila.clear();
                fila.extend(g.d[i..i + c.w()].iter().map(|v| *v as f32 * (1.0 / 255.0)));
                rec.aplica(yy, c.x0, &mut fila);
                compon(capa, rec, yy, c.x0, &fila, &src, est.alfa, est.mezcla);
            }
        }
        self.mios = mios;
        self.fila = fila;
    }
}
