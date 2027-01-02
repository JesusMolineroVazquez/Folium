//! Los paneles de los lados. A la izquierda, el índice, las páginas en pequeño, los marcadores y lo encontrado; a la derecha, las notas, las
//! medidas y las capas. Arriba llevan sus pestañas, y debajo lo de la que esté puesta. El índice es un árbol de Windows, y va en `panel`.
use super::iconos::Icono;
use super::lienzo::Lienzo;
use super::pintor::{avisa_al_salir, crea, en_pantalla, Pintor, CENTRO, DERECHA, IZQUIERDA, PUNTOS, RENGLONES};
use super::tema::{tema, Tema};
use crate::api::*;
use crate::app;
use crate::apuntes::Marca;
use crate::idioma::{di, t};
use crate::orden::*;
use crate::ordenes::{menu_de_fila, menu_de_marca, orden};
use folium_visor::taller::Tesela;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lado {
    Izquierdo,
    Derecho,
}
/// Lo que hay puesto debajo de las pestañas. Las tres primeras se recuerdan por su número.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Hoja {
    #[default]
    Indice,
    Paginas,
    Marcadores,
    /// Lo encontrado: solo está mientras se busca.
    Resultados,
    Notas,
    Medidas,
    Capas,
}
impl Hoja {
    /// Las de la izquierda que se recuerdan, en el orden de los ajustes.
    pub const TODAS: [Hoja; 3] = [Hoja::Indice, Hoja::Paginas, Hoja::Marcadores];
    fn nombre(self) -> &'static str {
        match self {
            Hoja::Indice => t("Índice"),
            Hoja::Paginas => t("Páginas"),
            Hoja::Marcadores => t("Marcas"),
            Hoja::Resultados => t("Resultados de la búsqueda"),
            Hoja::Notas => t("Notas y subrayados"),
            Hoja::Medidas => t("Medidas"),
            Hoja::Capas => t("Capas"),
        }
    }
    fn orden(self) -> usize {
        [INDICE, MINIATURAS, MARCADORES, LISTA, NOTAS, MEDIDAS, CAPAS][self as usize]
    }
    /// Lo que mide cada renglón, sin escalar. Nada si son páginas en pequeño.
    fn renglon(self) -> Option<f64> {
        match self {
            Hoja::Indice | Hoja::Paginas => None,
            Hoja::Marcadores => Some(RENGLON),
            Hoja::Notas => Some(80.0),
            Hoja::Medidas => Some(64.0),
            Hoja::Capas => Some(38.0),
            Hoja::Resultados => Some(58.0),
        }
    }
}
/// Un renglón de una lista: lo que pone arriba y lo que dice, con lo de en medio más marcado.
#[derive(Default)]
pub struct Renglon {
    pub cabeza: String,
    /// Lo que va a la derecha de la cabeza.
    pub pie: String,
    pub dice: [String; 3],
    pub color: Option<[u8; 3]>,
    /// Lleva una casilla, puesta o no.
    pub casilla: Option<bool>,
    pub nivel: u8,
    pub floja: bool,
    pub elegido: bool,
}

/// Medidas sin escalar: las pestañas, lo que se deja entre fichas, el número de debajo y el renglón de un marcador.
const PESTANAS: f64 = 45.0;
/// Por dónde se coge el borde de un panel, para hacerlo más ancho o más estrecho.
pub const BORDE: f64 = 6.0;
/// Lo que pide de ancho cada columna de páginas en pequeño.
const COLUMNA: f64 = 135.0;
const AIRE: f64 = 14.0;
const PIE: f64 = 22.0;
const RENGLON: f64 = 96.0;

/// Dónde va uno: por dónde empieza, lo que mide, si se ve y qué enseña. Sin pestañas son solo las páginas, en una tira estrecha.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Sitio {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub abierto: bool,
    pub hoja: Hoja,
    pub con_pestanas: bool,
}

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
    sitio: Sitio,
    lienzo: Option<Lienzo>,
}
thread_local! {
    static LATERAL: RefCell<[Option<Lateral>; 2]> = const { RefCell::new([None, None]) };
}
fn con<R>(l: Lado, f: impl FnOnce(&mut Lateral) -> R) -> Option<R> {
    LATERAL.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b[l as usize].as_mut().map(f)))
}
/// De qué lado es una de sus ventanas.
unsafe fn lado(v: H) -> Lado {
    if GetWindowLongPtrW(v, -21) == 0 {
        Lado::Izquierdo
    } else {
        Lado::Derecho
    }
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
        let w = (self.w - self.e(AIRE)) / self.columnas() as i32;
        (w, (w - self.e(AIRE)) * 13 / 10 + self.e(PIE + AIRE))
    }
    fn columnas(&self) -> usize {
        if self.hoja.renglon().is_some() {
            1
        } else {
            (self.w as f64 / (COLUMNA * self.k)).round().max(1.0) as usize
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
        let (w, n) = (self.sitio.w, self.hojas.len().max(1) as i32);
        RECT { x0: w * i as i32 / n, y0: 0, x1: w * (i as i32 + 1) / n, y1: self.e(PESTANAS) }
    }
    fn tema(&self) -> &'static Tema {
        tema(self.noche)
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

/// Pone las pestañas y lo que haya debajo, o lo quita. `hojas` son las que hay y si se pueden elegir.
pub fn coloca(padre: H, l: Lado, sitio: Sitio, hojas: Vec<(Hoja, bool)>, k: f64, noche: bool) {
    if con(l, |_| ()).is_none() {
        if !sitio.abierto {
            return;
        }
        nace(padre, l);
    }
    let Some((arriba, tiras, cambia, viste)) = con(l, |l| {
        let viste = (l.k, l.noche, l.hoja) != (k, noche, sitio.hoja) || l.hojas != hojas;
        if l.hoja != sitio.hoja {
            l.y = 0;
            l.encima = None;
            // que vuelva a buscar por dónde se va
            l.actual = usize::MAX;
        }
        (l.k, l.noche, l.hojas, l.hoja) = (k, noche, hojas, sitio.hoja);
        let cambia = l.sitio != sitio || viste;
        l.sitio = sitio;
        // el sitio de la barra de desplazamiento se guarda siempre
        l.w = sitio.w - unsafe { GetSystemMetrics(2) };
        l.h = sitio.h - if sitio.con_pestanas { alto(k) } else { 0 };
        (l.arriba, l.tiras, cambia, viste)
    }) else {
        return;
    };
    if !cambia {
        return;
    }
    unsafe {
        let a = if sitio.con_pestanas { alto(k) } else { 0 };
        let con_tiras = sitio.abierto && sitio.hoja != Hoja::Indice;
        SetWindowPos(arriba, null_mut(), sitio.x, sitio.y, sitio.w, a.max(1), 0x14);
        SetWindowPos(tiras, null_mut(), sitio.x, sitio.y + a, sitio.w, (sitio.h - a).max(1), 0x14);
        if viste {
            viste_de(tiras, noche);
        }
        ShowWindow(arriba, if sitio.abierto && a > 0 { 8 } else { 0 });
        ShowWindow(tiras, if con_tiras { 8 } else { 0 });
        InvalidateRect(arriba, null(), 0);
        InvalidateRect(tiras, null(), 0);
    }
}
/// Le pone a un control de Windows los colores de día o los de noche.
pub unsafe fn viste_de(v: H, noche: bool) {
    if let Some(p) = quiza("uxtheme.dll", "SetWindowTheme") {
        let f: extern "system" fn(H, *const u16, *const u16) -> i32 = std::mem::transmute(p);
        f(v, ancho(if noche { "DarkMode_Explorer" } else { "Explorer" }).as_ptr(), null());
    }
}
/// Pone al día cuántas fichas hay y por dónde se va: si ha cambiado, se lleva a la vista.
pub fn al_dia(l: Lado, cuantas: usize, actual: usize) {
    let Some(Some((v, s))) = con(l, |l| {
        if !l.sitio.abierto || l.hoja == Hoja::Indice {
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
pub fn rueda(l: Lado, d: f64) -> bool {
    let Some(Some(d)) = con(l, |l| (l.sitio.abierto && l.hoja != Hoja::Indice).then(|| (-d * 90.0 * l.k) as i32)) else { return false };
    desplaza(l, |y| y + d);
    true
}
fn desplaza(l: Lado, f: impl FnOnce(i32) -> i32) {
    if let Some((v, s)) = con(l, |l| {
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

fn nace(padre: H, lado: Lado) {
    unsafe {
        let (arriba, tiras) = (crea("FoliumPestanas", pestanas, 0, padre), crea("FoliumTiras", tiras, 0x00200000, padre));
        for v in [arriba, tiras] {
            SetWindowLongPtrW(v, -21, lado as isize);
        }
        let sitio = Sitio { x: 0, y: 0, w: 0, h: 0, abierto: false, hoja: Hoja::Indice, con_pestanas: true };
        let l = Lateral { arriba, tiras, k: 1.0, noche: false, hoja: Hoja::Indice, hojas: vec![], w: 0, h: 0, y: 0, cuantas: 0, actual: 0, encima_arriba: None, encima: None, sitio, lienzo: None };
        LATERAL.with(|b| b.borrow_mut()[lado as usize] = Some(l));
    }
}

unsafe extern "system" fn pestanas(v: H, m: u32, w: usize, l: isize) -> isize {
    let (x, y) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    let de = lado(v);
    let en = |b: &Lateral| (0..b.hojas.len()).find(|i| (b.pestana(*i).x0..b.pestana(*i).x1).contains(&x) && y >= 0);
    match m {
        WM_NCHITTEST if en_el_borde(v, l) => return -1,
        WM_PAINT => {
            let k = con(de, |b| b.k).unwrap_or(1.0);
            en_pantalla(v, k, |p| {
                con(de, |b| {
                    let c = b.tema();
                    let h = b.e(PESTANAS);
                    p.limpia(c.barra);
                    p.caja(RECT { x0: 0, y0: h - 1, x1: b.sitio.w, y1: h }, c.raya);
                    if let [(q, _)] = b.hojas[..] {
                        // una sola es un título
                        p.texto(q.nombre(), 15.0, 700, c.letra, RECT { x0: b.e(16.0), y0: 0, x1: b.sitio.w - b.e(8.0), y1: h - 1 }, IZQUIERDA | PUNTOS);
                        return;
                    }
                    for (i, (q, vale)) in b.hojas.iter().enumerate() {
                        let (r, si) = (b.pestana(i), b.hoja == *q);
                        let color = if si || *vale && b.encima_arriba == Some(i) { c.letra } else if *vale { c.floja } else { c.apagada };
                        p.texto(q.nombre(), 13.0, if si { 700 } else { 400 }, color, RECT { y1: h - 1, ..r }, CENTRO | PUNTOS);
                        if si {
                            p.caja(RECT { y0: h - b.e(3.0), y1: h, ..r }, c.acento);
                        }
                    }
                });
            });
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            con(de, |b| {
                let e = if m == WM_MOUSEMOVE { en(b) } else { None };
                if e != b.encima_arriba {
                    b.encima_arriba = e;
                    InvalidateRect(v, null(), 0);
                    avisa_al_salir(v, false);
                }
            });
            return 0;
        }
        WM_LBUTTONDOWN => {
            // la que ya está puesta no se quita tocándola
            let q = con(de, |b| en(b).map(|i| b.hojas[i]).filter(|q| q.0 != b.hoja && q.1)).flatten();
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

impl Lateral {
    /// La imagen donde se pinta todo antes de enseñarlo, del tamaño de la zona.
    fn toma_lienzo(&mut self) -> Option<Lienzo> {
        let (w, h) = ((self.w + unsafe { GetSystemMetrics(2) }).max(1) as usize, self.h.max(1) as usize);
        self.lienzo.take().filter(|z| (z.w, z.h) == (w, h)).or_else(|| Lienzo::nuevo(w, h))
    }
    fn renglon(&self, p: &mut Pintor, i: usize, f: &Renglon) {
        let e = |x: f64| self.e(x);
        let (c, r) = (self.tema(), self.ficha(i));
        if f.elegido {
            p.caja(r, c.tinte);
        } else if self.encima.is_some_and(|e| e.0 == i) {
            p.caja(r, c.hueco);
        }
        let letra = if f.floja { c.floja } else if f.elegido { c.en_tinte } else { c.letra };
        if self.hoja == Hoja::Capas {
            let x = r.x0 + e(16.0 + 18.0 * f.nivel.min(8) as f64);
            let m = (r.y0 + r.y1) / 2;
            if let Some(si) = f.casilla {
                p.icono(if si { Icono::Ojo } else { Icono::NoOjo }, (x + e(9.0), m), 19.0, if si && !f.floja { c.letra } else { c.apagada });
            }
            let x = if f.casilla.is_some() { x + e(30.0) } else { x };
            p.texto(&f.cabeza, 13.5, if f.casilla.is_some() { 400 } else { 600 }, if f.casilla == Some(false) { c.floja } else { letra }, RECT { x0: x, x1: r.x1 - e(6.0), ..r }, IZQUIERDA | PUNTOS);
            return;
        }
        let x = r.x0 + e(16.0);
        if let Some([a, b, d]) = f.color {
            p.redonda(RECT { x0: r.x0 + e(6.0), y0: r.y0 + e(9.0), x1: r.x0 + e(10.0), y1: r.y1 - e(9.0) }, 2.0, (a as u32) << 16 | (b as u32) << 8 | d as u32, 255);
        }
        let alto = |a: f64, b: f64| RECT { x0: x, y0: r.y0 + e(a), x1: r.x1 - e(10.0), y1: r.y0 + e(b) };
        let pie = if f.pie.is_empty() { 0 } else { p.mide(&f.pie, 12.0, 400) + e(8.0) };
        if pie > 0 {
            p.texto(&f.pie, 12.0, 400, c.floja, alto(9.0, 27.0), DERECHA);
        }
        let fuerte = self.hoja != Hoja::Resultados;
        p.texto(&f.cabeza, if fuerte { 13.0 } else { 12.0 }, if fuerte { 600 } else { 400 }, if fuerte { letra } else { c.floja }, RECT { x1: r.x1 - e(10.0) - pie, ..alto(9.0, 27.0) }, IZQUIERDA | PUNTOS);
        p.caja(RECT { y0: r.y1 - 1, ..r }, c.raya);
        let mut t = RECT { y1: r.y1 - e(8.0), ..alto(29.0, 0.0) };
        if self.hoja != Hoja::Resultados {
            // dos renglones como mucho
            return p.texto(&f.dice[1], 13.0, 400, c.floja, t, RENGLONES | 0xA000);
        }
        // lo encontrado, siempre a la vista: de lo de delante, solo el final
        for (k, (s, peso)) in [(&*final_de(&f.dice[0], 16), 400), (&f.dice[1], 700), (&f.dice[2], 400)].into_iter().enumerate() {
            if t.x0 < t.x1 {
                p.texto(s, 13.5, peso, if k == 1 { c.acento_letra } else { letra }, t, IZQUIERDA | PUNTOS);
                t.x0 += p.mide(s, 13.5, peso);
            }
        }
    }
}
/// De lo que va delante de lo encontrado, las últimas palabras.
pub fn final_de(s: &str, letras: usize) -> String {
    let corto = s.chars().count().saturating_sub(letras);
    let f: String = s.chars().skip(corto).collect();
    if corto > 0 {
        format!("…{}", f.split_once(' ').map_or(&*f, |p| p.1))
    } else {
        f
    }
}
/// Las listas que son solo letras.
unsafe fn pinta_lista(dc: H, de: Lado) {
    let Some((hoja, ven)) = con(de, |l| (l.hoja, l.visibles())) else { return };
    let Some(filas) = app::con(|a| a.renglones(hoja, ven.clone())) else { return };
    con(de, |l| {
        let Some(mut z) = l.toma_lienzo() else { return };
        let c = l.tema();
        let mut p = Pintor { z: &mut z, k: l.k };
        p.limpia(c.barra);
        match &filas {
            Err(nada) => p.texto(nada, 13.0, 400, c.floja, RECT { x0: l.e(16.0), y0: l.e(18.0), x1: l.w, y1: l.h }, RENGLONES),
            Ok(filas) => {
                for (k, f) in filas.iter().enumerate() {
                    l.renglon(&mut p, ven.start + k, f);
                }
            }
        }
        GdiFlush();
        BitBlt(dc, 0, 0, z.w as i32, z.h as i32, z.dc, 0, 0, 0x00CC0020);
        l.lienzo = Some(z);
    });
}
unsafe fn pinta_tiras(dc: H, de: Lado) {
    if con(de, |l| !matches!(l.hoja, Hoja::Paginas | Hoja::Marcadores)) == Some(true) {
        return pinta_lista(dc, de);
    }
    // lo que se ve, y una pantalla más para cuando se siga bajando
    let Some((hoja, ven, mas, cw, ch)) = con(de, |l| {
        let v = l.visibles();
        let mas = (v.end + 2 * v.len().max(1)).min(l.cuantas);
        let r = l.ficha(0);
        let (w, h) = if l.hoja == Hoja::Marcadores { (l.e(62.0), l.e(80.0)) } else { (r.x1 - r.x0, r.y1 - r.y0 - l.e(PIE)) };
        (l.hoja, v.clone(), mas, w.max(1) as usize, h.max(1) as usize)
    }) else {
        return;
    };
    let Some(Some((fichas, juntas))) = app::con(|a| a.fichas(hoja, ven.start..mas, cw, ch)) else { return };
    con(de, |l| {
        let Some(mut z) = l.toma_lienzo() else { return };
        let (w, h) = (z.w, z.h);
        let c = l.tema();
        let mut p = Pintor { z: &mut z, k: l.k };
        p.limpia(c.barra);
        // primero los dibujos, y encima las letras
        for (k, f) in fichas.iter().enumerate().take(ven.len()) {
            let i = ven.start + k;
            let r = l.ficha(i);
            let encima = l.encima.is_some_and(|e| e.0 == i);
            if hoja == Hoja::Marcadores && encima {
                p.caja(r, c.hueco);
            }
            let x0 = if hoja == Hoja::Marcadores { r.x0 + l.e(AIRE) + (cw as i32 - f.medidas.0 as i32) / 2 } else { r.x0 + (cw as i32 - f.medidas.0 as i32) / 2 };
            let y0 = if hoja == Hoja::Marcadores { r.y0 + (r.y1 - r.y0 - f.medidas.1 as i32) / 2 } else { r.y0 + (ch as i32 - f.medidas.1 as i32) / 2 };
            let q = RECT { x0, y0, x1: x0 + f.medidas.0 as i32, y1: y0 + f.medidas.1 as i32 };
            let (g, radio, borde) = if hoja == Hoja::Paginas && juntas.contains(&f.pagina) {
                (l.e(4.0).max(2), 3.0, c.acento)
            } else if hoja == Hoja::Paginas && encima {
                (l.e(2.0), 1.0, c.floja)
            } else {
                (1, 0.0, c.raya)
            };
            p.redonda(RECT { x0: q.x0 - g, y0: q.y0 - g, x1: q.x1 + g, y1: q.y1 + g }, radio, borde, 255);
            p.caja(q, c.papel);
            if let Some(t) = &f.dibujo {
                GdiFlush();
                pega(p.z.px(), w, h, x0, y0, t);
            }
            if hoja == Hoja::Paginas && f.marca.is_some() {
                let (a, b) = (l.e(8.0), l.e(15.0));
                p.caja(RECT { x0: q.x1 - a - l.e(7.0), y0: q.y0, x1: q.x1 - l.e(7.0), y1: q.y0 + b }, c.acento);
            }
        }
        for (k, f) in fichas.iter().enumerate().take(ven.len()) {
            let i = ven.start + k;
            let r = l.ficha(i);
            let n = format!("{}", f.pagina + 1);
            if hoja == Hoja::Paginas {
                let si = juntas.contains(&f.pagina);
                p.texto(&n, 12.5, if si { 700 } else { 400 }, if si { c.letra } else { c.floja }, RECT { y0: r.y1 - l.e(PIE) + l.e(3.0), ..r }, CENTRO);
                continue;
            }
            let x0 = r.x0 + l.e(2.0 * AIRE) + cw as i32;
            let nombre = f.marca.as_ref().map(|m| &m.nombre[..]).filter(|n| !n.is_empty());
            let t = RECT { x0, y0: r.y0 + l.e(12.0), x1: r.x1 - l.e(36.0), y1: r.y0 + l.e(50.0) };
            // dos renglones como mucho, y lo que no quepa, con puntos
            let pagina = di("Página {}", &[&n]);
            p.texto(nombre.unwrap_or(&pagina), 13.5, 600, c.letra, t, RENGLONES | 0xA000);
            if nombre.is_some() {
                p.texto(&pagina, 12.5, 400, c.floja, RECT { y0: r.y0 + l.e(54.0), y1: r.y0 + l.e(74.0), ..t }, IZQUIERDA);
            }
            if let Some((_, aspa)) = l.encima.filter(|e| e.0 == i) {
                p.icono(Icono::Salir, (r.x1 - l.e(17.0), r.y0 + l.e(17.0)), 16.0, if aspa { c.letra } else { c.floja });
            }
        }
        if fichas.is_empty() && hoja == Hoja::Marcadores {
            let r = RECT { x0: l.e(16.0), y0: l.e(18.0), x1: l.w, y1: l.h };
            p.texto(t("Aquí salen las páginas que marques.\n\nPara marcar la que estás leyendo, pulsa Ctrl+D."), 13.0, 400, c.floja, r, RENGLONES);
        }
        GdiFlush();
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

/// ¿Cae en el borde del panel de la derecha? Ahí manda la ventana, que es quien lo lleva.
unsafe fn en_el_borde(v: H, l: isize) -> bool {
    let mut p = POINT { x: (l & 0xffff) as i16 as i32, y: 0 };
    ScreenToClient(v, &mut p);
    lado(v) == Lado::Derecho && p.x < con(Lado::Derecho, |b| b.e(BORDE)).unwrap_or(0)
}
unsafe extern "system" fn tiras(v: H, m: u32, w: usize, l: isize) -> isize {
    let (x, y) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    let de = lado(v);
    match m {
        WM_NCHITTEST if en_el_borde(v, l) => return -1,
        WM_PAINT => {
            let mut p: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(v, &mut p);
            pinta_tiras(dc, de);
            EndPaint(v, &p);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            con(de, |b| {
                let e = if m == WM_MOUSEMOVE { b.en(x, y) } else { None };
                if e != b.encima {
                    b.encima = e;
                    InvalidateRect(v, null(), 0);
                    avisa_al_salir(v, false);
                }
            });
            return 0;
        }
        WM_LBUTTONDOWN | WM_RBUTTONUP => {
            let Some(Some((hoja, (i, aspa)))) = con(de, |b| b.en(x, y).map(|e| (b.hoja, e))) else { return 0 };
            let padre = GetParent(v);
            match (hoja, m) {
                (Hoja::Marcadores, WM_RBUTTONUP) => menu_de_marca(padre, v, x, y, i),
                (Hoja::Marcadores, _) if aspa => app::quita_marca(i),
                (Hoja::Notas | Hoja::Medidas, WM_RBUTTONUP) => menu_de_fila(padre, v, x, y, hoja, i),
                (_, WM_LBUTTONDOWN) => app::ve_a_ficha(hoja, i),
                _ => {}
            }
            SetFocus(padre);
            return 0;
        }
        WM_MOUSEWHEEL => {
            rueda(de, (w >> 16) as u16 as i16 as f64 / 120.0);
            return 0;
        }
        WM_VSCROLL => {
            let mut s = SCROLLINFO { tam: 28, que: 0x17, min: 0, max: 0, pagina: 0, pos: 0, pista: 0 };
            GetScrollInfo(v, 1, &mut s);
            let Some((linea, h)) = con(de, |b| (b.e(40.0), b.h)) else { return 0 };
            desplaza(de, |y| match w & 0xffff {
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
