//! Con qué se pintan las barras y los paneles: cajas, redondeles, letras e iconos sobre una imagen que luego va de una vez a la pantalla.
use super::iconos::{mascara, Icono};
use super::lienzo::Lienzo;
use super::tema::{gdi, FUENTE};
use crate::api::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::null_mut;
use std::rc::Rc;

/// Dónde se escribe: en una línea y centrado a lo alto, y según el lado.
pub const IZQUIERDA: u32 = 0x24;
pub const CENTRO: u32 = 0x25;
pub const DERECHA: u32 = 0x26;
/// Lo que no quepa, con puntos; y un «&» es un «&».
pub const PUNTOS: u32 = 0x8800;
/// En varios renglones.
pub const RENGLONES: u32 = 0x810;

thread_local! {
    /// Los iconos ya dibujados, y las letras ya hechas.
    static ICONOS: RefCell<HashMap<(u8, usize), Rc<Vec<u8>>>> = RefCell::new(HashMap::new());
    static LETRAS: RefCell<HashMap<(i32, i32), usize>> = RefCell::new(HashMap::new());
}
/// La letra de la aplicación, de ese alto en píxeles y ese peso. No hay que borrarla.
pub fn fuente(alto: i32, peso: i32) -> H {
    LETRAS.with(|l| *l.borrow_mut().entry((alto, peso)).or_insert_with(|| unsafe { CreateFontW(-alto, 0, 0, 0, peso, 0, 0, 0, 1, 0, 0, 5, 0, ancho(FUENTE).as_ptr()) } as usize)) as H
}
/// Lo que ocupa algo escrito en un renglón.
pub fn mide(t: &str, alto: i32, peso: i32) -> i32 {
    unsafe {
        let dc = GetDC(null_mut());
        let viejo = SelectObject(dc, fuente(alto, peso));
        let mut r = RECT::default();
        // los espacios de los lados también cuentan
        DrawTextW(dc, ancho(&t.replace(' ', "\u{A0}")).as_ptr(), -1, &mut r, 0xC20);
        SelectObject(dc, viejo);
        ReleaseDC(null_mut(), dc);
        r.x1
    }
}

/// Mezcla un color con lo que hay debajo; `a`, de 0 a 255.
fn mezcla(d: u32, c: u32, a: u32) -> u32 {
    let m = |s: u32| ((d >> s & 0xFF) * (255 - a) + (c >> s & 0xFF) * a + 127) / 255 << s;
    m(0) | m(8) | m(16)
}

/// Pinta en un lienzo con una escala.
pub struct Pintor<'a> {
    pub z: &'a mut Lienzo,
    pub k: f64,
}
impl Pintor<'_> {
    pub fn e(&self, x: f64) -> i32 {
        (x * self.k).round() as i32
    }
    fn px(&mut self) -> &mut [u32] {
        unsafe { GdiFlush() };
        self.z.px()
    }
    pub fn limpia(&mut self, c: u32) {
        self.px().fill(c);
    }
    pub fn caja(&mut self, r: RECT, c: u32) {
        let (w, h) = (self.z.w, self.z.h);
        super::lateral::llena_px(self.px(), w, h, r, c);
    }
    /// Una caja con las esquinas redondas; `velo`, lo que tapa, de 0 a 255.
    pub fn redonda(&mut self, r: RECT, radio: f64, c: u32, velo: u32) {
        let (w, h) = (self.z.w as i32, self.z.h as i32);
        let radio = (radio * self.k).min((r.x1 - r.x0) as f64 / 2.0).min((r.y1 - r.y0) as f64 / 2.0).max(0.0) as f32;
        let (cx, cy) = ((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0);
        let (mx, my) = ((r.x1 - r.x0) as f32 / 2.0 - radio, (r.y1 - r.y0) as f32 / 2.0 - radio);
        let px = self.px();
        for y in r.y0.max(0)..r.y1.min(h) {
            for x in r.x0.max(0)..r.x1.min(w) {
                let (dx, dy) = (((x as f32 + 0.5 - cx).abs() - mx).max(0.0), ((y as f32 + 0.5 - cy).abs() - my).max(0.0));
                let a = if dx == 0.0 || dy == 0.0 { 1.0 } else { (radio + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0) };
                let p = &mut px[(y * w + x) as usize];
                *p = mezcla(*p, c, (a * velo as f32) as u32);
            }
        }
    }
    /// Una caja redonda con su borde alrededor, por dentro.
    pub fn con_borde(&mut self, r: RECT, radio: f64, c: u32, borde: u32, grueso: f64) {
        let g = self.e(grueso).max(1);
        self.redonda(r, radio, borde, 255);
        self.redonda(RECT { x0: r.x0 + g, y0: r.y0 + g, x1: r.x1 - g, y1: r.y1 - g }, (radio - grueso).max(0.0), c, 255);
    }
    /// La sombra de algo que flota.
    pub fn sombra(&mut self, r: RECT, radio: f64) {
        for (d, velo) in [(6.0, 8), (4.0, 10), (2.0, 14)] {
            let g = self.e(d);
            self.redonda(RECT { x0: r.x0 - g, y0: r.y0 - g + self.e(2.0), x1: r.x1 + g, y1: r.y1 + g + self.e(2.0) }, radio + d, 0, velo);
        }
    }
    /// Un icono centrado en un punto.
    pub fn icono(&mut self, i: Icono, (cx, cy): (i32, i32), lado: f64, c: u32) {
        let lado = self.e(lado).max(8) as usize;
        let m = ICONOS.with(|v| v.borrow_mut().entry((i as u8, lado)).or_insert_with(|| Rc::new(mascara(i, lado))).clone());
        let (w, h) = (self.z.w as i32, self.z.h as i32);
        let (x0, y0) = (cx - lado as i32 / 2, cy - lado as i32 / 2);
        let px = self.px();
        for (j, f) in m.chunks_exact(lado).enumerate() {
            let y = y0 + j as i32;
            if !(0..h).contains(&y) {
                continue;
            }
            for (i, a) in f.iter().enumerate() {
                let x = x0 + i as i32;
                if *a > 0 && (0..w).contains(&x) {
                    let p = &mut px[(y * w + x) as usize];
                    *p = mezcla(*p, c, *a as u32);
                }
            }
        }
    }
    /// Escribe, con la letra de la aplicación.
    pub fn texto(&mut self, t: &str, px: f64, peso: i32, c: u32, mut r: RECT, como: u32) {
        unsafe {
            let viejo = SelectObject(self.z.dc, fuente(self.e(px), peso));
            SetBkMode(self.z.dc, 1);
            SetTextColor(self.z.dc, gdi(c));
            DrawTextW(self.z.dc, ancho(t).as_ptr(), -1, &mut r, como);
            SelectObject(self.z.dc, viejo);
        }
    }
    pub fn mide(&self, t: &str, px: f64, peso: i32) -> i32 {
        mide(t, self.e(px), peso)
    }
}

/// Atiende un `WM_PAINT`: pinta la ventana `v` en una imagen y la lleva a la pantalla.
pub unsafe fn en_pantalla(v: H, k: f64, f: impl FnOnce(&mut Pintor)) {
    let mut p: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(v, &mut p);
    let mut r = RECT::default();
    GetClientRect(v, &mut r);
    if let Some(mut z) = Lienzo::nuevo(r.x1.max(1) as usize, r.y1.max(1) as usize) {
        f(&mut Pintor { z: &mut z, k });
        GdiFlush();
        BitBlt(dc, 0, 0, r.x1, r.y1, z.dc, 0, 0, 0x00CC0020);
    }
    EndPaint(v, &p);
}
/// Que avise cuando el ratón se vaya; `fuera`, si está en lo de alrededor de la ventana.
pub fn avisa_al_salir(v: H, fuera: bool) {
    let mut t = TRACKMOUSEEVENT { tam: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, que: if fuera { 0x12 } else { 2 }, v, ms: 0 };
    unsafe { TrackMouseEvent(&mut t) };
}
/// Registra una clase de ventana y crea una, dentro de `padre` y sin enseñarla.
pub unsafe fn crea(clase: &str, proc_: Proc, estilo: u32, padre: H) -> H {
    let (inst, nombre) = (GetModuleHandleW(std::ptr::null()), ancho(clase));
    let c = WNDCLASSEXW {
        tam: std::mem::size_of::<WNDCLASSEXW>() as u32,
        estilo: 0,
        proc_,
        mas_clase: 0,
        mas_ventana: 0,
        inst,
        icono: null_mut(),
        cursor: LoadCursorW(null_mut(), 32512),
        fondo: null_mut(),
        menu: std::ptr::null(),
        nombre: nombre.as_ptr(),
        icono_peq: null_mut(),
    };
    RegisterClassExW(&c);
    CreateWindowExW(0, nombre.as_ptr(), std::ptr::null(), 0x44000000 | estilo, 0, 0, 10, 10, padre, null_mut(), inst, null_mut())
}
