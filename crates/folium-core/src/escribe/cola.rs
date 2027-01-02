//! Lo que se añade al final del fichero.
use super::*;

/// Con qué se cifra lo que se escribe de un objeto.
type Cifra<'a> = Option<(&'a Crypt, (u32, u16))>;

/// Escribe un objeto. Con cifrado, los textos van cifrados con la clave del objeto en que están.
pub(super) fn escribe(s: &mut Vec<u8>, o: &Obj, c: Cifra) {
    match o {
        Obj::Null => s.extend_from_slice(b"null"),
        Obj::Bool(b) => s.extend_from_slice(if *b { b"true" } else { b"false" }),
        Obj::Int(i) => s.extend_from_slice(i.to_string().as_bytes()),
        Obj::Real(r) => s.extend_from_slice(if r.is_finite() { r.to_string() } else { "0".into() }.as_bytes()),
        Obj::Str(t) => match c {
            Some((c, id)) if c.str_ != Method::None => en_hexadecimal(s, &c.cifra(c.str_, id, t, azar())),
            _ => cadena(s, t),
        },
        Obj::Name(n) => nombre(s, n),
        Obj::Array(a) => {
            s.push(b'[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    s.push(b' ');
                }
                escribe(s, x, c);
            }
            s.push(b']');
        }
        Obj::Dict(d) => diccionario(s, d, c),
        Obj::Ref(n, g) => s.extend_from_slice(format!("{n} {g} R").as_bytes()),
        // los contenidos son siempre objetos aparte: ver `objeto`
        Obj::Stream(x) => diccionario(s, &x.dict, c),
    }
}
fn nombre(s: &mut Vec<u8>, n: &[u8]) {
    s.push(b'/');
    for &b in n {
        if (33..127).contains(&b) && is_regular(b) && b != b'#' {
            s.push(b);
        } else {
            s.extend_from_slice(format!("#{b:02X}").as_bytes());
        }
    }
}
fn diccionario(s: &mut Vec<u8>, d: &Dict, c: Cifra) {
    // el contenido de una firma no se cifra nunca
    let firma = d.has("ByteRange");
    s.extend_from_slice(b"<<");
    for (k, v) in d.iter() {
        nombre(s, k);
        if !matches!(v, Obj::Name(_) | Obj::Str(_) | Obj::Array(_) | Obj::Dict(_)) {
            s.push(b' ');
        }
        match v {
            Obj::Str(t) if firma && &**k == b"Contents" => en_hexadecimal(s, t),
            v => escribe(s, v, c),
        }
    }
    s.extend_from_slice(b">>");
}
fn cadena(s: &mut Vec<u8>, t: &[u8]) {
    if t.iter().any(|c| *c >= 127 || *c < 32 && !matches!(c, b'\n' | b'\r' | b'\t')) {
        return en_hexadecimal(s, t);
    }
    s.push(b'(');
    for &b in t {
        match b {
            b'(' | b')' | b'\\' => s.extend_from_slice(&[b'\\', b]),
            b'\r' => s.extend_from_slice(b"\\r"),
            b => s.push(b),
        }
    }
    s.push(b')');
}
fn en_hexadecimal(s: &mut Vec<u8>, t: &[u8]) {
    const H: &[u8; 16] = b"0123456789ABCDEF";
    s.push(b'<');
    s.extend(t.iter().flat_map(|b| [H[(b >> 4) as usize], H[(b & 15) as usize]]));
    s.push(b'>');
}

/// Dónde está cada objeto, para la tabla.
#[derive(Clone, Copy)]
enum Donde {
    Libre,
    En(u64, u16),
    /// Dentro de otro: cuál, y qué lugar ocupa.
    Dentro(u32, u32),
}

impl Doc {
    /// Lo que mide el fichero tal como se abrió.
    pub fn largo(&self) -> usize {
        self.original().len()
    }
    /// El fichero tal como se abrió, sin los cambios.
    pub fn bytes(&self) -> &[u8] {
        self.original()
    }
    /// Un resumen del fichero abierto, con esa cola si ya se ha escrito detrás, para saber si otro es el mismo.
    pub fn huella(&self, cola: &[u8]) -> String {
        const M: usize = 4096;
        let d = self.original();
        let fin = [&d[d.len().saturating_sub(M)..], cola].concat();
        let ini: Vec<u8> = d.iter().chain(cola).take(M).copied().collect();
        let m = [&(d.len() + cola.len()).to_le_bytes()[..], &ini, &fin[fin.len().saturating_sub(M)..]].concat();
        md5(&m).iter().map(|b| format!("{b:02x}")).collect()
    }
    /// Lo que hay que escribir detrás de los `largo` bytes del fichero original para guardar los cambios. Si antes ya se había escrito
    /// algo ahí, `al_menos` es lo que medía: lo nuevo no puede ser más corto, o asomaría.
    pub fn cola(&self, al_menos: usize) -> Vec<u8> {
        let e = self.cambios.e.read().unwrap();
        self.cola_de(&e, al_menos, false)
    }
    /// Los cambios, para recuperarlos con `aplica` en otro momento. Valen para el fichero original y también para el guardado.
    pub fn borrador(&self) -> Vec<u8> {
        let e = self.cambios.e.read().unwrap();
        self.cola_de(&e, 1, true)
    }
    fn cola_de(&self, e: &Estado, al_menos: usize, borrador: bool) -> Vec<u8> {
        let (mut trailer, tabla) = self.final_del_fichero();
        let mut v: Vec<(u32, u16, Obj)> = e.v.iter().map(|(n, (g, o))| (*n, *g, o.clone())).collect();
        if borrador {
            // lo que se cambió, se guardó y luego se deshizo
            let vueltos = e.tocados.iter().filter(|n| !e.v.contains_key(n));
            v.extend(vueltos.map(|n| (*n, self.generacion(*n), self.get(*n))));
        }
        if v.is_empty() {
            if al_menos == 0 {
                return vec![];
            }
            if let Obj::Ref(n, g) = trailer.get("Root") {
                v.push((*n, *g, self.get(*n)));
            }
        }
        let (nuevo, mut libre) = if e.libre == 0 { (self.primer_libre(), self.primer_libre()) } else { (e.nuevo, e.libre) };
        if !matches!(trailer.get("Root"), Obj::Ref(..)) {
            // no lo traía y hubo que inventarlo
            v.push((libre, 0, trailer.get("Root").clone()));
            trailer.set("Root", Obj::Ref(libre, 0));
            libre += 1;
        }
        let mut s = vec![];
        let d = self.original();
        if !matches!(d.last(), Some(b'\n' | b'\r')) {
            s.push(b'\n');
        }
        let de = s.len();
        loop {
            self.seccion_nueva(&mut s, &v, (nuevo, libre), trailer.clone(), tabla);
            if s.len() >= al_menos {
                return s;
            }
            // el relleno va por delante: lo último tiene que ser el final
            let falta = al_menos - s.len() + 64;
            s.truncate(de);
            s.resize(de + falta - 1, b' ');
            s.push(b'\n');
        }
    }
    /// Los objetos, la tabla y el final. `tabla`: si se sigue la cadena de tablas que trae el fichero, de qué clase es la última y dónde
    /// está; si no, se escribe una con todo lo que se encontró.
    fn seccion_nueva(&self, s: &mut Vec<u8>, v: &[(u32, u16, Obj)], (nuevo, libre): (u32, u32), mut trailer: Dict, tabla: Option<(bool, u64)>) {
        let desde = self.largo() - self.base();
        let mut x: BTreeMap<u32, Donde> = (nuevo..libre).map(|n| (n, Donde::Libre)).collect();
        if tabla.is_none() {
            x.insert(0, Donde::Libre);
            self.cada_sitio(|n, r| {
                x.insert(
                    n,
                    match r {
                        Ok((p, g)) => Donde::En(p, g),
                        Err((en, i)) => Donde::Dentro(en, i),
                    },
                );
            });
        }
        for (n, g, o) in v {
            x.insert(*n, Donde::En((desde + s.len()) as u64, *g));
            self.objeto(s, (*n, *g), o);
        }
        // los números altos que se dejaron sueltos no cuentan
        let mut cuantos = x.keys().last().map_or(1, |n| n + 1).max(nuevo);
        if let Some(a) = trailer.get("ID").as_array().filter(|a| a.len() == 2) {
            let id = Obj::Str(Arc::from(md5(&[&s[..], &desde.to_le_bytes()].concat())));
            trailer.set("ID", Obj::Array(Arc::new(vec![a[0].clone(), id])));
        }
        if let Some((_, p)) = tabla {
            trailer.set("Prev", Obj::Int(p as i64));
        }
        let cabe = |x: &BTreeMap<u32, Donde>| x.values().all(|d| match d {
            Donde::Dentro(..) => false,
            Donde::En(p, _) => *p < 10_000_000_000,
            Donde::Libre => true,
        });
        let aqui = (desde + s.len()) as u64;
        if tabla.is_none_or(|t| !t.0) && cabe(&x) {
            s.extend_from_slice(b"xref\n");
            for (a, b) in seguidos(&x) {
                s.extend_from_slice(format!("{a} {}\n", b - a + 1).as_bytes());
                for (_, d) in x.range(a..=b) {
                    let (p, g, c) = if let Donde::En(p, g) = d { (*p, *g, 'n') } else { (0, 65535, 'f') };
                    s.extend_from_slice(format!("{p:010} {g:05} {c} \n").as_bytes());
                }
            }
            trailer.set("Size", Obj::Int(cuantos as i64));
            s.extend_from_slice(b"trailer\n");
            escribe(s, &Obj::Dict(Arc::new(trailer)), None);
        } else {
            // la tabla es también un objeto, y se apunta a sí misma
            let yo = cuantos;
            cuantos += 1;
            x.insert(yo, Donde::En(aqui, 0));
            let mut b = vec![];
            for d in x.values() {
                let (t, p, g) = match *d {
                    Donde::Libre => (0u8, 0, 65535),
                    Donde::En(p, g) => (1, p, g as u32),
                    Donde::Dentro(n, i) => (2, n as u64, i),
                };
                b.push(t);
                b.extend_from_slice(&p.to_be_bytes());
                b.extend_from_slice(&g.to_be_bytes());
            }
            trailer.set("Type", Obj::name("XRef"));
            trailer.set("W", reales([1.0, 8.0, 4.0]));
            trailer.set("Index", Obj::Array(Arc::new(seguidos(&x).into_iter().flat_map(|(a, b)| [Obj::Int(a as i64), Obj::Int((b - a) as i64 + 1)]).collect())));
            trailer.set("Size", Obj::Int(cuantos as i64));
            trailer.set("Length", Obj::Int(b.len() as i64));
            s.extend_from_slice(format!("{yo} 0 obj\n").as_bytes());
            escribe(s, &Obj::Dict(Arc::new(trailer)), None);
            s.extend_from_slice(b"stream\n");
            s.extend_from_slice(&b);
            s.extend_from_slice(b"\nendstream\nendobj");
        }
        s.extend_from_slice(format!("\nstartxref\n{aqui}\n%%EOF\n").as_bytes());
    }
    fn objeto(&self, s: &mut Vec<u8>, id: (u32, u16), o: &Obj) {
        s.extend_from_slice(format!("{} {} obj\n", id.0, id.1).as_bytes());
        // lo que dice cómo se cifra va sin cifrar
        let c = self.cifrado().filter(|_| !matches!(self.trailer().get("Encrypt"), Obj::Ref(n, _) if *n == id.0)).map(|c| (c, id));
        if let Obj::Stream(x) = o {
            let b = match (&x.raw, c) {
                (Raw::Mem(b), Some((c, _))) => c.cifra(c.stm, id, b, azar()),
                // tal cual: sigue cifrado como estaba
                _ => self.crudo(x).to_vec(),
            };
            let mut d = (*x.dict).clone();
            d.set("Length", Obj::Int(b.len() as i64));
            diccionario(s, &d, c);
            s.extend_from_slice(b"\nstream\n");
            s.extend_from_slice(&b);
            s.extend_from_slice(b"\nendstream");
        } else {
            escribe(s, o, c);
        }
        s.extend_from_slice(b"\nendobj\n");
    }
    /// Recupera los cambios de un `borrador` y dice qué páginas cambian. Nada si no se entiende.
    pub fn aplica(&self, borrador: &[u8]) -> Option<Vec<usize>> {
        let mut lx = Lexer::new(borrador, 0);
        let mut v = vec![];
        loop {
            let n = match lx.next() {
                Tok::Int(n) => u32::try_from(n).ok()?,
                // la tabla: ya están todos
                Tok::Key(b"xref") => break,
                _ => return None,
            };
            let Tok::Int(g) = lx.next() else { return None };
            let (g, Tok::Key(b"obj")) = (u16::try_from(g).ok()?, lx.next()) else { return None };
            let mut o = lx.object();
            lx.skip_ws();
            if let (Obj::Dict(d), true) = (&o, borrador[lx.p..].starts_with(b"stream\n")) {
                if d.get("Type").is_name("XRef") {
                    break;
                }
                let de = lx.p + 7;
                let b = borrador.get(de..de + usize::try_from(d.get("Length").int()?).ok()?)?;
                lx.p = de + b.len();
                if !matches!(lx.next(), Tok::Key(b"endstream")) {
                    return None;
                }
                let b = self.cifrado().map_or(b.to_vec(), |c| c.descifra(c.stm, (n, g), b));
                let mut d = (**d).clone();
                d.set("Length", Obj::Int(b.len() as i64));
                o = Obj::Stream(Arc::new(Stream { dict: Arc::new(d), raw: Raw::Mem(Arc::new(b)), id: (n, g) }));
            }
            if !matches!(lx.next(), Tok::Key(b"endobj")) {
                return None;
            }
            v.push((n, g, self.cifrado().map_or(o.clone(), |c| c.descifra_obj((n, g), o))));
        }
        let mut obra = Obra::nueva(self);
        for (n, g, o) in v {
            let mut e = self.cambios.e.write().unwrap();
            e.libre = e.libre.max(n + 1);
            drop(e);
            obra.cambia(n, Some((g, o)));
        }
        obra.toca(TODAS);
        Some(obra.acaba())
    }
}

/// Los números seguidos, de dónde a dónde va cada tira.
fn seguidos(x: &BTreeMap<u32, Donde>) -> Vec<(u32, u32)> {
    let mut v: Vec<(u32, u32)> = vec![];
    for n in x.keys() {
        match v.last_mut() {
            Some(u) if u.1 + 1 == *n => u.1 = *n,
            _ => v.push((*n, *n)),
        }
    }
    v
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn ida_y_vuelta() {
        for t in ["<</A 1/B -2.5/C(a\\(b\\)\\\\c)/D[1 0 R null true]/E<FF00>/F#20G/h/I<</J[]>>>>", "[1 2 R 3 0 R]", "-0.001", "(x\\ry\nz)"] {
            let o = Lexer::new(t.as_bytes(), 0).object();
            let mut s = vec![];
            escribe(&mut s, &o, None);
            let p = Lexer::new(&s, 0).object();
            assert_eq!(format!("{o:?}"), format!("{p:?}"), "{}", String::from_utf8_lossy(&s));
        }
    }
}
