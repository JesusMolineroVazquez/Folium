//! Hacer un fichero nuevo con páginas de los documentos abiertos.
use crate::guardar::{aparte, Pega};
use crate::libro::{a_salvo, Libro};
use folium_core::monta::{monta, Pieza};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::Arc;

/// Una página, con los cuartos de vuelta que se le dan de más hacia la derecha.
#[derive(Clone)]
pub struct Suelta {
    pub libro: Arc<Libro>,
    pub pagina: usize,
    pub giro: u8,
}

/// Las escribe en `f`, en ese orden. `sigue` dice cuántas van, y si hay que dejarlo.
pub fn escribe(v: &[Suelta], f: &mut (impl Write + Send), sigue: &(dyn Fn(usize) -> bool + Sync)) -> Result<(), Pega> {
    let piezas: Vec<Pieza> = v.iter().map(|s| Pieza::Pagina { doc: s.libro.doc(), pagina: s.pagina, giro: s.giro }).collect();
    let mut f = BufWriter::with_capacity(1 << 20, f);
    Ok(a_salvo(|| monta(&piezas, &mut f, sigue)).ok_or(Pega::Motor)??)
}
/// Las escribe en `ruta`. Primero aparte: si no se puede, lo que hubiera ahí sigue.
pub fn escribe_en(v: &[Suelta], ruta: &Path, sigue: &(dyn Fn(usize) -> bool + Sync)) -> Result<(), Pega> {
    aparte(ruta, |f| escribe(v, f, sigue))
}
/// Lo que no pasa al fichero nuevo: las firmas digitales y la contraseña.
pub fn se_pierde(v: &[Suelta]) -> (bool, bool) {
    let mut vistos: Vec<&Arc<Libro>> = vec![];
    for s in v {
        if !vistos.iter().any(|l| Arc::ptr_eq(l, &s.libro)) {
            vistos.push(&s.libro);
        }
    }
    (vistos.iter().any(|l| l.firmado()), vistos.iter().any(|l| l.doc().esta_cifrado()))
}
