//! Firmar con un certificado de los que hay en Windows, y mirar las firmas que trae un documento.
//!
//! La clave no sale nunca de donde está: se le pide a Windows que firme un resumen, y Windows pregunta el PIN si hace falta.
use crate::anotar::{self, elige_donde, mismo, no_se_guarda, Util};
use crate::api::*;
use crate::app::*;
use crate::idioma::{di, t};
use crate::{campos, mano};
use folium_core::firma::{self, Certificado, Despues, Estado, Firma, Firmando, Pedido};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

// ---- lo que se usa de Windows ----

#[repr(C)]
struct CERT_CONTEXT {
    clase: u32,
    der: *const u8,
    n: u32,
    info: *const c_void,
    almacen: H,
}
type Ctx = *const CERT_CONTEXT;
#[repr(C)]
#[derive(Clone, Copy)]
struct CONFIANZA {
    fallos: u32,
    datos: u32,
}
#[repr(C)]
struct CERT_CHAIN_ELEMENT {
    tam: u32,
    cert: Ctx,
}
#[repr(C)]
struct CERT_SIMPLE_CHAIN {
    tam: u32,
    fia: CONFIANZA,
    n: u32,
    v: *const *const CERT_CHAIN_ELEMENT,
}
#[repr(C)]
struct CERT_CHAIN_CONTEXT {
    tam: u32,
    fia: CONFIANZA,
    n: u32,
    v: *const *const CERT_SIMPLE_CHAIN,
}
#[repr(C)]
struct CERT_CHAIN_PARA {
    tam: u32,
    tipo: u32,
    n: u32,
    usos: *const *const u8,
}
#[repr(C)]
struct RELLENO {
    alg: *const u16,
}
#[repr(C)]
struct CRYPT_KEY_PROV_INFO {
    caja: *const u16,
    de: *const u16,
    tipo: u32,
    opciones: u32,
    n: u32,
    v: *const c_void,
    spec: u32,
}
#[link(name = "crypt32")]
extern "system" {
    fn CertOpenSystemStoreW(p: usize, n: *const u16) -> H;
    fn CertOpenStore(p: *const u8, e: u32, c: usize, f: u32, d: *const c_void) -> H;
    fn CertCloseStore(s: H, f: u32) -> i32;
    fn CertEnumCertificatesInStore(s: H, c: Ctx) -> Ctx;
    fn CertDuplicateCertificateContext(c: Ctx) -> Ctx;
    fn CertFreeCertificateContext(c: Ctx) -> i32;
    fn CertCreateCertificateContext(e: u32, d: *const u8, n: u32) -> Ctx;
    fn CertAddEncodedCertificateToStore(s: H, e: u32, d: *const u8, n: u32, que: u32, c: *mut Ctx) -> i32;
    fn CertGetCertificateContextProperty(c: Ctx, p: u32, d: *mut c_void, n: *mut u32) -> i32;
    fn CertGetIntendedKeyUsage(e: u32, i: *const c_void, b: *mut u8, n: u32) -> i32;
    fn CertGetCertificateChain(m: H, c: Ctx, t: *const u64, s: H, p: *const CERT_CHAIN_PARA, f: u32, r: *const c_void, o: *mut *const CERT_CHAIN_CONTEXT) -> i32;
    fn CertFreeCertificateChain(c: *const CERT_CHAIN_CONTEXT);
    fn CryptAcquireCertificatePrivateKey(c: Ctx, f: u32, p: *const c_void, k: *mut usize, spec: *mut u32, suelta: *mut i32) -> i32;
}
#[link(name = "ncrypt")]
extern "system" {
    fn NCryptSignHash(k: usize, r: *const c_void, h: *const u8, n: u32, s: *mut u8, m: u32, o: *mut u32, f: u32) -> i32;
    fn NCryptFreeObject(k: usize) -> i32;
}
#[link(name = "advapi32")]
extern "system" {
    fn CryptAcquireContextW(p: *mut usize, caja: *const u16, de: *const u16, tipo: u32, f: u32) -> i32;
    fn CryptCreateHash(p: usize, a: u32, k: usize, f: u32, h: *mut usize) -> i32;
    fn CryptSetHashParam(h: usize, p: u32, d: *const u8, f: u32) -> i32;
    fn CryptSignHashW(h: usize, k: u32, d: *const u16, f: u32, s: *mut u8, n: *mut u32) -> i32;
    fn CryptDestroyHash(h: usize) -> i32;
    fn CryptReleaseContext(p: usize, f: u32) -> i32;
}
const X509: u32 = 0x10001;
/// Sin ir a buscar nada a las direcciones que digan los certificados: las pone quien los hace.
const SIN_RED: u32 = 0x2000;

/// Un certificado de Windows, mientras se usa.
struct Suyo(Ctx);
impl Drop for Suyo {
    fn drop(&mut self) {
        unsafe { CertFreeCertificateContext(self.0) };
    }
}
impl Suyo {
    fn der(&self) -> Vec<u8> {
        unsafe { std::slice::from_raw_parts((*self.0).der, (*self.0).n as usize) }.to_vec()
    }
}
/// Hace algo con la cadena de un certificado: lo que falla y los certificados, del suyo al de la autoridad.
unsafe fn con_cadena<R>(c: Ctx, cuando: Option<i64>, almacen: H, f: impl FnOnce(u32, Vec<Vec<u8>>) -> R) -> Option<R> {
    let p = CERT_CHAIN_PARA { tam: std::mem::size_of::<CERT_CHAIN_PARA>() as u32, tipo: 0, n: 0, usos: null() };
    // Windows cuenta desde 1601, en diezmillonésimas de segundo
    let t = cuando.map(|s| ((s + 11_644_473_600).max(0) as u64) * 10_000_000);
    let mut o = null();
    if CertGetCertificateChain(null_mut(), c, t.as_ref().map_or(null(), |t| t), almacen, &p, SIN_RED, null(), &mut o) == 0 || o.is_null() {
        return None;
    }
    let mut v = vec![];
    if (*o).n > 0 {
        let s = &**(*o).v;
        for i in 0..s.n as usize {
            let e = &**s.v.add(i);
            v.push(std::slice::from_raw_parts((*e.cert).der, (*e.cert).n as usize).to_vec());
        }
    }
    let r = f((*o).fia.fallos, v);
    CertFreeCertificateChain(o);
    Some(r)
}

/// Los certificados con los que se puede firmar ahora, del que más dura al que menos.
fn los_que_hay() -> Vec<(Suyo, Certificado)> {
    let ahora = ahora();
    let mut v = vec![];
    unsafe {
        let s = CertOpenSystemStoreW(0, ancho("MY").as_ptr());
        if s.is_null() {
            return v;
        }
        let mut c: Ctx = null();
        loop {
            c = CertEnumCertificatesInStore(s, c);
            if c.is_null() {
                break;
            }
            let mut n = 0;
            // que tenga clave, y que sirva para firmar si es que lo dice
            let clave = [2, 5].iter().any(|p| CertGetCertificateContextProperty(c, *p, null_mut(), &mut n) != 0);
            let mut uso = 0u8;
            let firma = CertGetIntendedKeyUsage(X509, (*c).info, &mut uso, 1) == 0 || uso & 0xC0 != 0;
            let suyo = Suyo(CertDuplicateCertificateContext(c));
            if let Some(d) = firma::certificado(&suyo.der()).filter(|d| clave && firma && d.vale.0 <= ahora && ahora <= d.vale.1) {
                v.push((suyo, d));
            }
        }
        CertCloseStore(s, 0);
    }
    v.sort_by_key(|c| std::cmp::Reverse(c.1.vale.1));
    v
}
fn ahora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64)
}
/// Los minutos que va por delante la hora de aquí.
fn huso() -> i32 {
    let mut t = [0u16; 8];
    unsafe { GetLocalTime(t.as_mut_ptr()) };
    // lo que dice el reloj de la pared, contado como si fuera hora universal
    let dias = |a: i64, m: i64, d: i64| {
        let (a, m) = if m <= 2 { (a - 1, m + 9) } else { (a, m - 3) };
        a * 365 + a.div_euclid(4) - a.div_euclid(100) + a.div_euclid(400) + (153 * m + 2) / 5 + d - 719_469
    };
    let s = dias(t[0] as i64, t[1] as i64, t[3] as i64) * 86400 + t[4] as i64 * 3600 + t[5] as i64 * 60 + t[6] as i64;
    ((s - ahora()) as f64 / 900.0).round() as i32 * 15
}
fn dia(s: i64) -> String {
    let f = firma::fecha(s, huso());
    format!("{:02}/{:02}/{}", f[2], f[1], f[0])
}
fn hora(s: i64) -> String {
    let (h, f) = (huso(), firma::fecha(s, huso()));
    format!("{:02}/{:02}/{} {:02}:{:02}:{:02} {}{:02}:{:02}", f[2], f[1], f[0], f[3], f[4], f[5], if h < 0 { '-' } else { '+' }, h.abs() / 60, h.abs() % 60)
}

// ---- firmar ----

/// Con qué se va a firmar.
struct Elegido {
    cert: Suyo,
    datos: Certificado,
    motivo: String,
    /// Con la firma hecha a mano al lado.
    mano: bool,
}
thread_local! {
    static ELEGIDO: RefCell<Option<Elegido>> = const { RefCell::new(None) };
}
#[derive(Default)]
struct Datos {
    hecho: bool,
    vale: bool,
}
unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    let d = GetWindowLongPtrW(v, -21) as *mut Datos;
    match m {
        // los botones, y el doble clic en la lista
        WM_COMMAND if !d.is_null() && (matches!(w & 0xffff, 1 | 2) || w & 0xffff == 20 && w >> 16 == 2) => {
            (*d).hecho = true;
            (*d).vale = w & 0xffff != 2;
            0
        }
        WM_CLOSE if !d.is_null() => {
            (*d).hecho = true;
            0
        }
        _ => DefWindowProcW(v, m, w, l),
    }
}
/// Pregunta con cuál. Dice si se quiere que se vea en la página; nada si se deja.
fn elige(v: H, con_sitio: bool) -> Option<bool> {
    let mut hay = los_que_hay();
    if hay.is_empty() {
        avisa(v, t("No hay ningún certificado con el que firmar.\n\nSi tienes uno en un archivo .pfx o .p12, ábrelo con doble clic para instalarlo en Windows. Si es una tarjeta, conéctala antes."), 0x40);
        return None;
    }
    let k = con(|a| a.normal * 0.75).unwrap_or(1.0);
    let d = Box::into_raw(Box::new(Datos::default()));
    // SAFETY: `d` vive hasta que la ventana se destruye, que es antes de recogerlo
    let (i, ve, a_mano, motivo) = unsafe {
        let c = std::cell::Cell::new([null_mut(); 4]);
        let r = crate::pregunta::dialogo(
            v,
            t("Firmar con certificado"),
            "FoliumCertificado",
            proc_,
            d as isize,
            (560, 392),
            k,
            |_, pon| {
                pon("STATIC", t("¿Con qué certificado quieres firmar?"), 0, 0, [18, 14, 508, 22], 0);
                let lista = pon("LISTBOX", "", 0x00210101, 0x200, [18, 40, 508, 130], 20);
                for (_, d) in &hay {
                    SendMessageW(lista, 0x180, 0, ancho(&di("{} (hasta el {}), de {}", &[&d.quien, &dia(d.vale.1), &d.emisor])).as_ptr() as isize);
                }
                SendMessageW(lista, 0x194, (900.0 * k) as usize, 0);
                SendMessageW(lista, 0x186, 0, 0);
                pon("STATIC", t("Motivo, si quieres ponerlo:"), 0, 0, [18, 182, 508, 20], 0);
                let motivo = pon("EDIT", "", 0x00010080, 0x200, [18, 204, 508, 26], 21);
                let ve = if con_sitio { pon("BUTTON", t("Que la firma se vea en la página (después haces clic donde la quieras)"), 0x00010003, 0, [18, 242, 508, 24], 22) } else { null_mut() };
                let a_mano = if mano::guardada().is_some() { pon("BUTTON", t("Con mi firma a mano al lado, si se ve"), 0x00010003, 0, [18, if con_sitio { 268 } else { 242 }, 508, 24], 23) } else { null_mut() };
                for c in [ve, a_mano] {
                    if !c.is_null() {
                        SendMessageW(c, 0xF1, 1, 0);
                    }
                }
                pon("BUTTON", t("Firmar"), 0x00010001, 0, [332, 308, 92, 30], 1);
                pon("BUTTON", t("Cancelar"), 0x00010000, 0, [434, 308, 92, 30], 2);
                c.set([lista, motivo, ve, a_mano]);
                lista
            },
            || (*d).hecho,
            |_| {
                let [lista, motivo, ve, a_mano] = c.get();
                let puesta = |c: H| !c.is_null() && SendMessageW(c, 0xF0, 0, 0) == 1;
                (SendMessageW(lista, 0x188, 0, 0), puesta(ve), puesta(a_mano), crate::pregunta::escrito(motivo))
            },
        );
        if !Box::from_raw(d).vale {
            return None;
        }
        r
    };
    if i < 0 || i as usize >= hay.len() {
        return None;
    }
    let (cert, datos) = hay.swap_remove(i as usize);
    ELEGIDO.with(|e| *e.borrow_mut() = Some(Elegido { cert, datos, motivo: motivo.trim().into(), mano: a_mano }));
    Some(ve)
}
/// Se ha pedido firmar con certificado.
pub fn empieza(v: H) {
    campos::acaba(true);
    if !cabe(v) {
        return;
    }
    match elige(v, true) {
        Some(true) => {
            con(|a| {
                a.anotar.util = Util::Certificado;
                a.dice(t("Haz clic donde quieras que se vea la firma. Esc para dejarlo"));
            });
        }
        Some(false) => firma(v, None, None),
        None => {}
    }
}
/// ¿Deja el documento que se firme?
fn cabe(v: H) -> bool {
    let Some(Some(l)) = con(|a| a.vista.as_ref().map(|v| v.libro.clone())) else { return false };
    if l.permiso() == Some(1) {
        avisa(v, t("Quien firmó este documento no dejó que se cambiara nada, ni que se firmara otra vez."), 0x30);
        return false;
    }
    true
}
/// Firma, con lo que se ve en `sitio` o en un campo que ya traía el documento, y lo guarda en otro fichero.
pub fn firma(v: H, sitio: Option<(usize, [f32; 4])>, campo: Option<u32>) {
    if campo.is_some() {
        ELEGIDO.with(|e| *e.borrow_mut() = None);
        if !cabe(v) || elige(v, false).is_none() {
            return;
        }
    }
    let Some(e) = ELEGIDO.with(|e| e.borrow_mut().take()) else { return };
    let Some(Some((l, ruta))) = con(|a| a.vista.as_ref().map(|w| (w.libro.clone(), a.ruta.clone()))) else { return };
    let tallo = ruta.file_stem().map_or(String::new(), |t| t.to_string_lossy().into_owned());
    // el segundo que firma no le pone otro «firmado» detrás
    let nuevo = if tallo.ends_with("(firmado)") { format!("{} 2).pdf", tallo.trim_end_matches(')')) } else { format!("{tallo} (firmado).pdf") };
    let Some(otra) = elige_donde(v, &ruta.with_file_name(nuevo)) else { return };
    if mismo(&otra, &ruta) {
        avisa(v, t("Guárdalo con otro nombre: así te quedas también con el documento sin firmar."), 0x30);
        return;
    }
    let cert = e.cert.der();
    // los de en medio van dentro, para que quien lo reciba no tenga que buscarlos; el de la autoridad ya lo tiene o no se fía de él
    let mas = unsafe { con_cadena(e.cert.0, None, null_mut(), |_, c| c) }.unwrap_or_default();
    let n = mas.len();
    let mut cadena = vec![cert];
    cadena.extend(mas.into_iter().enumerate().skip(1).filter(|(i, _)| i + 1 < n).map(|c| c.1));
    let t = ahora();
    let mut letrero = di("Firmado digitalmente por\n{}\nFecha: {}", &[&e.datos.quien, &hora(t)]);
    if !e.motivo.is_empty() {
        letrero += &di("\nMotivo: {}", &[&e.motivo]);
    }
    let mano = mano::guardada().filter(|_| e.mano);
    let estilo = mano.as_ref().map(|m| m.estilo()).unwrap_or_default();
    let p = Pedido {
        cadena: &cadena,
        campo,
        sitio,
        letrero: &letrero,
        mano: mano.as_ref().map(|m| (&m.trazos[..], m.forma, &estilo)),
        motivo: &e.motivo,
        lugar: "",
        hora: t,
        huso: huso(),
    };
    unsafe { SetCursor(LoadCursorW(null_mut(), 32514)) };
    let r = firma::prepara(l.doc(), &p).and_then(|f| {
        let s = unsafe { pide_firma(v, &e.cert, &f) }?;
        f.acaba(&s)
    });
    match r {
        Ok(cola) => match l.copia_en(&otra, Some(&cola)) {
            Ok(()) => {
                // los cambios que hubiera van en el firmado
                l.doc().guardado();
                con(|a| a.al_abrir = Some(di("Firmado y guardado en «{}»", &[&nombre(&otra)])));
                anotar::sigue_con(v, otra);
            }
            Err(e) => no_se_guarda(v, &e),
        },
        // se ha dejado en la pregunta del PIN
        Err(t) if t.is_empty() => {}
        Err(e) => avisa(v, &di("No se ha podido firmar: {}.", &[&e]), 0x10),
    }
}
/// Le pide a Windows que firme con la clave de ese certificado. Sin texto en el fallo, es que se ha cancelado.
unsafe fn pide_firma(v: H, c: &Suyo, f: &Firmando) -> Result<Vec<u8>, String> {
    let fallo = |n: u32| match n {
        // cancelado, en sus distintas formas
        0x8010006E | 0x80090036 | 1223 => String::new(),
        0x8010006B => t("el PIN no es ese").into(),
        0x8010006C => t("la tarjeta está bloqueada por demasiados PIN equivocados").into(),
        0x8010000C | 0x80100069 => t("no está la tarjeta").into(),
        n => di("Windows no deja usar la clave del certificado ({})", &[&format!("0x{n:08X}")]),
    };
    let (mut k, mut spec, mut suelta) = (0usize, 0u32, 0);
    // las de ahora si puede ser, y si pregunta algo, que sea delante de nuestra ventana
    if CryptAcquireCertificatePrivateKey(c.0, 0x20000 | 0x80, &v as *const H as *const c_void, &mut k, &mut spec, &mut suelta) == 0 {
        return Err(fallo(ultimo_fallo()));
    }
    let h = f.resumen();
    let mut s = vec![0u8; 2048];
    let mut n = s.len() as u32;
    let r;
    if spec == u32::MAX {
        let alg = ancho("SHA256");
        let relleno = RELLENO { alg: alg.as_ptr() };
        let (p, op) = if f.es_curva() { (null(), 0) } else { (&relleno as *const RELLENO as *const c_void, 2) };
        let e = NCryptSignHash(k, p, h.as_ptr(), 32, s.as_mut_ptr(), n, &mut n, op);
        r = if e == 0 { Ok(()) } else { Err(fallo(e as u32)) };
        if suelta != 0 {
            NCryptFreeObject(k);
        }
    } else {
        // las de antes, que dan la firma con los bytes del revés
        let mut firma = |k: usize| {
            let mut o = 0;
            n = s.len() as u32;
            let bien = CryptCreateHash(k, 0x800C, 0, 0, &mut o) != 0 && CryptSetHashParam(o, 2, h.as_ptr(), 0) != 0 && CryptSignHashW(o, spec, null(), 0, s.as_mut_ptr(), &mut n) != 0;
            let e = ultimo_fallo();
            if o != 0 {
                CryptDestroyHash(o);
            }
            if bien { Ok(()) } else { Err(e) }
        };
        let mut e = firma(k);
        // las claves guardadas por el proveedor más viejo no saben de SHA-256: el nuevo abre las mismas y sí sabe
        if let (Err(0x80090008), Some(k)) = (e, al_nuevo(c)) {
            e = firma(k);
            CryptReleaseContext(k, 0);
        }
        r = e.map_err(fallo);
        if suelta != 0 {
            CryptReleaseContext(k, 0);
        }
        s[..n as usize].reverse();
    }
    r.map(|()| {
        s.truncate(n as usize);
        s
    })
}
/// La clave de un certificado, abierta con el proveedor de Windows que sabe de SHA-256.
unsafe fn al_nuevo(c: &Suyo) -> Option<usize> {
    let mut n = 0;
    CertGetCertificateContextProperty(c.0, 2, null_mut(), &mut n);
    // en palabras de ocho, para que quede bien puesto en memoria
    let mut b = vec![0u64; n as usize / 8 + 1];
    if n as usize <= std::mem::size_of::<CRYPT_KEY_PROV_INFO>() || CertGetCertificateContextProperty(c.0, 2, b.as_mut_ptr() as *mut c_void, &mut n) == 0 {
        return None;
    }
    let i = &*(b.as_ptr() as *const CRYPT_KEY_PROV_INFO);
    let mut k = 0;
    // 0x20: la del equipo, no la del usuario
    (CryptAcquireContextW(&mut k, i.caja, ancho("Microsoft Enhanced RSA and AES Cryptographic Provider").as_ptr(), 24, i.opciones & 0x20) != 0).then_some(k)
}
fn ultimo_fallo() -> u32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0) as u32
}

// ---- mirar ----

/// Lo que dice Windows del certificado de una firma.
fn se_fia(f: &Firma) -> &'static str {
    let Some(c) = f.cadena.first() else { return t("no trae certificado") };
    let fallos = unsafe {
        let s = CertOpenStore(2 as *const u8, 0, 0, 0, null());
        for c in &f.cadena {
            CertAddEncodedCertificateToStore(s, X509, c.as_ptr(), c.len() as u32, 1, null_mut());
        }
        let x = Suyo(CertCreateCertificateContext(X509, c.as_ptr(), c.len() as u32));
        // que valiera cuando se firmó; la hora es la que dice quien firma, salvo que lleve sello
        let r = if x.0.is_null() { None } else { con_cadena(x.0, f.sello.or(f.hora), s, |f, _| f) };
        CertCloseStore(s, 0);
        r
    };
    match fallos {
        Some(0) => t("de confianza para Windows"),
        Some(f) if f & 1 != 0 => t("caducado o aún sin validez cuando se firmó"),
        Some(f) if f & 0x4 != 0 => t("revocado"),
        Some(f) if f & 0x10020 != 0 => t("de una autoridad que Windows no conoce: no se puede asegurar quién es"),
        _ => t("no se ha podido comprobar"),
    }
}
/// Cuenta las firmas que trae el documento.
pub fn ensena(v: H) {
    let Some(Some(l)) = con(|a| a.vista.as_ref().map(|v| v.libro.clone())) else { return };
    unsafe { SetCursor(LoadCursorW(null_mut(), 32514)) };
    let f = l.firmas();
    if f.is_empty() {
        avisa(v, t("Este documento no tiene firmas digitales."), 0x40);
        return;
    }
    let mal = f.iter().any(|f| f.estado == Estado::Alterada || f.despues == Despues::Paginas);
    let mut dice: Vec<String> = f.iter().map(cuenta).collect();
    if f.iter().any(|f| !f.solo_hora) {
        dice.push(t("No se ha preguntado a las autoridades si alguno de los certificados se anuló después.").into());
    }
    avisa(v, &dice.join("\n\n"), if mal { 0x30 } else { 0x40 });
}
fn cuenta(f: &Firma) -> String {
    let quien = if f.quien.is_empty() { t("alguien sin nombre") } else { &f.quien };
    let mut dice = if f.solo_hora { di("SELLO DE TIEMPO de {}", &[&quien]) } else { di("FIRMADO POR {}", &[&quien]) };
    dice += match (f.estado, f.despues) {
        (Estado::Alterada, _) => t("\nNO VALE: el documento se ha cambiado después de firmarlo, o la firma está dañada."),
        (Estado::NoSeSabe, _) => t("\nEstá hecha de una forma que Folium no sabe comprobar."),
        (_, Despues::Nada) => t("\nBien: el documento no se ha cambiado desde que se firmó."),
        (_, Despues::Encima) => t("\nBien: lo que se firmó sigue igual. Después se han añadido otras firmas, notas o datos en los campos."),
        (_, Despues::Paginas) => t("\nOJO: después de firmarlo se ha cambiado lo que dicen las páginas."),
    };
    if f.estado != Estado::Alterada {
        dice += &di("\nCertificado: {}", &[&se_fia(f)]);
        if !f.emisor.is_empty() {
            dice += &di(" (lo da {})", &[&f.emisor]);
        }
    }
    match (f.sello, f.hora) {
        (Some(s), _) => dice += &di("\nFecha: {}, con sello de tiempo", &[&hora(s)]),
        (_, Some(s)) => dice += &di("\nFecha: {}, según el equipo de quien firmó", &[&hora(s)]),
        _ => {}
    }
    for (k, x) in [(t("Motivo"), &f.motivo), (t("Lugar"), &f.lugar)] {
        if !x.trim().is_empty() {
            dice += &format!("\n{k}: {}", x.trim());
        }
    }
    dice
}
