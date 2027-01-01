//! Cómo se mira una página: qué trozo de ella y con cuántos cuartos de vuelta. El motor da siempre la página entera y derecha; aquí se
//! pasa de una cosa a la otra.
use folium_core::hoja::M;

/// Las cajas van en estas partes de punto: así se pueden comparar y usar de clave.
const PARTES: f64 = 64.0;

/// Una página mirada de una manera. Por omisión, entera y derecha.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Mira {
    /// Cuartos de vuelta hacia la derecha.
    pub giro: u8,
    /// Lo que se ve de la página sin girar, en 64avos de punto: izquierda, arriba, derecha y abajo. Todo a cero, la página entera.
    pub caja: [i32; 4],
}

impl Mira {
    pub fn nueva(giro: u8, caja: Option<[f64; 4]>) -> Mira {
        Mira { giro: giro % 4, caja: caja.map_or([0; 4], |c| c.map(|v| (v * PARTES).round() as i32)) }
    }
    pub fn entera(&self) -> bool {
        self.caja[2] <= self.caja[0] || self.caja[3] <= self.caja[1]
    }
    /// Lo que se ve, en puntos de la página, que mide `m`.
    fn marco(&self, m: (f64, f64)) -> [f64; 4] {
        if self.entera() {
            [0.0, 0.0, m.0, m.1]
        } else {
            self.caja.map(|v| v as f64 / PARTES)
        }
    }
    /// Lo que mide lo que se ve, ya girado.
    pub fn medidas(&self, m: (f64, f64)) -> (f64, f64) {
        let c = self.marco(m);
        let (w, h) = (c[2] - c[0], c[3] - c[1]);
        if self.giro % 2 == 1 {
            (h, w)
        } else {
            (w, h)
        }
    }
    /// De puntos de la página a puntos de lo que se ve.
    pub fn matriz(&self, m: (f64, f64)) -> M {
        let c = self.marco(m);
        match self.giro % 4 {
            1 => M::new(0.0, 1.0, -1.0, 0.0, c[3], -c[0]),
            2 => M::new(-1.0, 0.0, 0.0, -1.0, c[2], c[3]),
            3 => M::new(0.0, -1.0, 1.0, 0.0, -c[1], c[2]),
            _ => M::new(1.0, 0.0, 0.0, 1.0, -c[0], -c[1]),
        }
    }
    /// Dónde se ve un punto de la página.
    pub fn a(&self, m: (f64, f64), x: f64, y: f64) -> (f64, f64) {
        self.matriz(m).ap(x, y)
    }
    /// Qué punto de la página es uno de los que se ven.
    pub fn de(&self, m: (f64, f64), x: f64, y: f64) -> (f64, f64) {
        let c = self.marco(m);
        match self.giro % 4 {
            1 => (c[0] + y, c[3] - x),
            2 => (c[2] - x, c[3] - y),
            3 => (c[2] - y, c[1] + x),
            _ => (c[0] + x, c[1] + y),
        }
    }
    /// La parte `f` de lo que se ve, de arriba abajo, es esta otra parte mirando con `otra`.
    pub fn pasa(&self, otra: &Mira, m: (f64, f64), f: f64) -> f64 {
        if self == otra {
            return f;
        }
        let (w, h) = self.medidas(m);
        let (x, y) = self.de(m, w / 2.0, f * h);
        otra.a(m, x, y).1 / otra.medidas(m).1
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    const P: (f64, f64) = (600.0, 800.0);

    #[test]
    fn ida_y_vuelta() {
        for giro in 0..4 {
            for caja in [None, Some([50.0, 100.0, 500.0, 700.0])] {
                let m = Mira::nueva(giro, caja);
                for (x, y) in [(50.0, 100.0), (123.0, 456.0), (500.0, 700.0)] {
                    let (vx, vy) = m.a(P, x, y);
                    assert_eq!(m.de(P, vx, vy), (x, y), "{m:?}");
                }
            }
        }
    }
    #[test]
    fn esquinas() {
        let c = Some([50.0, 100.0, 500.0, 700.0]);
        assert_eq!(Mira::nueva(0, c).medidas(P), (450.0, 600.0));
        assert_eq!(Mira::nueva(1, c).medidas(P), (600.0, 450.0));
        // al girar a la derecha, lo de abajo a la izquierda queda arriba a la izquierda
        assert_eq!(Mira::nueva(1, c).a(P, 50.0, 700.0), (0.0, 0.0));
        assert_eq!(Mira::nueva(2, c).a(P, 500.0, 700.0), (0.0, 0.0));
        assert_eq!(Mira::nueva(3, c).a(P, 500.0, 100.0), (0.0, 0.0));
    }
    #[test]
    fn partes() {
        let (e, r) = (Mira::default(), Mira::nueva(0, Some([50.0, 200.0, 550.0, 600.0])));
        assert_eq!(e.pasa(&r, P, 0.5), 0.5);
        assert_eq!(e.pasa(&r, P, 0.25), 0.0);
        assert_eq!(r.pasa(&e, P, 1.0), 0.75);
        assert_eq!(e.pasa(&e, P, 0.3), 0.3);
    }
}
