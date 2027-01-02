//! La franja de arriba: las pestañas de los documentos con los botones de la ventana, las tareas con el buscador, y las herramientas de la
//! tarea que se está haciendo. Qué herramientas son lo dice `catalogo`; cuáles se pueden usar y cuáles están puestas, `App::estado`.
use super::catalogo::{self, Orden, Tarea};
use super::iconos::Icono;
use super::pintor::{avisa_al_salir, crea, en_pantalla, mide, Pintor, CENTRO, DERECHA, IZQUIERDA, PUNTOS};
use super::tema::{tema, ALTO_HERRAMIENTAS, ALTO_TAREAS, ALTO_TITULO};
use super::{barra, buscador};
use crate::api::*;
use crate::app::{self, App};
use crate::idioma::t;
use crate::orden::*;
use crate::ordenes::{elige_de, orden};
use crate::{anotar, organiza, pestanas};
use std::cell::RefCell;
use std::ptr::{null, null_mut};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Que {
    Pestana(usize),
    Aspa(usize),
    Nueva,
    /// Los botones de la ventana.
    Minimiza,
    Maximiza,
    Cierra,
    Tarea(Tarea),
    Buscador,
    Orden(usize),
    Mas,
    /// Las herramientas de la tarea que no caben.
    Sobran,
}
/// Cómo está algo que se puede pedir: si vale ahora, y si está puesto.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Estado {
    pub vale: bool,
    pub puesta: bool,
}
struct Pieza {
    que: Que,
    r: RECT,
    /// El grueso del botón con su letrero; sin él, solo el icono.
    con_letrero: bool,
}
/// Todo lo que hace falta saber para pintarla. Si no cambia, no se vuelve a pintar.
#[derive(Clone, PartialEq)]
struct Ve {
    k: f64,
    noche: bool,
    w: i32,
    pestanas: Vec<(String, bool)>,
    cual: usize,
    tarea: Tarea,
    /// Hay algo con lo que trabajar: un documento, o páginas sueltas encima de la mesa.
    hay: bool,
    /// Las órdenes que tienen botón, y cómo está cada una.
    estados: Vec<(usize, Estado)>,
    /// Lo que se explica a la derecha de las herramientas.
    pista: String,
    guardar: &'static str,
    maximizada: bool,
    activa: bool,
    buscando: bool,
}
struct Cinta {
    v: H,
    icono: H,
    ve: Ve,
    piezas: Vec<Pieza>,
    rayas: Vec<i32>,
    /// Lo que queda libre a la derecha de las herramientas.
    libre: RECT,
    encima: Option<Que>,
    activa: bool,
}
thread_local! {
    static CINTA: RefCell<Option<Cinta>> = const { RefCell::new(None) };
}
fn con<R>(f: impl FnOnce(&mut Cinta) -> R) -> Option<R> {
    CINTA.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}

const ANCHO_PESTANA: f64 = 216.0;
const ASPA: f64 = 32.0;
const BOTON_VENTANA: f64 = 46.0;
const BOTON: f64 = 42.0;
const CAMPO: f64 = 380.0;
/// Lo que separa una herramienta de la de al lado: dos puestas a la vez no se tocan.
const SEPARA: f64 = 4.0;
/// Con menos sitio que este, del buscador solo queda la lupa.
const CAMPO_MINIMO: f64 = 170.0;

/// Con menos ancho que este, las tareas se montan con lo de la derecha.
pub const ANCHO_MINIMO: f64 = 580.0;

/// Lo que ocupa la franja. A pantalla completa no está.
pub fn alto(a: &App) -> i32 {
    let e = |x: f64| (x * a.normal * 0.75).round() as i32;
    if a.antes.is_some() {
        0
    } else {
        e(ALTO_TITULO) + e(ALTO_TAREAS) + if hay(a) { e(ALTO_HERRAMIENTAS) } else { 0 }
    }
}
fn hay(a: &App) -> bool {
    a.vista.is_some() || organiza::activa()
}

impl Ve {
    fn e(&self, x: f64) -> i32 {
        (x * self.k).round() as i32
    }
    fn estado(&self, id: usize) -> Estado {
        self.estados.iter().find(|e| e.0 == id).map(|e| e.1).unwrap_or_default()
    }
    /// Reparte el sitio.
    fn piezas(&self) -> (Vec<Pieza>, Vec<i32>, RECT) {
        let e = |x: f64| self.e(x);
        let (mut v, mut rayas) = (vec![], vec![]);
        let pon = |v: &mut Vec<Pieza>, que: Que, x0: i32, x1: i32, y0: i32, y1: i32, con_letrero: bool| v.push(Pieza { que, r: RECT { x0, y0, x1, y1 }, con_letrero });
        // las pestañas y la ventana
        let h1 = e(ALTO_TITULO);
        let mut x = self.w;
        for q in [Que::Cierra, Que::Maximiza, Que::Minimiza] {
            pon(&mut v, q, x - e(BOTON_VENTANA), x, 0, h1, false);
            x -= e(BOTON_VENTANA);
        }
        let (x0, n) = (e(48.0), self.pestanas.len() as i32);
        // un trozo siempre libre, para coger la ventana
        let w = e(ANCHO_PESTANA).min((x - x0 - e(100.0)).max(n) / n.max(1));
        for i in 0..n {
            let (a, b) = (x0 + w * i, x0 + w * (i + 1));
            // el aspa de la que se ve cabe siempre
            if i as usize == self.cual || w > e(3.0 * ASPA) {
                pon(&mut v, Que::Aspa(i as usize), b - e(ASPA), b, e(6.0), h1, false);
            }
            pon(&mut v, Que::Pestana(i as usize), a, b, e(6.0), h1, false);
        }
        if n > 0 {
            pon(&mut v, Que::Nueva, x0 + w * n + e(4.0), x0 + w * n + e(40.0), e(4.0), h1 - e(2.0), false);
        }
        // las tareas, lo que está siempre a mano y el buscador
        let (y0, y1) = (h1, h1 + e(ALTO_TAREAS));
        let (b0, b1) = (y0 + e(7.0), y1 - e(7.0));
        let guardar = if self.hay { GUARDAR } else { ABRIR };
        let an = mide(self.guardar, e(13.5), 700) + e(36.0);
        let mut x = self.w - e(14.0);
        pon(&mut v, Que::Orden(guardar), x - an, x, b0, b1, true);
        x -= an + e(8.0);
        pon(&mut v, Que::Mas, x - e(BOTON), x, b0, b1, false);
        x -= e(BOTON);
        let mut izq = e(6.0);
        if self.hay {
            for s in Tarea::TODAS {
                let an = mide(s.nombre(), e(15.0), 700) + e(34.0);
                pon(&mut v, Que::Tarea(s), izq, izq + an, y0, y1, true);
                izq += an;
            }
            // si no cabe todo, lo que también está en «Más opciones» se queda allí
            let hueco = x - izq;
            let a_mano = if hueco > e(4.0 * BOTON + CAMPO_MINIMO + 24.0) {
                &[IMPRIMIR, COMPARTIR, REHACER, DESHACER][..]
            } else if hueco > e(3.0 * BOTON) {
                &[REHACER, DESHACER][..]
            } else {
                // tienen su tecla, y las encuentra el buscador
                &[]
            };
            for id in a_mano {
                pon(&mut v, Que::Orden(*id), x - e(BOTON), x, b0, b1, false);
                x -= e(BOTON);
            }
        } else {
            for id in [FOTOS, UNIR] {
                let an = mide(catalogo::de(id).map_or("", |o| o.nombre()), e(13.5), 600) + e(48.0);
                if izq + an < x - e(CAMPO_MINIMO + 24.0) {
                    pon(&mut v, Que::Orden(id), izq + e(6.0), izq + e(6.0) + an, b0, b1, true);
                    izq += an + e(6.0);
                }
            }
        }
        let sitio = x - izq - e(24.0);
        if sitio >= e(CAMPO_MINIMO) {
            pon(&mut v, Que::Buscador, x - e(12.0) - sitio.min(e(CAMPO)), x - e(12.0), b0, b1, true);
        } else if self.buscando {
            // escribiendo, tapa lo que haga falta
            let r = RECT { x0: (x - e(12.0 + CAMPO)).max(e(8.0)), y0: b0, x1: x - e(12.0), y1: b1 };
            v.retain(|p| p.r.y0 < y0 || p.r.x1 <= r.x0 || p.r.x0 >= r.x1);
            pon(&mut v, Que::Buscador, r.x0, r.x1, b0, b1, true);
        } else {
            pon(&mut v, Que::Buscador, x - e(BOTON), x, b0, b1, false);
        }
        // las herramientas
        let mut libre = RECT::default();
        if self.hay {
            let (y0, y1) = (y1 + e(7.0), y1 + e(ALTO_HERRAMIENTAS - 7.0));
            let h: Vec<(&Orden, u8)> = catalogo::herramientas(self.tarea).collect();
            let grupos = h.windows(2).filter(|p| p[0].1 != p[1].1).count() as i32;
            let largo = |aire: f64| h.iter().map(|o| mide(o.0.corto(), e(13.0), 600) + e(28.0 + aire)).sum::<i32>() + grupos * e(13.0) + (h.len() as i32 - 1 - grupos).max(0) * e(SEPARA) + e(24.0);
            // con letrero, con el letrero más apretado, o solo los iconos
            let aire = [24.0, 14.0].into_iter().find(|a| largo(*a) <= self.w);
            let (mut x, mut antes) = (e(12.0), h.first().map_or(0, |o| o.1));
            let quedan = h.len();
            for (i, (o, g)) in h.into_iter().enumerate() {
                // si ni así caben, las últimas salen en un menú
                let falta = if i + 1 < quedan { 2 } else { 1 } * e(40.0 + SEPARA) + if g != antes { e(13.0) } else { 0 };
                if aire.is_none() && x + falta > self.w {
                    x += e(SEPARA);
                    pon(&mut v, Que::Sobran, x, x + e(40.0), y0, y1, false);
                    x += e(40.0);
                    break;
                }
                if g != antes {
                    rayas.push(x + e(6.0));
                    x += e(13.0);
                    antes = g;
                } else if i > 0 {
                    x += e(SEPARA);
                }
                let an = aire.map_or(e(40.0), |a| mide(o.corto(), e(13.0), 600) + e(28.0 + a));
                pon(&mut v, Que::Orden(o.id), x, x + an, y0, y1, aire.is_some());
                x += an;
            }
            libre = RECT { x0: x + e(12.0), y0, x1: self.w - e(18.0), y1 };
        }
        (v, rayas, libre)
    }
}

impl Cinta {
    fn en(&self, x: i32, y: i32) -> Option<Que> {
        self.piezas.iter().find(|p| (p.r.x0..p.r.x1).contains(&x) && (p.r.y0..p.r.y1).contains(&y)).map(|p| p.que)
    }
    fn pinta(&self, p: &mut Pintor) {
        let ve = &self.ve;
        let c = tema(ve.noche);
        let e = |x: f64| ve.e(x);
        let (h1, h2) = (e(ALTO_TITULO), e(ALTO_TITULO) + e(ALTO_TAREAS));
        let alto = p.z.h as i32;
        p.limpia(c.barra);
        p.caja(RECT { x0: 0, y0: 0, x1: ve.w, y1: h1 }, c.titulo);
        p.caja(RECT { x0: 0, y0: h2 - 1, x1: ve.w, y1: h2 }, c.raya);
        p.caja(RECT { x0: 0, y0: alto - 1, x1: ve.w, y1: alto }, c.raya);
        unsafe {
            GdiFlush();
            DrawIconEx(p.z.dc, e(13.0), (h1 - e(22.0)) / 2, self.icono, e(22.0), e(22.0), 0, null_mut(), 3);
        }
        if ve.pestanas.is_empty() {
            p.texto("Folium", 13.5, 600, if ve.activa { c.letra } else { c.floja }, RECT { x0: e(48.0), y0: 0, x1: ve.w / 2, y1: h1 }, IZQUIERDA);
        }
        for x in &self.rayas {
            p.caja(RECT { x0: *x, y0: h2 + e(11.0), x1: x + 1, y1: alto - e(12.0) }, c.raya);
        }
        // las de debajo, antes: el aspa va encima de su pestaña
        for q in self.piezas.iter().rev() {
            self.pinta_una(p, q);
        }
        // cortado no se entiende cómo va la herramienta, y se dice en otro sitio; cuántas páginas van elegidas, sí
        let hueco = self.libre.x1 - self.libre.x0;
        if !ve.pista.is_empty() && (hueco >= p.mide(&ve.pista, 13.0, 400) || ve.tarea == Tarea::Paginas && hueco > e(90.0)) {
            p.texto(&ve.pista, 13.0, 400, c.floja, self.libre, DERECHA | PUNTOS);
        }
    }
    fn pinta_una(&self, p: &mut Pintor, q: &Pieza) {
        let (ve, r) = (&self.ve, q.r);
        let c = tema(ve.noche);
        let e = |x: f64| ve.e(x);
        let (si, m) = (self.encima == Some(q.que), ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2));
        let dentro = |a: f64| RECT { x0: r.x0 + e(a), x1: r.x1 - e(a), ..r };
        match q.que {
            Que::Pestana(i) => {
                let (nombre, cambios) = &ve.pestanas[i];
                let (esta, aspa) = (i == ve.cual, i == ve.cual || r.x1 - r.x0 > e(3.0 * ASPA));
                let encima = si || self.encima == Some(Que::Aspa(i));
                if esta || encima {
                    // solo redonda por arriba
                    p.redonda(RECT { y1: r.y1 + e(8.0), ..r }, 8.0, if esta { c.barra } else { c.hueco }, if esta { 255 } else { 130 });
                    p.caja(RECT { y0: r.y1, y1: r.y1 + e(8.0), ..r }, c.barra);
                }
                let t = if *cambios { format!("● {nombre}") } else { nombre.clone() };
                p.texto(&t, 13.0, if esta { 600 } else { 400 }, if esta { c.letra } else { c.floja }, RECT { x0: r.x0 + e(14.0), x1: if aspa { r.x1 - e(ASPA) } else { r.x1 - e(4.0) }, ..r }, IZQUIERDA | PUNTOS);
            }
            Que::Aspa(i) => {
                if si || i == ve.cual || self.encima == Some(Que::Pestana(i)) {
                    if si {
                        p.redonda(RECT { x0: m.0 - e(11.0), y0: m.1 - e(11.0), x1: m.0 + e(11.0), y1: m.1 + e(11.0) }, 5.0, c.hueco, 255);
                    }
                    p.icono(Icono::Salir, m, 16.0, if si { c.letra } else { c.floja });
                }
            }
            Que::Nueva => {
                if si {
                    p.redonda(dentro(3.0), 6.0, c.barra, 130);
                }
                p.icono(Icono::Mas, m, 18.0, c.letra);
            }
            Que::Minimiza | Que::Maximiza | Que::Cierra => {
                if si {
                    p.caja(r, if q.que == Que::Cierra { c.cierra } else { c.hueco });
                }
                let i = match q.que {
                    Que::Minimiza => Icono::Minimizar,
                    Que::Maximiza if ve.maximizada => Icono::Restaurar,
                    Que::Maximiza => Icono::Maximizar,
                    _ => Icono::Salir,
                };
                let color = if si && q.que == Que::Cierra { 0xFFFFFF } else if ve.activa { c.letra } else { c.floja };
                p.icono(i, m, if i == Icono::Salir { 17.0 } else { 20.0 }, color);
            }
            Que::Tarea(s) => {
                let esta = s == ve.tarea;
                p.texto(s.nombre(), 15.0, if esta { 700 } else { 400 }, if esta || si { c.letra } else { c.floja }, r, CENTRO);
                if esta {
                    p.caja(RECT { y0: r.y1 - e(3.0), ..r }, c.acento);
                }
            }
            Que::Buscador if !q.con_letrero => {
                if si {
                    p.redonda(dentro(2.0), 6.0, c.hueco, 255);
                }
                p.icono(Icono::Buscar, m, 19.0, c.letra);
            }
            Que::Buscador => {
                if ve.buscando {
                    p.con_borde(r, 6.0, c.hueco, c.acento, 2.0);
                } else {
                    p.redonda(r, 6.0, c.hueco, 255);
                }
                p.icono(Icono::Buscar, (r.x0 + e(20.0), m.1), 17.0, if si { c.letra } else { c.floja });
                if !ve.buscando {
                    let tecla = catalogo::ATAJO_BUSCADOR;
                    let an = p.mide(tecla, 12.0, 400) + e(12.0);
                    p.texto(tecla, 12.0, 400, c.floja, RECT { x1: r.x1 - e(12.0), ..r }, DERECHA);
                    p.texto(if ve.hay { t("Buscar o hacer algo") } else { t("Buscar qué hacer") }, 13.5, 400, c.floja, RECT { x0: r.x0 + e(39.0), x1: r.x1 - an, ..r }, IZQUIERDA | PUNTOS);
                }
            }
            Que::Mas | Que::Sobran => {
                if si {
                    p.redonda(dentro(2.0), 6.0, c.hueco, 255);
                }
                p.icono(Icono::TresPuntos, m, 20.0, c.letra);
            }
            // el de guardar, o el de abrir si no hay nada abierto, es el botón que más se ve
            Que::Orden(id) if q.con_letrero && (id == GUARDAR || id == ABRIR) => {
                let vale = ve.estado(id).vale;
                p.redonda(r, 6.0, if vale { c.acento } else { c.hueco }, if si && vale { 225 } else { 255 });
                p.texto(ve.guardar, 13.5, 700, if vale { c.en_acento } else { c.apagada }, r, CENTRO);
            }
            Que::Orden(id) => {
                let (s, Some(o)) = (ve.estado(id), catalogo::de(id)) else { return };
                // de color entero, lo que se hace con el ratón; lo demás que está puesto, más flojo
                let util = anotar::util_de(id).is_some();
                if s.puesta {
                    p.redonda(r, 6.0, if util { c.acento } else { c.tinte }, 255);
                } else if si && s.vale {
                    p.redonda(r, 6.0, c.hueco, 255);
                }
                let color = if s.puesta && util { c.en_acento } else if s.puesta { c.en_tinte } else if s.vale { c.letra } else { c.apagada };
                if !q.con_letrero {
                    return p.icono(o.icono, m, 20.0, color);
                }
                let letrero = if ve.hay { o.corto() } else { o.nombre() };
                let peso = if s.puesta { 600 } else { 400 };
                // centrado con el ancho de cuando está puesta, para que no baile
                let todo = e(26.0) + p.mide(letrero, 13.0, peso);
                let x = m.0 - todo / 2;
                p.icono(o.icono, (x + e(9.0), m.1), 18.0, color);
                p.texto(letrero, 13.0, peso, color, RECT { x0: x + e(26.0), x1: r.x1, ..r }, IZQUIERDA);
            }
        }
    }
    /// Lo que se dice al pasar el ratón por donde solo hay un icono.
    fn letrero(&self, q: Que) -> Option<String> {
        let solo_icono = self.piezas.iter().any(|p| p.que == q && !p.con_letrero);
        match q {
            Que::Orden(id) => catalogo::de(id).filter(|o| solo_icono || !catalogo::atajo(o).is_empty()).map(|o| {
                let a = catalogo::atajo(o);
                if a.is_empty() { o.nombre().into() } else { format!("{}  ({a})", o.nombre()) }
            }),
            Que::Mas => Some(t("Más opciones").into()),
            Que::Sobran => Some(t("Más herramientas").into()),
            _ => None,
        }
    }
}

// ---- lo que llega de la ventana grande ----

/// Qué botón de la ventana hay en un punto suyo, y si ahí se puede coger para moverla.
pub fn de_la_ventana(x: i32, y: i32) -> (Option<Que>, bool) {
    con(|b| {
        let q = b.en(x, y);
        (q.filter(|q| matches!(q, Que::Minimiza | Que::Maximiza | Que::Cierra)), q.is_none() && y < b.ve.e(ALTO_TITULO))
    })
    .unwrap_or((None, false))
}
/// El ratón está encima de uno de esos botones, o ya no.
pub fn encima(q: Option<Que>) {
    con(|b| {
        if b.encima != q {
            b.encima = q;
            unsafe { InvalidateRect(b.v, null(), 0) };
        }
    });
}
/// La ventana es la que se está usando, o ya no.
pub fn activa(si: bool) {
    con(|b| {
        b.activa = si;
        b.ve.activa = si;
        unsafe { InvalidateRect(b.v, null(), 0) };
    });
}
/// Dónde está el campo del buscador, en la ventana grande.
pub fn campo() -> RECT {
    con(|b| b.piezas.iter().find(|p| p.que == Que::Buscador).map_or(RECT::default(), |p| p.r)).unwrap_or_default()
}
pub fn ventana() -> H {
    con(|b| b.v).unwrap_or(null_mut())
}
/// ¿Se lee ahí lo que hay que hacer con la herramienta puesta? Si no cabe, hay que decirlo de otra manera.
pub fn cabe_la_pista() -> bool {
    con(|b| b.libre.x1 - b.libre.x0 >= mide(&b.ve.pista, b.ve.e(13.0), 400)) == Some(true)
}

unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    let (x, y) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    let padre = GetParent(v);
    let en = || con(|b| b.en(x, y)).flatten();
    match m {
        WM_PAINT => {
            en_pantalla(v, con(|b| b.ve.k).unwrap_or(1.0), |p| {
                con(|b| b.pinta(p));
            });
            return 0;
        }
        WM_ERASEBKGND => return 1,
        // los botones de la ventana y donde no hay nada son de la ventana grande: Windows sabe qué hacer con ellos
        WM_NCHITTEST => {
            let mut p = POINT { x, y };
            ScreenToClient(v, &mut p);
            let (boton, libre) = de_la_ventana(p.x, p.y);
            if boton.is_some() || libre || p.y < GetSystemMetrics(33) && IsZoomed(padre) == 0 {
                return -1;
            }
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let cambia = con(|b| {
                let e = if m == WM_MOUSEMOVE { b.en(x, y) } else { None };
                (e != b.encima).then(|| {
                    b.encima = e;
                    InvalidateRect(v, null(), 0);
                    avisa_al_salir(v, false);
                    e.and_then(|q| b.letrero(q))
                })
            });
            if let Some(Some(t)) = cambia {
                app::con(|a| if let Some(t) = t { a.dice(&t) } else { a.calla() });
            }
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let q = en();
            if q != Some(Que::Buscador) {
                SetFocus(padre);
            }
            match q {
                Some(Que::Pestana(i)) => pestanas::ve_a(padre, i),
                Some(Que::Aspa(i)) => {
                    pestanas::cierra(padre, i);
                }
                Some(Que::Nueva) => orden(padre, ABRIR),
                Some(Que::Tarea(s)) => app::pon_tarea(padre, s),
                Some(Que::Buscador) => orden(padre, BUSCADOR),
                Some(Que::Orden(id)) if con(|b| b.ve.estado(id).vale) == Some(true) => orden(padre, id),
                Some(Que::Mas) => mas(padre),
                Some(Que::Sobran) => sobran(padre),
                _ => {}
            }
            return 0;
        }
        WM_MBUTTONUP => {
            if let Some(Que::Pestana(i) | Que::Aspa(i)) = en() {
                pestanas::cierra(padre, i);
            }
            return 0;
        }
        WM_RBUTTONUP => {
            if let Some(Que::Pestana(i) | Que::Aspa(i)) = en() {
                match elige_de(v, x, y, &[(1, t("&Cerrar"), false), (2, t("Cerrar las &demás"), false), (3, t("Llevar a otra &ventana"), false)]) {
                    1 => {
                        pestanas::cierra(padre, i);
                    }
                    2 => pestanas::cierra_las_demas(padre, i),
                    3 => pestanas::a_otra_ventana(padre, i),
                    _ => {}
                }
            }
            return 0;
        }
        WM_MOUSEWHEEL => {
            let mut p = POINT { x, y };
            ScreenToClient(v, &mut p);
            if con(|b| p.y < b.ve.e(ALTO_TITULO)) == Some(true) {
                pestanas::pasa(padre, (w >> 16) as u16 as i16 <= 0);
            }
            return 0;
        }
        // del campo del buscador
        WM_COMMAND if w >> 16 == EN_CHANGE => {
            buscador::escribe();
            return 0;
        }
        WM_CTLCOLOREDIT => {
            if let Some(p) = buscador::colores(w as H) {
                return p as isize;
            }
        }
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}

/// El menú con las herramientas que no caben.
fn sobran(v: H) {
    let Some(Some((p, h))) = con(|b| {
        let r = b.piezas.iter().find(|p| p.que == Que::Sobran)?.r;
        let fuera = |id: usize| !b.piezas.iter().any(|p| p.que == Que::Orden(id));
        let h: Vec<_> = catalogo::herramientas(b.ve.tarea).map(|o| o.0).filter(|o| fuera(o.id) && b.ve.estado(o.id).vale).collect();
        Some((r, h.into_iter().map(|o| (o.id, o.nombre(), b.ve.estado(o.id).puesta)).collect::<Vec<_>>()))
    }) else {
        return;
    };
    let id = elige_de(v, p.x0, p.y1, &h);
    if id != 0 {
        orden(v, id);
    }
}

/// El menú de «Más opciones», debajo de su botón.
pub fn mas(v: H) {
    let Some(Some(r)) = con(|b| b.piezas.iter().find(|p| p.que == Que::Mas).map(|p| p.r)) else { return };
    let Some((ultimos, hojas)) = app::con(|a| {
        let u: Vec<String> = a.recientes.v.iter().take(10).map(|u| app::nombre(&u.ruta).replace('&', "&&")).collect();
        let h: Vec<_> = catalogo::mas().map(|(o, g)| (o, g, a.estado(o.id).vale)).collect();
        (u, h)
    }) else {
        return;
    };
    unsafe {
        let m = CreatePopupMenu();
        let mut antes = 0;
        for (o, g, vale) in hojas {
            // lo que no viene a cuento sin un documento, o en un equipo donde ya está instalado, no estorba
            if !vale && (!con(|b| b.ve.hay).unwrap_or(false) || o.id == INSTALAR) {
                continue;
            }
            if g != antes {
                AppendMenuW(m, 0x800, 0, null());
                antes = g;
            }
            let atajo = catalogo::atajo(o);
            let t_ = if atajo.is_empty() { o.nombre().to_string() } else { format!("{}\t{atajo}", o.nombre()) };
            AppendMenuW(m, if vale { 0 } else { 1 }, o.id, ancho(&t_).as_ptr());
            if o.id == ABRIR && !ultimos.is_empty() {
                let s = CreatePopupMenu();
                for (i, u) in ultimos.iter().enumerate() {
                    AppendMenuW(s, 0, RECIENTE + i, ancho(u).as_ptr());
                }
                AppendMenuW(m, 0x10, s as usize, ancho(t("Abrir reciente")).as_ptr());
            }
        }
        AppendMenuW(m, 0x800, 0, null());
        AppendMenuW(m, 0, SALIR, ancho(t("Salir\tAlt+F4")).as_ptr());
        let mut p = POINT { x: r.x1, y: r.y1 };
        ClientToScreen(v, &mut p);
        let id = TrackPopupMenu(m, 0x108, p.x, p.y, 0, v, null());
        DestroyMenu(m);
        if id != 0 {
            orden(v, id as usize);
        }
    }
}

/// La pone al día, y en su sitio. La llama la aplicación cada vez que algo cambia.
pub fn coloca(a: &App, w: i32) {
    if con(|_| ()).is_none() {
        unsafe {
            let v = crea("FoliumCinta", proc_, 0x02000000, a.v);
            let icono = LoadImageW(GetModuleHandleW(null()), 1, 1, 64, 64, 0);
            let ve = Ve { k: 0.0, noche: false, w: 0, pestanas: vec![], cual: 0, tarea: Tarea::Leer, hay: false, estados: vec![], pista: String::new(), guardar: "", maximizada: false, activa: true, buscando: false };
            CINTA.with(|b| *b.borrow_mut() = Some(Cinta { v, icono, ve, piezas: vec![], rayas: vec![], libre: RECT::default(), encima: None, activa: true }));
        }
    }
    let (h, hay) = (alto(a), hay(a));
    let con_boton = catalogo::herramientas(a.tarea).map(|o| o.0.id).chain([ABRIR, FOTOS, UNIR, GUARDAR, DESHACER, REHACER, COMPARTIR, IMPRIMIR]);
    let ve = Ve {
        k: a.normal * 0.75,
        noche: a.ajustes.noche,
        w,
        pestanas: a.pestanas(),
        cual: a.cual,
        tarea: a.tarea,
        hay,
        estados: con_boton.map(|id| (id, a.estado(id))).collect(),
        pista: organiza::letrero().unwrap_or_else(|| anotar::pista(a.anotar.util).into()),
        guardar: if organiza::activa() { t("Guardar como…") } else if hay { t("Guardar") } else { t("Abrir un PDF") },
        maximizada: unsafe { IsZoomed(a.v) } != 0,
        activa: con(|b| b.activa).unwrap_or(true),
        buscando: buscador::abierto(),
    };
    let Some(Some(v)) = con(|b| {
        let igual = b.ve == ve;
        if !igual {
            (b.piezas, b.rayas, b.libre) = ve.piezas();
            b.ve = ve;
        }
        (!igual).then_some(b.v)
    }) else {
        return;
    };
    unsafe {
        SetWindowPos(v, null_mut(), 0, 0, w, h.max(1), 0x14);
        ShowWindow(v, if h > 0 { 8 } else { 0 });
        InvalidateRect(v, null(), 0);
    }
    barra::coloca_en(a.izq() + a.hueco().0, h);
}
