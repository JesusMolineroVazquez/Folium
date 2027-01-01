//! Lo que se hace cuando el fichero está roto.
use super::*;

/// «n g obj» en `p`: el número, la generación y dónde acaba.
fn cabecera(d: &[u8], mut p: usize) -> Option<(u32, u16, usize)> {
    let num = |p: &mut usize| -> Option<u64> {
        let p0 = *p;
        let mut n = 0u64;
        while *p < d.len() && d[*p].is_ascii_digit() && *p - p0 < 12 {
            n = n * 10 + (d[*p] - b'0') as u64;
            *p += 1;
        }
        if *p == p0 {
            None
        } else {
            Some(n)
        }
    };
    let blancos = |p: &mut usize| {
        let p0 = *p;
        while *p < d.len() && is_space(d[*p]) {
            *p += 1;
        }
        *p > p0
    };
    let n = num(&mut p)?;
    if !blancos(&mut p) {
        return None;
    }
    let g = num(&mut p)?;
    blancos(&mut p);
    if !d[p..].starts_with(b"obj") || n > u32::MAX as u64 {
        return None;
    }
    Some((n as u32, g.min(65535) as u16, p + 3))
}

impl Doc {
    /// Recorre el fichero entero buscando «n g obj».
    pub(super) fn reparar(&mut self) {
        self.reparado = true.into();
        self.cache.write().unwrap().clear();
        self.stms.lock().unwrap().clear();
        let viejo = std::mem::take(&mut self.trailer);
        let mut x = Xref::default();
        let mut trailer = Dict::new();
        let mut objstms = vec![];
        let mut leido = 0;
        {
            let d = self.d();
            let mut p = 0;
            while p < d.len() {
                let c = d[p];
                let inicio = p == 0 || !(d[p - 1].is_ascii_alphanumeric());
                if c.is_ascii_digit() && inicio {
                    if let Some((n, g, q)) = cabecera(d, p) {
                        x.set(n, Ent::Off(p as u64, g), true);
                        // se salta el contenido de los streams, que puede llevar cualquier cosa
                        let mut lx = Lexer::new(d, q);
                        lx.skip_ws();
                        if d[lx.p..].starts_with(b"<<") {
                            lx.p += 2;
                            let dic = lx.dict_rest(0);
                            lx.skip_ws();
                            if d[lx.p..].starts_with(b"stream") {
                                if dic.get("Type").is_name("ObjStm") {
                                    objstms.push(n);
                                }
                                if dic.get("Type").is_name("XRef") || dic.has("Root") {
                                    for (k, v) in dic.iter() {
                                        let k = String::from_utf8_lossy(k);
                                        if matches!(&*k, "Root" | "Encrypt" | "ID" | "Info") {
                                            trailer.set(&k, v.clone());
                                        }
                                    }
                                }
                                let s0 = lx.p + 6;
                                let largo = dic.get("Length").int().unwrap_or(0).max(0) as usize;
                                let mut fin = None;
                                if largo > 0 && s0 + largo < d.len() {
                                    let v = &d[s0 + largo..(s0 + largo + 32).min(d.len())];
                                    fin = find(v, b"endstream", 0).map(|i| s0 + largo + i);
                                }
                                p = match fin.or_else(|| self.endstream(s0)) {
                                    Some(e) => e + 9,
                                    None => s0,
                                };
                                continue;
                            }
                            p = lx.p.max(q);
                            continue;
                        }
                        p = q;
                        continue;
                    }
                    while p < d.len() && d[p].is_ascii_digit() {
                        p += 1;
                    }
                    continue;
                }
                if c == b't' && d[p..].starts_with(b"trailer") {
                    let mut lx = Lexer::new(d, p + 7);
                    lx.skip_ws();
                    let de = lx.p;
                    let o = if d[de..].starts_with(b"<<") && leido < 4 * d.len() + (1 << 20) { lx.object() } else { Obj::Null };
                    leido += lx.p - de;
                    if let Obj::Dict(t) = o {
                        for (k, v) in t.iter() {
                            let k = String::from_utf8_lossy(k);
                            if matches!(&*k, "Root" | "Encrypt" | "ID" | "Info") && !v.is_null() {
                                trailer.set(&k, v.clone());
                            }
                        }
                    }
                    p += 7;
                    continue;
                }
                p += 1;
            }
        }
        for (k, v) in viejo.iter() {
            let k = String::from_utf8_lossy(k);
            if matches!(&*k, "Root" | "Encrypt" | "ID" | "Info") && !trailer.has(&k) {
                trailer.set(&k, v.clone());
            }
        }
        *self.xref.write().unwrap() = x;
        self.trailer = trailer;
        // El contenido de los object streams; con cifrado hace falta la clave, que aún no está.
        if self.trailer.has("Encrypt") {
            let _ = self.preparar_cifrado(b"");
        }
        for n in objstms {
            if let Some(s) = self.objstm(n) {
                let mut x = self.xref.write().unwrap();
                for (i, (num, _)) in s.dir.iter().enumerate() {
                    let pisa = !matches!(x.get(*num), Ent::Off(..));
                    x.set(*num, Ent::En(n, i as u32), pisa);
                }
            }
        }
        self.cache.write().unwrap().clear();
    }
    pub(super) fn buscar_raiz(&mut self) {
        let nums: Vec<u32> = self.xref.read().unwrap().todos().filter(|e| !matches!(e.1, Ent::Nada | Ent::Libre)).map(|e| e.0).collect();
        let mut paginas = None;
        for n in nums {
            let o = self.get(n);
            if let Some(d) = o.as_dict() {
                if d.get("Type").is_name("Catalog") && self.resolve(d.get("Pages")).as_dict().is_some() {
                    self.trailer.set("Root", Obj::Ref(n, 0));
                }
                if d.get("Type").is_name("Pages") && !d.has("Parent") {
                    paginas = Some(n);
                }
            }
        }
        if !self.raiz_vale() {
            if let Some(p) = paginas {
                let mut r = Dict::new();
                r.set("Type", Obj::name("Catalog"));
                r.set("Pages", Obj::Ref(p, 0));
                self.trailer.set("Root", Obj::Dict(Arc::new(r)));
            }
        }
    }
    /// La tabla decía que estaba en un sitio y no está: se busca su cabecera cerca y, si no, por todo el fichero.
    pub(super) fn rescate(&self, n: u32) -> Obj {
        if self.reparado.load(std::sync::atomic::Ordering::Relaxed) {
            return Obj::Null;
        }
        let d = self.d();
        static VECES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        if VECES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) > 200 {
            return Obj::Null;
        }
        let aguja = format!("{n} ");
        let mut p = 0;
        let mut ultimo = None;
        while let Some(i) = find(d, aguja.as_bytes(), p) {
            p = i + 1;
            if i > 0 && d[i - 1].is_ascii_digit() {
                continue;
            }
            if let Some((m, g, q)) = cabecera(d, i) {
                if m == n {
                    ultimo = Some((q, g));
                }
            }
        }
        match ultimo {
            Some((q, g)) => self.objeto_en(&mut Lexer::new(d, q), (n, g), true),
            None => Obj::Null,
        }
    }
}
