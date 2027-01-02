//! Encender y apagar las capas de un documento.
mod comun;
use comun::{abre, flujo};
use folium_core::capas::{capas, pon_capa};
use folium_core::doc::Doc;
use folium_core::hoja::{Formato, Hoja};

/// Cuatro cuadros de diez puntos, uno por capa, de izquierda a derecha.
fn plano(nombre: &str, d: &str) -> Doc {
    let c: String = (0..4).map(|i| format!("/OC /C{i} BDC {} 0 10 10 re f EMC ", i * 10)).collect();
    let mut v = vec![
        format!("<</Type/Catalog/Pages 2 0 R/OCProperties<</OCGs[5 0 R 6 0 R 7 0 R 8 0 R]/D<<{d}>>>>>>"),
        "<</Type/Pages/Count 1/Kids[3 0 R]>>".into(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 40 10]/Contents 4 0 R/Resources<</Properties<</C0 5 0 R/C1 6 0 R/C2 7 0 R/C3 8 0 R>>>>>>".into(),
        flujo("", &c),
    ];
    v.extend(["Muros", "Cotas", "Luz", "Agua"].map(|n| format!("<</Type/OCG/Name({n})>>")));
    abre(nombre, &v)
}
/// Qué cuadros se ven.
fn ve(d: &Doc) -> Vec<bool> {
    let mut b = vec![0; 40 * 10 * 3];
    Hoja::new(d, 0, None).unwrap().dibuja(d, 1.0, 1.0, 0.0, 0.0, 40, 10, &mut b, 120, Formato::Rgb, None);
    (0..4).map(|i| b[(5 * 40 + i * 10 + 5) * 3] == 0).collect()
}

#[test]
fn lista_de_capas() {
    let d = plano("capas-lista", "/OFF[6 0 R]/Locked[8 0 R]/Order[5 0 R[6 0 R][(Instalaciones)7 0 R 8 0 R]]");
    let v: Vec<_> = capas(&d).into_iter().map(|c| (c.id, c.nombre, c.nivel, c.puesta, c.fija)).collect();
    let es = [(5, "Muros", 0, true, false), (6, "Cotas", 1, false, false), (0, "Instalaciones", 0, true, true), (7, "Luz", 1, true, false), (8, "Agua", 1, true, true)];
    assert_eq!(v, es.map(|c| (c.0, c.1.to_string(), c.2, c.3, c.4)));
    // sin orden, todas
    assert_eq!(capas(&plano("capas-todas", "")).len(), 4);
    assert!(capas(&abre("sin-capas", &["<</Type/Catalog/Pages 2 0 R>>", "<</Type/Pages/Count 1/Kids[3 0 R]>>", "<</Type/Page/Parent 2 0 R>>"])).is_empty());
}
#[test]
fn encender_y_apagar() {
    let d = plano("capas-mano", "/BaseState/OFF/ON[5 0 R 7 0 R 8 0 R]/Locked[8 0 R]/RBGroups[[5 0 R 6 0 R]]");
    assert_eq!(ve(&d), [true, false, true, true]);
    assert!(pon_capa(&d, 7, false));
    assert_eq!(ve(&d), [true, false, false, true]);
    // de estas dos solo se ve una
    assert!(pon_capa(&d, 6, true));
    assert_eq!(ve(&d), [false, true, false, true]);
    // ni las fijas ni lo que no es una capa
    assert!(!pon_capa(&d, 8, false) && !pon_capa(&d, 3, false));
    assert!(pon_capa(&d, 7, true) && !d.sin_guardar());
    assert_eq!(ve(&d), [false, true, true, true]);
}
