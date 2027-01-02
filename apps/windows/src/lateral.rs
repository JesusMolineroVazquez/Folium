//! Lo que va a la izquierda del documento además del índice: las pestañas de arriba, las páginas en pequeño, los marcadores y las listas
//! de notas, de capas y de lo encontrado.
use crate::api::*;
use crate::app;
use crate::apuntes::Marca;
use crate::lienzo::Lienzo;
use crate::idioma::{di, t};
use crate::ordenes::{menu_de_fila, menu_de_marca, orden, CAPAS, INDICE, LISTA, MARCADORES, MINIATURAS, NOTAS};
use folium_visor::taller::Tesela;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::Arc;

/// Lo que hay puesto debajo de las pestañas.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Hoja {
    #[default]
    Indice,
    Paginas,
    Marcadores,
    Notas,
    Capas,
    /// Lo encontrado: solo está mientras se busca.
    Resultados,
}
impl Hoja {
    /// Las que se recuerdan, en el orden de los ajustes.
    pub const TODAS: [Hoja; 5] = [Hoja::Indice, Hoja::Paginas, Hoja::Marcadores, Hoja::Notas, Hoja::Capas];
    fn nombre(self) -> &'static str {
        [t("Índice"), t("Páginas"), t("Marcadores"), t("Notas y subrayados"), t("Capas"), t("Resultados de la búsqueda")][self as usize]
    }
    fn orden(self) -> usize {
        [INDICE, MINIATURAS, MARCADORES, NOTAS, CAPAS, LISTA][self as usize]
    }
    /// Lo que mide cada renglón, sin escalar. Nada si son páginas en pequeño.
    fn renglon(self) -> Option<f64> {
        match self {
            Hoja::Indice | Hoja::Paginas => None,
            Hoja::Marcadores => Some(RENGLON),
            Hoja::Notas => Some(78.0),
            Hoja::Capas => Some(32.0),
            Hoja::Resultados => Some(54.0),
        }
    }
    /// Su dibujo, en rayas dentro de un cuadro de -9 a 9.
    fn dibujo(self) -> &'static [&'static [(i32, i32)]] {
        match self {
            Hoja::Indice => &[&[(-8, -6), (8, -6)], &[(-4, 0), (8, 0)], &[(-4, 6), (8, 6)]],
            Hoja::Paginas => &[&[(-8, -8), (-1, -8), (-1, 0), (-8, 0), (-8, -8)], &[(2, -8), (9, -8), (9, 0), (2, 0), (2, -8)], &[(-8, 8), (-8, 3), (-1, 3), (-1, 8)], &[(2, 8), (2, 3), (9, 3), (9, 8)]],
            Hoja::Marcadores => &[&[(-5, -8), (5, -8), (5, 8), (0, 3), (-5, 8), (-5, -8)]],
            Hoja::Notas => &[&[(-8, -8), (8, -8), (8, 4), (1, 4), (-4, 9), (-4, 4), (-8, 4), (-8, -8)], &[(-4, -4), (5, -4)], &[(-4, 0), (3, 0)]],
            Hoja::Capas => &[&[(0, -8), (9, -3), (0, 2), (-9, -3), (0, -8)], &[(-9, 2), (0, 7), (9, 2)]],
            Hoja::Resultados => &[&[(-7, -2), (-5, -6), (-1, -8), (3, -6), (5, -2), (3, 2), (-1, 4), (-5, 2), (-7, -2)], &[(3, 2), (9, 8)]],
        }
    }
}
/// Un renglón de una lista: lo que pone arriba y lo que dice, con lo de en medio más marcado.
#[derive(Default)]
pub struct Renglon {
    pub cabeza: String,
    pub dice: [String; 3],
    pub color: Option<[u8; 3]>,
    /// Lleva una casilla, puesta o no.
    pub casilla: Option<bool>,
    pub nivel: u8,
    pub floja: bool,
    pub elegido: bool,
}

/// Medidas sin escalar: las pestañas, lo que se deja entre fichas, el número de debajo y el renglón de un marcador.
const PESTANAS: f64 = 36.0;
const AIRE: f64 = 14.0;
const PIE: f64 = 22.0;
const RENGLON: f64 = 96.0;
const COLUMNAS: usize = 2;

struct Lateral {
    /// Las pestañas, y lo de debajo cuando no es el índice.
    arriba: H,
    tiras: H,
    k: f64,
    noche: bool,
    hoja: Hoja,
    /// Las pestañas que hay, y si se pueden elegir.
    hojas: Vec<(Hoja, bool)>,
    /// Lo que mide la zona de las tiras, sin la barra de desplazamiento.
    w: i32,
    h: i32,
    /// Lo desplazado.
    y: i32,
    cuantas: usize,
    /// La página que se ve, para llevarla a la vista cuando cambie.
    actual: usize,
    /// Lo que tiene el ratón encima: una pestaña, y una ficha y si es en su aspa.
    encima_arriba: Option<usize>,
    encima: Option<(usize, bool)>,
    sitio: (i32, i32, i32, bool, Hoja),
    lienzo: Option<Lienzo>,
}
thread_local! {
    static LATERAL: RefCell<Option<Lateral>> = const { RefCell::new(None) };
}
fn con<R>(f: impl FnOnce(&mut Lateral) -> R) -> Option<R> {
    LATERAL.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

/// Cómo se pinta: fondo, letra, letra floja, borde, acento y lo que tiene el ratón encima.
pub fn colores(noche: bool) -> [u32; 6] {
    if noche {
        [0x1E1C1B, 0xE8E8E8, 0xA0A0A0, 0x3A3634, 0xC2D67F, 0x302D2B]
    } else {
        [0xFAF9F8, 0x202020, 0x6A6A6A, 0xD0CCC8, 0x5A6914, 0xEFECEA]
    }
}
/// De los colores de Windows a los de una imagen.
pub fn al_reves(c: u32) -> u32 {
    (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF
}

impl Lateral {
    fn e(&self, x: f64) -> i32 {
        (x * self.k).round() as i32
    }
    /// El ancho y el alto de una ficha, con lo que la separa de la siguiente.
    fn paso(&self) -> (i32, i32) {
        if let Some(h) = self.hoja.renglon() {
            return (self.w, self.e(h));
        }
        let w = (self.w - self.e(AIRE)) / COLUMNAS as i32;
        (w, (w - self.e(AIRE)) * 13 / 10 + self.e(PIE + AIRE))
    }
    fn columnas(&self) -> usize {
        if self.hoja.renglon().is_some() {
            1
        } else {
            COLUMNAS
        }
    }
    fn todo(&self) -> i64 {
        self.cuantas.div_ceil(self.columnas()) as i64 * self.paso().1 as i64 + self.e(AIRE) as i64
    }
    /// Dónde cae una ficha.
    fn ficha(&self, i: usize) -> RECT {
        let (w, h) = self.paso();
        let a = if self.hoja.renglon().is_some() { 0 } else { self.e(AIRE) };
        let x0 = a + (i % self.columnas()) as i32 * w;
        let y0 = ((i / self.columnas()) as i64 * h as i64 - self.y as i64).clamp(-1 << 30, 1 << 30) as i32 + self.e(AIRE) / if a == 0 { 2 } else { 1 };
        RECT { x0, y0, x1: x0 + w - a, y1: y0 + h - a }
    }
    fn en(&self, x: i32, y: i32) -> Option<(usize, bool)> {
        self.visibles().find_map(|i| {
            let r = self.ficha(i);
            let aspa = self.hoja == Hoja::Marcadores && x >= r.x1 - self.e(34.0) && y < r.y0 + self.e(34.0);
            ((r.x0..r.x1).contains(&x) && (r.y0..r.y1).contains(&y)).then_some((i, aspa))
        })
    }
    fn visibles(&self) -> std::ops::Range<usize> {
        let (c, h) = (self.columnas(), self.paso().1.max(1));
        let a = (self.y / h) as usize * c;
        a.min(self.cuantas)..(((self.y + self.h) / h + 1) as usize * c).min(self.cuantas)
    }
    fn acota(&mut self) {
        self.y = (self.y as i64).min(self.todo() - self.h as i64).max(0) as i32;
    }
    fn pestana(&self, i: usize) -> RECT {
        let (w, n) = (self.w_arriba(), self.hojas.len().max(1) as i32);
        RECT { x0: w * i as i32 / n, y0: 0, x1: w * (i as i32 + 1) / n, y1: self.e(PESTANAS) }
    }
    fn w_arriba(&self) -> i32 {
        self.sitio.1
    }
    /// Cuánto hay y por dónde va, para la barra de desplazamiento.
    fn barra(&self) -> (H, SCROLLINFO) {
        let max = (self.todo() - 1).clamp(0, i32::MAX as i64) as i32;
        (self.tiras, SCROLLINFO { tam: 28, que: 0x17, min: 0, max, pagina: self.h.max(0) as u32, pos: self.y, pista: 0 })
    }
}

/// Mide lo que hay que dejar arriba para las pestañas.
pub fn alto(k: f64) -> i32 {
    (PESTANAS * k).round() as i32
}

/// Pone las pestañas y lo que haya debajo, o lo quita, desde `y` y en `w`×`h`. Con el índice, debajo de las pestañas va el árbol.
pub fn coloca(padre: H, (y, w, h): (i32, i32, i32), abierto: bool, hoja: Hoja, hojas: Vec<(Hoja, bool)>, k: f64, noche: bool) {
    if con(|_| ()).is_none() {
        if !abierto {
            return;
        }
        crea(padre);
    }
    let Some((arriba, tiras, cambia, viste)) = con(|l| {
        let viste = (l.k, l.noche, l.hoja) != (k, noche, hoja) || l.hojas != hojas;
        if l.hoja != hoja {
            l.y = 0;
            l.encima = None;
            // que vuelva a buscar por dónde se va
            l.actual = usize::MAX;
        }
        (l.k, l.noche, l.hojas, l.hoja) = (k, noche, hojas, hoja);
        let sitio = (y, w, h, abierto, hoja);
        let cambia = l.sitio != sitio || viste;
        l.sitio = sitio;
        // el sitio de la barra de desplazamiento se guarda siempre
        l.w = w - unsafe { GetSystemMetrics(2) };
        l.h = h - alto(k);
        (l.arriba, l.tiras, cambia, viste)
    }) else {
        return;
    };
    if !cambia {
        return;
    }
    unsafe {
        let a = alto(k);
        let con_tiras = abierto && hoja != Hoja::Indice;
        SetWindowPos(arriba, null_mut(), 0, y, w, a, 0x14);
        SetWindowPos(tiras, null_mut(), 0, y + a, w, h - a, 0x14);
        if viste {
            if let Some(p) = quiza("uxtheme.dll", "SetWindowTheme") {
                let f: extern "system" fn(H, *const u16, *const u16) -> i32 = std::mem::transmute(p);
                f(tiras, ancho(if noche { "DarkMode_Explorer" } else { "Explorer" }).as_ptr(), null());
            }
        }
        ShowWindow(arriba, if abierto { 8 } else { 0 });
        ShowWindow(tiras, if con_tiras { 8 } else { 0 });
        InvalidateRect(arriba, null(), 0);
        InvalidateRect(tiras, null(), 0);
    }
}
/// Pone al día cuántas fichas hay y por dónde se va: si ha cambiado, se lleva a la vista.
pub fn al_dia(cuantas: usize, actual: usize) {
    let Some(Some((v, s))) = con(|l| {
        if !l.sitio.3 || l.hoja == Hoja::Indice {
            return None;
        }
        l.cuantas = cuantas;
        if l.actual != actual {
            l.actual = actual;
            if matches!(l.hoja, Hoja::Paginas | Hoja::Resultados) {
                let r = l.ficha(actual);
                let a = l.e(AIRE);
                if r.y0 < a {
                    l.y = (l.y + r.y0 - a).max(0);
                } else if r.y1 + a > l.h {
                    l.y += r.y1 + a - l.h;
                }
            }
        }
        l.acota();
        Some(l.barra())
    }) else {
        return;
    };
    unsafe {
        SetScrollInfo(v, 1, &s, 1);
        InvalidateRect(v, null(), 0);
    }
}
/// La rueda del ratón, cuando está encima de las tiras. Falso si no las hay.
pub fn rueda(d: f64) -> bool {
    let Some(Some(d)) = con(|l| (l.sitio.3 && l.hoja != Hoja::Indice).then(|| (-d * 90.0 * l.k) as i32)) else { return false };
    desplaza(|y| y + d);
    true
}
fn desplaza(f: impl FnOnce(i32) -> i32) {
    if let Some((v, s)) = con(|l| {
        l.y = f(l.y);
        l.acota();
        l.encima = None;
        l.barra()
    }) {
        unsafe {
            SetScrollInfo(v, 1, &s, 1);
            InvalidateRect(v, null(), 0);
        }
    }
}

fn crea(padre: H) {
    unsafe {
        let inst = GetModuleHandleW(null());
        let ventana = |clase: &str, proc_: Proc, est: u32| {
            let clase = ancho(clase);
            let c = WNDCLASSEXW {
                tam: std::mem::size_of::<WNDCLASSEXW>() as u32,
                estilo: 0,
                proc_,
                mas_clase: 0,
                mas_ventana: 0,
                inst,
                icono: null_mut(),
                cursor: LoadCursorW(null_mut(), 32649),
                fondo: null_mut(),
                menu: null(),
                nombre: clase.as_ptr(),
                icono_peq: null_mut(),
            };
            RegisterClassExW(&c);
            CreateWindowExW(0, clase.as_ptr(), null(), 0x44000000 | est, 0, 0, 10, 10, padre, null_mut(), inst, null_mut())
        };
        let (arriba, tiras) = (ventana("FoliumPestanas", pestanas, 0), ventana("FoliumTiras", tiras, 0x00200000));
        let l = Lateral { arriba, tiras, k: 1.0, noche: false, hoja: Hoja::Indice, hojas: vec![], w: 0, h: 0, y: 0, cuantas: 0, actual: 0, encima_arriba: None, encima: None, sitio: (0, 0, 0, false, Hoja::Indice), lienzo: None };
        LATERAL.with(|b| *b.borrow_mut() = Some(l));
    }
}
unsafe fn avisa_al_salir(v: H) {
    let mut t = TRACKMOUSEEVENT { tam: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, que: 2, v, ms: 0 };
    TrackMouseEvent(&mut t);
}
/// Escribe algo con la letra de la aplicación.
pub unsafe fn pon(dc: H, t: &str, alto: i32, peso: i32, color: u32, mut r: RECT, como: u32) {
    let f = CreateFontW(-alto, 0, 0, 0, peso, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
    let viejo = SelectObject(dc, f);
    SetBkMode(dc, 1);
    SetTextColor(dc, color);
    DrawTextW(dc, ancho(t).as_ptr(), -1, &mut r, como);
    SelectObject(dc, viejo);
    DeleteObject(f);
}
pub unsafe fn llena(dc: H, r: RECT, c: u32) {
    let p = CreateSolidBrush(c);
    FillRect(dc, &r, p);
    DeleteObject(p);
}

unsafe extern "system" fn pestanas(v: H, m: u32, w: usize, l: isize) -> isize {
    let (x, y) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    let en = |b: &Lateral| (0..b.hojas.len()).find(|i| (b.pestana(*i).x0..b.pestana(*i).x1).contains(&x) && y >= 0);
    match m {
        WM_PAINT => {
            let mut p: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(v, &mut p);
            con(|b| {
                let c = colores(b.noche);
                let h = b.e(PESTANAS);
                llena(dc, RECT { x0: 0, y0: 0, x1: b.w_arriba(), y1: h }, c[0]);
                for (i, (q, vale)) in b.hojas.iter().enumerate() {
                    let r = b.pestana(i);
                    if *vale && b.encima_arriba == Some(i) {
                        llena(dc, r, c[5]);
                    }
                    let color = if b.hoja == *q { c[4] } else if *vale { c[2] } else { c[3] };
                    let pluma = CreatePen(0, b.e(1.6).max(1), color);
                    let viejo = SelectObject(dc, pluma);
                    let (x, y) = ((r.x0 + r.x1) / 2, h / 2 - b.e(1.0));
                    for raya in q.dibujo() {
                        let p: Vec<POINT> = raya.iter().map(|p| POINT { x: x + b.e(p.0 as f64 * 0.9), y: y + b.e(p.1 as f64 * 0.9) }).collect();
                        Polyline(dc, p.as_ptr(), p.len() as i32);
                    }
                    SelectObject(dc, viejo);
                    DeleteObject(pluma);
                    if b.hoja == *q {
                        llena(dc, RECT { x0: r.x0 + b.e(6.0), y0: h - b.e(3.0), x1: r.x1 - b.e(6.0), y1: h - 1 }, c[4]);
                    }
                }
                llena(dc, RECT { x0: 0, y0: h - 1, x1: b.w_arriba(), y1: h }, c[3]);
            });
            EndPaint(v, &p);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let cambia = con(|b| {
                let e = if m == WM_MOUSEMOVE { en(b) } else { None };
                (e != b.encima_arriba).then(|| {
                    b.encima_arriba = e;
                    InvalidateRect(v, null(), 0);
                    avisa_al_salir(v);
                    e.map(|i| b.hojas[i].0.nombre())
                })
            });
            // en las pestañas solo hay un dibujo
            if let Some(Some(n)) = cambia {
                app::con(|a| if let Some(n) = n { a.dice(n) } else { a.calla() });
            }
            return 0;
        }
        WM_LBUTTONDOWN => {
            // la que ya está puesta no se quita tocándola
            let q = con(|b| en(b).map(|i| b.hojas[i]).filter(|q| q.0 != b.hoja && q.1)).flatten();
            if let Some((q, _)) = q {
                orden(GetParent(v), q.orden());
                SetFocus(GetParent(v));
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}

/// Lo que hay que pintar de cada ficha: la página, lo que mide, su dibujo si ya está, y el marcador.
pub struct Ficha {
    pub pagina: usize,
    pub medidas: (usize, usize),
    pub dibujo: Option<Arc<Tesela>>,
    pub marca: Option<Marca>,
}

/// Las listas que son solo letras.
unsafe fn pinta_lista(dc: H) {
    let Some((hoja, ven)) = con(|l| (l.hoja, l.visibles())) else { return };
    let Some(filas) = app::con(|a| a.renglones(hoja, ven.clone())) else { return };
    con(|l| {
        let Some(mut z) = l.toma_lienzo() else { return };
        let (w, h) = (z.w, z.h);
        let c = colores(l.noche);
        GdiFlush();
        z.px().fill(al_reves(c[0]));
        match &filas {
            Err(nada) => pon(z.dc, nada, l.e(13.5), 400, c[2], RECT { x0: l.e(24.0), y0: l.e(32.0), x1: l.w - l.e(8.0), y1: l.h }, 0x810),
            Ok(filas) => {
                for (k, f) in filas.iter().enumerate() {
                    l.renglon(&mut z, ven.start + k, f, &c);
                }
            }
        }
        BitBlt(dc, 0, 0, w as i32, h as i32, z.dc, 0, 0, 0x00CC0020);
        l.lienzo = Some(z);
    });
}
impl Lateral {
    /// La imagen donde se pinta todo antes de enseñarlo, del tamaño de la zona.
    fn toma_lienzo(&mut self) -> Option<Lienzo> {
        let (w, h) = ((self.w + unsafe { GetSystemMetrics(2) }).max(1) as usize, self.h.max(1) as usize);
        self.lienzo.take().filter(|z| (z.w, z.h) == (w, h)).or_else(|| Lienzo::nuevo(w, h))
    }
    unsafe fn renglon(&self, z: &mut Lienzo, i: usize, f: &Renglon, c: &[u32; 6]) {
        let e = |x: f64| self.e(x);
        let r = self.ficha(i);
        let (w, h) = (z.w, z.h);
        if f.elegido || self.encima.is_some_and(|e| e.0 == i) {
            GdiFlush();
            llena_px(z.px(), w, h, r, al_reves(c[5]));
        }
        if f.elegido {
            llena(z.dc, RECT { x1: r.x0 + e(3.0), ..r }, c[4]);
        }
        let letra = c[if f.floja { 2 } else { 1 }];
        if self.hoja == Hoja::Capas {
            let x = r.x0 + e(16.0 + 18.0 * f.nivel.min(8) as f64);
            let m = (r.y0 + r.y1) / 2;
            if let Some(si) = f.casilla {
                let q = RECT { x0: x, y0: m - e(7.5), x1: x + e(15.0), y1: m + e(7.5) };
                llena(z.dc, q, c[if f.floja { 3 } else { 2 }]);
                let g = e(1.5).max(1);
                llena(z.dc, RECT { x0: q.x0 + g, y0: q.y0 + g, x1: q.x1 - g, y1: q.y1 - g }, c[0]);
                if si {
                    let g = e(4.0).max(2 * g);
                    llena(z.dc, RECT { x0: q.x0 + g, y0: q.y0 + g, x1: q.x1 - g, y1: q.y1 - g }, c[if f.floja { 2 } else { 4 }]);
                }
            }
            let x = if f.casilla.is_some() { x + e(24.0) } else { x };
            pon(z.dc, &f.cabeza, e(13.5), if f.casilla.is_some() { 400 } else { 600 }, letra, RECT { x0: x, x1: r.x1 - e(6.0), ..r }, 0x8824);
            return;
        }
        let x = r.x0 + e(16.0);
        if let Some([a, b, d]) = f.color {
            llena(z.dc, RECT { x0: r.x0 + e(7.0), y0: r.y0 + e(8.0), x1: r.x0 + e(11.0), y1: r.y1 - e(8.0) }, a as u32 | (b as u32) << 8 | (d as u32) << 16);
        }
        pon(z.dc, &f.cabeza, e(12.0), 400, c[2], RECT { x0: x, y0: r.y0 + e(7.0), x1: r.x1 - e(8.0), y1: r.y0 + e(24.0) }, 0x8824);
        let mut t = RECT { x0: x, y0: r.y0 + e(26.0), x1: r.x1 - e(8.0), y1: r.y1 - e(8.0) };
        if self.hoja == Hoja::Notas {
            // dos renglones como mucho
            return pon(z.dc, &f.dice[1], e(13.5), 400, letra, t, 0xA810);
        }
        // lo encontrado, siempre a la vista: de lo de delante, solo el final
        let corto = f.dice[0].chars().count().saturating_sub(16);
        let antes: String = f.dice[0].chars().skip(corto).collect();
        let antes = if corto > 0 { format!("…{}", antes.split_once(' ').map_or(&*antes, |p| p.1)) } else { antes };
        for (k, (s, peso)) in [(&antes, 400), (&f.dice[1], 700), (&f.dice[2], 400)].into_iter().enumerate() {
            if t.x0 < t.x1 {
                pon(z.dc, s, e(13.5), peso, if k == 1 { c[4] } else { letra }, t, 0x8824);
                t.x0 += mide(z.dc, s, e(13.5), peso);
            }
        }
    }
}
/// Lo que ocupa algo escrito en un renglón.
unsafe fn mide(dc: H, t: &str, alto: i32, peso: i32) -> i32 {
    let f = CreateFontW(-alto, 0, 0, 0, peso, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
    let viejo = SelectObject(dc, f);
    let mut r = RECT::default();
    // los espacios del final también cuentan
    let n = t.len() - t.trim_end().len();
    DrawTextW(dc, ancho(&format!("{}{}", t.trim_end(), "\u{A0}".repeat(n))).as_ptr(), -1, &mut r, 0xC20);
    SelectObject(dc, viejo);
    DeleteObject(f);
    r.x1
}
unsafe fn pinta_tiras(dc: H) {
    if con(|l| matches!(l.hoja, Hoja::Notas | Hoja::Capas | Hoja::Resultados)) == Some(true) {
        return pinta_lista(dc);
    }
    // lo que se ve, y una pantalla más para cuando se siga bajando
    let Some((hoja, ven, mas, cw, ch)) = con(|l| {
        let v = l.visibles();
        let mas = (v.end + 2 * v.len().max(1)).min(l.cuantas);
        let r = l.ficha(0);
        let (w, h) = if l.hoja == Hoja::Marcadores { (l.e(62.0), l.e(80.0)) } else { (r.x1 - r.x0, r.y1 - r.y0 - l.e(PIE)) };
        (l.hoja, v.clone(), mas, w.max(1) as usize, h.max(1) as usize)
    }) else {
        return;
    };
    let Some(Some((fichas, juntas))) = app::con(|a| a.fichas(hoja, ven.start..mas, cw, ch)) else { return };
    con(|l| {
        let Some(mut z) = l.toma_lienzo() else { return };
        let (w, h) = (z.w, z.h);
        let c = colores(l.noche);
        GdiFlush();
        z.px().fill(al_reves(c[0]));
        let papel = if l.noche { 0x141414 } else { 0xFFFFFF };
        // primero los dibujos, y encima las letras
        for (k, f) in fichas.iter().enumerate().take(ven.len()) {
            let i = ven.start + k;
            let r = l.ficha(i);
            if hoja == Hoja::Marcadores && l.encima.is_some_and(|e| e.0 == i) {
                llena_px(z.px(), w, h, r, al_reves(c[5]));
            }
            let x0 = if hoja == Hoja::Marcadores { r.x0 + l.e(AIRE) + (cw as i32 - f.medidas.0 as i32) / 2 } else { r.x0 + (cw as i32 - f.medidas.0 as i32) / 2 };
            let y0 = if hoja == Hoja::Marcadores { r.y0 + (r.y1 - r.y0 - f.medidas.1 as i32) / 2 } else { r.y0 + (ch as i32 - f.medidas.1 as i32) / 2 };
            let q = RECT { x0, y0, x1: x0 + f.medidas.0 as i32, y1: y0 + f.medidas.1 as i32 };
            let (g, borde) = if hoja == Hoja::Paginas && juntas.contains(&f.pagina) {
                (l.e(3.0).max(2), c[4])
            } else if hoja == Hoja::Paginas && l.encima.is_some_and(|e| e.0 == i) {
                (l.e(2.0), c[2])
            } else {
                (1, c[3])
            };
            llena_px(z.px(), w, h, RECT { x0: q.x0 - g, y0: q.y0 - g, x1: q.x1 + g, y1: q.y1 + g }, al_reves(borde));
            llena_px(z.px(), w, h, q, papel);
            if let Some(t) = &f.dibujo {
                pega(z.px(), w, h, x0, y0, t);
            }
            if hoja == Hoja::Paginas && f.marca.is_some() {
                let (a, b) = (l.e(8.0), l.e(15.0));
                llena_px(z.px(), w, h, RECT { x0: q.x1 - a - l.e(7.0), y0: q.y0, x1: q.x1 - l.e(7.0), y1: q.y0 + b }, 0xC8322B);
            }
        }
        for (k, f) in fichas.iter().enumerate().take(ven.len()) {
            let i = ven.start + k;
            let r = l.ficha(i);
            let n = format!("{}", f.pagina + 1);
            if hoja == Hoja::Paginas {
                let si = juntas.contains(&f.pagina);
                pon(z.dc, &n, l.e(12.5), if si { 600 } else { 400 }, if si { c[4] } else { c[2] }, RECT { y0: r.y1 - l.e(PIE), ..r }, 0x825);
                continue;
            }
            let x0 = r.x0 + l.e(2.0 * AIRE) + cw as i32;
            let nombre = f.marca.as_ref().map(|m| &m.nombre[..]).filter(|n| !n.is_empty());
            let t = RECT { x0, y0: r.y0 + l.e(12.0), x1: r.x1 - l.e(36.0), y1: r.y0 + l.e(50.0) };
            // dos renglones como mucho, y lo que no quepa, con puntos
            let pagina = di("Página {}", &[&n]);
            pon(z.dc, nombre.unwrap_or(&pagina), l.e(13.5), 600, c[1], t, 0xA810);
            if nombre.is_some() {
                pon(z.dc, &pagina, l.e(12.5), 400, c[2], RECT { y0: r.y0 + l.e(54.0), y1: r.y0 + l.e(74.0), ..t }, 0x824);
            }
            if let Some((_, aspa)) = l.encima.filter(|e| e.0 == i) {
                let q = RECT { x0: r.x1 - l.e(34.0), y0: r.y0, x1: r.x1, y1: r.y0 + l.e(34.0) };
                pon(z.dc, "×", l.e(20.0), 400, if aspa { c[1] } else { c[2] }, q, 0x825);
            }
        }
        if fichas.is_empty() && hoja == Hoja::Marcadores {
            let r = RECT { x0: l.e(24.0), y0: l.e(32.0), x1: l.w - l.e(8.0), y1: l.h };
            pon(z.dc, t("Aquí salen las páginas que marques.\n\nPara marcar la que estás leyendo, pulsa Ctrl+D."), l.e(13.5), 400, c[2], r, 0x810);
        }
        BitBlt(dc, 0, 0, w as i32, h as i32, z.dc, 0, 0, 0x00CC0020);
        l.lienzo = Some(z);
    });
}
pub fn llena_px(px: &mut [u32], w: usize, h: usize, r: RECT, c: u32) {
    let (x0, x1) = (r.x0.clamp(0, w as i32) as usize, r.x1.clamp(0, w as i32) as usize);
    for y in r.y0.clamp(0, h as i32) as usize..r.y1.clamp(0, h as i32) as usize {
        if x0 < x1 {
            px[y * w..][x0..x1].fill(c);
        }
    }
}
pub fn pega(px: &mut [u32], w: usize, h: usize, x: i32, y: i32, t: &Tesela) {
    for (j, f) in t.px.as_chunks::<4>().0.chunks_exact(t.w).enumerate() {
        let y = y + j as i32;
        if (0..h as i32).contains(&y) {
            for (i, p) in f.iter().enumerate() {
                let x = x + i as i32;
                if (0..w as i32).contains(&x) {
                    px[y as usize * w + x as usize] = u32::from_le_bytes(*p);
                }
            }
        }
    }
}

unsafe extern "system" fn tiras(v: H, m: u32, w: usize, l: isize) -> isize {
    let (x, y) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    match m {
        WM_PAINT => {
            let mut p: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(v, &mut p);
            pinta_tiras(dc);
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
                    avisa_al_salir(v);
                }
            });
            return 0;
        }
        WM_LBUTTONDOWN | WM_RBUTTONUP => {
            let Some(Some((hoja, (i, aspa)))) = con(|b| b.en(x, y).map(|e| (b.hoja, e))) else { return 0 };
            let padre = GetParent(v);
            match (hoja, m) {
                (Hoja::Marcadores, WM_RBUTTONUP) => menu_de_marca(padre, v, x, y, i),
                (Hoja::Marcadores, _) if aspa => app::quita_marca(i),
                (Hoja::Notas, WM_RBUTTONUP) => menu_de_fila(padre, v, x, y, i),
                (_, WM_LBUTTONDOWN) => app::ve_a_ficha(hoja, i),
                _ => {}
            }
            SetFocus(padre);
            return 0;
        }
        WM_MOUSEWHEEL => {
            rueda((w >> 16) as u16 as i16 as f64 / 120.0);
            return 0;
        }
        WM_VSCROLL => {
            let mut s = SCROLLINFO { tam: 28, que: 0x17, min: 0, max: 0, pagina: 0, pos: 0, pista: 0 };
            GetScrollInfo(v, 1, &mut s);
            let Some((linea, h)) = con(|b| (b.e(40.0), b.h)) else { return 0 };
            desplaza(|y| match w & 0xffff {
                0 => y - linea,
                1 => y + linea,
                2 => y - h * 9 / 10,
                3 => y + h * 9 / 10,
                4 | 5 => s.pista,
                6 => 0,
                7 => i32::MAX,
                _ => y,
            });
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}
