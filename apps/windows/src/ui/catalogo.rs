//! Todo lo que se puede hacer con Folium: cómo se llama, qué dibujo lleva, dónde sale y con qué tecla. De aquí salen las herramientas de
//! cada tarea, el menú de «Más opciones», lo que encuentra el buscador y los atajos del teclado.
//!
//! Para añadir una función: su número en `orden`, su renglón en `ORDENES`, lo que hace en `ordenes::orden`, y en `App::estado` cuándo se
//! puede usar, si no vale con que haya un documento. La barra y el buscador la enseñan solos.
use super::iconos::Icono;
use crate::idioma::t;
use crate::orden::*;

/// Lo que se está haciendo con el documento. Cada una tiene su pestaña y sus herramientas.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tarea {
    #[default]
    Leer,
    Anotar,
    Firmar,
    Medir,
    Paginas,
}
impl Tarea {
    pub const TODAS: [Tarea; 5] = [Tarea::Leer, Tarea::Anotar, Tarea::Firmar, Tarea::Medir, Tarea::Paginas];
    pub fn nombre(self) -> &'static str {
        match self {
            Tarea::Leer => t("Leer"),
            Tarea::Anotar => t("Anotar"),
            Tarea::Firmar => t("Firmar"),
            Tarea::Medir => t("Medir"),
            Tarea::Paginas => t("Páginas"),
        }
    }
}

/// Dónde sale. El número es el grupo: entre uno y otro va una raya.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sitio {
    /// Con las herramientas de una tarea.
    Barra(Tarea, u8),
    /// Solo en el buscador, como cosa de una tarea.
    De(Tarea),
    /// En «Más opciones».
    Mas(u8),
    /// Tiene su propio botón, o no es de ninguna tarea.
    Siempre,
}

pub struct Orden {
    pub id: usize,
    /// Cómo se llama en el buscador y en los menús; y en la barra, si ahí vale con menos.
    nombre: &'static str,
    corto: &'static str,
    pub icono: Icono,
    pub sitio: Sitio,
    /// Con qué tecla: las que hay que tener apretadas, y cuál.
    pub tecla: Option<(u8, usize)>,
    /// Con qué otras palabras se busca.
    otras: &'static str,
}
impl Orden {
    pub fn nombre(&self) -> &'static str {
        t(self.nombre)
    }
    pub fn corto(&self) -> &'static str {
        if self.corto.is_empty() {
            self.nombre()
        } else {
            t(self.corto)
        }
    }
    /// De qué tarea es, para decirlo en el buscador.
    pub fn de(&self) -> &'static str {
        match self.sitio {
            Sitio::Barra(x, _) | Sitio::De(x) => x.nombre(),
            Sitio::Mas(_) => t("Más"),
            Sitio::Siempre => "",
        }
    }
}

const C: u8 = 1;
const M: u8 = 2;
const F1: usize = 0x70;
const SUMA: usize = 0xBB;
const RESTA: usize = 0xBD;

#[rustfmt::skip]
pub const ORDENES: &[Orden] = {
    use Icono as I;
    use Sitio::*;
    use Tarea::*;
    const fn o(id: usize, nombre: &'static str, corto: &'static str, icono: Icono, sitio: Sitio, tecla: Option<(u8, usize)>, otras: &'static str) -> Orden {
        Orden { id, nombre, corto, icono, sitio, tecla, otras }
    }
    const fn k(con: u8, letra: u8) -> Option<(u8, usize)> { Some((con, letra as usize)) }
    &[
        // ---- leer ----
        o(INDICE, "Índice", "", I::Indice, Barra(Leer, 0), Some((0, F1 + 3)), "apartados capítulos contenido"),
        o(MARCAR, "Marcar esta página", "Marcar", I::Marca, Barra(Leer, 0), k(C, b'D'), "marcador cinta punto"),
        o(ANCHO, "Ajustar a lo ancho", "A lo ancho", I::Ancho, Barra(Leer, 1), k(C, b'0'), "zoom tamaño"),
        o(PAGINA, "Ajustar a la página entera", "Página entera", I::Pagina, Barra(Leer, 1), k(C, b'2'), "zoom tamaño"),
        o(DE_UNA, "Página a página", "", I::Una, Barra(Leer, 2), k(C, b'4'), "seguidas pasar presentación"),
        o(DOBLE, "Dos páginas a la vez", "Dos páginas", I::Leer, Barra(Leer, 2), k(C, b'5'), "libro doble"),
        o(PORTADA, "Con la portada aparte", "Portada", I::Abajo, De(Leer), None, "dos páginas libro cubierta"),
        o(RECORTAR, "Recortar los márgenes", "Márgenes", I::Recortar, Barra(Leer, 3), k(C, b'M'), "blanco bordes"),
        o(GIRAR, "Girar la vista a la derecha", "Girar", I::Girar, Barra(Leer, 3), k(C, b'R'), "rotar"),
        o(GIRAR_ATRAS, "Girar la vista a la izquierda", "", I::GirarAtras, De(Leer), k(C | M, b'R'), "rotar"),
        o(NOCHE, "Modo oscuro", "Oscuro", I::Luna, Barra(Leer, 4), k(C, b'N'), "noche negro fondo"),
        o(COMPLETA, "Pantalla completa", "", I::Pantalla, Barra(Leer, 4), Some((0, F1 + 10)), "presentación grande"),
        o(MINIATURAS, "Páginas en pequeño", "", I::Paginas, De(Leer), Some((0, F1 + 4)), "miniaturas panel"),
        o(MARCADORES, "Páginas marcadas", "", I::Marca, De(Leer), Some((0, F1 + 5)), "marcadores cintas"),
        o(IR, "Ir a una página", "", I::Derecha, De(Leer), k(C, b'G'), "número saltar"),
        o(ACERCAR, "Acercar", "", I::Acercar, De(Leer), Some((C, SUMA)), "zoom ampliar aumentar"),
        o(ALEJAR, "Alejar", "", I::Alejar, De(Leer), Some((C, RESTA)), "zoom reducir"),
        o(NORMAL, "Tamaño real", "", I::Pagina, De(Leer), k(C, b'1'), "zoom cien"),
        o(PRIMERA, "Ir a la primera página", "", I::Atras, De(Leer), None, "principio inicio"),
        o(ULTIMA, "Ir a la última página", "", I::Derecha, De(Leer), None, "final"),
        o(ATRAS, "Volver a donde estaba", "", I::Atras, De(Leer), None, "atrás anterior"),
        o(ADELANTE, "Ir hacia delante", "", I::Derecha, De(Leer), None, "siguiente"),
        o(TODO, "Seleccionar todo", "", I::Recuadro, De(Leer), k(C, b'A'), "texto"),
        o(COPIAR, "Copiar lo seleccionado", "", I::Copiar, De(Leer), k(C, b'C'), "portapapeles texto"),
        // ---- anotar ----
        o(RESALTAR, "Resaltar", "", I::Resaltar, Barra(Anotar, 0), k(C, b'H'), "marcar amarillo fluorescente"),
        o(SUBRAYAR, "Subrayar", "", I::Subrayar, Barra(Anotar, 0), k(C, b'U'), "línea raya"),
        o(TACHAR, "Tachar", "", I::Tachar, Barra(Anotar, 0), k(C, b'T'), "línea raya"),
        o(LAPIZ, "Lápiz", "", I::Lapiz, Barra(Anotar, 1), k(C, b'E'), "dibujar pintar trazo mano"),
        o(ROTULADOR, "Rotulador", "", I::Rotulador, Barra(Anotar, 1), None, "marcar fluorescente amarillo"),
        o(FLECHA, "Flecha", "", I::Flecha, Barra(Anotar, 1), None, "señalar figura"),
        o(RECUADRO, "Recuadro", "", I::Recuadro, Barra(Anotar, 1), None, "caja cuadro rectángulo figura"),
        o(NUBE, "Nube", "", I::Nube, Barra(Anotar, 1), None, "revisión plano figura"),
        o(TEXTO, "Texto", "", I::Texto, Barra(Anotar, 1), k(C | M, b'T'), "escribir letra rellenar"),
        o(NOTA, "Nota", "", I::Nota, Barra(Anotar, 1), None, "comentario apuntar"),
        o(GOMA, "Goma", "", I::Goma, Barra(Anotar, 1), None, "borrar quitar"),
        o(NOTAS, "Ver notas", "", I::Indice, Barra(Anotar, 2), Some((0, F1 + 6)), "lista comentarios subrayados"),
        // ---- firmar ----
        o(FIRMA_MANO, "Firmar a mano", "A mano", I::Firma, Barra(Firmar, 0), None, "rúbrica"),
        o(FIRMAR, "Firmar con certificado", "Con certificado", I::Certificado, Barra(Firmar, 0), None, "digital dni fnmt electrónica"),
        o(VER_FIRMAS, "Ver firmas", "", I::Ojo, Barra(Firmar, 1), None, "comprobar validar"),
        o(NUEVA_MANO, "Cambiar mi firma", "", I::Lapiz, Barra(Firmar, 1), None, "rúbrica"),
        // ---- medir ----
        o(DISTANCIA, "Medir una distancia", "Distancia", I::Medir, Barra(Medir, 0), k(C | M, b'M'), "longitud metros largo regla"),
        o(AREA, "Medir un área", "Área", I::Area, Barra(Medir, 0), None, "superficie metros cuadrados"),
        o(RECORRIDO, "Medir un recorrido", "Recorrido", I::Recorrido, Barra(Medir, 0), None, "longitud tramos suma perímetro"),
        o(ESCALA, "Escala del plano", "Escala", I::Escala, Barra(Medir, 1), None, "cota"),
        o(CAPAS, "Capas", "", I::Capas, Barra(Medir, 1), Some((0, F1 + 7)), "ocultar muebles cotas plano"),
        o(IMAN, "Enganchar las medidas al plano", "Imán", I::Iman, Barra(Medir, 1), None, "esquinas líneas ajustar"),
        o(MEDIDAS, "Ver medidas", "", I::Indice, Barra(Medir, 1), None, "lista áreas distancias"),
        // ---- páginas ----
        o(PAG_TODAS, "Elegir todas las páginas", "Elegir todas", I::Listo, Barra(Paginas, 0), None, "seleccionar"),
        o(PAG_GIRA, "Girar páginas", "Girar", I::Girar, Barra(Paginas, 0), None, "rotar"),
        o(PAG_QUITA, "Quitar páginas", "Quitar", I::Quitar, Barra(Paginas, 0), None, "borrar eliminar"),
        o(PAG_PDF, "Añadir otro PDF", "Añadir PDF", I::Mas, Barra(Paginas, 1), None, "unir juntar insertar páginas"),
        o(PAG_FOTOS, "Añadir fotos", "", I::Camara, Barra(Paginas, 1), None, "unir juntar insertar imagen páginas"),
        o(PAG_SACA, "Guardar solo las páginas elegidas", "Guardar solo las elegidas", I::Sacar, Barra(Paginas, 2), None, "extraer separar sacar dividir"),
        o(ORGANIZAR, "Organizar las páginas", "", I::Paginas, De(Paginas), k(C | M, b'O'), "ordenar mover girar quitar"),
        // ---- siempre a mano ----
        o(DESHACER, "Deshacer", "", I::Deshacer, Siempre, k(C, b'Z'), "atrás"),
        o(REHACER, "Rehacer", "", I::Rehacer, Siempre, k(C, b'Y'), ""),
        o(GUARDAR, "Guardar", "", I::Guardar, Siempre, k(C, b'S'), ""),
        o(BUSCAR, "Buscar en el documento", "", I::Buscar, Siempre, k(C, b'F'), "encontrar palabra texto"),
        o(CERRAR, "Cerrar el documento", "", I::Salir, Siempre, k(C, b'W'), ""),
        // ---- más opciones ----
        o(ABRIR, "Abrir otro PDF", "", I::Abrir, Mas(0), k(C, b'O'), "archivo documento"),
        o(FOTOS, "Crear un PDF con fotos", "", I::Camara, Mas(0), None, "nuevo escanear imagen"),
        o(UNIR, "Crear un PDF uniendo otros", "", I::Paginas, Mas(0), None, "nuevo juntar combinar"),
        o(GUARDAR_COMO, "Guardar una copia", "", I::Guardar, Mas(1), k(C | M, b'S'), "como otro nombre"),
        o(COMPARTIR, "Compartir el PDF", "", I::Compartir, Mas(1), None, "enviar correo"),
        o(IMPRIMIR, "Imprimir", "", I::Imprimir, Mas(1), k(C, b'P'), "papel"),
        o(COPIAR_PAGINA, "Copiar la página como imagen", "", I::Camara, Mas(2), None, "foto captura"),
        o(COPIAR_FICHERO, "Copiar el archivo, para enviarlo", "", I::Copiar, Mas(2), None, "correo pegar"),
        o(ENSENAR, "Mostrar en la carpeta", "", I::Carpeta, Mas(2), None, "explorador"),
        o(OTRA_VENTANA, "Llevar a otra ventana", "", I::Ventana, Mas(2), None, "dos documentos"),
        o(INSTALAR, "Instalar Folium en este equipo", "", I::Guardar, Mas(3), None, ""),
        o(POR_DEFECTO, "Abrir siempre los PDF con Folium", "", I::Listo, Mas(3), None, "predeterminado"),
        o(ACERCA, "Acerca de Folium", "", I::Info, Mas(3), None, "versión"),
    ]
};
/// Lo que se ofrece antes de escribir nada.
const LO_MAS_USADO: [usize; 9] = [RESALTAR, FIRMA_MANO, AREA, PAG_PDF, NOCHE, COMPARTIR, ABRIR, FOTOS, UNIR];
/// La tecla que lo abre.
pub const ATAJO_BUSCADOR: &str = "Ctrl+K";
/// Cuántas herramientas salen como mucho.
const CUANTAS: usize = 7;

pub fn de(id: usize) -> Option<&'static Orden> {
    ORDENES.iter().find(|o| o.id == id)
}
/// Las herramientas de una tarea, en su orden, con su grupo.
pub fn herramientas(tarea: Tarea) -> impl Iterator<Item = (&'static Orden, u8)> {
    ORDENES.iter().filter_map(move |o| match o.sitio {
        Sitio::Barra(x, g) if x == tarea => Some((o, g)),
        _ => None,
    })
}
/// Lo de «Más opciones», con su grupo.
pub fn mas() -> impl Iterator<Item = (&'static Orden, u8)> {
    ORDENES.iter().filter_map(|o| match o.sitio {
        Sitio::Mas(g) => Some((o, g)),
        _ => None,
    })
}
/// La orden de una tecla.
pub fn por_tecla(ctrl: bool, mayus: bool, cual: usize) -> Option<usize> {
    let con = ctrl as u8 * C | mayus as u8 * M;
    ORDENES.iter().find(|o| o.tecla == Some((con, cual))).map(|o| o.id)
}
/// Cómo se escribe su atajo.
pub fn atajo(o: &Orden) -> String {
    let Some((con, cual)) = o.tecla else { return String::new() };
    let mut s = String::new();
    if con & C != 0 {
        s += "Ctrl+";
    }
    if con & M != 0 {
        s += t("Mayús+");
    }
    match cual {
        SUMA => s.push('+'),
        RESTA => s.push('-'),
        F1..=0x7B => s += &format!("F{}", cual - F1 + 1),
        _ => s.push(cual as u8 as char),
    }
    s
}

// ---- buscar ----

/// Sin tildes ni mayúsculas, letra por letra.
pub fn llano(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}
/// Cómo de bien responde un nombre a lo que se busca: cuanto menos, mejor.
fn puntos(nombre: &str, otras: &str, q: &str) -> Option<u8> {
    let (n, o) = (llano(nombre), llano(otras));
    let empieza = |s: &str| s.split(|c: char| !c.is_alphanumeric()).any(|p| p.starts_with(q));
    if n.starts_with(q) {
        Some(0)
    } else if empieza(&n) || q.contains(' ') && n.contains(q) {
        Some(1)
    } else if empieza(&o) {
        Some(2)
    } else {
        (q.len() > 2 && n.contains(q)).then_some(3)
    }
}
/// Las herramientas que responden a lo escrito, de las que valen ahora, la mejor primero; sin nada escrito, las que más se usan.
pub fn busca(q: &str, vale: impl Fn(usize) -> bool) -> Vec<&'static Orden> {
    let q = llano(q.trim());
    if q.is_empty() {
        return LO_MAS_USADO.iter().filter(|i| vale(**i)).filter_map(|i| de(*i)).take(CUANTAS - 1).collect();
    }
    let mut v: Vec<_> = ORDENES.iter().filter(|o| vale(o.id)).filter_map(|o| Some((puntos(o.nombre(), t(o.otras), &q)?, o))).collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().take(CUANTAS).map(|x| x.1).collect()
}
/// Qué trozo del nombre es lo que se ha escrito: antes, en medio y después.
pub fn parte<'a>(nombre: &'a str, q: &str) -> [&'a str; 3] {
    let (n, q) = (llano(nombre), llano(q.trim()));
    // cada letra se queda en una, así que el sitio se cuenta en letras
    let Some(i) = (!q.is_empty()).then(|| n.find(&q)).flatten() else { return ["", "", nombre] };
    let (a, b) = (n[..i].chars().count(), q.chars().count());
    let en = |c: usize| nombre.char_indices().nth(c).map_or(nombre.len(), |x| x.0);
    [&nombre[..en(a)], &nombre[en(a)..en(a + b)], &nombre[en(a + b)..]]
}

/// Todo lo que hay escrito aquí, para comprobar que está en los dos idiomas.
#[cfg(test)]
pub fn letreros() -> Vec<&'static str> {
    ORDENES.iter().flat_map(|o| [o.nombre, o.corto, o.otras]).filter(|s| !s.is_empty()).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn sin_repetir() {
        for (i, o) in ORDENES.iter().enumerate() {
            for p in &ORDENES[i + 1..] {
                assert_ne!(o.id, p.id, "{}", o.nombre);
                assert_ne!(o.nombre, p.nombre);
                assert!(o.tecla.is_none() || o.tecla != p.tecla, "{} y {} con la misma tecla", o.nombre, p.nombre);
            }
        }
    }
    #[test]
    fn cada_tarea_tiene_las_suyas() {
        for x in Tarea::TODAS {
            assert!(herramientas(x).count() >= 4, "{x:?}");
            // los grupos van seguidos
            assert!(herramientas(x).map(|h| h.1).is_sorted(), "{x:?}");
        }
        assert!(mas().map(|h| h.1).is_sorted());
        assert!(LO_MAS_USADO.iter().all(|i| de(*i).is_some()));
    }
    /// Lo que se ofrece, se sabe hacer: quien añada una herramienta y se olvide de la otra mitad, se entera aquí.
    #[test]
    fn todas_hacen_algo() {
        let hacen = [include_str!("../ordenes.rs"), include_str!("../anotar.rs")].concat();
        let palabras: Vec<_> = hacen.split(|c: char| !c.is_alphanumeric() && c != '_').collect();
        let mut n = 0;
        for l in include_str!("catalogo.rs").lines().filter_map(|l| l.trim().strip_prefix("o(")) {
            if let Some((id, _)) = l.split_once(", \"") {
                assert!(palabras.contains(&id), "nadie hace {id}");
                n += 1;
            }
        }
        assert_eq!(n, ORDENES.len());
    }
    #[test]
    fn se_encuentran() {
        let ids = |q: &str| busca(q, |_| true).iter().map(|o| o.id).collect::<Vec<_>>();
        assert_eq!(ids("re")[..4], [RECORTAR, RESALTAR, RECUADRO, REHACER]);
        // sin tildes, por otra palabra, y por el principio de la segunda
        assert_eq!(ids("area")[0], AREA);
        assert_eq!(ids("ÁREA")[0], AREA);
        assert!(ids("unir").contains(&PAG_PDF));
        assert!(ids("certif").contains(&FIRMAR));
        assert!(ids("zzz").is_empty());
        assert_eq!(ids(" ").len(), CUANTAS - 1);
        assert_eq!(busca("", |i| i == FOTOS).len(), 1);
    }
    #[test]
    fn partes() {
        assert_eq!(parte("Medir un área", "AREA"), ["Medir un ", "área", ""]);
        assert_eq!(parte("Recuadro", "re"), ["", "Re", "cuadro"]);
        assert_eq!(parte("Recuadro", "caja"), ["", "", "Recuadro"]);
    }
    #[test]
    fn teclas() {
        assert_eq!(por_tecla(true, false, b'S' as usize), Some(GUARDAR));
        assert_eq!(por_tecla(true, true, b'S' as usize), Some(GUARDAR_COMO));
        assert_eq!(por_tecla(false, false, F1 + 3), Some(INDICE));
        assert_eq!(atajo(de(GUARDAR_COMO).unwrap()).split('+').count(), 3);
    }
}
