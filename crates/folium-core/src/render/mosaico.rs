//! Los rellenos que no son un color: mosaicos y degradados.
use super::*;
const PESADO: f64 = 64.0;
/// Los puntos por lado con los que se dibuja una celda antes de reducirla.
const CELDA: usize = 64;

impl<'a> Pintor<'a> {
    /// Un mosaico o un degradado, ya dibujado en `r`, para ponerlo en `en`.
    pub(super) fn relleno_raro(&mut self, t: &Tinta, m: &M, r: IRect, en: &Capa) -> Capa {
        let mut c = self.capa(r);
        if (en.ko || en.forma.is_some()) && matches!(t, Tinta::Mosaico(_)) {
            c.forma = Some(vec![0.0; r.area()]);
        }
        match t {
            Tinta::Degradado(s, ms) => s.pinta(&ms.por(m), r, &mut c.px, true),
            Tinta::Mosaico(p) => {
                let k = (p.l.id, clave_m(&p.m.por(m)), [r.x0, r.y0, r.x1, r.y1], c.forma.is_some() as u64);
                // un mosaico es un grupo sin aislar: lo que lleva dentro se funde con lo que hay debajo (11.6.7)
                if !p.l.llana {
                    c.fondo = Some(self.fondo(en, r));
                }
                let repite = c.fondo.is_none() && (p.l.peso > PESADO || p.l.tintas.iter().any(|t| matches!(t, Tinta::Mosaico(_))));
                if repite {
                    if let Some((_, g)) = self.hechos.iter().find(|x| x.0 == k) {
                        c.px.copy_from_slice(&g.px);
                        c.forma = g.forma.clone();
                        return c;
                    }
                }
                self.exacto += 1;
                self.mosaico(p, m, &mut c);
                self.exacto -= 1;
                if repite {
                    let mut g = self.capa(r);
                    g.px.copy_from_slice(&c.px);
                    g.forma = c.forma.clone();
                    self.guarda(k, g);
                }
            }
            _ => {}
        }
        c
    }
    fn mosaico(&mut self, p: &Mosaico, m: &M, c: &mut Capa) {
        let mt = p.m.por(m);
        let Some(inv) = mt.inv() else { return };
        let r = c.r;
        if p.px == 0.0 {
            // no se repite
            return self.lista(&p.l, &mt, &Recorte::de(r), c);
        }
        // qué celdas se ven
        let v = r.f().con(&inv);
        let cj = p.l.caja.corta(&p.caja);
        if cj.vacio() {
            return;
        }
        let i0 = ((v.x0 - cj.x1) / p.px).ceil();
        let i1 = ((v.x1 - cj.x0) / p.px).floor();
        let j0 = ((v.y0 - cj.y1) / p.py).ceil();
        let j1 = ((v.y1 - cj.y0) / p.py).floor();
        let n = (i1 - i0 + 1.0).max(0.0) * (j1 - j0 + 1.0).max(0.0);
        if n < 1.0 || n.is_nan() {
            return;
        }
        // lo que mide una celda en píxeles
        let area = (p.px * p.py * mt.det()).abs();
        let (tx, ty) = (mt.a.hypot(mt.b) * p.px.abs(), mt.c.hypot(mt.d) * p.py.abs());
        // tan pequeñas (o tan lejos) que no hay números para contarlas: vale la media
        let z = self.menudo;
        let sin_cuenta = [i0, i1, j0, j1].iter().any(|x| !(x.abs() < 1e12)) || n > 1e8 && (tx < 1e-3 || ty < 1e-3);
        if !sin_cuenta && z > 1.0 && n > 16.0 && area < 3.0 * z * z && tx.min(ty) > 1.0 && tx.max(ty) < 2.5 * z && self.repe(p, &inv, c, tx.max(ty)) {
            return;
        }
        if sin_cuenta || area < 3.0 * z * z && n > 16.0 && tx < 2.5 * z && ty < 2.5 * z {
            let (k, s) = self.media(&p.l, &cj);
            let f = (cj.w() * cj.h() / (p.px * p.py)) as f32;
            if let Some(b) = &c.fondo {
                // lo que da depende de lo que haya debajo, que casi siempre es lo mismo en muchos píxeles
                let mut ya: HashMap<[u8; 4], Px> = HashMap::new();
                for (o, b) in c.px.iter_mut().zip(b) {
                    let clave = b.map(|x| (x.clamp(0.0, 1.0) * 63.0 + 0.5) as u8);
                    let k = *ya.entry(clave).or_insert_with(|| self.media_sobre(&p.l, &cj, *b));
                    *o = k.map(|x| x * (f * k[3]).min(1.0) / k[3].max(1e-9));
                }
                if let Some(o) = &mut c.forma {
                    o.fill((s * f).min(1.0));
                }
                return;
            }
            let a = (k[3] * f).min(1.0);
            if let Some(o) = &mut c.forma {
                o.fill((s * f).min(1.0));
            }
            let f = if k[3] > 0.0 { a / k[3] } else { 0.0 };
            c.px.fill([k[0] * f, k[1] * f, k[2] * f, a]);
            return;
        }
        if n > 64.0 && mt.recta() && (tx < 1.0 || ty < 1.0) && p.l.llana {
            return self.franjas(p, &mt, c, tx < 1.0);
        }
        let bal = std::mem::replace(&mut self.baldosa, usize::MAX);
        let d = cj.con(&mt);
        let cabe = d.w() * d.h() < 128.0 * 128.0 && p.l.llana;
        // celdas que se tocan justo por el borde: el píxel que comparten es de las dos a partes, y no una encima de otra
        let junto = |a: f64, b: f64| (a / b.abs() - 1.0).abs() < 2e-3;
        let suma = (p.l.llana || c.fondo.is_some()) && n > 1.0 && (junto(p.caja.w(), p.px) || junto(p.caja.h(), p.py)) && p.caja.w() <= p.px.abs() * 1.002 && p.caja.h() <= p.py.abs() * 1.002;
        // si todo lo que lleva son formas sueltas, cada una sabe qué parte cubre de los píxeles del borde de la celda
        let sencilla = suma && p.l.items.iter().all(|i| matches!(i.que, Que::Relleno { .. } | Que::Rect { .. } | Que::Trazo { .. } | Que::Glifos { .. }));
        if n > if suma { 1500.0 } else { 6.0 } && cabe {
            // la celda se dibuja una vez por cada fracción de píxel en la que cae, y se repite
            let mut hechas: HashMap<(u8, u8), (Capa, i32, i32)> = HashMap::new();
            let mut j = j0;
            while j <= j1 {
                let mut i = i0;
                while i <= i1 {
                    let (dx, dy) = mt.vec(i * p.px, j * p.py);
                    const Q: f64 = 8.0;
                    let (qx, qy) = ((dx * Q).round(), (dy * Q).round());
                    let (ex, ey) = ((qx / Q).floor(), (qy / Q).floor());
                    let f = ((qx - ex * Q) as u8, (qy - ey * Q) as u8);
                    let e = hechas.entry(f).or_insert_with(|| {
                        let t = M { e: mt.e + f.0 as f64 / Q, f: mt.f + f.1 as f64 / Q, ..mt };
                        let k = self.celda(p, &t, &cj, None, None, c.forma.is_some(), sencilla);
                        let q = k.r;
                        (k, q.x0, q.y0)
                    });
                    let (x, y) = (e.1 + ex as i32, e.2 + ey as i32);
                    copia(&e.0, x, y, c, suma);
                    i += 1.0;
                }
                j += 1.0;
            }
            for (_, k) in hechas {
                self.suelta(k.0);
            }
        } else {
            let mut j = j0;
            while j <= j1 {
                let mut i = i0;
                while i <= i1 {
                    let t = M::tras(i * p.px, j * p.py).por(&mt);
                    if suma {
                        let k = self.celda(p, &t, &cj, Some(r), c.fondo.as_deref(), c.forma.is_some(), sencilla);
                        copia(&k, k.r.x0, k.r.y0, c, true);
                        self.suelta(k);
                    } else {
                        let base = self.recorta(Recorte::de(r), &nodo_caja(&p.caja), &t);
                        if !base.ir.vacio() {
                            self.lista(&p.l, &t, &base, c);
                        }
                    }
                    i += 1.0;
                }
                j += 1.0;
            }
        }
        self.baldosa = bal;
    }
    /// Celdas de un píxel o así, cuando se dibuja con varios puntos por píxel: la celda se dibuja una vez, más grande, y cada punto
    /// lee de ella el trozo que le toca. Ponerlas una a una las emborrona: son casi todo borde. `lado`: lo que mide una, en puntos.
    fn repe(&mut self, p: &Mosaico, inv: &M, c: &mut Capa, lado: f64) -> bool {
        let (px, py) = (p.px.abs(), p.py.abs());
        let justa = |a: f64, b: f64| a <= b * 1.002;
        if c.forma.is_some() || !p.l.llana || !justa(p.caja.w(), px) || !justa(p.caja.h(), py) {
            return false;
        }
        let n = (lado * 2.0).log2().round().exp2().clamp(2.0, CELDA as f64) as usize;
        let t = self.celda_media(p, n);
        let (w, nf) = (c.r.w(), n as f64);
        // de los puntos de la capa a los de la celda, que se repite
        let k = inv.por(&M::new(nf / px, 0.0, 0.0, nf / py, -p.caja.x0 * nf / px, -p.caja.y0 * nf / py));
        let fijo = |x: f64| (x.rem_euclid(nf) * (1u64 << 32) as f64) as u64;
        // los cuatro puntos en los que se mira cada uno
        let d = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].map(|(x, y)| (fijo(k.a * x + k.c * y), fijo(k.b * x + k.d * y)));
        let (du, dv) = (fijo(k.a), fijo(k.b));
        for (y, fila) in c.px.chunks_exact_mut(w).enumerate() {
            let q = k.ap(c.r.x0 as f64, (c.r.y0 + y as i32) as f64);
            let (mut u, mut v) = (fijo(q.0), fijo(q.1));
            for o in fila {
                let s = d.map(|(a, b)| &t[((v.wrapping_add(b) >> 32) as usize & (n - 1)) * n + ((u.wrapping_add(a) >> 32) as usize & (n - 1))]);
                *o = std::array::from_fn(|i| (s[0][i] + s[1][i] + s[2][i] + s[3][i]) * 0.25);
                u = u.wrapping_add(du);
                v = v.wrapping_add(dv);
            }
        }
        true
    }
    /// La celda de un mosaico en `n` por `n` puntos, cada uno con la media de lo que ocupa.
    fn celda_media(&mut self, p: &Mosaico, n: usize) -> Arc<Vec<Px>> {
        if let Some(t) = self.cx.celdas.lock().unwrap().get(&(p.l.id, n)) {
            return t.clone();
        }
        let (px, py, nf) = (p.px.abs(), p.py.abs(), CELDA as f64);
        let m = M::new(nf / px, 0.0, 0.0, nf / py, -p.caja.x0 * nf / px, -p.caja.y0 * nf / py);
        let r = IRect::new(0, 0, CELDA as i32, CELDA as i32);
        let mut c = self.capa(r);
        let bal = std::mem::replace(&mut self.baldosa, usize::MAX);
        let ms = std::mem::take(&mut self.masc);
        let base = self.recorta(Recorte::de(r), &nodo_caja(&p.caja), &m);
        self.lista(&p.l, &m, &base, &mut c);
        self.baldosa = bal;
        self.masc = ms;
        let k = CELDA / n;
        let f = 1.0 / (k * k) as f32;
        let mut t = vec![[0.0f32; 4]; n * n];
        for (y, v) in c.px.chunks_exact(CELDA).enumerate() {
            for (x, v) in v.iter().enumerate() {
                for (o, v) in t[y / k * n + x / k].iter_mut().zip(v) {
                    *o += v * f;
                }
            }
        }
        self.suelta(c);
        let t = Arc::new(t);
        let mut celdas = self.cx.celdas.lock().unwrap();
        // un fichero puede traer miles de mosaicos
        if celdas.len() >= 1024 {
            celdas.clear();
        }
        celdas.insert((p.l.id, n), t.clone());
        t
    }
    /// Una celda en su propia capa, recortada por su caja una sola vez, cuando ya está entera. `fondo`: lo que hay debajo en `r`.
    #[allow(clippy::too_many_arguments)]
    fn celda(&mut self, p: &Mosaico, t: &M, cj: &Rect, r: Option<IRect>, fondo: Option<&[Px]>, forma: bool, sencilla: bool) -> Capa {
        let mut q = cj.con(t).crece(1.0).enteros();
        if let Some(r) = r {
            q = q.corta(&r);
            if q.vacio() {
                q = IRect::new(r.x0, r.y0, r.x0, r.y0);
            }
        }
        let mut k = self.capa(q);
        if forma {
            k.forma = Some(vec![0.0; q.area()]);
        }
        if q.area() == 0 {
            return k;
        }
        if let (Some(f), Some(r)) = (fondo, r) {
            let fila = |y: i32| ((y - r.y0) as usize * r.w() + (q.x0 - r.x0) as usize, q.w());
            k.fondo = Some((q.y0..q.y1).flat_map(|y| { let (i, n) = fila(y); &f[i..i + n] }).copied().collect());
        }
        // lo que cubre la caja de cada píxel
        let rec = self.recorta(Recorte::de(q), &nodo_caja(&p.caja), t);
        let w = q.w();
        let mut borde = std::mem::take(&mut self.borde);
        borde.cub.clear();
        borde.cub.resize(q.area(), 0.0);
        for (y, fila) in borde.cub.chunks_exact_mut(w).enumerate() {
            let yy = q.y0 + y as i32;
            let (a, b) = (rec.ir.x0.max(q.x0), rec.ir.x1.min(q.x1));
            if yy >= rec.ir.y0 && yy < rec.ir.y1 && a < b {
                let v = &mut fila[(a - q.x0) as usize..(b - q.x0) as usize];
                v.fill(1.0);
                rec.aplica(yy, a, v);
            }
        }
        if sencilla {
            k.borde = Some(std::mem::take(&mut borde));
        }
        self.lista(&p.l, t, &Recorte::de(q), &mut k);
        let borde = k.borde.take().unwrap_or(borde);
        for (p, c) in k.px.iter_mut().zip(&borde.cub) {
            if sencilla {
                *p = p.map(|v| v * c);
            } else if p[3] > *c {
                // lo que llega justo hasta la caja ya trae la cobertura de su borde: solo se quita lo que se pase
                let k = c / p[3];
                *p = p.map(|v| v * k);
            }
        }
        if let Some(f) = &mut k.forma {
            for (p, c) in f.iter_mut().zip(&borde.cub) {
                *p = if sencilla { *p * c } else { p.min(*c) };
            }
        }
        self.borde = borde;
        k
    }
    /// Celdas mucho más estrechas que un píxel en un sentido, pero no en el otro: en el estrecho se hace la media.
    fn franjas(&mut self, p: &Mosaico, mt: &M, c: &mut Capa, en_x: bool) {
        const N: i32 = 16;
        // la matriz lleva los ejes de la celda a los de la página derechos o cambiados
        let cambia = mt.a == 0.0;
        let r = c.r;
        // se estira el sentido estrecho hasta que una celda mida N píxeles
        let paso = if en_x != cambia { (if cambia { mt.c * p.py } else { mt.a * p.px }).abs() } else { 0.0 };
        let en_ancho = paso > 0.0;
        let paso = if en_ancho { paso } else { (if cambia { mt.b * p.px } else { mt.d * p.py }).abs() };
        let k = N as f64 / paso;
        let (t, q) = if en_ancho {
            (mt.por(&M::new(k, 0.0, 0.0, 1.0, -r.x0 as f64 * k, 0.0)), IRect::new(0, r.y0, N, r.y1))
        } else {
            (mt.por(&M::new(1.0, 0.0, 0.0, k, 0.0, -r.y0 as f64 * k)), IRect::new(r.x0, 0, r.x1, N))
        };
        let mut o = self.capa(q);
        o.forma = c.forma.as_ref().map(|_| vec![0.0; q.area()]);
        let g = Mosaico { l: p.l.clone(), m: M::ID, caja: p.caja, px: p.px, py: p.py };
        self.mosaico(&g, &t, &mut o);
        let (w, wo) = (r.w(), q.w());
        for i in 0..if en_ancho { r.h() } else { w } {
            let mut s = [0.0f32; 5];
            for j in 0..N as usize {
                let z = if en_ancho { i * wo + j } else { j * wo + i };
                for (a, b) in s.iter_mut().zip(o.px[z]) {
                    *a += b / N as f32;
                }
                s[4] += o.forma.as_ref().map_or(0.0, |f| f[z] / N as f32);
            }
            for j in 0..if en_ancho { w } else { r.h() } {
                let z = if en_ancho { i * w + j } else { j * w + i };
                c.px[z] = [s[0], s[1], s[2], s[3]];
                if let Some(f) = &mut c.forma {
                    f[z] = s[4];
                }
            }
        }
        self.suelta(o);
    }
}
