//! Lo que se puede pedir: los menús, las teclas y lo que hace cada orden.
use crate::anotar::{self, Util};
use crate::api::*;
use crate::app::*;
use crate::barra;
use crate::idioma::{di, t};
use crate::{certificado, compartir, instala, organiza, pestanas, tinta};
use crate::imprime;
use crate::lateral::Hoja;
use crate::pregunta::pregunta;
use crate::portapapeles;
use folium_core::anota::Clase;
use folium_core::indice::Destino;
use folium_visor::vista::Ajuste;
use std::path::PathBuf;
use std::ptr::null;

pub const ABRIR: usize = 100;
const CERRAR: usize = 101;
const SALIR: usize = 102;
pub const IMPRIMIR: usize = 103;
pub const COPIAR_FICHERO: usize = 104;
pub const ENSENAR: usize = 105;
pub const RECIENTE: usize = 120;
const ACERCAR: usize = 200;
const ALEJAR: usize = 201;
const NORMAL: usize = 202;
pub const ANCHO: usize = 203;
pub const PAGINA: usize = 204;
pub const NOCHE: usize = 205;
const COMPLETA: usize = 206;
pub const INDICE: usize = 207;
pub const MINIATURAS: usize = 208;
pub const MARCADORES: usize = 209;
pub const DE_UNA: usize = 210;
pub const DOBLE: usize = 211;
pub const PORTADA: usize = 212;
pub const GIRAR: usize = 213;
pub const GIRAR_ATRAS: usize = 214;
pub const RECORTAR: usize = 215;
const IR: usize = 300;
const SIGUIENTE: usize = 301;
const ANTERIOR: usize = 302;
const PRIMERA: usize = 303;
const ULTIMA: usize = 304;
pub const ATRAS: usize = 305;
pub const ADELANTE: usize = 306;
pub const MARCAR: usize = 307;
const ACERCA: usize = 400;
const COPIAR: usize = 500;
const TODO: usize = 501;
const BUSCAR: usize = 502;
const OTRA: usize = 503;
const LA_DE_ANTES: usize = 504;
pub const COPIAR_PAGINA: usize = 505;
const ABRE_FICHA: usize = 600;
const QUITA_FICHA: usize = 601;
const COPIA_ENLACE: usize = 602;
const NOMBRA_MARCA: usize = 603;
const QUITA_MARCA: usize = 604;

pub const GUARDAR: usize = 106;
pub const GUARDAR_COMO: usize = 107;
pub const DESHACER: usize = 700;
pub const REHACER: usize = 701;
pub const ANOTAR: usize = 702;
pub const RESALTAR: usize = 703;
pub const SUBRAYAR: usize = 704;
pub const TACHAR: usize = 705;
pub const NOTA: usize = 706;
pub const LAPIZ: usize = 707;
pub const ROTULADOR: usize = 708;
pub const GOMA: usize = 709;
pub const FIRMA_MANO: usize = 710;
const NUEVA_MANO: usize = 711;
pub const FIRMAR: usize = 712;
pub const VER_FIRMAS: usize = 713;
const ABRE_NOTA: usize = 720;
const QUITA_NOTA: usize = 721;
pub const TEXTO: usize = 714;
pub const FLECHA: usize = 715;
pub const RECUADRO: usize = 716;
pub const NUBE: usize = 717;
pub const DISTANCIA: usize = 718;
pub const AREA: usize = 719;
pub const ESCALA: usize = 722;
pub const NOTAS: usize = 216;
pub const CAPAS: usize = 217;
/// La lista de lo encontrado.
pub const LISTA: usize = 218;
const SIGUIENTE_PESTANA: usize = 219;
const ANTERIOR_PESTANA: usize = 220;
pub const ORGANIZAR: usize = 108;
pub const COMPARTIR: usize = 109;
const FOTOS: usize = 111;
const OTRA_VENTANA: usize = 112;
const INSTALAR: usize = 401;
const POR_DEFECTO: usize = 402;

/// La barra de menús y, dentro, el de los recientes.
pub unsafe fn menus() -> (H, H) {
    let barra = CreateMenu();
    let pon = |m: H, id: usize, t_: &'static str| {
        AppendMenuW(m, if t_.is_empty() { 0x800 } else { 0 }, id, ancho(t_).as_ptr());
    };
    let sub = |t_: &'static str| {
        let m = CreatePopupMenu();
        AppendMenuW(barra, 0x10, m as usize, ancho(t_).as_ptr());
        m
    };
    let a = sub(t("&Archivo"));
    pon(a, ABRIR, t("&Abrir…\tCtrl+O"));
    let rec = CreatePopupMenu();
    AppendMenuW(a, 0x10, rec as usize, ancho(t("Abrir &reciente")).as_ptr());
    pon(a, FOTOS, t("Pasar &fotos a PDF…"));
    pon(a, 0, "");
    pon(a, GUARDAR, t("&Guardar\tCtrl+S"));
    pon(a, GUARDAR_COMO, t("Guardar co&mo…\tCtrl+Mayús+S"));
    pon(a, ORGANIZAR, t("&Organizar las páginas…\tCtrl+Mayús+O"));
    pon(a, CERRAR, t("&Cerrar documento\tCtrl+W"));
    pon(a, 0, "");
    pon(a, COMPARTIR, t("Compar&tir…"));
    pon(a, IMPRIMIR, t("&Imprimir…\tCtrl+P"));
    pon(a, COPIAR_FICHERO, t("Copiar el arc&hivo, para enviarlo"));
    pon(a, ENSENAR, t("Mostrar en la car&peta"));
    pon(a, 0, "");
    pon(a, SALIR, t("&Salir\tAlt+F4"));
    let m = sub(t("&Edición"));
    pon(m, DESHACER, t("&Deshacer\tCtrl+Z"));
    pon(m, REHACER, t("&Rehacer\tCtrl+Y"));
    pon(m, 0, "");
    pon(m, COPIAR, t("&Copiar\tCtrl+C"));
    pon(m, TODO, t("Seleccionar &todo\tCtrl+A"));
    pon(m, COPIAR_PAGINA, t("Copiar la &página como imagen"));
    pon(m, 0, "");
    pon(m, BUSCAR, t("&Buscar…\tCtrl+F"));
    pon(m, OTRA, t("Buscar &siguiente\tF3"));
    pon(m, LA_DE_ANTES, t("Buscar &anterior\tMayús+F3"));
    let m = sub(t("A&notar"));
    pon(m, RESALTAR, t("&Resaltar lo seleccionado\tCtrl+H"));
    pon(m, SUBRAYAR, t("&Subrayar lo seleccionado\tCtrl+U"));
    pon(m, TACHAR, t("&Tachar lo seleccionado\tCtrl+T"));
    pon(m, 0, "");
    pon(m, TEXTO, t("&Escribir texto\tCtrl+Mayús+T"));
    pon(m, NOTA, t("Poner una &nota"));
    pon(m, 0, "");
    pon(m, FLECHA, t("&Flecha"));
    pon(m, RECUADRO, t("Re&cuadro"));
    pon(m, NUBE, t("N&ube"));
    pon(m, 0, "");
    pon(m, DISTANCIA, t("&Medir una distancia\tCtrl+Mayús+M"));
    pon(m, AREA, t("Medir un á&rea"));
    pon(m, ESCALA, t("Cambiar la e&scala…"));
    pon(m, 0, "");
    pon(m, ANOTAR, t("Barra de &dibujo\tCtrl+E"));
    pon(m, LAPIZ, t("&Lápiz"));
    pon(m, ROTULADOR, t("R&otulador"));
    pon(m, GOMA, t("&Goma"));
    let m = sub(t("&Firmar"));
    pon(m, FIRMA_MANO, t("Poner mi firma a &mano"));
    pon(m, NUEVA_MANO, t("Cam&biar mi firma a mano…"));
    pon(m, 0, "");
    pon(m, FIRMAR, t("Firmar con &certificado digital…"));
    pon(m, VER_FIRMAS, t("&Ver las firmas del documento"));
    let m = sub(t("&Ver"));
    pon(m, ACERCAR, t("&Acercar\tCtrl++"));
    pon(m, ALEJAR, t("A&lejar\tCtrl+-"));
    pon(m, NORMAL, t("&Tamaño real\tCtrl+1"));
    pon(m, 0, "");
    pon(m, ANCHO, t("Ajustar al a&ncho\tCtrl+0"));
    pon(m, PAGINA, t("Ajustar a la &página\tCtrl+2"));
    pon(m, 0, "");
    pon(m, DE_UNA, t("Pá&gina a página\tCtrl+4"));
    pon(m, DOBLE, t("&Dos páginas a la vez\tCtrl+5"));
    pon(m, PORTADA, t("Con la po&rtada aparte"));
    pon(m, 0, "");
    pon(m, GIRAR, t("Girar a la d&erecha\tCtrl+R"));
    pon(m, GIRAR_ATRAS, t("Girar a la i&zquierda\tCtrl+Mayús+R"));
    pon(m, RECORTAR, t("Recortar los &márgenes\tCtrl+M"));
    pon(m, 0, "");
    pon(m, INDICE, t("&Índice\tF4"));
    pon(m, MINIATURAS, t("Páginas en peq&ueño\tF5"));
    pon(m, MARCADORES, t("Mar&cadores\tF6"));
    pon(m, NOTAS, t("Notas &y subrayados\tF7"));
    pon(m, CAPAS, t("Capa&s\tF8"));
    pon(m, 0, "");
    pon(m, NOCHE, t("Modo noc&he\tCtrl+N"));
    pon(m, COMPLETA, t("Pantalla c&ompleta\tF11"));
    let m = sub(t("&Ir"));
    pon(m, IR, t("&Ir a la página…\tCtrl+G"));
    pon(m, MARCAR, t("&Marcar esta página\tCtrl+D"));
    pon(m, 0, "");
    pon(m, ATRAS, t("&Volver a donde estaba\tAlt+←"));
    pon(m, ADELANTE, t("A&delante\tAlt+→"));
    pon(m, 0, "");
    pon(m, SIGUIENTE, t("&Siguiente\tAv Pág"));
    pon(m, ANTERIOR, t("&Anterior\tRe Pág"));
    pon(m, PRIMERA, t("&Primera\tInicio"));
    pon(m, ULTIMA, t("&Última\tFin"));
    let m = sub(t("A&yuda"));
    if instala::se_puede() {
        pon(m, INSTALAR, t("&Instalar Folium en este equipo…"));
    }
    pon(m, POR_DEFECTO, t("Abrir siempre los PDF con &Folium…"));
    pon(m, 0, "");
    pon(m, ACERCA, t("&Acerca de Folium"));
    (barra, rec)
}

/// El menú del botón derecho.
pub fn menu_de_boton(v: H, x: i32, y: i32) {
    // sin documento, el de la ficha que hay debajo
    if let Some(Some(r)) = con(|a| a.inicio.encima.and_then(|i| a.recientes.v.get(i)).map(|u| u.ruta.clone())) {
        match elige_de(v, x, y, &[(ABRE_FICHA, t("&Abrir"), false), (QUITA_FICHA, t("&Quitar de la lista"), false)]) {
            ABRE_FICHA => abre(v, r, String::new()),
            QUITA_FICHA => {
                con(|a| a.olvida(&r));
            }
            _ => {}
        }
        return;
    }
    let fuera = con(|a| {
        let (x, y) = ((x - a.izq()) as f64, (y - a.arr()) as f64);
        match a.vista.as_ref()?.enlace(x, y)? {
            Destino::Fuera(u) => Some(u),
            _ => None,
        }
    });
    if let Some(Some(u)) = fuera {
        if elige_de(v, x, y, &[(COPIA_ENLACE, t("Copiar la &dirección"), false)]) == COPIA_ENLACE {
            portapapeles::pon(v, u.strip_prefix("mailto:").unwrap_or(&u));
        }
        return;
    }
    let nota = con(|a| {
        let (x, y) = ((x - a.izq()) as f64, (y - a.arr()) as f64);
        let v = a.vista.as_ref()?;
        // con algo seleccionado, manda la selección
        v.nota_en(x, y).filter(|n| !n.1.fija && (v.seleccion().is_none() || n.1.clase == Clase::Nota))
    });
    if let Some(Some((i, n))) = nota {
        return menu_de_nota(v, v, (x, y), i, n.id, n.clase, n.texto.is_empty());
    }
    let Some(Some((hay, marcada))) = con(|a| a.vista.as_ref().map(|v| (v.seleccion().is_some(), a.marcas.iter().any(|m| v.juntas().contains(&m.pagina))))) else { return };
    unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, if hay { 0 } else { 1 }, COPIAR, ancho(t("&Copiar\tCtrl+C")).as_ptr());
        if hay {
            for (id, t) in [(RESALTAR, t("&Resaltar\tCtrl+H")), (SUBRAYAR, t("&Subrayar\tCtrl+U")), (TACHAR, t("Tac&har\tCtrl+T"))] {
                AppendMenuW(m, 0, id, ancho(t).as_ptr());
            }
            AppendMenuW(m, 0x800, 0, null());
        }
        AppendMenuW(m, 0, TODO, ancho(t("Seleccionar &todo\tCtrl+A")).as_ptr());
        AppendMenuW(m, 0, BUSCAR, ancho(t("&Buscar…\tCtrl+F")).as_ptr());
        AppendMenuW(m, 0x800, 0, null());
        AppendMenuW(m, if marcada { 8 } else { 0 }, MARCAR, ancho(t("&Marcar esta página\tCtrl+D")).as_ptr());
        AppendMenuW(m, 0, COPIAR_PAGINA, ancho(t("Copiar la &página como imagen")).as_ptr());
        let mut p = POINT { x, y };
        ClientToScreen(v, &mut p);
        TrackPopupMenu(m, 0, p.x, p.y, 0, v, null());
        DestroyMenu(m);
    }
}

/// El de una nota, un subrayado o cualquier otra cosa puesta encima, en la ventana `en`.
fn menu_de_nota(v: H, en: H, (x, y): (i32, i32), pagina: usize, id: u64, clase: Clase, vacia: bool) {
    let abre = match clase {
        Clase::Letrero => Some(t("&Cambiar el texto…")),
        Clase::Distancia | Clase::Area | Clase::Otra => None,
        Clase::Nota => Some(t("&Abrir la nota…")),
        _ if vacia => Some(t("&Añadir un comentario…")),
        _ => Some(t("&Abrir la nota…")),
    };
    let que: Vec<_> = abre.map(|t| (ABRE_NOTA, t, false)).into_iter().chain([(QUITA_NOTA, t("&Quitar"), false)]).collect();
    match elige_de(en, x, y, &que) {
        ABRE_NOTA => anotar::abre_nota(v, pagina, id),
        QUITA_NOTA => anotar::quita(v, pagina, id),
        _ => {}
    }
}
/// El de un renglón de la lista de notas, que va en la ventana `hijo`.
pub fn menu_de_fila(v: H, hijo: H, x: i32, y: i32, i: usize) {
    let n = con(|a| {
        let (pagina, id, clase) = a.nota_de_fila(i)?;
        let n = a.vista.as_ref()?.nota(pagina, id)?;
        (!n.fija).then_some((pagina, id, clase, n.texto.is_empty()))
    });
    if let Some(Some((pagina, id, clase, vacia))) = n {
        menu_de_nota(v, hijo, (x, y), pagina, id, clase, vacia);
    }
}

/// El de un marcador de los del panel `hijo`, que es una ventana dentro de la nuestra.
pub fn menu_de_marca(v: H, hijo: H, x: i32, y: i32, i: usize) {
    match elige_de(hijo, x, y, &[(NOMBRA_MARCA, t("&Cambiar el nombre…"), false), (QUITA_MARCA, t("&Quitar"), false)]) {
        NOMBRA_MARCA => nombra_marca(v, i),
        QUITA_MARCA => quita_marca(i),
        _ => {}
    }
}

/// Saca un menú, con una señal en lo que esté puesto, y dice qué se ha elegido; cero, nada.
pub fn elige_de<T: AsRef<str>>(v: H, x: i32, y: i32, que: &[(usize, T, bool)]) -> usize {
    unsafe {
        let m = CreatePopupMenu();
        for (id, t, puesta) in que {
            AppendMenuW(m, if *puesta { 8 } else { 0 }, *id, ancho(t.as_ref()).as_ptr());
        }
        let mut p = POINT { x, y };
        ClientToScreen(v, &mut p);
        let r = TrackPopupMenu(m, 0x100, p.x, p.y, 0, v, null());
        DestroyMenu(m);
        r as usize
    }
}

/// Pregunta qué ficheros abrir. `filtro`, como lo quiere Windows: nombre, qué vale, nombre...
pub fn elige(v: H, filtro: &[(&str, &str)]) -> Vec<PathBuf> {
    let mut b = vec![0u16; 65536];
    let filtro: Vec<u16> = filtro.iter().flat_map(|f| [f.0, f.1]).flat_map(ancho).chain([0]).collect();
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.tam = std::mem::size_of::<OPENFILENAMEW>() as u32;
        o.v = v;
        o.filtro = filtro.as_ptr();
        o.fichero = b.as_mut_ptr();
        o.max = b.len() as u32;
        // explorador, varios, que existan, sin «solo lectura», sin cambiar de carpeta
        o.opciones = 0x00080000 | 0x200 | 0x1000 | 0x4 | 0x8;
        if GetOpenFileNameW(&mut o) == 0 {
            return vec![];
        }
    }
    // uno solo viene entero; varios, la carpeta y luego cada nombre
    let v: Vec<PathBuf> = b.split(|c| *c == 0).take_while(|p| !p.is_empty()).map(ruta_de).collect();
    match &v[..] {
        [carpeta, nombres @ ..] if !nombres.is_empty() => nombres.iter().map(|n| carpeta.join(n)).collect(),
        _ => v,
    }
}
pub fn elige_pdf(v: H) -> Vec<PathBuf> {
    elige(v, &[(t("Documentos PDF (*.pdf)"), "*.pdf"), (t("Todos los ficheros"), "*.*")])
}

/// Hace lo que se ha elegido en un menú o con una tecla.
pub fn orden(v: H, id: usize) {
    match id {
        ABRIR => abre_varios(v, elige_pdf(v)),
        CERRAR => {
            if let Some(i) = con(|a| a.cual) {
                pestanas::cierra(v, i);
            }
        }
        GUARDAR => {
            anotar::guarda(v);
        }
        GUARDAR_COMO => {
            anotar::guarda_como(v);
        }
        DESHACER | REHACER => anotar::deshace(v, id == DESHACER),
        RESALTAR => anotar::marca(v, Clase::Resaltado),
        SUBRAYAR => anotar::marca(v, Clase::Subrayado),
        TACHAR => anotar::marca(v, Clase::Tachado),
        NOTA => anotar::usa(v, Util::Nota),
        TEXTO => anotar::usa(v, Util::Texto),
        FLECHA => anotar::usa(v, Util::Figura(Clase::Flecha)),
        RECUADRO => anotar::usa(v, Util::Figura(Clase::Recuadro)),
        NUBE => anotar::usa(v, Util::Figura(Clase::Nube)),
        DISTANCIA => anotar::usa(v, Util::Figura(Clase::Distancia)),
        AREA => anotar::usa(v, Util::Figura(Clase::Area)),
        ESCALA => anotar::usa(v, Util::Escala),
        ORGANIZAR => organiza::abre(v),
        FOTOS => organiza::fotos(v),
        COMPARTIR => compartir::comparte(v),
        SIGUIENTE_PESTANA | ANTERIOR_PESTANA => pestanas::pasa(id == SIGUIENTE_PESTANA),
        OTRA_VENTANA => {
            if let Some(i) = con(|a| a.cual) {
                pestanas::a_otra_ventana(v, i);
            }
        }
        INSTALAR => instala::pregunta(v),
        POR_DEFECTO => instala::por_defecto(v),
        ANOTAR => anotar::alterna_barra(v),
        LAPIZ => anotar::usa(v, Util::Lapiz),
        ROTULADOR => anotar::usa(v, Util::Rotulador),
        GOMA => anotar::usa(v, Util::Goma),
        FIRMA_MANO => anotar::usa(v, Util::Mano),
        NUEVA_MANO => {
            anotar::nueva_mano(v);
        }
        FIRMAR => certificado::empieza(v),
        VER_FIRMAS => certificado::ensena(v),
        SALIR => unsafe {
            PostMessageW(v, WM_CLOSE, 0, 0);
        },
        RECIENTE..=129 => {
            if let Some(Some(r)) = con(|a| a.recientes.v.get(id - RECIENTE).map(|x| x.ruta.clone())) {
                abre(v, r, String::new());
            }
        }
        ACERCAR => {
            con(|a| a.amplia(1.25));
        }
        ALEJAR => {
            con(|a| a.amplia(0.8));
        }
        NORMAL => {
            con(|a| {
                let k = a.vista.as_ref().map_or(1.0, |v| v.normal / v.escala());
                a.amplia(k);
            });
        }
        ANCHO => {
            con(|a| a.mueve(|v| v.ajusta(Ajuste::Ancho)));
        }
        PAGINA => {
            con(|a| a.mueve(|v| v.ajusta(Ajuste::Pagina)));
        }
        NOCHE => {
            con(|a| {
                a.ajustes.noche = !a.ajustes.noche;
                a.ajustes.guarda();
                if let Some(v) = &mut a.vista {
                    v.noche = a.ajustes.noche;
                }
                a.al_dia();
            });
            if let Some((k, n)) = con(|a| (a.normal * 0.75, a.ajustes.noche)) {
                barra::pon(k, n);
            }
        }
        INDICE => {
            let arbol = con(|a| {
                if a.vista.as_ref().and_then(|v| v.indice()).is_none_or(|i| i.is_empty()) {
                    return None;
                }
                a.alterna_panel(Hoja::Indice);
                Some(if a.panel.abierto { a.panel.ventana() } else { v })
            });
            // con el índice recién abierto, las flechas son suyas
            if let Some(Some(f)) = arbol {
                unsafe { SetFocus(f) };
            }
            barra::coloca();
        }
        MINIATURAS | MARCADORES | NOTAS | CAPAS | LISTA => {
            con(|a| {
                if a.vista.is_some() && (id != CAPAS || !a.capas.is_empty()) {
                    a.alterna_panel(match id {
                        MINIATURAS => Hoja::Paginas,
                        MARCADORES => Hoja::Marcadores,
                        NOTAS => Hoja::Notas,
                        CAPAS => Hoja::Capas,
                        _ => Hoja::Resultados,
                    });
                }
            });
            unsafe { SetFocus(v) };
            barra::coloca();
        }
        DE_UNA => {
            con(|a| a.reparte(|a| a.de_una = !a.de_una));
        }
        DOBLE => {
            con(|a| a.reparte(|a| a.doble = !a.doble));
        }
        PORTADA => {
            con(|a| a.reparte(|a| a.portada = !a.portada));
        }
        GIRAR | GIRAR_ATRAS => {
            con(|a| a.mira(|v| v.gira(v.giro() + if id == GIRAR { 1 } else { 3 })));
        }
        RECORTAR => {
            con(|a| a.mira(|v| v.pon_recorte(!v.recorta())));
        }
        MARCAR => {
            con(|a| a.marca());
        }
        IMPRIMIR => imprime(v),
        COPIAR_FICHERO => copia_fichero(v),
        COPIAR_PAGINA => copia_pagina(v),
        ENSENAR => ensena_fichero(v),
        ATRAS => {
            con(|a| a.mueve(|v| v.atras()));
        }
        ADELANTE => {
            con(|a| a.mueve(|v| v.adelante()));
        }
        COPIAR => copia(v),
        TODO => {
            con(|a| a.mueve(|v| v.coge_todo()));
        }
        BUSCAR => abre_barra(v),
        OTRA | LA_DE_ANTES => {
            if barra::abierta() {
                salta(id == OTRA);
            } else {
                abre_barra(v);
            }
        }
        COMPLETA => completa(v),
        IR => {
            let Some(Some((p, n, k))) = con(|a| a.vista.as_ref().map(|v| (v.pagina() + 1, v.paginas(), a.normal * 0.75))) else { return };
            if let Some(t) = pregunta(v, t("Ir a la página"), &di("Número de página, de 1 a {}:", &[&n]), &p.to_string(), false, true, k) {
                if let Ok(i) = t.trim().parse::<usize>() {
                    con(|a| a.mueve(|v| v.salta_a(i.max(1) - 1)));
                }
            }
        }
        SIGUIENTE => {
            con(|a| a.mueve(|v| _ = v.pasa(true)));
        }
        ANTERIOR => {
            con(|a| a.mueve(|v| _ = v.pasa(false)));
        }
        PRIMERA => {
            con(|a| a.mueve(|v| v.salta_a(0)));
        }
        ULTIMA => {
            con(|a| a.mueve(|v| v.salta_a(usize::MAX)));
        }
        ACERCA => avisa(v, &format!("Folium {}\n\n{}", env!("CARGO_PKG_VERSION"), t("Lector de PDF con motor propio.")), 0x40),
        _ => {}
    }
}

pub fn tecla(v: H, k: usize) -> bool {
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let mayus = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let alto = con(|a| a.alto()).unwrap_or(0.0);
    let id = match (ctrl, k) {
        (true, VK_O) if mayus => ORGANIZAR,
        (true, VK_O) => ABRIR,
        (true, VK_TAB) if mayus => ANTERIOR_PESTANA,
        (true, VK_TAB) => SIGUIENTE_PESTANA,
        (true, VK_W) => CERRAR,
        (true, VK_S) if mayus => GUARDAR_COMO,
        (true, VK_S) => GUARDAR,
        (true, VK_Z) if mayus => REHACER,
        (true, VK_Z) => DESHACER,
        (true, VK_Y) => REHACER,
        (true, VK_H) => RESALTAR,
        (true, VK_U) => SUBRAYAR,
        (true, VK_T) if mayus => TEXTO,
        (true, VK_T) => TACHAR,
        (true, VK_E) => ANOTAR,
        (false, VK_DELETE) => {
            anotar::quita_elegida(v);
            return true;
        }
        (true, VK_G) => IR,
        (true, VK_N) => NOCHE,
        (true, VK_C | VK_INSERT) => COPIAR,
        (true, VK_A) => TODO,
        (true, VK_F) => BUSCAR,
        (false, VK_F3) => {
            if mayus {
                LA_DE_ANTES
            } else {
                OTRA
            }
        }
        (true, VK_OEM_PLUS | VK_ADD) => ACERCAR,
        (true, VK_OEM_MINUS | VK_SUBTRACT) => ALEJAR,
        (true, VK_0 | VK_NUMPAD0) => ANCHO,
        (true, VK_1 | VK_NUMPAD1) => NORMAL,
        (true, VK_2 | VK_NUMPAD2) => PAGINA,
        (true, VK_4 | VK_NUMPAD4) => DE_UNA,
        (true, VK_5 | VK_NUMPAD5) => DOBLE,
        (true, VK_R) => {
            if mayus {
                GIRAR_ATRAS
            } else {
                GIRAR
            }
        }
        (true, VK_M) if mayus => DISTANCIA,
        (true, VK_M) => RECORTAR,
        (true, VK_D) => MARCAR,
        (true, VK_P) => IMPRIMIR,
        (false, VK_F5) => MINIATURAS,
        (false, VK_F6) => MARCADORES,
        (false, VK_F7) => NOTAS,
        (false, VK_F8) => CAPAS,
        (_, VK_HOME) => PRIMERA,
        (_, VK_END) => ULTIMA,
        (false, VK_F11) => COMPLETA,
        (false, VK_F4) => INDICE,
        (false, VK_BACK) => ATRAS,
        (false, VK_ESCAPE) => {
            if con(|a| a.vista.as_ref().is_some_and(|v| v.figura().is_some())) == Some(true) {
                con(|a| a.mueve(|v| v.deja_figura()));
            } else if con(|a| a.anotar.util != Util::Nada) == Some(true) {
                // primero se deja lo que se estuviera haciendo, y luego la barra
                con(|a| {
                    a.anotar.util = Util::Nada;
                    a.calla();
                    a.mueve(|v| v.deja_trazo());
                });
                tinta::al_dia();
            } else if tinta::abierta() {
                anotar::deja(v);
            } else if con(|a| a.anotar.elegida.is_some()) == Some(true) {
                con(|a| {
                    a.anotar.elegida = None;
                    a.mueve(|v| v.marco = None);
                });
            } else if barra::abierta() {
                cierra_barra();
            } else if con(|a| a.vista.as_ref().is_some_and(|v| v.seleccion().is_some())) == Some(true) {
                con(|a| a.mueve(|v| v.suelta()));
            } else if imprime::en_marcha() {
                imprime::cancela();
            } else if con(|a| a.antes.is_some()) == Some(true) {
                completa(v);
            }
            return true;
        }
        (false, VK_PRIOR) => {
            con(|a| a.rueda(-alto * 0.9));
            return true;
        }
        (false, VK_NEXT) => {
            con(|a| a.rueda(alto * 0.9));
            return true;
        }
        (false, VK_SPACE) => {
            con(|a| a.rueda(if mayus { -alto * 0.9 } else { alto * 0.9 }));
            return true;
        }
        (false, VK_UP | VK_DOWN) => {
            con(|a| a.rueda(if k == VK_UP { -60.0 } else { 60.0 } * a.normal));
            return true;
        }
        (false, VK_LEFT | VK_RIGHT) => {
            // si no hay nada a los lados, cambian de página
            let cabe = con(|a| a.vista.as_ref().is_none_or(|v| v.ajuste() != Ajuste::Libre)) == Some(true);
            if cabe {
                orden(v, if k == VK_LEFT { ANTERIOR } else { SIGUIENTE });
            } else {
                con(|a| {
                    let d = if k == VK_LEFT { -60.0 } else { 60.0 } * a.normal;
                    a.mueve(|v| v.desplaza(d, 0.0));
                });
            }
            return true;
        }
        _ => return false,
    };
    orden(v, id);
    true
}
