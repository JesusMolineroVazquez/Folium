//! Elegir con el ratón dónde va una firma: el recuadro que se arrastra, con la hecha a mano dentro tal como va a quedar.
use super::encima::Trazo;
use super::*;
use crate::encima::{al_menos, ancho_de_mano, encaja};
use folium_core::anota::{Estilo, Punto};

/// La firma a mano que se va a poner: sus trazos de 0 a 1, su ancho por cada punto de alto, y con qué se dibuja si mide lo corriente.
pub type Rubrica = (Vec<Vec<Punto>>, f32, Estilo);

/// El recuadro que se está haciendo, de una esquina a la otra.
pub(super) struct Hueco {
    pagina: usize,
    a: Punto,
    b: Punto,
    mano: Option<Rubrica>,
}
/// Lo más pequeño en lo que una firma se entiende: a mano, y con letras.
const MANO: [f32; 2] = [24.0, 12.0];
const LETRAS: [f32; 2] = [60.0, 20.0];

impl Vista {
    /// Empieza el recuadro ahí. Falso si no es en una página.
    pub fn empieza_hueco(&mut self, x: f64, y: f64, mano: Option<Rubrica>) -> bool {
        let Some(pagina) = self.pagina_en(x, y) else { return false };
        let p = self.punto_en(pagina, x, y);
        self.hueco = Some(Hueco { pagina, a: p, b: p, mano });
        true
    }
    pub fn sigue_hueco(&mut self, x: f64, y: f64) {
        let Some(i) = self.hueco.as_ref().map(|h| h.pagina) else { return };
        let p = self.punto_en(i, x, y);
        self.hueco.as_mut().unwrap().b = p;
    }
    pub fn deja_hueco(&mut self) {
        self.hueco = None;
    }
    /// Lo que ocupará la firma: todo el recuadro, o la hecha a mano en medio y sin deformar.
    pub fn hueco(&self) -> Option<(usize, [f32; 4])> {
        let h = self.hueco.as_ref()?;
        let c = [h.a[0].min(h.b[0]), h.a[1].min(h.b[1]), h.a[0].max(h.b[0]), h.a[1].max(h.b[1])];
        let m = self.libro.medidas(h.pagina);
        let c = al_menos(c, if h.mano.is_some() { MANO } else { LETRAS }, [m.0 as f32, m.1 as f32]);
        Some((h.pagina, h.mano.as_ref().map_or(c, |r| encaja(c, r.1))))
    }
    pub(super) fn pinta_hueco(&self, sal: &mut [u32], se_ve: impl Fn(usize) -> bool) {
        let Some(h) = self.hueco.as_ref().filter(|h| se_ve(h.pagina) && h.a != h.b) else { return };
        let c = self.en_ventana(h.pagina, [h.a[0], h.a[1], h.b[0], h.b[1]]);
        self.tinta(sal, c, if self.noche { [0x1E, 0x2C, 0x48] } else { [0xDF, 0xEA, 0xFF] });
        self.enmarca(sal, c, false);
        let (Some((trazos, forma, e)), Some((_, c))) = (&h.mano, self.hueco()) else { return };
        let e = Estilo { grosor: grosor_de_mano(e, *forma, c), ..e.clone() };
        for t in trazos {
            let puntos = t.iter().map(|p| [c[0] + p[0] * (c[2] - c[0]), c[1] + p[1] * (c[3] - c[1])]).collect();
            self.traza(sal, &Trazo { pagina: h.pagina, puntos, estilo: e.clone(), desde: None });
        }
    }
}
/// Cómo de gruesa va la línea de una firma a mano en ese cuadro: crece con ella, como al estirarla después.
pub fn grosor_de_mano(e: &Estilo, forma: f32, c: [f32; 4]) -> f32 {
    (e.grosor * (c[2] - c[0]) / ancho_de_mano(forma)).max(0.4)
}
