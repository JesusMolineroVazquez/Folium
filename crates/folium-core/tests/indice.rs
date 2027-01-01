//! El índice y los enlaces de un documento hecho aquí mismo.
mod comun;
use comun::abre;
use folium_core::indice::{enlaces, indice, Destino, Sitio};

fn aqui(pagina: usize, x: Option<f32>, y: Option<f32>) -> Option<Destino> {
    Some(Destino::Aqui(Sitio { pagina, x, y }))
}

#[test]
fn indice_de_varios_niveles() {
    let d = abre(
        "indice",
        &[
            "<</Type/Catalog/Pages 2 0 R/Outlines 5 0 R/Dests<</viejo[4 0 R/FitH 150]>>/Names<</Dests<</Kids[11 0 R 11 0 R]>>>>>>",
            "<</Type/Pages/Count 2/Kids[3 0 R 4 0 R]/MediaBox[0 0 100 200]>>",
            "<</Type/Page/Parent 2 0 R>>",
            "<</Type/Page/Parent 2 0 R/Rotate 90>>",
            "<</First 6 0 R/Last 8 0 R>>",
            // un capítulo abierto, con uno dentro
            "<</Title(Uno)/Dest[3 0 R/XYZ null 180 null]/First 7 0 R/Count 1/Next 8 0 R>>",
            "<</Title<FEFF00C1>/A<</S/GoTo/D(nuevo)>>>>",
            "<</Title(Dos)/Dest/viejo/Next 9 0 R>>",
            // el siguiente vuelve al primero: no debe dar vueltas
            "<</Title(Web)/A<</S/URI/URI(https://a.es)>>/Next 10 0 R>>",
            "<</Title(Malo)/A<</S/Launch/F(calc.exe)>>/Next 6 0 R>>",
            "<</Names[(nuevo)<</D[1/Fit]>>]>>",
        ],
    );
    let v = indice(&d);
    let t: Vec<_> = v.iter().map(|e| (e.titulo.as_str(), e.nivel, e.abierta)).collect();
    assert_eq!(t, [("Uno", 0, true), ("Á", 1, false), ("Dos", 0, false), ("Web", 0, false), ("Malo", 0, false)]);
    assert_eq!(v[0].destino, aqui(0, None, Some(20.0)));
    assert_eq!(v[1].destino, aqui(1, None, None));
    // en la página tumbada, lo que era la altura es el ancho
    assert_eq!(v[2].destino, aqui(1, Some(150.0), None));
    assert_eq!(v[3].destino, Some(Destino::Fuera("https://a.es".into())));
    assert_eq!(v[4].destino, None);
}

#[test]
fn enlaces_de_una_pagina() {
    let d = abre(
        "enlaces",
        &[
            "<</Type/Catalog/Pages 2 0 R>>",
            "<</Type/Pages/Count 2/Kids[3 0 R 4 0 R]/MediaBox[0 0 100 200]>>",
            "<</Type/Page/Parent 2 0 R/UserUnit 2/Annots[5 0 R 6 0 R 7 0 R 8 0 R 9 0 R]>>",
            "<</Type/Page/Parent 2 0 R>>",
            "<</Subtype/Link/Rect[10 180 30 190]/Dest[4 0 R/XYZ 5 50 0]>>",
            "<</Subtype/Link/Rect[90 0 500 10]/A<</S/Named/N/NextPage>>>>",
            // escondido, a ninguna parte y sin ser enlace
            "<</Subtype/Link/F 2/Rect[0 0 9 9]/Dest[4 0 R/Fit]>>",
            "<</Subtype/Link/Rect[0 0 9 9]/Dest(nadie)>>",
            "<</Subtype/Text/Rect[0 0 9 9]/Dest[4 0 R/Fit]>>",
        ],
    );
    let v = enlaces(&d, 0);
    assert_eq!(v.len(), 2);
    assert_eq!((v[0].caja, Some(v[0].destino.clone())), ([20.0, 20.0, 60.0, 40.0], aqui(1, Some(5.0), Some(150.0))));
    assert_eq!((v[1].caja, Some(v[1].destino.clone())), ([180.0, 380.0, 200.0, 400.0], aqui(1, None, None)));
    assert!(enlaces(&d, 1).is_empty() && enlaces(&d, 9).is_empty() && indice(&d).is_empty());
}
