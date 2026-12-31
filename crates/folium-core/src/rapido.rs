//! Tablas con una función de dispersión corta, para claves que son números: las de siempre se protegen de quien elige las claves a mala
//! idea, y aquí lo peor que puede pasar es ir más despacio.
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

pub type Mapa<K, V> = HashMap<K, V, BuildHasherDefault<Corta>>;

#[derive(Default)]
pub struct Corta(u64);
impl Corta {
    #[inline(always)]
    fn mete(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}
impl Hasher for Corta {
    fn write(&mut self, b: &[u8]) {
        for c in b.chunks(8) {
            let mut v = [0; 8];
            v[..c.len()].copy_from_slice(c);
            self.mete(u64::from_le_bytes(v));
        }
    }
    #[inline(always)]
    fn write_u8(&mut self, v: u8) {
        self.mete(v as u64);
    }
    #[inline(always)]
    fn write_u32(&mut self, v: u32) {
        self.mete(v as u64);
    }
    #[inline(always)]
    fn write_u64(&mut self, v: u64) {
        self.mete(v);
    }
    #[inline(always)]
    fn write_usize(&mut self, v: usize) {
        self.mete(v as u64);
    }
    #[inline(always)]
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }
}
