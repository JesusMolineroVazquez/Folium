//! Lo justo de JNI y de `jnigraphics`, a mano. La tabla de funciones es la de la especificación de JNI, que no cambia de orden.
#![allow(non_snake_case)]
use std::ffi::c_void;

pub type Obj = *mut c_void;
/// `JNIEnv*`: un puntero a un puntero a la tabla.
pub type Env = *mut *const [*const c_void; 233];

#[repr(C)]
#[derive(Default)]
pub struct Info {
    pub ancho: u32,
    pub alto: u32,
    pub paso: u32,
    pub formato: i32,
    pub marcas: u32,
}

#[link(name = "jnigraphics")]
extern "C" {
    pub fn AndroidBitmap_getInfo(e: Env, b: Obj, i: *mut Info) -> i32;
    pub fn AndroidBitmap_lockPixels(e: Env, b: Obj, p: *mut *mut c_void) -> i32;
    pub fn AndroidBitmap_unlockPixels(e: Env, b: Obj) -> i32;
}

const LARGO: usize = 171; // GetArrayLength
const NUEVO_BYTES: usize = 176; // NewByteArray
const NUEVO_ENTEROS: usize = 179; // NewIntArray
const NUEVO_REALES: usize = 181; // NewFloatArray
const LEE_BYTES: usize = 200; // GetByteArrayRegion
const LEE_ENTEROS: usize = 203; // GetIntArrayRegion
const LEE_LARGOS: usize = 204; // GetLongArrayRegion
const LEE_REALES: usize = 205; // GetFloatArrayRegion
const PON_BYTES: usize = 208; // SetByteArrayRegion
const PON_ENTEROS: usize = 211; // SetIntArrayRegion
const PON_REALES: usize = 213; // SetFloatArrayRegion

/// Un vector de Java, copiado; vacío si es nulo.
unsafe fn copiado<T: Clone + Default>(e: Env, a: Obj, lee: usize) -> Vec<T> {
    if a.is_null() {
        return vec![];
    }
    let t = &**e;
    let largo: extern "system" fn(Env, Obj) -> i32 = std::mem::transmute(t[LARGO]);
    let lee: extern "system" fn(Env, Obj, i32, i32, *mut T) = std::mem::transmute(t[lee]);
    let n = largo(e, a).max(0);
    let mut v = vec![T::default(); n as usize];
    lee(e, a, 0, n, v.as_mut_ptr());
    v
}
/// Un `byte[]`.
pub unsafe fn bytes(e: Env, a: Obj) -> Vec<u8> {
    copiado(e, a, LEE_BYTES)
}
/// Un `int[]`.
pub unsafe fn lee_enteros(e: Env, a: Obj) -> Vec<i32> {
    copiado(e, a, LEE_ENTEROS)
}
/// Un `long[]`.
pub unsafe fn lee_largos(e: Env, a: Obj) -> Vec<i64> {
    copiado(e, a, LEE_LARGOS)
}
/// Un `float[]`.
pub unsafe fn lee_reales(e: Env, a: Obj) -> Vec<f32> {
    copiado(e, a, LEE_REALES)
}
/// Un vector nuevo de Java con lo que hay en `v`; nulo si no hay memoria, y entonces Java lanza su error.
unsafe fn vector<T>(e: Env, v: &[T], nuevo: usize, pon: usize) -> Obj {
    let t = &**e;
    let nuevo: extern "system" fn(Env, i32) -> Obj = std::mem::transmute(t[nuevo]);
    let pon: extern "system" fn(Env, Obj, i32, i32, *const T) = std::mem::transmute(t[pon]);
    let a = nuevo(e, v.len() as i32);
    if !a.is_null() {
        pon(e, a, 0, v.len() as i32, v.as_ptr());
    }
    a
}
/// Un `float[]`.
pub unsafe fn reales(e: Env, v: &[f32]) -> Obj {
    vector(e, v, NUEVO_REALES, PON_REALES)
}
/// Un `int[]`.
pub unsafe fn enteros(e: Env, v: &[i32]) -> Obj {
    vector(e, v, NUEVO_ENTEROS, PON_ENTEROS)
}
/// Un `byte[]`.
pub unsafe fn octetos(e: Env, v: &[u8]) -> Obj {
    vector(e, v, NUEVO_BYTES, PON_BYTES)
}
/// Un `byte[]`, que lleva texto en UTF-8.
pub unsafe fn texto(e: Env, v: &str) -> Obj {
    octetos(e, v.as_bytes())
}
