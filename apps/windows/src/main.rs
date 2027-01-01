//! Folium para Windows: una ventana nativa sobre el motor propio.
#![cfg_attr(not(test), windows_subsystem = "windows")]

#[cfg(windows)]
mod api;
#[cfg(windows)]
mod app;
#[cfg(windows)]
mod barra;
#[cfg(windows)]
mod inicio;
#[cfg(windows)]
mod lienzo;
#[cfg(windows)]
mod ordenes;
#[cfg(windows)]
mod panel;
#[cfg(windows)]
mod portapapeles;
#[cfg(windows)]
mod pregunta;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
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
