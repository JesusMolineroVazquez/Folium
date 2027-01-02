//! Lo que se hace sobre el documento: marcar, dibujar, notas, campos, firmar a mano, y guardarlo.
use crate::api::*;
use crate::app::*;
use crate::ordenes::elige_de;
use crate::pregunta::{pregunta, pregunta_larga};
use crate::{campos, certificado, mano, recientes, tinta};
use folium_core::anota::{self, Clase, Estilo, Punto};
use folium_core::formulario::{Campo, Tipo, Valor};
use folium_visor::guardar::Pega;
use folium_visor::vista::Vista;
use std::fs::File;
use std::path::PathBuf;

/// Lo que se hace con el ratón.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Util {
    /// Leer y seleccionar.
    #[default]
    Nada,
    Lapiz,
    Rotulador,
    Goma,
    Nota,
    /// El siguiente clic pone la firma hecha a mano.
    Mano,
    /// El siguiente clic dice dónde se ve la firma con certificado.
    Certificado,
}

/// Lo que se está haciendo con el botón apretado.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Gesto {
    #[default]
    Nada,
    Traza,
    Borra,
    /// Se ha pulsado en algo que se puede mover: dónde, y si ya se está moviendo.
    Coge { pagina: usize, id: u64, caja: [f32; 4], x: i32, y: i32, esquina: bool, va: bool },
    Campo { pagina: usize, id: u32, x: i32, y: i32 },
}

/// Lo que hay elegido para anotar en este documento y en todos.
#[derive(Default)]
pub struct Anotar {
    pub util: Util,
    pub gesto: Gesto,
    /// La anotación que tiene el marco puesto.
    pub elegida: Option<(usize, u64)>,
    /// Ya se ha avisado de que está firmado, y se quiere cambiar igual.
    avisado: bool,
    /// De qué color y cómo de grueso va cada cosa: el lápiz y el rotulador, que también es el de resaltar.
    pub color: [usize; 2],
    pub grueso: [usize; 2],
}
/// Los colores del lápiz y los del rotulador.
pub const COLORES: [[[u8; 3]; 5]; 2] = [
    [[0x20, 0x20, 0x20], [0x1F, 0x4F, 0xC8], [0xD0, 0x20, 0x20], [0x12, 0x80, 0x3C], [0xE0, 0x70, 0x00]],
    [[0xFF, 0xE0, 0x3D], [0x9B, 0xE8, 0x7A], [0x8F, 0xD3, 0xFF], [0xFF, 0xA8, 0xD2], [0xFF, 0xBE, 0x66]],
];
pub const GRUESOS: [[f32; 3]; 2] = [[1.2, 2.4, 5.0], [8.0, 14.0, 22.0]];

impl Anotar {
    pub fn estilo(&self, cual: usize) -> Estilo {
        Estilo { color: COLORES[cual][self.color[cual]], grosor: GRUESOS[cual][self.grueso[cual]], rotulador: cual == 1, autor: String::new() }
    }
    /// El lápiz o el rotulador: de cuál son los colores que se enseñan.
    pub fn cual(&self) -> usize {
        (self.util != Util::Lapiz) as usize
    }
    /// Para otro documento: lo elegido se queda, lo demás no.
    pub fn otro(&mut self) {
        *self = Anotar { color: self.color, grueso: self.grueso, ..Default::default() };
    }
}

fn k() -> f64 {
    con(|a| a.normal * 0.75).unwrap_or(1.0)
}
pub fn sin_guardar() -> bool {
    con(|a| a.vista.as_ref().is_some_and(|v| v.libro.sin_guardar())) == Some(true)
}

/// Si el documento está firmado, pregunta antes del primer cambio. Falso si no se quiere seguir, o si no hay documento.
pub fn se_puede(v: H) -> bool {
    let Some(Some((avisado, l))) = con(|a| a.vista.as_ref().map(|v| (a.anotar.avisado, v.libro.clone()))) else { return false };
    if !avisado && l.firmado() {
        let t = if l.permiso() == Some(1) {
            "Quien firmó este documento no dejó que se cambiara nada. Si lo cambias, su firma dejará de valer.\n\n¿Quieres cambiarlo de todas formas?"
        } else {
            "Este documento está firmado. Si lo cambias, la firma seguirá ahí, pero otros programas dirán que se ha cambiado después de firmarlo.\n\n¿Quieres cambiarlo de todas formas?"
        };
        if !dudas(v, t) {
            return false;
        }
    }
    con(|a| a.anotar.avisado = true);
    true
}
/// Una pregunta de sí o no, con el no por delante.
pub fn dudas(v: H, t: &str) -> bool {
    unsafe { MessageBoxW(v, ancho(t).as_ptr(), ancho("Folium").as_ptr(), 0x134) == 6 }
}

/// Cambia lo que se hace con el ratón; lo que ya estaba puesto, se quita.
pub fn usa(v: H, u: Util) {
    campos::acaba(true);
    let u = if con(|a| a.anotar.util == u) == Some(true) { Util::Nada } else { u };
    if u != Util::Nada && !se_puede(v) {
        return;
    }
    if u == Util::Mano && mano::guardada().is_none() && !nueva_mano(v) {
        return;
    }
    con(|a| {
        a.anotar.util = u;
        a.anotar.elegida = None;
        if let Some(w) = &mut a.vista {
            w.marco = None;
            w.deja_trazo();
        }
        match u {
            Util::Mano => a.dice("Haz clic donde quieras poner la firma"),
            Util::Certificado => a.dice("Haz clic donde quieras que se vea la firma. Esc para dejarlo"),
            Util::Nota => a.dice("Haz clic donde quieras poner la nota"),
            _ => a.repinta(),
        }
    });
    if matches!(u, Util::Lapiz | Util::Rotulador | Util::Goma) {
        tinta::abre(v);
    }
    tinta::al_dia();
}
/// Enseña la barra de dibujar, o la quita.
pub fn alterna_barra(v: H) {
    if tinta::abierta() {
        deja(v);
    } else if con(|a| a.vista.is_some()) == Some(true) {
        usa(v, Util::Lapiz);
    }
}
/// Vuelve a leer y quita la barra.
pub fn deja(v: H) {
    con(|a| {
        a.anotar.util = Util::Nada;
        a.repinta();
    });
    tinta::esconde();
    unsafe { SetFocus(v) };
}
pub fn color(i: usize) {
    con(|a| {
        let c = a.anotar.cual();
        a.anotar.color[c] = i;
        a.guarda_pinceles();
    });
    tinta::al_dia();
}
pub fn grueso(i: usize) {
    con(|a| {
        let c = a.anotar.cual();
        a.anotar.grueso[c] = i;
        a.guarda_pinceles();
    });
    tinta::al_dia();
}

/// Resalta, subraya o tacha lo seleccionado.
pub fn marca(v: H, clase: Clase) {
    if con(|a| a.vista.as_ref().is_some_and(|v| v.seleccion().is_some())) != Some(true) {
        con(|a| a.dice("Selecciona antes el texto"));
        return;
    }
    if !se_puede(v) {
        return;
    }
    con(|a| {
        // subrayado y tachado, del color del lápiz: los del rotulador casi no se ven en una raya fina
        let e = a.anotar.estilo(if clase == Clase::Resaltado { 1 } else { 0 });
        let mut bien = false;
        a.mueve(|v| bien = v.marca_seleccion(clase, &e));
        if !bien {
            a.dice("Aquí no se puede marcar");
        }
    });
    tinta::al_dia();
}
pub fn deshace(v: H, atras: bool) {
    campos::acaba(true);
    if atras || se_puede(v) {
        con(|a| {
            a.anotar.elegida = None;
            let mut bien = false;
            a.mueve(|v| bien = v.deshace(atras));
            if !bien {
                a.dice(if atras { "No hay nada que deshacer" } else { "No hay nada que rehacer" });
            }
        });
    }
    tinta::al_dia();
}
/// Quita la anotación que tiene el marco.
pub fn quita_elegida(v: H) {
    if let Some(Some((i, id))) = con(|a| a.anotar.elegida) {
        quita(v, i, id);
    }
}
pub fn quita(v: H, i: usize, id: u64) {
    if !se_puede(v) {
        return;
    }
    con(|a| {
        a.anotar.elegida = None;
        let mut bien = false;
        a.mueve(|v| {
            v.marco = None;
            bien = v.cambia(|d| anota::quita(d, i, id)).is_some();
        });
        if !bien {
            a.dice("No se ha podido quitar");
        }
    });
    tinta::al_dia();
}
/// Enseña lo que dice una nota, para cambiarlo.
pub fn abre_nota(v: H, i: usize, id: u64) {
    let Some(Some(n)) = con(|a| a.vista.as_ref().and_then(|v| v.nota(i, id))) else { return };
    let titulo = if n.autor.trim().is_empty() { "Nota".to_string() } else { format!("Nota de {}", n.autor.trim()) };
    let Some(t) = pregunta_larga(v, &titulo, "", &n.texto, k()) else { return };
    if t != n.texto && se_puede(v) {
        con(|a| {
            let mut bien = false;
            a.mueve(|v| bien = v.cambia(|d| anota::escribe(d, i, id, &t)).is_some());
            if !bien {
                a.dice("Esta nota no se puede cambiar");
            }
        });
    }
}

// ---- con el ratón ----

/// Se ha apretado el botón en (x, y) del documento. Verdadero si no era para leer ni para seleccionar.
pub fn aprieta(x: i32, y: i32) -> bool {
    con(|a| {
        let util = a.anotar.util;
        let (fx, fy) = (x as f64, y as f64);
        let trazo = a.anotar.estilo(a.anotar.cual());
        let Some(v) = &mut a.vista else { return false };
        let g = match util {
            Util::Lapiz | Util::Rotulador if v.empieza_trazo(fx, fy, &trazo) => Gesto::Traza,
            Util::Goma => {
                v.borra_en(fx, fy);
                Gesto::Borra
            }
            Util::Nota | Util::Mano | Util::Certificado => return true,
            Util::Nada => {
                if let (Some(esquina), Some((i, id)), Some((_, caja))) = (v.marco_en(fx, fy), a.anotar.elegida, v.marco) {
                    Gesto::Coge { pagina: i, id, caja, x, y, esquina, va: false }
                } else {
                    v.marco = None;
                    a.anotar.elegida = None;
                    if let Some((i, n)) = v.nota_en(fx, fy).filter(|n| matches!(n.1.clase, Clase::Nota | Clase::Dibujo | Clase::Firma) && !n.1.fija) {
                        Gesto::Coge { pagina: i, id: n.id, caja: n.caja, x, y, esquina: false, va: false }
                    } else if let Some((i, c)) = v.campo_en(fx, fy) {
                        Gesto::Campo { pagina: i, id: c.id, x, y }
                    } else {
                        a.repinta();
                        return false;
                    }
                }
            }
            _ => return false,
        };
        a.anotar.gesto = g;
        a.repinta();
        true
    }) == Some(true)
}
/// El ratón se mueve con el botón apretado.
pub fn arrastra(x: i32, y: i32) -> bool {
    con(|a| {
        let tope = 4.0 * a.normal * 0.75;
        let Some(v) = &mut a.vista else { return false };
        match &mut a.anotar.gesto {
            Gesto::Nada => return false,
            Gesto::Campo { .. } => return true,
            Gesto::Traza => v.sigue_trazo(x as f64, y as f64),
            Gesto::Borra => {
                v.borra_en(x as f64, y as f64);
            }
            Gesto::Coge { pagina, caja, x: x0, y: y0, esquina, va, .. } => {
                if !*va && ((x - *x0).abs() + (y - *y0).abs()) as f64 <= tope {
                    return true;
                }
                *va = true;
                v.marco = Some((*pagina, movida(v, *pagina, *caja, ((x - *x0) as f64, (y - *y0) as f64), *esquina)));
            }
        }
        a.repinta();
        true
    }) == Some(true)
}
/// Dónde queda un cuadro al llevarlo, o al tirar de su esquina sin deformarlo.
fn movida(v: &Vista, i: usize, caja: [f32; 4], d: (f64, f64), esquina: bool) -> [f32; 4] {
    let mut c = v.en_ventana(i, caja);
    let (w, h) = (c[2] - c[0], c[3] - c[1]);
    if esquina {
        let k = ((w + d.0) / w.max(1.0)).max((h + d.1) / h.max(1.0)).max(12.0 / w.min(h).max(1.0));
        (c[2], c[3]) = (c[0] + w * k, c[1] + h * k);
        v.en_pagina(i, c)
    } else {
        c = [c[0] + d.0, c[1] + d.1, c[2] + d.0, c[3] + d.1];
        // entera dentro de la página
        let m = v.libro.medidas(i);
        let p = v.en_ventana(i, [0.0, 0.0, m.0 as f32, m.1 as f32]);
        let (dx, dy) = ((p[0] - c[0]).max(0.0) + (p[2] - c[2]).min(0.0), (p[1] - c[1]).max(0.0) + (p[3] - c[3]).min(0.0));
        v.en_pagina(i, [c[0] + dx, c[1] + dy, c[2] + dx, c[3] + dy])
    }
}
/// Se ha soltado el botón.
pub fn suelta(v: H, x: i32, y: i32) -> bool {
    let Some((g, util)) = con(|a| (std::mem::take(&mut a.anotar.gesto), a.anotar.util)) else { return false };
    match g {
        Gesto::Traza => {
            con(|a| {
                let bien = a.vista.as_mut().is_some_and(|v| v.acaba_trazo());
                if !bien {
                    a.dice("En esta página no se puede dibujar");
                }
                a.al_dia();
            });
        }
        Gesto::Borra => {
            con(|a| a.al_dia());
        }
        Gesto::Coge { pagina, id, va, .. } => {
            let marco = con(|a| a.vista.as_ref().and_then(|v| v.marco)).flatten();
            if let (true, Some((_, caja))) = (va, marco) {
                let si = se_puede(v);
                con(|a| {
                    let mut nueva = None;
                    a.mueve(|v| {
                        if si {
                            nueva = v.cambia(|d| anota::coloca(d, pagina, id, caja));
                        }
                        v.marco = None;
                    });
                    a.elige(pagina, nueva.unwrap_or(id));
                });
            } else if con(|a| a.vista.as_ref().and_then(|v| v.nota(pagina, id)).map(|n| n.clase)) == Some(Some(Clase::Nota)) {
                abre_nota(v, pagina, id);
            } else {
                con(|a| a.elige(pagina, id));
            }
        }
        Gesto::Campo { pagina, id, x: x0, y: y0 } => {
            if (x - x0).abs() + (y - y0).abs() < 8 {
                toca_campo(v, pagina, id, x, y);
            }
        }
        Gesto::Nada => match util {
            Util::Nota => pon_nota(v, x, y),
            Util::Mano => pon_mano(v, x, y),
            Util::Certificado => {
                let c = con(|a| {
                    a.anotar.util = Util::Nada;
                    a.vista.as_ref().and_then(|v| v.cuadro_en(x as f64, y as f64, 210.0, 64.0))
                });
                match c.flatten() {
                    Some(c) => certificado::firma(v, Some(c), None),
                    None => {
                        con(|a| {
                            a.anotar.util = Util::Certificado;
                            a.dice("Haz clic dentro de una página");
                        });
                    }
                }
            }
            _ => return false,
        },
    }
    tinta::al_dia();
    true
}
fn pon_nota(v: H, x: i32, y: i32) {
    if con(|a| a.vista.as_ref().is_some_and(|v| v.pagina_en(x as f64, y as f64).is_some())) != Some(true) {
        return;
    }
    con(|a| a.anotar.util = Util::Nada);
    let Some(t) = pregunta_larga(v, "Nota nueva", "", "", k()).filter(|t| !t.trim().is_empty()) else { return };
    con(|a| {
        let e = Estilo { color: COLORES[1][a.anotar.color[1]], ..Default::default() };
        let mut bien = false;
        a.mueve(|v| bien = v.pon_nota(x as f64, y as f64, &t, &e).is_some());
        if !bien {
            a.dice("En esta página no se pueden poner notas");
        }
    });
}
fn pon_mano(v: H, x: i32, y: i32) {
    let Some(m) = mano::guardada() else { return };
    con(|a| {
        // unos cinco centímetros de ancho
        let w = 150.0f32.min(60.0 * m.forma);
        let Some((i, c)) = a.vista.as_ref().and_then(|v| v.cuadro_en(x as f64, y as f64, w, w / m.forma)) else { return };
        let e = m.estilo();
        let mut id = None;
        a.mueve(|v| id = v.cambia(|d| anota::firma(d, i, &m.trazos, c, &e)));
        a.anotar.util = Util::Nada;
        match id {
            Some(id) => {
                a.elige(i, id);
                a.dice("Puedes moverla, o cambiarla de tamaño por la esquina");
            }
            None => a.dice("En esta página no se puede firmar"),
        }
    });
    unsafe { SetFocus(v) };
}
/// Dibuja la firma a mano y la guarda. Falso si se ha dejado.
pub fn nueva_mano(v: H) -> bool {
    mano::dibuja(v, k())
}

// ---- campos ----

fn toca_campo(v: H, i: usize, id: u32, x: i32, y: i32) {
    let Some(Some(c)) = con(|a| a.vista.as_ref().and_then(|v| v.libro.encima(i).campos.iter().find(|c| c.id == id).cloned())) else { return };
    if let Tipo::Firma { firmada } = c.tipo {
        if firmada {
            certificado::ensena(v);
        } else {
            certificado::firma(v, None, Some(id));
        }
        return;
    }
    if !se_puede(v) {
        return;
    }
    abre_campo(v, i, &c, Some((x, y)));
}
/// Pone a rellenar un campo.
pub fn abre_campo(v: H, i: usize, c: &Campo, en: Option<(i32, i32)>) {
    match &c.tipo {
        Tipo::Texto { .. } => {
            con(|a| a.mueve(|v| v.ensena_caja(i, c.caja)));
            campos::abre(v, i, c);
        }
        Tipo::Casilla => {
            rellena(c.id, &Valor::Puesto(!c.puesto));
        }
        Tipo::Redondo { suelta } => {
            if !c.puesto || *suelta {
                rellena(c.id, &Valor::Puesto(!c.puesto));
            }
        }
        Tipo::Lista { opciones, elegidas, varias, libre } => {
            let sitio = con(|a| {
                let c = a.vista.as_ref()?.en_ventana(i, c.caja);
                Some((c[0] as i32 + a.izq(), c[3] as i32))
            });
            let (x, y) = sitio.flatten().or(en).unwrap_or((0, 0));
            const OTRA: usize = 1000;
            let mut m: Vec<(usize, String, bool)> = opciones.iter().take(500).enumerate().map(|(j, o)| (OTRA + 1 + j, o.replace('&', "&&"), elegidas.contains(&j))).collect();
            if *libre {
                m.push((OTRA, "Escribir otra cosa…".into(), !c.valor.is_empty() && elegidas.is_empty()));
            }
            let r = elige_de(v, x, y, &m);
            if r == OTRA {
                if let Some(t) = pregunta(v, &c.nombre, "Escribe lo que quieras poner:", &c.valor, false, false, k()) {
                    rellena(c.id, &Valor::Texto(&t));
                }
            } else if r > OTRA {
                let j = r - OTRA - 1;
                let mut e = if *varias { elegidas.clone() } else { vec![] };
                if *varias && e.contains(&j) {
                    e.retain(|x| *x != j);
                } else {
                    e.push(j);
                    e.sort();
                }
                rellena(c.id, &Valor::Elegidas(&e));
            }
        }
        Tipo::Firma { .. } => {}
    }
}
pub fn rellena(id: u32, v: &Valor) {
    con(|a| {
        let bien = a.vista.as_ref().is_some_and(|w| w.libro.rellena(id, v));
        if !bien {
            a.dice("Este campo no se puede rellenar");
        }
        a.al_dia();
    });
    tinta::al_dia();
}

// ---- guardar ----

/// Guarda en el mismo fichero. Falso si no se ha podido o no se ha querido.
pub fn guarda(v: H) -> bool {
    campos::acaba(true);
    let Some(Some((l, ruta))) = con(|a| a.vista.as_ref().map(|w| (w.libro.clone(), a.ruta.clone()))) else { return false };
    if !l.sin_guardar() {
        con(|a| a.dice("No hay cambios que guardar"));
        return true;
    }
    let r = File::options().read(true).write(true).open(&ruta).map_err(Pega::from).and_then(|mut f| l.guarda(&mut f));
    match r {
        Ok(()) => {
            con(|a| {
                a.dice("Guardado");
                a.al_dia();
            });
            return true;
        }
        Err(Pega::Otro) => avisa(v, "Otro programa ha cambiado este archivo desde que lo abriste. Para no estropearlo, guarda tus cambios en otro.", 0x30),
        Err(Pega::Disco(e)) => avisa(v, &format!("No se puede escribir en «{}». El archivo se queda como estaba; guarda tus cambios en otro.\n\n{e}", ruta.display()), 0x30),
        Err(Pega::Motor) => avisa(v, "No se han podido preparar los cambios. El archivo se queda como estaba.", 0x10),
    }
    guarda_como(v)
}
/// Pregunta dónde, guarda una copia con los cambios y sigue con ella.
pub fn guarda_como(v: H) -> bool {
    campos::acaba(true);
    let Some(Some((l, ruta))) = con(|a| a.vista.as_ref().map(|w| (w.libro.clone(), a.ruta.clone()))) else { return false };
    let Some(otra) = elige_donde(v, &ruta) else { return false };
    if mismo(&otra, &ruta) {
        return guarda(v);
    }
    match l.copia_en(&otra, None) {
        Ok(()) => {
            l.doc().guardado();
            sigue_con(v, otra);
            true
        }
        Err(e) => {
            no_se_guarda(v, &e);
            false
        }
    }
}
pub fn no_se_guarda(v: H, e: &Pega) {
    avisa(v, &format!("No se ha podido guardar.{}", if let Pega::Disco(e) = e { format!("\n\n{e}") } else { String::new() }), 0x10);
}
/// Abre el que se acaba de guardar por donde se iba en este, y con su contraseña.
pub fn sigue_con(v: H, otra: PathBuf) {
    if let Some(clave) = con(|a| a.hereda(&otra)) {
        abre(v, otra, clave);
    }
}
pub fn mismo(a: &std::path::Path, b: &std::path::Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}
/// Dónde guardar, empezando por `ini`.
pub fn elige_donde(v: H, ini: &std::path::Path) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStrExt;
    let mut b: Vec<u16> = ini.as_os_str().encode_wide().collect();
    b.resize(32768, 0);
    let filtro: Vec<u16> = "Documentos PDF (*.pdf)\0*.pdf\0\0".encode_utf16().collect();
    let ext = ancho("pdf");
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.tam = std::mem::size_of::<OPENFILENAMEW>() as u32;
        o.v = v;
        o.filtro = filtro.as_ptr();
        o.fichero = b.as_mut_ptr();
        o.max = b.len() as u32;
        o.ext = ext.as_ptr();
        o.opciones = 0x00080000 | 0x2 | 0x4 | 0x8 | 0x800; // explorador, que pregunte antes de machacar, sin «solo lectura», sin cambiar de carpeta
        if GetSaveFileNameW(&mut o) == 0 {
            return None;
        }
    }
    Some(ruta_de(&b))
}
/// Antes de dejar este documento: si hay cambios, pregunta qué hacer con ellos. Falso si se prefiere seguir con él.
pub fn se_deja(v: H) -> bool {
    campos::acaba(true);
    if !sin_guardar() {
        return true;
    }
    let n = con(|a| nombre(&a.ruta)).unwrap_or_default();
    match unsafe { MessageBoxW(v, ancho(&format!("¿Quieres guardar los cambios de «{n}»?")).as_ptr(), ancho("Folium").as_ptr(), 0x33) } {
        6 => guarda(v) && !sin_guardar(),
        7 => true,
        _ => false,
    }
}

impl App {
    /// Le pone el marco a una anotación.
    fn elige(&mut self, i: usize, id: u64) {
        let Some(v) = &mut self.vista else { return };
        let n = v.nota(i, id).filter(|n| !n.fija && matches!(n.clase, Clase::Dibujo | Clase::Firma));
        v.marco = n.as_ref().map(|n| (i, n.caja));
        self.anotar.elegida = n.map(|_| (i, id));
        self.repinta();
    }
    pub fn lee_pinceles(&mut self) {
        let t = recientes::lee("pinceles.txt");
        let n: Vec<usize> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if let [a, b, c, d] = n[..] {
            (self.anotar.color, self.anotar.grueso) = ([a.min(4), b.min(4)], [c.min(2), d.min(2)]);
        } else {
            (self.anotar.color, self.anotar.grueso) = ([1, 0], [1, 1]);
        }
    }
    fn guarda_pinceles(&self) {
        let a = &self.anotar;
        recientes::escribe("pinceles.txt", &format!("{} {} {} {}\n", a.color[0], a.color[1], a.grueso[0], a.grueso[1]));
    }
}

/// Los trazos de una firma a mano, de 0 a 1.
pub type Trazos = Vec<Vec<Punto>>;
