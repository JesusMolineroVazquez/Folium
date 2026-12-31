//! La ventana principal: menús, teclado, ratón y pintar.
use crate::api::*;
use crate::barra;
use crate::pregunta::pregunta;
use crate::recientes::Recientes;
use folium_visor::libro::{Fallo, Libro};
use folium_visor::vista::{Ajuste, Vista};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Lo que pueden ocupar las teselas dibujadas.
const TOPE: usize = 384 << 20;
/// Más texto que este no se copia.
const TOPE_TEXTO: usize = 256 << 20;
const HAY_TESELA: u32 = 0x8001;
const HAY_LIBRO: u32 = 0x8002;
const HAY_COPIA: u32 = 0x8003;
const RELOJ_RUEDA: usize = 1;
const RELOJ_ORILLA: usize = 2;
/// Los puntos que se calculan en cada tesela con muchísimo detalle: tres por lado de píxel. Más casi no se nota, y tarda veinte
/// veces más.
const PUNTOS: usize = 10_000_000;

const ABRIR: usize = 100;
const CERRAR: usize = 101;
const SALIR: usize = 102;
const RECIENTE: usize = 110;
const ACERCAR: usize = 200;
const ALEJAR: usize = 201;
const NORMAL: usize = 202;
const ANCHO: usize = 203;
const PAGINA: usize = 204;
const NOCHE: usize = 205;
const COMPLETA: usize = 206;
const IR: usize = 300;
const SIGUIENTE: usize = 301;
const ANTERIOR: usize = 302;
const PRIMERA: usize = 303;
const ULTIMA: usize = 304;
const ACERCA: usize = 400;
const COPIAR: usize = 500;
const TODO: usize = 501;
const BUSCAR: usize = 502;
const OTRA: usize = 503;
const LA_DE_ANTES: usize = 504;

/// La imagen que se copia a la pantalla.
struct Lienzo {
    dc: H,
    bmp: H,
    viejo: H,
    px: *mut u32,
    w: usize,
    h: usize,
}
impl Lienzo {
    fn nuevo(w: usize, h: usize) -> Option<Lienzo> {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let b = BITMAPINFO { tam: 40, w: w as i32, h: -(h as i32), planos: 1, bits: 32, ..Default::default() };
            let mut px = null_mut();
            let bmp = CreateDIBSection(dc, &b, 0, &mut px, null_mut(), 0);
            if bmp.is_null() || px.is_null() {
                return None;
            }
            let viejo = SelectObject(dc, bmp);
            Some(Lienzo { dc, bmp, viejo, px: px as *mut u32, w, h })
        }
    }
    fn px(&mut self) -> &mut [u32] {
        // SAFETY: CreateDIBSection ha dado w×h píxeles de cuatro bytes, y viven lo que el mapa de bits
        unsafe { std::slice::from_raw_parts_mut(self.px, self.w * self.h) }
    }
}
impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.viejo);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
#[link(name = "gdi32")]
extern "system" {
    fn DeleteDC(d: H) -> i32;
}

struct App {
    v: H,
    menu: H,
    menu_rec: H,
    vista: Option<Vista>,
    ruta: PathBuf,
    lienzo: Option<Lienzo>,
    /// Píxeles por punto al 100 %.
    normal: f64,
    /// Lo que falta por desplazar con suavidad.
    falta: f64,
    /// Por dónde va el ratón al arrastrar la página.
    arrastra: Option<POINT>,
    /// Se está seleccionando con el ratón.
    coge: bool,
    /// Cuándo y dónde fue el último doble clic: otro más coge la línea.
    doble: Option<(Instant, i32, i32)>,
    recientes: Recientes,
    noche: bool,
    antes: Option<(isize, WINDOWPLACEMENT)>,
    abriendo: bool,
    /// La distancia entre los dedos en el último aviso.
    pellizco: f64,
}

/// Lo que deja el hilo que abre documentos.
type Abierto = (PathBuf, String, Result<Libro, Fallo>);
static ABIERTO: Mutex<Option<Abierto>> = Mutex::new(None);
/// Y el que junta mucho texto para copiarlo.
static COPIADO: Mutex<Option<String>> = Mutex::new(None);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}
/// Nada de lo que se haga dentro puede abrir otra ventana ni un diálogo: volverían a entrar aquí.
fn con<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

pub fn arranca() {
    // hay alguien esperando a que se vea nítido: cuenta más acabar pronto que el último punto
    folium_core::freno::limita(folium_core::freno::hilos(), PUNTOS, usize::MAX);
    unsafe {
        // cada pantalla, con su escala
        if let Some(p) = quiza("user32.dll", "SetProcessDpiAwarenessContext") {
            let f: extern "system" fn(isize) -> i32 = std::mem::transmute(p);
            f(-4);
        } else if let Some(p) = quiza("user32.dll", "SetProcessDPIAware") {
            let f: extern "system" fn() -> i32 = std::mem::transmute(p);
            f();
        }
        let inst = GetModuleHandleW(null());
        let clase = ancho("Folium");
        let icono = LoadIconW(inst, 1);
        let c = WNDCLASSEXW {
            tam: std::mem::size_of::<WNDCLASSEXW>() as u32,
            estilo: 8, // doble clic
            proc_: ventana,
            mas_clase: 0,
            mas_ventana: 0,
            inst,
            icono,
            cursor: LoadCursorW(null_mut(), 32512),
            fondo: null_mut(),
            menu: null(),
            nombre: clase.as_ptr(),
            icono_peq: icono,
        };
        RegisterClassExW(&c);
        let (menu, menu_rec) = menus();
        let v = CreateWindowExW(0x10, clase.as_ptr(), ancho("Folium").as_ptr(), 0x00CF0000 | 0x00200000 | 0x02000000, i32::MIN, i32::MIN, i32::MIN, i32::MIN, null_mut(), menu, inst, null_mut());
        let dc = GetDC(v);
        let ppp = GetDeviceCaps(dc, 88).max(72);
        ReleaseDC(v, dc);
        let app = App {
            v,
            menu,
            menu_rec,
            vista: None,
            ruta: PathBuf::new(),
            lienzo: None,
            normal: ppp as f64 / 72.0,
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
        APP.with(|a| *a.borrow_mut() = Some(app));
        con(|a| a.pon_recientes());
        // la primera vez, a lo alto de la pantalla
        let mut mi = MONITORINFO { tam: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(MonitorFromWindow(v, 1), &mut mi) != 0 {
            let (w, h) = (mi.libre.x1 - mi.libre.x0, mi.libre.y1 - mi.libre.y0);
            let q = (h * 9 / 10).min(w);
            SetWindowPos(v, null_mut(), mi.libre.x0 + (w - q) / 2, mi.libre.y0 + h / 20, q, h * 9 / 10, 4);
        }
        ShowWindow(v, 1);
        DragAcceptFiles(v, 1);
        if let Some(f) = std::env::args_os().nth(1) {
            abre(v, PathBuf::from(f), String::new());
        }
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

unsafe fn menus() -> (H, H) {
    let barra = CreateMenu();
    let pon = |m: H, id: usize, t: &str| {
        AppendMenuW(m, if t.is_empty() { 0x800 } else { 0 }, id, ancho(t).as_ptr());
    };
    let sub = |t: &str| {
        let m = CreatePopupMenu();
        AppendMenuW(barra, 0x10, m as usize, ancho(t).as_ptr());
        m
    };
    let a = sub("&Archivo");
    pon(a, ABRIR, "&Abrir…\tCtrl+O");
    let rec = CreatePopupMenu();
    AppendMenuW(a, 0x10, rec as usize, ancho("Abrir &reciente").as_ptr());
    pon(a, CERRAR, "&Cerrar documento\tCtrl+W");
    pon(a, 0, "");
    pon(a, SALIR, "&Salir\tAlt+F4");
    let m = sub("&Edición");
    pon(m, COPIAR, "&Copiar\tCtrl+C");
    pon(m, TODO, "Seleccionar &todo\tCtrl+A");
    pon(m, 0, "");
    pon(m, BUSCAR, "&Buscar…\tCtrl+F");
    pon(m, OTRA, "Buscar &siguiente\tF3");
    pon(m, LA_DE_ANTES, "Buscar &anterior\tMayús+F3");
    let m = sub("&Ver");
    pon(m, ACERCAR, "&Acercar\tCtrl++");
    pon(m, ALEJAR, "A&lejar\tCtrl+-");
    pon(m, NORMAL, "&Tamaño real\tCtrl+1");
    pon(m, 0, "");
    pon(m, ANCHO, "Ajustar al a&ncho\tCtrl+0");
    pon(m, PAGINA, "Ajustar a la &página\tCtrl+2");
    pon(m, 0, "");
    pon(m, NOCHE, "Modo n&oche\tCtrl+N");
    pon(m, COMPLETA, "Pantalla &completa\tF11");
    let m = sub("&Ir");
    pon(m, IR, "&Ir a la página…\tCtrl+G");
    pon(m, 0, "");
    pon(m, SIGUIENTE, "&Siguiente\tAv Pág");
    pon(m, ANTERIOR, "&Anterior\tRe Pág");
    pon(m, PRIMERA, "&Primera\tInicio");
    pon(m, ULTIMA, "&Última\tFin");
    let m = sub("A&yuda");
    pon(m, ACERCA, "&Acerca de Folium");
    (barra, rec)
}

/// Abre en otro hilo; al acabar llega un `HAY_LIBRO`.
fn abre(v: H, ruta: PathBuf, clave: String) {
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
fn llega(v: H) {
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
fn avisa(v: H, t: &str, tipo: u32) {
    unsafe { MessageBoxW(v, ancho(t).as_ptr(), ancho("Folium").as_ptr(), tipo) };
}
fn nombre(r: &Path) -> String {
    r.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned())
}

// ---- copiar y buscar ----

fn al_portapapeles(v: H, t: &str) {
    let t: Vec<u16> = t.replace('\n', "\r\n").encode_utf16().filter(|c| *c != 0).chain([0]).collect();
    unsafe {
        // otro programa lo puede tener cogido un momento
        if !(0..10).any(|_| {
            let r = OpenClipboard(v) != 0;
            if !r {
                std::thread::sleep(Duration::from_millis(10));
            }
            r
        }) {
            return;
        }
        EmptyClipboard();
        let h = GlobalAlloc(2, t.len() * 2);
        if !h.is_null() {
            let p = GlobalLock(h) as *mut u16;
            // SAFETY: se han pedido justo esos bytes
            std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len());
            GlobalUnlock(h);
            if SetClipboardData(13, h).is_null() {
                GlobalFree(h);
            }
        }
        CloseClipboard();
    }
}
fn copia(v: H) {
    let Some(Some((l, (a, b)))) = con(|a| a.vista.as_ref().and_then(|v| Some((v.libro.clone(), v.seleccion()?)))) else { return };
    if b.0 - a.0 < 8 {
        al_portapapeles(v, &l.escrito(a, b, TOPE_TEXTO, || true));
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
fn abre_barra(v: H) {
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
fn menu_de_boton(v: H, x: i32, y: i32) {
    let Some(Some(hay)) = con(|a| a.vista.as_ref().map(|v| v.seleccion().is_some())) else { return };
    unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, if hay { 0 } else { 1 }, COPIAR, ancho("&Copiar\tCtrl+C").as_ptr());
        AppendMenuW(m, 0, TODO, ancho("Seleccionar &todo\tCtrl+A").as_ptr());
        AppendMenuW(m, 0, BUSCAR, ancho("&Buscar…\tCtrl+F").as_ptr());
        let mut p = POINT { x, y };
        ClientToScreen(v, &mut p);
        TrackPopupMenu(m, 0, p.x, p.y, 0, v, null());
        DestroyMenu(m);
    }
}

impl App {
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
    fn suelta_raton(&mut self) {
        self.arrastra = None;
        self.coge = false;
        unsafe { KillTimer(self.v, RELOJ_ORILLA) };
    }
    /// Si al seleccionar se sale el ratón de la ventana, la página se va moviendo.
    fn orilla(&mut self) {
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
    fn repinta(&self) {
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
    fn cierra(&mut self) {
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
    fn al_dia(&mut self) {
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
    fn mueve(&mut self, f: impl FnOnce(&mut Vista)) {
        if let Some(v) = &mut self.vista {
            f(v);
            self.al_dia();
        }
    }
    /// Desplaza con suavidad.
    fn rueda(&mut self, dy: f64) {
        self.falta += dy;
        unsafe { SetTimer(self.v, RELOJ_RUEDA, 8, null()) };
    }
    fn paso_rueda(&mut self) {
        let d = if self.falta.abs() < 2.0 { self.falta } else { self.falta * 0.3 };
        self.falta -= d;
        self.mueve(|v| v.desplaza(0.0, d));
        if self.falta == 0.0 || self.vista.is_none() {
            self.falta = 0.0;
            unsafe { KillTimer(self.v, RELOJ_RUEDA) };
        }
    }
    fn alto(&self) -> f64 {
        let mut r = RECT::default();
        unsafe { GetClientRect(self.v, &mut r) };
        r.y1 as f64
    }
    fn amplia(&mut self, k: f64) {
        let mut r = RECT::default();
        unsafe { GetClientRect(self.v, &mut r) };
        self.mueve(|v| v.amplia(k, r.x1 as f64 / 2.0, r.y1 as f64 / 2.0));
    }
    fn pinta(&mut self, dc: H) {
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

fn elige(v: H) -> Option<PathBuf> {
    let mut b = vec![0u16; 32768];
    let filtro: Vec<u16> = "Documentos PDF (*.pdf)\0*.pdf\0Todos los ficheros\0*.*\0\0".encode_utf16().collect();
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.tam = std::mem::size_of::<OPENFILENAMEW>() as u32;
        o.v = v;
        o.filtro = filtro.as_ptr();
        o.fichero = b.as_mut_ptr();
        o.max = b.len() as u32;
        o.opciones = 0x00080000 | 0x1000 | 0x4 | 0x8; // explorador, que exista, sin «solo lectura», sin cambiar de carpeta
        if GetOpenFileNameW(&mut o) == 0 {
            return None;
        }
    }
    Some(ruta_de(&b))
}
fn ruta_de(b: &[u16]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    let n = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    PathBuf::from(std::ffi::OsString::from_wide(&b[..n]))
}

fn orden(v: H, id: usize) {
    match id {
        ABRIR => {
            if let Some(r) = elige(v) {
                abre(v, r, String::new());
            }
        }
        CERRAR => {
            cierra_barra();
            con(|a| a.cierra());
        }
        SALIR => unsafe {
            PostMessageW(v, 0x0010, 0, 0);
        },
        RECIENTE..=119 => {
            if let Some(Some(r)) = con(|a| a.recientes.v.get(id - RECIENTE).map(|x| x.0.clone())) {
                abre(v, r, String::new());
            }
        }
        ACERCAR => {
            con(|a| a.amplia(1.25));
        }
        ALEJAR => {
            con(|a| a.amplia(0.8));
        }
        NORMAL => {
            con(|a| {
                let k = a.vista.as_ref().map_or(1.0, |v| v.normal / v.escala());
                a.amplia(k);
            });
        }
        ANCHO => {
            con(|a| a.mueve(|v| v.ajusta(Ajuste::Ancho)));
        }
        PAGINA => {
            con(|a| a.mueve(|v| v.ajusta(Ajuste::Pagina)));
        }
        NOCHE => {
            con(|a| {
                a.noche = !a.noche;
                if let Some(v) = &mut a.vista {
                    v.noche = a.noche;
                }
                a.al_dia();
            });
            if let Some((k, n)) = con(|a| (a.normal * 0.75, a.noche)) {
                barra::pon(k, n);
            }
        }
        COPIAR => copia(v),
        TODO => {
            con(|a| a.mueve(|v| v.coge_todo()));
        }
        BUSCAR => abre_barra(v),
        OTRA | LA_DE_ANTES => {
            if barra::abierta() {
                salta(id == OTRA);
            } else {
                abre_barra(v);
            }
        }
        COMPLETA => completa(v),
        IR => {
            let Some(Some((p, n, k))) = con(|a| a.vista.as_ref().map(|v| (v.pagina() + 1, v.paginas(), a.normal * 0.75))) else { return };
            if let Some(t) = pregunta(v, "Ir a la página", &format!("Número de página, de 1 a {n}:"), &p.to_string(), false, true, k) {
                if let Ok(i) = t.trim().parse::<usize>() {
                    con(|a| a.mueve(|v| v.ve_a(i.max(1) - 1)));
                }
            }
        }
        SIGUIENTE => {
            con(|a| a.mueve(|v| v.ve_a(v.pagina() + 1)));
        }
        ANTERIOR => {
            con(|a| a.mueve(|v| v.ve_a(v.pagina().saturating_sub(1))));
        }
        PRIMERA => {
            con(|a| a.mueve(|v| v.ve_a(0)));
        }
        ULTIMA => {
            con(|a| a.mueve(|v| v.ve_a(usize::MAX)));
        }
        ACERCA => avisa(v, concat!("Folium ", env!("CARGO_PKG_VERSION"), "\n\nLector de PDF con motor propio."), 0x40),
        _ => {}
    }
}
fn completa(v: H) {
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

pub fn tecla(v: H, k: usize) -> bool {
    let ctrl = unsafe { GetKeyState(0x11) } < 0;
    let mayus = unsafe { GetKeyState(0x10) } < 0;
    let alto = con(|a| a.alto()).unwrap_or(0.0);
    let id = match (ctrl, k) {
        (true, 0x4F) => ABRIR,
        (true, 0x57) => CERRAR,
        (true, 0x47) => IR,
        (true, 0x4E) => NOCHE,
        (true, 0x43 | 0x2D) => COPIAR,
        (true, 0x41) => TODO,
        (true, 0x46) => BUSCAR,
        (false, 0x72) => {
            if mayus {
                LA_DE_ANTES
            } else {
                OTRA
            }
        }
        (true, 0xBB | 0x6B) => ACERCAR,
        (true, 0xBD | 0x6D) => ALEJAR,
        (true, 0x30 | 0x60) => ANCHO,
        (true, 0x31 | 0x61) => NORMAL,
        (true, 0x32 | 0x62) => PAGINA,
        (_, 0x24) => PRIMERA,
        (_, 0x23) => ULTIMA,
        (false, 0x7A) => COMPLETA,
        (false, 0x1B) => {
            if barra::abierta() {
                cierra_barra();
            } else if con(|a| a.vista.as_ref().is_some_and(|v| v.seleccion().is_some())) == Some(true) {
                con(|a| a.mueve(|v| v.suelta()));
            } else if con(|a| a.antes.is_some()) == Some(true) {
                completa(v);
            }
            return true;
        }
        (false, 0x21) => {
            con(|a| a.rueda(-alto * 0.9));
            return true;
        }
        (false, 0x22) => {
            con(|a| a.rueda(alto * 0.9));
            return true;
        }
        (false, 0x20) => {
            con(|a| a.rueda(if mayus { -alto * 0.9 } else { alto * 0.9 }));
            return true;
        }
        (false, 0x26 | 0x28) => {
            con(|a| a.rueda(if k == 0x26 { -60.0 } else { 60.0 } * a.normal));
            return true;
        }
        (false, 0x25 | 0x27) => {
            // si no hay nada a los lados, cambian de página
            let cabe = con(|a| a.vista.as_ref().is_none_or(|v| v.ajuste() != Ajuste::Libre)) == Some(true);
            if cabe {
                orden(v, if k == 0x25 { ANTERIOR } else { SIGUIENTE });
            } else {
                con(|a| {
                    let d = if k == 0x25 { -60.0 } else { 60.0 } * a.normal;
                    a.mueve(|v| v.desplaza(d, 0.0));
                });
            }
            return true;
        }
        _ => return false,
    };
    orden(v, id);
    true
}

unsafe extern "system" fn ventana(v: H, m: u32, w: usize, l: isize) -> isize {
    let (lx, ly) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    match m {
        0x000F => {
            let mut p: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(v, &mut p);
            con(|a| a.pinta(dc));
            EndPaint(v, &p);
            return 0;
        }
        0x0014 => return 1, // el fondo ya lo pintamos nosotros
        0x0005 => {
            con(|a| {
                if w != 1 && lx > 0 && ly > 0 {
                    a.mueve(|v| v.medida(lx as usize, ly as usize));
                }
                a.repinta();
            });
            barra::coloca();
            return 0;
        }
        HAY_TESELA => {
            con(|a| {
                // las medidas de las páginas también llegan por aquí
                a.mueve(|v| v.pon_al_dia());
            });
            return 0;
        }
        HAY_LIBRO => {
            llega(v);
            return 0;
        }
        HAY_COPIA => {
            if let Some(t) = COPIADO.lock().unwrap().take() {
                al_portapapeles(v, &t);
            }
            return 0;
        }
        0x0111 => {
            orden(v, w & 0xffff);
            return 0;
        }
        0x0100 if tecla(v, w) => return 0,
        0x0104 if w == 0x7A => {
            completa(v);
            return 0;
        }
        0x0115 => {
            let mut s = SCROLLINFO { tam: 28, que: 0x17, min: 0, max: 0, pagina: 0, pos: 0, pista: 0 };
            GetScrollInfo(v, 1, &mut s);
            con(|a| {
                let alto = a.alto();
                match w & 0xffff {
                    0 => a.rueda(-40.0 * a.normal),
                    1 => a.rueda(40.0 * a.normal),
                    2 => a.rueda(-alto * 0.9),
                    3 => a.rueda(alto * 0.9),
                    4 | 5 => a.mueve(|v| {
                        let (_, y, _, h) = v.recorrido();
                        let k = (1e9 / h.max(1.0)).min(1.0);
                        v.desplaza(0.0, s.pista as f64 / k - y);
                    }),
                    6 => a.mueve(|v| v.ve_a(0)),
                    7 => a.mueve(|v| v.ve_a(usize::MAX)),
                    _ => {}
                }
            });
            return 0;
        }
        0x020A | 0x020E => {
            let d = (w >> 16) as u16 as i16 as f64 / 120.0;
            let mut p = POINT { x: lx, y: ly };
            ScreenToClient(v, &mut p);
            let lado = m == 0x020E || w & 4 != 0;
            let ctrl = w & 8 != 0 || GetKeyState(0x11) < 0;
            con(|a| {
                if ctrl {
                    a.mueve(|v| v.amplia(1.2f64.powf(d), p.x as f64, p.y as f64));
                } else if lado {
                    let d = if m == 0x020E { d } else { -d } * 60.0 * a.normal;
                    a.mueve(|v| v.desplaza(d, 0.0));
                } else {
                    a.rueda(-d * 75.0 * a.normal);
                }
            });
            return 0;
        }
        0x0113 if w == RELOJ_RUEDA => {
            con(|a| a.paso_rueda());
            return 0;
        }
        0x0113 if w == RELOJ_ORILLA => {
            con(|a| a.orilla());
            return 0;
        }
        0x0205 => {
            menu_de_boton(v, lx, ly);
            return 0;
        }
        0x0201 | 0x0207 => {
            SetFocus(v);
            SetCapture(v);
            con(|a| {
                a.falta = 0.0;
                let (x, y) = (lx as f64, ly as f64);
                if m == 0x0201 && a.vista.as_ref().is_some_and(|v| v.hay_letra(x, y)) {
                    let mayus = GetKeyState(0x10) < 0;
                    let triple = a.doble.take().is_some_and(|d| d.0.elapsed() < Duration::from_millis(GetDoubleClickTime() as u64) && (d.1 - lx).abs() + (d.2 - ly).abs() < 8);
                    a.coge = true;
                    SetTimer(a.v, RELOJ_ORILLA, 30, null());
                    a.mueve(|v| {
                        if triple {
                            v.coge_mas(x, y, true);
                        } else if mayus && v.seleccion().is_some() {
                            v.estira_hasta(x, y);
                        } else {
                            v.coge(x, y);
                        }
                    });
                    return;
                }
                if m == 0x0201 {
                    a.mueve(|v| v.suelta());
                }
                a.arrastra = Some(POINT { x: lx, y: ly });
            });
            return 0;
        }
        0x0200 => {
            con(|a| {
                if a.coge {
                    a.mueve(|v| v.estira_hasta(lx as f64, ly as f64));
                } else if let Some(p) = a.arrastra {
                    a.arrastra = Some(POINT { x: lx, y: ly });
                    a.mueve(|v| v.desplaza((p.x - lx) as f64, (p.y - ly) as f64));
                }
            });
            return 0;
        }
        0x0202 | 0x0208 => {
            ReleaseCapture();
            return 0;
        }
        0x0215 => {
            con(|a| a.suelta_raton());
            return 0;
        }
        0x0203 => {
            // doble clic: coge la palabra; fuera de las letras, de ajustado al ancho a el doble, y vuelta
            SetCapture(v);
            con(|a| {
                let mut cogida = false;
                a.mueve(|v| cogida = v.coge_mas(lx as f64, ly as f64, false));
                if cogida {
                    a.coge = true;
                    a.doble = Some((Instant::now(), lx, ly));
                    return;
                }
                a.mueve(|v| {
                    if v.ajuste() == Ajuste::Ancho {
                        v.amplia(2.0, lx as f64, ly as f64);
                    } else {
                        v.ajusta(Ajuste::Ancho);
                    }
                })
            });
            return 0;
        }
        0x0020 if l & 0xffff == 1 => {
            // sobre las letras, la raya de escribir
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            ScreenToClient(v, &mut p);
            let c = con(|a| {
                a.vista.as_ref().map(|v| if a.arrastra.is_some() { 32646 } else if a.coge || v.hay_letra(p.x as f64, p.y as f64) { 32513 } else { 32512 })
            });
            if let Some(Some(c)) = c {
                SetCursor(LoadCursorW(null_mut(), c));
                return 1;
            }
        }
        0x0119 => {
            // pellizco en pantalla táctil
            if let (Some(lee), Some(cierra)) = (quiza("user32.dll", "GetGestureInfo"), quiza("user32.dll", "CloseGestureInfoHandle")) {
                #[repr(C)]
                #[derive(Default)]
                struct Gesto {
                    tam: u32,
                    op: u32,
                    id: u32,
                    _v: usize,
                    x: i16,
                    y: i16,
                    _a: u32,
                    _b: u32,
                    arg: u64,
                    _c: u32,
                }
                let lee: extern "system" fn(isize, *mut Gesto) -> i32 = std::mem::transmute(lee);
                let cierra: extern "system" fn(isize) -> i32 = std::mem::transmute(cierra);
                let mut g = Gesto { tam: std::mem::size_of::<Gesto>() as u32, ..Default::default() };
                if lee(l, &mut g) != 0 && g.id == 3 {
                    let mut p = POINT { x: g.x as i32, y: g.y as i32 };
                    ScreenToClient(v, &mut p);
                    con(|a| {
                        if g.op & 1 == 0 && a.pellizco > 0.0 {
                            let k = g.arg as f64 / a.pellizco;
                            a.mueve(|v| v.amplia(k, p.x as f64, p.y as f64));
                        }
                        a.pellizco = g.arg as f64;
                    });
                    cierra(l);
                    return 0;
                }
            }
        }
        0x0233 => {
            let mut b = vec![0u16; 32768];
            DragQueryFileW(w as H, 0, b.as_mut_ptr(), b.len() as u32);
            DragFinish(w as H);
            abre(v, ruta_de(&b), String::new());
            return 0;
        }
        0x02E0 => {
            // a otra pantalla con otra escala
            let r = *(l as *const RECT);
            con(|a| {
                a.normal = (w & 0xffff) as f64 / 72.0;
                if let Some(v) = &mut a.vista {
                    v.normal = a.normal;
                }
            });
            if let Some((k, n)) = con(|a| (a.normal * 0.75, a.noche)) {
                barra::pon(k, n);
            }
            SetWindowPos(v, null_mut(), r.x0, r.y0, r.x1 - r.x0, r.y1 - r.y0, 0x14);
            return 0;
        }
        0x0002 => {
            con(|a| a.cierra());
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}
