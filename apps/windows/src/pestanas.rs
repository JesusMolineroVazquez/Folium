//! Varios documentos en la misma ventana: el que se ve, los que esperan y la tira de pestañas de arriba.
use crate::api::*;
use crate::app::{self, abre, cierra_barra, nombre, App, TOPE};
use crate::apuntes::Marca;
use crate::idioma::t;
use crate::ordenes::{elige_de, orden, ABRIR};
use crate::{anotar, campos, tinta};
use folium_visor::vista::Vista;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::SystemTime;

/// Un documento abierto que no es el que se ve.
pub struct Guardado {
    vista: Vista,
    ruta: PathBuf,
    clave: String,
    fecha: Option<SystemTime>,
    marcas: Vec<Marca>,
    con_portada: bool,
    avisado: bool,
}
/// Lo que pueden ocupar las teselas de cada uno de esos: para lo que se ve al volver.
const TOPE_QUIETO: usize = 48 << 20;
/// Medidas sin escalar.
const ALTO: f64 = 34.0;
const ANCHO: f64 = 220.0;
const MAS: f64 = 36.0;
const ASPA: f64 = 26.0;

/// Cuándo se cambió un fichero por última vez.
pub fn fecha(r: &Path) -> Option<SystemTime> {
    std::fs::metadata(r).and_then(|m| m.modified()).ok()
}

impl App {
    /// Lo que ocupa la tira, por arriba. Con un solo documento no hace falta, y a pantalla completa estorba.
    pub fn arr(&self) -> i32 {
        if self.abiertos.len() > 1 && self.antes.is_none() {
            (ALTO * self.normal * 0.75).round() as i32
        } else {
            0
        }
    }
    /// Cada documento abierto: cómo se llama, y si le faltan cambios por guardar.
    fn pestanas(&self) -> Vec<(String, bool)> {
        let una = |r: &Path, v: &Vista| (nombre(r), v.libro.sin_guardar());
        self.abiertos.iter().map(|g| match g {
            Some(g) => una(&g.ruta, &g.vista),
            None => self.vista.as_ref().map_or_else(Default::default, |v| una(&self.ruta, v)),
        }).collect()
    }
    /// La pestaña de un fichero, si está abierto, y si en el disco ya no es el que se abrió.
    pub fn abierto(&self, r: &Path) -> Option<(usize, bool)> {
        let i = self.abiertos.iter().position(|g| match g {
            Some(g) => g.ruta == r,
            None => self.vista.is_some() && self.ruta == r,
        })?;
        let (antes, cambios) = match &self.abiertos[i] {
            Some(g) => (g.fecha, g.vista.libro.sin_guardar()),
            None => (self.fecha, self.vista.as_ref().is_some_and(|v| v.libro.sin_guardar())),
        };
        Some((i, !cambios && fecha(r) != antes))
    }
    pub fn ruta_de(&self, i: usize) -> Option<PathBuf> {
        Some(self.abiertos.get(i)?.as_ref().map_or_else(|| self.ruta.clone(), |g| g.ruta.clone()))
    }
    /// Aparta el documento que se ve: su sitio queda en blanco.
    pub fn aparta(&mut self) {
        self.guarda();
        let avisado = self.anotar.avisado;
        if let Some(mut vista) = self.vista.take() {
            vista.busca("");
            vista.deja_trazo();
            vista.deja_figura();
            vista.marco = None;
            vista.descansa(TOPE_QUIETO);
            let g = Guardado { vista, ruta: std::mem::take(&mut self.ruta), clave: std::mem::take(&mut self.clave), fecha: self.fecha, marcas: std::mem::take(&mut self.marcas), con_portada: self.con_portada, avisado };
            self.abiertos[self.cual] = Some(g);
        }
        self.limpia();
    }
    /// Enseña el que esperaba en la pestaña `i`.
    fn saca(&mut self, i: usize) {
        let Some(g) = self.abiertos.get_mut(i).and_then(|g| g.take()) else { return };
        self.cual = i;
        (self.ruta, self.clave, self.fecha, self.marcas, self.con_portada) = (g.ruta, g.clave, g.fecha, g.marcas, g.con_portada);
        self.anotar.avisado = g.avisado;
        let mut v = g.vista;
        // lo que haya cambiado mientras tanto en la ventana
        v.descansa(TOPE);
        v.normal = self.normal;
        v.noche = self.ajustes.noche;
        v.reparte(self.reparto());
        v.pon_de_una(self.ajustes.de_una);
        v.pon_al_dia();
        self.capas = v.libro.capas();
        self.vista = Some(v);
        self.guarda();
        self.al_dia();
    }
    pub fn cambia_a(&mut self, i: usize) {
        if i != self.cual && i < self.abiertos.len() {
            self.aparta();
            self.saca(i);
        }
    }
    /// Cierra el que se ve y enseña el de al lado, si lo hay.
    pub fn cierra(&mut self) {
        self.guarda();
        if self.vista.take().is_some() {
            self.abiertos.remove(self.cual);
        }
        self.clave.clear();
        self.marcas.clear();
        self.limpia();
        if self.abiertos.is_empty() {
            self.cual = 0;
            self.pon_recientes();
            self.al_dia();
        } else {
            self.saca(self.cual.min(self.abiertos.len() - 1));
        }
    }
}

/// Deja lo que se estuviera haciendo, antes de pasar a otro documento.
fn recoge() {
    campos::acaba(true);
    cierra_barra();
    tinta::esconde();
}
pub fn ve_a(i: usize) {
    if app::con(|a| a.cual != i) == Some(true) {
        recoge();
        app::con(|a| a.cambia_a(i));
    }
}
/// Pasa a la de al lado; de la última, a la primera.
pub fn pasa(adelante: bool) {
    if let Some((i, n)) = app::con(|a| (a.cual, a.abiertos.len())).filter(|x| x.1 > 1) {
        ve_a((i + if adelante { 1 } else { n - 1 }) % n);
    }
}
/// Cierra una, preguntando antes si hay cambios. Falso si se prefiere seguir con ella.
pub fn cierra(v: H, i: usize) -> bool {
    let Some((cual, n)) = app::con(|a| (a.cual, a.abiertos.len())) else { return false };
    let hay = app::con(|a| a.pestanas().get(i).is_some_and(|p| p.1)) == Some(true);
    // si hay que preguntar, que se vea por cuál
    if hay || i == cual {
        ve_a(i);
        if !anotar::se_deja(v) {
            return false;
        }
        recoge();
        app::con(|a| a.cierra());
        // y otra vez a donde se estaba
        if i != cual && n > 1 {
            ve_a(cual - (i < cual) as usize);
        }
    } else {
        app::con(|a| {
            a.abiertos.remove(i);
            a.cual -= (i < a.cual) as usize;
            a.al_dia();
        });
    }
    true
}
pub fn cierra_las_demas(v: H, i: usize) {
    let n = app::con(|a| a.abiertos.len()).unwrap_or(0);
    for j in (0..n).rev().filter(|j| *j != i) {
        if !cierra(v, j) {
            return;
        }
    }
}
/// Antes de cerrar la ventana: pregunta por los cambios de cada una. Falso si se prefiere seguir.
pub fn se_dejan(v: H) -> bool {
    for i in 0..app::con(|a| a.abiertos.len()).unwrap_or(0) {
        if app::con(|a| a.pestanas()[i].1) == Some(true) {
            ve_a(i);
            if !anotar::se_deja(v) {
                return false;
            }
        }
    }
    true
}
/// ¿Le faltan a alguna cambios por guardar?
pub fn sin_guardar() -> bool {
    app::con(|a| a.pestanas().iter().any(|p| p.1)) == Some(true)
}
/// La abre en una ventana aparte, para ver dos documentos a la vez.
pub fn a_otra_ventana(v: H, i: usize) {
    let Some(Some(r)) = app::con(|a| a.ruta_de(i)) else { return };
    if !cierra(v, i) {
        return;
    }
    let bien = std::env::current_exe().is_ok_and(|e| std::process::Command::new(e).arg("--aparte").arg(&r).spawn().is_ok());
    if !bien {
        abre(v, r, String::new());
    }
}

// ---- la tira ----

#[derive(Clone, Copy, PartialEq)]
enum Que {
    Pestana(usize),
    Aspa(usize),
    Mas,
}
struct Tira {
    v: H,
    k: f64,
    noche: bool,
    w: i32,
    cosas: Vec<(String, bool)>,
    cual: usize,
    encima: Option<Que>,
}
thread_local! {
    static TIRA: RefCell<Option<Tira>> = const { RefCell::new(None) };
}
fn con<R>(f: impl FnOnce(&mut Tira) -> R) -> Option<R> {
    TIRA.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}
impl Tira {
    fn e(&self, x: f64) -> i32 {
        (x * self.k).round() as i32
    }
    fn caja(&self, i: usize) -> RECT {
        let n = self.cosas.len().max(1) as i32;
        let w = self.e(ANCHO).min((self.w - self.e(MAS)).max(n) / n);
        RECT { x0: w * i as i32, y0: 0, x1: w * (i as i32 + 1), y1: self.e(ALTO) }
    }
    /// El aspa de una, si cabe: en la que se ve cabe siempre.
    fn aspa(&self, i: usize) -> Option<RECT> {
        let r = self.caja(i);
        (i == self.cual || r.x1 - r.x0 > self.e(3.0 * ASPA)).then(|| RECT { x0: r.x1 - self.e(ASPA), ..r })
    }
    fn mas(&self) -> RECT {
        let x = self.caja(self.cosas.len()).x0;
        RECT { x0: x, y0: 0, x1: x + self.e(MAS), y1: self.e(ALTO) }
    }
    fn en(&self, x: i32, y: i32) -> Option<Que> {
        let dentro = |r: RECT| (r.x0..r.x1).contains(&x) && (r.y0..r.y1).contains(&y);
        if dentro(self.mas()) {
            return Some(Que::Mas);
        }
        let i = (0..self.cosas.len()).find(|i| dentro(self.caja(*i)))?;
        Some(if self.aspa(i).is_some_and(dentro) { Que::Aspa(i) } else { Que::Pestana(i) })
    }
    unsafe fn pinta(&self, dc: H) {
        // la tira, la que se ve, lo que tiene el ratón encima, letra, letra floja, borde y acento
        let c: [u32; 7] = if self.noche { [0x262322, 0x3A3634, 0x302D2B, 0xF0F0F0, 0xA0A0A0, 0x3A3634, 0xC2D67F] } else { [0xEBE7E4, 0xFAF9F8, 0xF3F0EE, 0x202020, 0x5E5A56, 0xD0CCC8, 0x5A6914] };
        let llena = |r: RECT, c: u32| {
            let p = CreateSolidBrush(c);
            FillRect(dc, &r, p);
            DeleteObject(p);
        };
        let fuente = |px: f64, peso: i32| CreateFontW(-self.e(px), 0, 0, 0, peso, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
        let pon = |t: &str, px: f64, peso: i32, color: u32, mut r: RECT, como: u32| {
            let f = fuente(px, peso);
            let viejo = SelectObject(dc, f);
            SetTextColor(dc, color);
            DrawTextW(dc, ancho(t).as_ptr(), -1, &mut r, como);
            SelectObject(dc, viejo);
            DeleteObject(f);
        };
        SetBkMode(dc, 1);
        let h = self.e(ALTO);
        llena(RECT { x0: 0, y0: 0, x1: self.w, y1: h }, c[0]);
        llena(RECT { x0: 0, y0: h - 1, x1: self.w, y1: h }, c[5]);
        for (i, (nombre, cambios)) in self.cosas.iter().enumerate() {
            let (r, si) = (self.caja(i), i == self.cual);
            let encima = matches!(self.encima, Some(Que::Pestana(j) | Que::Aspa(j)) if j == i);
            if si || encima {
                llena(RECT { y1: if si { h } else { h - 1 }, ..r }, c[if si { 1 } else { 2 }]);
            }
            if si {
                llena(RECT { y1: self.e(2.5), ..r }, c[6]);
            }
            llena(RECT { x0: r.x1 - 1, y0: self.e(8.0), x1: r.x1, y1: h - self.e(8.0) }, c[5]);
            let aspa = self.aspa(i);
            let fin = aspa.map_or(r.x1 - self.e(6.0), |a| a.x0);
            let t = if *cambios { format!("● {nombre}") } else { nombre.clone() };
            pon(&t, 13.0, if si { 600 } else { 400 }, c[if si { 3 } else { 4 }], RECT { x0: r.x0 + self.e(10.0), x1: fin, ..r }, 0x8824);
            if let Some(a) = aspa.filter(|_| si || encima) {
                pon("×", 18.0, 400, c[if self.encima == Some(Que::Aspa(i)) { 3 } else { 4 }], a, 0x825);
            }
        }
        pon("+", 20.0, 400, c[if self.encima == Some(Que::Mas) { 3 } else { 4 }], self.mas(), 0x825);
    }
}

unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    let (x, y) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    let padre = GetParent(v);
    let en = || con(|b| b.en(x, y)).flatten();
    match m {
        WM_PAINT => {
            let mut p: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(v, &mut p);
            con(|b| b.pinta(dc));
            EndPaint(v, &p);
            return 0;
        }
        WM_ERASEBKGND => return 1,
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
        WM_LBUTTONDOWN => {
            match en() {
                Some(Que::Pestana(i)) => ve_a(i),
                Some(Que::Aspa(i)) => {
                    cierra(padre, i);
                }
                Some(Que::Mas) => orden(padre, ABRIR),
                None => {}
            }
            SetFocus(padre);
            return 0;
        }
        WM_MBUTTONUP => {
            if let Some(Que::Pestana(i) | Que::Aspa(i)) = en() {
                cierra(padre, i);
            }
            return 0;
        }
        WM_RBUTTONUP => {
            if let Some(Que::Pestana(i) | Que::Aspa(i)) = en() {
                match elige_de(v, x, y, &[(1, t("&Cerrar"), false), (2, t("Cerrar las &demás"), false), (3, t("Llevar a otra &ventana"), false)]) {
                    1 => {
                        cierra(padre, i);
                    }
                    2 => cierra_las_demas(padre, i),
                    3 => a_otra_ventana(padre, i),
                    _ => {}
                }
            }
            return 0;
        }
        WM_MOUSEWHEEL => {
            pasa((w >> 16) as u16 as i16 <= 0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}

/// La pone, la quita o la pone al día. La llama la aplicación cada vez que algo cambia.
pub fn coloca(a: &App, w: i32) {
    let (h, k, noche) = (a.arr(), a.normal * 0.75, a.ajustes.noche);
    if con(|_| ()).is_none() {
        if h == 0 {
            return;
        }
        unsafe {
            let (inst, clase) = (GetModuleHandleW(null()), ancho("FoliumTira"));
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
            let v = CreateWindowExW(0, clase.as_ptr(), null(), 0x44000000, 0, 0, 10, 10, a.v, null_mut(), inst, null_mut());
            TIRA.with(|b| *b.borrow_mut() = Some(Tira { v, k, noche, w: 0, cosas: vec![], cual: 0, encima: None }));
        }
    }
    let cosas = a.pestanas();
    let Some(Some(v)) = con(|b| {
        let igual = (b.k, b.noche, b.w, b.cual) == (k, noche, if h > 0 { w } else { 0 }, a.cual) && b.cosas == cosas;
        (b.k, b.noche, b.w, b.cual) = (k, noche, if h > 0 { w } else { 0 }, a.cual);
        b.cosas = cosas;
        (!igual).then_some(b.v)
    }) else {
        return;
    };
    unsafe {
        SetWindowPos(v, null_mut(), 0, 0, w, h.max(1), 0x14);
        ShowWindow(v, if h > 0 { 8 } else { 0 });
        InvalidateRect(v, null(), 0);
    }
}
