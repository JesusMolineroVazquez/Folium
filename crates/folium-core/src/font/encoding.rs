//! Codificaciones de un byte y nombres de glifos.
use crate::filters::flate;
use std::collections::HashMap;
use std::sync::OnceLock;

pub const STD: usize = 0;
pub const WIN: usize = 1;
pub const MAC: usize = 2;
pub const SIMBOLO: usize = 3;
pub const DINGBATS: usize = 4;
const CFF: usize = 5;
const MACPOST: usize = 6;
pub const EXPERTA: usize = 7;
pub const MACEXPERTA: usize = 8;
const CARTA_EXP: usize = 9;
const CARTA_SUB: usize = 10;

fn lineas() -> &'static Vec<Vec<&'static str>> {
    static T: OnceLock<Vec<Vec<&'static str>>> = OnceLock::new();
    T.get_or_init(|| include_str!("../../datos/codificaciones.txt").lines().map(|l| l.split(' ').collect()).collect())
}
/// Los 256 nombres de una de las codificaciones conocidas.
pub fn tabla(k: usize) -> &'static [&'static str] {
    &lineas()[k]
}
pub fn mac_glifos() -> &'static [&'static str] {
    &lineas()[MACPOST]
}
pub fn cff_cadenas() -> &'static [&'static str] {
    &lineas()[CFF]
}
pub fn sid_experto(sub: bool, i: usize) -> u16 {
    let t = &lineas()[if sub { CARTA_SUB } else { CARTA_EXP }];
    t.get(i).and_then(|n| cff_cadenas().iter().position(|x| x == n)).unwrap_or(0) as u16
}

fn agl() -> &'static (HashMap<&'static str, u32>, HashMap<u32, &'static str>) {
    static T: OnceLock<(HashMap<&'static str, u32>, HashMap<u32, &'static str>)> = OnceLock::new();
    T.get_or_init(|| {
        let t: &'static str = String::from_utf8(flate::zlib(include_bytes!("../../datos/glifos.txt.z"), 1 << 22)).unwrap_or_default().leak();
        let mut a = HashMap::new();
        let mut b: HashMap<u32, &'static str> = HashMap::new();
        for l in t.lines() {
            if let Some((n, u)) = l.split_once(' ') {
                let u = u32::from_str_radix(u, 16).unwrap_or(0);
                a.insert(n, u);
                // el nombre más corto suele ser el corriente
                b.entry(u).and_modify(|x| if n.len() < x.len() { *x = n }).or_insert(n);
            }
        }
        for t in [STD, WIN, MAC] {
            for n in tabla(t) {
                if let Some(u) = a.get(n) {
                    b.insert(*u, n);
                }
            }
        }
        (a, b)
    })
}

/// Nombre de glifo → Unicode, con las reglas de Adobe (`uniXXXX`, `uXXXXX`, sufijos…).
pub fn unicode(n: &[u8]) -> Option<u32> {
    let s = std::str::from_utf8(n).ok()?;
    if s == ".notdef" || s.is_empty() {
        return None;
    }
    if let Some(u) = agl().0.get(s) {
        return Some(*u);
    }
    let base = s.split('.').next().unwrap_or("").split('_').next().unwrap_or("");
    if base.is_empty() {
        return None;
    }
    if let Some(u) = agl().0.get(base) {
        return Some(*u);
    }
    let hex = |h: &str| u32::from_str_radix(h, 16).ok().filter(|_| h.bytes().all(|c| c.is_ascii_hexdigit()));
    if let Some(h) = base.strip_prefix("uni") {
        if h.len() >= 4 && h.is_ascii() {
            if let Some(u) = hex(&h[..4]) {
                return Some(u);
            }
        }
    }
    if let Some(h) = base.strip_prefix('u') {
        if (4..=6).contains(&h.len()) {
            if let Some(u) = hex(h) {
                return Some(u);
            }
        }
    }
    None
}
/// Los nombres de ZapfDingbats (`a1`, `a202`…), que solo valen para sacar el texto.
pub fn dingbat(n: &str) -> Option<u32> {
    if !n.starts_with('a') || !n[1..].bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let c = tabla(DINGBATS).iter().position(|x| *x == n)? as u32;
    Some(match c {
        0x25 => 0x260E,
        0x2A => 0x261B,
        0x2B => 0x261E,
        0x48 => 0x2605,
        0x6C => 0x25CF,
        0x6E => 0x25A0,
        0x73 => 0x25B2,
        0x74 => 0x25BC,
        0x75 => 0x25C6,
        0x77 => 0x25D7,
        0x21..=0x7E => 0x2701 + c - 0x21,
        0xA8 => 0x2663,
        0xA9 => 0x2666,
        0xAA => 0x2665,
        0xAB => 0x2660,
        0xAC..=0xB5 => 0x2460 + c - 0xAC,
        0xD5 => 0x2192,
        0xD6..=0xD7 => 0x2194 + c - 0xD6,
        0xA1..=0xFE => 0x2761 + c - 0xA1,
        _ => return None,
    })
}
/// Unicode → nombre corriente del glifo.
pub fn nombre(u: u32) -> Option<&'static str> {
    agl().1.get(&u).copied()
}
/// Código que se esconde en nombres como `g23`, `c065`, `a12`, `G41` o `cid_5`.
pub fn numero(n: &[u8]) -> Option<u32> {
    let k = n.iter().position(|c| c.is_ascii_digit())?;
    if k == 0 || k > 5 {
        return None;
    }
    let s = std::str::from_utf8(&n[k..]).ok()?;
    if s.bytes().all(|c| c.is_ascii_digit()) {
        return s.parse().ok();
    }
    None
}
