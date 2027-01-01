//! Las imágenes: cada píxel de la página, la media de los que le tocan.
use super::*;
use crate::procesador::con_avx2;

/// Para qué `i` de `0..n` cae `p + i*d` entre 0 y `tope`: desde cuál y hasta cuál.
pub(super) fn tramo_dentro(p: f64, d: f64, tope: f64, n: usize) -> (usize, usize) {
    if d.abs() < 1e-12 {
        return if p >= 0.0 && p < tope { (0, n) } else { (0, 0) };
    }
    let (u, v) = (-p / d, (tope - p) / d);
    (u.min(v).ceil().max(0.0) as usize, (u.max(v).ceil().max(0.0) as usize).min(n))
}

/// A píxeles enteros, para que dos imágenes seguidas no dejen rendija.
fn a_enteros(a: f64, b: f64) -> (f64, f64) {
    let (x, y) = ((a + 0.01).floor(), (b - 0.01).ceil());
    if x == y {
        (a.floor(), a.floor() + 1.0)
    } else {
        (x, y)
    }
}

/// Los lados de una imagen enorme en píxeles de la reducida, sin redondear. Nada si no es de esas.
pub(super) fn enorme((w, h): (usize, usize), im: &Imagen) -> Option<(f64, f64)> {
    let (kx, ky) = im.red;
    let vale = w.saturating_mul(h) >= crate::image::GRANDE && kx.max(ky) > 1 && (w.div_ceil(kx), h.div_ceil(ky)) == (im.w, im.h);
    vale.then(|| (w as f64 / kx as f64, h as f64 / ky as f64))
}

/// ¿No hay nada que acabe donde ella empieza, o al revés, y pudiera ser el trozo siguiente? Entonces no hace falta llevarla a
/// píxeles enteros. Lo que tenga encima o debajo no importa.
pub(super) fn aislada(l: &Lista, ind: u32, m: &M) -> bool {
    let a = de32(&l.items[ind as usize].caja).con(m);
    let junto = |x: f64, y: f64| (x - y).abs() < 1.0;
    !l.items.iter().any(|it| {
        let b = de32(&it.caja).con(m);
        let (en_x, en_y) = (b.x0 < a.x1 && a.x0 < b.x1, b.y0 < a.y1 && a.y0 < b.y1);
        (junto(a.x1, b.x0) || junto(a.x0, b.x1)) && en_y || (junto(a.y1, b.y0) || junto(a.y0, b.y1)) && en_x
    })
}

/// Qué píxeles de la imagen tocan a cada uno de la página, a lo ancho o a lo alto.
struct Eje {
    /// El primero de la imagen, dónde empiezan sus pesos y cuántos son.
    v: Vec<(u32, u32, u32)>,
    k: Vec<f32>,
    /// Cuánto del píxel ocupa la imagen.
    c: Vec<f32>,
    /// Cada píxel cae entero dentro de uno de la imagen.
    simple: bool,
    /// Los píxeles de la imagen que hacen falta: desde cuál y hasta cuál.
    a0: usize,
    a1: usize,
}

impl Eje {
    #[inline(always)]
    pub(super) fn de(&self, x: usize) -> (u32, &[f32]) {
        let (i, p, n) = self.v[x];
        (i, &self.k[p as usize..][..n as usize])
    }
    #[inline(always)]
    fn suma1(&self, x: usize, t: &[f32]) -> f32 {
        let (j, w) = self.de(x);
        t[j as usize - self.a0..][..w.len()].iter().zip(w).map(|(a, b)| a * b).sum()
    }
    #[inline(always)]
    fn suma3(&self, x: usize, t: &[f32]) -> [f32; 3] {
        let (j, w) = self.de(x);
        let f = &t[(j as usize - self.a0) * 3..][..w.len() * 3];
        let mut s = [0f32; 3];
        for (p, k) in f.as_chunks::<3>().0.iter().zip(w) {
            for i in 0..3 {
                s[i] += p[i] * k;
            }
        }
        s
    }
}

/// `n` son los píxeles que hay, y `lado` los que mide: si se ha reducido, el último puede no estar entero.
fn pesos(a: i32, b: i32, x0: f64, x1: f64, n: usize, lado: f64, inv: bool) -> Eje {
    let k = lado / (x1 - x0);
    let m = (b - a) as usize;
    let mut e = Eje { v: Vec::with_capacity(m), k: Vec::with_capacity(m * (k as usize + 2)), c: Vec::with_capacity(m), simple: true, a0: usize::MAX, a1: 0 };
    for x in a..b {
        let (p, q) = ((x as f64).max(x0), (x as f64 + 1.0).min(x1));
        e.c.push((q - p).clamp(0.0, 1.0) as f32);
        let (mut s, mut t) = ((p - x0) * k, (q - x0) * k);
        if inv {
            (s, t) = (lado - t, lado - s);
        }
        let s = s.clamp(0.0, lado);
        let t = t.clamp(s, lado);
        let i = (s.floor() as usize).min(n - 1);
        let j = (t.ceil() as usize).clamp(i + 1, n);
        let l = (t - s).max(1e-12);
        let de = e.k.len();
        e.k.extend((i..j).map(|q| (((q as f64 + 1.0).min(t) - (q as f64).max(s)).max(0.0) / l) as f32));
        // ampliada: casi siempre cae entera dentro de un solo píxel
        if e.k[de..].iter().sum::<f32>() < 0.5 {
            e.k.truncate(de);
            e.k.push(1.0);
        }
        let l = e.k.len() - de;
        e.simple &= l == 1;
        e.a0 = e.a0.min(i);
        e.a1 = e.a1.max(i + l);
        e.v.push((i as u32, de as u32, l as u32));
    }
    e
}

con_avx2!(
    /// Las filas de la imagen que tocan a una de la página, ya sumadas: solo las columnas que harán falta.
    fn columnas(px: &[u8], paso: usize, n: usize, ex: &Eje, de: u32, wy: &[f32], t: &mut Vec<f32>) = columnas_
);
#[inline(always)]
fn columnas_(px: &[u8], paso: usize, n: usize, ex: &Eje, de: u32, wy: &[f32], t: &mut Vec<f32>) {
    let l = (ex.a1 - ex.a0) * n;
    let fila = |b: usize| &px[((de as usize + b) * paso + ex.a0) * n..][..l];
    t.clear();
    t.extend(fila(0).iter().map(|p| *p as f32 * wy[0]));
    let mut b = 1;
    while b + 1 < wy.len() {
        let (k, q) = (wy[b], wy[b + 1]);
        for ((t, p), r) in t.iter_mut().zip(fila(b)).zip(fila(b + 1)) {
            *t += *p as f32 * k + *r as f32 * q;
        }
        b += 2;
    }
    if b < wy.len() {
        for (t, p) in t.iter_mut().zip(fila(b)) {
            *t += *p as f32 * wy[b];
        }
    }
}

/// Promedia la caja de la imagen que cae en cada píxel de salida.
fn caja(px: &[u8], paso: usize, n: usize, ex: &Eje, ey: &Eje, girada: bool, o: &mut [f32]) {
    let w = ex.v.len();
    if girada {
        for y in 0..ey.v.len() {
            let (i, wy) = ey.de(y);
            for x in 0..w {
                let (j, wx) = ex.de(x);
                let d = &mut o[(y * w + x) * n..][..n];
                for (b, kb) in wx.iter().enumerate() {
                    for (a, ka) in wy.iter().enumerate() {
                        let p = ((j as usize + b) * paso + i as usize + a) * n;
                        for t in 0..n {
                            d[t] += px[p + t] as f32 * ka * kb;
                        }
                    }
                }
            }
        }
        return;
    }
    // primero a lo alto y después a lo ancho
    let mut t = vec![];
    let mut antes = u32::MAX;
    for y in 0..ey.v.len() {
        let (i, wy) = ey.de(y);
        if wy.len() == 1 && antes == i {
            // ampliada: la misma fila se repite
            o.copy_within((y - 1) * w * n..y * w * n, y * w * n);
            continue;
        }
        antes = if wy.len() == 1 { i } else { u32::MAX };
        columnas(px, paso, n, ex, i, wy, &mut t);
        let d = &mut o[y * w * n..(y + 1) * w * n];
        if n == 1 {
            for (x, d) in d.iter_mut().enumerate() {
                *d = ex.suma1(x, &t);
            }
        } else {
            for (x, d) in d.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                *d = ex.suma3(x, &t);
            }
        }
    }
}

impl<'a> Pintor<'a> {
    /// Dibuja la imagen (el cuadrado unidad por `m`) en `c`. Devuelve los píxeles que ha tocado.
    /// Una imagen opaca y derecha, directamente sobre la capa. Falso si no es de esas.
    pub(super) fn directa(&mut self, im: &Imagen, m: &M, lados: Option<(f64, f64)>, r: IRect, c: &mut Capa) -> bool {
        let m = M::new(1.0, 0.0, 0.0, -1.0, 0.0, 1.0).por(m);
        if im.w == 0 || im.h == 0 || !m.recta() || m.a.abs() <= m.b.abs() {
            return false;
        }
        let q = Rect::new(0.0, 0.0, 1.0, 1.0).con(&m);
        let (x0, x1) = a_enteros(q.x0, q.x1);
        let (y0, y1) = a_enteros(q.y0, q.y1);
        let r = Rect::new(x0, y0, x1, y1).enteros().corta(&c.r).corta(&r);
        if r.vacio() {
            return true;
        }
        let (lx, ly) = lados.unwrap_or((im.w as f64, im.h as f64));
        let (ex, ey) = (pesos(r.x0, r.x1, x0, x1, im.w, lx, m.a < 0.0), pesos(r.y0, r.y1, y0, y1, im.h, ly, m.d < 0.0));
        let (w, n) = (c.r.w(), im.n);
        let x = (r.x0 - c.r.x0) as usize;
        let mut antes = u32::MAX;
        let mut t = vec![];
        for y in 0..r.h() {
            let i = (r.y0 - c.r.y0) as usize + y;
            let (de, wy) = ey.de(y);
            if wy.len() == 1 && antes == de {
                // ampliada: la misma fila otra vez
                c.px.copy_within((i - 1) * w + x..(i - 1) * w + x + r.w(), i * w + x);
                continue;
            }
            antes = if wy.len() == 1 { de } else { u32::MAX };
            let o = &mut c.px[i * w + x..][..r.w()];
            if wy.len() == 1 && ex.simple {
                let f = &im.px[de as usize * im.w * n..][..im.w * n];
                if n == 1 {
                    for (o, (j, ..)) in o.iter_mut().zip(&ex.v) {
                        let v = f[*j as usize] as f32 * (1.0 / 255.0);
                        *o = [v, v, v, 1.0];
                    }
                } else {
                    for (o, (j, ..)) in o.iter_mut().zip(&ex.v) {
                        let p = &f[*j as usize * 3..][..3];
                        *o = [p[0], p[1], p[2], 255].map(|v| v as f32 * (1.0 / 255.0));
                    }
                }
                continue;
            }
            columnas(&im.px, im.w, n, &ex, de, wy, &mut t);
            const K: f32 = 1.0 / 255.0;
            if n == 1 {
                for (x, o) in o.iter_mut().enumerate() {
                    let v = ex.suma1(x, &t).min(255.0) * K;
                    *o = [v, v, v, 1.0];
                }
            } else {
                for (x, o) in o.iter_mut().enumerate() {
                    let s = ex.suma3(x, &t);
                    *o = [s[0].min(255.0) * K, s[1].min(255.0) * K, s[2].min(255.0) * K, 1.0];
                }
            }
        }
        true
    }
    pub(super) fn muestrea(&mut self, im: &Imagen, m: &M, lados: Option<(f64, f64)>, ajusta: bool, c: &mut Capa) -> IRect {
        if im.w == 0 || im.h == 0 {
            return IRect::NADA;
        }
        // de píxeles de la imagen (con la y hacia abajo) al cuadrado unidad
        let m = M::new(1.0, 0.0, 0.0, -1.0, 0.0, 1.0).por(m);
        if m.recta() {
            let girada = m.a.abs() <= m.b.abs();
            let q = Rect::new(0.0, 0.0, 1.0, 1.0).con(&m);
            let borde = |a: f64, b: f64| -> (f64, f64) {
                if ajusta {
                    a_enteros(a, b)
                } else if b - a < 1.0 {
                    let k = (a + b) / 2.0;
                    (k - 0.5, k + 0.5)
                } else {
                    (a, b)
                }
            };
            let (x0, x1) = borde(q.x0, q.x1);
            let (y0, y1) = borde(q.y0, q.y1);
            let r = Rect::new(x0, y0, x1, y1).enteros().corta(&c.r);
            if r.vacio() {
                return r;
            }
            // al andar por x (o por y), ¿la imagen va al revés?
            let (inv_x, inv_y) = if girada { (m.c < 0.0, m.b < 0.0) } else { (m.a < 0.0, m.d < 0.0) };
            let ejes = |w: usize, h: usize, (lx, ly): (f64, f64)| {
                let ((nx, lx), (ny, ly)) = if girada { ((h, ly), (w, lx)) } else { ((w, lx), (h, ly)) };
                (pesos(r.x0, r.x1, x0, x1, nx, lx, inv_x), pesos(r.y0, r.y1, y0, y1, ny, ly, inv_y))
            };
            let (ex, ey) = ejes(im.w, im.h, lados.unwrap_or((im.w as f64, im.h as f64)));
            let ancho = r.w();
            let mut plano = vec![0f32; ancho * r.h() * im.n];
            caja(&im.px, im.w, im.n, &ex, &ey, girada, &mut plano);
            let alfa = im.alfa.as_ref().map(|a| {
                let mut o = vec![0f32; ancho * r.h()];
                let (ex, ey) = ejes(a.w, a.h, (a.w as f64, a.h as f64));
                caja(&a.px, a.w, 1, &ex, &ey, girada, &mut o);
                o
            });
            for y in 0..r.h() {
                let o = &mut c.px[(r.y0 - c.r.y0) as usize * c.r.w() + y * c.r.w() + (r.x0 - c.r.x0) as usize..][..ancho];
                let ky = ey.c[y];
                for (x, o) in o.iter_mut().enumerate() {
                    let i = (y * ancho + x) * im.n;
                    let mut a = ky * ex.c[x];
                    if let Some(f) = &alfa {
                        a *= f[y * ancho + x] / 255.0;
                    }
                    let k = a / 255.0;
                    *o = if im.n == 3 { [plano[i] * k, plano[i + 1] * k, plano[i + 2] * k, a] } else { [plano[i] * k, plano[i] * k, plano[i] * k, a] };
                }
            }
            return r;
        }
        // girada: 16 muestras por píxel de la versión reducida que toque
        let Some(inv) = m.inv() else { return IRect::NADA };
        let mut q = Rect::new(0.0, 0.0, 1.0, 1.0).con(&m);
        if q.w().min(q.h()) < 1.0 {
            q = q.crece(0.5);
        }
        let r = q.enteros().corta(&c.r);
        // cuántos píxeles de la imagen hay en cada uno de la página, a lo ancho y a lo alto
        let (px, py) = (inv.a.hypot(inv.c), inv.b.hypot(inv.d));
        let k = |paso: f64, n: usize| ((paso * n as f64 / 2.0) as usize).clamp(1, n);
        let red = (k(px, im.w), k(py, im.h));
        let menor;
        let g = if red == (1, 1) {
            im
        } else {
            menor = im.a_menos(red.0, red.1);
            &menor
        };
        let al = im.alfa.as_ref().map(|a| match (k(px, a.w), k(py, a.h)) {
            (1, 1) => a.clone(),
            (x, y) => a.a_menos(x, y),
        });
        let al = al.as_deref();
        // por cada píxel, cuatro filas de cuatro muestras; por cada fila, el tramo que cae dentro de la imagen, en coma fija
        const F: f64 = (1u64 << 32) as f64;
        let w = r.w();
        let (gu, gv) = (g.w as f64, g.h as f64);
        let (du, dv) = (inv.a * 0.25 * gu, inv.b * 0.25 * gv);
        let mut fila: Vec<Px> = vec![];
        for y in r.y0..r.y1 {
            fila.clear();
            fila.resize(w, [0.0; 4]);
            for k in 0..4 {
                let (u, v) = inv.ap(r.x0 as f64 + 0.125, y as f64 + k as f64 * 0.25 + 0.125);
                let (u, v) = (u * gu, v * gv);
                let (a, b) = tramo_dentro(u, du, gu, w * 4);
                let (c, d) = tramo_dentro(v, dv, gv, w * 4);
                let (a, b) = (a.max(c), b.min(d));
                if a >= b {
                    continue;
                }
                let (mut pu, mut pv) = (((u + a as f64 * du) * F) as i64, ((v + a as f64 * dv) * F) as i64);
                let (su, sv) = ((du * F) as i64, (dv * F) as i64);
                let (mu, mv) = (g.w as i64 - 1, g.h as i64 - 1);
                match al {
                    None if g.n == 3 => {
                        for q in a..b {
                            let i = ((pv >> 32).clamp(0, mv) * g.w as i64 + (pu >> 32).clamp(0, mu)) as usize * 3;
                            let p: &[u8; 3] = g.px[i..i + 3].try_into().unwrap();
                            let s = &mut fila[q >> 2];
                            *s = [s[0] + p[0] as f32, s[1] + p[1] as f32, s[2] + p[2] as f32, s[3] + 1.0];
                            pu += su;
                            pv += sv;
                        }
                    }
                    None => {
                        for q in a..b {
                            let p = g.px[((pv >> 32).clamp(0, mv) * g.w as i64 + (pu >> 32).clamp(0, mu)) as usize] as f32;
                            let s = &mut fila[q >> 2];
                            *s = [s[0] + p, s[1] + p, s[2] + p, s[3] + 1.0];
                            pu += su;
                            pv += sv;
                        }
                    }
                    Some(m) => {
                        let (ku, kv) = (m.w as f64 / gu / F, m.h as f64 / gv / F);
                        for q in a..b {
                            let i = ((pv >> 32).clamp(0, mv) * g.w as i64 + (pu >> 32).clamp(0, mu)) as usize * g.n;
                            let (x, y) = ((pu as f64 * ku) as usize, (pv as f64 * kv) as usize);
                            let o = m.px[y.min(m.h - 1) * m.w + x.min(m.w - 1)] as f32 * (1.0 / 255.0);
                            let p = if g.n == 3 { [g.px[i], g.px[i + 1], g.px[i + 2]] } else { [g.px[i]; 3] };
                            let s = &mut fila[q >> 2];
                            *s = [s[0] + p[0] as f32 * o, s[1] + p[1] as f32 * o, s[2] + p[2] as f32 * o, s[3] + o];
                            pu += su;
                            pv += sv;
                        }
                    }
                }
            }
            const K: f32 = 1.0 / (16.0 * 255.0);
            let i = (y - c.r.y0) as usize * c.r.w() + (r.x0 - c.r.x0) as usize;
            for (o, s) in c.px[i..i + w].iter_mut().zip(&fila) {
                *o = [s[0] * K, s[1] * K, s[2] * K, s[3] / 16.0];
            }
        }
        r
    }
}
