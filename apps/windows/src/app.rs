//! Lo que hay abierto y cómo se está viendo, y lo que se hace con ello.
use crate::api::*;
use crate::barra;
use crate::lienzo::Lienzo;
use crate::ordenes::*;
use crate::portapapeles;
use crate::pregunta::pregunta;
use crate::recientes::Recientes;
use folium_visor::libro::{Fallo, Libro};
use folium_visor::vista::{Ajuste, Vista};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Lo que pueden ocupar las teselas dibujadas.
const TOPE: usize = 384 << 20;
/// Más texto que este no se copia.
const TOPE_TEXTO: usize = 256 << 20;
pub const HAY_TESELA: u32 = 0x8001;
pub const HAY_LIBRO: u32 = 0x8002;
pub const HAY_COPIA: u32 = 0x8003;
pub const RELOJ_RUEDA: usize = 1;
pub const RELOJ_ORILLA: usize = 2;

pub struct App {
    pub v: H,
    pub menu: H,
    menu_rec: H,
    pub vista: Option<Vista>,
    ruta: PathBuf,
    lienzo: Option<Lienzo>,
    /// Píxeles por punto al 100 %.
    pub normal: f64,
    /// Lo que falta por desplazar con suavidad.
    pub falta: f64,
    /// Por dónde va el ratón al arrastrar la página.
    pub arrastra: Option<POINT>,
    /// Se está seleccionando con el ratón.
    pub coge: bool,
    /// Cuándo y dónde fue el último doble clic: otro más coge la línea.
    pub doble: Option<(Instant, i32, i32)>,
    pub recientes: Recientes,
    pub noche: bool,
    pub antes: Option<(isize, WINDOWPLACEMENT)>,
    abriendo: bool,
    /// La distancia entre los dedos en el último aviso.
    pub pellizco: f64,
}

/// Lo que deja el hilo que abre documentos.
type Abierto = (PathBuf, String, Result<Libro, Fallo>);
static ABIERTO: Mutex<Option<Abierto>> = Mutex::new(None);
/// Y el que junta mucho texto para copiarlo.
pub static COPIADO: Mutex<Option<String>> = Mutex::new(None);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
/// Nada de lo que se haga dentro puede abrir otra ventana ni un diálogo: volverían a entrar aquí.
pub fn con<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

/// Abre en otro hilo; al acabar llega un `HAY_LIBRO`.
pub fn abre(v: H, ruta: PathBuf, clave: String) {
    con(|a| {
        a.abriendo = true;
        a.repinta();
    });
    let v = v as usize;
    std::thread::spawn(move || {
        let ruta = std::path::absolute(&ruta).unwrap_or(ruta);
        let l = Libro::abrir(&ruta, &clave);
        *ABIERTO.lock().unwrap() = Some((ruta, clave, l));
        unsafe { PostMessageW(v as H, HAY_LIBRO, 0, 0) };
    });
}
/// Ha llegado un `HAY_LIBRO`.
pub fn llega(v: H) {
    let Some((ruta, clave, l)) = ABIERTO.lock().unwrap().take() else { return };
    con(|a| a.abriendo = false);
    match l {
        Ok(l) => {
            cierra_barra();
            con(|a| a.pon(ruta, l));
        }
        Err(Fallo::Clave) => {
            let k = con(|a| a.normal * 0.75).unwrap_or(1.0);
            let t = if clave.is_empty() { "El documento está protegido. Su contraseña:" } else { "Esa contraseña no es. Prueba otra vez:" };
            if let Some(c) = pregunta(v, "Contraseña", t, "", true, false, k) {
                abre(v, ruta, c);
            }
        }
        Err(Fallo::Otro(e)) => avisa(v, &format!("No se puede abrir «{}».\n\n{e}", nombre(&ruta)), 0x30),
    }
    con(|a| a.repinta());
}
pub fn avisa(v: H, t: &str, tipo: u32) {
    unsafe { MessageBoxW(v, ancho(t).as_ptr(), ancho("Folium").as_ptr(), tipo) };
}
fn nombre(r: &Path) -> String {
    r.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

pub fn copia(v: H) {
    let Some(Some((l, (a, b)))) = con(|a| a.vista.as_ref().and_then(|v| Some((v.libro.clone(), v.seleccion()?)))) else { return };
    if b.0 - a.0 < 8 {
        portapapeles::pon(v, &l.escrito(a, b, TOPE_TEXTO, || true));
        return;
    }
    // si son muchas páginas, sin parar la ventana
    let v = v as usize;
    std::thread::spawn(move || {
        let t = l.escrito(a, b, TOPE_TEXTO, || Arc::strong_count(&l) > 1);
        *COPIADO.lock().unwrap() = Some(t);
        unsafe { PostMessageW(v as H, HAY_COPIA, 0, 0) };
    });
}
pub fn abre_barra(v: H) {
    let Some(Some((k, noche, ini))) = con(|a| {
        let w = a.vista.as_ref()?;
        // lo seleccionado, si es poca cosa, es lo que se busca
        let s = w.seleccion().filter(|(a, b)| a.0 == b.0 && b.1.saturating_sub(a.1) < 80).map(|(a, b)| w.libro.escrito(a, b, TOPE_TEXTO, || true));
        Some((a.normal * 0.75, a.noche, s.unwrap_or_default().replace('\n', " ")))
    }) else {
        return;
    };
    barra::abre(v, k, noche, ini.trim());
}
pub fn cierra_barra() {
    if barra::abierta() {
        barra::esconde();
    }
    con(|a| {
        if let Some(v) = &mut a.vista {
            v.busca("");
        }
        a.al_dia();
    });
}
pub fn buscar(que: &str) {
    con(|a| {
        if let Some(v) = &mut a.vista {
            v.busca(que);
        }
        a.al_dia();
    });
}
pub fn salta(adelante: bool) {
    con(|a| a.mueve(|v| v.salta(adelante)));
}

impl App {
    pub fn pon_en_marcha(v: H, menu: H, menu_rec: H, normal: f64) {
        let mut app = App {
            v,
            menu,
            menu_rec,
            vista: None,
            ruta: PathBuf::new(),
            lienzo: None,
            normal,
            falta: 0.0,
            arrastra: None,
            coge: false,
            doble: None,
            recientes: Recientes::lee(),
            noche: false,
            antes: None,
            abriendo: false,
            pellizco: 0.0,
        };
        app.pon_recientes();
        APP.with(|a| *a.borrow_mut() = Some(app));
    }
    /// Lo que se lleva encontrado, para la barra.
    fn cuenta(&self) {
        let t = match self.vista.as_ref().and_then(|v| v.cuenta()) {
            None => String::new(),
            Some((_, m)) if m.total == 0 && m.fin => "No está".into(),
            Some((_, m)) if m.total == 0 => "Buscando…".into(),
            Some((n, m)) => format!("{n} de {}{}", m.total, if m.fin { "" } else { "…" }),
        };
        barra::cuenta(t);
    }
    pub fn suelta_raton(&mut self) {
        self.arrastra = None;
        self.coge = false;
        unsafe { KillTimer(self.v, RELOJ_ORILLA) };
    }
    /// Si al seleccionar se sale el ratón de la ventana, la página se va moviendo.
    pub fn orilla(&mut self) {
        let mut p = POINT::default();
        let mut r = RECT::default();
        unsafe {
            GetCursorPos(&mut p);
            ScreenToClient(self.v, &mut p);
            GetClientRect(self.v, &mut r);
        }
        let d = if p.y < 0 { p.y } else { (p.y - r.y1).max(0) };
        if d != 0 && self.coge {
            self.mueve(|v| {
                v.desplaza(0.0, d as f64 * 0.5);
                v.estira_hasta(p.x as f64, p.y as f64);
            });
        }
    }
    pub fn repinta(&self) {
        unsafe { InvalidateRect(self.v, null(), 0) };
    }
    fn pon(&mut self, ruta: PathBuf, l: Libro) {
        self.cierra();
        let v = self.v as usize;
        let mut vista = Vista::nueva(Arc::new(l), self.normal, TOPE, Arc::new(move || unsafe {
            PostMessageW(v as H, HAY_TESELA, 0, 0);
        }));
        vista.noche = self.noche;
        let mut r = RECT::default();
        unsafe { GetClientRect(self.v, &mut r) };
        vista.medida(r.x1.max(1) as usize, r.y1.max(1) as usize);
        let (p, f) = self.recientes.donde(&ruta).unwrap_or((0, 0.0));
        vista.ve_a_punto(p.min(vista.paginas() - 1), f);
        self.recientes.apunta(&ruta, p, f);
        self.pon_recientes();
        self.vista = Some(vista);
        self.ruta = ruta;
        self.al_dia();
    }
    pub fn cierra(&mut self) {
        if let Some(v) = self.vista.take() {
            let (p, f) = v.marca();
            self.recientes.apunta(&self.ruta, p, f);
        }
        self.falta = 0.0;
        self.al_dia();
    }
    fn pon_recientes(&mut self) {
        unsafe {
            while GetMenuItemCount(self.menu_rec) > 0 {
                RemoveMenu(self.menu_rec, 0, 0x400);
            }
            for (i, (r, ..)) in self.recientes.v.iter().take(10).enumerate() {
                AppendMenuW(self.menu_rec, 0, RECIENTE + i, ancho(&nombre(r).replace('&', "&&")).as_ptr());
            }
            if self.recientes.v.is_empty() {
                AppendMenuW(self.menu_rec, 1, 0, ancho("(ninguno)").as_ptr());
            }
        }
    }
    /// Título, barra de desplazamiento, marcas del menú y a pintar.
    pub fn al_dia(&mut self) {
        // rango, página y posición, y si cabe todo la barra se apaga pero no se quita
        let mut s = SCROLLINFO { tam: 28, que: 0xF, min: 0, max: 0, pagina: 0, pos: 0, pista: 0 };
        let mut t = "Folium".to_string();
        let mut marca = 0;
        if let Some(v) = &self.vista {
            let (_, y, _, h) = v.recorrido();
            let mut r = RECT::default();
            unsafe { GetClientRect(self.v, &mut r) };
            // con documentos larguísimos no caben los píxeles en 32 bits
            let k = (1e9 / h.max(1.0)).min(1.0);
            s.max = (h * k) as i32;
            s.pagina = (r.y1 as f64 * k) as u32 + 1;
            s.pos = (y * k) as i32;
            t = format!("{} — {} / {} — {:.0} % — Folium", nombre(&self.ruta), v.pagina() + 1, v.paginas(), 100.0 * v.escala() / v.normal);
            marca = match v.ajuste() {
                Ajuste::Ancho => ANCHO,
                Ajuste::Pagina => PAGINA,
                Ajuste::Libre => 0,
            };
        }
        unsafe {
            // a pantalla completa no hay barra, y tocarla la volvería a sacar
            if self.antes.is_none() {
                SetScrollInfo(self.v, 1, &s, 1);
            }
            SetWindowTextW(self.v, ancho(&t).as_ptr());
            for id in [ANCHO, PAGINA, NOCHE] {
                CheckMenuItem(self.menu, id as u32, if id == marca || id == NOCHE && self.noche { 8 } else { 0 });
            }
        }
        self.cuenta();
        self.repinta();
    }
    pub fn mueve(&mut self, f: impl FnOnce(&mut Vista)) {
        if let Some(v) = &mut self.vista {
            f(v);
            self.al_dia();
        }
    }
    /// Desplaza con suavidad.
    pub fn rueda(&mut self, dy: f64) {
        self.falta += dy;
        unsafe { SetTimer(self.v, RELOJ_RUEDA, 8, null()) };
    }
    pub fn paso_rueda(&mut self) {
        let d = if self.falta.abs() < 2.0 { self.falta } else { self.falta * 0.3 };
        self.falta -= d;
        self.mueve(|v| v.desplaza(0.0, d));
        if self.falta == 0.0 || self.vista.is_none() {
            self.falta = 0.0;
            unsafe { KillTimer(self.v, RELOJ_RUEDA) };
        }
    }
    pub fn alto(&self) -> f64 {
        let mut r = RECT::default();
        unsafe { GetClientRect(self.v, &mut r) };
        r.y1 as f64
    }
    pub fn amplia(&mut self, k: f64) {
        let mut r = RECT::default();
        unsafe { GetClientRect(self.v, &mut r) };
        self.mueve(|v| v.amplia(k, r.x1 as f64 / 2.0, r.y1 as f64 / 2.0));
    }
    pub fn pinta(&mut self, dc: H) {
        let mut r = RECT::default();
        unsafe { GetClientRect(self.v, &mut r) };
        let (w, h) = (r.x1.max(1) as usize, r.y1.max(1) as usize);
        if self.lienzo.as_ref().is_none_or(|l| (l.w, l.h) != (w, h)) {
            self.lienzo = None;
            self.lienzo = Lienzo::nuevo(w, h);
        }
        let Some(l) = &mut self.lienzo else { return };
        unsafe { GdiFlush() };
        let mut texto = "";
        match &mut self.vista {
            Some(v) => {
                v.medida(w, h);
                v.pinta(l.px());
            }
            None => {
                l.px().fill(if self.noche { 0x17181A } else { 0xF3F3F5 });
                texto = if self.abriendo { "Abriendo…" } else { "Arrastra aquí un PDF o ábrelo con Ctrl+O" };
            }
        }
        unsafe {
            if !texto.is_empty() {
                let f = CreateFontW(-(self.normal * 13.0) as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
                let viejo = SelectObject(l.dc, f);
                SetBkMode(l.dc, 1);
                SetTextColor(l.dc, 0x808080);
                DrawTextW(l.dc, ancho(texto).as_ptr(), -1, &mut r, 0x25);
                SelectObject(l.dc, viejo);
                DeleteObject(f);
            }
            BitBlt(dc, 0, 0, w as i32, h as i32, l.dc, 0, 0, 0x00CC0020);
        }
    }
    fn completa(&mut self) -> Option<(isize, Option<WINDOWPLACEMENT>)> {
        // el cambio de tamaño vuelve a entrar en la ventana: lo hace quien llama, ya fuera de aquí
        unsafe {
            match self.antes.take() {
                Some((e, p)) => Some((e, Some(p))),
                None => {
                    let mut p = WINDOWPLACEMENT { tam: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                    GetWindowPlacement(self.v, &mut p);
                    self.antes = Some((GetWindowLongPtrW(self.v, -16), p));
                    None
                }
            }
        }
    }
}

pub fn ruta_de(b: &[u16]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let n = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    PathBuf::from(std::ffi::OsString::from_wide(&b[..n]))
}

pub fn completa(v: H) {
    let Some(vuelve) = con(|a| a.completa()) else { return };
    unsafe {
        match vuelve {
            Some((e, p)) => {
                SetWindowLongPtrW(v, -16, e);
                if let Some(m) = con(|a| a.menu) {
                    SetMenu(v, m);
                }
                if let Some(p) = p {
                    SetWindowPlacement(v, &p);
                }
                SetWindowPos(v, null_mut(), 0, 0, 0, 0, 0x27);
            }
            None => {
                let mut mi = MONITORINFO { tam: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                GetMonitorInfoW(MonitorFromWindow(v, 2), &mut mi);
                SetMenu(v, null_mut());
                SetWindowLongPtrW(v, -16, GetWindowLongPtrW(v, -16) & !(0x00CF0000 | 0x00200000));
                SetWindowPos(v, null_mut(), mi.todo.x0, mi.todo.y0, mi.todo.x1 - mi.todo.x0, mi.todo.y1 - mi.todo.y0, 0x24);
            }
        }
    }
    con(|a| a.al_dia());
}
