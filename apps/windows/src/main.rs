//! Folium para Windows: una ventana nativa sobre el motor propio.
#![cfg_attr(not(test), windows_subsystem = "windows")]

#[cfg(windows)]
mod anotar;
#[cfg(windows)]
mod api;
#[cfg(windows)]
mod app;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod apuntes;
#[cfg(windows)]
mod campos;
#[cfg(windows)]
mod certificado;
#[cfg(windows)]
mod compartir;
#[cfg(windows)]
mod fotos;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod idioma;
#[cfg(windows)]
mod imprime;
#[cfg(windows)]
mod instala;
#[cfg(windows)]
mod mano;
#[cfg(windows)]
mod medir;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod mesa;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod orden;
#[cfg(windows)]
mod ordenes;
#[cfg(windows)]
mod organiza;
#[cfg(windows)]
mod pestanas;
#[cfg(windows)]
mod portapapeles;
#[cfg(windows)]
mod pregunta;
#[cfg(any(windows, test))]
#[cfg_attr(not(windows), allow(dead_code))]
mod recientes;
#[cfg(any(windows, test))]
mod ui;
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
