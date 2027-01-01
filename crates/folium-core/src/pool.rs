//! Hilos reutilizables con pila grande: evita crear y destruir hilos del sistema (y reservar su pila) en cada página o tesela.
use crate::freno::hilos;
use std::any::Any;
use std::cell::Cell;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

/// La pila de cada hilo: los objetos de un PDF pueden anidarse mucho. No ocupa memoria hasta que se usa.
const PILA: usize = if cfg!(target_pointer_width = "64") { 512 << 20 } else { 32 << 20 };

thread_local! {
    /// Este hilo ya corre con `PILA` bytes de pila.
    static CON_PILA: Cell<bool> = const { Cell::new(false) };
}

type FnCruda = fn(*const ());

struct Trabajo {
    f: FnCruda,
    datos: *const (),
}
// SAFETY: solo se envía mientras el hilo llamante bloquea esperando a que termine.
unsafe impl Send for Trabajo {}

struct Canal {
    trabajo: Option<Trabajo>,
    hecho: bool,
    panico: Option<Box<dyn Any + Send + 'static>>,
    cerrar: bool,
}

struct Hilo {
    m: Mutex<Canal>,
    cv: Condvar,
}

impl Hilo {
    /// Nada si el sistema no da para otro hilo.
    fn nuevo() -> Option<Arc<Hilo>> {
        let h = Arc::new(Hilo {
            m: Mutex::new(Canal { trabajo: None, hecho: false, panico: None, cerrar: false }),
            cv: Condvar::new(),
        });
        let h2 = h.clone();
        std::thread::Builder::new()
            .stack_size(PILA)
            .spawn(move || {
                CON_PILA.set(true);
                loop {
                    let t = {
                        let mut c = h2.m.lock().unwrap_or_else(|e| e.into_inner());
                        while c.trabajo.is_none() && !c.cerrar {
                            c = h2.cv.wait(c).unwrap_or_else(|e| e.into_inner());
                        }
                        if c.cerrar {
                            return;
                        }
                        c.trabajo.take().unwrap()
                    };
                    let r = catch_unwind(AssertUnwindSafe(|| (t.f)(t.datos)));
                    let mut c = h2.m.lock().unwrap_or_else(|e| e.into_inner());
                    c.panico = r.err();
                    c.hecho = true;
                    h2.cv.notify_one();
                }
            })
            .ok()?;
        Some(h)
    }
    fn lanza(&self, f: FnCruda, datos: *const ()) {
        let mut c = self.m.lock().unwrap_or_else(|e| e.into_inner());
        c.hecho = false;
        c.panico = None;
        c.trabajo = Some(Trabajo { f, datos });
        self.cv.notify_one();
    }
    fn espera(&self) -> Option<Box<dyn Any + Send + 'static>> {
        let mut c = self.m.lock().unwrap_or_else(|e| e.into_inner());
        while !c.hecho {
            c = self.cv.wait(c).unwrap_or_else(|e| e.into_inner());
        }
        c.panico.take()
    }
}

fn libres() -> &'static Mutex<Vec<Arc<Hilo>>> {
    static L: OnceLock<Mutex<Vec<Arc<Hilo>>>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(Vec::new()))
}

fn toma() -> Arc<Hilo> {
    if let Some(h) = libres().lock().unwrap_or_else(|e| e.into_inner()).pop() {
        return h;
    }
    Hilo::nuevo().expect("no hay memoria para otro hilo")
}

fn devuelve(h: Arc<Hilo>) {
    let tope = hilos().saturating_add(4);
    let mut l = libres().lock().unwrap_or_else(|e| e.into_inner());
    if l.len() < tope {
        l.push(h);
    } else {
        let mut c = h.m.lock().unwrap_or_else(|e| e.into_inner());
        c.cerrar = true;
        h.cv.notify_one();
    }
}

/// Ejecuta `f` en un hilo con `PILA` bytes de pila, reutilizando uno libre si lo hay.
pub fn con_pila<F: FnOnce() -> T + Send, T: Send>(f: F) -> T {
    if CON_PILA.get() {
        return f();
    }
    struct Caja<F, T> {
        f: Option<F>,
        r: Option<T>,
    }
    fn llama<F: FnOnce() -> T, T>(p: *const ()) {
        // SAFETY: `p` apunta a `Caja` en la pila del llamante, que espera hasta `hecho == true`.
        let c = unsafe { &mut *(p as *mut Caja<F, T>) };
        if let Some(f) = c.f.take() {
            c.r = Some(f());
        }
    }
    let mut caja = Caja { f: Some(f), r: None };
    let h = toma();
    h.lanza(llama::<F, T>, (&mut caja as *mut Caja<F, T>).cast());
    let panico = h.espera();
    devuelve(h);
    if let Some(e) = panico {
        resume_unwind(e);
    }
    caja.r.unwrap()
}

/// Ejecuta `f` a la vez en `n` hilos con pila grande y espera a que acaben todos.
pub fn en_paralelo<F: Fn() + Sync>(n: usize, f: &F) {
    if n <= 1 {
        if CON_PILA.get() {
            f();
        } else {
            con_pila(|| f());
        }
        return;
    }
    fn llama<F: Fn() + Sync>(p: *const ()) {
        // SAFETY: `p` apunta a `f` mientras el llamante espera a todos los hilos.
        let f = unsafe { &*(p as *const F) };
        f();
    }
    let aqui = CON_PILA.get();
    let otros = if aqui { n - 1 } else { n };
    let mut hs: Vec<Arc<Hilo>> = {
        let mut l = libres().lock().unwrap_or_else(|e| e.into_inner());
        let hay = l.len().min(otros);
        let de = l.len() - hay;
        l.drain(de..).collect()
    };
    // si no se puede crear alguno, el trabajo se reparte entre los que haya
    while hs.len() < otros {
        let Some(h) = Hilo::nuevo() else { break };
        hs.push(h);
    }
    if hs.is_empty() && !aqui {
        panic!("no hay memoria para otro hilo");
    }
    let ptr = (f as *const F).cast();
    for h in &hs {
        h.lanza(llama::<F>, ptr);
    }
    let mut panico = if aqui { catch_unwind(AssertUnwindSafe(f)).err() } else { None };
    for h in hs {
        if let Some(e) = h.espera() {
            if panico.is_none() {
                panico = Some(e);
            }
        }
        devuelve(h);
    }
    if let Some(e) = panico {
        resume_unwind(e);
    }
}

/// Hace `f` con cada uno de los trozos, entre `n` hilos contando este: cada uno coge el siguiente según acaba. Los que se crean son
/// de pila corriente, que no es para recorrer objetos sino muestras.
pub fn reparte<T: Send, F: Fn(T) + Sync>(n: usize, trozos: Vec<T>, f: F) {
    let n = n.min(trozos.len());
    let cola = Mutex::new(trozos.into_iter());
    let trabaja = || {
        loop {
            let Some(t) = cola.lock().unwrap_or_else(|e| e.into_inner()).next() else { return };
            f(t);
        }
    };
    std::thread::scope(|s| {
        for _ in 1..n {
            // si no se puede crear, el trabajo se reparte entre los que haya
            if std::thread::Builder::new().spawn_scoped(s, trabaja).is_err() {
                break;
            }
        }
        trabaja();
    });
}
