//! Recortar los márgenes: qué parte de cada página está escrita. Para que la letra no cambie de tamaño de una página a otra, todas se
//! recortan igual, por donde cabe lo escrito en casi todas; a la que se salga de ahí se le deja lo que necesite.
use crate::libro::Libro;
use folium_core::hoja::Formato;
use crate::mira::Mira;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Izquierda, arriba, derecha y abajo, en puntos de la página.
pub type Caja = [f64; 4];

/// El lado mayor con que se dibuja una página para mirar dónde hay algo.
const LADO: f64 = 400.0;
/// Lo que se tiene que distinguir del papel.
const DISTINTO: i32 = 28;
/// Cuántas páginas se miran para saber cómo es el documento, y cuánto tiempo como mucho.
const MUESTRA: usize = 24;
const TIEMPO: Duration = Duration::from_millis(2500);
/// Lo que se deja alrededor de lo escrito, en partes del ancho.
const AIRE: f64 = 0.02;

/// Lo que ocupa lo escrito en una página; nada si está en blanco. Sin valor si se ha encendido `cancela`.
pub fn escrito(l: &Libro, i: usize, guarda: bool, cancela: &AtomicBool) -> Option<Option<Caja>> {
    let m = l.medidas(i);
    let k = LADO / m.0.max(m.1).max(1.0);
    let (w, h) = (((m.0 * k).round() as usize).max(1), ((m.1 * k).round() as usize).max(1));
    let mut px = vec![255u8; w * h * 4];
    let (ex, ey) = (w as f64 / m.0, h as f64 / m.1);
    if guarda {
        l.dibuja(i, &Mira::default(), ex, ey, 0.0, 0.0, w, h, &mut px, w * 4, Formato::Rgba, Some(cancela), Some(cancela));
    } else {
        l.miniatura(i, &Mira::default(), w, h, false, &mut px, w * 4, Formato::Rgba, Some(cancela));
    }
    if cancela.load(Ordering::Relaxed) {
        return None;
    }
    Some(donde_hay(&px, w, h).map(|c| [c[0] as f64 / ex, c[1] as f64 / ey, c[2] as f64 / ex, c[3] as f64 / ey]))
}

/// El rectángulo que ocupa lo que no es papel. Los puntos sueltos no cuentan: suelen ser suciedad del escáner.
fn donde_hay(px: &[u8], w: usize, h: usize) -> Option<[usize; 4]> {
    let px = px.as_chunks::<4>().0;
    // el papel es lo que más hay, y puede no ser blanco
    let gris = |p: &[u8; 4]| (p[0] as i32 * 77 + p[1] as i32 * 151 + p[2] as i32 * 28) >> 8;
    let mut cuantos = [0u32; 32];
    px.iter().for_each(|p| cuantos[gris(p) as usize / 8] += 1);
    let papel = (0..32).max_by_key(|i| cuantos[*i]).unwrap_or(31);
    let (mut s, mut n) = ([0i64; 3], 0i64);
    for p in px.iter().filter(|p| gris(p) as usize / 8 == papel) {
        (0..3).for_each(|c| s[c] += p[c] as i64);
        n += 1;
    }
    let papel = s.map(|v| (v / n.max(1)) as i32);
    let hay: Vec<bool> = px.iter().map(|p| (0..3).any(|c| (p[c] as i32 - papel[c]).abs() > DISTINTO)).collect();
    let en = |x: usize, y: usize| x < w && y < h && hay[y * w + x];
    let mut r: Option<[usize; 4]> = None;
    for y in 0..h {
        for x in (0..w).filter(|x| hay[y * w + x]) {
            let vecinos = (0..9).filter(|k| *k != 4 && en((x + k % 3).wrapping_sub(1), (y + k / 3).wrapping_sub(1))).count();
            if vecinos > 0 {
                let q = r.get_or_insert([x, y, x + 1, y + 1]);
                *q = [q[0].min(x), q[1].min(y), q[2].max(x + 1), q[3].max(y + 1)];
            }
        }
    }
    r
}

fn junta(a: Caja, b: Caja) -> Caja {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}
/// Con un poco de aire alrededor y sin salirse de la página.
fn con_aire(c: Caja, m: (f64, f64)) -> Caja {
    let a = AIRE * m.0;
    [(c[0] - a).max(0.0), (c[1] - a).max(0.0), (c[2] + a).min(m.0), (c[3] + a).min(m.1)]
}

/// Cómo se recortan casi todas las páginas: las que miden como la mayoría.
#[derive(Clone, Debug, PartialEq)]
pub struct Comunes {
    pub medidas: (f64, f64),
    /// Las impares y las pares, que en un libro no tienen los márgenes en el mismo sitio. Las dos miden igual.
    pub cajas: [Caja; 2],
}
impl Comunes {
    /// Mira unas cuantas páginas de todo el documento. Nada si se enciende `cancela` o si no hay nada escrito.
    pub fn nuevas(l: &Libro, cancela: &AtomicBool) -> Option<Comunes> {
        let n = l.paginas();
        let t = Instant::now();
        let mut v: Vec<(usize, (f64, f64), Caja)> = vec![];
        // salteadas, y que haya tantas pares como impares
        let cuantas = MUESTRA.min(n);
        for k in 0..cuantas {
            // por si no da tiempo a todas, primero de cuatro en cuatro
            let k = (0..4).flat_map(|r| (r..cuantas).step_by(4)).nth(k).unwrap();
            let i = if n <= MUESTRA { k } else { (k * (n - 1) / (cuantas - 1)) & !1 | (k & 1) }.min(n - 1);
            if let Some(c) = escrito(l, i, false, cancela)? {
                v.push((i, l.medidas(i), c));
            }
            if t.elapsed() > TIEMPO {
                break;
            }
        }
        Comunes::de_muestra(&v)
    }
    fn de_muestra(v: &[(usize, (f64, f64), Caja)]) -> Option<Comunes> {
        let medidas = v.iter().map(|x| x.1).max_by_key(|m| v.iter().filter(|x| iguales(x.1, *m)).count())?;
        let v: Vec<_> = v.iter().filter(|x| iguales(x.1, medidas)).collect();
        // con muy pocas páginas no se sabe si pares e impares van distintas
        let pocas = (0..2).any(|par| v.iter().filter(|x| x.0 % 2 == par).count() < 5);
        let de = |par: usize| {
            let c: Vec<Caja> = v.iter().filter(|x| pocas || x.0 % 2 == par).map(|x| x.2).collect();
            // por cada lado se dejan fuera unas pocas, como la cubierta: esas llevarán lo suyo
            let lado = |k: usize| {
                let mut s: Vec<f64> = c.iter().map(|c| if k < 2 { c[k] } else { -c[k] }).collect();
                s.sort_by(f64::total_cmp);
                s.get((s.len() + 1) / 6).map(|x| if k < 2 { *x } else { -x })
            };
            Some([lado(0)?, lado(1)?, lado(2)?, lado(3)?]).filter(|c| c[0] < c[2] && c[1] < c[3])
        };
        let (mut a, mut b) = (con_aire(de(0)?, medidas), con_aire(de(1)?, medidas));
        // casi igual es igual
        if (a[0] - b[0]).abs() < 0.015 * medidas.0 && (a[2] - b[2]).abs() < 0.015 * medidas.0 {
            a = junta(a, b);
            b = a;
        }
        let ancho = (a[2] - a[0]).max(b[2] - b[0]);
        let (y0, y1) = (a[1].min(b[1]), a[3].max(b[3]));
        let cajas = [a, b].map(|c| {
            let x0 = (c[0] - (ancho - (c[2] - c[0])) / 2.0).clamp(0.0, medidas.0 - ancho);
            [x0, y0, x0 + ancho, y1]
        });
        Some(Comunes { medidas, cajas })
    }
    /// Por dónde se recorta la página `i` mientras no se sepa más de ella. Nada si va entera.
    pub fn caja(&self, i: usize, m: (f64, f64)) -> Option<Caja> {
        iguales(m, self.medidas).then_some(self.cajas[i % 2]).filter(|c| compensa(c, m))
    }
    /// Y sabiendo lo que lleva escrito.
    pub fn con_lo_suyo(&self, i: usize, m: (f64, f64), suyo: Option<Caja>) -> Option<Caja> {
        let suyo = suyo.map(|c| con_aire(c, m));
        let c = match (self.caja(i, m), suyo) {
            (Some(c), Some(s)) => {
                // por un pelo no se cambia de tamaño
                let a = AIRE * m.0;
                let se_sale = s[0] + a < c[0] || s[1] + a < c[1] || s[2] - a > c[2] || s[3] - a > c[3];
                Some(if se_sale { junta(c, s) } else { c })
            }
            (Some(c), None) => Some(c),
            // de las que no miden como las demás, lo suyo
            (None, s) if !iguales(m, self.medidas) => s,
            _ => None,
        };
        c.filter(|c| compensa(c, m))
    }
}
fn iguales(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 2.0 && (a.1 - b.1).abs() < 2.0
}
fn compensa(c: &Caja, m: (f64, f64)) -> bool {
    c[2] - c[0] < 0.98 * m.0 || c[3] - c[1] < 0.98 * m.1
}

#[derive(Default)]
struct Estado {
    pedidos: Vec<usize>,
    comunes: Option<Comunes>,
    /// Las de las páginas que ya se han mirado.
    suyas: HashMap<usize, Option<Caja>>,
    /// Ha cambiado algo desde la última vez que se preguntó.
    nuevo: bool,
    /// Está mirando una página.
    mira: bool,
    fin: bool,
}
/// Mira en segundo plano por dónde se recorta cada página.
pub struct Recortes {
    e: Arc<(Mutex<Estado>, Condvar)>,
    cancela: Arc<AtomicBool>,
}
impl Recortes {
    pub fn nuevos(libro: Arc<Libro>, avisa: Arc<dyn Fn() + Send + Sync>) -> Recortes {
        let e: Arc<(Mutex<Estado>, Condvar)> = Default::default();
        let cancela: Arc<AtomicBool> = Default::default();
        let (f, c) = (e.clone(), cancela.clone());
        std::thread::spawn(move || {
            let Some(k) = Comunes::nuevas(&libro, &c) else { return };
            {
                let mut e = f.0.lock().unwrap();
                e.comunes = Some(k.clone());
                e.nuevo = true;
            }
            avisa();
            loop {
                let i = {
                    let mut e = f.1.wait_while(f.0.lock().unwrap(), |e| e.pedidos.is_empty() && !e.fin).unwrap();
                    if e.fin {
                        return;
                    }
                    e.mira = true;
                    e.pedidos.remove(0)
                };
                let Some(s) = escrito(&libro, i, true, &c) else { return };
                let m = libro.medidas(i);
                let s = k.con_lo_suyo(i, m, s);
                let cambia = s != k.caja(i, m);
                let mut e = f.0.lock().unwrap();
                e.suyas.insert(i, s);
                e.mira = false;
                e.nuevo |= cambia;
                drop(e);
                if cambia {
                    avisa();
                }
            }
        });
        Recortes { e, cancela }
    }
    /// Cambia las páginas que hay que mirar, por orden de prisa.
    pub fn pide(&self, v: impl Iterator<Item = usize>) {
        let mut e = self.e.0.lock().unwrap();
        let faltan = v.filter(|i| !e.suyas.contains_key(i)).collect();
        e.pedidos = faltan;
        self.e.1.notify_one();
    }
    /// ¿Hay algo nuevo? Solo lo dice una vez.
    pub fn nuevo(&self) -> bool {
        std::mem::take(&mut self.e.0.lock().unwrap().nuevo)
    }
    /// ¿Puede que haya algo nuevo dentro de poco?
    pub fn ocupado(&self) -> bool {
        let e = self.e.0.lock().unwrap();
        e.comunes.is_none() || e.mira || !e.pedidos.is_empty()
    }
    /// Por dónde se recorta cada página, con sus medidas.
    pub fn cajas<'a>(&self, medidas: impl Iterator<Item = (f64, f64)> + 'a) -> Vec<Option<Caja>> {
        let e = self.e.0.lock().unwrap();
        medidas.enumerate().map(|(i, m)| e.suyas.get(&i).copied().unwrap_or_else(|| e.comunes.as_ref().and_then(|c| c.caja(i, m)))).collect()
    }
}
impl Drop for Recortes {
    fn drop(&mut self) {
        self.cancela.store(true, Ordering::Relaxed);
        self.e.0.lock().unwrap().fin = true;
        self.e.1.notify_one();
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    const M: (f64, f64) = (600.0, 800.0);

    #[test]
    fn el_papel_no_cuenta() {
        let (w, h) = (20, 30);
        let mut px = [240u8, 230, 210, 255].repeat(w * h);
        assert_eq!(donde_hay(&px, w, h), None);
        let mut pon = |x: usize, y: usize, v: u8| px[(y * w + x) * 4..][..3].fill(v);
        // una mota suelta, una sombra que casi no se ve y dos puntos juntos
        pon(1, 1, 0);
        pon(3, 20, 220);
        pon(8, 10, 40);
        pon(9, 11, 40);
        assert_eq!(donde_hay(&px, w, h), Some([8, 10, 10, 12]));
    }
    #[test]
    fn como_un_libro() {
        // las pares con el margen ancho a la derecha, y una cubierta que lo llena todo
        let mut v: Vec<_> = (1..21).map(|i| (i, M, if i % 2 == 0 { [60.0, 80.0, 460.0, 700.0] } else { [140.0, 80.0, 540.0, 690.0] })).collect();
        v.push((0, M, [0.0, 0.0, 600.0, 800.0]));
        let c = Comunes::de_muestra(&v).unwrap();
        assert_eq!(c.caja(2, M), Some([48.0, 68.0, 472.0, 712.0]));
        assert_eq!(c.caja(3, M), Some([128.0, 68.0, 552.0, 712.0]));
        // la cubierta, entera; una con algo en el margen, hasta ahí; una de otro tamaño, lo suyo
        assert_eq!(c.con_lo_suyo(0, M, Some([0.0, 0.0, 600.0, 800.0])), None);
        assert_eq!(c.con_lo_suyo(2, M, Some([60.0, 80.0, 500.0, 300.0])), Some([48.0, 68.0, 512.0, 712.0]));
        assert_eq!(c.con_lo_suyo(2, M, Some([200.0, 300.0, 465.0, 320.0])), c.caja(2, M));
        assert_eq!(c.caja(4, (900.0, 500.0)), None);
        assert_eq!(c.con_lo_suyo(4, (900.0, 500.0), Some([100.0, 100.0, 800.0, 400.0])), Some([82.0, 82.0, 818.0, 418.0]));
        // en blanco, como las demás
        assert_eq!(c.con_lo_suyo(2, M, None), c.caja(2, M));
    }
}
