//! Cifrado estándar de PDF: RC4 y AES, revisiones 2 a 6.
use crate::doc::Fallo;
use crate::obj::{Dict, Obj};
use std::sync::Arc;

mod cifra;
mod resumen;

use cifra::aes_cbc_enc;
pub use cifra::{aes_cbc_dec, rc4};
pub use resumen::{md5, sha1, sha256, sha256_de, sha512, sha512_de};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Method {
    None,
    Rc4,
    AesV2,
    AesV3,
}

#[derive(Debug)]
#[derive(Clone)]
pub struct Crypt {
    clave: Vec<u8>,
    pub stm: Method,
    pub str_: Method,
    filtros: Vec<(Arc<[u8]>, Method)>,
    pub cifra_metadatos: bool,
}

const PAD: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08, 0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E,
    0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

fn hash_r6(pass: &[u8], sal: &[u8], u: &[u8], r: i64) -> Vec<u8> {
    let mut k = sha256(&[pass, sal, u].concat()).to_vec();
    if r < 6 {
        return k;
    }
    let mut i = 0;
    loop {
        let uno = [pass, &k, u].concat();
        let k1 = uno.repeat(64);
        let e = aes_cbc_enc(&k[..16], k[16..32].try_into().unwrap(), &k1);
        let m = e[..16].iter().map(|&b| b as u32).sum::<u32>() % 3;
        k = match m {
            0 => sha256(&e).to_vec(),
            1 => sha512(&e, true),
            _ => sha512(&e, false),
        };
        i += 1;
        if i >= 64 && *e.last().unwrap() as usize <= i - 32 {
            break;
        }
    }
    k.truncate(32);
    k
}

impl Crypt {
    /// Prueba la contraseña como de usuario y como de propietario.
    pub fn new(enc: &Dict, id0: &[u8], pass: &[u8]) -> Result<Crypt, Fallo> {
        // si solo van cifrados los adjuntos, el documento se abre sin contraseña
        let abierto = enc.get("V").int().unwrap_or(0) >= 4 && {
            let libre = |k: &str| match enc.get(k).as_name() {
                None | Some(b"Identity") => true,
                Some(n) => enc.get("CF").as_dict().and_then(|c| c.get_b(n).as_dict()).is_some_and(|f| f.get("AuthEvent").is_name("EFOpen") || f.get("CFM").is_name("None")),
            };
            libre("StmF") && libre("StrF")
        };
        match Self::abre(enc, id0, pass) {
            Err(_) if abierto => Ok(Crypt { clave: vec![0; 16], stm: Method::None, str_: Method::None, filtros: vec![], cifra_metadatos: false }),
            r => r,
        }
    }
    fn abre(enc: &Dict, id0: &[u8], pass: &[u8]) -> Result<Crypt, Fallo> {
        let v = enc.get("V").int().unwrap_or(0);
        let r = enc.get("R").int().unwrap_or(2);
        let o = enc.get("O").as_str().unwrap_or(&[]).to_vec();
        let u = enc.get("U").as_str().unwrap_or(&[]).to_vec();
        let p = enc.get("P").num().unwrap_or(0.0) as i64 as i32;
        let meta = enc.get("EncryptMetadata").bool().unwrap_or(true);
        let mut n = (enc.get("Length").int().unwrap_or(40) / 8) as usize;
        if v == 1 {
            n = 5;
        }
        if n < 5 {
            n = if (enc.get("Length").int().unwrap_or(40)) >= 5 && v >= 4 { enc.get("Length").int().unwrap_or(16) as usize } else { 5 };
        }
        let mut filtros = vec![];
        let (mut stm, mut str_) = (Method::Rc4, Method::Rc4);
        if v >= 4 {
            if let Some(cf) = enc.get("CF").as_dict() {
                for (k, f) in cf.iter() {
                    if let Some(f) = f.as_dict() {
                        let m = match f.get("CFM").as_name() {
                            Some(b"V2") => Method::Rc4,
                            Some(b"AESV2") => Method::AesV2,
                            Some(b"AESV3") => Method::AesV3,
                            _ => Method::None,
                        };
                        filtros.push((k.clone(), m));
                    }
                }
            }
            let f = |k: &str| match enc.get(k).as_name() {
                Some(n) => filtros.iter().find(|x| &*x.0 == n).map_or(Method::None, |x| x.1),
                None => Method::None,
            };
            stm = f("StmF");
            str_ = f("StrF");
            n = 16;
        }
        n = n.min(16);
        let hecho = |clave| Crypt { clave, stm, str_, filtros: filtros.clone(), cifra_metadatos: meta };
        if r >= 5 {
            if o.len() < 48 || u.len() < 48 {
                return Err(Fallo::Otro("cifrado dañado".into()));
            }
            let pass = &pass[..pass.len().min(127)];
            let oe = enc.get("OE").as_str().unwrap_or(&[]).to_vec();
            let ue = enc.get("UE").as_str().unwrap_or(&[]).to_vec();
            if hash_r6(pass, &u[32..40], &[], r) == u[..32] && ue.len() >= 32 {
                let k = hash_r6(pass, &u[40..48], &[], r);
                return Ok(hecho(aes_cbc_dec(&k, Some([0; 16]), &ue[..32])));
            }
            if hash_r6(pass, &o[32..40], &u[..48], r) == o[..32] && oe.len() >= 32 {
                let k = hash_r6(pass, &o[40..48], &u[..48], r);
                return Ok(hecho(aes_cbc_dec(&k, Some([0; 16]), &oe[..32])));
            }
            return Err(Fallo::Clave);
        }
        let acolchar = |p: &[u8]| -> Vec<u8> {
            let mut x = p[..p.len().min(32)].to_vec();
            x.extend_from_slice(&PAD[..32 - x.len()]);
            x
        };
        let clave = |p32: &[u8]| -> Vec<u8> {
            let mut m = p32.to_vec();
            m.extend_from_slice(&o[..o.len().min(32)]);
            m.extend_from_slice(&p.to_le_bytes());
            m.extend_from_slice(id0);
            if r >= 4 && !meta {
                m.extend_from_slice(&[255; 4]);
            }
            let mut h = md5(&m);
            if r >= 3 {
                for _ in 0..50 {
                    h = md5(&h[..n]);
                }
            }
            h[..n].to_vec()
        };
        let vale = |k: &[u8]| -> bool {
            if r == 2 {
                rc4(k, &PAD) == u
            } else {
                let mut x = md5(&[&PAD[..], id0].concat()).to_vec();
                for i in 0..20u8 {
                    let kk: Vec<u8> = k.iter().map(|b| b ^ i).collect();
                    x = rc4(&kk, &x);
                }
                u.len() >= 16 && x == u[..16]
            }
        };
        let k = clave(&acolchar(pass));
        if vale(&k) {
            return Ok(hecho(k));
        }
        // como propietario
        let mut h = md5(&acolchar(pass));
        if r >= 3 {
            for _ in 0..50 {
                h = md5(&h[..n]);
            }
        }
        let mut x = o[..o.len().min(32)].to_vec();
        if r == 2 {
            x = rc4(&h[..n], &x);
        } else {
            for i in (0..20u8).rev() {
                let kk: Vec<u8> = h[..n].iter().map(|b| b ^ i).collect();
                x = rc4(&kk, &x);
            }
        }
        let k2 = clave(&acolchar(&x));
        if vale(&k2) {
            return Ok(hecho(k2));
        }
        if pass.is_empty() {
            // hay ficheros con /U estropeado que se abren igual: se prueba con la clave vacía
            if u.len() < 16 {
                return Ok(hecho(k));
            }
            return Err(Fallo::Clave);
        }
        Err(Fallo::Clave)
    }
    pub fn metodo(&self, nombre: &[u8]) -> Method {
        self.filtros.iter().find(|x| &*x.0 == nombre).map_or(Method::None, |x| x.1)
    }
    pub fn descifra(&self, m: Method, id: (u32, u16), d: &[u8]) -> Vec<u8> {
        if m == Method::None {
            return d.to_vec();
        }
        if m == Method::AesV3 {
            return aes_cbc_dec(&self.clave, None, d);
        }
        let k = self.de_objeto(m, id);
        if m == Method::AesV2 {
            aes_cbc_dec(&k, None, d)
        } else {
            rc4(&k, d)
        }
    }
    /// Lo contrario de `descifra`. Con AES, `azar` es el vector del principio.
    pub fn cifra(&self, m: Method, id: (u32, u16), d: &[u8], azar: [u8; 16]) -> Vec<u8> {
        let aes = |clave: &[u8]| {
            let falta = 16 - d.len() % 16;
            let mut x = d.to_vec();
            x.resize(d.len() + falta, falta as u8);
            let mut o = azar.to_vec();
            o.extend_from_slice(&aes_cbc_enc(clave, azar, &x));
            o
        };
        match m {
            Method::AesV3 => aes(&self.clave),
            Method::AesV2 => aes(&self.de_objeto(m, id)),
            // vale igual para un lado que para el otro
            _ => self.descifra(m, id, d),
        }
    }
    /// La clave con que va un objeto.
    fn de_objeto(&self, m: Method, id: (u32, u16)) -> Vec<u8> {
        let mut k = self.clave.clone();
        k.extend_from_slice(&id.0.to_le_bytes()[..3]);
        k.extend_from_slice(&id.1.to_le_bytes());
        if m == Method::AesV2 {
            k.extend_from_slice(b"sAlT");
        }
        let n = if m == Method::AesV2 { 16 } else { (self.clave.len() + 5).min(16) };
        md5(&k)[..n].to_vec()
    }
    pub fn descifra_obj(&self, id: (u32, u16), o: Obj) -> Obj {
        if self.str_ == Method::None {
            return o;
        }
        self.rec(id, o, 0)
    }
    fn rec(&self, id: (u32, u16), o: Obj, prof: usize) -> Obj {
        if prof > 500 {
            return o;
        }
        match o {
            Obj::Str(s) => Obj::Str(Arc::from(self.descifra(self.str_, id, &s))),
            Obj::Array(a) => Obj::Array(Arc::new(a.iter().map(|x| self.rec(id, x.clone(), prof + 1)).collect())),
            Obj::Dict(d) => Obj::Dict(self.rec_dict(id, &d, prof)),
            Obj::Stream(s) => {
                let mut s2 = (*s).clone();
                s2.dict = self.rec_dict(id, &s.dict, prof);
                Obj::Stream(Arc::new(s2))
            }
            o => o,
        }
    }
    fn rec_dict(&self, id: (u32, u16), d: &Dict, prof: usize) -> Arc<Dict> {
        // el contenido de una firma va sin cifrar
        let firma = d.has("ByteRange");
        Arc::new(Dict::from_vec(d.iter().map(|(k, x)| (k.clone(), if firma && &**k == b"Contents" { x.clone() } else { self.rec(id, x.clone(), prof + 1) })).collect()))
    }
}

#[cfg(test)]
mod tests {
    use super::cifra::Aes;
    use super::*;
    fn hex(d: &[u8]) -> String {
        d.iter().map(|b| format!("{b:02x}")).collect()
    }
    #[test]
    fn resumenes() {
        assert_eq!(hex(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(hex(&sha512(b"abc", false)).starts_with("ddaf35a193617abacc417349ae204131"));
        assert!(hex(&sha512(b"abc", true)).starts_with("cb00753f45a35e8bb5a03d699ac65007"));
    }
    #[test]
    fn por_partes() {
        assert_eq!(hex(&sha1(&[b"ab", b"", b"c"])), "a9993e364706816aba3e25717850c26c9cd0d89d");
        let d: Vec<u8> = (0..1000).map(|i| (i * 7) as u8).collect();
        for (a, b) in [(0, 0), (1, 64), (63, 65), (64, 128), (200, 999)] {
            let p = [&d[..a], &d[a..b], &d[b..]];
            assert_eq!(sha256_de(&p), sha256(&d));
            assert_eq!(sha512_de(&p, true), sha512(&d, true));
        }
    }
    #[test]
    fn cifrar_y_descifrar() {
        let c = |n| Crypt { clave: (0..n).collect(), stm: Method::None, str_: Method::None, filtros: vec![], cifra_metadatos: true };
        for (m, n) in [(Method::Rc4, 5), (Method::Rc4, 16), (Method::AesV2, 16), (Method::AesV3, 32), (Method::None, 16)] {
            for d in [&b""[..], b"hola", &[7; 16], &[9; 100]] {
                let c = c(n);
                let x = c.cifra(m, (70000, 3), d, [5; 16]);
                assert_eq!(c.descifra(m, (70000, 3), &x), d, "{m:?}");
            }
        }
    }
    #[test]
    fn aes_ida_y_vuelta() {
        let k: Vec<u8> = (0..16).collect();
        let mut b: [u8; 16] = std::array::from_fn(|i| (i * 17) as u8);
        Aes::new(&k).enc(&mut b);
        assert_eq!(hex(&b), "69c4e0d86a7b0430d8cdb78070b4c55a");
        let v = aes_cbc_enc(&k, [7; 16], &[9; 64]);
        assert_eq!(aes_cbc_dec(&k, Some([7; 16]), &v), vec![9; 64]);
    }
}
