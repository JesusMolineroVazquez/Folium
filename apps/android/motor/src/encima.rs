//! Lo que se pone encima de las páginas, guardarlo y firmar. Son órdenes cortas salvo las que dicen que pueden tardar.
use crate::jni::*;
use crate::el;
use folium_core::anota::{self, Clase, Estilo, Hecho, Punto};
use folium_core::doc::Doc;
use folium_core::firma::{self, Despues, Estado, Firmando, Pedido};
use folium_core::formulario::{Tipo, Valor};
use folium_visor::guardar::Pega;
use std::fmt::Write;
use std::fs::File;
use std::os::fd::FromRawFd;
use std::sync::Mutex;

/// Un texto que puede llevar tabuladores y saltos de renglón, para que quepa en una columna de un renglón.
fn plano(t: &str) -> String {
    t.replace('\\', "\\\\").replace('\t', "\\t").replace('\r', "").replace('\n', "\\n")
}
unsafe fn escrito(e: Env, t: Obj) -> String {
    String::from_utf8_lossy(&bytes(e, t)).into_owned()
}
fn color(c: i32) -> [u8; 3] {
    let [_, r, g, b] = c.to_be_bytes();
    [r, g, b]
}
fn clase(c: i32) -> Clase {
    [Clase::Resaltado, Clase::Subrayado, Clase::Tachado, Clase::Nota, Clase::Dibujo, Clase::Firma].get(c.max(0) as usize).copied().unwrap_or(Clase::Otra)
}
fn numero(c: Clase) -> i32 {
    (0..6).find(|i| clase(*i) == c).unwrap_or(6)
}
/// De las coordenadas de todos los puntos, seguidas, y cuántos tiene cada trazo.
fn trazos(puntos: &[f32], largos: &[i32]) -> Vec<Vec<Punto>> {
    let mut v = puntos.as_chunks::<2>().0.iter().copied();
    largos.iter().map(|n| v.by_ref().take((*n).max(0) as usize).collect::<Vec<_>>()).filter(|t| !t.is_empty()).collect()
}
/// Cambia algo y dice cuál es, o -1.
unsafe fn cambia(libro: i64, f: impl FnOnce(&Doc) -> Option<Hecho> + Send) -> i64 {
    el(libro).cambia(f).map_or(-1, |id| id as i64)
}

/// Cuántas veces ha cambiado una página desde que se abrió.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_version(_: Env, _: Obj, libro: i64, pagina: i32) -> i32 {
    el(libro).version(pagina.max(0) as usize) as i32
}
/// Lo que se puede tocar de una página, uno por línea. Puede tardar la primera vez.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_encima(e: Env, _: Obj, libro: i64, pagina: i32) -> Obj {
    let v = el(libro).encima(pagina.max(0) as usize);
    let mut t = String::new();
    for n in &v.notas {
        let c = n.caja;
        let _ = writeln!(t, "n\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", n.id, c[0], c[1], c[2], c[3], numero(n.clase), n.fija as u8, plano(&n.autor), plano(&n.texto));
    }
    for x in &v.campos {
        let c = x.caja;
        // qué es, lo que lleva de más y cuánto cabe
        let (que, mas, tope) = match &x.tipo {
            Tipo::Texto { varios, clave, tope } => (0, *varios as u8 + *clave as u8 * 2, tope.unwrap_or(0)),
            Tipo::Casilla => (1, 0, 0),
            Tipo::Redondo { suelta } => (2, *suelta as u8, 0),
            Tipo::Lista { varias, libre, .. } => (3, *varias as u8 + *libre as u8 * 2, 0),
            Tipo::Firma { firmada } => (4, *firmada as u8, 0),
        };
        let _ = write!(t, "c\t{}\t{}\t{}\t{}\t{}\t{que}\t{mas}\t{tope}\t{}\t{}\t{}\t{}", x.id, c[0], c[1], c[2], c[3], x.puesto as u8, x.fijo as u8, plano(&x.nombre), plano(&x.valor));
        if let Tipo::Lista { opciones, elegidas, .. } = &x.tipo {
            // delante de cada una, si está elegida
            for (i, o) in opciones.iter().enumerate() {
                let _ = write!(t, "\t{}{}", elegidas.contains(&i) as u8, plano(o));
            }
        }
        t.push('\n');
    }
    texto(e, &t)
}
/// La anotación que hay en un punto, o -1.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_notaEn(_: Env, _: Obj, libro: i64, pagina: i32, x: f32, y: f32, holgura: f32) -> i64 {
    let v = el(libro).encima_hecho(pagina.max(0) as usize);
    v.and_then(|v| v.notas.iter().rev().find(|a| a.toca(x, y, holgura)).map(|a| a.id as i64)).unwrap_or(-1)
}

/// Resalta, subraya o tacha lo que va de la letra `a` de la página `p0` a la `b` de la `p1`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_marca(_: Env, _: Obj, libro: i64, que: i32, p0: i32, a: i32, p1: i32, b: i32, tinta: i32) -> u8 {
    let (l, e) = (el(libro), Estilo { color: color(tinta), ..Default::default() });
    let mut algo = false;
    // con una selección de medio libro no se acabaría nunca
    for i in (p0..=p1.min(l.paginas() as i32 - 1)).take(200) {
        let q = l.texto(i as usize).cajas(if i == p0 { a.max(0) as usize } else { 0 }, if i == p1 { b.max(0) as usize } else { usize::MAX });
        algo |= !q.is_empty() && l.cambia(|d| anota::sobre_texto(d, i as usize, clase(que), &q, "", &e)).is_some();
    }
    algo as u8
}
/// Dibuja un trazo, en el dibujo `sigue` si no es -1.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_traza(e: Env, _: Obj, libro: i64, pagina: i32, puntos: Obj, tinta: i32, grosor: f32, rotulador: u8, sigue: i64) -> i64 {
    let v = vec![lee_reales(e, puntos).as_chunks::<2>().0.to_vec()];
    let s = Estilo { color: color(tinta), grosor, rotulador: rotulador != 0, autor: String::new() };
    cambia(libro, |d| anota::dibuja(d, pagina as usize, &v, &s, (sigue >= 0).then_some(sigue as u64)))
}
/// Borra lo dibujado o lo marcado que haya en un punto.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_borra(_: Env, _: Obj, libro: i64, pagina: i32, x: f32, y: f32, holgura: f32) -> u8 {
    let (l, i) = (el(libro), pagina.max(0) as usize);
    if !l.encima(i).notas.iter().any(|a| !a.fija && a.toca(x, y, holgura)) {
        return 0;
    }
    let bien = l.cambia(|d| anota::borra_trazo(d, i, x, y, holgura)).is_some() || {
        let v = l.encima(i);
        let a = v.notas.iter().rev().find(|a| !a.fija && matches!(a.clase, Clase::Resaltado | Clase::Subrayado | Clase::Tachado) && a.toca(x, y, 0.0));
        a.is_some_and(|a| l.cambia(|d| anota::quita(d, i, a.id)).is_some())
    };
    bien as u8
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_ponNota(e: Env, _: Obj, libro: i64, pagina: i32, x: f32, y: f32, que: Obj, tinta: i32) -> i64 {
    let (t, s) = (escrito(e, que), Estilo { color: color(tinta), ..Default::default() });
    cambia(libro, |d| anota::pon_nota(d, pagina as usize, x, y, &t, &s))
}
/// Cambia lo que dice una nota, o le pone un comentario a otra cosa.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_escribe(e: Env, _: Obj, libro: i64, pagina: i32, id: i64, que: Obj) -> i64 {
    let t = escrito(e, que);
    cambia(libro, |d| anota::escribe(d, pagina as usize, id as u64, &t))
}
/// Lleva una anotación a otro sitio de su página.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_coloca(e: Env, _: Obj, libro: i64, pagina: i32, id: i64, caja: Obj) -> i64 {
    let Some(c) = lee_reales(e, caja).first_chunk().copied() else { return -1 };
    cambia(libro, |d| anota::coloca(d, pagina as usize, id as u64, c))
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_quita(_: Env, _: Obj, libro: i64, pagina: i32, id: i64) -> u8 {
    (cambia(libro, |d| anota::quita(d, pagina as usize, id as u64)) >= 0) as u8
}
/// Pone la firma hecha a mano, con los puntos de 0 a 1, para que ocupe `caja`.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_ponMano(e: Env, _: Obj, libro: i64, pagina: i32, puntos: Obj, largos: Obj, caja: Obj, tinta: i32, grosor: f32) -> i64 {
    let v = trazos(&lee_reales(e, puntos), &lee_enteros(e, largos));
    let Some(c) = lee_reales(e, caja).first_chunk().copied() else { return -1 };
    let s = Estilo { color: color(tinta), grosor, ..Default::default() };
    cambia(libro, |d| anota::firma(d, pagina as usize, &v, c, &s))
}
/// Rellena un campo: con lo escrito, puesto o no, o con las opciones elegidas. Solo una de las tres cosas: las otras, nulas o -1.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_rellena(e: Env, _: Obj, libro: i64, campo: i32, que: Obj, puesto: i32, elegidas: Obj) -> u8 {
    let l = el(libro);
    let bien = if !que.is_null() {
        l.rellena(campo as u32, &Valor::Texto(&escrito(e, que)))
    } else if puesto >= 0 {
        l.rellena(campo as u32, &Valor::Puesto(puesto != 0))
    } else {
        let v: Vec<usize> = lee_enteros(e, elegidas).iter().map(|i| (*i).max(0) as usize).collect();
        l.rellena(campo as u32, &Valor::Elegidas(&v))
    };
    bien as u8
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_deshace(_: Env, _: Obj, libro: i64, atras: u8) -> u8 {
    (if atras != 0 { el(libro).deshace() } else { el(libro).rehace() }).is_some() as u8
}
/// 1 si hay cambios sin guardar, más 2 si se puede deshacer, más 4 si se puede rehacer.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_estado(_: Env, _: Obj, libro: i64) -> i32 {
    let l = el(libro);
    l.sin_guardar() as i32 + l.doc().puede_deshacer() as i32 * 2 + l.doc().puede_rehacer() as i32 * 4
}

// ---- guardar ----

/// 0 si ha ido bien, 1 si el fichero ya no es el mismo, 2 si no se puede escribir, 3 si el motor no ha sabido.
fn como(r: Result<(), Pega>) -> i32 {
    match r {
        Ok(()) => 0,
        Err(Pega::Otro) => 1,
        Err(Pega::Disco(_)) => 2,
        Err(Pega::Motor) => 3,
    }
}
/// Guarda los cambios en el fichero que se abrió, abierto para leer y escribir; se queda con `fd`. Puede tardar.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_guarda(_: Env, _: Obj, libro: i64, fd: i32) -> i32 {
    como(el(libro).guarda(&mut File::from_raw_fd(fd)))
}
/// Escribe en `fd`, que está vacío y con el que se queda, el documento con los cambios o con esa firma. Puede tardar.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_copia(e: Env, _: Obj, libro: i64, fd: i32, cola: Obj) -> i32 {
    let (l, mut f) = (el(libro), File::from_raw_fd(fd));
    let r = if cola.is_null() { l.copia(&mut f) } else { l.copia_con(&mut f, &bytes(e, cola)) };
    // a una tubería no se le puede pedir que llegue al disco
    como(r.map(|()| f.sync_all().unwrap_or(())))
}
/// Los cambios ya están en otro sitio.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_guardado(_: Env, _: Obj, libro: i64) {
    el(libro).doc().guardado();
}
/// Qué documento es, para saber de cuál son unos cambios a medias.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_huella(e: Env, _: Obj, libro: i64) -> Obj {
    texto(e, &el(libro).doc().huella())
}
/// Los cambios, para no perderlos si Android cierra la aplicación.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_borrador(e: Env, _: Obj, libro: i64) -> Obj {
    octetos(e, &el(libro).doc().borrador())
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_aplica(e: Env, _: Obj, libro: i64, borrador: Obj) -> u8 {
    el(libro).aplica(&bytes(e, borrador)) as u8
}

// ---- firmas ----

/// Lo que deja hacer quien firmó: -1 si no trae firmas; si no, 1 nada, 2 rellenar y firmar, 3 también notas, y 0 si no lo dice.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_permiso(_: Env, _: Obj, libro: i64) -> i32 {
    let l = el(libro);
    if l.firmado() { l.permiso().unwrap_or(0) as i32 } else { -1 }
}
fn hexa(v: &[u8]) -> String {
    v.iter().fold(String::with_capacity(2 * v.len()), |mut t, b| {
        let _ = write!(t, "{b:02x}");
        t
    })
}
/// Las firmas que trae, comprobadas, una por línea. Puede tardar.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_firmas(e: Env, _: Obj, libro: i64) -> Obj {
    let mut t = String::new();
    for f in el(libro).firmas() {
        let estado = match f.estado {
            Estado::Intacta => 0,
            Estado::Alterada => 1,
            Estado::NoSeSabe => 2,
        };
        let despues = match f.despues {
            Despues::Nada => 0,
            Despues::Encima => 1,
            Despues::Paginas => 2,
        };
        let n = |v: Option<i64>| v.map_or(String::new(), |v| v.to_string());
        let _ = write!(t, "{estado}\t{despues}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", f.solo_hora as u8, n(f.hora), n(f.sello), plano(&f.quien), plano(&f.emisor), plano(&f.motivo), plano(&f.lugar));
        for c in &f.cadena {
            let _ = write!(t, "\t{}", hexa(c));
        }
        t.push('\n');
    }
    texto(e, &t)
}
/// De un certificado, de quién es y quién lo da, separados por un tabulador; vacío si no se entiende.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_titular(e: Env, _: Obj, der: Obj) -> Obj {
    texto(e, &firma::certificado(&bytes(e, der)).map_or(String::new(), |c| format!("{}\t{}", plano(&c.quien), plano(&c.emisor))))
}
/// Por qué no se ha podido firmar la última vez.
static PORQUE: Mutex<String> = Mutex::new(String::new());
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_porque(e: Env, _: Obj) -> Obj {
    let t = PORQUE.lock().map(|t| t.clone()).unwrap_or_default();
    texto(e, &t)
}
fn vale<T>(r: Option<Result<T, String>>) -> Option<T> {
    let (v, t) = match r {
        Some(Ok(v)) => (Some(v), String::new()),
        Some(Err(t)) => (None, t),
        None => (None, "el documento está demasiado dañado".into()),
    };
    if let Ok(mut p) = PORQUE.lock() {
        *p = t;
    }
    v
}
/// Prepara la firma: lo que da hay que llevarlo a `acaba` o a `noFirma`. Cero si no se puede. `cadena` lleva los certificados seguidos,
/// y `largos`, lo que mide cada uno. Se firma en el campo `campo` o, si es -1, en el sitio `caja` de `pagina`, si no es nula. Puede tardar.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_prepara(
    e: Env, _: Obj, libro: i64, cadena: Obj, largos: Obj, campo: i32, pagina: i32, caja: Obj, letrero: Obj, puntos: Obj, trozos: Obj, forma: f32, tinta: i32, grosor: f32,
    motivo: Obj, hora: i64, huso: i32,
) -> i64 {
    let c = bytes(e, cadena);
    let mut resto = &c[..];
    let mut v = vec![];
    for n in lee_enteros(e, largos) {
        let (a, b) = resto.split_at((n.max(0) as usize).min(resto.len()));
        v.push(a.to_vec());
        resto = b;
    }
    let caja: Option<[f32; 4]> = lee_reales(e, caja).first_chunk().copied();
    let mano = trazos(&lee_reales(e, puntos), &lee_enteros(e, trozos));
    let s = Estilo { color: color(tinta), grosor, ..Default::default() };
    let (letrero, motivo) = (escrito(e, letrero), escrito(e, motivo));
    let p = Pedido {
        cadena: &v,
        campo: (campo >= 0).then_some(campo as u32),
        sitio: caja.map(|c| (pagina.max(0) as usize, c)),
        letrero: &letrero,
        mano: (!mano.is_empty()).then_some((&mano[..], forma, &s)),
        motivo: &motivo,
        lugar: "",
        hora,
        huso,
    };
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| firma::prepara(el(libro).doc(), &p))).ok();
    vale(r).map_or(0, |f| Box::into_raw(Box::new(f)) as i64)
}
/// Lo que hay que firmar con la clave, con SHA-256.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_porFirmar(e: Env, _: Obj, firmando: i64) -> Obj {
    octetos(e, (*(firmando as *const Firmando)).por_firmar())
}
/// Lo que hay que escribir detrás del documento, ya firmado; nulo si la firma no vale. Con esto se acaba `firmando`. Puede tardar.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_acaba(e: Env, _: Obj, firmando: i64, firma: Obj) -> Obj {
    let f = Box::from_raw(firmando as *mut Firmando);
    let s = bytes(e, firma);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || f.acaba(&s))).ok();
    vale(r).map_or(std::ptr::null_mut(), |v| octetos(e, &v))
}
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_noFirma(_: Env, _: Obj, firmando: i64) {
    drop(Box::from_raw(firmando as *mut Firmando));
}
