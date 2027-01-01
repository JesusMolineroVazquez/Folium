//! El estado gráfico.
use super::*;
use crate::path::Trazo;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Clone)]
pub(super) struct Color {
    pub(super) cs: Arc<Cs>,
    pub(super) tinta: Tinta,
}

#[derive(Clone)]
pub(super) struct Gs {
    pub(super) ctm: M,
    pub(super) clip: u32,
    pub(super) f: Color,
    pub(super) s: Color,
    pub(super) trazo: Arc<Trazo>,
    pub(super) af: f32,
    pub(super) as_: f32,
    pub(super) bm: Mezcla,
    pub(super) masc: Option<Arc<Mascara>>,
    pub(super) fuente: Option<Arc<Fuente>>,
    pub(super) cuerpo: f64,
    pub(super) tc: f64,
    pub(super) tw: f64,
    pub(super) th: f64,
    pub(super) tl: f64,
    pub(super) alza: f64,
    pub(super) modo: i64,
    /// `TK`: las letras que se pisan dentro de un objeto de texto no se suman.
    pub(super) tk: bool,
}

impl Gs {
    pub(super) fn new() -> Gs {
        let negro = Color { cs: Cs::gris(), tinta: Tinta::Color([0.0; 3]) };
        Gs {
            ctm: M::ID,
            clip: 0,
            f: negro.clone(),
            s: negro,
            trazo: Arc::new(Trazo::default()),
            af: 1.0,
            as_: 1.0,
            bm: Mezcla::Normal,
            masc: None,
            fuente: None,
            cuerpo: 0.0,
            tc: 0.0,
            tw: 0.0,
            th: 1.0,
            tl: 0.0,
            alza: 0.0,
            modo: 0,
            tk: true,
        }
    }
    /// Todo lo que hereda un formulario, resumido en un número.
    pub(super) fn huella(&self, res: &Obj, propio: bool) -> u64 {
        let mut h = DefaultHasher::new();
        for c in [&self.f, &self.s] {
            (Arc::as_ptr(&c.cs) as usize).hash(&mut h);
            huella_tinta(&c.tinta, &mut h);
        }
        let t = &self.trazo;
        for x in [t.ancho, t.inglete, t.fase, self.cuerpo, self.tc, self.tw, self.th, self.tl, self.alza, self.af as f64, self.as_ as f64] {
            x.to_bits().hash(&mut h);
        }
        t.guion.iter().for_each(|g| g.huella(&mut h));
        (t.remate, t.union, self.bm as u8, self.modo, self.tk).hash(&mut h);
        if let Some(m) = &self.masc {
            m.id.hash(&mut h);
            huella_m(&m.m, &mut h);
        }
        self.fuente.as_ref().map(|f| f.id).hash(&mut h);
        if !propio {
            res.as_dict().map(|d| Arc::as_ptr(d) as usize).hash(&mut h);
        }
        h.finish()
    }
}

pub(super) fn huella_m(m: &M, h: &mut DefaultHasher) {
    for x in [m.a, m.b, m.c, m.d, m.e, m.f] {
        x.to_bits().hash(h);
    }
}

fn huella_tinta(t: &Tinta, h: &mut DefaultHasher) {
    match t {
        Tinta::Color(c) => c.map(|x| x.to_bits()).hash(h),
        Tinta::Mosaico(p) => {
            1.hash(h);
            p.l.id.hash(h);
            huella_m(&p.m, h);
        }
        Tinta::Degradado(s, m) => {
            2.hash(h);
            (Arc::as_ptr(s) as usize).hash(h);
            huella_m(m, h);
        }
        Tinta::Nada => 3.hash(h),
    }
}
