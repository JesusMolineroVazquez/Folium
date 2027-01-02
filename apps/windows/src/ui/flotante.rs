//! Lo que flota encima del documento: abajo, el zoom y la página; arriba, los colores y los gruesos de la herramienta que se esté usando.
use super::iconos::Icono;
use super::pintor::{mide, Pintor, CENTRO};
use super::tema::{tema, Tema};
use crate::anotar::{self, Util, COLORES};
use crate::api::*;
use crate::app::{self, App};
use crate::idioma::{di, t};
use crate::medir;
use crate::orden::{ACERCAR, ALEJAR, ANCHO, IMAN, IR, NORMAL, PAGINA};
use crate::ordenes::{elige_de, orden};
use folium_core::anota::Clase;
use folium_visor::vista::Ajuste;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Que {
    /// Su fondo, que tampoco deja pasar al documento.
    Nada,
    Menos,
    Zoom,
    Mas,
    Pagina,
    Color(usize),
    Grueso(usize),
    Listo,
    Escala,
    Iman,
    QuitaPunto,
    Cierra,
}
/// Lo que hay que pintar, y dónde cae cada cosa.
pub struct Flotante {
    noche: bool,
    zoom: String,
    pagina: String,
    util: usize,
    color: usize,
    grueso: usize,
    /// Midiendo: a qué escala, si hay imán, y cómo se acaba lo que se está haciendo.
    escala: String,
    iman: bool,
    acaba: (&'static str, bool),
    fondos: Vec<RECT>,
    piezas: Vec<(Que, RECT)>,
}

/// Medidas sin escalar.
const ALTO: f64 = 42.0;
const BOTON: f64 = 38.0;
const COLOR: f64 = 34.0;
const AIRE: f64 = 12.0;

/// Lo que flota ahora, para un documento que se ve en `w`×`h`.
pub fn de(a: &App) -> Option<Flotante> {
    let v = a.vista.as_ref().filter(|_| a.antes.is_none())?;
    let ((w, h), k) = (a.hueco(), a.normal * 0.75);
    let e = |x: f64| (x * k).round() as i32;
    let util = a.anotar.cual();
    let j = v.juntas();
    let p = if j.len() > 1 { format!("{}-{}", j.start + 1, j.end) } else { (v.pagina() + 1).to_string() };
    let mut f = Flotante {
        noche: a.ajustes.noche,
        zoom: format!("{:.0} %", 100.0 * v.escala() / v.normal),
        pagina: di("Página {} de {}", &[&p, &v.paginas()]),
        util,
        color: a.anotar.color[util],
        grueso: a.anotar.grueso[util],
        escala: String::new(),
        iman: a.ajustes.iman,
        acaba: ("", false),
        fondos: vec![],
        piezas: vec![],
    };
    let pon = |f: &mut Flotante, y: i32, que: Vec<(Option<Que>, i32)>| {
        let todo = que.iter().map(|q| q.1).sum::<i32>() + 2 * e(AIRE / 2.0);
        if todo > w {
            return;
        }
        let mut x = (w - todo) / 2;
        f.fondos.push(RECT { x0: x, y0: y, x1: x + todo, y1: y + e(ALTO) });
        x += e(AIRE / 2.0);
        for (q, an) in que {
            if let Some(q) = q {
                f.piezas.push((q, RECT { x0: x, y0: y, x1: x + an, y1: y + e(ALTO) }));
            }
            x += an;
        }
    };
    if h > e(3.0 * ALTO) {
        let (zoom, pagina) = (mide("1000 %", e(13.0), 400) + e(6.0), mide(&f.pagina, e(13.0), 400) + e(22.0));
        pon(&mut f, h - e(ALTO + 16.0), vec![(Some(Que::Menos), e(BOTON)), (Some(Que::Zoom), zoom), (Some(Que::Mas), e(BOTON)), (None, 1), (Some(Que::Pagina), pagina)]);
    }
    let letra = |t: &str| mide(t, e(13.5), 600) + e(24.0);
    if a.por_puntos() {
        // lo que se puede hacer con lo que ya está puesto
        let area = a.anotar.util == Util::Figura(Clase::Area);
        f.acaba = (if area { t("Cerrar el área") } else { t("Terminar") }, v.se_acaba());
        let que = vec![(Some(Que::QuitaPunto), letra(t("Quitar el último punto"))), (None, e(AIRE)), (Some(Que::Cierra), letra(f.acaba.0))];
        pon(&mut f, e(12.0), que);
    } else if con_tinta(a.anotar.util) {
        let listo = mide(t("Listo"), e(13.5), 600) + e(24.0);
        let mut que: Vec<_> = (0..COLORES[util].len()).map(|i| (Some(Que::Color(i)), e(COLOR))).collect();
        // lo que marca el texto tiene el grueso de la letra
        if !matches!(a.anotar.util, Util::Marca(_)) {
            que.push((None, e(AIRE)));
            que.extend((0..3).map(|i| (Some(Que::Grueso(i)), e(COLOR))));
        }
        if medir::mide(a.anotar.util) {
            f.escala = v.libro.escala_dicha(v.pagina()).unwrap_or_else(|| t("Escala").into());
            que.extend([(None, e(AIRE)), (Some(Que::Escala), letra(&f.escala) + e(14.0)), (Some(Que::Iman), e(BOTON))]);
        }
        que.extend([(None, e(AIRE)), (Some(Que::Listo), listo)]);
        pon(&mut f, e(12.0), que);
    }
    Some(f)
}
/// ¿Se puede elegir de qué color y cómo de grueso va?
fn con_tinta(u: Util) -> bool {
    matches!(u, Util::Lapiz | Util::Rotulador | Util::Texto | Util::Figura(_) | Util::Marca(_))
}

impl Flotante {
    pub fn en(&self, x: i32, y: i32) -> Option<Que> {
        let dentro = |r: &RECT| (r.x0..r.x1).contains(&x) && (r.y0..r.y1).contains(&y);
        self.piezas.iter().find(|p| dentro(&p.1)).map(|p| p.0).or_else(|| self.fondos.iter().any(dentro).then_some(Que::Nada))
    }
    pub fn pinta(&self, p: &mut Pintor, encima: Option<Que>) {
        let c: &Tema = tema(self.noche);
        for r in &self.fondos {
            p.sombra(*r, ALTO / 2.0);
            p.con_borde(*r, ALTO / 2.0, c.barra, c.raya, 1.0);
        }
        for (q, r) in &self.piezas {
            let m = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
            let si = encima == Some(*q);
            if si && !matches!(q, Que::Color(_)) {
                p.redonda(RECT { y0: r.y0 + p.e(4.0), y1: r.y1 - p.e(4.0), ..*r }, 17.0, c.hueco, 255);
            }
            let bola = |p: &mut Pintor, radio: f64, color: u32| {
                let d = p.e(radio);
                p.redonda(RECT { x0: m.0 - d, y0: m.1 - d, x1: m.0 + d, y1: m.1 + d }, radio, color, 255);
            };
            match *q {
                Que::Nada => {}
                Que::Menos => p.icono(Icono::Alejar, m, 20.0, c.letra),
                Que::Mas => p.icono(Icono::Acercar, m, 20.0, c.letra),
                Que::Zoom => p.texto(&self.zoom, 13.0, 400, c.letra, *r, CENTRO),
                Que::Pagina => {
                    p.caja(RECT { x0: r.x0 - 1, y0: r.y0 + p.e(10.0), x1: r.x0, y1: r.y1 - p.e(10.0) }, c.raya);
                    p.texto(&self.pagina, 13.0, 400, c.letra, *r, CENTRO);
                }
                Que::Color(i) => {
                    let [a, b, d] = COLORES[self.util][i];
                    if i == self.color {
                        bola(p, 14.0, c.letra);
                        bola(p, 12.0, c.barra);
                    }
                    bola(p, if si || i == self.color { 10.0 } else { 9.0 }, c.floja);
                    bola(p, if si || i == self.color { 9.3 } else { 8.3 }, (a as u32) << 16 | (b as u32) << 8 | d as u32);
                }
                Que::Grueso(i) => {
                    if i == self.grueso {
                        p.redonda(RECT { x0: r.x0 + p.e(1.0), y0: r.y0 + p.e(5.0), x1: r.x1 - p.e(1.0), y1: r.y1 - p.e(5.0) }, 7.0, c.tinte, 255);
                    }
                    let (a, g) = (p.e(10.0), p.e([2.0, 4.0, 8.0][i]).max(1));
                    p.redonda(RECT { x0: m.0 - a, y0: m.1 - g / 2, x1: m.0 + a, y1: m.1 - g / 2 + g }, 3.0, if i == self.grueso { c.en_tinte } else { c.letra }, 255);
                }
                Que::Escala => {
                    p.texto(&self.escala, 13.5, 600, c.letra, RECT { x1: r.x1 - p.e(14.0), ..*r }, CENTRO);
                    p.icono(Icono::Abajo, (r.x1 - p.e(15.0), m.1), 14.0, c.letra);
                }
                Que::Iman => {
                    if self.iman {
                        p.redonda(RECT { x0: r.x0 + p.e(1.0), y0: r.y0 + p.e(5.0), x1: r.x1 - p.e(1.0), y1: r.y1 - p.e(5.0) }, 7.0, c.tinte, 255);
                    }
                    p.icono(Icono::Iman, m, 20.0, if self.iman { c.en_tinte } else { c.letra });
                }
                Que::QuitaPunto => p.texto(t("Quitar el último punto"), 13.5, 600, c.letra, *r, CENTRO),
                Que::Cierra => p.texto(self.acaba.0, 13.5, 600, if self.acaba.1 { c.acento_letra } else { c.floja }, *r, CENTRO),
                Que::Listo => p.texto(t("Listo"), 13.5, 600, c.acento_letra, *r, CENTRO),
            }
        }
    }
}

/// Lo que dice cada cosa al pasar el ratón por encima.
pub fn letrero(q: Que) -> Option<String> {
    Some(match q {
        Que::Zoom => t("Ajustar el tamaño").into(),
        Que::Pagina => t("Ir a una página").into(),
        Que::Grueso(i) => [t("Fino"), t("Normal"), t("Grueso")][i].into(),
        Que::Listo => t("Dejar la herramienta").into(),
        Que::Escala => t("Cambiar la escala de esta página").into(),
        Que::Iman => t("Enganchar las medidas al plano").into(),
        Que::QuitaPunto => t("También con Retroceso").into(),
        Que::Cierra => t("También con Intro o con el botón derecho").into(),
        _ => return None,
    })
}
/// Se ha pulsado ahí. Falso si ahí no hay nada que flote.
pub fn toca(v: H, x: i32, y: i32) -> bool {
    let Some(Some((q, r, izq, arr))) = app::con(|a| {
        let f = de(a)?;
        let q = f.en(x, y)?;
        Some((q, f.piezas.iter().find(|p| p.0 == q).map_or(RECT::default(), |p| p.1), a.izq(), a.arr()))
    }) else {
        return false;
    };
    match q {
        Que::Nada => {}
        Que::Menos => orden(v, ALEJAR),
        Que::Mas => orden(v, ACERCAR),
        Que::Pagina => orden(v, IR),
        Que::Zoom => {
            let ya = app::con(|a| a.vista.as_ref().map(|v| (v.ajuste(), (v.escala() / v.normal - 1.0).abs() < 0.004))).flatten();
            let es = |j: Ajuste| ya.is_some_and(|y| y.0 == j);
            let que = [(ANCHO, t("A lo &ancho"), es(Ajuste::Ancho)), (PAGINA, t("&Página entera"), es(Ajuste::Pagina)), (NORMAL, t("&Tamaño real"), ya.is_some_and(|y| y.1))];
            let id = elige_de(v, izq + r.x0, arr + r.y0 - (r.y1 - r.y0) * 2, &que);
            if id != 0 {
                orden(v, id);
            }
        }
        Que::Color(i) => anotar::color(i),
        Que::Grueso(i) => anotar::grueso(i),
        Que::Listo => anotar::deja(v),
        Que::Escala => medir::cambia_escala(v, r.x0, r.y1),
        Que::Iman => orden(v, IMAN),
        Que::QuitaPunto => {
            medir::quita_punto();
        }
        Que::Cierra => {
            medir::acaba(v);
        }
    }
    true
}
