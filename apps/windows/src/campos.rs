//! Escribir en un campo del documento: un recuadro de Windows justo encima.
use crate::anotar;
use crate::api::*;
use crate::app;
use crate::ordenes::tecla;
use folium_core::formulario::{Campo, Tipo, Valor};
use std::cell::RefCell;
use std::ptr::{null, null_mut};

struct Abierto {
    v: H,
    de_antes: isize,
    fuente: H,
    /// Lo que mide la letra con que se hizo la fuente, en píxeles.
    alto: i32,
    pagina: usize,
    campo: Campo,
}
thread_local! {
    static ABIERTO: RefCell<Option<Abierto>> = const { RefCell::new(None) };
}
fn con<R>(f: impl FnOnce(&mut Abierto) -> R) -> Option<R> {
    ABIERTO.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}
fn varios(c: &Campo) -> bool {
    matches!(c.tipo, Tipo::Texto { varios: true, .. })
}

unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    let Some((antes, pagina, campo)) = con(|b| (b.de_antes, b.pagina, b.campo.clone())) else { return DefWindowProcW(v, m, w, l) };
    let padre = GetParent(v);
    let (ctrl, mayus) = (GetKeyState(VK_CONTROL as i32) < 0, GetKeyState(VK_SHIFT as i32) < 0);
    match (m, w) {
        (WM_KEYDOWN, VK_ESCAPE) => {
            acaba(false);
            SetFocus(padre);
            return 0;
        }
        (WM_KEYDOWN, VK_RETURN) if !varios(&campo) || ctrl => {
            acaba(true);
            SetFocus(padre);
            return 0;
        }
        (WM_KEYDOWN, VK_TAB) => {
            acaba(true);
            siguiente(padre, pagina, campo.id, !mayus);
            return 0;
        }
        (WM_KEYDOWN, VK_A) if ctrl => {
            SendMessageW(v, EM_SETSEL, 0, -1);
            return 0;
        }
        (WM_KEYDOWN, VK_S | VK_P) if ctrl => {
            acaba(true);
            SetFocus(padre);
            tecla(padre, w);
            return 0;
        }
        // sin pitidos
        (WM_CHAR, 0x09 | 0x1B | 1 | 16 | 19) => return 0,
        (WM_CHAR, 0x0D | 0x0A) if !varios(&campo) || ctrl => return 0,
        (WM_MOUSEWHEEL, _) => return SendMessageW(padre, m, w, l),
        (WM_KILLFOCUS, _) => {
            let r = CallWindowProcW(antes, v, m, w, l);
            acaba(true);
            return r;
        }
        _ => {}
    }
    CallWindowProcW(antes, v, m, w, l)
}
/// Pasa a escribir en el campo de detrás o en el de delante.
pub fn siguiente(v: H, pagina: usize, id: u32, adelante: bool) {
    let (mut i, mut id) = (pagina, id);
    for _ in 0..200 {
        let Some(Some((p, c))) = app::con(|a| a.vista.as_ref().and_then(|v| v.campo_tras(i, id, adelante))) else { return };
        if matches!(c.tipo, Tipo::Texto { .. }) {
            return anotar::abre_campo(v, p, &c, None);
        }
        (i, id) = (p, c.id);
    }
}

pub fn abre(padre: H, pagina: usize, c: &Campo) {
    acaba(true);
    let Tipo::Texto { varios, clave, tope } = c.tipo else { return };
    unsafe {
        let inst = GetModuleHandleW(null());
        // sin borde visible no se sabría que se está escribiendo
        let estilo = 0x50800000 | if varios { 0x1044 } else { 0x80 } | if clave { 0x20 } else { 0 };
        let v = CreateWindowExW(0, ancho("EDIT").as_ptr(), ancho(&c.valor.replace('\n', "\r\n")).as_ptr(), estilo, 0, 0, 10, 10, padre, 11 as H, inst, null_mut());
        if v.is_null() {
            return;
        }
        SendMessageW(v, EM_LIMITTEXT, tope.unwrap_or(0), 0);
        let de_antes = SetWindowLongPtrW(v, -4, proc_ as *const () as isize);
        ABIERTO.with(|b| *b.borrow_mut() = Some(Abierto { v, de_antes, fuente: null_mut(), alto: 0, pagina, campo: c.clone() }));
        coloca();
        SetFocus(v);
        SendMessageW(v, EM_SETSEL, 0, -1);
    }
}
/// Lo lleva encima de su campo, que se mueve con la página.
pub fn coloca() {
    let Some((v, pagina, campo, alto)) = con(|b| (b.v, b.pagina, b.campo.clone(), b.alto)) else { return };
    let Some(Some((c, e, izq, arr))) = app::con(|a| a.vista.as_ref().map(|v| (v.en_ventana(pagina, campo.caja), v.escala(), a.izq(), a.arr()))) else { return };
    unsafe {
        let (w, h) = ((c[2] - c[0]).max(40.0) as i32 + 2, (c[3] - c[1]).max(14.0) as i32 + 2);
        let nuevo = ((campo.letra as f64 * e) as i32).clamp(9, (h - 4).max(9));
        if nuevo != alto {
            let f = CreateFontW(-nuevo, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Arial").as_ptr());
            let vieja = con(|b| {
                b.alto = nuevo;
                std::mem::replace(&mut b.fuente, f)
            });
            SendMessageW(v, WM_SETFONT, f as usize, 1);
            if let Some(f) = vieja.filter(|f| !f.is_null()) {
                DeleteObject(f);
            }
        }
        SetWindowPos(v, null_mut(), c[0] as i32 + izq - 1, c[1] as i32 + arr - 1, w, h, 0x14);
    }
}
/// Deja de escribir; si `vale`, lo escrito se queda en el campo.
pub fn acaba(vale: bool) {
    // se saca antes de tocar nada: al destruir el recuadro vuelve a entrar aquí
    let Some(a) = ABIERTO.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.take())) else { return };
    unsafe {
        // y desde aquí contesta él solo: lo nuestro ya no sabe cuál es
        SetWindowLongPtrW(a.v, -4, a.de_antes);
        let n = GetWindowTextLengthW(a.v).max(0) as usize;
        let mut t = vec![0u16; n + 1];
        let n = GetWindowTextW(a.v, t.as_mut_ptr(), t.len() as i32).max(0) as usize;
        let t = String::from_utf16_lossy(&t[..n]).replace("\r\n", "\n");
        DestroyWindow(a.v);
        if !a.fuente.is_null() {
            DeleteObject(a.fuente);
        }
        if vale && t != a.campo.valor {
            anotar::rellena(a.campo.id, &Valor::Texto(&t));
        }
        InvalidateRect(app::con(|a| a.v).unwrap_or(null_mut()), null(), 0);
    }
}
