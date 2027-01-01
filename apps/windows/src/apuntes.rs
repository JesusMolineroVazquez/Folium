//! Lo que se apunta de cada documento, en %APPDATA%\Folium\apuntes.txt: las páginas marcadas, y si se ve girado o sin márgenes.
use crate::recientes::{escribe, lee};
use std::path::{Path, PathBuf};

const FICHERO: &str = "apuntes.txt";

#[derive(Clone, Debug, PartialEq)]
pub struct Marca {
    pub pagina: usize,
    /// Vacío si no se le ha puesto.
    pub nombre: String,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Apunte {
    /// Cuartos de vuelta hacia la derecha.
    pub giro: u8,
    pub recorta: bool,
    /// Por orden de página.
    pub marcas: Vec<Marca>,
}
#[derive(Default)]
pub struct Apuntes {
    v: Vec<(PathBuf, Apunte)>,
}

impl Apuntes {
    pub fn lee() -> Apuntes {
        Apuntes::de(&lee(FICHERO))
    }
    /// Un renglón por cosa: «V», giro, recorte y ruta; o «M», página, nombre y ruta.
    fn de(t: &str) -> Apuntes {
        let mut r = Apuntes::default();
        for l in t.lines() {
            let mut c = l.splitn(4, '\t');
            let (Some(que), Some(a), Some(b), Some(ruta)) = (c.next(), c.next(), c.next(), c.next()) else { continue };
            let Ok(a) = a.parse::<usize>() else { continue };
            let u = r.suyo(Path::new(ruta));
            match que {
                "V" => (u.giro, u.recorta) = ((a % 4) as u8, b == "1"),
                "M" if u.marcas.iter().all(|m| m.pagina != a) => u.marcas.push(Marca { pagina: a, nombre: b.into() }),
                _ => {}
            }
            u.marcas.sort_by_key(|m| m.pagina);
        }
        r
    }
    fn texto(&self) -> String {
        let mut t = String::new();
        for (r, a) in &self.v {
            if a.giro != 0 || a.recorta {
                t += &format!("V\t{}\t{}\t{}\n", a.giro, a.recorta as u8, r.display());
            }
            for m in &a.marcas {
                t += &format!("M\t{}\t{}\t{}\n", m.pagina, m.nombre, r.display());
            }
        }
        t
    }
    fn suyo(&mut self, r: &Path) -> &mut Apunte {
        let i = self.v.iter().position(|x| x.0 == r).unwrap_or_else(|| {
            self.v.push((r.into(), Apunte::default()));
            self.v.len() - 1
        });
        &mut self.v[i].1
    }
    pub fn mira(&self, r: &Path) -> Apunte {
        self.v.iter().find(|x| x.0 == r).map(|x| x.1.clone()).unwrap_or_default()
    }
    /// Cambia lo de un documento y lo guarda.
    pub fn cambia(&mut self, r: &Path, f: impl FnOnce(&mut Apunte)) {
        let a = self.suyo(r);
        f(a);
        a.marcas.sort_by_key(|m| m.pagina);
        for m in &mut a.marcas {
            m.nombre = m.nombre.replace(|c: char| c.is_control(), " ");
        }
        self.v.retain(|x| x.1 != Apunte::default());
        escribe(FICHERO, &self.texto());
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn ida_y_vuelta() {
        let t = "M\t7\tEl final\tC:\\a b\\c.pdf\nV\t1\t1\tC:\\a b\\c.pdf\nM\t2\t\tC:\\a b\\c.pdf\nroto\nM\tx\ty\tz\nV\t3\t0\tC:\\d.pdf\n";
        let a = Apuntes::de(t);
        let u = a.mira(Path::new("C:\\a b\\c.pdf"));
        assert_eq!((u.giro, u.recorta), (1, true));
        assert_eq!(u.marcas, [Marca { pagina: 2, nombre: String::new() }, Marca { pagina: 7, nombre: "El final".into() }]);
        assert_eq!(a.mira(Path::new("C:\\d.pdf")), Apunte { giro: 3, ..Default::default() });
        assert_eq!(a.mira(Path::new("C:\\otro.pdf")), Apunte::default());
        assert_eq!(Apuntes::de(&a.texto()).v, a.v);
    }
}
