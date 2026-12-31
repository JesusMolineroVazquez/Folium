//! Folium: motor de PDF propio, sin dependencias.
pub mod cache;
pub mod color;
pub mod crypt;
pub mod data;
pub mod doc;
pub mod filters;
pub mod font;
pub mod function;
pub mod geom;
pub mod hoja;
pub mod image;
pub mod interp;
pub mod lista;
pub mod obj;
pub mod path;
pub mod ps;
pub mod raster;
pub mod render;
pub mod shading;
pub mod texto;

/// Hilos con los que se trabaja.
pub fn hilos() -> usize {
    static N: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *N.get_or_init(|| std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 16))
}
pub mod vm;
mod cinta;
mod rapido;
