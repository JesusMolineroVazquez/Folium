//! Folium para Windows: una ventana nativa sobre el motor propio.
#![cfg_attr(not(test), windows_subsystem = "windows")]

#[cfg(windows)]
mod api;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod barra;
#[cfg(windows)]
mod lienzo;
#[cfg(windows)]
mod ordenes;
#[cfg(windows)]
mod portapapeles;
#[cfg(windows)]
mod pregunta;
#[cfg(windows)]
mod recientes;
#[cfg(windows)]
mod ventana;

#[cfg(windows)]
fn main() {
    ventana::arranca();
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Esta aplicación es para Windows.");
}
