//! La lectura de un JPEG secuencial, repartida entre los hilos.
//!
//! Si trae marcas de reinicio, cada tramo entre dos marcas se lee por su cuenta. Si no las trae, se empieza a leer a la vez por
//! varios sitios sin saber si allí empieza un bloque: un código de Huffman leído desde mal sitio acaba cayendo enseguida en uno
//! bueno, y desde ahí todo lo leído vale. Solo se da por bueno cuando quien viene leyendo desde el principio pasa exactamente por
//! el mismo bit empezando también un grupo de bloques, así que sale lo mismo que leyéndolo de un tirón.
//!
//! No se lee todo antes de seguir, sino a tandas, y los bloques de cada una se reutilizan en la siguiente: ocupan el doble que la
//! imagen.
use super::Forma;
use super::bits::{Bits, Huff};
use crate::pool::reparte;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

/// Los bloques de una tanda: unos 16 MB.
const TANDA: usize = 1 << 17;
/// De cuántos en cuántos grupos se pide permiso para seguir leyendo desde un sitio que puede no ser bueno.
const LOTE: usize = 64;

type Bloques = Vec<[i16; 64]>;

/// Grupos de bloques seguidos, en el orden en que vienen.
#[derive(Default)]
pub(super) struct Tira {
    /// Qué grupo es el primero que vale.
    pub(super) desde: usize,
    /// Cuántos de los primeros no valen.
    pub(super) salta: usize,
    pub(super) bloques: Bloques,
    /// Lo que hay que sumar al primer coeficiente de cada componente.
    pub(super) dc: [i16; 4],
}
impl Tira {
    pub(super) fn mcus(&self, nb: usize) -> usize {
        self.bloques.len() / nb - self.salta
    }
    pub(super) fn hasta(&self, nb: usize) -> usize {
        self.desde + self.mcus(nb)
    }
}

/// Lo que se sabe de los datos antes de leerlos.
pub(super) struct Datos<'a> {
    d: &'a [u8],
    /// Dónde empieza cada tramo.
    tramos: Vec<usize>,
    fin: usize,
}
impl<'a> Datos<'a> {
    /// Busca las marcas a partir de `p`. Nada si detrás de los datos hay algo más que el final de la imagen.
    pub(super) fn new(d: &'a [u8], p: usize, dri: usize) -> Option<Datos<'a>> {
        let mut q = p.min(d.len());
        let mut tramos = vec![q];
        loop {
            // de 32 en 32 mientras no haya ningún 0xff
            while let Some(t) = d.get(q..q + 32) {
                if t.iter().fold(false, |a, x| a | (*x == 0xff)) {
                    break;
                }
                q += 32;
            }
            let Some(k) = d[q..].iter().position(|x| *x == 0xff) else { return Some(Datos { d, tramos, fin: d.len() }) };
            q += k;
            match d.get(q + 1) {
                Some(0) => q += 2,
                Some(0xd0..=0xd7) if dri > 0 => {
                    q += 2;
                    tramos.push(q);
                }
                None | Some(0xd9) => return Some(Datos { d, tramos, fin: q }),
                _ => return None,
            }
        }
    }
}

/// Un trozo leído sin saber si se empezó por buen sitio.
struct Trozo<'a> {
    bloques: Bloques,
    /// Dónde empezaba cada grupo.
    marcas: Vec<(usize, u32)>,
    b: Bits<'a>,
    pred: [i32; 4],
    /// Se quedó a medias para no gastar más memoria.
    corto: bool,
}

pub(super) struct Lector<'a> {
    dat: Datos<'a>,
    f: &'a Forma,
    /// La del primer coeficiente y la de los demás, por componente.
    tablas: Vec<(&'a Huff, &'a Huff)>,
    dri: usize,
    nh: usize,
    /// Por dónde se va.
    van: usize,
    b: Bits<'a>,
    pred: [i32; 4],
    libres: Mutex<Vec<Bloques>>,
}

impl<'a> Lector<'a> {
    pub(super) fn new(dat: Datos<'a>, f: &'a Forma, tablas: Vec<(&'a Huff, &'a Huff)>, dri: usize) -> Lector<'a> {
        let b = Bits::new(dat.d, dat.tramos[0]);
        let nh = if dat.fin - dat.tramos[0] > 1 << 16 { crate::freno::hilos() } else { 1 };
        Lector { dat, f, tablas, dri, nh, van: 0, b, pred: [0; 4], libres: Mutex::default() }
    }
    #[inline(always)]
    fn grupo(&self, b: &mut Bits, pred: &mut [i32; 4], o: &mut Bloques) {
        for &c in &self.f.orden {
            o.push([0; 64]);
            b.bloque(o.last_mut().unwrap(), self.tablas[c].0, self.tablas[c].1, &mut pred[c]);
        }
    }
    fn vacios(&self) -> Bloques {
        self.libres.lock().unwrap().pop().unwrap_or_default()
    }
    /// Ya no hacen falta los bloques de una tira.
    pub(super) fn devuelve(&self, t: Tira) {
        let mut b = t.bloques;
        b.clear();
        self.libres.lock().unwrap().push(b);
    }
    /// Los grupos siguientes. Ninguno si ya no hay más.
    pub(super) fn tanda(&mut self) -> Vec<Tira> {
        let nb = self.f.nb;
        let mut t = if self.van >= self.f.mx * self.f.my {
            vec![]
        } else if self.dri > 0 {
            self.por_tramos()
        } else {
            self.a_ciegas()
        };
        for t in &mut t {
            // detrás del último puede haber salido alguno más
            t.bloques.truncate((t.salta + (self.f.mx * self.f.my).saturating_sub(t.desde)) * nb);
        }
        t.retain(|t| t.mcus(nb) > 0);
        if let Some(t) = t.last() {
            self.van = t.hasta(nb);
        }
        t
    }
    /// En más partes que hilos, que no todas cuestan lo mismo.
    fn partes(&self) -> usize {
        if self.nh > 1 { 3 * self.nh } else { 1 }
    }
    fn por_tramos(&self) -> Vec<Tira> {
        let (nb, dri, total) = (self.f.nb, self.dri, self.f.mx * self.f.my);
        let de = self.van / dri;
        let n = self.dat.tramos.len().min(total.div_ceil(dri)).saturating_sub(de).min((TANDA / (dri * nb)).max(1));
        if n == 0 {
            return vec![];
        }
        let por = n.div_ceil(self.partes());
        let mut tiras: Vec<Tira> = (0..n).step_by(por).map(|i| Tira { desde: (de + i) * dri, bloques: self.vacios(), ..Default::default() }).collect();
        reparte(self.nh, tiras.iter_mut().collect(), |t: &mut Tira| {
            let mcus = (por * dri).min((de + n) * dri - t.desde).min(total - t.desde);
            t.bloques.reserve_exact(mcus * nb);
            for (k, p) in self.dat.tramos[t.desde / dri..].iter().take(mcus.div_ceil(dri)).enumerate() {
                let (mut b, mut pred) = (Bits::new(self.dat.d, *p), [0; 4]);
                let hasta = ((k + 1) * dri).min(mcus);
                for _ in k * dri..hasta {
                    if b.agotado() {
                        break;
                    }
                    self.grupo(&mut b, &mut pred, &mut t.bloques);
                }
                t.bloques.resize(hasta * nb, [0; 64]);
            }
        });
        tiras
    }
    fn a_ciegas(&mut self) -> Vec<Tira> {
        let (nb, total, d) = (self.f.nb, self.f.mx * self.f.my, self.dat.d);
        let partes = self.partes();
        // los bytes que tocan, si lo que queda está repartido por igual
        let (quedan, caben) = (total - self.van, (TANDA / nb).max(1));
        let bytes = self.dat.fin.saturating_sub(self.b.p);
        let ultima = quedan <= caben + caben / 2;
        let bytes = if ultima { bytes } else { (bytes as u64 * caben as u64 / quedan as u64) as usize };
        let corte = |i: usize| {
            let mut p = self.b.p + (bytes as u64 * i as u64 / partes as u64) as usize;
            while i > 0 && p < self.dat.fin && d[p - 1] == 0xff {
                p += 1;
            }
            p
        };
        // leyendo desde mal sitio pueden salir más bloques de los que hay
        let permisos = AtomicIsize::new((2 * caben.min(quedan) / LOTE + 2 * partes) as isize);
        let trozos: Vec<Mutex<Option<Trozo>>> = (0..partes).map(|_| Mutex::new(None)).collect();
        reparte(self.nh, (0..partes).collect(), |i| {
            let hasta = if ultima && i + 1 == partes { usize::MAX } else { corte(i + 1) };
            let (b, pred) = if i == 0 { (self.b.clone(), self.pred) } else { (Bits::new(d, corte(i)), [0; 4]) };
            let mut t = Trozo { bloques: self.vacios(), marcas: vec![], b, pred, corto: false };
            t.bloques.reserve(quedan.min(caben) / partes * nb);
            let mut n = 0;
            while n < quedan && !t.b.agotado() && (t.b.p < hasta || i == 0 && n == 0) {
                if n % LOTE == 0 && permisos.fetch_sub(1, Relaxed) <= 0 && (i > 0 || n > 0) {
                    t.corto = true;
                    break;
                }
                if i > 0 && !t.b.relleno() {
                    t.marcas.push((t.b.p, t.b.n));
                }
                self.grupo(&mut t.b, &mut t.pred, &mut t.bloques);
                n += 1;
            }
            *trozos[i].lock().unwrap() = Some(t);
        });
        // se van enganchando: del final de cada uno se sigue leyendo hasta pasar por donde empezó un grupo del siguiente
        let mut tiras: Vec<Tira> = vec![];
        let mut corto = false;
        for (i, t) in trozos.into_iter().enumerate() {
            let Some(t) = t.into_inner().unwrap() else { break };
            let (mut van, mut j, mut dc) = (tiras.last().map_or(self.van, |t| t.hasta(nb)), 0, [0; 4]);
            if i > 0 {
                let (mut b, mut pred) = (self.b.clone(), self.pred);
                let mut puente = Tira { desde: van, bloques: self.vacios(), ..Default::default() };
                let casa = !corto
                    && loop {
                        if van >= total || b.agotado() {
                            break false;
                        }
                        let aqui = if b.relleno() { usize::MAX } else { Bits::sitio(d, b.p, b.n) };
                        while t.marcas.get(j).is_some_and(|m| Bits::sitio(d, m.0, m.1) < aqui) {
                            j += 1;
                        }
                        match t.marcas.get(j) {
                            None => break false,
                            Some(m) if Bits::sitio(d, m.0, m.1) == aqui => break true,
                            _ => {}
                        }
                        self.grupo(&mut b, &mut pred, &mut puente.bloques);
                        van += 1;
                    };
                (self.b, self.pred) = (b, pred);
                tiras.push(puente);
                if !casa {
                    self.devuelve(Tira { bloques: t.bloques, ..Default::default() });
                    continue;
                }
                for (c, dc) in dc.iter_mut().enumerate().take(self.tablas.len()) {
                    // por dónde iba él en ese punto
                    let suyo = if j == 0 { 0 } else { t.bloques[(j - 1) * nb + self.f.orden.iter().rposition(|x| *x == c).unwrap()][0] };
                    *dc = (self.pred[c] as i16).wrapping_sub(suyo);
                }
            }
            corto = t.corto;
            self.b = t.b;
            self.pred = std::array::from_fn(|c| t.pred[c].wrapping_add(dc[c] as i32));
            tiras.push(Tira { desde: van, salta: j, bloques: t.bloques, dc });
        }
        tiras
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Entre varios hilos salen los mismos bloques que de un tirón, con marcas de reinicio y sin ellas, y aunque falten datos.
    #[test]
    fn repartido_sale_lo_mismo() {
        let mut x = 5u32;
        let mut azar = || {
            x = x.wrapping_mul(1664525).wrapping_add(1013904223);
            (x >> 24) as u8
        };
        // dos pares de tablas distintos: el segundo componente se lee de otra manera
        let cuantos = |v: &[(usize, u8)]| -> [u8; 16] {
            let mut c = [0; 16];
            v.iter().for_each(|(l, n)| c[l - 1] = *n);
            c
        };
        let dc = [Huff::new(&cuantos(&[(2, 3), (4, 3)]), &[0, 2, 3, 5, 7, 9]), Huff::new(&cuantos(&[(1, 1), (3, 3)]), &[1, 0, 4, 6])];
        let ac = [
            Huff::new(&cuantos(&[(2, 2), (3, 2), (5, 7)]), &[0, 1, 2, 0x11, 0x21, 0x43, 0xf0, 0x35, 8, 0x71, 0xa2]),
            Huff::new(&cuantos(&[(1, 1), (3, 2), (12, 200)]), &std::array::from_fn::<u8, 203, _>(|i| (i * 7) as u8)),
        ];
        for (orden, dri, falta) in [(vec![0, 0, 0, 0, 1, 2], 0, 0), (vec![0], 0, 0), (vec![0, 1, 2], 0, 700_000), (vec![0, 0, 1, 2], 97, 0), (vec![0, 1], 5000, 900_000)] {
            let f = Forma { mx: 450, my: 400, nb: orden.len(), orden };
            let n = f.orden.iter().max().unwrap() + 1;
            let mut d = vec![];
            while d.len() < 1_500_000 - falta {
                let c = azar();
                d.push(c);
                if c == 0xff {
                    d.push(0);
                }
                // también alguna marca en mal sitio: los tramos salen más cortos o más largos de lo que dicen
                if dri > 0 && d.len() % (dri * 9) == 0 {
                    d.extend([0xff, 0xd0]);
                }
            }
            d.extend([0xff, 0xd9]);
            let tablas: Vec<_> = (0..n).map(|i| (&dc[(i > 0) as usize], &ac[(i > 0) as usize])).collect();
            let lee = |nh: usize| {
                let mut l = Lector::new(Datos::new(&d, 0, dri).unwrap(), &f, tablas.clone(), dri);
                l.nh = nh;
                let mut todo: Vec<[i16; 64]> = vec![];
                loop {
                    let t = l.tanda();
                    if t.is_empty() {
                        break todo;
                    }
                    for t in t {
                        assert_eq!(t.desde * f.nb, todo.len());
                        for (b, c) in t.bloques[t.salta * f.nb..].iter().zip(f.orden.iter().cycle()) {
                            let mut b = *b;
                            b[0] = b[0].wrapping_add(t.dc[*c]);
                            todo.push(b);
                        }
                        l.devuelve(t);
                    }
                }
            };
            let uno = lee(1);
            assert!(uno.len() > 50_000 && uno.len() <= f.mx * f.my * f.nb);
            for nh in [2, 3, 5] {
                assert!(uno == lee(nh), "{} bloques por grupo, {nh} hilos", f.nb);
            }
        }
    }
}
