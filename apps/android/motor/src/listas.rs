//! Las listas del panel: lo puesto en el documento, las capas y lo que se ha encontrado al buscar. Una cosa por línea.
use crate::encima::{numero, plano};
use crate::jni::*;
use crate::{el, la, sin_prisa};
use folium_visor::libro::Libro;
use folium_visor::notas::Notas;
use std::fmt::Write;
use std::sync::Arc;

/// Empieza a leer en segundo plano todo lo que hay puesto. Hay que devolverlo con `sueltaNotas`.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_notas(_: Env, _: Obj, libro: i64) -> i64 {
    Arc::increment_strong_count(libro as *const Libro);
    let l = Arc::from_raw(libro as *const Libro);
    sin_prisa(|| Notas::nuevas(l, Arc::new(|| {}))).map_or(0, |n| Box::into_raw(Box::new(n)) as i64)
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_sueltaNotas(_: Env, _: Obj, notas: i64) {
    drop(Box::from_raw(notas as *mut Notas));
}
/// ¿Están ya todas?
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_estanNotas(_: Env, _: Obj, notas: i64) -> u8 {
    (*(notas as *const Notas)).fin() as u8
}
/// Lo leído hasta ahora, con lo que haya cambiado ya puesto al día: página, cuál es, qué es, color o -1, lo que ocupa, quién y qué dice.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_filasNotas(e: Env, _: Obj, notas: i64) -> Obj {
    let n = &*(notas as *const Notas);
    n.al_dia();
    let mut t = String::new();
    for f in n.filas() {
        let c = f.caja;
        let color = f.color.map_or(-1, |[r, g, b]| i32::from_be_bytes([0, r, g, b]));
        let _ = writeln!(t, "{}\t{}\t{}\t{color}\t{}\t{}\t{}\t{}\t{}\t{}", f.pagina, f.id, numero(f.clase), c[0], c[1], c[2], c[3], plano(&f.autor), plano(&f.texto));
    }
    texto(e, &t)
}

/// Lo que suman las medidas leídas: lo largo de unas y lo que encierran otras, separados por un tabulador. Vacío lo que no haya.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_totalesNotas(e: Env, _: Obj, notas: i64) -> Obj {
    let v = (*(notas as *const Notas)).filas();
    let [a, b] = folium_core::anota::totales(v.iter().filter_map(|f| Some((f.clase, f.mide.as_ref()?)))).map(Option::unwrap_or_default);
    texto(e, &format!("{a}\t{b}"))
}

/// Las capas: su número, o cero si es un título, cuánto va metida, si se ve, si no deja tocarla y cómo se llama.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_capas(e: Env, _: Obj, libro: i64) -> Obj {
    let mut t = String::new();
    for c in el(libro).capas() {
        let _ = writeln!(t, "{}\t{}\t{}\t{}\t{}", c.id, c.nivel, c.puesta as u8, c.fija as u8, plano(&c.nombre));
    }
    texto(e, &t)
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_ponCapa(_: Env, _: Obj, libro: i64, capa: i32, puesta: u8) -> u8 {
    el(libro).pon_capa(capa as u32, puesta != 0) as u8
}

/// Lo encontrado: la página, cuál de ella es, y su frase partida en lo de antes, lo buscado y lo de después.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_resultados(e: Env, _: Obj, busqueda: i64) -> Obj {
    let mut t = String::new();
    for ((p, k), [a, b, c]) in la(busqueda).lista() {
        let _ = writeln!(t, "{p}\t{k}\t{}\t{}\t{}", plano(&a), plano(&b), plano(&c));
    }
    texto(e, &t)
}
