//! Marcar, dibujar, rellenar y guardar, en un documento hecho aquí mismo.
use folium_core::anota::{self, Clase, Estilo};
use folium_core::formulario::Valor;
use folium_visor::guardar::Pega;
use folium_visor::libro::Libro;
use folium_visor::notas::Notas;
use folium_visor::vista::Vista;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const S: &str = "BT /F 20 Tf 20 250 Td (Hola mundo) Tj ET";

fn fichero(nombre: &str) -> PathBuf {
    let objetos = [
        "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[6 0 R]/DA(/Helv 0 Tf 0 g)>>>>".to_string(),
        "<</Type/Pages/Count 2/Kids[3 0 R 7 0 R]/MediaBox[0 0 300 300]>>".into(),
        "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>/Annots[6 0 R]>>".into(),
        format!("<</Length {}>>stream\n{S}\nendstream", S.len()),
        "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
        "<</Type/Annot/Subtype/Widget/FT/Tx/T(nombre)/Rect[20 100 200 120]/P 3 0 R>>".into(),
        "<</Type/Page/Parent 2 0 R>>".into(),
    ];
    let mut d = "%PDF-1.7\n".to_string();
    let mut t = format!("xref\n0 {}\n0000000000 65535 f \n", objetos.len() + 1);
    for (i, o) in objetos.iter().enumerate() {
        t += &format!("{:010} 00000 n \n", d.len());
        d += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let x = d.len();
    d += &format!("{t}trailer<</Root 1 0 R/Size {}>>\nstartxref\n{x}\n%%EOF\n", objetos.len() + 1);
    let f = std::env::temp_dir().join(format!("folium-{nombre}-{}.pdf", std::process::id()));
    std::fs::write(&f, d).unwrap();
    f
}
fn vista(f: &Path) -> Vista {
    let mut v = Vista::nueva(Arc::new(Libro::abrir(f, "").unwrap()), 1.0, 64 << 20, Arc::new(|| {}));
    v.medida(318, 300);
    v
}
/// Pinta hasta que esté todo.
fn pinta(v: &mut Vista) -> Vec<u32> {
    let mut b = vec![0; 318 * 300];
    while !v.pinta(&mut b) || v.libro.encima_hecho(0).is_none() || v.libro.texto_hecho(0).is_none() {
        std::thread::sleep(Duration::from_millis(1));
    }
    v.pinta(&mut b);
    b
}
fn lapiz() -> Estilo {
    Estilo { color: [255, 0, 0], grosor: 6.0, ..Default::default() }
}
fn escribe(f: &Path) -> File {
    File::options().read(true).write(true).open(f).unwrap()
}

#[test]
fn marcar_dibujar_y_deshacer() {
    let f = fichero("encima");
    let mut v = vista(&f);
    let antes = pinta(&mut v);
    // un trazo se ve mientras se hace, y igual cuando ya está puesto
    assert!(v.empieza_trazo(50.0, 130.0, &lapiz()));
    v.sigue_trazo(150.0, 130.0);
    let mut b = vec![0; 318 * 300];
    v.pinta(&mut b);
    assert_eq!(b[130 * 318 + 100], 0xFFFF0000);
    assert!(v.acaba_trazo());
    v.pinta(&mut b);
    assert_eq!(b[130 * 318 + 100], 0xFFFF0000);
    assert_eq!(pinta(&mut v)[130 * 318 + 100], 0xFFFF0000);
    // el siguiente es del mismo dibujo
    v.empieza_trazo(50.0, 150.0, &lapiz());
    v.sigue_trazo(150.0, 150.0);
    assert!(v.acaba_trazo());
    let n = &v.libro.encima(0).notas;
    assert_eq!((n.len(), n[0].trazos.len()), (1, 2));
    // y se borran de uno en uno
    assert!(v.borra_en(100.0, 130.0) && !v.borra_en(100.0, 130.0));
    assert_eq!(v.libro.encima(0).notas[0].trazos.len(), 1);

    assert!(v.coge_mas(40.0, 50.0, false));
    assert!(v.marca_seleccion(Clase::Resaltado, &Estilo { color: [255, 220, 0], ..Default::default() }));
    assert!(v.seleccion().is_none());
    pinta(&mut v);
    assert_eq!(v.nota_en(40.0, 50.0).unwrap().1.clase, Clase::Resaltado);

    while v.deshace(true) {}
    assert!(!v.libro.sin_guardar());
    assert!(pinta(&mut v) == antes);
    assert!(v.deshace(false) && v.libro.sin_guardar());
    let _ = std::fs::remove_file(&f);
}
#[test]
fn guardar() {
    let f = fichero("guardar");
    let original = std::fs::read(&f).unwrap();
    let v = vista(&f);
    let l = &v.libro;
    // sin cambios no se escribe nada
    l.guarda(&mut escribe(&f)).unwrap();
    assert_eq!(std::fs::read(&f).unwrap(), original);

    let c = l.encima(0).campos[0].clone();
    assert!(l.rellena(c.id, &Valor::Texto("Ana")) && l.sin_guardar());
    l.guarda(&mut escribe(&f)).unwrap();
    assert!(!l.sin_guardar());
    let uno = std::fs::read(&f).unwrap();
    assert!(uno.starts_with(&original));
    assert_eq!(Libro::abrir(&f, "").unwrap().encima(0).campos[0].valor, "Ana");

    // lo que se cambia después de guardar se recupera sobre el fichero ya guardado
    l.rellena(c.id, &Valor::Texto("Ana María"));
    let (huella, borrador) = (l.huella(), l.doc().borrador());
    let otro = Libro::abrir(&f, "").unwrap();
    assert_eq!(otro.huella(), huella);
    assert!(otro.aplica(&borrador) && otro.sin_guardar());
    assert_eq!(otro.encima(0).campos[0].valor, "Ana María");
    l.deshace().unwrap();

    // se puede deshacer después de guardar, y volver a guardar: no quedan restos
    l.deshace().unwrap();
    assert!(l.sin_guardar());
    l.guarda(&mut escribe(&f)).unwrap();
    let dos = std::fs::read(&f).unwrap();
    assert!(dos.starts_with(&original) && dos.len() >= uno.len() && dos.ends_with(b"%%EOF\n"));
    assert_eq!(Libro::abrir(&f, "").unwrap().encima(0).campos[0].valor, "");

    // una copia lleva los cambios y el de aquí se queda como está
    l.rellena(c.id, &Valor::Texto("Eva"));
    let g = f.with_extension("copia.pdf");
    l.copia_en(&g, None).unwrap();
    assert_eq!(Libro::abrir(&g, "").unwrap().encima(0).campos[0].valor, "Eva");
    assert_eq!(std::fs::read(&f).unwrap(), dos);

    // si otro programa lo ha tocado, no se escribe
    std::fs::write(&f, [&dos[..], b"algo"].concat()).unwrap();
    assert_eq!(l.guarda(&mut escribe(&f)), Err(Pega::Otro));
    let mut otro = dos.clone();
    otro[30] ^= 1;
    std::fs::write(&f, &otro).unwrap();
    assert_eq!(l.guarda(&mut escribe(&f)), Err(Pega::Otro));
    assert_eq!(std::fs::read(&f).unwrap(), otro);
    assert!(l.sin_guardar());
    for f in [f, g] {
        let _ = std::fs::remove_file(f);
    }
}

/// Una figura se ve mientras se hace, igual cuando ya está puesta, y la goma se la lleva.
#[test]
fn figuras_y_medidas() {
    let f = fichero("figuras");
    let mut v = vista(&f);
    let antes = pinta(&mut v);
    let en = |b: &[u32], x: usize, y: usize| b[y * 318 + x];
    assert!(v.empieza_figura(50.0, 130.0, Clase::Recuadro, &lapiz()));
    v.sigue_figura(150.0, 200.0, false);
    let mut b = vec![0; 318 * 300];
    v.pinta(&mut b);
    assert_eq!((en(&b, 100, 130), en(&b, 50, 160)), (0xFFFF0000, 0xFFFF0000));
    assert!(v.pon_figura(None).is_some() && v.figura().is_none());
    v.pinta(&mut b);
    assert_eq!(en(&b, 100, 130), 0xFFFF0000);
    assert_eq!(en(&pinta(&mut v), 100, 130), 0xFFFF0000);
    assert!(!v.borra_en(100.0, 160.0) && v.borra_en(100.0, 131.0));
    assert!(pinta(&mut v) == antes);
    // sin escala no se mide; con ella, lo casi derecho se pone derecho
    let (i, p) = (0, [41.0, 130.0]);
    assert!(v.libro.escala_en(i, p).is_none());
    assert!(v.empieza_figura(50.0, 130.0, Clase::Distancia, &lapiz()));
    v.sigue_figura(150.0, 131.0, false);
    let (_, _, q) = v.figura().unwrap();
    assert_eq!(q[0][1], q[1][1]);
    assert!(!v.libro.pon_escala(i, [q[0], q[1]], "4 m", false).unwrap().coma && !v.libro.pon_escala(i, [q[0], q[1]], "4.0 m", true).unwrap().coma);
    let e = v.libro.pon_escala(i, [q[0], q[1]], "4 m", true).unwrap();
    assert_eq!(v.libro.escala_en(i, p), Some(e.clone()));
    let (i, id) = v.pon_figura(Some(&e)).unwrap();
    assert_eq!(v.nota(i, id).unwrap().texto, "4,00 m");
    // un área se cierra volviendo al primer punto
    assert!(v.empieza_figura(50.0, 50.0, Clase::Area, &lapiz()));
    for (x, y, sigue) in [(150.0, 50.0, true), (150.0, 100.0, true), (52.0, 51.0, false)] {
        v.sigue_figura(x, y, false);
        assert_eq!(v.fija_punto(), sigue);
    }
    assert_eq!(v.figura().unwrap().2.len(), 3);
    let (i, id) = v.pon_figura(Some(&e)).unwrap();
    assert!(v.nota(i, id).unwrap().texto.starts_with("4,0"), "{:?}", v.nota(i, id));
    let _ = std::fs::remove_file(&f);
}
#[test]
fn lista_de_notas() {
    let f = fichero("lista");
    let v = vista(&f);
    let l = v.libro.clone();
    let q = l.texto(0).cajas(0, 4);
    l.cambia(|d| anota::sobre_texto(d, 0, Clase::Resaltado, &q, "", &lapiz())).unwrap();
    l.cambia(|d| anota::pon_nota(d, 1, 50.0, 50.0, "mira esto", &lapiz())).unwrap();
    let n = Notas::nuevas(l.clone(), Arc::new(|| {}));
    while !n.fin() {
        std::thread::sleep(Duration::from_millis(1));
    }
    let dice = |n: &Notas| n.filas().iter().map(|f| (f.pagina, f.clase, f.texto.clone())).collect::<Vec<_>>();
    assert_eq!(dice(&n), [(0, Clase::Resaltado, "Hola".to_string()), (1, Clase::Nota, "mira esto".into())]);
    assert!(!n.al_dia());
    l.cambia(|d| anota::pon_texto(d, 1, 50.0, 20.0, "Ana", &lapiz())).unwrap();
    assert!(n.al_dia());
    assert_eq!(dice(&n)[1..], [(1, Clase::Letrero, "Ana".to_string()), (1, Clase::Nota, "mira esto".into())]);
    l.deshace();
    l.deshace();
    assert!(n.al_dia() && n.filas().len() == 1);
    let _ = std::fs::remove_file(&f);
}

/// Unas páginas de un documento y una foto, en un fichero nuevo.
#[test]
fn paginas_sueltas() {
    use folium_visor::paginas::{escribe_en, se_pierde, Suelta};
    // de una foto solo hace falta la cabecera: 40 por 30, en gris
    let jpeg = [0xFF, 0xD8, 0xFF, 0xC0, 0, 11, 8, 0, 30, 0, 40, 1, 1, 0x11, 0, 0xFF, 0xD9];
    let l = Arc::new(Libro::de_foto(jpeg.to_vec()).unwrap());
    assert_eq!(l.paginas(), 1);
    assert!(Libro::de_foto(b"no es una foto".to_vec()).is_none());
    let v: Vec<Suelta> = (0..3).map(|giro| Suelta { libro: l.clone(), pagina: 0, giro }).collect();
    assert_eq!(se_pierde(&v), (false, false));
    let r = std::env::temp_dir().join(format!("folium-sueltas-{}.pdf", std::process::id()));
    let van = std::sync::atomic::AtomicUsize::new(0);
    escribe_en(&v, &r, &|_| van.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 9).unwrap();
    let n = Libro::abrir(&r, "").unwrap();
    assert_eq!((n.paginas(), van.into_inner()), (3, 3));
    let (a, b) = (n.medidas(0), n.medidas(1));
    assert!((a.0 - b.1).abs() < 0.01 && (a.1 - b.0).abs() < 0.01);
    // dejarlo a medias no estropea lo que había
    assert!(escribe_en(&v[..1], &r, &|_| false).is_err());
    assert_eq!(Libro::abrir(&r, "").unwrap().paginas(), 3);
    let _ = std::fs::remove_file(r);
}
