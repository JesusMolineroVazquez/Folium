//! Lo que llama la aplicación de Android (`Motor.kt`). Nada de esto toca la interfaz: se llama desde hilos de trabajo, y `dibuja`
//! escribe directamente en la memoria del bitmap, sin copias.
#![cfg(target_os = "android")]
#![allow(clippy::missing_safety_doc)]
mod jni;

use folium_core::render::Formato;
use folium_visor::libro::{Fallo, Libro};
use jni::*;
use std::os::fd::FromRawFd;
use std::sync::atomic::{AtomicBool, Ordering};

/// Lo que da `abre` cuando el documento pide una contraseña.
const PIDE_CLAVE: i64 = -1;
/// Lo que da cuando no se puede abrir de ninguna manera.
const NO_VALE: i64 = 0;

/// SAFETY de todo lo que sigue: `libro` es lo que dio `abre` y no se ha pasado a `cierra`; `senal`, lo que dio `senal`.
unsafe fn el<'a>(libro: i64) -> &'a Libro {
    &*(libro as *const Libro)
}

/// Abre un documento; se queda con `fd`.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_abre(e: Env, _: Obj, fd: i32, clave: Obj) -> i64 {
    let f = std::fs::File::from_raw_fd(fd);
    let clave = bytes(e, clave);
    let clave = String::from_utf8_lossy(&clave);
    match Libro::de_fichero(f, &clave) {
        Ok(l) => Box::into_raw(Box::new(l)) as i64,
        Err(Fallo::Clave) => PIDE_CLAVE,
        Err(Fallo::Otro(_)) => NO_VALE,
    }
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_cierra(_: Env, _: Obj, libro: i64) {
    drop(Box::from_raw(libro as *mut Libro));
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_paginas(_: Env, _: Obj, libro: i64) -> i32 {
    el(libro).paginas().min(i32::MAX as usize) as i32
}
/// Ancho y alto de una página, en puntos.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_medida(e: Env, _: Obj, libro: i64, pagina: i32) -> Obj {
    let (w, h) = el(libro).medidas(pagina.max(0) as usize);
    reales(e, &[w as f32, h as f32])
}
/// Los de todas, uno detrás de otro.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_medidas(e: Env, _: Obj, libro: i64, senal: i64) -> Obj {
    let s = &*(senal as *const AtomicBool);
    let v = el(libro).todas_las_medidas(|| !s.load(Ordering::Relaxed));
    let v: Vec<f32> = v.iter().flat_map(|m| [m.0, m.1]).collect();
    reales(e, &v)
}

/// Una señal para dejar a medias lo que se esté haciendo.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_senal(_: Env, _: Obj) -> i64 {
    Box::into_raw(Box::new(AtomicBool::new(false))) as i64
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_pon(_: Env, _: Obj, senal: i64, v: u8) {
    (*(senal as *const AtomicBool)).store(v != 0, Ordering::Relaxed);
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_suelta(_: Env, _: Obj, senal: i64) {
    drop(Box::from_raw(senal as *mut AtomicBool));
}

/// Dibuja en `bitmap` los `w`×`h` píxeles que empiezan en (x, y) de la página, que entera mediría `ancho`×`alto`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_dibuja(
    e: Env, _: Obj, libro: i64, senal: i64, bitmap: Obj, pagina: i32, ancho: f64, alto: f64, x: i64, y: i64, w: i32, h: i32,
) -> u8 {
    let (l, s) = (el(libro), &*(senal as *const AtomicBool));
    let mut d = Info::default();
    // solo bitmaps de 8 bits por canal
    if AndroidBitmap_getInfo(e, bitmap, &mut d) != 0 || d.formato != 1 {
        return 0;
    }
    let (w, h) = ((w.max(0) as u32).min(d.ancho) as usize, (h.max(0) as u32).min(d.alto) as usize);
    let mut p = std::ptr::null_mut();
    if w == 0 || h == 0 || AndroidBitmap_lockPixels(e, bitmap, &mut p) != 0 {
        return 0;
    }
    let paso = d.paso as usize;
    let sal = std::slice::from_raw_parts_mut(p as *mut u8, paso * (h - 1) + w * 4);
    for f in sal.chunks_mut(paso) {
        f[..w * 4].fill(255);
    }
    let m = l.medidas(pagina.max(0) as usize);
    // una página que no se entiende se queda en blanco, pero hecha
    l.dibuja(pagina.max(0) as usize, ancho / m.0, alto / m.1, x as f64, y as f64, w, h, sal, paso, Formato::Rgba, Some(s));
    AndroidBitmap_unlockPixels(e, bitmap);
    !s.load(Ordering::Relaxed) as u8
}
