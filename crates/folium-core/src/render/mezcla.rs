//! Poner un color sobre otro: opacidad, modos de fusión y grupos que se tapan (ISO 32000-1, 11.3).
use super::*;
use crate::color::{a_cmyk, cmyk};
use crate::procesador::con_avx2;

/// De dónde sale el color.
pub(super) enum Fuente<'a> {
    Solido(Rgb),
    Capa(&'a Capa),
}

/// Sumarlo y quitarlo deja en cero lo que ya no se ve. Con números más pequeños que esos, el procesador tarda cien veces más.
const NADA: f32 = 1e-20;

/// Pone `src` sobre `capa` en la fila `y`, desde `x`, con la cobertura `cov`, que ya lleva el recorte `rec`.
#[allow(clippy::too_many_arguments)]
pub(super) fn compon(capa: &mut Capa, rec: &Recorte, y: i32, x: i32, cov: &[f32], src: &Fuente, alfa: f32, bm: Mezcla) {
    let i = (y - capa.r.y0) as usize * capa.r.w() + (x - capa.r.x0) as usize;
    let n = cov.len();
    if capa.borde.is_some() {
        return en_celda(capa, rec, y, x, cov, src, alfa, bm);
    }
    if capa.ko {
        return knockout(capa, i, y, x, cov, src, alfa, bm);
    }
    if let Some(f) = &mut capa.forma {
        for (j, (f, c)) in f[i..i + n].iter_mut().zip(cov).enumerate() {
            let s = match src {
                Fuente::Solido(_) => *c,
                Fuente::Capa(k) => {
                    let q = (y - k.r.y0) as usize * k.r.w() + (x - k.r.x0) as usize + j;
                    *c * k.forma.as_ref().map_or(k.px[q][3], |f| f[q])
                }
            };
            *f += s * (1.0 - *f);
        }
    }
    if let (Fuente::Solido(c), Mezcla::Normal, false, Some(v)) = (src, bm, rec.suave, &mut capa.juntas) {
        junta(&mut capa.px[i..i + n], &mut v[i..i + n], cov, c, alfa);
        return;
    }
    capa.olvida(i, n);
    let px = &mut capa.px[i..i + n];
    if bm == Mezcla::Normal {
        match src {
            Fuente::Solido(c) => solido(px, cov, c, alfa, &mut capa.medios),
            Fuente::Capa(s) => encima(px, cov, &s.fila(y)[(x - s.r.x0) as usize..][..n], alfa),
        }
        return;
    }
    let fondo = capa.fondo.as_ref().map(|f| &f[i..i + n]);
    let mut mz = Mezclador::new(bm, capa.cmyk);
    for (j, p) in px.iter_mut().enumerate() {
        let k = cov[j] * alfa;
        if k <= 0.0 {
            continue;
        }
        let (cs, a) = color_de(src, x, y, j);
        let a = a * k;
        if a <= 0.0 {
            continue;
        }
        let b = match fondo {
            None => *p,
            Some(f) => {
                let q = 1.0 - p[3];
                std::array::from_fn(|t| p[t] + f[j][t] * q)
            }
        };
        let c = mz.mezclado(&b, cs);
        for t in 0..3 {
            p[t] += (c[t] - p[t]) * a;
        }
        p[3] += (1.0 - p[3]) * a;
    }
}

con_avx2!(
    /// Un color liso. En `medios` se cuentan los píxeles que se cubren solo en parte.
    fn solido(px: &mut [Px], cov: &[f32], c: &Rgb, alfa: f32, medios: &mut u64) = solido_
);
#[inline(always)]
fn solido_(px: &mut [Px], cov: &[f32], c: &Rgb, alfa: f32, medios: &mut u64) {
    let s = [c[0], c[1], c[2], 1.0];
    for (p, k) in px.chunks_mut(8).zip(cov.chunks(8)) {
        // casi todo es de dentro o de fuera del todo
        if k.iter().fold(true, |b, k| b & (*k == 1.0)) {
            if alfa == 1.0 {
                p.fill(s);
            } else {
                p.iter_mut().for_each(|p| *p = std::array::from_fn(|t| p[t] + (s[t] - p[t]) * alfa + NADA - NADA));
            }
            continue;
        }
        *medios += a_medias(k);
        for (p, k) in p.iter_mut().zip(k) {
            let a = k * alfa;
            for t in 0..4 {
                p[t] = p[t] + (s[t] - p[t]) * a + NADA - NADA;
            }
        }
    }
}
con_avx2!(
    /// Los píxeles de otra capa.
    fn encima(px: &mut [Px], cov: &[f32], s: &[Px], alfa: f32) = encima_
);
#[inline(always)]
fn encima_(px: &mut [Px], cov: &[f32], s: &[Px], alfa: f32) {
    for ((p, s), k) in px.iter_mut().zip(s).zip(cov) {
        let a = k * alfa;
        let q = 1.0 - s[3] * a;
        for t in 0..4 {
            p[t] = p[t] * q + s[t] * a;
        }
    }
}

/// Como `compon`, en la celda de un mosaico: la cobertura se cuenta sobre la parte de cada píxel que es de la celda, y lo que va
/// pegado a lo anterior se pone a su lado y no encima.
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn en_celda(capa: &mut Capa, rec: &Recorte, y: i32, x: i32, cov: &[f32], src: &Fuente, alfa: f32, bm: Mezcla) {
    let Some(mut b) = capa.borde.take() else { return };
    let i = (y - capa.r.y0) as usize * capa.r.w() + (x - capa.r.x0) as usize;
    b.fila.clear();
    b.fila.extend(cov.iter().zip(&b.cub[i..]).map(|(c, b)| if c < b { c / b } else { (*b > 0.0) as u32 as f32 }));
    let medios = capa.medios;
    if capa.pegada && bm == Mezcla::Normal && !capa.ko && capa.forma.is_none() {
        let px = &mut capa.px[i..i + cov.len()];
        let pon = |p: &mut Px, s: &Px, a: f32| {
            // si cabe al lado, no tapa nada
            let q = if p[3] + s[3] * a <= 1.001 { 1.0 } else { 1.0 - s[3] * a };
            for t in 0..4 {
                p[t] = p[t] * q + s[t] * a;
            }
        };
        match src {
            Fuente::Solido(c) => px.iter_mut().zip(&b.fila).for_each(|(p, k)| pon(p, &[c[0], c[1], c[2], 1.0], k * alfa)),
            Fuente::Capa(s) => px.iter_mut().zip(&b.fila).zip(&s.fila(y)[(x - s.r.x0) as usize..]).for_each(|((p, k), s)| pon(p, s, k * alfa)),
        }
    } else {
        compon(capa, rec, y, x, &b.fila, src, alfa, bm);
    }
    // el borde de la celda también es un borde
    capa.medios = medios + if let Fuente::Solido(_) = src { a_medias(cov) } else { 0 };
    capa.borde = Some(b);
}

/// Cuántos píxeles se cubren solo en parte.
#[inline]
fn a_medias(cov: &[f32]) -> u64 {
    cov.iter().fold(0, |n, k| n + (*k > 0.004 && *k < 0.996) as u32) as u64
}

/// Un color liso sobre lo que haya. Si en un punto cabe al lado de lo último que se pintó y es del mismo color, va a su lado y no
/// encima: así, entre dos formas pegadas no se ve lo de debajo.
fn junta(px: &mut [Px], v: &mut [Junta], cov: &[f32], c: &Rgb, alfa: f32) {
    let s = [c[0], c[1], c[2], 1.0];
    for ((p, v), k) in px.chunks_mut(8).zip(v.chunks_mut(8)).zip(cov.chunks(8)) {
        // casi todo es de dentro o de fuera del todo
        if k.iter().fold(true, |b, k| b & (*k == 0.0)) {
            continue;
        }
        if k.iter().fold(true, |b, k| b & (*k == 1.0)) {
            v.fill(Junta { antes: s, color: *c, parte: 1.0 });
            for p in p {
                for t in 0..4 {
                    p[t] += (s[t] - p[t]) * alfa;
                }
            }
            continue;
        }
        for ((p, j), &k) in p.iter_mut().zip(v).zip(k) {
            if k <= 0.0 {
                continue;
            }
            if j.parte > 0.0 && j.parte + k <= 1.001 && j.color == *c {
                j.parte += k;
            } else {
                *j = Junta { antes: *p, color: *c, parte: k };
            }
            let a = k * alfa;
            for t in 0..4 {
                p[t] += (s[t] - j.antes[t]) * a;
            }
        }
    }
}

#[inline]
fn color_de(src: &Fuente, x: i32, y: i32, j: usize) -> (Rgb, f32) {
    match src {
        Fuente::Solido(c) => (*c, 1.0),
        Fuente::Capa(s) => {
            let p = s.fila(y)[(x - s.r.x0) as usize + j];
            if p[3] <= 0.0 {
                ([0.0; 3], 0.0)
            } else {
                ([p[0] / p[3], p[1] / p[3], p[2] / p[3]], p[3])
            }
        }
    }
}

/// Un modo de fusión, en luz o en tinta.
struct Mezclador {
    bm: Mezcla,
    cmyk: bool,
    /// Los últimos colores pasados a tinta, el de debajo y el de encima, y lo que han dado: casi siempre se repiten.
    ult: Option<(Rgb, [f32; 4])>,
    ult_s: Option<(Rgb, [f32; 4])>,
    hecho: Option<(Rgb, Rgb, Rgb)>,
}
impl Mezclador {
    fn new(bm: Mezcla, cmyk: bool) -> Mezclador {
        Mezclador { bm, cmyk, ult: None, ult_s: None, hecho: None }
    }
    /// (1-αb)·Cs + αb·B(Cb, Cs), con el fondo `b` premultiplicado.
    #[inline]
    fn mezclado(&mut self, b: &Px, cs: Rgb) -> Rgb {
        if b[3] <= 0.0 || self.bm == Mezcla::Normal {
            return cs;
        }
        let ab = b[3].min(1.0);
        let cb = [b[0] / b[3], b[1] / b[3], b[2] / b[3]].map(|x| x.clamp(0.0, 1.0));
        let m = if self.cmyk { self.tintas(cb, cs) } else { mezcla(self.bm, cb, cs) };
        std::array::from_fn(|t| cs[t] * (1.0 - ab) + m[t] * ab)
    }
    /// Las tintas se funden al revés que la luz: con lo que les falta para llenarse (11.3.5.1). El negro va por su cuenta, y en los
    /// modos que no separan los colores es el de debajo o, en Luminosity, el de encima (11.3.5.3).
    fn tintas(&mut self, b: Rgb, s: Rgb) -> Rgb {
        // lo más corriente: una sombra sobre papel blanco, o lo blanco de una imagen
        if self.bm == Mezcla::Multiply {
            if b == [1.0; 3] {
                return s;
            }
            if s == [1.0; 3] {
                return b;
            }
        }
        if let Some((x, y, r)) = self.hecho {
            if (x, y) == (b, s) {
                return r;
            }
        }
        let pasa = |u: &mut Option<(Rgb, [f32; 4])>, c: Rgb| match u {
            Some((x, t)) if *x == c => *t,
            _ => u.insert((c, a_cmyk(c).map(|x| 1.0 - x))).1,
        };
        let (tb, ts) = (pasa(&mut self.ult, b), pasa(&mut self.ult_s, s));
        let c = mezcla(self.bm, [tb[0], tb[1], tb[2]], [ts[0], ts[1], ts[2]]);
        let k = match self.bm {
            Mezcla::Hue | Mezcla::Saturation | Mezcla::Color => tb[3],
            Mezcla::Luminosity => ts[3],
            bm => mezcla(bm, [tb[3]; 3], [ts[3]; 3])[0],
        };
        let r = cmyk(1.0 - c[0], 1.0 - c[1], 1.0 - c[2], 1.0 - k);
        self.hecho = Some((b, s, r));
        r
    }
}

#[allow(clippy::too_many_arguments)]
fn knockout(capa: &mut Capa, i: usize, y: i32, x: i32, cov: &[f32], src: &Fuente, alfa: f32, bm: Mezcla) {
    let mut mz = Mezclador::new(bm, capa.cmyk);
    for (j, c) in cov.iter().enumerate() {
        if *c <= 0.0 {
            continue;
        }
        let (cs, a) = color_de(src, x, y, j);
        // la forma del elemento y, aparte, su opacidad
        let (s, q) = match src {
            Fuente::Solido(_) => (*c, alfa),
            Fuente::Capa(k) => {
                let n = (y - k.r.y0) as usize * k.r.w() + (x - k.r.x0) as usize + j;
                match &k.forma {
                    Some(f) if f[n] > 0.0 => (*c * f[n], a / f[n] * alfa),
                    Some(_) => (0.0, 0.0),
                    None => (*c * a, alfa),
                }
            }
        };
        if s <= 0.0 {
            continue;
        }
        let k = i + j;
        let cs = match &capa.fondo {
            Some(f) => mz.mezclado(&f[k], cs),
            None => cs,
        };
        let p = &mut capa.px[k];
        let o = s * q;
        for t in 0..3 {
            p[t] = p[t] * (1.0 - s) + cs[t] * o;
        }
        p[3] = p[3] * (1.0 - s) + o;
        if let Some(f) = &mut capa.forma {
            f[k] += s * (1.0 - f[k]);
        }
    }
}

fn mezcla(bm: Mezcla, b: Rgb, s: Rgb) -> Rgb {
    use Mezcla::*;
    let f = |g: fn(f32, f32) -> f32| -> Rgb { std::array::from_fn(|i| g(b[i], s[i])) };
    fn dura(b: f32, s: f32) -> f32 {
        if s <= 0.5 {
            2.0 * b * s
        } else {
            1.0 - 2.0 * (1.0 - b) * (1.0 - s)
        }
    }
    match bm {
        Normal => s,
        Multiply => f(|b, s| b * s),
        Screen => f(|b, s| b + s - b * s),
        Overlay => f(|b, s| dura(s, b)),
        Darken => f(f32::min),
        Lighten => f(f32::max),
        ColorDodge => f(|b, s| {
            if b <= 0.0 {
                0.0
            } else if s >= 1.0 {
                1.0
            } else {
                (b / (1.0 - s)).min(1.0)
            }
        }),
        ColorBurn => f(|b, s| {
            if b >= 1.0 {
                1.0
            } else if s <= 0.0 {
                0.0
            } else {
                1.0 - ((1.0 - b) / s).min(1.0)
            }
        }),
        HardLight => f(dura),
        SoftLight => f(|b, s| {
            if s <= 0.5 {
                b - (1.0 - 2.0 * s) * b * (1.0 - b)
            } else {
                let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                b + (2.0 * s - 1.0) * (d - b)
            }
        }),
        Difference => f(|b, s| (b - s).abs()),
        Exclusion => f(|b, s| b + s - 2.0 * b * s),
        Hue => con_luz(con_sat(s, sat(b)), luz(b)),
        Saturation => con_luz(con_sat(b, sat(s)), luz(b)),
        Color => con_luz(s, luz(b)),
        Luminosity => con_luz(b, luz(s)),
    }
}

fn luz(c: Rgb) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn sat(c: Rgb) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn con_luz(c: Rgb, l: f32) -> Rgb {
    let d = l - luz(c);
    let c = c.map(|x| x + d);
    let l = luz(c);
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    let mut c = c;
    if n < 0.0 {
        c = c.map(|v| l + (v - l) * l / (l - n));
    }
    if x > 1.0 {
        c = c.map(|v| l + (v - l) * (1.0 - l) / (x - l));
    }
    c
}

fn con_sat(c: Rgb, s: f32) -> Rgb {
    let n = c[0].min(c[1]).min(c[2]);
    let x = c[0].max(c[1]).max(c[2]);
    if x <= n {
        return [0.0; 3];
    }
    c.map(|v| (v - n) * s / (x - n))
}
