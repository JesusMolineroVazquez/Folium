//! Componer la ventana con las teselas hechas.
use super::*;
use crate::taller::{en_pixeles, Clave, Tesela, LADO};
use folium_core::hoja::{de_golpe, PAPEL_NOCHE};

/// De qué va marcado cada píxel.
const SELECCION: u8 = 1;
const HALLADO: u8 = 2;
const ACTUAL: u8 = 3;
const FONDO: u32 = 0xFFE4E5E8;
const FONDO_NOCHE: u32 = 0xFF0A0A0B;

/// Rellena un cuadrilátero convexo.
fn rellena(m: &mut [u8], w: usize, h: usize, q: &[(f64, f64); 4], c: u8) {
    let (y0, y1) = q.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
    for y in (y0.round().max(0.0) as usize)..(y1.round().clamp(0.0, h as f64) as usize) {
        let v = (y as f64 + 0.5).clamp(y0, y1);
        let (mut a, mut b) = (f64::MAX, f64::MIN);
        for i in 0..4 {
            let (p, r) = (q[i], q[(i + 1) % 4]);
            if p.1.min(r.1) <= v && v <= p.1.max(r.1) {
                let xs = if p.1 == r.1 { [p.0, r.0] } else { [p.0 + (r.0 - p.0) * (v - p.1) / (r.1 - p.1); 2] };
                for x in xs {
                    a = a.min(x);
                    b = b.max(x);
                }
            }
        }
        let (a, b) = (a.round().clamp(0.0, w as f64) as usize, b.round().clamp(0.0, w as f64) as usize);
        if a < b {
            m[y * w..][a..b].fill(c);
        }
    }
}

impl Vista {
    /// Las páginas que se ven y dónde caen en la ventana: (página, x, y, ancho, alto).
    pub fn visibles(&self) -> Vec<(usize, i64, i64, usize, usize)> {
        if self.de_una {
            return self.plano.de_fila(self.fila).map(|i| self.caja(i)).collect();
        }
        let mut v = vec![];
        let mut i = self.plano.en(self.y / self.escala);
        while i < self.paginas() {
            let q = self.caja(i);
            if q.2 >= self.h as i64 {
                break;
            }
            v.push(q);
            i += 1;
        }
        v
    }
    fn caja(&self, i: usize) -> (usize, i64, i64, usize, usize) {
        let (px, py) = self.plano.esquina(i);
        let (w, h) = en_pixeles(self.plano.medidas(i), self.escala);
        (i, (px * self.escala - self.x).round() as i64, (py * self.escala - self.y).round() as i64, w, h)
    }
    /// Las teselas que tocan la ventana, agrandada `margen` píxeles por arriba y por abajo.
    fn teselas(&self, (i, x, y, w, h): (usize, i64, i64, usize, usize), margen: i64, v: &mut Vec<Clave>) {
        let (l, mira) = (LADO as i64, self.mira(i));
        let (x0, x1) = ((-x).max(0) / l, (self.w as i64 - x).min(w as i64));
        let (y0, y1) = ((-y - margen).max(0) / l, (self.h as i64 + margen - y).min(h as i64));
        for ty in y0..(y1.max(0) + l - 1) / l {
            for tx in x0..(x1.max(0) + l - 1) / l {
                v.push(Clave { pagina: i as u32, escala: self.escala.to_bits(), x: tx as u16, y: ty as u16, noche: self.noche, mira, version: self.libro.version(i) });
            }
        }
    }
    /// Pinta la ventana en `sal` (azul, verde, rojo y opacidad) con lo que haya, y pide lo que falte. Verdadero si ya está todo.
    pub fn pinta(&mut self, sal: &mut [u32]) -> bool {
        self.pon_al_dia();
        let (w, h) = (self.w, self.h);
        if sal.len() < w * h {
            return true;
        }
        let sal = &mut sal[..w * h];
        sal.fill(if self.noche { FONDO_NOCHE } else { FONDO });
        let ven = self.visibles();
        let mut pide = vec![];
        let mut entero = true;
        let mut faltan = vec![];
        for q in &ven {
            let mut ks = vec![];
            self.teselas(*q, 0, &mut ks);
            let hechas: Vec<_> = ks.iter().map(|k| self.taller.toma(k)).collect();
            if hechas.iter().any(|t| t.is_none()) {
                entero = false;
                faltan.push(q.0);
                self.papel(sal, q);
                for (k, t) in self.taller.otras(q.0 as u32, self.mira(q.0), self.escala.to_bits(), self.noche, self.libro.version(q.0)) {
                    self.estira(sal, q, &k, &t);
                }
            }
            for (k, t) in ks.iter().zip(&hechas) {
                if let Some(t) = t {
                    self.pon(sal, q.1 + (k.x as usize * LADO) as i64, q.2 + (k.y as usize * LADO) as i64, t);
                }
            }
            let l = LADO as i64;
            let lejos = |k: &Clave| (2 * (q.1 + k.x as i64 * l) + l - w as i64).abs() + (2 * (q.2 + k.y as i64 * l) + l - h as i64).abs();
            pide.extend(ks.into_iter().map(|k| (lejos(&k), k)));
        }
        // primero lo del centro, que es donde se mira
        pide.sort_by_key(|p| p.0);
        let mut pide: Vec<Clave> = pide.into_iter().map(|p| p.1).collect();
        // las de al lado, por si se sigue avanzando
        if let (Some(a), Some(b)) = (ven.first(), ven.last()) {
            let m = self.h as i64;
            for q in &ven {
                self.teselas(*q, m, &mut pide);
            }
            for i in [Some(b.0 + 1), a.0.checked_sub(1), Some(b.0 + 2), a.0.checked_sub(2).filter(|_| self.reparto.doble)].into_iter().flatten().filter(|i| *i < self.paginas()) {
                self.teselas(self.caja(i), m, &mut pide);
            }
        }
        self.taller.pide(&pide);
        self.lector.pide(ven.iter().map(|q| q.0));
        if let (Some(r), Some(a), Some(b)) = (&self.recortes, ven.first(), ven.last()) {
            // también las de al lado: así, al llegar, ya están en su sitio
            let n = self.paginas();
            r.pide((a.0..=b.0).chain(b.0 + 1..b.0 + 4).chain((a.0.saturating_sub(3)..a.0).rev()).filter(|i| *i < n));
        }
        self.pinta_encima(sal, &ven, &faltan);
        self.marca_letras(sal, &ven);
        for q in ven.iter().filter(|q| self.marcadas.contains(&q.0)) {
            self.cinta(sal, q);
        }
        entero
    }
    /// Colorea lo seleccionado y lo encontrado.
    fn marca_letras(&mut self, sal: &mut [u32], ven: &[(usize, i64, i64, usize, usize)]) {
        let sel = self.seleccion();
        if sel.is_none() && self.busqueda.is_none() {
            return;
        }
        let mut m = std::mem::take(&mut self.marcas);
        m.clear();
        m.resize(self.w * self.h, 0);
        let mut algo = false;
        for &(i, x, y, w, h) in ven {
            // lo que aún no se ha leído saldrá cuando se lea
            let Some(t) = self.libro.texto_hecho(i) else { continue };
            let d = self.plano.medidas(i);
            let (kx, ky) = (w as f64 / d.0, h as f64 / d.1);
            let mira = self.mira(i).matriz(self.libro.medidas(i));
            let mut pon = |a: usize, b: usize, c: u8| {
                for q in t.cajas(a, b) {
                    algo = true;
                    let q: [(f64, f64); 4] = std::array::from_fn(|k| {
                        let p = mira.ap(q[2 * k] as f64, q[2 * k + 1] as f64);
                        (x as f64 + p.0 * kx, y as f64 + p.1 * ky)
                    });
                    rellena(&mut m, self.w, self.h, &q, c);
                }
            };
            if let Some(v) = self.busqueda.as_ref().and_then(|b| b.en(i)) {
                for (k, (a, b)) in v.iter().enumerate() {
                    if self.actual != Some((i, k)) {
                        pon(*a as usize, *b as usize, HALLADO);
                    }
                }
                if let Some((a, b)) = self.actual.filter(|c| c.0 == i).and_then(|c| v.get(c.1)) {
                    pon(*a as usize, *b as usize, ACTUAL);
                }
            }
            if let Some((a, b)) = sel.filter(|(a, b)| (a.0..=b.0).contains(&i)) {
                pon(if a.0 == i { a.1 } else { 0 }, if b.0 == i { b.1 } else { usize::MAX }, SELECCION);
            }
        }
        if algo {
            // como un rotulador: de día oscurece el papel y de noche lo aclara
            let c: [[u32; 3]; 3] = if self.noche { [[0x26, 0x4F, 0x86], [0x5C, 0x4C, 0x00], [0xA0, 0x55, 0x00]] } else { [[0x9E, 0xC7, 0xFF], [0xFF, 0xE4, 0x66], [0xFF, 0xA6, 0x3D]] };
            let gira = if self.noche { 0xFF } else { 0 };
            for (o, k) in sal.iter_mut().zip(&m) {
                if *k != 0 {
                    let c = &c[*k as usize - 1];
                    let f = |s: u32, c: u32| (((*o >> s & 255) ^ gira) * (c ^ gira) / 255 ^ gira) << s;
                    *o = 0xFF000000 | f(16, c[0]) | f(8, c[1]) | f(0, c[2]);
                }
            }
        }
        self.marcas = m;
    }
    /// La cinta de las páginas que tienen marcador, colgando de su esquina.
    fn cinta(&self, sal: &mut [u32], &(_, x, y, w, _): &(usize, i64, i64, usize, usize)) {
        let (a, l) = ((9.0 * self.normal) as i64, (19.0 * self.normal) as i64);
        let x0 = x + w as i64 - a - (11.0 * self.normal) as i64;
        for yy in y.max(0)..(y + l).min(self.h as i64) {
            for xx in x0.max(0)..(x0 + a).min(self.w as i64) {
                // acaba en dos picos
                let muesca = (a / 2 - (xx - x0 - a / 2).abs()).max(0);
                if yy - y < l - muesca {
                    sal[yy as usize * self.w + xx as usize] = 0xFFC8322B;
                }
            }
        }
    }
    /// Las páginas `v` enteras y en pequeño, para que quepan en `w`×`h`: lo que miden y, si ya está, el dibujo. Las que falten se
    /// dibujarán cuando no haya nada más urgente.
    pub fn miniaturas(&self, v: impl Iterator<Item = usize>, w: usize, h: usize) -> Vec<(usize, (usize, usize), Option<Arc<Tesela>>)> {
        let mira = Mira::nueva(self.giro, None);
        let claves: Vec<Clave> = v
            .filter(|i| *i < self.paginas())
            .map(|i| {
                let m = mira.medidas(self.originales.get(i).map_or((612.0, 792.0), |m| (m.0 as f64, m.1 as f64)));
                let escala = (w.min(LADO) as f64 / m.0).min(h.min(LADO) as f64 / m.1);
                Clave { pagina: i as u32, escala: escala.to_bits(), x: 0, y: 0, noche: self.noche, mira, version: self.libro.version(i) }
            })
            .collect();
        self.taller.pide_minis(&claves);
        let medidas = |k: &Clave| en_pixeles(mira.medidas(self.libro.medidas(k.pagina as usize)), f64::from_bits(k.escala));
        claves.iter().map(|k| (k.pagina as usize, medidas(k), self.taller.toma(k))).collect()
    }
    /// La página en blanco.
    fn papel(&self, sal: &mut [u32], &(_, x, y, w, h): &(usize, i64, i64, usize, usize)) {
        let c = if self.noche { 0xFF000000 | PAPEL_NOCHE as u32 * 0x10101 } else { 0xFFFFFFFF };
        let (x0, x1) = (x.max(0), (x + w as i64).min(self.w as i64));
        if x0 < x1 {
            for y in y.max(0)..(y + h as i64).min(self.h as i64) {
                sal[y as usize * self.w..][x0 as usize..x1 as usize].fill(c);
            }
        }
    }
    fn pon(&self, sal: &mut [u32], x: i64, y: i64, t: &Tesela) {
        let (x0, x1) = (x.max(0), (x + t.w as i64).min(self.w as i64));
        if x0 >= x1 {
            return;
        }
        for yy in y.max(0)..(y + t.h as i64).min(self.h as i64) {
            let f = &t.px[((yy - y) as usize * t.w + (x0 - x) as usize) * 4..];
            for (o, p) in sal[yy as usize * self.w..][x0 as usize..x1 as usize].iter_mut().zip(f.as_chunks::<4>().0) {
                *o = u32::from_le_bytes(*p);
            }
        }
    }
    /// Una tesela de otra escala, estirada a la de ahora. Si es del día y es de noche, o al revés, se le da la vuelta entera.
    fn estira(&self, sal: &mut [u32], &(i, x, y, w, h): &(usize, i64, i64, usize, usize), k: &Clave, t: &Tesela) {
        let (ow, oh) = en_pixeles(self.plano.medidas(i), f64::from_bits(k.escala));
        let (kx, ky) = (w as f64 / ow as f64, h as f64 / oh as f64);
        let (tx, ty) = (x as f64 + (k.x as usize * LADO) as f64 * kx, y as f64 + (k.y as usize * LADO) as f64 * ky);
        let (x0, x1) = (tx.round().max(0.0) as i64, ((tx + t.w as f64 * kx).round() as i64).min(self.w as i64));
        let (y0, y1) = (ty.round().max(0.0) as i64, ((ty + t.h as f64 * ky).round() as i64).min(self.h as i64));
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let cols: Vec<u32> = (x0..x1).map(|x| (((x as f64 + 0.5 - tx) / kx) as usize).min(t.w - 1) as u32).collect();
        let px = t.px.as_chunks::<4>().0;
        for yy in y0..y1 {
            let f = &px[(((yy as f64 + 0.5 - ty) / ky) as usize).min(t.h - 1) * t.w..][..t.w];
            for (o, c) in sal[yy as usize * self.w..][x0 as usize..x1 as usize].iter_mut().zip(&cols) {
                let p = u32::from_le_bytes(f[*c as usize]);
                *o = if k.noche == self.noche { p } else { de_golpe(p, self.noche) };
            }
        }
    }
}
