//! RC4 y AES.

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

pub(super) struct Aes {
    rk: Vec<[u8; 16]>,
}

impl Aes {
    pub(super) fn new(clave: &[u8]) -> Aes {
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
    pub(super) fn enc(&self, b: &mut [u8; 16]) {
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

pub(super) fn aes_cbc_enc(clave: &[u8], mut prev: [u8; 16], d: &[u8]) -> Vec<u8> {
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
