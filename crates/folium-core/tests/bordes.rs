//! Bordes que coinciden o que van pegados.
mod comun;
use comun::{abre, flujo};
use folium_core::hoja::{Formato, Hoja};

const LADO: usize = 64;

/// Dibuja un contenido en una página de 64 por 64, a un píxel por punto.
fn dibuja(nombre: &str, contenido: &str) -> Vec<[u8; 3]> {
    con_mosaico(nombre, contenido, "", "")
}
/// Lo mismo, con un mosaico `/P`: las claves de su diccionario y su celda.
fn con_mosaico(nombre: &str, contenido: &str, claves: &str, celda: &str) -> Vec<[u8; 3]> {
    let doc = abre(
        nombre,
        &[
            "<</Type/Catalog/Pages 2 0 R>>",
            "<</Type/Pages/Count 1/Kids[3 0 R]/MediaBox[0 0 64 64]>>",
            "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</ExtGState<</M<</CA .9>>>>/Pattern<</P 5 0 R>>>>>>",
            &flujo("", contenido),
            &flujo(&format!("/PatternType 1/PaintType 1/TilingType 1/Resources<<>>{claves}"), celda),
        ],
    );
    let mut b = vec![0u8; LADO * LADO * 3];
    Hoja::new(&doc, 0, None).unwrap().dibuja(&doc, 1.0, 1.0, 0.0, 0.0, LADO, LADO, &mut b, LADO * 3, Formato::Rgb, None);
    b.chunks(3).map(|p| [p[0], p[1], p[2]]).collect()
}
fn cerca(p: [u8; 3], v: u8) -> bool {
    p.iter().all(|x| x.abs_diff(v) <= 2)
}

/// Treinta veces casi el mismo recorte es como una: la diagonal sigue partiendo sus píxeles por la mitad.
#[test]
fn recortes_que_coinciden() {
    let triangulo = |i: i32| format!("0 0 m 64 64 l {} 0 l h W n {} g 0 0 64 64 re f ", 99 - i, (30 - i) as f64 * 0.001);
    let p = dibuja("coinciden", &(1..=30).map(triangulo).collect::<String>());
    for i in 0..LADO {
        // la fila 0 es la de arriba
        let y = LADO - 1 - i;
        assert!(cerca(p[y * LADO + i], 128), "{i}: {:?}", p[y * LADO + i]);
        assert!(i + 1 == LADO || cerca(p[y * LADO + i + 1], 0));
        assert!(i == 0 || p[y * LADO + i - 1] == [255; 3]);
    }
}

/// Lo que se recorta se queda con el último color que tuvo, y lo que se pinta luego en lo que queda sale bien recortado.
#[test]
fn recortes_que_menguan() {
    let mut s = String::from("0 1 0 rg ");
    for i in 0..20 {
        // cada uno, medio punto más bajo, y el último de otro color
        let y = 40.0 - i as f64 * 0.5;
        s += &format!("0 0 m 0 {y} l 64 {y} l 64 0 l 32 -9 l h W n {} 0 0 64 64 re f ", if i == 19 { "1 0 0 rg" } else { "" });
    }
    s += "0 0 1 RG 8 w 32 0 m 32 64 l S";
    let p = dibuja("menguan", &s);
    let en = |x: usize, y: usize| p[(LADO - 1 - y) * LADO + x];
    assert_eq!([en(5, 41), en(5, 35), en(5, 25)], [[255; 3], [0, 255, 0], [255, 0, 0]]);
    assert_eq!([en(32, 41), en(32, 35), en(32, 25)], [[255; 3], [0, 255, 0], [0, 0, 255]]);
    // queda hasta 30,5
    let m = en(5, 30);
    assert!(m[0].abs_diff(128) < 4 && m[1].abs_diff(128) < 4 && m[2] == 0, "{m:?}");
}

/// Muchas tiras pegadas y algo transparentes, todas iguales, son un solo fondo liso.
#[test]
fn tiras_pegadas() {
    let mut s = String::from("/M gs 0 G .8 .6 -.6 .8 0 0 cm ");
    for i in -40..60 {
        let y = i as f64 * 1.5;
        s += &format!("{} w -90 {y} m 190 {y} l S ", if i % 2 == 0 { 1.5 } else { 1.499999 });
    }
    let p = dibuja("tiras", &s);
    let mal = p.iter().filter(|p| !cerca(**p, 26)).count();
    assert_eq!(mal, 0, "{:?}", p.iter().find(|p| !cerca(**p, 26)));
}

/// Una celda partida en dos mitades de colores distintos no deja ver el papel entre ellas, ni entre una celda y la siguiente.
#[test]
fn mitades_pegadas() {
    let celda = "1 0 0 rg 0 0 5 10 re f 0 0 1 rg 5 0 5 10 re f";
    for (i, m) in [".93 0 0 .93 .3 .4", ".9 .25 -.25 .9 .3 .4"].into_iter().enumerate() {
        let p = con_mosaico(&format!("mitades{i}"), "/Pattern cs /P scn 0 0 64 64 re f", &format!("/BBox[0 0 10 10]/XStep 10/YStep 10/Matrix[{m}]"), celda);
        for (j, p) in p.iter().enumerate() {
            assert!(p[1] <= 2 && (p[0] as i32 + p[2] as i32 - 255).abs() <= 3, "{m} {j}: {p:?}");
        }
    }
}

/// El marco que llega hasta el borde de la celda lo tapa del todo, aunque el borde caiga a mitad de un píxel.
#[test]
fn marco_de_la_celda() {
    let celda = "1 g 0 0 10 10 re f 0 g 0 0 10 2 re f 0 8 10 2 re f";
    let p = con_mosaico("marco", "/Pattern cs /P scn 0 0 64 64 re f", "/BBox[0 0 10 10]/XStep 10/YStep 10/Matrix[1 0 0 1 0 .5]", celda);
    // el borde entre celdas cae en y = 30.5, en medio de una raya negra de cuatro píxeles
    for y in 29..=31 {
        assert_eq!(p[(LADO - 1 - y) * LADO + 20], [0; 3], "{y}");
    }
}

/// Las celdas de menos de dos píxeles no se quedan en un gris liso donde se dibuja con varios puntos por píxel.
#[test]
fn celdas_diminutas() {
    let mut c = String::new();
    for i in 0..45 {
        c += &format!("0.{} g 0 {}.3 64 1.4 re f ", i % 2, i % 30);
    }
    c += "/Pattern cs /P scn 0 32 64 32 re f";
    let p = con_mosaico("diminutas", &c, "/BBox[0 0 1.5 1.5]/XStep 1.5/YStep 1.5", "0 g 0 0 .75 1.5 re f 1 g .75 0 .75 1.5 re f");
    for x in 4..60 {
        // cuánto blanco hay en la columna
        let blanco = (0..1000).filter(|i| (x as f64 + (*i as f64 + 0.5) / 1000.0) % 1.5 >= 0.75).count() as f64 / 1000.0;
        let v = p[10 * LADO + x][0] as f64 / 255.0;
        assert!((v - blanco).abs() < 0.1, "{x}: {v} y es {blanco}");
    }
}

/// Una línea de miles de puntos se dibuja a trozos igual que entera, aunque en cada trozo solo se mire lo que se ve de ella: abierta,
/// cerrada, con curvas, con uniones en punta, empezada a mitad y con rayas.
#[test]
fn lineas_largas_a_trozos() {
    const GRANDE: usize = 640;
    let punto = |i: usize| {
        let a = i as f64 * 0.037;
        let r = 4.0 + 25.0 * (i as f64 / 1500.0) + 1.5 * (i as f64 * 0.9).sin();
        (32.0 + r * a.cos(), 32.0 + r * a.sin())
    };
    let linea = |de: usize, curvas: bool| {
        let (x, y) = punto(de);
        let mut s = format!("{x:.3} {y:.3} m\n");
        let mut i = de + 1;
        while i < 1500 {
            let (x, y) = punto(i);
            if curvas && i % 7 == 0 {
                let (b, c) = (punto(i + 1), punto(i + 2));
                s += &format!("{x:.3} {y:.3} {:.3} {:.3} {:.3} {:.3} c\n", b.0, b.1, c.0, c.1);
                i += 2;
            } else {
                s += &format!("{x:.3} {y:.3} l\n");
            }
            i += 1;
        }
        s
    };
    let casos = [
        format!("0 J 0 j .3 w {} S", linea(0, false)),
        format!("1 J 1 j .4 w {} s", linea(700, false)),
        format!("2 J 2 j .2 w {} S", linea(0, true)),
        format!("0 j .3 w {} h 5 5 m 60 7 l {} s", linea(900, true), linea(300, false)),
        format!("[1 .5] 0 d .3 w {} S", linea(0, false)),
        format!("0 w {} s", linea(0, false)),
    ];
    for (n, c) in casos.iter().enumerate() {
        let doc = abre(
            &format!("largas{n}"),
            &[
                "<</Type/Catalog/Pages 2 0 R>>",
                "<</Type/Pages/Count 1/Kids[3 0 R]/MediaBox[0 0 64 64]>>",
                "<</Type/Page/Parent 2 0 R/Contents 4 0 R>>",
                &flujo("", c),
            ],
        );
        let h = Hoja::new(&doc, 0, None).unwrap();
        let dibuja = |x: usize, y: usize, l: usize| {
            let mut b = vec![0u8; l * l * 3];
            h.dibuja(&doc, 10.0, 10.0, x as f64, y as f64, l, l, &mut b, l * 3, Formato::Rgb, None);
            b
        };
        let todo = dibuja(0, 0, GRANDE);
        assert!(todo.iter().filter(|v| **v < 128).count() > 20_000, "caso {n}: no hay dibujo");
        for y in (0..GRANDE).step_by(LADO) {
            for x in (0..GRANDE).step_by(LADO) {
                let b = dibuja(x, y, LADO);
                for (j, f) in b.chunks(LADO * 3).enumerate() {
                    let g = &todo[((y + j) * GRANDE + x) * 3..][..LADO * 3];
                    let peor = f.iter().zip(g).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                    assert!(peor <= 12, "caso {n}, trozo ({x}, {y}), fila {j}: {peor}");
                }
            }
        }
    }
}

/// Un rayado derecho y apretado se ve tan claro como el mismo un poco inclinado, venga en un trazo o en muchos. Las líneas finas sueltas,
/// y los filetes dobles de una tabla, siguen ocupando un píxel entero.
#[test]
fn rayados_apretados() {
    let tinta = |nombre: &str, s: &str| {
        let p = dibuja(nombre, &format!(".25 w {s}"));
        let v: u32 = (20..44).flat_map(|y| (20..44).map(move |x| (x, y))).map(|(x, y)| 255 - p[y * LADO + x][0] as u32).sum();
        v as f64 / 255.0 / (24.0 * 24.0)
    };
    let rayado = |sube: f64, cada: &str, fin: &str| (0..54).map(|i| format!("2 {0} m 62 {1} l {cada} ", 2.3 + i as f64 * 1.1, 2.3 + i as f64 * 1.1 + sube)).collect::<String>() + fin;
    let inclinado = tinta("inclinado", &rayado(3.0, "S", ""));
    for (n, s) in [("suelto", rayado(0.0, "S", "")), ("junto", rayado(0.0, "", "S"))] {
        let t = tinta(n, &s);
        assert!((t - inclinado).abs() < 0.03, "{n}: {t} y {inclinado}");
    }
    // ocho rayas separadas: cuatro de ellas se ven enteras
    let lejos = tinta("lejos", &(0..8).map(|i| format!("2 {0} m 62 {0} l S ", 3.3 + i as f64 * 6.0)).collect::<String>());
    assert!((lejos - 4.0 / 24.0).abs() < 1e-3, "{lejos}");
    // de una celda a la siguiente, el filete doble vuelve a empezar
    let doble = tinta("doble", &(0..6).map(|i| format!("{0} 30.3 m {1} 30.3 l S {0} 32.3 m {1} 32.3 l S ", 2 + i * 10, 12 + i * 10)).collect::<String>());
    assert!((doble - 2.0 / 24.0).abs() < 1e-3, "{doble}");
    // una línea inclinada hecha de escalones se ve seguida
    let escalones = tinta("escalones", &(0..30).map(|i| format!("{0} {2} m {1} {2} l S ", 2 + i * 2, 4 + i * 2, 20.3 + i as f64 * 0.7)).collect::<String>());
    assert!((escalones - 1.0 / 24.0).abs() < 1e-3, "{escalones}");
}
