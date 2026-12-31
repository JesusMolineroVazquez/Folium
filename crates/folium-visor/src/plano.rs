//! Dónde cae cada página cuando van una debajo de otra. Las medidas están en puntos; la separación entre páginas, también, para que
//! ampliar sea solo multiplicar.

/// Lo que se deja entre páginas y alrededor.
pub const HUECO: f64 = 9.0;

pub struct Plano {
    medidas: Vec<(f32, f32)>,
    /// Dónde empieza cada página, y al final el alto de todo.
    y: Vec<f64>,
    ancho: f64,
}

impl Plano {
    /// Todas las páginas como la primera, hasta que se sepan de verdad.
    pub fn nuevo(n: usize, primera: (f64, f64)) -> Plano {
        let mut p = Plano { medidas: vec![(primera.0 as f32, primera.1 as f32); n], y: vec![], ancho: 0.0 };
        p.coloca();
        p
    }
    pub fn de(medidas: Vec<(f32, f32)>) -> Plano {
        let mut p = Plano { medidas, y: vec![], ancho: 0.0 };
        p.coloca();
        p
    }
    fn coloca(&mut self) {
        let mut y = HUECO;
        self.y.clear();
        self.y.reserve(self.medidas.len() + 1);
        self.ancho = 0.0;
        for m in &self.medidas {
            self.y.push(y);
            y += m.1 as f64 + HUECO;
            self.ancho = self.ancho.max(m.0 as f64);
        }
        self.y.push(y);
    }
    pub fn paginas(&self) -> usize {
        self.medidas.len()
    }
    pub fn medidas(&self, i: usize) -> (f64, f64) {
        self.medidas.get(i).map_or((612.0, 792.0), |m| (m.0 as f64, m.1 as f64))
    }
    /// Lo que mide todo, con los márgenes.
    pub fn total(&self) -> (f64, f64) {
        (self.ancho + 2.0 * HUECO, *self.y.last().unwrap_or(&0.0))
    }
    /// La esquina de una página: (x, y), con todas centradas a lo ancho.
    pub fn esquina(&self, i: usize) -> (f64, f64) {
        (HUECO + (self.ancho - self.medidas(i).0) / 2.0, self.y.get(i).copied().unwrap_or(0.0))
    }
    /// La página que hay a esa altura, o la que empieza después si cae en un hueco.
    pub fn en(&self, y: f64) -> usize {
        let n = self.medidas.len();
        let i = self.y[..n].partition_point(|v| *v <= y).saturating_sub(1);
        if i + 1 < n && y > self.y[i] + self.medidas[i].1 as f64 {
            i + 1
        } else {
            i
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn colocacion() {
        let p = Plano::de(vec![(100.0, 200.0), (300.0, 50.0), (100.0, 100.0)]);
        assert_eq!(p.esquina(0), (HUECO + 100.0, HUECO));
        assert_eq!(p.esquina(1), (HUECO, 2.0 * HUECO + 200.0));
        assert_eq!(p.total(), (300.0 + 2.0 * HUECO, 350.0 + 4.0 * HUECO));
        assert_eq!(p.en(0.0), 0);
        assert_eq!(p.en(HUECO + 199.0), 0);
        assert_eq!(p.en(HUECO + 201.0), 1);
        assert_eq!(p.en(1e9), 2);
    }
}
