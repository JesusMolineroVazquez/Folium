//! Ficheros con la tabla de referencias mal.
use folium_core::data::abrir;
use folium_core::doc::Doc;
use folium_core::hoja::{Formato, Hoja};

/// Un cuadro rojo del que la tabla dice mal dónde está.
fn con_tabla_mala() -> Vec<u8> {
    let objetos = [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Count 1/Kids[3 0 R]/MediaBox[0 0 10 10]>>",
        "<</Type/Page/Parent 2 0 R/Contents 4 0 R>>",
        "<</Length 24>>stream\n1 0 0 rg 0 0 10 10 re f \nendstream",
    ];
    let mut d = String::from("%PDF-1.4\n");
    let mut sitios = vec![];
    for (i, o) in objetos.iter().enumerate() {
        sitios.push(d.len());
        d += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    sitios[3] = 2;
    let tabla = d.len();
    d += "xref\n0 5\n0000000000 65535 f \n";
    for s in sitios {
        d += &format!("{s:010} 00000 n \n");
    }
    d += &format!("trailer<</Root 1 0 R/Size 5>>\nstartxref\n{tabla}\n%%EOF\n");
    d.into_bytes()
}

/// Buscar lo perdido por todo el fichero tiene un tope, pero cada documento empieza de cero: en un lector que lleva días abierto,
/// el que hace trescientos se tiene que ver igual que el primero.
#[test]
fn el_tope_de_rescates_es_de_cada_documento() {
    let f = std::env::temp_dir().join(format!("folium-rescates-{}.pdf", std::process::id()));
    std::fs::write(&f, con_tabla_mala()).unwrap();
    for i in 0..300 {
        let doc = Doc::open(abrir(&f).unwrap(), b"").unwrap();
        let mut b = [0u8; 3];
        Hoja::new(&doc, 0, None).unwrap().dibuja(&doc, 0.1, 0.1, 0.0, 0.0, 1, 1, &mut b, 3, Formato::Rgb, None);
        assert_eq!(b, [255, 0, 0], "el documento {i}");
    }
    let _ = std::fs::remove_file(&f);
}
