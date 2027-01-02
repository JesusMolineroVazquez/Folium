//! Hacer un documento nuevo con páginas de otros y con fotos.
use crate::encima::como;
use crate::jni::*;
use folium_visor::libro::Libro;
use folium_visor::paginas::{escribe, se_pierde, Suelta};
use std::fs::File;
use std::os::fd::FromRawFd;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;

/// Un documento con una sola página, que es esa foto en JPEG; cero si no lo es. Se cierra como los demás.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_deFoto(e: Env, _: Obj, jpeg: Obj) -> i64 {
    Libro::de_foto(bytes(e, jpeg)).map_or(0, |l| Arc::into_raw(Arc::new(l)) as i64)
}
/// Las páginas: de qué documento es cada una, cuál es y cuánto se gira.
///
/// SAFETY: los documentos están abiertos y nadie los cierra mientras tanto.
unsafe fn sueltas(e: Env, libros: Obj, paginas: Obj, giros: Obj) -> Vec<Suelta> {
    let (p, g) = (lee_enteros(e, paginas), lee_enteros(e, giros));
    let v = lee_largos(e, libros).into_iter().zip(p).zip(g);
    v.map(|((l, p), g)| {
        Arc::increment_strong_count(l as *const Libro);
        Suelta { libro: Arc::from_raw(l as *const Libro), pagina: p.max(0) as usize, giro: g.rem_euclid(4) as u8 }
    })
    .collect()
}
/// Cuántas páginas van escritas del documento que se está haciendo.
static VAN: AtomicI32 = AtomicI32::new(0);
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_vanPaginas(_: Env, _: Obj) -> i32 {
    VAN.load(Ordering::Relaxed)
}
/// Las escribe en `fd`, que está vacío y con el que se queda. Da lo mismo que `guarda`. Puede tardar; `senal` lo deja a medias.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_monta(e: Env, _: Obj, libros: Obj, paginas: Obj, giros: Obj, fd: i32, senal: i64) -> i32 {
    let (v, mut f, s) = (sueltas(e, libros, paginas, giros), File::from_raw_fd(fd), &*(senal as *const AtomicBool));
    VAN.store(0, Ordering::Relaxed);
    let r = escribe(&v, &mut f, &|n| {
        VAN.store(n as i32, Ordering::Relaxed);
        !s.load(Ordering::Relaxed)
    });
    // a una tubería no se le puede pedir que llegue al disco
    como(r.map(|()| f.sync_all().unwrap_or(())))
}
/// Lo que no pasa al documento nuevo: 1 si las firmas digitales, más 2 si la contraseña.
#[no_mangle]
pub unsafe extern "system" fn Java_es_folium_lector_Motor_sePierde(e: Env, _: Obj, libros: Obj) -> i32 {
    let v: Vec<Suelta> = lee_largos(e, libros)
        .into_iter()
        .map(|l| {
            Arc::increment_strong_count(l as *const Libro);
            Suelta { libro: Arc::from_raw(l as *const Libro), pagina: 0, giro: 0 }
        })
        .collect();
    let (firmas, clave) = se_pierde(&v);
    firmas as i32 + clave as i32 * 2
}
