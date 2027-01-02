//! Las figuras y las medidas que se hacen con el ratón: ponerlas punto a punto, a qué escala está el plano, y mover un punto de las que ya
//! están.
use crate::anotar::{se_puede, Gesto, Util};
use crate::api::*;
use crate::app::*;
use crate::idioma::{di, t};
use crate::ordenes::elige_de;
use crate::pregunta::pregunta;
use folium_core::anota::{Clase, Escala, Punto, LETRA};
use folium_visor::vista::Vista;

/// Lo que hace falta para medir en este documento.
#[derive(Default)]
pub struct Medir {
    /// La escala de lo que se está midiendo.
    escala: Option<Escala>,
    /// Lo que se iba a medir cuando hubo que buscar una cota para saberla.
    luego: Option<Clase>,
}
/// La letra de una medida, en la pantalla y sin escalar.
const LETRA_MEDIDA: [f64; 3] = [11.0, 14.0, 20.0];
/// Las escalas que se ofrecen.
const ESCALAS: [&str; 7] = ["1:10", "1:20", "1:50", "1:100", "1:200", "1:500", "1:1000"];

/// ¿Es una herramienta de medir?
pub fn mide(u: Util) -> bool {
    matches!(u, Util::Figura(c) if c.mide()) || u == Util::Escala
}
fn mayus() -> bool {
    unsafe { GetKeyState(VK_SHIFT as i32) < 0 }
}
fn k() -> f64 {
    con(|a| a.normal * 0.75).unwrap_or(1.0)
}

impl App {
    /// Deja lo que se iba a medir.
    pub fn deja_de_medir(&mut self) {
        self.medir.luego = None;
    }
    /// Empieza una figura, o sigue con la que se dejó a medias al soltar sin arrastrar.
    pub fn aprieta_figura(&mut self, x: i32, y: i32) -> bool {
        let sigue = self.vista.as_ref().is_some_and(|v| v.figura().is_some());
        if sigue {
            self.lleva_figura(x, y);
        } else if !self.empieza_figura(x, y) {
            return true;
        }
        self.anotar.gesto = Gesto::Figura { x, y, primera: !sigue };
        self.repinta();
        true
    }
    fn empieza_figura(&mut self, x: i32, y: i32) -> bool {
        let (fx, fy) = (x as f64, y as f64);
        let (px, mut e) = (self.normal * 0.75, self.anotar.estilo(3));
        let clase = match self.anotar.util {
            Util::Figura(c) => c,
            _ => Clase::Distancia,
        };
        let Some(v) = &mut self.vista else { return false };
        v.iman = self.ajustes.iman;
        if clase.mide() {
            let Some((i, c)) = v.cuadro_en(fx, fy, 0.01, 0.01) else { return false };
            self.medir.escala = v.libro.escala_en(i, [c[0], c[1]]).filter(|_| self.anotar.util != Util::Escala);
            if self.medir.escala.is_none() && clase != Clase::Distancia {
                self.anotar.gesto = Gesto::SinEscala { pagina: i, x, y };
                return false;
            }
            // que lo que dice se lea bien a como se está viendo
            e.grosor = (LETRA_MEDIDA[self.anotar.grueso[3]] * px / v.escala() / LETRA as f64) as f32;
        }
        v.empieza_figura(fx, fy, clase, &e)
    }
    /// Coge un punto de la figura elegida. Falso si ahí no hay ninguno.
    pub fn aprieta_punta(&mut self, x: i32, y: i32) -> bool {
        let (Some(v), Some((i, id))) = (&mut self.vista, self.anotar.elegida) else { return false };
        let Some(cual) = v.punta_en(x as f64, y as f64) else { return false };
        v.iman = self.ajustes.iman;
        self.medir.escala = v.nota(i, id).and_then(|n| n.mide).map(|m| m.1);
        if v.empieza_punta(i, id, cual) {
            self.anotar.gesto = Gesto::Punta { x, y };
        }
        true
    }
    /// El ratón se ha movido, con el botón apretado o sin él. Verdadero si había una figura a medias.
    pub fn lleva_figura(&mut self, x: i32, y: i32) -> bool {
        let tope = (4.0 * self.normal * 0.75) as i32;
        let Some(v) = self.vista.as_mut().filter(|v| v.figura().is_some()) else { return false };
        match self.anotar.gesto {
            Gesto::Figura { x: x0, y: y0, primera: true } if (x - x0).abs() + (y - y0).abs() > tope => v.a_cuadro(true),
            Gesto::Punta { x: x0, y: y0 } if (x - x0).abs() + (y - y0).abs() <= tope => return true,
            _ => {}
        }
        v.sigue_figura(x as f64, y as f64, mayus());
        self.repinta();
        true
    }
    /// Antes del primer punto, señala a qué se engancharía.
    pub fn apunta_medida(&mut self, x: i32, y: i32) {
        let si = mide(self.anotar.util) && self.anotar.gesto == Gesto::Nada && !mayus();
        let Some(v) = &mut self.vista else { return };
        v.iman = self.ajustes.iman;
        if if si { v.apunta(x as f64, y as f64) } else { v.deja_de_apuntar() } {
            self.repinta();
        }
    }
    /// Lo que va midiendo lo que se está haciendo, y dónde decirlo.
    pub fn medida(&self) -> Option<(String, (i32, i32))> {
        let (t, p) = self.vista.as_ref()?.midiendo(self.medir.escala.as_ref()?)?;
        Some((t, (p[0] as i32, p[1] as i32)))
    }
    /// ¿Se está haciendo algo que va punto a punto?
    pub fn por_puntos(&self) -> bool {
        matches!(self.anotar.util, Util::Figura(Clase::Area | Clase::Recorrido)) && self.vista.as_ref().is_some_and(|v| v.figura().is_some() && !v.es_cuadro())
    }
}

/// Se ha soltado el botón haciendo una figura, a `lejos` píxeles de donde se apretó.
pub fn suelta(v: H, x: i32, y: i32, lejos: i32) {
    let acaba = con(|a| {
        let tope = (4.0 * a.normal * 0.75) as i32;
        let Some(w) = &mut a.vista else { return false };
        if lejos <= tope {
            w.a_cuadro(false);
        }
        w.sigue_figura(x as f64, y as f64, mayus());
        let sigue = match w.figura() {
            Some((_, Clase::Area | Clase::Recorrido, _)) => w.fija_punto(),
            // se ha hecho clic en vez de arrastrar: el otro punto lo dirá otro clic
            Some((_, _, p)) => lejos <= tope && en_el_sitio(w, p),
            None => return false,
        };
        a.repinta();
        !sigue
    });
    if acaba == Some(true) {
        pon(v, x, y);
    }
}
/// Da por hecha la que va punto a punto, sin volver al primero. Falso si aún le faltan puntos, o no hay ninguna.
pub fn acaba(v: H) -> bool {
    let si = con(|a| a.vista.as_mut().is_some_and(|v| v.acaba_figura())) == Some(true);
    if si {
        pon(v, 0, 0);
    }
    si
}
/// Quita el último punto que se ha puesto. Falso si no se estaba haciendo ninguna figura.
pub fn quita_punto() -> bool {
    con(|a| {
        let si = a.vista.as_mut().is_some_and(|v| v.quita_punto());
        if si {
            a.repinta();
        }
        si
    }) == Some(true)
}
/// Deja puesta la figura. Si es una medida y no se sabe la escala, antes la pregunta en (x, y).
fn pon(v: H, x: i32, y: i32) {
    let falta = con(|a| {
        let f = a.vista.as_ref()?.figura().filter(|f| f.1.mide())?;
        a.medir.escala.is_none().then(|| (f.0, [f.2[0], f.2[1]], a.anotar.util == Util::Escala))
    });
    if let Some(Some((i, linea, cota))) = falta {
        let e = if cota { pide_cota(v, i, linea) } else { elige_escala(v, x, y, i, Some(linea)) };
        let Some(e) = e else {
            con(|a| a.mueve(|v| v.deja_figura()));
            return;
        };
        con(|a| a.medir.escala = Some(e));
    }
    con(|a| {
        let mut id = None;
        let escala = a.medir.escala.clone();
        a.mueve(|v| {
            let escala = escala.filter(|_| v.figura().is_some_and(|f| f.1.mide()));
            id = v.pon_figura(escala.as_ref());
        });
        if id.is_none() {
            a.dice(t("Aquí no se puede dibujar"));
        }
    });
}
/// Se ha soltado un punto de una figura que ya estaba puesta.
pub fn suelta_punta(v: H, lejos: i32) {
    let si = con(|a| lejos > (4.0 * a.normal * 0.75) as i32) == Some(true) && se_puede(v);
    con(|a| {
        let Some(elegida) = a.anotar.elegida else { return };
        let mut nueva = None;
        a.mueve(|v| {
            if si {
                nueva = v.pon_figura(None);
            }
            v.deja_figura();
        });
        let (i, id) = nueva.unwrap_or(elegida);
        a.elige(i, id);
    });
}
/// ¿Sigue la figura donde empezó?
fn en_el_sitio(v: &Vista, p: &[Punto]) -> bool {
    let (a, b) = (p[0], p[p.len() - 1]);
    (a[0] - b[0]).hypot(a[1] - b[1]) as f64 * v.escala() <= 6.0 * v.normal
}

// ---- la escala ----

/// Se ha ido a medir sin saber la escala: se pregunta ahí mismo y, si se dice, se sigue por donde se iba.
pub fn sin_escala(v: H, i: usize, x: i32, y: i32) {
    if elige_escala(v, x, y, i, None).is_some() {
        con(|a| {
            if a.empieza_figura(x, y) {
                a.repinta();
            }
        });
    }
}
/// Cambia la escala de la página que se está viendo. El menú sale en (x, y) del documento.
pub fn cambia_escala(v: H, x: i32, y: i32) {
    let Some(Some(i)) = con(|a| a.vista.as_mut().map(|v| {
        v.deja_figura();
        v.pagina()
    })) else {
        return;
    };
    elige_escala(v, x, y, i, None);
}
/// Ofrece las escalas corrientes, escribir otra, o sacarla de una cota: de la `linea` que se acaba de hacer, o de otra que habrá que
/// dibujar.
fn elige_escala(v: H, x: i32, y: i32, i: usize, linea: Option<[Punto; 2]>) -> Option<Escala> {
    const OTRA: usize = 100;
    const COTA: usize = 101;
    let (l, ya, izq, arr) = con(|a| {
        let l = a.vista.as_ref()?.libro.clone();
        let ya = l.escala_dicha(i).or_else(|| a.ajustes.escala.clone());
        Some((l, ya, a.izq(), a.arr()))
    })??;
    let mut que = vec![(0, t("¿A qué escala está el plano?"), false)];
    que.extend(ESCALAS.iter().enumerate().map(|(k, e)| (k + 1, *e, ya.as_deref() == Some(*e))));
    let rara = ya.filter(|y| ESCALAS.iter().all(|e| e != y));
    if let Some(r) = &rara {
        que.push((ESCALAS.len() + 1, r, true));
    }
    que.extend([(OTRA, t("&Otra escala…"), false), (COTA, if linea.is_some() { t("Decir lo que mide esta &línea…") } else { t("Sacarla de una &cota del plano…") }, false)]);
    let r = elige_de(v, izq + x, arr + y, &que);
    let dice = match r {
        0 => return None,
        OTRA => {
            let mut ini = "1:".to_string();
            loop {
                ini = pregunta(v, t("Escala del plano"), t("¿A qué escala está? Por ejemplo, 1:75"), &ini, false, false, k())?;
                let vale = ini.contains([':', '/']) && l.pon_escala(i, [[0.0; 2], [1.0; 2]], &ini, crate::idioma::coma()).is_some();
                if vale {
                    break ini;
                }
                avisa(v, t("No se entiende esa escala. Escribe, por ejemplo, 1:75."), 0x30);
            }
        }
        COTA => {
            if let Some(linea) = linea {
                return pide_cota(v, i, linea);
            }
            con(|a| {
                a.medir.luego = match a.anotar.util {
                    Util::Figura(c) if c.mide() => Some(c),
                    _ => None,
                };
                a.anotar.util = Util::Escala;
                a.al_dia();
                a.dice(t("Dibuja una línea sobre una cota que conozcas"));
            });
            return None;
        }
        r => que.iter().find(|q| q.0 == r)?.1.to_string(),
    };
    let e = l.pon_escala(i, [[0.0; 2], [1.0; 2]], &dice, crate::idioma::coma())?;
    con(|a| {
        let dicha = l.escala_dicha(i).unwrap_or(dice);
        a.dice(&di("Escala {} en esta página. Comprueba que una cota del plano mide lo que dice", &[&dicha]));
        a.ajustes.escala = Some(dicha);
        a.ajustes.guarda();
        if !mide(a.anotar.util) || a.anotar.util == Util::Escala {
            a.anotar.util = Util::Figura(Clase::Distancia);
        }
        a.al_dia();
    });
    Some(e)
}
/// Pregunta lo que mide de verdad una línea, y se queda con la escala.
fn pide_cota(v: H, i: usize, linea: [Punto; 2]) -> Option<Escala> {
    let l = con(|a| a.vista.as_ref().map(|v| v.libro.clone()))??;
    let mut ini = String::new();
    loop {
        ini = pregunta(v, t("Escala del plano"), t("¿Cuánto mide esta línea de verdad? 5,20 m, 340 cm, o 1:100"), &ini, false, false, k())?;
        if let Some(e) = l.pon_escala(i, linea, &ini, crate::idioma::coma()) {
            con(|a| {
                if a.anotar.util == Util::Escala {
                    a.anotar.util = Util::Figura(a.medir.luego.take().unwrap_or(Clase::Distancia));
                }
                a.dice(t("Escala puesta. Ya puedes medir en esta página"));
                a.al_dia();
            });
            return Some(e);
        }
        avisa(v, t("No se entiende esa medida. Escribe, por ejemplo, 5,20 m, 340 cm o 1:100."), 0x30);
    }
}
/// Pone o quita el imán.
pub fn iman() {
    con(|a| {
        a.ajustes.iman = !a.ajustes.iman;
        a.ajustes.guarda();
        a.dice(if a.ajustes.iman { t("Las medidas se enganchan a las esquinas y a las líneas del plano") } else { t("Las medidas no se enganchan a nada") });
        a.al_dia();
    });
}
