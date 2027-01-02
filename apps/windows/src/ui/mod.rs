//! Lo que se ve: colores, letras, iconos, barras y paneles. Nada de aquí abre, cambia ni guarda un documento: pregunta a `app` cómo está
//! todo, lo pinta, y cuando se toca algo llama a `ordenes::orden` con su número.
//!
//! Para cambiar el aspecto basta con esta carpeta: los colores y las medidas están en `tema`, los dibujos en `iconos`, y qué herramientas
//! hay, cómo se llaman, dónde salen y con qué tecla, en `catalogo`.

#[cfg(windows)]
pub mod barra;
#[cfg(windows)]
pub mod buscador;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod catalogo;
#[cfg(windows)]
pub mod cinta;
#[cfg(windows)]
pub mod flotante;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod iconos;
#[cfg(windows)]
pub mod inicio;
#[cfg(windows)]
pub mod lateral;
#[cfg(windows)]
pub mod lienzo;
#[cfg(windows)]
pub mod panel;
#[cfg(windows)]
pub mod pintor;
#[cfg_attr(not(windows), allow(dead_code))]
pub mod tema;
