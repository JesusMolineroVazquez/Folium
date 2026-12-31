//! Lo que llama la aplicación de Android (`Motor.kt`). Lo que puede tardar se llama desde hilos de trabajo, y `dibuja` escribe
//! directamente en la memoria del bitmap, sin copias.
#![cfg(target_os = "android")]
#![allow(clippy::missing_safety_doc)]
mod jni;

use folium_core::freno::{self, Contador};
use folium_core::render::Formato;
use folium_core::texto::Texto;
use folium_visor::busca::{Busqueda, Vez};
use folium_visor::libro::{Fallo, Libro};
use jni::*;
use std::os::fd::FromRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[global_allocator]
static MEMORIA: Contador = Contador;

/// Lo que se está dispuesto a calcular en una tesela con muchísimo detalle: unos pocos puntos por píxel.
const PUNTOS: usize = 12_000_000;

/// Qué se puede gastar en este teléfono: siempre quedan núcleos libres para lo demás.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_limita(_: Env, _: Obj, memoria: i64) {
    let n = std::thread::available_parallelism().map_or(2, |n| n.get());
    freno::limita((n / 2).clamp(1, 4), PUNTOS, memoria.max(0) as usize);
}
/// Suelta lo que solo se guarda para ir más deprisa.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_aligera(_: Env, _: Obj, libro: i64) {
    el(libro).aligera();
}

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
        Ok(l) => Arc::into_raw(Arc::new(l)) as i64,
        Err(Fallo::Clave) => PIDE_CLAVE,
        Err(Fallo::Otro(_)) => NO_VALE,
    }
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_cierra(_: Env, _: Obj, libro: i64) {
    drop(Arc::from_raw(libro as *const Libro));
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
    e: Env, _: Obj, libro: i64, senal: i64, leyendo: i64, bitmap: Obj, pagina: i32, ancho: f64, alto: f64, x: i64, y: i64, w: i32, h: i32,
) -> u8 {
    let (l, s, le) = (el(libro), &*(senal as *const AtomicBool), &*(leyendo as *const AtomicBool));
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
    l.dibuja(pagina.max(0) as usize, ancho / m.0, alto / m.1, x as f64, y as f64, w, h, sal, paso, Formato::Rgba, Some(s), Some(le));
    AndroidBitmap_unlockPixels(e, bitmap);
    !(s.load(Ordering::Relaxed) || le.load(Ordering::Relaxed)) as u8
}

// ---- las letras ----

/// Las letras de una página. Hay que devolverlas con `sueltaLetras`; mientras tanto valen aunque se cierre el documento.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_letras(_: Env, _: Obj, libro: i64, pagina: i32) -> i64 {
    Arc::into_raw(el(libro).texto(pagina.max(0) as usize)) as i64
}
unsafe fn las<'a>(letras: i64) -> &'a Texto {
    &*(letras as *const Texto)
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_sueltaLetras(_: Env, _: Obj, letras: i64) {
    drop(Arc::from_raw(letras as *const Texto));
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_cuantas(_: Env, _: Obj, letras: i64) -> i32 {
    las(letras).largo() as i32
}
/// La letra que hay en un punto de la página, o -1.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_letraEn(_: Env, _: Obj, letras: i64, x: f32, y: f32, holgura: f32) -> i32 {
    las(letras).letra_en(x as f64, y as f64, holgura as f64).map_or(-1, |k| k as i32)
}
/// Cuántas letras quedan antes de un punto.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_huecoEn(_: Env, _: Obj, letras: i64, x: f32, y: f32) -> i32 {
    las(letras).hueco_en(x as f64, y as f64) as i32
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_palabra(e: Env, _: Obj, letras: i64, k: i32) -> Obj {
    let (a, b) = las(letras).palabra_cerca(k.max(0) as usize);
    enteros(e, &[a as i32, b as i32])
}
/// Lo que ocupan las letras de `a` a `b`: ocho números por cuadrilátero.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_cajas(e: Env, _: Obj, letras: i64, a: i32, b: i32) -> Obj {
    reales(e, las(letras).cajas(a.max(0) as usize, b.max(0) as usize).as_flattened())
}
/// Dónde empieza, o acaba, lo que va de `a` a `b`; vacío si no hay nada.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_punta(e: Env, _: Obj, letras: i64, a: i32, b: i32, fin: u8) -> Obj {
    let p = las(letras).punta(a.max(0) as usize, b.max(0) as usize, fin != 0);
    reales(e, p.as_ref().map_or(&[][..], |p| p))
}
/// Lo escrito entre dos sitios, en UTF-8 y hasta unos `tope` bytes.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_escrito(
    e: Env, _: Obj, libro: i64, senal: i64, p0: i32, a: i32, p1: i32, b: i32, tope: i32,
) -> Obj {
    let para = &*(senal as *const AtomicBool);
    let s = |p: i32, k: i32| (p.max(0) as usize, k.max(0) as usize);
    texto(e, &el(libro).escrito(s(p0, a), s(p1, b), tope.max(0) as usize, || !para.load(Ordering::Relaxed)))
}

// ---- buscar ----

extern "C" {
    fn setpriority(que: i32, quien: u32, prisa: i32) -> i32;
}

/// Empieza a buscar en segundo plano desde una página. Hay que devolverlo con `dejaDeBuscar`.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_busca(e: Env, _: Obj, libro: i64, que: Obj, desde: i32) -> i64 {
    let que = bytes(e, que);
    Arc::increment_strong_count(libro as *const Libro);
    let l = Arc::from_raw(libro as *const Libro);
    // los hilos heredan la prisa de quien los crea, y la interfaz tiene más que nadie
    let b = std::thread::scope(|s| {
        s.spawn(|| {
            setpriority(0, 0, 5);
            Busqueda::nueva(l, &String::from_utf8_lossy(&que), desde.max(0) as usize, Arc::new(|| {}))
        })
        .join()
    });
    b.map_or(0, |b| Box::into_raw(Box::new(b)) as i64)
}
unsafe fn la<'a>(busqueda: i64) -> &'a Busqueda {
    &*(busqueda as *const Busqueda)
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_dejaDeBuscar(_: Env, _: Obj, busqueda: i64) {
    drop(Box::from_raw(busqueda as *mut Busqueda));
}
/// Cuántas van y si ya ha acabado.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_marcha(e: Env, _: Obj, busqueda: i64) -> Obj {
    let m = la(busqueda).marcha();
    enteros(e, &[m.total as i32, m.fin as i32])
}
/// La página, cuál de ella es y qué número hace en todo el documento; vacío si no la hay.
unsafe fn vez(e: Env, busqueda: i64, v: Option<Vez>) -> Obj {
    let v = v.map(|v| [v.0 as i32, v.1 as i32, la(busqueda).numero(v) as i32]);
    enteros(e, v.as_ref().map_or(&[][..], |v| v))
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_primera(e: Env, _: Obj, busqueda: i64) -> Obj {
    vez(e, busqueda, la(busqueda).primera())
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_otra(e: Env, _: Obj, busqueda: i64, pagina: i32, k: i32, adelante: u8) -> Obj {
    vez(e, busqueda, la(busqueda).otra((pagina.max(0) as usize, k.max(0) as usize), adelante != 0))
}
/// Las de una página: desde y hasta qué letra va cada una.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_halladas(e: Env, _: Obj, busqueda: i64, pagina: i32) -> Obj {
    let v: Vec<i32> = la(busqueda).en(pagina.max(0) as usize).iter().flat_map(|v| v.iter().flat_map(|x| [x.0 as i32, x.1 as i32])).collect();
    enteros(e, &v)
}
