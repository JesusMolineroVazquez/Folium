//! Bordes que coinciden o que van pegados.
mod comun;
use comun::{abre, flujo};
use folium_core::hoja::{Formato, Hoja};

const LADO: usize = 64;

/// Dibuja un contenido en una página de 64 por 64, a un píxel por punto.
fn dibuja(nombre: &str, contenido: &str) -> Vec<[u8; 3]> {
    let doc = abre(
        nombre,
        &[
            "<</Type/Catalog/Pages 2 0 R>>",
            "<</Type/Pages/Count 1/Kids[3 0 R]/MediaBox[0 0 64 64]>>",
            "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</ExtGState<</M<</CA .9>>>>>>>>",
            &flujo("", contenido),
        ],
    );
    let mut b = vec![0u8; LADO * LADO * 3];
    Hoja::new(&doc, 0, None).unwrap().dibuja(&doc, 1.0, 1.0, 0.0, 0.0, LADO, LADO, &mut b, LADO * 3, Formato::Rgb, None);
    b.chunks(3).map(|p| [p[0], p[1], p[2]]).collect()
}
fn cerca(p: [u8; 3], v: u8) -> bool {
    p.iter().all(|x| x.abs_diff(v) <= 2)
}

/// Treinta veces casi el mismo recorte es como una: la diagonal sigue partiendo sus píxeles por la mitad.
#[test]
fn recortes_que_coinciden() {
    let triangulo = |i: i32| format!("0 0 m 64 64 l {} 0 l h W n {} g 0 0 64 64 re f ", 99 - i, (30 - i) as f64 * 0.001);
    let p = dibuja("coinciden", &(1..=30).map(triangulo).collect::<String>());
    for i in 0..LADO {
        // la fila 0 es la de arriba
        let y = LADO - 1 - i;
        assert!(cerca(p[y * LADO + i], 128), "{i}: {:?}", p[y * LADO + i]);
        assert!(i + 1 == LADO || cerca(p[y * LADO + i + 1], 0));
        assert!(i == 0 || p[y * LADO + i - 1] == [255; 3]);
    }
}

/// Lo que se recorta se queda con el último color que tuvo, y lo que se pinta luego en lo que queda sale bien recortado.
#[test]
fn recortes_que_menguan() {
    let mut s = String::from("0 1 0 rg ");
    for i in 0..20 {
        // cada uno, medio punto más bajo, y el último de otro color
        let y = 40.0 - i as f64 * 0.5;
        s += &format!("0 0 m 0 {y} l 64 {y} l 64 0 l 32 -9 l h W n {} 0 0 64 64 re f ", if i == 19 { "1 0 0 rg" } else { "" });
    }
    s += "0 0 1 RG 8 w 32 0 m 32 64 l S";
    let p = dibuja("menguan", &s);
    let en = |x: usize, y: usize| p[(LADO - 1 - y) * LADO + x];
    assert_eq!([en(5, 41), en(5, 35), en(5, 25)], [[255; 3], [0, 255, 0], [255, 0, 0]]);
    assert_eq!([en(32, 41), en(32, 35), en(32, 25)], [[255; 3], [0, 255, 0], [0, 0, 255]]);
    // queda hasta 30,5
    let m = en(5, 30);
    assert!(m[0].abs_diff(128) < 4 && m[1].abs_diff(128) < 4 && m[2] == 0, "{m:?}");
}

/// Muchas tiras pegadas y algo transparentes, todas iguales, son un solo fondo liso.
#[test]
fn tiras_pegadas() {
    let mut s = String::from("/M gs 0 G .8 .6 -.6 .8 0 0 cm ");
    for i in -40..60 {
        let y = i as f64 * 1.5;
        s += &format!("{} w -90 {y} m 190 {y} l S ", if i % 2 == 0 { 1.5 } else { 1.499999 });
    }
    let p = dibuja("tiras", &s);
    let mal = p.iter().filter(|p| !cerca(**p, 26)).count();
    assert_eq!(mal, 0, "{:?}", p.iter().find(|p| !cerca(**p, 26)));
}
