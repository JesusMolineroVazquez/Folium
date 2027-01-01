//! Los formularios que cuestan mucho o que apenas se ven: no se dibujan dos veces.
use super::*;

/// La lista, la matriz, el trozo y lo que había debajo.
pub(super) type ClaveHecho = (usize, [u64; 6], [i32; 4], u64);

/// A partir de este peso merece la pena guardarlo.
pub(super) const PESADA: f64 = 4_000.0;
const HECHOS: usize = 40;

impl<'a> Pintor<'a> {
    /// ¿Es al menos la segunda vez que sale esta lista en este sitio? La primera no se guarda: casi nunca se repite.
    pub(super) fn repetida(&mut self, l: &Lista, m: &M, r: IRect) -> bool {
        let k = (l.id, clave_m(m), [r.x0, r.y0, r.x1, r.y1], 0);
        if self.vistas.len() > 100_000 {
            self.vistas.clear();
        }
        !self.vistas.insert(k)
    }
    /// Una lista pesada dibujada en una capa propia, o la que se hizo antes igual que esta.
    pub(super) fn hecha(&mut self, l: &Lista, m: &M, r: IRect, fondo: Option<Vec<Px>>, ko: bool, forma: bool) -> Capa {
        let mut h = 1u64 | (ko as u64) << 1 | (forma as u64) << 2 | (self.cmyk as u64) << 3;
        for p in fondo.iter().flatten().flatten() {
            h = (h.rotate_left(5) ^ p.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
        let k = (l.id, clave_m(m), [r.x0, r.y0, r.x1, r.y1], h);
        let mut c = self.capa(r);
        if let Some((_, g)) = self.hechos.iter().find(|x| x.0 == k) {
            c.px.copy_from_slice(&g.px);
            c.forma = g.forma.clone();
            return c;
        }
        c.ko = ko;
        c.fondo = fondo;
        if forma {
            c.forma = Some(vec![0.0; r.area()]);
        }
        let bal = self.baldosa;
        self.lista(l, m, &Recorte::de(r), &mut c);
        self.baldosa = bal;
        let mut g = self.capa(r);
        g.px.copy_from_slice(&c.px);
        g.forma = c.forma.clone();
        self.guarda(k, g);
        c
    }
    pub(super) fn guarda(&mut self, k: ClaveHecho, g: Capa) {
        if self.hechos.len() < HECHOS {
            self.hechos.push((k, g));
        } else {
            let i = self.turno % HECHOS;
            self.turno += 1;
            let (_, v) = std::mem::replace(&mut self.hechos[i], (k, g));
            self.suelta(v);
        }
    }
    /// Un formulario que cabe en un píxel de la página y lleva muchas cosas dentro se pinta de su color medio.
    pub(super) fn diminuta(&mut self, l: &Lista, m: &M, rec: &Recorte, r: IRect, est: &Estado, capa: &mut Capa) -> bool {
        let c = l.caja.con(m);
        if l.peso < 24.0 || c.w() > self.menudo || c.h() > self.menudo {
            return false;
        }
        let (k, _) = self.media(l, &l.caja);
        if k[3] > 0.0 {
            let q = c.corta(&rec.r);
            if !q.vacio() {
                let rec = Recorte { r: q, ..rec.clone() };
                let e = Estado { alfa: est.alfa * k[3], mezcla: est.mezcla, masc: None };
                self.pinta_rect(&rec, r, &Tinta::Color([k[0] / k[3], k[1] / k[3], k[2] / k[3]]), m, &e, capa);
            }
        }
        true
    }
    /// Color medio de lo que ocupa una lista, puesta sobre el color `b`, sin contar este.
    pub(super) fn media_sobre(&mut self, l: &Lista, c: &Rect, b: Px) -> Px {
        const N: i32 = 16;
        let n = N as f64;
        let m = M::new(n / c.w(), 0.0, 0.0, n / c.h(), -c.x0 * n / c.w(), -c.y0 * n / c.h());
        let r = IRect::new(0, 0, N, N);
        let mut capa = self.capa(r);
        capa.fondo = Some(vec![b; r.area()]);
        let bal = std::mem::replace(&mut self.baldosa, usize::MAX);
        let ms = std::mem::take(&mut self.masc);
        self.exacto += 1;
        self.lista(l, &m, &Recorte::de(r), &mut capa);
        self.exacto -= 1;
        (self.baldosa, self.masc) = (bal, ms);
        let s = capa.px.iter().fold([0.0f32; 4], |s, p| std::array::from_fn(|i| s[i] + p[i]));
        self.suelta(capa);
        s.map(|x| x / (N * N) as f32)
    }
    /// Color medio (premultiplicado) de lo que ocupa una lista, y cuánto de ese sitio toca.
    pub(super) fn media(&mut self, l: &Lista, c: &Rect) -> (Px, f32) {
        if let Some(c) = self.cx.medias.lock().unwrap().get(&l.id) {
            return *c;
        }
        const N: i32 = 16;
        let mut s = [0.0f32; 4];
        let mut forma = 0.0f32;
        if c.w() > 0.0 && c.h() > 0.0 {
            let n = N as f64;
            let m = M::new(n / c.w(), 0.0, 0.0, n / c.h(), -c.x0 * n / c.w(), -c.y0 * n / c.h());
            let r = IRect::new(0, 0, N, N);
            let mut capa = self.capa(r);
            capa.forma = Some(vec![0.0; r.area()]);
            let bal = std::mem::replace(&mut self.baldosa, usize::MAX);
            let ms = std::mem::take(&mut self.masc);
            self.exacto += 1;
            self.lista(l, &m, &Recorte::de(r), &mut capa);
            self.exacto -= 1;
            self.baldosa = bal;
            self.masc = ms;
            for p in &capa.px {
                for i in 0..4 {
                    s[i] += p[i];
                }
            }
            forma = capa.forma.iter().flatten().sum::<f32>() / (N * N) as f32;
            self.suelta(capa);
        }
        let s = (s.map(|x| x / (N * N) as f32), forma);
        self.cx.medias.lock().unwrap().insert(l.id, s);
        s
    }
}
