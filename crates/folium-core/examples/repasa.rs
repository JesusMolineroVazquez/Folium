//! `cargo run --release -p folium-core --example repasa -- CARPETA FICHERO.pdf...`
//!
//! Anota, rellena, guarda y vuelve a abrir cada documento, y comprueba que lo guardado se ve igual que lo que había en memoria, que lo
//! de antes sigue estando byte a byte y que al deshacer todo se vuelve al principio. Deja en CARPETA lo guardado, para abrirlo con
//! otros programas.
use folium_core::anota::{self, Clase, Escala, Estilo};
use folium_core::data::abrir;
use folium_core::doc::Doc;
use folium_core::formulario::{self, Tipo, Valor};
use folium_core::hoja::{con_pila, texto, Formato, Hoja, M};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

fn pinta(doc: &Doc, p: usize) -> Option<(f64, f64, Vec<u8>)> {
    let h = Hoja::new(doc, p, None)?;
    let e = 400.0 / h.ancho.max(h.alto).max(1.0);
    let (w, a) = (((h.ancho * e) as usize).max(1), ((h.alto * e) as usize).max(1));
    let mut b = vec![0u8; w * a * 3];
    h.dibuja_con(doc, &M::new(e, 0.0, 0.0, e, 0.0, 0.0), w, a, &mut b, w * 3, Formato::Rgb, None);
    Some((h.ancho, h.alto, b))
}
fn repasa(f: &str, sale: &Path) -> Result<String, String> {
    let clave = std::env::var("CLAVE").unwrap_or_default();
    let datos = std::fs::read(f).map_err(|e| e.to_string())?;
    let abre = |f: &Path| abrir(f).map_err(|e| e.to_string()).and_then(|d| Doc::open(d, clave.as_bytes()).map_err(|e| format!("no abre: {e}")));
    let Ok(doc) = abre(Path::new(f)) else { return Ok("no se abre".into()) };
    let n = doc.num_paginas();
    if n == 0 {
        return Ok("sin páginas".into());
    }
    let p = if n > 2 { 1 } else { 0 };
    let Some(antes) = pinta(&doc, p) else { return Ok("página sin dibujar".into()) };
    let (w, h) = (antes.0 as f32, antes.1 as f32);
    let e = |r, v, a, grosor, rotulador| Estilo { color: [r, v, a], grosor, rotulador, autor: "Ñandú".into() };
    let mut hechas = 0;
    if anota::pon_nota(&doc, p, w * 0.8, h * 0.1, "Una nota\ncon €", &e(255, 200, 0, 1.0, false)).is_none() {
        return Ok("páginas que no se pueden cambiar".into());
    }
    let t = texto(&doc, p).ok_or("sin texto")?;
    let m = t.largo();
    for (c, k) in [Clase::Resaltado, Clase::Subrayado, Clase::Tachado].into_iter().zip(1..) {
        let (a, b) = t.palabra((m * k / 4).min(m.saturating_sub(1)));
        let v = t.cajas(a, b);
        if m > 0 && !v.is_empty() {
            hechas += anota::sobre_texto(&doc, p, c, &v, "¿por qué?", &e(255, 210, 0, 1.0, false)).ok_or("no marca")?.paginas.len();
        }
    }
    let trazo = |x: f32| (0..20).map(|i| [x + i as f32 * w / 80.0, h * 0.5 + (i as f32).sin() * h / 20.0]).collect::<Vec<_>>();
    let d = anota::dibuja(&doc, p, &[trazo(w * 0.1)], &e(200, 0, 0, 2.0, false), None).ok_or("no dibuja")?;
    let d = anota::dibuja(&doc, p, &[trazo(w * 0.4)], &e(200, 0, 0, 2.0, false), Some(d.id)).ok_or("no sigue")?;
    anota::firma(&doc, p, &[trazo(0.0), trazo(10.0)], [w * 0.5, h * 0.8, w * 0.9, h * 0.9], &e(0, 0, 90, 1.5, false)).ok_or("no firma")?;
    anota::pon_texto(&doc, p, w * 0.1, h * 0.2, "Ñandú, 2 €\nX", &e(0, 0, 160, h / 40.0, false)).ok_or("no escribe")?;
    let esquinas = |k: f32| [[w * k, h * 0.6], [w * (k + 0.15), h * 0.72]];
    for (c, k) in [Clase::Flecha, Clase::Recuadro, Clase::Nube].into_iter().zip([0.1, 0.35, 0.6]) {
        anota::figura(&doc, p, c, &esquinas(k), &e(220, 30, 30, h / 400.0, false)).ok_or(format!("no pone {c:?}"))?;
    }
    let cota = Escala::de_cota(&doc, p, [0.0, 0.0], [w, 0.0], "12,5 m").ok_or("no hay escala")?;
    let [a, b] = esquinas(0.1);
    anota::mide(&doc, p, Clase::Distancia, &[[a[0], a[1] - h * 0.2], [b[0], b[1] - h * 0.2]], &cota, &e(0, 110, 60, h / 600.0, false)).ok_or("no mide")?;
    anota::mide(&doc, p, Clase::Area, &[[w * 0.5, h * 0.3], [w * 0.9, h * 0.3], [w * 0.9, h * 0.45], [w * 0.7, h * 0.4]], &cota, &e(0, 110, 60, h / 600.0, false)).ok_or("no mide el área")?;
    hechas += 10;
    let mut rellenos = 0;
    let mut valores = vec![];
    'f: for q in 0..n.min(20) {
        for c in formulario::campos(&doc, q) {
            let v = match &c.tipo {
                Tipo::Texto { .. } => Valor::Texto("Añil (1) €"),
                Tipo::Casilla => Valor::Puesto(!c.puesto),
                Tipo::Redondo { .. } => Valor::Puesto(true),
                Tipo::Lista { opciones, .. } if !opciones.is_empty() => Valor::Elegidas(&[0]),
                _ => continue,
            };
            if c.fijo {
                continue;
            }
            formulario::rellena(&doc, c.id, &v).ok_or(format!("no rellena {c:?}"))?;
            rellenos += 1;
            let d = formulario::campos(&doc, q).into_iter().find(|d| d.id == c.id).ok_or("desaparece un campo")?;
            match &v {
                Valor::Texto(t) => {
                    if !t.starts_with(&d.valor) {
                        return Err(format!("no guarda {c:?}: {d:?}"));
                    }
                }
                Valor::Puesto(s) if d.puesto != *s => return Err(format!("no marca {c:?}: {d:?}")),
                _ => {}
            }
            valores.push((q, c.id));
            if rellenos >= 60 {
                break 'f;
            }
        }
    }
    let valores: Vec<_> = valores.into_iter().filter_map(|(q, id)| formulario::campos(&doc, q).into_iter().find(|d| d.id == id).map(|d| (q, d))).collect();
    let (ahora, lista) = (pinta(&doc, p).ok_or("ya no se dibuja")?, anota::anotaciones(&doc, p));
    if ahora.2 == antes.2 {
        return Err("no se ve nada nuevo".into());
    }
    // guardar y abrir otra vez
    let guarda = |cola: &[u8], que: &str| {
        let g = sale.join(format!("{}{que}.pdf", Path::new(f).file_stem().unwrap().to_string_lossy()));
        std::fs::write(&g, [&datos[..], cola].concat()).map(|()| g).map_err(|e| e.to_string())
    };
    let cola = doc.cola(0);
    let g = guarda(&cola, "")?;
    let d2 = abre(&g)?;
    if d2.num_paginas() != n {
        return Err(format!("tenía {n} páginas y ahora {}", d2.num_paginas()));
    }
    if pinta(&d2, p).is_none_or(|x| x.2 != ahora.2) {
        return Err("lo guardado se ve distinto".into());
    }
    let l2 = anota::anotaciones(&d2, p);
    if format!("{lista:?}") != format!("{l2:?}") {
        return Err(format!("otras anotaciones:\n{lista:?}\n{l2:?}"));
    }
    for (q, c) in &valores {
        if !formulario::campos(&d2, *q).contains(c) {
            return Err(format!("otro valor: {c:?}"));
        }
    }
    // lo guardado se puede volver a cambiar y a guardar
    anota::quita(&d2, p, l2[l2.len() - 1].id).ok_or("no quita")?;
    let g2 = sale.join("tmp").join(g.file_name().unwrap());
    let _ = std::fs::create_dir_all(sale.join("tmp"));
    std::fs::write(&g2, [&std::fs::read(&g).unwrap()[..], &d2.cola(0)].concat()).map_err(|e| e.to_string())?;
    if anota::anotaciones(&abre(&g2)?, p).len() + 1 != l2.len() {
        return Err("no se quita".into());
    }
    let _ = std::fs::remove_file(&g2);
    // un borrador vale para el de antes y para el guardado
    let b = doc.borrador();
    for (f, que) in [(Path::new(f), "original"), (&g, "guardado")] {
        let d3 = abre(f)?;
        d3.aplica(&b).ok_or("no se entiende el borrador")?;
        if pinta(&d3, p).is_none_or(|x| x.2 != ahora.2) {
            return Err(format!("el borrador se ve distinto sobre el {que}"));
        }
    }
    // borrar y deshacer
    anota::quita(&doc, p, d.id).ok_or("no quita el dibujo")?;
    let mut k = 0;
    while doc.deshace().is_some() {
        k += 1;
    }
    if pinta(&doc, p).is_none_or(|x| x.2 != antes.2) || doc.sin_guardar() {
        return Err("no se deshace".into());
    }
    let vacio = doc.cola(cola.len());
    if vacio.len() < cola.len() {
        return Err("la cola encoge".into());
    }
    let d4 = abre(&guarda(&vacio, "-deshecho")?)?;
    if d4.num_paginas() != n || pinta(&d4, p).is_none_or(|x| x.2 != antes.2) {
        return Err("lo deshecho y guardado no es lo de antes".into());
    }
    for _ in 1..k {
        doc.rehace().ok_or("no rehace")?;
    }
    if pinta(&doc, p).is_none_or(|x| x.2 != ahora.2) {
        return Err("no se rehace".into());
    }
    Ok(format!("bien: {hechas} anotaciones y {rellenos} campos"))
}

fn main() {
    let mut a = std::env::args().skip(1);
    let sale = a.next().expect("falta la carpeta");
    let _ = std::fs::create_dir_all(&sale);
    let v: Vec<String> = a.collect();
    let i = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(f) = v.get(i.fetch_add(1, Ordering::Relaxed)) {
                    let r = std::panic::catch_unwind(|| con_pila(|| repasa(f, Path::new(&sale))));
                    match r {
                        Ok(Ok(t)) => println!("{f}: {t}"),
                        Ok(Err(e)) => println!("MAL {f}: {e}"),
                        Err(_) => println!("MAL {f}: revienta"),
                    }
                }
            });
        }
    });
}
