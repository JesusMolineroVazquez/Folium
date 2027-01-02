//! La lista de notas, subrayados y demás cosas puestas en el documento, para ir de una a otra.
use crate::libro::{a_salvo, Libro};
use folium_core::anota::{anotaciones, Clase, Escala};
use folium_core::hoja::con_pila;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Una de las cosas puestas.
#[derive(Clone, Debug, PartialEq)]
pub struct Fila {
    pub pagina: usize,
    pub id: u64,
    pub clase: Clase,
    /// Lo que dice o, si no dice nada, lo que hay escrito debajo.
    pub texto: String,
    pub autor: String,
    pub color: Option<[u8; 3]>,
    pub caja: [f32; 4],
    /// Si es una medida, cuánto es y a qué escala.
    pub mide: Option<(f64, Escala)>,
}
/// Lo que se lee de cada una, en letras.
const LARGO: usize = 300;
/// Con más que estas no hay quien se aclare.
const TOPE: usize = 20_000;

impl Libro {
    /// Las de una página, de arriba abajo.
    pub fn puestas(&self, i: usize) -> Vec<Fila> {
        let v = a_salvo(|| con_pila(|| anotaciones(&self.doc, i))).unwrap_or_default();
        let mut texto = None;
        let mut v: Vec<Fila> = v
            .into_iter()
            .map(|a| {
                let mut dice = a.texto.trim().to_string();
                if dice.is_empty() && !a.trozos.is_empty() {
                    dice = texto.get_or_insert_with(|| self.texto_de_paso(i)).bajo(&a.trozos);
                }
                Fila { pagina: i, id: a.id, clase: a.clase, texto: dice.chars().take(LARGO).collect(), autor: a.autor, color: a.color, caja: a.caja, mide: a.mide }
            })
            .collect();
        v.sort_by(|a, b| (a.caja[1], a.caja[0]).partial_cmp(&(b.caja[1], b.caja[0])).unwrap_or(std::cmp::Ordering::Equal));
        v
    }
}

#[derive(Default)]
struct Leidas {
    v: BTreeMap<usize, Vec<Fila>>,
    total: usize,
    /// En qué versión estaba cada página que había cambiado, y cuántas veces lo habían hecho todas.
    una: HashMap<usize, u32>,
    todas: u32,
}
struct Comun {
    libro: Arc<Libro>,
    l: Mutex<Leidas>,
    para: AtomicBool,
    fin: AtomicBool,
}
/// La lista, que se va leyendo en otro hilo.
pub struct Notas(Arc<Comun>);
impl Drop for Notas {
    fn drop(&mut self) {
        self.0.para.store(true, Ordering::Relaxed);
    }
}
impl Notas {
    /// `avisa` se llama desde otro hilo cuando hay más.
    pub fn nuevas(libro: Arc<Libro>, avisa: Arc<dyn Fn() + Send + Sync>) -> Notas {
        let (una, todas) = libro.cambiadas();
        let c = Arc::new(Comun { libro, l: Mutex::new(Leidas { una, todas, ..Default::default() }), para: AtomicBool::new(false), fin: AtomicBool::new(false) });
        let d = c.clone();
        std::thread::spawn(move || {
            let mut aviso = Instant::now();
            for i in 0..d.libro.paginas() {
                if d.para.load(Ordering::Relaxed) || d.l.lock().unwrap().total >= TOPE {
                    break;
                }
                let f = d.libro.puestas(i);
                if !f.is_empty() {
                    let mut l = d.l.lock().unwrap();
                    // puede que haya cambiado y ya se haya vuelto a leer
                    if let std::collections::btree_map::Entry::Vacant(h) = l.v.entry(i) {
                        l.total += h.insert(f).len();
                    }
                }
                if aviso.elapsed() > Duration::from_millis(150) {
                    aviso = Instant::now();
                    avisa();
                }
            }
            d.fin.store(true, Ordering::Release);
            if !d.para.load(Ordering::Relaxed) {
                avisa();
            }
        });
        Notas(c)
    }
    /// ¿Están ya todas?
    pub fn fin(&self) -> bool {
        self.0.fin.load(Ordering::Acquire)
    }
    /// Lee otra vez las páginas que hayan cambiado. Falso si no ha cambiado nada.
    pub fn al_dia(&self) -> bool {
        let (una, todas) = self.0.libro.cambiadas();
        let paginas: Vec<usize> = {
            let mut l = self.0.l.lock().unwrap();
            let mut v: Vec<usize> = una.iter().filter(|(p, n)| l.una.get(p) != Some(n)).map(|p| *p.0).collect();
            if l.todas != todas {
                v.extend(l.v.keys());
            }
            (l.una, l.todas) = (una, todas);
            v
        };
        for p in &paginas {
            let f = self.0.libro.puestas(*p);
            let mut l = self.0.l.lock().unwrap();
            l.total += f.len();
            l.total -= l.v.insert(*p, f).map_or(0, |v| v.len());
        }
        !paginas.is_empty()
    }
    pub fn filas(&self) -> Vec<Fila> {
        self.0.l.lock().unwrap().v.values().flatten().cloned().collect()
    }
}
