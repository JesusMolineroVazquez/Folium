//! Girar, recortar los márgenes, de dos en dos y de una en una, en un documento de cinco páginas hecho aquí mismo.
use folium_core::indice::Destino;
use folium_visor::libro::Libro;
use folium_visor::plano::Reparto;
use folium_visor::vista::{Ajuste, Vista};
use std::sync::Arc;
use std::time::Duration;

const W: usize = 318;
const H: usize = 418;

/// Páginas de 300×400 con un recuadro rojo arriba a la izquierda y otro azul abajo a la derecha, y la cuarta con algo en el margen.
fn vista() -> Vista {
    let mut d = String::from("%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Count 5/Kids[3 0 R 4 0 R 5 0 R 6 0 R 7 0 R]/MediaBox[0 0 300 400]>>endobj\n");
    for i in 0..5 {
        let s = format!("1 0 0 rg 50 300 100 50 re f 0 0 1 rg 150 50 100 50 re f{}", if i == 3 { " 0 g 5 200 20 20 re f" } else { "" });
        d += &format!("{} 0 obj<</Type/Page/Parent 2 0 R/Contents {} 0 R/Annots[<</Subtype/Link/Rect[50 300 150 350]/Dest[7 0 R/XYZ 50 100 0]>>]>>endobj\n{} 0 obj<</Length {}>>stream\n{s}\nendstream endobj\n", i + 3, i + 8, i + 8, s.len());
    }
    d += "trailer<</Root 1 0 R>>\n";
    let f = std::env::temp_dir().join(format!("folium-formas-{}-{:?}.pdf", std::process::id(), std::thread::current().id()));
    std::fs::write(&f, d).unwrap();
    let l = Arc::new(Libro::abrir(&f, "").unwrap());
    let _ = std::fs::remove_file(&f);
    let mut v = Vista::nueva(l, 1.0, 64 << 20, Arc::new(|| {}));
    v.medida(W, H);
    v
}
fn pinta(v: &mut Vista) -> Vec<u32> {
    let mut b = vec![0; W * H];
    while !v.pinta(&mut b) {
        std::thread::sleep(Duration::from_millis(1));
    }
    b
}
/// Espera a que se sepa por dónde se recortan las que se ven, y las de al lado.
fn recorta(v: &mut Vista) {
    v.pon_recorte(true);
    for _ in 0..300 {
        pinta(v);
        std::thread::sleep(Duration::from_millis(2));
    }
}
const ROJO: u32 = 0xFFFF0000;
const AZUL: u32 = 0xFF0000FF;

#[test]
fn girar() {
    let mut v = vista();
    let b = pinta(&mut v);
    assert_eq!((b[(9 + 75) * W + 9 + 100], b[(9 + 325) * W + 9 + 200]), (ROJO, AZUL));
    v.libro.enlaces(0);
    assert!(v.enlace(9.0 + 100.0, 9.0 + 75.0).is_some());
    v.gira(1);
    // tumbada a la derecha: lo de arriba a la izquierda pasa a estar arriba a la derecha
    let b = pinta(&mut v);
    let e = v.escala();
    assert!((e - W as f64 / 418.0).abs() < 1e-9);
    let (_, x, y, w, h) = v.visibles()[0];
    assert_eq!((w, h), ((400.0 * e).round() as usize, (300.0 * e).round() as usize));
    let en = |px: f64, py: f64| ((x as f64 + px * e) as usize, (y as f64 + py * e) as usize);
    let (r, a) = (en(400.0 - 75.0, 100.0), en(400.0 - 325.0, 200.0));
    assert_eq!((b[r.1 * W + r.0], b[a.1 * W + a.0]), (ROJO, AZUL));
    assert!(v.enlace(r.0 as f64, r.1 as f64).is_some() && v.enlace(a.0 as f64, a.1 as f64).is_none());
    v.gira(0);
    assert!(pinta(&mut v) == pinta(&mut vista()));
}

#[test]
fn margenes() {
    let mut v = vista();
    v.ve_a_punto(2, 0.5);
    let antes = v.marca();
    recorta(&mut v);
    // lo escrito va de 50 a 250 y de 50 a 350, y alrededor queda un poco de aire
    let (_, _, _, w, h) = v.visibles()[0];
    let e = v.escala();
    assert!((w as f64 / e - 212.0).abs() < 4.0 && (h as f64 / e - 312.0).abs() < 4.0, "{w} {h} {e}");
    // y se sigue donde se estaba
    let m = v.marca();
    assert!(m.0 == 2 && (m.1 - antes.1).abs() < 0.01, "{m:?}");
    v.ve_a_punto(2, 0.5);
    assert!((v.marca().1 - 0.5).abs() < 0.01);
    // la cuarta conserva lo que tiene en el margen, y llega justo hasta ahí
    v.ve_a(3);
    let w = v.visibles().iter().find(|q| q.0 == 3).unwrap().3;
    assert!((w as f64 / v.escala() - 257.0).abs() < 4.0, "{}", w as f64 / v.escala());
    // los enlaces siguen en su sitio
    v.ve_a(2);
    v.libro.enlaces(2);
    let (_, x, y, ..) = *v.visibles().iter().find(|q| q.0 == 2).unwrap();
    let Some(Destino::Aqui(s)) = v.enlace(x as f64 + 20.0 * v.escala(), y as f64 + 20.0 * v.escala()) else { panic!() };
    v.sigue(&s);
    assert_eq!(v.pagina(), 4);
    v.atras();
    assert_eq!(v.pagina(), 2);
    v.pon_recorte(false);
    assert_eq!((v.pagina(), v.escala()), (2, 1.0));
}

#[test]
fn de_dos_en_dos() {
    let mut v = vista();
    v.reparte(Reparto { doble: true, portada: true });
    v.ajusta(Ajuste::Pagina);
    v.ve_a(0);
    assert_eq!(v.juntas(), 0..1);
    assert!(v.pasa(true));
    assert_eq!((v.pagina(), v.juntas()), (1, 1..3));
    let q = v.visibles();
    assert!(q[0].0 == 1 && q[1].0 == 2 && q[0].2 == q[1].2 && q[0].1 + q[0].3 as i64 <= q[1].1);
    let b = pinta(&mut v);
    // en las dos se ve su recuadro rojo
    for c in &q[..2] {
        assert_eq!(b[(c.2 as usize + c.4 * 75 / 400) * W + c.1 as usize + c.3 / 3], ROJO);
    }
    v.libro.enlaces(2);
    assert!(v.enlace((q[1].1 + q[1].3 as i64 / 3) as f64, (q[1].2 as usize + q[1].4 * 75 / 400) as f64).is_some());
}

#[test]
fn de_una_en_una() {
    let mut v = vista();
    v.medida(W, 600);
    v.ve_a(1);
    v.pon_de_una(true);
    // centrada y sola, aunque quepa parte de otra
    let q = v.visibles();
    assert_eq!((q.len(), q[0].0, q[0].2), (1, 1, 100));
    assert!(v.al_borde(true) && v.al_borde(false));
    v.desplaza(0.0, 5000.0);
    assert_eq!(v.pagina(), 1);
    assert!(v.pasa(true));
    assert_eq!((v.pagina(), v.barra()), (2, (2.0, 1.0, 5.0)));
    // ampliada se puede recorrer, pero no salirse
    v.amplia(3.0, 0.0, 0.0);
    assert!(!v.al_borde(true));
    v.al_final();
    assert!(v.al_borde(true) && !v.al_borde(false) && v.pagina() == 2);
    v.a_barra(4.0);
    assert_eq!(v.pagina(), 4);
    assert!(!v.pasa(true) && v.pagina() == 4);
    assert!(v.pasa(false));
    v.pon_de_una(false);
    assert_eq!(v.pagina(), 3);
}

#[test]
fn en_pequeno() {
    let mut v = vista();
    v.gira(1);
    pinta(&mut v);
    let hechas = loop {
        let m = v.miniaturas(1..4, 80, 80);
        if m.iter().all(|m| m.2.is_some()) {
            break m;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    let (i, t, p) = &hechas[0];
    assert_eq!((*i, *t), (1, (80, 60)));
    let p = p.as_ref().unwrap();
    // rojo arriba a la derecha
    assert_eq!(p.px[(20 * p.w + 65) * 4..][..4], [0, 0, 255, 255]);
}

/// Lo ampliado vuelve al mismo tamaño y al mismo sitio, también con la ventana de otra medida.
#[test]
fn volver_ampliado() {
    let mut v = vista();
    assert!(v.zoom().is_none());
    v.ve_a_punto(3, 0.3);
    v.amplia(5.0, 300.0, 200.0);
    let (m, z) = (v.marca(), v.zoom());
    let b = pinta(&mut v);
    let mut o = vista();
    o.vuelve_a(m.0, m.1, z);
    assert_eq!((o.marca(), o.recorrido()), (v.marca(), v.recorrido()));
    assert!(pinta(&mut o) == b);
    let mut o = vista();
    o.medida(W * 2, H);
    o.vuelve_a(m.0, m.1, z);
    assert!((o.escala() - v.escala()).abs() < 1e-9 && o.marca().0 == m.0);
    assert!((o.recorrido().0 + W as f64 - (v.recorrido().0 + W as f64 / 2.0)).abs() < 1.0);
    // ajustada, como siempre
    let mut o = vista();
    o.vuelve_a(2, 0.5, None);
    assert!(o.zoom().is_none() && o.marca().0 == 2);
}
