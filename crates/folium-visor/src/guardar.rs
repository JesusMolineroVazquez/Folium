//! Llevar al disco lo que se ha cambiado.
//!
//! En el mismo fichero solo se escribe detrás de lo que traía: de lo que había no se toca ni un byte, y si algo sale mal se quita lo
//! escrito. Así, pase lo que pase, el documento de antes sigue estando.
use crate::libro::{a_salvo, Libro};
use folium_core::hoja::con_pila;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

/// Lo que ya se ha escrito detrás del fichero que se abrió.
#[derive(Default)]
pub struct Disco {
    cola: Vec<u8>,
}
#[derive(Debug, PartialEq)]
pub enum Pega {
    /// El fichero ya no es el que se abrió: otro programa lo ha cambiado.
    Otro,
    /// No se puede escribir, o no cabe.
    Disco(String),
    /// El motor no ha sabido.
    Motor,
}
impl From<std::io::Error> for Pega {
    fn from(e: std::io::Error) -> Pega {
        Pega::Disco(e.to_string())
    }
}

/// De cuánto en cuánto se mira si el fichero es el mismo, y cuánto se mira cada vez.
const SALTO: usize = 1 << 20;
const TROZO: usize = 4096;

/// ¿Empieza `f` por lo que hay en `d`? Con los grandes se mira un trozo de cada mega, y el principio y el final.
fn empieza(f: &mut File, d: &[u8]) -> std::io::Result<bool> {
    let mut b = [0; TROZO];
    let fin = d.len().saturating_sub(TROZO);
    for p in (0..fin).step_by(SALTO).chain([fin]) {
        let t = &d[p..(p + TROZO).min(d.len())];
        f.seek(SeekFrom::Start(p as u64))?;
        f.read_exact(&mut b[..t.len()])?;
        if b[..t.len()] != *t {
            return Ok(false);
        }
    }
    Ok(true)
}

impl Libro {
    pub fn sin_guardar(&self) -> bool {
        self.doc.sin_guardar()
    }
    /// Un resumen del fichero como está ahora en el disco: el que se abrió, o con lo que ya se le ha guardado. Sirve para saber, al abrir
    /// otro, si unos cambios a medias son suyos.
    pub fn huella(&self) -> String {
        self.doc.huella(&self.disco.lock().unwrap_or_else(|e| e.into_inner()).cola)
    }
    /// Lo que hay que escribir detrás del fichero que se abrió, para hacer una copia con los cambios.
    fn cola(&self, al_menos: usize) -> Result<Vec<u8>, Pega> {
        a_salvo(|| con_pila(|| self.doc.cola(al_menos))).ok_or(Pega::Motor)
    }
    /// Guarda los cambios en `f`, que es el fichero que se abrió, abierto para leer y escribir.
    pub fn guarda(&self, f: &mut File) -> Result<(), Pega> {
        let mut disco = self.disco.lock().unwrap_or_else(|e| e.into_inner());
        let largo = self.doc.largo() as u64;
        // que sea el mismo, y como se dejó
        if f.metadata()?.len() != largo + disco.cola.len() as u64 || !empieza(f, self.doc.bytes())? {
            return Err(Pega::Otro);
        }
        let mut hay = vec![];
        f.seek(SeekFrom::Start(largo))?;
        f.read_to_end(&mut hay)?;
        if hay != disco.cola {
            return Err(Pega::Otro);
        }
        let cola = self.cola(disco.cola.len())?;
        if cola == disco.cola {
            self.doc.guardado();
            return Ok(());
        }
        let mut pon = |v: &[u8]| -> std::io::Result<()> {
            f.seek(SeekFrom::Start(largo))?;
            f.write_all(v)?;
            f.sync_all()
        };
        let mut r = pon(&cola);
        if r.is_ok() {
            // lo que se acaba de escribir, leído otra vez
            hay.clear();
            r = f.seek(SeekFrom::Start(largo)).and_then(|_| f.read_to_end(&mut hay)).and_then(|_| if hay == cola { Ok(()) } else { Err(std::io::Error::other("lo escrito no es lo que tenía que ser")) });
        }
        if let Err(e) = r {
            // como estaba
            let _ = f.seek(SeekFrom::Start(largo)).and_then(|_| f.write_all(&disco.cola)).and_then(|()| f.set_len(largo + disco.cola.len() as u64)).and_then(|()| f.sync_all());
            return Err(e.into());
        }
        disco.cola = cola;
        self.doc.guardado();
        Ok(())
    }
    /// Escribe en `f`, que está vacío, el documento con los cambios. El que está abierto sigue siendo el de antes.
    pub fn copia(&self, f: &mut impl Write) -> Result<(), Pega> {
        self.copia_con(f, &self.cola(0)?)
    }
    /// Lo mismo con otra cola: la de una firma.
    pub fn copia_con(&self, f: &mut impl Write, cola: &[u8]) -> Result<(), Pega> {
        f.write_all(self.doc.bytes())?;
        f.write_all(cola)?;
        f.flush()?;
        Ok(())
    }
    /// Escribe el documento con los cambios, o con esa otra cola, en `ruta`. Primero aparte: si no se puede, lo que hubiera ahí sigue.
    pub fn copia_en(&self, ruta: &Path, cola: Option<&[u8]>) -> Result<(), Pega> {
        aparte(ruta, |f| match cola {
            Some(c) => self.copia_con(f, c),
            None => self.copia(f),
        })
    }
}
/// Escribe en otro fichero al lado de `ruta` y, cuando está entero, le pone su nombre.
pub(crate) fn aparte(ruta: &Path, escribe: impl FnOnce(&mut File) -> Result<(), Pega>) -> Result<(), Pega> {
    let mut aparte = ruta.as_os_str().to_owned();
    aparte.push(format!(".{}.folium", std::process::id()));
    let r = (|| {
        let mut f = File::options().write(true).create_new(true).open(&aparte)?;
        escribe(&mut f)?;
        f.sync_all()?;
        drop(f);
        Ok(std::fs::rename(&aparte, ruta)?)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&aparte);
    }
    r
}
