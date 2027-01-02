//! Lo que se pone encima de una página: textos, figuras y medidas, con la página derecha y tumbada.
mod comun;
use comun::abre;
use folium_core::anota::{self, anotaciones, Anotacion, Clase, Escala, Estilo};
use folium_core::doc::Doc;
use folium_core::hoja::{medidas, Formato, Hoja};

const ROJO: [u8; 3] = [255, 0, 0];

/// Una página de 300 por 200 con esas claves de más.
fn hoja(nombre: &str, mas: &str) -> Doc {
    abre(nombre, &["<</Type/Catalog/Pages 2 0 R>>".to_string(), "<</Type/Pages/Count 1/Kids[3 0 R]>>".into(), format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]{mas}>>")])
}
struct Dibujo(usize, Vec<[u8; 3]>);
impl Dibujo {
    fn en(&self, x: usize, y: usize) -> [u8; 3] {
        self.1[y * self.0 + x]
    }
    /// Dónde hay tinta: izquierda, arriba, derecha y abajo.
    fn caja(&self) -> [usize; 4] {
        let hay = |i: usize| self.1[i] != [255; 3];
        (0..self.1.len()).filter(|i| hay(*i)).map(|i| (i % self.0, i / self.0)).fold([usize::MAX, usize::MAX, 0, 0], |c, p| [c[0].min(p.0), c[1].min(p.1), c[2].max(p.0), c[3].max(p.1)])
    }
}
fn pinta(d: &Doc) -> Dibujo {
    let (w, h) = medidas(d, 0).map(|m| (m.0 as usize, m.1 as usize)).unwrap();
    let mut b = vec![0; w * h * 3];
    Hoja::new(d, 0, None).unwrap().dibuja(d, 1.0, 1.0, 0.0, 0.0, w, h, &mut b, w * 3, Formato::Rgb, None);
    Dibujo(w, b.as_chunks::<3>().0.to_vec())
}
fn estilo(grosor: f32) -> Estilo {
    Estilo { color: ROJO, grosor, ..Default::default() }
}
fn unica(d: &Doc) -> Anotacion {
    let v = anotaciones(d, 0);
    assert_eq!(v.len(), 1);
    v[0].clone()
}
fn cerca(a: [f32; 4], b: [f32; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.5)
}
/// Derecha, tumbada y con otra medida de punto: lo que se ve tiene que ser lo mismo.
const COMO: [(&str, &str); 3] = [("derecha", ""), ("tumbada", "/Rotate 90/CropBox[20 10 280 190]"), ("grande", "/UserUnit 2/Rotate 270")];

#[test]
fn figuras() {
    for (como, mas) in COMO {
        let d = hoja(&format!("figura-{como}"), mas);
        let blanco = pinta(&d).1;
        let h = anota::figura(&d, 0, Clase::Recuadro, &[[100.0, 90.0], [40.0, 30.0]], &estilo(4.0)).unwrap();
        let p = pinta(&d);
        assert_eq!((p.en(40, 60), p.en(70, 90), p.en(70, 60)), (ROJO, ROJO, [255; 3]), "{como}");
        assert_eq!(p.caja(), [38, 28, 101, 91], "{como}");
        // se coge por la raya, no por dentro
        let a = unica(&d);
        assert_eq!((a.clase, a.color, a.grosor.round()), (Clase::Recuadro, Some(ROJO), 4.0));
        assert!(a.toca(40.0, 60.0, 1.0) && !a.toca(70.0, 60.0, 1.0));
        // se mueve entero, y con otra medida la raya sigue igual de gruesa
        let c = a.caja;
        anota::coloca(&d, 0, h.id, [c[0] + 20.0, c[1] + 10.0, c[2] + 20.0, c[3] + 10.0]).unwrap();
        assert_eq!(pinta(&d).caja(), [58, 38, 121, 101], "{como}");
        anota::coloca(&d, 0, h.id, [20.0, 20.0, 150.0, 80.0]).unwrap();
        let p = pinta(&d);
        assert_eq!((p.en(23, 50), p.en(28, 50)), (ROJO, [255; 3]), "{como}");
        anota::pinta(&d, 0, h.id, [0, 0, 255]).unwrap();
        assert_eq!(pinta(&d).en(23, 50), [0, 0, 255], "{como}");
        while d.deshace().is_some() {}
        assert!(pinta(&d).1 == blanco, "{como}");

        anota::figura(&d, 0, Clase::Nube, &[[40.0, 30.0], [120.0, 100.0]], &estilo(2.0)).unwrap();
        let (c, a) = (pinta(&d).caja(), unica(&d));
        assert_eq!(a.clase, Clase::Nube);
        assert!(c[0] < 36 && c[1] < 26 && c[2] > 124 && c[3] > 104, "{como}: {c:?}");
        d.deshace();
        // la punta va donde se acaba
        anota::figura(&d, 0, Clase::Flecha, &[[30.0, 50.0], [130.0, 50.0]], &estilo(3.0)).unwrap();
        let p = pinta(&d);
        assert_eq!((p.en(60, 50), p.en(120, 45), p.en(40, 45)), (ROJO, ROJO, [255; 3]), "{como}");
        assert_eq!(unica(&d).clase, Clase::Flecha);
        d.deshace();
        // sin moverse del sitio no hay figura
        assert!(anota::figura(&d, 0, Clase::Flecha, &[[30.0, 50.0], [31.0, 50.0]], &estilo(3.0)).is_none());
        assert!(anotaciones(&d, 0).is_empty());
    }
}

#[test]
fn medidas_a_escala() {
    for (como, mas) in COMO {
        let d = hoja(&format!("medida-{como}"), mas);
        let (a, b) = ([20.0, 100.0], [120.0, 100.0]);
        let e = Escala::de_cota(&d, 0, a, b, "5,20 m").unwrap();
        let mide = |clase, v: &[[f32; 2]]| anota::medida(&d, 0, clase, v, &e);
        assert_eq!(mide(Clase::Distancia, &[a, b]).as_deref(), Some("5,20 m"), "{como}");
        assert_eq!(mide(Clase::Distancia, &[[10.0, 10.0], [10.0, 60.0]]).as_deref(), Some("2,60 m"), "{como}");
        let cuadro = [[20.0, 20.0], [120.0, 20.0], [120.0, 70.0], [20.0, 70.0]];
        assert_eq!(mide(Clase::Area, &cuadro).as_deref(), Some("13,52 m²\n15,60 m"), "{como}");
        assert_eq!(mide(Clase::Area, &cuadro[..2]), None);
        // queda escrito, y con ello la escala para la próxima vez
        assert_eq!(Escala::de_pagina(&d, 0, None), None);
        let h = anota::mide(&d, 0, Clase::Distancia, &[a, b], &e, &estilo(2.0)).unwrap();
        let n = unica(&d);
        assert_eq!((n.clase, &n.texto[..]), (Clase::Distancia, "5,20 m"));
        let otra = Escala::de_pagina(&d, 0, None).unwrap();
        assert!((otra.por_punto / e.por_punto - 1.0).abs() < 1e-9 && otra.coma && otra.unidad == "m");
        // lo que dice va encima de la línea, sin taparla
        let p = pinta(&d);
        assert_eq!(p.en(70, 100), ROJO, "{como}");
        assert!((75..97).any(|y| (50..90).any(|x| p.en(x, y)[1] < 100)) && (104..120).all(|y| (50..90).all(|x| p.en(x, y) == [255; 3])), "{como}");
        // al estirarla mide otra cosa, y al moverla no
        let c = n.caja;
        anota::coloca(&d, 0, h.id, [c[0], c[1] + 30.0, c[2], c[3] + 30.0]).unwrap();
        assert_eq!(unica(&d).texto, "5,20 m");
        anota::coloca(&d, 0, h.id, [c[0], c[1], c[0] + 2.0 * (c[2] - c[0]), c[3]]).unwrap();
        assert!(unica(&d).texto.starts_with("10,"), "{como}: {}", unica(&d).texto);
        anota::quita(&d, 0, h.id).unwrap();
        anota::mide(&d, 0, Clase::Area, &cuadro, &e, &estilo(1.0)).unwrap();
        let n = unica(&d);
        assert_eq!((n.clase, &n.texto[..]), (Clase::Area, "13,52 m²\n15,60 m"));
        assert!(n.toca(40.0, 30.0, 0.0) && !n.toca(150.0, 30.0, 0.0));
    }
}
#[test]
fn escalas_escritas() {
    let d = hoja("escalas", "");
    let e = |t: &str| Escala::de_cota(&d, 0, [0.0, 0.0], [100.0, 0.0], t);
    for (t, dice) in [("5,2", "5,20 m"), ("520 cm", "520,0 cm"), ("3.5 m", "3.50 m"), ("1200 mm", "1200 mm"), ("10 pies", "10,00 ft"), ("7'", "7,00 ft")] {
        assert_eq!(anota::medida(&d, 0, Clase::Distancia, &[[0.0, 0.0], [0.0, 100.0]], &e(t).unwrap()).as_deref(), Some(dice), "{t}");
    }
    // 1:100 no depende de la línea: un centímetro de papel es un metro
    let c = 72.0 / 2.54;
    assert_eq!(anota::medida(&d, 0, Clase::Distancia, &[[0.0, 0.0], [c, 0.0]], &e("1:100").unwrap()).as_deref(), Some("1,00 m"));
    for t in ["", "m", "cinco", "0", "-2", "3 leguas", "1:0", "a:b"] {
        assert_eq!(e(t), None, "{t}");
    }
    assert_eq!(Escala::de_cota(&d, 0, [5.0, 5.0], [5.0, 5.0], "3 m"), None);
}
/// Los programas de planos dejan dicha la escala de cada ventana.
#[test]
fn escala_del_plano() {
    let v = |caja: &str, c: f64, u: &str| format!("<</Type/Viewport/BBox[{caja}]/Measure<</Subtype/RL/X[<</U(in)/C .013888889>>]/D[<</U({u})/C {c}/RD(,)>>]/A[<</U(x)/C 1>>]>>>>");
    let d = hoja("ventanas", &format!("/VP[{}{}]", v("0 0 300 200", 72.0, "m"), v("0 100 150 200", 7.2, "ft")));
    let dice = |p: [f32; 2]| anota::medida(&d, 0, Clase::Distancia, &[p, [p[0] + 10.0, p[1]]], &Escala::de_pagina(&d, 0, Some(p)).unwrap()).unwrap();
    assert_eq!((&dice([200.0, 50.0])[..], &dice([20.0, 50.0])[..]), ("10,00 m", "1,00 ft"));
}

#[test]
fn letreros() {
    for (como, mas) in COMO {
        let d = hoja(&format!("letrero-{como}"), mas);
        let h = anota::pon_texto(&d, 0, 40.0, 60.0, "Ñandú", &estilo(20.0)).unwrap();
        let (c, a) = (pinta(&d).caja(), unica(&d));
        assert_eq!((a.clase, &a.texto[..], a.color, a.grosor.round()), (Clase::Letrero, "Ñandú", Some(ROJO), 20.0), "{como}");
        // empieza donde se señala, y el renglón queda a esa altura
        assert!((42..47).contains(&c[0]) && (90..110).contains(&c[2]) && (45..56).contains(&c[1]) && (62..72).contains(&c[3]), "{como}: {c:?}");
        // crece con lo que se escribe, hacia la derecha y hacia abajo
        anota::escribe(&d, 0, h.id, "Ñandú y más\notra").unwrap();
        let b = unica(&d);
        assert!(b.caja[2] > a.caja[2] + 20.0 && b.caja[3] > a.caja[3] + 20.0, "{como}");
        assert!(cerca([b.caja[0], b.caja[1], 0.0, 0.0], [a.caja[0], a.caja[1], 0.0, 0.0]), "{como}");
        // el doble de ancho, letras el doble de grandes
        let c = a.caja;
        anota::escribe(&d, 0, h.id, "Ñandú").unwrap();
        anota::coloca(&d, 0, h.id, [10.0, 10.0, 10.0 + 2.0 * (c[2] - c[0]), 10.0 + 2.0 * (c[3] - c[1])]).unwrap();
        let b = unica(&d);
        assert_eq!((b.grosor.round(), cerca(b.caja, [10.0, 10.0, 10.0 + 2.0 * (c[2] - c[0]), 10.0 + 2.0 * (c[3] - c[1])])), (40.0, true), "{como}");
        anota::pinta(&d, 0, h.id, [0, 0, 255]).unwrap();
        assert_eq!(unica(&d).color, Some([0, 0, 255]));
    }
    // en el borde, pasa a otro renglón y no se sale
    let d = hoja("letrero-borde", "");
    anota::pon_texto(&d, 0, 250.0, 195.0, "una frase que no cabe", &estilo(12.0)).unwrap();
    let c = unica(&d).caja;
    assert!(c[2] <= 300.5 && c[3] <= 200.5 && c[3] - c[1] > 25.0, "{c:?}");
    assert!(anota::pon_texto(&d, 0, 20.0, 20.0, " \n", &estilo(12.0)).is_none());
    assert_eq!((anota::sin_letra("Año 2027, 3 € «bien»"), anota::sin_letra("да")), (None, Some('д')));
}
/// Lo que puso otro programa con más cosas de las que sabemos dibujar no se cambia, que se perderían.
#[test]
fn lo_de_otros_no_se_toca() {
    for s in [
        "/Subtype/FreeText/C[1 1 0]/DA(0 g /Helv 9 Tf)/Contents(con fondo)",
        "/Subtype/FreeText/CL[1 1 9 9]/IT/FreeTextCallout/DA(0 g /Helv 9 Tf)/Contents(con linea)",
        "/Subtype/Square/IC[1 0 0]/C[0 0 0]",
        "/Subtype/Line/L[20 20 80 80]/LE[/Circle/Square]/C[0 0 0]",
        "/Subtype/Polygon/Vertices[20 20 80 80 80 20]/C[0 0 0]",
    ] {
        let d = hoja("ajenas", &format!("/Annots[<</Type/Annot/Rect[20 20 80 80]{s}>>]"));
        let a = unica(&d);
        assert_eq!(a.clase, Clase::Otra, "{s}");
        assert!(anota::pinta(&d, 0, a.id, ROJO).is_none() && anota::coloca(&d, 0, a.id, [0.0, 0.0, 50.0, 50.0]).is_none());
        assert!(anota::quita(&d, 0, a.id).is_some());
    }
}
#[test]
fn recorridos_y_puntos() {
    for (como, mas) in COMO {
        let d = hoja(&format!("recorrido-{como}"), mas);
        let e = Escala::de_cota(&d, 0, [20.0, 100.0], [120.0, 100.0], "5,20 m").unwrap();
        // tres tramos: el total, y cada uno
        let v = [[20.0, 20.0], [120.0, 20.0], [120.0, 70.0], [70.0, 70.0]];
        assert_eq!(anota::medida(&d, 0, Clase::Recorrido, &v, &e).as_deref(), Some("10,40 m\n5,20 m + 2,60 m + 2,60 m"), "{como}");
        let h = anota::mide(&d, 0, Clase::Recorrido, &v, &e, &estilo(1.0)).unwrap();
        let n = unica(&d);
        assert_eq!((n.clase, &n.texto[..7], n.trazos[0].len()), (Clase::Recorrido, "10,40 m", 4), "{como}");
        assert!(n.toca(120.0, 50.0, 1.0) && !n.toca(40.0, 50.0, 1.0));
        assert!((n.mide.as_ref().unwrap().0 - 10.4).abs() < 1e-3);
        // se lleva el último punto y los demás se quedan
        anota::mueve_punto(&d, 0, h.id, 3, [20.0, 70.0]).unwrap();
        let n = unica(&d);
        assert!(n.texto.starts_with("13,00 m") && (n.trazos[0][1][0] - 120.0).abs() < 0.01, "{como}: {}", n.texto);
        assert!(anota::mueve_punto(&d, 0, h.id, 4, [20.0, 70.0]).is_none());
        anota::quita(&d, 0, h.id).unwrap();
        // un área se ve teñida por dentro, y al mover una esquina encierra otra cosa
        let h = anota::mide(&d, 0, Clase::Area, &[[20.0, 20.0], [120.0, 20.0], [120.0, 70.0], [20.0, 70.0]], &e, &estilo(0.5)).unwrap();
        let [r, g, _] = pinta(&d).en(30, 30);
        assert!(r > 250 && (215..235).contains(&g), "{como}: {r} {g}");
        anota::mueve_punto(&d, 0, h.id, 2, [120.0, 120.0]).unwrap();
        assert!(unica(&d).texto.starts_with("20,28 m²"), "{como}: {}", unica(&d).texto);
    }
}
#[test]
fn totales_y_escala() {
    let d = hoja("totales", "");
    let e = |t: &str| Escala::de_cota(&d, 0, [0.0, 0.0], [100.0, 0.0], t).unwrap();
    let (m, cm) = (e("5 m"), e("500 cm"));
    let v = [(Clase::Distancia, (1.5, m.clone())), (Clase::Recorrido, (250.0, cm.clone())), (Clase::Area, (12.0, m.clone())), (Clase::Area, (10_000.0, cm))];
    let suma = |v: &[(Clase, (f64, Escala))]| anota::totales(v.iter().map(|x| (x.0, &x.1)));
    assert_eq!(suma(&v), [Some("4,00 m".into()), Some("13,00 m²".into())]);
    assert_eq!(suma(&v[2..]), [None, Some("13,00 m²".into())]);
    for t in ["1:100", "1:50", "1:1250"] {
        assert_eq!(e(t).dice(&d, 0).as_deref(), Some(t));
    }
    assert_eq!(e("3,57 m").dice(&d, 0).as_deref(), Some("1:101"));
}
/// Un plano de juguete: dos paredes en esquina, una que las cruza y una caja rellena, dentro de un formulario.
#[test]
fn se_engancha_al_plano() {
    use folium_core::enganche::Enganche::*;
    type Lleva = fn(f32, f32) -> [f32; 2];
    let lleva: [Lleva; 3] = [|x, y| [x, 200.0 - y], |x, y| [y - 10.0, x - 20.0], |x, y| [2.0 * (200.0 - y), 2.0 * (300.0 - x)]];
    for ((como, mas), p) in COMO.into_iter().zip(lleva) {
        let dibujo = "20 180 m 120 180 l 120 80 l S 20 130 m 160 130 l S 0.5 g 30 30 40 20 re f";
        let formulario = format!("<</Type/XObject/Subtype/Form/BBox[0 0 300 200]/Length {}>>stream\n{dibujo}\nendstream", dibujo.len());
        let pagina = format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 200]{mas}/Resources<</XObject<</F 5 0 R>>>>/Contents 4 0 R>>");
        let d = abre(&format!("iman-{como}"), &["<</Type/Catalog/Pages 2 0 R>>".to_string(), "<</Type/Pages/Count 1/Kids[3 0 R]>>".into(), pagina, "<</Length 5>>stream\n/F Do\nendstream".into(), formulario]);
        let k = if como == "grande" { 2.0 } else { 1.0 };
        let h = Hoja::new(&d, 0, None).unwrap();
        let cerca = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.02;
        let en = |x: f32, y: f32, desde: Option<[f32; 2]>| h.engancha(p(x, y), 6.0 * k, desde);
        for (x, y, a, b, que) in [(117.0, 177.0, 120.0, 180.0, Esquina), (122.0, 132.0, 120.0, 130.0, Esquina), (60.0, 183.0, 60.0, 180.0, Linea), (32.0, 48.0, 30.0, 50.0, Esquina)] {
            let (q, e) = en(x, y, None).unwrap();
            assert!(cerca(q, p(a, b)) && e == que, "{como}: {x} {y} {q:?} {e:?}");
        }
        assert_eq!(en(60.0, 150.0, None), None, "{como}");
        // viniendo de otro punto, cae a escuadra
        let (q, e) = en(63.0, 178.0, Some(p(60.0, 130.0))).unwrap();
        assert!(cerca(q, p(60.0, 180.0)) && e == Linea, "{como}: {q:?}");
    }
}
