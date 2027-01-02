//! Lo que hay abierto y cómo se está viendo, y lo que se hace con ello.
use crate::anotar::{Anotar, Gesto, Util};
use crate::api::*;
use crate::apuntes::{Apuntes, Marca};
use crate::{barra, campos, tinta};
use crate::imprime;
use crate::inicio::{self, Inicio};
use crate::lateral::{self, Ficha, Hoja};
use crate::lienzo::Lienzo;
use crate::ordenes::*;
use crate::panel::Panel;
use crate::portapapeles;
use crate::pregunta::pregunta;
use crate::recientes::{Ajustes, Recientes, Uno};
use folium_core::hoja::Formato;
use folium_core::indice::Destino;
use folium_visor::libro::{Fallo, Libro};
use folium_visor::mira::Mira;
use folium_visor::plano::Reparto;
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
pub const HAY_TESELA: u32 = 0x8001;
pub const HAY_LIBRO: u32 = 0x8002;
pub const HAY_COPIA: u32 = 0x8003;
pub const HAY_IMPRESO: u32 = 0x8005;
pub const HAY_IMAGEN: u32 = 0x8006;
/// Hay que volver a colocar lo que va encima del documento.
pub const COLOCA: u32 = 0x8007;
pub const RELOJ_RUEDA: usize = 1;
pub const RELOJ_ORILLA: usize = 2;
pub const RELOJ_AVISO: usize = 3;
/// El lado mayor de una página copiada como imagen, en píxeles, y los puntos por pulgada si cabe.
const LADO_IMAGEN: f64 = 5000.0;
const PPP_IMAGEN: f64 = 200.0;

pub struct App {
    pub v: H,
    pub menu: H,
    menu_rec: H,
    pub vista: Option<Vista>,
    pub ruta: PathBuf,
    /// Su contraseña, para volver a abrirlo cuando se guarde en otro sitio.
    clave: String,
    lienzo: Option<Lienzo>,
    /// Píxeles por punto al 100 %.
    pub normal: f64,
    /// Lo que falta por desplazar con suavidad.
    pub falta: f64,
    /// Página a página: lo que se lleva empujado contra el borde, y cuándo se pasó la última vez.
    empuje: f64,
    pasada: Instant,
    /// Por dónde va el ratón al arrastrar la página.
    pub arrastra: Option<POINT>,
    /// Se está seleccionando con el ratón.
    pub coge: bool,
    /// Cuándo y dónde fue el último doble clic: otro más coge la línea.
    pub doble: Option<(Instant, i32, i32)>,
    pub recientes: Recientes,
    pub ajustes: Ajustes,
    pub apuntes: Apuntes,
    /// Las páginas marcadas de este documento.
    pub marcas: Vec<Marca>,
    /// Algo que decir un momento.
    dicho: Option<String>,
    pub panel: Panel,
    pub inicio: Inicio,
    /// El enlace que se ha pulsado, hasta que se suelte el botón, y dónde.
    pub pulsado: Option<(Destino, i32, i32)>,
    /// Cuándo se ha seguido el último: un segundo clic ya no iba para lo que hay ahora ahí.
    pub seguido: Option<Instant>,
    /// El enlace que tiene el ratón encima.
    encima: Option<Destino>,
    /// Se está arrastrando la barra de desplazamiento.
    pub pista: bool,
    /// Cuándo se apuntó por última vez por dónde se va, y qué página era.
    apuntado: (Instant, usize),
    /// La portada de este documento ya está hecha, o no se quiere.
    con_portada: bool,
    pub antes: Option<(isize, WINDOWPLACEMENT)>,
    abriendo: bool,
    pub anotar: Anotar,
    /// La nota que tiene el ratón encima.
    nota: Option<String>,
    /// Lo que hay que decir cuando se abra lo que se está abriendo.
    pub al_abrir: Option<String>,
    /// La distancia entre los dedos en el último aviso.
    pub pellizco: f64,
}

/// Lo que deja el hilo que abre documentos.
type Abierto = (PathBuf, String, Result<Libro, Fallo>);
static ABIERTO: Mutex<Option<Abierto>> = Mutex::new(None);
/// Y el que junta mucho texto para copiarlo.
pub static COPIADO: Mutex<Option<String>> = Mutex::new(None);
/// Y el que dibuja una página para copiarla: ancho, alto, los píxeles y los que hay por pulgada.
type Imagen = (usize, usize, Vec<u8>, f64);
pub static IMAGEN: Mutex<Option<Imagen>> = Mutex::new(None);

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
            tinta::esconde();
            con(|a| a.pon(ruta, l, clave));
        }
        Err(Fallo::Clave) => {
            let k = con(|a| a.normal * 0.75).unwrap_or(1.0);
            let t = if clave.is_empty() { "El documento está protegido. Su contraseña:" } else { "Esa contraseña no es. Prueba otra vez:" };
            if let Some(c) = pregunta(v, "Contraseña", t, "", true, false, k) {
                abre(v, ruta, c);
            }
        }
        Err(Fallo::Otro(e)) => {
            avisa(v, &format!("No se puede abrir «{}».\n\n{e}", nombre(&ruta)), 0x30);
            if !ruta.exists() {
                con(|a| a.olvida(&ruta));
            }
        }
    }
    con(|a| a.repinta());
}
pub fn avisa(v: H, t: &str, tipo: u32) {
    unsafe { MessageBoxW(v, ancho(t).as_ptr(), ancho("Folium").as_ptr(), tipo) };
}
pub fn nombre(r: &Path) -> String {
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
/// Dibuja la página que se ve, entera, y la deja en el portapapeles.
pub fn copia_pagina(v: H) {
    let Some(Some((l, i, giro))) = con(|a| a.vista.as_ref().map(|v| (v.libro.clone(), v.pagina(), v.giro()))) else { return };
    let v = v as usize;
    std::thread::spawn(move || {
        let mira = Mira::nueva(giro, None);
        let m = mira.medidas(l.medidas(i));
        let k = (PPP_IMAGEN / 72.0).min(LADO_IMAGEN / m.0.max(m.1));
        let (w, h) = (((m.0 * k).round() as usize).max(1), ((m.1 * k).round() as usize).max(1));
        let mut px = vec![255u8; w * h * 4];
        l.dibuja(i, &mira, w as f64 / m.0, h as f64 / m.1, 0.0, 0.0, w, h, &mut px, w * 4, Formato::Bgra, None, None);
        *IMAGEN.lock().unwrap() = Some((w, h, px, k * 72.0));
        unsafe { PostMessageW(v as H, HAY_IMAGEN, 0, 0) };
    });
}
pub fn copia_fichero(v: H) {
    if let Some(r) = con(|a| a.ruta_abierta()).flatten() {
        let bien = portapapeles::pon_fichero(v, &r);
        con(|a| a.dice(if bien { "Archivo copiado: ya puedes pegarlo donde quieras" } else { "No se ha podido copiar" }));
    }
}
pub fn ensena_fichero(v: H) {
    if let Some(r) = con(|a| a.ruta_abierta()).flatten() {
        let que = format!("/select,\"{}\"", r.display());
        unsafe { ShellExecuteW(v, null(), ancho("explorer.exe").as_ptr(), ancho(&que).as_ptr(), null(), 1) };
    }
}
pub fn imprime(v: H) {
    let Some(Some((l, n, i, giro, nombre))) = con(|a| a.vista.as_ref().map(|v| (v.libro.clone(), v.paginas(), v.pagina(), v.giro(), nombre(&a.ruta)))) else { return };
    if imprime::en_marcha() {
        con(|a| a.dice("Espera a que acabe lo que se está imprimiendo"));
        return;
    }
    if let Some((dc, a, b)) = imprime::pregunta(v, n, i) {
        let v = v as usize;
        imprime::manda(l, dc, nombre, a, b, giro, move || unsafe {
            PostMessageW(v as H, HAY_IMPRESO, 0, 0);
        });
    }
}
/// Ha llegado un `HAY_IMPRESO`.
pub fn va_imprimiendo(v: H) {
    let acabado = imprime::ACABADO.lock().unwrap().take();
    match acabado {
        Some(Some(n)) => {
            con(|a| a.dice(&if n == 0 { "Impresión cancelada".into() } else { format!("Enviado a la impresora: {n} {}", if n == 1 { "página" } else { "páginas" }) }));
        }
        Some(None) => avisa(v, "La impresora no ha aceptado el documento.", 0x30),
        None => {
            con(|a| a.repinta());
        }
    }
}
/// Se ha tocado una página en pequeño o un marcador.
pub fn ve_a_ficha(h: Hoja, i: usize) {
    con(|a| {
        let p = if h == Hoja::Marcadores { a.marcas.get(i).map(|m| m.pagina) } else { Some(i) };
        if let Some(p) = p {
            a.mueve(|v| v.salta_a(p));
        }
    });
}
pub fn quita_marca(i: usize) {
    con(|a| {
        if let Some(p) = a.marcas.get(i).map(|m| m.pagina) {
            a.cambia_marcas(|m| m.retain(|m| m.pagina != p));
        }
    });
}
pub fn nombra_marca(v: H, i: usize) {
    let Some(Some((m, k))) = con(|a| a.marcas.get(i).cloned().map(|m| (m, a.normal * 0.75))) else { return };
    if let Some(t) = pregunta(v, "Marcador", &format!("Nombre para la página {}:", m.pagina + 1), &m.nombre, false, false, k) {
        con(|a| {
            a.cambia_marcas(|v| {
                if let Some(x) = v.iter_mut().find(|x| x.pagina == m.pagina) {
                    x.nombre = t.trim().into();
                }
            })
        });
    }
}
pub fn abre_barra(v: H) {
    let Some(Some((k, noche, ini))) = con(|a| {
        let w = a.vista.as_ref()?;
        // lo seleccionado, si es poca cosa, es lo que se busca
        let s = w.seleccion().filter(|(a, b)| a.0 == b.0 && b.1.saturating_sub(a.1) < 80).map(|(a, b)| w.libro.escrito(a, b, TOPE_TEXTO, || true));
        Some((a.normal * 0.75, a.ajustes.noche, s.unwrap_or_default().replace('\n', " ")))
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
/// Va a donde lleva un enlace o un renglón del índice.
pub fn sigue(v: H, d: &Destino) {
    match d {
        Destino::Aqui(s) => {
            con(|a| a.mueve(|v| v.sigue(s)));
        }
        // el motor solo deja pasar páginas de internet y correo
        Destino::Fuera(u) => unsafe {
            ShellExecuteW(v, ancho("open").as_ptr(), ancho(u).as_ptr(), null(), null(), 1);
        },
    }
}
pub fn va_a_entrada(v: H, i: usize) {
    let d = con(|a| a.vista.as_ref().and_then(|v| v.indice()?.get(i)?.destino.clone()));
    if let Some(Some(d)) = d {
        sigue(v, &d);
    }
}
/// Ha llegado un `COLOCA`.
pub fn coloca() {
    campos::coloca();
    tinta::coloca();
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
            clave: String::new(),
            lienzo: None,
            normal,
            falta: 0.0,
            empuje: 0.0,
            pasada: Instant::now(),
            arrastra: None,
            coge: false,
            doble: None,
            recientes: Recientes::lee(),
            ajustes: Ajustes::lee(),
            apuntes: Apuntes::lee(),
            marcas: vec![],
            dicho: None,
            panel: Panel::nuevo(),
            inicio: Inicio::default(),
            pulsado: None,
            seguido: None,
            encima: None,
            pista: false,
            apuntado: (Instant::now(), 0),
            con_portada: true,
            antes: None,
            abriendo: false,
            pellizco: 0.0,
            anotar: Anotar::default(),
            nota: None,
            al_abrir: None,
        };
        app.lee_pinceles();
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
        p.x -= self.izq();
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
    /// Lo que ocupa el panel del índice, por la izquierda.
    pub fn izq(&self) -> i32 {
        if !self.panel.abierto {
            return 0;
        }
        let mut r = RECT::default();
        unsafe { GetClientRect(self.v, &mut r) };
        Panel::ancho(self.normal * 0.75, r.x1)
    }
    /// Lo que queda para el documento: ancho y alto.
    fn hueco(&self) -> (i32, i32) {
        let mut r = RECT::default();
        unsafe { GetClientRect(self.v, &mut r) };
        ((r.x1 - self.izq()).max(1), r.y1.max(1))
    }
    fn ruta_abierta(&self) -> Option<PathBuf> {
        self.vista.as_ref().map(|_| self.ruta.clone())
    }
    /// Lo dice un momento encima del documento.
    pub fn dice(&mut self, t: &str) {
        self.dicho = Some(t.into());
        unsafe { SetTimer(self.v, RELOJ_AVISO, 2500, null()) };
        self.repinta();
    }
    pub fn calla(&mut self) {
        self.dicho = None;
        unsafe { KillTimer(self.v, RELOJ_AVISO) };
        self.repinta();
    }
    pub fn hoja(&self) -> Hoja {
        Hoja::TODAS[self.ajustes.hoja]
    }
    /// Abre el panel por esa hoja, o lo cierra si ya la enseñaba.
    pub fn alterna_panel(&mut self, h: Hoja) {
        self.ajustes.indice = !(self.panel.abierto && self.hoja() == h);
        self.ajustes.hoja = h as usize;
        self.ajustes.guarda();
        self.al_dia();
    }
    /// Cambia cómo se reparten las páginas, aquí y en lo que se abra luego.
    pub fn reparte(&mut self, f: impl FnOnce(&mut Ajustes)) {
        f(&mut self.ajustes);
        self.ajustes.guarda();
        self.falta = 0.0;
        let (r, u) = (self.reparto(), self.ajustes.de_una);
        self.mueve(|v| {
            v.reparte(r);
            v.pon_de_una(u);
        });
    }
    fn reparto(&self) -> Reparto {
        Reparto { doble: self.ajustes.doble, portada: self.ajustes.portada }
    }
    /// Cambia cómo se ve este documento, y lo apunta.
    pub fn mira(&mut self, f: impl FnOnce(&mut Vista)) {
        self.mueve(f);
        if let Some((g, r)) = self.vista.as_ref().map(|v| (v.giro(), v.recorta())) {
            let ruta = self.ruta.clone();
            self.apuntes.cambia(&ruta, |a| (a.giro, a.recorta) = (g, r));
        }
    }
    fn cambia_marcas(&mut self, f: impl FnOnce(&mut Vec<Marca>)) {
        let ruta = self.ruta.clone();
        if self.vista.is_some() {
            self.apuntes.cambia(&ruta, |a| f(&mut a.marcas));
            self.lee_marcas();
            self.al_dia();
        }
    }
    fn lee_marcas(&mut self) {
        if let Some(v) = &mut self.vista {
            let n = v.paginas();
            self.marcas = self.apuntes.mira(&self.ruta).marcas.into_iter().filter(|m| m.pagina < n).collect();
            v.marcadas = self.marcas.iter().map(|m| m.pagina).collect();
        }
    }
    /// Marca la página que se lee o, si ya lo está, la deja como estaba.
    pub fn marca(&mut self) {
        let Some(v) = &self.vista else { return };
        let (p, juntas) = (v.pagina(), v.juntas());
        let nombre = v.entrada_actual().and_then(|i| v.indice()?.get(i)).map_or(String::new(), |e| e.titulo.trim().to_string());
        let quita = self.marcas.iter().find(|m| juntas.contains(&m.pagina)).map(|m| m.pagina);
        self.cambia_marcas(|m| match quita {
            Some(q) => m.retain(|m| m.pagina != q),
            None => m.push(Marca { pagina: p, nombre }),
        });
        self.dice(&match quita {
            Some(q) => format!("Página {}: marcador quitado", q + 1),
            None => format!("Página {} marcada", p + 1),
        });
    }
    /// Lo que se ve en el panel: las fichas `r`, para que quepan en `w`×`h`, y las páginas que se están leyendo.
    pub fn fichas(&self, h: Hoja, r: std::ops::Range<usize>, w: usize, alto: usize) -> Option<(Vec<Ficha>, std::ops::Range<usize>)> {
        let v = self.vista.as_ref()?;
        let marca = |p: usize| self.marcas.iter().find(|m| m.pagina == p).cloned();
        let paginas: Vec<usize> = if h == Hoja::Marcadores { self.marcas.get(r)?.iter().map(|m| m.pagina).collect() } else { r.collect() };
        let f = v.miniaturas(paginas.into_iter(), w, alto).into_iter();
        Some((f.map(|(pagina, medidas, dibujo)| Ficha { pagina, medidas, dibujo, marca: marca(pagina) }).collect(), v.juntas()))
    }
    /// Pone el panel si se quiere, hay qué enseñar en él y no se está a pantalla completa; si no, lo quita.
    pub fn pon_panel(&mut self) {
        let quiere = self.ajustes.indice && self.antes.is_none();
        let hay = self.vista.as_ref().and_then(|v| v.indice()).filter(|i| !i.is_empty());
        let (hoja, k, hay_indice) = (self.hoja(), self.normal * 0.75, hay.is_some());
        self.panel.arbol = false;
        if let (true, Hoja::Indice, Some(i)) = (quiere, hoja, hay) {
            self.panel.llena(self.v, i);
            self.panel.viste(k, self.ajustes.noche);
            self.panel.arbol = true;
        }
        self.panel.abierto = self.panel.arbol || quiere && hoja != Hoja::Indice && self.vista.is_some();
        let (w, h) = self.hueco();
        // una raya lo separa del documento
        let izq = self.izq() - 1;
        lateral::coloca(self.v, izq, h, self.panel.abierto, hoja, hay_indice, k, self.ajustes.noche);
        self.panel.coloca(izq, lateral::alto(k), h);
        if let Some(v) = &mut self.vista {
            v.medida(w as usize, h as usize);
        }
    }
    /// Apunta por dónde se va.
    pub fn guarda(&mut self) {
        if let Some(v) = &self.vista {
            let (pagina, parte) = v.marca();
            self.apuntado = (Instant::now(), v.pagina());
            self.recientes.apunta(Uno { ruta: self.ruta.clone(), pagina, parte, leyendo: v.pagina(), paginas: v.paginas() });
        }
    }
    pub fn olvida(&mut self, r: &Path) {
        self.recientes.olvida(r);
        inicio::olvida_portada(r);
        self.inicio.olvida();
        self.pon_recientes();
        self.repinta();
    }
    /// Hace la portada cuando ya no queda nada que dibujar.
    pub fn haz_portada(&mut self) {
        let Some(v) = self.vista.as_ref().filter(|v| !self.con_portada && !v.ocupada()) else { return };
        self.con_portada = true;
        let (l, r) = (v.libro.clone(), self.ruta.clone());
        std::thread::spawn(move || inicio::guarda_portada(&l, &r));
    }
    /// El ratón está en (x, y) del documento: qué hay debajo.
    pub fn apunta_a(&mut self, p: Option<(i32, i32)>) {
        let e = match (&self.vista, p) {
            (Some(v), Some((x, y))) if !self.coge && self.arrastra.is_none() => v.enlace(x as f64, y as f64),
            _ => None,
        };
        // lo que dice la nota, sin tener que abrirla
        let nota = match (&self.vista, p) {
            (Some(v), Some((x, y))) if !self.coge && self.arrastra.is_none() && self.anotar.gesto == Gesto::Nada => v.nota_en(x as f64, y as f64).map(|n| n.1),
            _ => None,
        };
        let nota = nota.map(|n| [n.autor.trim(), n.texto.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(": ").replace('\n', " ")).filter(|t| !t.is_empty());
        let f = match p {
            Some((x, y)) if self.vista.is_none() && !self.abriendo => self.inicio.en(&self.recientes, self.normal * 0.75, self.hueco().0, x, y),
            _ => None,
        };
        if e != self.encima || f != self.inicio.encima || nota != self.nota {
            self.nota = nota;
            self.encima = e;
            self.inicio.encima = f;
            let mut t = TRACKMOUSEEVENT { tam: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, que: 2, v: self.v, ms: 0 };
            unsafe { TrackMouseEvent(&mut t) };
            self.repinta();
        }
    }
    /// Lo que se dice encima del documento, y si va al lado de la barra.
    fn aviso(&self) -> Option<(String, bool)> {
        let v = self.vista.as_ref()?;
        if self.pista {
            let p = format!("Página {} de {}", v.pagina() + 1, v.paginas());
            let t = v.entrada_actual().and_then(|i| v.indice()?.get(i)).map_or("", |e| &e.titulo);
            return Some((if t.is_empty() { p } else { format!("{p}  ·  {t}") }, true));
        }
        if let Some(t) = &self.dicho {
            return Some((t.clone(), false));
        }
        if let Some((i, n)) = *imprime::VA.lock().unwrap() {
            return Some((format!("Imprimiendo la página {} de {n}. Esc para cancelar", i.max(1)), false));
        }
        if let Some(n) = &self.nota {
            return Some((n.clone(), false));
        }
        match self.encima.as_ref()? {
            Destino::Fuera(u) => Some((u.clone(), false)),
            Destino::Aqui(s) => Some((format!("Ir a la página {}", s.pagina + 1), false)),
        }
    }
    fn pon(&mut self, ruta: PathBuf, l: Libro, clave: String) {
        let con_clave = !clave.is_empty();
        self.cierra();
        let v = self.v as usize;
        let mut vista = Vista::nueva(Arc::new(l), self.normal, TOPE, Arc::new(move || unsafe {
            PostMessageW(v as H, HAY_TESELA, 0, 0);
        }));
        vista.noche = self.ajustes.noche;
        let (w, h) = self.hueco();
        vista.medida(w as usize, h as usize);
        let a = self.apuntes.mira(&ruta);
        vista.reparte(self.reparto());
        vista.pon_de_una(self.ajustes.de_una);
        vista.gira(a.giro);
        vista.pon_recorte(a.recorta);
        let (p, f) = self.recientes.donde(&ruta).unwrap_or((0, 0.0));
        vista.ve_a_punto(p.min(vista.paginas() - 1), f);
        self.vista = Some(vista);
        self.ruta = ruta;
        self.clave = clave;
        self.lee_marcas();
        // lo que se guarda con contraseña no se deja a la vista
        self.con_portada = con_clave;
        if con_clave {
            inicio::olvida_portada(&self.ruta);
        }
        self.guarda();
        self.pon_recientes();
        self.al_dia();
        if let Some(t) = self.al_abrir.take().or_else(|| self.vista.as_ref().filter(|v| v.libro.firmado()).map(|_| "Este documento está firmado: mira sus firmas en el menú Firmar".into())) {
            self.dice(&t);
        }
    }
    /// Prepara otro fichero para abrirlo por donde se va en este, con sus marcas. Da la contraseña.
    pub fn hereda(&mut self, otra: &Path) -> String {
        self.guarda();
        if let Some((p, f)) = self.recientes.donde(&self.ruta) {
            let v = self.vista.as_ref().map_or((0, 0), |v| (v.pagina(), v.paginas()));
            self.recientes.apunta(Uno { ruta: otra.into(), pagina: p, parte: f, leyendo: v.0, paginas: v.1 });
        }
        let a = self.apuntes.mira(&self.ruta);
        self.apuntes.cambia(otra, |b| *b = a);
        self.clave.clone()
    }
    pub fn cierra(&mut self) {
        self.guarda();
        self.vista = None;
        self.clave.clear();
        self.anotar.otro();
        self.nota = None;
        self.marcas.clear();
        self.encima = None;
        self.pulsado = None;
        self.pista = false;
        self.panel.vacia();
        self.inicio.olvida();
        self.falta = 0.0;
        self.al_dia();
    }
    fn pon_recientes(&mut self) {
        unsafe {
            while GetMenuItemCount(self.menu_rec) > 0 {
                RemoveMenu(self.menu_rec, 0, 0x400);
            }
            for (i, u) in self.recientes.v.iter().take(10).enumerate() {
                AppendMenuW(self.menu_rec, 0, RECIENTE + i, ancho(&nombre(&u.ruta).replace('&', "&&")).as_ptr());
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
        let (mut atras, mut adelante, mut indice) = (false, false, false);
        let (mut recorta, mut marcada) = (false, false);
        self.pon_panel();
        if let Some(v) = &self.vista {
            let (y, ve, h) = v.barra();
            // con documentos larguísimos no caben los píxeles en 32 bits
            let k = (1e9 / h.max(1.0)).min(1.0);
            s.max = (h * k) as i32;
            s.pagina = (ve * k) as u32 + 1;
            s.pos = (y * k) as i32;
            let j = v.juntas();
            let p = if j.len() > 1 { format!("{}-{}", j.start + 1, j.end) } else { (v.pagina() + 1).to_string() };
            t = format!("{}{} — {p} / {} — {:.0} % — Folium", if v.libro.sin_guardar() { "● " } else { "" }, nombre(&self.ruta), v.paginas(), 100.0 * v.escala() / v.normal);
            marca = match v.ajuste() {
                Ajuste::Ancho => ANCHO,
                Ajuste::Pagina => PAGINA,
                Ajuste::Libre => 0,
            };
            (atras, adelante) = (v.hay_atras(), v.hay_adelante());
            indice = v.indice().is_some_and(|i| !i.is_empty());
            (recorta, marcada) = (v.recorta(), self.marcas.iter().any(|m| j.contains(&m.pagina)));
            if self.panel.abierto {
                lateral::al_dia(if self.hoja() == Hoja::Marcadores { self.marcas.len() } else { v.paginas() }, v.pagina());
                let e = v.entrada_actual();
                self.panel.marca(e);
            }
            // de vez en cuando, por si el ordenador se apaga de golpe
            if v.pagina() != self.apuntado.1 && self.apuntado.0.elapsed() > Duration::from_secs(20) {
                self.guarda();
            }
        }
        unsafe {
            // a pantalla completa no hay barra, y tocarla la volvería a sacar
            if self.antes.is_none() {
                SetScrollInfo(self.v, 1, &s, 1);
            }
            SetWindowTextW(self.v, ancho(&t).as_ptr());
            let (a, hoja) = (&self.ajustes, |h| self.panel.abierto && self.hoja() == h);
            for (id, si) in [
                (ANCHO, marca == ANCHO),
                (PAGINA, marca == PAGINA),
                (NOCHE, a.noche),
                (INDICE, hoja(Hoja::Indice)),
                (MINIATURAS, hoja(Hoja::Paginas)),
                (MARCADORES, hoja(Hoja::Marcadores)),
                (DE_UNA, a.de_una),
                (DOBLE, a.doble),
                (PORTADA, a.portada),
                (RECORTAR, recorta),
                (MARCAR, marcada),
                (LAPIZ, self.anotar.util == Util::Lapiz),
                (ROTULADOR, self.anotar.util == Util::Rotulador),
                (GOMA, self.anotar.util == Util::Goma),
            ] {
                CheckMenuItem(self.menu, id as u32, if si { 8 } else { 0 });
            }
            let hay = self.vista.is_some();
            let cambios = self.vista.as_ref().map(|v| (v.libro.sin_guardar(), v.libro.doc().puede_deshacer(), v.libro.doc().puede_rehacer(), v.seleccion().is_some())).unwrap_or_default();
            let solo = [IMPRIMIR, COPIAR_FICHERO, ENSENAR, COPIAR_PAGINA, MINIATURAS, MARCADORES, GIRAR, GIRAR_ATRAS, RECORTAR, MARCAR, GUARDAR_COMO, ANOTAR, NOTA, LAPIZ, ROTULADOR, GOMA, FIRMA_MANO, FIRMAR, VER_FIRMAS].map(|i| (i, hay));
            let solo = solo.into_iter().chain([(GUARDAR, cambios.0), (DESHACER, cambios.1), (REHACER, cambios.2), (RESALTAR, cambios.3), (SUBRAYAR, cambios.3), (TACHAR, cambios.3)]);
            for (id, si) in [(ATRAS, atras), (ADELANTE, adelante), (INDICE, indice), (PORTADA, a.doble)].into_iter().chain(solo) {
                EnableMenuItem(self.menu, id as u32, if si { 0 } else { 1 });
            }
        }
        self.cuenta();
        self.repinta();
        // después de salir de aquí: los recuadros preguntan dónde van
        unsafe { PostMessageW(self.v, COLOCA, 0, 0) };
    }
    pub fn mueve(&mut self, f: impl FnOnce(&mut Vista)) {
        if let Some(v) = &mut self.vista {
            f(v);
            self.al_dia();
            // el enlace que había debajo del ratón puede haberse ido
            if self.encima.is_some() {
                let mut p = POINT::default();
                unsafe {
                    GetCursorPos(&mut p);
                    ScreenToClient(self.v, &mut p);
                }
                self.apunta_a(Some((p.x - self.izq(), p.y)));
            }
        }
    }
    /// Desplaza con suavidad.
    pub fn rueda(&mut self, dy: f64) {
        if self.vista.as_ref().is_some_and(|v| v.al_borde(dy > 0.0)) {
            self.empuja(dy);
            return;
        }
        self.empuje = 0.0;
        self.falta += dy;
        unsafe { SetTimer(self.v, RELOJ_RUEDA, 8, null()) };
    }
    /// Página a página, seguir empujando donde ya no queda nada pasa a la otra. Con tiento: un panel táctil avisa muchas veces por
    /// segundo, y sigue un rato él solo.
    fn empuja(&mut self, dy: f64) {
        self.falta = 0.0;
        let (poco, desde) = (dy.abs() < 30.0 * self.normal, self.pasada.elapsed());
        if desde < Duration::from_millis(if poco { 350 } else { 100 }) {
            return;
        }
        if self.empuje * dy < 0.0 {
            self.empuje = 0.0;
        }
        self.empuje += dy;
        if self.empuje.abs() >= 40.0 * self.normal {
            self.empuje = 0.0;
            self.pasada = Instant::now();
            self.mueve(|v| {
                if v.pasa(dy > 0.0) && dy < 0.0 {
                    v.al_final();
                }
            });
        }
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
        let (w, h) = self.hueco();
        self.mueve(|v| v.amplia(k, w as f64 / 2.0, h as f64 / 2.0));
    }
    pub fn pinta(&mut self, dc: H) {
        let (izq, k, noche) = (self.izq(), self.normal * 0.75, self.ajustes.noche);
        let aviso = self.aviso();
        let (w, h) = self.hueco();
        let mut r = RECT { x0: 0, y0: 0, x1: w, y1: h };
        let (w, h) = (w as usize, h as usize);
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
                l.px().fill(if noche { 0x17181A } else { 0xF3F3F5 });
                if self.abriendo {
                    texto = "Abriendo…";
                } else if self.recientes.v.is_empty() {
                    texto = "Arrastra aquí un PDF o ábrelo con Ctrl+O";
                } else {
                    let dc = l.dc;
                    self.inicio.pinta(dc, l.px(), (w, h), &self.recientes, k, noche);
                }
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
            if let Some((t, en_la_barra)) = aviso {
                let (w, h, a) = (w as i32, h as i32, (28.0 * k) as i32);
                if en_la_barra {
                    // a la altura de lo que se arrastra
                    let (y, ve, todo) = self.vista.as_ref().map_or((0.0, 0.0, 1.0), |v| v.barra());
                    let y = (y / (todo - ve).max(1.0)).clamp(0.0, 1.0) * (h - a) as f64;
                    inicio::letrero(l.dc, &t, (w - a / 3, y as i32), true, w * 2 / 3, k, noche);
                } else {
                    inicio::letrero(l.dc, &t, (0, h - a), false, w * 9 / 10, k, noche);
                }
            }
            if izq > 0 {
                let p = CreateSolidBrush(if noche { 0x3A3634 } else { 0xD0CCC8 });
                FillRect(dc, &RECT { x0: izq - 1, y0: 0, x1: izq, y1: h as i32 }, p);
                DeleteObject(p);
            }
            BitBlt(dc, izq, 0, w as i32, h as i32, l.dc, 0, 0, 0x00CC0020);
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
    con(|a| {
        a.al_dia();
        if a.antes.is_some() {
            a.dice("Pulsa Esc o F11 para salir de la pantalla completa");
        } else {
            a.calla();
        }
    });
}
