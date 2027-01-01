//! Documentos pequeños hechos a mano.
use folium_core::data::abrir;
use folium_core::doc::Doc;

/// Un documento con estos objetos, desde el 1.
pub fn abre<O: AsRef<[u8]>>(nombre: &str, objetos: &[O]) -> Doc {
    let mut d = b"%PDF-1.4\n".to_vec();
    for (i, o) in objetos.iter().enumerate() {
        d.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        d.extend_from_slice(o.as_ref());
        d.extend_from_slice(b"\nendobj\n");
    }
    d.extend_from_slice(b"trailer<</Root 1 0 R>>\n");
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
