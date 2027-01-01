//! Lo que se puede gastar. En un ordenador, lo que haga falta. En un teléfono no: quien usa el motor dice cuántos hilos, cuánto
//! detalle y cuánta memoria, y al llegar al tope lo que se esté haciendo se deja como esté en vez de tumbar el aparato.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

static HILOS: AtomicUsize = AtomicUsize::new(0);
static PUNTOS: AtomicUsize = AtomicUsize::new(140_000_000);
static MEMORIA: AtomicUsize = AtomicUsize::new(usize::MAX);
static USADA: AtomicUsize = AtomicUsize::new(0);
static REPASA: AtomicBool = AtomicBool::new(true);
static LLENA: AtomicBool = AtomicBool::new(false);
static MEDIADA: AtomicBool = AtomicBool::new(false);

/// `puntos`: los que se está dispuesto a calcular en cada dibujo cuando un grupo lleva mucho más detalle que píxeles tiene.
/// `memoria`, en bytes, solo se vigila si el programa usa [`Contador`].
pub fn limita(hilos: usize, puntos: usize, memoria: usize) {
    HILOS.store(hilos.max(1), Relaxed);
    PUNTOS.store(puntos, Relaxed);
    MEMORIA.store(memoria, Relaxed);
}
/// Las marañas de líneas se dibujan otra vez con varios puntos por píxel. Solo se nota comparando píxel a píxel, y en un plano se
/// lleva más de la mitad del tiempo: donde alguien está esperando, mejor sin ello.
pub fn sin_repaso() {
    REPASA.store(false, Relaxed);
}
pub(crate) fn repasa() -> bool {
    REPASA.load(Relaxed)
}
/// Hilos con los que se trabaja.
pub fn hilos() -> usize {
    match HILOS.load(Relaxed) {
        0 => {
            let n = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16);
            HILOS.store(n, Relaxed);
            n
        }
        n => n,
    }
}
pub(crate) fn puntos() -> f64 {
    PUNTOS.load(Relaxed) as f64
}
/// Se ha gastado más de la mitad de la memoria: no se lee más, que hay que dejar para dibujar lo leído.
pub fn mediada() -> bool {
    MEDIADA.load(Relaxed)
}
fn encendida(c: Option<&AtomicBool>) -> bool {
    c.is_some_and(|c| c.load(Relaxed))
}
/// ¿Hay que dejar de leer la página?
#[inline]
pub fn para_de_leer(cancela: Option<&AtomicBool>) -> bool {
    mediada() || encendida(cancela)
}
/// ¿Y de dibujarla?
#[inline]
pub fn para(cancela: Option<&AtomicBool>) -> bool {
    LLENA.load(Relaxed) || encendida(cancela)
}

/// El repartidor de memoria del sistema, contando lo que da. Lo pequeño no se cuenta: lo que llena la memoria son las listas de
/// millones de cosas y las imágenes.
pub struct Contador;
const PEQUENO: usize = 4096;
fn suma(n: usize) {
    if n >= PEQUENO {
        let (q, tope) = (USADA.fetch_add(n, Relaxed) + n, MEMORIA.load(Relaxed));
        if q > tope / 2 {
            MEDIADA.store(true, Relaxed);
            if q > tope {
                LLENA.store(true, Relaxed);
            }
        }
    }
}
fn resta(n: usize) {
    if n >= PEQUENO {
        let q = USADA.fetch_sub(n, Relaxed) - n;
        // con un poco de margen, para no estar entrando y saliendo
        if mediada() {
            let tope = MEMORIA.load(Relaxed) / 8;
            LLENA.fetch_and(q > 7 * tope, Relaxed);
            MEDIADA.fetch_and(q > 3 * tope, Relaxed);
        }
    }
}
// SAFETY: todo lo hace el del sistema; aquí solo se cuenta
unsafe impl GlobalAlloc for Contador {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        suma(l.size());
        System.alloc(l)
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        suma(l.size());
        System.alloc_zeroed(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        resta(l.size());
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        suma(n);
        resta(l.size());
        System.realloc(p, l, n)
    }
}
