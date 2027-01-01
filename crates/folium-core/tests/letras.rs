//! Letras que el documento nombra sin llevar la fuente.
mod comun;
use comun::{abre, flujo};
use folium_core::hoja::{Formato, Hoja};

const LADO: usize = 64;

/// Lo oscura que queda cada columna de una página de 64 por 64 con ese texto, en una fuente sin incrustar.
fn columnas(nombre: &str, fuente: &str, contenido: &str) -> Vec<usize> {
    let doc = abre(
        nombre,
        &[
            "<</Type/Catalog/Pages 2 0 R>>",
            "<</Type/Pages/Count 1/Kids[3 0 R]/MediaBox[0 0 64 64]>>",
            "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>>>",
            &flujo("", contenido),
            &format!("<</Type/Font/Subtype/Type1{fuente}>>"),
        ],
    );
    let mut b = vec![0u8; LADO * LADO * 3];
    Hoja::new(&doc, 0, None).unwrap().dibuja(&doc, 1.0, 1.0, 0.0, 0.0, LADO, LADO, &mut b, LADO * 3, Formato::Rgb, None);
    (0..LADO).map(|x| (0..LADO).map(|y| 255 - b[3 * (y * LADO + x)] as usize).sum()).collect()
}
fn tinta(c: &[usize]) -> usize {
    c.iter().sum()
}

/// Quien quita el espacio de la codificación no quiere las palabras pegadas.
#[test]
fn espacio_sin_nombre() {
    let c = columnas("espacio", "/BaseFont/Times-Roman/Encoding<</Differences[32/.notdef]>>", "BT /F 40 Tf 2 20 Td (I I) Tj ET");
    // la I mide 333 y el espacio, 250
    assert!(tinta(&c[4..14]) > 0 && tinta(&c[16..25]) == 0 && tinta(&c[27..37]) > 0, "{c:?}");
}
/// A las de la norma les faltan letras, que salen de otra fuente.
#[test]
fn letras_que_no_tiene_times() {
    for n in ["Times-Roman", "Helvetica-Bold", "Courier"] {
        let f = format!("/BaseFont/{n}/Encoding<</Differences[65/Abreve/A]>>");
        let (con, sin) = (columnas("breve", &f, "BT /F 40 Tf 2 20 Td (A) Tj ET"), columnas("breve", &f, "BT /F 40 Tf 2 20 Td (B) Tj ET"));
        assert!(tinta(&con) > tinta(&sin) && tinta(&sin) > 0, "{n}");
    }
}
/// Una letra pintada muchas veces encima de sí misma acaba igual que pintada muchísimas.
#[test]
fn letras_en_el_mismo_sitio() {
    let c = |n: usize| columnas("sitio", "/BaseFont/Courier", &format!("BT /F 50 Tf -30 Tc 10 20 Td ({}) Tj ET", "a".repeat(n)));
    let (a, b) = (c(20_000), c(60_000));
    assert!(a == b && tinta(&a) > 0);
}
