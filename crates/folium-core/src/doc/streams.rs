//! Los datos de los streams: descifrar y descomprimir.
use super::*;
use crate::crypt::Method;
use crate::filters::{self, Params};

impl Doc {
    /// El primer `endstream` a partir de `p`.
    pub(super) fn endstream(&self, p: usize) -> Option<usize> {
        let v = self.finales.get_or_init(|| {
            let (d, mut v, mut p) = (self.d(), vec![], 0);
            while let Some(i) = find(d, b"endstream", p) {
                v.push(i);
                p = i + 9;
            }
            v
        });
        v.get(v.partition_point(|x| *x < p)).copied()
    }
    pub(crate) fn crudo<'a>(&'a self, s: &'a Stream) -> &'a [u8] {
        match &s.raw {
            Raw::File(p, n) => self.data.get(*p..*p + *n).unwrap_or(&[]),
            Raw::Mem(v) => v,
        }
    }
    /// Los filtros y sus parámetros.
    pub(crate) fn filtros(&self, dic: &Dict) -> Vec<(Name, Params)> {
        let f = self.at2(dic, "Filter", "F");
        let p = self.at2(dic, "DecodeParms", "DP");
        let par = |o: &Obj| -> Params {
            let o = self.resolve(o);
            Params::new(self, o.as_dict())
        };
        match &f {
            Obj::Name(n) => {
                let p0 = match &p {
                    Obj::Array(a) => a.first().cloned().unwrap_or_default(),
                    o => o.clone(),
                };
                vec![(n.clone(), par(&p0))]
            }
            Obj::Array(a) => a
                .iter()
                .take(64)
                .enumerate()
                .filter_map(|(i, n)| {
                    let n = self.resolve(n);
                    let Obj::Name(n) = n else { return None };
                    let q = match &p {
                        Obj::Array(b) => b.get(i).cloned().unwrap_or_default(),
                        Obj::Dict(_) if a.len() == 1 => p.clone(),
                        _ => Obj::Null,
                    };
                    Some((n, par(&q)))
                })
                .collect(),
            _ => vec![],
        }
    }
    /// Los bytes tal y como estaban antes de cifrarlos.
    pub(crate) fn descifrado<'a>(&'a self, s: &'a Stream, fs: &mut Vec<(Name, Params)>) -> std::borrow::Cow<'a, [u8]> {
        let raw = self.crudo(s);
        let Some(c) = &self.crypt else {
            fs.retain(|f| &*f.0 != b"Crypt");
            return raw.into();
        };
        if matches!(s.raw, Raw::Mem(_)) || s.dict.get("Type").is_name("XRef") {
            return raw.into();
        }
        let mut m = c.stm;
        if s.dict.get("Type").is_name("Metadata") && !c.cifra_metadatos {
            m = Method::None;
        }
        if let Some(i) = fs.iter().position(|f| &*f.0 == b"Crypt") {
            m = c.metodo(&fs[i].1.nombre_cifrado);
            fs.remove(i);
        }
        if m == Method::None {
            return raw.into();
        }
        c.descifra(m, s.id, raw).into()
    }
    pub(super) fn decodifica(&self, s: &Stream, descifra: bool) -> Vec<u8> {
        let mut fs = self.filtros(&s.dict);
        let raw = if descifra { self.descifrado(s, &mut fs) } else { self.crudo(s).into() };
        let mut v: Option<Vec<u8>> = None;
        for (n, p) in &fs {
            let ent = v.as_deref().unwrap_or(&raw);
            v = Some(filters::aplica(self, n, p, ent, filters::TOPE));
        }
        v.unwrap_or_else(|| raw.into_owned())
    }
    /// Como `stream`, pero deja de descomprimir cuando ya está lo que hacía falta. `basta` mira lo que hay y dice hasta dónde seguir
    /// (lo que ya hay o menos, si es suficiente).
    pub(crate) fn stream_hasta(&self, s: &Stream, mut basta: impl FnMut(&[u8]) -> usize) -> Vec<u8> {
        let mut fs = self.filtros(&s.dict);
        let raw = self.descifrado(s, &mut fs);
        match &fs[..] {
            [(n, p)] if p.predictor < 2 && (&**n == b"FlateDecode" || &**n == b"Fl") => {
                let mut inf = filters::flate::Inflater::new(&raw);
                let mut o = vec![];
                let mut tope = 1 << 16;
                while inf.sigue(&mut o, tope) == filters::flate::Estado::Sigue && o.len() < filters::TOPE {
                    tope = basta(&o).min(filters::TOPE);
                    if tope <= o.len() {
                        return o;
                    }
                }
                if o.is_empty() { self.stream(s) } else { o }
            }
            _ => self.stream(s),
        }
    }
    /// ¿No hay más que espacios? Se mira sin tenerlo todo en memoria.
    pub(crate) fn en_blanco(&self, s: &Stream) -> bool {
        let blanco = |b: &[u8]| b.iter().all(|c| is_space(*c));
        let mut fs = self.filtros(&s.dict);
        let mut b = self.descifrado(s, &mut fs);
        while let Some((n, p)) = (!fs.is_empty()).then(|| fs.remove(0)) {
            if fs.is_empty() && p.predictor < 2 && (&*n == b"FlateDecode" || &*n == b"Fl") {
                let mut inf = filters::flate::Inflater::new(&b);
                let (mut o, mut sale) = (vec![], 0);
                loop {
                    let de = o.len();
                    let e = inf.sigue(&mut o, de + (1 << 18));
                    if !blanco(&o[de..]) {
                        return false;
                    }
                    sale += o.len() - de;
                    if e != filters::flate::Estado::Sigue || sale >= filters::TOPE {
                        // sin nada, quizá es que no se entiende
                        return sale > 0;
                    }
                    // lo que puede volver a citar
                    o.drain(..o.len().saturating_sub(1 << 15));
                }
            }
            b = filters::aplica(self, &n, &p, &b, filters::TOPE).into();
        }
        blanco(&b)
    }
    pub(crate) fn stream(&self, s: &Stream) -> Vec<u8> {
        self.decodifica(s, true)
    }
    /// Aplica los filtros hasta llegar a uno de imagen, que devuelve sin aplicar.
    pub(crate) fn stream_imagen<'a>(&'a self, s: &'a Stream, tope: usize) -> (std::borrow::Cow<'a, [u8]>, Option<(Name, Params)>) {
        let mut fs = self.filtros(&s.dict);
        let mut b = self.descifrado(s, &mut fs);
        let n = fs.len();
        for (i, (nom, p)) in fs.into_iter().enumerate() {
            if filters::de_imagen(&nom) && i + 1 == n {
                return (b, Some((nom, p)));
            }
            let t = if i + 1 == n { tope } else { filters::TOPE };
            b = filters::aplica(self, &nom, &p, &b, t).into();
        }
        (b, None)
    }
}
