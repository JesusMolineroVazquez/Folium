//! Dónde cae cada página cuando van una debajo de otra, o de dos en dos. Las medidas están en puntos; la separación entre páginas,
//! también, para que ampliar sea solo multiplicar.
use std::ops::Range;

/// Lo que se deja entre páginas y alrededor.
pub const HUECO: f64 = 9.0;
/// Lo que se deja entre las dos páginas que van juntas.
const LOMO: f64 = 2.0;

/// Cuántas páginas van en cada fila.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Reparto {
    /// De dos en dos, como un libro abierto.
    pub doble: bool,
    /// La primera va sola, a la derecha, como la portada de un libro.
    pub portada: bool,
}
impl Reparto {
    /// La fila en que va una página.
    pub fn fila(&self, i: usize) -> usize {
        match (self.doble, self.portada) {
            (false, _) => i,
            (_, false) => i / 2,
            _ => i.div_ceil(2),
        }
    }
    /// Las páginas de una fila, de las `n` que hay.
    pub fn paginas(&self, f: usize, n: usize) -> Range<usize> {
        let (a, b) = match (self.doble, self.portada) {
            (false, _) => (f, f + 1),
            (_, false) => (2 * f, 2 * f + 2),
            _ => ((2 * f).saturating_sub(1), 2 * f + 1),
        };
        a.min(n)..b.min(n)
    }
    /// Va a la derecha del lomo.
    fn derecha(&self, i: usize) -> bool {
        self.doble && (i % 2 == 1) != self.portada
    }
}

pub struct Plano {
    medidas: Vec<(f32, f32)>,
    reparto: Reparto,
    /// Dónde empieza cada fila, y al final el alto de todo.
    y: Vec<f64>,
    /// La página más ancha.
    ancho: f64,
}

impl Plano {
    /// Todas las páginas como la primera, hasta que se sepan de verdad.
    pub fn nuevo(n: usize, primera: (f64, f64)) -> Plano {
        Plano::de(vec![(primera.0 as f32, primera.1 as f32); n], Reparto::default())
    }
    pub fn de(medidas: Vec<(f32, f32)>, reparto: Reparto) -> Plano {
        let n = medidas.len();
        let filas = if n == 0 { 0 } else { reparto.fila(n - 1) + 1 };
        let mut p = Plano { medidas, reparto, y: Vec::with_capacity(filas + 1), ancho: 0.0 };
        let mut y = HUECO;
        for f in 0..filas {
            p.y.push(y);
            let m = &p.medidas[reparto.paginas(f, n)];
            y += m.iter().fold(0.0f64, |a, m| a.max(m.1 as f64)) + HUECO;
            p.ancho = m.iter().fold(p.ancho, |a, m| a.max(m.0 as f64));
        }
        p.y.push(y);
        p
    }
    pub fn reparto(&self) -> Reparto {
        self.reparto
    }
    pub fn paginas(&self) -> usize {
        self.medidas.len()
    }
    pub fn medidas(&self, i: usize) -> (f64, f64) {
        self.medidas.get(i).map_or((612.0, 792.0), |m| (m.0 as f64, m.1 as f64))
    }
    /// Lo que mide todo, con los márgenes.
    pub fn total(&self) -> (f64, f64) {
        let w = if self.reparto.doble { 2.0 * self.ancho + LOMO } else { self.ancho };
        (w + 2.0 * HUECO, *self.y.last().unwrap_or(&0.0))
    }
    pub fn filas(&self) -> usize {
        self.y.len() - 1
    }
    pub fn fila(&self, i: usize) -> usize {
        self.reparto.fila(i)
    }
    /// Las páginas de una fila.
    pub fn de_fila(&self, f: usize) -> Range<usize> {
        self.reparto.paginas(f, self.medidas.len())
    }
    /// Dónde empieza y dónde acaba una fila, sin los huecos.
    pub fn tramo(&self, f: usize) -> (f64, f64) {
        let y = self.y.get(f).copied().unwrap_or(0.0);
        (y, self.y.get(f + 1).map_or(y, |s| s - HUECO))
    }
    /// La esquina de una página: (x, y), con las filas centradas a lo ancho.
    pub fn esquina(&self, i: usize) -> (f64, f64) {
        let y = self.y.get(self.reparto.fila(i)).copied().unwrap_or(0.0);
        let w = self.medidas(i).0;
        let x = match (self.reparto.doble, self.reparto.derecha(i)) {
            (false, _) => (self.ancho - w) / 2.0,
            (_, false) => self.ancho - w,
            _ => self.ancho + LOMO,
        };
        (HUECO + x, y)
    }
    /// La primera página de la fila que hay a esa altura, o de la que empieza después si cae en un hueco.
    pub fn en(&self, y: f64) -> usize {
        let n = self.filas();
        let f = self.y[..n].partition_point(|v| *v <= y).saturating_sub(1);
        let f = if f + 1 < n && y > self.tramo(f).1 { f + 1 } else { f };
        self.de_fila(f).start
    }
    /// De la fila de la página `i`, la que queda a esa anchura.
    pub fn al_lado(&self, i: usize, x: f64) -> usize {
        let r = self.de_fila(self.fila(i));
        r.clone().rev().find(|j| x >= self.esquina(*j).0 - LOMO / 2.0).unwrap_or(r.start)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn colocacion() {
        let p = Plano::de(vec![(100.0, 200.0), (300.0, 50.0), (100.0, 100.0)], Reparto::default());
        assert_eq!(p.esquina(0), (HUECO + 100.0, HUECO));
        assert_eq!(p.esquina(1), (HUECO, 2.0 * HUECO + 200.0));
        assert_eq!(p.total(), (300.0 + 2.0 * HUECO, 350.0 + 4.0 * HUECO));
        assert_eq!(p.en(0.0), 0);
        assert_eq!(p.en(HUECO + 199.0), 0);
        assert_eq!(p.en(HUECO + 201.0), 1);
        assert_eq!(p.en(1e9), 2);
        assert_eq!(p.al_lado(1, 0.0), 1);
    }
    #[test]
    fn de_dos_en_dos() {
        let m = vec![(100.0, 200.0), (80.0, 50.0), (100.0, 100.0)];
        let p = Plano::de(m.clone(), Reparto { doble: true, portada: false });
        assert_eq!((p.filas(), p.de_fila(0), p.de_fila(1)), (2, 0..2, 2..3));
        // pegadas al lomo por los dos lados
        assert_eq!(p.esquina(0), (HUECO, HUECO));
        assert_eq!(p.esquina(1), (HUECO + 100.0 + LOMO, HUECO));
        assert_eq!(p.esquina(2), (HUECO, 2.0 * HUECO + 200.0));
        assert_eq!(p.total(), (200.0 + LOMO + 2.0 * HUECO, 300.0 + 3.0 * HUECO));
        assert_eq!((p.en(100.0), p.al_lado(0, 50.0), p.al_lado(0, 150.0), p.al_lado(2, 150.0)), (0, 0, 1, 2));
        let p = Plano::de(m, Reparto { doble: true, portada: true });
        assert_eq!((p.filas(), p.de_fila(0), p.de_fila(1)), (2, 0..1, 1..3));
        assert_eq!(p.esquina(0), (HUECO + 100.0 + LOMO, HUECO));
        assert_eq!(p.esquina(1), (HUECO + 20.0, 2.0 * HUECO + 200.0));
        assert_eq!((p.al_lado(0, 5.0), p.al_lado(1, 5.0), p.al_lado(1, 190.0)), (0, 1, 2));
        assert_eq!((0..5).map(|i| p.fila(i)).collect::<Vec<_>>(), [0, 1, 1, 2, 2]);
    }
}
