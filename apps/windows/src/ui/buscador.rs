//! El buscador: se escribe qué se quiere hacer o qué se busca, y salen las herramientas y los sitios del documento que responden.
use super::catalogo::{self, Orden};
use super::iconos::Icono;
use super::lateral::final_de;
use super::pintor::{crea, en_pantalla, fuente, Pintor, DERECHA, IZQUIERDA, PUNTOS};
use super::tema::{gdi, tema};
use super::cinta;
use crate::api::*;
use crate::app;
use crate::idioma::{di, t};
use crate::orden::LISTA;
use crate::ordenes::{orden, tecla};
use folium_visor::busca::{Busqueda, Vez};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::Arc;

enum Fila {
    Titulo(String),
    Orden(&'static Orden),
    Vez(Vez, [String; 3]),
    /// Ver todos los sitios en una lista.
    Todas(usize),
    Nada,
}
impl Fila {
    fn se_elige(&self) -> bool {
        !matches!(self, Fila::Titulo(_) | Fila::Nada)
    }
    fn alto(&self) -> f64 {
        if matches!(self, Fila::Titulo(_)) { 30.0 } else { 38.0 }
    }
}
struct Buscador {
    /// La lista, y el campo donde se escribe, que va en la franja de arriba.
    v: H,
    campo: H,
    de_antes: isize,
    k: f64,
    noche: bool,
    pincel: H,
    abierto: bool,
    escrito: String,
    filas: Vec<Fila>,
    elegida: usize,
    busqueda: Option<Busqueda>,
}
thread_local! {
    static BUSCADOR: RefCell<Option<Buscador>> = const { RefCell::new(None) };
}
fn con<R>(f: impl FnOnce(&mut Buscador) -> R) -> Option<R> {
    BUSCADOR.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}
const ANCHO: f64 = 480.0;
const AIRE: f64 = 8.0;
/// Cuántos sitios del documento salen.
const SITIOS: usize = 5;
/// Se han encontrado más.
const HAY_MAS: u32 = 0x8001;
const RELOJ: usize = 1;

pub fn abierto() -> bool {
    con(|b| b.abierto) == Some(true)
}

impl Buscador {
    fn e(&self, x: f64) -> i32 {
        (x * self.k).round() as i32
    }
    fn caja(&self, i: usize) -> RECT {
        let y = self.e(AIRE) + self.filas[..i].iter().map(|f| self.e(f.alto())).sum::<i32>();
        RECT { x0: self.e(AIRE), y0: y, x1: self.e(ANCHO - AIRE), y1: y + self.e(self.filas[i].alto()) }
    }
    fn alto(&self) -> i32 {
        2 * self.e(AIRE) + self.filas.iter().map(|f| self.e(f.alto())).sum::<i32>()
    }
    fn en(&self, y: i32) -> Option<usize> {
        (0..self.filas.len()).find(|i| (self.caja(*i).y0..self.caja(*i).y1).contains(&y)).filter(|i| self.filas[*i].se_elige())
    }
    /// Lo que responde a lo escrito.
    fn llena(&mut self, vale: &[usize]) {
        let q = self.escrito.trim();
        let o: Vec<_> = catalogo::busca(q).into_iter().filter(|o| vale.contains(&o.id)).collect();
        self.filas.clear();
        if !o.is_empty() {
            self.filas.push(Fila::Titulo(if q.is_empty() { t("Lo que más se usa") } else { t("Herramientas") }.into()));
            self.filas.extend(o.into_iter().map(Fila::Orden));
        }
        if let Some(b) = &self.busqueda {
            let (v, m) = (b.lista(), b.marcha());
            if m.total > 0 {
                self.filas.push(Fila::Titulo(t("En este documento").into()));
                self.filas.extend(v.into_iter().take(SITIOS).map(|(z, f)| Fila::Vez(z, f)));
                if m.total > SITIOS {
                    self.filas.push(Fila::Todas(m.total));
                }
            }
        }
        if self.filas.is_empty() && !q.is_empty() && self.busqueda.as_ref().is_none_or(|b| b.marcha().fin) {
            self.filas.push(Fila::Nada);
        }
        // lo elegido, en algo que se pueda elegir
        let n = self.filas.len();
        self.elegida = (self.elegida.min(n)..n).chain(0..n).find(|i| self.filas[*i].se_elige()).unwrap_or(0);
    }
    fn pinta(&self, p: &mut Pintor) {
        let c = tema(self.noche);
        let (w, h) = (p.z.w as i32, p.z.h as i32);
        p.limpia(c.raya);
        p.caja(RECT { x0: 1, y0: 1, x1: w - 1, y1: h - 1 }, c.barra);
        for (i, f) in self.filas.iter().enumerate() {
            let r = self.caja(i);
            let si = i == self.elegida && f.se_elige();
            if si {
                p.redonda(r, 5.0, c.tinte, 255);
            }
            let (letra, floja) = if si { (c.en_tinte, c.en_tinte) } else { (c.letra, c.floja) };
            let (x, medio) = (r.x0 + self.e(43.0), (r.y0 + r.y1) / 2);
            // en tres trozos, con lo escrito más marcado
            let trozos = |p: &mut Pintor, partes: [&str; 3], hasta: i32| {
                let mut x = x;
                for (s, peso) in partes.into_iter().zip([400, 700, 400]) {
                    if x < hasta && !s.is_empty() {
                        p.texto(s, 13.5, peso, letra, RECT { x0: x, x1: hasta, ..r }, IZQUIERDA | PUNTOS);
                        x += p.mide(s, 13.5, peso);
                    }
                }
            };
            match f {
                Fila::Titulo(t) => p.texto(t, 12.5, 600, c.floja, RECT { x0: r.x0 + self.e(12.0), ..r }, IZQUIERDA),
                Fila::Nada => p.texto(t("No hay nada con ese nombre"), 13.5, 400, c.floja, RECT { x0: r.x0 + self.e(12.0), ..r }, IZQUIERDA),
                Fila::Orden(o) => {
                    p.icono(o.icono, (r.x0 + self.e(22.0), medio), 19.0, letra);
                    let atajo = r.x1 - self.e(12.0);
                    p.texto(&catalogo::atajo(o), 12.5, 400, floja, RECT { x1: atajo, ..r }, DERECHA);
                    let de = atajo - self.e(92.0);
                    p.texto(o.de(), 12.5, 400, floja, RECT { x1: de, ..r }, DERECHA);
                    trozos(p, catalogo::parte(o.nombre(), &self.escrito), de - p.mide(o.de(), 12.5, 400) - self.e(8.0));
                }
                Fila::Vez(z, f) => {
                    p.icono(Icono::Leer, (r.x0 + self.e(22.0), medio), 19.0, letra);
                    let pagina = di("Página {}", &[&(z.0 + 1)]);
                    let de = r.x1 - self.e(12.0);
                    p.texto(&pagina, 12.5, 400, floja, RECT { x1: de, ..r }, DERECHA);
                    trozos(p, [&final_de(&f[0], 24), &f[1], &f[2]], de - p.mide(&pagina, 12.5, 400) - self.e(10.0));
                }
                Fila::Todas(n) => {
                    p.icono(Icono::Indice, (r.x0 + self.e(22.0), medio), 19.0, letra);
                    p.texto(&di("Ver las {} veces que sale", &[n]), 13.5, 400, letra, RECT { x0: x, ..r }, IZQUIERDA);
                }
            }
        }
    }
}

/// Vuelve a mirar qué responde, y pone la lista a su tamaño debajo del campo.
fn al_dia() {
    let Some(vale) = app::con(|a| catalogo::ORDENES.iter().map(|o| o.id).filter(|i| a.estado(*i).vale).collect::<Vec<_>>()) else { return };
    let Some(Some((v, w, h))) = con(|b| {
        b.llena(&vale);
        b.abierto.then(|| (b.v, b.e(ANCHO), if b.filas.is_empty() { 0 } else { b.alto() }))
    }) else {
        return;
    };
    let r = cinta::campo();
    unsafe {
        let mut c = RECT::default();
        GetClientRect(GetParent(v), &mut c);
        let x = r.x0.min(c.x1 - w - 4).max(4);
        SetWindowPos(v, null_mut(), x, r.y1 + 6, w.min(c.x1 - 8), h.max(1), 0x10);
        ShowWindow(v, if h > 0 { 8 } else { 0 });
        InvalidateRect(v, null(), 0);
    }
}
/// Ha cambiado lo escrito.
pub fn escribe() {
    // se pregunta desde fuera: el campo contesta por aquí mismo
    let Some(c) = con(|b| b.campo) else { return };
    let q = crate::pregunta::escrito(c);
    let Some(Some((v, hay))) = con(|b| {
        b.escrito = q;
        b.elegida = 0;
        b.busqueda = None;
        b.abierto.then_some((b.v, !b.escrito.trim().is_empty()))
    }) else {
        return;
    };
    al_dia();
    unsafe {
        KillTimer(v, RELOJ);
        if hay {
            SetTimer(v, RELOJ, 180, null());
        }
    }
}
/// Ya se ha dejado de escribir: se busca en el documento.
fn busca() {
    let Some((v, q)) = con(|b| (b.v as usize, b.escrito.trim().to_string())) else { return };
    // una letra sale en todas partes
    if q.chars().count() < 2 {
        return;
    }
    let Some(Some((l, p))) = app::con(|a| a.vista.as_ref().map(|v| (v.libro.clone(), v.pagina()))) else { return };
    let b = Busqueda::nueva(l, &q, p, Arc::new(move || unsafe {
        PostMessageW(v as H, HAY_MAS, 0, 0);
    }));
    con(|x| x.busqueda = Some(b));
    al_dia();
}

pub fn abre(padre: H) {
    let Some((k, noche)) = app::con(|a| (a.normal * 0.75, a.ajustes.noche)) else { return };
    if con(|_| ()).is_none() {
        unsafe {
            let v = crea("FoliumBuscador", proc_, 0, padre);
            let c = CreateWindowExW(0, ancho("EDIT").as_ptr(), null(), 0x44000080, 0, 0, 10, 10, cinta::ventana(), 10 as H, GetModuleHandleW(null()), null_mut());
            SendMessageW(c, EM_LIMITTEXT, 200, 0);
            let de_antes = SetWindowLongPtrW(c, -4, campo as *const () as isize);
            BUSCADOR.with(|b| *b.borrow_mut() = Some(Buscador { v, campo: c, de_antes, k, noche, pincel: null_mut(), abierto: false, escrito: String::new(), filas: vec![], elegida: 0, busqueda: None }));
        }
    }
    let Some(c) = con(|b| unsafe {
        (b.k, b.noche, b.abierto, b.elegida, b.busqueda) = (k, noche, true, 0, None);
        b.escrito.clear();
        if !b.pincel.is_null() {
            DeleteObject(b.pincel);
        }
        b.pincel = CreateSolidBrush(gdi(tema(noche).hueco));
        b.campo
    }) else {
        return;
    };
    // la franja le hace sitio al campo
    app::con(|a| a.al_dia());
    let (r, e) = (cinta::campo(), |x: f64| (x * k).round() as i32);
    unsafe {
        SetWindowTextW(c, ancho("").as_ptr());
        SendMessageW(c, WM_SETFONT, fuente(e(13.5), 400) as usize, 1);
        let h = e(20.0);
        SetWindowPos(c, null_mut(), r.x0 + e(38.0), (r.y0 + r.y1 - h) / 2, r.x1 - r.x0 - e(50.0), h, 0x10);
        ShowWindow(c, 5);
        SetFocus(c);
    }
    al_dia();
}
pub fn cierra() {
    quita(true);
}
fn quita(con_foco: bool) {
    let Some(Some((v, c))) = con(|b| {
        b.busqueda = None;
        std::mem::take(&mut b.abierto).then_some((b.v, b.campo))
    }) else {
        return;
    };
    unsafe {
        KillTimer(v, RELOJ);
        ShowWindow(v, 0);
        ShowWindow(c, 0);
        if con_foco {
            SetFocus(GetParent(v));
        }
    }
    app::con(|a| a.al_dia());
}
/// Hace lo que dice una fila.
fn haz(i: usize) {
    enum Hace {
        Orden(usize),
        Vez(Vez, String),
        Todas(String),
    }
    let Some(Some((v, que))) = con(|b| {
        let q = b.escrito.trim().to_string();
        Some((b.v, match b.filas.get(i)? {
            Fila::Orden(o) => Hace::Orden(o.id),
            Fila::Vez(z, _) => Hace::Vez(*z, q),
            Fila::Todas(_) => Hace::Todas(q),
            _ => return None,
        }))
    }) else {
        return;
    };
    let padre = unsafe { GetParent(v) };
    cierra();
    match que {
        Hace::Orden(id) => orden(padre, id),
        Hace::Vez(z, q) => app::busca_y_ve(padre, &q, Some(z)),
        Hace::Todas(q) => {
            app::busca_y_ve(padre, &q, None);
            if app::con(|a| a.lista) != Some(true) {
                orden(padre, LISTA);
            }
        }
    }
}
/// Los colores del campo: los pide Windows al pintarlo.
pub fn colores(dc: H) -> Option<H> {
    con(|b| unsafe {
        let c = tema(b.noche);
        SetTextColor(dc, gdi(c.letra));
        SetBkColor(dc, gdi(c.hueco));
        b.pincel
    })
}

unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    let y = (l >> 16 & 0xffff) as i16 as i32;
    match m {
        WM_PAINT => {
            en_pantalla(v, con(|b| b.k).unwrap_or(1.0), |p| {
                con(|b| b.pinta(p));
            });
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_TIMER => {
            KillTimer(v, RELOJ);
            busca();
            return 0;
        }
        HAY_MAS => {
            al_dia();
            return 0;
        }
        WM_MOUSEMOVE => {
            con(|b| {
                if let Some(i) = b.en(y).filter(|i| *i != b.elegida) {
                    b.elegida = i;
                    InvalidateRect(v, null(), 0);
                }
            });
            return 0;
        }
        WM_LBUTTONDOWN => return 0,
        WM_LBUTTONUP => {
            if let Some(Some(i)) = con(|b| b.en(y)) {
                haz(i);
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}
unsafe extern "system" fn campo(v: H, m: u32, w: usize, l: isize) -> isize {
    let Some((antes, lista)) = con(|b| (b.de_antes, b.v)) else { return DefWindowProcW(v, m, w, l) };
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    match (m, w) {
        (WM_KEYDOWN, VK_RETURN) => {
            if let Some(i) = con(|b| b.elegida) {
                haz(i);
            }
            return 0;
        }
        (WM_KEYDOWN, VK_ESCAPE) => {
            cierra();
            return 0;
        }
        (WM_KEYDOWN, VK_UP | VK_DOWN) => {
            con(|b| {
                let n = b.filas.len();
                let paso = if w == VK_DOWN { 1 } else { n.max(1) - 1 };
                if let Some(i) = (1..=n).map(|k| (b.elegida + k * paso) % n).find(|i| b.filas[*i].se_elige()) {
                    b.elegida = i;
                }
            });
            InvalidateRect(lista, null(), 0);
            return 0;
        }
        (WM_KEYDOWN, VK_A) if ctrl => {
            SendMessageW(v, EM_SETSEL, 0, -1);
            return 0;
        }
        // Ctrl+F pasa a la barra de buscar, con lo escrito
        (WM_KEYDOWN, VK_F) if ctrl => {
            let q = con(|b| b.escrito.clone()).unwrap_or_default();
            let padre = GetParent(lista);
            cierra();
            app::busca_y_ve(padre, &q, None);
            return 0;
        }
        (WM_KEYDOWN, VK_K) if ctrl => {
            cierra();
            return 0;
        }
        (WM_KEYDOWN, VK_F1..=VK_F12) => {
            let padre = GetParent(lista);
            cierra();
            tecla(padre, w);
            return 0;
        }
        // sin pitidos
        (WM_CHAR, 0x0D | 0x1B | 1 | 6 | 11) => return 0,
        // se ha ido a otra parte
        (WM_KILLFOCUS, _) => {
            let r = CallWindowProcW(antes, v, m, w, l);
            quita(false);
            return r;
        }
        _ => {}
    }
    CallWindowProcW(antes, v, m, w, l)
}
