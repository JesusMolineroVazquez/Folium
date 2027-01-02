//! Folium: motor de PDF propio, sin dependencias.
//!
//! Lo que usan las aplicaciones es solo lo público: se abre un [`doc::Doc`], se saca una [`hoja::Hoja`] o su [`texto`], y con
//! [`freno`] se dice cuánto se puede gastar. Lo demás es de puertas adentro y puede cambiar. El orden de abajo es el de las capas:
//! cada una usa las anteriores. En ESTRUCTURA.md está el recorrido entero.

// lo que no sabe nada de PDF
pub mod data;
pub mod freno;
mod geom;
mod path;
mod pool;
mod procesador;
mod rapido;
mod raster;

// el fichero: objetos, cifrado, filtros y páginas
mod crypt;
pub mod doc;
mod filters;
mod obj;

// lo que se usa para pintar
mod cache;
pub mod capas;
mod color;
mod font;
mod function;
mod image;
mod ps;
mod shading;
mod vm;

// del contenido de una página a una lista, y de la lista a píxeles o a letras
mod cinta;
mod interp;
mod lista;
mod noche;
mod render;
pub mod texto;

pub mod hoja;
pub mod enganche;

// cambiar el documento: lo que se añade al fichero, las anotaciones, los formularios y las firmas
pub mod anota;
pub mod escribe;
pub mod firma;
pub mod formulario;

// hacer un documento nuevo con páginas de otros y con fotos
pub mod monta;

// a dónde se puede ir: el índice y los enlaces
pub mod indice;
