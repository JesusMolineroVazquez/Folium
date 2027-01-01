//! Lo que se recuerda de una vez para otra, en %APPDATA%\Folium: los últimos documentos y por dónde iba cada uno, en `recientes.txt`,
//! y cómo gusta verlos, en `ajustes.txt`.
use std::path::{Path, PathBuf};

const MAX: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct Uno {
    pub ruta: PathBuf,
    /// Lo que había arriba de la ventana: la página y qué parte de ella.
    pub pagina: usize,
    pub parte: f64,
    /// La página que se estaba leyendo, y cuántas tiene. Cero si no se sabe: las primeras versiones no lo apuntaban.
    pub leyendo: usize,
    pub paginas: usize,
}
pub struct Recientes {
    /// El último, primero.
    pub v: Vec<Uno>,
}

pub fn carpeta() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Folium"))
}
fn lee(n: &str) -> String {
    carpeta().and_then(|s| std::fs::read_to_string(s.join(n)).ok()).unwrap_or_default()
}
fn escribe(n: &str, t: &str) {
    let Some(c) = carpeta() else { return };
    let _ = std::fs::create_dir_all(&c);
    // a otro fichero y luego se cambia, para no quedarse a medias
    let nuevo = c.join(n).with_extension("nuevo");
    if std::fs::write(&nuevo, t).is_ok() {
        let _ = std::fs::rename(&nuevo, c.join(n));
    }
}

impl Uno {
    /// Página, parte y ruta, como hasta la 0.2.0; o página, parte, la que se leía, cuántas y ruta. Una ruta entera no es un número.
    fn de(l: &str) -> Option<Uno> {
        let (pagina, l) = l.split_once('\t')?;
        let (parte, l) = l.split_once('\t')?;
        let (pagina, parte) = (pagina.parse().ok()?, parte.parse().ok()?);
        let mas = || {
            let (a, l) = l.split_once('\t')?;
            let (b, l) = l.split_once('\t')?;
            Some((a.parse().ok()?, b.parse().ok()?, l))
        };
        let (leyendo, paginas, ruta) = mas().unwrap_or((pagina, 0, l));
        (!ruta.is_empty()).then(|| Uno { ruta: ruta.into(), pagina, parte, leyendo, paginas })
    }
    fn linea(&self) -> String {
        format!("{}\t{:.4}\t{}\t{}\t{}\n", self.pagina, self.parte, self.leyendo, self.paginas, self.ruta.display())
    }
}
impl Recientes {
    pub fn lee() -> Recientes {
        Recientes { v: lee("recientes.txt").lines().filter_map(Uno::de).collect() }
    }
    pub fn donde(&self, r: &Path) -> Option<(usize, f64)> {
        self.v.iter().find(|x| x.ruta == r).map(|x| (x.pagina, x.parte))
    }
    pub fn apunta(&mut self, u: Uno) {
        self.v.retain(|x| x.ruta != u.ruta);
        self.v.insert(0, u);
        self.v.truncate(MAX);
        self.guarda();
    }
    pub fn olvida(&mut self, r: &Path) {
        self.v.retain(|x| x.ruta != r);
        self.guarda();
    }
    fn guarda(&self) {
        escribe("recientes.txt", &self.v.iter().map(Uno::linea).collect::<String>());
    }
}

pub struct Ajustes {
    pub noche: bool,
    /// Se quiere ver el índice, cuando lo haya.
    pub indice: bool,
}
impl Ajustes {
    pub fn lee() -> Ajustes {
        let t = lee("ajustes.txt");
        let si = |n: &str, d: bool| t.lines().find_map(|l| l.strip_prefix(n)?.strip_prefix('=')).map_or(d, |v| v.trim() == "1");
        Ajustes { noche: si("noche", false), indice: si("indice", true) }
    }
    pub fn guarda(&self) {
        escribe("ajustes.txt", &format!("noche={}\nindice={}\n", self.noche as u8, self.indice as u8));
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn lineas() {
        let vieja = Uno::de("3\t0.2500\tC:\\a b\\c.pdf").unwrap();
        assert_eq!((vieja.pagina, vieja.parte, vieja.leyendo, vieja.paginas), (3, 0.25, 3, 0));
        assert_eq!(vieja.ruta, PathBuf::from("C:\\a b\\c.pdf"));
        let u = Uno { ruta: "C:\\x.pdf".into(), pagina: 1, parte: 0.5, leyendo: 2, paginas: 9 };
        assert_eq!(Uno::de(u.linea().trim_end()), Some(u));
        assert_eq!(Uno::de("roto"), None);
    }
}
