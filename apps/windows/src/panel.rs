//! El índice del documento, a la izquierda de la ventana: un árbol de los de Windows.
use crate::api::*;
use crate::app::{con, va_a_entrada};
use crate::idioma::t;
use crate::ordenes::tecla;
use folium_core::indice::Entrada;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};

/// Lo que ocupa a lo ancho, sin escalar.
const ANCHO: f64 = 290.0;

/// El renglón al que hay que ir tras tocarlo: `w` es el suyo, o -1 si solo se quiere volver al documento.
pub const VE_A_ENTRADA: u32 = 0x8004;

pub struct Panel {
    v: H,
    fuente: H,
    k: f64,
    noche: Option<bool>,
    /// El renglón de Windows de cada entrada, y de cuál cuelga cada una.
    filas: Vec<H>,
    padres: Vec<Option<usize>>,
    actual: Option<usize>,
    /// Dónde está puesto: ancho, alto y si se ve.
    sitio: (i32, i32, bool),
    /// El panel de la izquierda se ve; y, en él, el árbol.
    pub abierto: bool,
    pub arbol: bool,
}

/// Lo que hacía el árbol con sus mensajes.
static DE_ANTES: AtomicIsize = AtomicIsize::new(0);
/// Para pintar la fila marcada, que se pide mientras la aplicación está a otra cosa.
static DE_NOCHE: AtomicBool = AtomicBool::new(false);

impl Panel {
    /// Sin árbol hasta que haga falta.
    pub fn nuevo() -> Panel {
        Panel { v: null_mut(), fuente: null_mut(), k: 0.0, noche: None, filas: vec![], padres: vec![], actual: None, sitio: (0, 0, false), abierto: false, arbol: false }
    }
    pub fn ventana(&self) -> H {
        self.v
    }
    pub fn ancho(k: f64, ventana: i32) -> i32 {
        ((ANCHO * k) as i32).min(ventana / 2)
    }
    fn crea(&mut self, padre: H) {
        if !self.v.is_null() {
            return;
        }
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { tam: 8, que: 2 });
            // botones para desplegar, sin líneas, y la fila entera marcada aunque no tenga el foco
            let est = 0x40000000 | 0x1 | 0x4 | 0x20 | 0x1000;
            self.v = CreateWindowExW(0, ancho("SysTreeView32").as_ptr(), ancho(t("Índice")).as_ptr(), est, 0, 0, 10, 10, padre, 20 as H, GetModuleHandleW(null()), null_mut());
            DE_ANTES.store(SetWindowLongPtrW(self.v, -4, proc_ as *const () as isize), Ordering::Relaxed);
        }
    }
    pub fn vacia(&mut self) {
        self.filas.clear();
        self.padres.clear();
        self.actual = None;
        self.abierto = false;
        self.arbol = false;
        self.sitio = (0, 0, false);
        if !self.v.is_null() {
            unsafe {
                ShowWindow(self.v, 0);
                SendMessageW(self.v, TVM_DELETEITEM, 0, TVI_ROOT);
            }
        }
    }
    /// Pone las entradas, si no están ya.
    pub fn llena(&mut self, padre: H, e: &[Entrada]) {
        if !self.filas.is_empty() {
            return;
        }
        self.crea(padre);
        unsafe { SendMessageW(self.v, WM_SETREDRAW, 0, 0) };
        // de cada nivel, el último que se ha puesto
        let mut ultimos: Vec<usize> = vec![];
        for (i, x) in e.iter().enumerate() {
            let nivel = x.nivel.min(ultimos.len());
            let padre = nivel.checked_sub(1).map(|n| ultimos[n]);
            let tras = ultimos.get(nivel).map_or(TVI_LAST, |k| self.filas[*k] as isize);
            let mut t = ancho(if x.titulo.is_empty() { "—" } else { &x.titulo });
            let f = TVINSERTSTRUCTW {
                padre: padre.map_or(TVI_ROOT, |k| self.filas[k] as isize),
                tras,
                // texto y el número de la entrada
                que: 0x1 | 0x4,
                fila: null_mut(),
                estado: 0,
                cuales: 0,
                texto: t.as_mut_ptr(),
                max: 0,
                imagen: 0,
                marcada: 0,
                hijos: 0,
                dato: i as isize,
            };
            let h = unsafe { SendMessageW(self.v, TVM_INSERTITEMW, 0, &f as *const _ as isize) };
            self.filas.push(h as H);
            self.padres.push(padre);
            ultimos.truncate(nivel);
            ultimos.push(i);
        }
        // si solo hay uno arriba, es el título: cerrado no diría nada
        let uno = e.iter().filter(|x| x.nivel == 0).count() == 1;
        for (i, x) in e.iter().enumerate() {
            if x.abierta || uno && x.nivel == 0 {
                unsafe { SendMessageW(self.v, TVM_EXPAND, 2, self.filas[i] as isize) };
            }
        }
        unsafe {
            SendMessageW(self.v, WM_SETREDRAW, 1, 0);
            InvalidateRect(self.v, null(), 1);
        }
    }
    pub fn viste(&mut self, k: f64, noche: bool) {
        if self.v.is_null() {
            return;
        }
        unsafe {
            if self.k != k {
                self.k = k;
                if !self.fuente.is_null() {
                    DeleteObject(self.fuente);
                }
                self.fuente = CreateFontW(-(14.0 * k).round() as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
                SendMessageW(self.v, WM_SETFONT, self.fuente as usize, 1);
                SendMessageW(self.v, TVM_SETITEMHEIGHT, (28.0 * k) as usize, 0);
            }
            if self.noche != Some(noche) {
                self.noche = Some(noche);
                DE_NOCHE.store(noche, Ordering::Relaxed);
                if let Some(p) = quiza("uxtheme.dll", "SetWindowTheme") {
                    let f: extern "system" fn(H, *const u16, *const u16) -> i32 = std::mem::transmute(p);
                    f(self.v, ancho(if noche { "DarkMode_Explorer" } else { "Explorer" }).as_ptr(), null());
                }
                let (fondo, letra) = if noche { (0x1E1C1B, 0xE8E8E8) } else { (0xFAF9F8, 0x202020) };
                SendMessageW(self.v, TVM_SETBKCOLOR, 0, fondo);
                SendMessageW(self.v, TVM_SETTEXTCOLOR, 0, letra);
            }
        }
    }
    /// Debajo de las pestañas, que ocupan `y`.
    pub fn coloca(&mut self, w: i32, y: i32, h: i32) {
        let sitio = (w, h, self.arbol);
        if self.v.is_null() || sitio == self.sitio {
            return;
        }
        self.sitio = sitio;
        unsafe {
            if self.arbol {
                SetWindowPos(self.v, null_mut(), 0, y, w, h - y, 0x14);
            }
            if (IsWindowVisible(self.v) != 0) != self.arbol {
                ShowWindow(self.v, if self.arbol { 8 } else { 0 });
            }
        }
    }
    /// Marca por dónde va la lectura, sin desplegar nada.
    pub fn marca(&mut self, i: Option<usize>) {
        if self.v.is_null() || !self.arbol || i == self.actual {
            return;
        }
        self.actual = i;
        let Some(mut i) = i else {
            unsafe { SendMessageW(self.v, TVM_SELECTITEM, 9, 0) };
            return;
        };
        // de los que están plegados, el que se ve
        let mut k = i;
        while let Some(p) = self.padres.get(k).copied().flatten() {
            if unsafe { SendMessageW(self.v, TVM_GETITEMSTATE, self.filas[p] as usize, 0x20) } & 0x20 == 0 {
                i = p;
            }
            k = p;
        }
        if let Some(f) = self.filas.get(i) {
            unsafe {
                SendMessageW(self.v, TVM_SELECTITEM, 9, *f as isize);
                SendMessageW(self.v, TVM_ENSUREVISIBLE, 0, *f as isize);
            }
        }
    }
}

/// Qué entrada hay en un punto del árbol, sin contar el botón de desplegar.
unsafe fn en(v: H, x: i32, y: i32) -> Option<usize> {
    let mut h = TVHITTESTINFO { p: POINT { x, y }, que: 0, fila: null_mut() };
    SendMessageW(v, TVM_HITTEST, 0, &mut h as *mut _ as isize);
    // en el dibujo, en el texto o a su derecha
    if h.fila.is_null() || h.que & (0x2 | 0x4 | 0x20) == 0 {
        return None;
    }
    dato(v, h.fila)
}
unsafe fn dato(v: H, fila: H) -> Option<usize> {
    let mut f = TVITEMW { que: 0x4, fila, estado: 0, cuales: 0, texto: null_mut(), max: 0, imagen: 0, marcada: 0, hijos: 0, dato: -1 };
    (SendMessageW(v, TVM_GETITEMW, 0, &mut f as *mut _ as isize) != 0).then_some(f.dato as usize)
}

unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    let padre = GetParent(v);
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    match (m, w) {
        (WM_KEYDOWN, VK_RETURN) => {
            let fila = SendMessageW(v, TVM_GETNEXTITEM, 9, 0) as H;
            if let Some(i) = (!fila.is_null()).then(|| dato(v, fila)).flatten() {
                PostMessageW(padre, VE_A_ENTRADA, i, 0);
            }
            return 0;
        }
        (WM_KEYDOWN, VK_ESCAPE) => {
            SetFocus(padre);
            return 0;
        }
        (WM_KEYDOWN, VK_BACK | VK_F1..=VK_F12) => {
            tecla(padre, w);
            return 0;
        }
        (WM_KEYDOWN, _) if ctrl && w != VK_CONTROL => {
            tecla(padre, w);
            return 0;
        }
        (WM_SYSKEYDOWN, VK_LEFT | VK_RIGHT) | (WM_SYSKEYUP | WM_KEYUP, VK_MENU) => return SendMessageW(padre, m, w, l),
        // las letras harían sonar un aviso si no encuentran nada
        (WM_CHAR, 0..=0x1F) => return 0,
        _ => {}
    }
    CallWindowProcW(DE_ANTES.load(Ordering::Relaxed), v, m, w, l)
}

/// Un clic en el árbol: él se queda con el botón hasta que se suelta y lo cuenta luego con un aviso a la ventana.
pub unsafe fn tocado(v: H) {
    let mut p = POINT { x: 0, y: 0 };
    GetCursorPos(&mut p);
    ScreenToClient(v, &mut p);
    if let Some(i) = con(|a| a.panel.ventana() == v).unwrap_or(false).then(|| en(v, p.x, p.y)).flatten() {
        PostMessageW(GetParent(v), VE_A_ENTRADA, i, 0);
    }
}

/// La fila marcada se pinta con color propio: el de Windows no se lee con fondo oscuro en todas las versiones.
pub unsafe fn pinta_fila(n: *mut NMTVCUSTOMDRAW) -> isize {
    let n = &mut *n;
    // antes de empezar: que pregunte por cada fila
    if n.momento == 1 {
        return 0x20;
    }
    if n.momento == 0x10001 && n.estado & 1 != 0 {
        let (fondo, letra) = if DE_NOCHE.load(Ordering::Relaxed) { (0x5A4430, 0xFFFFFF) } else { (0xF7E6D5, 0x202020) };
        let p = CreateSolidBrush(fondo);
        FillRect(n.dc, &n.caja, p);
        DeleteObject(p);
        (n.fondo, n.letra) = (fondo, letra);
        // ya está marcada: que no la vuelva a marcar él
        n.estado &= !(0x1 | 0x10 | 0x40);
    }
    0
}

/// Ha llegado un `VE_A_ENTRADA`.
pub fn llega(v: H, i: usize) {
    // el árbol ha marcado lo tocado: que se vuelva a marcar por dónde se va
    con(|a| a.panel.actual = None);
    va_a_entrada(v, i);
    con(|a| unsafe { SetFocus(a.v) });
}
