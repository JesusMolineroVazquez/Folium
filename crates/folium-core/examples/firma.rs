//! `firma ver FICHERO...` cuenta las firmas de cada documento; `firma pon FICHERO SALIDA CLAVE.pem CERT.der... ` firma con openssl.
//! `CLAVE` en el entorno es la contraseña del documento; `VISIBLE=1`, que la firma se vea; `ANOTA=1`, que antes ponga una nota.
use folium_core::anota::{self, Estilo};
use folium_core::data::abrir;
use folium_core::doc::Doc;
use folium_core::firma;
use std::path::Path;
use std::process::Command;

fn abre(f: &str) -> Result<Doc, String> {
    Doc::open(abrir(Path::new(f)).map_err(|e| e.to_string())?, std::env::var("CLAVE").unwrap_or_default().as_bytes()).map_err(|e| e.to_string())
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a[0] == "ver" {
        for f in &a[1..] {
            let Ok(d) = abre(f) else { continue };
            for x in firma::firmas(&d) {
                println!("{f}: {:?} {:?} «{}» de «{}» hora {:?} sello {:?} hasta {} de {} cadena {} permiso {:?}", x.estado, x.despues, x.quien, x.emisor, x.hora, x.sello, x.hasta, d.largo(), x.cadena.len(), firma::permiso(&d));
            }
        }
        return;
    }
    let d = abre(&a[1]).unwrap();
    let e = Estilo { color: [0, 0, 120], grosor: 1.5, ..Default::default() };
    if std::env::var("ANOTA").is_ok() {
        anota::pon_nota(&d, 0, 100.0, 100.0, "nota", &e).unwrap();
    }
    let cadena: Vec<Vec<u8>> = a[4..].iter().map(|c| std::fs::read(c).unwrap()).collect();
    let trazos = vec![(0..40).map(|i| [i as f32 / 39.0, 0.5 + 0.5 * (i as f32 * 0.7).sin()]).collect::<Vec<_>>()];
    let ve = std::env::var("VISIBLE").is_ok();
    let campo = folium_core::formulario::campos(&d, 0).into_iter().find(|c| c.tipo == folium_core::formulario::Tipo::Firma { firmada: false }).map(|c| c.id);
    let p = firma::Pedido {
        cadena: &cadena,
        campo,
        sitio: ve.then_some((0, [200.0, 300.0, 420.0, 370.0])),
        letrero: "Firmado digitalmente por\nÁLVARO ÑÍGUEZ PRUEBAS - 00000000T\nFecha: 02/01/2027 12:34:00 +01:00",
        mano: Some((&trazos, 2.0, &e)),
        motivo: "Conforme (sí)",
        lugar: "León",
        hora: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64,
        huso: 60,
    };
    let f = firma::prepara(&d, &p).unwrap();
    let t = format!("{}.tbs", a[2]);
    std::fs::write(&t, f.por_firmar()).unwrap();
    let s = Command::new("openssl").args(["dgst", "-sha256", "-sign", &a[3], &t]).output().unwrap().stdout;
    let _ = std::fs::remove_file(&t);
    let mal = s.iter().map(|b| b ^ 1).collect::<Vec<_>>();
    assert!(firma::prepara(&d, &p).unwrap().acaba(&mal).is_err());
    let cola = f.acaba(&s).unwrap();
    std::fs::write(&a[2], [&std::fs::read(&a[1]).unwrap()[..], &cola].concat()).unwrap();
}
