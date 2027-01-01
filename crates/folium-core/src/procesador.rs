//! Lo que el compilador reparte en vectores va más deprisa si se le deja usar las instrucciones que tiene el procesador de verdad y
//! no solo las que tienen todos. El resultado es el mismo.

/// `con_avx2!(fn nombre(a: A, ...) = cuerpo)`: una función que llama a `cuerpo` (que debe ser `#[inline(always)]`) compilado dos
/// veces, con AVX2 y sin él, según lo que haya. En los procesadores que no son de PC es la misma.
macro_rules! con_avx2 {
    ($(#[$at:meta])* $v:vis fn $nombre:ident($($a:ident: $t:ty),* $(,)?) = $cuerpo:path) => {
        $(#[$at])*
        $v fn $nombre($($a: $t),*) {
            #[cfg(target_arch = "x86_64")]
            {
                #[target_feature(enable = "avx2")]
                #[allow(clippy::too_many_arguments)]
                fn con($($a: $t),*) {
                    $cuerpo($($a),*)
                }
                if std::arch::is_x86_feature_detected!("avx2") {
                    // SAFETY: se acaba de comprobar
                    return unsafe { con($($a),*) };
                }
            }
            $cuerpo($($a),*)
        }
    };
}
pub(crate) use con_avx2;
