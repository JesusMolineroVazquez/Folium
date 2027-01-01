//! Folium: motor de PDF propio, sin dependencias.
pub mod cache;
mod capas;
pub mod color;
pub mod crypt;
pub mod data;
pub mod doc;
pub mod filters;
pub mod font;
pub mod freno;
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

use freno::hilos;
pub mod vm;
mod cinta;
pub(crate) mod pool;
mod rapido;
