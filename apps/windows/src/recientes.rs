//! Los últimos documentos abiertos y por dónde iba cada uno, en %APPDATA%\Folium\recientes.txt.
use std::path::{Path, PathBuf};

const MAX: usize = 200;

pub struct Recientes {
    /// Ruta, página y parte de la página; el último primero.
    pub v: Vec<(PathBuf, usize, f64)>,
}

fn sitio() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Folium").join("recientes.txt"))
}

impl Recientes {
    pub fn lee() -> Recientes {
        let t = sitio().and_then(|s| std::fs::read_to_string(s).ok()).unwrap_or_default();
        let una = |l: &str| {
            let mut c = l.splitn(3, '\t');
            let (p, f, r) = (c.next()?, c.next()?, c.next()?);
            Some((PathBuf::from(r), p.parse().ok()?, f.parse().ok()?))
        };
        Recientes { v: t.lines().filter_map(una).collect() }
    }
    pub fn donde(&self, r: &Path) -> Option<(usize, f64)> {
        self.v.iter().find(|x| x.0 == r).map(|x| (x.1, x.2))
    }
    pub fn apunta(&mut self, r: &Path, pagina: usize, parte: f64) {
        self.v.retain(|x| x.0 != r);
        self.v.insert(0, (r.to_path_buf(), pagina, parte));
        self.v.truncate(MAX);
        let Some(s) = sitio() else { return };
        let _ = std::fs::create_dir_all(s.parent().unwrap());
        let t: String = self.v.iter().map(|(r, p, f)| format!("{p}\t{f:.4}\t{}\n", r.display())).collect();
        // a otro fichero y luego se cambia, para no quedarse a medias
        let n = s.with_extension("nuevo");
        if std::fs::write(&n, t).is_ok() {
            let _ = std::fs::rename(&n, &s);
        }
    }
}
