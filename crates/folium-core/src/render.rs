//! El pintor: de una `Lista` a píxeles, por baldosas y en varios hilos.
use crate::color::Rgb;
use crate::doc::Doc;
use crate::font::Fuente as Letras;
use crate::freno;
use crate::geom::{IRect, Rect, M};
use crate::image::Imagen;
use crate::lista::*;
use crate::path::{contorno, Aristas, Path, Trazo};
use crate::raster::{Cob, Raster};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

mod fino;

type Px = [f32; 4];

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

/// Un trozo de página en el que se pinta: color premultiplicado y opacidad.
struct Capa {
    r: IRect,
    px: Vec<Px>,
    /// Lo que había debajo, para los grupos que no están aislados.
    fondo: Option<Vec<Px>>,
    ko: bool,
    /// Cuánto se ha tocado cada píxel, si lo necesita el grupo de fuera.
    forma: Option<Vec<f32>>,
    /// Rellenos lisos y opacos que aún no se han escrito, uno por fila: de qué columna a cuál y de qué color. Muchas veces otro los
    /// tapa enseguida, y así no se escriben para nada.
    pend: Vec<(i32, i32, Rgb)>,
    /// Píxeles que se han pintado a medias, contando las veces.
    medios: u64,
}
impl Capa {
    /// Escribe lo pendiente.
    fn vuelca(&mut self) {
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
    fn fila(&self, y: i32) -> &[Px] {
        let w = self.r.w();
        let i = (y - self.r.y0) as usize * w;
        &self.px[i..i + w]
    }
}

/// Lo que deja pasar el recorte en vigor.
#[derive(Clone)]
struct Recorte {
    /// Rectángulo exacto, en píxeles.
    r: Rect,
    ir: IRect,
    m: Option<Rc<Masc>>,
}
#[derive(Clone)]
struct Masc {
    r: IRect,
    d: Vec<f32>,
    /// De cada fila: desde dónde y hasta dónde deja pasar algo, y desde dónde y hasta dónde lo deja pasar todo. Vacío si no se sabe.
    f: Vec<[i32; 4]>,
}
impl Recorte {
    fn de(r: IRect) -> Recorte {
        Recorte { r: r.f(), ir: r, m: None }
    }
    /// Multiplica `c`, que empieza en (x, y), por el recorte.
    #[inline]
    fn aplica(&self, y: i32, x: i32, c: &mut [f32]) {
        let ky = (self.r.y1.min(y as f64 + 1.0) - self.r.y0.max(y as f64)) as f32;
        if ky < 0.9999 {
            let ky = ky.max(0.0);
            for v in c.iter_mut() {
                *v *= ky;
            }
        }
        let x1 = x + c.len() as i32;
        if self.r.x0 > x as f64 {
            for (i, v) in c.iter_mut().enumerate() {
                let k = (x as f64 + i as f64 + 1.0 - self.r.x0) as f32;
                if k >= 1.0 {
                    break;
                }
                *v *= k.max(0.0);
            }
        }
        if self.r.x1 < x1 as f64 {
            for (i, v) in c.iter_mut().enumerate().rev() {
                let k = (self.r.x1 - (x as f64 + i as f64)) as f32;
                if k >= 1.0 {
                    break;
                }
                *v *= k.max(0.0);
            }
        }
        if let Some(m) = &self.m {
            let w = m.r.w();
            let i = (y - m.r.y0) as usize * w + (x - m.r.x0) as usize;
            for (v, k) in c.iter_mut().zip(&m.d[i..i + (x1 - x) as usize]) {
                *v *= k;
            }
        }
    }
}

/// De dónde sale el color.
enum Fuente<'a> {
    Solido(Rgb),
    Capa(&'a Capa),
}

/// Lo que comparten los hilos.
struct Ctx<'a> {
    doc: &'a Doc,
    medias: Mutex<HashMap<usize, (Px, f32)>>,
    indices: HashMap<(usize, [u64; 6]), Vec<Vec<u32>>>,
    cancela: Option<&'a AtomicBool>,
    /// Puntos por lado de píxel en los grupos que se dibujan finos.
    puntos: i32,
    texturas: fino::Texturas,
}
fn clave_m(m: &M) -> [u64; 6] {
    [m.a, m.b, m.c, m.d, m.e, m.f].map(|x| x.to_bits())
}

/// Cobertura de un glifo ya dibujado.
struct CobGlifo {
    x: i32,
    y: i32,
    w: usize,
    d: Vec<u8>,
}
type ClaveGlifo = (usize, u32, [u32; 4], u32, u8);
struct CacheGlifos {
    m: [Mutex<(crate::rapido::Mapa<ClaveGlifo, Arc<CobGlifo>>, usize)>; 16],
}
fn glifos() -> &'static CacheGlifos {
    static C: OnceLock<CacheGlifos> = OnceLock::new();
    C.get_or_init(|| CacheGlifos { m: std::array::from_fn(|_| Default::default()) })
}
/// Lo más que ocupa cada una de las 16 partes de la caché de glifos.
const TOPE_GLIFOS: usize = 2 << 20;
const MIOS: usize = 1024;

/// Cuántas veces de media se pinta a medias cada píxel de una baldosa para volver a dibujarla con varios puntos por píxel. En las
/// páginas corrientes no llega; y si pasa, es una maraña en la que no se distinguen los bordes.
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
    let mut cx = Ctx { doc, medias: Default::default(), indices: HashMap::new(), cancela, puntos: fino::puntos(w, h), texturas: Default::default() };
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
            p.medios = 0;
            let mut capa = p.capa(r);
            // la página es un grupo aislado y el papel se pone al final; si no hay fusiones, da lo mismo ponerlo antes
            if l.llana {
                capa.px.fill([1.0; 4]);
            }
            p.lista(l, m, &Recorte::de(r), &mut capa);
            p.masc.clear();
            // bordes contra bordes por todas partes: cada uno deja ver un poco de lo de debajo, y juntos lo cambian todo
            let costuras = COSTURAS.contains(&((p.medios + capa.medios) as f64 / r.area() as f64));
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
    let n = crate::hilos().min(baldosas.len());
    std::thread::scope(|s| {
        for _ in 0..n {
            // pila grande: los formularios se anidan mucho
            let _ = std::thread::Builder::new().stack_size(PILA).spawn_scoped(s, trabaja);
        }
    });
}
/// Una fila de píxeles opacos a bytes, de 16 en 16 para que el compilador lo haga con vectores.
fn a_bytes(v: &[Px], o: &mut [u8], f: Formato) {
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
pub const PILA: usize = if cfg!(target_pointer_width = "64") { 512 << 20 } else { 32 << 20 };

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
    for (i, it) in l.items.iter().enumerate() {
        if grande {
            let r = holgura(&it.que, &de32(&it.caja).con(m), 1.0);
            if !(r.x1 >= 0.0 && r.y1 >= 0.0 && r.x0 <= w as f64 && r.y0 <= h as f64) {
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
    if grande {
        out.insert(clave, v);
    }
}
/// ¿Es un rectángulo opaco que tapa todo lo que se está pintando? Lo de antes no hace falta dibujarlo.
fn tapa(l: &Lista, it: &Item, m: &M, base: &Recorte) -> bool {
    let tinta = match &it.que {
        Que::Rect { tinta, .. } | Que::Relleno { tinta, .. } => *tinta,
        _ => return false,
    };
    let r = base.ir.f();
    let entero = |q: Rect| q.x0 <= r.x0 && q.y0 <= r.y0 && q.x1 >= r.x1 && q.y1 >= r.y1;
    entero(de32(&it.caja).con(m))
        && m.recta()
        && matches!(l.tintas[tinta as usize], Tinta::Color(_))
        && l.estados[it.est as usize].llano()
        && match &it.que {
            Que::Rect { i, .. } => entero(l.rects[*i as usize].con(m)),
            Que::Relleno { t, .. } => l.tz(t).como_rect().is_some_and(|q| entero(q.con(m))),
            _ => false,
        }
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
}
/// Lo que se sale de su caja al dibujarse: los trazos finos y las imágenes minúsculas se ven aunque midan menos de un píxel. `px`: lo que mide un píxel de la página.
fn holgura(q: &Que, r: &Rect, px: f64) -> Rect {
    match q {
        Que::Relleno { .. } | Que::Rect { .. } | Que::Glifos { .. } | Que::Degradado { .. } => *r,
        _ => r.crece(px),
    }
}

/// El primer tramo del todo cubierto: desde qué posición y hasta cuál.
#[inline]
fn llena(c: &[f32]) -> (usize, usize) {
    let Some(a) = c.iter().position(|v| *v == 1.0) else { return (0, 0) };
    if c[c.len() - 1] == 1.0 && c[a..].iter().all(|v| *v == 1.0) {
        return (a, c.len());
    }
    (a, a + c[a..].iter().position(|v| *v != 1.0).unwrap())
}

struct Pintor<'a> {
    cx: &'a Ctx<'a>,
    ras: Raster,
    cob: Cob,
    segs: Vec<crate::path::Seg>,
    bits: Vec<u64>,
    libres: Vec<Vec<Px>>,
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
}
/// La lista, la matriz, el trozo y lo que había debajo.
type ClaveHecho = (usize, [u64; 6], [i32; 4], u64);
/// A partir de este peso merece la pena guardarlo.
const PESADA: f64 = 4_000.0;
const PESADO: f64 = 64.0;
const HECHOS: usize = 40;

impl<'a> Pintor<'a> {
    fn new(cx: &'a Ctx<'a>) -> Self {
        Pintor { cx, ras: Raster::default(), cob: Cob::default(), segs: vec![], bits: vec![], libres: vec![], mios: vec![], fila: vec![], masc: vec![], baldosa: usize::MAX, hechos: vec![], turno: 0, vistas: Default::default(), fina: false, exacto: 0, menudo: 1.0, medios: 0 }
    }
    /// ¿Es al menos la segunda vez que sale esta lista en este sitio? La primera no se guarda: casi nunca se repite.
    fn repetida(&mut self, l: &Lista, m: &M, r: IRect) -> bool {
        let k = (l.id, clave_m(m), [r.x0, r.y0, r.x1, r.y1], 0);
        if self.vistas.len() > 100_000 {
            self.vistas.clear();
        }
        !self.vistas.insert(k)
    }
    /// Una lista pesada dibujada en una capa propia, o la que se hizo antes igual que esta.
    fn hecha(&mut self, l: &Lista, m: &M, r: IRect, fondo: Option<Vec<Px>>, ko: bool, forma: bool) -> Capa {
        let mut h = 1u64 | (ko as u64) << 1 | (forma as u64) << 2;
        for p in fondo.iter().flatten().flatten() {
            h = (h.rotate_left(5) ^ p.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        }
        let k = (l.id, clave_m(m), [r.x0, r.y0, r.x1, r.y1], h);
        let mut c = self.capa(r);
        if let Some((_, g)) = self.hechos.iter().find(|x| x.0 == k) {
            c.px.copy_from_slice(&g.px);
            c.forma = g.forma.clone();
            return c;
        }
        c.ko = ko;
        c.fondo = fondo;
        if forma {
            c.forma = Some(vec![0.0; r.area()]);
        }
        let bal = self.baldosa;
        self.lista(l, m, &Recorte::de(r), &mut c);
        self.baldosa = bal;
        let mut g = self.capa(r);
        g.px.copy_from_slice(&c.px);
        g.forma = c.forma.clone();
        self.guarda(k, g);
        c
    }
    fn guarda(&mut self, k: ClaveHecho, g: Capa) {
        if self.hechos.len() < HECHOS {
            self.hechos.push((k, g));
        } else {
            let i = self.turno % HECHOS;
            self.turno += 1;
            let (_, v) = std::mem::replace(&mut self.hechos[i], (k, g));
            self.suelta(v);
        }
    }
    fn capa(&mut self, r: IRect) -> Capa {
        let mut px = self.libres.pop().unwrap_or_default();
        px.clear();
        px.resize(r.area(), [0.0; 4]);
        Capa { r, px, fondo: None, ko: false, forma: None, pend: vec![], medios: 0 }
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
        let cx = self.cx;
        let mut clips: Vec<(u32, Recorte)> = vec![];
        if self.baldosa != usize::MAX && l.items.len() > 2048 {
            if let Some(v) = cx.indices.get(&(l.id, clave_m(m))) {
                let v = &v[self.baldosa];
                let de = v.iter().rposition(|i| tapa(l, &l.items[*i as usize], m, base)).unwrap_or(0);
                for (n, i) in v[de..].iter().enumerate() {
                    if freno::para(cx.cancela) {
                        return;
                    }
                    self.item(l, *i, m, base, capa, &mut clips);
                }
                capa.vuelca();
                return;
            }
        }
        let de = l.items.iter().rposition(|i| tapa(l, i, m, base)).unwrap_or(0);
        for n in 0..l.items.len() - de {
            if freno::para(cx.cancela) {
                return;
            }
            self.item(l, (de + n) as u32, m, base, capa, &mut clips);
        }
        capa.vuelca();
    }

    fn recorte(&mut self, l: &Lista, k: u32, i: u32, m: &M, base: &Recorte, clips: &mut Vec<(u32, Recorte)>) -> Recorte {
        if k == 0 {
            return base.clone();
        }
        // se busca hacia arriba el primero que ya esté hecho
        let mut cadena = vec![];
        let mut n = k;
        let mut r = loop {
            if n == 0 {
                break base.clone();
            }
            if let Some(p) = clips.iter().rposition(|c| c.0 == n) {
                // si nadie más lo va a usar, se cambia sobre él mismo
                if n != k && l.clips[n as usize - 1].hasta <= i {
                    break clips.remove(p).1;
                }
                break clips[p].1.clone();
            }
            cadena.push(n);
            n = l.clips[n as usize - 1].padre;
        };
        for n in cadena.into_iter().rev() {
            if !r.ir.vacio() {
                r = self.recorta(r, &l.clips[n as usize - 1], m);
            }
            // los de en medio de la cadena, solo si harán falta
            if n == k || l.clips[n as usize - 1].hasta > i {
                if clips.len() >= 8 {
                    clips.remove(0);
                }
                clips.push((n, r.clone()));
            }
        }
        r
    }
    fn recorta(&mut self, a: Recorte, n: &Nodo, m: &M) -> Recorte {
        let vacio = Recorte { r: Rect::NADA, ir: IRect::NADA, m: None };
        let c = n.caja.con(m);
        if c.vacio() {
            return vacio;
        }
        let (p, par);
        let tmp;
        match &n.que {
            Clip::Rect(r) if m.recta() => {
                let q = a.r.corta(&r.con(m));
                if q.vacio() || q.w() <= 0.0 || q.h() <= 0.0 {
                    return vacio;
                }
                return Recorte { ir: a.ir.corta(&q.enteros()), r: q, m: a.m };
            }
            Clip::Rect(r) => {
                tmp = Path::rect(r);
                (p, par) = (&tmp, false);
            }
            Clip::Path(q, e) => (p, par) = (q, *e),
        }
        let ir = a.ir.corta(&p.caja().con(m).enteros());
        if ir.vacio() {
            return vacio;
        }
        self.cubre(p.t(), m, par, false, ir);
        let Some(rc) = a.m else {
            let w = ir.w();
            let mut d = vec![0.0; ir.area()];
            let mut f = Vec::with_capacity(ir.h());
            for y in 0..ir.h() {
                let (x0, x1, c) = self.cob.fila(y);
                if x0 < x1 {
                    d[y * w + x0..y * w + x1].copy_from_slice(c);
                    let (p, q) = llena(c);
                    f.push([x0 as i32, x1 as i32, (x0 + p) as i32, (x0 + q) as i32]);
                } else {
                    f.push([0; 4]);
                }
            }
            return Recorte { r: a.r, ir, m: Some(Rc::new(Masc { r: ir, d, f })) };
        };
        // sobre la que había: solo cambia lo que el trazado nuevo no cubre entero
        let mut k = Rc::try_unwrap(rc).unwrap_or_else(|rc| (*rc).clone());
        let w = k.r.w();
        if k.f.is_empty() {
            k.f = k.d.chunks_exact(w).map(|_| [0, w as i32, 0, 0]).collect();
        }
        let dx = ir.x0 - k.r.x0;
        for y in 0..ir.h() {
            let j = y + (ir.y0 - k.r.y0) as usize;
            let (x0, x1, c) = self.cob.fila(y);
            let fila = &mut k.d[j * w..(j + 1) * w];
            let [oa, ob, ola, olb] = k.f[j];
            let (na, nb) = (x0 as i32 + dx, x1 as i32 + dx);
            let (a, b) = (oa.max(na), ob.min(nb));
            if x0 >= x1 || a >= b {
                fila[oa as usize..ob as usize].fill(0.0);
                k.f[j] = [0; 4];
                continue;
            }
            fila[oa as usize..a as usize].fill(0.0);
            fila[b as usize..ob as usize].fill(0.0);
            let (p, q) = llena(c);
            let (la, lb) = (na + p as i32, na + q as i32);
            for (p, q) in [(a, la.min(b)), (lb.max(a), b)] {
                if p < q {
                    for (v, c) in fila[p as usize..q as usize].iter_mut().zip(&c[(p - na) as usize..]) {
                        *v *= c;
                    }
                }
            }
            let (la, lb) = (la.max(ola), lb.min(olb));
            k.f[j] = [a, b, la.min(lb.max(la)), lb.max(la)];
        }
        Recorte { r: a.r, ir, m: Some(Rc::new(k)) }
    }
    /// Cobertura de un trazado relleno, en `self.cob`.
    fn cubre(&mut self, p: crate::path::Tz, m: &M, par: bool, sueltos: bool, r: IRect) {
        let mut a = Aristas::new(r.f());
        a.v = std::mem::take(&mut self.segs);
        a.v.clear();
        match if sueltos && self.exacto == 0 && m.recta() { p.con_rayas(m, self.menudo) } else { None } {
            Some(p) => a.relleno(p.t(), &M::ID, 0.1),
            None => a.relleno(p, m, 0.1),
        }
        self.ras.rellena(&a.v, par, r, &mut self.cob);
        self.segs = a.v;
    }
    fn cubre_trazo(&mut self, p: crate::path::Tz, mp: &M, t: &Trazo, m: &M, r: IRect) -> (f32, bool) {
        let mut a = Aristas::new(r.f());
        a.v = std::mem::take(&mut self.segs);
        a.hueco = std::mem::take(&mut self.bits);
        a.v.clear();
        let (e, z) = (m.estira().0, self.menudo);
        let ancho = t.ancho.abs() * e;
        let fino = if ancho < z && self.exacto == 0 && !t.letra && m.casi_conforme(0.02) { p.al_centro(mp, z) } else { None };
        let raya = fino.is_some();
        let o = match fino {
            Some(p) => {
                let t = Trazo { ancho: z, guion: t.guion.iter().map(|g| g * e).collect(), fase: t.fase * e, ..*t };
                contorno(p.t(), &M::ID, &t, &M::ID, 0.0, &mut a)
            }
            None => contorno(p, mp, t, m, if ancho < 0.01 * z { z } else { 0.0 }, &mut a),
        };
        match a.tapado {
            Some(t) => {
                self.cob.de_bits(&t);
                self.bits = t.d;
            }
            None => {
                self.ras.rellena(&a.v, false, r, &mut self.cob);
                self.bits = a.hueco;
            }
        }
        self.segs = a.v;
        (o as f32, raya)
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
                            let rec = Recorte { r: q, ir: rec.ir, m: rec.m };
                            self.pinta_rect(&rec, r, &l.tintas[*tinta as usize], m, est, capa);
                        }
                        return;
                    }
                }
                self.cubre(p, m, *par, *sueltos, r);
                self.pinta_cob(&rec, &l.tintas[*tinta as usize], m, est, 1.0, capa);
            }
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
                        let rec = Recorte { r: q, ir: rec.ir, m: rec.m };
                        self.pinta_rect(&rec, r, &l.tintas[*tinta as usize], m, est, capa);
                    }
                    return;
                }
                let p = Path::rect(&qr);
                self.cubre(p.t(), m, false, true, r);
                self.pinta_cob(&rec, &l.tintas[*tinta as usize], m, est, 1.0, capa);
            }
            Que::Trazo { t, trazo, tinta } => {
                let (tr, n) = &l.trazos[*trazo as usize];
                let (o, raya) = self.cubre_trazo(l.tz(t), m, tr, &n.por(&m.lineal()), r);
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
                let im = im.carga(self.cx.doc, tw, th);
                let entera = rec.m.is_none() && rec.r.x0 <= r.x0 as f64 && rec.r.y0 <= r.y0 as f64 && rec.r.x1 >= r.x1 as f64 && rec.r.y1 >= r.y1 as f64;
                if entera && est.llano() && !capa.ko && capa.forma.is_none() && im.alfa.is_none() && self.directa(&im, &mt, r, capa) {
                    return;
                }
                let mut tmp = self.capa(r);
                let r = self.muestrea(&im, &mt, true, &mut tmp);
                self.pinta_capa(&rec, r, &tmp, est.alfa, est.mezcla, capa, true);
                self.suelta(tmp);
            }
            Que::Plantilla { r: im, m: mi, tinta } => {
                let mt = mi.por(m);
                let (tw, th) = (mt.a.hypot(mt.b), mt.c.hypot(mt.d));
                let im = im.carga(self.cx.doc, tw, th);
                let mut tmp = self.capa(r);
                self.muestrea(&im, &mt, false, &mut tmp);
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
            Que::Degradado { s, m: ms } => {
                let mut tmp = self.capa(r);
                s.pinta(&ms.por(m), r, &mut tmp.px, false);
                self.pinta_capa(&rec, r, &tmp, est.alfa, est.mezcla, capa, false);
                self.suelta(tmp);
            }
            Que::Forma { l: f, m: mf } => {
                let mt = mf.por(m);
                if self.diminuta(f, &mt, &rec, r, est, capa) {
                    return;
                }
                if f.peso > PESADA && !capa.ko && !self.fina && self.repetida(f, &mt, r) {
                    let fondo = (!f.llana).then(|| self.fondo(capa, r));
                    let c = self.hecha(f, &mt, r, fondo, false, capa.forma.is_some());
                    self.pinta_capa(&rec, r, &c, 1.0, Mezcla::Normal, capa, false);
                    self.suelta(c);
                    return;
                }
                self.lista(f, &mt, &rec, capa);
            }
            Que::Grupo { l: g, m: mg, aislado, ko } => {
                let mt = mg.por(m);
                if self.toca_fino(g) && *aislado && !*ko && !capa.ko && capa.forma.is_none() {
                    let c = if self.fina { self.copia_fina(g, &mt, r) } else { Some(self.fino(g, &mt, r, self.cx.puntos, true)) };
                    if let Some(c) = c {
                        self.pinta_capa(&rec, r, &c, est.alfa, est.mezcla, capa, false);
                        self.suelta(c);
                        return;
                    }
                }
                if self.diminuta(g, &mt, &rec, r, est, capa) {
                    return;
                }
                if g.peso > PESADA && !self.fina && self.repetida(g, &mt, r) {
                    let fondo = (!aislado && (!g.llana || *ko)).then(|| self.fondo(capa, r));
                    let c = self.hecha(g, &mt, r, fondo, *ko, capa.ko || capa.forma.is_some());
                    self.pinta_capa(&rec, r, &c, est.alfa, est.mezcla, capa, false);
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
                self.pinta_capa(&rec, r, &c, est.alfa, est.mezcla, capa, false);
                self.suelta(c);
            }
        }
    }
    /// Un relleno liso y opaco de todo lo que deja el recorte: se pinta el borde, y lo de dentro queda pendiente.
    #[allow(clippy::too_many_arguments)]
    fn perezoso(&mut self, l: &Lista, it: &Item, m: &M, rec: &Recorte, r: IRect, est: &Estado, capa: &mut Capa) -> bool {
        let Some(k) = &rec.m else { return false };
        let tinta = match &it.que {
            Que::Rect { tinta, .. } | Que::Relleno { tinta, .. } => *tinta,
            _ => return false,
        };
        let Tinta::Color(c) = &l.tintas[tinta as usize] else { return false };
        if k.f.is_empty() || !est.llano() || capa.ko || capa.forma.is_some() || !m.recta() {
            return false;
        }
        let q = match &it.que {
            Que::Rect { i, .. } => l.rects[*i as usize],
            Que::Relleno { t, .. } => {
                let Some(q) = l.tz(t).como_rect() else { return false };
                q
            }
            _ => return false,
        };
        let (q, f) = (q.con(m).corta(&rec.r), r.f());
        if q.x0 > f.x0 || q.y0 > f.y0 || q.x1 < f.x1 || q.y1 < f.y1 {
            return false;
        }
        let w = capa.r.w();
        if capa.pend.is_empty() {
            capa.pend.resize(capa.r.h(), (0, 0, [0.0; 3]));
        }
        let s = [c[0], c[1], c[2], 1.0];
        for y in r.y0..r.y1 {
            // de la máscara a la capa
            let dx = k.r.x0 - capa.r.x0;
            let mf = &k.d[(y - k.r.y0) as usize * k.r.w()..];
            let [a, b, la, lb] = k.f[(y - k.r.y0) as usize].map(|x| x + dx);
            let (ra, rb) = (r.x0 - capa.r.x0, r.x1 - capa.r.x0);
            let (a, b) = (a.max(ra), b.min(rb));
            if a >= b {
                continue;
            }
            let (la, lb) = (la.clamp(a, b), lb.clamp(a, b));
            let j = (y - capa.r.y0) as usize;
            let fila = &mut capa.px[j * w..(j + 1) * w];
            let p = &mut capa.pend[j];
            // lo que estaba pendiente y no se tapa del todo
            let v = [p.2[0], p.2[1], p.2[2], 1.0];
            let (x, y) = if la < lb { (la, lb) } else { (p.1, p.1) };
            for (i, f) in [(p.0, p.1.min(x)), (p.0.max(y), p.1)] {
                if i < f {
                    fila[i as usize..f as usize].fill(v);
                }
            }
            *p = if la < lb { (la, lb, *c) } else { (0, 0, *c) };
            let (x, y) = if la < lb { (la, lb) } else { (b, b) };
            for (i, f) in [(a, x), (y, b)] {
                if i < f {
                    for (p, k) in fila[i as usize..f as usize].iter_mut().zip(&mf[(i - dx) as usize..]) {
                        for t in 0..4 {
                            p[t] += (s[t] - p[t]) * k;
                        }
                    }
                }
            }
        }
        true
    }
    /// Todo lo que se ve ahora mismo en `r`, contando lo de debajo de los grupos.
    fn fondo(&mut self, c: &Capa, r: IRect) -> Vec<Px> {
        let mut o = self.libres.pop().unwrap_or_default();
        o.clear();
        o.reserve(r.area());
        for y in r.y0..r.y1 {
            let i = (y - c.r.y0) as usize * c.r.w() + (r.x0 - c.r.x0) as usize;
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
    /// Un formulario que cabe en un píxel de la página y lleva muchas cosas dentro se pinta de su color medio.
    fn diminuta(&mut self, l: &Lista, m: &M, rec: &Recorte, r: IRect, est: &Estado, capa: &mut Capa) -> bool {
        let c = l.caja.con(m);
        if l.peso < 24.0 || c.w() > self.menudo || c.h() > self.menudo {
            return false;
        }
        let (k, _) = self.media(l, &l.caja);
        if k[3] > 0.0 {
            let q = c.corta(&rec.r);
            if !q.vacio() {
                let rec = Recorte { r: q, ir: rec.ir, m: rec.m.clone() };
                let e = Estado { alfa: est.alfa * k[3], mezcla: est.mezcla, masc: None };
                self.pinta_rect(&rec, r, &Tinta::Color([k[0] / k[3], k[1] / k[3], k[2] / k[3]]), m, &e, capa);
            }
        }
        true
    }
    /// Color medio (premultiplicado) de lo que ocupa una lista, y cuánto de ese sitio toca.
    fn media(&mut self, l: &Lista, c: &Rect) -> (Px, f32) {
        if let Some(c) = self.cx.medias.lock().unwrap().get(&l.id) {
            return *c;
        }
        const N: i32 = 16;
        let mut s = [0.0f32; 4];
        let mut forma = 0.0f32;
        if c.w() > 0.0 && c.h() > 0.0 {
            let n = N as f64;
            let m = M::new(n / c.w(), 0.0, 0.0, n / c.h(), -c.x0 * n / c.w(), -c.y0 * n / c.h());
            let r = IRect::new(0, 0, N, N);
            let mut capa = self.capa(r);
            capa.forma = Some(vec![0.0; r.area()]);
            let bal = std::mem::replace(&mut self.baldosa, usize::MAX);
            let ms = std::mem::take(&mut self.masc);
            self.exacto += 1;
            self.lista(l, &m, &Recorte::de(r), &mut capa);
            self.exacto -= 1;
            self.baldosa = bal;
            self.masc = ms;
            for p in &capa.px {
                for i in 0..4 {
                    s[i] += p[i];
                }
            }
            forma = capa.forma.iter().flatten().sum::<f32>() / (N * N) as f32;
            self.suelta(capa);
        }
        let s = (s.map(|x| x / (N * N) as f32), forma);
        self.cx.medias.lock().unwrap().insert(l.id, s);
        s
    }

    /// Multiplica el recorte por una máscara blanda.
    fn con_mascara(&mut self, rec: &Recorte, ms: &Mascara, m: &M, r: IRect) -> Recorte {
        let mt = ms.m.por(m);
        let clave = (ms.id, clave_m(&mt));
        let hecha = self.masc.iter().find(|x| x.0 == clave && r.dentro(&x.1.r)).map(|x| x.1.clone());
        let k = match hecha {
            Some(k) => k,
            None => {
                let mut c = self.capa(rec.ir);
                let bal = std::mem::replace(&mut self.baldosa, usize::MAX);
                self.lista(&ms.l, &mt, &Recorte::de(rec.ir), &mut c);
                self.baldosa = bal;
                let luz = |c: &[f32]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
                let lf = luz(&ms.fondo);
                let d = c
                    .px
                    .iter()
                    .map(|p| {
                        let v = if ms.luz { luz(p) + lf * (1.0 - p[3]) } else { p[3] };
                        match &ms.tr {
                            Some(t) => {
                                let x = v.clamp(0.0, 1.0) * 255.0;
                                let i = (x as usize).min(254);
                                t[i] + (t[i + 1] - t[i]) * (x - i as f32)
                            }
                            None => v,
                        }
                    })
                    .collect();
                self.suelta(c);
                let k = Rc::new(Masc { r: rec.ir, d, f: vec![] });
                if self.masc.len() >= 4 {
                    self.masc.remove(0);
                }
                self.masc.push((clave, k.clone()));
                k
            }
        };
        // se junta con la del recorte
        let mut d = Vec::with_capacity(r.area());
        for y in r.y0..r.y1 {
            let i = (y - k.r.y0) as usize * k.r.w() + (r.x0 - k.r.x0) as usize;
            let f = &k.d[i..i + r.w()];
            match &rec.m {
                Some(q) => {
                    let j = (y - q.r.y0) as usize * q.r.w() + (r.x0 - q.r.x0) as usize;
                    d.extend(f.iter().zip(&q.d[j..]).map(|(a, b)| a * b));
                }
                None => d.extend_from_slice(f),
            }
        }
        Recorte { r: rec.r, ir: r, m: Some(Rc::new(Masc { r, d, f: vec![] })) }
    }

    // ---- pintar ----

    /// Pinta la cobertura que hay en `self.cob`.
    fn pinta_cob(&mut self, rec: &Recorte, t: &Tinta, m: &M, est: &Estado, opac: f32, capa: &mut Capa) {
        let cob = std::mem::take(&mut self.cob);
        let tapa = |s: &mut Self, src: &Fuente, capa: &mut Capa| {
            let mut fila = std::mem::take(&mut s.fila);
            for j in 0..cob.r.h() {
                let (a, b, c) = cob.fila(j);
                if a >= b {
                    continue;
                }
                let (y, x) = (cob.r.y0 + j as i32, cob.r.x0 + a as i32);
                fila.clear();
                fila.extend_from_slice(c);
                rec.aplica(y, x, &mut fila);
                compon(capa, y, x, &fila, src, est.alfa * opac, est.mezcla);
            }
            s.fila = fila;
        };
        match t {
            Tinta::Color(c) => tapa(self, &Fuente::Solido(*c), capa),
            Tinta::Nada => {}
            _ => {
                // solo se calcula el fondo donde haga falta
                let mut r = IRect::new(i32::MAX, i32::MAX, i32::MIN, i32::MIN);
                for j in 0..cob.r.h() {
                    let (a, b, _) = cob.fila(j);
                    if a < b {
                        let y = cob.r.y0 + j as i32;
                        r = IRect::new(r.x0.min(cob.r.x0 + a as i32), r.y0.min(y), r.x1.max(cob.r.x0 + b as i32), y + 1);
                    }
                }
                if r.x0 < r.x1 {
                    let c = self.relleno_raro(t, m, r, capa.ko || capa.forma.is_some());
                    tapa(self, &Fuente::Capa(&c), capa);
                    self.suelta(c);
                }
            }
        }
        self.cob = cob;
    }
    /// Pinta el rectángulo del recorte.
    fn pinta_rect(&mut self, rec: &Recorte, r: IRect, t: &Tinta, m: &M, est: &Estado, capa: &mut Capa) {
        let r = r.corta(&rec.r.enteros());
        if r.vacio() {
            return;
        }
        if let Tinta::Color(c) = t {
            if rec.m.is_none() && est.llano() && !capa.ko && capa.forma.is_none() {
                pinta_rect_solido(capa, &rec.r, r, *c);
                return;
            }
        }
        let tmp;
        let src = match t {
            Tinta::Nada => return,
            Tinta::Color(c) => {
                tmp = None;
                Fuente::Solido(*c)
            }
            _ => {
                tmp = Some(self.relleno_raro(t, m, r, capa.ko || capa.forma.is_some()));
                Fuente::Capa(tmp.as_ref().unwrap())
            }
        };
        let mut fila = std::mem::take(&mut self.fila);
        for y in r.y0..r.y1 {
            fila.clear();
            fila.resize(r.w(), 1.0);
            rec.aplica(y, r.x0, &mut fila);
            compon(capa, y, r.x0, &fila, &src, est.alfa, est.mezcla);
        }
        self.fila = fila;
        if let Some(c) = tmp {
            self.suelta(c);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn pinta_capa(&mut self, rec: &Recorte, r: IRect, c: &Capa, alfa: f32, bm: Mezcla, capa: &mut Capa, sin_bordes: bool) {
        let r = r.corta(&c.r).corta(&rec.r.enteros());
        if r.vacio() {
            return;
        }
        let _ = sin_bordes;
        let src = Fuente::Capa(c);
        let mut fila = std::mem::take(&mut self.fila);
        for y in r.y0..r.y1 {
            fila.clear();
            fila.resize(r.w(), 1.0);
            rec.aplica(y, r.x0, &mut fila);
            compon(capa, y, r.x0, &fila, &src, alfa, bm);
        }
        self.fila = fila;
    }

    /// Un mosaico o un degradado, ya dibujado en `r`.
    fn relleno_raro(&mut self, t: &Tinta, m: &M, r: IRect, forma: bool) -> Capa {
        let mut c = self.capa(r);
        if forma && matches!(t, Tinta::Mosaico(_)) {
            c.forma = Some(vec![0.0; r.area()]);
        }
        match t {
            Tinta::Degradado(s, ms) => s.pinta(&ms.por(m), r, &mut c.px, true),
            Tinta::Mosaico(p) => {
                let k = (p.l.id, clave_m(&p.m.por(m)), [r.x0, r.y0, r.x1, r.y1], c.forma.is_some() as u64);
                let repite = p.l.peso > PESADO || p.l.tintas.iter().any(|t| matches!(t, Tinta::Mosaico(_)));
                if repite {
                    if let Some((_, g)) = self.hechos.iter().find(|x| x.0 == k) {
                        c.px.copy_from_slice(&g.px);
                        c.forma = g.forma.clone();
                        return c;
                    }
                }
                self.exacto += 1;
                self.mosaico(p, m, &mut c);
                self.exacto -= 1;
                if repite {
                    let mut g = self.capa(r);
                    g.px.copy_from_slice(&c.px);
                    g.forma = c.forma.clone();
                    self.guarda(k, g);
                }
            }
            _ => {}
        }
        c
    }
    fn mosaico(&mut self, p: &Mosaico, m: &M, c: &mut Capa) {
        let mt = p.m.por(m);
        let Some(inv) = mt.inv() else { return };
        let r = c.r;
        // qué celdas se ven
        let v = r.f().con(&inv);
        let cj = p.l.caja.corta(&p.caja);
        if cj.vacio() {
            return;
        }
        let i0 = ((v.x0 - cj.x1) / p.px).ceil();
        let i1 = ((v.x1 - cj.x0) / p.px).floor();
        let j0 = ((v.y0 - cj.y1) / p.py).ceil();
        let j1 = ((v.y1 - cj.y0) / p.py).floor();
        let n = (i1 - i0 + 1.0).max(0.0) * (j1 - j0 + 1.0).max(0.0);
        if n < 1.0 || n.is_nan() {
            return;
        }
        // lo que mide una celda en píxeles
        let area = (p.px * p.py * mt.det()).abs();
        let (tx, ty) = (mt.a.hypot(mt.b) * p.px.abs(), mt.c.hypot(mt.d) * p.py.abs());
        // tan pequeñas (o tan lejos) que no hay números para contarlas: vale la media
        let z = self.menudo;
        let sin_cuenta = [i0, i1, j0, j1].iter().any(|x| !(x.abs() < 1e12)) || n > 1e8 && (tx < 1e-3 || ty < 1e-3);
        if sin_cuenta || area < 3.0 * z * z && n > 16.0 && tx < 2.5 * z && ty < 2.5 * z {
            let (k, s) = self.media(&p.l, &cj);
            let f = (cj.w() * cj.h() / (p.px * p.py)) as f32;
            let a = (k[3] * f).min(1.0);
            if let Some(o) = &mut c.forma {
                o.fill((s * f).min(1.0));
            }
            let f = if k[3] > 0.0 { a / k[3] } else { 0.0 };
            c.px.fill([k[0] * f, k[1] * f, k[2] * f, a]);
            return;
        }
        if n > 64.0 && mt.recta() && (tx < 1.0 || ty < 1.0) && p.l.llana {
            return self.franjas(p, &mt, c, tx < 1.0);
        }
        let bal = std::mem::replace(&mut self.baldosa, usize::MAX);
        let d = cj.con(&mt);
        let cabe = d.w() * d.h() < 128.0 * 128.0 && p.l.llana;
        // celdas que se tocan justo por el borde: el píxel que comparten es de las dos a partes, y no una encima de otra
        let junto = |a: f64, b: f64| (a / b.abs() - 1.0).abs() < 2e-3;
        let suma = p.l.llana && n > 1.0 && (junto(p.caja.w(), p.px) || junto(p.caja.h(), p.py)) && p.caja.w() <= p.px.abs() * 1.002 && p.caja.h() <= p.py.abs() * 1.002;
        if n > if suma { 1500.0 } else { 6.0 } && cabe {
            // la celda se dibuja una vez por cada fracción de píxel en la que cae, y se repite
            let mut hechas: HashMap<(u8, u8), (Capa, i32, i32)> = HashMap::new();
            let mut j = j0;
            while j <= j1 {
                let mut i = i0;
                while i <= i1 {
                    let (dx, dy) = mt.vec(i * p.px, j * p.py);
                    const Q: f64 = 8.0;
                    let (qx, qy) = ((dx * Q).round(), (dy * Q).round());
                    let (ex, ey) = ((qx / Q).floor(), (qy / Q).floor());
                    let f = ((qx - ex * Q) as u8, (qy - ey * Q) as u8);
                    let e = hechas.entry(f).or_insert_with(|| {
                        let t = M { e: mt.e + f.0 as f64 / Q, f: mt.f + f.1 as f64 / Q, ..mt };
                        let k = self.celda(p, &t, &cj, None, c.forma.is_some());
                        let q = k.r;
                        (k, q.x0, q.y0)
                    });
                    let (x, y) = (e.1 + ex as i32, e.2 + ey as i32);
                    copia(&e.0, x, y, c, suma);
                    i += 1.0;
                }
                j += 1.0;
            }
            for (_, k) in hechas {
                self.suelta(k.0);
            }
        } else {
            let mut j = j0;
            while j <= j1 {
                let mut i = i0;
                while i <= i1 {
                    let t = M::tras(i * p.px, j * p.py).por(&mt);
                    if suma {
                        let k = self.celda(p, &t, &cj, Some(r), c.forma.is_some());
                        copia(&k, k.r.x0, k.r.y0, c, true);
                        self.suelta(k);
                    } else {
                        let base = self.recorta(Recorte::de(r), &nodo_caja(&p.caja), &t);
                        if !base.ir.vacio() {
                            self.lista(&p.l, &t, &base, c);
                        }
                    }
                    i += 1.0;
                }
                j += 1.0;
            }
        }
        self.baldosa = bal;
    }
    /// Una celda en su propia capa, recortada por su caja una sola vez, cuando ya está entera.
    fn celda(&mut self, p: &Mosaico, t: &M, cj: &Rect, r: Option<IRect>, forma: bool) -> Capa {
        let mut q = cj.con(t).crece(1.0).enteros();
        if let Some(r) = r {
            q = q.corta(&r);
            if q.vacio() {
                q = IRect::new(r.x0, r.y0, r.x0, r.y0);
            }
        }
        let mut k = self.capa(q);
        if forma {
            k.forma = Some(vec![0.0; q.area()]);
        }
        if q.area() == 0 {
            return k;
        }
        self.lista(&p.l, t, &Recorte::de(q), &mut k);
        let rec = self.recorta(Recorte::de(q), &nodo_caja(&p.caja), t);
        let w = q.w();
        let mut fila = std::mem::take(&mut self.fila);
        for y in 0..q.h() {
            let yy = q.y0 + y as i32;
            fila.clear();
            fila.resize(w, 0.0);
            let (a, b) = (rec.ir.x0.max(q.x0), rec.ir.x1.min(q.x1));
            if yy >= rec.ir.y0 && yy < rec.ir.y1 && a < b {
                let v = &mut fila[(a - q.x0) as usize..(b - q.x0) as usize];
                v.fill(1.0);
                rec.aplica(yy, a, v);
            }
            for (p, c) in k.px[y * w..(y + 1) * w].iter_mut().zip(&fila) {
                // lo que llega justo hasta la caja ya trae la cobertura de su borde: solo se quita lo que se pase
                if p[3] > *c {
                    let k = c / p[3];
                    *p = p.map(|v| v * k);
                }
            }
            if let Some(f) = &mut k.forma {
                for (p, c) in f[y * w..(y + 1) * w].iter_mut().zip(&fila) {
                    *p = p.min(*c);
                }
            }
        }
        self.fila = fila;
        k
    }

    /// Celdas mucho más estrechas que un píxel en un sentido, pero no en el otro: en el estrecho se hace la media.
    fn franjas(&mut self, p: &Mosaico, mt: &M, c: &mut Capa, en_x: bool) {
        const N: i32 = 16;
        // la matriz lleva los ejes de la celda a los de la página derechos o cambiados
        let cambia = mt.a == 0.0;
        let r = c.r;
        // se estira el sentido estrecho hasta que una celda mida N píxeles
        let paso = if en_x != cambia { (if cambia { mt.c * p.py } else { mt.a * p.px }).abs() } else { 0.0 };
        let en_ancho = paso > 0.0;
        let paso = if en_ancho { paso } else { (if cambia { mt.b * p.px } else { mt.d * p.py }).abs() };
        let k = N as f64 / paso;
        let (t, q) = if en_ancho {
            (mt.por(&M::new(k, 0.0, 0.0, 1.0, -r.x0 as f64 * k, 0.0)), IRect::new(0, r.y0, N, r.y1))
        } else {
            (mt.por(&M::new(1.0, 0.0, 0.0, k, 0.0, -r.y0 as f64 * k)), IRect::new(r.x0, 0, r.x1, N))
        };
        let mut o = self.capa(q);
        o.forma = c.forma.as_ref().map(|_| vec![0.0; q.area()]);
        let g = Mosaico { l: p.l.clone(), m: M::ID, caja: p.caja, px: p.px, py: p.py };
        self.mosaico(&g, &t, &mut o);
        let (w, wo) = (r.w(), q.w());
        for i in 0..if en_ancho { r.h() } else { w } {
            let mut s = [0.0f32; 5];
            for j in 0..N as usize {
                let z = if en_ancho { i * wo + j } else { j * wo + i };
                for (a, b) in s.iter_mut().zip(o.px[z]) {
                    *a += b / N as f32;
                }
                s[4] += o.forma.as_ref().map_or(0.0, |f| f[z] / N as f32);
            }
            for j in 0..if en_ancho { w } else { r.h() } {
                let z = if en_ancho { i * w + j } else { j * w + i };
                c.px[z] = [s[0], s[1], s[2], s[3]];
                if let Some(f) = &mut c.forma {
                    f[z] = s[4];
                }
            }
        }
        self.suelta(o);
    }

    // ---- texto ----

    #[allow(clippy::too_many_arguments)]
    fn glifos(&mut self, f: &Arc<Letras>, ml: &[f32; 4], v: &[Pos], t: &Tinta, m: &M, est: &Estado, rec: &Recorte, r: IRect, capa: &mut Capa) {
        let l = M::new(ml[0] as f64, ml[1] as f64, ml[2] as f64, ml[3] as f64, 0.0, 0.0).por(&m.lineal());
        let (g, _) = l.estira();
        if !(g > 0.0) || !g.is_finite() {
            return;
        }
        let solido = if let Tinta::Color(c) = t { Some(*c) } else { None };
        if g > 160.0 || solido.is_none() {
            for p in v {
                let gl = f.glifo(p.gid);
                let q = m.ap(p.x, p.y);
                let k = p.ex as f64;
                let mt = M::new(l.a * k, l.b * k, l.c, l.d, q.0, q.1);
                let c = gl.caja.con(&mt).enteros().corta(&r);
                if !c.vacio() {
                    self.cubre(gl.path.t(), &mt, false, false, c);
                    self.pinta_cob(rec, t, m, est, 1.0, capa);
                }
            }
            return;
        }
        let src = Fuente::Solido(solido.unwrap());
        let lm = [l.a, l.b, l.c, l.d].map(|x| (x as f32).to_bits());
        let mut fila = std::mem::take(&mut self.fila);
        let mut mios = std::mem::take(&mut self.mios);
        mios.resize(MIOS, None);
        const Q: f64 = 4.0;
        for p in v {
            let q = m.ap(p.x, p.y);
            if !(q.0 > -1e8 && q.0 < 1e8 && q.1 > -1e8 && q.1 < 1e8) {
                continue;
            }
            let (qx, qy) = ((q.0 * Q).round(), (q.1 * Q).round());
            let (ex, ey) = ((qx / Q).floor(), (qy / Q).floor());
            let (fx, fy) = (qx - ex * Q, qy - ey * Q);
            let clave: ClaveGlifo = (f.id, p.gid, lm, p.ex.to_bits(), (fx * Q + fy) as u8);
            // primero los que acaba de usar este hilo, sin esperar a los demás
            let mio = &mut mios[(p.gid as usize ^ f.id.wrapping_mul(37) ^ (clave.4 as usize) << 6) % MIOS];
            let vale = mio.as_ref().is_some_and(|m| m.0 == clave);
            if !vale {
                let parte = &glifos().m[(p.gid as usize ^ f.id ^ clave.4 as usize) & 15];
                let hecho = parte.lock().unwrap().0.get(&clave).cloned();
                let g = match hecho {
                    Some(g) => g,
                    None => {
                        let gl = f.glifo(p.gid);
                        let k = p.ex as f64;
                        let mt = M::new(l.a * k, l.b * k, l.c, l.d, fx / Q, fy / Q);
                        let c = gl.caja.con(&mt).enteros();
                        let mut d = vec![0u8; c.area()];
                        if c.area() > 0 {
                            self.cubre(gl.path.t(), &mt, false, false, c);
                            for y in 0..c.h() {
                                let (a, b, k) = self.cob.fila(y);
                                for (o, k) in d[y * c.w() + a..y * c.w() + b.max(a)].iter_mut().zip(k) {
                                    *o = (k * 255.0 + 0.5) as u8;
                                }
                            }
                        }
                        // si no llega a verse nada, no hay nada que poner
                        let w = if d.iter().all(|x| *x == 0) { 0 } else { c.w() };
                        let g = Arc::new(CobGlifo { x: c.x0, y: c.y0, w, d });
                        let mut h = parte.lock().unwrap();
                        h.1 += g.d.len() + 128;
                        if h.1 > TOPE_GLIFOS {
                            h.0.clear();
                            h.1 = g.d.len() + 128;
                        }
                        h.0.insert(clave, g.clone());
                        g
                    }
                };
                *mio = Some((clave, g));
            }
            let g = &mio.as_ref().unwrap().1;
            if g.w == 0 {
                continue;
            }
            let (x, y) = (g.x + ex as i32, g.y + ey as i32);
            let c = IRect::new(x, y, x + g.w as i32, y + (g.d.len() / g.w) as i32).corta(&r);
            if c.vacio() {
                continue;
            }
            for yy in c.y0..c.y1 {
                let i = (yy - y) as usize * g.w + (c.x0 - x) as usize;
                fila.clear();
                fila.extend(g.d[i..i + c.w()].iter().map(|v| *v as f32 * (1.0 / 255.0)));
                rec.aplica(yy, c.x0, &mut fila);
                compon(capa, yy, c.x0, &fila, &src, est.alfa, est.mezcla);
            }
        }
        self.mios = mios;
        self.fila = fila;
    }

    // ---- imágenes ----

    /// Dibuja la imagen (el cuadrado unidad por `m`) en `c`. Devuelve los píxeles que ha tocado.
    /// Una imagen opaca y derecha, directamente sobre la capa. Falso si no es de esas.
    fn directa(&mut self, im: &Imagen, m: &M, r: IRect, c: &mut Capa) -> bool {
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
        let (ex, ey) = (pesos(r.x0, r.x1, x0, x1, im.w, m.a < 0.0), pesos(r.y0, r.y1, y0, y1, im.h, m.d < 0.0));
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
    fn muestrea(&mut self, im: &Imagen, m: &M, ajusta: bool, c: &mut Capa) -> IRect {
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
            let ejes = |w: usize, h: usize| {
                let (nx, ny) = if girada { (h, w) } else { (w, h) };
                (pesos(r.x0, r.x1, x0, x1, nx, inv_x), pesos(r.y0, r.y1, y0, y1, ny, inv_y))
            };
            let (ex, ey) = ejes(im.w, im.h);
            let ancho = r.w();
            let mut plano = vec![0f32; ancho * r.h() * im.n];
            caja(&im.px, im.w, im.n, &ex, &ey, girada, &mut plano);
            let alfa = im.alfa.as_ref().map(|a| {
                let mut o = vec![0f32; ancho * r.h()];
                let (ex, ey) = ejes(a.w, a.h);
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

/// Para qué `i` de `0..n` cae `p + i*d` entre 0 y `tope`: desde cuál y hasta cuál.
fn tramo_dentro(p: f64, d: f64, tope: f64, n: usize) -> (usize, usize) {
    if d.abs() < 1e-12 {
        return if p >= 0.0 && p < tope { (0, n) } else { (0, 0) };
    }
    let (u, v) = (-p / d, (tope - p) / d);
    (u.min(v).ceil().max(0.0) as usize, (u.max(v).ceil().max(0.0) as usize).min(n))
}

/// Pone una celda en `c`, encima de lo que haya o, si `suma`, a su lado.
fn copia(s: &Capa, x: i32, y: i32, c: &mut Capa, suma: bool) {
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
fn nodo_caja(r: &Rect) -> Nodo {
    Nodo { padre: 0, que: Clip::Rect(*r), caja: *r, hasta: 0 }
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
    fn de(&self, x: usize) -> (u32, &[f32]) {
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
fn pesos(a: i32, b: i32, x0: f64, x1: f64, n: usize, inv: bool) -> Eje {
    let k = n as f64 / (x1 - x0);
    let m = (b - a) as usize;
    let mut e = Eje { v: Vec::with_capacity(m), k: Vec::with_capacity(m * (k as usize + 2)), c: Vec::with_capacity(m), simple: true, a0: usize::MAX, a1: 0 };
    for x in a..b {
        let (p, q) = ((x as f64).max(x0), (x as f64 + 1.0).min(x1));
        e.c.push((q - p).clamp(0.0, 1.0) as f32);
        let (mut s, mut t) = ((p - x0) * k, (q - x0) * k);
        if inv {
            (s, t) = (n as f64 - t, n as f64 - s);
        }
        let s = s.clamp(0.0, n as f64);
        let t = t.clamp(s, n as f64);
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
/// Las filas de la imagen que tocan a una de la página, ya sumadas: solo las columnas que harán falta.
fn columnas(px: &[u8], paso: usize, n: usize, ex: &Eje, de: u32, wy: &[f32], t: &mut Vec<f32>) {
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

// ---- composición ----

/// Pone `src` sobre `capa` en la fila `y`, desde `x`, con la cobertura `cov`.
fn compon(capa: &mut Capa, y: i32, x: i32, cov: &[f32], src: &Fuente, alfa: f32, bm: Mezcla) {
    let i = (y - capa.r.y0) as usize * capa.r.w() + (x - capa.r.x0) as usize;
    let n = cov.len();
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
    let px = &mut capa.px[i..i + n];
    if bm == Mezcla::Normal {
        match src {
            Fuente::Solido(c) => {
                let s = [c[0], c[1], c[2], 1.0];
                for (p, k) in px.chunks_mut(8).zip(cov.chunks(8)) {
                    // casi todo es de dentro o de fuera del todo
                    if alfa == 1.0 && k.iter().fold(true, |b, k| b & (*k == 1.0)) {
                        p.fill(s);
                        continue;
                    }
                    capa.medios += k.iter().fold(0, |n, k| n + (*k > 0.004 && *k < 0.996) as u32) as u64;
                    for (p, k) in p.iter_mut().zip(k) {
                        let a = k * alfa;
                        for t in 0..4 {
                            p[t] += (s[t] - p[t]) * a;
                        }
                    }
                }
            }
            Fuente::Capa(s) => {
                let f = &s.fila(y)[(x - s.r.x0) as usize..][..n];
                for ((p, s), k) in px.iter_mut().zip(f).zip(cov) {
                    let a = k * alfa;
                    let q = 1.0 - s[3] * a;
                    for t in 0..4 {
                        p[t] = p[t] * q + s[t] * a;
                    }
                }
            }
        }
        return;
    }
    let fondo = capa.fondo.as_ref().map(|f| &f[i..i + n]);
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
        let c = mezclado(bm, &b, cs);
        for t in 0..3 {
            p[t] += (c[t] - p[t]) * a;
        }
        p[3] += (1.0 - p[3]) * a;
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
/// (1-αb)·Cs + αb·B(Cb, Cs), con el fondo `b` premultiplicado.
#[inline]
fn mezclado(bm: Mezcla, b: &Px, cs: Rgb) -> Rgb {
    if b[3] <= 0.0 || bm == Mezcla::Normal {
        return cs;
    }
    let ab = b[3].min(1.0);
    let cb = [b[0] / b[3], b[1] / b[3], b[2] / b[3]].map(|x| x.clamp(0.0, 1.0));
    let m = mezcla(bm, cb, cs);
    std::array::from_fn(|t| cs[t] * (1.0 - ab) + m[t] * ab)
}
#[allow(clippy::too_many_arguments)]
fn knockout(capa: &mut Capa, i: usize, y: i32, x: i32, cov: &[f32], src: &Fuente, alfa: f32, bm: Mezcla) {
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
            Some(f) => mezclado(bm, &f[k], cs),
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

/// Pinta un rectángulo sólido y opaco en modo normal sin máscara, equivalente píxel a píxel a `Recorte::aplica` + `compon`.
fn pinta_rect_solido(capa: &mut Capa, q: &Rect, r: IRect, c: Rgb) {
    let w = capa.r.w();
    let rw = r.w();
    let s = [c[0], c[1], c[2], 1.0];
    let x0 = r.x0 as f64;
    let x1 = r.x1 as f64;
    let mut ix0 = 0usize;
    if q.x0 > x0 {
        while ix0 < rw && ((x0 + ix0 as f64 + 1.0 - q.x0) as f32) < 1.0 {
            ix0 += 1;
        }
    }
    let mut ix1 = rw;
    if q.x1 < x1 {
        while ix1 > 0 && ((q.x1 - (x0 + (ix1 - 1) as f64)) as f32) < 1.0 {
            ix1 -= 1;
        }
    }
    // `compon` rellena bloques completos de 8 cuando todos tienen cobertura 1.0
    let fill_a = if ix0 > 0 { ix0.next_multiple_of(8).min(rw) } else { 0 };
    let fill_b = if ix1 < rw { ix1 & !7 } else { rw };
    let dx = (r.x0 - capa.r.x0) as usize;
    let mezcla_px = |p: &mut Px, k: f32, medios: &mut u64| {
        if k > 0.004 && k < 0.996 {
            *medios += 1;
        }
        for t in 0..4 {
            p[t] += (s[t] - p[t]) * k;
        }
    };
    for y in r.y0..r.y1 {
        let ky = (q.y1.min(y as f64 + 1.0) - q.y0.max(y as f64)) as f32;
        let ky = if ky < 0.9999 { ky.max(0.0) } else { 1.0 };
        let px = &mut capa.px[(y - capa.r.y0) as usize * w + dx..][..rw];
        if ix0 <= ix1 {
            for (i, p) in px[..ix0].iter_mut().enumerate() {
                let k = ky * ((x0 + i as f64 + 1.0 - q.x0) as f32).max(0.0);
                mezcla_px(p, k, &mut capa.medios);
            }
            if ix0 < ix1 {
                if ky == 1.0 {
                    if fill_a < fill_b {
                        for p in &mut px[ix0..fill_a] {
                            for t in 0..4 {
                                p[t] += s[t] - p[t];
                            }
                        }
                        px[fill_a..fill_b].fill(s);
                        for p in &mut px[fill_b..ix1] {
                            for t in 0..4 {
                                p[t] += s[t] - p[t];
                            }
                        }
                    } else {
                        for p in &mut px[ix0..ix1] {
                            for t in 0..4 {
                                p[t] += s[t] - p[t];
                            }
                        }
                    }
                } else {
                    if ky > 0.004 && ky < 0.996 {
                        capa.medios += (ix1 - ix0) as u64;
                    }
                    for p in &mut px[ix0..ix1] {
                        for t in 0..4 {
                            p[t] += (s[t] - p[t]) * ky;
                        }
                    }
                }
            }
            for (j, p) in px[ix1..].iter_mut().enumerate() {
                let i = ix1 + j;
                let k = ky * ((q.x1 - (x0 + i as f64)) as f32).max(0.0);
                mezcla_px(p, k, &mut capa.medios);
            }
        } else {
            for (i, p) in px.iter_mut().enumerate() {
                let mut k = ky;
                if i < ix0 {
                    k *= ((x0 + i as f64 + 1.0 - q.x0) as f32).max(0.0);
                }
                if i >= ix1 {
                    k *= ((q.x1 - (x0 + i as f64)) as f32).max(0.0);
                }
                mezcla_px(p, k, &mut capa.medios);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinta_rect_solido_identico_a_compon() {
        let base = IRect::new(0, 0, 32, 32);
        let casos = [
            Rect::new(2.0, 3.0, 20.0, 18.0),
            Rect::new(2.3, 3.7, 20.6, 18.2),
            Rect::new(4.2, 10.4, 28.8, 10.65),
            Rect::new(15.2, 1.3, 15.45, 29.7),
            Rect::new(7.2, 8.3, 7.6, 8.7),
            Rect::new(9.7, 9.7, 10.3, 10.3),
            Rect::new(0.0, 0.0, 32.0, 0.99995),
        ];
        for color in [[0.23f32, 0.57, 0.81], [0.1, 0.9, 0.7]] {
            for q in casos {
                let r = base.corta(&q.enteros());
                let mut c1 = Capa { r: base, px: vec![[1.0, 1.0, 1.0, 1.0]; base.area()], fondo: None, ko: false, forma: None, pend: vec![], medios: 0 };
                let mut c2 = Capa { r: base, px: c1.px.clone(), fondo: None, ko: false, forma: None, pend: vec![], medios: 0 };
                pinta_rect_solido(&mut c1, &q, r, color);
                let rec = Recorte { r: q, ir: base, m: None };
                let src = Fuente::Solido(color);
                let mut fila = Vec::new();
                for y in r.y0..r.y1 {
                    fila.clear();
                    fila.resize(r.w(), 1.0);
                    rec.aplica(y, r.x0, &mut fila);
                    compon(&mut c2, y, r.x0, &fila, &src, 1.0, Mezcla::Normal);
                }
                assert_eq!(c1.medios, c2.medios, "medios distintos para {q:?}");
                assert_eq!(c1.px, c2.px, "f32 distintos para {q:?} color={color:?}");
            }
        }
    }
}

