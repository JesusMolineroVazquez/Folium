//! JPEG: secuencial y progresivo, de 8 y 12 bits, con cualquier submuestreo.
mod bits;
mod idct;
mod ocho;
mod planos;
mod secuencial;

use bits::{Bits, Huff};
use planos::{Obra, Planos};
use secuencial::{Datos, Lector, Tira};

const ZZ: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50,
    43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

struct Comp {
    id: u8,
    h: usize,
    v: usize,
    tq: usize,
    /// bloques a lo ancho y a lo alto, con los de relleno
    bw: usize,
    bh: usize,
    dc: usize,
    ac: usize,
    pred: i32,
    /// Por cuánto hay que multiplicar los coeficientes.
    q: [i32; 64],
}

/// Cómo se reparten los bloques: en grupos (MCU) de `nb`, `mx` a lo ancho y `my` a lo alto.
struct Forma {
    mx: usize,
    my: usize,
    nb: usize,
    /// De qué componente es cada bloque de un grupo.
    orden: Vec<usize>,
}

/// El ancho, el alto y los componentes, de la cabecera.
pub fn medidas(d: &[u8]) -> Option<(usize, usize, usize)> {
    let mut p = 0;
    while p + 4 <= d.len() {
        let m = d[p + 1];
        if d[p] != 0xff || m == 0xff {
            p += 1;
        } else if matches!(m, 0 | 1 | 0xd0..=0xd9) {
            p += 2;
        } else if let 0xc0..=0xc2 = m {
            let s = d.get(p + 5..p + 10)?;
            let h = match s[0] as usize * 256 + s[1] as usize {
                0 => buscar_dnl(d)?,
                h => h,
            };
            return Some((s[2] as usize * 256 + s[3] as usize, h, s[4] as usize)).filter(|t| t.0 > 0 && t.1 > 0 && matches!(t.2, 1..=4));
        } else {
            p += 2 + (d[p + 2] as usize * 256 + d[p + 3] as usize).max(2);
        }
    }
    None
}

/// A quien quiere las filas de píxeles según salen, unas cuantas cada vez.
pub type Filas<'a> = Option<&'a mut dyn FnMut(&[u8])>;

/// Los píxeles: intercalados, 8 bits por componente, ya en RGB o CMYK si el fichero iba en YCC o YCCK. Las medidas las da `medidas`.
/// Si los datos no dan ni para un bit por bloque, solo salen las filas para las que alcanzan. Con `filas`, lo que devuelve va vacío.
pub fn decode(d: &[u8], transform: Option<i64>, mut filas: Filas) -> Option<Vec<u8>> {
    let mut qt = [[16u16; 64]; 4];
    let mut dc: [Option<Box<Huff>>; 4] = Default::default();
    let mut ac: [Option<Box<Huff>>; 4] = Default::default();
    let mut comps: Vec<Comp> = vec![];
    let (mut w, mut h, mut prec) = (0usize, 0usize, 8u32);
    let mut prog = false;
    let mut dri = 0usize;
    let mut adobe: Option<u8> = None;
    let (mut hm, mut vm) = (1, 1);
    let mut p = 0;
    let mut barridos = 0;
    let mut f = Forma { mx: 0, my: 0, nb: 0, orden: vec![] };
    let mut co: Vec<[i16; 64]> = vec![];
    let mut obra = Obra::default();
    obra.a_trozos = filas.is_some();
    while p + 4 <= d.len() {
        if d[p] != 0xff {
            p += 1;
            continue;
        }
        let m = d[p + 1];
        if matches!(m, 0xff) {
            p += 1;
            continue;
        }
        if matches!(m, 0 | 1 | 0xd0..=0xd8) {
            p += 2;
            continue;
        }
        if m == 0xd9 {
            if barridos > 0 {
                break;
            }
            p += 2;
            continue;
        }
        let n = d[p + 2] as usize * 256 + d[p + 3] as usize;
        let s = &d[(p + 4).min(d.len())..(p + 2 + n.max(2)).min(d.len())];
        p += 2 + n.max(2);
        match m {
            0xdb => {
                let mut i = 0;
                while i < s.len() {
                    let (pq, tq) = (s[i] >> 4, (s[i] & 3) as usize);
                    i += 1;
                    for k in 0..64 {
                        let v = if pq > 0 {
                            i += 2;
                            *s.get(i - 2)? as u16 * 256 + *s.get(i - 1)? as u16
                        } else {
                            i += 1;
                            match s.get(i - 1) {
                                Some(v) => *v as u16,
                                None => break,
                            }
                        };
                        qt[tq][ZZ[k] as usize] = v;
                    }
                }
            }
            0xc4 => {
                let mut i = 0;
                while i + 17 <= s.len() {
                    let (tc, th) = (s[i] >> 4, (s[i] & 3) as usize);
                    let c = &s[i + 1..i + 17];
                    let n: usize = c.iter().map(|x| *x as usize).sum();
                    let v = &s[i + 17..(i + 17 + n).min(s.len())];
                    let t = Some(Box::new(Huff::new(c, v)));
                    if tc == 0 {
                        dc[th] = t
                    } else {
                        ac[th] = t
                    }
                    i += 17 + n;
                }
            }
            0xc0..=0xc2 => {
                if !comps.is_empty() {
                    continue;
                }
                if s.len() < 6 {
                    return None;
                }
                prog = m == 0xc2;
                prec = s[0] as u32;
                h = s[1] as usize * 256 + s[2] as usize;
                w = s[3] as usize * 256 + s[4] as usize;
                let nc = s[5] as usize;
                if h == 0 {
                    h = buscar_dnl(d).unwrap_or(0);
                }
                if w == 0 || h == 0 || nc == 0 || nc > 4 || s.len() < 6 + 3 * nc || (prec != 8 && prec != 12) {
                    return None;
                }
                for k in 0..nc {
                    let e = &s[6 + 3 * k..];
                    // con un solo componente, los bloques vienen de uno en uno diga lo que diga
                    let (ch, cv) = if nc == 1 { (1, 1) } else { ((e[1] >> 4).clamp(1, 4) as usize, (e[1] & 15).clamp(1, 4) as usize) };
                    hm = hm.max(ch);
                    vm = vm.max(cv);
                    comps.push(Comp { id: e[0], h: ch, v: cv, tq: (e[2] & 3) as usize, bw: 0, bh: 0, dc: 0, ac: 0, pred: 0, q: [0; 64] });
                }
                (f.mx, f.my) = (w.div_ceil(8 * hm), h.div_ceil(8 * vm));
                for (i, c) in comps.iter_mut().enumerate() {
                    c.bw = f.mx * c.h;
                    c.bh = f.my * c.v;
                    f.orden.extend(std::iter::repeat_n(i, c.h * c.v));
                }
                f.nb = f.orden.len();
                // cada bloque gasta al menos un bit
                let caben = (d.len() - p.min(d.len())).saturating_mul(8).div_ceil(f.mx * f.nb).max(1);
                if caben < f.my {
                    f.my = caben;
                    h = caben * 8 * vm;
                    comps.iter_mut().for_each(|c| c.bh = f.my * c.v);
                }
            }
            0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf => return None,
            0xdd => dri = *s.first()? as usize * 256 + *s.get(1)? as usize,
            0xee => {
                if s.len() >= 12 && s.starts_with(b"Adobe") {
                    adobe = Some(s[11]);
                }
            }
            0xda => {
                if comps.is_empty() || s.is_empty() {
                    return None;
                }
                let ns = s[0] as usize;
                if s.len() < 1 + 2 * ns + 3 || ns == 0 {
                    continue;
                }
                let mut cs = vec![];
                for k in 0..ns {
                    let id = s[1 + 2 * k];
                    let i = comps.iter().position(|c| c.id == id).unwrap_or(k.min(comps.len() - 1));
                    comps[i].dc = (s[2 + 2 * k] >> 4 & 3) as usize;
                    comps[i].ac = (s[2 + 2 * k] & 3) as usize;
                    if !cs.contains(&i) {
                        cs.push(i);
                    }
                }
                let t = &s[1 + 2 * ns..];
                let (ss, se, ah, al) = (t[0] as usize, (t[1] as usize).min(63), t[2] >> 4, t[2] & 15);
                barridos += 1;
                // lo normal: todo de una vez y nada detrás
                if !prog && barridos == 1 && cs.iter().copied().eq(0..comps.len()) {
                    // si no llega a hacer falta ninguna marca, es como si no las trajera
                    let dri = if dri < f.mx * f.my { dri } else { 0 };
                    if let Some(dat) = Datos::new(d, p, dri) {
                        let vacia = Huff::new(&[0; 16], &[]);
                        let t = comps.iter().map(|c| (dc[c.dc].as_deref().unwrap_or(&vacia), ac[c.ac].as_deref().unwrap_or(&vacia))).collect();
                        cuantiza(&mut comps, &qt);
                        let ycc = es_ycc(&comps, adobe, transform);
                        de_una(Lector::new(dat, &f, t, dri), &Planos { w, h, m: (hm, vm), comps: &comps, f: &f, des: prec - 8, ycc }, &mut obra, &mut filas);
                        break;
                    }
                }
                if co.is_empty() {
                    co = vec![[0; 64]; f.mx * f.my * f.nb];
                }
                let mut b = Bits::new(d, p);
                let (ss, se) = if prog { (ss.min(63), se) } else { (0, 63) };
                barrido(&mut b, &mut comps, &mut co, &cs, &dc, &ac, prog, ss, se, ah as u32, al as u32, dri, (w, h, hm, vm));
                p = b.p;
                if barridos > 2000 {
                    break;
                }
            }
            _ => {}
        }
    }
    if comps.is_empty() || barridos == 0 {
        return None;
    }
    if obra.y == 0 {
        cuantiza(&mut comps, &qt);
        let todo = [Tira { bloques: co, ..Default::default() }];
        let ycc = es_ycc(&comps, adobe, transform);
        let p = Planos { w, h, m: (hm, vm), comps: &comps, f: &f, des: prec - 8, ycc };
        let paso = if filas.is_some() { 32 } else { f.my };
        for de in (0..f.my).step_by(paso) {
            p.sigue(&mut obra, &todo, f.my.min(de + paso));
            entrega(&mut obra, &mut filas);
        }
    }
    Some(obra.datos)
}

fn cuantiza(comps: &mut [Comp], qt: &[[u16; 64]; 4]) {
    for c in comps {
        c.q = qt[c.tq].map(|x| x as i32);
    }
}

/// ¿Viene en luz y color?
fn es_ycc(comps: &[Comp], adobe: Option<u8>, transform: Option<i64>) -> bool {
    match (comps.len(), adobe, transform) {
        (3, Some(t), _) => t != 0,
        (4, Some(t), _) => t == 2,
        (3, None, Some(t)) => t != 0,
        (4, None, Some(t)) => t != 0,
        (3, None, None) => !(comps[0].id == b'R' && comps[1].id == b'G' && comps[2].id == b'B'),
        _ => false,
    }
}

/// Las filas que ya están, a quien las quiera.
fn entrega(obra: &mut Obra, filas: &mut Filas) {
    if let Some(f) = filas {
        f(&obra.datos);
        obra.fuera = obra.y;
        obra.datos.clear();
    }
}

/// De los datos a la imagen por tandas, sin tener nunca todos los coeficientes en memoria.
fn de_una(mut l: Lector, p: &Planos, obra: &mut Obra, filas: &mut Filas) {
    let (mx, my, nb) = (p.f.mx, p.f.my, p.f.nb);
    let mut tiras: Vec<Tira> = vec![];
    let mut fila = 0;
    while fila < my {
        let nuevas = l.tanda();
        // solo filas enteras, salvo que ya no haya más
        fila = nuevas.last().map_or(my, |t| t.hasta(nb) / mx);
        tiras.extend(nuevas);
        p.sigue(obra, &tiras, fila);
        entrega(obra, filas);
        for t in tiras.extract_if(.., |t| t.hasta(nb) <= fila * mx) {
            l.devuelve(t);
        }
    }
}

/// El alto, cuando la cabecera dice 0, viene en un segmento DNL detrás del primer barrido.
fn buscar_dnl(d: &[u8]) -> Option<usize> {
    d.windows(6).find(|v| v[0] == 0xff && v[1] == 0xdc && v[2] == 0 && v[3] == 4).map(|v| v[4] as usize * 256 + v[5] as usize)
}

#[allow(clippy::too_many_arguments)]
fn barrido(
    b: &mut Bits, comps: &mut [Comp], co: &mut [[i16; 64]], cs: &[usize], dc: &[Option<Box<Huff>>; 4], ac: &[Option<Box<Huff>>; 4], prog: bool, ss: usize, se: usize, ah: u32,
    al: u32, dri: usize, (w, h, hm, vm): (usize, usize, usize, usize),
) {
    let solo = cs.len() == 1;
    let (mx, my) = if solo {
        let c = &comps[cs[0]];
        ((w * c.h).div_ceil(8 * hm), (h * c.v).div_ceil(8 * vm))
    } else {
        (w.div_ceil(8 * hm), h.div_ceil(8 * vm))
    };
    let vacia = Box::new(Huff::new(&[0; 16], &[]));
    let mut eob = 0i32;
    let mut quedan = dri;
    for c in comps.iter_mut() {
        c.pred = 0;
    }
    let total = mx * my;
    // dónde empieza cada componente dentro de un grupo de bloques, y cuántos tiene cada uno
    let nb: usize = comps.iter().map(|c| c.h * c.v).sum();
    let mw = comps[0].bw / comps[0].h;
    let mut de = [0; 4];
    for i in 1..comps.len() {
        de[i] = de[i - 1] + comps[i - 1].h * comps[i - 1].v;
    }
    let mut m = 0;
    while m < total {
        if dri > 0 && quedan == 0 {
            // reinicio
            *b = Bits::new(b.d, b.p);
            // busca la marca RSTn; si la que hay es otra, se acaba
            let mut q = b.p;
            loop {
                match (b.d.get(q), b.d.get(q + 1)) {
                    (Some(0xff), Some(0xd0..=0xd7)) => {
                        b.p = q + 2;
                        break;
                    }
                    (Some(0xff), Some(0 | 0xff)) | (Some(_), Some(_)) if !(b.d[q] == 0xff && !matches!(b.d[q + 1], 0 | 0xff)) => q += 1,
                    _ => {
                        b.p = q;
                        return;
                    }
                }
            }
            quedan = dri;
            eob = 0;
            for c in comps.iter_mut() {
                c.pred = 0;
            }
        }
        quedan = quedan.wrapping_sub(1);
        if b.marca && b.n == 0 && dri == 0 {
            return;
        }
        for &i in cs {
            let c = &mut comps[i];
            let hd = dc[c.dc].as_ref().unwrap_or(&vacia);
            let ha = ac[c.ac].as_ref().unwrap_or(&vacia);
            let (nx, ny) = if solo { (1, 1) } else { (c.h, c.v) };
            for v in 0..ny {
                for u in 0..nx {
                    let k = if solo {
                        let (bx, by) = (m % mx, m / mx);
                        (by / c.v * mw + bx / c.h) * nb + de[i] + by % c.v * c.h + bx % c.h
                    } else {
                        m * nb + de[i] + v * c.h + u
                    };
                    let Some(bl) = co.get_mut(k) else { continue };
                    if !prog {
                        b.bloque(bl, hd, ha, &mut c.pred);
                    } else if ss == 0 {
                        if ah == 0 {
                            let t = b.huff(hd) as u32 & 15;
                            c.pred = c.pred.wrapping_add(b.ext(t));
                            bl[0] = (c.pred << al) as i16;
                        } else if b.bits(1) == 1 {
                            bl[0] |= 1 << al;
                        }
                    } else if ah == 0 {
                        if eob > 0 {
                            eob -= 1;
                            continue;
                        }
                        let mut k = ss;
                        while k <= se {
                            let rs = b.huff(ha);
                            let (r, s) = ((rs >> 4) as u32, (rs & 15) as u32);
                            if s == 0 {
                                if r < 15 {
                                    eob = (1 << r) - 1;
                                    if r > 0 {
                                        eob += b.bits(r);
                                    }
                                    break;
                                }
                                k += 16;
                                continue;
                            }
                            k += r as usize;
                            let v = b.ext(s);
                            if k > 63 {
                                break;
                            }
                            bl[ZZ[k] as usize] = (v << al) as i16;
                            k += 1;
                        }
                    } else {
                        refina(b, bl, ha, ss, se, al, &mut eob);
                    }
                }
            }
        }
        m += 1;
    }
}

fn refina(b: &mut Bits, bl: &mut [i16; 64], ha: &Huff, ss: usize, se: usize, al: u32, eob: &mut i32) {
    let (p1, m1) = (1i16 << al, -1i16 << al);
    let mut k = ss;
    let corrige = |b: &mut Bits, c: &mut i16| {
        if b.bits(1) == 1 && *c & p1 == 0 {
            *c += if *c >= 0 { p1 } else { m1 };
        }
    };
    if *eob == 0 {
        while k <= se {
            let rs = b.huff(ha);
            let (mut r, s) = ((rs >> 4) as i32, rs & 15);
            let mut v = 0;
            if s == 0 {
                if r < 15 {
                    *eob = 1 << r;
                    if r > 0 {
                        *eob += b.bits(r as u32);
                    }
                    break;
                }
            } else {
                v = if b.bits(1) == 1 { p1 } else { m1 };
            }
            while k <= se {
                let c = &mut bl[ZZ[k] as usize];
                if *c != 0 {
                    corrige(b, c);
                } else {
                    if r == 0 {
                        if v != 0 {
                            *c = v;
                        }
                        k += 1;
                        break;
                    }
                    r -= 1;
                }
                k += 1;
            }
        }
    }
    if *eob > 0 {
        while k <= se {
            let c = &mut bl[ZZ[k] as usize];
            if *c != 0 {
                corrige(b, c);
            }
            k += 1;
        }
        *eob -= 1;
    }
}

