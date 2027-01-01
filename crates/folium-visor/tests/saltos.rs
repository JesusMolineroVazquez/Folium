//! El índice, los enlaces, volver atrás y el modo noche, en un documento de cuatro páginas hecho aquí mismo.
use folium_core::hoja::PAPEL_NOCHE;
use folium_core::indice::Destino;
use folium_visor::libro::Libro;
use folium_visor::vista::{Ajuste, Vista};
use std::sync::Arc;
use std::time::Duration;

fn vista() -> Vista {
    // una «foto» de muchos colores en la primera página
    let foto: String = (0..32 * 32).map(|i| format!("{:02x}{:02x}{:02x}", i % 32 * 8, i / 32 * 8, 255 - i % 32 * 8)).collect();
    let s = "q 100 0 0 100 50 50 cm /I Do Q 1 0 0 rg 200 200 50 50 re f";
    let d = format!(
        "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R/Outlines 7 0 R>>endobj\n\
        2 0 obj<</Type/Pages/Count 4/Kids[3 0 R 4 0 R 5 0 R 6 0 R]/MediaBox[0 0 300 300]>>endobj\n\
        3 0 obj<</Type/Page/Parent 2 0 R/Contents 10 0 R/Resources<</XObject<</I 11 0 R>>>>/Annots[<</Subtype/Link/Rect[0 250 300 300]/Dest[6 0 R/XYZ 0 150 0]>>\
        <</Subtype/Link/Rect[10 260 20 270]/A<</S/URI/URI(https://a.es)>>>>]>>endobj\n\
        4 0 obj<</Type/Page/Parent 2 0 R>>endobj\n5 0 obj<</Type/Page/Parent 2 0 R>>endobj\n6 0 obj<</Type/Page/Parent 2 0 R>>endobj\n\
        7 0 obj<</First 8 0 R>>endobj\n8 0 obj<</Title(Uno)/Dest[4 0 R/Fit]/Next 9 0 R>>endobj\n9 0 obj<</Title(Dos)/Dest[5 0 R/XYZ 0 150 0]>>endobj\n\
        10 0 obj<</Length {}>>stream\n{s}\nendstream endobj\n\
        11 0 obj<</Subtype/Image/Width 32/Height 32/BitsPerComponent 8/ColorSpace/DeviceRGB/Filter/ASCIIHexDecode/Length {}>>stream\n{foto}>\nendstream endobj\n\
        trailer<</Root 1 0 R>>\n",
        s.len(),
        foto.len() + 1
    );
    let f = std::env::temp_dir().join(format!("folium-saltos-{}-{:?}.pdf", std::process::id(), std::thread::current().id()));
    std::fs::write(&f, d).unwrap();
    let l = Arc::new(Libro::abrir(&f, "").unwrap());
    let _ = std::fs::remove_file(&f);
    let mut v = Vista::nueva(l, 1.0, 64 << 20, Arc::new(|| {}));
    v.medida(318, 300);
    while v.indice().is_none() {
        std::thread::sleep(Duration::from_millis(1));
    }
    v
}
/// Pinta hasta que esté todo.
fn pinta(v: &mut Vista) -> Vec<u32> {
    let mut b = vec![0; 318 * 300];
    while !v.pinta(&mut b) {
        std::thread::sleep(Duration::from_millis(1));
    }
    b
}

#[test]
fn ir_y_volver() {
    let mut v = vista();
    assert_eq!(v.indice().unwrap().iter().map(|e| &e.titulo[..]).collect::<Vec<_>>(), ["Uno", "Dos"]);
    assert_eq!(v.entrada_actual(), None);
    v.desplaza(0.0, 40.0);
    let antes = v.recorrido().1;
    let Some(Destino::Aqui(s)) = v.indice().unwrap()[1].destino.clone() else { panic!() };
    v.sigue(&s);
    // el sitio queda arriba, con un poco de aire
    assert_eq!(v.recorrido().1, 9.0 + 2.0 * 309.0 + 150.0 - 12.0);
    assert_eq!((v.pagina(), v.entrada_actual()), (2, Some(1)));
    v.salta_a(1);
    assert_eq!((v.pagina(), v.entrada_actual()), (1, Some(0)));
    v.atras();
    assert_eq!(v.pagina(), 2);
    v.atras();
    assert_eq!(v.recorrido().1, antes);
    assert!(!v.hay_atras());
    v.atras();
    v.adelante();
    v.adelante();
    assert_eq!((v.pagina(), v.hay_adelante()), (1, false));
    // un salto nuevo olvida lo deshecho
    v.atras();
    v.salta_a(0);
    assert!(v.hay_atras() && !v.hay_adelante());
    v.ajusta(Ajuste::Pagina);
    v.sigue(&s);
    assert_eq!(v.pagina(), 2);
}

#[test]
fn enlaces() {
    let v = vista();
    // hasta que no se leen no se sabe
    assert_eq!(v.enlace(100.0, 20.0), None);
    v.libro.enlaces(0);
    assert!(matches!(v.enlace(100.0, 20.0), Some(Destino::Aqui(s)) if s.pagina == 3));
    // el pequeño está encima del grande
    assert_eq!(v.enlace(24.0, 44.0), Some(Destino::Fuera("https://a.es".into())));
    assert_eq!(v.enlace(100.0, 200.0), None);
}

#[test]
fn noche_sin_tocar_las_fotos() {
    let mut v = vista();
    let dia = pinta(&mut v);
    v.noche = true;
    let noche = pinta(&mut v);
    let en = |b: &[u32], x: usize, y: usize| b[(y + 9) * 318 + x + 9];
    // el papel se oscurece, el rojo sigue rojo y la foto no cambia
    assert_eq!(en(&noche, 250, 250), 0xFF000000 | PAPEL_NOCHE as u32 * 0x10101);
    let rojo = en(&noche, 225, 75);
    assert!((rojo >> 16 & 255) > (rojo >> 8 & 255) + 100, "{rojo:x}");
    for (x, y) in [(55, 155), (100, 200), (145, 245)] {
        assert_eq!(en(&noche, x, y), en(&dia, x, y));
    }
    v.noche = false;
    assert!(pinta(&mut v) == dia);
}
