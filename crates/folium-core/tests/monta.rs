//! Hacer un documento con páginas de otros y con fotos.
mod comun;
use comun::{abre, flujo};
use folium_core::capas::capas;
use folium_core::data::abrir;
use folium_core::doc::Doc;
use folium_core::formulario::campos;
use folium_core::hoja::{medidas, Formato, Hoja};
use folium_core::indice::{enlaces, indice, Destino};
use folium_core::monta::{monta, Foto, Pieza};
use std::sync::atomic::{AtomicUsize, Ordering};

fn hecho(v: &[Pieza]) -> (Vec<u8>, Doc) {
    static VEZ: AtomicUsize = AtomicUsize::new(0);
    let mut b = vec![];
    monta(v, &mut b, &|_| true).unwrap();
    let f = std::env::temp_dir().join(format!("folium-monta-{}-{}.pdf", std::process::id(), VEZ.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&f, &b).unwrap();
    let d = Doc::open(abrir(&f).unwrap(), b"").unwrap();
    let _ = std::fs::remove_file(&f);
    (b, d)
}
fn pagina(doc: &Doc, pagina: usize) -> Pieza<'_> {
    Pieza::Pagina { doc, pagina, giro: 0 }
}
/// El color del punto (x, y) de una página, desde arriba.
fn en(d: &Doc, i: usize, x: usize, y: usize) -> [u8; 3] {
    let (w, h) = medidas(d, i).map(|m| (m.0 as usize, m.1 as usize)).unwrap();
    let mut b = vec![0; w * h * 3];
    Hoja::new(d, i, None).unwrap().dibuja(d, 1.0, 1.0, 0.0, 0.0, w, h, &mut b, w * 3, Formato::Rgb, None);
    b.as_chunks::<3>().0[y * w + x]
}
/// Tres páginas de 100 por 50, roja, verde y azul, con lo que heredan de la raíz, un índice, enlaces, un campo por página y un secreto.
fn tres(nombre: &str) -> Doc {
    let pag = |i: usize, mas: &str| format!("<</Type/Page/Parent 2 0 R/Contents {} 0 R/Annots[{} 0 R {mas}]>>", i + 5, i + 20);
    let campo = |i: usize| format!("<</Type/Annot/Subtype/Widget/Parent 23 0 R/Rect[10 10 40 20]/P {} 0 R/AP<</N 24 0 R>>>>", i + 2);
    let mut v: Vec<String> = vec![
        "<</Type/Catalog/Pages 2 0 R/Outlines 9 0 R/Names<</Dests<</Names[(dos)[4 0 R/XYZ 0 25 0]]>>>>/AcroForm<</Fields[23 0 R]/DA(/Helv 0 Tf 0 g)>>>>".into(),
        "<</Type/Pages/Count 3/Kids[3 0 R 4 0 R 5 0 R]/MediaBox[0 0 100 50]/Resources<</Properties<</C 25 0 R>>>>>>".into(),
        pag(1, "<</Type/Annot/Subtype/Link/Rect[0 0 9 9]/Dest(dos)>> <</Type/Annot/Subtype/Link/Rect[20 0 29 9]/A<</S/GoTo/D[5 0 R/Fit]>>>>"),
        pag(2, ""),
        pag(3, ""),
        flujo("", "1 0 0 rg 0 0 100 50 re f"),
        flujo("", "0 1 0 rg 0 0 100 50 re f"),
        flujo("/Secreto(nadie)", "0 0 1 rg 0 0 100 50 re f"),
        "<</First 10 0 R/Last 13 0 R>>".into(),
        "<</Title(Parte)/Next 13 0 R/First 11 0 R/Last 12 0 R/Count 2>>".into(),
        "<</Title(Dos)/Dest(dos)/Next 12 0 R>>".into(),
        "<</Title(Tres)/Dest[5 0 R/Fit]>>".into(),
        "<</Title(Uno)/Dest[3 0 R/Fit]>>".into(),
    ];
    v.extend((14..21).map(|_| "null".to_string()));
    v.extend((1..3).map(campo));
    v.push("<</FT/Tx/T(nombre)/V(Ana)/Kids[21 0 R 22 0 R]>>".into());
    v.push(flujo("/Type/XObject/Subtype/Form/BBox[0 0 30 10]", ""));
    v.push("<</Type/OCG/Name(Capa)>>".into());
    abre(nombre, &v)
}
const ROJO: [u8; 3] = [255, 0, 0];
const VERDE: [u8; 3] = [0, 255, 0];
const AZUL: [u8; 3] = [0, 0, 255];

#[test]
fn ordenar_y_quitar() {
    let d = tres("monta-orden");
    let (b, n) = hecho(&[pagina(&d, 1), pagina(&d, 0)]);
    assert_eq!((n.num_paginas(), medidas(&n, 0)), (2, Some((100.0, 50.0))));
    assert_eq!((en(&n, 0, 50, 10), en(&n, 1, 50, 10)), (VERDE, ROJO));
    // el índice sigue yendo a las que van, y de la otra no queda nada
    let i: Vec<_> = indice(&n).into_iter().map(|e| (e.titulo, e.nivel, match e.destino { Some(Destino::Aqui(s)) => Some((s.pagina, s.y)), _ => None })).collect();
    assert_eq!(i, [("Parte".to_string(), 0, None), ("Dos".into(), 1, Some((0, Some(25.0)))), ("Uno".into(), 0, Some((1, None)))]);
    let e = enlaces(&n, 1);
    assert!(matches!(&e[..], [e] if matches!(e.destino, Destino::Aqui(s) if s.pagina == 0 && s.y == Some(25.0))), "{e:?}");
    assert!(!b.windows(8).any(|w| w.starts_with(b"nadie") || w == b"0 0 1 rg"));
    // el campo sale en las dos y es el mismo
    let (a, c) = (campos(&n, 0), campos(&n, 1));
    assert_eq!((&a[0].valor[..], &c[0].valor[..]), ("Ana", "Ana"));
    // nada que hacer, o a medias
    assert!(monta(&[], &mut vec![], &|_| true).is_err());
    assert!(monta(&[pagina(&d, 0), pagina(&d, 1)], &mut vec![], &|i| i == 0).is_err());
    assert!(monta(&[pagina(&d, 7)], &mut vec![], &|_| true).is_err());
}
#[test]
fn unir_y_girar() {
    let (a, b) = (tres("monta-a"), tres("monta-b"));
    let (_, n) = hecho(&[pagina(&a, 0), Pieza::Pagina { doc: &b, pagina: 2, giro: 1 }, pagina(&b, 0), pagina(&a, 0)]);
    assert_eq!((n.num_paginas(), medidas(&n, 1)), (4, Some((50.0, 100.0))));
    assert_eq!([0, 1, 2, 3].map(|i| en(&n, i, 30, 20)), [ROJO, AZUL, ROJO, ROJO]);
    // dos que se llamaban igual siguen siendo dos
    folium_core::formulario::rellena(&n, campos(&n, 0)[0].id, &folium_core::formulario::Valor::Texto("Eva")).unwrap();
    assert_eq!([0, 2, 3].map(|i| campos(&n, i)[0].valor.clone()), ["Eva", "Ana", "Ana"]);
    assert_eq!(indice(&n).len(), 4);
}
#[test]
fn con_sus_capas() {
    let c = |nombre: &str, off: &str| {
        abre(nombre, &[
            format!("<</Type/Catalog/Pages 2 0 R/OCProperties<</OCGs[5 0 R 6 0 R]/D<</OFF[{off}]/Order[(Todas)5 0 R 6 0 R]/Locked[6 0 R]>>>>>>"),
            "<</Type/Pages/Count 1/Kids[3 0 R]>>".into(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 40 10]/Contents 4 0 R/Resources<</Properties<</C 5 0 R>>>>>>".into(),
            flujo("", "/OC /C BDC 0 0 40 10 re f EMC"),
            "<</Type/OCG/Name(Usada)>>".into(),
            "<</Type/OCG/Name(Otra)>>".into(),
        ])
    };
    let (a, b) = (c("monta-capa-a", "5 0 R"), c("monta-capa-b", ""));
    let (_, n) = hecho(&[pagina(&a, 0), pagina(&b, 0)]);
    assert_eq!((en(&n, 0, 20, 5), en(&n, 1, 20, 5)), ([255; 3], [0; 3]));
    let v: Vec<_> = capas(&n).into_iter().map(|c| (c.nombre, c.nivel, c.puesta)).collect();
    assert_eq!(v, [("Todas", 0, true), ("Usada", 1, false), ("Todas", 0, true), ("Usada", 1, true)].map(|c| (c.0.to_string(), c.1, c.2)));
}

/// 16 por 8 en gris: la mitad izquierda, negra.
fn jpeg(postura: u8) -> Vec<u8> {
    const J: &str = "ffdb0043001b12141714111b1716171e1c1b2028422b28252528513a3d3042605565645f555d5b6a7899816a7190735b5d85b586909ea3abadab6780bcc9baa6c799a8aba4ffc0000b080008001001011100ffc4001500010100000000000000000000000000000607ffc40014100100000000000000000000000000000000ffda0008010100003f0032a63fffd9";
    let exif = [&b"Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0"[..], &[postura, 0, 0, 0, 0, 0, 0]].concat();
    let mut v = vec![0xFF, 0xD8, 0xFF, 0xE1, 0, exif.len() as u8 + 2];
    v.extend(exif);
    v.extend((0..J.len() / 2).map(|i| u8::from_str_radix(&J[2 * i..2 * i + 2], 16).unwrap()));
    v
}
#[test]
fn fotos() {
    assert!(Foto::de_jpeg(b"\x89PNG".to_vec()).is_none() && Foto::de_jpeg(vec![0xFF, 0xD8, 0xFF]).is_none());
    // dónde queda lo que en los datos está a la izquierda: izquierda, derecha, arriba o abajo
    for (postura, negro) in [(1, 'i'), (2, 'd'), (3, 'd'), (4, 'i'), (5, 'a'), (6, 'a'), (7, 'b'), (8, 'b')] {
        let f = Foto::de_jpeg(jpeg(postura)).unwrap();
        let (_, n) = hecho(&[Pieza::Foto { foto: &f, giro: 0 }]);
        let (w, h) = medidas(&n, 0).unwrap();
        let tumbada = matches!(negro, 'i' | 'd');
        assert_eq!((w > h, f.medidas()), (tumbada, if tumbada { (16, 8) } else { (8, 16) }), "{postura}");
        // cabe en un folio, y justo por un lado
        assert!(w.max(h) <= 841.9 && w.min(h) <= 595.3 && (w.max(h) > 841.0 || w.min(h) > 595.0), "{postura}: {w} {h}");
        let (x, y) = (w as usize, h as usize);
        let osc = |x, y| en(&n, 0, x, y)[0] < 128;
        let es = if tumbada { [('i', osc(x / 4, y / 2)), ('d', osc(3 * x / 4, y / 2))] } else { [('a', osc(x / 2, y / 4)), ('b', osc(x / 2, 3 * y / 4))] };
        assert!(es.iter().all(|e| e.1 == (e.0 == negro)), "{postura}: {es:?}");
    }
    let f = Foto::de_jpeg(jpeg(1)).unwrap();
    let d = tres("monta-foto");
    let (_, n) = hecho(&[pagina(&d, 1), Pieza::Foto { foto: &f, giro: 3 }]);
    assert!(medidas(&n, 1).is_some_and(|m| m.0 < m.1) && en(&n, 0, 50, 10) == VERDE);
}
