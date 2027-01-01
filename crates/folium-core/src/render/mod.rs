//! El pintor: de una `Lista` a píxeles, por baldosas y en varios hilos.
use crate::color::Rgb;
use crate::doc::Doc;
use crate::freno;
use crate::geom::{IRect, M, Rect};
use crate::image::Imagen;
use crate::lista::*;
use crate::path::{Path, Trazo};
use crate::raster::{Cob, Raster};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

mod cadena;
mod capa;
mod fino;
mod glifos;
mod imagen;
mod mezcla;
mod mosaico;
mod recorte;
mod repetido;
mod tinta;

use capa::{Borde, Capa, Junta, Px, a_bytes, copia};
use glifos::{ClaveGlifo, CobGlifo};
use imagen::{aislada, enorme, tramo_dentro};
use mezcla::{Fuente, compon};
use recorte::{Masc, Recorte, nodo_caja};
use repetido::{ClaveHecho, PESADA};

/// En qué orden van los bytes de cada píxel de salida.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Formato {
    Rgb,
    Rgba,
    Bgra,
}
impl Formato {
    pub fn bytes(self) -> usize {
        if self == Formato::Rgb {
            3
        } else {
            4
        }
    }
}

/// Lo que comparten los hilos.
struct Ctx<'a> {
    doc: &'a Doc,
    medias: Mutex<HashMap<usize, (Px, f32)>>,
    /// Las celdas pequeñas de los mosaicos, ya reducidas a tantos puntos por lado.
    celdas: Mutex<HashMap<(usize, usize), Arc<Vec<Px>>>>,
    indices: HashMap<(usize, [u64; 6]), Vec<Vec<u32>>>,
    cancela: Option<&'a AtomicBool>,
    /// Puntos por lado de píxel en los grupos que se dibujan finos.
    puntos: i32,
    texturas: fino::Texturas,
    /// La lista de la página.
    raiz: usize,
}
fn clave_m(m: &M) -> [u64; 6] {
    [m.a, m.b, m.c, m.d, m.e, m.f].map(|x| x.to_bits())
}

/// Cuántas veces de media se pinta a medias cada píxel de una baldosa para volver a dibujarla con varios puntos por píxel. En las
/// páginas corrientes no llega; y si pasa, es una maraña en la que no se distinguen los bordes. Cuesta tres veces más, así que las
/// aplicaciones no lo hacen.
const COSTURAS: std::ops::Range<f64> = 0.9..2.2;

/// Dibuja `l` con la matriz `m` (de la lista a píxeles) sobre blanco. `sal` tiene `paso` bytes por fila.
#[allow(clippy::too_many_arguments)]
pub fn dibuja(doc: &Doc, l: &Lista, m: &M, w: usize, h: usize, sal: &mut [u8], paso: usize, f: Formato, cancela: Option<&AtomicBool>) {
    if w == 0 || h == 0 || paso < w * f.bytes() || sal.len() < paso * (h - 1) + w * f.bytes() {
        return;
    }
    // baldosas de unos 512×64
    let nx = w.div_ceil(512);
    let ny = h.div_ceil(64);
    let corte = |i: usize, n: usize, t: usize| (i * t / n) as i32;
    let baldosas: Vec<IRect> = (0..ny).flat_map(|j| (0..nx).map(move |i| IRect::new(corte(i, nx, w), corte(j, ny, h), corte(i + 1, nx, w), corte(j + 1, ny, h)))).collect();
    let mut cx = Ctx { doc, medias: Default::default(), celdas: Default::default(), indices: HashMap::new(), cancela, puntos: fino::puntos(w, h), texturas: Default::default(), raiz: l.id };
    let mut vistas = 0;
    indexa(l, m, &baldosas, (nx, ny, w, h), &mut cx.indices, 0, &mut vistas);
    let cx = &cx;
    let sig = AtomicUsize::new(0);
    struct Sal(*mut u8);
    unsafe impl Sync for Sal {}
    let destino = Sal(sal.as_mut_ptr());
    let destino = &destino;
    let trabaja = || {
        let mut p = Pintor::new(cx);
        loop {
            let k = sig.fetch_add(1, Ordering::Relaxed);
            let Some(&r) = baldosas.get(k) else { break };
            if freno::para(cx.cancela) {
                break;
            }
            p.baldosa = k;
            (p.medios, p.entra) = (0, 0);
            p.cmyk = l.cmyk == Some(true);
            let mut capa = p.capa(r);
            // la página es un grupo aislado y el papel se pone al final; si no hay fusiones, da lo mismo ponerlo antes
            if l.llana {
                capa.px.fill([1.0; 4]);
            }
            p.lista(l, m, &Recorte::de(r), &mut capa);
            p.masc.clear();
            // bordes contra bordes por todas partes: cada uno deja ver un poco de lo de debajo, y juntos lo cambian todo
            let costuras = freno::repasa() && COSTURAS.contains(&((p.medios + capa.medios) as f64 / r.area() as f64));
            if costuras {
                let c = p.fino(l, m, r, 4, false);
                p.suelta(std::mem::replace(&mut capa, c));
            }
            if !l.llana || costuras {
                for p in &mut capa.px {
                    let k = 1.0 - p[3];
                    *p = p.map(|x| x + k);
                }
            }
            for y in r.y0..r.y1 {
                // SAFETY: cada baldosa escribe solo en su rectángulo, que está dentro de `sal` (comprobado arriba) y no se solapa con otro
                let o = unsafe { std::slice::from_raw_parts_mut(destino.0.add(y as usize * paso + r.x0 as usize * f.bytes()), r.w() * f.bytes()) };
                a_bytes(capa.fila(y), o, f);
            }
            p.suelta(capa);
        }
    };
    let n = crate::freno::hilos().min(baldosas.len());
    crate::pool::en_paralelo(n, &trabaja);
}

/// Reparte los elementos de las listas grandes entre las baldosas que tocan.
fn indexa(l: &Lista, m: &M, bal: &[IRect], (nx, ny, w, h): (usize, usize, usize, usize), out: &mut HashMap<(usize, [u64; 6]), Vec<Vec<u32>>>, prof: usize, vistas: &mut usize) {
    *vistas += 1;
    if l.peso < 4096.0 || prof > 8 || *vistas > 1000 || bal.len() < 2 {
        return;
    }
    let grande = l.items.len() > 2048;
    let clave = (l.id, clave_m(m));
    if out.contains_key(&clave) {
        return;
    }
    let mut v: Vec<Vec<u32>> = vec![vec![]; if grande { bal.len() } else { 0 }];
    let fuera = |r: &Rect| !(r.x1 >= 0.0 && r.y1 >= 0.0 && r.x0 <= w as f64 && r.y0 <= h as f64);
    for (n, trozo) in l.items.chunks(CAJON).enumerate() {
        // ampliado, casi todo cae fuera: se descarta de golpe
        if grande && fuera(&de32(&l.cajones()[n]).con(m).crece(1.0)) {
            continue;
        }
        for (i, it) in trozo.iter().enumerate() {
            let i = n * CAJON + i;
            if grande {
                let r = holgura(&it.que, &de32(&it.caja).con(m), 1.0);
                if fuera(&r) {
                    continue;
                }
                // las baldosas miden ±1, así que se mira una de más por cada lado y se comprueba
                let d = |a: f64, n: usize, t: usize| ((a.max(0.0) * n as f64 / t as f64) as usize).min(n - 1);
                let (a, b) = (d(r.x0, nx, w).saturating_sub(1), (d(r.x1, nx, w) + 1).min(nx - 1));
                let (c, e) = (d(r.y0, ny, h).saturating_sub(1), (d(r.y1, ny, h) + 1).min(ny - 1));
                for y in c..=e {
                    for x in a..=b {
                        let k = y * nx + x;
                        let q = &bal[k];
                        if r.x1 >= q.x0 as f64 && r.x0 <= q.x1 as f64 && r.y1 >= q.y0 as f64 && r.y0 <= q.y1 as f64 {
                            v[k].push(i as u32);
                        }
                    }
                }
            }
            if let Que::Forma { l, m: n } | Que::Grupo { l, m: n, .. } = &it.que {
                indexa(l, &n.por(m), bal, (nx, ny, w, h), out, prof + 1, vistas);
            }
        }
    }
    if grande {
        out.insert(clave, v);
    }
}
/// Si en una baldosa ya se ha entrado en tantos formularios, es que se llaman unos a otros y pueden ser billones. Los que aún llevan mucho
/// dentro se ponen a cuartos de píxel, para que los que solo se diferencian en menos se dibujen una vez.
const SIN_FIN: usize = 1 << 17;
fn arrima(m: &M) -> M {
    let q = |x: f64| (x * 4.0).round() / 4.0;
    M::new(m.a, m.b, m.c, m.d, q(m.e), q(m.f))
}
/// ¿Es un rectángulo o una imagen opacos que tapan todo lo que se está pintando? Lo de antes no hace falta dibujarlo.
fn tapa(doc: &Doc, l: &Lista, it: &Item, m: &M, base: &Recorte) -> bool {
    let r = base.ir.f();
    let entero = |q: Rect| q.x0 <= r.x0 && q.y0 <= r.y0 && q.x1 >= r.x1 && q.y1 >= r.y1;
    if !entero(de32(&it.caja).con(m)) {
        return false;
    }
    let liso = |t: &u32| matches!(l.tintas[*t as usize], Tinta::Color(_));
    let q = match &it.que {
        Que::Rect { i, tinta } if liso(tinta) => l.rects[*i as usize].con(m),
        Que::Relleno { t, tinta, .. } if liso(tinta) => match l.tz(t).como_rect() {
            Some(q) => q.con(m),
            None => return false,
        },
        Que::Imagen { r, m: mi } if r.opaca() && mi.por(m).recta() => Rect::new(0.0, 0.0, 1.0, 1.0).con(&mi.por(m)),
        _ => return false,
    };
    m.recta()
        && l.estados[it.est as usize].llano()
        && entero(q)
        && {
            let mut k = it.clip;
            loop {
                if k == 0 {
                    break true;
                }
                let n = &l.clips[k as usize - 1];
                match &n.que {
                    Clip::Rect(q) if entero(q.con(m)) => k = n.padre,
                    _ => break false,
                }
            }
        }
        && match &it.que {
            // que se pueda leer
            Que::Imagen { r, m: mi } => {
                let mt = mi.por(m);
                r.carga(doc, mt.a.hypot(mt.b), mt.c.hypot(mt.d), true).w > 0
            }
            _ => true,
        }
}
/// ¿Son dos rectángulos opacos que comparten un lado entero?
fn pegados(l: &Lista, a: &Item, b: &Item) -> bool {
    let rect = |i: &Item| match &i.que {
        _ if !l.estados[i.est as usize].llano() => None,
        Que::Rect { i, .. } => Some(l.rects[*i as usize]),
        Que::Relleno { t, .. } => l.tz(t).como_rect(),
        _ => None,
    };
    let (Some(p), Some(q)) = (rect(a), rect(b)) else { return false };
    let (en_x, en_y) = ((p.x0, p.x1) == (q.x0, q.x1), (p.y0, p.y1) == (q.y0, q.y1));
    a.clip == b.clip && (en_x && (p.y0 == q.y1 || p.y1 == q.y0) || en_y && (p.x0 == q.x1 || p.x1 == q.x0))
}
/// Lo que se sale de su caja al dibujarse: los trazos finos y las imágenes minúsculas se ven aunque midan menos de un píxel. `px`: lo que mide un píxel de la página.
fn holgura(q: &Que, r: &Rect, px: f64) -> Rect {
    match q {
        Que::Relleno { .. } | Que::Rect { .. } | Que::Glifos { .. } | Que::Degradado { .. } => *r,
        _ => r.crece(px),
    }
}

struct Pintor<'a> {
    cx: &'a Ctx<'a>,
    ras: Raster,
    cob: Cob,
    segs: Vec<crate::path::Seg>,
    bits: Vec<u64>,
    libres: Vec<Vec<Px>>,
    /// La memoria para las de `Capa`.
    juntas: Vec<Junta>,
    /// Y la del borde de las celdas.
    borde: Borde,
    /// Los últimos glifos que ha puesto este hilo.
    mios: Vec<Option<(ClaveGlifo, Arc<CobGlifo>)>>,
    fila: Vec<f32>,
    masc: Vec<((usize, [u64; 6]), Rc<Masc>)>,
    baldosa: usize,
    /// Formularios y mosaicos que cuestan mucho, ya dibujados en este trozo de página: si salen otra vez, no se repiten.
    hechos: Vec<(ClaveHecho, Capa)>,
    turno: usize,
    vistas: std::collections::HashSet<ClaveHecho>,
    /// Se está dibujando con muchos puntos por píxel.
    fina: bool,
    /// Dentro de un mosaico: las rayas finas se quedan como están.
    exacto: u32,
    /// Hasta qué lado un formulario se pinta de su color medio.
    menudo: f64,
    /// Los píxeles pintados a medias de las capas ya soltadas.
    medios: u64,
    /// Los formularios y grupos en los que se ha entrado en esta baldosa.
    entra: usize,
    /// Memoria de `motas`.
    motas: Vec<(i32, i32, f32)>,
    /// Los colores se funden como tintas (11.3.5.1).
    cmyk: bool,
}

impl<'a> Pintor<'a> {
    fn new(cx: &'a Ctx<'a>) -> Self {
        Pintor { cx, ras: Raster::default(), cob: Cob::default(), segs: vec![], bits: vec![], libres: vec![], juntas: vec![], borde: Borde::default(), mios: vec![], fila: vec![], masc: vec![], baldosa: usize::MAX, hechos: vec![], turno: 0, vistas: Default::default(), fina: false, exacto: 0, menudo: 1.0, medios: 0, entra: 0, motas: vec![], cmyk: false }
    }
    fn capa(&mut self, r: IRect) -> Capa {
        let mut px = self.libres.pop().unwrap_or_default();
        px.clear();
        px.resize(r.area(), [0.0; 4]);
        Capa { r, px, fondo: None, ko: false, forma: None, pend: vec![], juntas: None, pegada: false, borde: None, medios: 0, cmyk: self.cmyk }
    }
    fn suelta(&mut self, c: Capa) {
        self.medios += c.medios;
        if self.libres.len() < 32 {
            self.libres.push(c.px);
            if let Some(f) = c.fondo {
                self.libres.push(f);
            }
        }
    }

    fn lista(&mut self, l: &Lista, m: &M, base: &Recorte, capa: &mut Capa) {
        if self.baldosa != usize::MAX && l.items.len() > 2048 {
            if let Some(v) = self.cx.indices.get(&(l.id, clave_m(m))) {
                self.elementos(l, v[self.baldosa].iter().copied(), m, base, capa);
                return;
            }
        }
        self.elementos(l, 0..l.items.len() as u32, m, base, capa);
    }
    /// Pinta los elementos de `v`, que van en orden.
    fn elementos(&mut self, l: &Lista, v: impl ExactSizeIterator<Item = u32> + DoubleEndedIterator + Clone, m: &M, base: &Recorte, capa: &mut Capa) {
        let cx = self.cx;
        let mut clips: Vec<(u32, Recorte)> = vec![];
        let de = v.clone().rposition(|i| tapa(cx.doc, l, &l.items[i as usize], m, base)).unwrap_or(0);
        let mut v = v.skip(de);
        // hasta aquí ya se ha mirado si hay una cadena de recortes
        let mut mirado = 0;
        while let Some(i) = v.clone().next() {
            if freno::para(cx.cancela) {
                return;
            }
            if mirado == 0 && l.items[i as usize].clip != 0 {
                let (n, hecha) = self.cadena(l, v.clone(), m, base, capa, &mut clips);
                if hecha {
                    v.nth(n - 1);
                    continue;
                }
                mirado = n;
            }
            mirado = mirado.saturating_sub(1);
            capa.pegada = capa.borde.is_some() && i > 0 && pegados(l, &l.items[i as usize - 1], &l.items[i as usize]);
            let antes = self.cmyk;
            // un grupo aislado puede decir en qué espacio se funde lo que lleva dentro; los demás, en el de fuera
            if let Que::Grupo { l: g, aislado: true, .. } = &l.items[i as usize].que {
                self.cmyk = g.cmyk.unwrap_or(antes);
            }
            self.item(l, i, m, base, capa, &mut clips);
            self.cmyk = antes;
            v.next();
        }
        capa.vuelca();
    }

    fn item(&mut self, l: &Lista, ind: u32, m: &M, base: &Recorte, capa: &mut Capa, clips: &mut Vec<(u32, Recorte)>) {
        let it = &l.items[ind as usize];
        let caja = holgura(&it.que, &de32(&it.caja).con(m), self.menudo);
        let b = &base.ir;
        if !(caja.x1 >= b.x0 as f64 && caja.x0 <= b.x1 as f64 && caja.y1 >= b.y0 as f64 && caja.y0 <= b.y1 as f64) {
            return;
        }
        let mut rec = self.recorte(l, it.clip, ind, m, base, clips);
        let r = rec.ir.corta(&caja.enteros());
        if r.vacio() {
            return;
        }
        let est = &l.estados[it.est as usize];
        if est.alfa <= 0.0 && !capa.ko {
            return;
        }
        if !self.perezoso(l, it, m, &rec, r, est, capa) {
            capa.vuelca();
        } else {
            return;
        }
        if let Some(ms) = &est.masc {
            rec = self.con_mascara(&rec, ms, m, r);
        }
        match &it.que {
            Que::Rect { i, tinta } => {
                let qr = l.rects[*i as usize];
                if m.recta() {
                    let mut q = qr.con(m);
                    if self.exacto == 0 {
                        if let Some(y) = crate::path::raya(&q, self.menudo) {
                            q = y;
                            rec.r = rec.r.en_pasos(self.menudo);
                        }
                    }
                    let q = q.corta(&rec.r);
                    if !q.vacio() {
                        let rec = Recorte { r: q, ..rec };
                        self.pinta_rect(&rec, r, &l.tintas[*tinta as usize], m, est, capa);
                    }
                    return;
                }
                let p = Path::rect(&qr);
                self.cubre(p.t(), m, false, true, r);
                self.pinta_cob(&rec, &l.tintas[*tinta as usize], m, est, 1.0, capa);
            }
            Que::Relleno { t, par, tinta, sueltos } => {
                let p = l.tz(t);
                if m.recta() {
                    if let Some(q) = p.como_rect() {
                        // un rectángulo derecho: la cobertura sale directa, y el recorte se aplica al rectángulo y no a sus bordes
                        let mut q = q.con(m);
                        if self.exacto == 0 {
                            if let Some(y) = crate::path::raya(&q, self.menudo) {
                                q = y;
                                rec.r = rec.r.en_pasos(self.menudo);
                            }
                        }
                        let q = q.corta(&rec.r);
                        if !q.vacio() {
                            let rec = Recorte { r: q, ..rec };
                            self.pinta_rect(&rec, r, &l.tintas[*tinta as usize], m, est, capa);
                        }
                        return;
                    }
                }
                self.cubre(p, m, *par, *sueltos, r);
                self.pinta_cob(&rec, &l.tintas[*tinta as usize], m, est, 1.0, capa);
            }
            Que::Trazo { t, trazo, tinta } => {
                let (tr, n) = &l.trazos[*trazo as usize];
                let (o, raya) = self.cubre_trazo(l.tz(t), m, tr, &n.por(&m.lineal()), r, || l.paso(t));
                if raya {
                    rec.r = rec.r.en_pasos(self.menudo);
                }
                self.pinta_cob(&rec, &l.tintas[*tinta as usize], m, est, o, capa);
            }
            Que::Glifos { f, m: ml, de, a, tinta } => self.glifos(f, ml, &l.letras[*de as usize..*a as usize], &l.tintas[*tinta as usize], m, est, &rec, r, capa),
            Que::Imagen { r: im, m: mi } => {
                let mt = mi.por(m);
                // las imágenes ocupan píxeles enteros, y las que van a tiras no deben dejar rendijas
                if mt.recta() {
                    rec.r = rec.r.en_pasos(self.menudo);
                }
                let (tw, th) = (mt.a.hypot(mt.b), mt.c.hypot(mt.d));
                let original = (im.w, im.h);
                let im = im.carga(self.cx.doc, tw, th, mt.recta());
                let lados = enorme(original, &im);
                if lados.is_some() && im.alfa.is_none() && mt.recta() && l.id == self.cx.raiz && aislada(l, ind, m) {
                    // nadie la toca: en su sitio exacto, y los bordes, según lo que ocupa de cada píxel
                    let mut tmp = self.capa(r);
                    let r = self.muestrea(&im, &mt, lados, false, &mut tmp);
                    self.pinta_capa(&rec, r, &tmp, est.alfa, est.mezcla, capa);
                    self.suelta(tmp);
                    return;
                }
                let entera = rec.m.is_none() && rec.r.x0 <= r.x0 as f64 && rec.r.y0 <= r.y0 as f64 && rec.r.x1 >= r.x1 as f64 && rec.r.y1 >= r.y1 as f64;
                if entera && est.llano() && !capa.ko && capa.forma.is_none() && capa.juntas.is_none() && capa.borde.is_none() && im.alfa.is_none() && self.directa(&im, &mt, lados, r, capa) {
                    return;
                }
                let mut tmp = self.capa(r);
                let r = self.muestrea(&im, &mt, lados, true, &mut tmp);
                self.pinta_capa(&rec, r, &tmp, est.alfa, est.mezcla, capa);
                self.suelta(tmp);
            }
            Que::Plantilla { r: im, m: mi, tinta } => {
                let mt = mi.por(m);
                let (tw, th) = (mt.a.hypot(mt.b), mt.c.hypot(mt.d));
                let original = (im.w, im.h);
                let im = im.carga(self.cx.doc, tw, th, mt.recta());
                let mut tmp = self.capa(r);
                self.muestrea(&im, &mt, enorme(original, &im), false, &mut tmp);
                // la cobertura es el primer canal por la opacidad
                self.cob.prepara(r);
                let w = r.w();
                for y in 0..r.h() {
                    for x in 0..w {
                        self.cob.d[y * w + x] = tmp.px[y * w + x][0];
                    }
                    self.cob.filas[y] = (0, w as u32);
                }
                self.suelta(tmp);
                self.pinta_cob(&rec, &l.tintas[*tinta as usize], m, est, 1.0, capa);
            }
            Que::Degradado { s, m: ms, fondo } => {
                let mut tmp = self.capa(r);
                s.pinta(&ms.por(m), r, &mut tmp.px, *fondo);
                self.pinta_capa(&rec, r, &tmp, est.alfa, est.mezcla, capa);
                self.suelta(tmp);
            }
            Que::Forma { l: f, m: mf } => {
                let mut mt = mf.por(m);
                if self.diminuta(f, &mt, &rec, r, est, capa) {
                    return;
                }
                self.entra += 1;
                let sin_fin = self.entra > SIN_FIN && f.peso > PESADA;
                if sin_fin {
                    mt = arrima(&mt);
                }
                if f.peso > PESADA && !capa.ko && !self.fina && (self.repetida(f, &mt, r) || sin_fin) {
                    let fondo = (!f.llana).then(|| self.fondo(capa, r));
                    let c = self.hecha(f, &mt, r, fondo, false, capa.forma.is_some());
                    self.pinta_capa(&rec, r, &c, 1.0, Mezcla::Normal, capa);
                    self.suelta(c);
                    return;
                }
                self.lista(f, &mt, &rec, capa);
            }
            Que::Grupo { l: g, m: mg, aislado, ko } => {
                let mut mt = mg.por(m);
                if self.toca_fino(g) && *aislado && !*ko && !capa.ko && capa.forma.is_none() {
                    let c = if self.fina { self.copia_fina(g, &mt, r) } else { Some(self.fino(g, &mt, r, self.cx.puntos, true)) };
                    if let Some(c) = c {
                        self.pinta_capa(&rec, r, &c, est.alfa, est.mezcla, capa);
                        self.suelta(c);
                        return;
                    }
                }
                if self.diminuta(g, &mt, &rec, r, est, capa) {
                    return;
                }
                self.entra += 1;
                let sin_fin = self.entra > SIN_FIN && g.peso > PESADA;
                if sin_fin {
                    mt = arrima(&mt);
                }
                if g.peso > PESADA && !self.fina && (self.repetida(g, &mt, r) || sin_fin) {
                    let fondo = (!aislado && (!g.llana || *ko)).then(|| self.fondo(capa, r));
                    let c = self.hecha(g, &mt, r, fondo, *ko, capa.ko || capa.forma.is_some());
                    self.pinta_capa(&rec, r, &c, est.alfa, est.mezcla, capa);
                    self.suelta(c);
                    return;
                }
                let mut c = self.capa(r);
                c.ko = *ko;
                if capa.ko || capa.forma.is_some() {
                    c.forma = Some(vec![0.0; r.area()]);
                }
                if !aislado && (!g.llana || *ko) {
                    c.fondo = Some(self.fondo(capa, r));
                }
                let bal = self.baldosa;
                self.lista(g, &mt, &Recorte::de(r), &mut c);
                self.baldosa = bal;
                self.pinta_capa(&rec, r, &c, est.alfa, est.mezcla, capa);
                self.suelta(c);
            }
        }
    }
    /// Todo lo que se ve ahora mismo en `r`, contando lo de debajo de los grupos.
    fn fondo(&mut self, c: &Capa, r: IRect) -> Vec<Px> {
        let mut o = self.libres.pop().unwrap_or_default();
        o.clear();
        o.reserve(r.area());
        for y in r.y0..r.y1 {
            let i = (y - c.r.y0) as usize * c.r.w() + (r.x0 - c.r.x0) as usize;
            if c.ko {
                // en un grupo así, cada cosa se pone sobre lo que había al principio
                match &c.fondo {
                    None => o.resize(o.len() + r.w(), [0.0; 4]),
                    Some(b) => o.extend_from_slice(&b[i..i + r.w()]),
                }
                continue;
            }
            let f = &c.px[i..i + r.w()];
            match &c.fondo {
                None => o.extend_from_slice(f),
                Some(b) => o.extend(f.iter().zip(&b[i..]).map(|(p, b)| {
                    let k = 1.0 - p[3];
                    [p[0] + b[0] * k, p[1] + b[1] * k, p[2] + b[2] * k, p[3] + b[3] * k]
                })),
            }
        }
        o
    }
}
