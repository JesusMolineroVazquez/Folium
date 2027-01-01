//! Los programas de las fuentes TrueType. Sirven para ajustar las letras a los píxeles, y a Folium no le hacen falta: dibuja los
//! contornos como vienen. Pero las fuentes chinas de los noventa (DFKai, MingLiU…) guardan los trazos sueltos, cada uno en su
//! sitio de partida, y es el programa de cada letra quien los coloca. A esas hay que ejecutárselos.
//!
//! Se ejecutan con tantos píxeles por cuerpo como unidades tiene la fuente: una unidad es un píxel, y redondear no estropea nada.

/// Lo que ocupan las funciones de una de esas fuentes, como poco; las demás no pasan de la cuarta parte.
pub const ENORME: usize = 20_000;
/// Instrucciones que se le aguantan a una letra.
const PASOS: usize = 2_000_000;
const PILA: usize = 1 << 14;
const LLAMADAS: usize = 64;
/// Una unidad de la fuente, en las cuentas del programa.
pub const U: i32 = 64;

type V2 = [i32; 2];
const UNO: i32 = 0x4000;
const EJE_X: V2 = [UNO, 0];

/// Los puntos de una letra: cómo venían, cómo van y si los ha movido el programa en cada eje.
#[derive(Clone, Default)]
pub struct Zona {
    pub org: Vec<V2>,
    pub cur: Vec<V2>,
    pub curva: Vec<bool>,
    pub fines: Vec<usize>,
    toca: Vec<[bool; 2]>,
}
impl Zona {
    pub fn punto(&mut self, p: V2, en_curva: bool) {
        self.org.push(p);
        self.cur.push(p);
        self.curva.push(en_curva);
    }
    /// Lo que hay ahora pasa a ser el punto de partida.
    fn empieza(&mut self) {
        self.org = self.cur.clone();
        self.toca = vec![[false; 2]; self.cur.len()];
    }
}

/// Redondeo: período, fase y umbral. Con período cero no redondea.
#[derive(Clone, Copy)]
struct Redondeo(i32, i32, i32);
const A_REJILLA: Redondeo = Redondeo(64, 0, 32);
impl Redondeo {
    fn a(self, d: i32) -> i32 {
        let Redondeo(per, fase, umbral) = self;
        if per == 0 {
            return d;
        }
        let v = (d.saturating_abs().saturating_add(umbral - fase)).div_euclid(per).saturating_mul(per).saturating_add(fase);
        let v = if v < 0 { fase } else { v };
        if d < 0 { -v } else { v }
    }
    fn a_medida(n: i32, rejilla: i32) -> Redondeo {
        let per = match n >> 6 & 3 {
            0 => rejilla / 2,
            2 => rejilla * 2,
            _ => rejilla,
        };
        let umbral = if n & 15 == 0 { per - 1 } else { ((n & 15) - 4) * per / 8 };
        Redondeo(per.max(1), (n >> 4 & 3) * per / 4, umbral)
    }
}

#[derive(Clone, Copy)]
struct Estado {
    rp: [usize; 3],
    /// Zona de cada puntero: cero es la de apoyo; uno, la de la letra.
    zp: [usize; 3],
    veces: i32,
    proy: V2,
    dual: V2,
    lib: V2,
    red: Redondeo,
    minima: i32,
    corte: i32,
    corte_unico: i32,
    unico: i32,
    gira: bool,
    base_delta: i32,
    paso_delta: i32,
    control: i32,
}
impl Estado {
    fn nuevo() -> Estado {
        Estado { rp: [0; 3], zp: [1; 3], veces: 1, proy: EJE_X, dual: EJE_X, lib: EJE_X, red: A_REJILLA, minima: 64, corte: 68, corte_unico: 0, unico: 0, gira: true, base_delta: 9, paso_delta: 3, control: 0 }
    }
}

/// En qué programa está una función.
#[derive(Clone, Copy, PartialEq)]
enum Donde {
    Fpgm,
    Prep,
    Letra,
}

/// Una fuente lista para ejecutar los programas de sus letras.
pub struct Programa {
    fpgm: Vec<u8>,
    prep: Vec<u8>,
    funciones: Vec<Option<(Donde, usize)>>,
    cvt: Vec<i32>,
    almacen: Vec<i32>,
    estado: Estado,
    apoyo: Zona,
    ppem: i32,
}

/// Algo que no cuadra: el programa se abandona y la letra se queda como venía.
struct Mal;
type R<T> = Result<T, Mal>;

impl Programa {
    pub fn new(fpgm: &[u8], prep: &[u8], cvt: &[u8], maxp: &[u8], upem: f64) -> Option<Programa> {
        let m = |p: usize| maxp.get(p..p + 2).map_or(0, |b| (b[0] as usize) << 8 | b[1] as usize);
        let n = m(16) + 4;
        let mut apoyo = Zona { org: vec![[0; 2]; n], cur: vec![[0; 2]; n], curva: vec![true; n], ..Default::default() };
        apoyo.empieza();
        let mut p = Programa {
            fpgm: fpgm.to_vec(),
            prep: prep.to_vec(),
            funciones: vec![None; m(20) + 64],
            cvt: cvt.chunks_exact(2).map(|b| i16::from_be_bytes([b[0], b[1]]) as i32 * U).collect(),
            almacen: vec![0; m(18) + 64],
            estado: Estado::nuevo(),
            apoyo,
            ppem: upem as i32,
        };
        for d in [Donde::Fpgm, Donde::Prep] {
            let mut z = Zona::default();
            let mut e = Maquina::nueva(&p, &[], &mut z);
            e.corre(d).ok()?;
            let (funciones, cvt, almacen, estado, apoyo) = (e.funciones, e.cvt, e.almacen, e.e, e.apoyo);
            p.funciones = funciones;
            (p.cvt, p.almacen, p.apoyo) = (cvt, almacen, apoyo);
            p.estado = if d == Donde::Prep { estado } else { Estado::nuevo() };
        }
        (p.estado.control & 1 == 0).then_some(p)
    }
    /// Ejecuta el programa de una letra sobre sus puntos, con los cuatro de las medidas al final.
    pub fn ejecuta(&self, prog: &[u8], z: &mut Zona) -> bool {
        z.empieza();
        let bien = Maquina::nueva(self, prog, z).corre(Donde::Letra).is_ok();
        if !bien {
            z.cur = z.org.clone();
        }
        bien
    }
}

struct Maquina<'a> {
    p: &'a Programa,
    letra: &'a [u8],
    glifo: &'a mut Zona,
    apoyo: Zona,
    funciones: Vec<Option<(Donde, usize)>>,
    cvt: Vec<i32>,
    almacen: Vec<i32>,
    e: Estado,
    pila: Vec<i32>,
    pasos: usize,
}

fn x14(a: i32, b: i32) -> i64 {
    a as i64 * b as i64
}
fn punto(a: V2, b: V2) -> i32 {
    ((x14(a[0], b[0]) + x14(a[1], b[1]) + 0x2000) >> 14) as i32
}
fn resta(a: V2, b: V2) -> V2 {
    [a[0].wrapping_sub(b[0]), a[1].wrapping_sub(b[1])]
}
fn pordiv(a: i32, b: i32, c: i32) -> i32 {
    if c == 0 {
        return 0;
    }
    let (n, c) = (x14(a, b), c as i64);
    let (n, c) = if c < 0 { (-n, -c) } else { (n, c) };
    (if n < 0 { -((-n + c / 2) / c) } else { (n + c / 2) / c }) as i32
}
fn unitario(v: V2) -> V2 {
    let (x, y) = (v[0] as f64, v[1] as f64);
    let l = x.hypot(y);
    if l == 0.0 { EJE_X } else { [(x / l * UNO as f64).round() as i32, (y / l * UNO as f64).round() as i32] }
}
/// Lo que ocupa la instrucción que hay en `i`, con sus datos.
fn ocupa(c: &[u8], i: usize) -> usize {
    let n = || c.get(i + 1).copied().unwrap_or(0) as usize;
    match c[i] {
        0x40 => 2 + n(),
        0x41 => 2 + 2 * n(),
        o @ 0xB0..=0xB7 => 2 + (o - 0xB0) as usize,
        o @ 0xB8..=0xBF => 3 + 2 * (o - 0xB8) as usize,
        _ => 1,
    }
}

impl<'a> Maquina<'a> {
    fn nueva(p: &'a Programa, letra: &'a [u8], glifo: &'a mut Zona) -> Maquina<'a> {
        let e = Estado { control: p.estado.control, minima: p.estado.minima, corte: p.estado.corte, corte_unico: p.estado.corte_unico, unico: p.estado.unico, gira: p.estado.gira, base_delta: p.estado.base_delta, paso_delta: p.estado.paso_delta, ..Estado::nuevo() };
        // el control puede pedir que las letras no hagan caso de lo que haya dejado dicho la preparación
        let e = if p.estado.control & 2 != 0 { Estado::nuevo() } else { e };
        Maquina { p, letra, glifo, apoyo: p.apoyo.clone(), funciones: p.funciones.clone(), cvt: p.cvt.clone(), almacen: p.almacen.clone(), e, pila: Vec::with_capacity(256), pasos: 0 }
    }
    fn codigo(&self, d: Donde) -> &'a [u8] {
        match d {
            Donde::Fpgm => &self.p.fpgm,
            Donde::Prep => &self.p.prep,
            Donde::Letra => self.letra,
        }
    }
    fn saca(&mut self) -> R<i32> {
        self.pila.pop().ok_or(Mal)
    }
    fn saca_n(&mut self) -> R<usize> {
        usize::try_from(self.saca()?).map_err(|_| Mal)
    }
    fn mete(&mut self, v: i32) -> R<()> {
        if self.pila.len() >= PILA {
            return Err(Mal);
        }
        self.pila.push(v);
        Ok(())
    }
    /// La zona a la que apunta uno de los tres punteros.
    fn z(&mut self, zp: usize) -> &mut Zona {
        if self.e.zp[zp] == 0 { &mut self.apoyo } else { self.glifo }
    }
    fn cur(&mut self, zp: usize, p: usize) -> R<V2> {
        self.z(zp).cur.get(p).copied().ok_or(Mal)
    }
    fn org(&mut self, zp: usize, p: usize) -> R<V2> {
        self.z(zp).org.get(p).copied().ok_or(Mal)
    }
    fn proyecta(&self, v: V2) -> i32 {
        punto(v, self.e.proy)
    }
    fn proyecta_dual(&self, v: V2) -> i32 {
        punto(v, self.e.dual)
    }
    /// Cuánto hay que moverse por la dirección libre para avanzar `d` por la que se mide.
    fn paso(&self, d: i32) -> V2 {
        let f = punto(self.e.proy, self.e.lib);
        let f = if f.abs() < 0x400 { UNO } else { f };
        [pordiv(d, self.e.lib[0], f), pordiv(d, self.e.lib[1], f)]
    }
    fn mueve(&mut self, zp: usize, p: usize, d: i32) -> R<()> {
        let v = self.paso(d);
        self.corre_punto(zp, p, v, true)
    }
    fn corre_punto(&mut self, zp: usize, p: usize, v: V2, toca: bool) -> R<()> {
        let lib = self.e.lib;
        let z = self.z(zp);
        let c = z.cur.get_mut(p).ok_or(Mal)?;
        for i in 0..2 {
            if lib[i] != 0 {
                c[i] = c[i].wrapping_add(v[i]);
                z.toca[p][i] |= toca;
            }
        }
        Ok(())
    }
    /// Los puntos de las instrucciones que se repiten.
    fn repetidos(&mut self) -> R<Vec<usize>> {
        let n = std::mem::replace(&mut self.e.veces, 1);
        self.pasos += n as usize;
        (0..n).map(|_| self.saca_n()).collect()
    }
    /// Lo que se ha movido el punto de referencia, para llevarse otros con él.
    fn arrastre(&mut self, op: u8) -> R<(V2, usize, usize)> {
        let (zp, p) = if op & 1 != 0 { (0, self.e.rp[1]) } else { (1, self.e.rp[2]) };
        let d = resta(self.cur(zp, p)?, self.org(zp, p)?);
        let d = self.proyecta(d);
        Ok((self.paso(d), self.e.zp[zp], p))
    }
    /// La dirección de la recta que pasa por dos puntos, o la perpendicular.
    fn recta(a: V2, b: V2, perpendicular: bool) -> V2 {
        let v = resta(a, b);
        match (v, perpendicular) {
            ([0, 0], _) => EJE_X,
            (_, true) => unitario([v[1].wrapping_neg(), v[0]]),
            _ => unitario(v),
        }
    }
    /// Salta hasta después del final del bloque que empieza en `i`, o de su `ELSE`.
    fn salta(c: &[u8], mut i: usize, para_en_else: bool) -> R<usize> {
        let mut dentro = 0;
        while i < c.len() {
            let o = c[i];
            i += ocupa(c, i);
            match o {
                0x58 => dentro += 1,
                0x1B if dentro == 0 && para_en_else => return Ok(i),
                0x59 if dentro == 0 => return Ok(i),
                0x59 => dentro -= 1,
                _ => {}
            }
        }
        Err(Mal)
    }

    fn corre(&mut self, d: Donde) -> R<()> {
        self.tramo(d, 0, 0)
    }
    fn tramo(&mut self, donde: Donde, ini: usize, prof: usize) -> R<()> {
        if prof > LLAMADAS {
            return Err(Mal);
        }
        let c = self.codigo(donde);
        let mut i = ini;
        while i < c.len() {
            self.pasos += 1;
            if self.pasos > PASOS {
                return Err(Mal);
            }
            let (aqui, op) = (i, c[i]);
            i += ocupa(c, i);
            match op {
                // lo que se mete en la pila viene detrás de la instrucción
                0x40 | 0xB0..=0xB7 => {
                    let de = if op == 0x40 { 2 } else { 1 };
                    for b in c.get(aqui + de..i).ok_or(Mal)? {
                        self.mete(*b as i32)?;
                    }
                }
                0x41 | 0xB8..=0xBF => {
                    let de = if op == 0x41 { 2 } else { 1 };
                    for b in c.get(aqui + de..i).ok_or(Mal)?.chunks_exact(2) {
                        self.mete(i16::from_be_bytes([b[0], b[1]]) as i32)?;
                    }
                }
                // saltos y funciones
                0x58 => {
                    if self.saca()? == 0 {
                        i = Self::salta(c, i, true)?;
                    }
                }
                0x1B => i = Self::salta(c, i, false)?,
                0x59 => {}
                0x1C | 0x78 | 0x79 => {
                    let si = op == 0x1C || (self.saca()? != 0) == (op == 0x78);
                    let d = self.saca()?;
                    if si {
                        i = usize::try_from(aqui as i64 + d as i64).map_err(|_| Mal)?;
                    }
                }
                0x2C => {
                    let n = self.saca_n()?;
                    *self.funciones.get_mut(n).ok_or(Mal)? = Some((donde, i));
                    while *c.get(i).ok_or(Mal)? != 0x2D {
                        i += ocupa(c, i);
                    }
                    i += 1;
                }
                0x2D => return Ok(()),
                0x2A | 0x2B => {
                    let f = self.saca_n()?;
                    let n = if op == 0x2A { self.saca()? } else { 1 };
                    let (d, de) = self.funciones.get(f).copied().flatten().ok_or(Mal)?;
                    for _ in 0..n {
                        self.tramo(d, de, prof + 1)?;
                    }
                }
                _ => self.una(op)?,
            }
        }
        Ok(())
    }

    /// Las instrucciones que no cambian por dónde va el programa.
    fn una(&mut self, op: u8) -> R<()> {
        let eje = |si: bool| if si { EJE_X } else { [0, UNO] };
        match op {
            // direcciones
            0x00..=0x05 => {
                let v = eje(op & 1 != 0);
                if op < 4 {
                    (self.e.proy, self.e.dual) = (v, v);
                }
                if !matches!(op, 2 | 3) {
                    self.e.lib = v;
                }
            }
            0x06..=0x09 => {
                let (a, b) = (self.saca_n()?, self.saca_n()?);
                let v = Self::recta(self.cur(1, b)?, self.cur(2, a)?, op & 1 != 0);
                if op < 8 {
                    (self.e.proy, self.e.dual) = (v, v);
                } else {
                    self.e.lib = v;
                }
            }
            0x0A | 0x0B => {
                let (y, x) = (self.saca()? as i16 as i32, self.saca()? as i16 as i32);
                let v = unitario([x, y]);
                if op == 0x0A {
                    (self.e.proy, self.e.dual) = (v, v);
                } else {
                    self.e.lib = v;
                }
            }
            0x0C | 0x0D => {
                let v = if op == 0x0C { self.e.proy } else { self.e.lib };
                self.mete(v[0])?;
                self.mete(v[1])?;
            }
            0x0E => self.e.lib = self.e.proy,
            0x86 | 0x87 => {
                let (a, b) = (self.saca_n()?, self.saca_n()?);
                self.e.dual = Self::recta(self.org(1, b)?, self.org(2, a)?, op & 1 != 0);
                self.e.proy = Self::recta(self.cur(1, b)?, self.cur(2, a)?, op & 1 != 0);
            }
            // punteros y ajustes
            0x10..=0x12 => self.e.rp[op as usize - 0x10] = self.saca_n()?,
            0x13..=0x16 => {
                let z = self.saca_n()?;
                if z > 1 {
                    return Err(Mal);
                }
                match op {
                    0x16 => self.e.zp = [z; 3],
                    _ => self.e.zp[op as usize - 0x13] = z,
                }
            }
            0x17 => self.e.veces = self.saca()?.clamp(0, 0xFFFF),
            0x18 => self.e.red = A_REJILLA,
            0x19 => self.e.red = Redondeo(64, 32, 32),
            0x3D => self.e.red = Redondeo(32, 0, 16),
            0x7A => self.e.red = Redondeo(0, 0, 0),
            0x7C => self.e.red = Redondeo(64, 0, 63),
            0x7D => self.e.red = Redondeo(64, 0, 0),
            0x76 => self.e.red = Redondeo::a_medida(self.saca()?, 64),
            0x77 => self.e.red = Redondeo::a_medida(self.saca()?, 45),
            0x1A => self.e.minima = self.saca()?,
            0x1D => self.e.corte = self.saca()?,
            0x1E => self.e.corte_unico = self.saca()?,
            0x1F => self.e.unico = self.saca()?.wrapping_mul(U),
            0x4D => self.e.gira = true,
            0x4E => self.e.gira = false,
            0x5E => self.e.base_delta = self.saca()?,
            0x5F => self.e.paso_delta = self.saca()?.clamp(0, 6),
            0x8E => {
                let (k, v) = (self.saca()?, self.saca()?);
                if let 1 | 2 = k {
                    self.e.control = self.e.control & !k | if v != 0 { k } else { 0 };
                }
            }
            // lo que solo importa al pintar píxeles sueltos
            0x4F | 0x7E | 0x7F | 0x85 | 0x8D => {
                self.saca()?;
            }
            // la pila
            0x20 => {
                let v = *self.pila.last().ok_or(Mal)?;
                self.mete(v)?;
            }
            0x21 => {
                self.saca()?;
            }
            0x22 => self.pila.clear(),
            0x23 => {
                let n = self.pila.len();
                if n < 2 {
                    return Err(Mal);
                }
                self.pila.swap(n - 1, n - 2);
            }
            0x24 => self.mete(self.pila.len() as i32)?,
            0x25 | 0x26 => {
                let k = self.saca_n()?;
                let p = self.pila.len().checked_sub(k).filter(|_| k > 0).ok_or(Mal)?;
                let v = if op == 0x25 { self.pila[p] } else { self.pila.remove(p) };
                self.mete(v)?;
            }
            0x8A => {
                let n = self.pila.len();
                if n < 3 {
                    return Err(Mal);
                }
                self.pila[n - 3..].rotate_left(1);
            }
            // memoria y medidas de la fuente
            0x42 => {
                let (v, k) = (self.saca()?, self.saca_n()?);
                *self.almacen.get_mut(k).ok_or(Mal)? = v;
            }
            0x43 => {
                let k = self.saca_n()?;
                self.mete(self.almacen.get(k).copied().unwrap_or(0))?;
            }
            0x44 | 0x70 => {
                let (v, k) = (self.saca()?, self.saca_n()?);
                *self.cvt.get_mut(k).ok_or(Mal)? = if op == 0x70 { v.wrapping_mul(U) } else { v };
            }
            0x45 => {
                let k = self.saca_n()?;
                self.mete(self.cvt.get(k).copied().unwrap_or(0))?;
            }
            0x4B | 0x4C => self.mete(self.p.ppem)?,
            0x88 => {
                let k = self.saca()?;
                self.mete(if k & 1 != 0 { 35 } else { 0 })?;
            }
            // cuentas
            0x50..=0x55 | 0x5A | 0x5B | 0x60..=0x63 | 0x8B | 0x8C => {
                let (b, a) = (self.saca()?, self.saca()?);
                let v = match op {
                    0x50 => (a < b) as i32,
                    0x51 => (a <= b) as i32,
                    0x52 => (a > b) as i32,
                    0x53 => (a >= b) as i32,
                    0x54 => (a == b) as i32,
                    0x55 => (a != b) as i32,
                    0x5A => (a != 0 && b != 0) as i32,
                    0x5B => (a != 0 || b != 0) as i32,
                    0x60 => a.wrapping_add(b),
                    0x61 => a.wrapping_sub(b),
                    0x62 if b == 0 => return Err(Mal),
                    0x62 => (a as i64 * 64 / b as i64) as i32,
                    0x63 => pordiv(a, b, 64),
                    0x8B => a.max(b),
                    _ => a.min(b),
                };
                self.mete(v)?;
            }
            0x56 | 0x57 | 0x5C | 0x64..=0x6F => {
                let a = self.saca()?;
                let v = match op {
                    0x56 => (self.e.red.a(a) & 127 == 64) as i32,
                    0x57 => (self.e.red.a(a) & 127 == 0) as i32,
                    0x5C => (a == 0) as i32,
                    0x64 => a.wrapping_abs(),
                    0x65 => a.wrapping_neg(),
                    0x66 => a & -64,
                    0x67 => a.wrapping_add(63) & -64,
                    0x68..=0x6B => self.e.red.a(a),
                    _ => a,
                };
                self.mete(v)?;
            }
            // puntos
            0x0F => self.cruce()?,
            0x27 => {
                let (p2, p1) = (self.saca_n()?, self.saca_n()?);
                let d = resta(self.cur(0, p2)?, self.cur(1, p1)?);
                let d = self.proyecta(d) / 2;
                self.mueve(1, p1, d)?;
                self.mueve(0, p2, -d)?;
            }
            0x29 => {
                let (p, lib) = (self.saca_n()?, self.e.lib);
                let t = self.z(0).toca.get_mut(p).ok_or(Mal)?;
                for i in 0..2 {
                    t[i] &= lib[i] == 0;
                }
            }
            0x2E | 0x2F => {
                let p = self.saca_n()?;
                let v = self.cur(0, p)?;
                let v = self.proyecta(v);
                let d = if op & 1 != 0 { self.e.red.a(v).wrapping_sub(v) } else { 0 };
                self.mueve(0, p, d)?;
                (self.e.rp[0], self.e.rp[1]) = (p, p);
            }
            0x30 | 0x31 => {
                self.pasos += self.glifo.cur.len();
                interpola(self.glifo, (op == 0x30) as usize)
            }
            0x32 | 0x33 => {
                let (v, ..) = self.arrastre(op)?;
                for p in self.repetidos()? {
                    self.corre_punto(2, p, v, true)?;
                }
            }
            0x34..=0x37 => {
                let n = self.saca_n()?;
                let (v, zona, r) = self.arrastre(op)?;
                let (es_contorno, suya) = (op < 0x36, self.e.zp[2]);
                let z = self.z(2);
                let (a, b) = match (es_contorno, suya) {
                    (true, 1) => (if n == 0 { 0 } else { *z.fines.get(n - 1).ok_or(Mal)? + 1 }, *z.fines.get(n).ok_or(Mal)? + 1),
                    (false, 1) => (0, z.fines.last().map_or(0, |f| f + 1)),
                    _ => (0, z.cur.len()),
                };
                self.pasos += b.saturating_sub(a);
                for p in a..b {
                    if p != r || zona != suya {
                        self.corre_punto(2, p, v, es_contorno)?;
                    }
                }
            }
            0x38 => {
                let d = self.saca()?;
                let v = [(x14(d, self.e.lib[0]) >> 14) as i32, (x14(d, self.e.lib[1]) >> 14) as i32];
                for p in self.repetidos()? {
                    self.corre_punto(2, p, v, true)?;
                }
            }
            0x39 => {
                let (r1, r2) = (self.e.rp[1], self.e.rp[2]);
                let (o, c) = (self.org(0, r1)?, self.cur(0, r1)?);
                let (o2, c2) = (self.org(1, r2)?, self.cur(1, r2)?);
                let (antes, ahora) = (self.proyecta_dual(resta(o2, o)), self.proyecta(resta(c2, c)));
                for p in self.repetidos()? {
                    let (po, pc) = (self.org(2, p)?, self.cur(2, p)?);
                    let (d, e) = (self.proyecta_dual(resta(po, o)), self.proyecta(resta(pc, c)));
                    let d = if antes != 0 { pordiv(d, ahora, antes) } else { d };
                    self.mueve(2, p, d.wrapping_sub(e))?;
                }
            }
            0x3A | 0x3B => {
                let (d, p) = (self.saca()?, self.saca_n()?);
                let r = self.e.rp[0];
                if self.e.zp[1] == 0 {
                    let (o, v) = (self.org(0, r)?, self.paso(d));
                    self.pon_apoyo(1, p, [o[0].wrapping_add(v[0]), o[1].wrapping_add(v[1])])?;
                }
                let v = resta(self.cur(1, p)?, self.cur(0, r)?);
                let v = self.proyecta(v);
                self.mueve(1, p, d.wrapping_sub(v))?;
                (self.e.rp[1], self.e.rp[2]) = (r, p);
                if op & 1 != 0 {
                    self.e.rp[0] = p;
                }
            }
            0x3C => {
                let r = self.e.rp[0];
                for p in self.repetidos()? {
                    let v = resta(self.cur(1, p)?, self.cur(0, r)?);
                    let v = self.proyecta(v);
                    self.mueve(1, p, v.wrapping_neg())?;
                }
            }
            0x3E | 0x3F => {
                let (k, p) = (self.saca_n()?, self.saca_n()?);
                let mut d = self.cvt.get(k).copied().ok_or(Mal)?;
                if self.e.zp[0] == 0 {
                    let l = self.e.lib;
                    self.pon_apoyo(0, p, [(x14(d, l[0]) >> 14) as i32, (x14(d, l[1]) >> 14) as i32])?;
                }
                let v = self.cur(0, p)?;
                let v = self.proyecta(v);
                if op & 1 != 0 {
                    if d.wrapping_sub(v).saturating_abs() > self.e.corte {
                        d = v;
                    }
                    d = self.e.red.a(d);
                }
                self.mueve(0, p, d.wrapping_sub(v))?;
                (self.e.rp[0], self.e.rp[1]) = (p, p);
            }
            0x46 | 0x47 => {
                let p = self.saca_n()?;
                let v = if op & 1 != 0 { self.org(2, p)? } else { self.cur(2, p)? };
                self.mete(if op & 1 != 0 { self.proyecta_dual(v) } else { self.proyecta(v) })?;
            }
            0x48 => {
                let (d, p) = (self.saca()?, self.saca_n()?);
                let v = self.cur(2, p)?;
                let v = self.proyecta(v);
                self.mueve(2, p, d.wrapping_sub(v))?;
                if self.e.zp[2] == 0 {
                    self.apoyo.org[p] = self.apoyo.cur[p];
                }
            }
            0x49 | 0x4A => {
                let (k, l) = (self.saca_n()?, self.saca_n()?);
                let v = if op & 1 != 0 { self.proyecta(resta(self.cur_de(0, l)?, self.cur_de(1, k)?)) } else { self.proyecta_dual(resta(self.org_de(0, l)?, self.org_de(1, k)?)) };
                self.mete(v)?;
            }
            0x5D | 0x71 | 0x72 | 0x73..=0x75 => {
                let n = self.saca_n()?;
                let mas = match op {
                    0x71 | 0x74 => 16,
                    0x72 | 0x75 => 32,
                    _ => 0,
                };
                for _ in 0..n {
                    let (p, a) = (self.saca_n()?, self.saca()?);
                    if (a >> 4 & 15) + self.e.base_delta + mas != self.p.ppem {
                        continue;
                    }
                    let k = (a & 15) - 8;
                    let d = (if k >= 0 { k + 1 } else { k }) * (1 << (6 - self.e.paso_delta));
                    if matches!(op, 0x73..=0x75) {
                        let c = self.cvt.get_mut(p).ok_or(Mal)?;
                        *c = c.wrapping_add(d);
                    } else {
                        self.mueve(0, p, d)?;
                    }
                }
            }
            0x80 => {
                for p in self.repetidos()? {
                    let c = self.glifo.curva.get_mut(p).ok_or(Mal)?;
                    *c = !*c;
                }
            }
            0x81 | 0x82 => {
                let (b, a) = (self.saca_n()?, self.saca_n()?);
                self.glifo.curva.get_mut(a..b.wrapping_add(1)).ok_or(Mal)?.fill(op == 0x81);
            }
            0xC0..=0xDF => {
                let p = self.saca_n()?;
                let r = self.e.rp[0];
                let v = resta(self.org(1, p)?, self.org(0, r)?);
                let d = self.unica(self.proyecta_dual(v));
                self.lleva(op, p, d, d)?;
            }
            0xE0..=0xFF => {
                let (k, p) = (self.saca()?, self.saca_n()?);
                let r = self.e.rp[0];
                let mut c = if k == -1 { 0 } else { usize::try_from(k).ok().and_then(|k| self.cvt.get(k).copied()).ok_or(Mal)? };
                c = self.unica(c);
                if self.e.zp[1] == 0 {
                    let (o, v) = (self.org(0, r)?, self.e.lib);
                    self.pon_apoyo(1, p, [o[0].wrapping_add((x14(c, v[0]) >> 14) as i32), o[1].wrapping_add((x14(c, v[1]) >> 14) as i32)])?;
                }
                let v = resta(self.org(1, p)?, self.org(0, r)?);
                let d = self.proyecta_dual(v);
                if self.e.gira && (d ^ c) < 0 {
                    c = c.wrapping_neg();
                }
                if op & 4 != 0 && self.e.zp[0] == self.e.zp[1] && c.wrapping_sub(d).saturating_abs() > self.e.corte {
                    c = d;
                }
                self.lleva(op, p, c, d)?;
            }
            _ => return Err(Mal),
        }
        Ok(())
    }
    fn cur_de(&self, zp: usize, p: usize) -> R<V2> {
        (if self.e.zp[zp] == 0 { &self.apoyo } else { &*self.glifo }).cur.get(p).copied().ok_or(Mal)
    }
    fn org_de(&self, zp: usize, p: usize) -> R<V2> {
        (if self.e.zp[zp] == 0 { &self.apoyo } else { &*self.glifo }).org.get(p).copied().ok_or(Mal)
    }
    fn pon_apoyo(&mut self, zp: usize, p: usize, v: V2) -> R<()> {
        let z = self.z(zp);
        *z.org.get_mut(p).ok_or(Mal)? = v;
        z.cur[p] = v;
        Ok(())
    }
    fn unica(&self, d: i32) -> i32 {
        if d.saturating_abs().saturating_sub(self.e.unico).saturating_abs() < self.e.corte_unico {
            if d < 0 { -self.e.unico } else { self.e.unico }
        } else {
            d
        }
    }
    /// El final de MDRP y MIRP: deja el punto a esa distancia del de referencia. `de` es la que tenía.
    fn lleva(&mut self, op: u8, p: usize, d: i32, de: i32) -> R<()> {
        let r = self.e.rp[0];
        let mut d = if op & 4 != 0 { self.e.red.a(d) } else { d };
        if op & 8 != 0 {
            d = if de >= 0 { d.max(self.e.minima) } else { d.min(-self.e.minima) };
        }
        let v = resta(self.cur(1, p)?, self.cur(0, r)?);
        let v = self.proyecta(v);
        self.mueve(1, p, d.wrapping_sub(v))?;
        (self.e.rp[1], self.e.rp[2]) = (r, p);
        if op & 16 != 0 {
            self.e.rp[0] = p;
        }
        Ok(())
    }
    /// Pone un punto donde se cortan dos rectas.
    fn cruce(&mut self) -> R<()> {
        let (b1, b0, a1, a0, p) = (self.saca_n()?, self.saca_n()?, self.saca_n()?, self.saca_n()?, self.saca_n()?);
        let f = |v: V2| (v[0] as f64, v[1] as f64);
        let (a0, a1, b0, b1) = (f(self.cur(1, a0)?), f(self.cur(1, a1)?), f(self.cur(0, b0)?), f(self.cur(0, b1)?));
        let (da, db) = ((a1.0 - a0.0, a1.1 - a0.1), (b1.0 - b0.0, b1.1 - b0.1));
        let (cruz, recto) = (da.0 * db.1 - da.1 * db.0, da.0 * db.0 + da.1 * db.1);
        // casi paralelas: el medio de los cuatro
        let q = if 19.0 * cruz.abs() > recto.abs() {
            let t = ((b0.0 - a0.0) * db.1 - (b0.1 - a0.1) * db.0) / cruz;
            (a0.0 + da.0 * t, a0.1 + da.1 * t)
        } else {
            ((a0.0 + a1.0 + b0.0 + b1.0) / 4.0, (a0.1 + a1.1 + b0.1 + b1.1) / 4.0)
        };
        let z = self.z(2);
        *z.cur.get_mut(p).ok_or(Mal)? = [q.0.round() as i32, q.1.round() as i32];
        z.toca[p] = [true; 2];
        Ok(())
    }
}

/// Los puntos que no ha movido nadie siguen, en ese eje, a los que tienen a los lados en su contorno.
fn interpola(z: &mut Zona, eje: usize) {
    let mut ini = 0;
    for &fin in &z.fines {
        if fin < ini || fin >= z.cur.len() {
            continue;
        }
        let n = fin + 1 - ini;
        let movidos: Vec<usize> = (0..n).filter(|k| z.toca[ini + k][eje]).collect();
        for (j, &a) in movidos.iter().enumerate() {
            let b = movidos[(j + 1) % movidos.len()];
            let (pa, pb) = (ini + a, ini + b);
            let (oa, ob, ca, cb) = (z.org[pa][eje], z.org[pb][eje], z.cur[pa][eje], z.cur[pb][eje]);
            let ((o1, c1), (o2, c2)) = if oa <= ob { ((oa, ca), (ob, cb)) } else { ((ob, cb), (oa, ca)) };
            let mut k = (a + 1) % n;
            while k != b {
                let p = ini + k;
                let o = z.org[p][eje];
                z.cur[p][eje] = if o <= o1 {
                    o.wrapping_add(c1.wrapping_sub(o1))
                } else if o >= o2 {
                    o.wrapping_add(c2.wrapping_sub(o2))
                } else {
                    c1.wrapping_add(pordiv(o - o1, c2.wrapping_sub(c1), o2 - o1))
                };
                k = (k + 1) % n;
            }
        }
        ini = fin + 1;
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Una barra de 0 a 100, con sus cuatro puntos y los de las medidas.
    fn barra() -> Zona {
        let mut z = Zona::default();
        for (x, y) in [(0, 0), (100, 0), (100, 10), (0, 10), (0, 0), (120, 0), (0, 0), (0, 0)] {
            z.punto([x * U, y * U], true);
        }
        z.fines = vec![3];
        z
    }
    fn prepara(fpgm: &[u8]) -> Programa {
        let mut maxp = [0u8; 32];
        maxp[21] = 8;
        Programa::new(fpgm, &[], &[0, 50], &maxp, 1000.0).unwrap()
    }
    fn donde(z: &Zona) -> Vec<(i32, i32)> {
        z.cur[..4].iter().map(|p| (p[0] / U, p[1] / U)).collect()
    }

    /// Una función que sube dos puntos, y los demás que los siguen.
    #[test]
    fn coloca_un_trazo() {
        // 0: FDEF; el eje de las Y; SHPIX con lo que haya en la pila; ENDF
        let p = prepara(&[0xB0, 0, 0x2C, 0x00, 0x38, 0x2D]);
        let mut z = barra();
        // los puntos 2 y 3, 20 unidades arriba: dos veces, SLOOP, la distancia y CALL
        let prog = [0xB1, 2, 3, 0xB0, 2, 0x17, 0xB8, 5, 0, 0xB0, 0, 0x2B];
        assert!(p.ejecuta(&prog, &mut z));
        assert_eq!(donde(&z), [(0, 0), (100, 0), (100, 30), (0, 30)]);
        // en las X: el punto 1, a donde dice la primera medida (MIAP), y el 0, fijo (MDAP); IUP se lleva el 2 y el 3
        let mut z = barra();
        assert!(p.ejecuta(&[0x01, 0xB1, 1, 0, 0x3E, 0xB0, 0, 0x2E, 0x31], &mut z));
        assert_eq!(donde(&z), [(0, 0), (50, 0), (50, 10), (0, 10)]);
    }
    /// Lo que no acaba nunca, o pide puntos que no hay, deja la letra como estaba.
    #[test]
    fn programas_malos() {
        let p = prepara(&[0xB0, 0, 0x2C, 0xB0, 0, 0x2B, 0x2D]);
        for prog in [&[0xB8, 0xFF, 0xFD, 0x1C][..], &[0xB0, 0, 0x2B], &[0xB1, 99, 1, 0x38], &[0x21], &[0xB0], &[0x58], &[0xB0, 200, 0x34], &[0xB1, 1, 0, 0x62], &[0xFF]] {
            let mut z = barra();
            assert!(!p.ejecuta(prog, &mut z), "{prog:?}");
            assert_eq!(donde(&z), donde(&barra()));
        }
    }
    /// Nada de lo que traiga una fuente puede tumbar el lector.
    #[test]
    fn programas_al_azar() {
        let mut s = 1u64;
        let mut azar = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            (s >> 32) as u32
        };
        for _ in 0..4000 {
            let n = azar() as usize % 60;
            // con números de sobra en la pila, para que lleguen a hacer algo
            let mut v: Vec<u8> = vec![0x40, 40];
            v.extend((0..40).map(|_| (azar() % 9) as u8));
            v.extend((0..n).map(|_| azar() as u8));
            let mut z = barra();
            prepara(&[]).ejecuta(&v, &mut z);
        }
    }
    #[test]
    fn redondeos() {
        assert_eq!([31, 32, -31, -33, 100].map(|d| A_REJILLA.a(d)), [0, 64, 0, -64, 128]);
        assert_eq!([0, 63, 64, -1].map(|d| Redondeo(64, 32, 32).a(d)), [32, 32, 96, -32]);
        assert_eq!([63, 64, -63].map(|d| Redondeo(64, 0, 0).a(d)), [0, 64, 0]);
    }
}
