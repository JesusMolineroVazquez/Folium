//! `cargo run --release -p folium-core --example monta -- CARPETA FICHERO...`
//!
//! Hace con cada documento otro que tiene sus páginas al revés, y comprueba que cada una se ve igual que antes, que dice lo mismo y que
//! sus enlaces siguen yendo a las mismas. También uno con solo la primera, y al final los une todos. Los JPEG van como fotos.
use folium_core::data::abrir;
use folium_core::doc::Doc;
use folium_core::hoja::{con_pila, texto, Formato, Hoja, M};
use folium_core::indice::{enlaces, indice, Destino};
use folium_core::monta::{monta, Foto, Pieza};
use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// Las páginas que se miran de cada uno.
const TOPE: usize = 30;

fn pinta(doc: &Doc, p: usize) -> Option<(f64, f64, Vec<u8>)> {
    let h = Hoja::new(doc, p, None)?;
    let e = 300.0 / h.ancho.max(h.alto).max(1.0);
    let (w, a) = (((h.ancho * e) as usize).max(1), ((h.alto * e) as usize).max(1));
    let mut b = vec![0u8; w * a * 3];
    h.dibuja_con(doc, &M::new(e, 0.0, 0.0, e, 0.0, 0.0), w, a, &mut b, w * 3, Formato::Rgb, None);
    Some((h.ancho, h.alto, b))
}
fn abre(f: &Path) -> Result<Doc, String> {
    abrir(f).map_err(|e| e.to_string()).and_then(|d| Doc::open(d, b"").map_err(|e| format!("no abre: {e}")))
}
fn escribe(f: &Path, v: &[Pieza]) -> Result<Doc, String> {
    let mut s = BufWriter::new(File::create(f).map_err(|e| e.to_string())?);
    monta(v, &mut s, &|_| true).map_err(|e| format!("no se hace: {e}"))?;
    drop(s);
    abre(f)
}
fn mira(f: &str, sale: &Path) -> Result<String, String> {
    let Ok(doc) = abre(Path::new(f)) else { return Ok("no se abre".into()) };
    let n = doc.num_paginas().min(TOPE);
    if n == 0 {
        return Ok("sin páginas".into());
    }
    let nombre = Path::new(f).file_stem().unwrap().to_string_lossy().into_owned();
    let v: Vec<Pieza> = (0..n).rev().map(|pagina| Pieza::Pagina { doc: &doc, pagina, giro: 0 }).collect();
    let otro = escribe(&sale.join(format!("{nombre}.pdf")), &v)?;
    if otro.num_paginas() != n {
        return Err(format!("eran {n} páginas y son {}", otro.num_paginas()));
    }
    let hojas = |d: &Doc| indice(d).iter().filter(|e| matches!(&e.destino, Some(Destino::Aqui(s)) if d.num_paginas() == n || s.pagina < n)).count();
    if hojas(&doc) != hojas(&otro) {
        return Err(format!("el índice iba a {} sitios y va a {}", hojas(&doc), hojas(&otro)));
    }
    for i in 0..n {
        let j = n - 1 - i;
        if pinta(&doc, i) != pinta(&otro, j) {
            return Err(format!("la página {} se ve distinta", i + 1));
        }
        let (a, b) = (texto(&doc, i).map(|t| t.cadena(0, usize::MAX)), texto(&otro, j).map(|t| t.cadena(0, usize::MAX)));
        if a != b {
            return Err(format!("la página {} dice otra cosa", i + 1));
        }
        // los que van a una página que no está dejan de ser enlaces
        let van = |d: &Doc, i: usize, al_reves: bool| {
            let mut v = vec![];
            for e in enlaces(d, i) {
                match e.destino {
                    Destino::Aqui(s) if s.pagina < n => v.push((e.caja, if al_reves { n - 1 - s.pagina } else { s.pagina }, s.y.map(|y| y.round()), String::new())),
                    Destino::Fuera(t) => v.push((e.caja, 0, None, t)),
                    _ => {}
                }
            }
            v
        };
        // «la siguiente» y «la última» ya no son las mismas
        let (a, b) = (van(&doc, i, false), van(&otro, j, true));
        if a.iter().any(|a| !b.contains(a)) && !std::fs::read(f).is_ok_and(|d| d.windows(6).any(|w| w == b"/Named")) {
            return Err(format!("los enlaces de la página {} van a otro sitio", i + 1));
        }
    }
    let uno = escribe(&sale.join(format!("{nombre}-1.pdf")), &v[n - 1..])?;
    if pinta(&uno, 0) != pinta(&doc, 0) {
        return Err("la primera, sola, se ve distinta".into());
    }
    Ok(format!("bien: {n} páginas"))
}

fn main() {
    let mut a = std::env::args().skip(1);
    let sale = PathBuf::from(a.next().expect("falta la carpeta"));
    let _ = std::fs::create_dir_all(&sale);
    let (fotos, v): (Vec<String>, Vec<String>) = a.partition(|f| f.ends_with(".jpg"));
    let (i, bien) = (AtomicUsize::new(0), Mutex::new(vec![]));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(f) = v.get(i.fetch_add(1, Ordering::Relaxed)) {
                    match std::panic::catch_unwind(|| con_pila(|| mira(f, &sale))) {
                        Ok(Ok(t)) => {
                            println!("{f}: {t}");
                            if t.starts_with("bien") {
                                bien.lock().unwrap().push(f.clone());
                            }
                        }
                        Ok(Err(e)) => println!("MAL {f}: {e}"),
                        Err(_) => println!("MAL {f}: revienta"),
                    }
                }
            });
        }
    });
    let mut bien = bien.into_inner().unwrap();
    bien.sort();
    let docs: Vec<Doc> = bien.iter().take(100).filter_map(|f| abre(Path::new(f)).ok()).collect();
    let fotos: Vec<Foto> = fotos.iter().filter_map(|f| Foto::de_jpeg(std::fs::read(f).ok()?)).collect();
    let v: Vec<Pieza> = docs.iter().map(|doc| Pieza::Pagina { doc, pagina: 0, giro: 0 }).chain(fotos.iter().map(|foto| Pieza::Foto { foto, giro: 0 })).collect();
    let todos = escribe(&sale.join("todos.pdf"), &v).unwrap();
    let mal = docs.iter().enumerate().filter(|(i, d)| pinta(d, 0) != pinta(&todos, *i)).map(|(i, _)| &bien[i]).collect::<Vec<_>>();
    println!("{} unidas, {} distintas: {mal:?}", v.len(), mal.len());
}
