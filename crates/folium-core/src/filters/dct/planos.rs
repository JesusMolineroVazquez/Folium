//! De los bloques a la imagen: cada componente a su plano, y de los planos a píxeles.
use super::secuencial::Tira;
use super::{Comp, Forma, idct};
use crate::pool::reparte;
use crate::procesador::con_avx2;

pub(super) struct Planos<'a> {
    pub(super) w: usize,
    pub(super) h: usize,
    /// El mayor submuestreo, a lo ancho y a lo alto.
    pub(super) m: (usize, usize),
    pub(super) comps: &'a [Comp],
    pub(super) f: &'a Forma,
    /// Bits que sobran de cada muestra.
    pub(super) des: u32,
    /// Viene en luz y color, y hay que pasarlo a RGB o CMY.
    pub(super) ycc: bool,
}

/// Lo que va haciéndose de la imagen.
#[derive(Default)]
pub(super) struct Obra {
    /// Solo las últimas filas de cada plano: desde `base`, en filas de grupos.
    planos: Vec<Vec<u8>>,
    base: usize,
    /// Hasta qué fila de grupos están los planos.
    fila: usize,
    /// Hasta qué fila de píxeles está la imagen.
    pub(super) y: usize,
    /// Las filas de píxeles de `datos`, que empiezan por la `fuera` si se van entregando; si no, están todas.
    pub(super) datos: Vec<u8>,
    pub(super) fuera: usize,
    pub(super) a_trozos: bool,
}

impl Planos<'_> {
    /// Sigue hasta la fila de grupos que se dice.
    pub(super) fn sigue(&self, o: &mut Obra, tiras: &[Tira], hasta: usize) {
        if hasta <= o.fila {
            return;
        }
        let n = self.comps.len();
        // para ampliar hace falta la fila de al lado: se guarda la última de antes, y lo del borde de abajo se deja para después
        let antes = o.fila.saturating_sub(1);
        o.planos.resize_with(n, Vec::new);
        for (c, p) in self.comps.iter().zip(&mut o.planos) {
            let l = c.v * c.bw * 64;
            p.copy_within((antes - o.base) * l..(o.fila - o.base) * l, 0);
            if p.len() < (hasta - antes) * l {
                p.resize((hasta - antes) * l, 0);
            }
        }
        o.base = antes;
        idct::a_planos(self.comps, self.f, tiras, (o.fila, hasta), self.des, &mut o.planos, o.base);
        o.fila = hasta;
        let y = if hasta == self.f.my { self.h } else { hasta * 8 * self.m.1 - self.m.1 };
        let fila = self.w * n;
        if o.a_trozos {
            o.datos.resize(fila * (y - o.fuera), 0);
        } else if o.datos.is_empty() {
            o.datos = vec![0; fila * self.h];
        }
        let nh = if self.w * (y - o.y) > 200_000 { crate::freno::hilos() } else { 1 };
        let por = (y - o.y).div_ceil(nh);
        let (de, planos, base, fuera) = (o.y, &o.planos, o.base, o.fuera);
        reparte(nh, o.datos[(de - fuera) * fila..(y - fuera) * fila].chunks_mut(por * fila).enumerate().collect(), |(k, tr)| color(self, planos, base, de + k * por, tr));
        o.y = y;
    }
}

con_avx2!(
    /// Las filas de píxeles desde la `y0`.
    fn color(p: &Planos, planos: &[Vec<u8>], base: usize, y0: usize, sal: &mut [u8]) = color_
);
#[inline(always)]
fn color_(p: &Planos, planos: &[Vec<u8>], base: usize, y0: usize, sal: &mut [u8]) {
    let (w, n, (hm, vm)) = (p.w, p.comps.len(), p.m);
    let mut tmp: Vec<Vec<u8>> = vec![vec![0; w]; n];
    for (k, f) in sal.chunks_exact_mut(w * n).enumerate() {
        for ((c, pl), t) in p.comps.iter().zip(planos).zip(&mut tmp) {
            ampliar(pl, base * c.v * 8, c.bw * 8, (w * c.h).div_ceil(hm), (p.h * c.v).div_ceil(vm), y0 + k, (hm, c.h), (vm, c.v), t);
        }
        match &tmp[..] {
            [a] => f.copy_from_slice(a),
            [a, b, c] => {
                let f = f.as_chunks_mut::<3>().0.iter_mut().zip(a).zip(b).zip(c);
                if p.ycc {
                    f.for_each(|(((o, a), b), c)| *o = ycc_rgb(*a, *b, *c));
                } else {
                    f.for_each(|(((o, a), b), c)| *o = [*a, *b, *c]);
                }
            }
            [a, b, c, d] => {
                let f = f.as_chunks_mut::<4>().0.iter_mut().zip(a).zip(b).zip(c).zip(d);
                if p.ycc {
                    // Adobe guarda la tinta invertida: el YCCK da ya los valores «invertidos» de CMY
                    f.for_each(|((((o, a), b), c), d)| {
                        let [r, g, b] = ycc_rgb(*a, *b, *c);
                        *o = [255 - r, 255 - g, 255 - b, *d];
                    });
                } else {
                    f.for_each(|((((o, a), b), c), d)| *o = [*a, *b, *c, *d]);
                }
            }
            _ => {
                for (x, o) in f.chunks_exact_mut(n).enumerate() {
                    for i in 0..n {
                        o[i] = tmp[i][x];
                    }
                }
            }
        }
    }
}

#[inline(always)]
fn ycc_rgb(y: u8, cb: u8, cr: u8) -> [u8; 3] {
    let y = (y as i32) << 16;
    let (cb, cr) = (cb as i32 - 128, cr as i32 - 128);
    let r = (y + 91881 * cr + 32768) >> 16;
    let g = (y - 22554 * cb - 46802 * cr + 32768) >> 16;
    let b = (y + 116130 * cb + 32768) >> 16;
    [r, g, b].map(|x| x.clamp(0, 255) as u8)
}

/// La fila `y` de un plano submuestreado (del que se tiene de la `base` en adelante), interpolada como libjpeg («fancy upsampling») si es la mitad.
#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn ampliar(pl: &[u8], base: usize, paso: usize, pw: usize, ph: usize, y: usize, (hm, ch): (usize, usize), (vm, cv): (usize, usize), o: &mut [u8]) {
    let w = o.len();
    let fila = |y: usize| &pl[(y.min(ph - 1) - base) * paso..][..paso];
    if vm == cv && hm == ch {
        o.copy_from_slice(&fila(y)[..w]);
        return;
    }
    let doble_v = vm == 2 * cv;
    let sy = y * cv / vm;
    if hm == 2 * ch {
        let a = fila(sy);
        // fila vecina
        let b = if doble_v { if y % 2 == 0 { fila(sy.saturating_sub(1)) } else { fila(sy + 1) } } else { a };
        let m = |x: usize| 3 * a[x] as u32 + b[x] as u32;
        // lo de dentro, de ocho en ocho
        let (mut o, mut de) = (o, 0);
        const N: usize = 8;
        if w > 2 {
            let (p, r) = o.split_at_mut(2);
            p[0] = (3 * m(0) + m(0) + 8 >> 4) as u8;
            p[1] = (3 * m(0) + m(1.min(pw - 1)) + 7 >> 4) as u8;
            (o, de) = (r, 1);
            while o.len() >= 2 * N && de + N < pw {
                let v = |k: usize| -> [u16; N] {
                    let (a, b): (&[u8; N], &[u8; N]) = (a[k..k + N].try_into().unwrap(), b[k..k + N].try_into().unwrap());
                    std::array::from_fn(|i| 3 * a[i] as u16 + b[i] as u16)
                };
                let (z, m, d) = (v(de - 1), v(de), v(de + 1));
                let i: [u8; N] = std::array::from_fn(|k| (3 * m[k] + z[k] + 8 >> 4) as u8);
                let j: [u8; N] = std::array::from_fn(|k| (3 * m[k] + d[k] + 7 >> 4) as u8);
                let (p, r) = o.split_at_mut(2 * N);
                for (p, (i, j)) in p.as_chunks_mut::<2>().0.iter_mut().zip(i.into_iter().zip(j)) {
                    *p = [i, j];
                }
                (o, de) = (r, de + N);
            }
        }
        for (x, v) in o.iter_mut().enumerate() {
            let x = x + 2 * de;
            let sx = (x / 2).min(pw - 1);
            let vx = if x % 2 == 0 { sx.saturating_sub(1) } else { (sx + 1).min(pw - 1) };
            *v = ((3 * m(sx) + m(vx) + if x % 2 == 0 { 8 } else { 7 }) >> 4) as u8;
        }
        return;
    }
    if hm == ch && doble_v {
        let a = fila(sy);
        let b = if y % 2 == 0 { fila(sy.saturating_sub(1)) } else { fila(sy + 1) };
        for (x, v) in o.iter_mut().enumerate() {
            *v = ((3 * a[x] as u32 + b[x] as u32 + 2) >> 2) as u8;
        }
        return;
    }
    let a = fila(sy);
    for (x, v) in o.iter_mut().enumerate() {
        *v = a[(x * ch / hm).min(paso - 1)];
    }
}
