//! Certificados y firmas sueltas: qué clave pública lleva cada uno y si una firma es suya.
use super::der::*;
use super::num;
use crate::crypt::{sha1, sha256_de, sha512_de};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resumen {
    Sha1,
    Sha256,
    Sha384,
    Sha512,
}
impl Resumen {
    pub fn de(self, partes: &[&[u8]]) -> Vec<u8> {
        match self {
            Resumen::Sha1 => sha1(partes).to_vec(),
            Resumen::Sha256 => sha256_de(partes).to_vec(),
            Resumen::Sha384 => sha512_de(partes, true),
            Resumen::Sha512 => sha512_de(partes, false),
        }
    }
    pub fn de_oid(o: &[u8]) -> Option<Resumen> {
        Some(match o {
            oid::SHA1 => Resumen::Sha1,
            oid::SHA256 => Resumen::Sha256,
            oid::SHA384 => Resumen::Sha384,
            oid::SHA512 => Resumen::Sha512,
            _ => return None,
        })
    }
    fn oid(self) -> &'static [u8] {
        match self {
            Resumen::Sha1 => oid::SHA1,
            Resumen::Sha256 => oid::SHA256,
            Resumen::Sha384 => oid::SHA384,
            Resumen::Sha512 => oid::SHA512,
        }
    }
}
pub mod oid {
    pub const SHA1: &[u8] = &[0x2B, 14, 3, 2, 26];
    pub const SHA256: &[u8] = &[0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, 1];
    pub const SHA384: &[u8] = &[0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, 2];
    pub const SHA512: &[u8] = &[0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, 3];
    /// Lo que empieza por aquí es RSA; el último número dice con qué.
    pub const PKCS1: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 1];
    pub const RSA_SHA256: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 1, 11];
    pub const MGF1: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 1, 8];
    pub const CLAVE_EC: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 2, 1];
    pub const ECDSA: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 4];
    pub const ECDSA_SHA256: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 4, 3, 2];
    pub const P256: &[u8] = &[0x2A, 0x86, 0x48, 0xCE, 0x3D, 3, 1, 7];
    pub const P384: &[u8] = &[0x2B, 0x81, 4, 0, 34];
    pub const P521: &[u8] = &[0x2B, 0x81, 4, 0, 35];
    pub const NOMBRE: &[u8] = &[0x55, 4, 3];
    pub const ORGANIZACION: &[u8] = &[0x55, 4, 10];
    pub const UNIDAD: &[u8] = &[0x55, 4, 11];
    pub const ID_DE_CLAVE: &[u8] = &[0x55, 0x1D, 14];
    pub const DATOS: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 7, 1];
    pub const FIRMADOS: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 7, 2];
    pub const QUE_ES: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 9, 3];
    pub const RESUMEN: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 9, 4];
    pub const HORA: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 9, 5];
    pub const CERTIFICADO_V2: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 9, 16, 2, 47];
    pub const SELLO: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 13, 1, 9, 16, 2, 14];
}

/// Lo que hace falta de un certificado.
#[derive(Clone, Copy)]
pub struct Cert<'a> {
    pub todo: &'a [u8],
    pub serie: Dato<'a>,
    /// Quién lo da y a quién, tal como están escritos.
    pub emisor: Dato<'a>,
    pub sujeto: Dato<'a>,
    pub desde: i64,
    pub hasta: i64,
    clave: Dato<'a>,
    pub id: Option<&'a [u8]>,
}
impl<'a> Cert<'a> {
    pub fn lee(d: &'a [u8]) -> Option<Cert<'a>> {
        let todo = lee(d)?.0;
        let t = todo.hijo(0)?;
        let mut v = t.hijos().peekable();
        // la versión
        v.next_if(|d| d.tag == 0xA0);
        let serie = v.next()?;
        v.next()?;
        let emisor = v.next()?;
        let vale = v.next()?;
        let sujeto = v.next()?;
        let clave = v.next()?;
        let ext = v.find(|d| d.tag == 0xA3).and_then(|d| d.dentro());
        let id = ext.and_then(|e| e.hijos().find(|e| e.hijo(0).is_some_and(|o| o.c == oid::ID_DE_CLAVE))).and_then(|e| lee(e.hijos().last()?.c).map(|d| d.0.c));
        Some(Cert { todo: todo.todo, serie, emisor, sujeto, desde: momento(&vale.hijo(0)?)?, hasta: momento(&vale.hijo(1)?)?, clave, id })
    }
    /// Cómo se llama: el nombre o, si no lo trae, la organización.
    pub fn nombre(&self) -> String {
        nombre(&self.sujeto)
    }
    pub fn de(&self) -> String {
        nombre(&self.emisor)
    }
    /// Con esta clave se firma con una curva.
    pub fn es_curva(&self) -> bool {
        self.clave.hijo(0).and_then(|a| a.hijo(0)).is_some_and(|o| o.c == oid::CLAVE_EC)
    }
    /// ¿Es `firma` la de ese resumen? `alg`: cómo dice que está hecha. Nada si no se entiende.
    pub fn comprueba(&self, alg: &Dato, r: Resumen, resumen: &[u8], firma: &[u8]) -> Option<bool> {
        let a = self.clave.hijo(0)?;
        // el primer byte dice cuántos bits sobran, y no sobra ninguno
        let k = self.clave.hijo(1).filter(|k| k.tag == BITS && k.c.first() == Some(&0))?.c.get(1..)?;
        let que = a.hijo(0)?.c;
        let firmado = alg.hijo(0)?.c;
        if que == oid::CLAVE_EC {
            let c = match a.hijo(1)?.c {
                oid::P256 => num::P256,
                oid::P384 => num::P384,
                oid::P521 => num::P521,
                _ => return None,
            };
            if !firmado.starts_with(oid::ECDSA) && firmado != oid::CLAVE_EC {
                return Some(false);
            }
            let Some((f, _)) = lee(firma) else { return Some(false) };
            let (Some(x), Some(y)) = (f.hijo(0), f.hijo(1)) else { return Some(false) };
            return c.comprueba(k, resumen, x.numero(), y.numero());
        }
        if !que.starts_with(oid::PKCS1) {
            return None;
        }
        if !firmado.starts_with(oid::PKCS1) {
            return Some(false);
        }
        let k = lee(k)?.0;
        let (n, e) = (k.hijo(0)?.numero(), k.hijo(1)?.numero());
        if firma.len() != n.len() {
            return Some(false);
        }
        let Some(m) = num::eleva(firma, e, n) else { return Some(false) };
        Some(if firmado.last() == Some(&10) { pss(&m, n, alg, resumen)? } else { pkcs1(&m, r, resumen) })
    }
}
/// 00 01 FF … FF 00 y qué resumen es, con el resumen detrás.
fn pkcs1(m: &[u8], r: Resumen, resumen: &[u8]) -> bool {
    [&pon(NULO, &[])[..], &[]].iter().any(|nulo| {
        let t = pon(SECUENCIA, &[&pon(SECUENCIA, &[&pon(OID, &[r.oid()]), nulo]), &pon(BYTES, &[resumen])]);
        m.len() >= t.len() + 11 && m[..2] == [0, 1] && m[2..m.len() - t.len() - 1].iter().all(|b| *b == 255) && m[m.len() - t.len() - 1] == 0 && m.ends_with(&t)
    })
}
fn pss(m: &[u8], n: &[u8], alg: &Dato, resumen: &[u8]) -> Option<bool> {
    let p = alg.hijo(1);
    let dice = |t: u8| p.and_then(|p| p.hijos().find(|d| d.tag == t)).and_then(|d| d.dentro());
    let r = dice(0xA0).map_or(Some(Resumen::Sha1), |d| Resumen::de_oid(d.hijo(0)?.c))?;
    let g = match dice(0xA1) {
        Some(d) if d.hijo(0)?.c == oid::MGF1 => Resumen::de_oid(d.hijo(1)?.hijo(0)?.c)?,
        Some(_) => return None,
        None => Resumen::Sha1,
    };
    let sal = dice(0xA2).map_or(20, |d| d.numero().iter().fold(0usize, |n, b| n.saturating_mul(256) + *b as usize));
    let bits = n.len() * 8 - n[0].leading_zeros() as usize - 1;
    let m = &m[m.len() - bits.div_ceil(8)..];
    let h = r.de(&[]).len();
    if resumen.len() != h || m.len() < h.saturating_add(sal).saturating_add(2) || m.last() != Some(&0xBC) {
        return Some(false);
    }
    let (tapado, resto) = m.split_at(m.len() - h - 1);
    let suyo = &resto[..h];
    let sobra = 8 * m.len() - bits;
    if tapado[0] as u32 >> (8 - sobra) != 0 {
        return Some(false);
    }
    let tapa = (0u32..).flat_map(|i| g.de(&[suyo, &i.to_be_bytes()]));
    let mut d: Vec<u8> = tapado.iter().zip(tapa).map(|(a, b)| a ^ b).collect();
    d[0] &= 255 >> sobra;
    let de = d.len() - sal;
    if d[de - 1] != 1 || d[..de - 1].iter().any(|b| *b != 0) {
        return Some(false);
    }
    Some(r.de(&[&[0; 8], resumen, &d[de..]]) == suyo)
}
fn nombre(d: &Dato) -> String {
    let dice = |o: &[u8]| d.hijos().flat_map(|r| r.hijos()).filter(|a| a.hijo(0).is_some_and(|x| x.c == o)).last().and_then(|a| a.hijo(1)).map(|v| letras(&v).trim().to_string()).filter(|t| !t.is_empty());
    dice(oid::NOMBRE).or_else(|| dice(oid::ORGANIZACION)).or_else(|| dice(oid::UNIDAD)).unwrap_or_default()
}
