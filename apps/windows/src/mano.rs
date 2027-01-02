//! La firma hecha a mano: se dibuja una vez con el ratón, el dedo o el lápiz, y se guarda en %APPDATA%\Folium\firma.txt.
use crate::anotar::{Trazos, COLORES};
use crate::api::*;
use crate::idioma::t;
use crate::recientes::{escribe, lee};
use folium_core::anota::Estilo;
use folium_visor::encima::encaja;
use std::ptr::null_mut;

pub struct Mano {
    /// De 0 a 1, a lo ancho y a lo alto de lo que ocupa.
    pub trazos: Trazos,
    /// Cuánto mide de ancho por cada punto de alto.
    pub forma: f32,
}
impl Mano {
    /// En azul, para que se distinga de lo impreso.
    pub fn estilo(&self) -> Estilo {
        Estilo { color: COLORES[0][1], grosor: 1.6, rotulador: false, autor: String::new() }
    }
    /// De lo dibujado en la ventana, sin lo que sobra alrededor.
    fn de(v: &[Vec<(i32, i32)>]) -> Option<Mano> {
        let p = || v.iter().flatten();
        let (x0, x1) = (p().map(|p| p.0).min()?, p().map(|p| p.0).max()?);
        let (y0, y1) = (p().map(|p| p.1).min()?, p().map(|p| p.1).max()?);
        if (x1 - x0).max(y1 - y0) < 12 {
            return None;
        }
        let (w, h) = ((x1 - x0).max(1) as f32, (y1 - y0).max(1) as f32);
        let trazos = v.iter().map(|t| t.iter().map(|p| [(p.0 - x0) as f32 / w, (p.1 - y0) as f32 / h]).collect()).collect();
        Some(Mano { trazos, forma: (w / h).clamp(0.3, 8.0) })
    }
    fn texto(&self) -> String {
        let mut t = format!("{}\n", self.forma);
        for l in &self.trazos {
            t += &l.iter().map(|p| format!("{:.4},{:.4}", p[0], p[1])).collect::<Vec<_>>().join(" ");
            t.push('\n');
        }
        t
    }
    fn lee(t: &str) -> Option<Mano> {
        let mut l = t.lines();
        let forma = l.next()?.trim().parse().ok().filter(|f: &f32| *f > 0.05 && *f < 20.0)?;
        let punto = |p: &str| {
            let (x, y) = p.split_once(',')?;
            Some([x.parse::<f32>().ok()?.clamp(0.0, 1.0), y.parse::<f32>().ok()?.clamp(0.0, 1.0)])
        };
        let trazos: Trazos = l.map(|l| l.split_whitespace().filter_map(punto).collect::<Vec<_>>()).filter(|t| !t.is_empty()).collect();
        (!trazos.is_empty()).then_some(Mano { trazos, forma })
    }
}
pub fn guardada() -> Option<Mano> {
    Mano::lee(&lee("firma.txt"))
}

#[derive(Default)]
struct Datos {
    hecho: bool,
    vale: bool,
    trazos: Vec<Vec<(i32, i32)>>,
    apretado: bool,
    /// Solo se enseña la guardada, para decir si se usa.
    ya: bool,
    otra: bool,
    /// Dónde se firma.
    hoja: RECT,
    k: f64,
}

unsafe extern "system" fn proc_(v: H, m: u32, w: usize, l: isize) -> isize {
    let d = GetWindowLongPtrW(v, -21) as *mut Datos;
    if d.is_null() {
        return DefWindowProcW(v, m, w, l);
    }
    let d = &mut *d;
    let (x, y) = ((l & 0xffff) as i16 as i32, (l >> 16 & 0xffff) as i16 as i32);
    match m {
        // 1, aceptar; 2, cancelar; 3, empezar otra vez, o hacer una nueva
        WM_COMMAND => match w & 0xffff {
            3 if d.ya => {
                d.hecho = true;
                d.otra = true;
            }
            3 => {
                d.trazos.clear();
                InvalidateRect(v, &d.hoja, 0);
            }
            1 if !d.ya && Mano::de(&d.trazos).is_none() => {}
            b @ (1 | 2) => {
                d.hecho = true;
                d.vale = b == 1;
            }
            _ => {}
        },
        WM_CLOSE => d.hecho = true,
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if !d.ya && x > d.hoja.x0 && x < d.hoja.x1 && y > d.hoja.y0 && y < d.hoja.y1 => {
            SetCapture(v);
            d.apretado = true;
            d.trazos.push(vec![(x, y)]);
            InvalidateRect(v, &d.hoja, 0);
        }
        WM_MOUSEMOVE if d.apretado => {
            let p = (x.clamp(d.hoja.x0 + 2, d.hoja.x1 - 2), y.clamp(d.hoja.y0 + 2, d.hoja.y1 - 2));
            let t = d.trazos.last_mut().unwrap();
            if *t.last().unwrap() != p {
                t.push(p);
                InvalidateRect(v, &d.hoja, 0);
            }
        }
        WM_LBUTTONUP => {
            d.apretado = false;
            ReleaseCapture();
        }
        WM_SETCURSOR if l & 0xffff == 1 && w as H == v => {
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            ScreenToClient(v, &mut p);
            let dentro = !d.ya && p.x > d.hoja.x0 && p.x < d.hoja.x1 && p.y > d.hoja.y0 && p.y < d.hoja.y1;
            SetCursor(LoadCursorW(null_mut(), if dentro { 32515 } else { 32512 }));
            return 1;
        }
        WM_PAINT => {
            let mut p: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(v, &mut p);
            let h = d.hoja;
            let (w, a) = (h.x1 - h.x0, h.y1 - h.y0);
            // aparte, para que no parpadee
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, w, a);
            let viejo = SelectObject(mem, bmp);
            let llena = |r: &RECT, c: u32| {
                let p = CreateSolidBrush(c);
                FillRect(mem, r, p);
                DeleteObject(p);
            };
            llena(&RECT { x0: 0, y0: 0, x1: w, y1: a }, 0xB4B0AC);
            llena(&RECT { x0: 1, y0: 1, x1: w - 1, y1: a - 1 }, 0xFFFFFF);
            let e = |x: f64| (x * d.k).round() as i32;
            llena(&RECT { x0: e(24.0), y0: a * 3 / 4, x1: w - e(24.0), y1: a * 3 / 4 + 1 }, 0xD0CCC8);
            let c = COLORES[0][1];
            let pluma = CreatePen(0, e(2.5).max(2), c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16);
            let otra = SelectObject(mem, pluma);
            for t in &d.trazos {
                let mut q: Vec<POINT> = t.iter().map(|p| POINT { x: p.0 - h.x0, y: p.1 - h.y0 }).collect();
                if q.len() == 1 {
                    q.push(POINT { x: q[0].x + 1, y: q[0].y });
                }
                Polyline(mem, q.as_ptr(), q.len() as i32);
            }
            SelectObject(mem, otra);
            DeleteObject(pluma);
            BitBlt(dc, h.x0, h.y0, w, a, mem, 0, 0, 0x00CC0020);
            SelectObject(mem, viejo);
            DeleteObject(bmp);
            DeleteDC(mem);
            EndPaint(v, &p);
        }
        _ => return DefWindowProcW(v, m, w, l),
    }
    0
}

/// La que se va a poner: la guardada o una nueva, según se diga. Nada si se deja.
pub fn cual(padre: H, k: f64) -> Option<Mano> {
    let Some(m) = guardada() else { return dibuja(padre, k, false) };
    let e = |x: i32| (x as f64 * k).round() as i32;
    let hoja = RECT { x0: e(16), y0: e(44), x1: e(464), y1: e(194) };
    let c = encaja([hoja.x0 + e(20), hoja.y0 + e(16), hoja.x1 - e(20), hoja.y1 - e(16)].map(|x| x as f32), m.forma);
    let trazos = m.trazos.iter().map(|t| t.iter().map(|p| ((c[0] + p[0] * (c[2] - c[0])) as i32, (c[1] + p[1] * (c[3] - c[1])) as i32)).collect()).collect();
    let d = Box::into_raw(Box::new(Datos { k, ya: true, trazos, hoja, ..Default::default() }));
    // SAFETY: `d` vive hasta que la ventana se destruye, que es antes de recogerlo
    let d = unsafe {
        crate::pregunta::dialogo(padre, t("Firmar a mano"), "FoliumMano", proc_, d as isize, (496, 290), k, |_, pon| {
            pon("STATIC", t("¿Quieres usar la firma que tienes guardada?"), 0, 0, [16, 14, 448, 22], 0);
            let si = pon("BUTTON", t("Usar la guardada"), 0x00010001, 0, [16, 206, 146, 30], 1);
            pon("BUTTON", t("Hacer una nueva"), 0x00010000, 0, [170, 206, 146, 30], 3);
            pon("BUTTON", t("Cancelar"), 0x00010000, 0, [372, 206, 92, 30], 2);
            si
        }, || (*d).hecho, |_| ());
        Box::from_raw(d)
    };
    if d.otra {
        return dibuja(padre, k, true);
    }
    d.vale.then_some(m)
}
/// Abre una ventana para firmar y da lo que se firme, ya guardado. Con `pregunta`, solo se guarda si se dice: si no, es para esta vez y
/// la que hubiera se queda como está. Nada si se deja.
pub fn dibuja(padre: H, k: f64, pregunta: bool) -> Option<Mano> {
    let d = Box::into_raw(Box::new(Datos { k, ..Default::default() }));
    let e = |x: i32| (x as f64 * k).round() as i32;
    // SAFETY: `d` vive hasta que la ventana se destruye, que es antes de recogerlo
    unsafe {
        (*d).hoja = RECT { x0: e(16), y0: e(44), x1: e(544), y1: e(244) };
        let casilla = std::cell::Cell::new(null_mut());
        let (alto, y) = if pregunta { (372, 288) } else { (340, 256) };
        let guarda = crate::pregunta::dialogo(padre, t("Tu firma"), "FoliumMano", proc_, d as isize, (560, alto), k, |_, pon| {
            pon("STATIC", if pregunta { t("Firma dentro del recuadro.") } else { t("Firma dentro del recuadro. Se guarda solo en este equipo.") }, 0, 0, [16, 14, 528, 22], 0);
            if pregunta {
                casilla.set(pon("BUTTON", t("Guardarla y usarla también las próximas veces"), 0x00010003, 0, [16, 254, 528, 24], 22));
            }
            pon("BUTTON", t("Borrar"), 0x00010000, 0, [16, y, 92, 30], 3);
            pon("BUTTON", t("Aceptar"), 0x00010001, 0, [352, y, 92, 30], 1);
            pon("BUTTON", t("Cancelar"), 0x00010000, 0, [452, y, 92, 30], 2);
            null_mut()
        }, || (*d).hecho, |_| !pregunta || SendMessageW(casilla.get(), 0xF0, 0, 0) == 1);
        let d = Box::from_raw(d);
        let m = Mano::de(&d.trazos).filter(|_| d.vale)?;
        if guarda {
            escribe("firma.txt", &m.texto());
        }
        Some(m)
    }
}
