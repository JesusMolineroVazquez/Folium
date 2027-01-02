//! Instalar Folium para quien lo usa, sin permisos de administrador: se copia a su carpeta de programas, sale en el menú Inicio y Windows lo
//! ofrece para abrir los PDF.
//!
//! El instalador es el mismo ejecutable con otro nombre.
use crate::api::*;
use crate::idioma::{di, t};
use std::ffi::{c_void, OsString};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

const TU: H = 0x80000001u32 as i32 as isize as H;
#[link(name = "advapi32")]
extern "system" {
    fn RegSetKeyValueW(raiz: H, clave: *const u16, n: *const u16, tipo: u32, d: *const c_void, l: u32) -> i32;
    fn RegDeleteTreeW(raiz: H, clave: *const u16) -> i32;
    fn RegDeleteKeyValueW(raiz: H, clave: *const u16, n: *const u16) -> i32;
}
#[repr(C)]
struct GUID(u32, u16, u16, [u8; 8]);
#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(r: H, c: u32) -> i32;
    fn CoCreateInstance(c: *const GUID, f: H, donde: u32, i: *const GUID, o: *mut H) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    fn SHChangeNotify(que: i32, como: u32, a: H, b: H);
}

/// La clase de documento, y lo que se escribe en el registro de este usuario.
const CLASE: &str = "Folium.pdf";
const CLASES: &str = "Software\\Classes";
const CAPACIDADES: &str = "Software\\Folium\\Capabilities";
const QUITAR: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Folium";

const VIEJO: &str = "Folium.viejo.exe";
fn carpeta() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Programs").join("Folium"))
}
fn instalado() -> Option<PathBuf> {
    carpeta().map(|c| c.join("Folium.exe"))
}
fn acceso() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Microsoft\\Windows\\Start Menu\\Programs\\Folium.lnk"))
}
/// ¿Es este el que está instalado?
fn soy_yo() -> bool {
    matches!((std::env::current_exe().and_then(|e| e.canonicalize()), instalado().map(|e| e.canonicalize())), (Ok(a), Some(Ok(b))) if a == b)
}
/// Hay algo que instalar: este no es el instalado.
pub fn se_puede() -> bool {
    !soy_yo()
}

/// Si se ha llamado para instalar o para quitar, lo hace y dice que ya está.
pub fn manda(args: &[OsString]) -> bool {
    let nombre = std::env::current_exe().ok().and_then(|e| e.file_stem().map(|n| n.to_string_lossy().to_lowercase())).unwrap_or_default();
    let es = |n: &str| args.first().is_some_and(|a| a == n);
    if es("--desinstala") {
        quita();
        return true;
    }
    if es("--instala") || args.is_empty() && nombre.starts_with("folium-instalador") {
        // desde la misma ventana que lo pregunta se puede pasar a leer
        if pregunta_e_instala(null_mut()) {
            if let Some(e) = instalado() {
                let _ = std::process::Command::new(e).spawn();
            }
        }
        return true;
    }
    false
}
pub fn pregunta(v: H) {
    pregunta_e_instala(v);
}
fn caja(v: H, t: &str, tipo: u32) -> i32 {
    unsafe { MessageBoxW(v, ancho(t).as_ptr(), ancho("Folium").as_ptr(), tipo) }
}
fn pregunta_e_instala(v: H) -> bool {
    let que = di("Se va a instalar Folium {} solo para ti, sin permisos de administrador. Saldrá en el menú Inicio, y Windows te lo ofrecerá para abrir los PDF.\n\n¿Lo instalo?", &[&env!("CARGO_PKG_VERSION")]);
    if caja(v, &que, 0x24) != 6 {
        return false;
    }
    match instala() {
        Ok(()) => {
            if caja(v, t("Folium está instalado.\n\n¿Quieres que sea quien abra siempre los PDF? Windows te enseñará dónde elegirlo."), 0x24) == 6 {
                ajustes_de_windows(v);
            }
            true
        }
        Err(e) => {
            caja(v, &di("No se ha podido instalar.\n\n{}", &[&e]), 0x10);
            false
        }
    }
}
/// Windows no deja que lo elija un programa: se abre su ventana por donde sale Folium.
fn ajustes_de_windows(v: H) {
    unsafe { ShellExecuteW(v, ancho("open").as_ptr(), ancho("ms-settings:defaultapps?registeredAppUser=Folium").as_ptr(), null(), null(), 1) };
}
pub fn por_defecto(v: H) {
    if soy_yo() {
        ajustes_de_windows(v);
    } else if instalado().is_some_and(|e| e.exists()) {
        ajustes_de_windows(v);
    } else {
        pregunta_e_instala(v);
    }
}

fn pon(clave: &str, n: &str, dice: &str) -> std::io::Result<()> {
    let d = ancho(dice);
    bien(unsafe { RegSetKeyValueW(TU, ancho(clave).as_ptr(), ancho(n).as_ptr(), 1, d.as_ptr() as *const c_void, d.len() as u32 * 2) })
}
fn pon_numero(clave: &str, n: &str, dice: u32) -> std::io::Result<()> {
    bien(unsafe { RegSetKeyValueW(TU, ancho(clave).as_ptr(), ancho(n).as_ptr(), 4, &dice as *const u32 as *const c_void, 4) })
}
fn bien(e: i32) -> std::io::Result<()> {
    if e == 0 {
        Ok(())
    } else {
        Err(std::io::Error::from_raw_os_error(e))
    }
}

fn instala() -> std::io::Result<()> {
    let falta = || std::io::Error::from(std::io::ErrorKind::NotFound);
    let (c, exe) = (carpeta().ok_or_else(falta)?, instalado().ok_or_else(falta)?);
    std::fs::create_dir_all(&c)?;
    if !soy_yo() {
        // el que hubiera puede estar abierto: no se puede machacar, pero sí cambiar de nombre
        let viejo = c.join(VIEJO);
        let _ = std::fs::remove_file(&viejo);
        let habia = std::fs::rename(&exe, &viejo).is_ok();
        if let Err(e) = std::fs::read(std::env::current_exe()?).and_then(|b| std::fs::write(&exe, b)) {
            if habia {
                let _ = std::fs::remove_file(&exe).and(std::fs::rename(&viejo, &exe));
            }
            return Err(e);
        }
        let _ = std::fs::remove_file(&viejo);
    }
    let e = exe.display().to_string();
    let (abre, icono) = (format!("\"{e}\" \"%1\""), format!("\"{e}\",0"));
    let documento = format!("{CLASES}\\{CLASE}");
    pon(&documento, "", t("Documento PDF"))?;
    pon(&format!("{documento}\\DefaultIcon"), "", &icono)?;
    pon(&format!("{documento}\\shell\\open\\command"), "", &abre)?;
    pon(&format!("{CLASES}\\.pdf\\OpenWithProgids"), CLASE, "")?;
    let programa = format!("{CLASES}\\Applications\\Folium.exe");
    pon(&programa, "FriendlyAppName", "Folium")?;
    pon(&format!("{programa}\\shell\\open\\command"), "", &abre)?;
    pon(&format!("{programa}\\SupportedTypes"), ".pdf", "")?;
    pon(CAPACIDADES, "ApplicationName", "Folium")?;
    pon(CAPACIDADES, "ApplicationDescription", t("Lector de PDF con motor propio."))?;
    pon(CAPACIDADES, "ApplicationIcon", &icono)?;
    pon(&format!("{CAPACIDADES}\\FileAssociations"), ".pdf", CLASE)?;
    pon("Software\\RegisteredApplications", "Folium", CAPACIDADES)?;
    pon(QUITAR, "DisplayName", "Folium")?;
    pon(QUITAR, "DisplayVersion", env!("CARGO_PKG_VERSION"))?;
    pon(QUITAR, "Publisher", "Folium")?;
    pon(QUITAR, "DisplayIcon", &icono)?;
    pon(QUITAR, "InstallLocation", &c.display().to_string())?;
    pon(QUITAR, "UninstallString", &format!("\"{e}\" --desinstala"))?;
    pon_numero(QUITAR, "NoModify", 1)?;
    pon_numero(QUITAR, "NoRepair", 1)?;
    pon_numero(QUITAR, "EstimatedSize", (std::fs::metadata(&exe)?.len() / 1024) as u32)?;
    // sin él también se puede usar
    if let Some(a) = acceso() {
        unsafe { haz_acceso(&exe, &a) };
    }
    avisa();
    Ok(())
}
/// Que el explorador se entere de quién abre qué.
fn avisa() {
    unsafe { SHChangeNotify(0x08000000, 0, null_mut(), null_mut()) };
}
/// Un acceso directo a `exe` en `donde`.
unsafe fn haz_acceso(exe: &Path, donde: &Path) -> Option<()> {
    const ENLACE: GUID = GUID(0x00021401, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    const SU_TABLA: GUID = GUID(0x000214F9, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    const FICHERO: GUID = GUID(0x0000010B, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    macro_rules! llama {
        ($o:expr, $n:expr, $($t:ty),* => $($a:expr),*) => {{
            let tabla = *($o as *const *const *const c_void);
            std::mem::transmute::<*const c_void, unsafe extern "system" fn(H $(, $t)*) -> i32>(*tabla.add($n))($o $(, $a)*)
        }};
    }
    CoInitializeEx(null_mut(), 2);
    let (mut o, mut f) = (null_mut(), null_mut());
    if CoCreateInstance(&ENLACE, null_mut(), 1, &SU_TABLA, &mut o) < 0 {
        return None;
    }
    let (exe, donde) = (ancho(&exe.display().to_string()), ancho(&donde.display().to_string()));
    llama!(o, 20, *const u16 => exe.as_ptr());
    llama!(o, 17, *const u16, i32 => exe.as_ptr(), 0);
    let mut bien = false;
    if llama!(o, 0, *const GUID, *mut H => &FICHERO, &mut f) >= 0 {
        bien = llama!(f, 6, *const u16, i32 => donde.as_ptr(), 1) >= 0;
        llama!(f, 2, => );
    }
    llama!(o, 2, => );
    bien.then_some(())
}

/// Quita lo que puso `instala`. Los ajustes y los últimos documentos se quedan, por si se vuelve a instalar.
fn quita() {
    if caja(null_mut(), t("¿Quitar Folium de este equipo? Tus documentos no se tocan."), 0x124) != 6 {
        return;
    }
    // con una ventana abierta no se puede borrar
    while unsafe { !FindWindowW(ancho("Folium").as_ptr(), null()).is_null() } {
        if caja(null_mut(), t("Cierra antes las ventanas de Folium que tengas abiertas."), 0x31) != 1 {
            return;
        }
    }
    unsafe {
        for c in [format!("{CLASES}\\{CLASE}"), format!("{CLASES}\\Applications\\Folium.exe"), "Software\\Folium".into(), QUITAR.into()] {
            RegDeleteTreeW(TU, ancho(&c).as_ptr());
        }
        RegDeleteKeyValueW(TU, ancho(&format!("{CLASES}\\.pdf\\OpenWithProgids")).as_ptr(), ancho(CLASE).as_ptr());
        RegDeleteKeyValueW(TU, ancho("Software\\RegisteredApplications").as_ptr(), ancho("Folium").as_ptr());
    }
    if let Some(a) = acceso() {
        let _ = std::fs::remove_file(a);
    }
    avisa();
    caja(null_mut(), t("Folium ya no está instalado."), 0x40);
    // un programa no puede borrarse a sí mismo mientras funciona: se encarga otro, un momento después. Solo se borra lo que se puso
    if let (true, Some(c), Some(e)) = (soy_yo(), carpeta(), instalado()) {
        use std::os::windows::process::CommandExt;
        let orden = format!("/d /c ping -n 3 127.0.0.1 >nul & del /q \"{}\" \"{}\" & rmdir \"{}\"", e.display(), c.join(VIEJO).display(), c.display());
        let _ = std::process::Command::new("cmd.exe").raw_arg(orden).creation_flags(0x08000000).current_dir(std::env::temp_dir()).spawn();
    }
}
