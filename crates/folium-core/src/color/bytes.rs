//! Filas enteras de muestras de 8 bits a RGB, para las fotos: lo mismo que `Cs::rgb` punto a punto, pero con todo lo que depende de
//! una sola muestra ya calculado.
use super::*;

/// Por componente y valor: dónde empieza su parte de la tabla y cuánto pasa de ahí.
type Nudos = Box<[[(u32, f32); 256]; 4]>;

pub enum Bytes<'a> {
    /// Las dos cosas y el paso, en un número como los de `entre_nudos`, con el principio en los bits 16 a 31.
    Cmyk(Box<[[u64; 256]; 4]>),
    Tabla {
        nudos: Nudos,
        pasos: [usize; 4],
        t: &'a TablaIcc,
    },
    Matriz {
        trc: Box<[[f32; 256]; 3]>,
        m: &'a [f32; 9],
    },
}

impl Cs {
    /// `val`: cuánto vale cada byte en cada componente. Nada si este espacio no se sabe hacer así.
    pub fn por_bytes(&self, val: &[[f32; 256]]) -> Option<Bytes<'_>> {
        match self {
            Cs::Cmyk => {
                let mut n = Box::new([[0; 256]; 4]);
                for ((n, v), paso) in n.iter_mut().zip(val).zip(PASOS) {
                    for (n, x) in n.iter_mut().zip(v) {
                        let (e, f) = nudo_cmyk(*x);
                        *n = (f.to_bits() as u64) << 32 | (e * paso) as u64 * 65536 | paso as u64;
                    }
                }
                Some(Bytes::Cmyk(n))
            }
            Cs::Icc { perfil, alt, n: nc, .. } => match perfil {
                Perfil::Igual => alt.por_bytes(val),
                Perfil::Tabla(t) => {
                    let mut n: Nudos = Box::new([[(0, 0.0); 256]; 4]);
                    let pasos = std::array::from_fn(|i| if i < *nc { t.rej.pow((*nc - 1 - i) as u32) } else { 0 });
                    for (i, v) in val.iter().enumerate() {
                        for (n, x) in n[i].iter_mut().zip(v) {
                            let (e, f) = t.nudo(i, x.clamp(0.0, 1.0));
                            *n = ((e * pasos[i]) as u32, f);
                        }
                    }
                    Some(Bytes::Tabla { nudos: n, pasos, t })
                }
                Perfil::Matriz { trc, m } => Some(Bytes::Matriz { trc: Box::new(std::array::from_fn(|i| val[i].map(|x| mira(&trc[i], x.clamp(0.0, 1.0))))), m }),
                Perfil::Curva(_) => None,
            },
            _ => None,
        }
    }
}

impl Bytes<'_> {
    pub fn fila(&self, s: &[u8], o: &mut [u8]) {
        match self {
            Bytes::Cmyk(n) => {
                let t = tabla_cmyk();
                cada(s, o, |s: &[u8; 4]| {
                    let k: [u64; 4] = std::array::from_fn(|i| n[i][s[i] as usize]);
                    entre_nudos(t, k.iter().map(|k| (k >> 16) as u16 as usize).sum(), k)
                })
            }
            Bytes::Tabla { nudos, pasos, t } => {
                if pasos[3] > 0 {
                    cada(s, o, |s: &[u8; 4]| esquinas::<4, 16>(nudos, pasos, t, s))
                } else {
                    cada(s, o, |s: &[u8; 3]| esquinas::<3, 8>(nudos, pasos, t, s))
                }
            }
            Bytes::Matriz { trc, m } => {
                let u = umbrales();
                for (s, o) in s.as_chunks::<3>().0.iter().zip(o.as_chunks_mut::<3>().0) {
                    let l: [f32; 3] = std::array::from_fn(|i| trc[i][s[i] as usize]);
                    *o = std::array::from_fn(|i| u.byte(m[i * 3] * l[0] + m[i * 3 + 1] * l[1] + m[i * 3 + 2] * l[2]));
                }
            }
        }
    }
}

/// Recortado y redondeado como `round`, pero sin llamarla.
#[inline(always)]
pub fn byte(y: f32) -> u8 {
    let y = y.clamp(0.0, 255.0);
    let k = y as i32;
    (k + (y - k as f32 >= 0.5) as i32) as u8
}

/// `f` con cada punto, de 16 en 16: si son iguales, una sola vez; y a bytes se pasan juntos, con vectores.
#[inline(always)]
fn cada<const N: usize>(s: &[u8], o: &mut [u8], f: impl Fn(&[u8; N]) -> [f32; 4]) {
    const L: usize = 16;
    for (s, o) in s.as_chunks::<N>().0.chunks(L).zip(o.as_chunks_mut::<3>().0.chunks_mut(L)) {
        let mut v = [[0f32; 4]; L];
        if s.iter().fold(true, |a, x| a & (*x == s[0])) {
            v = [f(&s[0]); L];
        } else {
            for (s, v) in s.iter().zip(&mut v) {
                *v = f(s);
            }
        }
        let mut e = [0u8; 4 * L];
        for (e, c) in e.iter_mut().zip(v.as_flattened()) {
            *e = byte(c * 255.0);
        }
        for (o, e) in o.iter_mut().zip(e.as_chunks::<4>().0) {
            *o = [e[0], e[1], e[2]];
        }
    }
}

/// La media de las `E` esquinas de la casilla, multiplicando y sumando en el mismo orden que `TablaIcc::rgb`.
#[inline(always)]
fn esquinas<const N: usize, const E: usize>(nudos: &Nudos, pasos: &[usize; 4], t: &TablaIcc, s: &[u8; N]) -> [f32; 4] {
    let (mut p, mut k) = ([0f32; E], [0usize; E]);
    p[0] = 1.0;
    for i in 0..N {
        let (e, f) = nudos[i][s[i] as usize];
        for m in 0..1 << i {
            p[m | 1 << i] = p[m] * f;
            p[m] *= 1.0 - f;
            k[m] += e as usize;
            k[m | 1 << i] = k[m] + pasos[i];
        }
    }
    let mut o = [0f32; 4];
    for (p, k) in p.into_iter().zip(k) {
        let c = &t.clut[k];
        for j in 0..4 {
            o[j] += p * c[j];
        }
    }
    o
}

/// A partir de qué valor lineal sale cada byte de sRGB.
struct Umbrales {
    desde: [f32; 257],
    /// Por dónde empezar a buscar.
    cerca: [u8; 4097],
}
impl Umbrales {
    #[inline(always)]
    fn byte(&self, v: f32) -> u8 {
        let v = v.clamp(0.0, 1.0);
        let mut i = self.cerca[(v * 4096.0) as usize & 4095 | (v >= 1.0) as usize * 4096] as usize;
        while v >= self.desde[i + 1] {
            i += 1;
        }
        i as u8
    }
}
fn umbrales() -> &'static Umbrales {
    static U: std::sync::OnceLock<Umbrales> = std::sync::OnceLock::new();
    U.get_or_init(|| {
        let byte = |v: f32| (a_srgb(v) * 255.0).round() as usize;
        let mut u = Umbrales { desde: [f32::INFINITY; 257], cerca: [0; 4097] };
        u.desde[0] = 0.0;
        for i in 1..256 {
            // el menor de los que dan `i`: los positivos van en el mismo orden que sus bits
            let (mut a, mut b) = (0u32, 1f32.to_bits());
            while b - a > 1 {
                let m = (a + b) / 2;
                if byte(f32::from_bits(m)) >= i { b = m } else { a = m }
            }
            u.desde[i] = f32::from_bits(b);
        }
        for (k, c) in u.cerca.iter_mut().enumerate() {
            *c = (u.desde[..256].partition_point(|d| *d <= k as f32 / 4096.0) - 1) as u8;
        }
        u
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lo mismo que punto a punto, en todos los espacios que saben ir por filas.
    #[test]
    fn igual_que_punto_a_punto() {
        let mut x = 7u32;
        let mut azar = || {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            (x >> 24) as u8
        };
        let curva = |g: f32| (0..1024).map(|i| (i as f32 / 1023.0).powf(g)).collect::<Vec<f32>>();
        let mut tabla = |n: usize| {
            let rej = 5usize;
            let clut = (0..rej.pow(n as u32)).map(|_| [azar(), azar(), azar(), 0].map(|x| x as f32 / 255.0)).collect();
            Perfil::Tabla(Box::new(TablaIcc { ent: (0..n).map(|i| curva(1.0 + i as f32 / 3.0)).collect(), rej, clut }))
        };
        let icc = |n: usize, perfil: Perfil| Cs::Icc { n, perfil, alt: comun(if n == 4 { 2 } else { 1 }), rango: vec![] };
        let m = [3.1, -1.6, -0.5, -0.9, 1.9, 0.03, 0.07, -0.2, 1.4];
        let (t3, t4) = (tabla(3), tabla(4));
        for cs in [Cs::Cmyk, icc(4, Perfil::Igual), icc(4, t4), icc(3, t3), icc(3, Perfil::Matriz { trc: [curva(1.8), curva(2.2), curva(2.4)], m })] {
            let n = cs.n();
            for (a, b) in [(0.0, 1.0), (1.0, 0.0), (-0.2, 1.3)] {
                let val: Vec<[f32; 256]> = vec![std::array::from_fn(|v| a + (b - a) * v as f32 / 255.0); n];
                // también los extremos y las rayas de puntos iguales
                let mut s: Vec<u8> = (0..n * 20_000).map(|_| azar()).collect();
                for v in s.iter_mut().skip(n * 15_000) {
                    *v = if *v < 128 { 0 } else { 255 };
                }
                let mut o = vec![0; s.len() / n * 3];
                cs.por_bytes(&val).unwrap().fila(&s, &mut o);
                for (s, o) in s.chunks(n).zip(o.chunks(3)) {
                    let c: Vec<f64> = (0..n).map(|i| val[i][s[i] as usize] as f64).collect();
                    assert_eq!(o, cs.rgb(&c).map(|x| (x * 255.0).round().clamp(0.0, 255.0) as u8), "{s:?}");
                }
            }
        }
    }
}
