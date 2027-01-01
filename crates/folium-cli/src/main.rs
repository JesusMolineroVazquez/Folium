//! `folium FICHERO.pdf LADO_PX PREFIJO PAGINA [PAGINA...]`
//!
//! Dibuja cada página con el lado mayor a LADO_PX en `PREFIJO_pN.ppm` y cuenta por la salida estándar, en JSON, lo que tarda cada paso.
use folium_core::doc::Doc;
use folium_core::hoja::{Formato, Hoja, M};
use std::io::Write;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

fn txt(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 32 => o.push(' '),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
fn di(s: String) {
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{s}");
    let _ = o.flush();
}
/// Ejecuta `f`; si algo revienta por dentro, lo devuelve como error.
fn a_salvo<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|e| Err(e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or("error interno".into())))
}

/// `folium indice FICHERO.pdf` y `folium enlaces FICHERO.pdf [PAGINA...]`: a dónde se puede ir.
fn sitios(f: &str, enlaces: bool, paginas: &[String]) {
    use folium_core::indice::{self, Destino};
    let doc = a_salvo(|| {
        let d = folium_core::data::abrir(std::path::Path::new(f)).map_err(|e| e.to_string())?;
        folium_core::hoja::con_pila(|| Doc::open(d, b"")).map_err(|e| e.to_string())
    });
    let doc = match doc {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let va = |d: Option<&Destino>| match d {
        None => "-".to_string(),
        Some(Destino::Fuera(u)) => u.clone(),
        Some(Destino::Aqui(s)) => format!("p{} {:?} {:?}", s.pagina + 1, s.x, s.y),
    };
    if !enlaces {
        for e in indice::indice(&doc) {
            di(format!("{}{} [{}]", "  ".repeat(e.nivel), e.titulo, va(e.destino.as_ref())));
        }
        return;
    }
    let v: Vec<usize> = if paginas.is_empty() { (1..=doc.num_paginas()).collect() } else { paginas.iter().filter_map(|p| p.parse().ok()).collect() };
    for p in v {
        for e in indice::enlaces(&doc, p.max(1) - 1) {
            di(format!("p{p} {:?} [{}]", e.caja, va(Some(&e.destino))));
        }
    }
}

/// `folium texto FICHERO.pdf [PAGINA...]`: las letras de esas páginas, o de todas, con un salto de página detrás de cada una.
fn texto(f: &str, paginas: &[String]) {
    let doc = a_salvo(|| {
        let d = folium_core::data::abrir(std::path::Path::new(f)).map_err(|e| e.to_string())?;
        folium_core::hoja::con_pila(|| Doc::open(d, b"")).map_err(|e| e.to_string())
    });
    let doc = match doc {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let v: Vec<usize> = if paginas.is_empty() { (1..=doc.num_paginas()).collect() } else { paginas.iter().filter_map(|p| p.parse().ok()).collect() };
    let mut o = std::io::stdout().lock();
    for p in v {
        match a_salvo(|| p.checked_sub(1).and_then(|p| folium_core::hoja::texto(&doc, p)).ok_or("no existe esa página".into())) {
            Ok(t) => {
                let _ = write!(o, "{}\n\x0C", t.cadena(0, t.largo()));
            }
            Err(e) => eprintln!("{p}: {e}"),
        }
    }
    let _ = o.flush();
    std::process::exit(0);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() > 2 && a[1] == "texto" {
        return texto(&a[2], &a[3..]);
    }
    if a.len() > 2 && (a[1] == "indice" || a[1] == "enlaces") {
        return sitios(&a[2], a[1] == "enlaces", &a[3..]);
    }
    if a.len() < 5 {
        eprintln!("uso: folium FICHERO.pdf LADO_PX PREFIJO PAGINA [PAGINA...]");
        std::process::exit(2);
    }
    if std::env::var_os("FOLIUM_PANICO").is_none() {
        std::panic::set_hook(Box::new(|_| {}));
    }
    di(format!("{{\"paso\":\"motor\",\"nombre\":\"Folium\",\"version\":{}}}", txt(env!("CARGO_PKG_VERSION"))));
    // para probar el modo noche de las aplicaciones
    let noche = std::env::var_os("FOLIUM_NOCHE").is_some();
    let lado: usize = a[2].parse().unwrap_or(800).clamp(1, 32768);
    let t = Instant::now();
    let doc = a_salvo(|| {
        let d = folium_core::data::abrir(std::path::Path::new(&a[1])).map_err(|e| e.to_string())?;
        let d = folium_core::hoja::con_pila(|| Doc::open(d, b"")).map_err(|e| e.to_string())?;
        let n = d.num_paginas();
        Ok((d, n))
    });
    let (doc, n) = match doc {
        Ok(x) => x,
        Err(e) => {
            di(format!("{{\"paso\":\"abrir\",\"error\":{}}}", txt(&e)));
            return;
        }
    };
    di(format!("{{\"paso\":\"abrir\",\"s\":{:.6},\"paginas\":{n}}}", t.elapsed().as_secs_f64()));
    for p in &a[4..] {
        let k: usize = p.parse().unwrap_or(0);
        let t = Instant::now();
        let r = a_salvo(|| {
            let h = k.checked_sub(1).and_then(|k| Hoja::new(&doc, k, None)).ok_or("no existe esa página")?;
            let leer = t.elapsed().as_secs_f64();
            let (w, a) = if h.ancho >= h.alto { (lado, (lado as f64 * h.alto / h.ancho + 0.5) as usize) } else { ((lado as f64 * h.ancho / h.alto + 0.5) as usize, lado) };
            let (w, a) = (w.max(1), a.max(1));
            let mut b = vec![0u8; w * a * 3];
            let m = M::new(w as f64 / h.ancho, 0.0, 0.0, a as f64 / h.alto, 0.0, 0.0);
            h.dibuja_con(&doc, &m, w, a, &mut b, w * 3, Formato::Rgb, None);
            if noche {
                h.anochece_con(&doc, &m, w, a, &mut b, w * 3, Formato::Rgb, None);
            }
            Ok((h.ancho, h.alto, w, a, b, leer))
        });
        let s = t.elapsed().as_secs_f64();
        match r {
            Ok((pw, ph, w, h, b, leer)) => {
                let f = format!("{}_p{k}.ppm", a[3]);
                let g = std::fs::File::create(&f).and_then(|mut o| {
                    write!(o, "P6\n{w} {h}\n255\n")?;
                    o.write_all(&b)
                });
                match g {
                    Ok(()) => di(format!("{{\"paso\":\"pagina\",\"n\":{k},\"s\":{s:.6},\"leer\":{leer:.6},\"pt\":[{pw:.3},{ph:.3}],\"px\":[{w},{h}]}}")),
                    Err(e) => di(format!("{{\"paso\":\"pagina\",\"n\":{k},\"error\":{}}}", txt(&e.to_string()))),
                }
            }
            Err(e) => di(format!("{{\"paso\":\"pagina\",\"n\":{k},\"error\":{}}}", txt(&e))),
        }
    }
    let _ = std::io::stdout().flush();
    // el sistema recoge la memoria más deprisa que nosotros
    std::process::exit(0);
}
