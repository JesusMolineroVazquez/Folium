//! Los colores, la letra y las medidas de toda la aplicación. Los colores, en rojo, verde y azul; las medidas, al 100 %.

pub struct Tema {
    /// La franja de las pestañas.
    pub titulo: u32,
    /// Lo que hay detrás de las páginas.
    pub mesa: u32,
    /// Barras y paneles, y lo que va un tono aparte en ellos: el campo de buscar, lo que tiene el ratón encima.
    pub barra: u32,
    pub hueco: u32,
    pub letra: u32,
    pub floja: u32,
    /// Lo que está pero no se puede usar.
    pub apagada: u32,
    pub raya: u32,
    /// El rojo de Folium: lo que está puesto, y lo que se escribe encima.
    pub acento: u32,
    pub en_acento: u32,
    /// El acento cuando es letra o raya fina.
    pub acento_letra: u32,
    /// Lo elegido en una lista, y lo que se escribe encima.
    pub tinte: u32,
    pub en_tinte: u32,
    pub papel: u32,
    /// Los letreros de un momento.
    pub aviso: u32,
    pub en_aviso: u32,
    /// El aspa de cerrar la ventana con el ratón encima.
    pub cierra: u32,
}

const CLARO: Tema = Tema {
    titulo: 0xD3D9DC,
    mesa: 0xE4E8EA,
    barra: 0xFFFFFF,
    hueco: 0xEEF1F3,
    letra: 0x1B2024,
    floja: 0x535D64,
    apagada: 0xABB3B8,
    raya: 0xD5DADD,
    acento: 0xB51A27,
    en_acento: 0xFFFFFF,
    acento_letra: 0xB51A27,
    tinte: 0xFBDDDF,
    en_tinte: 0x7A0F19,
    papel: 0xFFFFFF,
    aviso: 0x2A2C30,
    en_aviso: 0xFFFFFF,
    cierra: 0xC42B1C,
};
const OSCURO: Tema = Tema {
    titulo: 0x121415,
    mesa: 0x0E1011,
    barra: 0x1D2124,
    hueco: 0x2B3135,
    letra: 0xECEFF0,
    floja: 0xA9B2B8,
    apagada: 0x5C656B,
    raya: 0x363D42,
    acento: 0xD63540,
    en_acento: 0xFFFFFF,
    acento_letra: 0xFFB3B7,
    tinte: 0x5A1820,
    en_tinte: 0xFFD3D5,
    papel: 0x141414,
    aviso: 0x3A4247,
    en_aviso: 0xF0F0F0,
    cierra: 0xC42B1C,
};
pub fn tema(noche: bool) -> &'static Tema {
    if noche {
        &OSCURO
    } else {
        &CLARO
    }
}
/// Windows los quiere al revés: azul, verde y rojo.
pub const fn gdi(c: u32) -> u32 {
    (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF
}

pub const FUENTE: &str = "Segoe UI";

// ---- las medidas de la franja de arriba ----

/// Las pestañas de los documentos, las tareas y las herramientas de la que se está haciendo.
pub const ALTO_TITULO: f64 = 40.0;
pub const ALTO_TAREAS: f64 = 48.0;
pub const ALTO_HERRAMIENTAS: f64 = 50.0;

// ---- y las de los paneles ----

/// El de la izquierda entero, y cuando solo lleva las páginas en pequeño.
/// Lo que miden de ancho los paneles mientras no se cambie, en el orden de `Ajustes::anchos`, y lo menos que se les deja.
pub const ANCHOS: [f64; 3] = [270.0, 138.0, 290.0];
pub const MINIMOS: [f64; 3] = [180.0, 96.0, 200.0];
/// Con menos ventana que esta, el de la derecha solo sale si se pide.
pub const HOLGADA: f64 = 1000.0;
