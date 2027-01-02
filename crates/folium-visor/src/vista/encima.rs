//! Marcar, dibujar, rellenar y firmar sobre lo que se ve.
use super::*;
use folium_core::anota::{self, Anotacion, Clase, Estilo, Hecho, Punto};
use folium_core::doc::Doc;
use folium_core::formulario::{Campo, Tipo};

/// Un trazo que aún no sale en las teselas: el que se está haciendo, o uno recién puesto.
pub(super) struct Trazo {
    pub pagina: usize,
    pub puntos: Vec<Punto>,
    pub estilo: Estilo,
    /// Desde qué versión de la página sale ya dibujado.
    pub desde: Option<u32>,
}
/// El último dibujo, por si lo siguiente es parte de él.
pub(super) struct Dibujo {
    pagina: usize,
    id: u64,
    estilo: Estilo,
    version: u32,
}
/// La figura que se está haciendo. El último punto es el que se lleva con el ratón.
pub(super) struct Figura {
    pub pagina: usize,
    pub clase: Clase,
    pub puntos: Vec<Punto>,
    pub estilo: Estilo,
}
fn iguales(a: &Estilo, b: &Estilo) -> bool {
    (a.color, a.rotulador) == (b.color, b.rotulador) && a.grosor == b.grosor
}

impl Vista {
    /// Un punto de la ventana, en los de una página que puede no ser la que hay debajo.
    pub(super) fn punto_en(&self, i: usize, x: f64, y: f64) -> Punto {
        let e = self.plano.esquina(i);
        let m = self.libro.medidas(i);
        let (x, y) = self.mira(i).de(m, (self.x + x) / self.escala - e.0, (self.y + y) / self.escala - e.1);
        [x.clamp(0.0, m.0) as f32, y.clamp(0.0, m.1) as f32]
    }
    /// Dónde cae en la ventana un cuadro de una página: izquierda, arriba, derecha y abajo.
    pub fn en_ventana(&self, i: usize, c: [f32; 4]) -> [f64; 4] {
        let e = self.plano.esquina(i);
        let m = self.mira(i).matriz(self.libro.medidas(i));
        let p = |x: f32, y: f32| {
            let p = m.ap(x as f64, y as f64);
            ((e.0 + p.0) * self.escala - self.x, (e.1 + p.1) * self.escala - self.y)
        };
        let (a, b) = (p(c[0], c[1]), p(c[2], c[3]));
        [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]
    }
    /// Y al revés: qué cuadro de la página es uno de la ventana.
    pub fn en_pagina(&self, i: usize, c: [f64; 4]) -> [f32; 4] {
        let (a, b) = (self.punto_en(i, c[0], c[1]), self.punto_en(i, c[2], c[3]));
        [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]
    }
    /// La página que hay en un punto de la ventana. Nada si es en el hueco entre dos.
    pub fn pagina_en(&self, x: f64, y: f64) -> Option<usize> {
        self.visibles().iter().find(|(_, px, py, w, h)| x >= *px as f64 && y >= *py as f64 && x < (*px + *w as i64) as f64 && y < (*py + *h as i64) as f64).map(|q| q.0)
    }
    /// Lo que mide un píxel de la ventana del 100 %, en puntos de página.
    pub(super) fn holgura(&self, pixeles: f64) -> f32 {
        (pixeles * self.normal / self.escala) as f32
    }

    // ---- señalar ----

    /// La nota, el subrayado o el dibujo que hay ahí, si la página ya se ha leído.
    pub fn nota_en(&self, x: f64, y: f64) -> Option<(usize, Anotacion)> {
        let i = self.pagina_en(x, y)?;
        let p = self.punto_en(i, x, y);
        let e = self.libro.encima_hecho(i)?;
        e.notas.iter().rev().find(|a| a.toca(p[0], p[1], self.holgura(3.0))).map(|a| (i, a.clone()))
    }
    /// Una anotación, por su número.
    pub fn nota(&self, i: usize, id: u64) -> Option<Anotacion> {
        self.libro.encima(i).notas.iter().find(|a| a.id == id).cloned()
    }
    /// El campo que hay ahí, si se puede tocar.
    pub fn campo_en(&self, x: f64, y: f64) -> Option<(usize, Campo)> {
        let i = self.pagina_en(x, y)?;
        let p = self.punto_en(i, x, y);
        let e = self.libro.encima_hecho(i)?;
        e.campos.iter().rev().find(|c| se_toca(c) && p[0] >= c.caja[0] && p[0] <= c.caja[2] && p[1] >= c.caja[1] && p[1] <= c.caja[3]).map(|c| (i, c.clone()))
    }
    /// El campo que va detrás de ese, o delante, aunque sea en otra página cercana.
    pub fn campo_tras(&self, i: usize, id: u32, adelante: bool) -> Option<(usize, Campo)> {
        let mut i = i;
        let mut desde = Some(id);
        for _ in 0..20 {
            let e = self.libro.encima(i);
            let v: Vec<&Campo> = e.campos.iter().filter(|c| se_toca(c) && !matches!(c.tipo, Tipo::Firma { .. })).collect();
            let k = desde.take().and_then(|id| v.iter().position(|c| c.id == id));
            let c = match (k, adelante) {
                (Some(k), true) => v.get(k + 1),
                (Some(k), false) => k.checked_sub(1).and_then(|k| v.get(k)),
                (None, true) => v.first(),
                (None, false) => v.last(),
            };
            if let Some(c) = c {
                return Some((i, (*c).clone()));
            }
            i = if adelante { i + 1 } else { i.checked_sub(1)? };
            if i >= self.paginas() {
                break;
            }
        }
        None
    }
    /// Mueve lo justo para que se vea un cuadro de una página.
    pub fn ensena_caja(&mut self, i: usize, c: [f32; 4]) {
        if self.de_una && self.plano.fila(i) != self.fila {
            self.ve_a(i);
        }
        let c = self.en_ventana(i, c);
        let (w, h) = (self.w as f64, self.h as f64);
        let d = |a: f64, b: f64, l: f64| if a >= 0.03 * l && b <= 0.97 * l { 0.0 } else if b - a > 0.9 * l { a - 0.05 * l } else { (a + b - l) / 2.0 };
        self.desplaza(d(c[0], c[2], w), d(c[1], c[3], h));
    }

    // ---- cambiar ----

    /// Una orden de `folium_core::anota` sobre este documento.
    pub fn cambia(&mut self, f: impl FnOnce(&Doc) -> Option<Hecho> + Send) -> Option<u64> {
        self.libro.cambia(f)
    }
    /// Resalta, subraya o tacha lo seleccionado, y lo suelta. Falso si no había nada o no se ha podido.
    pub fn marca_seleccion(&mut self, clase: Clase, e: &Estilo) -> bool {
        let Some((a, b)) = self.seleccion() else { return false };
        let mut algo = false;
        // con una selección de medio libro no se acabaría nunca
        for i in (a.0..=b.0.min(self.paginas() - 1)).take(200) {
            let t = self.libro.texto(i);
            let q = t.cajas(if i == a.0 { a.1 } else { 0 }, if i == b.0 { b.1 } else { usize::MAX });
            algo |= !q.is_empty() && self.libro.cambia(|d| anota::sobre_texto(d, i, clase, &q, "", e)).is_some();
        }
        if algo {
            self.suelta();
        }
        algo
    }
    pub fn empieza_trazo(&mut self, x: f64, y: f64, e: &Estilo) -> bool {
        let Some(i) = self.pagina_en(x, y) else { return false };
        self.trazos.push(Trazo { pagina: i, puntos: vec![self.punto_en(i, x, y)], estilo: e.clone(), desde: None });
        true
    }
    pub fn sigue_trazo(&mut self, x: f64, y: f64) {
        let Some(t) = self.trazos.last().filter(|t| t.desde.is_none()) else { return };
        let p = self.punto_en(t.pagina, x, y);
        let v = &mut self.trazos.last_mut().unwrap().puntos;
        if v.last() != Some(&p) {
            v.push(p);
        }
    }
    /// Deja puesto el trazo que se estaba haciendo. Falso si no se ha podido.
    pub fn acaba_trazo(&mut self) -> bool {
        let Some(mut t) = self.trazos.pop_if(|t| t.desde.is_none()) else { return false };
        let i = t.pagina;
        // lo que se dibuja seguido es un solo dibujo, mientras no se haga otra cosa
        let sigue = self.dibujo.as_ref().filter(|d| d.pagina == i && d.version == self.libro.version(i) && iguales(&d.estilo, &t.estilo)).map(|d| d.id);
        let Some(id) = self.libro.cambia(|d| anota::dibuja(d, i, std::slice::from_ref(&t.puntos), &t.estilo, sigue)) else { return false };
        let version = self.libro.version(i);
        self.dibujo = Some(Dibujo { pagina: i, id, estilo: t.estilo.clone(), version });
        t.desde = Some(version);
        self.trazos.push(t);
        true
    }
    /// Deja el trazo que se estaba haciendo.
    pub fn deja_trazo(&mut self) {
        self.trazos.retain(|t| t.desde.is_some());
    }
    /// Borra el trazo, el subrayado o la figura que pasa por ahí.
    pub fn borra_en(&mut self, x: f64, y: f64) -> bool {
        let Some(i) = self.pagina_en(x, y) else { return false };
        let (p, k) = (self.punto_en(i, x, y), self.holgura(6.0));
        if !self.libro.encima(i).notas.iter().any(|a| !a.fija && a.toca(p[0], p[1], k)) {
            return false;
        }
        let trazo = self.libro.cambia(|d| anota::borra_trazo(d, i, p[0], p[1], k)).is_some();
        trazo || {
            let e = self.libro.encima(i);
            // las notas y las firmas se quitan una a una, que cuestan más de hacer
            let fina = |c: Clase| matches!(c, Clase::Flecha | Clase::Recuadro | Clase::Nube | Clase::Distancia | Clase::Area);
            let a = e.notas.iter().rev().find(|a| !a.fija && !matches!(a.clase, Clase::Nota | Clase::Firma | Clase::Dibujo | Clase::Otra) && a.toca(p[0], p[1], if fina(a.clase) { k } else { 0.0 }));
            a.is_some_and(|a| self.libro.cambia(|d| anota::quita(d, i, a.id)).is_some())
        }
    }
    /// Pone una nota ahí, y dice en qué página y cuál es.
    pub fn pon_nota(&mut self, x: f64, y: f64, texto: &str, e: &Estilo) -> Option<(usize, u64)> {
        let i = self.pagina_en(x, y)?;
        let p = self.punto_en(i, x, y);
        self.libro.cambia(|d| anota::pon_nota(d, i, p[0], p[1], texto, e)).map(|id| (i, id))
    }
    /// Un cuadro de `w` por `h` puntos con el centro ahí y dentro de la página.
    pub fn cuadro_en(&self, x: f64, y: f64, w: f32, h: f32) -> Option<(usize, [f32; 4])> {
        let i = self.pagina_en(x, y)?;
        let (p, m) = (self.punto_en(i, x, y), self.libro.medidas(i));
        let (pw, ph) = (m.0 as f32, m.1 as f32);
        let k = (pw * 0.9 / w).min(ph * 0.9 / h).min(1.0);
        let (w, h) = (w * k, h * k);
        let (x, y) = ((p[0] - w / 2.0).clamp(0.0, pw - w), (p[1] - h / 2.0).clamp(0.0, ph - h));
        Some((i, [x, y, x + w, y + h]))
    }
    /// Deshace lo último, o lo rehace, y lo enseña si no se ve. Falso si no hay nada.
    pub fn deshace(&mut self, atras: bool) -> bool {
        let v = if atras { self.libro.deshace() } else { self.libro.rehace() };
        let Some(v) = v else { return false };
        self.trazos.clear();
        self.figura = None;
        self.marco = None;
        if let Some(i) = v.first().filter(|i| **i < self.paginas()) {
            if self.visibles().iter().all(|q| q.0 != *i) {
                self.ve_a(*i);
            }
        }
        true
    }

    // ---- pintar ----

    /// Los campos que se pueden rellenar, los trazos que aún no salen en las teselas y el marco de lo elegido. `faltan`: las páginas a
    /// las que les falta alguna tesela.
    pub(super) fn pinta_encima(&mut self, sal: &mut [u32], ven: &[(usize, i64, i64, usize, usize)], faltan: &[usize]) {
        if self.campos {
            for q in ven {
                let Some(e) = self.libro.encima_hecho(q.0) else { continue };
                for c in e.campos.iter().filter(|c| se_toca(c) && !matches!(c.tipo, Tipo::Firma { firmada: true })) {
                    let c = self.en_ventana(q.0, c.caja);
                    self.tinta(sal, c, if self.noche { [0x1E, 0x2C, 0x48] } else { [0xDF, 0xEA, 0xFF] });
                }
            }
        }
        let (libro, ven_el) = (&self.libro, |i: usize| ven.iter().any(|q| q.0 == i));
        // ya sale en su tesela, o no se ve y cuando se vea ya estará
        self.trazos.retain(|t| t.desde.is_none_or(|d| ven_el(t.pagina) && faltan.contains(&t.pagina) && libro.version(t.pagina) >= d));
        for t in &self.trazos {
            self.traza(sal, t);
        }
        if let Some(f) = self.figura.as_ref().filter(|f| ven_el(f.pagina)) {
            for puntos in anota::lineas(f.clase, &f.puntos, f.estilo.grosor) {
                self.traza(sal, &Trazo { pagina: f.pagina, puntos, estilo: f.estilo.clone(), desde: None });
            }
        }
        if let Some((i, c)) = self.marco {
            let c = self.en_ventana(i, c);
            self.enmarca(sal, c);
        }
    }
    /// Colorea un cuadro dejando ver lo de debajo.
    fn tinta(&self, sal: &mut [u32], c: [f64; 4], color: [u32; 3]) {
        let gira = if self.noche { 0xFF } else { 0 };
        let (x0, x1) = (c[0].round().clamp(0.0, self.w as f64) as usize, c[2].round().clamp(0.0, self.w as f64) as usize);
        for y in c[1].round().clamp(0.0, self.h as f64) as usize..c[3].round().clamp(0.0, self.h as f64) as usize {
            for o in &mut sal[y * self.w..][x0.min(x1)..x1] {
                let f = |s: u32, c: u32| (((*o >> s & 255) ^ gira) * (c ^ gira) / 255 ^ gira) << s;
                *o = 0xFF000000 | f(16, color[0]) | f(8, color[1]) | f(0, color[2]);
            }
        }
    }
    fn traza(&self, sal: &mut [u32], t: &Trazo) {
        let e = self.plano.esquina(t.pagina);
        let m = self.mira(t.pagina).matriz(self.libro.medidas(t.pagina));
        let v: Vec<(f64, f64)> = t
            .puntos
            .iter()
            .map(|p| {
                let p = m.ap(p[0] as f64, p[1] as f64);
                ((e.0 + p.0) * self.escala - self.x, (e.1 + p.1) * self.escala - self.y)
            })
            .collect();
        let r = (t.estilo.grosor as f64 * self.escala / 2.0).max(0.5);
        let caja = v.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |c, p| [c[0].min(p.0), c[1].min(p.1), c[2].max(p.0), c[3].max(p.1)]);
        let (x0, y0) = ((caja[0] - r - 1.0).floor().clamp(0.0, self.w as f64) as usize, (caja[1] - r - 1.0).floor().clamp(0.0, self.h as f64) as usize);
        let (x1, y1) = ((caja[2] + r + 2.0).clamp(0.0, self.w as f64) as usize, (caja[3] + r + 2.0).clamp(0.0, self.h as f64) as usize);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // cuánto tapa cada píxel, y luego el color de una vez: donde se cruza consigo mismo no se nota
        let w = x1 - x0;
        let mut tapa = vec![0u8; w * (y1 - y0)];
        for k in 0..v.len() {
            let (a, b) = (v[k.saturating_sub(1)], v[k]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let l = dx * dx + dy * dy;
            let lado = |a: f64, b: f64, de: usize, a_: usize| ((a.min(b) - r - 1.0).clamp(de as f64, a_ as f64) as usize, (a.max(b) + r + 2.0).clamp(de as f64, a_ as f64) as usize);
            let ((ax, bx), (ay, by)) = (lado(a.0, b.0, x0, x1), lado(a.1, b.1, y0, y1));
            for y in ay..by {
                for x in ax..bx {
                    let p = (x as f64 + 0.5 - a.0, y as f64 + 0.5 - a.1);
                    let f = if l > 0.0 { ((p.0 * dx + p.1 * dy) / l).clamp(0.0, 1.0) } else { 0.0 };
                    let d = (p.0 - f * dx).hypot(p.1 - f * dy);
                    let c = ((r + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                    let o = &mut tapa[(y - y0) * w + x - x0];
                    *o = c.max(*o);
                }
            }
        }
        let c = t.estilo.color.map(|c| c as u32);
        for (y, f) in tapa.chunks(w).enumerate() {
            for (o, k) in sal[(y0 + y) * self.w + x0..].iter_mut().zip(f).filter(|x| *x.1 > 0) {
                let k = *k as u32;
                let f = |s: u32, c: u32| {
                    let v = *o >> s & 255;
                    let c = if t.estilo.rotulador { if self.noche { v.max(c / 2) } else { v * c / 255 } } else { c };
                    (v * (255 - k) + c * k) / 255 << s
                };
                *o = 0xFF000000 | f(16, c[0]) | f(8, c[1]) | f(0, c[2]);
            }
        }
    }
    /// Lo que mide el tirador de la esquina.
    fn tirador(&self) -> f64 {
        (9.0 * self.normal).round()
    }
    fn enmarca(&self, sal: &mut [u32], c: [f64; 4]) {
        let g = (1.5 * self.normal).round().max(1.0);
        let k = self.tirador() / 2.0;
        let azul = [0x1F, 0x6F, 0xEB];
        let mut llena = |c: [f64; 4]| {
            let (x0, x1) = (c[0].round().clamp(0.0, self.w as f64) as usize, c[2].round().clamp(0.0, self.w as f64) as usize);
            for y in c[1].round().clamp(0.0, self.h as f64) as usize..c[3].round().clamp(0.0, self.h as f64) as usize {
                sal[y * self.w..][x0.min(x1)..x1].fill(0xFF000000 | azul[0] << 16 | azul[1] << 8 | azul[2]);
            }
        };
        let [x0, y0, x1, y1] = c;
        // sin tirador si no se puede estirar
        let k = if self.marco_fijo { 0.0 } else { k };
        for b in [[x0 - g, y0 - g, x1 + g, y0], [x0 - g, y1, x1 + g, y1 + g], [x0 - g, y0, x0, y1], [x1, y0, x1 + g, y1], [x1 - k, y1 - k, x1 + k, y1 + k]] {
            llena(b);
        }
    }
    /// Qué parte del marco hay ahí: nada, dentro (falso) o el tirador de la esquina (verdadero).
    pub fn marco_en(&self, x: f64, y: f64) -> Option<bool> {
        let (i, c) = self.marco?;
        let c = self.en_ventana(i, c);
        let k = self.tirador();
        if !self.marco_fijo && (x - c[2]).abs() <= k && (y - c[3]).abs() <= k {
            Some(true)
        } else {
            (x >= c[0] && x <= c[2] && y >= c[1] && y <= c[3]).then_some(false)
        }
    }
}

/// Los fijos no se tocan, salvo para mirar quién ha firmado.
fn se_toca(c: &Campo) -> bool {
    !c.fijo || matches!(c.tipo, Tipo::Firma { firmada: true })
}
