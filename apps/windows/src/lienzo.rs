//! La imagen en la que se dibuja la ventana antes de llevarla a la pantalla.
use crate::api::*;
use std::ptr::null_mut;

/// La imagen que se copia a la pantalla.
pub struct Lienzo {
    pub dc: H,
    bmp: H,
    viejo: H,
    px: *mut u32,
    pub w: usize,
    pub h: usize,
}

impl Lienzo {
    pub fn nuevo(w: usize, h: usize) -> Option<Lienzo> {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let b = BITMAPINFO { tam: 40, w: w as i32, h: -(h as i32), planos: 1, bits: 32, ..Default::default() };
            let mut px = null_mut();
            let bmp = CreateDIBSection(dc, &b, 0, &mut px, null_mut(), 0);
            if bmp.is_null() || px.is_null() {
                return None;
            }
            let viejo = SelectObject(dc, bmp);
            Some(Lienzo { dc, bmp, viejo, px: px as *mut u32, w, h })
        }
    }
    pub fn px(&mut self) -> &mut [u32] {
        // SAFETY: CreateDIBSection ha dado w×h píxeles de cuatro bytes, y viven lo que el mapa de bits
        unsafe { std::slice::from_raw_parts_mut(self.px, self.w * self.h) }
    }
}

impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.viejo);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
