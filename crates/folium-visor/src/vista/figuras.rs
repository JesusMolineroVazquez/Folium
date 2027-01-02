//! Hacer flechas, recuadros, nubes y medidas con el ratón.
use super::encima::{Figura, Trazo};
use super::*;
use folium_core::anota::{self, Clase, Escala, Estilo, Punto};

/// Lo que se puede torcer un lado, en grados, para que se ponga derecho solo al medir.
const TORCIDO: f32 = 1.5;

/// Lleva `b` a la horizontal, la vertical o la diagonal de `a` que tenga más cerca; si no se pide, solo a las dos primeras y si ya casi
/// está en ellas.
fn endereza(a: Punto, b: Punto, pedido: bool) -> Punto {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let g = dy.atan2(dx).to_degrees();
    let paso = if pedido { 45.0 } else { 90.0 };
    let r = (g / paso).round() * paso;
    if !pedido && (g - r).abs() > TORCIDO {
        return b;
    }
    let (s, c) = r.to_radians().sin_cos();
    let l = dx * c + dy * s;
    [a[0] + l * c, a[1] + l * s]
}

impl Vista {
    /// Empieza una figura ahí. Falso si no es en una página.
    pub fn empieza_figura(&mut self, x: f64, y: f64, clase: Clase, e: &Estilo) -> bool {
        let Some(i) = self.pagina_en(x, y) else { return false };
        let p = self.punto_en(i, x, y);
        self.figura = Some(Figura { pagina: i, clase, puntos: vec![p, p], estilo: e.clone() });
        true
    }
    /// Lleva ahí el último punto; `recto`, en horizontal, en vertical o en diagonal.
    pub fn sigue_figura(&mut self, x: f64, y: f64, recto: bool) {
        let Some(f) = &self.figura else { return };
        let mut p = self.punto_en(f.pagina, x, y);
        let antes = f.puntos[f.puntos.len() - 2];
        match f.clase {
            Clase::Distancia | Clase::Area => p = endereza(antes, p, recto),
            Clase::Flecha if recto => p = endereza(antes, p, true),
            Clase::Recuadro | Clase::Nube if recto => {
                let l = (p[0] - antes[0]).abs().max((p[1] - antes[1]).abs());
                p = [antes[0] + l.copysign(p[0] - antes[0]), antes[1] + l.copysign(p[1] - antes[1])];
            }
            _ => {}
        }
        *self.figura.as_mut().unwrap().puntos.last_mut().unwrap() = p;
    }
    /// Deja fijo el último punto de un área y sigue con otro. Falso si era el primero, o el de antes, y ya está cerrada.
    pub fn fija_punto(&mut self) -> bool {
        let cerca = self.holgura(8.0);
        let Some(f) = &mut self.figura else { return false };
        let n = f.puntos.len();
        let (p, junto) = (f.puntos[n - 1], |a: Punto, b: Punto| (a[0] - b[0]).hypot(a[1] - b[1]) < cerca);
        if n > 2 && (junto(p, f.puntos[0]) || junto(p, f.puntos[n - 2])) {
            f.puntos.pop();
            return false;
        }
        if !junto(p, f.puntos[n - 2]) {
            f.puntos.push(p);
        }
        true
    }
    /// La figura que se está haciendo: en qué página, qué es y por dónde pasa.
    pub fn figura(&self) -> Option<(usize, Clase, &[Punto])> {
        self.figura.as_ref().map(|f| (f.pagina, f.clase, &f.puntos[..]))
    }
    pub fn deja_figura(&mut self) {
        self.figura = None;
    }
    /// La deja puesta, y dice en qué página y cuál es. Las medidas necesitan una escala. Nada si no se ha podido.
    pub fn pon_figura(&mut self, escala: Option<&Escala>) -> Option<(usize, u64)> {
        let f = self.figura.take()?;
        let i = f.pagina;
        let id = self.libro.cambia(|d| match escala {
            Some(s) => anota::mide(d, i, f.clase, &f.puntos, s, &f.estilo),
            None => anota::figura(d, i, f.clase, &f.puntos, &f.estilo),
        })?;
        // se sigue viendo mientras sale en su tesela
        let desde = Some(self.libro.version(i));
        let lineas = anota::lineas(f.clase, &f.puntos, f.estilo.grosor);
        self.trazos.extend(lineas.into_iter().map(|puntos| Trazo { pagina: i, puntos, estilo: f.estilo.clone(), desde }));
        Some((i, id))
    }
}
