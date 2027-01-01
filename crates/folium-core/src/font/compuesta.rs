//! Las fuentes compuestas (Type 0), con códigos de varios bytes.
use super::*;

/// Los CMaps que pueden ir en cadena. Solo protege la pila: los que dan vueltas se ven porque se repiten.
const CADENA: usize = 500;
/// El CMap de un flujo, con los que llama por `/UseCMap`, que a su vez pueden llamar a otros. `ya` son los que han llevado hasta él.
fn cmap_de(doc: &Doc, s: &Stream, ya: &mut Vec<u32>) -> CMap {
    ya.push(s.id.0);
    let base = match doc.at(&s.dict, "UseCMap") {
        Obj::Name(n) => std::str::from_utf8(&n).ok().and_then(CMap::conocido),
        Obj::Stream(b) if ya.len() < CADENA && !ya.contains(&b.id.0) => Some(Arc::new(cmap_de(doc, &b, ya))),
        _ => None,
    };
    let mut c = CMap::lee(&doc.stream(s), base);
    if let Some(v) = doc.at(&s.dict, "WMode").int() {
        c.vertical = v == 1;
    }
    c
}

impl Fuente {
    pub(super) fn compuesta(&mut self, doc: &Doc, d: &Dict, nombre: String) {
        let ds = doc.at(d, "DescendantFonts");
        let df = match &ds {
            Obj::Array(a) => a.first().map(|o| doc.resolve(o)).unwrap_or_default(),
            o => o.clone(),
        };
        let df = df.as_dict().cloned().unwrap_or_default();
        let e = doc.at(d, "Encoding");
        let cmap = match &e {
            Obj::Name(n) => std::str::from_utf8(n).ok().and_then(CMap::conocido),
            Obj::Stream(s) => Some(Arc::new(cmap_de(doc, s, &mut vec![]))),
            _ => None,
        }
        .unwrap_or_else(|| Arc::new(CMap::identidad(e.as_name().is_some_and(|n| n.ends_with(b"-V")))));
        self.vertical = cmap.vertical;
        let nd = doc.at(&df, "BaseFont").as_name().map(|n| sin_prefijo(&String::from_utf8_lossy(n)).to_string()).filter(|n| !n.is_empty()).unwrap_or(nombre);
        let mut desc = descriptor(doc, &df, nd);
        (self.sube, self.baja) = (desc.sube, desc.baja);
        self.simbolo = desc.nombre.starts_with("Symbol");
        let si = doc.at(&df, "CIDSystemInfo");
        let orden = si.as_dict().and_then(|s| doc.at(s, "Ordering").as_str().map(|s| String::from_utf8_lossy(s).into_owned())).unwrap_or_default();
        let mapa = doc.at(&df, "CIDToGIDMap");
        let tipo2 = doc.at(&df, "Subtype").is_name("CIDFontType2");
        let mut repuesto = false;
        let a_gid = match desc.prog.take() {
            Some(p) => {
                self.prog = p;
                match (&self.prog, mapa.as_stream()) {
                    (_, Some(s)) if tipo2 || !matches!(&self.prog, Prog::Cff(c) if c.cid) => AGid::Tabla(doc.stream(s)),
                    (Prog::Cff(c), _) if c.cid && !tipo2 => AGid::Cff,
                    (Prog::Cff(c), _) if c.cid => AGid::Cff,
                    _ => AGid::Igual,
                }
            }
            None => {
                repuesto = true;
                let uni = cmap::cid_a_unicode(&orden);
                let cjk = uni.is_some();
                let (fam, _) = familia(&desc);
                let sis = if cjk { sistema::cjk(&orden, fam == Familia::Serif || desc.nombre.contains("Min") || desc.nombre.contains("Song") || desc.nombre.contains("Ming")) } else { sistema::habitual(&pelado(&desc.nombre), desc.negrita, desc.cursiva).or_else(|| sistema::por_nombre(&desc.nombre)) };
                let p = sis.unwrap_or_else(|| de_casa(fam, desc.negrita, desc.cursiva));
                let o = match &p {
                    Prog::Tt(t) => t.unicode().unwrap_or(usize::MAX),
                    _ => usize::MAX,
                };
                self.prog = p;
                AGid::Unicode(uni, o)
            }
        };
        let mut anchos = crate::rapido::Mapa::default();
        if let Some(w) = doc.at(&df, "W").as_array() {
            let mut i = 0;
            while i + 1 < w.len() {
                let Some(a) = doc.resolve(&w[i]).int() else {
                    i += 1;
                    continue;
                };
                match doc.resolve(&w[i + 1]) {
                    Obj::Array(v) => {
                        for (k, x) in v.iter().enumerate() {
                            if let Some(x) = doc.resolve(x).num() {
                                anchos.insert((a + k as i64) as u32, x as f32);
                            }
                        }
                        i += 2;
                    }
                    b => {
                        let Some(x) = w.get(i + 2).and_then(|x| doc.resolve(x).num()) else { break };
                        let b = b.int().unwrap_or(a);
                        for c in a..=b.min(a + 0xFFFF) {
                            anchos.insert(c as u32, x as f32);
                        }
                        i += 3;
                    }
                }
            }
        }
        let mut w2 = HashMap::new();
        if let Some(w) = doc.at(&df, "W2").as_array() {
            let mut i = 0;
            let n = |k: usize| w.get(k).and_then(|x| doc.resolve(x).num()).unwrap_or(0.0) as f32;
            while i + 1 < w.len() {
                let a = n(i) as i64;
                match doc.resolve(&w[i + 1]) {
                    Obj::Array(v) => {
                        let v: Vec<f32> = v.iter().map(|x| doc.resolve(x).num().unwrap_or(0.0) as f32).collect();
                        for (k, t) in v.chunks_exact(3).enumerate() {
                            w2.insert((a + k as i64) as u32, (t[0], t[1], t[2]));
                        }
                        i += 2;
                    }
                    b => {
                        let b = b.int().unwrap_or(a);
                        for c in a..=b.min(a + 0xFFFF) {
                            w2.insert(c as u32, (n(i + 2), n(i + 3), n(i + 4)));
                        }
                        i += 5;
                    }
                }
            }
        }
        let dw2 = doc.nums(&doc.at(&df, "DW2")).filter(|v| v.len() >= 2).map_or((880.0, -1000.0), |v| (v[0], v[1]));
        self.modo = Modo::Compuesta(Box::new(Cid { cmap, a_gid, anchos, dw: doc.at(&df, "DW").num().unwrap_or(1000.0), w2, dw2, repuesto, orden }));
    }
    pub(super) fn cid(&self, c: &Cid, v: u32, n: usize) -> Letra {
        let cid = c.cmap.cid(v, n).unwrap_or(0);
        let w = c.anchos.get(&cid).map_or(c.dw, |w| *w as f64) / 1000.0;
        let mut l = Letra { cod: v, n: n as u8, ancho: w, ..Default::default() };
        l.gid = match &c.a_gid {
            AGid::Igual => cid,
            AGid::Tabla(t) => match t.get(2 * cid as usize..2 * cid as usize + 2) {
                Some(b) => (b[0] as u32) << 8 | b[1] as u32,
                None => 0,
            },
            AGid::Cff => match &self.prog {
                Prog::Cff(f) => f.de_cid(cid).unwrap_or(0),
                _ => cid,
            },
            AGid::Unicode(m, o) => {
                let u = self
                    .a_uni
                    .as_ref()
                    .and_then(|m| m.uni.get(&v).copied())
                    .or_else(|| m.as_ref().and_then(|m| m.get(&cid).copied()))
                    .or(if m.is_none() { Some(v) } else { None });
                match (&self.prog, u) {
                    (Prog::Tt(t), Some(u)) if *o != usize::MAX => match t.busca(*o, u) {
                        0 => NADA,
                        g => g,
                    },
                    _ => NADA,
                }
            }
        };
        if c.repuesto && l.gid != NADA && w > 0.0 {
            if let Some(s) = self.prog.ancho(l.gid).filter(|s| *s > 0.0) {
                if w / s < 0.98 {
                    l.ex = (w / s).max(0.3) as f32;
                }
            }
        }
        if self.vertical {
            let (w1, vx, vy) = c.w2.get(&cid).map_or((c.dw2.1, w * 500.0, c.dw2.0), |t| (t.0 as f64, t.1 as f64, t.2 as f64));
            l.ancho = w1 / 1000.0;
            l.vert = ((vx / 1000.0) as f32, (vy / 1000.0) as f32);
        }
        l
    }
}
