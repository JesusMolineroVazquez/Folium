//! MD5, SHA-1 y SHA-2.

/// Da a `f`, de `n` en `n` bytes, lo que dicen las partes una detrás de otra, con el final que pide la norma: un 1, ceros y el largo en
/// bits. Así no hay que copiar un documento entero para resumirlo.
fn por_bloques(partes: &[&[u8]], n: usize, mut f: impl FnMut(&[u8])) {
    let mut resto: Vec<u8> = Vec::with_capacity(2 * n);
    for p in partes {
        let mut p = *p;
        if !resto.is_empty() {
            let k = (n - resto.len()).min(p.len());
            resto.extend_from_slice(&p[..k]);
            p = &p[k..];
            if resto.len() < n {
                continue;
            }
            f(&resto);
            resto.clear();
        }
        let c = p.chunks_exact(n);
        resto.extend_from_slice(c.remainder());
        c.for_each(&mut f);
    }
    let largo = partes.iter().map(|p| p.len() as u128).sum::<u128>() * 8;
    resto.push(0x80);
    while resto.len() % n != n - n / 8 {
        resto.push(0);
    }
    resto.extend_from_slice(&largo.to_be_bytes()[16 - n / 8..]);
    resto.chunks_exact(n).for_each(f);
}

/// Solo para comprobar firmas antiguas.
pub fn sha1(partes: &[&[u8]]) -> [u8; 20] {
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    por_bloques(partes, 64, |c| {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(c[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => ((b & c) | (!b & d), 0x5a827999),
                1 => (b ^ c ^ d, 0x6ed9eba1),
                2 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6u32),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t);
        }
        for (h, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(v);
        }
    });
    let mut r = [0u8; 20];
    for i in 0..5 {
        r[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    r
}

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
    sha256_de(&[d])
}
/// El de varias partes seguidas.
pub fn sha256_de(partes: &[&[u8]]) -> [u8; 32] {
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
    let mut w = [0u32; 64];
    por_bloques(partes, 64, |c| {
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
    });
    let mut r = [0u8; 32];
    for i in 0..8 {
        r[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    r
}

/// SHA-512, o SHA-384 si `corto` (48 bytes).
pub fn sha512(d: &[u8], corto: bool) -> Vec<u8> {
    sha512_de(&[d], corto)
}
pub fn sha512_de(partes: &[&[u8]], corto: bool) -> Vec<u8> {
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
    let mut w = [0u64; 80];
    por_bloques(partes, 128, |c| {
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
    });
    let r: Vec<u8> = h.iter().flat_map(|x| x.to_be_bytes()).collect();
    r[..if corto { 48 } else { 64 }].to_vec()
}
