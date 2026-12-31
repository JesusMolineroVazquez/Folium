//! Abre documentos y mide sus páginas, como hace la aplicación en segundo plano: tiempo y memoria.
fn memoria() -> usize {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let l = s.lines().find(|l| l.starts_with("VmRSS")).unwrap_or("");
    l.split_whitespace().nth(1).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0) / 1024
}
fn main() {
    for a in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let l = match folium_visor::libro::Libro::abrir(a.as_ref(), "") {
            Ok(l) => l,
            Err(e) => {
                println!("{a}: {e:?}");
                continue;
            }
        };
        let (t1, m1) = (t.elapsed(), memoria());
        let s: f64 = l.todas_las_medidas(|| true).iter().map(|m| m.1 as f64).sum();
        println!("{a}: {} páginas, abrir {t1:.1?} {m1} MB, medir {:.1?} {} MB, alto {s:.0}", l.paginas(), t.elapsed() - t1, memoria());
    }
}
