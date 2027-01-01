//! Reglas de la norma que es fácil saltarse, cada una en una página de 64 por 64 a un píxel por punto.
mod comun;
use comun::{abre, flujo};
use folium_core::hoja::{Formato, Hoja};

const LADO: usize = 64;
type Color = [u8; 3];
const BLANCO: Color = [255; 3];
const ROJO: Color = [255, 0, 0];

struct Dibujo(Vec<Color>);
impl Dibujo {
    /// Contando desde abajo, como en la página.
    fn en(&self, x: usize, y: usize) -> Color {
        self.0[(LADO - 1 - y) * LADO + x]
    }
    /// Cuánto oscurecen, de media, los píxeles de una caja.
    fn tinta(&self, x: std::ops::Range<usize>, y: std::ops::Range<usize>) -> f64 {
        let n = (x.len() * y.len()) as f64;
        y.flat_map(|y| x.clone().map(move |x| (x, y))).map(|(x, y)| 255.0 - self.en(x, y)[1] as f64).sum::<f64>() / n / 255.0
    }
}
fn cerca(a: Color, b: Color, d: u8) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= d)
}
#[track_caller]
fn es(a: Color, b: Color) {
    assert!(cerca(a, b, 3), "sale {a:?} y es {b:?}");
}

/// Una página con esos recursos y ese contenido. `otros`: los objetos del 5 en adelante.
fn pinta<C: AsRef<[u8]>, O: AsRef<[u8]>>(nombre: &str, recursos: &str, contenido: C, otros: &[O]) -> Dibujo {
    let c = contenido.as_ref();
    let mut v = vec![
        b"<</Type/Catalog/Pages 2 0 R>>".to_vec(),
        b"<</Type/Pages/Count 1/Kids[3 0 R]/MediaBox[0 0 64 64]>>".to_vec(),
        format!("<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<<{recursos}>>>>").into_bytes(),
        [format!("<</Length {}>>stream\n", c.len()).as_bytes(), c, b"\nendstream"].concat(),
    ];
    v.extend(otros.iter().map(|o| o.as_ref().to_vec()));
    dibuja(&abre(nombre, &v))
}
fn dibuja(doc: &folium_core::doc::Doc) -> Dibujo {
    let mut b = vec![0u8; LADO * LADO * 3];
    Hoja::new(doc, 0, None).unwrap().dibuja(doc, 1.0, 1.0, 0.0, 0.0, LADO, LADO, &mut b, LADO * 3, Formato::Rgb, None);
    Dibujo(b.as_chunks::<3>().0.to_vec())
}
const NADA: [&str; 0] = [];
fn form(claves: &str, s: &str) -> String {
    flujo(&format!("/Type/XObject/Subtype/Form/BBox[0 0 64 64]{claves}"), s)
}

// ---- letras ----

/// Un CMap puede apoyarse en otro tantas veces como quiera, y si se dan la vuelta no pasa nada.
#[test]
fn cmaps_en_cadena() {
    let con = |vuelta: bool| {
        let mut o = vec![
            "<</Type/Font/Subtype/Type0/BaseFont/X/Encoding 8 0 R/DescendantFonts[6 0 R]>>".to_string(),
            "<</Type/Font/Subtype/CIDFontType2/BaseFont/X/CIDSystemInfo<</Registry(Adobe)/Ordering(Identity)/Supplement 0>>/DW 0/W[7[3000]]>>".to_string(),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica-Bold>>".to_string(),
        ];
        // solo el último sabe qué es la A
        let codigos = "1 begincodespacerange<00><FF>endcodespacerange ";
        for i in 0..59 {
            o.push(flujo(&format!("/Type/CMap/CMapName/M{i}/UseCMap {} 0 R", 9 + i), codigos));
        }
        o.push(flujo(if vuelta { "/UseCMap 9 0 R" } else { "" }, &format!("{codigos}1 begincidchar<41>7 endcidchar")));
        // la A, que no se ve, empuja a la I
        pinta("cadena", "/Font<</F 5 0 R/H 7 0 R>>", "BT 3 Tr /F 10 Tf 5 20 Td (A) Tj 0 Tr /H 40 Tf (I) Tj ET", &o)
    };
    for d in [con(false), con(true)] {
        assert!(d.tinta(5..20, 20..48) < 0.01 && d.tinta(37..43, 22..46) > 0.5);
    }
}

/// La tinta de muchísimas letras que no se ven es la misma que la de unas pocas que sí.
#[test]
fn letras_que_no_se_ven_de_una_en_una() {
    let con = |cuerpo: f64, por_fila: usize| {
        let (paso, n) = (64.0 / por_fila as f64, por_fila);
        let fila = format!("({}) Tj 0 {paso} Td ", "H".repeat(n));
        let s = format!("BT /F {cuerpo} Tf {} Tc 0 0 Td {} ET", paso - 0.722 * cuerpo, fila.repeat(n));
        pinta("motas", "/Font<</F<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>>>", s, &NADA).tinta(8..56, 8..56)
    };
    // del mismo tamaño en proporción a lo que las separa
    let (pocas, muchas) = (con(8.0, 8), con(0.08, 800));
    assert!(pocas > 0.1 && (pocas - muchas).abs() < 0.05, "{pocas} {muchas}");
}

/// Recortar con letras que no tienen dibujo es como no recortar.
#[test]
fn recorte_con_espacios() {
    let f = "/Font<</F<</Type/Font/Subtype/Type1/BaseFont/Courier>>>>";
    let d = pinta("espacios", f, "BT 7 Tr /F 9 Tf 10 10 Td (   ) Tj ET 1 0 0 rg 0 0 64 64 re f", &NADA);
    es(d.en(50, 50), ROJO);
    let d = pinta("letra", f, "BT 7 Tr /F 9 Tf 10 10 Td (  l) Tj ET 1 0 0 rg 0 0 64 64 re f", &NADA);
    es(d.en(50, 50), BLANCO);
}

/// Rellenas y trazadas, las letras translúcidas que se pisan cuentan como una sola figura.
#[test]
fn letras_con_borde_que_se_pisan() {
    let r = "/Font<</F<</Type/Font/Subtype/Type1/BaseFont/Helvetica-Bold>>>>/ExtGState<</G<</ca .5/CA .5>>>>";
    let d = pinta("pisan", r, "/G gs 0 0 1 rg 0 0 1 RG 2 w BT 2 Tr /F 80 Tf -22.24 Tc 20 4 Td (III) Tj ET", &NADA);
    es(d.en(31, 30), [128, 128, 255]);
}

/// Una letra de Type 3 que pone su opacidad no suma la de fuera.
#[test]
fn letra_con_su_opacidad() {
    let con = |gs: &str| {
        let f = "<</Type/Font/Subtype/Type3/FontBBox[0 0 1 1]/FontMatrix[1 0 0 1 0 0]/FirstChar 97/LastChar 97/Widths[1]/Encoding<</Differences[97/a]>>/CharProcs<</a 6 0 R>>/Resources<</ExtGState<</P<</ca .75>>>>>>>>";
        pinta("type3", "/Font<</F 5 0 R>>/ExtGState<</G<</ca .5>>>>", "/G gs 1 0 0 rg BT /F 60 Tf 2 2 Td (a) Tj ET", &[f.to_string(), flujo("", &format!("1 0 d0 {gs} 0 0 1 1 re f"))]).en(30, 30)
    };
    es(con(""), [255, 128, 128]);
    es(con("/P gs"), [255, 64, 64]);
}

// ---- trazos ----

/// Cada trazo empieza el patrón de guiones: si no llega a acabar el primero, es una línea entera. Si es larga, con guiones que no se
/// ven, lleva la parte de tinta que le toca.
#[test]
fn guiones_mas_finos_que_un_pixel() {
    let trazos: String = (0..3000).map(|i| format!("{0} 10 m {1} 10 l ", 20.0 + i as f64 * 0.008, 20.0 + i as f64 * 0.008 + 0.009)).collect();
    let d = pinta("cortos", "", format!("20 w [.01 .03] 0 d {trazos} S"), &NADA);
    assert!(d.tinta(22..42, 4..16) > 0.95);
    let d = pinta("largos", "", "20 w [.01 .03] 0 d 0 10 m 64 10 l S", &NADA);
    assert!((d.tinta(8..56, 4..16) - 0.25).abs() < 0.02);
}

// ---- color ----

/// Las cuatro tintas de un perfil empiezan a cero, no en negro, que es cosa de DeviceCMYK.
#[test]
fn color_inicial() {
    let o = [flujo("/N 4/Alternate/DeviceCMYK", "no es un perfil")];
    let r = "/ColorSpace<</I[/ICCBased 5 0 R]>>";
    es(pinta("icc", r, "1 0 0 rg 0 0 64 64 re f /I cs 0 0 64 64 re f", &o).en(30, 30), BLANCO);
    let d = pinta("cmyk", r, "1 0 0 rg 0 0 64 64 re f /DeviceCMYK cs 0 0 64 64 re f", &o).en(30, 30);
    assert!(d.iter().all(|x| *x < 60), "{d:?}");
}

/// La clave de color de una imagen de 16 bits mira los 16.
#[test]
fn clave_de_16_bits() {
    let im = flujo("/Type/XObject/Subtype/Image/Width 2/Height 1/BitsPerComponent 16/ColorSpace/DeviceGray/Mask[32768 32790]/Filter/ASCIIHexDecode", "8010 8020>");
    let d = pinta("clave", "/XObject<</I 5 0 R>>", "1 0 0 rg 0 0 64 64 re f 64 0 0 64 0 0 cm /I Do", &[im]);
    es(d.en(10, 30), ROJO);
    es(d.en(54, 30), [128; 3]);
}

/// El `/Decode` de una imagen JPEG 2000 no cuenta.
#[test]
fn decode_de_jpeg_2000() {
    // 4×4 del color 200, 40, 90
    let datos = "ff4fff51002f000000000004000000040000000000000000000000040000000400000000000000000003070101070101070101ff52000c00000001000004040001ff5c00044040ff90000a0000000000330001ff93cfb4241400515c0841816a08cfb42411504a72c4e018483fc7d4141150495c08423ee5343fffd9>";
    let im = flujo("/Type/XObject/Subtype/Image/Width 4/Height 4/BitsPerComponent 8/ColorSpace/DeviceRGB/Decode[1 0 1 0 1 0]/Filter[/ASCIIHexDecode/JPXDecode]", datos);
    es(pinta("jpx", "/XObject<</I 5 0 R>>", "64 0 0 64 0 0 cm /I Do", &[im]).en(30, 30), [200, 40, 90]);
}

/// Un grupo en cuatro tintas las funde de una en una: del negro y el cian, aclarándose, no queda ninguna.
#[test]
fn fundir_en_cuatro_tintas() {
    let con = |cs: &str| {
        let g = form(&format!("/Group<</S/Transparency/I true/CS/{cs}>>/Resources<</ExtGState<</S<</BM/Screen>>>>>>"), "0 0 0 1 k 0 0 64 64 re f /S gs 1 0 0 0 k 0 0 64 64 re f");
        pinta("tintas", "/XObject<</G 5 0 R>>", "/G Do", &[g]).en(30, 30)
    };
    // (las tintas se sacan de lo que se ve, y el negro de imprenta no es negro del todo)
    let c = con("DeviceCMYK");
    assert!(cerca(c, BLANCO, 24), "{c:?}");
    let c = con("DeviceRGB");
    assert!(c[0] < 100, "{c:?}");
}

// ---- máscaras ----

const MITAD: &str = "/ExtGState<</M<</SMask<</S/Luminosity/G 5 0 R>>>>/N<</SMask/None>>>>/XObject<</F 6 0 R>>";
fn mascara() -> String {
    form("/Group<</S/Transparency/CS/DeviceGray>>", ".5 g 0 0 64 64 re f")
}

/// Un formulario que no es un grupo hereda la máscara: dentro se puede quitar, y cada cosa pasa por ella.
#[test]
fn mascara_heredada() {
    let con = |claves: &str, s: &str| pinta("hereda", MITAD, "/M gs /F Do", &[mascara(), form(&format!("/Resources<<{}>>{claves}", MITAD.replace("/XObject<</F 6 0 R>>", "")), s)]);
    let d = con("", "1 0 0 rg 0 0 32 64 re f /N gs 32 0 32 64 re f");
    es(d.en(10, 30), [255, 128, 128]);
    es(d.en(50, 30), ROJO);
    let dos = "1 0 0 rg 0 0 40 64 re f 20 0 44 64 re f";
    let d = con("", dos);
    es(d.en(10, 30), [255, 128, 128]);
    es(d.en(30, 30), [255, 64, 64]);
    // un grupo pasa de una vez, también si sus recursos la quitan
    let d = con("/Group<</S/Transparency>>", &format!("{dos} /N gs 0 0 1 rg 0 0 64 20 re f"));
    es(d.en(30, 30), [255, 128, 128]);
    es(d.en(30, 10), [128, 128, 255]);
}

/// Lo que no pinta la máscara es negro en cualquier espacio: no se ve nada.
#[test]
fn mascara_sin_nada() {
    for cs in ["DeviceCMYK", "DeviceRGB", "DeviceGray"] {
        let m = form(&format!("/Group<</S/Transparency/CS/{cs}>>"), " ");
        es(pinta("vacia", MITAD, "/M gs 1 0 0 rg 0 0 64 64 re f", &[m, form("", "")]).en(30, 30), BLANCO);
    }
}

// ---- patrones ----

const FUSION: &str = "/ExtGState<</D<</BM/Difference>>/M<</BM/Multiply>>/C<</ca .5>>>>";

/// Un degradado usado como patrón se pinta con el estado gráfico que trae.
#[test]
fn degradado_con_estado() {
    let con = |e: &str| {
        let p = format!("<</PatternType 2/ExtGState<<{e}>>/Shading<</ShadingType 2/ColorSpace/DeviceRGB/Coords[0 0 64 0]/Extend[true true]/Function<</FunctionType 2/Domain[0 1]/C0[1 1 0]/C1[1 1 0]/N 1>>>>>>");
        pinta("degradado", "/Pattern<</P 5 0 R>>", "0 1 1 rg 0 0 64 64 re f /Pattern cs /P scn 0 0 32 64 re f", &[p])
    };
    es(con("").en(10, 30), [255, 255, 0]);
    es(con("/BM/Multiply").en(10, 30), [0, 255, 0]);
    es(con("/ca .5").en(10, 30), [128, 255, 128]);
    es(con("/BM/Multiply").en(50, 30), [0, 255, 255]);
}

/// Lo que lleva dentro un mosaico se funde con lo que hay en la página, sea la celda grande o diminuta.
#[test]
fn mosaico_que_se_funde() {
    for lado in [40.0, 7.0, 0.1] {
        let con = |s: &str| {
            let p = flujo(&format!("/PatternType 1/PaintType 1/TilingType 1/BBox[0 0 {lado} {lado}]/XStep {lado}/YStep {lado}/Resources<<{FUSION}>>"), s);
            pinta("mosaico", "/Pattern<</P 5 0 R>>", ".2 .8 .4 rg 0 0 64 64 re f /Pattern cs /P scn 0 0 64 64 re f", &[p]).en(30, 30)
        };
        let caja = format!("0 0 {lado} {lado} re f");
        es(con(&format!("/D gs 1 1 1 rg {caja}")), [204, 51, 153]);
        es(con(&format!("/M gs 1 .5 0 rg {caja}")), [51, 102, 0]);
        // uno encima de otro, cada uno a su manera
        es(con(&format!("/D gs 1 1 1 rg {caja} /M gs 0 1 1 rg {caja}")), [0, 51, 153]);
    }
}

// ---- contenido ----

/// Detrás de una imagen en línea puede ir un comentario con cualquier letra.
#[test]
fn comentario_tras_una_imagen() {
    let fin = "\nEI % eñe, 漢字, EI, ¿y qué?\nQ 1 0 0 rg 0 0 32 64 re f";
    let im = b"q 64 0 0 64 0 0 cm BI /W 4 /H 1 /BPC 8 /CS /RGB ";
    let cruda = [&im[..], b"ID \xcf EI \xcf\xcf EI \xcf", fin.as_bytes()].concat();
    // los mismos datos en LZW
    let lzw = [&im[..], b"/F /LZW ID \x80\x33\xc4\x04\x52\x48\x81\x9e\xcf\x10\x11\x49\x22\x06\x7c\x04", fin.as_bytes()].concat();
    for c in [cruda, lzw] {
        let d = pinta("comentario", "", c, &NADA);
        es(d.en(10, 30), ROJO);
        es(d.en(40, 30), [207, 32, 69]);
    }
}

// ---- documentos que no se acaban ----

/// Nodos escritos dentro de la lista de la que cuelgan.
#[test]
fn hijos_en_la_lista_de_su_padre() {
    let hoja = flujo("", "1 0 0 rg 0 0 64 64 re f");
    let doc = abre(
        "hijos",
        &[
            "<</Type/Catalog/Pages 2 0 R/Names<</Dests<</Kids 6 0 R>>>>>>",
            "<</Type/Pages/Count 3/Kids 3 0 R/MediaBox[0 0 64 64]>>",
            "[<</Kids 3 0 R/Count 1>> 4 0 R <</Type/Pages/Kids 3 0 R>> <</Type/Pages/Kids[4 0 R]/Count 1>>]",
            "<</Type/Page/Parent 2 0 R/Contents 5 0 R>>",
            &hoja,
            "[<</Kids 6 0 R>><</Names[(a)[4 0 R/Fit]]>>]",
        ],
    );
    assert_eq!(doc.num_paginas(), 2);
    es(dibuja(&doc).en(30, 30), ROJO);
    folium_core::indice::indice(&doc);
}

/// Una lista de funciones no puede llevar listas dentro.
#[test]
fn listas_de_funciones() {
    let mut o: Vec<String> = (6..30).map(|i| format!("[{i} 0 R {i} 0 R {i} 0 R]")).collect();
    o.push("<</FunctionType 2/Domain[0 1]/C0[1]/C1[0]/N 1>>".into());
    let d = pinta("listas", "/Shading<</S<</ShadingType 2/ColorSpace/DeviceRGB/Coords[0 0 64 0]/Function 5 0 R>>>>", "/S sh 1 0 0 rg 0 0 32 64 re f", &o);
    es(d.en(10, 30), ROJO);
}

/// Formularios que se llaman unos a otros tres veces, en sitios que casi son el mismo: serían más de un trillón.
#[test]
fn formularios_sin_fin() {
    let mut o: Vec<String> = (0..38)
        .map(|i| form(&format!("/Resources<</XObject<</F {} 0 R>>>>", 6 + i), &format!("/F Do q 1 0 0 1 0 .00{} cm /F Do Q q 1 0 0 1 .0007 0 cm /F Do Q", i % 7 + 1)))
        .collect();
    o.push(form("", "1 0 0 rg 10 10 40 40 re f"));
    let d = pinta("sin_fin", "/XObject<</F 5 0 R>>", "/F Do", &o);
    es(d.en(30, 30), ROJO);
    es(d.en(5, 30), BLANCO);
}

/// Páginas que citan miles de veces los mismos espacios, 16 megas cada vez.
#[test]
fn contenidos_en_blanco() {
    let blancos = flujo("/Filter[/ASCIIHexDecode/RunLengthDecode]", &"8120".repeat((16 << 20) / 128));
    let doc = abre(
        "blancos",
        &[
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Count 1/Kids[3 0 R]/MediaBox[0 0 64 64]>>".into(),
            format!("<</Type/Page/Parent 2 0 R/Contents[6 0 R {} 4 0 R]>>", "5 0 R ".repeat(20_000)),
            flujo("", "0 0 64 64 re f"),
            blancos,
            flujo("", "1 0 0 rg"),
        ],
    );
    es(dibuja(&doc).en(30, 30), ROJO);
}

/// Una lista de guiones larguísima, puesta muchas veces y usada con muchos grosores.
#[test]
fn guiones_larguisimos() {
    let r = format!("/ExtGState<</G<</D[[{}]0]>>>>", "8 24 ".repeat(30_000));
    let s: String = (0..1500).map(|i| format!("{} {} w 0 30 m 64 30 l S ", "/G gs ".repeat(60), 20.0 + i as f64 * 0.001)).collect();
    let d = pinta("guiones", &r, format!("1 0 0 RG {s}"), &NADA);
    es(d.en(4, 30), ROJO);
    es(d.en(20, 30), BLANCO);
    es(d.en(36, 30), ROJO);
}

/// De una imagen sin datos no se pinta nada, diga lo que diga que mide. Con unos pocos, lo que falta va a cero.
#[test]
fn imagenes_sin_datos() {
    let con = |lado: usize, zoom: f64, datos: &str| {
        let im = flujo(&format!("/Type/XObject/Subtype/Image/Width {lado}/Height {lado}/BitsPerComponent 8/ColorSpace/DeviceGray/Filter/ASCIIHexDecode"), datos);
        pinta("sin_datos", "/XObject<</I 5 0 R>>", format!("1 0 0 rg 0 0 64 64 re f {zoom} 0 0 {zoom} 0 0 cm /I Do"), &[im]).en(30, 30)
    };
    es(con(1 << 26, 1e8, ">"), ROJO);
    es(con(1 << 26, 64.0, "FF FF>"), [0; 3]);
    es(con(2, 64.0, "FF FF>"), [0; 3]);
}
