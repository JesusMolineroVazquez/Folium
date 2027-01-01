//! El modo noche. La página se dibuja como siempre y después se le da la vuelta a la claridad, menos a las fotos: un negativo no hay
//! quien lo mire. Dónde están las fotos se pinta aparte, con el mismo pintor, así que salen con sus recortes y sus transparencias.
use crate::doc::Doc;
use crate::geom::{Rect, M};
use crate::image::{self, Imagen};
use crate::interp::cuenta;
use crate::lista::*;
use crate::obj::{Dict, Obj, Raw, Stream};
use crate::render::{self, Formato};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Lo que queda como está en una página al hacerse de noche.
pub enum Queda {
    Nada,
    /// La página ya es oscura: darle la vuelta la encendería.
    Todo,
    /// Lo que esta lista pinta de negro.
    Fotos(Arc<Lista>),
}

/// Más imágenes que estas en una página son trocitos de un dibujo.
const IMAGENES: usize = 4000;
const HONDO: usize = 16;

/// Lo que hay que dejar como está. `m` lleva de la lista a puntos de pantalla, y la página mide `ancho`×`alto`. Nada si `cancela` se
/// enciende antes de acabar.
pub fn mira(doc: &Doc, l: &Arc<Lista>, m: &M, ancho: f64, alto: f64, cancela: Option<&AtomicBool>) -> Option<Queda> {
    let hoja = Rect::new(0.0, 0.0, ancho, alto);
    if oscura(l, m, &hoja) {
        return Some(Queda::Todo);
    }
    let mut v = vec![];
    recoge(l, m, &hoja, 0, &mut v);
    if v.is_empty() || v.len() > IMAGENES {
        return Some(Queda::Nada);
    }
    let mut medidas: HashMap<*const image::Ref, Option<Medida>> = HashMap::new();
    for (r, _) in &v {
        if let std::collections::hash_map::Entry::Vacant(e) = medidas.entry(Arc::as_ptr(r)) {
            if cancela.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return None;
            }
            // acaba de dibujarse, así que lo normal es que ya esté descomprimida
            e.insert(Medida::de(&r.carga(doc, 256.0, 256.0, true)));
        }
    }
    let fotos = elige(&v, &medidas, ancho * alto);
    if fotos.is_empty() {
        return Some(Queda::Nada);
    }
    let d = Dict::from_vec(
        [("Width", Obj::Int(1)), ("Height", Obj::Int(1)), ("BitsPerComponent", Obj::Int(8)), ("ColorSpace", Obj::name("DeviceGray"))].map(|(k, v)| (k.as_bytes().into(), v)).to_vec(),
    );
    let s = Arc::new(Stream { dict: Arc::new(d), raw: Raw::Mem(Arc::new(vec![0])), id: (0, 0) });
    let negra = Arc::new(image::Ref::new(doc, &s, &Obj::Null)?);
    let r = Silueta { fotos, negra, hechas: HashMap::new() }.de(l, 0);
    Some(r.map_or(Queda::Nada, Queda::Fotos))
}

/// Un rectángulo opaco de un solo color: cuál es y qué color.
fn liso(l: &Lista, it: &Item) -> Option<(Rect, [f32; 3])> {
    let (tinta, r) = match &it.que {
        Que::Rect { i, tinta } => (*tinta, l.rects[*i as usize]),
        Que::Relleno { t, tinta, .. } => (*tinta, l.tz(t).como_rect()?),
        _ => return None,
    };
    match &l.tintas[tinta as usize] {
        Tinta::Color(c) if l.estados[it.est as usize].llano() => Some((r.corta(&de32(&it.caja)), *c)),
        _ => None,
    }
}
fn claridad(c: [f32; 3]) -> f32 {
    0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
}
/// ¿El último fondo que tapa la hoja entera es oscuro?
fn oscura(l: &Lista, m: &M, hoja: &Rect) -> bool {
    let fondo = l.items.iter().rev().filter(|_| m.recta()).find_map(|it| {
        let c = de32(&it.caja).con(m).corta(hoja);
        if c.vacio() || c.w() * c.h() < 0.95 * hoja.w() * hoja.h() {
            return None;
        }
        let (r, c) = liso(l, it)?;
        let r = r.con(m).corta(hoja);
        (!r.vacio() && r.w() * r.h() >= 0.95 * hoja.w() * hoja.h()).then_some(c)
    });
    fondo.is_some_and(|c| claridad(c) < 0.35)
}

/// Las imágenes que pueden ser fotos y lo que ocupan en la hoja.
fn recoge(l: &Lista, m: &M, hoja: &Rect, hondo: usize, v: &mut Vec<(Arc<image::Ref>, Rect)>) {
    for it in &l.items {
        if v.len() > IMAGENES || hondo > HONDO {
            return;
        }
        match &it.que {
            Que::Imagen { r, m: n } if r.con_tonos() => {
                let c = Rect::new(0.0, 0.0, 1.0, 1.0).con(&n.por(m)).corta(&de32(&it.caja).con(m)).corta(hoja);
                if !c.vacio() {
                    v.push((r.clone(), c));
                }
            }
            Que::Forma { l, m: n } | Que::Grupo { l, m: n, .. } => recoge(l, &n.por(m), hoja, hondo + 1, v),
            Que::Rect { tinta, .. } | Que::Relleno { tinta, .. } => {
                // los navegadores ponen así las fotos de fondo
                if let Tinta::Mosaico(p) = &l.tintas[*tinta as usize] {
                    recoge(&p.l, &p.m.por(m), hoja, hondo + 1, v);
                }
            }
            _ => {}
        }
    }
}

/// Cómo es una imagen, mirando unos cuantos píxeles.
#[derive(Clone)]
struct Medida {
    /// Cuánto hay de cada claridad, y cuánto de ello es casi gris, sobre uno.
    tonos: [f32; Medida::N],
    grises: [f32; Medida::N],
    /// Qué colores hay, con cuatro bits por canal.
    colores: Box<[u64; 64]>,
    /// Lo que se ve de ella, de 0 a 1.
    opaca: f32,
}
impl Medida {
    const N: usize = 32;
    fn de(im: &Imagen) -> Option<Medida> {
        if im.w == 0 || im.h == 0 || im.px.len() < im.w * im.h * im.n {
            return None;
        }
        let mut r = Medida { tonos: [0.0; 32], grises: [0.0; 32], colores: Box::new([0; 64]), opaca: 0.0 };
        let (nx, ny) = (im.w.min(64), im.h.min(64));
        for j in 0..ny {
            for i in 0..nx {
                // no siempre en la misma columna, por si hay algo que se repite
                let (x, y) = (((i * 2 + 1 + j % 2) * im.w / (nx * 2)).min(im.w - 1), (j * 2 + 1) * im.h / (ny * 2));
                let a = im.alfa.as_ref().filter(|a| a.w > 0 && a.h > 0).map_or(1.0, |a| a.px[y * a.h / im.h * a.w + x * a.w / im.w] as f32 / 255.0);
                let p = &im.px[(y * im.w + x) * im.n..][..im.n];
                let p = if im.n >= 3 { [p[0], p[1], p[2]] } else { [p[0]; 3] };
                let k = (claridad(p.map(|v| v as f32)) as usize * Self::N / 256).min(Self::N - 1);
                r.opaca += a;
                r.tonos[k] += a;
                if p.iter().max().unwrap() - p.iter().min().unwrap() < 56 {
                    r.grises[k] += a;
                }
                if a > 0.5 {
                    let c = (p[0] as usize >> 4) << 8 | (p[1] as usize >> 4) << 4 | p[2] as usize >> 4;
                    r.colores[c / 64] |= 1 << (c % 64);
                }
            }
        }
        if r.opaca > 0.0 {
            for t in r.tonos.iter_mut().chain(&mut r.grises) {
                *t /= r.opaca;
            }
        }
        r.opaca /= (nx * ny) as f32;
        Some(r)
    }
    /// Junta otra, que ocupa `k` de las dos.
    fn junta(&mut self, o: &Medida, k: f32) {
        let pon = |a: &mut f32, b: f32| *a += (b - *a) * k;
        self.tonos.iter_mut().zip(o.tonos).for_each(|(a, b)| pon(a, b));
        self.grises.iter_mut().zip(o.grises).for_each(|(a, b)| pon(a, b));
        self.colores.iter_mut().zip(o.colores.iter()).for_each(|(a, b)| *a |= b);
        pon(&mut self.opaca, o.opaca);
    }
    /// ¿Hay que dejarla como está? `parte`: lo que ocupa de la hoja.
    fn es_foto(&self, parte: f64) -> bool {
        let media: f32 = self.tonos.iter().enumerate().map(|(i, t)| t * (i as f32 + 0.5) / Self::N as f32).sum();
        let colores: u32 = self.colores.iter().map(|c| c.count_ones()).sum();
        // letras o un dibujo de un color sobre nada: si se quedaran como están, no se verían sobre el papel oscuro
        if self.opaca < 0.02 || self.opaca < 0.95 && colores < 32 {
            return false;
        }
        // y lo mismo un logotipo suelto con las letras oscuras
        if self.opaca < 0.7 && self.tonos[..7].iter().sum::<f32>() > 0.3 {
            return false;
        }
        // el papel: un gris claro que lo ocupa casi todo
        let papel = self.grises[16..].windows(5).map(|v| v.iter().sum::<f32>()).fold(0.0, f32::max);
        if parte > 0.5 {
            // una hoja escaneada, aunque esté amarillenta o mal iluminada
            return papel < 0.5 && (media < 0.55 || self.grises.iter().sum::<f32>() < 0.7);
        }
        if papel > 0.5 {
            // un objeto fotografiado sobre blanco tiene muchos más colores que un esquema
            return papel < 0.85 && colores > 220;
        }
        // un dibujo de pocos colores claros se puede oscurecer; si ya es oscuro, mejor no
        media < 0.5 || colores >= 16
    }
}

/// De las imágenes de la hoja, las que son fotos. Las que van pegadas son trozos de la misma, y se deciden juntas.
fn elige(v: &[(Arc<image::Ref>, Rect)], medidas: &HashMap<*const image::Ref, Option<Medida>>, hoja: f64) -> HashSet<*const image::Ref> {
    let mut jefe: Vec<usize> = (0..v.len()).collect();
    fn sube(j: &mut [usize], mut i: usize) -> usize {
        while j[i] != i {
            j[i] = j[j[i]];
            i = j[i];
        }
        i
    }
    let junto = |a: f64, b: f64| (a - b).abs() < 1.0;
    // ¿comparten más de la mitad del lado más corto?
    let de_lado = |a0: f64, a1: f64, b0: f64, b1: f64| a1.min(b1) - a0.max(b0) > 0.5 * (a1 - a0).min(b1 - b0);
    for (i, (_, a)) in v.iter().enumerate() {
        for (j, (_, b)) in v[..i].iter().enumerate() {
            let al_lado = (junto(a.x1, b.x0) || junto(a.x0, b.x1)) && de_lado(a.y0, a.y1, b.y0, b.y1);
            if al_lado || (junto(a.y1, b.y0) || junto(a.y0, b.y1)) && de_lado(a.x0, a.x1, b.x0, b.x1) {
                let (p, q) = (sube(&mut jefe, i), sube(&mut jefe, j));
                jefe[p] = q;
            }
        }
    }
    let mut grupos: HashMap<usize, (Medida, f64)> = HashMap::new();
    for (i, (r, c)) in v.iter().enumerate() {
        let Some(m) = &medidas[&Arc::as_ptr(r)] else { continue };
        let area = (c.w() * c.h()).max(1e-6);
        let j = sube(&mut jefe, i);
        grupos.entry(j).and_modify(|g| {
            g.1 += area;
            g.0.junta(m, (area / g.1) as f32);
        }).or_insert_with(|| (m.clone(), area));
    }
    let fotos: HashSet<usize> = grupos.into_iter().filter(|(_, (m, area))| m.es_foto(area / hoja)).map(|g| g.0).collect();
    (0..v.len()).filter(|i| fotos.contains(&sube(&mut jefe, *i))).map(|i| Arc::as_ptr(&v[i].0)).collect()
}

/// Hace, de una lista, otra que pinta de negro donde hay fotos.
struct Silueta {
    fotos: HashSet<*const image::Ref>,
    negra: Arc<image::Ref>,
    hechas: HashMap<usize, Option<Arc<Lista>>>,
}
impl Silueta {
    fn de(&mut self, l: &Lista, hondo: usize) -> Option<Arc<Lista>> {
        if hondo > HONDO {
            return None;
        }
        if let Some(r) = self.hechas.get(&l.id) {
            return r.clone();
        }
        let mut o = Lista { tintas: vec![Tinta::Color([0.0; 3]), Tinta::Color([1.0; 3])], ..Default::default() };
        let mut clips = HashMap::new();
        let mut estados = HashMap::new();
        // por dónde van las fotos
        let mut zona = Rect::NADA;
        for it in &l.items {
            let est = &l.estados[it.est as usize];
            let que = match &it.que {
                Que::Imagen { r, m } if self.fotos.contains(&Arc::as_ptr(r)) => match r.opacidad() {
                    Some(a) => Que::Plantilla { r: a.clone(), m: m.clone(), tinta: 0 },
                    None => Que::Imagen { r: self.negra.clone(), m: m.clone() },
                },
                Que::Forma { l, m } | Que::Grupo { l, m, .. } => {
                    let Some(l) = self.de(l, hondo + 1) else { continue };
                    if est.alfa == 1.0 && est.masc.is_none() {
                        Que::Forma { l, m: m.clone() }
                    } else {
                        Que::Grupo { l, m: m.clone(), aislado: true, ko: false }
                    }
                }
                Que::Rect { tinta, .. } | Que::Relleno { tinta, .. } => match &l.tintas[*tinta as usize] {
                    Tinta::Mosaico(p) => {
                        let Some(d) = self.de(&p.l, hondo + 1) else { continue };
                        o.tintas.push(Tinta::Mosaico(Arc::new(Mosaico { l: d, m: p.m, caja: p.caja, px: p.px, py: p.py })));
                        let tinta = o.tintas.len() as u32 - 1;
                        match &it.que {
                            Que::Rect { i, .. } => {
                                o.rects.push(l.rects[*i as usize]);
                                Que::Rect { i: o.rects.len() as u32 - 1, tinta }
                            }
                            Que::Relleno { t, par, sueltos, .. } => {
                                let z = l.tz(t);
                                let n = Trozo { o: o.ops.len() as u32, no: t.no, p: o.pts.len() as u32, np: t.np };
                                o.ops.extend_from_slice(z.ops);
                                o.pts.extend_from_slice(z.p);
                                Que::Relleno { t: n, par: *par, tinta, sueltos: *sueltos }
                            }
                            _ => continue,
                        }
                    }
                    _ => {
                        // un cuadro opaco encima de una foto, con su texto, ya no es la foto; una raya no cuenta
                        let Some((r, _)) = liso(l, it) else { continue };
                        let c = r.corta(&zona);
                        if c.vacio() || r.w().min(r.h()) < 0.03 * zona.w().max(zona.h()) {
                            continue;
                        }
                        o.rects.push(r);
                        Que::Rect { i: o.rects.len() as u32 - 1, tinta: 1 }
                    }
                },
                _ => continue,
            };
            if !matches!(que, Que::Rect { tinta: 1, .. }) {
                zona = zona.une(&de32(&it.caja));
            }
            let est = *estados.entry(it.est).or_insert_with(|| {
                o.estados.push(Estado { alfa: est.alfa, mezcla: Mezcla::Normal, masc: est.masc.clone() });
                o.estados.len() as u32 - 1
            });
            let clip = Self::clip(l, it.clip, &mut o, &mut clips);
            o.items.push(Item { que, clip, est, caja: it.caja });
        }
        let r = (!zona.vacio()).then(|| cuenta(o));
        self.hechas.insert(l.id, r.clone());
        r
    }
    /// El recorte `k` de `l`, con todos los de arriba, en `o`.
    fn clip(l: &Lista, k: u32, o: &mut Lista, hechos: &mut HashMap<u32, u32>) -> u32 {
        // de abajo arriba, hasta uno que ya esté
        let mut faltan = vec![];
        let mut i = k;
        while i != 0 && !hechos.contains_key(&i) {
            faltan.push(i);
            i = l.clips[i as usize - 1].padre;
        }
        for i in faltan.into_iter().rev() {
            let n = &l.clips[i as usize - 1];
            let que = match &n.que {
                Clip::Rect(r) => Clip::Rect(*r),
                Clip::Path(p, par) => Clip::Path(p.clone(), *par),
            };
            let padre = if n.padre == 0 { 0 } else { hechos[&n.padre] };
            o.clips.push(Nodo { padre, que, caja: n.caja, hasta: 0 });
            hechos.insert(i, o.clips.len() as u32);
        }
        if k == 0 {
            0
        } else {
            hechos[&k]
        }
    }
}

/// Lo más claro y lo más oscuro que se pone de noche: ni blanco ni negro del todo, que cansan.
pub const PAPEL: i32 = 20;
const TRAMO: i32 = 215;

/// Da la vuelta a la claridad sin cambiar el tono: un rojo sigue siendo rojo.
#[inline(always)]
fn vuelta(r: i32, g: i32, b: i32) -> [i32; 3] {
    let l = (77 * r + 150 * g + 29 * b + 128) >> 8;
    [r, g, b].map(|c| (PAPEL + ((TRAMO * (255 + c - 2 * l)) >> 8)).clamp(0, 255))
}
/// Y lo deshace, casi.
#[inline(always)]
fn revuelta(r: i32, g: i32, b: i32) -> [i32; 3] {
    let q = |c: i32| (c - PAPEL) * 256 / TRAMO;
    let l = 255 - q((77 * r + 150 * g + 29 * b + 128) >> 8);
    [r, g, b].map(|c| (q(c) + 2 * l - 255).clamp(0, 255))
}
/// Pasa de día a noche, o de noche a día, un píxel (azul, verde, rojo y opacidad), sea o no de una foto: para enseñar algo mientras se
/// dibuja bien.
#[inline]
pub fn de_golpe(p: u32, a_noche: bool) -> u32 {
    let (r, g, b) = ((p >> 16 & 255) as i32, (p >> 8 & 255) as i32, (p & 255) as i32);
    let v = if a_noche { vuelta(r, g, b) } else { revuelta(r, g, b) };
    p & 0xFF000000 | (v[0] << 16 | v[1] << 8 | v[2]) as u32
}

/// Hace de noche lo ya dibujado en `px`, la ventana de `w`×`h` píxeles a la que lleva `m`.
#[allow(clippy::too_many_arguments)]
pub fn aplica(doc: &Doc, q: &Queda, m: &M, w: usize, h: usize, px: &mut [u8], paso: usize, f: Formato, cancela: Option<&AtomicBool>) {
    if w == 0 || h == 0 || px.len() < paso * (h - 1) + w * f.bytes() {
        return;
    }
    let mut mascara = vec![];
    match q {
        Queda::Todo => return,
        Queda::Fotos(l) => {
            let c = l.caja.con(m);
            if c.x1 > -1.0 && c.y1 > -1.0 && c.x0 < w as f64 + 1.0 && c.y0 < h as f64 + 1.0 {
                mascara.resize(w * h * 3, 255);
                render::dibuja(doc, l, m, w, h, &mut mascara, w * 3, Formato::Rgb, cancela);
            }
        }
        Queda::Nada => {}
    }
    let (r, b) = if f == Formato::Bgra { (2, 0) } else { (0, 2) };
    let n = f.bytes();
    for (y, fila) in px.chunks_mut(paso).take(h).enumerate() {
        let fila = &mut fila[..w * n];
        if mascara.is_empty() {
            for p in fila.chunks_exact_mut(n) {
                let v = vuelta(p[r] as i32, p[1] as i32, p[b] as i32);
                (p[r], p[1], p[b]) = (v[0] as u8, v[1] as u8, v[2] as u8);
            }
            continue;
        }
        for (p, k) in fila.chunks_exact_mut(n).zip(mascara[y * w * 3..].chunks_exact(3)) {
            let k = k[0] as i32;
            if k == 0 {
                continue;
            }
            let d = [p[r] as i32, p[1] as i32, p[b] as i32];
            let v = vuelta(d[0], d[1], d[2]);
            let v: [u8; 3] = std::array::from_fn(|i| ((v[i] * k + d[i] * (255 - k) + 127) / 255) as u8);
            (p[r], p[1], p[b]) = (v[0], v[1], v[2]);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn ida_y_vuelta() {
        assert_eq!(vuelta(255, 255, 255), [20; 3]);
        assert_eq!(vuelta(0, 0, 0), [234; 3]);
        // el rojo sigue siendo lo que más tiene un rojo
        let r = vuelta(200, 30, 30);
        assert!(r[0] > r[1] + 100 && r[1] == r[2]);
        for c in [[0, 0, 0], [255, 255, 255], [128, 128, 128], [150, 100, 90]] {
            let v = vuelta(c[0], c[1], c[2]);
            let d = revuelta(v[0], v[1], v[2]);
            assert!(c.iter().zip(d).all(|(a, b)| (a - b).abs() < 6), "{c:?} {d:?}");
        }
    }
}
