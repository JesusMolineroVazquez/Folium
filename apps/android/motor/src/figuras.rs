//! Escribir encima de una página, las figuras y las medidas.
use crate::el;
use crate::encima::{cambia, clase, color, escrito};
use crate::jni::*;
use folium_core::anota::{self, Escala, Estilo, Punto};
use folium_visor::encima::endereza;

unsafe fn puntos(e: Env, v: Obj) -> Vec<Punto> {
    lee_reales(e, v).as_chunks::<2>().0.to_vec()
}

/// La primera letra que no se puede escribir, o cero si se puede todo.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_sinLetra(e: Env, _: Obj, que: Obj) -> i32 {
    anota::sin_letra(&escrito(e, que)).map_or(0, |c| c as i32)
}
/// Escribe algo que empieza en ese punto.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_ponTexto(e: Env, _: Obj, libro: i64, pagina: i32, x: f32, y: f32, que: Obj, tinta: i32, letra: f32) -> i64 {
    let (t, s) = (escrito(e, que), Estilo { color: color(tinta), grosor: letra, ..Default::default() });
    cambia(libro, |d| anota::pon_texto(d, pagina.max(0) as usize, x, y, &t, &s))
}
/// Le cambia el color a algo ya puesto.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_pinta(_: Env, _: Obj, libro: i64, pagina: i32, id: i64, tinta: i32) -> i64 {
    cambia(libro, |d| anota::pinta(d, pagina.max(0) as usize, id as u64, color(tinta)))
}
/// Las líneas de una figura a medio hacer: de cada una, cuántos puntos tiene, y luego los puntos.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_lineas(e: Env, _: Obj, que: i32, por: Obj, grosor: f32) -> Obj {
    let v = anota::lineas(clase(que), &puntos(e, por), grosor);
    let v: Vec<f32> = v.iter().flat_map(|l| std::iter::once(l.len() as f32).chain(l.as_flattened().iter().copied())).collect();
    reales(e, &v)
}
/// El segundo punto, derecho con el primero si ya casi lo estaba.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_endereza(e: Env, _: Obj, ax: f32, ay: f32, bx: f32, by: f32) -> Obj {
    reales(e, &endereza([ax, ay], [bx, by], false))
}
/// Deja puesta una figura o, si es una distancia o un área, lo que mide.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_figura(e: Env, _: Obj, libro: i64, pagina: i32, que: i32, por: Obj, tinta: i32, grosor: f32) -> i64 {
    let (i, c, v) = (pagina.max(0) as usize, clase(que), puntos(e, por));
    let s = Estilo { color: color(tinta), grosor, ..Default::default() };
    if !matches!(c, anota::Clase::Distancia | anota::Clase::Area) {
        return cambia(libro, |d| anota::figura(d, i, c, &v, &s));
    }
    let Some(escala) = v.first().and_then(|p| el(libro).escala_en(i, *p)) else { return -1 };
    cambia(libro, |d| anota::mide(d, i, c, &v, &escala, &s))
}
/// Lo que mide, para decirlo mientras se hace; vacío si aún faltan puntos o no se sabe a qué escala está.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_medido(e: Env, _: Obj, libro: i64, pagina: i32, que: i32, por: Obj) -> Obj {
    let (l, i, v) = (el(libro), pagina.max(0) as usize, puntos(e, por));
    let t = v.first().and_then(|p| l.escala_en(i, *p)).and_then(|s| anota::medida(l.doc(), i, clase(que), &v, &s));
    texto(e, &t.unwrap_or_default())
}
/// ¿Se sabe a qué escala está lo que hay en ese punto?
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_hayEscala(_: Env, _: Obj, libro: i64, pagina: i32, x: f32, y: f32) -> u8 {
    el(libro).escala_en(pagina.max(0) as usize, [x, y]).is_some() as u8
}
/// Pone la escala de una página con lo que de verdad mide una línea. Falso si no se entiende lo que dice.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_ponEscala(e: Env, _: Obj, libro: i64, pagina: i32, linea: Obj, dice: Obj) -> u8 {
    let (l, i, v) = (el(libro), pagina.max(0) as usize, puntos(e, linea));
    let [a, b] = v[..] else { return 0 };
    let s = Escala::de_cota(l.doc(), i, a, b, &escrito(e, dice));
    s.map(|s| l.pon_escala(i, s)).is_some() as u8
}
