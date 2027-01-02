//! La ventana principal: crearla y repartir lo que avisa Windows.
use crate::anotar::{self, se_coge, Gesto, Util};
use crate::api::*;
use crate::app::*;
use crate::orden::{ADELANTE, ATRAS};
use crate::ordenes::{menu_de_boton, orden, tecla};
use crate::idioma::t;
use crate::ui::cinta::{self, Que};
use crate::ui::lateral::Lado;
use crate::ui::pintor::avisa_al_salir;
use crate::ui::{barra, flotante, lateral, panel};
use crate::{campos, compartir, fotos, imprime, instala, medir, organiza, pestanas, portapapeles};
use folium_core::formulario::Tipo;
use folium_core::indice::Destino;
use folium_visor::vista::{Ajuste, Vista};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// Los puntos que se calculan en cada tesela con muchísimo detalle: tres por lado de píxel. Más casi no se nota, y tarda veinte
/// veces más.
const PUNTOS: usize = 10_000_000;

/// Lo que se le manda a otra ventana de Folium para que abra un fichero.
const ABRE: usize = 0xF0110;

/// Le pide a una ventana que ya esté abierta que lo abra ella en otra pestaña. Falso si no la hay o está con una pregunta.
unsafe fn a_la_de_antes(f: &std::ffi::OsStr) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let v = FindWindowW(ancho("Folium").as_ptr(), null());
    let Ok(ruta) = std::path::absolute(f) else { return false };
    if v.is_null() || IsWindowEnabled(v) == 0 {
        return false;
    }
    let ruta: Vec<u16> = ruta.as_os_str().encode_wide().collect();
    let d = COPYDATASTRUCT { que: ABRE, n: ruta.len() as u32 * 2, p: ruta.as_ptr() as *const _ };
    // es a este programa al que se acaba de llamar: puede poner delante a quien quiera
    if IsIconic(v) != 0 {
        ShowWindow(v, 9);
    }
    SetForegroundWindow(v);
    SendMessageW(v, WM_COPYDATA, 0, &d as *const _ as isize) == 1
}

pub fn arranca() {
    let mut args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if instala::manda(&args) {
        return;
    }
    let sola = args.first().is_some_and(|a| a == "--aparte");
    if sola {
        args.remove(0);
    }
    // al abrir varios a la vez Windows llama una vez por cada uno: que el segundo espere a que el primero tenga ventana
    let turno = unsafe { CreateMutexW(null_mut(), 0, ancho("Folium-arranca").as_ptr()) };
    unsafe { WaitForSingleObject(turno, 5000) };
    if !sola && !args.is_empty() && args.iter().all(|f| unsafe { a_la_de_antes(f) }) {
        return;
    }
    // hay alguien esperando a que se vea nítido: cuenta más acabar pronto que el último punto
    folium_core::freno::limita(folium_core::freno::hilos(), PUNTOS, usize::MAX);
    folium_core::freno::sin_repaso();
    unsafe {
        // cada pantalla, con su escala
        if let Some(p) = quiza("user32.dll", "SetProcessDpiAwarenessContext") {
            let f: extern "system" fn(isize) -> i32 = std::mem::transmute(p);
            f(-4);
        } else if let Some(p) = quiza("user32.dll", "SetProcessDPIAware") {
            let f: extern "system" fn() -> i32 = std::mem::transmute(p);
            f();
        }
        let inst = GetModuleHandleW(null());
        let clase = ancho("Folium");
        let icono = LoadIconW(inst, 1);
        let c = WNDCLASSEXW {
            tam: std::mem::size_of::<WNDCLASSEXW>() as u32,
            estilo: 8, // doble clic
            proc_: ventana,
            mas_clase: 0,
            mas_ventana: 0,
            inst,
            icono,
            cursor: LoadCursorW(null_mut(), 32512),
            fondo: null_mut(),
            menu: null(),
            nombre: clase.as_ptr(),
            icono_peq: icono,
        };
        RegisterClassExW(&c);
        let v = CreateWindowExW(0x10, clase.as_ptr(), ancho("Folium").as_ptr(), 0x00CF0000 | 0x02000000, i32::MIN, i32::MIN, i32::MIN, i32::MIN, null_mut(), null_mut(), inst, null_mut());
        let dc = GetDC(v);
        let ppp = GetDeviceCaps(dc, 88).max(72);
        ReleaseDC(v, dc);
        pon_iconos(v, ppp);
        App::pon_en_marcha(v, ppp as f64 / 72.0);
        con(|a| a.al_dia());
        // al empezar, a lo alto de la pantalla y con sitio para todas las herramientas
        let mut mi = MONITORINFO { tam: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(MonitorFromWindow(v, 1), &mut mi) != 0 {
            let (w, h) = (mi.libre.x1 - mi.libre.x0, mi.libre.y1 - mi.libre.y0);
            let q = (1280 * ppp / 96).min(w * 95 / 100);
            SetWindowPos(v, null_mut(), mi.libre.x0 + (w - q) / 2, mi.libre.y0 + h / 20, q, h * 9 / 10, 0x24);
        }
        ShowWindow(v, 1);
        DragAcceptFiles(v, 1);
        ReleaseMutex(turno);
        abre_varios(v, args.into_iter().map(PathBuf::from).collect());
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// Le da a la ventana los iconos del tamaño justo en esta pantalla: 24 puntos en la barra de tareas y 16 en el título.
/// El de la clase es de 32, y la barra de tareas lo encogería hasta hacerlo borroso.
unsafe fn pon_iconos(v: H, ppp: i32) {
    for (cual, puntos) in [(1, 24), (0, 16)] {
        let n = (puntos * ppp + 48) / 96;
        let nuevo = LoadImageW(GetModuleHandleW(null()), 1, 1, n, n, 0);
        if !nuevo.is_null() {
            let viejo = SendMessageW(v, WM_SETICON, cual, nuevo as isize) as H;
            if !viejo.is_null() {
                DestroyIcon(viejo);
            }
        }
    }
}

/// Se ha usado Alt con una flecha y aún no se ha soltado.
static ALT_GASTADO: AtomicBool = AtomicBool::new(false);

/// El botón de la ventana que se ha apretado, hasta que se suelte.
static APRETADO: AtomicUsize = AtomicUsize::new(0);
/// Lo que mide el borde por el que se agranda la ventana.
fn borde() -> i32 {
    unsafe { GetSystemMetrics(33) + GetSystemMetrics(92) }
}
/// Los botones de la ventana, como los llama Windows.
fn de_marco(que: usize) -> Option<Que> {
    match que {
        8 => Some(Que::Minimiza),
        9 => Some(Que::Maximiza),
        20 => Some(Que::Cierra),
        _ => None,
    }
}
/// La franja del título es nuestra, con las pestañas dentro: aquí se le dice a Windows dónde queda cada parte de la ventana, y los bordes
/// y los gestos siguen siendo los suyos. Nada si el aviso no era de esto.
unsafe fn marco(v: H, m: u32, w: usize, l: isize) -> Option<isize> {
    match m {
        // cinco puntos, y el cuarto es lo menos que puede medir la ventana
        WM_GETMINMAXINFO => {
            let k = con(|a| a.normal * 0.75)?;
            (*(l as *mut [POINT; 5]))[3] = POINT { x: (cinta::ANCHO_MINIMO * k) as i32, y: (360.0 * k) as i32 };
            Some(0)
        }
        WM_NCCALCSIZE if w != 0 && GetWindowLongPtrW(v, -16) & 0x00C00000 == 0x00C00000 => {
            let r = &mut *(l as *mut RECT);
            let y = r.y0;
            DefWindowProcW(v, m, w, l);
            // maximizada, la ventana se sale de la pantalla lo que mide el borde
            r.y0 = y + if IsZoomed(v) != 0 { borde() } else { 0 };
            Some(0)
        }
        WM_NCHITTEST => {
            let d = DefWindowProcW(v, m, w, l);
            if d != 1 {
                return Some(d);
            }
            let mut p = POINT { x: (l & 0xffff) as i16 as i32, y: (l >> 16 & 0xffff) as i16 as i32 };
            ScreenToClient(v, &mut p);
            let (boton, libre) = cinta::de_la_ventana(p.x, p.y);
            let mut r = RECT::default();
            GetClientRect(v, &mut r);
            let (b, con_marco) = (GetSystemMetrics(33), GetWindowLongPtrW(v, -16) & 0x00040000 != 0);
            Some(if con_marco && p.y < b && IsZoomed(v) == 0 {
                // por arriba también se agranda, y por las esquinas
                if p.x < 2 * b { 13 } else if p.x >= r.x1 - 2 * b { 14 } else { 12 }
            } else {
                match boton {
                    Some(Que::Minimiza) => 8,
                    Some(Que::Maximiza) => 9,
                    Some(_) => 20,
                    None if libre => 2,
                    None => 1,
                }
            })
        }
        WM_NCMOUSEMOVE => {
            cinta::encima(de_marco(w));
            avisa_al_salir(v, true);
            None
        }
        WM_NCMOUSELEAVE => {
            cinta::encima(None);
            None
        }
        // si los atendiera él, pintaría los suyos encima
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if de_marco(w).is_some() => {
            APRETADO.store(w, Ordering::Relaxed);
            Some(0)
        }
        WM_NCLBUTTONUP if de_marco(w).is_some() => {
            if APRETADO.swap(0, Ordering::Relaxed) == w {
                let que = match w {
                    8 => 0xF020,
                    9 if IsZoomed(v) != 0 => 0xF120,
                    9 => 0xF030,
                    _ => 0xF060,
                };
                PostMessageW(v, WM_SYSCOMMAND, que, 0);
            }
            Some(0)
        }
        WM_ACTIVATE => {
            cinta::activa(w & 0xffff != 0);
            None
        }
        // que no repinte el título de siempre: no lo hay
        WM_NCACTIVATE => Some(DefWindowProcW(v, m, w, -1)),
        // la tecla Alt sola sacaba los menús: ahora, «Más opciones»
        WM_SYSCOMMAND if w & 0xFFF0 == 0xF100 && l == 0 => {
            cinta::mas(v);
            Some(0)
        }
        _ => None,
    }
}

unsafe extern "system" fn ventana(v: H, m: u32, w: usize, l: isize) -> isize {
    if let Some(r) = marco(v, m, w, l) {
        return r;
    }
    let (lx, ly) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    // el documento empieza donde acaba el panel
    let (dx, dy) = match m {
        WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_MBUTTONUP | WM_RBUTTONDOWN | WM_SETCURSOR | WM_GESTURE => con(|a| (a.izq(), a.arr())).unwrap_or((0, 0)),
        _ => (0, 0),
    };
    let (lx, ly) = if matches!(m, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) { (lx, ly) } else { (lx - dx, ly - dy) };
    match m {
        WM_PAINT => {
            let mut p: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(v, &mut p);
            con(|a| a.pinta(dc));
            EndPaint(v, &p);
            return 0;
        }
        WM_ERASEBKGND => return 1, // el fondo ya lo pintamos nosotros
        WM_SIZE => {
            con(|a| {
                if w != 1 && lx > 0 && ly > 0 {
                    a.al_dia();
                }
                a.repinta();
            });
            barra::coloca();
            return 0;
        }
        HAY_TESELA => {
            con(|a| {
                // las medidas de las páginas también llegan por aquí
                a.mueve(|v| v.pon_al_dia());
                a.haz_portada();
            });
            return 0;
        }
        COLOCA => {
            coloca();
            return 0;
        }
        HAY_LIBRO => {
            llega(v);
            return 0;
        }
        WM_TIMER if w == RELOJ_LIBRO => {
            KillTimer(v, RELOJ_LIBRO);
            llega(v);
            return 0;
        }
        WM_COPYDATA if l != 0 => {
            let d = &*(l as *const COPYDATASTRUCT);
            if d.que != ABRE || d.p.is_null() || d.n > 65536 {
                return 0;
            }
            let ruta = ruta_de(std::slice::from_raw_parts(d.p as *const u16, d.n as usize / 2));
            abre(v, ruta, String::new());
            return 1;
        }
        HAY_COMPARTIR => {
            compartir::llega(v);
            return 0;
        }
        HAY_NOTAS => {
            con(|a| {
                a.lee_notas();
                a.al_dia();
            });
            return 0;
        }
        panel::VE_A_ENTRADA => {
            panel::llega(v, w);
            return 0;
        }
        HAY_COPIA => {
            if let Some(t) = COPIADO.lock().unwrap().take() {
                portapapeles::pon(v, &t);
            }
            return 0;
        }
        HAY_IMAGEN => {
            if let Some((w, h, px, ppp)) = IMAGEN.lock().unwrap().take() {
                let bien = portapapeles::pon_imagen(v, w, h, &px, ppp);
                con(|a| a.dice(if bien { t("Página copiada como imagen") } else { t("No se ha podido copiar") }));
            }
            return 0;
        }
        HAY_IMPRESO => {
            va_imprimiendo(v);
            return 0;
        }
        WM_CLOSE if !pestanas::se_dejan(v) => return 0,
        WM_CLOSE if imprime::en_marcha() => {
            // a medias no se puede dejar: o se acaba o se cancela
            if MessageBoxW(v, ancho(t("Todavía se está imprimiendo. ¿Quieres cerrar y dejarlo a medias?")).as_ptr(), ancho("Folium").as_ptr(), 0x134) != 6 {
                return 0;
            }
            imprime::cancela();
            let t = Instant::now();
            while imprime::en_marcha() && t.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        WM_COMMAND => {
            orden(v, w & 0xffff);
            return 0;
        }
        WM_KEYDOWN if con(|a| a.deja_solo()) == Some(true) && w == VK_ESCAPE => return 0,
        WM_KEYDOWN if organiza::tecla_de(v, w) || tecla(v, w) => return 0,
        WM_SYSKEYDOWN if w == VK_F11 => {
            completa(v);
            return 0;
        }
        // volver y adelante: con las flechas o con los botones del lado del ratón
        WM_SYSKEYDOWN if w == VK_LEFT || w == VK_RIGHT => {
            orden(v, if w == VK_LEFT { ATRAS } else { ADELANTE });
            ALT_GASTADO.store(true, Ordering::Relaxed);
            return 0;
        }
        // soltar Alt después de eso no es pedir el menú
        WM_SYSKEYUP | WM_KEYUP if w == VK_MENU && ALT_GASTADO.swap(false, Ordering::Relaxed) => return 0,
        WM_NOTIFY if l != 0 => {
            let n = &*(l as *const NMHDR);
            if n.codigo == NM_CUSTOMDRAW {
                return panel::pinta_fila(l as *mut NMTVCUSTOMDRAW);
            }
        }
        WM_XBUTTONUP => {
            orden(v, if w >> 16 & 0xffff == 1 { ATRAS } else { ADELANTE });
            return 1;
        }
        // si se apaga, Windows dirá que falta algo por guardar
        WM_QUERYENDSESSION => {
            campos::acaba(true);
            return !pestanas::sin_guardar() as isize;
        }
        WM_ENDSESSION if w != 0 => {
            con(|a| a.guarda());
            return 0;
        }
        WM_VSCROLL if l != 0 => {
            let mut s = SCROLLINFO { tam: 28, que: 0x17, min: 0, max: 0, pagina: 0, pos: 0, pista: 0 };
            GetScrollInfo(l as H, 2, &mut s);
            con(|a| {
                let alto = a.alto();
                a.pista = w & 0xffff == 5;
                match w & 0xffff {
                    0 => a.rueda(-40.0 * a.normal),
                    1 => a.rueda(40.0 * a.normal),
                    2 => a.rueda(-alto * 0.9),
                    3 => a.rueda(alto * 0.9),
                    4 | 5 => a.mueve(|v| {
                        let k = (1e9 / v.barra().2.max(1.0)).min(1.0);
                        v.a_barra(s.pista as f64 / k);
                    }),
                    6 => a.mueve(|v| v.ve_a(0)),
                    7 => a.mueve(|v| v.ve_a(usize::MAX)),
                    _ => a.repinta(),
                }
            });
            return 0;
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            con(|a| a.deja_solo());
            let d = (w >> 16) as u16 as i16 as f64 / 120.0;
            let mut p = POINT { x: lx, y: ly };
            ScreenToClient(v, &mut p);
            (p.x, p.y) = (p.x - dx, p.y - dy);
            let lado = m == WM_MOUSEHWHEEL || w & 4 != 0;
            let ctrl = w & 8 != 0 || GetKeyState(VK_CONTROL as i32) < 0;
            let w = con(|a| a.hueco().0).unwrap_or(0);
            let panel = if p.x < 0 { Some(Lado::Izquierdo) } else { (p.x > w).then_some(Lado::Derecho) };
            if panel.is_some_and(|l| !ctrl && !lado && lateral::rueda(l, d)) {
                return 0;
            }
            con(|a| {
                if ctrl {
                    a.mueve(|v| v.amplia(1.2f64.powf(d), p.x as f64, p.y as f64));
                } else if lado {
                    let d = if m == WM_MOUSEHWHEEL { d } else { -d } * 60.0 * a.normal;
                    a.mueve(|v| v.desplaza(d, 0.0));
                } else {
                    a.rueda(-d * 75.0 * a.normal);
                }
            });
            return 0;
        }
        WM_TIMER if w == RELOJ_RUEDA => {
            con(|a| a.paso_rueda());
            return 0;
        }
        WM_TIMER if w == RELOJ_ORILLA => {
            con(|a| a.orilla());
            return 0;
        }
        WM_TIMER if w == RELOJ_AVISO => {
            con(|a| a.calla());
            return 0;
        }
        WM_RBUTTONUP => {
            // midiendo punto a punto, es la otra forma de acabar
            if con(|a| a.por_puntos()) == Some(true) {
                medir::acaba(v);
            } else if con(|a| a.flota.is_some()) != Some(true) {
                menu_de_boton(v, lx, ly);
            }
            return 0;
        }
        // desplazándose con la rueda, cualquier botón lo deja
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_MBUTTONDOWN | WM_RBUTTONDOWN if con(|a| a.deja_solo()) == Some(true) => return 0,
        WM_MBUTTONDOWN => {
            SetFocus(v);
            con(|a| a.va_solo(lx, ly));
            return 0;
        }
        WM_MBUTTONUP => {
            con(|a| a.suelta_rueda(lx, ly));
            return 0;
        }
        WM_TIMER if w == RELOJ_SOLO => {
            con(|a| a.paso_solo());
            return 0;
        }
        WM_KILLFOCUS => {
            con(|a| a.deja_solo());
        }
        // el borde de un panel: se lleva, y con dos clics vuelve a como venía
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if con(|a| a.coge_borde(lx, ly, m == WM_LBUTTONDBLCLK)) == Some(true) => {
            SetCapture(v);
            return 0;
        }
        WM_MOUSEMOVE if con(|a| a.lleva_borde(lx + dx)) == Some(true) => return 0,
        WM_LBUTTONUP if con(|a| a.borde.is_some()) == Some(true) => {
            ReleaseCapture();
            return 0;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if flotante::toca(v, lx, ly) => {
            SetFocus(v);
            return 0;
        }
        WM_LBUTTONDOWN => {
            SetFocus(v);
            SetCapture(v);
            // sin documento, las fichas de los últimos
            let ficha = con(|a| {
                a.apunta_a(Some((lx, ly)));
                a.inicio.encima.and_then(|i| a.recientes.v.get(i)).map(|u| u.ruta.clone())
            });
            if let Some(Some(r)) = ficha {
                ReleaseCapture();
                abre(v, r, String::new());
                return 0;
            }
            if anotar::aprieta(lx, ly) {
                return 0;
            }
            con(|a| {
                a.falta = 0.0;
                let (x, y) = (lx as f64, ly as f64);
                // si se suelta sin haberse movido, se sigue; si no, era para seleccionar o arrastrar
                a.pulsado = a.vista.as_ref().and_then(|v| v.enlace(x, y)).map(|d| (d, lx, ly));
                if a.vista.as_ref().is_some_and(|v| v.hay_letra(x, y)) {
                    let mayus = GetKeyState(VK_SHIFT as i32) < 0;
                    let triple = a.doble.take().is_some_and(|d| d.0.elapsed() < Duration::from_millis(GetDoubleClickTime() as u64) && (d.1 - lx).abs() + (d.2 - ly).abs() < 8);
                    a.coge = true;
                    SetTimer(a.v, RELOJ_ORILLA, 30, null());
                    a.mueve(|v| {
                        if triple {
                            v.coge_mas(x, y, true);
                        } else if mayus && v.seleccion().is_some() {
                            v.estira_hasta(x, y);
                        } else {
                            v.coge(x, y);
                        }
                    });
                    return;
                }
                a.mueve(|v| v.suelta());
                a.arrastra = Some(POINT { x: lx, y: ly });
            });
            return 0;
        }
        WM_MOUSEMOVE if anotar::arrastra(lx, ly) => return 0,
        WM_MOUSEMOVE => {
            con(|a| {
                if a.coge {
                    a.mueve(|v| v.estira_hasta(lx as f64, ly as f64));
                } else if let Some(p) = a.arrastra {
                    a.arrastra = Some(POINT { x: lx, y: ly });
                    a.mueve(|v| v.desplaza((p.x - lx) as f64, (p.y - ly) as f64));
                }
                a.apunta_a(Some((lx, ly)));
            });
            return 0;
        }
        WM_MOUSELEAVE => {
            con(|a| {
                if a.vista.as_mut().is_some_and(|v| v.deja_de_apuntar()) {
                    a.repinta();
                }
                a.apunta_a(None)
            });
            return 0;
        }
        WM_LBUTTONUP if con(|a| a.anotar.gesto != Gesto::Nada || matches!(a.anotar.util, Util::Nota | Util::Texto)) == Some(true) => {
            // se suelta ya: lo que venga puede sacar otra ventana
            let g = con(|a| std::mem::take(&mut a.anotar.gesto));
            ReleaseCapture();
            con(|a| a.anotar.gesto = g.unwrap_or_default());
            anotar::suelta(v, lx, ly);
            return 0;
        }
        WM_LBUTTONUP => {
            let d = con(|a| {
                let (d, x, y) = a.pulsado.take()?;
                let quieto = ((x - lx).abs() + (y - ly).abs()) as f64 <= 4.0 * a.normal * 0.75;
                quieto.then(|| {
                    a.seguido = Some(Instant::now());
                    a.mueve(|v| v.suelta());
                    d
                })
            });
            let cogido = con(|a| a.coge) == Some(true);
            ReleaseCapture();
            if cogido {
                anotar::marca_lo_cogido(v);
            }
            if let Some(Some(d)) = d {
                sigue(v, &d);
                con(|a| a.apunta_a(matches!(d, Destino::Fuera(_)).then_some((lx, ly))));
            }
            return 0;
        }
        WM_CAPTURECHANGED => {
            con(|a| {
                a.suelta_raton();
                a.suelta_borde();
                // nos lo han quitado a medias
                if let (true, Some(v)) = (std::mem::take(&mut a.anotar.gesto) != Gesto::Nada, &mut a.vista) {
                    v.deja_trazo();
                    v.deja_figura();
                    v.deja_hueco();
                }
            });
            return 0;
        }
        // dibujando, dos clics seguidos son dos trazos
        WM_LBUTTONDBLCLK if con(|a| !matches!(a.anotar.util, Util::Nada | Util::Marca(_))) == Some(true) || con(|a| a.vista.as_ref().is_some_and(|v| v.campo_en(lx as f64, ly as f64).is_some())) == Some(true) => {
            SetCapture(v);
            anotar::aprieta(lx, ly);
            return 0;
        }
        WM_LBUTTONDBLCLK => {
            if con(|a| a.seguido.take().is_some_and(|t| t.elapsed() < Duration::from_millis(GetDoubleClickTime() as u64))) == Some(true) {
                return 0;
            }
            // doble clic: coge la palabra; fuera de las letras, de ajustado al ancho a el doble, y vuelta
            SetCapture(v);
            con(|a| {
                let mut cogida = false;
                a.mueve(|v| cogida = v.coge_mas(lx as f64, ly as f64, false));
                if cogida {
                    a.coge = true;
                    a.doble = Some((Instant::now(), lx, ly));
                    return;
                }
                a.mueve(|v| {
                    if v.ajuste() == Ajuste::Ancho {
                        v.amplia(2.0, lx as f64, ly as f64);
                    } else {
                        v.ajusta(Ajuste::Ancho);
                    }
                })
            });
            return 0;
        }
        WM_SETCURSOR if l & 0xffff == 1 && w as H == v => {
            // sobre las letras, la raya de escribir
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            ScreenToClient(v, &mut p);
            (p.x, p.y) = (p.x - dx, p.y - dy);
            let c = con(|a| {
                if a.borde.is_some() || a.borde_en(p.x, p.y).is_some() {
                    return Some(32644);
                }
                if a.inicio.encima.is_some() || a.flota.is_some_and(|q| q != flotante::Que::Nada) {
                    return Some(32649);
                }
                if a.flota.is_some() {
                    return Some(32512);
                }
                let (x, y) = (p.x as f64, p.y as f64);
                match (&a.vista, a.anotar.util) {
                    (Some(v), Util::Nada) => match v.marco_en(x, y) {
                        Some(true) => return Some(32642),
                        Some(false) => return Some(32646),
                        None if a.anotar.gesto == Gesto::Nada && !a.coge => {
                            if v.nota_en(x, y).is_some_and(|n| se_coge(n.1.clase)) {
                                return Some(32649);
                            }
                            if let Some((_, c)) = v.campo_en(x, y) {
                                return Some(if matches!(c.tipo, Tipo::Texto { .. }) { 32513 } else { 32649 });
                            }
                        }
                        None => {}
                    },
                    (Some(_), Util::Marca(_)) => {}
                    (Some(_), _) => return Some(32515),
                    _ => {}
                }
                let enlace = |v: &Vista| !a.coge && v.enlace(p.x as f64, p.y as f64).is_some();
                a.vista.as_ref().map(|v| if a.arrastra.is_some() { 32646 } else if enlace(v) { 32649 } else if a.coge || v.hay_letra(p.x as f64, p.y as f64) { 32513 } else { 32512 })
            });
            if let Some(Some(c)) = c {
                SetCursor(LoadCursorW(null_mut(), c));
                return 1;
            }
        }
        WM_GESTURE => {
            // pellizco en pantalla táctil
            if let (Some(lee), Some(cierra)) = (quiza("user32.dll", "GetGestureInfo"), quiza("user32.dll", "CloseGestureInfoHandle")) {
                #[repr(C)]
                #[derive(Default)]
                struct Gesto {
                    tam: u32,
                    op: u32,
                    id: u32,
                    _v: usize,
                    x: i16,
                    y: i16,
                    _a: u32,
                    _b: u32,
                    arg: u64,
                    _c: u32,
                }
                let lee: extern "system" fn(isize, *mut Gesto) -> i32 = std::mem::transmute(lee);
                let cierra: extern "system" fn(isize) -> i32 = std::mem::transmute(cierra);
                let mut g = Gesto { tam: std::mem::size_of::<Gesto>() as u32, ..Default::default() };
                if lee(l, &mut g) != 0 && g.id == 3 {
                    let mut p = POINT { x: g.x as i32, y: g.y as i32 };
                    ScreenToClient(v, &mut p);
                    (p.x, p.y) = (p.x - dx, p.y - dy);
                    con(|a| {
                        if g.op & 1 == 0 && a.pellizco > 0.0 {
                            let k = g.arg as f64 / a.pellizco;
                            a.mueve(|v| v.amplia(k, p.x as f64, p.y as f64));
                        }
                        a.pellizco = g.arg as f64;
                    });
                    cierra(l);
                    return 0;
                }
            }
        }
        WM_DROPFILES => {
            let rutas = organiza::soltados(w as H);
            if organiza::activa() {
                organiza::sueltan(v, rutas);
                return 0;
            }
            // las fotos sueltas son para hacer un documento
            let (fotos, docs): (Vec<PathBuf>, Vec<PathBuf>) = rutas.into_iter().partition(|r| fotos::es_foto(r));
            abre_varios(v, docs);
            if !fotos.is_empty() {
                organiza::con_fotos(v, fotos);
            }
            return 0;
        }
        WM_DPICHANGED => {
            // a otra pantalla con otra escala
            let r = *(l as *const RECT);
            pon_iconos(v, (w & 0xffff) as i32);
            con(|a| {
                a.normal = (w & 0xffff) as f64 / 72.0;
                if let Some(v) = &mut a.vista {
                    v.normal = a.normal;
                }
                a.al_dia();
            });
            if let Some((k, n)) = con(|a| (a.normal * 0.75, a.ajustes.noche)) {
                barra::pon(k, n);
            }
            SetWindowPos(v, null_mut(), r.x0, r.y0, r.x1 - r.x0, r.y1 - r.y0, 0x14);
            return 0;
        }
        WM_DESTROY => {
            con(|a| {
                while !a.abiertos.is_empty() {
                    a.cierra();
                }
            });
            PostQuitMessage(0);
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(v, m, w, l)
}
