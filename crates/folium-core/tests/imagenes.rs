//! Imágenes que dependen de dónde se dibujan, en documentos hechos aquí mismo.
use folium_core::data::abrir;
use folium_core::doc::Doc;
use folium_core::hoja::Hoja;
use folium_core::render::Formato;

/// El color del centro de cada página de un documento con estos objetos (desde el 1).
fn centros(nombre: &str, objetos: &[&str]) -> Vec<[u8; 3]> {
    let mut d = String::from("%PDF-1.4\n");
    for (i, o) in objetos.iter().enumerate() {
        d += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    d += "trailer<</Root 1 0 R>>\n";
    let f = std::env::temp_dir().join(format!("folium-{nombre}-{}.pdf", std::process::id()));
    std::fs::write(&f, d).unwrap();
    let doc = Doc::open(abrir(&f).unwrap(), b"").unwrap();
    let _ = std::fs::remove_file(&f);
    (0..doc.num_paginas())
        .map(|i| {
            let mut b = vec![0u8; 9 * 9 * 3];
            Hoja::new(&doc, i, None).unwrap().dibuja(&doc, 0.9, 0.9, 0.0, 0.0, 9, 9, &mut b, 27, Formato::Rgb, None);
            let p = (4 * 9 + 4) * 3;
            [b[p], b[p + 1], b[p + 2]]
        })
        .collect()
}
fn flujo(dic: &str, s: &str) -> String {
    format!("<<{dic}/Length {}>>stream\n{s}\nendstream", s.len())
}
const ROJO: &str = "/Type/XObject/Subtype/Image/Width 1/Height 1/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/ASCIIHexDecode";

/// La misma imagen en dos páginas, y solo la segunda dice que RGB se lee de otra manera.
#[test]
fn por_defecto_en_una_pagina() {
    let v = centros(
        "defecto",
        &[
            "<</Type/Catalog/Pages 2 0 R>>",
            "<</Type/Pages/Count 2/Kids[3 0 R 4 0 R]/MediaBox[0 0 10 10]>>",
            "<</Type/Page/Parent 2 0 R/Contents 5 0 R/Resources<</XObject<</I 6 0 R>>>>>>",
            "<</Type/Page/Parent 2 0 R/Contents 5 0 R/Resources<</XObject<</I 6 0 R>>/ColorSpace<</DefaultRGB[/DeviceN[/a/b/c]/DeviceRGB 7 0 R]>>>>>>",
            &flujo("", "10 0 0 10 0 0 cm /I Do"),
            &flujo(ROJO, "FF0000>"),
            &flujo("/FunctionType 4/Domain[0 1 0 1 0 1]/Range[0 1 0 1 0 1]", "{3 1 roll}"),
        ],
    );
    assert_eq!(v, [[255, 0, 0], [0, 255, 0]]);
}

/// La máscara blanda de la imagen sustituye a la del estado gráfico, que aquí lo taparía todo.
#[test]
fn manda_la_mascara_de_la_imagen() {
    let gris = "/Type/XObject/Subtype/Image/Width 1/Height 1/BitsPerComponent 8/ColorSpace/DeviceGray/Filter/ASCIIHexDecode";
    let v = centros(
        "mascara",
        &[
            "<</Type/Catalog/Pages 2 0 R>>",
            "<</Type/Pages/Count 1/Kids[3 0 R]/MediaBox[0 0 10 10]>>",
            "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</XObject<</I 5 0 R>>/ExtGState<</M<</SMask<</S/Luminosity/G 7 0 R>>>>>>>>>>",
            &flujo("", "/M gs 10 0 0 10 0 0 cm /I Do"),
            &flujo(&format!("{ROJO}/SMask 6 0 R"), "FF0000>"),
            &flujo(gris, "FF>"),
            &flujo("/Type/XObject/Subtype/Form/BBox[0 0 10 10]/Group<</S/Transparency/CS/DeviceGray>>", "0 g 0 0 10 10 re f"),
        ],
    );
    assert_eq!(v, [[255, 0, 0]]);
}
