//! Los iconos: rayas en un cuadro de 24×24, escritas como en un SVG, y cómo pasarlas a píxeles de cualquier tamaño.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[rustfmt::skip]
pub enum Icono {
    Abajo, Abrir, Acercar, Alejar, Ancho, Area, Arriba, Atras, Buscar, Camara, Capas, Carpeta, Certificado, Compartir, Copiar, Derecha, Deshacer,
    Escala, Firma, Flecha, Girar, GirarAtras, Goma, Guardar, Iman, Imprimir, Indice, Lapiz, Leer, Listo, Luna, Maximizar, Marca, Mas, Medir, Minimizar,
    Nota, NoOjo, Nube, Ojo, Pagina, Paginas, Pantalla, Quitar, Recorrido, Recortar, Recuadro, Rehacer, Resaltar, Restaurar, Rotulador, Sacar,
    Salir, Subrayar, Tachar, Texto, TresPuntos, Ventana, Info, Una,
}
#[rustfmt::skip]
fn rayas(i: Icono) -> &'static str {
    use Icono::*;
    match i {
        Abajo => "M6,9.5L12,15.5L18,9.5",
        Abrir => "M3.5,18.5V6H9.5L11.5,8.5H19V11M3.5,18.5L6.5,11H21.5L18.5,18.5Z",
        Acercar | Mas => "M12,5V19M5,12H19",
        Alejar => "M5,12H19",
        Ancho => "M3.5,5V19M20.5,5V19M6.5,12H17.5M9.5,9L6.5,12L9.5,15M14.5,9L17.5,12L14.5,15",
        Area => "M5,5L19,7L17,19L6,17ZM9,10H9.01M12,13H12.01M14.5,10H14.51",
        Arriba => "M6,14.5L12,8.5L18,14.5",
        Atras => "M19,12H5M11,6L5,12L11,18",
        Buscar => "M10.5,4.5A6,6 0 1 1 10.5,16.5A6,6 0 1 1 10.5,4.5M15,15L20,20",
        Camara => "M4,7H8L9.5,5H14.5L16,7H20V19H4ZM12,10A3,3 0 1 1 12,16A3,3 0 1 1 12,10",
        Capas => "M12,4L21,9L12,14L3,9ZM4.5,13L12,17.2L19.5,13",
        Carpeta => "M3.5,18.5V6H9.5L11.5,8.5H20.5V18.5Z",
        Certificado => "M12,3L19,5.5V11C19,15.5 16,19 12,21C8,19 5,15.5 5,11V5.5ZM9,11.5L11.3,14L15.2,9.5",
        Compartir => "M12,14.5V4M8,7.5L12,3.5L16,7.5M6,11H5V20H19V11H18",
        Copiar => "M8.5,8.5H19.5V19.5H8.5ZM5.5,15.5H4.5V4.5H15.5V5.5",
        Derecha => "M9.5,6L15.5,12L9.5,18",
        Deshacer => "M8.5,5L4.5,9L8.5,13M4.5,9H14A5,5 0 0 1 14,19H9",
        Escala => "M3.5,9H20.5V16H3.5ZM7,9V12M10.3,9V13M13.7,9V12M17,9V13",
        Firma => "M3.5,16.5C6,9 9.5,3.5 11,5.5C12.5,8 7,15.5 8,16.5C9,17.5 11.5,11.5 13,12C14.3,12.5 12.5,16 14,16C15.5,16 16.5,13.5 20.5,14M4,20.5H20",
        Flecha => "M5,19L19,5M10,5H19V14",
        Girar => "M19,12A7,7 0 1 1 16.5,6.6M17,2.8V7H12.8",
        GirarAtras => "M5,12A7,7 0 1 0 7.5,6.6M7,2.8V7H11.2",
        Goma => "M9,19.5L3.5,14L13.5,4L20,10.5L11,19.5ZM8.5,9L15,15.5M11,19.5H20",
        Guardar => "M5,4H16L20,8V20H5ZM8.5,4V9H15V4M8,20V14H17V20",
        Iman => "M5,4V12A7,7 0 0 0 19,12V4H14.5V12A2.5,2.5 0 0 1 9.5,12V4ZM5,8H9.5M14.5,8H19",
        Imprimir => "M7,9V4H17V9M7,17H4V9H20V17H17M7,14H17V20H7Z",
        Indice => "M4,6H4.01M4,12H4.01M4,18H4.01M8.5,6H20M8.5,12H20M8.5,18H20",
        Info => "M12,3.5A8.5,8.5 0 1 1 12,20.5A8.5,8.5 0 1 1 12,3.5M12,11V16.5M12,7.7V7.8",
        Lapiz => "M4,20L5,15.5L16,4.5L19.5,8L8.5,19ZM13.5,7L17,10.5",
        Leer => "M12,6.5C10,5 7,4.5 3.5,5V18C7,17.5 10,18 12,19.5C14,18 17,17.5 20.5,18V5C17,4.5 14,5 12,6.5ZM12,6.5V19.5",
        Listo => "M5,12.5L10,17.5L19.5,7",
        Luna => "M19.5,14.5A8,8 0 1 1 9.5,4.5A6.5,6.5 0 0 0 19.5,14.5Z",
        Maximizar => "M7,7H17V17H7Z",
        Marca => "M7,4H17V20L12,16L7,20Z",
        Medir => "M3,15.5L15.5,3L21,8.5L8.5,21ZM7,11.5L9,13.5M10,8.5L13,11.5M13,5.5L15,7.5",
        Minimizar => "M7,12H17",
        Nota => "M4.5,5H19.5V16H11.5L7.5,19.5V16H4.5ZM8,9H16M8,12H13",
        NoOjo => "M2.5,12C6,6 18,6 21.5,12C18,18 6,18 2.5,12ZM4,20L20,4",
        Nube => "M7,18.5A3.6,3.6 0 0 1 5.5,12A4,4 0 0 1 9,7A4.6,4.6 0 0 1 16.5,8A4,4 0 0 1 19.5,13.5A3.3,3.3 0 0 1 16.5,18.5A3.5,3.5 0 0 1 11.8,18.8A3.6,3.6 0 0 1 7,18.5Z",
        Ojo => "M2.5,12C6,6 18,6 21.5,12C18,18 6,18 2.5,12ZM12,9.5A2.5,2.5 0 1 1 12,14.5A2.5,2.5 0 1 1 12,9.5",
        Pagina => "M6,3.5H18V20.5H6ZM12,6.5V17.5M10,8.5L12,6.5L14,8.5M10,15.5L12,17.5L14,15.5",
        Paginas => "M4,4H10.5V11H4ZM13.5,4H20V11H13.5ZM4,14H10.5V20H4ZM13.5,14H20V20H13.5Z",
        Pantalla => "M4,9V4H9M15,4H20V9M20,15V20H15M9,20H4V15",
        Quitar => "M5,7H19M9.5,7V4.5H14.5V7M7,7L8,20H16L17,7M10.5,11V16M13.5,11V16",
        Recorrido => "M5.5,17.5L9.5,8.5L15,14.5L18.8,6.3M4.5,17.5A1.2,1.2 0 1 1 4.5,19.9A1.2,1.2 0 1 1 4.5,17.5M19.5,4A1.2,1.2 0 1 1 19.5,6.4A1.2,1.2 0 1 1 19.5,4",
        Recortar => "M7,3V17H21M3,7H17V21",
        Recuadro => "M4,6H20V18H4Z",
        Rehacer => "M15.5,5L19.5,9L15.5,13M19.5,9H10A5,5 0 0 0 10,19H15",
        Resaltar => "M7,14.5L12,4L17,14.5M8.7,11H15.3M4,19.5H20",
        Restaurar => "M7,9H15V17H7ZM9.5,9V7H17V14.5H15",
        Rotulador => "M8,12.5L15.5,4.5L19.5,8.5L11.5,16H8ZM8,16L5,19H10M14,20H20",
        Sacar => "M13,5H5V19H13M10,12H20M16.5,8.5L20,12L16.5,15.5",
        Salir => "M7,7L17,17M17,7L7,17",
        Subrayar => "M7,4V11A5,5 0 0 0 17,11V4M5,20H19",
        Tachar => "M17,7C16,4 7,3.5 7,8C7,12 17,11 17,16C17,20.5 7,20 6.5,16.5M3.5,12H20.5",
        Texto => "M5,7V5H19V7M12,5V19M9,19H15",
        TresPuntos => "M12,5.5V5.51M12,12V12.01M12,18.5V18.51",
        Una => "M6,3.5H18V20.5H6ZM9,8H15M9,12H15M9,16H13",
        Ventana => "M4,5H20V19H4ZM4,9H20",
    }
}
/// Lo gordas que van las rayas, en las mismas unidades.
fn grueso(i: Icono) -> f32 {
    match i {
        Icono::TresPuntos => 3.6,
        Icono::Minimizar | Icono::Maximizar | Icono::Restaurar => 1.3,
        _ => 1.9,
    }
}

/// Los tramos rectos de un icono.
fn tramos(d: &str) -> Vec<[f32; 4]> {
    let mut v = vec![];
    let b = d.as_bytes();
    let mut i = 0;
    let (mut p, mut ini) = ((0.0f32, 0.0f32), (0.0f32, 0.0f32));
    let mut que = b'M';
    fn num(b: &[u8], i: &mut usize) -> f32 {
        while *i < b.len() && matches!(b[*i], b' ' | b',') {
            *i += 1;
        }
        let a = *i;
        while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'.' || b[*i] == b'-' && *i == a) {
            *i += 1;
        }
        std::str::from_utf8(&b[a..*i]).ok().and_then(|t| t.parse().ok()).unwrap_or(0.0)
    }
    while i < b.len() {
        if b[i].is_ascii_alphabetic() {
            que = b[i];
            i += 1;
        } else if matches!(b[i], b' ' | b',') {
            i += 1;
            continue;
        }
        let mut hasta = |p: &mut (f32, f32), q: (f32, f32)| {
            v.push([p.0, p.1, q.0, q.1]);
            *p = q;
        };
        match que {
            b'M' => {
                p = (num(b, &mut i), num(b, &mut i));
                ini = p;
            }
            b'L' => {
                let q = (num(b, &mut i), num(b, &mut i));
                hasta(&mut p, q);
            }
            b'H' => {
                let q = (num(b, &mut i), p.1);
                hasta(&mut p, q);
            }
            b'V' => {
                let q = (p.0, num(b, &mut i));
                hasta(&mut p, q);
            }
            b'C' => {
                let n: [f32; 6] = std::array::from_fn(|_| num(b, &mut i));
                let a = p;
                for k in 1..=12 {
                    let t = k as f32 / 12.0;
                    let u = 1.0 - t;
                    let de = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                    hasta(&mut p, (de(a.0, n[0], n[2], n[4]), de(a.1, n[1], n[3], n[5])));
                }
            }
            b'A' => {
                // radio, radio, giro, arco grande, sentido y final: aquí son siempre círculos
                let n: [f32; 7] = std::array::from_fn(|_| num(b, &mut i));
                let (a, z) = (p, (n[5], n[6]));
                let (dx, dy) = ((z.0 - a.0) / 2.0, (z.1 - a.1) / 2.0);
                let medio = (dx * dx + dy * dy).sqrt();
                let r = n[0].max(medio);
                let h = (r * r - medio * medio).max(0.0).sqrt() / medio.max(1e-6) * if (n[3] != 0.0) == (n[4] != 0.0) { -1.0 } else { 1.0 };
                let c = ((a.0 + z.0) / 2.0 - dy * h, (a.1 + z.1) / 2.0 + dx * h);
                let (t0, mut t1) = ((a.1 - c.1).atan2(a.0 - c.0), (z.1 - c.1).atan2(z.0 - c.0));
                let vuelta = std::f32::consts::TAU;
                if n[4] != 0.0 && t1 < t0 {
                    t1 += vuelta;
                } else if n[4] == 0.0 && t1 > t0 {
                    t1 -= vuelta;
                }
                for k in 1..=16 {
                    let t = t0 + (t1 - t0) * k as f32 / 16.0;
                    hasta(&mut p, (c.0 + r * t.cos(), c.1 + r * t.sin()));
                }
            }
            b'Z' => hasta(&mut p, ini),
            _ => i += 1,
        }
    }
    v
}

/// Cuánto tapa el icono cada píxel, de 0 a 255, en un cuadrado de `lado`.
pub fn mascara(i: Icono, lado: usize) -> Vec<u8> {
    let (v, k) = (tramos(rayas(i)), lado as f32 / 24.0);
    let medio = (grueso(i) * k / 2.0).max(0.55);
    let mut m = vec![0u8; lado * lado];
    for (y, fila) in m.chunks_exact_mut(lado.max(1)).enumerate() {
        for (x, c) in fila.iter_mut().enumerate() {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let d = v.iter().map(|t| {
                let (ax, ay, bx, by) = (t[0] * k, t[1] * k, t[2] * k, t[3] * k);
                let (dx, dy) = (bx - ax, by - ay);
                let s = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
                (px - ax - s * dx).powi(2) + (py - ay - s * dy).powi(2)
            });
            let d = d.fold(f32::MAX, f32::min).sqrt();
            *c = ((medio + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    m
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn caben_en_su_cuadro() {
        for i in [Icono::Nube, Icono::Goma, Icono::Firma, Icono::Girar, Icono::GirarAtras, Icono::Info, Icono::Luna, Icono::Buscar, Icono::Ojo] {
            let t = tramos(rayas(i));
            assert!(t.iter().flatten().all(|v| (1.5..=22.5).contains(v)), "{i:?} se sale");
        }
    }
    #[test]
    fn se_ven() {
        // una raya a lo ancho tapa su renglón y nada más
        let m = mascara(Icono::Alejar, 24);
        assert!(m[12 * 24 + 12] > 200);
        assert_eq!(m[4 * 24 + 12], 0);
        // un círculo es redondo: la esquina del cuadro queda libre
        let m = mascara(Icono::Info, 48);
        assert_eq!(m[0], 0);
        assert!(m[7 * 48 + 24] > 200);
    }
}
