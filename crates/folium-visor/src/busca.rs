//! Buscar en todo el documento, en segundo plano y empezando por donde se está leyendo.
use crate::libro::Libro;
use folium_core::texto::Aguja;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Con esto ya hay para hartarse.
const TOPE: usize = 200_000;
const HILOS: usize = 3;
/// De cuántas se guarda la frase, para enseñarlas en una lista: más abajo no llega nadie.
const FRASES: usize = 5000;

/// Una de las veces que está: la página y cuál de las de esa página.
pub type Vez = (usize, usize);

#[derive(Default)]
struct Hallado {
    /// De cada página en la que está, desde y hasta qué letra.
    v: BTreeMap<usize, Arc<Vec<(u32, u32)>>>,
    total: usize,
    /// Las frases de las primeras de cada página, y cuántas hay.
    frases: BTreeMap<usize, Vec<[String; 3]>>,
    frases_hay: usize,
    /// Las páginas ya miradas que todavía esperan a alguna de antes.
    sueltas: Vec<usize>,
    /// Cuántas van seguidas desde la primera.
    seguidas: usize,
    ultimo_aviso: Option<Instant>,
}
struct Comun {
    libro: Arc<Libro>,
    aguja: Aguja,
    desde: usize,
    turno: AtomicUsize,
    quedan: AtomicUsize,
    para: AtomicBool,
    h: Mutex<Hallado>,
    avisa: Arc<dyn Fn() + Send + Sync>,
}
pub struct Busqueda {
    c: Arc<Comun>,
}
impl Drop for Busqueda {
    fn drop(&mut self) {
        self.c.para.store(true, Ordering::Relaxed);
    }
}

/// Cómo va: cuántas veces está, cuántas páginas se han mirado y si ha acabado.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Marcha {
    pub total: usize,
    pub miradas: usize,
    pub fin: bool,
}

impl Busqueda {
    /// `desde`, la página por la que se empieza; `avisa` se llama desde otros hilos cuando hay novedades.
    pub fn nueva(libro: Arc<Libro>, que: &str, desde: usize, avisa: Arc<dyn Fn() + Send + Sync>) -> Busqueda {
        let aguja = Aguja::nueva(que);
        let n = libro.paginas();
        let hilos = if aguja.vacia() { 0 } else { HILOS.min(n).min(std::thread::available_parallelism().map_or(1, |n| n.get())).max(1) };
        let c = Arc::new(Comun { libro, aguja, desde: desde.min(n - 1), turno: AtomicUsize::new(0), quedan: AtomicUsize::new(hilos), para: AtomicBool::new(false), h: Default::default(), avisa });
        for _ in 0..hilos {
            let c = c.clone();
            std::thread::spawn(move || c.trabaja());
        }
        Busqueda { c }
    }
    pub fn marcha(&self) -> Marcha {
        let h = self.c.h.lock().unwrap();
        Marcha { total: h.total, miradas: h.seguidas + h.sueltas.len(), fin: self.c.quedan.load(Ordering::Acquire) == 0 }
    }
    /// Las de una página: desde y hasta qué letra.
    pub fn en(&self, i: usize) -> Option<Arc<Vec<(u32, u32)>>> {
        self.c.h.lock().unwrap().v.get(&i).cloned()
    }
    /// La primera desde donde se empezó. Nada si aún no se sabe o no la hay.
    pub fn primera(&self) -> Option<Vez> {
        let h = self.c.h.lock().unwrap();
        let d = self.c.desde;
        let k = h.v.range(d..).next().or_else(|| h.v.iter().next()).map(|p| *p.0)?;
        // puede faltar por mirar alguna de antes
        let n = self.c.libro.paginas();
        ((k + n - d) % n < h.seguidas || self.c.quedan.load(Ordering::Acquire) == 0).then_some((k, 0))
    }
    /// La que va detrás de `v`, o delante; al llegar al final, vuelve a empezar.
    pub fn otra(&self, v: Vez, adelante: bool) -> Option<Vez> {
        let h = self.c.h.lock().unwrap();
        let aqui = h.v.get(&v.0).map_or(0, |x| x.len());
        if adelante {
            if v.1 + 1 < aqui {
                return Some((v.0, v.1 + 1));
            }
            return h.v.range(v.0 + 1..).next().or_else(|| h.v.iter().next()).map(|p| (*p.0, 0));
        }
        if v.1 > 0 && aqui > 0 {
            return Some((v.0, v.1.min(aqui) - 1));
        }
        h.v.range(..v.0).next_back().or_else(|| h.v.iter().next_back()).map(|p| (*p.0, p.1.len() - 1))
    }
    /// Las que se pueden enseñar en una lista, por orden: cuál es y su frase, partida en lo de antes, lo buscado y lo de después.
    pub fn lista(&self) -> Vec<(Vez, [String; 3])> {
        let h = self.c.h.lock().unwrap();
        h.frases.iter().flat_map(|(p, v)| v.iter().enumerate().map(|(k, f)| ((*p, k), f.clone()))).collect()
    }
    /// Qué número hace, contando desde el principio del documento.
    pub fn numero(&self, v: Vez) -> usize {
        self.c.h.lock().unwrap().v.range(..v.0).map(|p| p.1.len()).sum::<usize>() + v.1 + 1
    }
}

impl Comun {
    fn trabaja(&self) {
        let n = self.libro.paginas();
        loop {
            let k = self.turno.fetch_add(1, Ordering::Relaxed);
            if k >= n || self.para.load(Ordering::Relaxed) {
                break;
            }
            let i = (self.desde + k) % n;
            let t = self.libro.texto_de_paso(i);
            let v = t.busca(&self.aguja);
            let hay = !v.is_empty();
            let caben = if hay { FRASES.saturating_sub(self.h.lock().unwrap().frases_hay) } else { 0 };
            let frases: Vec<_> = v.iter().take(caben).map(|(a, b)| t.frase(*a as usize, *b as usize)).collect();
            let mut h = self.h.lock().unwrap();
            if hay && h.total < TOPE {
                h.total += v.len();
                h.frases_hay += frases.len();
                h.frases.insert(i, frases);
                h.v.insert(i, Arc::new(v));
            }
            h.sueltas.push(k);
            while let Some(j) = h.sueltas.iter().position(|x| *x == h.seguidas) {
                h.sueltas.swap_remove(j);
                h.seguidas += 1;
            }
            // sin agobiar
            let toca = h.ultimo_aviso.is_none_or(|t| t.elapsed() > Duration::from_millis(80));
            if toca {
                h.ultimo_aviso = Some(Instant::now());
            }
            drop(h);
            if toca && !self.para.load(Ordering::Relaxed) {
                (self.avisa)();
            }
        }
        if self.quedan.fetch_sub(1, Ordering::AcqRel) == 1 && !self.para.load(Ordering::Relaxed) {
            (self.avisa)();
        }
    }
}
