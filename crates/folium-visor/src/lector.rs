//! Lee en segundo plano las letras, los enlaces y lo que hay encima de las páginas que se ven, para que el ratón no tenga que esperar.
use crate::libro::Libro;
use std::sync::{Arc, Condvar, Mutex};

#[derive(Default)]
struct Estado {
    pedidos: Vec<usize>,
    /// Lo ya leído de lo que se pidió, aunque no haya cabido en la memoria.
    leidos: Vec<(usize, u32)>,
    fin: bool,
}
pub struct Lector {
    e: Arc<(Mutex<Estado>, Condvar)>,
    libro: Arc<Libro>,
}
impl Lector {
    pub fn nuevo(libro: Arc<Libro>, avisa: Arc<dyn Fn() + Send + Sync>) -> Lector {
        let e: Arc<(Mutex<Estado>, Condvar)> = Default::default();
        let (f, l) = (e.clone(), libro.clone());
        std::thread::spawn(move || loop {
            let i = {
                let mut e = f.1.wait_while(f.0.lock().unwrap(), |e| e.pedidos.is_empty() && !e.fin).unwrap();
                if e.fin {
                    return;
                }
                e.pedidos.remove(0)
            };
            let version = l.version(i);
            l.enlaces(i);
            l.encima(i);
            l.texto(i);
            f.0.lock().unwrap().leidos.push((i, version));
            avisa();
        });
        Lector { e, libro }
    }
    /// Cambia las páginas que hay que leer.
    pub fn pide(&self, v: impl Iterator<Item = usize>) {
        let v: Vec<usize> = v.collect();
        let mut e = self.e.0.lock().unwrap();
        // si ha cambiado, hay que leerla otra vez
        let v: Vec<(usize, u32)> = v.into_iter().map(|i| (i, self.libro.version(i))).collect();
        e.leidos.retain(|i| v.contains(i));
        let l = &self.libro;
        let faltan = v.into_iter().filter(|x| !e.leidos.contains(x) && (l.enlaces_hechos(x.0).is_none() || l.texto_hecho(x.0).is_none() || l.encima_hecho(x.0).is_none())).map(|x| x.0).collect();
        e.pedidos = faltan;
        self.e.1.notify_one();
    }
}
impl Drop for Lector {
    fn drop(&mut self) {
        self.e.0.lock().unwrap().fin = true;
        self.e.1.notify_one();
    }
}
