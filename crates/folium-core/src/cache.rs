//! Lo que se guarda con el documento para no hacerlo dos veces.
use crate::color::Cs;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Caches {
    /// Con la marca de `color::marca`: el mismo espacio puede salir distinto con otros espacios por defecto.
    pub cs: Mutex<HashMap<(u32, u64), Option<Arc<Cs>>>>,
    pub fuentes: Mutex<HashMap<u32, Arc<crate::font::Fuente>>>,
    pub imagenes: Mutex<HashMap<(u32, u64), Arc<crate::image::Imagen>>>,
}
