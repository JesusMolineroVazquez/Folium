//! La barra de dibujar: arriba en el centro, encima del documento.
use crate::anotar::{self, Util, COLORES};
use crate::api::*;
use crate::app;
use crate::idioma::t;
use crate::ordenes::tecla;
use folium_core::anota::Clase;
use std::cell::RefCell;
use std::ptr::{null, null_mut};

/// Medidas sin escalar.
const ALTO: i32 = 46;
const BOTON: i32 = 34;
const COLOR: i32 = 28;
const AIRE: i32 = 8;
const LISTO: i32 = 62;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Que {
    Util(Util),
    Figuras,
    Medir,
    Color(usize),
    Grueso(usize),
    Deshacer,
    Rehacer,
    Listo,
}
/// Lo que hay, de izquierda a derecha, y lo que ocupa; con nada, un hueco.
const COSAS: [(Option<Que>, i32); 22] = [
    (Some(Que::Util(Util::Lapiz)), BOTON),
    (Some(Que::Util(Util::Rotulador)), BOTON),
    (Some(Que::Util(Util::Goma)), BOTON),
    (Some(Que::Util(Util::Nota)), BOTON),
    (Some(Que::Util(Util::Texto)), BOTON),
    (Some(Que::Figuras), BOTON),
    (Some(Que::Medir), BOTON),
    (None, AIRE),
    (Some(Que::Color(0)), COLOR),
    (Some(Que::Color(1)), COLOR),
    (Some(Que::Color(2)), COLOR),
    (Some(Que::Color(3)), COLOR),
    (Some(Que::Color(4)), COLOR),
    (None, AIRE),
    (Some(Que::Grueso(0)), COLOR),
    (Some(Que::Grueso(1)), COLOR),
    (Some(Que::Grueso(2)), COLOR),
    (None, AIRE),
    (Some(Que::Deshacer), BOTON),
    (Some(Que::Rehacer), BOTON),
    (None, AIRE),
    (Some(Que::Listo), LISTO),
];

struct Barra {
    v: H,
    k: f64,
    /// Va en dos renglones.
    dos: bool,
    encima: Option<Que>,
}
thread_local! {
    static BARRA: RefCell<Option<Barra>> = const { RefCell::new(None) };
}
fn con<R>(f: impl FnOnce(&mut Barra) -> R) -> Option<R> {
    BARRA.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}
/// Las de cada renglón: si no caben en uno, las herramientas van arriba y lo demás, debajo.
fn renglones(dos: bool) -> Vec<&'static [(Option<Que>, i32)]> {
    let corte = COSAS.iter().position(|c| c.0.is_none()).unwrap();
    if dos { vec![&COSAS[..corte], &COSAS[corte + 1..]] } else { vec![&COSAS] }
}
fn ancho_de_todo(dos: bool) -> i32 {
    renglones(dos).iter().map(|r| r.iter().map(|c| c.1).sum::<i32>()).max().unwrap() + 2 * AIRE
}

fn mide(c: Clase) -> bool {
    matches!(c, Clase::Distancia | Clase::Area)
}

impl Barra {
    fn e(&self, x: i32) -> i32 {
        (x as f64 * self.k).round() as i32
    }
    fn botones(&self) -> Vec<(Que, RECT)> {
        let mut v = vec![];
        for (k, r) in renglones(self.dos).into_iter().enumerate() {
            let (mut x, y) = (AIRE, (ALTO - AIRE / 2) * k as i32);
            for (q, w) in r {
                if let Some(q) = q {
                    v.push((*q, RECT { x0: self.e(x), y0: self.e(y + (ALTO - BOTON) / 2), x1: self.e(x + w), y1: self.e(y + (ALTO + BOTON) / 2) }));
                }
                x += w;
            }
        }
        v
    }
    fn en(&self, x: i32, y: i32) -> Option<Que> {
        self.botones().into_iter().find(|(_, r)| (r.x0..r.x1).contains(&x) && (r.y0..r.y1).contains(&y)).map(|b| b.0)
    }
    unsafe fn pinta(&self, dc: H) {
        let Some((noche, util, cual, color, grueso, atras, adelante)) = app::con(|a| {
            let c = a.anotar.cual();
            let d = a.vista.as_ref().map(|v| (v.libro.doc().puede_deshacer(), v.libro.doc().puede_rehacer())).unwrap_or_default();
            (a.ajustes.noche, a.anotar.util, c, a.anotar.color[c], a.anotar.grueso[c], d.0, d.1)
        }) else {
            return;
        };
        // papel, letra, letra floja, borde, lo que tiene el ratón encima y lo puesto
        let c: [u32; 6] = if noche { [0x2B2928, 0xE8E8E8, 0x77736F, 0x4A4644, 0x45413F, 0x6A5230] } else { [0xFFFFFF, 0x202020, 0xB4B0AC, 0xD0CCC8, 0xEDEAE8, 0xF7DEC8] };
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
        for (q, b) in self.botones() {
            let puesto = match q {
                Que::Util(u) => u == util,
                Que::Grueso(i) => i == grueso,
                Que::Figuras => matches!(util, Util::Figura(c) if !mide(c)),
                Que::Medir => util == Util::Escala || matches!(util, Util::Figura(c) if mide(c)),
                _ => false,
            };
            if puesto || self.encima == Some(q) {
                llena(&b, if puesto { c[5] } else { c[4] });
            }
            let (x, y) = ((b.x0 + b.x1) / 2, (b.y0 + b.y1) / 2);
            let raya = |g: i32, color: u32, v: &[(i32, i32)]| {
                let pluma = CreatePen(0, self.e(g).max(1), color);
                let viejo = SelectObject(dc, pluma);
                let p: Vec<POINT> = v.iter().map(|q| POINT { x: x + self.e(q.0), y: y + self.e(q.1) }).collect();
                Polyline(dc, p.as_ptr(), p.len() as i32);
                SelectObject(dc, viejo);
                DeleteObject(pluma);
            };
            let bola = |r: i32, relleno: u32, borde: u32, g: i32| {
                let (pluma, p) = (CreatePen(0, self.e(g).max(1), borde), CreateSolidBrush(relleno));
                let (a, b) = (SelectObject(dc, pluma), SelectObject(dc, p));
                let r = self.e(r);
                Ellipse(dc, x - r, y - r, x + r + 1, y + r + 1);
                SelectObject(dc, a);
                SelectObject(dc, b);
                DeleteObject(pluma);
                DeleteObject(p);
            };
            let de = |c: [u8; 3]| c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16;
            match q {
                Que::Util(Util::Lapiz) => {
                    raya(2, c[1], &[(-8, 8), (-6, 2), (4, -8), (8, -4), (-2, 6), (-8, 8)]);
                    raya(1, c[1], &[(1, -5), (6, 0)]);
                }
                Que::Util(Util::Rotulador) => {
                    raya(2, c[1], &[(-4, 3), (-4, -2), (3, -9), (8, -4), (1, 3), (-4, 3)]);
                    raya(3, de(COLORES[1][app::con(|a| a.anotar.color[1]).unwrap_or(0)]), &[(-9, 9), (8, 9)]);
                }
                Que::Util(Util::Goma) => {
                    raya(2, c[1], &[(-8, 3), (2, -7), (8, -1), (-1, 8), (-4, 8), (-8, 3)]);
                    raya(2, c[1], &[(-3, -2), (4, 4)]);
                }
                Que::Util(Util::Texto) => {
                    raya(2, c[1], &[(-7, -8), (7, -8)]);
                    raya(2, c[1], &[(0, -8), (0, 9)]);
                    raya(1, c[1], &[(-3, 8), (4, 8)]);
                }
                // el de la figura que se está usando
                Que::Figuras => match util {
                    Util::Figura(Clase::Recuadro) => raya(2, c[1], &[(-8, -6), (8, -6), (8, 6), (-8, 6), (-8, -6)]),
                    Util::Figura(Clase::Nube) => raya(2, c[1], &[(-7, 5), (-9, 2), (-7, -1), (-7, -5), (-3, -7), (0, -5), (3, -7), (7, -5), (7, -1), (9, 2), (7, 5), (3, 6), (0, 5), (-3, 6), (-7, 5)]),
                    _ => {
                        raya(2, c[1], &[(-8, 8), (8, -8)]);
                        raya(2, c[1], &[(1, -8), (8, -8), (8, -1)]);
                    }
                },
                Que::Medir => {
                    raya(2, c[1], &[(-10, -5), (10, -5), (10, 5), (-10, 5), (-10, -5)]);
                    [(-6, 0), (-2, 2), (2, 0), (6, 2)].iter().for_each(|p| raya(1, c[1], &[(p.0, -5), *p]));
                }
                Que::Util(_) => {
                    raya(2, c[1], &[(-8, -7), (8, -7), (8, 3), (3, 8), (-8, 8), (-8, -7)]);
                    raya(1, c[1], &[(-4, -2), (5, -2)]);
                    raya(1, c[1], &[(-4, 2), (2, 2)]);
                }
                Que::Color(i) => {
                    if i == color {
                        bola(12, c[0], c[1], 2);
                    }
                    bola(8, de(COLORES[cual][i]), c[3], 1);
                }
                Que::Grueso(i) => bola([2, 4, 7][i], c[1], c[1], 1),
                Que::Deshacer | Que::Rehacer => {
                    let si = if q == Que::Deshacer { atras } else { adelante };
                    let s = if q == Que::Deshacer { 1 } else { -1 };
                    let c = if si { c[1] } else { c[2] };
                    raya(2, c, &[(-2 * s, -8), (-7 * s, -3), (-2 * s, 2)]);
                    raya(2, c, &[(-7 * s, -3), (3 * s, -3), (7 * s, 0), (7 * s, 4), (3 * s, 7), (-3 * s, 7)]);
                }
                Que::Listo => {
                    let f = CreateFontW(-self.e(15), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, ancho("Segoe UI").as_ptr());
                    let viejo = SelectObject(dc, f);
                    SetBkMode(dc, 1);
                    SetTextColor(dc, if noche { 0xC2D67F } else { 0x5A6914 });
                    let mut r = b;
                    DrawTextW(dc, ancho(t("Listo")).as_ptr(), -1, &mut r, 0x25);
                    SelectObject(dc, viejo);
                    DeleteObject(f);
                }
            }
        }
    }
    fn dice(q: Que) -> &'static str {
        match q {
            Que::Util(Util::Lapiz) => t("Lápiz"),
            Que::Util(Util::Rotulador) => t("Rotulador"),
            Que::Util(Util::Goma) => t("Goma: borra trazos, subrayados y figuras"),
            Que::Util(Util::Texto) => t("Escribir texto"),
            Que::Util(_) => t("Poner una nota"),
            Que::Figuras => t("Flechas, recuadros y nubes"),
            Que::Medir => t("Medir distancias y áreas"),
            Que::Color(_) => t("Color"),
            Que::Grueso(i) => [t("Fino"), t("Normal"), t("Grueso")][i],
            Que::Deshacer => t("Deshacer (Ctrl+Z)"),
            Que::Rehacer => t("Rehacer (Ctrl+Y)"),
            Que::Listo => t("Volver a leer"),
        }
    }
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
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let cambia = con(|b| {
                let e = if m == WM_MOUSEMOVE { b.en(x, y) } else { None };
                (e != b.encima).then(|| {
                    b.encima = e;
                    InvalidateRect(v, null(), 0);
                    let mut t = TRACKMOUSEEVENT { tam: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, que: 2, v, ms: 0 };
                    TrackMouseEvent(&mut t);
                    e.map(Barra::dice)
                })
            });
            if let Some(Some(t)) = cambia {
                app::con(|a| if let Some(t) = t { a.dice(t) } else { a.calla() });
            }
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let p = GetParent(v);
            let q = con(|b| b.en(x, y)).flatten();
            match q {
                Some(Que::Figuras | Que::Medir) => {
                    let b = con(|b| b.botones().into_iter().find(|b| Some(b.0) == q)).flatten().map_or(RECT::default(), |b| b.1);
                    anotar::menu_de_figuras(p, v, b.x0, b.y1, q == Some(Que::Medir));
                }
                Some(Que::Util(u)) => anotar::usa(p, u),
                Some(Que::Color(i)) => anotar::color(i),
                Some(Que::Grueso(i)) => anotar::grueso(i),
                Some(Que::Deshacer) => anotar::deshace(p, true),
                Some(Que::Rehacer) => anotar::deshace(p, false),
                Some(Que::Listo) => anotar::deja(p),
                None => {}
            }
            SetFocus(p);
            return 0;
        }
        WM_KEYDOWN if tecla(GetParent(v), w) => return 0,
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => return SendMessageW(GetParent(v), m, w, l),
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}

pub fn abre(padre: H) {
    unsafe {
        if con(|_| ()).is_none() {
            let inst = GetModuleHandleW(null());
            let clase = ancho("FoliumTinta");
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
            BARRA.with(|b| *b.borrow_mut() = Some(Barra { v, k: 1.0, dos: false, encima: None }));
        }
        if let Some(v) = con(|b| b.v) {
            coloca();
            ShowWindow(v, 5);
            al_dia();
        }
    }
}
pub fn abierta() -> bool {
    con(|b| b.v).is_some_and(|v| unsafe { IsWindowVisible(v) } != 0)
}
pub fn esconde() {
    if let Some(v) = con(|b| b.v) {
        unsafe { ShowWindow(v, 0) };
    }
}
pub fn al_dia() {
    if let Some(v) = con(|b| b.v) {
        unsafe { InvalidateRect(v, null(), 0) };
    }
}
/// La lleva a su sitio, que se mueve con la ventana.
pub fn coloca() {
    let Some((k, izq, arr, hay)) = app::con(|a| (a.normal * 0.75, a.izq(), a.arr(), a.hueco().0)) else { return };
    let Some((v, w, h)) = con(|b| {
        b.k = k;
        b.dos = b.e(ancho_de_todo(false)) > hay;
        (b.v, b.e(ancho_de_todo(b.dos)), b.e(if b.dos { 2 * ALTO - AIRE / 2 } else { ALTO }))
    }) else {
        return;
    };
    unsafe {
        let mut r = RECT::default();
        GetClientRect(GetParent(v), &mut r);
        SetWindowPos(v, null_mut(), (izq + (r.x1 - izq - w) / 2).max(0), arr, w, h, 0x14);
        InvalidateRect(v, null(), 0);
    }
}
