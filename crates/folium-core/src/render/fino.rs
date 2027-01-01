//! Los grupos con fusiones muy anidados. Una fusión no es lineal: fundir colores medios no es lo mismo que hacer la media de lo ya
//! fundido. Donde un grupo así lleva mucho más detalle que píxeles tiene, se dibuja con muchos puntos por píxel y la media se hace
//! al final; y como lo de dentro se repite, cada grupo se dibuja una vez en una textura y las copias leen de ella el punto que toca.
use super::*;
use std::sync::atomic::AtomicU32;
use std::sync::Condvar;

/// Desde qué peso un grupo con fusiones lleva más detalle del que cabe.
const RARO: f64 = 50_000.0;
/// Y desde cuál merece la pena la textura, una vez dentro.
const REPE: f64 = 300.0;
/// Lado de las texturas: el menor y el mayor. Más grande que el mayor, el grupo se dibuja en su sitio.
const MIN: f64 = 1024.0;
const MAX: f64 = 2048.0;

/// Un grupo aislado dibujado en un cuadrado de `n` por `n` puntos. Lo hacen a trozos entre todos los hilos que lo necesitan.
pub(super) struct Textura {
    n: usize,
    /// Cada punto, sus cuatro bytes.
    px: Vec<AtomicU32>,
    sig: AtomicUsize,
    hechos: Mutex<usize>,
    fin: Condvar,
}
pub(super) type Texturas = Mutex<HashMap<(usize, usize), Arc<Textura>>>;
/// Lado de los trozos.
const T: usize = 256;

/// Cuántos puntos por lado de píxel, según lo grande que sea el dibujo.
pub(super) fn puntos(w: usize, h: usize) -> i32 {
    ((freno::puntos() / (w * h) as f64).sqrt() as i32).clamp(2, 16)
}

/// Apunta un trozo como hecho al soltarse, pase lo que pase: los demás hilos están esperando.
struct Cuenta<'a>(&'a Textura, usize);
impl Drop for Cuenta<'_> {
    fn drop(&mut self) {
        let mut h = self.0.hechos.lock().unwrap_or_else(|e| e.into_inner());
        *h += 1;
        if *h == self.1 {
            self.0.fin.notify_all();
        }
    }
}

impl Pintor<'_> {
    /// Un grupo dibujado con `k` por `k` puntos por píxel; con `texturas`, los de dentro que se repiten se leen de ellas.
    pub(super) fn fino(&mut self, g: &Lista, m: &M, r: IRect, k: i32, texturas: bool) -> Capa {
        // de alto, en píxeles; de ancho, el doble. Con muchos puntos por píxel, más pequeño, para que quepa en la caché
        let alto: i32 = if k > 8 { 16 } else { 32 };
        let mut o = self.capa(r);
        let mk = m.por(&M::new(k as f64, 0.0, 0.0, k as f64, 0.0, 0.0));
        let bal = std::mem::replace(&mut self.baldosa, usize::MAX);
        let sub_idx = if bal != usize::MAX && g.items.len() > 2048 {
            self.cx.indices.get(&(g.id, clave_m(m))).map(|v| &v[bal][..])
        } else {
            None
        };
        let ms = std::mem::take(&mut self.masc);
        self.fina = texturas;
        self.menudo = if texturas { 1.0 } else { k as f64 };
        let w = r.w();
        let ku = k as usize;
        let f = 1.0 / (k * k) as f32;
        for y0 in (r.y0..r.y1).step_by(alto as usize) {
            for x0 in (r.x0..r.x1).step_by(2 * alto as usize) {
                if freno::para(self.cx.cancela) {
                    break;
                }
                let q = IRect::new(x0, y0, (x0 + 2 * alto).min(r.x1), (y0 + alto).min(r.y1));
                let p = IRect::new(q.x0 * k, q.y0 * k, q.x1 * k, q.y1 * k);
                let mut c = self.capa(p);
                if !texturas {
                    let mut j = std::mem::take(&mut self.juntas);
                    j.clear();
                    j.resize(p.area(), Junta::NADA);
                    c.juntas = Some(j);
                }
                match sub_idx {
                    Some(v) => self.elementos(g, v.iter().copied(), &mk, &Recorte::de(p), &mut c),
                    None => self.lista(g, &mk, &Recorte::de(p), &mut c),
                }
                let qw = q.w();
                let ox0 = (q.x0 - r.x0) as usize;
                for dy in 0..q.h() {
                    let dst = &mut o.px[(q.y0 - r.y0 + dy as i32) as usize * w + ox0..][..qw];
                    for sy in 0..ku {
                        let src = c.fila(p.y0 + (dy * ku + sy) as i32);
                        for (o, v) in dst.iter_mut().zip(src.chunks_exact(ku)) {
                            let mut s = [0.0f32; 4];
                            for v in v {
                                s[0] += v[0];
                                s[1] += v[1];
                                s[2] += v[2];
                                s[3] += v[3];
                            }
                            o[0] += s[0];
                            o[1] += s[1];
                            o[2] += s[2];
                            o[3] += s[3];
                        }
                    }
                    for o in dst {
                        o[0] *= f;
                        o[1] *= f;
                        o[2] *= f;
                        o[3] *= f;
                    }
                }
                self.juntas = c.juntas.take().unwrap_or_default();
                self.suelta(c);
                self.masc.clear();
            }
        }
        self.fina = false;
        self.menudo = 1.0;
        self.masc = ms;
        self.baldosa = bal;
        o
    }

    /// Una copia de un grupo aislado, leída de su textura. Nada si es demasiado grande para tenerla.
    pub(super) fn copia_fina(&mut self, g: &Lista, m: &M, r: IRect) -> Option<Capa> {
        let c = &g.caja;
        let t = (m.a.hypot(m.b) * c.w()).max(m.c.hypot(m.d) * c.h());
        if !(t <= MAX) || c.vacio() {
            return None;
        }
        let n = t.max(MIN).log2().ceil().exp2() as usize;
        let t = self.cx.texturas.lock().unwrap().entry((g.id, n)).or_insert_with(|| Arc::new(Textura { n, px: (0..n * n).map(|_| AtomicU32::new(0)).collect(), sig: AtomicUsize::new(0), hechos: Mutex::new(0), fin: Condvar::new() })).clone();
        let nf = n as f64;
        // del cuadrado de la textura a los puntos en los que se dibuja, y al revés
        let inv = M::new(c.w() / nf, 0.0, 0.0, c.h() / nf, c.x0, c.y0).por(m).inv()?;
        self.textura(g, &t);
        // SAFETY: `textura` ha esperado a que todos los hilos acaben de escribir `t.px`; a partir de aquí solo se lee.
        let tex: &[u32] = unsafe { std::slice::from_raw_parts(t.px.as_ptr().cast(), t.px.len()) };
        let shift = t.n.trailing_zeros();
        let mut o = self.capa(r);
        let w = r.w();
        let tope = t.n as i64 - 1;
        for y in 0..r.h() {
            let p = inv.ap(r.x0 as f64 + 0.5, (r.y0 + y as i32) as f64 + 0.5);
            let ((a, b), (c, d)) = (tramo_dentro(p.0, inv.a, nf, w), tramo_dentro(p.1, inv.b, nf, w));
            let (a, b) = (a.max(c), b.min(d));
            if a >= b {
                continue;
            }
            // en coma fija, con 24 bits de fracción
            const F: f64 = (1u64 << 24) as f64;
            let (mut u, mut v) = (((p.0 + a as f64 * inv.a) * F) as i64, ((p.1 + a as f64 * inv.b) * F) as i64);
            let (du, dv) = ((inv.a * F) as i64, (inv.b * F) as i64);
            for o in &mut o.px[y * w + a..y * w + b] {
                let idx = (((v >> 24).clamp(0, tope) as usize) << shift) | ((u >> 24).clamp(0, tope) as usize);
                *o = tex[idx].to_le_bytes().map(|x| x as f32 * (1.0 / 255.0));
                u += du;
                v += dv;
            }
        }
        Some(o)
    }

    /// Ayuda a hacer la textura, y vuelve cuando está entera. No se puede quedar esperando en círculo: un grupo nunca se contiene.
    fn textura(&mut self, g: &Lista, t: &Textura) {
        let n = t.n;
        let l = n.div_ceil(T);
        let c = &g.caja;
        let nf = n as f64;
        let m = M::new(nf / c.w(), 0.0, 0.0, nf / c.h(), -c.x0 * nf / c.w(), -c.y0 * nf / c.h());
        loop {
            let k = t.sig.fetch_add(1, Ordering::Relaxed);
            if k >= l * l {
                break;
            }
            let _cuenta = Cuenta(t, l * l);
            let ms = std::mem::take(&mut self.masc);
            let (x, y) = (k % l * T, k / l * T);
            let r = IRect::new(x as i32, y as i32, (x + T).min(n) as i32, (y + T).min(n) as i32);
            let mut c = self.capa(r);
            self.lista(g, &m, &Recorte::de(r), &mut c);
            for j in r.y0..r.y1 {
                let i = j as usize * n + x;
                for (o, p) in t.px[i..i + r.w()].iter().zip(c.fila(j)) {
                    o.store(u32::from_le_bytes(p.map(|v| (v * 255.0 + 0.5) as u8)), Ordering::Relaxed);
                }
            }
            self.suelta(c);
            self.masc = ms;
        }
        let mut h = t.hechos.lock().unwrap();
        while *h < l * l {
            h = t.fin.wait(h).unwrap();
        }
    }
    /// ¿Es un grupo de los que hay que dibujar finos?
    pub(super) fn toca_fino(&self, g: &Lista) -> bool {
        !g.llana && g.peso > if self.fina { REPE } else { RARO }
    }
}
