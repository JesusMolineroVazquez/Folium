//! Lo que se usa de Windows, declarado a mano: así no hace falta ninguna dependencia.
#![allow(non_snake_case, clippy::upper_case_acronyms)]
use std::ffi::c_void;

pub type H = *mut c_void;
pub type Proc = unsafe extern "system" fn(H, u32, usize, isize) -> isize;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct RECT {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct POINT {
    pub x: i32,
    pub y: i32,
}
#[repr(C)]
pub struct WNDCLASSEXW {
    pub tam: u32,
    pub estilo: u32,
    pub proc_: Proc,
    pub mas_clase: i32,
    pub mas_ventana: i32,
    pub inst: H,
    pub icono: H,
    pub cursor: H,
    pub fondo: H,
    pub menu: *const u16,
    pub nombre: *const u16,
    pub icono_peq: H,
}
#[repr(C)]
pub struct MSG {
    pub v: H,
    pub m: u32,
    pub w: usize,
    pub l: isize,
    pub t: u32,
    pub p: POINT,
    pub x: u32,
}
#[repr(C)]
pub struct PAINTSTRUCT {
    pub dc: H,
    pub borra: i32,
    pub r: RECT,
    pub a: i32,
    pub b: i32,
    pub c: [u8; 32],
}
#[repr(C)]
pub struct SCROLLINFO {
    pub tam: u32,
    pub que: u32,
    pub min: i32,
    pub max: i32,
    pub pagina: u32,
    pub pos: i32,
    pub pista: i32,
}
#[repr(C)]
#[derive(Default)]
pub struct BITMAPINFO {
    pub tam: u32,
    pub w: i32,
    pub h: i32,
    pub planos: u16,
    pub bits: u16,
    pub comp: u32,
    pub bytes: u32,
    pub px: i32,
    pub py: i32,
    pub usados: u32,
    pub importan: u32,
    pub colores: [u32; 1],
}
#[repr(C)]
pub struct OPENFILENAMEW {
    pub tam: u32,
    pub v: H,
    pub inst: H,
    pub filtro: *const u16,
    pub a: *mut u16,
    pub b: u32,
    pub c: u32,
    pub fichero: *mut u16,
    pub max: u32,
    pub d: *mut u16,
    pub e: u32,
    pub dir: *const u16,
    pub titulo: *const u16,
    pub opciones: u32,
    pub f: u16,
    pub g: u16,
    pub ext: *const u16,
    pub i: isize,
    pub j: H,
    pub k: *const u16,
    pub l: H,
    pub m: u32,
    pub n: u32,
}
#[repr(C)]
#[derive(Default)]
pub struct WINDOWPLACEMENT {
    pub tam: u32,
    pub op: u32,
    pub muestra: u32,
    pub min: POINT,
    pub max: POINT,
    pub r: RECT,
}
#[repr(C)]
#[derive(Default)]
pub struct MONITORINFO {
    pub tam: u32,
    pub todo: RECT,
    pub libre: RECT,
    pub op: u32,
}

/// Lo que se pregunta antes de imprimir.
#[repr(C)]
pub struct PRINTDLGW {
    pub tam: u32,
    pub v: H,
    pub modo: H,
    pub nombres: H,
    pub dc: H,
    pub opciones: u32,
    pub desde: u16,
    pub hasta: u16,
    pub min: u16,
    pub max: u16,
    pub copias: u16,
    pub inst: H,
    pub dato: isize,
    pub a: H,
    pub b: H,
    pub c: H,
    pub d: H,
    pub e: H,
    pub f: H,
}
#[repr(C)]
pub struct DOCINFOW {
    pub tam: i32,
    pub nombre: *const u16,
    pub salida: *const u16,
    pub tipo: *const u16,
    pub modo: u32,
}

/// Lo que se le manda a la ventana de otro programa.
#[repr(C)]
pub struct COPYDATASTRUCT {
    pub que: usize,
    pub n: u32,
    pub p: *const c_void,
}
#[repr(C)]
pub struct TRACKMOUSEEVENT {
    pub tam: u32,
    pub que: u32,
    pub v: H,
    pub ms: u32,
}

#[repr(C)]
pub struct INITCOMMONCONTROLSEX {
    pub tam: u32,
    pub que: u32,
}
/// Lo que se pone en un árbol: dónde y cómo es.
#[repr(C)]
pub struct TVINSERTSTRUCTW {
    pub padre: isize,
    pub tras: isize,
    pub que: u32,
    pub fila: H,
    pub estado: u32,
    pub cuales: u32,
    pub texto: *mut u16,
    pub max: i32,
    pub imagen: i32,
    pub marcada: i32,
    pub hijos: i32,
    pub dato: isize,
}
#[repr(C)]
pub struct TVITEMW {
    pub que: u32,
    pub fila: H,
    pub estado: u32,
    pub cuales: u32,
    pub texto: *mut u16,
    pub max: i32,
    pub imagen: i32,
    pub marcada: i32,
    pub hijos: i32,
    pub dato: isize,
}
/// La cabeza de los avisos de los controles.
#[repr(C)]
pub struct NMHDR {
    pub ventana: H,
    pub id: usize,
    pub codigo: u32,
}
/// Lo que pregunta el árbol al pintar cada fila.
#[repr(C)]
pub struct NMTVCUSTOMDRAW {
    pub cabeza: NMHDR,
    pub momento: u32,
    pub dc: H,
    pub caja: RECT,
    pub fila: usize,
    pub estado: u32,
    pub dato: isize,
    pub letra: u32,
    pub fondo: u32,
    pub nivel: i32,
}
#[repr(C)]
pub struct TVHITTESTINFO {
    pub p: POINT,
    pub que: u32,
    pub fila: H,
}

#[link(name = "comctl32")]
extern "system" {
    pub fn InitCommonControlsEx(i: *const INITCOMMONCONTROLSEX) -> i32;
}
#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassExW(c: *const WNDCLASSEXW) -> u16;
    pub fn CreateWindowExW(ex: u32, clase: *const u16, tit: *const u16, est: u32, x: i32, y: i32, w: i32, h: i32, padre: H, menu: H, inst: H, p: *mut c_void) -> H;
    pub fn DefWindowProcW(v: H, m: u32, w: usize, l: isize) -> isize;
    pub fn DestroyWindow(v: H) -> i32;
    pub fn ShowWindow(v: H, c: i32) -> i32;
    pub fn GetMessageW(m: *mut MSG, v: H, a: u32, b: u32) -> i32;
    pub fn TranslateMessage(m: *const MSG) -> i32;
    pub fn DispatchMessageW(m: *const MSG) -> isize;
    pub fn IsDialogMessageW(v: H, m: *const MSG) -> i32;
    pub fn PostQuitMessage(c: i32);
    pub fn PostMessageW(v: H, m: u32, w: usize, l: isize) -> i32;
    pub fn SendMessageW(v: H, m: u32, w: usize, l: isize) -> isize;
    pub fn BeginPaint(v: H, p: *mut PAINTSTRUCT) -> H;
    pub fn EndPaint(v: H, p: *const PAINTSTRUCT) -> i32;
    pub fn InvalidateRect(v: H, r: *const RECT, borra: i32) -> i32;
    pub fn GetClientRect(v: H, r: *mut RECT) -> i32;
    pub fn GetWindowRect(v: H, r: *mut RECT) -> i32;
    pub fn SetWindowTextW(v: H, t: *const u16) -> i32;
    pub fn GetWindowTextLengthW(v: H) -> i32;
    pub fn GetWindowTextW(v: H, t: *mut u16, n: i32) -> i32;
    pub fn SetScrollInfo(v: H, b: i32, s: *const SCROLLINFO, r: i32) -> i32;
    pub fn GetScrollInfo(v: H, b: i32, s: *mut SCROLLINFO) -> i32;
    pub fn LoadCursorW(i: H, n: usize) -> H;
    pub fn LoadIconW(i: H, n: usize) -> H;
    pub fn LoadImageW(i: H, n: usize, tipo: u32, w: i32, h: i32, c: u32) -> H;
    pub fn DestroyIcon(i: H) -> i32;
    pub fn SetCursor(c: H) -> H;
    pub fn SetCapture(v: H) -> H;
    pub fn ReleaseCapture() -> i32;
    pub fn ScreenToClient(v: H, p: *mut POINT) -> i32;
    pub fn SetTimer(v: H, id: usize, ms: u32, f: *const c_void) -> usize;
    pub fn KillTimer(v: H, id: usize) -> i32;
    pub fn GetKeyState(k: i32) -> i16;
    pub fn CreateMenu() -> H;
    pub fn CreatePopupMenu() -> H;
    pub fn AppendMenuW(m: H, f: u32, id: usize, t: *const u16) -> i32;
    pub fn RemoveMenu(m: H, i: u32, f: u32) -> i32;
    pub fn GetMenuItemCount(m: H) -> i32;
    pub fn EnableMenuItem(m: H, id: u32, f: u32) -> i32;
    pub fn CheckMenuItem(m: H, id: u32, f: u32) -> u32;
    pub fn SetMenu(v: H, m: H) -> i32;
    pub fn MessageBoxW(v: H, t: *const u16, c: *const u16, f: u32) -> i32;
    pub fn SetWindowLongPtrW(v: H, i: i32, x: isize) -> isize;
    pub fn GetWindowLongPtrW(v: H, i: i32) -> isize;
    pub fn SetWindowPos(v: H, d: H, x: i32, y: i32, w: i32, h: i32, f: u32) -> i32;
    pub fn GetWindowPlacement(v: H, p: *mut WINDOWPLACEMENT) -> i32;
    pub fn SetWindowPlacement(v: H, p: *const WINDOWPLACEMENT) -> i32;
    pub fn MonitorFromWindow(v: H, f: u32) -> H;
    pub fn GetMonitorInfoW(m: H, i: *mut MONITORINFO) -> i32;
    pub fn SetFocus(v: H) -> H;
    pub fn EnableWindow(v: H, s: i32) -> i32;
    pub fn IsWindowEnabled(v: H) -> i32;
    pub fn IsIconic(v: H) -> i32;
    pub fn GetDlgItem(v: H, id: i32) -> H;
    pub fn FindWindowW(clase: *const u16, t: *const u16) -> H;
    pub fn SetForegroundWindow(v: H) -> i32;
    pub fn GetParent(v: H) -> H;
    pub fn IsWindowVisible(v: H) -> i32;
    pub fn CallWindowProcW(p: isize, v: H, m: u32, w: usize, l: isize) -> isize;
    pub fn TrackMouseEvent(t: *mut TRACKMOUSEEVENT) -> i32;
    pub fn TrackPopupMenu(m: H, f: u32, x: i32, y: i32, r: i32, v: H, q: *const RECT) -> i32;
    pub fn DestroyMenu(m: H) -> i32;
    pub fn ClientToScreen(v: H, p: *mut POINT) -> i32;
    pub fn GetSystemMetrics(i: i32) -> i32;
    pub fn GetCursorPos(p: *mut POINT) -> i32;
    pub fn GetDoubleClickTime() -> u32;
    pub fn FillRect(d: H, r: *const RECT, p: H) -> i32;
    pub fn OpenClipboard(v: H) -> i32;
    pub fn EmptyClipboard() -> i32;
    pub fn SetClipboardData(f: u32, h: H) -> H;
    pub fn CloseClipboard() -> i32;
    pub fn GetDC(v: H) -> H;
    pub fn ReleaseDC(v: H, d: H) -> i32;
    pub fn DrawTextW(d: H, t: *const u16, n: i32, r: *mut RECT, f: u32) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(d: H) -> H;
    pub fn CreateCompatibleBitmap(d: H, w: i32, h: i32) -> H;
    pub fn Ellipse(d: H, x0: i32, y0: i32, x1: i32, y1: i32) -> i32;
    pub fn DeleteDC(d: H) -> i32;
    pub fn CreateDIBSection(d: H, b: *const BITMAPINFO, u: u32, p: *mut *mut c_void, s: H, o: u32) -> H;
    pub fn SelectObject(d: H, o: H) -> H;
    pub fn DeleteObject(o: H) -> i32;
    pub fn BitBlt(d: H, x: i32, y: i32, w: i32, h: i32, s: H, sx: i32, sy: i32, op: u32) -> i32;
    pub fn GetDeviceCaps(d: H, i: i32) -> i32;
    pub fn SetBkMode(d: H, m: i32) -> i32;
    pub fn SetTextColor(d: H, c: u32) -> u32;
    pub fn CreateFontW(h: i32, w: i32, a: i32, b: i32, peso: i32, i: u32, u: u32, s: u32, j: u32, o: u32, c: u32, q: u32, p: u32, n: *const u16) -> H;
    pub fn StartDocW(d: H, i: *const DOCINFOW) -> i32;
    pub fn StartPage(d: H) -> i32;
    pub fn EndPage(d: H) -> i32;
    pub fn EndDoc(d: H) -> i32;
    pub fn AbortDoc(d: H) -> i32;
    pub fn StretchDIBits(d: H, x: i32, y: i32, w: i32, h: i32, sx: i32, sy: i32, sw: i32, sh: i32, px: *const u8, b: *const BITMAPINFO, u: u32, op: u32) -> i32;
    pub fn GdiFlush() -> i32;
    pub fn SetBkColor(d: H, c: u32) -> u32;
    pub fn CreateSolidBrush(c: u32) -> H;
    pub fn CreatePen(e: i32, w: i32, c: u32) -> H;
    pub fn Polyline(d: H, p: *const POINT, n: i32) -> i32;
}
#[link(name = "comdlg32")]
extern "system" {
    pub fn GetOpenFileNameW(o: *mut OPENFILENAMEW) -> i32;
    pub fn GetSaveFileNameW(o: *mut OPENFILENAMEW) -> i32;
    pub fn PrintDlgW(d: *mut PRINTDLGW) -> i32;
}
#[link(name = "shell32")]
extern "system" {
    pub fn DragAcceptFiles(v: H, s: i32);
    pub fn DragQueryFileW(d: H, i: u32, b: *mut u16, n: u32) -> u32;
    pub fn DragFinish(d: H);
    pub fn ShellExecuteW(v: H, que: *const u16, f: *const u16, p: *const u16, d: *const u16, m: i32) -> isize;
}
#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(n: *const u16) -> H;
    pub fn GetLocalTime(t: *mut u16);
    pub fn GlobalAlloc(f: u32, n: usize) -> H;
    pub fn GlobalLock(h: H) -> *mut c_void;
    pub fn GlobalUnlock(h: H) -> i32;
    pub fn GlobalFree(h: H) -> H;
    pub fn GetProcAddress(m: H, n: *const u8) -> *const c_void;
    pub fn LoadLibraryExW(n: *const u16, a: H, f: u32) -> H;
    pub fn GetUserDefaultUILanguage() -> u16;
    pub fn CreateMutexW(s: H, mio: i32, n: *const u16) -> H;
    pub fn WaitForSingleObject(h: H, ms: u32) -> u32;
    pub fn ReleaseMutex(h: H) -> i32;
}

pub fn ancho(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
/// Una función que solo tienen los Windows más nuevos.
pub fn quiza(dll: &str, n: &str) -> Option<*const c_void> {
    let n = format!("{n}\0");
    let p = unsafe { GetProcAddress(GetModuleHandleW(ancho(dll).as_ptr()), n.as_ptr()) };
    (!p.is_null()).then_some(p)
}

/// Una función de una librería de Windows que puede no estar cargada, o no existir.
pub fn de_dll(dll: &str, n: &str) -> Option<*const c_void> {
    // solo de la carpeta de Windows
    let h = unsafe { LoadLibraryExW(ancho(dll).as_ptr(), std::ptr::null_mut(), 0x800) };
    let p = if h.is_null() { std::ptr::null() } else { unsafe { GetProcAddress(h, format!("{n}\0").as_ptr()) } };
    (!p.is_null()).then_some(p)
}

// ---- mensajes ----

pub const WM_DESTROY: u32 = 0x0002;
pub const WM_SIZE: u32 = 0x0005;
pub const WM_GETMINMAXINFO: u32 = 0x0024;
pub const WM_GETDLGCODE: u32 = 0x0087;
pub const WM_PAINT: u32 = 0x000F;
pub const WM_CLOSE: u32 = 0x0010;
pub const WM_QUIT: u32 = 0x0012;
/// Windows se apaga o se cierra la sesión.
pub const WM_ENDSESSION: u32 = 0x0016;
pub const WM_KILLFOCUS: u32 = 0x0008;
/// Windows pregunta si se puede apagar.
pub const WM_QUERYENDSESSION: u32 = 0x0011;
pub const WM_SETREDRAW: u32 = 0x000B;
pub const WM_ERASEBKGND: u32 = 0x0014;
pub const WM_SETCURSOR: u32 = 0x0020;
pub const WM_SETFONT: u32 = 0x0030;
pub const EM_SETSEL: u32 = 0x00B1;
pub const EM_LIMITTEXT: u32 = 0x00C5;
pub const EM_REPLACESEL: u32 = 0x00C2;
pub const WM_COPYDATA: u32 = 0x004A;
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
/// Ha cambiado lo escrito en un campo: viene en un `WM_COMMAND`.
pub const EN_CHANGE: usize = 0x0300;
pub const WM_CHAR: u32 = 0x0102;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const WM_NOTIFY: u32 = 0x004E;
pub const NM_CLICK: u32 = -2i32 as u32;
pub const NM_CUSTOMDRAW: u32 = -12i32 as u32;
pub const WM_COMMAND: u32 = 0x0111;
pub const WM_TIMER: u32 = 0x0113;
pub const WM_VSCROLL: u32 = 0x0115;
pub const WM_GESTURE: u32 = 0x0119;
pub const WM_CTLCOLOREDIT: u32 = 0x0133;
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_LBUTTONDBLCLK: u32 = 0x0203;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_MOUSEHWHEEL: u32 = 0x020E;
pub const WM_XBUTTONUP: u32 = 0x020C;
pub const WM_CAPTURECHANGED: u32 = 0x0215;
pub const WM_DROPFILES: u32 = 0x0233;
pub const WM_MOUSELEAVE: u32 = 0x02A3;
pub const WM_DPICHANGED: u32 = 0x02E0;
pub const WM_SETICON: u32 = 0x0080;

// del árbol
pub const TVI_ROOT: isize = -0x10000;
pub const TVI_LAST: isize = -0x0FFFE;
pub const TVM_DELETEITEM: u32 = 0x1101;
pub const TVM_EXPAND: u32 = 0x1102;
pub const TVM_GETNEXTITEM: u32 = 0x110A;
pub const TVM_SELECTITEM: u32 = 0x110B;
pub const TVM_HITTEST: u32 = 0x1111;
pub const TVM_ENSUREVISIBLE: u32 = 0x1114;
pub const TVM_SETITEMHEIGHT: u32 = 0x111B;
pub const TVM_SETBKCOLOR: u32 = 0x111D;
pub const TVM_SETTEXTCOLOR: u32 = 0x111E;
pub const TVM_GETITEMSTATE: u32 = 0x1127;
pub const TVM_INSERTITEMW: u32 = 0x1132;
pub const TVM_GETITEMW: u32 = 0x113E;

// ---- teclas ----

pub const VK_BACK: usize = 0x08;
pub const VK_MENU: usize = 0x12;

pub const VK_TAB: usize = 0x09;
pub const VK_DELETE: usize = 0x2E;
pub const VK_RETURN: usize = 0x0D;
pub const VK_SHIFT: usize = 0x10;
pub const VK_CONTROL: usize = 0x11;
pub const VK_ESCAPE: usize = 0x1B;
pub const VK_SPACE: usize = 0x20;
pub const VK_PRIOR: usize = 0x21;
pub const VK_NEXT: usize = 0x22;
pub const VK_END: usize = 0x23;
pub const VK_HOME: usize = 0x24;
pub const VK_LEFT: usize = 0x25;
pub const VK_UP: usize = 0x26;
pub const VK_RIGHT: usize = 0x27;
pub const VK_DOWN: usize = 0x28;
pub const VK_INSERT: usize = 0x2D;
pub const VK_NUMPAD0: usize = 0x60;
pub const VK_ADD: usize = 0x6B;
pub const VK_SUBTRACT: usize = 0x6D;
pub const VK_F1: usize = 0x70;
pub const VK_F3: usize = 0x72;
pub const VK_F4: usize = 0x73;
pub const VK_F5: usize = 0x74;
pub const VK_F6: usize = 0x75;
pub const VK_F7: usize = 0x76;
pub const VK_F8: usize = 0x77;
pub const VK_F11: usize = 0x7A;
pub const VK_F12: usize = 0x7B;
pub const VK_OEM_PLUS: usize = 0xBB;
pub const VK_OEM_MINUS: usize = 0xBD;
pub const VK_0: usize = b'0' as usize;
pub const VK_1: usize = b'1' as usize;
pub const VK_2: usize = b'2' as usize;
pub const VK_4: usize = b'4' as usize;
pub const VK_5: usize = b'5' as usize;
pub const VK_A: usize = b'A' as usize;
pub const VK_C: usize = b'C' as usize;
pub const VK_D: usize = b'D' as usize;
pub const VK_F: usize = b'F' as usize;
pub const VK_G: usize = b'G' as usize;
pub const VK_M: usize = b'M' as usize;
pub const VK_N: usize = b'N' as usize;
pub const VK_O: usize = b'O' as usize;
pub const VK_P: usize = b'P' as usize;
pub const VK_R: usize = b'R' as usize;
pub const VK_E: usize = b'E' as usize;
pub const VK_H: usize = b'H' as usize;
pub const VK_S: usize = b'S' as usize;
pub const VK_T: usize = b'T' as usize;
pub const VK_U: usize = b'U' as usize;
pub const VK_W: usize = b'W' as usize;
pub const VK_Y: usize = b'Y' as usize;
pub const VK_Z: usize = b'Z' as usize;
pub const VK_NUMPAD1: usize = 0x61;
pub const VK_NUMPAD2: usize = 0x62;
pub const VK_NUMPAD4: usize = 0x64;
pub const VK_NUMPAD5: usize = 0x65;
