//! Una ventanita que pide un texto: la contraseña o el número de página.
use crate::api::*;
use crate::idioma::t;
use std::ptr::{null, null_mut};

struct Datos {
    hecho: bool,
    vale: bool,
    /// Lo que pone cada botón de los de escribir deprisa.
    rapidos: Vec<String>,
}
/// El primero de esos botones.
const RAPIDO: usize = 20;

unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    let d = GetWindowLongPtrW(v, -21) as *mut Datos;
    match m {
        // botones: 1, aceptar; 2, cancelar
        WM_COMMAND if !d.is_null() && (w & 0xffff == 1 || w & 0xffff == 2) => {
            (*d).hecho = true;
            (*d).vale = w & 0xffff == 1;
            0
        }
        // lo escribe donde esté el cursor, y se sigue escribiendo
        WM_COMMAND if !d.is_null() && (RAPIDO..RAPIDO + (&(*d).rapidos).len()).contains(&(w & 0xffff)) => {
            let campo = GetDlgItem(v, 10);
            SendMessageW(campo, EM_REPLACESEL, 1, ancho(&(&(*d).rapidos)[(w & 0xffff) - RAPIDO]).as_ptr() as isize);
            SetFocus(campo);
            0
        }
        WM_CLOSE if !d.is_null() => {
            (*d).hecho = true;
            0
        }
        _ => DefWindowProcW(v, m, w, l),
    }
}

/// Hace algo con cada control: clase, letrero, estilo, estilo extendido, sitio y número.
pub type Pon<'a> = dyn Fn(&str, &str, u32, u32, [i32; 4], usize) -> H + 'a;

/// Una ventana que no deja tocar la de detrás. `monta` pone los controles y dice cuál empieza con el foco; se cierra cuando `hecho` lo
/// diga, y `acaba` la ve por última vez.
#[allow(clippy::too_many_arguments)]
pub unsafe fn dialogo<R>(padre: H, titulo: &str, clase: &str, proc_: Proc, dato: isize, (w, h): (i32, i32), k: f64, monta: impl FnOnce(H, &Pon) -> H, hecho: impl Fn() -> bool, acaba: impl FnOnce(H) -> R) -> R {
    let inst = GetModuleHandleW(null());
    let (clase_de, clase) = (clase, ancho(clase));
    let c = WNDCLASSEXW {
        tam: std::mem::size_of::<WNDCLASSEXW>() as u32,
        estilo: 0,
        proc_,
        mas_clase: 0,
        mas_ventana: 0,
        inst,
        icono: null_mut(),
        cursor: LoadCursorW(null_mut(), 32512),
        fondo: 16 as H, // el color de los diálogos
        menu: null(),
        nombre: clase.as_ptr(),
        icono_peq: null_mut(),
    };
    RegisterClassExW(&c);
    let e = |x: i32| (x as f64 * k).round() as i32;
    let mut r = RECT::default();
    GetWindowRect(padre, &mut r);
    let (w, h) = (e(w), e(h));
    let v = CreateWindowExW(1, clase.as_ptr(), ancho(titulo).as_ptr(), 0x80C80000, ((r.x0 + r.x1 - w) / 2).max(0), ((r.y0 + r.y1 - h) / 2).max(0), w, h, padre, null_mut(), inst, null_mut());
    SetWindowLongPtrW(v, -21, dato);
    let fuente = CreateFontW(-e(14), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
    let pon = |clase: &str, t: &str, est: u32, ex: u32, s: [i32; 4], id: usize| {
        let c = CreateWindowExW(ex, ancho(clase).as_ptr(), ancho(t).as_ptr(), 0x50000000 | est, e(s[0]), e(s[1]), e(s[2]), e(s[3]), v, id as H, inst, null_mut());
        SendMessageW(c, WM_SETFONT, fuente as usize, 1);
        c
    };
    let foco = monta(v, &pon);
    EnableWindow(padre, 0);
    ShowWindow(v, 5);
    SetFocus(if foco.is_null() { v } else { foco });
    let mut m: MSG = std::mem::zeroed();
    while !hecho() && GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
        // Intro en el campo acepta: lo de buscar el botón solo va bien en los diálogos de los de Windows
        if m.m == WM_KEYDOWN && m.w == 13 && clase_de == "FoliumPregunta" && m.v == foco && GetWindowLongPtrW(foco, -16) & 0x1000 == 0 && GetKeyState(17) >= 0 {
            SendMessageW(v, WM_COMMAND, 1, 0);
        } else if IsDialogMessageW(v, &m) == 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    if m.m == WM_QUIT {
        // era el final del programa
        PostQuitMessage(m.w as i32);
    }
    let r = acaba(v);
    EnableWindow(padre, 1);
    SetForegroundWindow(padre);
    SetWindowLongPtrW(v, -21, 0);
    DestroyWindow(v);
    DeleteObject(fuente);
    r
}
/// Todo lo que hay escrito en un control.
pub fn escrito(c: H) -> String {
    unsafe {
        let mut t = vec![0u16; GetWindowTextLengthW(c).max(0) as usize + 1];
        let n = GetWindowTextW(c, t.as_mut_ptr(), t.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&t[..n])
    }
}

/// `clave`: los caracteres no se ven; `numero`: solo cifras.
pub fn pregunta(padre: H, titulo: &str, texto: &str, ini: &str, clave: bool, numero: bool, k: f64) -> Option<String> {
    pide(padre, titulo, texto, ini, 0x80 | if clave { 0x20 } else { 0 } | if numero { 0x2000 } else { 0 }, 0, &[], k)
}
/// Con varios renglones.
pub fn pregunta_larga(padre: H, titulo: &str, texto: &str, ini: &str, k: f64) -> Option<String> {
    pide(padre, titulo, texto, &ini.replace('\n', "\r\n"), 0x00200000 | 0x1044, 140, &[], k).map(|t| t.replace("\r\n", "\n"))
}
/// Lo que se va a escribir encima de una página. Intro lo deja puesto, y Ctrl+Intro pasa de renglón. `rapidos`: lo que pone en cada botón
/// y lo que escribe.
pub fn pregunta_letrero(padre: H, titulo: &str, ini: &str, rapidos: &[(String, String)], k: f64) -> Option<String> {
    pide(padre, titulo, t("Ctrl+Intro, para otro renglón"), &ini.replace('\n', "\r\n"), 0x0044, 48, rapidos, k).map(|t| t.replace("\r\n", "\n"))
}
#[allow(clippy::too_many_arguments)]
fn pide(padre: H, titulo: &str, texto: &str, ini: &str, estilo: u32, mas: i32, rapidos: &[(String, String)], k: f64) -> Option<String> {
    let d = Box::into_raw(Box::new(Datos { hecho: false, vale: false, rapidos: rapidos.iter().map(|r| r.1.clone()).collect() }));
    // sin letrero, el campo sube a su sitio
    let dos = texto.chars().count() > 46;
    let y = if texto.is_empty() { 14 } else if dos { 58 } else { 40 };
    let bajo = mas + if rapidos.is_empty() { 0 } else { 38 };
    // SAFETY: `d` vive hasta que la ventana se destruye, que es antes de recogerlo
    unsafe {
        let campo = std::cell::Cell::new(null_mut());
        let t = dialogo(
            padre,
            titulo,
            "FoliumPregunta",
            proc_,
            d as isize,
            (380, 130 + y + bajo),
            k,
            |_, pon| {
                if !texto.is_empty() {
                    pon("STATIC", texto, 0, 0, [18, 14, 328, if dos { 40 } else { 22 }], 0);
                }
                let c = pon("EDIT", ini, 0x00010000 | estilo, 0x200, [18, y, 328, 26 + mas], 10);
                let mut x = 18;
                for (i, (t, _)) in rapidos.iter().enumerate() {
                    let w = (t.chars().count() as i32 * 8 + 22).clamp(44, 120).min(346 - x);
                    if w >= 44 {
                        pon("BUTTON", &t.replace('&', "&&"), 0x00010000, 0, [x, y + 36 + mas, w, 28], RAPIDO + i);
                        x += w + 8;
                    }
                }
                pon("BUTTON", t("Aceptar"), 0x00010001, 0, [152, y + 44 + bajo, 92, 28], 1);
                pon("BUTTON", t("Cancelar"), 0x00010000, 0, [254, y + 44 + bajo, 92, 28], 2);
                // lo corto se cambia entero; en lo largo se sigue por el final
                SendMessageW(c, EM_SETSEL, if mas > 0 { ini.encode_utf16().count() } else { 0 }, -1);
                campo.set(c);
                c
            },
            || (*d).hecho,
            |_| escrito(campo.get()),
        );
        Box::from_raw(d).vale.then_some(t)
    }
}
