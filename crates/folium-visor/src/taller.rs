//! El taller dibuja teselas en su propio hilo, primero las que se ven, y las guarda.
use crate::libro::Libro;
use crate::mira::Mira;
use folium_core::hoja::Formato;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// Lado de una tesela, en píxeles.
pub const LADO: usize = 1024;

/// Un trozo de página a un tamaño: la página, la escala en píxeles por punto y la columna y la fila.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Clave {
    pub pagina: u32,
    /// Los bits de la escala.
    pub escala: u64,
    pub x: u16,
    pub y: u16,
    pub noche: bool,
    pub mira: Mira,
    /// Cuántas veces había cambiado la página.
    pub version: u32,
}

pub struct Tesela {
    pub w: usize,
    pub h: usize,
    /// Azul, verde, rojo y opacidad.
    pub px: Vec<u8>,
}

/// Lo que mide en píxeles algo de `m` puntos, a una escala.
pub fn en_pixeles(m: (f64, f64), escala: f64) -> (usize, usize) {
    (((m.0 * escala).round() as usize).max(1), ((m.1 * escala).round() as usize).max(1))
}

struct Estado {
    pedidos: Vec<Clave>,
    /// Páginas enteras en pequeño, para cuando no haya otra cosa que hacer.
    minis: Vec<Clave>,
    haciendo: Option<Clave>,
    /// Lo que se está haciendo es una de ellas.
    en_pequeno: bool,
    hechas: HashMap<Clave, (Arc<Tesela>, u64)>,
    bytes: usize,
    turno: u64,
    fin: bool,
}
impl Estado {
    /// Suelta las que hace más que no se usan, hasta que quepan.
    fn recoge(&mut self, tope: usize) {
        while self.bytes > tope && self.hechas.len() > 1 {
            let v = *self.hechas.iter().min_by_key(|x| x.1 .1).unwrap().0;
            let t = self.hechas.remove(&v).unwrap();
            self.bytes -= t.0.px.len();
        }
    }
}
struct Comun {
    libro: Arc<Libro>,
    e: Mutex<Estado>,
    hay: Condvar,
    cancela: AtomicBool,
    tope: AtomicUsize,
    avisa: Box<dyn Fn() + Send + Sync>,
}
pub struct Taller {
    c: Arc<Comun>,
}

impl Taller {
    /// `tope`, los bytes que pueden ocupar las teselas; `avisa` se llama desde el hilo del taller cada vez que acaba una.
    pub fn nuevo(libro: Arc<Libro>, tope: usize, avisa: Box<dyn Fn() + Send + Sync>) -> Taller {
        let c = Arc::new(Comun {
            libro,
            e: Mutex::new(Estado { pedidos: vec![], minis: vec![], haciendo: None, en_pequeno: false, hechas: HashMap::new(), bytes: 0, turno: 0, fin: false }),
            hay: Condvar::new(),
            cancela: AtomicBool::new(false),
            tope: AtomicUsize::new(tope),
            avisa,
        });
        let d = c.clone();
        std::thread::spawn(move || trabaja(&d));
        Taller { c }
    }
    /// Cambia lo que hay que hacer, por orden de prisa. Lo que se estaba dibujando y ya no hace falta se deja a medias.
    pub fn pide(&self, v: &[Clave]) {
        let mut e = self.c.e.lock().unwrap();
        e.pedidos.clear();
        for k in v {
            if !e.hechas.contains_key(k) && e.haciendo != Some(*k) && !e.pedidos.contains(k) {
                e.pedidos.push(*k);
            }
        }
        // una miniatura espera si hay algo que dibujar de verdad
        if e.haciendo.is_some_and(|k| !v.contains(&k)) && (!e.en_pequeno || !e.pedidos.is_empty()) {
            self.c.cancela.store(true, Ordering::Relaxed);
        }
        self.c.hay.notify_one();
    }
    /// Cambia las miniaturas que hacen falta: páginas enteras que caben en una tesela.
    pub fn pide_minis(&self, v: &[Clave]) {
        let mut e = self.c.e.lock().unwrap();
        e.minis = v.iter().filter(|k| !e.hechas.contains_key(k)).copied().collect();
        if e.en_pequeno && e.haciendo.is_some_and(|k| !v.contains(&k)) {
            self.c.cancela.store(true, Ordering::Relaxed);
        }
        self.c.hay.notify_one();
    }
    /// Cambia lo que pueden ocupar.
    pub fn pon_tope(&self, tope: usize) {
        self.c.tope.store(tope, Ordering::Relaxed);
        self.c.e.lock().unwrap().recoge(tope);
    }
    pub fn toma(&self, k: &Clave) -> Option<Arc<Tesela>> {
        let mut e = self.c.e.lock().unwrap();
        e.turno += 1;
        let t = e.turno;
        e.hechas.get_mut(k).map(|x| {
            x.1 = t;
            x.0.clone()
        })
    }
    /// Las teselas de una página a otra escala, del día si es de noche, o de antes de cambiarla, para enseñar algo mientras se dibuja la buena. Las últimas son
    /// las que más se le parecen.
    pub fn otras(&self, pagina: u32, mira: Mira, escala: u64, noche: bool, version: u32) -> Vec<(Clave, Arc<Tesela>)> {
        let e = self.c.e.lock().unwrap();
        let mut v: Vec<_> = e.hechas.iter().filter(|(k, _)| (k.pagina, k.mira) == (pagina, mira) && (k.escala, k.noche, k.version) != (escala, noche, version)).map(|(k, t)| (*k, t.0.clone())).collect();
        let igual = |k: &Clave| k.escala == escala;
        v.sort_by(|a, b| igual(&a.0).cmp(&igual(&b.0)).then(f64::from_bits(a.0.escala).total_cmp(&f64::from_bits(b.0.escala))).then(a.0.version.cmp(&b.0.version)));
        v
    }
    /// ¿Queda algo por dibujar?
    pub fn ocupado(&self) -> bool {
        let e = self.c.e.lock().unwrap();
        !e.pedidos.is_empty() || e.haciendo.is_some() && !e.en_pequeno
    }
}
impl Drop for Taller {
    fn drop(&mut self) {
        self.c.e.lock().unwrap().fin = true;
        self.c.cancela.store(true, Ordering::Relaxed);
        self.c.hay.notify_all();
    }
}

fn trabaja(c: &Comun) {
    loop {
        let k = {
            let mut e = c.e.lock().unwrap();
            loop {
                if e.fin {
                    return;
                }
                if !e.pedidos.is_empty() || !e.minis.is_empty() {
                    break;
                }
                e = c.hay.wait(e).unwrap();
            }
            e.en_pequeno = e.pedidos.is_empty();
            let k = if e.en_pequeno { e.minis[0] } else { e.pedidos.remove(0) };
            e.haciendo = Some(k);
            c.cancela.store(false, Ordering::Relaxed);
            // de noche vale lo ya dibujado de día: solo hay que oscurecerlo
            let dia = e.hechas.get(&Clave { noche: false, ..k }).filter(|_| k.noche).map(|t| t.0.clone());
            (k, dia, e.en_pequeno)
        };
        let (k, dia, en_pequeno) = k;
        let t = if en_pequeno { en_mini(&c.libro, &k, &c.cancela) } else { dibuja(&c.libro, &k, dia, &c.cancela) };
        let mut e = c.e.lock().unwrap();
        e.haciendo = None;
        if c.cancela.load(Ordering::Relaxed) {
            continue;
        }
        e.minis.retain(|m| *m != k);
        e.bytes += t.px.len();
        e.turno += 1;
        let turno = e.turno;
        if let Some(v) = e.hechas.insert(k, (Arc::new(t), turno)) {
            e.bytes -= v.0.px.len();
        }
        // las de este trozo de antes de cambiar la página ya no hacen falta
        let viejas: Vec<Clave> = e.hechas.keys().filter(|x| x.version < k.version && Clave { version: k.version, ..**x } == k).copied().collect();
        for v in viejas {
            let t = e.hechas.remove(&v).unwrap();
            e.bytes -= t.0.px.len();
        }
        // fuera las que hace más que no se usan
        e.recoge(c.tope.load(Ordering::Relaxed));
        drop(e);
        (c.avisa)();
    }
}

fn dibuja(l: &Libro, k: &Clave, dia: Option<Arc<Tesela>>, cancela: &AtomicBool) -> Tesela {
    let m = k.mira.medidas(l.medidas(k.pagina as usize));
    let (w, h) = en_pixeles(m, f64::from_bits(k.escala));
    let (x, y) = (k.x as usize * LADO, k.y as usize * LADO);
    let (tw, th) = (w.saturating_sub(x).min(LADO).max(1), h.saturating_sub(y).min(LADO).max(1));
    let (i, ex, ey, x, y) = (k.pagina as usize, w as f64 / m.0, h as f64 / m.1, x as f64, y as f64);
    let mut px = match dia {
        Some(t) => t.px.clone(),
        None => {
            let mut px = vec![255u8; tw * th * 4];
            l.dibuja(i, &k.mira, ex, ey, x, y, tw, th, &mut px, tw * 4, Formato::Bgra, Some(cancela), None);
            px
        }
    };
    if k.noche && !cancela.load(Ordering::Relaxed) {
        l.anochece(i, &k.mira, ex, ey, x, y, tw, th, &mut px, tw * 4, Formato::Bgra, Some(cancela));
    }
    Tesela { w: tw, h: th, px }
}

fn en_mini(l: &Libro, k: &Clave, cancela: &AtomicBool) -> Tesela {
    let (w, h) = en_pixeles(k.mira.medidas(l.medidas(k.pagina as usize)), f64::from_bits(k.escala));
    let (w, h) = (w.min(LADO), h.min(LADO));
    let mut px = vec![255u8; w * h * 4];
    l.miniatura(k.pagina as usize, &k.mira, w, h, k.noche, &mut px, w * 4, Formato::Bgra, Some(cancela));
    Tesela { w, h, px }
}
