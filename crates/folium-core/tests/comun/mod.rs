//! Documentos pequeños hechos a mano.
use folium_core::data::abrir;
use folium_core::doc::Doc;

/// Un documento con estos objetos, desde el 1.
pub fn abre(nombre: &str, objetos: &[&str]) -> Doc {
    let mut d = String::from("%PDF-1.4\n");
    for (i, o) in objetos.iter().enumerate() {
        d += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    d += "trailer<</Root 1 0 R>>\n";
    let f = std::env::temp_dir().join(format!("folium-{nombre}-{}.pdf", std::process::id()));
    std::fs::write(&f, d).unwrap();
    let doc = Doc::open(abrir(&f).unwrap(), b"").unwrap();
    let _ = std::fs::remove_file(&f);
    doc
}
#[allow(dead_code)]
pub fn flujo(dic: &str, s: &str) -> String {
    format!("<<{dic}/Length {}>>stream\n{s}\nendstream", s.len())
}
