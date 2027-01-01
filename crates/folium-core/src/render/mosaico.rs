//! Los rellenos que no son un color: mosaicos y degradados.
use super::*;
const PESADO: f64 = 64.0;

impl<'a> Pintor<'a> {
    /// Un mosaico o un degradado, ya dibujado en `r`.
    pub(super) fn relleno_raro(&mut self, t: &Tinta, m: &M, r: IRect, forma: bool) -> Capa {
        let mut c = self.capa(r);
        if forma && matches!(t, Tinta::Mosaico(_)) {
            c.forma = Some(vec![0.0; r.area()]);
        }
        match t {
            Tinta::Degradado(s, ms) => s.pinta(&ms.por(m), r, &mut c.px, true),
            Tinta::Mosaico(p) => {
                let k = (p.l.id, clave_m(&p.m.por(m)), [r.x0, r.y0, r.x1, r.y1], c.forma.is_some() as u64);
                let repite = p.l.peso > PESADO || p.l.tintas.iter().any(|t| matches!(t, Tinta::Mosaico(_)));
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
        if sin_cuenta || area < 3.0 * z * z && n > 16.0 && tx < 2.5 * z && ty < 2.5 * z {
            let (k, s) = self.media(&p.l, &cj);
            let f = (cj.w() * cj.h() / (p.px * p.py)) as f32;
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
        let suma = p.l.llana && n > 1.0 && (junto(p.caja.w(), p.px) || junto(p.caja.h(), p.py)) && p.caja.w() <= p.px.abs() * 1.002 && p.caja.h() <= p.py.abs() * 1.002;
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
                        let k = self.celda(p, &t, &cj, None, c.forma.is_some());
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
                        let k = self.celda(p, &t, &cj, Some(r), c.forma.is_some());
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
    /// Una celda en su propia capa, recortada por su caja una sola vez, cuando ya está entera.
    fn celda(&mut self, p: &Mosaico, t: &M, cj: &Rect, r: Option<IRect>, forma: bool) -> Capa {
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
        self.lista(&p.l, t, &Recorte::de(q), &mut k);
        let rec = self.recorta(Recorte::de(q), &nodo_caja(&p.caja), t);
        let w = q.w();
        let mut fila = std::mem::take(&mut self.fila);
        for y in 0..q.h() {
            let yy = q.y0 + y as i32;
            fila.clear();
            fila.resize(w, 0.0);
            let (a, b) = (rec.ir.x0.max(q.x0), rec.ir.x1.min(q.x1));
            if yy >= rec.ir.y0 && yy < rec.ir.y1 && a < b {
                let v = &mut fila[(a - q.x0) as usize..(b - q.x0) as usize];
                v.fill(1.0);
                rec.aplica(yy, a, v);
            }
            for (p, c) in k.px[y * w..(y + 1) * w].iter_mut().zip(&fila) {
                // lo que llega justo hasta la caja ya trae la cobertura de su borde: solo se quita lo que se pase
                if p[3] > *c {
                    let k = c / p[3];
                    *p = p.map(|v| v * k);
                }
            }
            if let Some(f) = &mut k.forma {
                for (p, c) in f[y * w..(y + 1) * w].iter_mut().zip(&fila) {
                    *p = p.min(*c);
                }
            }
        }
        self.fila = fila;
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
