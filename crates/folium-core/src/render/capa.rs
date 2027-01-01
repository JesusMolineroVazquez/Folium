//! Los trozos de página en los que se pinta, y su paso a bytes.
use super::*;
pub(super) type Px = [f32; 4];

/// Un trozo de página en el que se pinta: color premultiplicado y opacidad.
pub(super) struct Capa {
    pub(super) r: IRect,
    pub(super) px: Vec<Px>,
    /// Lo que había debajo, para los grupos que no están aislados.
    pub(super) fondo: Option<Vec<Px>>,
    pub(super) ko: bool,
    /// Cuánto se ha tocado cada píxel, si lo necesita el grupo de fuera.
    pub(super) forma: Option<Vec<f32>>,
    /// Rellenos lisos y opacos que aún no se han escrito, uno por fila: de qué columna a cuál y de qué color. Muchas veces otro los
    /// tapa enseguida, y así no se escriben para nada.
    pub(super) pend: Vec<(i32, i32, Rgb)>,
    /// Lo último que se ha pintado en cada punto, para juntar sin rendijas las formas pegadas. Solo donde las hay por todas partes.
    pub(super) juntas: Option<Vec<Junta>>,
    /// Lo que se está pintando comparte un lado entero con lo anterior. Solo se mira en las celdas de los mosaicos.
    pub(super) pegada: bool,
    /// En la celda de un mosaico: lo que se pinta se cuenta sobre la parte de cada píxel que es de la celda.
    pub(super) borde: Option<Borde>,
    /// Píxeles que se han pintado a medias, contando las veces.
    pub(super) medios: u64,
    /// Los colores que se ponen aquí se funden como tintas.
    pub(super) cmyk: bool,
}

/// Lo que cubre de cada píxel la celda de un mosaico.
#[derive(Default)]
pub(super) struct Borde {
    pub(super) cub: Vec<f32>,
    /// Sitio para las cuentas.
    pub(super) fila: Vec<f32>,
}

/// Las formas pegadas que llevan pintadas un punto.
#[derive(Clone, Copy)]
pub(super) struct Junta {
    /// Lo que había antes de la primera.
    pub(super) antes: Px,
    pub(super) color: Rgb,
    /// La parte del punto que ocupan entre todas.
    pub(super) parte: f32,
}
impl Junta {
    pub(super) const NADA: Junta = Junta { antes: [0.0; 4], color: [0.0; 3], parte: 0.0 };
}

impl Capa {
    /// Se ha pintado algo de otra manera: lo siguiente ya no va pegado a lo de antes.
    pub(super) fn olvida(&mut self, i: usize, n: usize) {
        if let Some(j) = &mut self.juntas {
            j[i..i + n].fill(Junta::NADA);
        }
    }
    /// Escribe lo pendiente.
    pub(super) fn vuelca(&mut self) {
        if self.pend.is_empty() {
            return;
        }
        let w = self.r.w();
        for (y, (a, b, c)) in std::mem::take(&mut self.pend).into_iter().enumerate() {
            if a < b {
                self.px[y * w + a as usize..y * w + b as usize].fill([c[0], c[1], c[2], 1.0]);
            }
        }
    }
    #[inline]
    pub(super) fn fila(&self, y: i32) -> &[Px] {
        let w = self.r.w();
        let i = (y - self.r.y0) as usize * w;
        &self.px[i..i + w]
    }
}

/// Una fila de píxeles opacos a bytes, de 16 en 16 para que el compilador lo haga con vectores.
pub(super) fn a_bytes(v: &[Px], o: &mut [u8], f: Formato) {
    const N: usize = 16;
    let n = f.bytes();
    let orden = if f == Formato::Bgra { [2, 1, 0] } else { [0, 1, 2] };
    let mut t = [0u8; N * 4 + 4];
    for (v, o) in v.chunks(N).zip(o.chunks_mut(N * n)) {
        for (t, x) in t.iter_mut().zip(v.as_flattened()) {
            // SAFETY: entre 0 y 256 siempre; `max` quita los NaN
            *t = unsafe { (x * 255.0 + 0.5).max(0.0).min(255.0).to_int_unchecked::<i32>() } as u8;
        }
        if n == 3 {
            if v.len() == N {
                // de cuatro en cuatro bytes, y el siguiente pisa el que sobra
                for i in 0..N - 1 {
                    let p: [u8; 4] = t[i * 4..i * 4 + 4].try_into().unwrap();
                    o[i * 3..i * 3 + 4].copy_from_slice(&p);
                }
                o[N * 3 - 3..].copy_from_slice(&t[N * 4 - 4..N * 4 - 1]);
            } else {
                for (o, t) in o.chunks_exact_mut(3).zip(t.chunks_exact(4)) {
                    o.copy_from_slice(&t[..3]);
                }
            }
        } else {
            for (o, t) in o.chunks_exact_mut(4).zip(t.chunks_exact(4)) {
                o.copy_from_slice(&[t[orden[0]], t[orden[1]], t[orden[2]], 255]);
            }
        }
    }
}

/// Pone una celda en `c`, encima de lo que haya o, si `suma`, a su lado.
pub(super) fn copia(s: &Capa, x: i32, y: i32, c: &mut Capa, suma: bool) {
    let r = IRect::new(x, y, x + s.r.w() as i32, y + s.r.h() as i32).corta(&c.r);
    if r.vacio() {
        return;
    }
    for yy in r.y0..r.y1 {
        let i = (yy - y) as usize * s.r.w() + (r.x0 - x) as usize;
        let j = (yy - c.r.y0) as usize * c.r.w() + (r.x0 - c.r.x0) as usize;
        for (o, p) in c.px[j..j + r.w()].iter_mut().zip(&s.px[i..]) {
            // lo que quepa sin pasar de opaco
            let k = if suma && p[3] < 1.0 {
                if p[3] <= 0.0 || o[3] + p[3] <= 1.0 {
                    1.0
                } else {
                    (1.0 - p[3]) / o[3]
                }
            } else {
                1.0 - p[3]
            };
            for t in 0..4 {
                o[t] = o[t] * k + p[t];
            }
        }
        if let (Some(f), Some(g)) = (&mut c.forma, &s.forma) {
            for (o, p) in f[j..j + r.w()].iter_mut().zip(&g[i..]) {
                *o = if suma { (*o + p).min(1.0) } else { *o + p * (1.0 - *o) };
            }
        }
    }
}
