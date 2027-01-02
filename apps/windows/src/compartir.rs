//! Enviar el documento con la ventana de compartir de Windows: por correo, a un teléfono cercano o con lo que haya instalado.
//!
//! Esa ventana es de los programas de la tienda, y se llama a mano: unas tablas de funciones que pide y otras que se le dan.
use crate::anotar;
use crate::api::*;
use crate::app::{con, ensena_fichero, nombre, HAY_COMPARTIR};
use crate::idioma::t;
use crate::portapapeles;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
struct GUID(u32, u16, u16, [u8; 8]);
const DESCONOCIDO: GUID = GUID(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const AGIL: GUID = GUID(0x94EA2B94, 0xE9CC, 0x49E0, [0xC0, 0xFF, 0xEE, 0x64, 0xCA, 0x8F, 0x5B, 0x90]);
const INSPECCIONABLE: GUID = GUID(0xAF86E2E0, 0xB12D, 0x4C6A, [0x9C, 0x5A, 0xD7, 0xAA, 0x65, 0x10, 0x1E, 0x90]);
const INTEROP: GUID = GUID(0x3A3DCD6C, 0x3EAB, 0x43DC, [0xBC, 0xDE, 0x45, 0x67, 0x1C, 0xE8, 0x00, 0xC8]);
const GESTOR: GUID = GUID(0xA5CAEE9B, 0x8708, 0x49D1, [0x8D, 0x36, 0x67, 0xD2, 0x5A, 0x8D, 0xA0, 0x0C]);
const FICHEROS: GUID = GUID(0x5984C710, 0xDAF2, 0x43C8, [0x8B, 0xB4, 0xA4, 0xD3, 0xEA, 0xCF, 0xD0, 0x3F]);
const ASINCRONO: GUID = GUID(0x36, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const COSA: GUID = GUID(0x4207A996, 0xCA2F, 0x42F7, [0xBD, 0xE8, 0x8B, 0x10, 0x45, 0x7A, 0x7F, 0x30]);
/// Lo que se le da: quien contesta cuando pregunta qué se comparte, una lista de ficheros y quien la recorre.
const CONTESTA: GUID = GUID(0xEC6F9CC8, 0x46D0, 0x5E0E, [0xB4, 0xD2, 0x7D, 0x77, 0x73, 0xAE, 0x37, 0xA0]);
const LISTA: GUID = GUID(0xBB8B8418, 0x65D1, 0x544B, [0xB0, 0x83, 0x6D, 0x17, 0x2F, 0x56, 0x8C, 0x73]);
const RECORRE: GUID = GUID(0x05B487C2, 0x3830, 0x5D3C, [0x98, 0xDA, 0x25, 0xFA, 0x11, 0x54, 0x2D, 0xBD]);

const BIEN: i32 = 0;
const NO_LO_TENGO: i32 = 0x80004002u32 as i32;
const FUERA: i32 = 0x8000000Bu32 as i32;
const FALLO: i32 = 0x80004005u32 as i32;

/// Un objeto de los suyos: lo primero que hay en él es su tabla de funciones.
struct Com(H);
// SAFETY: los que pasan de un hilo a otro son ficheros, que Windows deja usar desde cualquiera
unsafe impl Send for Com {}
impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: es un objeto vivo del que tenemos una cuenta
        unsafe { llama!(self.0, 2, fn(H) -> u32)(self.0) };
    }
}
/// La función número `n` de un objeto.
macro_rules! llama {
    ($o:expr, $n:expr, fn($($t:ty),*) $(-> $r:ty)?) => {{
        let tabla = *($o as *const *const *const c_void);
        std::mem::transmute::<*const c_void, unsafe extern "system" fn($($t),*) $(-> $r)?>(*tabla.add($n))
    }};
}
use llama;
impl Com {
    /// Lo que deja una función que da un objeto, si ha ido bien.
    unsafe fn de(f: impl FnOnce(*mut H) -> i32) -> Option<Com> {
        let mut o = null_mut();
        (f(&mut o) >= 0 && !o.is_null()).then(|| Com(o))
    }
    unsafe fn como(&self, id: &GUID) -> Option<Com> {
        Com::de(|o| llama!(self.0, 0, fn(H, *const GUID, *mut H) -> i32)(self.0, id, o))
    }
}

/// Un texto de los suyos.
struct Texto(H);
impl Texto {
    unsafe fn nuevo(t: &[u16]) -> Option<Texto> {
        let f: unsafe extern "system" fn(*const u16, u32, *mut H) -> i32 = std::mem::transmute(de_dll("combase.dll", "WindowsCreateString")?);
        let mut h = null_mut();
        (f(t.as_ptr(), t.len() as u32, &mut h) >= 0).then(|| Texto(h))
    }
}
impl Drop for Texto {
    fn drop(&mut self) {
        unsafe {
            if let Some(p) = de_dll("combase.dll", "WindowsDeleteString") {
                std::mem::transmute::<*const c_void, unsafe extern "system" fn(H) -> i32>(p)(self.0);
            }
        }
    }
}
/// Pone en marcha todo esto en este hilo.
unsafe fn empieza(varios_hilos: u32) -> Option<()> {
    let f: unsafe extern "system" fn(u32) -> i32 = std::mem::transmute(de_dll("combase.dll", "RoInitialize")?);
    // que ya lo estuviera, aunque fuera de otra forma, también vale
    f(varios_hilos);
    Some(())
}
unsafe fn fabrica(clase: &str, id: &GUID) -> Option<Com> {
    let f: unsafe extern "system" fn(H, *const GUID, *mut H) -> i32 = std::mem::transmute(de_dll("combase.dll", "RoGetActivationFactory")?);
    let t = Texto::nuevo(&clase.encode_utf16().collect::<Vec<_>>())?;
    Com::de(|o| f(t.0, id, o))
}

// ---- lo que se le da ----

/// Un objeto nuestro: según su tabla, el que contesta, la lista o quien la recorre. Los tres llevan el fichero que se comparte.
#[repr(C)]
struct Nuestro {
    tabla: *const Tabla,
    cuentas: AtomicU32,
    fichero: H,
    titulo: Vec<u16>,
    /// Quien recorre la lista ya ha pasado del único que hay.
    pasado: AtomicU32,
}
#[repr(C)]
struct Tabla {
    es: unsafe extern "system" fn(*mut Nuestro, *const GUID, *mut H) -> i32,
    mas: unsafe extern "system" fn(*mut Nuestro) -> u32,
    menos: unsafe extern "system" fn(*mut Nuestro) -> u32,
    resto: [*const c_void; 7],
}
// SAFETY: son direcciones de funciones, y no cambian
unsafe impl Sync for Tabla {}
static DE_CONTESTA: Tabla = Tabla { es, mas, menos, resto: [contesta as *const c_void, null(), null(), null(), null(), null(), null()] };
static DE_LISTA: Tabla = Tabla { es, mas, menos, resto: [ids as *const c_void, clase as *const c_void, confianza as *const c_void, primero as *const c_void, null(), null(), null()] };
static DE_RECORRE: Tabla = Tabla { es, mas, menos, resto: [ids as *const c_void, clase as *const c_void, confianza as *const c_void, este as *const c_void, quedan as *const c_void, sigue as *const c_void, varios as *const c_void] };

/// Uno nuevo, con una cuenta. `fichero` se queda con otra.
unsafe fn nuevo(tabla: &'static Tabla, fichero: H, titulo: Vec<u16>) -> Com {
    llama!(fichero, 1, fn(H) -> u32)(fichero);
    Com(Box::into_raw(Box::new(Nuestro { tabla, cuentas: AtomicU32::new(1), fichero, titulo, pasado: AtomicU32::new(0) })) as H)
}
unsafe extern "system" fn es(o: *mut Nuestro, id: *const GUID, sale: *mut H) -> i32 {
    let suyo = if std::ptr::eq((*o).tabla, &DE_CONTESTA) { CONTESTA } else if std::ptr::eq((*o).tabla, &DE_LISTA) { LISTA } else { RECORRE };
    let vale = *id == DESCONOCIDO || *id == AGIL || *id == suyo || *id == INSPECCIONABLE && suyo != CONTESTA;
    *sale = if vale { o as H } else { null_mut() };
    if !vale {
        return NO_LO_TENGO;
    }
    mas(o);
    BIEN
}
unsafe extern "system" fn mas(o: *mut Nuestro) -> u32 {
    (*o).cuentas.fetch_add(1, Ordering::Relaxed) + 1
}
unsafe extern "system" fn menos(o: *mut Nuestro) -> u32 {
    let n = (*o).cuentas.fetch_sub(1, Ordering::AcqRel) - 1;
    if n == 0 {
        drop(Com((*o).fichero));
        drop(Box::from_raw(o));
    }
    n
}
unsafe extern "system" fn ids(_: *mut Nuestro, n: *mut u32, v: *mut H) -> i32 {
    (*n, *v) = (0, null_mut());
    BIEN
}
unsafe extern "system" fn clase(_: *mut Nuestro, t: *mut H) -> i32 {
    // sin nombre: el texto vacío es un puntero nulo
    *t = null_mut();
    BIEN
}
unsafe extern "system" fn confianza(_: *mut Nuestro, n: *mut i32) -> i32 {
    *n = 0;
    BIEN
}
unsafe extern "system" fn primero(o: *mut Nuestro, sale: *mut H) -> i32 {
    let r = nuevo(&DE_RECORRE, (*o).fichero, vec![]);
    *sale = r.0;
    std::mem::forget(r);
    BIEN
}
unsafe extern "system" fn este(o: *mut Nuestro, sale: *mut H) -> i32 {
    *sale = null_mut();
    if (*o).pasado.load(Ordering::Relaxed) > 0 {
        return FUERA;
    }
    llama!((*o).fichero, 0, fn(H, *const GUID, *mut H) -> i32)((*o).fichero, &COSA, sale)
}
unsafe extern "system" fn quedan(o: *mut Nuestro, si: *mut u8) -> i32 {
    *si = ((*o).pasado.load(Ordering::Relaxed) == 0) as u8;
    BIEN
}
unsafe extern "system" fn sigue(o: *mut Nuestro, si: *mut u8) -> i32 {
    (*o).pasado.store(1, Ordering::Relaxed);
    *si = 0;
    BIEN
}
unsafe extern "system" fn varios(o: *mut Nuestro, caben: u32, v: *mut H, n: *mut u32) -> i32 {
    *n = 0;
    if caben == 0 || (*o).pasado.swap(1, Ordering::Relaxed) > 0 {
        return BIEN;
    }
    *n = 1;
    llama!((*o).fichero, 0, fn(H, *const GUID, *mut H) -> i32)((*o).fichero, &COSA, v)
}
/// Pregunta qué se comparte: un título y el fichero.
unsafe extern "system" fn contesta(o: *mut Nuestro, _: H, args: H) -> i32 {
    let hazlo = || -> Option<()> {
        let pide = Com::de(|s| llama!(args, 6, fn(H, *mut H) -> i32)(args, s))?;
        let paquete = Com::de(|s| llama!(pide.0, 6, fn(H, *mut H) -> i32)(pide.0, s))?;
        let suyo = Com::de(|s| llama!(paquete.0, 7, fn(H, *mut H) -> i32)(paquete.0, s))?;
        let titulo = Texto::nuevo(&(*o).titulo)?;
        // sin título no se abre
        (llama!(suyo.0, 7, fn(H, H) -> i32)(suyo.0, titulo.0) >= 0).then_some(())?;
        let lista = nuevo(&DE_LISTA, (*o).fichero, vec![]);
        (llama!(paquete.0, 22, fn(H, H) -> i32)(paquete.0, lista.0) >= 0).then_some(())
    };
    if hazlo().is_some() {
        BIEN
    } else {
        FALLO
    }
}

// ---- lo que se hace ----

/// El fichero ya preparado, o que no se ha podido, y cuál es.
static LISTO: Mutex<Option<(PathBuf, Option<Com>)>> = Mutex::new(None);
/// A quién se le ha dicho que pregunte, para quitarlo la próxima vez.
static DE_ANTES: Mutex<Option<(Com, i64)>> = Mutex::new(None);

/// Lo prepara en otro hilo: Windows puede tardar en abrirlo si está en la nube.
pub fn comparte(v: H) {
    if con(|a| a.vista.is_some()) != Some(true) || !anotar::se_deja(v) {
        return;
    }
    let Some(ruta) = con(|a| a.ruta.clone()) else { return };
    let v = v as usize;
    std::thread::spawn(move || {
        let f = unsafe { fichero(&ruta) };
        *LISTO.lock().unwrap() = Some((ruta, f));
        unsafe { PostMessageW(v as H, HAY_COMPARTIR, 0, 0) };
    });
}
unsafe fn fichero(ruta: &Path) -> Option<Com> {
    use std::os::windows::ffi::OsStrExt;
    empieza(1)?;
    let f = fabrica("Windows.Storage.StorageFile", &FICHEROS)?;
    let t = Texto::nuevo(&ruta.as_os_str().encode_wide().collect::<Vec<_>>())?;
    let va = Com::de(|o| llama!(f.0, 6, fn(H, H, *mut H) -> i32)(f.0, t.0, o))?;
    let como_va = va.como(&ASINCRONO)?;
    let desde = Instant::now();
    loop {
        let mut e = 0;
        llama!(como_va.0, 7, fn(H, *mut i32) -> i32)(como_va.0, &mut e);
        match e {
            0 if desde.elapsed() < Duration::from_secs(20) => std::thread::sleep(Duration::from_millis(10)),
            1 => break,
            _ => return None,
        }
    }
    Com::de(|o| llama!(va.0, 8, fn(H, *mut H) -> i32)(va.0, o))
}
/// Ha llegado un `HAY_COMPARTIR`.
pub fn llega(v: H) {
    let Some((ruta, f)) = LISTO.lock().unwrap().take() else { return };
    if f.and_then(|f| unsafe { ensena(v, f, &ruta) }).is_none() {
        // los Windows de antes no la tienen: copiado, y a la vista en su carpeta
        let bien = portapapeles::pon_fichero(v, &ruta);
        ensena_fichero(v);
        con(|a| a.dice(if bien { t("Archivo copiado: ya puedes pegarlo donde quieras") } else { t("No se ha podido copiar") }));
    }
}
unsafe fn ensena(v: H, f: Com, ruta: &Path) -> Option<()> {
    empieza(0)?;
    let i = fabrica("Windows.ApplicationModel.DataTransfer.DataTransferManager", &INTEROP)?;
    let g = Com::de(|o| llama!(i.0, 3, fn(H, H, *const GUID, *mut H) -> i32)(i.0, v, &GESTOR, o))?;
    if let Some((g, n)) = DE_ANTES.lock().unwrap().take() {
        llama!(g.0, 7, fn(H, i64) -> i32)(g.0, n);
    }
    let titulo: Vec<u16> = nombre(ruta).encode_utf16().collect();
    let c = nuevo(&DE_CONTESTA, f.0, titulo);
    let mut n = 0i64;
    (llama!(g.0, 6, fn(H, H, *mut i64) -> i32)(g.0, c.0, &mut n) >= 0).then_some(())?;
    *DE_ANTES.lock().unwrap() = Some((g, n));
    (llama!(i.0, 4, fn(H, H) -> i32)(i.0, v) >= 0).then_some(())
}
