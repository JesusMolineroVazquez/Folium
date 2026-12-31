//! Lo que se guarda con el documento para no hacerlo dos veces.
use crate::color::Cs;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct Caches {
    pub cs: Mutex<HashMap<u32, Option<Arc<Cs>>>>,
    pub fuentes: Mutex<HashMap<u32, Arc<crate::font::Fuente>>>,
    pub imagenes: Mutex<HashMap<u32, Arc<crate::image::Imagen>>>,
}
