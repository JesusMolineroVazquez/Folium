//! Hacer flechas, recuadros, nubes y medidas con el ratón, y llevar a otro sitio un punto de las que ya están puestas.
use super::encima::Trazo;
use super::*;
use crate::encima::endereza;
use folium_core::anota::{self, Clase, Escala, Estilo, Punto};
use folium_core::enganche::Enganche;

/// La figura que se está haciendo. El punto que se lleva con el ratón es casi siempre el último.
pub(super) struct Figura {
    pub pagina: usize,
    pub clase: Clase,
    pub puntos: Vec<Punto>,
    pub estilo: Estilo,
    lleva: usize,
    /// Si es una que ya estaba puesta y se le está moviendo un punto, cuál.
    de: Option<u64>,
    /// Un área que se hace arrastrando de una esquina a la otra.
    cuadro: bool,
    /// Al soltar ahí, queda cerrada.
    cierra: bool,
    iman: Option<Enganche>,
}
/// Lo que ven de lejos los imanes, en píxeles del 100 %: el de las líneas del plano, y el del primer punto, que cierra un área.
const IMAN: f64 = 10.0;
const CIERRE: f64 = 16.0;
/// Lo que mide un punto que se puede coger.
const PUNTA: f64 = 4.0;
/// A menos de esto, dos clics son en el mismo sitio.
const MISMO: f64 = 4.0;

impl Vista {
    /// Empieza una figura ahí. Falso si no es en una página.
    pub fn empieza_figura(&mut self, x: f64, y: f64, clase: Clase, e: &Estilo) -> bool {
        let Some(i) = self.pagina_en(x, y) else { return false };
        let mut p = self.punto_en(i, x, y);
        if clase.mide() {
            p = self.al_iman(i, p, None).map_or(p, |q| q.0);
        }
        self.apuntado = None;
        self.figura = Some(Figura { pagina: i, clase, puntos: vec![p, p], estilo: e.clone(), lleva: 1, de: None, cuadro: false, cierra: false, iman: None });
        true
    }
    /// Coge un punto de una flecha o una medida que ya está puesta, para llevarlo a otro sitio.
    pub fn empieza_punta(&mut self, i: usize, id: u64, cual: usize) -> bool {
        let Some(n) = self.nota(i, id).filter(|n| !n.fija) else { return false };
        let puntos = puntas(&n);
        if cual >= puntos.len() {
            return false;
        }
        let estilo = Estilo { color: n.color.unwrap_or_default(), grosor: n.grosor, ..Default::default() };
        self.figura = Some(Figura { pagina: i, clase: n.clase, puntos, estilo, lleva: cual, de: Some(id), cuadro: false, cierra: false, iman: None });
        true
    }
    /// Lleva ahí el punto que se está poniendo; `recto`, en horizontal, en vertical o en diagonal, y sin hacer caso del imán.
    pub fn sigue_figura(&mut self, x: f64, y: f64, recto: bool) {
        let Some(f) = &self.figura else { return };
        let (k, n) = (f.lleva, f.puntos.len());
        let mut p = self.punto_en(f.pagina, x, y);
        let antes = if f.cuadro { f.puntos[0] } else { f.puntos[if k > 0 { k - 1 } else { 1 }] };
        let (mut cierra, mut iman) = (false, None);
        match f.clase {
            c if c.mide() => {
                let (primero, cerca) = (f.puntos[0], self.holgura(CIERRE));
                if c == Clase::Area && n > 3 && f.de.is_none() && !f.cuadro && lejos(p, primero) < cerca {
                    (p, cierra) = (primero, true);
                } else if let Some((q, e)) = (!recto).then(|| self.al_iman(f.pagina, p, (!f.cuadro).then_some(antes))).flatten() {
                    (p, iman) = (q, Some(e));
                } else if !f.cuadro {
                    p = endereza(antes, p, recto);
                    // a la altura del primero, el lado que cierra también sale derecho
                    if c == Clase::Area && n > 3 && f.de.is_none() {
                        let cerca = self.holgura(MISMO);
                        for j in [0, 1] {
                            if p[j] != antes[j] && (p[j] - primero[j]).abs() < cerca {
                                p[j] = primero[j];
                            }
                        }
                    }
                }
            }
            Clase::Flecha if recto => p = endereza(antes, p, true),
            Clase::Recuadro | Clase::Nube if recto => {
                let l = (p[0] - antes[0]).abs().max((p[1] - antes[1]).abs());
                p = [antes[0] + l.copysign(p[0] - antes[0]), antes[1] + l.copysign(p[1] - antes[1])];
            }
            _ => {}
        }
        let f = self.figura.as_mut().unwrap();
        (f.cierra, f.iman) = (cierra, iman);
        if f.cuadro {
            let a = f.puntos[0];
            f.puntos = vec![a, [p[0], a[1]], p, [a[0], p[1]]];
        } else {
            f.puntos[k] = p;
        }
    }
    /// Un área que se empieza arrastrando es un cuadro de esquina a esquina. Si se vuelve donde se empezó, deja de serlo.
    pub fn a_cuadro(&mut self, si: bool) {
        let Some(f) = self.figura.as_mut().filter(|f| f.clase == Clase::Area && f.de.is_none() && (f.cuadro || f.puntos.len() == 2)) else { return };
        if f.cuadro && !si {
            f.puntos = vec![f.puntos[0]; 2];
        }
        f.cuadro = si;
    }
    pub fn es_cuadro(&self) -> bool {
        self.figura.as_ref().is_some_and(|f| f.cuadro)
    }
    /// Deja fijo el punto que se lleva y sigue con otro. Falso si con eso ya está: se ha vuelto al primero, o se ha repetido el de antes.
    pub fn fija_punto(&mut self) -> bool {
        let cerca = self.holgura(MISMO);
        let Some(f) = &mut self.figura else { return false };
        if f.cuadro {
            let (a, b) = (f.puntos[0], f.puntos[2]);
            // tan estrecho no es un cuadro: se ha arrastrado el primer lado
            if (a[0] - b[0]).abs().min((a[1] - b[1]).abs()) >= 2.0 * cerca {
                return false;
            }
            (f.puntos, f.lleva, f.cuadro) = (vec![a, b, b], 2, false);
            return true;
        }
        let n = f.puntos.len();
        let p = f.puntos[n - 1];
        let repetido = lejos(p, f.puntos[n - 2]) < cerca;
        if f.cierra || repetido && n > faltan(f.clase) {
            f.puntos.pop();
            return false;
        }
        if !repetido {
            f.puntos.push(p);
            f.lleva = n;
        }
        true
    }
    /// Da por hecha un área o un recorrido con los puntos que ya están puestos, sin el que se lleva. Falso si aún faltan.
    pub fn acaba_figura(&mut self) -> bool {
        let Some(f) = self.figura.as_mut().filter(|f| f.puntos.len() > faltan(f.clase) && !f.cuadro && f.de.is_none()) else { return false };
        f.puntos.pop();
        true
    }
    /// ¿Hay bastantes puntos puestos para darla por hecha?
    pub fn se_acaba(&self) -> bool {
        self.figura.as_ref().is_some_and(|f| f.puntos.len() > faltan(f.clase) && !f.cuadro && f.de.is_none())
    }
    /// Quita el último punto puesto; si no quedaba otro, deja la figura. Falso si no se estaba haciendo ninguna por puntos.
    pub fn quita_punto(&mut self) -> bool {
        let Some(f) = self.figura.as_mut().filter(|f| f.de.is_none() && !f.cuadro) else { return false };
        let n = f.puntos.len();
        if n < 3 {
            self.figura = None;
        } else {
            f.puntos.remove(n - 2);
            f.lleva = n - 2;
            f.cierra = false;
        }
        true
    }
    /// La figura que se está haciendo: en qué página, qué es y por dónde pasa.
    pub fn figura(&self) -> Option<(usize, Clase, &[Punto])> {
        self.figura.as_ref().map(|f| (f.pagina, f.clase, &f.puntos[..]))
    }
    /// Lo que se va midiendo, a esa escala, y por dónde va el ratón.
    pub fn midiendo(&self, e: &Escala) -> Option<(String, [f64; 2])> {
        let f = self.figura.as_ref().filter(|f| f.clase.mide())?;
        let t = if f.de.is_some() || f.cierra {
            let p = if f.cierra { &f.puntos[..f.puntos.len() - 1] } else { &f.puntos };
            anota::medida(self.libro.doc(), f.pagina, f.clase, p, e)?.replace('\n', " · ")
        } else {
            anota::midiendo(self.libro.doc(), f.pagina, f.clase, &f.puntos, f.cuadro, e)?
        };
        let u = f.puntos[if f.cuadro { 2 } else { f.lleva }];
        let c = self.en_ventana(f.pagina, [u[0], u[1], u[0], u[1]]);
        Some((t, [c[0], c[1]]))
    }
    pub fn deja_figura(&mut self) {
        self.figura = None;
        self.apuntado = None;
    }
    /// La deja puesta, y dice en qué página y cuál es. Las medidas necesitan una escala. Nada si no se ha podido.
    pub fn pon_figura(&mut self, escala: Option<&Escala>) -> Option<(usize, u64)> {
        let f = self.figura.take()?;
        let i = f.pagina;
        let id = self.libro.cambia(|d| match (f.de, escala) {
            (Some(id), _) => anota::mueve_punto(d, i, id, f.lleva, f.puntos[f.lleva]),
            (_, Some(s)) => anota::mide(d, i, f.clase, &f.puntos, s, &f.estilo),
            _ => anota::figura(d, i, f.clase, &f.puntos, &f.estilo),
        })?;
        // se sigue viendo mientras sale en su tesela
        let desde = Some(self.libro.version(i));
        let lineas = anota::lineas(f.clase, &f.puntos, f.estilo.grosor);
        self.trazos.extend(lineas.into_iter().map(|puntos| Trazo { pagina: i, puntos, estilo: f.estilo.clone(), desde }));
        Some((i, id))
    }

    // ---- el imán ----

    /// Lo que hay cerca de un punto: una esquina de lo que se está haciendo, o una del plano, o una de sus líneas.
    fn al_iman(&self, i: usize, p: Punto, desde: Option<Punto>) -> Option<(Punto, Enganche)> {
        if !self.iman {
            return None;
        }
        let r = self.holgura(IMAN);
        let suyo = self.libro.engancha(i, p, r, desde);
        if !self.libro.iman_listo(i) {
            self.prepara_iman(i);
        }
        suyo
    }
    fn prepara_iman(&self, i: usize) {
        if self.leyendo.swap(i, Ordering::Relaxed) != i {
            let (l, a, ya) = (self.libro.clone(), self.avisa.clone(), self.leyendo.clone());
            std::thread::spawn(move || {
                l.prepara_iman(i);
                let _ = ya.compare_exchange(i, usize::MAX, Ordering::Relaxed, Ordering::Relaxed);
                a();
            });
        }
    }
    /// Señala a qué se engancharía ahí el primer punto de una medida. Verdadero si hay que volver a pintar.
    pub fn apunta(&mut self, x: f64, y: f64) -> bool {
        let i = self.pagina_en(x, y).filter(|_| self.figura.is_none());
        let va = i.and_then(|i| self.al_iman(i, self.punto_en(i, x, y), None).map(|q| (i, q.0, q.1)));
        let cambia = va != self.apuntado;
        self.apuntado = va;
        cambia
    }
    pub fn deja_de_apuntar(&mut self) -> bool {
        self.apuntado.take().is_some()
    }

    // ---- los puntos de lo ya puesto ----

    /// Cuál de los puntos de la figura elegida hay ahí.
    pub fn punta_en(&self, x: f64, y: f64) -> Option<usize> {
        let (i, v) = self.puntas.as_ref().filter(|_| self.marco.is_some())?;
        let c = v.iter().map(|p| {
            let c = self.en_ventana(*i, [p[0], p[1], p[0], p[1]]);
            (c[0] - x).hypot(c[1] - y)
        });
        c.enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).filter(|c| c.1 <= 2.5 * PUNTA * self.normal).map(|c| c.0)
    }

    // ---- pintar ----

    pub(super) fn pinta_figura(&self, sal: &mut [u32], se_ve: impl Fn(usize) -> bool) {
        if let Some((i, v)) = self.puntas.as_ref().filter(|p| se_ve(p.0) && self.marco.is_some() && self.figura.is_none()) {
            v.iter().for_each(|p| self.bola(sal, *i, *p, PUNTA, AZUL));
        }
        if let Some((i, p, e)) = self.apuntado.filter(|a| se_ve(a.0)) {
            self.senal(sal, i, p, e);
        }
        let Some(f) = self.figura.as_ref().filter(|f| se_ve(f.pagina)) else { return };
        let p = if f.cierra { &f.puntos[..f.puntos.len() - 1] } else { &f.puntos[..] };
        if f.clase == Clase::Area && p.len() > 2 {
            self.rellena(sal, f.pagina, p, f.estilo.color);
        }
        // el lado que falta para cerrarla, a trozos hasta que se cierre
        let abierta = f.clase == Clase::Area && !f.cuadro && !f.cierra && f.de.is_none();
        let clase = if abierta { Clase::Otra } else { f.clase };
        for puntos in anota::lineas(clase, p, f.estilo.grosor) {
            self.traza(sal, &Trazo { pagina: f.pagina, puntos, estilo: f.estilo.clone(), desde: None });
        }
        if abierta && p.len() > 2 {
            let paso = self.holgura(6.0);
            let (a, b) = (p[p.len() - 1], p[0]);
            let l = lejos(a, b);
            let en = |t: f32| [a[0] + (b[0] - a[0]) * t / l, a[1] + (b[1] - a[1]) * t / l];
            let fina = Estilo { grosor: f.estilo.grosor * 0.6, ..f.estilo.clone() };
            for k in 0..((l / paso / 2.0) as usize).min(2000) {
                let t = k as f32 * 2.0 * paso;
                self.traza(sal, &Trazo { pagina: f.pagina, puntos: vec![en(t), en(t + paso)], estilo: fina.clone(), desde: None });
            }
        }
        if !f.clase.mide() {
            return;
        }
        for (k, q) in p.iter().enumerate() {
            if k != f.lleva || f.cuadro {
                self.bola(sal, f.pagina, *q, if k == 0 && f.clase == Clase::Area && p.len() > 2 { 1.4 * PUNTA } else { 0.75 * PUNTA }, f.estilo.color);
            }
        }
        if f.cierra {
            self.bola(sal, f.pagina, p[0], 2.2 * PUNTA, AZUL);
        }
        if let Some(e) = f.iman {
            self.senal(sal, f.pagina, f.puntos[if f.cuadro { 2 } else { f.lleva }], e);
        }
    }
    /// Un punto de una página, redondo y de un tamaño que no cambia con el zoom: blanco con el borde de un color.
    fn bola(&self, sal: &mut [u32], i: usize, p: Punto, radio: f64, color: [u8; 3]) {
        let g = |r: f64| Estilo { grosor: 2.0 * self.holgura(r), ..Default::default() };
        let t = |estilo| Trazo { pagina: i, puntos: vec![p], estilo, desde: None };
        self.traza(sal, &t(Estilo { color, ..g(radio) }));
        self.traza(sal, &t(Estilo { color: [0xFF; 3], ..g(radio - 1.5) }));
    }
    /// A qué se ha enganchado: un cuadro en una esquina, un aspa en una línea.
    fn senal(&self, sal: &mut [u32], i: usize, p: Punto, e: Enganche) {
        let r = self.holgura(5.5);
        let q = |x: f32, y: f32| [p[0] + x * r, p[1] + y * r];
        let v = match e {
            Enganche::Esquina => vec![vec![q(-1.0, -1.0), q(1.0, -1.0), q(1.0, 1.0), q(-1.0, 1.0), q(-1.0, -1.0)]],
            Enganche::Linea => vec![vec![q(-1.0, -1.0), q(1.0, 1.0)], vec![q(-1.0, 1.0), q(1.0, -1.0)]],
        };
        for puntos in v {
            self.traza(sal, &Trazo { pagina: i, puntos, estilo: Estilo { color: AZUL, grosor: self.holgura(2.0), ..Default::default() }, desde: None });
        }
    }
    /// Tiñe lo de dentro de un polígono, dejando ver lo de debajo.
    fn rellena(&self, sal: &mut [u32], i: usize, p: &[Punto], color: [u8; 3]) {
        let v: Vec<(f64, f64)> = p.iter().map(|p| self.en_ventana(i, [p[0], p[1], p[0], p[1]])).map(|c| (c[0], c[1])).collect();
        let (y0, y1) = v.iter().fold((f64::MAX, f64::MIN), |c, p| (c.0.min(p.1), c.1.max(p.1)));
        let c = color.map(|c| c as u32 * 3 / 20);
        let mut cortes = vec![];
        for y in y0.clamp(0.0, self.h as f64) as usize..y1.clamp(0.0, self.h as f64) as usize {
            let m = y as f64 + 0.5;
            cortes.clear();
            for k in 0..v.len() {
                let (a, b) = (v[k], v[(k + 1) % v.len()]);
                if (a.1 > m) != (b.1 > m) {
                    cortes.push(a.0 + (m - a.1) / (b.1 - a.1) * (b.0 - a.0));
                }
            }
            cortes.sort_by(f64::total_cmp);
            for t in cortes.as_chunks::<2>().0 {
                let [x0, x1] = t.map(|x| x.round().clamp(0.0, self.w as f64) as usize);
                for o in &mut sal[y * self.w..][x0..x1] {
                    let f = |s: u32, c: u32| ((*o >> s & 255) * 17 / 20 + c) << s;
                    *o = 0xFF000000 | f(16, c[0]) | f(8, c[1]) | f(0, c[2]);
                }
            }
        }
    }
}
const AZUL: [u8; 3] = [0x1F, 0x6F, 0xEB];

fn lejos(a: Punto, b: Punto) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
/// Con cuántos puntos puestos vale ya una figura.
fn faltan(c: Clase) -> usize {
    if c == Clase::Area { 3 } else { 2 }
}
/// Los puntos que se le pueden mover a algo ya puesto: los extremos de una flecha y los vértices de una medida.
pub fn puntas(n: &anota::Anotacion) -> Vec<Punto> {
    let mut v = if n.clase.mide() || n.clase == Clase::Flecha { n.trazos.first().cloned().unwrap_or_default() } else { vec![] };
    if n.clase == Clase::Area && v.len() > 3 && v.first() == v.last() {
        v.pop();
    }
    v
}
