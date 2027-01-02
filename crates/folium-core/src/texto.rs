//! El texto de una página: qué letras hay, en qué orden y dónde, para seleccionarlo, copiarlo y buscarlo.
//!
//! El orden es el del contenido, que casi siempre es el de lectura. Los espacios que faltan y los saltos de línea se deducen de dónde
//! cae cada letra. Las posiciones van en puntos de pantalla: la página ya girada y la y hacia abajo.
use crate::geom::Rect;

/// Más letras que estas en una página no son para leerlas.
pub const TOPE: usize = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Car {
    pub c: char,
    pub tramo: u32,
    /// Desde dónde hasta dónde llega, a lo largo de su tramo.
    pub x0: f32,
    pub x1: f32,
}
/// Letras seguidas en la misma recta.
#[derive(Clone, Copy, Debug)]
pub struct Tramo {
    /// Un punto de la línea base, hacia dónde se lee y hacia dónde es arriba (de largo uno).
    o: (f64, f64),
    d: (f64, f64),
    n: (f64, f64),
    sube: f64,
    baja: f64,
    cuerpo: f64,
    de: u32,
    a: u32,
}
impl Tramo {
    /// Un punto de la página, visto desde el tramo.
    fn local(&self, x: f64, y: f64) -> (f64, f64) {
        let (x, y) = (x - self.o.0, y - self.o.1);
        (x * self.d.0 + y * self.d.1, x * self.n.0 + y * self.n.1)
    }
    fn punto(&self, u: f64, v: f64) -> [f32; 2] {
        [(self.o.0 + u * self.d.0 + v * self.n.0) as f32, (self.o.1 + u * self.d.1 + v * self.n.1) as f32]
    }
}

#[derive(Default)]
pub struct Texto {
    pub letras: Vec<Car>,
    pub tramos: Vec<Tramo>,
}

/// Una letra según sale del contenido.
pub struct Suelta {
    pub c: char,
    /// El origen, y lo que avanza.
    pub p: (f64, f64),
    pub av: (f64, f64),
    /// Hacia dónde se lee, por si no avanza nada.
    pub dir: (f64, f64),
    /// El cuerpo de la letra, hacia arriba.
    pub alto: (f64, f64),
    pub sube: f64,
    pub baja: f64,
    /// Lo que se separa de más de la siguiente (`Tc`).
    pub tras: f64,
}

/// Va juntando las letras en líneas.
pub struct Armador {
    t: Texto,
    pagina: Rect,
    /// Dónde se espera la letra que sigue, y dónde empezaba la última, a lo largo del tramo.
    fin: f64,
    ini: f64,
    /// Se está escribiendo otra vez lo mismo encima, que es como algunos hacen la negrita.
    repite: Option<usize>,
    /// En esta línea hay algo que se lee de derecha a izquierda.
    rtl: bool,
    /// El tramo abierto queda a la izquierda del anterior y es su continuación.
    sigue: bool,
    /// Lo que se separa cada letra del tramo abierto de la de antes, sin contar lo que se ha pedido para todas.
    huecos: Vec<f32>,
    /// Cuántas letras de derecha a izquierda han venido al revés, de izquierda a derecha, menos las que no.
    al_reves: i64,
    /// El primer tramo de esta línea.
    linea: usize,
}

/// Con más hueco que este, en cuerpos, hay un espacio entre dos letras.
const ESPACIO: f64 = 0.12;
/// Entre letras chinas o japonesas, que van sin espacios, hace falta más.
const ESPACIO_CJK: f64 = 0.25;
fn es_cjk(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0xA4CF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}
fn hace_falta(a: char, b: char) -> f64 {
    if es_cjk(a) && es_cjk(b) {
        ESPACIO_CJK
    } else {
        ESPACIO
    }
}

pub fn es_rtl(c: char) -> bool {
    // las cifras van de izquierda a derecha en todas partes
    matches!(c as u32, 0x590..=0x65F | 0x66A..=0x6EF | 0x6FA..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC)
}

impl Armador {
    pub fn nuevo(ancho: f64, alto: f64) -> Armador {
        Armador { t: Texto::default(), pagina: Rect::new(0.0, 0.0, ancho, alto), fin: 0.0, ini: 0.0, repite: None, rtl: false, sigue: false, huecos: vec![], linea: 0, al_reves: 0 }
    }
    pub fn lleno(&self) -> bool {
        self.t.letras.len() >= TOPE
    }
    pub fn pon(&mut self, s: &Suelta) {
        let largo = |v: (f64, f64)| v.0.hypot(v.1);
        let av = largo(s.av);
        let l = if av > 0.0 { av } else { largo(s.dir) };
        let d = if av > 0.0 { s.av } else { s.dir };
        let cuerpo = largo(s.alto);
        if self.lleno() || !(l > 0.0 && cuerpo > 0.0) || !(l + cuerpo + s.p.0.abs() + s.p.1.abs()).is_finite() || (s.c as u32) < 32 {
            return;
        }
        let c = if s.c.is_whitespace() { ' ' } else { s.c };
        let d = (d.0 / l, d.1 / l);
        // perpendicular a la línea, del lado de lo alto de la letra
        let mut n = (d.1, -d.0);
        let mut h = s.alto.0 * n.0 + s.alto.1 * n.1;
        if h < 0.0 {
            n = (-n.0, -n.1);
            h = -h;
        }
        // en vertical, lo alto va a lo largo de la línea
        let (h, sube, baja) = if h < 0.2 * cuerpo { (cuerpo, 0.5, -0.5) } else { (h, s.sube, s.baja) };
        let (mx, my) = (s.p.0 + s.av.0 / 2.0 + n.0 * h * 0.3, s.p.1 + s.av.1 / 2.0 + n.1 * h * 0.3);
        if mx < self.pagina.x0 || mx > self.pagina.x1 || my < self.pagina.y0 || my > self.pagina.y1 {
            return;
        }
        let blanco = c == ' ';
        let mut cerca = None;
        let mut sigue = false;
        if let Some(t) = self.t.tramos.last() {
            let (u, v) = t.local(s.p.0, s.p.1);
            let (menor, mayor) = (h.min(t.cuerpo), h.max(t.cuerpo));
            let ult = self.t.letras.last().map_or(' ', |l| l.c);
            if t.d.0 * d.0 + t.d.1 * d.1 > 0.985 && v.abs() < 0.45 * mayor {
                let hueco = u - self.fin;
                let atras = self.ini - (u + av);
                if hueco > -0.5 * menor || u > self.ini + 0.15 * menor && !es_rtl(s.c) {
                    // hay fuentes que dicen que sus letras son más anchas de lo que son, y cada una se coloca aparte
                    cerca = Some((u, hueco, hueco > 1.5 * mayor, ult));
                } else if (es_rtl(s.c) || blanco && es_rtl(ult)) && (es_rtl(ult) || ult == ' ') && !self.del_reves() && (-0.3 * mayor..0.5 * mayor).contains(&atras) {
                    // de derecha a izquierda, y ya en el orden en que se lee
                    cerca = Some((u, atras, false, ult));
                } else {
                    sigue = self.rtl || es_rtl(s.c);
                }
            }
        }
        if cerca.is_none_or(|c| c.1 < -0.3 * h) || self.repite.is_some() {
            if self.repetida(s, c, h) {
                return;
            }
        }
        let mut separa = 0.0;
        match cerca {
            Some((u, hueco, lejos, ult)) => {
                if lejos {
                    if !blanco && ult != ' ' {
                        let t = self.t.tramos.len() as u32 - 1;
                        self.t.letras.push(Car { c: ' ', tramo: t, x0: self.fin as f32, x1: self.fin as f32 });
                        self.huecos.push(0.0);
                    }
                    self.tramo(s.p, d, n, h);
                } else {
                    separa = hueco;
                    if let Some(l) = self.t.letras.last_mut().filter(|l| hueco < -0.3 * h && l.x0 < u as f32) {
                        l.x1 = l.x1.min(u as f32);
                    }
                }
            }
            None if sigue => {
                self.tramo(s.p, d, n, h);
                self.sigue = true;
            }
            None => {
                if let (Some(l), false) = (self.t.letras.last().copied(), self.t.tramos.is_empty()) {
                    self.t.letras.push(Car { c: '\n', x0: l.x1, ..l });
                    self.huecos.push(0.0);
                }
                self.tramo(s.p, d, n, h);
                self.acaba_linea();
                self.linea = self.t.tramos.len() - 1;
            }
        }
        let i = self.t.tramos.len() - 1;
        let t = &mut self.t.tramos[i];
        t.sube = t.sube.max(sube * h);
        t.baja = t.baja.min(baja * h);
        t.cuerpo = t.cuerpo.max(h);
        let u = t.local(s.p.0, s.p.1).0;
        self.ini = u;
        self.rtl |= es_rtl(s.c);
        self.fin = u + av + s.tras.max(0.0);
        self.huecos.push(separa as f32);
        self.t.letras.push(Car { c, tramo: i as u32, x0: u as f32, x1: (u + av) as f32 });
    }
    fn tramo(&mut self, o: (f64, f64), d: (f64, f64), n: (f64, f64), h: f64) {
        self.cierra();
        let de = self.t.letras.len() as u32;
        self.t.tramos.push(Tramo { o, d, n, sube: 0.0, baja: 0.0, cuerpo: h, de, a: de });
    }
    fn cierra(&mut self) {
        self.espacios();
        let n = self.t.letras.len() as u32;
        let i = (self.t.tramos.len() as u32).wrapping_sub(1);
        if let Some(t) = self.t.tramos.last_mut() {
            t.a = n;
            let de = t.de as usize;
            let h = t.cuerpo;
            self.al_reves += al_derecho(&mut self.t.letras[de..]);
            if std::mem::take(&mut self.sigue) && de < n as usize && de > 0 {
                // en un tramo que sigue a otro por la izquierda, el espacio va a su derecha
                let orilla = |v: &[Car], m: fn(f32, f32) -> f32, k: fn(&Car) -> f32| v.iter().filter(|l| l.c != '\n').map(k).reduce(m);
                let der = orilla(&self.t.letras[de..], f32::max, |l| l.x1);
                let p = self.t.letras[de - 1].tramo as usize;
                let izq = orilla(&self.t.letras[self.t.tramos[p].de as usize..de], f32::min, |l| l.x0);
                if let (Some(a), Some(b)) = (der, izq) {
                    // lo del anterior, medido en este
                    let q = self.t.tramos[p].punto(b as f64, 0.0);
                    let b = self.t.tramos[i as usize].local(q[0] as f64, q[1] as f64).0;
                    if b - a as f64 > ESPACIO * h && self.t.letras[de].c != ' ' && self.t.letras[de - 1].c != ' ' {
                        self.t.letras.insert(de, Car { c: ' ', tramo: i, x0: a, x1: b as f32 });
                        self.t.tramos[i as usize].a += 1;
                    }
                }
            }
        }
    }
    /// Pone los espacios que faltan en el tramo abierto. Si las letras van todas separadas, hace falta más hueco que ese.
    fn espacios(&mut self) {
        let hs = std::mem::take(&mut self.huecos);
        let Some(t) = self.t.tramos.last() else { return };
        let (de, h) = (t.de as usize, t.cuerpo);
        let v = &self.t.letras[de..];
        let junto = |i: usize| i > 0 && !matches!(v[i].c, ' ' | '\n') && v[i - 1].c != ' ';
        if !(1..v.len()).any(|i| junto(i) && hs[i] as f64 > ESPACIO * h) {
            return;
        }
        let mut s: Vec<f32> = (1..v.len()).filter(|i| junto(*i) && v[*i].c.is_alphabetic() && v[i - 1].c.is_alphabetic()).map(|i| hs[i]).collect();
        let m = s.len() / 2;
        let mut normal = if s.len() < 4 { 0.0 } else { s.select_nth_unstable_by(m, |a, b| a.total_cmp(b)).1.max(0.0) as f64 };
        // si están tan separadas y todas por igual, no es una palabra espaciada: son letras sueltas
        let cjk = v.iter().filter(|l| es_cjk(l.c)).count() * 2 > s.len();
        if !cjk && (normal > 0.5 * h || normal > 0.2 * h && !s.iter().any(|x| *x as f64 > ESPACIO * h + 1.25 * normal)) {
            normal = 0.0;
        }
        let mut r: Vec<Car> = Vec::with_capacity(v.len() + v.len() / 4);
        for (i, l) in v.iter().enumerate() {
            if junto(i) && hs[i] as f64 > hace_falta(v[i - 1].c, l.c) * h + 1.25 * normal {
                let a = v[i - 1];
                // en lo que va hacia la izquierda, el hueco está al otro lado
                let (x0, x1) = if l.x0 >= a.x0 { (a.x1, l.x0) } else { (l.x1, a.x0) };
                r.push(Car { c: ' ', tramo: l.tramo, x0: x0.min(x1), x1: x1.max(x0) });
            }
            r.push(*l);
        }
        self.t.letras.truncate(de);
        self.t.letras.append(&mut r);
    }
    /// En una línea que va de derecha a izquierda, los paréntesis sueltos también están al revés.
    fn acaba_linea(&mut self) {
        let fin = self.t.tramos.len() - 1;
        if std::mem::take(&mut self.rtl) && self.linea < fin {
            for t in &self.t.tramos[self.linea..fin] {
                let v = &mut self.t.letras[t.de as usize..t.a as usize];
                if !v.iter().any(|l| l.c.is_alphanumeric()) {
                    v.iter_mut().for_each(|l| l.c = espejo(l.c));
                }
            }
        }
    }
    /// El tramo abierto ya tiene letras de derecha a izquierda escritas al revés.
    fn del_reves(&self) -> bool {
        if self.al_reves > 0 {
            return true;
        }
        let Some(t) = self.t.tramos.last() else { return false };
        let v = &self.t.letras[t.de as usize..];
        v.windows(2).rev().find(|w| es_rtl(w[0].c) && es_rtl(w[1].c)).is_some_and(|w| w[1].x0 > w[0].x0)
    }
    /// ¿Ya está esa letra ahí mismo?
    fn repetida(&mut self, s: &Suelta, c: char, h: f64) -> bool {
        let es = |i: usize| {
            let l = &self.t.letras[i];
            let (u, v) = self.t.tramos[l.tramo as usize].local(s.p.0, s.p.1);
            l.c == c && (u - l.x0 as f64).abs() < 0.12 * h && v.abs() < 0.3 * h
        };
        let n = self.t.letras.len();
        if c == ' ' {
            return self.repite.is_some();
        }
        let r = match self.repite {
            Some(i) => (i + 1..(i + 5).min(n)).find(|i| es(*i)),
            None => None,
        };
        self.repite = r.or_else(|| (n.saturating_sub(256)..n).rev().find(|i| es(*i)));
        self.repite.is_some()
    }
    pub fn acaba(mut self) -> Texto {
        self.cierra();
        self.t.letras.shrink_to_fit();
        self.t
    }
}

/// Los textos en árabe y en hebreo suelen venir escritos de izquierda a derecha, o sea, al revés de como se leen.
/// Devuelve cuántas venían así, en negativo si no.
fn al_derecho(v: &mut [Car]) -> i64 {
    let rtl = v.iter().filter(|l| es_rtl(l.c)).count();
    if rtl == 0 {
        return 0;
    }
    // si ya venían en su orden, cada una está a la izquierda de la anterior
    let (mut sube, mut baja) = (0i64, 0i64);
    let mut antes: Option<f32> = None;
    for l in v.iter().filter(|l| es_rtl(l.c)) {
        match antes {
            Some(x) if l.x0 > x => sube += 1,
            Some(_) => baja += 1,
            None => {}
        }
        antes = Some(l.x0);
    }
    if baja >= sube {
        // las ligaduras, eso sí, vienen siempre de izquierda a derecha
        let mut i = 0;
        while i < v.len() {
            let mut j = i + 1;
            while j < v.len() && es_rtl(v[j - 1].c) && es_rtl(v[j].c) && v[j].x0 > v[j - 1].x0 && (v[j].x0 - v[j - 1].x1).abs() < 1e-3 * (1.0 + v[j].x0.abs()) {
                j += 1;
            }
            v[i..j].reverse();
            i = j;
        }
        return -baja;
    }
    let fuerte = |c: char| c.is_alphanumeric() && !es_rtl(c);
    if 2 * rtl > v.iter().filter(|l| l.c.is_alphabetic()).count() {
        let n = v.iter().rposition(|l| l.c != '\n').map_or(0, |i| i + 1);
        v[..n].reverse();
        v[..n].iter_mut().for_each(|l| l.c = espejo(l.c));
        // lo que va dentro en otras letras, y los números, sí van de izquierda a derecha
        tramos_de(&mut v[..n], fuerte, |c| !es_rtl(c) && !c.is_whitespace());
    } else {
        tramos_de(v, es_rtl, |c| !fuerte(c) && c != '\n');
    }
    sube
}
/// En lo que va de derecha a izquierda, el paréntesis que abre se dibuja como el que cierra.
fn espejo(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        c => c,
    }
}
/// Da la vuelta a cada tanda de letras que cumplen `es`, con las de en medio que cumplen `vale`.
fn tramos_de(v: &mut [Car], es: impl Fn(char) -> bool, vale: impl Fn(char) -> bool) {
    let mut i = 0;
    while i < v.len() {
        if !es(v[i].c) {
            i += 1;
            continue;
        }
        let mut fin = i + 1;
        let mut j = i + 1;
        while j < v.len() && (es(v[j].c) || vale(v[j].c)) {
            j += 1;
            if es(v[j - 1].c) {
                fin = j;
            }
        }
        v[i..fin].reverse();
        v[i..fin].iter_mut().for_each(|l| l.c = espejo(l.c));
        i = fin;
    }
}

fn de_palabra(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || (0x300..0x370).contains(&(c as u32))
}

impl Texto {
    /// Lo que ocupa.
    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(&self.letras[..]) + std::mem::size_of_val(&self.tramos[..]) + 256
    }
    pub fn largo(&self) -> usize {
        self.letras.len()
    }
    /// El tramo más próximo a un punto y a qué distancia queda. A los lados se busca con más manga ancha: en el margen, manda la línea.
    fn tramo_en(&self, x: f64, y: f64) -> Option<(usize, f64)> {
        let mut m: Option<(usize, f64)> = None;
        for (i, t) in self.tramos.iter().enumerate() {
            if t.a <= t.de {
                continue;
            }
            let v = &self.letras[t.de as usize..t.a as usize];
            let (a, b) = (v[0], v[v.len() - 1]);
            let (u0, u1) = (a.x0.min(b.x0) as f64, a.x1.max(b.x1) as f64);
            let (u, w) = t.local(x, y);
            let du = (u0 - u).max(u - u1).max(0.0);
            let dw = (t.baja - w).max(w - t.sube).max(0.0);
            let q = dw + 0.05 * du;
            if m.is_none_or(|m| q < m.1) {
                m = Some((i, q));
            }
        }
        m
    }
    /// Entre qué letras cae un punto: el número de la que queda detrás.
    pub fn hueco_en(&self, x: f64, y: f64) -> usize {
        let Some((i, _)) = self.tramo_en(x, y) else { return 0 };
        let t = &self.tramos[i];
        let u = t.local(x, y).0 as f32;
        let mut m = (f32::MAX, t.de as usize);
        for k in t.de as usize..t.a as usize {
            let l = &self.letras[k];
            // en lo que se lee hacia la izquierda, detrás es a la izquierda
            let (a, b) = if es_rtl(l.c) { (l.x1, l.x0) } else { (l.x0, l.x1) };
            for (z, k) in [(a, k), (b, k + 1)] {
                if l.c != '\n' && (z - u).abs() < m.0 {
                    m = ((z - u).abs(), k);
                }
            }
        }
        m.1
    }
    /// La letra que hay en un punto, con `holgura` puntos de margen.
    pub fn letra_en(&self, x: f64, y: f64, holgura: f64) -> Option<usize> {
        let (i, _) = self.tramo_en(x, y)?;
        let t = &self.tramos[i];
        let (u, w) = t.local(x, y);
        if w < t.baja - holgura || w > t.sube + holgura {
            return None;
        }
        let mut m: Option<(f64, usize)> = None;
        for k in t.de as usize..t.a as usize {
            let l = &self.letras[k];
            let q = (l.x0 as f64 - u).max(u - l.x1 as f64).max(0.0);
            if l.c != '\n' && q <= holgura && m.is_none_or(|m| q < m.0) {
                m = Some((q, k));
            }
        }
        m.map(|m| m.1)
    }
    /// De dónde a dónde va la palabra de la letra `i`.
    pub fn palabra(&self, i: usize) -> (usize, usize) {
        let Some(l) = self.letras.get(i) else { return (i, i) };
        if !de_palabra(l.c) {
            return (i, i + 1);
        }
        let c = |k: usize| self.letras[k].c;
        // un apóstrofo o un punto entre letras no la parte: «d'aigua», «3.14»
        let dentro = |k: usize| de_palabra(c(k)) || matches!(c(k), '\'' | '’' | '.' | '·') && k > 0 && k + 1 < self.letras.len() && de_palabra(c(k - 1)) && de_palabra(c(k + 1));
        let (mut a, mut b) = (i, i + 1);
        while a > 0 && dentro(a - 1) {
            a -= 1;
        }
        while b < self.letras.len() && dentro(b) {
            b += 1;
        }
        (a, b)
    }
    /// Lo mismo cuando se señala con el dedo, que no es tan fino: si ha caído en un espacio o en una coma, vale la palabra de al lado.
    pub fn palabra_cerca(&self, i: usize) -> (usize, usize) {
        let es = |k: &usize| self.letras.get(*k).is_some_and(|l| de_palabra(l.c));
        self.palabra([i, i.wrapping_sub(1), i + 1].into_iter().find(es).unwrap_or(i))
    }
    /// De dónde a dónde va la línea de la letra `i`.
    pub fn linea(&self, i: usize) -> (usize, usize) {
        let i = i.min(self.letras.len());
        let a = self.letras[..i].iter().rposition(|l| l.c == '\n').map_or(0, |k| k + 1);
        let b = self.letras[i..].iter().position(|l| l.c == '\n').map_or(self.letras.len(), |k| i + k);
        (a, b)
    }
    pub fn cadena(&self, a: usize, b: usize) -> String {
        let n = self.letras.len();
        self.letras[a.min(n)..b.clamp(a.min(n), n)].iter().map(|l| l.c).collect()
    }
    /// Lo que ocupan las letras de `a` a `b`: un cuadrilátero por tramo, con las cuatro esquinas seguidas.
    pub fn cajas(&self, a: usize, b: usize) -> Vec<[f32; 8]> {
        let n = self.letras.len();
        let (a, b) = (a.min(n), b.min(n));
        let mut v = vec![];
        let mut i = a;
        while i < b {
            let k = self.letras[i].tramo;
            let t = &self.tramos[k as usize];
            let (mut u0, mut u1) = (f32::MAX, f32::MIN);
            while i < b && self.letras[i].tramo == k {
                let l = &self.letras[i];
                if l.c != '\n' {
                    u0 = u0.min(l.x0);
                    u1 = u1.max(l.x1);
                }
                i += 1;
            }
            if u0 < u1 {
                let (u0, u1) = (u0 as f64, u1 as f64);
                let q = [t.punto(u0, t.sube), t.punto(u1, t.sube), t.punto(u1, t.baja), t.punto(u0, t.baja)];
                v.push([q[0][0], q[0][1], q[1][0], q[1][1], q[2][0], q[2][1], q[3][0], q[3][1]]);
            }
        }
        v
    }
    /// La esquina de abajo de lo que va de `a` a `b`, por donde se empieza a leer o, con `fin`, por donde se acaba.
    pub fn punta(&self, a: usize, b: usize, fin: bool) -> Option<[f32; 2]> {
        let n = self.letras.len();
        let mut r = a.min(n)..b.min(n);
        let l = if fin { r.rfind(|i| self.letras[*i].c != '\n') } else { r.find(|i| self.letras[*i].c != '\n') };
        let l = &self.letras[l?];
        let t = &self.tramos[l.tramo as usize];
        Some(t.punto(if es_rtl(l.c) == fin { l.x0 } else { l.x1 } as f64, t.baja))
    }
    /// Lo que hay escrito dentro de esos cuadriláteros, como los que da `cajas`.
    pub fn bajo(&self, trozos: &[[f32; 8]]) -> String {
        let dentro = |q: &[f32; 8], p: [f32; 2]| {
            let v = q.as_chunks::<2>().0;
            let lado = |i: usize| (v[(i + 1) % 4][0] - v[i][0]) * (p[1] - v[i][1]) - (v[(i + 1) % 4][1] - v[i][1]) * (p[0] - v[i][0]);
            (0..4).all(|i| lado(i) >= 0.0) || (0..4).all(|i| lado(i) <= 0.0)
        };
        let mut r = String::new();
        let mut antes = None;
        for (i, l) in self.letras.iter().enumerate().filter(|l| l.1.c != '\n') {
            let t = &self.tramos[l.tramo as usize];
            let p = t.punto((l.x0 + l.x1) as f64 / 2.0, (t.sube + t.baja) / 2.0);
            if trozos.iter().any(|q| dentro(q, p)) {
                // lo que no iba seguido se separa
                if antes.is_some_and(|a| a + 1 != i) && !r.ends_with(' ') {
                    r.push(' ');
                }
                r.push(l.c);
                antes = Some(i);
            }
        }
        r
    }
    /// La frase en la que están las letras de `a` a `b`, en un renglón: lo de antes, ellas y lo de después.
    pub fn frase(&self, a: usize, b: usize) -> [String; 3] {
        /// Lo que se lee de más a cada lado.
        const ANTES: usize = 40;
        const DESPUES: usize = 80;
        let n = self.letras.len();
        let (a, b) = (a.min(n), b.clamp(a.min(n), n));
        let corte = |k: &usize| self.letras[*k].c.is_whitespace();
        let (mut de, mut hasta) = (a.saturating_sub(ANTES), (b + DESPUES).min(n));
        // sin partir palabras
        if de > 0 {
            de = (de..a).find(corte).map_or(de, |k| k + 1);
        }
        if hasta < n {
            hasta = (b..hasta).rev().find(corte).unwrap_or(hasta);
        }
        // con el punto de la de antes empieza otra
        let punto = |k: &usize| matches!(self.letras[*k].c, '.' | '?' | '!') && self.letras.get(k + 1).is_some_and(|l| l.c.is_whitespace());
        de = (de..a).rev().find(punto).map_or(de, |k| k + 1);
        let seguido = |de: usize, a: usize| {
            let mut r = String::new();
            for l in &self.letras[de..a.max(de)] {
                if !l.c.is_whitespace() {
                    r.push(l.c);
                } else if !r.ends_with(' ') {
                    r.push(' ');
                }
            }
            r
        };
        [seguido(de, a).trim_start().into(), seguido(a, b), seguido(b, hasta).trim_end().into()]
    }
    /// Dónde está `aguja`: desde y hasta qué letra, cada vez.
    pub fn busca(&self, aguja: &Aguja) -> Vec<(u32, u32)> {
        let mut r = vec![];
        let q = &aguja.v;
        let Some(&primera) = q.first() else { return r };
        // las letras de la página, sin mayúsculas ni acentos; las optativas, si no cuadran, se saltan
        let mut h: Vec<(char, u32, bool)> = Vec::with_capacity(self.letras.len());
        for (i, l) in self.letras.iter().enumerate() {
            let i32_ = i as u32;
            match l.c {
                '\n' => {
                    // una palabra partida a final de línea
                    let mut k = h.len();
                    while k > 0 && h[k - 1].0 == ' ' {
                        k -= 1;
                    }
                    let corte = k > 1 && h[k - 1].0 == '-' && h[k - 2].0.is_alphabetic();
                    if corte {
                        h[k - 1].2 = true;
                    }
                    if h.last().is_none_or(|u| u.0 != ' ') {
                        h.push((' ', i32_, corte));
                    }
                }
                '\u{AD}' => h.push(('-', i32_, true)),
                c => pliega(c, |c| match c {
                    ' ' if h.last().is_some_and(|u| u.0 == ' ') => {}
                    '\u{303}' => {
                        if let Some(u) = h.last_mut().filter(|u| u.0 == 'n') {
                            u.0 = 'ñ';
                        }
                    }
                    c => h.push((c, i32_, false)),
                }),
            }
        }
        let mut i = 0;
        while i < h.len() {
            if h[i].0 == primera {
                let (mut j, mut k) = (i, 0);
                while k < q.len() && j < h.len() {
                    if h[j].0 == q[k] {
                        k += 1;
                    } else if !h[j].2 {
                        break;
                    }
                    j += 1;
                }
                if k == q.len() {
                    r.push((h[i].1, h[j - 1].1 + 1));
                    i = j;
                    continue;
                }
            }
            i += 1;
        }
        r
    }
}

/// Lo que se busca, ya sin mayúsculas ni acentos.
pub struct Aguja {
    v: Vec<char>,
}
impl Aguja {
    pub fn nueva(s: &str) -> Aguja {
        let mut v: Vec<char> = vec![];
        for c in s.trim().chars() {
            pliega(c, |c| match c {
                ' ' if v.last() == Some(&' ') => {}
                '\u{303}' => {
                    if v.last() == Some(&'n') {
                        *v.last_mut().unwrap() = 'ñ';
                    }
                }
                c => v.push(c),
            });
        }
        Aguja { v }
    }
    pub fn vacia(&self) -> bool {
        self.v.is_empty()
    }
}

/// Minúsculas, sin acentos (la ñ es otra letra) y con las comillas y las rayas corrientes.
fn pliega(c: char, mut f: impl FnMut(char)) {
    const SIN: [(&str, char); 25] = [
        ("àáâãäåāăąǎ", 'a'), ("çćĉċč", 'c'), ("ďđ", 'd'), ("èéêëēĕėęě", 'e'), ("ĝğġģ", 'g'), ("ĥħ", 'h'), ("ìíîïĩīĭįıǐ", 'i'), ("ĵ", 'j'),
        ("ķ", 'k'), ("ĺļľŀł", 'l'), ("ńņňŉ", 'n'), ("òóôõöøōŏőǒ", 'o'), ("ŕŗř", 'r'), ("śŝşšșſ", 's'), ("ţťŧț", 't'), ("ùúûüũūŭůűųǔ", 'u'),
        ("ŵ", 'w'), ("ýÿŷ", 'y'), ("źżž", 'z'), ("‘’‚‛′`´", '\''), ("“”„‟″«»", '"'), ("‐‑‒–—―−", '-'), ("\u{A0}\u{2002}\u{2003}\u{2009}\u{202F}\u{3000}\t\r\n", ' '),
        ("ς", 'σ'), ("µ", 'μ'),
    ];
    if c.is_ascii() && c >= ' ' {
        return f(c.to_ascii_lowercase());
    }
    match c {
        'ß' | 'ẞ' => {
            f('s');
            return f('s');
        }
        'æ' | 'Æ' => {
            f('a');
            return f('e');
        }
        'œ' | 'Œ' => {
            f('o');
            return f('e');
        }
        '…' => return (0..3).for_each(|_| f('.')),
        // la tilde suelta se queda, por la ñ
        '\u{303}' => return f(c),
        '\u{300}'..='\u{36F}' | '\u{200B}'..='\u{200F}' | '\u{FEFF}' => return,
        _ => {}
    }
    for c in c.to_lowercase() {
        if (0x300..0x370).contains(&(c as u32)) {
            continue;
        }
        f(SIN.iter().find(|s| s.0.contains(c)).map_or(c, |s| s.1));
    }
}
/// Las ligaduras tipográficas y las formas de presentación, letra a letra.
pub fn desliga(c: char) -> &'static str {
    match c {
        'ﬀ' => "ff",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        'ﬃ' => "ffi",
        'ﬄ' => "ffl",
        'ﬅ' | 'ﬆ' => "st",
        '\u{FB1D}'..='\u{FEFC}' => {
            let f = &crate::font::formas::FORMAS;
            f.binary_search_by_key(&(c as u32), |x| x.0 as u32).map_or("", |i| f[i].1)
        }
        _ => "",
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn escribe(a: &mut Armador, s: &str, x: f64, y: f64) {
        for (i, c) in s.chars().enumerate() {
            a.pon(&Suelta { c, p: (x + 5.0 * i as f64, y), av: (5.0, 0.0), dir: (1.0, 0.0), alto: (0.0, -10.0), sube: 0.9, baja: -0.2, tras: 0.0 });
        }
    }
    #[test]
    fn lineas_y_espacios() {
        let mut a = Armador::nuevo(300.0, 300.0);
        escribe(&mut a, "Una", 10.0, 20.0);
        escribe(&mut a, "infor-", 28.0, 20.0);
        escribe(&mut a, "mación", 10.0, 32.0);
        // otra vez encima, para que parezca negrita
        escribe(&mut a, "mación", 10.3, 32.0);
        escribe(&mut a, "AÑO", 150.0, 32.0);
        let t = a.acaba();
        assert_eq!(t.cadena(0, 99), "Una infor-\nmación AÑO");
        assert_eq!(t.busca(&Aguja::nueva("INFORMACION")), [(4, 17)]);
        assert_eq!(t.busca(&Aguja::nueva("infor-mación")).len(), 1);
        assert_eq!(t.busca(&Aguja::nueva("ano")), []);
        assert_eq!(t.busca(&Aguja::nueva("año")), [(18, 21)]);
        assert_eq!(t.palabra(12), (11, 17));
        assert_eq!(t.linea(12), (11, 21));
        assert_eq!(t.hueco_en(21.0, 18.0), 2);
        assert_eq!(t.letra_en(21.0, 18.0, 0.0), Some(2));
        assert_eq!(t.letra_en(100.0, 28.0, 1.0), None);
        assert_eq!((t.punta(9, 17, false), t.punta(11, 18, true)), (Some([53.0, 22.0]), Some([40.0, 34.0])));
        // «mación» y «AÑO» van en la misma línea, pero lejos: dos cajas
        let v = t.cajas(11, 21);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0], [10.0, 23.0, 40.0, 23.0, 40.0, 34.0, 10.0, 34.0]);
    }
    #[test]
    fn letras_mas_anchas_de_lo_que_son() {
        let mut a = Armador::nuevo(300.0, 300.0);
        for (i, c) in "la necesidad".chars().enumerate() {
            a.pon(&Suelta { c, p: (10.0 + 4.0 * i as f64, 20.0), av: (10.0, 0.0), dir: (1.0, 0.0), alto: (0.0, -10.0), sube: 0.9, baja: -0.2, tras: 0.0 });
        }
        let t = a.acaba();
        assert_eq!(t.cadena(0, 99), "la necesidad");
        assert_eq!((t.letras[0].x1, t.palabra(2), t.palabra_cerca(2)), (4.0, (2, 3), (0, 2)));
    }
    #[test]
    fn hebreo() {
        let mut a = Armador::nuevo(300.0, 300.0);
        escribe(&mut a, "12 םולש", 10.0, 20.0);
        assert_eq!(a.acaba().cadena(0, 99), "שלום 12");
    }
}
