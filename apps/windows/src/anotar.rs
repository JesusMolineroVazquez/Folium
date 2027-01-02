//! Lo que se hace sobre el documento: marcar, dibujar, notas, campos, firmar a mano, y guardarlo.
use crate::api::*;
use crate::app::*;
use crate::idioma::{di, t};
use crate::orden::*;
use crate::ordenes::elige_de;
use crate::ui::catalogo::Tarea;
use crate::ui::cinta;
use crate::pregunta::{pregunta, pregunta_larga, pregunta_letrero};
use crate::{campos, certificado, mano, recientes};
use folium_core::anota::{self, Clase, Escala, Estilo, Punto, CUERPO, LETRA};
use folium_core::formulario::{Campo, Tipo, Valor};
use folium_visor::encima::ancho_de_mano;
use folium_visor::guardar::Pega;
use folium_visor::vista::{grosor_de_mano, Vista};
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
    /// Lo que se vaya seleccionando se resalta, se subraya o se tacha.
    Marca(Clase),
    Nota,
    /// El siguiente clic dice dónde se escribe.
    Texto,
    /// Una flecha, un recuadro, una nube o una medida.
    Figura(Clase),
    /// Una línea encima de una cota, para decir a qué escala está el plano.
    Escala,
    /// Se arrastra el recuadro donde va la firma hecha a mano.
    Mano,
    /// Y este, el de la firma con certificado.
    Certificado,
}

/// Lo que se está haciendo con el botón apretado.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Gesto {
    #[default]
    Nada,
    Traza,
    Borra,
    /// Una figura: dónde se ha apretado.
    Figura { x: i32, y: i32 },
    /// El recuadro de una firma: dónde se ha apretado.
    Hueco { x: i32, y: i32 },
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
    pub avisado: bool,
    /// De qué color y cómo de grueso va cada cosa: el lápiz, el rotulador, que también es el de resaltar, los textos, y las figuras y
    /// las medidas.
    pub color: [usize; 4],
    pub grueso: [usize; 4],
    /// La escala de lo que se está midiendo.
    escala: Option<Escala>,
    /// Lo que se iba a medir cuando hubo que decir la escala.
    luego: Option<Clase>,
    /// La firma a mano que se va a poner: la guardada, o una hecha solo para ahora.
    mano: Option<mano::Mano>,
}
const TINTAS: [[u8; 3]; 5] = [[0x20, 0x20, 0x20], [0x1F, 0x4F, 0xC8], [0xD0, 0x20, 0x20], [0x12, 0x80, 0x3C], [0xE0, 0x70, 0x00]];
/// Los colores de cada cosa.
pub const COLORES: [[[u8; 3]; 5]; 4] = [TINTAS, [[0xFF, 0xE0, 0x3D], [0x9B, 0xE8, 0x7A], [0x8F, 0xD3, 0xFF], [0xFF, 0xA8, 0xD2], [0xFF, 0xBE, 0x66]], TINTAS, TINTAS];
/// Lo que mide la línea, o la letra en un folio.
pub const GRUESOS: [[f32; 3]; 4] = [[1.2, 2.4, 5.0], [8.0, 14.0, 22.0], [CUERPO * 0.75, CUERPO, CUERPO * 1.5], [1.2, 2.4, 5.0]];
/// La letra de una medida, en la pantalla y sin escalar.
const LETRA_MEDIDA: [f64; 3] = [11.0, 14.0, 20.0];

impl Anotar {
    pub fn estilo(&self, cual: usize) -> Estilo {
        Estilo { color: COLORES[cual][self.color[cual]], grosor: GRUESOS[cual][self.grueso[cual]], rotulador: cual == 1, autor: String::new() }
    }
    /// De qué son los colores que se enseñan.
    pub fn cual(&self) -> usize {
        match self.util {
            Util::Lapiz | Util::Marca(Clase::Subrayado | Clase::Tachado) => 0,
            Util::Texto => 2,
            Util::Figura(_) | Util::Escala => 3,
            _ => 1,
        }
    }
    /// Para otro documento: lo elegido se queda, lo demás no.
    pub fn otro(&mut self) {
        *self = Anotar { color: self.color, grueso: self.grueso, ..Default::default() };
    }
}

fn k() -> f64 {
    con(|a| a.normal * 0.75).unwrap_or(1.0)
}
/// ¿Se puede mover con el ratón?
pub fn se_coge(c: Clase) -> bool {
    !matches!(c, Clase::Resaltado | Clase::Subrayado | Clase::Tachado | Clase::Otra)
}
pub fn sin_guardar() -> bool {
    con(|a| a.vista.as_ref().is_some_and(|v| v.libro.sin_guardar())) == Some(true)
}

/// Si el documento está firmado, pregunta antes del primer cambio. Falso si no se quiere seguir, o si no hay documento.
pub fn se_puede(v: H) -> bool {
    let Some(Some((avisado, l))) = con(|a| a.vista.as_ref().map(|v| (a.anotar.avisado, v.libro.clone()))) else { return false };
    if !avisado && l.firmado() {
        let t = if l.permiso() == Some(1) {
            t("Quien firmó este documento no dejó que se cambiara nada. Si lo cambias, su firma dejará de valer.\n\n¿Quieres cambiarlo de todas formas?")
        } else {
            t("Este documento está firmado. Si lo cambias, la firma seguirá ahí, pero otros programas dirán que se ha cambiado después de firmarlo.\n\n¿Quieres cambiarlo de todas formas?")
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

/// La herramienta que se pone con una orden.
pub fn util_de(id: usize) -> Option<Util> {
    Some(match id {
        RESALTAR => Util::Marca(Clase::Resaltado),
        SUBRAYAR => Util::Marca(Clase::Subrayado),
        TACHAR => Util::Marca(Clase::Tachado),
        LAPIZ => Util::Lapiz,
        ROTULADOR => Util::Rotulador,
        GOMA => Util::Goma,
        NOTA => Util::Nota,
        TEXTO => Util::Texto,
        FLECHA => Util::Figura(Clase::Flecha),
        RECUADRO => Util::Figura(Clase::Recuadro),
        NUBE => Util::Figura(Clase::Nube),
        DISTANCIA => Util::Figura(Clase::Distancia),
        AREA => Util::Figura(Clase::Area),
        ESCALA => Util::Escala,
        FIRMA_MANO => Util::Mano,
        _ => return None,
    })
}
/// De qué tarea es cada una.
fn tarea_de(u: Util) -> Option<Tarea> {
    match u {
        Util::Nada => None,
        Util::Figura(Clase::Distancia | Clase::Area) | Util::Escala => Some(Tarea::Medir),
        Util::Mano | Util::Certificado => Some(Tarea::Firmar),
        _ => Some(Tarea::Anotar),
    }
}
/// Lo que hay que hacer con la que está puesta.
pub fn pista(u: Util) -> &'static str {
    match u {
        Util::Nada => "",
        Util::Marca(_) => t("Selecciona el texto que quieras marcar"),
        Util::Lapiz | Util::Rotulador => t("Dibuja en la página"),
        Util::Goma => t("Pasa por encima de lo que quieras borrar"),
        Util::Texto => t("Haz clic donde quieras escribir"),
        Util::Figura(Clase::Distancia) => t("Arrastra de un punto a otro"),
        Util::Figura(Clase::Area) => t("Haz clic en cada esquina. Para acabar, vuelve a la primera o haz doble clic"),
        Util::Figura(_) => t("Arrastra para dibujarla"),
        Util::Escala => t("Dibuja una línea sobre una cota que conozcas"),
        Util::Mano | Util::Certificado => t("Arrastra para marcar el recuadro de la firma"),
        Util::Nota => t("Haz clic donde quieras poner la nota"),
    }
}

/// Cambia lo que se hace con el ratón; lo que ya estaba puesto, se quita.
pub fn usa(v: H, u: Util) {
    campos::acaba(true);
    let u = if con(|a| a.anotar.util == u) == Some(true) { Util::Nada } else { u };
    if u != Util::Nada && !se_puede(v) {
        return;
    }
    // con algo seleccionado, es eso lo que se marca
    if let (Util::Marca(c), Some(true)) = (u, con(|a| a.vista.as_ref().is_some_and(|v| v.seleccion().is_some()))) {
        return marca(v, c);
    }
    let firma = if u == Util::Mano { mano::cual(v, k()) } else { None };
    if u == Util::Mano && firma.is_none() {
        return;
    }
    con(|a| {
        a.anotar.mano = firma;
        a.anotar.util = u;
        a.anotar.elegida = None;
        a.anotar.luego = None;
        if let Some(w) = &mut a.vista {
            w.marco = None;
            w.deja_trazo();
            w.deja_figura();
            w.deja_hueco();
        }
        if let Some(s) = tarea_de(u) {
            a.tarea = s;
        }
        a.calla();
        a.al_dia();
        // si arriba no cabe, se dice un momento encima del documento
        if u != Util::Nada && !cinta::cabe_la_pista() {
            a.dice(pista(u));
        }
    });
}
/// Vuelve a leer, sin ninguna herramienta.
pub fn deja(v: H) {
    con(|a| {
        a.deja_util();
        a.calla();
        a.al_dia();
    });
    unsafe { SetFocus(v) };
}
pub fn color(i: usize) {
    con(|a| {
        let c = a.anotar.cual();
        a.anotar.color[c] = i;
        a.guarda_pinceles();
        a.repinta();
    });
}
pub fn grueso(i: usize) {
    con(|a| {
        let c = a.anotar.cual();
        a.anotar.grueso[c] = i;
        a.guarda_pinceles();
        a.repinta();
    });
}

/// Resalta, subraya o tacha lo seleccionado.
pub fn marca(v: H, clase: Clase) {
    if con(|a| a.vista.as_ref().is_some_and(|v| v.seleccion().is_some())) != Some(true) {
        con(|a| a.dice(t("Selecciona antes el texto")));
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
            a.dice(t("Aquí no se puede marcar"));
        }
    });
}
pub fn deshace(v: H, atras: bool) {
    campos::acaba(true);
    if atras || se_puede(v) {
        con(|a| {
            a.anotar.elegida = None;
            let mut bien = false;
            a.mueve(|v| bien = v.deshace(atras));
            if !bien {
                a.dice(if atras { t("No hay nada que deshacer") } else { t("No hay nada que rehacer") });
            }
        });
    }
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
            a.dice(t("No se ha podido quitar"));
        }
    });
}
/// Enseña lo que dice una nota, para cambiarlo.
pub fn abre_nota(v: H, i: usize, id: u64) {
    let Some(Some(n)) = con(|a| a.vista.as_ref().and_then(|v| v.nota(i, id))) else { return };
    if n.clase == Clase::Letrero {
        return cambia_letrero(v, i, id, &n.texto);
    }
    // lo que dice una medida sale de lo que mide
    if matches!(n.clase, Clase::Distancia | Clase::Area) {
        return con(|a| a.dice(&n.texto.replace('\n', " · "))).unwrap_or_default();
    }
    let titulo = if n.autor.trim().is_empty() { t("Nota").to_string() } else { di("Nota de {}", &[&n.autor.trim()]) };
    let Some(dice) = pregunta_larga(v, &titulo, "", &n.texto, k()) else { return };
    if dice != n.texto && se_puede(v) {
        con(|a| {
            let mut bien = false;
            a.mueve(|v| bien = v.cambia(|d| anota::escribe(d, i, id, &dice)).is_some());
            if !bien {
                a.dice(t("Esta nota no se puede cambiar"));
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
            Util::Nota | Util::Texto => return true,
            Util::Mano | Util::Certificado => {
                let r = a.anotar.mano.as_ref().filter(|_| util == Util::Mano).map(|m| (m.trazos.clone(), m.forma, m.estilo()));
                if !v.empieza_hueco(fx, fy, r) {
                    a.dice(t("Empieza dentro de una página"));
                    return true;
                }
                Gesto::Hueco { x, y }
            }
            Util::Figura(_) | Util::Escala => return a.aprieta_figura(x, y),
            // se selecciona como siempre, y al soltar se marca
            Util::Marca(_) => return false,
            Util::Nada => {
                if let (Some(esquina), Some((i, id)), Some((_, caja))) = (v.marco_en(fx, fy), a.anotar.elegida, v.marco) {
                    Gesto::Coge { pagina: i, id, caja, x, y, esquina, va: false }
                } else {
                    v.marco = None;
                    a.anotar.elegida = None;
                    if let Some((i, n)) = v.nota_en(fx, fy).filter(|n| se_coge(n.1.clase) && !n.1.fija) {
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
        // una figura sigue al ratón aunque no se esté apretando
        if v.figura().is_some() {
            v.sigue_figura(x as f64, y as f64, unsafe { GetKeyState(VK_SHIFT as i32) } < 0);
            a.repinta();
            return true;
        }
        match &mut a.anotar.gesto {
            Gesto::Nada => return false,
            Gesto::Campo { .. } | Gesto::Figura { .. } => return true,
            Gesto::Traza => v.sigue_trazo(x as f64, y as f64),
            Gesto::Hueco { .. } => v.sigue_hueco(x as f64, y as f64),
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
/// Se acaba de seleccionar algo con la herramienta de marcar puesta.
pub fn marca_lo_cogido(v: H) {
    if let Some((Util::Marca(c), true)) = con(|a| (a.anotar.util, a.vista.as_ref().is_some_and(|v| v.seleccion().is_some()))) {
        marca(v, c);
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
                    a.dice(t("En esta página no se puede dibujar"));
                }
                a.al_dia();
            });
        }
        Gesto::Borra => {
            con(|a| a.al_dia());
        }
        Gesto::Hueco { x: x0, y: y0 } => suelta_hueco(v, x, y, (x - x0).abs() + (y - y0).abs()),
        Gesto::Figura { x: x0, y: y0 } => suelta_figura(v, x, y, (x - x0).abs() + (y - y0).abs()),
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
            } else {
                // lo escrito se abre con otro clic, cuando ya está elegido
                let clase = con(|a| a.vista.as_ref().and_then(|v| v.nota(pagina, id)).map(|n| n.clase)).flatten();
                let ya = con(|a| a.anotar.elegida) == Some(Some((pagina, id)));
                if clase == Some(Clase::Nota) || ya && clase == Some(Clase::Letrero) {
                    abre_nota(v, pagina, id);
                } else {
                    con(|a| a.elige(pagina, id));
                }
            }
        }
        Gesto::Campo { pagina, id, x: x0, y: y0 } => {
            if (x - x0).abs() + (y - y0).abs() < 8 {
                toca_campo(v, pagina, id, x, y);
            }
        }
        Gesto::Nada => match util {
            Util::Nota => pon_nota(v, x, y),
            Util::Texto => pon_letrero(v, x, y),
            _ => return false,
        },
    }
    true
}
fn pon_nota(v: H, x: i32, y: i32) {
    if con(|a| a.vista.as_ref().is_some_and(|v| v.pagina_en(x as f64, y as f64).is_some())) != Some(true) {
        return;
    }
    con(|a| a.anotar.util = Util::Nada);
    let Some(dice) = pregunta_larga(v, t("Nota nueva"), "", "", k()).filter(|t| !t.trim().is_empty()) else { return };
    con(|a| {
        let e = Estilo { color: COLORES[1][a.anotar.color[1]], ..Default::default() };
        let mut bien = false;
        a.mueve(|v| bien = v.pon_nota(x as f64, y as f64, &dice, &e).is_some());
        if !bien {
            a.dice(t("En esta página no se pueden poner notas"));
        }
    });
}

// ---- escribir, dibujar figuras y medir ----

/// Los últimos textos que se han escrito, para volver a ponerlos.
const TEXTOS: &str = "textos.txt";
fn ultimos() -> Vec<String> {
    recientes::lee(TEXTOS).lines().filter(|l| !l.is_empty()).map(String::from).collect()
}
/// Lo pregunta hasta que se pueda escribir con la letra que hay. Nada si se deja.
fn pide_letrero(v: H, ini: &str) -> Option<String> {
    let mut ya = [0u16; 8];
    unsafe { GetLocalTime(ya.as_mut_ptr()) };
    let hoy = format!("{}/{}/{}", ya[3], ya[1], ya[0]);
    let mut rapidos = vec![(t("Hoy").to_string(), hoy), ("X".into(), "X".into())];
    rapidos.extend(ultimos().into_iter().take(2).map(|u| (u.clone(), u)));
    let mut ini = ini.to_string();
    loop {
        let que = pregunta_letrero(v, t("Escribir encima"), &ini, &rapidos, k())?;
        let Some(c) = anota::sin_letra(&que) else { break Some(que) };
        avisa(v, &di("«{}» no se puede escribir: solo hay letras de las lenguas de Europa occidental.", &[&c]), 0x30);
        ini = que;
    }
}
fn pon_letrero(v: H, x: i32, y: i32) {
    let (fx, fy) = (x as f64, y as f64);
    let ya = con(|a| a.vista.as_ref()?.nota_en(fx, fy).filter(|n| n.1.clase == Clase::Letrero && !n.1.fija)).flatten();
    if let Some((i, n)) = ya {
        return cambia_letrero(v, i, n.id, &n.texto);
    }
    if con(|a| a.vista.as_ref().and_then(|v| v.pagina_en(fx, fy))).flatten().is_none() {
        return;
    }
    let Some(que) = pide_letrero(v, "").filter(|t| !t.trim().is_empty()) else { return };
    if !que.contains('\n') && que.chars().count() <= 24 && que != "X" && !que.starts_with(|c: char| c.is_ascii_digit()) {
        let mut u = ultimos();
        u.retain(|x| *x != que);
        u.insert(0, que.clone());
        u.truncate(5);
        recientes::escribe(TEXTOS, &u.join("\n"));
    }
    con(|a| {
        let mut e = a.anotar.estilo(2);
        let mut puesto = None;
        a.mueve(|v| {
            let Some((i, c)) = v.cuadro_en(fx, fy, 0.01, 0.01) else { return };
            let m = v.libro.medidas(i);
            // en un plano, una letra de folio no se vería
            e.grosor *= (m.0.min(m.1) / 595.0).max(1.0) as f32;
            puesto = v.cambia(|d| anota::pon_texto(d, i, c[0], c[1], &que, &e));
        });
        if puesto.is_none() {
            a.dice(t("En esta página no se puede escribir"));
        }
    });
}
fn cambia_letrero(v: H, i: usize, id: u64, dice: &str) {
    let Some(que) = pide_letrero(v, dice).filter(|q| q != dice) else { return };
    if que.trim().is_empty() {
        return quita(v, i, id);
    }
    if se_puede(v) {
        con(|a| {
            let mut nuevo = None;
            a.mueve(|v| {
                v.marco = None;
                nuevo = v.cambia(|d| anota::escribe(d, i, id, &que));
            });
            if let Some(id) = nuevo {
                a.elige(i, id);
            } else {
                a.dice(t("Este texto no se puede cambiar"));
            }
        });
    }
}

impl App {
    /// Empieza una figura, o sigue con la que se dejó a medias al soltar sin arrastrar.
    fn aprieta_figura(&mut self, x: i32, y: i32) -> bool {
        let (fx, fy) = (x as f64, y as f64);
        let (px, mut e) = (self.normal * 0.75, self.anotar.estilo(3));
        let Some(v) = &mut self.vista else { return false };
        if v.figura().is_some() {
            v.sigue_figura(fx, fy, unsafe { GetKeyState(VK_SHIFT as i32) } < 0);
        } else {
            let mut clase = match self.anotar.util {
                Util::Figura(c) => c,
                _ => Clase::Distancia,
            };
            let mide = matches!(clase, Clase::Distancia | Clase::Area);
            if mide {
                let Some((i, c)) = v.cuadro_en(fx, fy, 0.01, 0.01) else { return true };
                self.anotar.escala = v.libro.escala_en(i, [c[0], c[1]]).filter(|_| self.anotar.util != Util::Escala);
                if self.anotar.escala.is_none() && clase == Clase::Area {
                    self.anotar.util = Util::Escala;
                    self.anotar.luego = Some(Clase::Area);
                    clase = Clase::Distancia;
                    self.dice(t("Falta la escala: dibuja antes una línea sobre una cota que conozcas"));
                }
                let Some(v) = &self.vista else { return false };
                // que lo que dice se lea bien a como se está viendo
                e.grosor = (LETRA_MEDIDA[self.anotar.grueso[3]] * px / v.escala() / LETRA as f64) as f32;
            }
            let Some(v) = &mut self.vista else { return false };
            if !v.empieza_figura(fx, fy, clase, &e) {
                return true;
            }
        }
        self.anotar.gesto = Gesto::Figura { x, y };
        self.repinta();
        true
    }
    /// Lo que va midiendo lo que se está haciendo, y dónde decirlo.
    pub fn medida(&self) -> Option<(String, (i32, i32))> {
        let v = self.vista.as_ref()?;
        let (i, clase, p) = v.figura()?;
        let t = anota::medida(v.libro.doc(), i, clase, p, self.anotar.escala.as_ref()?)?;
        let u = p.last()?;
        let c = v.en_ventana(i, [u[0], u[1], u[0], u[1]]);
        Some((t.replace('\n', " · "), (c[0] as i32, c[1] as i32)))
    }
}
/// Se ha soltado el botón haciendo una figura, a `lejos` píxeles de donde se apretó.
fn suelta_figura(v: H, x: i32, y: i32, lejos: i32) {
    let acaba = con(|a| {
        let tope = (4.0 * a.normal * 0.75) as i32;
        let Some(w) = &mut a.vista else { return false };
        w.sigue_figura(x as f64, y as f64, unsafe { GetKeyState(VK_SHIFT as i32) } < 0);
        let sigue = match w.figura() {
            Some((_, Clase::Area, _)) => w.fija_punto(),
            // se ha hecho clic en vez de arrastrar: el otro punto lo dirá otro clic
            Some((_, _, p)) => lejos <= tope && en_el_sitio(w, p),
            None => return false,
        };
        a.repinta();
        !sigue
    }) == Some(true);
    if !acaba {
        return;
    }
    let (mide, escala) = con(|a| (a.vista.as_ref().and_then(|v| v.figura()).is_some_and(|f| matches!(f.1, Clase::Distancia | Clase::Area)), a.anotar.escala.clone())).unwrap_or_default();
    let escala = if mide && escala.is_none() {
        let Some(e) = pide_escala(v) else {
            con(|a| a.mueve(|v| v.deja_figura()));
            return;
        };
        Some(e)
    } else {
        escala.filter(|_| mide)
    };
    con(|a| {
        let mut id = None;
        a.mueve(|v| id = v.pon_figura(escala.as_ref()));
        if id.is_none() {
            a.dice(t("Aquí no se puede dibujar"));
        }
    });
}
/// ¿Sigue la figura donde empezó?
fn en_el_sitio(v: &Vista, p: &[Punto]) -> bool {
    let (a, b) = (p[0], p[p.len() - 1]);
    (a[0] - b[0]).hypot(a[1] - b[1]) as f64 * v.escala() <= 6.0 * v.normal
}
/// Pregunta lo que mide de verdad la línea que se acaba de hacer, y se queda con la escala.
fn pide_escala(v: H) -> Option<Escala> {
    let (l, i, a, b) = con(|x| {
        let w = x.vista.as_ref()?;
        let f = w.figura()?;
        Some((w.libro.clone(), f.0, f.2[0], f.2[1]))
    }).flatten()?;
    let mut ini = String::new();
    loop {
        ini = pregunta(v, t("Escala del plano"), t("¿Cuánto mide esta línea de verdad? 5,20 m, 340 cm, o 1:100"), &ini, false, false, k())?;
        if let Some(e) = l.pon_escala(i, [a, b], &ini, crate::idioma::coma()) {
            con(|a| {
                a.anotar.util = Util::Figura(a.anotar.luego.take().unwrap_or(Clase::Distancia));
                a.dice(t("Escala puesta. Ya puedes medir en esta página"));
            });
            return Some(e);
        }
        avisa(v, t("No se entiende esa medida. Escribe, por ejemplo, 5,20 m, 340 cm o 1:100."), 0x30);
    }
}

/// Se ha soltado el recuadro de una firma, a `lejos` píxeles de donde se apretó. Con un clic suelto va ahí, del tamaño de siempre.
fn suelta_hueco(v: H, x: i32, y: i32, lejos: i32) {
    let sitio = con(|a| {
        let tope = (4.0 * a.normal * 0.75) as i32;
        let (w, h) = match &a.anotar.mano {
            Some(m) if a.anotar.util == Util::Mano => (ancho_de_mano(m.forma), ancho_de_mano(m.forma) / m.forma),
            _ => (210.0, 64.0),
        };
        let v = a.vista.as_mut()?;
        v.sigue_hueco(x as f64, y as f64);
        let c = if lejos <= tope { v.cuadro_en(x as f64, y as f64, w, h) } else { v.hueco() };
        v.deja_hueco();
        a.repinta();
        c
    });
    let (Some(Some((i, c))), Some(util)) = (sitio, con(|a| a.anotar.util)) else { return };
    if util == Util::Mano {
        return pon_mano(v, i, c);
    }
    // se ha dejado con Esc sin soltar el botón
    if util == Util::Certificado {
        deja(v);
        certificado::firma(v, Some((i, c)), None);
    }
}
fn pon_mano(v: H, i: usize, c: [f32; 4]) {
    con(|a| {
        a.anotar.util = Util::Nada;
        let Some(m) = a.anotar.mano.take() else { return };
        let mut e = m.estilo();
        e.grosor = grosor_de_mano(&e, m.forma, c);
        let mut id = None;
        a.mueve(|v| id = v.cambia(|d| anota::firma(d, i, &m.trazos, c, &e)));
        match id {
            Some(id) => {
                a.elige(i, id);
                a.dice(t("Puedes moverla, o cambiarla de tamaño por la esquina"));
            }
            None => a.dice(t("En esta página no se puede firmar")),
        }
    });
    unsafe { SetFocus(v) };
}
/// Dibuja otra firma a mano y la guarda en lugar de la que hubiera.
pub fn nueva_mano(v: H) {
    if let Some(m) = mano::dibuja(v, k(), false) {
        con(|a| a.anotar.mano = Some(m));
    }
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
                Some((c[0] as i32 + a.izq(), c[3] as i32 + a.arr()))
            });
            let (x, y) = sitio.flatten().or(en).unwrap_or((0, 0));
            const OTRA: usize = 1000;
            let mut m: Vec<(usize, String, bool)> = opciones.iter().take(500).enumerate().map(|(j, o)| (OTRA + 1 + j, o.replace('&', "&&"), elegidas.contains(&j))).collect();
            if *libre {
                m.push((OTRA, t("Escribir otra cosa…").into(), !c.valor.is_empty() && elegidas.is_empty()));
            }
            let r = elige_de(v, x, y, &m);
            if r == OTRA {
                if let Some(t) = pregunta(v, &c.nombre, t("Escribe lo que quieras poner:"), &c.valor, false, false, k()) {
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
            a.dice(t("Este campo no se puede rellenar"));
        }
        a.al_dia();
    });
}

// ---- guardar ----

/// Guarda en el mismo fichero. Falso si no se ha podido o no se ha querido.
pub fn guarda(v: H) -> bool {
    campos::acaba(true);
    let Some(Some((l, ruta))) = con(|a| a.vista.as_ref().map(|w| (w.libro.clone(), a.ruta.clone()))) else { return false };
    if !l.sin_guardar() {
        con(|a| a.dice(t("No hay cambios que guardar")));
        return true;
    }
    let r = File::options().read(true).write(true).open(&ruta).map_err(Pega::from).and_then(|mut f| l.guarda(&mut f));
    match r {
        Ok(()) => {
            con(|a| {
                a.dice(t("Guardado"));
                a.al_dia();
            });
            return true;
        }
        Err(Pega::Otro) => avisa(v, t("Otro programa ha cambiado este archivo desde que lo abriste. Para no estropearlo, guarda tus cambios en otro."), 0x30),
        Err(Pega::Disco(e)) => avisa(v, &di("No se puede escribir en «{}». El archivo se queda como estaba; guarda tus cambios en otro.\n\n{}", &[&ruta.display(), &e]), 0x30),
        Err(Pega::Motor) => avisa(v, t("No se han podido preparar los cambios. El archivo se queda como estaba."), 0x10),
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
    avisa(v, &format!("{}{}", t("No se ha podido guardar."), if let Pega::Disco(e) = e { format!("\n\n{e}") } else { String::new() }), 0x10);
}
/// Abre el que se acaba de guardar por donde se iba en este, y con su contraseña.
pub fn sigue_con(v: H, otra: PathBuf) {
    if let Some((clave, esta)) = con(|a| (a.hereda(&otra), a.ruta.clone())) {
        abre_en(v, otra, clave, Some(esta));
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
    let filtro: Vec<u16> = [t("Documentos PDF (*.pdf)"), "*.pdf", ""].into_iter().flat_map(ancho).collect();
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
    match unsafe { MessageBoxW(v, ancho(&di("¿Quieres guardar los cambios de «{}»?", &[&n])).as_ptr(), ancho("Folium").as_ptr(), 0x33) } {
        6 => guarda(v) && !sin_guardar(),
        7 => true,
        _ => false,
    }
}

impl App {
    /// Señala una de la lista, si se puede mover.
    pub fn senala(&mut self, i: usize, id: u64) {
        self.elige(i, id);
    }
    /// Le pone el marco a una anotación.
    fn elige(&mut self, i: usize, id: u64) {
        let Some(v) = &mut self.vista else { return };
        let n = v.nota(i, id).filter(|n| !n.fija && se_coge(n.clase) && n.clase != Clase::Nota);
        // una medida más grande mediría otra cosa
        v.marco_fijo = n.as_ref().is_some_and(|n| matches!(n.clase, Clase::Distancia | Clase::Area));
        v.marco = n.as_ref().map(|n| (i, n.caja));
        self.anotar.elegida = n.map(|_| (i, id));
        self.repinta();
    }
    pub fn lee_pinceles(&mut self) {
        let t = recientes::lee("pinceles.txt");
        let n: Vec<usize> = t.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        (self.anotar.color, self.anotar.grueso) = match n[..] {
            [a, b, c, d] => ([a.min(4), b.min(4), 1, 2], [c.min(2), d.min(2), 1, 1]),
            [a, b, c, d, e, f, g, h] => ([a, b, e, f].map(|x| x.min(4)), [c, d, g, h].map(|x| x.min(2))),
            _ => ([1, 0, 1, 2], [1; 4]),
        };
    }
    fn guarda_pinceles(&self) {
        let a = &self.anotar;
        recientes::escribe("pinceles.txt", &format!("{} {} {} {} {} {} {} {}\n", a.color[0], a.color[1], a.grueso[0], a.grueso[1], a.color[2], a.color[3], a.grueso[2], a.grueso[3]));
    }
}

/// Los trazos de una firma a mano, de 0 a 1.
pub type Trazos = Vec<Vec<Punto>>;
