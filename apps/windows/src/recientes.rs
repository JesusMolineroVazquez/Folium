//! Lo que se recuerda de una vez para otra, en %APPDATA%\Folium: los últimos documentos y por dónde iba cada uno, en `recientes.txt`,
//! y cómo gusta verlos, en `ajustes.txt`.
use crate::ui::tema::{ANCHOS, MINIMOS};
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
    /// Cuánto se había ampliado, y qué parte del ancho quedaba a la izquierda. Nada si estaba ajustado a la ventana.
    pub zoom: Option<(f64, f64)>,
}
pub struct Recientes {
    /// El último, primero.
    pub v: Vec<Uno>,
}

pub fn carpeta() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Folium"))
}
pub fn lee(n: &str) -> String {
    carpeta().and_then(|s| std::fs::read_to_string(s.join(n)).ok()).unwrap_or_default()
}
pub fn escribe(n: &str, t: &str) {
    let Some(c) = carpeta() else { return };
    let _ = std::fs::create_dir_all(&c);
    // a otro fichero y luego se cambia, para no quedarse a medias
    let nuevo = c.join(n).with_extension("nuevo");
    if std::fs::write(&nuevo, t).is_ok() {
        let _ = std::fs::rename(&nuevo, c.join(n));
    }
}

impl Uno {
    /// Página, parte y ruta, como hasta la 0.2.0; o página, parte, la que se leía, cuántas y ruta; y desde la 0.6.0, el zoom y el lado
    /// antes de la ruta si no estaba ajustado. Una ruta entera no es un número.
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
        let zoom = || {
            let (z, l) = ruta.split_once('\t')?;
            let (x, l) = l.split_once('\t')?;
            Some(((z.parse().ok()?, x.parse().ok()?), l))
        };
        let (zoom, ruta) = zoom().map_or((None, ruta), |(z, l)| (Some(z), l));
        (!ruta.is_empty()).then(|| Uno { ruta: ruta.into(), pagina, parte, leyendo, paginas, zoom })
    }
    fn linea(&self) -> String {
        let zoom = self.zoom.map_or(String::new(), |(z, x)| format!("{z:.4}\t{x:.4}\t"));
        format!("{}\t{:.4}\t{}\t{}\t{zoom}{}\n", self.pagina, self.parte, self.leyendo, self.paginas, self.ruta.display())
    }
}
impl Recientes {
    pub fn lee() -> Recientes {
        Recientes { v: lee("recientes.txt").lines().filter_map(Uno::de).collect() }
    }
    pub fn donde(&self, r: &Path) -> Option<(usize, f64, Option<(f64, f64)>)> {
        self.v.iter().find(|x| x.ruta == r).map(|x| (x.pagina, x.parte, x.zoom))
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
    /// Se quiere ver el panel de la izquierda: con el índice, solo cuando lo haya.
    pub indice: bool,
    /// Lo que hay puesto en él: 0, el índice; 1, las páginas, y 2, los marcadores.
    pub hoja: usize,
    /// Se quiere ver el de la derecha, con las notas o las medidas, cuando se está a eso.
    pub derecha: bool,
    /// Página a página, en vez de seguidas; de dos en dos, y con la primera aparte.
    pub de_una: bool,
    pub doble: bool,
    pub portada: bool,
    /// Lo que miden de ancho los paneles, sin escalar: el de la izquierda, la tira de páginas que va en su sitio fuera de leer, y el de la
    /// derecha.
    pub anchos: [f64; 3],
    /// Lo que se mide se engancha a las esquinas y a las líneas del plano.
    pub iman: bool,
    /// La última escala que se ha dicho.
    pub escala: Option<String>,
}
impl Ajustes {
    pub fn lee() -> Ajustes {
        let t = lee("ajustes.txt");
        let si = |n: &str, d: bool| t.lines().find_map(|l| l.strip_prefix(n)?.strip_prefix('=')).map_or(d, |v| v.trim() == "1");
        let hoja = t.lines().find_map(|l| l.strip_prefix("panel=")?.trim().parse().ok()).filter(|h| *h < 3).unwrap_or(0);
        let ancho = |i: usize| t.lines().find_map(|l| l.strip_prefix("anchos=")?.split(' ').nth(i)?.trim().parse().ok()).filter(|a| (MINIMOS[i]..5000.0).contains(a)).unwrap_or(ANCHOS[i]);
        let escala = t.lines().find_map(|l| l.strip_prefix("escala=")).map(|e| e.trim().to_string()).filter(|e| !e.is_empty());
        Ajustes { escala, iman: si("iman", true), anchos: [0, 1, 2].map(ancho), noche: si("noche", false), indice: si("indice", true), hoja, derecha: si("derecha", true), de_una: si("de_una", false), doble: si("doble", false), portada: si("portada", false) }
    }
    pub fn guarda(&self) {
        escribe("ajustes.txt", &format!(
            "noche={}\nindice={}\npanel={}\nderecha={}\nde_una={}\ndoble={}\nportada={}\nanchos={:.0} {:.0} {:.0}\niman={}\nescala={}\n",
            self.noche as u8, self.indice as u8, self.hoja, self.derecha as u8, self.de_una as u8, self.doble as u8, self.portada as u8,
            self.anchos[0], self.anchos[1], self.anchos[2], self.iman as u8, self.escala.as_deref().unwrap_or("")
        ));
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
        let u = Uno { ruta: "C:\\x.pdf".into(), pagina: 1, parte: 0.5, leyendo: 2, paginas: 9, zoom: None };
        assert_eq!(Uno::de(u.linea().trim_end()), Some(u.clone()));
        let u = Uno { zoom: Some((2.5, -0.125)), ..u };
        assert_eq!(Uno::de(u.linea().trim_end()), Some(u));
        assert_eq!(Uno::de("roto"), None);
    }
}
