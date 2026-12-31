//! Cifrado estándar de PDF: RC4 y AES, revisiones 2 a 6.
use crate::obj::{Dict, Obj};
use std::sync::Arc;

pub fn md5(d: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16,
        23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    let mut k = [0u32; 64];
    for (i, x) in k.iter_mut().enumerate() {
        *x = (((i + 1) as f64).sin().abs() * 4294967296.0) as u32;
    }
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    let mut m = d.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&((d.len() as u64) * 8).to_le_bytes());
    for c in m.chunks_exact(64) {
        let w: Vec<u32> = c.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
        let [mut a, mut b, mut cc, mut dd] = h;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & cc) | (!b & dd), i),
                1 => ((dd & b) | (!dd & cc), (5 * i + 1) % 16),
                2 => (b ^ cc ^ dd, (3 * i + 5) % 16),
                _ => (cc ^ (b | !dd), (7 * i) % 16),
            };
            let t = a.wrapping_add(f).wrapping_add(k[i]).wrapping_add(w[g]);
            a = dd;
            dd = cc;
            cc = b;
            b = b.wrapping_add(t.rotate_left(S[i]));
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(cc);
        h[3] = h[3].wrapping_add(dd);
    }
    let mut r = [0u8; 16];
    for i in 0..4 {
        r[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_le_bytes());
    }
    r
}

/// Las constantes de SHA-2 salen de las raíces de los primeros primos: se calculan con enteros.
fn primos(n: usize) -> Vec<u64> {
    let mut v: Vec<u64> = vec![];
    let mut x = 2;
    while v.len() < n {
        if v.iter().all(|p| x % p != 0) {
            v.push(x);
        }
        x += 1;
    }
    v
}
/// floor(frac(p^(1/r)) * 2^64)
fn frac_raiz(p: u64, r: u32) -> u64 {
    // búsqueda binaria de y con y^r <= p * 2^(64 r), con enteros grandes de 32 bits por cifra
    fn mul(a: &[u32], b: &[u32]) -> Vec<u32> {
        let mut o = vec![0u32; a.len() + b.len()];
        for i in 0..a.len() {
            let mut c = 0u64;
            for j in 0..b.len() {
                let t = a[i] as u64 * b[j] as u64 + o[i + j] as u64 + c;
                o[i + j] = t as u32;
                c = t >> 32;
            }
            o[i + b.len()] = c as u32;
        }
        o
    }
    let mut lim = vec![0u32; 2 * r as usize];
    lim.push(p as u32);
    lim.push((p >> 32) as u32);
    let (mut lo, mut hi) = (0u128, 1u128 << 70);
    while hi - lo > 1 {
        let y = (lo + hi) / 2;
        let l = [y as u32, (y >> 32) as u32, (y >> 64) as u32];
        let mut q = l.to_vec();
        for _ in 1..r {
            q = mul(&q, &l);
        }
        let n = q.len().max(lim.len());
        let g = |v: &[u32], i: usize| v.get(i).copied().unwrap_or(0);
        let mayor = (0..n).rev().find_map(|i| if g(&q, i) != g(&lim, i) { Some(g(&q, i) > g(&lim, i)) } else { None }).unwrap_or(false);
        if mayor {
            hi = y
        } else {
            lo = y
        }
    }
    lo as u64
}

pub fn sha256(d: &[u8]) -> [u8; 32] {
    use std::sync::OnceLock;
    static T: OnceLock<([u32; 64], [u32; 8])> = OnceLock::new();
    let (k, h0) = T.get_or_init(|| {
        let p = primos(64);
        let mut k = [0; 64];
        let mut h = [0; 8];
        for i in 0..64 {
            k[i] = (frac_raiz(p[i], 3) >> 32) as u32;
        }
        for i in 0..8 {
            h[i] = (frac_raiz(p[i], 2) >> 32) as u32;
        }
        (k, h)
    });
    let mut h = *h0;
    let mut m = d.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 {
        m.push(0);
    }
    m.extend_from_slice(&((d.len() as u64) * 8).to_be_bytes());
    let mut w = [0u32; 64];
    for c in m.chunks_exact(64) {
        for i in 0..16 {
            w[i] = u32::from_be_bytes(c[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut s = h;
        for i in 0..64 {
            let s1 = s[4].rotate_right(6) ^ s[4].rotate_right(11) ^ s[4].rotate_right(25);
            let ch = (s[4] & s[5]) ^ (!s[4] & s[6]);
            let t1 = s[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(k[i]).wrapping_add(w[i]);
            let s0 = s[0].rotate_right(2) ^ s[0].rotate_right(13) ^ s[0].rotate_right(22);
            let mj = (s[0] & s[1]) ^ (s[0] & s[2]) ^ (s[1] & s[2]);
            let t2 = s0.wrapping_add(mj);
            s = [t1.wrapping_add(t2), s[0], s[1], s[2], s[3].wrapping_add(t1), s[4], s[5], s[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(s[i]);
        }
    }
    let mut r = [0u8; 32];
    for i in 0..8 {
        r[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    r
}

/// SHA-512, o SHA-384 si `corto` (48 bytes).
pub fn sha512(d: &[u8], corto: bool) -> Vec<u8> {
    use std::sync::OnceLock;
    static T: OnceLock<([u64; 80], [u64; 16])> = OnceLock::new();
    let (k, h0) = T.get_or_init(|| {
        let p = primos(80);
        let mut k = [0; 80];
        let mut h = [0; 16];
        for i in 0..80 {
            k[i] = frac_raiz(p[i], 3);
        }
        for i in 0..16 {
            h[i] = frac_raiz(p[i], 2);
        }
        (k, h)
    });
    let mut h: [u64; 8] = if corto { h0[8..16].try_into().unwrap() } else { h0[0..8].try_into().unwrap() };
    let mut m = d.to_vec();
    m.push(0x80);
    while m.len() % 128 != 112 {
        m.push(0);
    }
    m.extend_from_slice(&((d.len() as u128) * 8).to_be_bytes());
    let mut w = [0u64; 80];
    for c in m.chunks_exact(128) {
        for i in 0..16 {
            w[i] = u64::from_be_bytes(c[i * 8..i * 8 + 8].try_into().unwrap());
        }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut s = h;
        for i in 0..80 {
            let s1 = s[4].rotate_right(14) ^ s[4].rotate_right(18) ^ s[4].rotate_right(41);
            let ch = (s[4] & s[5]) ^ (!s[4] & s[6]);
            let t1 = s[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(k[i]).wrapping_add(w[i]);
            let s0 = s[0].rotate_right(28) ^ s[0].rotate_right(34) ^ s[0].rotate_right(39);
            let mj = (s[0] & s[1]) ^ (s[0] & s[2]) ^ (s[1] & s[2]);
            let t2 = s0.wrapping_add(mj);
            s = [t1.wrapping_add(t2), s[0], s[1], s[2], s[3].wrapping_add(t1), s[4], s[5], s[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(s[i]);
        }
    }
    let r: Vec<u8> = h.iter().flat_map(|x| x.to_be_bytes()).collect();
    r[..if corto { 48 } else { 64 }].to_vec()
}

pub fn rc4(clave: &[u8], d: &[u8]) -> Vec<u8> {
    if clave.is_empty() {
        return d.to_vec();
    }
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(clave[i % clave.len()]);
        s.swap(i, j as usize);
    }
    let (mut i, mut j) = (0u8, 0u8);
    d.iter()
        .map(|b| {
            i = i.wrapping_add(1);
            j = j.wrapping_add(s[i as usize]);
            s.swap(i as usize, j as usize);
            b ^ s[s[i as usize].wrapping_add(s[j as usize]) as usize]
        })
        .collect()
}

fn xt(a: u8) -> u8 {
    (a << 1) ^ if a & 0x80 != 0 { 0x1b } else { 0 }
}
fn gmul(mut a: u8, mut b: u8) -> u8 {
    let mut r = 0;
    while b != 0 {
        if b & 1 != 0 {
            r ^= a;
        }
        a = xt(a);
        b >>= 1;
    }
    r
}

struct AesTab {
    s: [u8; 256],
    inv: [u8; 256],
    m: [[u8; 256]; 4], // por 14, 11, 13 y 9
}
fn aes_tab() -> &'static AesTab {
    static T: std::sync::OnceLock<Box<AesTab>> = std::sync::OnceLock::new();
    T.get_or_init(|| {
        let mut t = Box::new(AesTab { s: [0; 256], inv: [0; 256], m: [[0; 256]; 4] });
        let (mut p, mut q) = (1u8, 1u8);
        loop {
            p = p ^ xt(p);
            q ^= q << 1;
            q ^= q << 2;
            q ^= q << 4;
            if q & 0x80 != 0 {
                q ^= 0x09;
            }
            t.s[p as usize] = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4) ^ 0x63;
            if p == 1 {
                break;
            }
        }
        t.s[0] = 0x63;
        for i in 0..256 {
            t.inv[t.s[i] as usize] = i as u8;
            for (k, f) in [14, 11, 13, 9].into_iter().enumerate() {
                t.m[k][i] = gmul(i as u8, f);
            }
        }
        t
    })
}

struct Aes {
    rk: Vec<[u8; 16]>,
}
impl Aes {
    fn new(clave: &[u8]) -> Aes {
        let t = aes_tab();
        let nk = clave.len() / 4;
        let nr = nk + 6;
        let mut w: Vec<[u8; 4]> = clave.chunks_exact(4).map(|c| c.try_into().unwrap()).collect();
        let mut rc = 1u8;
        for i in nk..4 * (nr + 1) {
            let mut x = w[i - 1];
            if i % nk == 0 {
                x = [t.s[x[1] as usize] ^ rc, t.s[x[2] as usize], t.s[x[3] as usize], t.s[x[0] as usize]];
                rc = xt(rc);
            } else if nk > 6 && i % nk == 4 {
                x = x.map(|b| t.s[b as usize]);
            }
            let y = w[i - nk];
            w.push([x[0] ^ y[0], x[1] ^ y[1], x[2] ^ y[2], x[3] ^ y[3]]);
        }
        Aes { rk: w.chunks_exact(4).map(|c| std::array::from_fn(|i| c[i / 4][i % 4])).collect() }
    }
    fn dec(&self, b: &mut [u8; 16]) {
        let t = aes_tab();
        let n = self.rk.len() - 1;
        for i in 0..16 {
            b[i] ^= self.rk[n][i];
        }
        for r in (0..n).rev() {
            let a = *b;
            for i in 0..16 {
                // deshacer ShiftRows y SubBytes
                b[(i + 4 * (i % 4)) % 16] = t.inv[a[i] as usize];
            }
            for i in 0..16 {
                b[i] ^= self.rk[r][i];
            }
            if r > 0 {
                for c in b.chunks_exact_mut(4) {
                    let v = [c[0] as usize, c[1] as usize, c[2] as usize, c[3] as usize];
                    for i in 0..4 {
                        c[i] = t.m[0][v[i]] ^ t.m[1][v[(i + 1) % 4]] ^ t.m[2][v[(i + 2) % 4]] ^ t.m[3][v[(i + 3) % 4]];
                    }
                }
            }
        }
    }
    fn enc(&self, b: &mut [u8; 16]) {
        let t = aes_tab();
        let n = self.rk.len() - 1;
        for i in 0..16 {
            b[i] ^= self.rk[0][i];
        }
        for r in 1..=n {
            let a = *b;
            for i in 0..16 {
                b[i] = t.s[a[(i + 4 * (i % 4)) % 16] as usize];
            }
            if r < n {
                for c in b.chunks_exact_mut(4) {
                    let v = [c[0], c[1], c[2], c[3]];
                    let x = v[0] ^ v[1] ^ v[2] ^ v[3];
                    for i in 0..4 {
                        c[i] = v[i] ^ x ^ xt(v[i] ^ v[(i + 1) % 4]);
                    }
                }
            }
            for i in 0..16 {
                b[i] ^= self.rk[r][i];
            }
        }
    }
}

/// AES-CBC. Con `iv` None, el vector son los 16 primeros bytes y se quita el relleno.
pub fn aes_cbc_dec(clave: &[u8], iv: Option<[u8; 16]>, d: &[u8]) -> Vec<u8> {
    if clave.len() != 16 && clave.len() != 32 {
        return d.to_vec();
    }
    let a = Aes::new(clave);
    let relleno = iv.is_none();
    let (mut prev, d) = match iv {
        Some(v) => (v, d),
        None => {
            if d.len() < 32 {
                return vec![];
            }
            (d[..16].try_into().unwrap(), &d[16..])
        }
    };
    let mut o = Vec::with_capacity(d.len());
    for c in d.chunks_exact(16) {
        let c: [u8; 16] = c.try_into().unwrap();
        let mut b = c;
        a.dec(&mut b);
        for i in 0..16 {
            b[i] ^= prev[i];
        }
        o.extend_from_slice(&b);
        prev = c;
    }
    if relleno {
        if let Some(&n) = o.last() {
            if (1..=16).contains(&n) && o.len() >= n as usize {
                o.truncate(o.len() - n as usize);
            }
        }
    }
    o
}
fn aes_cbc_enc(clave: &[u8], mut prev: [u8; 16], d: &[u8]) -> Vec<u8> {
    let a = Aes::new(clave);
    let mut o = Vec::with_capacity(d.len());
    for c in d.chunks_exact(16) {
        let mut b: [u8; 16] = c.try_into().unwrap();
        for i in 0..16 {
            b[i] ^= prev[i];
        }
        a.enc(&mut b);
        o.extend_from_slice(&b);
        prev = b;
    }
    o
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Method {
    None,
    Rc4,
    AesV2,
    AesV3,
}

#[derive(Debug)]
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
    pub fn new(enc: &Dict, id0: &[u8], pass: &[u8]) -> Result<Crypt, String> {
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
    fn abre(enc: &Dict, id0: &[u8], pass: &[u8]) -> Result<Crypt, String> {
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
                return Err("cifrado dañado".into());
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
            return Err("contraseña incorrecta".into());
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
            return Err("hace falta contraseña".into());
        }
        Err("contraseña incorrecta".into())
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
        let mut k = self.clave.clone();
        k.extend_from_slice(&id.0.to_le_bytes()[..3]);
        k.extend_from_slice(&id.1.to_le_bytes());
        if m == Method::AesV2 {
            k.extend_from_slice(b"sAlT");
        }
        let h = md5(&k);
        let n = (self.clave.len() + 5).min(16);
        if m == Method::AesV2 {
            aes_cbc_dec(&h[..16], None, d)
        } else {
            rc4(&h[..n], d)
        }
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
        Arc::new(Dict::from_vec(d.iter().map(|(k, x)| (k.clone(), self.rec(id, x.clone(), prof + 1))).collect()))
    }
}

#[cfg(test)]
mod tests {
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
    fn aes_ida_y_vuelta() {
        let k: Vec<u8> = (0..16).collect();
        let mut b: [u8; 16] = std::array::from_fn(|i| (i * 17) as u8);
        Aes::new(&k).enc(&mut b);
        assert_eq!(hex(&b), "69c4e0d86a7b0430d8cdb78070b4c55a");
        let v = aes_cbc_enc(&k, [7; 16], &[9; 64]);
        assert_eq!(aes_cbc_dec(&k, Some([7; 16]), &v), vec![9; 64]);
    }
}
