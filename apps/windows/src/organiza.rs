//! Organizar las páginas: unir documentos, cambiarlas de orden, girarlas, quitarlas o sacar unas pocas, y pasar fotos a PDF. Lo que salga
//! se guarda siempre en otro fichero: los de partida se quedan como están.
use crate::anotar::{elige_donde, mismo, no_se_guarda};
use crate::api::*;
use crate::app::{self, avisa, nombre};
use crate::fotos;
use crate::idioma::{di, t};
use crate::lateral::{al_reves, colores, llena, llena_px, pega, pon};
use crate::lienzo::Lienzo;
use crate::mesa::Mesa;
use crate::ordenes::{elige, elige_pdf};
use crate::pregunta::{dialogo, pregunta};
use folium_core::hoja::Formato;
use folium_visor::guardar::Pega;
use folium_visor::libro::{Fallo, Libro};
use folium_visor::mira::Mira;
use folium_visor::paginas::{escribe_en, se_pierde, Suelta};
use folium_visor::taller::Tesela;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// Medidas sin escalar: el hueco de la página, lo que va debajo y lo que se deja entre una y otra.
const ANCHO: f64 = 132.0;
const ALTO: f64 = 168.0;
const PIE: f64 = 24.0;
const AIRE: f64 = 18.0;
const BARRA: f64 = 52.0;

/// Hay una página más dibujada; va por esa página al guardar, y ha acabado de guardar.
const HAY_MINI: u32 = 0x8001;
const VA: u32 = 0x8002;
const ACABA: u32 = 0x8003;
const RELOJ: usize = 1;

// los botones
const SALIR: usize = 2;
const MAS_PDF: usize = 30;
const MAS_FOTOS: usize = 31;
const GIRA: usize = 32;
const QUITA: usize = 33;
const DESHACE: usize = 34;
const SACA: usize = 35;
const GUARDA: usize = 36;

/// Una página dibujada en pequeño: de qué documento, cuál y con qué giro.
type Clave = (usize, usize, u8);
#[derive(Default)]
struct Dibujos {
    hechos: HashMap<Clave, Arc<Tesela>>,
    faltan: Vec<(Clave, Arc<Libro>, (usize, usize))>,
    fin: bool,
}
/// Los dibujos van en otro hilo, primero los que se ven.
type Comun = Arc<(Mutex<Dibujos>, Condvar)>;
/// Con más se empieza de nuevo: cada uno ocupa unos cien kilos.
const MUCHOS: usize = 2000;

struct Organiza {
    v: H,
    /// La zona de las páginas, y el letrero de abajo.
    zona: H,
    letrero: H,
    k: f64,
    noche: bool,
    mesa: Mesa<Suelta>,
    /// De dónde sale cada documento.
    fuentes: Vec<(Arc<Libro>, PathBuf)>,
    dibujos: Comun,
    w: i32,
    h: i32,
    y: i32,
    encima: Option<usize>,
    /// Dónde se ha pulsado y en cuál; si ya se está arrastrando, a qué hueco iría.
    pulsada: Option<(i32, i32, usize)>,
    arrastra: bool,
    hueco: Option<usize>,
    lienzo: Option<Lienzo>,
    guardando: bool,
    hecho: bool,
    /// Con qué nombre se propone guardar, y dónde ha quedado.
    propone: PathBuf,
    sale: Option<PathBuf>,
}
thread_local! {
    static ORGANIZA: RefCell<Option<Organiza>> = const { RefCell::new(None) };
}
fn con<R>(f: impl FnOnce(&mut Organiza) -> R) -> Option<R> {
    ORGANIZA.with(|b| b.try_borrow_mut().ok().and_then(|mut b| b.as_mut().map(f)))
}
/// Que se deje de guardar; y cómo ha acabado.
static PARA: AtomicBool = AtomicBool::new(false);
static ACABADO: Mutex<Option<Result<PathBuf, Pega>>> = Mutex::new(None);

fn paginas_de(l: &Arc<Libro>) -> Vec<Suelta> {
    (0..l.paginas()).map(|pagina| Suelta { libro: l.clone(), pagina, giro: 0 }).collect()
}

impl Organiza {
    fn e(&self, x: f64) -> i32 {
        (x * self.k).round() as i32
    }
    fn columnas(&self) -> usize {
        ((self.w - self.e(AIRE)) / self.e(ANCHO + AIRE)).max(1) as usize
    }
    /// Lo que se aparta la primera columna para que queden centradas.
    fn margen(&self) -> i32 {
        ((self.w - self.columnas() as i32 * self.e(ANCHO + AIRE) + self.e(AIRE)) / 2).max(self.e(AIRE) / 2)
    }
    fn paso(&self) -> i32 {
        self.e(ALTO + PIE + AIRE)
    }
    fn ficha(&self, i: usize) -> RECT {
        let n = self.columnas();
        let x0 = self.margen() + (i % n) as i32 * self.e(ANCHO + AIRE);
        let y0 = self.e(AIRE) + (i / n) as i32 * self.paso() - self.y;
        RECT { x0, y0, x1: x0 + self.e(ANCHO), y1: y0 + self.e(ALTO + PIE) }
    }
    fn visibles(&self) -> std::ops::Range<usize> {
        let (n, p) = (self.columnas(), self.paso().max(1));
        ((self.y / p) as usize * n).min(self.mesa.cuantas())..(((self.y + self.h) / p + 1) as usize * n).min(self.mesa.cuantas())
    }
    fn en(&self, x: i32, y: i32) -> Option<usize> {
        self.visibles().find(|i| {
            let r = self.ficha(*i);
            (r.x0..r.x1).contains(&x) && (r.y0..r.y1).contains(&y)
        })
    }
    /// El hueco entre dos páginas que tiene más cerca el ratón.
    fn hueco_en(&self, x: i32, y: i32) -> usize {
        let n = self.columnas();
        let fila = ((y + self.y - self.e(AIRE) / 2) / self.paso().max(1)).max(0) as usize;
        let p = self.e(ANCHO + AIRE);
        let col = ((x - self.margen() + p / 2 + self.e(AIRE) / 2) / p).clamp(0, n as i32) as usize;
        (fila * n + col).min(self.mesa.cuantas())
    }
    fn acota(&mut self) {
        let todo = self.mesa.cuantas().div_ceil(self.columnas()) as i32 * self.paso() + self.e(AIRE);
        self.y = self.y.min(todo - self.h).max(0);
        let s = SCROLLINFO { tam: 28, que: 0x17, min: 0, max: todo - 1, pagina: self.h.max(0) as u32, pos: self.y, pista: 0 };
        unsafe { SetScrollInfo(self.zona, 1, &s, 1) };
    }
    /// Número de documento, para saber cuál es cada dibujo.
    fn fuente(&self, l: &Arc<Libro>) -> usize {
        self.fuentes.iter().position(|f| Arc::ptr_eq(&f.0, l)).unwrap_or(usize::MAX)
    }
    fn al_dia(&mut self) {
        self.acota();
        let (n, e) = (self.mesa.cuantas(), self.mesa.cuantas_elegidas());
        let paginas = if n == 1 { t("1 página").to_string() } else { di("{} páginas", &[&n]) };
        let t_ = match (n, e) {
            (0, _) => t("Añade un PDF o unas fotos para empezar").into(),
            (_, 0) => paginas,
            (_, 1) => di("{}, 1 elegida", &[&paginas]),
            _ => di("{}, {} elegidas", &[&paginas, &e]),
        };
        unsafe {
            if !self.guardando {
                SetWindowTextW(self.letrero, ancho(&t_).as_ptr());
            }
            let si = !self.guardando;
            for (id, si) in [(MAS_PDF, si), (MAS_FOTOS, si), (GIRA, si && n > 0), (QUITA, si && e > 0), (DESHACE, si && self.mesa.tocada()), (SACA, si && e > 0 && e < n), (GUARDA, si && n > 0)] {
                EnableWindow(GetDlgItem(self.v, id as i32), si as i32);
            }
            InvalidateRect(self.zona, null(), 0);
        }
    }
    /// Lleva una página a la vista.
    fn ensena(&mut self, i: usize) {
        let r = self.ficha(i);
        let a = self.e(AIRE);
        if r.y0 < a {
            self.y += r.y0 - a;
        } else if r.y1 + a > self.h {
            self.y += r.y1 + a - self.h;
        }
    }
    unsafe fn pinta(&mut self, dc: H) {
        let (w, h) = (self.w.max(1) as usize, self.h.max(1) as usize);
        let Some(mut z) = self.lienzo.take().filter(|z| (z.w, z.h) == (w, h)).or_else(|| Lienzo::nuevo(w, h)) else { return };
        let c = colores(self.noche);
        GdiFlush();
        z.px().fill(al_reves(if self.noche { 0x1A1817 } else { 0xEFEBE8 }));
        let ven = self.visibles();
        let (cw, ch) = (self.e(ANCHO), self.e(ALTO));
        let mut faltan = vec![];
        {
            let d = self.dibujos.0.lock().unwrap();
            for i in ven.clone() {
                let (Some(s), r) = (self.mesa.una(i), self.ficha(i)) else { continue };
                let clave = (self.fuente(&s.libro), s.pagina, s.giro);
                let m = Mira::nueva(s.giro, None).medidas(s.libro.medidas(s.pagina));
                let k = (cw as f64 / m.0).min(ch as f64 / m.1);
                let (pw, ph) = (((m.0 * k) as i32).max(1), ((m.1 * k) as i32).max(1));
                let (x0, y0) = (r.x0 + (cw - pw) / 2, r.y0 + (ch - ph) / 2);
                let q = RECT { x0, y0, x1: x0 + pw, y1: y0 + ph };
                let (g, borde) = if self.mesa.elegida(i) { (self.e(3.0).max(2), c[4]) } else if self.encima == Some(i) { (self.e(2.0), c[2]) } else { (1, c[3]) };
                llena_px(z.px(), w, h, RECT { x0: q.x0 - g, y0: q.y0 - g, x1: q.x1 + g, y1: q.y1 + g }, al_reves(borde));
                llena_px(z.px(), w, h, q, 0xFFFFFF);
                match d.hechos.get(&clave) {
                    Some(t) => pega(z.px(), w, h, x0, y0, t),
                    None => faltan.push((clave, s.libro.clone(), (pw as usize, ph as usize))),
                }
            }
        }
        for i in ven {
            let (Some(s), r) = (self.mesa.una(i), self.ficha(i)) else { continue };
            let si = self.mesa.elegida(i);
            let mut n = format!("{}", i + 1);
            if self.fuentes.len() > 1 {
                n += &format!("  ·  {}", self.fuentes.get(self.fuente(&s.libro)).map_or(String::new(), |f| nombre(&f.1)));
            }
            pon(z.dc, &n, self.e(12.0), if si { 600 } else { 400 }, if si { c[4] } else { c[2] }, RECT { y0: r.y1 - self.e(PIE) + self.e(4.0), ..r }, 0x8825);
        }
        if let Some(i) = self.hueco.filter(|_| self.arrastra) {
            // entre dos páginas; al final de un renglón, detrás de la última
            let n = self.columnas();
            let tras = i > 0 && (i == self.mesa.cuantas() || i % n == 0 && self.fila_del_raton() == Some((i - 1) / n));
            let r = self.ficha(if tras { i - 1 } else { i });
            let x = if tras { r.x1 + self.e(AIRE) / 2 } else { r.x0 - self.e(AIRE) / 2 };
            let g = self.e(2.0).max(1);
            llena(z.dc, RECT { x0: x - g, y0: r.y0, x1: x + g, y1: r.y0 + ch }, c[4]);
        }
        if self.mesa.cuantas() == 0 {
            pon(z.dc, t("Aquí salen las páginas.\n\nTambién puedes arrastrar hasta aquí los PDF y las fotos."), self.e(15.0), 400, c[2], RECT { x0: self.e(40.0), y0: self.h / 3, x1: self.w - self.e(40.0), y1: self.h }, 0x811);
        }
        BitBlt(dc, 0, 0, w as i32, h as i32, z.dc, 0, 0, 0x00CC0020);
        self.lienzo = Some(z);
        let (m, hay) = &*self.dibujos;
        m.lock().unwrap().faltan = faltan;
        hay.notify_one();
    }
    fn fila_del_raton(&self) -> Option<usize> {
        let mut p = POINT::default();
        unsafe {
            GetCursorPos(&mut p);
            ScreenToClient(self.zona, &mut p);
        }
        Some(((p.y + self.y - self.e(AIRE) / 2) / self.paso().max(1)).max(0) as usize)
    }
}

fn dibuja(c: &Comun, zona: usize) {
    loop {
        let (clave, l, (w, h)) = {
            let mut d = c.0.lock().unwrap();
            loop {
                if d.fin {
                    return;
                }
                if !d.faltan.is_empty() {
                    break;
                }
                d = c.1.wait(d).unwrap();
            }
            d.faltan.remove(0)
        };
        let mut px = vec![255u8; w * h * 4];
        l.miniatura(clave.1, &Mira::nueva(clave.2, None), w, h, false, &mut px, w * 4, Formato::Bgra, None);
        let mut d = c.0.lock().unwrap();
        if d.hechos.len() > MUCHOS {
            d.hechos.clear();
        }
        d.hechos.insert(clave, Arc::new(Tesela { w, h, px }));
        drop(d);
        unsafe { PostMessageW(zona as H, HAY_MINI, 0, 0) };
    }
}

// ---- lo que se hace ----

/// Organiza las páginas del documento que se está viendo.
pub fn abre(v: H) {
    crate::campos::acaba(true);
    if let Some(Some((l, r))) = app::con(|a| a.vista.as_ref().map(|w| (w.libro.clone(), a.ruta.clone()))) {
        let hojas = paginas_de(&l);
        let propone = otro_nombre(&r);
        empieza(v, hojas, vec![(l, r)], propone);
    }
}
/// «Plano.pdf» se guarda como «Plano (2).pdf», o el primer número que esté libre.
fn otro_nombre(r: &Path) -> PathBuf {
    let n = r.file_stem().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    (2..1000).map(|i| r.with_file_name(format!("{n} ({i}).pdf"))).find(|p| !p.exists()).unwrap_or_else(|| r.into())
}
/// Pregunta qué fotos y hace un documento con ellas.
pub fn fotos(v: H) {
    let f = elige_fotos(v);
    if !f.is_empty() {
        con_fotos(v, f);
    }
}
fn elige_fotos(v: H) -> Vec<PathBuf> {
    elige(v, &[(t("Fotos"), fotos::TIPOS), (t("Todos los ficheros"), "*.*")])
}
pub fn con_fotos(v: H, f: Vec<PathBuf>) {
    let fuentes = lee_fotos(v, &f);
    if let Some(r) = fuentes.first().map(|f| f.1.with_extension("pdf")) {
        let hojas = fuentes.iter().flat_map(|f| paginas_de(&f.0)).collect();
        empieza(v, hojas, fuentes, if r.exists() { otro_nombre(&r) } else { r });
    }
}
fn lee_fotos(v: H, f: &[PathBuf]) -> Vec<(Arc<Libro>, PathBuf)> {
    unsafe { SetCursor(LoadCursorW(null_mut(), 32514)) };
    let (mut bien, mut mal) = (vec![], vec![]);
    for r in f {
        let antes = bien.len();
        bien.extend(fotos::lee(r).into_iter().filter_map(Libro::de_foto).map(|l| (Arc::new(l), r.clone())));
        if bien.len() == antes {
            mal.push(nombre(r));
        }
    }
    if !mal.is_empty() {
        avisa(v, &di("No se entienden estas fotos:\n\n{}", &[&mal.join("\n")]), 0x30);
    }
    bien
}
/// Abre unos PDF para añadir sus páginas, preguntando la contraseña si hace falta.
fn lee_pdf(v: H, f: &[PathBuf]) -> Vec<(Arc<Libro>, PathBuf)> {
    let k = con(|o| o.k).unwrap_or(1.0);
    let mut bien = vec![];
    for r in f {
        let mut clave = String::new();
        loop {
            unsafe { SetCursor(LoadCursorW(null_mut(), 32514)) };
            match Libro::abrir(r, &clave) {
                Ok(l) => bien.push((Arc::new(l), r.clone())),
                Err(Fallo::Clave) => {
                    let que = if clave.is_empty() { di("«{}» está protegido. Su contraseña:", &[&nombre(r)]) } else { t("Esa contraseña no es. Prueba otra vez:").into() };
                    if let Some(c) = pregunta(v, t("Contraseña"), &que, "", true, false, k) {
                        clave = c;
                        continue;
                    }
                }
                Err(Fallo::Otro(e)) => avisa(v, &di("No se puede abrir «{}».\n\n{}", &[&nombre(r), &e]), 0x30),
            }
            break;
        }
    }
    bien
}
/// Añade unos ficheros, detrás de lo elegido o en un hueco.
fn mete(v: H, f: Vec<PathBuf>, en: Option<usize>) {
    let (fotos, docs): (Vec<PathBuf>, Vec<PathBuf>) = f.into_iter().partition(|r| fotos::es_foto(r));
    let mut nuevas = lee_pdf(v, &docs);
    if !fotos.is_empty() {
        nuevas.extend(lee_fotos(v, &fotos));
    }
    con(|o| {
        let i = en.unwrap_or_else(|| o.mesa.tras_elegidas());
        o.mesa.pone(i, nuevas.iter().flat_map(|f| paginas_de(&f.0)).collect());
        o.fuentes.extend(nuevas);
        o.acota();
        if i < o.mesa.cuantas() {
            o.ensena(i);
        }
        o.al_dia();
    });
}
fn guarda(v: H, solo_elegidas: bool) {
    let Some(Some((hojas, propone, fuentes))) = con(|o| {
        let h = if solo_elegidas { o.mesa.elegidas() } else { o.mesa.todas() };
        (!h.is_empty() && !o.guardando).then(|| (h, o.propone.clone(), o.fuentes.iter().map(|f| f.1.clone()).collect::<Vec<_>>()))
    }) else {
        return;
    };
    let aviso = match se_pierde(&hojas) {
        (true, true) => t("El archivo nuevo no llevará las firmas digitales ni la contraseña de los de partida. Esos se quedan como están."),
        (true, false) => t("El archivo nuevo no llevará las firmas digitales de los de partida. Esos se quedan como están."),
        (false, true) => t("El archivo nuevo no llevará contraseña: lo podrá abrir cualquiera. Los de partida se quedan como están."),
        _ => "",
    };
    if !aviso.is_empty() && unsafe { MessageBoxW(v, ancho(aviso).as_ptr(), ancho("Folium").as_ptr(), 0x31) } != 1 {
        return;
    }
    let Some(ruta) = elige_donde(v, &propone) else { return };
    let abierto = app::con(|a| a.abierto(&ruta).is_some()) == Some(true);
    if abierto || fuentes.iter().any(|f| mismo(f, &ruta)) {
        avisa(v, t("Ese archivo está abierto o es uno de los de partida. Elige otro nombre."), 0x30);
        return;
    }
    con(|o| {
        o.guardando = true;
        o.al_dia();
    });
    PARA.store(false, Ordering::Relaxed);
    let w = v as usize;
    std::thread::spawn(move || {
        let (n, ultima) = (hojas.len(), AtomicUsize::new(0));
        let r = escribe_en(&hojas, &ruta, &|i| {
            // sin agobiar
            if i * 100 / n != ultima.swap(i * 100 / n, Ordering::Relaxed) {
                unsafe { PostMessageW(w as H, VA, i, n as isize) };
            }
            !PARA.load(Ordering::Relaxed)
        });
        *ACABADO.lock().unwrap() = Some(r.map(|()| ruta));
        unsafe { PostMessageW(w as H, ACABA, 0, 0) };
    });
}

unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_COMMAND => {
            match w & 0xffff {
                MAS_PDF => mete(v, elige_pdf(v), None),
                MAS_FOTOS => mete(v, elige_fotos(v), None),
                GIRA => {
                    con(|o| {
                        o.mesa.cambia(|s| s.giro = (s.giro + 1) % 4);
                        o.al_dia();
                    });
                }
                QUITA => {
                    con(|o| {
                        o.mesa.quita();
                        o.al_dia();
                    });
                }
                DESHACE => {
                    con(|o| {
                        o.mesa.deshace(true);
                        o.al_dia();
                    });
                }
                SACA => guarda(v, true),
                GUARDA => guarda(v, false),
                SALIR => deja(v),
                _ => return 0,
            }
            // las teclas, otra vez para las páginas
            if let Some(z) = con(|o| o.zona) {
                SetFocus(z);
            }
            return 0;
        }
        WM_CLOSE => {
            deja(v);
            return 0;
        }
        VA => {
            con(|o| SetWindowTextW(o.letrero, ancho(&di("Guardando la página {} de {}…", &[&(w + 1), &l])).as_ptr()));
            return 0;
        }
        ACABA => {
            let r = ACABADO.lock().unwrap().take();
            con(|o| {
                o.guardando = false;
                o.al_dia();
            });
            match r {
                Some(Ok(ruta)) => {
                    con(|o| (o.sale, o.hecho) = (Some(ruta), true));
                }
                Some(Err(e)) if !PARA.load(Ordering::Relaxed) => no_se_guarda(v, &e),
                _ => {}
            }
            return 0;
        }
        WM_SIZE => {
            coloca(v);
            return 0;
        }
        WM_GETMINMAXINFO => {
            let k = con(|o| o.k).unwrap_or(1.0);
            // el tercer punto es lo menos que puede medir
            let p = (l as *mut POINT).add(3);
            *p = POINT { x: (720.0 * k) as i32, y: (420.0 * k) as i32 };
            return 0;
        }
        WM_DROPFILES => {
            let rutas = soltados(w as H);
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            let en = con(|o| {
                ScreenToClient(o.zona, &mut p);
                o.hueco_en(p.x, p.y)
            });
            mete(v, rutas, en);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}
/// Los ficheros que se acaban de soltar encima de una ventana.
pub unsafe fn soltados(d: H) -> Vec<PathBuf> {
    let mut b = vec![0u16; 32768];
    let n = DragQueryFileW(d, u32::MAX, null_mut(), 0);
    let v = (0..n).map(|i| {
        DragQueryFileW(d, i, b.as_mut_ptr(), b.len() as u32);
        app::ruta_de(&b)
    });
    let v = v.collect();
    DragFinish(d);
    v
}
/// Quiere salir: si se está guardando, eso es lo que se deja.
fn deja(v: H) {
    let Some((guardando, tocada)) = con(|o| (o.guardando, o.mesa.tocada())) else { return };
    if guardando {
        PARA.store(true, Ordering::Relaxed);
    } else if !tocada || unsafe { MessageBoxW(v, ancho(t("¿Salir sin guardar lo que has hecho con las páginas?")).as_ptr(), ancho("Folium").as_ptr(), 0x134) } == 6 {
        con(|o| o.hecho = true);
    }
}
/// Los botones van arriba y abajo, y la zona de las páginas, en medio.
fn coloca(v: H) {
    let Some((zona, letrero, k)) = con(|o| (o.zona, o.letrero, o.k)) else { return };
    let e = |x: f64| (x * k).round() as i32;
    let mut r = RECT::default();
    unsafe {
        GetClientRect(v, &mut r);
        let (b, y) = (e(BARRA), r.y1 - e(BARRA));
        SetWindowPos(zona, null_mut(), 0, b, r.x1, (y - b).max(1), 0x14);
        let mut x = r.x1 - e(12.0);
        for (id, w) in [(SALIR, 100.0), (GUARDA, 140.0), (SACA, 190.0)] {
            x -= e(w);
            SetWindowPos(GetDlgItem(v, id as i32), null_mut(), x, y + e(11.0), e(w), e(30.0), 0x14);
            x -= e(8.0);
        }
        SetWindowPos(letrero, null_mut(), e(14.0), y + e(17.0), (x - e(14.0)).max(1), e(20.0), 0x14);
        GetClientRect(zona, &mut r);
    }
    con(|o| {
        (o.w, o.h) = (r.x1, r.y1);
        o.al_dia();
    });
    unsafe { InvalidateRect(v, null(), 1) };
}

unsafe extern "system" fn proc_zona(v: H, m: u32, w: usize, l: isize) -> isize {
    let (x, y) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    let (ctrl, mayus) = (GetKeyState(VK_CONTROL as i32) < 0, GetKeyState(VK_SHIFT as i32) < 0);
    let guardando = con(|o| o.guardando) == Some(true);
    match m {
        WM_PAINT => {
            let mut p: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(v, &mut p);
            con(|o| o.pinta(dc));
            EndPaint(v, &p);
            return 0;
        }
        WM_ERASEBKGND => return 1,
        HAY_MINI => {
            InvalidateRect(v, null(), 0);
            return 0;
        }
        // todas las teclas son para aquí, salvo la de cambiar de botón
        WM_GETDLGCODE => return if l != 0 && (*(l as *const MSG)).w == VK_TAB { 0 } else { 0x4 | 0x1 },
        WM_LBUTTONDOWN if !guardando => {
            SetFocus(v);
            con(|o| {
                match o.en(x, y) {
                    Some(i) => {
                        // si ya lo estaba, puede que se vaya a arrastrar con las demás
                        if !o.mesa.elegida(i) || ctrl || mayus {
                            o.mesa.elige(i, ctrl, mayus);
                        }
                        o.pulsada = Some((x, y, i));
                        SetCapture(v);
                    }
                    None => o.mesa.elige_todas(false),
                }
                o.al_dia();
            });
            return 0;
        }
        WM_MOUSEMOVE => {
            con(|o| {
                if let Some((x0, y0, i)) = o.pulsada {
                    if !o.arrastra && (x - x0).abs() + (y - y0).abs() > o.e(6.0) {
                        o.arrastra = o.mesa.elegida(i);
                        SetTimer(v, RELOJ, 30, null());
                    }
                    o.hueco = Some(o.hueco_en(x, y));
                    InvalidateRect(v, null(), 0);
                } else if o.en(x, y) != o.encima {
                    o.encima = o.en(x, y);
                    InvalidateRect(v, null(), 0);
                }
            });
            return 0;
        }
        // arrastrando por fuera, se va moviendo
        WM_TIMER => {
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            ScreenToClient(v, &mut p);
            con(|o| {
                let b = o.e(30.0);
                let d = if p.y < b { p.y - b } else { (p.y - o.h + b).max(0) };
                if d != 0 && o.arrastra {
                    o.y += d.clamp(-b, b);
                    o.acota();
                    o.hueco = Some(o.hueco_en(p.x, p.y));
                    InvalidateRect(v, null(), 0);
                }
            });
            return 0;
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            KillTimer(v, RELOJ);
            con(|o| {
                let (p, arrastra, hueco) = (o.pulsada.take(), std::mem::take(&mut o.arrastra), o.hueco.take());
                match (p, hueco) {
                    (Some(_), Some(h)) if arrastra && m == WM_LBUTTONUP => {
                        o.mesa.lleva(h);
                    }
                    // un clic en una de varias elegidas, sin arrastrar, es para quedarse con ella
                    (Some((_, _, i)), _) if !arrastra && m == WM_LBUTTONUP && !ctrl && !mayus => o.mesa.elige(i, false, false),
                    _ => {}
                }
                o.al_dia();
            });
            if m == WM_LBUTTONUP {
                ReleaseCapture();
            }
            return 0;
        }
        WM_KEYDOWN => {
            let padre = GetParent(v);
            let pulsa = |id: usize| {
                if !guardando {
                    SendMessageW(padre, WM_COMMAND, id, 0);
                }
            };
            match w {
                VK_ESCAPE => pulsa_salir(padre),
                VK_DELETE | VK_BACK => pulsa(QUITA),
                VK_S if ctrl => pulsa(GUARDA),
                VK_R if ctrl => pulsa(GIRA),
                VK_Z if ctrl && !mayus => pulsa(DESHACE),
                VK_Z | VK_Y if ctrl && !guardando => {
                    con(|o| {
                        o.mesa.deshace(false);
                        o.al_dia();
                    });
                }
                VK_A if ctrl => {
                    con(|o| {
                        o.mesa.elige_todas(true);
                        o.al_dia();
                    });
                }
                // con las flechas se mueven las elegidas
                VK_LEFT | VK_RIGHT if !guardando => {
                    con(|o| {
                        o.mesa.empuja(w == VK_RIGHT);
                        o.al_dia();
                    });
                }
                VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END => {
                    con(|o| {
                        let p = if matches!(w, VK_UP | VK_DOWN) { o.paso() / 2 } else { o.h * 9 / 10 };
                        o.y = match w {
                            VK_HOME => 0,
                            VK_END => 1 << 29,
                            VK_UP | VK_PRIOR => o.y - p,
                            _ => o.y + p,
                        };
                        o.al_dia();
                    });
                }
                _ => {}
            }
            return 0;
        }
        WM_MOUSEWHEEL => {
            let d = (w >> 16) as u16 as i16 as f64 / 120.0;
            con(|o| {
                o.y -= (d * 90.0 * o.k) as i32;
                o.al_dia();
            });
            return 0;
        }
        WM_VSCROLL => {
            let mut s = SCROLLINFO { tam: 28, que: 0x17, min: 0, max: 0, pagina: 0, pos: 0, pista: 0 };
            GetScrollInfo(v, 1, &mut s);
            con(|o| {
                o.y = match w & 0xffff {
                    0 => o.y - o.e(40.0),
                    1 => o.y + o.e(40.0),
                    2 => o.y - o.h * 9 / 10,
                    3 => o.y + o.h * 9 / 10,
                    4 | 5 => s.pista,
                    6 => 0,
                    7 => 1 << 29,
                    _ => o.y,
                };
                o.al_dia();
            });
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}
fn pulsa_salir(padre: H) {
    unsafe { SendMessageW(padre, WM_COMMAND, SALIR, 0) };
}

/// Saca la ventana con esas páginas. Si se guarda algo, lo abre.
fn empieza(padre: H, hojas: Vec<Suelta>, fuentes: Vec<(Arc<Libro>, PathBuf)>, propone: PathBuf) {
    let Some((k, noche)) = app::con(|a| (a.normal * 0.75, a.ajustes.noche)) else { return };
    let dibujos: Comun = Default::default();
    let sale = unsafe {
        dialogo(
            padre,
            t("Organizar las páginas"),
            "FoliumOrganiza",
            proc_,
            0,
            (900, 680),
            k,
            |v, pon| {
                // se puede agrandar
                SetWindowLongPtrW(v, -16, GetWindowLongPtrW(v, -16) | 0x00050000 | 0x02000000);
                let mut x = 12;
                for (t_, id, w) in [(t("Añadir &PDF…"), MAS_PDF, 120), (t("Añadir &fotos…"), MAS_FOTOS, 130), (t("&Girar"), GIRA, 84), (t("&Quitar"), QUITA, 84), (t("&Deshacer"), DESHACE, 100)] {
                    pon("BUTTON", t_, 0x00010000, 0, [x, 11, w, 30], id);
                    x += w + 8;
                }
                pon("BUTTON", t("Guardar solo las &elegidas…"), 0x00010000, 0, [0, 0, 10, 10], SACA);
                pon("BUTTON", t("&Guardar como…"), 0x00010000, 0, [0, 0, 10, 10], GUARDA);
                pon("BUTTON", t("Salir"), 0x00010000, 0, [0, 0, 10, 10], SALIR);
                let letrero = pon("STATIC", "", 0x4000, 0, [0, 0, 10, 10], 0);
                let clase = ancho("FoliumZona");
                let c = WNDCLASSEXW {
                    tam: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    estilo: 0,
                    proc_: proc_zona,
                    mas_clase: 0,
                    mas_ventana: 0,
                    inst: GetModuleHandleW(null()),
                    icono: null_mut(),
                    cursor: LoadCursorW(null_mut(), 32512),
                    fondo: null_mut(),
                    menu: null(),
                    nombre: clase.as_ptr(),
                    icono_peq: null_mut(),
                };
                RegisterClassExW(&c);
                let zona = pon("FoliumZona", "", 0x00210000, 0, [0, 0, 10, 10], 40);
                let o = Organiza { v, zona, letrero, k, noche, mesa: Mesa::nueva(hojas), fuentes, dibujos: dibujos.clone(), w: 1, h: 1, y: 0, encima: None, pulsada: None, arrastra: false, hueco: None, lienzo: None, guardando: false, hecho: false, propone, sale: None };
                ORGANIZA.with(|b| *b.borrow_mut() = Some(o));
                let (d, z) = (dibujos.clone(), zona as usize);
                std::thread::spawn(move || dibuja(&d, z));
                DragAcceptFiles(v, 1);
                // a su tamaño, y con cada cosa en su sitio
                SetWindowPos(v, null_mut(), 0, 0, 0, 0, 0x27);
                coloca(v);
                zona
            },
            || con(|o| o.hecho) != Some(false),
            |_| ORGANIZA.with(|b| b.borrow_mut().take()).and_then(|o| o.sale),
        )
    };
    dibujos.0.lock().unwrap().fin = true;
    dibujos.1.notify_one();
    if let Some(r) = sale {
        app::abre(padre, r, String::new());
    }
}
