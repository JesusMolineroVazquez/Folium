//! Seleccionar y buscar en un documento de tres páginas hecho aquí mismo.
use folium_visor::busca::Busqueda;
use folium_visor::libro::Libro;
use folium_visor::vista::Vista;
use std::sync::Arc;
use std::time::Duration;

fn libro() -> Arc<Libro> {
    let mut d = String::from("%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Count 3/Kids[3 0 R 4 0 R 5 0 R]/MediaBox[0 0 300 300]/Resources<</Font<</F 9 0 R>>>>>>endobj\n");
    let t = ["(Una casa azul) Tj 0 -20 Td (y otra casa) Tj", "(Nada por aqu\\355) Tj", "(La \\372ltima Casa) Tj"];
    for (i, t) in t.iter().enumerate() {
        let s = format!("BT /F 12 Tf 20 250 Td {t} ET");
        d += &format!("{} 0 obj<</Type/Page/Parent 2 0 R/Contents {} 0 R>>endobj\n{} 0 obj<</Length {}>>stream\n{s}\nendstream endobj\n", i + 3, i + 6, i + 6, s.len());
    }
    d += "9 0 obj<</Type/Font/Subtype/Type1/BaseFont/Courier/Encoding/WinAnsiEncoding>>endobj\ntrailer<</Root 1 0 R>>\n";
    let f = std::env::temp_dir().join(format!("folium-letras-{}-{:?}.pdf", std::process::id(), std::thread::current().id()));
    std::fs::write(&f, d).unwrap();
    let l = Libro::abrir(&f, "").unwrap();
    let _ = std::fs::remove_file(&f);
    Arc::new(l)
}

#[test]
fn escrito() {
    let l = libro();
    assert_eq!(l.escrito((2, 9), (0, 9), 1 << 20, || true), "azul\ny otra casa\nNada por aquí\nLa última");
    assert_eq!(l.escrito((0, 0), (9, usize::MAX), 1 << 20, || true).lines().count(), 4);
}

#[test]
fn busqueda() {
    let b = Busqueda::nueva(libro(), "CASA", 1, Arc::new(|| {}));
    while !b.marcha().fin {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!((b.marcha().total, b.marcha().miradas), (3, 3));
    // desde la segunda página, la primera que hay es la de la tercera
    let p = b.primera().unwrap();
    assert_eq!((p, b.numero(p)), ((2, 0), 3));
    assert_eq!(b.otra(p, true), Some((0, 0)));
    assert_eq!(b.otra((0, 0), true), Some((0, 1)));
    assert_eq!(b.otra((0, 0), false), Some((2, 0)));
    // y la lista, con lo que hay alrededor
    let v = b.lista();
    assert_eq!(v.iter().map(|v| v.0).collect::<Vec<_>>(), [(0, 0), (0, 1), (2, 0)]);
    assert_eq!(v[0].1, ["Una ", "casa", " azul y otra casa"]);
    assert_eq!(v[1].1, ["Una casa azul y otra ", "casa", ""]);
}

#[test]
fn raton() {
    let l = libro();
    let mut v = Vista::nueva(l.clone(), 1.0, 1 << 20, Arc::new(|| {}));
    v.medida(324, 400);
    v.amplia(1.0, 0.0, 0.0);
    l.texto(0);
    let (_, x, y, ..) = v.visibles()[0];
    // la «c» de «casa», que está en la quinta letra: 20 + 4 × 7,2
    let p = |k: f64, linea: f64| (x as f64 + (20.0 + 7.2 * k) * v.escala(), y as f64 + (47.0 + 20.0 * linea) * v.escala());
    let ((ax, ay), (bx, by), (fx, fy)) = (p(4.4, 0.0), p(1.1, 1.0), p(36.0, 5.0));
    assert!(v.hay_letra(ax, ay) && !v.hay_letra(fx, fy));
    v.coge(ax, ay);
    v.estira_hasta(bx, by);
    let (a, b) = v.seleccion().unwrap();
    assert_eq!(l.escrito(a, b, 1 << 20, || true), "casa azul\ny");
    assert!(v.coge_mas(ax, ay, false));
    let (a, b) = v.seleccion().unwrap();
    assert_eq!(l.escrito(a, b, 1 << 20, || true), "casa");
    // de palabra en palabra hacia atrás, la primera no se suelta
    let (cx, cy) = (x as f64 + 21.0 * v.escala(), ay);
    v.estira_hasta(cx, cy);
    let (a, b) = v.seleccion().unwrap();
    assert_eq!(l.escrito(a, b, 1 << 20, || true), "Una casa");
    let mut m = vec![0u32; 324 * 400];
    v.pinta(&mut m);
    assert!(m.iter().any(|p| *p == 0xFF9EC7FF));
}
