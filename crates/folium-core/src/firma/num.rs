//! Números grandes y curvas, lo justo para comprobar firmas. Solo se usa con claves públicas, así que no hace falta que tarde siempre lo
//! mismo: las privadas no pasan nunca por aquí.

type N = Vec<u64>;

fn de_bytes(b: &[u8], n: usize) -> Option<N> {
    let b = &b[b.iter().position(|b| *b != 0).unwrap_or(b.len())..];
    if b.len() > n * 8 {
        return None;
    }
    let mut v = vec![0; n];
    for (i, b) in b.iter().rev().enumerate() {
        v[i / 8] |= (*b as u64) << (8 * (i % 8));
    }
    Some(v)
}
fn a_bytes(v: &N, n: usize) -> Vec<u8> {
    (0..n).rev().map(|i| v.get(i / 8).map_or(0, |x| (x >> (8 * (i % 8))) as u8)).collect()
}
fn menor(a: &[u64], b: &[u64]) -> bool {
    a.iter().rev().cmp(b.iter().rev()).is_lt()
}
fn nulo(a: &[u64]) -> bool {
    a.iter().all(|x| *x == 0)
}
/// a -= b, y si se ha pasado.
fn resta(a: &mut [u64], b: &[u64]) -> bool {
    let mut lleva = false;
    for (a, b) in a.iter_mut().zip(b) {
        let (x, p) = a.overflowing_sub(*b);
        let (x, q) = x.overflowing_sub(lleva as u64);
        (*a, lleva) = (x, p | q);
    }
    lleva
}
fn suma(a: &mut [u64], b: &[u64]) -> bool {
    let mut lleva = false;
    for (a, b) in a.iter_mut().zip(b) {
        let (x, p) = a.overflowing_add(*b);
        let (x, q) = x.overflowing_add(lleva as u64);
        (*a, lleva) = (x, p | q);
    }
    lleva
}

/// Las cuentas con un módulo impar, a la manera de Montgomery.
struct Modulo {
    m: N,
    inv: u64,
    /// El uno y el cuadrado, ya en esa forma.
    uno: N,
    r2: N,
}
impl Modulo {
    fn nuevo(b: &[u8]) -> Option<Modulo> {
        let b = &b[b.iter().position(|b| *b != 0)?..];
        // por encima de esto solo puede ser para hacer perder el tiempo
        if b.len() > 2048 || b.last()? & 1 == 0 || b == [1] {
            return None;
        }
        let n = b.len().div_ceil(8);
        let m = de_bytes(b, n)?;
        let mut inv = 1u64;
        for _ in 0..6 {
            inv = inv.wrapping_mul(2u64.wrapping_sub(m[0].wrapping_mul(inv)));
        }
        let mut r = Modulo { m, inv: inv.wrapping_neg(), uno: vec![], r2: vec![] };
        // a fuerza de doblar
        let mut x = vec![0; n];
        x[0] = 1;
        for i in 0..n * 128 {
            if i == n * 64 {
                r.uno = x.clone();
            }
            x = r.mas(&x, &x);
        }
        r.r2 = x;
        Some(r)
    }
    fn mas(&self, a: &N, b: &N) -> N {
        let mut r = a.clone();
        if suma(&mut r, b) || !menor(&r, &self.m) {
            resta(&mut r, &self.m);
        }
        r
    }
    fn menos(&self, a: &N, b: &N) -> N {
        let mut r = a.clone();
        if resta(&mut r, b) {
            suma(&mut r, &self.m);
        }
        r
    }
    fn por(&self, a: &N, b: &N) -> N {
        let n = self.m.len();
        let mut t = vec![0u64; n + 2];
        for x in a {
            let mut c = 0u128;
            for j in 0..n {
                c += t[j] as u128 + *x as u128 * b[j] as u128;
                t[j] = c as u64;
                c >>= 64;
            }
            c += t[n] as u128;
            (t[n], t[n + 1]) = (c as u64, (c >> 64) as u64);
            let k = t[0].wrapping_mul(self.inv);
            let mut c = (t[0] as u128 + k as u128 * self.m[0] as u128) >> 64;
            for j in 1..n {
                c += t[j] as u128 + k as u128 * self.m[j] as u128;
                t[j - 1] = c as u64;
                c >>= 64;
            }
            c += t[n] as u128;
            t[n - 1] = c as u64;
            t[n] = t[n + 1] + (c >> 64) as u64;
        }
        let de_mas = t[n] != 0;
        t.truncate(n);
        if de_mas || !menor(&t, &self.m) {
            resta(&mut t, &self.m);
        }
        t
    }
    fn entra(&self, a: &N) -> N {
        self.por(a, &self.r2)
    }
    fn sale(&self, a: &N) -> N {
        let mut u = vec![0; self.m.len()];
        u[0] = 1;
        self.por(a, &u)
    }
    fn eleva(&self, a: &N, e: &[u8]) -> N {
        let mut r = self.uno.clone();
        for b in e {
            for i in (0..8).rev() {
                r = self.por(&r, &r);
                if b >> i & 1 == 1 {
                    r = self.por(&r, a);
                }
            }
        }
        r
    }
    /// Uno partido por `a`, si el módulo es primo.
    fn inverso(&self, a: &N) -> N {
        let mut e = self.m.clone();
        let mut dos = vec![0; e.len()];
        dos[0] = 2;
        resta(&mut e, &dos);
        self.eleva(a, &a_bytes(&e, e.len() * 8))
    }
}

/// base^e mod m, con tantos bytes como el módulo. Nada si los números no valen.
pub fn eleva(base: &[u8], e: &[u8], m: &[u8]) -> Option<Vec<u8>> {
    let m = &m[m.iter().position(|b| *b != 0)?..];
    let k = Modulo::nuevo(m)?;
    let b = de_bytes(base, k.m.len())?;
    // los exponentes de verdad son cortos
    if !menor(&b, &k.m) || e.len() > m.len().max(8) {
        return None;
    }
    Some(a_bytes(&k.sale(&k.eleva(&k.entra(&b), e)), m.len()))
}

/// Una curva y² = x³ - 3x + b.
pub struct Curva {
    p: &'static str,
    n: &'static str,
    b: &'static str,
    g: [&'static str; 2],
}
pub const P256: Curva = Curva {
    p: "ffffffff00000001000000000000000000000000ffffffffffffffffffffffff",
    n: "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551",
    b: "5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b",
    g: ["6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296", "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5"],
};
pub const P384: Curva = Curva {
    p: "fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff",
    n: "ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973",
    b: "b3312fa7e23ee7e4988e056be3f82d19181d9c6efe8141120314088f5013875ac656398d8a2ed19d2a85c8edd3ec2aef",
    g: [
        "aa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a385502f25dbf55296c3a545e3872760ab7",
        "3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c00a60b1ce1d7e819d7a431d7c90ea0e5f",
    ],
};
pub const P521: Curva = Curva {
    p: "01ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
    n: "01fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffa51868783bf2f966b7fcc0148f709a5d03bb5c9b8899c47aebb6fb71e91386409",
    b: "0051953eb9618e1c9a1f929a21a0b68540eea2da725b99b315f3b8b489918ef109e156193951ec7e937b1652c0bd3bb1bf073573df883d2c34f1ef451fd46b503f00",
    g: [
        "00c6858e06b70404e9cd9e3ecb662395b4429c648139053fb521f828af606b4d3dbaa14b5e77efe75928fe1dc127a2ffa8de3348b3c1856a429bf97e7e31c2e5bd66",
        "011839296a789a3bc0045c8a5fb42c7d1bd998f54449579b446817afbd17273e662c97ee72995ef42640c550b9013fad0761353c7086a272c24088be94769fd16650",
    ],
};
fn hex(s: &str) -> Vec<u8> {
    s.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect()
}
/// Un punto en coordenadas de Jacobi; con z a cero, el del infinito.
type Punto = [N; 3];
impl Curva {
    /// Lo que ocupa una coordenada, en bytes.
    pub fn ancho(&self) -> usize {
        self.p.len() / 2
    }
    fn dobla(f: &Modulo, [x, y, z]: &Punto) -> Punto {
        let zz = f.por(z, z);
        let yy = f.por(y, y);
        let b = f.por(x, &yy);
        // 3(x - z²)(x + z²)
        let a = f.por(&f.menos(x, &zz), &f.mas(x, &zz));
        let a = f.mas(&f.mas(&a, &a), &a);
        let b2 = f.mas(&b, &b);
        let b4 = f.mas(&b2, &b2);
        let x3 = f.menos(&f.menos(&f.por(&a, &a), &b4), &b4);
        let y4 = f.por(&yy, &yy);
        let y8 = (0..3).fold(y4, |v, _| f.mas(&v, &v));
        let y3 = f.menos(&f.por(&a, &f.menos(&b4, &x3)), &y8);
        let z3 = f.por(y, z);
        [x3, y3, f.mas(&z3, &z3)]
    }
    fn junta(f: &Modulo, a: &Punto, b: &Punto) -> Punto {
        if nulo(&a[2]) {
            return b.clone();
        }
        if nulo(&b[2]) {
            return a.clone();
        }
        let (za, zb) = (f.por(&a[2], &a[2]), f.por(&b[2], &b[2]));
        let (u1, u2) = (f.por(&a[0], &zb), f.por(&b[0], &za));
        let (s1, s2) = (f.por(&a[1], &f.por(&zb, &b[2])), f.por(&b[1], &f.por(&za, &a[2])));
        let (h, r) = (f.menos(&u2, &u1), f.menos(&s2, &s1));
        if nulo(&h) {
            return if nulo(&r) { Curva::dobla(f, a) } else { [f.uno.clone(), f.uno.clone(), vec![0; h.len()]] };
        }
        let hh = f.por(&h, &h);
        let hhh = f.por(&hh, &h);
        let v = f.por(&u1, &hh);
        let x = f.menos(&f.menos(&f.por(&r, &r), &hhh), &f.mas(&v, &v));
        let y = f.menos(&f.por(&r, &f.menos(&v, &x)), &f.por(&s1, &hhh));
        [x, y, f.por(&f.por(&a[2], &b[2]), &h)]
    }
    /// ¿Es (r, s) la firma de ese resumen con la clave pública `q`, escrita como 04 X Y?
    pub fn comprueba(&self, q: &[u8], resumen: &[u8], r: &[u8], s: &[u8]) -> Option<bool> {
        let w = self.ancho();
        if q.len() != 1 + 2 * w || q[0] != 4 {
            return None;
        }
        let (f, o) = (Modulo::nuevo(&hex(self.p))?, Modulo::nuevo(&hex(self.n))?);
        let l = f.m.len();
        let coord = |b: &[u8]| de_bytes(b, l).filter(|v| menor(v, &f.m)).map(|v| f.entra(&v));
        let q = [coord(&q[1..=w])?, coord(&q[w + 1..])?, f.uno.clone()];
        // que sea un punto de la curva
        let b = f.entra(&de_bytes(&hex(self.b), l)?);
        let x3 = f.por(&f.por(&q[0], &q[0]), &q[0]);
        let tres = f.mas(&f.mas(&q[0], &q[0]), &q[0]);
        if f.por(&q[1], &q[1]) != f.mas(&f.menos(&x3, &tres), &b) {
            return None;
        }
        let escalar = |b: &[u8]| de_bytes(b, l).filter(|v| menor(v, &o.m) && !nulo(v));
        let (Some(r), Some(s)) = (escalar(r), escalar(s)) else { return Some(false) };
        // del resumen valen los primeros bits, tantos como tenga el orden; en estas curvas, bytes enteros salvo en la de 521, que no llega
        let mut e = de_bytes(&resumen[..resumen.len().min(w)], l)?;
        if !menor(&e, &o.m) {
            resta(&mut e, &o.m);
        }
        let inv = o.inverso(&o.entra(&s));
        let (u, v) = (o.sale(&o.por(&o.entra(&e), &inv)), o.sale(&o.por(&o.entra(&r), &inv)));
        let g = [f.entra(&de_bytes(&hex(self.g[0]), l)?), f.entra(&de_bytes(&hex(self.g[1]), l)?), f.uno.clone()];
        let las_dos = Curva::junta(&f, &g, &q);
        let mut t = [f.uno.clone(), f.uno.clone(), vec![0; l]];
        for i in (0..l * 64).rev() {
            t = Curva::dobla(&f, &t);
            match (u[i / 64] >> (i % 64) & 1, v[i / 64] >> (i % 64) & 1) {
                (1, 1) => t = Curva::junta(&f, &t, &las_dos),
                (1, 0) => t = Curva::junta(&f, &t, &g),
                (0, 1) => t = Curva::junta(&f, &t, &q),
                _ => {}
            }
        }
        if nulo(&t[2]) {
            return Some(false);
        }
        let z = f.inverso(&t[2]);
        let mut x = f.sale(&f.por(&t[0], &f.por(&z, &z)));
        if !menor(&x, &o.m) {
            resta(&mut x, &o.m);
        }
        Some(x == r)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn potencias() {
        // 3^5 mod 7, y el teorema pequeño de Fermat con 2^127 - 1
        assert_eq!(eleva(&[3], &[5], &[7]), Some(vec![5]));
        let p = ((1u128 << 127) - 1).to_be_bytes();
        let e = ((1u128 << 127) - 2).to_be_bytes();
        let mut uno = vec![0; 16];
        uno[15] = 1;
        assert_eq!(eleva(&[0x12, 0x34, 0x56], &e, &p), Some(uno));
        assert_eq!(eleva(&[3], &[5], &[8]), None);
        assert_eq!(eleva(&[9], &[5], &[7]), None);
        assert_eq!(eleva(&[3], &[5], &[]), None);
    }
    #[test]
    fn curvas() {
        for c in [P256, P384, P521] {
            assert_eq!((c.n.len(), c.b.len() >= c.p.len(), c.g[0].len()), (c.p.len(), true, c.p.len()));
            // la clave 1 es el propio G: con s = e + r (k = 1), la firma de e es (Gx mod n, e + r)
            let n = Modulo::nuevo(&hex(c.n)).unwrap();
            let l = n.m.len();
            let mut r = de_bytes(&hex(c.g[0]), l).unwrap();
            if !menor(&r, &n.m) {
                resta(&mut r, &n.m);
            }
            let e = [0x5A; 32];
            let s = n.mas(&de_bytes(&e, l).unwrap(), &r);
            let q = [vec![4], hex(c.g[0]), hex(c.g[1])].concat();
            let (r, s) = (a_bytes(&r, c.ancho()), a_bytes(&s, c.ancho()));
            assert_eq!(c.comprueba(&q, &e, &r, &s), Some(true));
            assert_eq!(c.comprueba(&q, &[0x5B; 32], &r, &s), Some(false));
            assert_eq!(c.comprueba(&q, &e, &[], &s), Some(false));
            let mut mala = q.clone();
            mala[5] ^= 1;
            assert_eq!(c.comprueba(&mala, &e, &r, &s), None);
        }
    }
}
