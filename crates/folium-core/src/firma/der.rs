//! ASN.1 como lo usan los certificados y las firmas: leer BER y escribir DER.

/// Un dato: su etiqueta, lo que lleva dentro y él entero.
#[derive(Clone, Copy, Debug)]
pub struct Dato<'a> {
    pub tag: u8,
    pub c: &'a [u8],
    pub todo: &'a [u8],
}
pub const ENTERO: u8 = 2;
pub const BITS: u8 = 3;
pub const BYTES: u8 = 4;
pub const NULO: u8 = 5;
pub const OID: u8 = 6;
pub const SECUENCIA: u8 = 0x30;
pub const CONJUNTO: u8 = 0x31;

/// Lee un dato y dice lo que queda detrás. `hondo` corta los que se meten unos en otros para hacer daño.
fn lee_a(d: &[u8], hondo: u8) -> Option<(Dato<'_>, &[u8])> {
    let (&tag, &l) = (d.first()?, d.get(1)?);
    // las etiquetas de varios bytes no salen en nada de esto
    if tag & 31 == 31 || hondo == 0 {
        return None;
    }
    if l == 0x80 {
        // sin medida: hasta dos ceros
        if tag & 0x20 == 0 {
            return None;
        }
        let mut r = &d[2..];
        while !r.starts_with(&[0, 0]) {
            r = lee_a(r, hondo - 1)?.1;
        }
        let n = d.len() - r.len();
        return Some((Dato { tag, c: &d[2..n], todo: &d[..n + 2] }, &r[2..]));
    }
    let (n, de) = if l < 0x80 {
        (l as usize, 2)
    } else {
        let k = (l & 127) as usize;
        if k > 4 {
            return None;
        }
        (d.get(2..2 + k)?.iter().fold(0, |n, b| n << 8 | *b as usize), 2 + k)
    };
    let fin = de.checked_add(n)?;
    Some((Dato { tag, c: d.get(de..fin)?, todo: &d[..fin] }, &d[fin..]))
}
pub fn lee(d: &[u8]) -> Option<(Dato<'_>, &[u8])> {
    lee_a(d, 24)
}
impl<'a> Dato<'a> {
    /// Lo que lleva dentro, hasta donde se entienda.
    pub fn hijos(&self) -> Hijos<'a> {
        Hijos(self.c)
    }
    pub fn hijo(&self, i: usize) -> Option<Dato<'a>> {
        self.hijos().nth(i)
    }
    /// El único que lleva dentro una etiqueta puesta por fuera.
    pub fn dentro(&self) -> Option<Dato<'a>> {
        self.hijo(0)
    }
    /// Los bytes de un dato que puede venir en trozos.
    pub fn bytes(&self) -> Vec<u8> {
        if self.tag & 0x20 == 0 { self.c.to_vec() } else { self.hijos().flat_map(|h| h.bytes()).collect() }
    }
    /// Un entero sin signo, sin los ceros de delante.
    pub fn numero(&self) -> &'a [u8] {
        let n = self.c.iter().position(|b| *b != 0).unwrap_or(self.c.len());
        &self.c[n..]
    }
}
pub struct Hijos<'a>(&'a [u8]);
impl<'a> Iterator for Hijos<'a> {
    type Item = Dato<'a>;
    fn next(&mut self) -> Option<Dato<'a>> {
        let (d, r) = lee(self.0)?;
        self.0 = r;
        Some(d)
    }
}

/// El momento que dice una fecha, en segundos desde 1970. Si no dice de qué sitio es, vale la hora universal.
pub fn momento(d: &Dato) -> Option<i64> {
    let s = std::str::from_utf8(d.c).ok()?;
    let (a, s) = match d.tag {
        0x17 => {
            let a: i64 = s.get(..2)?.parse().ok()?;
            (if a < 50 { 2000 + a } else { 1900 + a }, s.get(2..)?)
        }
        0x18 => (s.get(..4)?.parse().ok()?, s.get(4..)?),
        _ => return None,
    };
    let n = |i: usize| s.get(i..i + 2).and_then(|t| t.parse::<i64>().ok());
    let (con, resto) = match n(8) {
        Some(x) => (x, s.get(10..)?),
        None => (0, s.get(8..)?),
    };
    let t = super::segundos(a, n(0)?, n(2)?, n(4)?, n(6)?, con);
    let signo = resto.find(['+', '-']);
    let fuera = signo.and_then(|i| Some((if resto.as_bytes()[i] == b'-' { -1 } else { 1 }) * (resto.get(i + 1..i + 3)?.parse::<i64>().ok()? * 3600 + resto.get(i + 3..i + 5)?.parse::<i64>().ok()? * 60)));
    Some(t - fuera.unwrap_or(0))
}

/// Un texto de un certificado.
pub fn letras(d: &Dato) -> String {
    match d.tag {
        0x1E => char::decode_utf16(d.c.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]))).map(|c| c.unwrap_or('\u{FFFD}')).collect(),
        0x14 => d.c.iter().map(|c| *c as char).collect(),
        _ => match std::str::from_utf8(d.c) {
            Ok(t) => t.into(),
            Err(_) => d.c.iter().map(|c| *c as char).collect(),
        },
    }
}

// ---- escribir ----

pub fn pon(tag: u8, partes: &[&[u8]]) -> Vec<u8> {
    let n: usize = partes.iter().map(|p| p.len()).sum();
    let mut v = vec![tag];
    if n < 128 {
        v.push(n as u8);
    } else {
        let b = n.to_be_bytes();
        let k = b.iter().position(|b| *b != 0).unwrap();
        v.push(0x80 | (b.len() - k) as u8);
        v.extend_from_slice(&b[k..]);
    }
    partes.iter().for_each(|p| v.extend_from_slice(p));
    v
}
/// Un conjunto: DER los quiere en orden.
pub fn conjunto(tag: u8, mut v: Vec<Vec<u8>>) -> Vec<u8> {
    v.sort();
    pon(tag, &v.iter().map(|v| &v[..]).collect::<Vec<_>>())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn leer_y_escribir() {
        let v = pon(SECUENCIA, &[&pon(ENTERO, &[&[0, 200]]), &pon(BYTES, &[&[7; 300]])]);
        let (d, r) = lee(&v).unwrap();
        assert!(r.is_empty() && d.todo == v);
        assert_eq!((d.hijo(0).unwrap().numero(), d.hijo(1).unwrap().bytes().len(), d.hijos().count()), (&[200][..], 300, 2));
        // sin medida y en trozos
        let (d, r) = lee(&[0x24, 0x80, 4, 1, 1, 0x24, 0x80, 4, 2, 2, 3, 0, 0, 0, 0, 9]).unwrap();
        assert_eq!((d.bytes(), r), (vec![1, 2, 3], &[9][..]));
        for malo in [&[0x30][..], &[0x30, 5, 1], &[0x30, 0x84, 255, 255, 255, 255, 1], &[0x30, 0x80, 4, 1]] {
            assert!(lee(malo).is_none());
        }
        assert!(lee(&[0x30, 0x80].repeat(1000)).is_none());
    }
    #[test]
    fn fechas() {
        let f = |tag, t: &str| momento(&lee(&pon(tag, &[t.as_bytes()])).unwrap().0);
        assert_eq!(f(0x17, "700101000000Z"), Some(0));
        assert_eq!(f(0x18, "20000229000000Z"), Some(951_782_400));
        assert_eq!(f(0x18, "20000229010000.5+0100"), Some(951_782_400));
        assert_eq!(f(0x17, "7001"), None);
    }
}
