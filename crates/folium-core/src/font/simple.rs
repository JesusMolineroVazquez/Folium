//! Las fuentes simples: Type 1 y TrueType, con un byte por letra.
use super::*;

impl Fuente {
    /// Nombres de la codificación: la de partida (si se dice cuál) y los cambios.
    pub(super) fn codificacion(doc: &Doc, d: &Dict) -> (Option<usize>, Vec<Option<String>>, bool) {
        let conocida = |o: &Obj| match o.as_name() {
            Some(b"WinAnsiEncoding") => Some(cod::WIN),
            Some(b"MacRomanEncoding") => Some(cod::MAC),
            Some(b"StandardEncoding") => Some(cod::STD),
            Some(b"MacExpertEncoding") => Some(cod::MACEXPERTA),
            _ => None,
        };
        let e = doc.at(d, "Encoding");
        let mut dif = vec![None; 256];
        let mut hay = false;
        let mut base = conocida(&e);
        if let Some(e) = e.as_dict() {
            base = conocida(&doc.at(e, "BaseEncoding"));
            let mut c = 0i64;
            for o in doc.at(e, "Differences").as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
                match doc.resolve(o) {
                    Obj::Name(n) => {
                        if (0..256).contains(&c) {
                            dif[c as usize] = Some(String::from_utf8_lossy(&n).into_owned());
                            hay = true;
                        }
                        c += 1;
                    }
                    o => {
                        if let Some(n) = o.int() {
                            c = n;
                        }
                    }
                }
            }
        }
        (base, dif, hay)
    }
    pub(super) fn anchos(doc: &Doc, d: &Dict, falta: f64) -> Option<Vec<Option<f64>>> {
        let w = doc.at(d, "Widths");
        let w = w.as_array()?;
        let i = doc.at(d, "FirstChar").int().unwrap_or(0);
        let mut v = vec![Some(falta); 256];
        for (k, o) in w.iter().enumerate() {
            let c = i + k as i64;
            if (0..256).contains(&c) {
                v[c as usize] = Some(doc.resolve(o).num().unwrap_or(falta));
            }
        }
        Some(v)
    }
    /// Fuentes chinas de Windows sin incrustar, con el nombre en GBK: los códigos también lo están, de dos en dos bytes.
    fn en_gbk(&self, doc: &Doc, d: &Dict) -> bool {
        // 黑体, 宋体, 楷体, 仿宋, 隶书, 幼圆
        const NOMBRES: [&[u8]; 6] = [b"\xba\xda\xcc\xe5", b"\xcb\xce\xcc\xe5", b"\xbf\xac\xcc\xe5", b"\xb7\xc2\xcb\xce", b"\xc1\xa5\xca\xe9", b"\xd3\xd7\xd4\xb2"];
        let o = doc.at(d, "BaseFont");
        let Some(n) = o.as_name() else { return false };
        let fd = doc.at(d, "FontDescriptor");
        let trae = fd.as_dict().is_some_and(|f| ["FontFile", "FontFile2", "FontFile3"].iter().any(|k| f.has(k)));
        !trae && NOMBRES.iter().any(|x| n.windows(x.len()).any(|w| w == *x))
    }
    fn gbk(&mut self, doc: &Doc, d: &Dict) -> bool {
        let (Some(cmap), Some(uni)) = (CMap::conocido("GBK-EUC-H"), cmap::cid_a_unicode("GB1")) else { return false };
        let Some(p) = sistema::cjk("GB1", false) else { return false };
        let o = match &p {
            Prog::Tt(t) => t.unicode().unwrap_or(usize::MAX),
            _ => usize::MAX,
        };
        let an = Self::anchos(doc, d, 0.0);
        let mut anchos = crate::rapido::Mapa::default();
        for c in 0x20..0x7Fu32 {
            if let (Some(Some(w)), Some(cid)) = (an.as_ref().map(|a| a[c as usize]), cmap.cid(c, 1)) {
                anchos.insert(cid, w as f32);
            }
        }
        self.prog = p;
        self.modo = Modo::Compuesta(Box::new(Cid { cmap, a_gid: AGid::Unicode(Some(uni), o), anchos, dw: 1000.0, w2: HashMap::new(), dw2: (880.0, -1000.0), repuesto: true, orden: "GB1".into() }));
        true
    }
    pub(super) fn simple(&mut self, doc: &Doc, d: &Dict, nombre: String, dice_tt: bool) {
        if self.en_gbk(doc, d) && self.gbk(doc, d) {
            return;
        }
        let mut ds = descriptor(doc, d, nombre);
        (self.sube, self.baja) = (ds.sube, ds.baja);
        self.simbolo = ds.nombre.starts_with("Symbol");
        let (base, dif, hay_dif) = Self::codificacion(doc, d);
        let anchos = Self::anchos(doc, d, ds.falta);
        let mut let_ = Box::new([Letra::default(); 256]);
        let propio = ds.prog.is_some();
        let (fam, _) = familia(&ds);
        // los nombres que salen de la codificación del PDF
        let base_nom = base.or(if propio {
            None
        } else {
            Some(match fam {
                Familia::Simbolo => cod::SIMBOLO,
                Familia::Dingbats => cod::DINGBATS,
                _ if dice_tt && ds.flags & NO_SIMBOLICA == 0 => cod::WIN,
                _ => cod::STD,
            })
        });
        let base_nom = match (propio, fam) {
            // Symbol y ZapfDingbats solo entienden sus propios nombres
            (false, Familia::Simbolo) => Some(cod::SIMBOLO),
            (false, Familia::Dingbats) => Some(cod::DINGBATS),
            _ => base_nom,
        };
        let nom = |c: usize| -> Option<&str> {
            if let Some(n) = &dif[c] {
                return Some(n.as_str());
            }
            base_nom.map(|b| cod::tabla(b)[c]).filter(|n| *n != ".notdef")
        };
        let prog = ds.prog.take().unwrap_or_else(|| suplente(&ds, &nom));
        let mut unis = Box::new([0u32; 256]);
        for c in 0..256 {
            // las que salen de la codificación de la propia fuente se miran luego en ella
            unis[c] = nom(c).or_else(|| (!propio).then(|| cod::tabla(cod::STD)[c])).and_then(|n| cod::unicode(n.as_bytes()).or_else(|| cod::dingbat(n))).unwrap_or(0);
        }
        let simb = ds.flags & SIMBOLICA != 0;
        let no_simb = ds.flags & NO_SIMBOLICA != 0;
        match &prog {
            Prog::Tt(t) => {
                let gl = if propio { Self::tt_embebida(t, base, hay_dif, simb, no_simb, &dif) } else { Self::tt_casa(t, &nom) };
                for c in 0..256 {
                    let_[c].gid = gl[c];
                }
            }
            Prog::Cff(_) | Prog::T1(_) => {
                for c in 0..256 {
                    let interna = || match &prog {
                        Prog::Cff(f) if f.cid => f.de_cid(c as u32).unwrap_or(0),
                        Prog::Cff(f) => f.codigo(c as u8),
                        Prog::T1(t) => t.codigo(c as u8).or(t.nombre(b".notdef")).unwrap_or(NADA),
                        _ => 0,
                    };
                    let_[c].gid = match nom(c) {
                        Some(n) if !matches!(&prog, Prog::Cff(f) if f.cid) => match por_nombre(&prog, n) {
                            Some(g) => g,
                            // nombres inventados: `g12`, `G5`…: a falta de otra cosa, la codificación propia
                            None if propio && dif[c].is_none() => interna(),
                            None if n == ".notdef" => NADA,
                            None => por_nombre(&prog, ".notdef").filter(|_| propio).unwrap_or(NADA),
                        },
                        _ if propio => interna(),
                        _ => NADA,
                    };
                }
            }
            Prog::Dos(d) => {
                let otra = Self::tt_casa(&d.1, &nom);
                for c in 0..256 {
                    let_[c].gid = nom(c).and_then(|n| por_nombre(&prog, n)).unwrap_or(if otra[c] == NADA { NADA } else { OTRA + otra[c] });
                }
            }
            Prog::Nada => {}
        }
        for c in 0..256 {
            let l = &mut let_[c];
            l.cod = c as u32;
            let suyo = || if l.gid == NADA { None } else { prog.ancho(l.gid) };
            match &anchos {
                Some(w) => {
                    l.ancho = w[c].unwrap_or(0.0) / 1000.0;
                    if !propio && l.gid != NADA && l.ancho > 0.0 {
                        if let Some(s) = suyo().filter(|s| *s > 0.0) {
                            let k = l.ancho / s;
                            if k < 0.98 {
                                l.ex = k.max(0.3) as f32;
                            }
                        }
                    }
                }
                // hay quien quita el espacio de la codificación, que no se ve, pero sigue ocupando lo suyo
                None if l.gid == NADA && c == 32 && !propio => l.ancho = por_nombre(&prog, "space").and_then(|g| prog.ancho(g)).unwrap_or(0.25),
                None => l.ancho = suyo().unwrap_or(ds.falta / 1000.0),
            }
        }
        self.prog = prog;
        self.unis = Some(unis);
        self.modo = Modo::Simple(let_);
    }
    /// Una TrueType de repuesto se consulta siempre por Unicode.
    fn tt_casa<'a>(t: &TrueType, nom: &impl Fn(usize) -> Option<&'a str>) -> [u32; 256] {
        let mut g = [NADA; 256];
        let u = t.unicode();
        for (c, g) in g.iter_mut().enumerate() {
            let Some(n) = nom(c) else { continue };
            let Some(mut k) = cod::unicode(n.as_bytes()) else { continue };
            if k == 0xAD {
                k = 0x2D;
            }
            let r = u.map_or(0, |u| t.busca(u, k));
            if r != 0 {
                *g = r;
            } else if let Some(r) = t.nombre(n.as_bytes()) {
                *g = r;
            }
        }
        g
    }
    /// Las reglas de la norma para TrueType, con las costumbres de los lectores corrientes donde la norma calla.
    fn tt_embebida(t: &TrueType, base: Option<usize>, hay_dif: bool, _simb: bool, no_simb: bool, dif: &[Option<String>]) -> [u32; 256] {
        let mut g = [0u32; 256];
        let ms_uni = t.cmap(3, 1).or(t.cmap(3, 10));
        let ms_sim = t.cmap(3, 0);
        let mac = t.cmap(1, 0);
        let sim = |o: usize, c: usize| [0xF000u32, 0xF100, 0xF200, 0].iter().map(|p| t.busca(o, p + c as u32)).find(|g| *g != 0).unwrap_or(0);
        let por_nombres = base.is_some() && !hay_dif || no_simb || base.is_some() && ms_sim.is_none();
        if por_nombres {
            let b = base.unwrap_or(cod::STD);
            let mac_de: HashMap<&str, usize> = cod::tabla(cod::MAC).iter().enumerate().rev().map(|(i, n)| (*n, i)).collect();
            for c in 0..256 {
                let n = match &dif[c] {
                    Some(n) => n.as_str(),
                    None => cod::tabla(b)[c],
                };
                if n == ".notdef" && dif[c].is_none() {
                    g[c] = ms_uni.or(mac).or(ms_sim).map_or(0, |o| t.busca(o, c as u32));
                    continue;
                }
                let u = cod::unicode(n.as_bytes());
                let mut k = 0;
                if let Some(o) = ms_uni {
                    if let Some(u) = u {
                        k = t.busca(o, u);
                        if k == 0 {
                            // letras que tienen dos sitios en Unicode
                            let otro = match u {
                                0xA0 => 0x20,
                                0xAD => 0x2D,
                                0x2126 => 0x3A9,
                                0x3A9 => 0x2126,
                                0x2206 => 0x394,
                                0x394 => 0x2206,
                                0xB5 => 0x3BC,
                                0x3BC => 0xB5,
                                0x2215 => 0x2044,
                                0x2219 => 0xB7,
                                _ => 0,
                            };
                            if otro != 0 {
                                k = t.busca(o, otro);
                            }
                        }
                    }
                } else if let Some(o) = ms_sim {
                    k = sim(o, c);
                }
                if k == 0 {
                    if let (Some(o), Some(m)) = (mac, mac_de.get(n)) {
                        k = t.busca(o, *m as u32);
                    }
                }
                if k == 0 {
                    k = t.nombre(n.as_bytes()).unwrap_or(0);
                }
                if k == 0 && ms_uni.is_none() {
                    if let (Some(o), Some(u)) = (t.unicode(), u) {
                        k = t.busca(o, u);
                    }
                }
                if k == 0 && u.is_none() {
                    // `gid123`, `g45`: el número del glifo
                    if let Some(x) = cod::numero(n.as_bytes()).filter(|x| (*x as usize) < t.n && (n.starts_with('g') || n.starts_with("cid") || n.starts_with("glyph"))) {
                        k = x;
                    }
                }
                if k == 0 {
                    if let Some(o) = ms_uni.filter(|_| u.is_none()).or(ms_sim) {
                        k = sim(o, c);
                    }
                }
                g[c] = k;
            }
            if g.iter().any(|g| *g != 0) {
                return g;
            }
        }
        for o in [ms_sim, mac] {
            let Some(o) = o else { continue };
            for c in 0..256 {
                g[c] = if Some(o) == ms_sim { sim(o, c) } else { t.busca(o, c as u32) };
            }
            if g.iter().any(|g| *g != 0) {
                // lo que falte en la tabla se busca por el nombre
                for c in 0..256 {
                    if let (0, Some(n)) = (g[c], &dif[c]) {
                        g[c] = t.nombre(n.as_bytes()).or(cod::unicode(n.as_bytes()).and_then(|u| ms_uni.map(|o| t.busca(o, u)))).unwrap_or(0);
                    }
                }
                return g;
            }
        }
        if let Some(o) = t.unicode().or(t.cmaps.first().map(|c| c.2)) {
            for c in 0..256 {
                let n = dif[c].as_deref().unwrap_or(cod::tabla(base.unwrap_or(cod::STD))[c]);
                g[c] = cod::unicode(n.as_bytes()).map_or(0, |u| t.busca(o, u));
                if g[c] == 0 {
                    g[c] = sim(o, c);
                }
            }
            if g.iter().any(|g| *g != 0) {
                return g;
            }
        }
        for c in 0..256 {
            g[c] = dif[c].as_ref().and_then(|n| t.nombre(n.as_bytes())).unwrap_or(if c < t.n { c as u32 } else { 0 });
        }
        g
    }
}
