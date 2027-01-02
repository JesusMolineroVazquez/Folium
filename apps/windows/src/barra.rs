//! La barra de buscar: arriba a la derecha, encima del documento.
use crate::api::*;
use crate::ordenes::{orden, tecla, LISTA};
use crate::app::{buscar, cierra_barra, con as con_app, salta};
use std::cell::RefCell;
use std::ptr::{null, null_mut};

/// Medidas sin escalar.
const ANCHO: i32 = 404;
const ALTO: i32 = 44;
const BOTON: i32 = 32;
const RELOJ: usize = 1;

struct Barra {
    v: H,
    campo: H,
    de_antes: isize,
    fuente: H,
    pincel: H,
    k: f64,
    noche: bool,
    cuenta: String,
    /// El botón que tiene el ratón encima.
    encima: Option<usize>,
}
thread_local! {
    static BARRA: RefCell<Option<Barra>> = const { RefCell::new(None) };
}
fn con<R>(f: impl FnOnce(&mut Barra) -> R) -> Option<R> {
    BARRA.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}
impl Barra {
    fn e(&self, x: i32) -> i32 {
        (x as f64 * self.k).round() as i32
    }
    /// Anterior, siguiente, la lista y cerrar.
    fn boton(&self, i: usize) -> RECT {
        let x = ANCHO - 6 - BOTON * (4 - i as i32);
        RECT { x0: self.e(x), y0: self.e((ALTO - BOTON) / 2), x1: self.e(x + BOTON), y1: self.e((ALTO + BOTON) / 2) }
    }
    fn en(&self, x: i32, y: i32) -> Option<usize> {
        (0..4).find(|i| {
            let r = self.boton(*i);
            (r.x0..r.x1).contains(&x) && (r.y0..r.y1).contains(&y)
        })
    }
    /// Papel, letra, letra floja, borde y botón con el ratón encima.
    fn colores(&self) -> [u32; 5] {
        if self.noche {
            [0x2B2928, 0xE8E8E8, 0xA8A4A0, 0x4A4644, 0x45413F]
        } else {
            [0xFFFFFF, 0x202020, 0x6E6A66, 0xD0CCC8, 0xEDEAE8]
        }
    }
    unsafe fn pinta(&self, dc: H) {
        let c = self.colores();
        let mut r = RECT::default();
        GetClientRect(self.v, &mut r);
        let llena = |r: &RECT, c: u32| {
            let p = CreateSolidBrush(c);
            FillRect(dc, r, p);
            DeleteObject(p);
        };
        llena(&r, c[3]);
        let g = self.e(1).max(1);
        llena(&RECT { x0: g, y0: 0, x1: r.x1 - g, y1: r.y1 - g }, c[0]);
        if let Some(i) = self.encima {
            llena(&self.boton(i), c[4]);
        }
        let viejo = SelectObject(dc, self.fuente);
        SetBkMode(dc, 1);
        SetTextColor(dc, c[2]);
        let mut t = RECT { x0: self.e(176), y0: 0, x1: self.boton(0).x0 - self.e(8), y1: r.y1 };
        DrawTextW(dc, ancho(&self.cuenta).as_ptr(), -1, &mut t, 0x26); // a la derecha, centrado a lo alto y en una línea
        SelectObject(dc, viejo);
        let pluma = CreatePen(0, self.e(2).max(1), c[1]);
        let viejo = SelectObject(dc, pluma);
        for i in 0..4 {
            let b = self.boton(i);
            let (x, y) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
            let raya = |v: &[(i32, i32)]| {
                let p: Vec<POINT> = v.iter().map(|q| POINT { x: x + self.e(q.0), y: y + self.e(q.1) }).collect();
                Polyline(dc, p.as_ptr(), p.len() as i32);
            };
            match i {
                0 => raya(&[(-5, 3), (0, -2), (6, 4)]),
                1 => raya(&[(-5, -3), (0, 2), (6, -4)]),
                2 => [-5, 0, 5].iter().for_each(|y| raya(&[(-6, *y), (7, *y)])),
                _ => {
                    raya(&[(-4, -4), (5, 5)]);
                    raya(&[(-4, 4), (5, -5)]);
                }
            }
        }
        SelectObject(dc, viejo);
        DeleteObject(pluma);
    }
}

/// Lo escrito en el campo.
fn escrito(campo: H) -> String {
    let mut t = [0u16; 512];
    let n = unsafe { GetWindowTextW(campo, t.as_mut_ptr(), 512) }.max(0) as usize;
    String::from_utf16_lossy(&t[..n])
}

unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    let (x, y) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    match m {
        WM_PAINT => {
            let mut p: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(v, &mut p);
            con(|b| b.pinta(dc));
            EndPaint(v, &p);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        // el campo ha cambiado: se busca cuando se deja de escribir
        WM_COMMAND if w >> 16 == EN_CHANGE => {
            SetTimer(v, RELOJ, 180, null());
            return 0;
        }
        WM_TIMER => {
            KillTimer(v, RELOJ);
            if let Some(c) = con(|b| b.campo) {
                buscar(&escrito(c));
            }
            return 0;
        }
        // los colores del campo
        WM_CTLCOLOREDIT => {
            if let Some(p) = con(|b| {
                let c = b.colores();
                SetTextColor(w as H, c[1]);
                SetBkColor(w as H, c[0]);
                b.pincel
            }) {
                return p as isize;
            }
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            con(|b| {
                let e = if m == WM_MOUSEMOVE { b.en(x, y) } else { None };
                if e != b.encima {
                    b.encima = e;
                    InvalidateRect(v, null(), 0);
                    let mut t = TRACKMOUSEEVENT { tam: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, que: 2, v, ms: 0 };
                    TrackMouseEvent(&mut t);
                }
            });
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            match con(|b| b.en(x, y)).flatten() {
                Some(3) => cierra_barra(),
                Some(2) => orden(GetParent(v), LISTA),
                Some(i) => salta_ya(v, i == 1),
                None => {
                    if let Some(c) = con(|b| b.campo) {
                        SetFocus(c);
                    }
                }
            }
            return 0;
        }
        // la rueda, para el documento
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => return SendMessageW(GetParent(v), m, w, l),
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}
/// Si se acaba de escribir y aún no se ha buscado, primero se busca.
unsafe fn salta_ya(v: H, adelante: bool) {
    if KillTimer(v, RELOJ) != 0 && con(|b| b.cuenta.is_empty()) == Some(true) {
        if let Some(c) = con(|b| b.campo) {
            buscar(&escrito(c));
        }
    } else {
        salta(adelante);
    }
}
unsafe extern "system" fn campo(v: H, m: u32, w: usize, l: isize) -> isize {
    let Some((antes, barra)) = con(|b| (b.de_antes, b.v)) else { return DefWindowProcW(v, m, w, l) };
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    match (m, w) {
        (WM_KEYDOWN, VK_RETURN) => {
            salta_ya(barra, GetKeyState(VK_SHIFT as i32) >= 0);
            return 0;
        }
        (WM_KEYDOWN, VK_ESCAPE) => {
            cierra_barra();
            return 0;
        }
        (WM_KEYDOWN, VK_A) if ctrl => {
            SendMessageW(v, EM_SETSEL, 0, -1);
            return 0;
        }
        // lo que no es escribir va al documento
        (WM_KEYDOWN, VK_PRIOR | VK_NEXT | VK_UP | VK_DOWN | VK_F1..=VK_F12) => {
            tecla(GetParent(barra), w);
            return 0;
        }
        (WM_KEYDOWN, VK_D | VK_F | VK_G | VK_M | VK_N | VK_O | VK_P | VK_R | VK_W | VK_4 | VK_5 | VK_OEM_PLUS | VK_OEM_MINUS | VK_ADD | VK_SUBTRACT | VK_0..=VK_2) if ctrl => {
            tecla(GetParent(barra), w);
            return 0;
        }
        // sin pitidos
        (WM_CHAR, 0x0D | 0x1B | 1 | 4 | 6 | 7 | 14 | 15 | 16 | 18 | 23) => return 0,
        (WM_MOUSEWHEEL, _) => return SendMessageW(GetParent(barra), m, w, l),
        _ => {}
    }
    CallWindowProcW(antes, v, m, w, l)
}

/// Enseña la barra y se pone a escribir en ella, con `ini` ya puesto si lo hay.
pub fn abre(padre: H, k: f64, noche: bool, ini: &str) {
    unsafe {
        if con(|_| ()).is_none() {
            let inst = GetModuleHandleW(null());
            let clase = ancho("FoliumBuscar");
            let c = WNDCLASSEXW {
                tam: std::mem::size_of::<WNDCLASSEXW>() as u32,
                estilo: 0,
                proc_,
                mas_clase: 0,
                mas_ventana: 0,
                inst,
                icono: null_mut(),
                cursor: LoadCursorW(null_mut(), 32512),
                fondo: null_mut(),
                menu: null(),
                nombre: clase.as_ptr(),
                icono_peq: null_mut(),
            };
            RegisterClassExW(&c);
            let v = CreateWindowExW(0, clase.as_ptr(), null(), 0x46000000, 0, 0, 10, 10, padre, null_mut(), inst, null_mut());
            let e = CreateWindowExW(0, ancho("EDIT").as_ptr(), null(), 0x50000080, 0, 0, 10, 10, v, 10 as H, inst, null_mut());
            SendMessageW(e, EM_LIMITTEXT, 500, 0);
            let de_antes = SetWindowLongPtrW(e, -4, campo as *const () as isize);
            BARRA.with(|b| *b.borrow_mut() = Some(Barra { v, campo: e, de_antes, fuente: null_mut(), pincel: null_mut(), k: 0.0, noche, cuenta: String::new(), encima: None }));
        }
        pon(k, noche);
        coloca();
        let Some((v, c)) = con(|b| (b.v, b.campo)) else { return };
        if !ini.is_empty() {
            SetWindowTextW(c, ancho(ini).as_ptr());
        }
        ShowWindow(v, 5);
        SetFocus(c);
        SendMessageW(c, EM_SETSEL, 0, -1);
        KillTimer(v, RELOJ);
        buscar(&escrito(c));
    }
}
pub fn abierta() -> bool {
    con(|b| b.v).is_some_and(|v| unsafe { IsWindowVisible(v) } != 0)
}
pub fn esconde() {
    if let Some(v) = con(|b| b.v) {
        unsafe {
            KillTimer(v, RELOJ);
            ShowWindow(v, 0);
            SetFocus(GetParent(v));
        }
    }
}
/// Pone la escala y los colores.
pub fn pon(k: f64, noche: bool) {
    let Some(Some((c, f))) = con(|b| unsafe {
        if b.pincel.is_null() || b.noche != noche {
            b.noche = noche;
            if !b.pincel.is_null() {
                DeleteObject(b.pincel);
            }
            b.pincel = CreateSolidBrush(b.colores()[0]);
        }
        let otra = b.k != k;
        if otra {
            b.k = k;
            if !b.fuente.is_null() {
                DeleteObject(b.fuente);
            }
            b.fuente = CreateFontW(-b.e(15), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
        }
        InvalidateRect(b.v, null(), 1);
        InvalidateRect(b.campo, null(), 1);
        otra.then_some((b.campo, b.fuente))
    }) else {
        return;
    };
    unsafe { SendMessageW(c, WM_SETFONT, f as usize, 1) };
}
/// La lleva a su esquina, que se mueve con la ventana.
pub fn coloca() {
    let Some((v, c, w, h, campo)) = con(|b| (b.v, b.campo, b.e(ANCHO), b.e(ALTO), [b.e(14), b.e(12), b.e(166), b.e(22)])) else { return };
    unsafe {
        let mut r = RECT::default();
        GetClientRect(GetParent(v), &mut r);
        SetWindowPos(v, null_mut(), (r.x1 - w - h / 2).max(0), con_app(|a| a.arr()).unwrap_or(0), w, h, 0x10);
        SetWindowPos(c, null_mut(), campo[0], campo[1], campo[2], campo[3], 0x14);
    }
}
/// Lo que pone al lado del campo.
pub fn cuenta(t: String) {
    con(|b| {
        if b.cuenta != t {
            b.cuenta = t;
            unsafe { InvalidateRect(b.v, null(), 0) };
        }
    });
}
