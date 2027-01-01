//! La página ya interpretada: una lista de lo que hay que pintar, que se puede dibujar a cualquier tamaño.
use crate::color::Rgb;
use crate::font::Fuente;
use crate::geom::{Rect, M};
use crate::image;
use crate::path::{Bloque, Cajas, Path, Trazo, Tz};
use crate::shading::Degradado;
use std::sync::{Arc, OnceLock};

#[derive(Default)]
pub struct Lista {
    pub items: Vec<Item>,
    pub clips: Vec<Nodo>,
    pub estados: Vec<Estado>,
    pub tintas: Vec<Tinta>,
    pub trazos: Vec<(Trazo, M)>,
    /// Trazados de toda la lista, seguidos.
    pub ops: Vec<u8>,
    pub pts: Vec<(f64, f64)>,
    /// Rectángulos sueltos, sin necesidad de guardar sus 5 órdenes y 4 puntos.
    pub rects: Vec<Rect>,
    /// De los trazados enormes, por dónde empiezan en `ops`, sus trozos.
    pub bloques: std::collections::HashMap<u32, Vec<Bloque>>,
    pub letras: Vec<Pos>,
    pub caja: Rect,
    /// Cuánto cuesta dibujarla, contando lo que lleva dentro.
    pub peso: f64,
    /// ¿Todo se pinta en modo normal, sin máscaras ni nada que mire al fondo?
    pub llana: bool,
    /// Lleva dentro algo que pone su propia opacidad, fusión o máscara, en vez de quedarse con las que había.
    pub suyo: bool,
    /// Si el grupo dice en qué espacio se funden sus colores, si es en el de las cuatro tintas.
    pub cmyk: Option<bool>,
    /// Distinta en cada lista, para las cachés.
    pub id: usize,
    /// Lo que da `cajones`, en cuanto se haya pedido.
    pub cajones: OnceLock<Vec<[f32; 4]>>,
    pub cajas: Cajas,
    /// Lo que da `paso`, en cuanto se haya pedido.
    pub pasos: OnceLock<Vec<(u32, f32)>>,
}
/// Cuántos elementos seguidos comparten caja en `Lista::cajones`.
pub const CAJON: usize = 64;
#[derive(Clone, Copy)]
pub struct Pos {
    pub gid: u32,
    pub ex: f32,
    pub x: f64,
    pub y: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct Trozo {
    pub o: u32,
    pub no: u32,
    pub p: u32,
    pub np: u32,
}
pub struct Item {
    pub que: Que,
    /// 0: sin recorte; si no, el nodo `clip - 1`.
    pub clip: u32,
    pub est: u32,
    pub caja: [f32; 4],
}
pub enum Que {
    /// Con `sueltos`, son rectángulos que venían por separado.
    Relleno { t: Trozo, par: bool, tinta: u32, sueltos: bool },
    /// Un solo rectángulo opaco (índice en `Lista::rects`).
    Rect { i: u32, tinta: u32 },
    Trazo { t: Trozo, trazo: u32, tinta: u32 },
    Glifos { f: Arc<Fuente>, m: [f32; 4], de: u32, a: u32, tinta: u32 },
    Imagen { r: Arc<image::Ref>, m: Box<M> },
    Plantilla { r: Arc<image::Ref>, m: Box<M>, tinta: u32 },
    /// Con `fondo`, también pinta el suyo donde no llega.
    Degradado { s: Arc<Degradado>, m: Box<M>, fondo: bool },
    /// Se dibuja tal cual, como si estuviera escrito aquí.
    Forma { l: Arc<Lista>, m: Box<M> },
    Grupo { l: Arc<Lista>, m: Box<M>, aislado: bool, ko: bool },
}
#[derive(Clone)]
pub enum Tinta {
    Color(Rgb),
    Mosaico(Arc<Mosaico>),
    Degradado(Arc<Degradado>, M),
    /// No deja marca.
    Nada,
}
pub struct Mosaico {
    pub l: Arc<Lista>,
    /// Del espacio de la celda al de la lista.
    pub m: M,
    pub caja: Rect,
    /// De una celda a otra; 0 si solo hay una.
    pub px: f64,
    pub py: f64,
}
pub struct Nodo {
    pub padre: u32,
    pub que: Clip,
    /// Lo que deja pasar, contando los de arriba.
    pub caja: Rect,
    /// El último elemento que necesita este recorte, él mismo o para sacar de él otro.
    pub hasta: u32,
}
pub enum Clip {
    Rect(Rect),
    Path(Path, bool),
}
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Mezcla {
    #[default]
    Normal,
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
}
impl Mezcla {
    pub fn de(n: &[u8]) -> Option<Mezcla> {
        use Mezcla::*;
        Some(match n {
            b"Normal" | b"Compatible" => Normal,
            b"Multiply" => Multiply,
            b"Screen" => Screen,
            b"Overlay" => Overlay,
            b"Darken" => Darken,
            b"Lighten" => Lighten,
            b"ColorDodge" => ColorDodge,
            b"ColorBurn" => ColorBurn,
            b"HardLight" => HardLight,
            b"SoftLight" => SoftLight,
            b"Difference" => Difference,
            b"Exclusion" => Exclusion,
            b"Hue" => Hue,
            b"Saturation" => Saturation,
            b"Color" => Color,
            b"Luminosity" => Luminosity,
            _ => return None,
        })
    }
}
#[derive(Clone)]
pub struct Estado {
    pub alfa: f32,
    pub mezcla: Mezcla,
    pub masc: Option<Arc<Mascara>>,
}
impl Estado {
    pub fn igual(&self, o: &Estado) -> bool {
        self.alfa == o.alfa
            && self.mezcla == o.mezcla
            && match (&self.masc, &o.masc) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                _ => false,
            }
    }
    pub fn llano(&self) -> bool {
        self.alfa == 1.0 && self.mezcla == Mezcla::Normal && self.masc.is_none()
    }
}
/// Máscara blanda.
#[derive(Clone)]
pub struct Mascara {
    pub l: Arc<Lista>,
    pub m: M,
    pub luz: bool,
    pub fondo: Rgb,
    pub tr: Option<Box<[f32; 256]>>,
    /// Distinto en cada máscara. La misma, vista desde un formulario, lo conserva.
    pub id: usize,
}

impl Lista {
    /// Lo que ocupa en memoria, más o menos, contando lo que lleva dentro.
    pub fn bytes(&self) -> usize {
        self.pesa(&mut Default::default())
    }
    fn pesa(&self, vistas: &mut std::collections::HashSet<usize>) -> usize {
        fn v<T>(v: &Vec<T>) -> usize {
            v.capacity() * std::mem::size_of::<T>()
        }
        if !vistas.insert(self.id) {
            return 0;
        }
        let clip = |n: &Nodo| if let Clip::Path(p, _) = &n.que { v(&p.ops) + v(&p.p) } else { 0 };
        let dentro = |l: &Arc<Lista>, vistas: &mut _| l.pesa(vistas);
        v(&self.items) + v(&self.clips) + v(&self.ops) + v(&self.pts) + v(&self.rects) + v(&self.letras)
            + self.clips.iter().map(clip).sum::<usize>()
            + self.items.iter().map(|i| if let Que::Forma { l, .. } | Que::Grupo { l, .. } = &i.que { dentro(l, vistas) } else { 0 }).sum::<usize>()
            + self.tintas.iter().map(|t| if let Tinta::Mosaico(m) = t { dentro(&m.l, vistas) } else { 0 }).sum::<usize>()
    }
    /// La caja que envuelve a cada `CAJON` elementos seguidos: lo que va junto en la página suele ir junto en la lista, y así no hay
    /// que mirarlos todos para saber cuáles se ven.
    pub fn cajones(&self) -> &[[f32; 4]] {
        self.cajones.get_or_init(|| {
            let junta = |c: &[Item]| {
                c.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |r, i| {
                    // con un infinito no se podría hacer la cuenta de dónde cae
                    let c = i.caja.map(|v| v.clamp(-1e30, 1e30));
                    [r[0].min(c[0]), r[1].min(c[1]), r[2].max(c[2]), r[3].max(c[3])]
                })
            };
            self.items.chunks(CAJON).map(junta).collect()
        })
    }
    /// Si el trazo `t` es parte de un rayado derecho, a qué distancia va una raya de la siguiente.
    pub fn paso(&self, t: &Trozo) -> Option<f32> {
        let v = self.pasos.get_or_init(|| crate::path::pasos(self.items.iter().filter_map(|i| if let Que::Trazo { t, trazo, .. } = &i.que { Some((t.o, *trazo, self.tz(t))) } else { None })));
        v.binary_search_by_key(&t.o, |x| x.0).ok().map(|i| v[i].1)
    }
    #[inline]
    pub fn tz(&self, t: &Trozo) -> Tz<'_> {
        let bloques = if self.bloques.is_empty() { &[] } else { self.bloques.get(&t.o).map_or(&[][..], |v| v) };
        Tz { ops: &self.ops[t.o as usize..(t.o + t.no) as usize], p: &self.pts[t.p as usize..(t.p + t.np) as usize], bloques, cajas: Some((&self.cajas, &self.pts)), base: t.p as usize }
    }
    pub fn mete(&mut self, p: &Path, m: &M) -> (Trozo, Rect) {
        let t = Trozo { o: self.ops.len() as u32, no: p.ops.len() as u32, p: self.pts.len() as u32, np: p.p.len() as u32 };
        self.ops.extend_from_slice(&p.ops);
        let mut r = Rect::NADA;
        if *m == M::ID {
            for q in &p.p {
                r.mas(q.0, q.1);
            }
            self.pts.extend_from_slice(&p.p);
        } else {
            self.pts.extend(p.p.iter().map(|q| {
                let q = m.ap(q.0, q.1);
                r.mas(q.0, q.1);
                q
            }));
        }
        (t, r)
    }
}
/// A 32 bits, sin que la caja mengüe al redondear.
pub fn caja32(r: &Rect) -> [f32; 4] {
    let abajo = |x: f64| (x as f32).next_down();
    let arriba = |x: f64| (x as f32).next_up();
    [abajo(r.x0), abajo(r.y0), arriba(r.x1), arriba(r.y1)]
}
pub fn de32(r: &[f32; 4]) -> Rect {
    Rect::new(r[0] as f64, r[1] as f64, r[2] as f64, r[3] as f64)
}
