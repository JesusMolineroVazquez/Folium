//! Ocho números de 32 bits a la vez. Las cuentas son las mismas en todos los procesadores; con instrucciones propias en los que se
//! sabe cuáles son, porque trasponer no le sale bien al compilador.

pub(super) trait Ocho: Copy {
    fn todos(k: i32) -> Self;
    /// Cada coeficiente por su multiplicador.
    fn carga(c: &[i16; 8], q: &[i32; 8]) -> Self;
    fn mas(self, b: Self) -> Self;
    fn menos(self, b: Self) -> Self;
    fn por(self, k: i32) -> Self;
    /// Suma `r` y corre `S` bits a la derecha, uno por lo menos.
    fn corre<const S: i32>(self, r: i32) -> Self;
    fn traspone(v: [Self; 8]) -> [Self; 8];
    /// A bytes, recortando.
    fn guarda(self, o: &mut [u8; 8]);
}

impl Ocho for [i32; 8] {
    #[inline(always)]
    fn todos(k: i32) -> Self {
        [k; 8]
    }
    #[inline(always)]
    fn carga(c: &[i16; 8], q: &[i32; 8]) -> Self {
        std::array::from_fn(|i| (c[i] as i32).wrapping_mul(q[i]))
    }
    #[inline(always)]
    fn mas(self, b: Self) -> Self {
        std::array::from_fn(|i| self[i].wrapping_add(b[i]))
    }
    #[inline(always)]
    fn menos(self, b: Self) -> Self {
        std::array::from_fn(|i| self[i].wrapping_sub(b[i]))
    }
    #[inline(always)]
    fn por(self, k: i32) -> Self {
        self.map(|a| a.wrapping_mul(k))
    }
    #[inline(always)]
    fn corre<const S: i32>(self, r: i32) -> Self {
        self.map(|a| a.wrapping_add(r) >> S)
    }
    #[inline(always)]
    fn traspone(v: [Self; 8]) -> [Self; 8] {
        std::array::from_fn(|y| std::array::from_fn(|x| v[x][y]))
    }
    #[inline(always)]
    fn guarda(self, o: &mut [u8; 8]) {
        *o = self.map(|a| a.clamp(0, 255) as u8);
    }
}

#[cfg(target_arch = "x86_64")]
pub(super) mod avx2 {
    use std::arch::x86_64::*;

    /// Solo se usa desde funciones con `target_feature(enable = "avx2")`, después de comprobar que lo hay.
    #[derive(Clone, Copy)]
    pub(in super::super) struct V(__m256i);

    // SAFETY: lo de arriba; y se lee y se escribe en matrices del tamaño justo
    impl super::Ocho for V {
        #[inline(always)]
        fn todos(k: i32) -> V {
            V(unsafe { _mm256_set1_epi32(k) })
        }
        #[inline(always)]
        fn carga(c: &[i16; 8], q: &[i32; 8]) -> V {
            unsafe { V(_mm256_mullo_epi32(_mm256_cvtepi16_epi32(_mm_loadu_si128(c.as_ptr().cast())), _mm256_loadu_si256(q.as_ptr().cast()))) }
        }
        #[inline(always)]
        fn mas(self, b: V) -> V {
            V(unsafe { _mm256_add_epi32(self.0, b.0) })
        }
        #[inline(always)]
        fn menos(self, b: V) -> V {
            V(unsafe { _mm256_sub_epi32(self.0, b.0) })
        }
        #[inline(always)]
        fn por(self, k: i32) -> V {
            V(unsafe { _mm256_mullo_epi32(self.0, _mm256_set1_epi32(k)) })
        }
        #[inline(always)]
        fn corre<const S: i32>(self, r: i32) -> V {
            V(unsafe { _mm256_srai_epi32::<S>(_mm256_add_epi32(self.0, _mm256_set1_epi32(r))) })
        }
        #[inline(always)]
        fn traspone(v: [V; 8]) -> [V; 8] {
            unsafe {
                // sin funciones anónimas: no heredan las instrucciones permitidas
                let [a, b, c, d, e, f, g, h] = v;
                let (a, b) = (_mm256_unpacklo_epi32(a.0, b.0), _mm256_unpackhi_epi32(a.0, b.0));
                let (c, d) = (_mm256_unpacklo_epi32(c.0, d.0), _mm256_unpackhi_epi32(c.0, d.0));
                let (e, f) = (_mm256_unpacklo_epi32(e.0, f.0), _mm256_unpackhi_epi32(e.0, f.0));
                let (g, h) = (_mm256_unpacklo_epi32(g.0, h.0), _mm256_unpackhi_epi32(g.0, h.0));
                let (a, c) = (_mm256_unpacklo_epi64(a, c), _mm256_unpackhi_epi64(a, c));
                let (b, d) = (_mm256_unpacklo_epi64(b, d), _mm256_unpackhi_epi64(b, d));
                let (e, g) = (_mm256_unpacklo_epi64(e, g), _mm256_unpackhi_epi64(e, g));
                let (f, h) = (_mm256_unpacklo_epi64(f, h), _mm256_unpackhi_epi64(f, h));
                [
                    V(_mm256_permute2x128_si256::<0x20>(a, e)),
                    V(_mm256_permute2x128_si256::<0x20>(c, g)),
                    V(_mm256_permute2x128_si256::<0x20>(b, f)),
                    V(_mm256_permute2x128_si256::<0x20>(d, h)),
                    V(_mm256_permute2x128_si256::<0x31>(a, e)),
                    V(_mm256_permute2x128_si256::<0x31>(c, g)),
                    V(_mm256_permute2x128_si256::<0x31>(b, f)),
                    V(_mm256_permute2x128_si256::<0x31>(d, h)),
                ]
            }
        }
        #[inline(always)]
        fn guarda(self, o: &mut [u8; 8]) {
            unsafe {
                let p = _mm_packs_epi32(_mm256_castsi256_si128(self.0), _mm256_extracti128_si256::<1>(self.0));
                _mm_storel_epi64(o.as_mut_ptr().cast(), _mm_packus_epi16(p, p));
            }
        }
    }
}

#[cfg(target_arch = "aarch64")]
pub(super) mod neon {
    use std::arch::aarch64::*;

    /// Todos los procesadores de este tipo lo tienen.
    #[derive(Clone, Copy)]
    pub(in super::super) struct V(int32x4_t, int32x4_t);

    // SAFETY: siempre hay NEON; y se lee y se escribe en matrices del tamaño justo
    impl super::Ocho for V {
        #[inline(always)]
        fn todos(k: i32) -> V {
            unsafe { V(vdupq_n_s32(k), vdupq_n_s32(k)) }
        }
        #[inline(always)]
        fn carga(c: &[i16; 8], q: &[i32; 8]) -> V {
            unsafe {
                let c = vld1q_s16(c.as_ptr());
                V(vmulq_s32(vmovl_s16(vget_low_s16(c)), vld1q_s32(q.as_ptr())), vmulq_s32(vmovl_high_s16(c), vld1q_s32(q[4..].as_ptr())))
            }
        }
        #[inline(always)]
        fn mas(self, b: V) -> V {
            unsafe { V(vaddq_s32(self.0, b.0), vaddq_s32(self.1, b.1)) }
        }
        #[inline(always)]
        fn menos(self, b: V) -> V {
            unsafe { V(vsubq_s32(self.0, b.0), vsubq_s32(self.1, b.1)) }
        }
        #[inline(always)]
        fn por(self, k: i32) -> V {
            unsafe { V(vmulq_n_s32(self.0, k), vmulq_n_s32(self.1, k)) }
        }
        #[inline(always)]
        fn corre<const S: i32>(self, r: i32) -> V {
            unsafe {
                let r = vdupq_n_s32(r);
                V(vshrq_n_s32::<S>(vaddq_s32(self.0, r)), vshrq_n_s32::<S>(vaddq_s32(self.1, r)))
            }
        }
        #[inline(always)]
        fn traspone(v: [V; 8]) -> [V; 8] {
            // de cuatro en cuatro
            let t4 = |a: int32x4_t, b: int32x4_t, c: int32x4_t, d: int32x4_t| -> [int32x4_t; 4] {
                unsafe {
                    let (p, q, r, s) = (vtrn1q_s32(a, b), vtrn2q_s32(a, b), vtrn1q_s32(c, d), vtrn2q_s32(c, d));
                    let (p, q, r, s) = (vreinterpretq_s64_s32(p), vreinterpretq_s64_s32(q), vreinterpretq_s64_s32(r), vreinterpretq_s64_s32(s));
                    [vtrn1q_s64(p, r), vtrn1q_s64(q, s), vtrn2q_s64(p, r), vtrn2q_s64(q, s)].map(|x| vreinterpretq_s32_s64(x))
                }
            };
            let (a, b) = (t4(v[0].0, v[1].0, v[2].0, v[3].0), t4(v[4].0, v[5].0, v[6].0, v[7].0));
            let (c, d) = (t4(v[0].1, v[1].1, v[2].1, v[3].1), t4(v[4].1, v[5].1, v[6].1, v[7].1));
            std::array::from_fn(|i| if i < 4 { V(a[i], b[i]) } else { V(c[i - 4], d[i - 4]) })
        }
        #[inline(always)]
        fn guarda(self, o: &mut [u8; 8]) {
            unsafe { vst1_u8(o.as_mut_ptr(), vqmovun_s16(vcombine_s16(vqmovn_s32(self.0), vqmovn_s32(self.1)))) }
        }
    }
}
