//! Marcar, dibujar, rellenar y guardar, en un documento hecho aquí mismo.
use folium_core::anota::{Clase, Estilo};
use folium_core::formulario::Valor;
use folium_visor::guardar::Pega;
use folium_visor::libro::Libro;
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
