//! Los bytes del fichero: en memoria o proyectados (mmap), para no cargar gigas de golpe.
use std::ops::Deref;

pub enum Data {
    Vec(Vec<u8>),
    Map(Map),
}
impl Deref for Data {
    type Target = [u8];
    #[inline]
    fn deref(&self) -> &[u8] {
        match self {
            Data::Vec(v) => v,
            Data::Map(m) => m,
        }
    }
}

pub struct Map {
    p: *const u8,
    n: usize,
}
unsafe impl Send for Map {}
unsafe impl Sync for Map {}
impl Deref for Map {
    type Target = [u8];
    #[inline]
    fn deref(&self) -> &[u8] {
        // SAFETY: `p` apunta a `n` bytes proyectados de solo lectura que viven lo que vive `self`.
        unsafe { std::slice::from_raw_parts(self.p, self.n) }
    }
}

/// Por debajo de esto, se lee y ya está.
const POCO: u64 = 1 << 20;

pub fn abrir(ruta: &std::path::Path) -> std::io::Result<Data> {
    let f = std::fs::File::open(ruta)?;
    desde_fichero(f)
}

pub fn desde_fichero(mut f: std::fs::File) -> std::io::Result<Data> {
    let n = f.metadata()?.len();
    if n > POCO {
        if let Some(m) = proyectar(&f, n as usize) {
            return Ok(Data::Map(m));
        }
    }
    let mut v = Vec::with_capacity(n as usize);
    std::io::Read::read_to_end(&mut f, &mut v)?;
    Ok(Data::Vec(v))
}

#[cfg(unix)]
mod so {
    use super::Map;
    use std::ffi::c_void;
    use std::os::fd::AsRawFd;
    extern "C" {
        #[cfg_attr(all(target_os = "linux", target_pointer_width = "32"), link_name = "mmap64")]
        #[cfg_attr(all(target_os = "android", target_pointer_width = "32"), link_name = "mmap64")]
        fn mmap(a: *mut c_void, n: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut c_void;
        fn munmap(a: *mut c_void, n: usize) -> i32;
    }
    pub fn proyectar(f: &std::fs::File, n: usize) -> Option<Map> {
        // SAFETY: proyección privada de solo lectura (PROT_READ, MAP_PRIVATE) de un fichero abierto.
        let p = unsafe { mmap(std::ptr::null_mut(), n, 1, 2, f.as_raw_fd(), 0) };
        if p as isize == -1 || p.is_null() {
            return None;
        }
        Some(Map { p: p as *const u8, n })
    }
    impl Drop for Map {
        fn drop(&mut self) {
            // SAFETY: es la misma región que devolvió mmap.
            unsafe { munmap(self.p as *mut c_void, self.n) };
        }
    }
}
#[cfg(windows)]
mod so {
    use super::Map;
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileMappingW(f: *mut c_void, a: *mut c_void, prot: u32, hi: u32, lo: u32, name: *const u16) -> *mut c_void;
        fn MapViewOfFile(h: *mut c_void, acc: u32, hi: u32, lo: u32, n: usize) -> *mut c_void;
        fn UnmapViewOfFile(p: *const c_void) -> i32;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    pub fn proyectar(f: &std::fs::File, n: usize) -> Option<Map> {
        // SAFETY: proyección de solo lectura (PAGE_READONLY, FILE_MAP_READ) de un fichero abierto.
        unsafe {
            let h = CreateFileMappingW(f.as_raw_handle() as *mut c_void, std::ptr::null_mut(), 2, 0, 0, std::ptr::null());
            if h.is_null() {
                return None;
            }
            let p = MapViewOfFile(h, 4, 0, 0, 0);
            CloseHandle(h);
            if p.is_null() {
                return None;
            }
            Some(Map { p: p as *const u8, n })
        }
    }
    impl Drop for Map {
        fn drop(&mut self) {
            // SAFETY: es la misma dirección que devolvió MapViewOfFile.
            unsafe { UnmapViewOfFile(self.p as *const c_void) };
        }
    }
}
#[cfg(not(any(unix, windows)))]
mod so {
    pub fn proyectar(_: &std::fs::File, _: usize) -> Option<super::Map> {
        None
    }
}
use so::proyectar;
