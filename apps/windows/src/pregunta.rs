//! Una ventanita que pide un texto: la contraseña o el número de página.
use crate::api::*;
use std::ptr::{null, null_mut};

struct Datos {
    hecho: bool,
    vale: bool,
}

unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    let d = GetWindowLongPtrW(v, -21) as *mut Datos;
    match m {
        // botones: 1, aceptar; 2, cancelar
        WM_COMMAND if !d.is_null() && (w & 0xffff == 1 || w & 0xffff == 2) => {
            (*d).hecho = true;
            (*d).vale = w & 0xffff == 1;
            0
        }
        WM_CLOSE if !d.is_null() => {
            (*d).hecho = true;
            0
        }
        _ => DefWindowProcW(v, m, w, l),
    }
}

/// `clave`: los caracteres no se ven; `numero`: solo cifras.
pub fn pregunta(padre: H, titulo: &str, texto: &str, ini: &str, clave: bool, numero: bool, k: f64) -> Option<String> {
    unsafe {
        let inst = GetModuleHandleW(null());
        let clase = ancho("FoliumPregunta");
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
        let (w, h) = (e(380), e(170));
        let v = CreateWindowExW(1, clase.as_ptr(), ancho(titulo).as_ptr(), 0x80C80000, (r.x0 + r.x1 - w) / 2, (r.y0 + r.y1 - h) / 2, w, h, padre, null_mut(), inst, null_mut());
        let mut d = Datos { hecho: false, vale: false };
        SetWindowLongPtrW(v, -21, &mut d as *mut _ as isize);
        let fuente = CreateFontW(-e(14), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
        let pon = |clase: &str, t: &str, est: u32, ex: u32, x: i32, y: i32, w: i32, h: i32, id: usize| {
            let c = CreateWindowExW(ex, ancho(clase).as_ptr(), ancho(t).as_ptr(), 0x50000000 | est, e(x), e(y), e(w), e(h), v, id as H, inst, null_mut());
            SendMessageW(c, WM_SETFONT, fuente as usize, 1);
            c
        };
        pon("STATIC", texto, 0, 0, 18, 14, 330, 22, 0);
        let campo = pon("EDIT", ini, 0x00010080 | if clave { 0x20 } else { 0 } | if numero { 0x2000 } else { 0 }, 0x200, 18, 40, 328, 26, 10);
        pon("BUTTON", "Aceptar", 0x00010001, 0, 152, 84, 92, 28, 1);
        pon("BUTTON", "Cancelar", 0x00010000, 0, 254, 84, 92, 28, 2);
        EnableWindow(padre, 0);
        ShowWindow(v, 5);
        SetFocus(campo);
        SendMessageW(campo, EM_SETSEL, 0, -1);
        let mut m: MSG = std::mem::zeroed();
        while !d.hecho && GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            if IsDialogMessageW(v, &m) == 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        if m.m == WM_QUIT {
            // era el final del programa
            PostQuitMessage(m.w as i32);
        }
        let mut t = [0u16; 512];
        let n = GetWindowTextW(campo, t.as_mut_ptr(), 512).max(0) as usize;
        EnableWindow(padre, 1);
        SetForegroundWindow(padre);
        DestroyWindow(v);
        DeleteObject(fuente);
        d.vale.then(|| String::from_utf16_lossy(&t[..n]))
    }
}
