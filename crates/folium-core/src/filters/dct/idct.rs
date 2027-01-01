//! De los coeficientes de cada bloque a sus muestras: la IDCT entera exacta de libjpeg (jidctint).
use super::ocho::*;
use super::secuencial::Tira;
use super::{Comp, Forma};
use crate::pool::reparte;

/// Lleva a los planos las filas de grupos que se dicen; los planos empiezan en la `base`. Lo que no tenga bloque queda a media altura, como si fuera todo ceros.
pub(super) fn a_planos(comps: &[Comp], f: &Forma, tiras: &[Tira], (de, hasta): (usize, usize), des: u32, planos: &mut [Vec<u8>], base: usize) {
    if de >= hasta {
        return;
    }
    let nh = if f.mx * (hasta - de) * f.nb > 2000 { crate::freno::hilos() } else { 1 };
    // en más partes que hilos, que no todas cuestan lo mismo
    let alto = if nh > 1 { (hasta - de).div_ceil(4 * nh) } else { hasta - de };
    let mut partes: Vec<Parte> = (de..hasta).step_by(alto).map(|fila| Parte { fila, planos: Vec::with_capacity(comps.len()) }).collect();
    for (c, p) in comps.iter().zip(planos) {
        let fila = c.v * c.bw * 64;
        for (parte, p) in partes.iter_mut().zip(p[(de - base) * fila..(hasta - base) * fila].chunks_mut(alto * fila)) {
            parte.planos.push(p);
        }
    }
    reparte(nh, partes, |p| parte(p, comps, f, tiras, des));
}

/// Unas cuantas filas de grupos de bloques.
struct Parte<'a> {
    fila: usize,
    planos: Vec<&'a mut [u8]>,
}

fn parte(p: Parte, comps: &[Comp], f: &Forma, tiras: &[Tira], des: u32) {
    #[cfg(target_arch = "x86_64")]
    {
        #[target_feature(enable = "avx2")]
        fn con_avx2(p: Parte, comps: &[Comp], f: &Forma, tiras: &[Tira], des: u32) {
            parte_::<avx2::V>(p, comps, f, tiras, des)
        }
        if is_x86_feature_detected!("avx2") {
            // SAFETY: se acaba de comprobar
            return unsafe { con_avx2(p, comps, f, tiras, des) };
        }
    }
    #[cfg(target_arch = "aarch64")]
    parte_::<neon::V>(p, comps, f, tiras, des);
    #[cfg(not(target_arch = "aarch64"))]
    parte_::<[i32; 8]>(p, comps, f, tiras, des);
}
#[inline(always)]
fn parte_<V: Ocho>(mut p: Parte, comps: &[Comp], f: &Forma, tiras: &[Tira], des: u32) {
    let nada = [0i16; 64];
    let alto = p.planos[0].len() / (comps[0].v * comps[0].bw * 64);
    let mut m = p.fila * f.mx;
    let mut i = tiras.partition_point(|t| t.hasta(f.nb) <= m);
    for y in 0..alto {
        for x in 0..f.mx {
            while i < tiras.len() && tiras[i].hasta(f.nb) <= m {
                i += 1;
            }
            let t = tiras.get(i).filter(|t| t.desde <= m);
            let bl = t.map(|t| &t.bloques[(t.salta + m - t.desde) * f.nb..][..f.nb]);
            let mut k = 0;
            for (j, c) in comps.iter().enumerate() {
                let paso = c.bw * 8;
                let dc = t.map_or(0, |t| t.dc[j]);
                for v in 0..c.v {
                    for u in 0..c.h {
                        let o = &mut p.planos[j][(y * c.v + v) * 8 * paso + (x * c.h + u) * 8..];
                        bloque::<V>(bl.map_or(&nada, |b| &b[k]), dc, &c.q, o, paso, des);
                        k += 1;
                    }
                }
            }
            m += 1;
        }
    }
}

#[inline(always)]
fn bloque<V: Ocho>(c: &[i16; 64], dc: i16, q: &[i32; 64], o: &mut [u8], paso: usize, des: u32) {
    let med = 128 << des;
    let dc = c[0].wrapping_add(dc) as i32;
    // qué hay en cada columna, en la mitad de arriba (sin contar el primero) y en la de abajo
    let junta = |a: usize| -> [i16; 8] { std::array::from_fn(|x| if a + x > 0 { c[a + x] } else { 0 } | c[a + 8 + x] | c[a + 16 + x] | c[a + 24 + x]) };
    let hay = |f: &[i16]| f.iter().fold(0, |a, x| a | x) != 0;
    let (alta, baja) = (junta(0), junta(32));
    let abajo = hay(&baja);
    if !abajo && !hay(&alta) {
        let v = ((((dc.wrapping_mul(q[0]) + 4) >> 3) + med) >> des).clamp(0, 255) as u8;
        for f in 0..8 {
            o[f * paso..f * paso + 8].fill(v);
        }
        return;
    }
    let derecha = hay(&baja[4..]) || hay(&alta[4..]);
    // las ocho columnas a la vez, se traspone y otra vez; lo corriente es que la mitad de abajo o la de la derecha sean ceros
    let (c, q) = (c.as_chunks::<8>().0, q.as_chunks::<8>().0);
    let mut primera = c[0];
    let z = V::todos(0);
    primera[0] = dc as i16;
    let (v0, v1, v2, v3) = (V::carga(&primera, &q[0]), V::carga(&c[1], &q[1]), V::carga(&c[2], &q[2]), V::carga(&c[3], &q[3]));
    let v = if abajo {
        mariposa::<V, 11>([v0, v1, v2, v3, V::carga(&c[4], &q[4]), V::carga(&c[5], &q[5]), V::carga(&c[6], &q[6]), V::carga(&c[7], &q[7])])
    } else {
        mariposa::<V, 11>([v0, v1, v2, v3, z, z, z, z])
    };
    let v = V::traspone(v);
    let v = if derecha { mariposa::<V, 18>(v) } else { mariposa::<V, 18>([v[0], v[1], v[2], v[3], z, z, z, z]) };
    let v = V::traspone(v);
    for (v, f) in v.into_iter().zip(o.chunks_mut(paso)) {
        let f: &mut [u8; 8] = f.first_chunk_mut().unwrap();
        match des {
            0 => v.mas(V::todos(med)).guarda(f),
            4 => v.corre::<4>(med).guarda(f),
            _ => unreachable!("solo hay de 8 y de 12 bits"),
        }
    }
}

/// La transformada de ocho puntos de libjpeg («islow»), en ocho series a la vez.
#[inline(always)]
fn mariposa<V: Ocho, const S: i32>(v: [V; 8]) -> [V; 8] {
    let z1 = v[2].mas(v[6]).por(4433);
    let t2 = z1.menos(v[6].por(15137));
    let t3 = z1.mas(v[2].por(6270));
    let t0 = v[0].mas(v[4]).por(1 << 13);
    let t1 = v[0].menos(v[4]).por(1 << 13);
    let a = [t0.mas(t3), t1.mas(t2), t1.menos(t2), t0.menos(t3)];
    let (s3, s4) = (v[7].mas(v[3]), v[5].mas(v[1]));
    let z5 = s3.mas(s4).por(9633);
    let s1 = v[7].mas(v[1]).por(-7373);
    let s2 = v[5].mas(v[3]).por(-20995);
    let s3 = s3.por(-16069).mas(z5);
    let s4 = s4.por(-3196).mas(z5);
    let b = [v[1].por(12299).mas(s1).mas(s4), v[3].por(25172).mas(s2).mas(s3), v[5].por(16819).mas(s2).mas(s4), v[7].por(2446).mas(s1).mas(s3)];
    let r = 1 << (S - 1);
    let (mut o, mut i) = ([v[0]; 8], 0);
    while i < 4 {
        o[i] = a[i].mas(b[i]).corre::<S>(r);
        o[7 - i] = a[i].menos(b[i]).corre::<S>(r);
        i += 1;
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Con instrucciones propias sale lo mismo que sin ellas, también con números disparatados.
    #[test]
    fn igual_en_todos_los_procesadores() {
        let mut x = 9u32;
        let mut azar = |n: u32| {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            (x >> 12) % n
        };
        let (mut esp, mut sal) = (vec![], vec![]);
        for i in 0..50_000 {
            let (alto, ancho, tope) = (1 + azar(8), 1 + azar(8), [30, 300, 3000, 65535][azar(4) as usize]);
            let mut b = [0i16; 64];
            for _ in 0..azar(40) {
                b[(azar(alto) * 8 + azar(ancho)) as usize] = (azar(2 * tope) as i32 - tope as i32) as i16;
            }
            let q: [i32; 64] = std::array::from_fn(|_| azar(if i % 5 == 0 { 65536 } else { 60 }) as i32 + 1);
            let (dc, des) = (azar(65536) as i16, if i % 7 == 0 { 4 } else { 0 });
            let (mut o, mut p) = ([0; 64], [0; 64]);
            bloque::<[i32; 8]>(&b, dc, &q, &mut o, 8, des);
            #[cfg(target_arch = "x86_64")]
            if is_x86_feature_detected!("avx2") {
                bloque::<avx2::V>(&b, dc, &q, &mut p, 8, des);
            } else {
                p = o;
            }
            #[cfg(target_arch = "aarch64")]
            bloque::<neon::V>(&b, dc, &q, &mut p, 8, des);
            #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
            p.copy_from_slice(&o);
            esp.extend(o);
            sal.extend(p);
        }
        assert!(esp == sal);
        // y siempre lo mismo que la primera versión, la de libjpeg
        let suma = esp.iter().fold(0u64, |a, x| a.wrapping_mul(31).wrapping_add(*x as u64));
        assert_eq!(suma, SUMA);
    }
    /// De la versión de la 0.2.
    const SUMA: u64 = 1533964073555198365;
}
