//! Lo que hace cada orden, venga de donde venga, y los menús del botón derecho.
use crate::anotar::{self, util_de, Util};
use crate::api::*;
use crate::app::*;
use crate::idioma::{di, t};
use crate::orden::*;
use crate::ui::catalogo::{self, Tarea};
use crate::ui::lateral::Hoja;
use crate::ui::{barra, buscador};
use crate::{certificado, compartir, instala, medir, organiza, pestanas};
use crate::imprime;
use crate::pregunta::pregunta;
use crate::portapapeles;
use folium_core::anota::Clase;
use folium_core::indice::Destino;
use folium_visor::vista::Ajuste;
use std::path::PathBuf;
use std::ptr::null;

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
        Clase::Otra => None,
        c if c.mide() => None,
        Clase::Nota => Some(t("&Abrir la nota…")),
        _ if vacia => Some(t("&Añadir un comentario…")),
        _ => Some(t("&Abrir la nota…")),
    };
    let lista = (en != v && clase.mide()).then(|| (COPIA_MEDIDAS, t("&Copiar la lista"), false));
    let que: Vec<_> = abre.map(|t| (ABRE_NOTA, t, false)).into_iter().chain([(QUITA_NOTA, t("&Quitar"), false)]).chain(lista).collect();
    match elige_de(en, x, y, &que) {
        ABRE_NOTA => anotar::abre_nota(v, pagina, id),
        QUITA_NOTA => anotar::quita(v, pagina, id),
        COPIA_MEDIDAS => orden(v, COPIA_MEDIDAS),
        _ => {}
    }
}
/// El de un renglón de la lista de notas, que va en la ventana `hijo`.
pub fn menu_de_fila(v: H, hijo: H, x: i32, y: i32, h: Hoja, i: usize) {
    let n = con(|a| {
        let (pagina, id, clase) = a.nota_de_fila(h, i)?;
        let n = a.vista.as_ref()?.nota(pagina, id)?;
        (!n.fija).then_some((pagina, id, clase, n.texto.is_empty()))
    });
    if let Some(Some((pagina, id, clase, vacia))) = n {
        menu_de_nota(v, hijo, (x, y), pagina, id, clase, vacia);
    } else if h == Hoja::Medidas && elige_de(hijo, x, y, &[(COPIA_MEDIDAS, t("&Copiar la lista"), false)]) != 0 {
        orden(v, COPIA_MEDIDAS);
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

/// Saca un menú, con una señal en lo que esté puesto, y dice qué se ha elegido; cero, nada. Lo que lleve un cero solo se lee.
pub fn elige_de<T: AsRef<str>>(v: H, x: i32, y: i32, que: &[(usize, T, bool)]) -> usize {
    unsafe {
        let m = CreatePopupMenu();
        for (id, t, puesta) in que {
            AppendMenuW(m, if *id == 0 { 3 } else if *puesta { 8 } else { 0 }, *id, ancho(t.as_ref()).as_ptr());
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

/// Hace lo que se ha pedido, con un botón, en un menú, en el buscador o con una tecla.
pub fn orden(v: H, id: usize) {
    // con las páginas encima de la mesa, guardar o deshacer es cosa suya
    if organiza::orden(v, id) {
        return;
    }
    if let Some(u) = util_de(id) {
        // y lo que se hace sobre el documento, con él delante
        if organiza::sale(v) {
            anotar::usa(v, u);
        }
        return;
    }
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
        ORGANIZAR | PAG_TODAS | PAG_GIRA | PAG_QUITA | PAG_SACA => pon_tarea(v, Tarea::Paginas),
        PAG_PDF | PAG_FOTOS => {
            pon_tarea(v, Tarea::Paginas);
            organiza::orden(v, id);
        }
        FOTOS => organiza::fotos(v),
        UNIR => organiza::une(v),
        COMPARTIR => compartir::comparte(v),
        BUSCADOR => buscador::abre(v),
        SIGUIENTE_PESTANA | ANTERIOR_PESTANA => pestanas::pasa(v, id == SIGUIENTE_PESTANA),
        OTRA_VENTANA => {
            if let Some(i) = con(|a| a.cual) {
                pestanas::a_otra_ventana(v, i);
            }
        }
        INSTALAR => instala::pregunta(v),
        POR_DEFECTO => instala::por_defecto(v),
        NUEVA_MANO => anotar::nueva_mano(v),
        ESCALA => {
            if organiza::sale(v) {
                let mut p = POINT::default();
                unsafe {
                    GetCursorPos(&mut p);
                    ScreenToClient(v, &mut p);
                }
                let (izq, arr) = con(|a| (a.izq(), a.arr())).unwrap_or_default();
                medir::cambia_escala(v, p.x - izq, (p.y - arr).max(0));
            }
        }
        IMAN => medir::iman(),
        COPIA_MEDIDAS => {
            if let Some(t) = con(|a| a.medidas_para_copiar()).filter(|t| !t.is_empty()) {
                portapapeles::pon(v, &t);
                con(|a| a.dice(crate::idioma::t("Medidas copiadas. Puedes pegarlas en una hoja de cálculo")));
            }
        }
        FIRMAR | VER_FIRMAS => {
            pon_tarea(v, Tarea::Firmar);
            if con(|a| a.tarea) != Some(Tarea::Firmar) {
            } else if id == FIRMAR {
                certificado::empieza(v);
            } else {
                certificado::ensena(v);
            }
        }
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
                a.viste();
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
        MINIATURAS | MARCADORES | NOTAS | MEDIDAS | CAPAS | LISTA => {
            if !organiza::sale(v) {
                return;
            }
            con(|a| {
                if a.vista.is_some() && (id != CAPAS || !a.capas.is_empty()) {
                    a.alterna_panel(match id {
                        MINIATURAS => Hoja::Paginas,
                        MARCADORES => Hoja::Marcadores,
                        NOTAS => Hoja::Notas,
                        CAPAS => Hoja::Capas,
                        MEDIDAS => Hoja::Medidas,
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
        BUSCAR if organiza::activa() => {}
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
        (true, VK_K) => BUSCADOR,
        (true, VK_TAB) if mayus => ANTERIOR_PESTANA,
        (true, VK_TAB) => SIGUIENTE_PESTANA,
        (true, VK_Z) if mayus => REHACER,
        (false, VK_DELETE) => {
            anotar::quita_elegida(v);
            return true;
        }
        (true, VK_INSERT) => COPIAR,
        (false, VK_F3) => {
            if mayus {
                LA_DE_ANTES
            } else {
                OTRA
            }
        }
        // las del teclado de los números
        (true, VK_ADD) => ACERCAR,
        (true, VK_SUBTRACT) => ALEJAR,
        (true, VK_NUMPAD0) => ANCHO,
        (true, VK_NUMPAD1) => NORMAL,
        (true, VK_NUMPAD2) => PAGINA,
        (true, VK_NUMPAD4) => DE_UNA,
        (true, VK_NUMPAD5) => DOBLE,
        (_, VK_HOME) => PRIMERA,
        (_, VK_END) => ULTIMA,
        (false, VK_BACK) if medir::quita_punto() => return true,
        (false, VK_BACK) => ATRAS,
        (false, VK_RETURN) if medir::acaba(v) => return true,
        (false, VK_ESCAPE) => {
            if con(|a| a.vista.as_ref().is_some_and(|v| v.figura().is_some())) == Some(true) {
                con(|a| a.mueve(|v| v.deja_figura()));
            } else if con(|a| a.anotar.util != Util::Nada) == Some(true) {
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
        _ => match catalogo::por_tecla(ctrl, mayus, k) {
            Some(id) => id,
            None => return false,
        },
    };
    orden(v, id);
    true
}
