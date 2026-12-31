//! Máquina de registros para las funciones PostScript ya aplanadas: cada instrucción se hace de una vez para muchos puntos.
//!
//! - Lo que son enteros pequeños (se sabe por el dominio y las operaciones) va en `i32`, y lo demás en `f64`.
//! - Un trozo que se repite seguido (una iteración escrita miles de veces) se guarda una vez, como bucle. Si en una vuelta no cambia
//!   nada en ningún punto, las que quedan tampoco cambiarían nada y se saltan.
use crate::ps::{Nodo, Op, T};
use std::collections::HashMap;

/// Dónde está un valor: un registro.
type R = u32;

#[derive(Debug, Clone, Copy)]
enum I {
    Cte(R, f64),
    CteI(R, i32),
    Entrada(R, u32),
    Un(Op, T, R, R),
    Bin(Op, bool, R, R, R),
    /// Con una constante a la derecha.
    BinK(Op, R, R, f64),
    BinI(Op, bool, R, R, R),
    BinIK(Op, R, R, i32),
    NegI(R, R),
    AbsI(R, R),
    /// Resto por una constante positiva de algo que se sabe que está en `0..2^24` (o en `-2^24..0`, con el signo).
    ModK(R, R, i32),
    /// Cuatro seguidas muy comunes en los cifrados: ((a·a o a·k) + c) + b, o con xor en vez de la última suma, y resto o máscara.
    Ronda { d: R, a: R, b: R, k: i32, c: i32, m: i32, forma: u8 },
    /// destino, condición, sí, no
    Sel(R, R, R, R),
    SelI(R, R, R, R),
    /// De `f64` a `i32`, quitando los decimales, y al revés.
    AI(R, R),
    AD(R, R),
    Copia(R, R),
    Bucle(u32),
}

/// Un bucle tiene sus propios registros, seguidos: primero los del estado, luego los que vienen de fuera y luego los de trabajo.
#[derive(Debug)]
struct Bucle {
    veces: u32,
    /// Valor de fuera con el que empieza cada estado, y dónde se deja al acabar.
    entra: Vec<R>,
    acaba: Vec<R>,
    fuera: Vec<R>,
    cuerpo: Vec<I>,
    /// (registro del estado, valor nuevo)
    sale: Vec<(R, R)>,
    regs: usize,
    /// Los estados que solo son una cuenta: a cada vuelta se les suma algo o se dejan igual, y nadie más los mira.
    cuentas: Vec<bool>,
}

#[derive(Debug)]
pub struct Codigo {
    ins: Vec<I>,
    bucles: Vec<Bucle>,
    /// Registro de cada salida, y si es entero.
    sal: Vec<R>,
    regs: usize,
    /// Cuántos puntos a la vez.
    pub lote: usize,
}

/// Una referencia dentro del cuerpo de un bucle.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Ref {
    Estado(u32),
    Fuera(u32),
    Local(u32),
}

/// Un trozo del grafo que se repite: de qué estado a qué estado, y cuántas veces.
struct Tramo {
    /// Pila al empezar y al acabar.
    ini: Vec<u32>,
    fin: Vec<u32>,
    /// Pila tras la primera vuelta: el cuerpo es lo que hay entre `ini` y ella.
    una: Vec<u32>,
    veces: u32,
    /// Primer nodo del trozo y primero que ya no lo es.
    desde: u32,
    hasta: u32,
}

fn conmuta(o: Op) -> bool {
    matches!(o, Op::Add | Op::Mul | Op::And | Op::Or | Op::Xor | Op::Eq | Op::Ne)
}

/// Lo que se calcula entre dos pilas, resumido: dos trozos con la misma huella hacen lo mismo con su estado.
fn huella(n: &[Nodo], ini: &[u32], fin: &[u32], desde: u32, tope: &mut usize) -> Option<u128> {
    if ini.len() != fin.len() {
        return None;
    }
    fn mez(a: u128, b: u128) -> u128 {
        let x = (a ^ b.rotate_left(47)).wrapping_mul(0x2360ED051FC65DA44385DF649FCCF645);
        x ^ x >> 61
    }
    let mut ya: HashMap<u32, u128> = HashMap::new();
    for (j, i) in ini.iter().enumerate() {
        ya.entry(*i).or_insert(mez(1, j as u128));
    }
    let mut tot = 7u128;
    let mut pila: Vec<(u32, bool)> = vec![];
    for &f in fin {
        pila.push((f, false));
        while let Some((i, listo)) = pila.pop() {
            if ya.contains_key(&i) {
                continue;
            }
            let nd = n[i as usize];
            let v = match nd {
                Nodo::Cte(c) => mez(2, c.to_bits() as u128),
                _ if i < desde => mez(3, i as u128),
                Nodo::Entrada(_) => mez(3, i as u128),
                _ if !listo => {
                    *tope = tope.checked_sub(1)?;
                    pila.push((i, true));
                    match nd {
                        Nodo::Un(_, a) => pila.push((a, false)),
                        Nodo::Bin(_, a, b) => pila.extend([(a, false), (b, false)]),
                        Nodo::Sel(c, a, b) => pila.extend([(c, false), (a, false), (b, false)]),
                        _ => {}
                    }
                    continue;
                }
                Nodo::Un(o, a) => {
                    let mut h = ya[&a];
                    if let (Op::Abs, Nodo::Bin(Op::Sub, x, y)) = (o, n[a as usize]) {
                        // |x - y| = |y - x|
                        if let (Some(x), Some(y), true) = (ya.get(&x), ya.get(&y), !ini.contains(&a)) {
                            h = mez(mez(8, *x.min(y)), *x.max(y));
                        }
                    }
                    mez(mez(4, o as u128), h)
                }
                Nodo::Bin(o, a, b) => {
                    let (mut a, mut b) = (ya[&a], ya[&b]);
                    if conmuta(o) && a > b {
                        std::mem::swap(&mut a, &mut b);
                    }
                    mez(mez(mez(5, o as u128), a), b)
                }
                Nodo::Sel(c, a, b) => mez(mez(mez(6, ya[&c]), ya[&a]), ya[&b]),
            };
            ya.insert(i, v);
        }
        tot = mez(tot, ya[&f]);
    }
    Some(tot)
}

/// Busca repeticiones entre las marcas (la pila y el número de nodos tras cada `if`).
fn tramos(n: &[Nodo], marcas: &[(Vec<u32>, u32)]) -> Vec<Tramo> {
    let mut v = vec![];
    if marcas.len() < 8 {
        return v;
    }
    let mut tope = 40 * n.len() + 1000;
    const P: usize = 4;
    let mut h: Vec<[Option<u128>; P]> = Vec::with_capacity(marcas.len());
    for k in 0..marcas.len() {
        h.push(std::array::from_fn(|p| {
            let m = marcas.get(k + p + 1)?;
            huella(n, &marcas[k].0, &m.0, marcas[k].1, &mut tope)
        }));
    }
    let mut k = 0;
    while k < marcas.len() {
        let mut mejor = (0, 0);
        for p in 1..=P {
            let Some(x) = h[k][p - 1] else { continue };
            // cada posición de la pila, un valor distinto: si no, no se sabría cuál de ellas cambia
            if (1..marcas[k].0.len()).any(|i| marcas[k].0[..i].contains(&marcas[k].0[i])) {
                continue;
            }
            let mut r = 1;
            while h.get(k + r * p).is_some_and(|y| y[p - 1] == Some(x)) {
                r += 1;
            }
            if r >= 4 && r * p > mejor.0 * mejor.1 {
                mejor = (r, p);
            }
        }
        let (r, p) = mejor;
        if r == 0 {
            k += 1;
            continue;
        }
        let e = k + r * p;
        v.push(Tramo { ini: marcas[k].0.clone(), fin: marcas[e].0.clone(), una: marcas[k + p].0.clone(), veces: r as u32, desde: marcas[k].1, hasta: marcas[e].1 });
        k = e;
    }
    v
}

#[derive(Clone, Copy, PartialEq)]
enum Clase {
    D,
    /// Entero, con lo que puede valer.
    E(i64, i64),
}
fn clase_e(a: i64, b: i64) -> Clase {
    if a >= i32::MIN as i64 && b <= i32::MAX as i64 {
        Clase::E(a, b)
    } else {
        Clase::D
    }
}

/// Reparte registros: cada uno se suelta cuando ya nadie lo lee.
#[derive(Default)]
struct Regs {
    libres: Vec<R>,
    n: u32,
}
impl Regs {
    fn pide(&mut self) -> R {
        self.libres.pop().unwrap_or_else(|| {
            self.n += 1;
            self.n - 1
        })
    }
}

/// Un paso del programa principal.
enum Paso {
    Nodo(u32),
    Bucle(usize),
}

pub fn compila(n: &[Nodo], t: &[T], sal: &[u32], marcas: &[(Vec<u32>, u32)], dominio: &[(f64, f64)]) -> Codigo {
    let ts = tramos(n, marcas);
    // de qué bucle sale cada nodo
    let mut de: HashMap<u32, (usize, usize)> = HashMap::new();
    for (b, t) in ts.iter().enumerate() {
        for (j, f) in t.fin.iter().enumerate() {
            if !t.ini.contains(f) {
                de.entry(*f).or_insert((b, j));
            }
        }
    }
    // qué hace falta, de atrás adelante
    let mut usa = vec![false; n.len()];
    let mut usa_b = vec![false; ts.len()];
    let mut cuerpos: Vec<Option<(Vec<Nodo>, Vec<Ref>, Vec<Ref>, Vec<T>)>> = ts.iter().map(|_| None).collect();
    for &s in sal {
        usa[s as usize] = true;
    }
    for i in (0..n.len()).rev() {
        if !usa[i] {
            continue;
        }
        if let Some(&(b, _)) = de.get(&(i as u32)) {
            if !usa_b[b] {
                usa_b[b] = true;
                let c = cuerpo(n, t, &ts[b]);
                for r in &c.1 {
                    if let Ref::Fuera(x) = r {
                        usa[*x as usize] = true;
                    }
                }
                for x in &ts[b].ini {
                    usa[*x as usize] = true;
                }
                cuerpos[b] = Some(c);
            }
            continue;
        }
        match n[i] {
            Nodo::Un(_, a) => usa[a as usize] = true,
            Nodo::Bin(_, a, b) => {
                usa[a as usize] = true;
                usa[b as usize] = true;
            }
            Nodo::Sel(c, a, b) => {
                usa[c as usize] = true;
                usa[a as usize] = true;
                usa[b as usize] = true;
            }
            _ => {}
        }
    }
    // el orden: cada bucle, cuando ya están hechos los nodos de antes
    let mut orden = vec![];
    let mut sb = 0;
    for i in 0..n.len() {
        while sb < ts.len() && ts[sb].hasta <= i as u32 {
            if usa_b[sb] {
                orden.push(Paso::Bucle(sb));
            }
            sb += 1;
        }
        if usa[i] && !de.contains_key(&(i as u32)) {
            orden.push(Paso::Nodo(i as u32));
        }
    }
    while sb < ts.len() {
        if usa_b[sb] {
            orden.push(Paso::Bucle(sb));
        }
        sb += 1;
    }
    // clases: enteros pequeños en i32
    let mut cl = vec![Clase::D; n.len()];
    let mut ran: Vec<(f64, f64)> = vec![(f64::NEG_INFINITY, f64::INFINITY); n.len()];
    for p in &orden {
        let Paso::Nodo(i) = p else { continue };
        let i = *i as usize;
        let ent = |a: u32| -> Option<(i64, i64)> {
            if let Clase::E(x, y) = cl[a as usize] {
                return Some((x, y));
            }
            match n[a as usize] {
                Nodo::Cte(c) if c.fract() == 0.0 && c.abs() < 2e9 && t[a as usize] != T::Real => Some((c as i64, c as i64)),
                _ => None,
            }
        };
        let r = |a: u32| ran[a as usize];
        match n[i] {
            Nodo::Entrada(k) => ran[i] = dominio.get(k as usize).copied().unwrap_or(ran[i]),
            Nodo::Cte(c) => ran[i] = (c, c),
            Nodo::Un(o, a) => {
                let (x, y) = r(a);
                match (o, ent(a)) {
                    (Op::Neg, Some((x, y))) if t[i] == T::Ent => cl[i] = clase_e(-y, -x),
                    (Op::Abs, Some((x, y))) if t[i] == T::Ent => cl[i] = clase_e(if x <= 0 && y >= 0 { 0 } else { x.abs().min(y.abs()) }, x.abs().max(y.abs())),
                    (Op::Cvi, None) if x.is_finite() && y.is_finite() => {
                        ran[i] = (x.trunc(), y.trunc());
                        cl[i] = clase_e(x.trunc() as i64, y.trunc() as i64);
                    }
                    _ => {}
                }
            }
            Nodo::Bin(o, a, b) => {
                let ((x, y), (z, w)) = (r(a), r(b));
                let nan = |v: f64, d: f64| if v.is_nan() { d } else { v };
                match o {
                    Op::Add => ran[i] = (nan(x + z, f64::NEG_INFINITY), nan(y + w, f64::INFINITY)),
                    Op::Sub => ran[i] = (nan(x - w, f64::NEG_INFINITY), nan(y - z, f64::INFINITY)),
                    Op::Mul if [x, y, z, w].iter().all(|v| v.is_finite()) => {
                        let p = [x * z, x * w, y * z, y * w];
                        ran[i] = (p.iter().copied().fold(f64::INFINITY, f64::min), p.iter().copied().fold(f64::NEG_INFINITY, f64::max));
                    }
                    _ => {}
                }
                if let (Some((x, y)), Some((z, w))) = (ent(a), ent(b)) {
                    // al menos uno tiene que ser ya entero: si no, sería una constante
                    let bool_ = t[a as usize] == T::Bool || t[b as usize] == T::Bool;
                    let p = [x * z, x * w, y * z, y * w];
                    cl[i] = match o {
                        Op::Add => clase_e(x + z, y + w),
                        Op::Sub => clase_e(x - w, y - z),
                        Op::Mul => clase_e(*p.iter().min().unwrap(), *p.iter().max().unwrap()),
                        Op::Mod if z == w && z > 0 => clase_e((1 - z).max(x.min(0)), (z - 1).min(y.max(0))),
                        Op::And | Op::Or | Op::Xor if bool_ => Clase::E(0, 1),
                        Op::And if x >= 0 || z >= 0 => clase_e(0, if x >= 0 && z >= 0 { y.min(w) } else if x >= 0 { y } else { w }),
                        Op::And | Op::Or | Op::Xor => {
                            if x >= 0 && z >= 0 {
                                clase_e(0, ((y | w) as u64 + 1).next_power_of_two() as i64 - 1)
                            } else {
                                Clase::E(i32::MIN as i64, i32::MAX as i64)
                            }
                        }
                        Op::Shift if z == w && z.abs() < 32 && x >= 0 => {
                            if z >= 0 {
                                clase_e(x << z, y << z)
                            } else {
                                clase_e(x >> -z, y >> -z)
                            }
                        }
                        Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge => Clase::E(0, 1),
                        _ => Clase::D,
                    };
                }
            }
            Nodo::Sel(c, a, b) => {
                let ((x, y), (z, w)) = (r(a), r(b));
                ran[i] = (x.min(z), y.max(w));
                if let (Clase::E(..), Some((x, y)), Some((z, w))) = (cl[c as usize], ent(a), ent(b)) {
                    cl[i] = Clase::E(x.min(z), y.max(w));
                }
            }
        }
        if let Clase::E(x, y) = cl[i] {
            ran[i] = (x as f64, y as f64);
        }
    }

    // a instrucciones, primero con un registro por valor y luego se reparten
    let mut g = Gen { n, t, cl: &cl, ins: vec![], d: HashMap::new(), e: HashMap::new(), v: 0, bucles: vec![] };
    for p in &orden {
        match p {
            Paso::Nodo(i) => g.nodo(*i),
            Paso::Bucle(b) => {
                let c = cuerpos[*b].take().unwrap();
                g.bucle(&ts[*b], c);
            }
        }
    }
    let sal: Vec<u32> = sal.iter().map(|s| g.en_d(*s)).collect();
    reparte(g, sal)
}

/// El cuerpo de un bucle: sus nodos (con referencias locales), a qué se refiere cada uno y qué queda en el estado.
#[allow(clippy::type_complexity)]
fn cuerpo(n: &[Nodo], t: &[T], tr: &Tramo) -> (Vec<Nodo>, Vec<Ref>, Vec<Ref>, Vec<T>) {
    // todo lo que se cita: refs[k] dice qué es; los nodos citan posiciones de `refs`
    let mut refs: Vec<Ref> = vec![];
    let mut tipos: Vec<T> = vec![];
    let mut nodos: Vec<Nodo> = vec![];
    let mut ya: HashMap<u32, u32> = HashMap::new();
    let desde = tr.desde;
    for (j, i) in tr.ini.iter().enumerate() {
        if !ya.contains_key(i) {
            ya.insert(*i, refs.len() as u32);
            refs.push(Ref::Estado(j as u32));
            tipos.push(t[*i as usize]);
        }
    }
    let mut pila: Vec<(u32, bool)> = vec![];
    for &f in &tr.una {
        pila.push((f, false));
        while let Some((i, listo)) = pila.pop() {
            if ya.contains_key(&i) {
                continue;
            }
            let nd = n[i as usize];
            let fuera = i < desde || matches!(nd, Nodo::Cte(_) | Nodo::Entrada(_));
            if fuera {
                ya.insert(i, refs.len() as u32);
                refs.push(Ref::Fuera(i));
                tipos.push(t[i as usize]);
                continue;
            }
            if !listo {
                pila.push((i, true));
                match nd {
                    Nodo::Un(_, a) => pila.push((a, false)),
                    Nodo::Bin(_, a, b) => pila.extend([(b, false), (a, false)]),
                    Nodo::Sel(c, a, b) => pila.extend([(b, false), (a, false), (c, false)]),
                    _ => {}
                }
                continue;
            }
            let r = |a: u32| ya[&a];
            let nn = match nd {
                Nodo::Un(o, a) => Nodo::Un(o, r(a)),
                Nodo::Bin(o, a, b) => Nodo::Bin(o, r(a), r(b)),
                Nodo::Sel(c, a, b) => Nodo::Sel(r(c), r(a), r(b)),
                x => x,
            };
            ya.insert(i, refs.len() as u32);
            refs.push(Ref::Local(nodos.len() as u32));
            tipos.push(t[i as usize]);
            nodos.push(nn);
        }
    }
    let sale = tr.una.iter().map(|f| Ref::Local(ya[f])).collect();
    (nodos, refs, sale, tipos)
}
struct Gen<'a> {
    n: &'a [Nodo],
    t: &'a [T],
    cl: &'a [Clase],
    ins: Vec<I>,
    /// Registro (todavía sin repartir) de cada nodo, en f64 y en i32.
    d: HashMap<u32, R>,
    e: HashMap<u32, R>,
    v: u32,
    bucles: Vec<Bucle>,
}
/// Operandos de una operación con los registros de un tramo de código.
struct Emite<'a> {
    ins: &'a mut Vec<I>,
    v: &'a mut u32,
}
impl Emite<'_> {
    fn nuevo(&mut self) -> R {
        *self.v += 1;
        *self.v - 1
    }
    /// Una operación con dos operandos en f64, cualquiera de ellos quizá constante.
    fn bin(&mut self, o: Op, boo: bool, a: Result<R, f64>, b: Result<R, f64>) -> R {
        let gira = |o: Op| match o {
            Op::Lt => Some(Op::Gt),
            Op::Gt => Some(Op::Lt),
            Op::Le => Some(Op::Ge),
            Op::Ge => Some(Op::Le),
            o if conmuta(o) => Some(o),
            _ => None,
        };
        let con_k = |o: Op, k: f64| matches!(o, Op::Add | Op::Sub | Op::Mul | Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge) || o == Op::Div && k != 0.0;
        if let (Ok(a), Err(k)) = (a, b) {
            if con_k(o, k) {
                let d = self.nuevo();
                self.ins.push(I::BinK(o, d, a, k));
                return d;
            }
        }
        if let (Err(k), Ok(b)) = (a, b) {
            if let Some(o) = gira(o).filter(|o| con_k(*o, k)) {
                let d = self.nuevo();
                self.ins.push(I::BinK(o, d, b, k));
                return d;
            }
        }
        let a = self.reg(a);
        let b = self.reg(b);
        let d = self.nuevo();
        self.ins.push(I::Bin(o, boo, d, a, b));
        d
    }
    fn reg(&mut self, a: Result<R, f64>) -> R {
        match a {
            Ok(r) => r,
            Err(k) => {
                let d = self.nuevo();
                self.ins.push(I::Cte(d, k));
                d
            }
        }
    }
}
impl Gen<'_> {
    fn nuevo(&mut self) -> R {
        self.v += 1;
        self.v - 1
    }
    fn cte(&self, i: u32) -> Option<f64> {
        if let Nodo::Cte(c) = self.n[i as usize] {
            Some(c)
        } else {
            None
        }
    }
    fn en_d(&mut self, i: u32) -> R {
        if let Some(r) = self.d.get(&i) {
            return *r;
        }
        let r = self.nuevo();
        self.ins.push(match (self.cte(i), self.e.get(&i)) {
            (Some(c), _) => I::Cte(r, c),
            (_, Some(e)) => I::AD(r, *e),
            _ => unreachable!("valor sin calcular"),
        });
        self.d.insert(i, r);
        r
    }
    fn en_e(&mut self, i: u32) -> R {
        if let Some(r) = self.e.get(&i) {
            return *r;
        }
        let r = self.nuevo();
        self.ins.push(match (self.cte(i), self.d.get(&i)) {
            (Some(c), _) => I::CteI(r, c as i32),
            (_, Some(d)) => I::AI(r, *d),
            _ => unreachable!("valor sin calcular"),
        });
        self.e.insert(i, r);
        r
    }
    fn valor(&mut self, i: u32) -> Result<R, f64> {
        match self.cte(i) {
            Some(c) => Err(c),
            None => Ok(self.en_d(i)),
        }
    }
    fn nodo(&mut self, i: u32) {
        let entero = matches!(self.cl[i as usize], Clase::E(..));
        let rango = |g: &Self, a: u32| if let Clase::E(x, y) = g.cl[a as usize] { (x, y) } else { (i64::MIN, i64::MAX) };
        match self.n[i as usize] {
            Nodo::Cte(_) => {}
            Nodo::Entrada(k) => {
                let r = self.nuevo();
                self.ins.push(I::Entrada(r, k));
                self.d.insert(i, r);
            }
            Nodo::Un(o, a) if entero => {
                let r = match o {
                    Op::Cvi => {
                        let a = self.en_d(a);
                        let r = self.nuevo();
                        self.ins.push(I::AI(r, a));
                        r
                    }
                    _ => {
                        let a = self.en_e(a);
                        let r = self.nuevo();
                        self.ins.push(if o == Op::Neg { I::NegI(r, a) } else { I::AbsI(r, a) });
                        r
                    }
                };
                self.e.insert(i, r);
            }
            Nodo::Bin(o, a, b) if entero => {
                let (a, b) = if conmuta(o) && self.cte(a).is_some() { (b, a) } else { (a, b) };
                let boo = o == Op::And || o == Op::Or || o == Op::Xor;
                let (x, y) = rango(self, a);
                let ra = self.en_e(a);
                let k = self.cte(b).map(|k| k as i32);
                let ins = |r| -> Option<I> {
                    let k = k?;
                    Some(match o {
                        Op::Mod if k & (k - 1) == 0 && x >= 0 => I::BinIK(Op::And, r, ra, k - 1),
                        Op::Mod if x >= 0 && y < 1 << 24 => I::ModK(r, ra, k),
                        Op::Add | Op::Sub | Op::Mul | Op::And | Op::Or | Op::Xor | Op::Shift | Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge => I::BinIK(o, r, ra, k),
                        _ => return None,
                    })
                };
                let _ = boo;
                let r = self.v;
                if let Some(x) = ins(r) {
                    self.v += 1;
                    self.ins.push(x);
                    self.e.insert(i, r);
                } else {
                    let rb = self.en_e(b);
                    let r = self.nuevo();
                    self.ins.push(I::BinI(o, false, r, ra, rb));
                    self.e.insert(i, r);
                }
            }
            Nodo::Sel(c, a, b) if entero => {
                let (c, a, b) = (self.en_e(c), self.en_e(a), self.en_e(b));
                let r = self.nuevo();
                self.ins.push(I::SelI(r, c, a, b));
                self.e.insert(i, r);
            }
            Nodo::Un(o, a) => {
                let boo = self.es_bool(a);
                let a = self.en_d(a);
                let r = self.nuevo();
                self.ins.push(I::Un(o, boo, r, a));
                self.d.insert(i, r);
            }
            Nodo::Bin(o, a, b) => {
                let boo = self.es_bool(a) == T::Bool || self.es_bool(b) == T::Bool;
                let (a, b) = (self.valor(a), self.valor(b));
                let r = Emite { ins: &mut self.ins, v: &mut self.v }.bin(o, boo, a, b);
                self.d.insert(i, r);
            }
            Nodo::Sel(c, a, b) => {
                let (c, a, b) = (self.en_d(c), self.en_d(a), self.en_d(b));
                let r = self.nuevo();
                self.ins.push(I::Sel(r, c, a, b));
                self.d.insert(i, r);
            }
        }
    }
    fn es_bool(&self, i: u32) -> T {
        self.t[i as usize]
    }
    fn bucle(&mut self, tr: &Tramo, (nodos, refs, sale, tipos): (Vec<Nodo>, Vec<Ref>, Vec<Ref>, Vec<T>)) {
        // la pila no repite valores (lo mira `tramos`): cada posición es un estado
        let ne = tr.ini.len() as u32;
        let entra: Vec<R> = tr.ini.iter().map(|i| self.en_d(*i)).collect();
        let mut fuera = vec![];
        let mut reg: Vec<Result<R, f64>> = vec![];
        for r in &refs {
            reg.push(match r {
                Ref::Estado(j) => Ok(*j),
                Ref::Fuera(i) => match self.valor(*i) {
                    Ok(r) => {
                        fuera.push(r);
                        Ok(ne + fuera.len() as u32 - 1)
                    }
                    k => k,
                },
                Ref::Local(_) => Ok(u32::MAX),
            });
        }
        let mut ins = vec![];
        let fijos = ne + fuera.len() as u32;
        let mut v = fijos;
        let mut usos = vec![0u32; refs.len()];
        let mut e = Emite { ins: &mut ins, v: &mut v };
        for (k, r) in refs.iter().enumerate() {
            let Ref::Local(l) = r else { continue };
            let t = |a: u32| tipos[a as usize];
            let mut us = |a: u32| usos[a as usize] += 1;
            reg[k] = Ok(match nodos[*l as usize] {
                Nodo::Un(o, a) => {
                    us(a);
                    let x = e.reg(reg[a as usize]);
                    let d = e.nuevo();
                    e.ins.push(I::Un(o, t(a), d, x));
                    d
                }
                Nodo::Bin(o, a, b) => {
                    us(a);
                    us(b);
                    e.bin(o, t(a) == T::Bool || t(b) == T::Bool, reg[a as usize], reg[b as usize])
                }
                Nodo::Sel(c, a, b) => {
                    us(c);
                    us(a);
                    us(b);
                    let (c, a, b) = (e.reg(reg[c as usize]), e.reg(reg[a as usize]), e.reg(reg[b as usize]));
                    let d = e.nuevo();
                    e.ins.push(I::Sel(d, c, a, b));
                    d
                }
                _ => unreachable!(),
            });
        }
        let mut sal = vec![];
        let mut cuentas = vec![];
        for (j, s) in sale.iter().enumerate() {
            let Ref::Local(k) = *s else { unreachable!() };
            // lo nuevo de un estado puede ser lo viejo de otro: se copia aparte
            let x = match reg[k as usize] {
                Ok(x) if x < ne && x != j as u32 => {
                    let d = e.nuevo();
                    e.ins.push(I::Copia(d, x));
                    d
                }
                x => e.reg(x),
            };
            if x != j as u32 {
                sal.push((j as u32, x));
            }
            // ¿una cuenta? e + k, o «si c, e + k; si no, e», y nada más usa `e`
            let nodo = |a: u32| if let Ref::Local(l) = refs[a as usize] { Some(nodos[l as usize]) } else { None };
            let yo = refs.iter().position(|r| *r == Ref::Estado(j as u32)).unwrap() as u32;
            let suma = |a: u32| match nodo(a) {
                Some(Nodo::Bin(Op::Add, x, y)) => {
                    let k = if x == yo { y } else { x };
                    (x == yo || y == yo) && usos[a as usize] <= 1 && matches!(refs[k as usize], Ref::Fuera(i) if matches!(self.n[i as usize], Nodo::Cte(_)))
                }
                _ => false,
            };
            let es = match nodo(k) {
                Some(Nodo::Sel(_, a, b)) => (a == yo && suma(b) || b == yo && suma(a)) && usos[yo as usize] == 2 && usos[k as usize] == 0,
                _ => suma(k) && usos[yo as usize] == 1 && usos[k as usize] == 0,
            };
            let otros = sale.iter().filter(|s| **s == Ref::Local(yo) || **s == Ref::Local(k)).count();
            cuentas.push(es && otros == 1);
        }
        let nv = v;
        let regs = locales(&mut ins, &mut sal, fijos, nv);
        let acaba: Vec<R> = tr.fin.iter().map(|_| self.nuevo()).collect();
        self.ins.push(I::Bucle(self.bucles.len() as u32));
        for (f, r) in tr.fin.iter().zip(&acaba) {
            self.d.insert(*f, *r);
        }
        self.bucles.push(Bucle { veces: tr.veces, entra, acaba, fuera, cuerpo: ins, sale: sal, regs, cuentas });
    }
}

/// Reparte los registros de trabajo de un cuerpo. Los `fijos` primeros no se tocan.
fn locales(ins: &mut [I], sale: &mut [(R, R)], fijos: u32, v: u32) -> usize {
    let mut ult = vec![0usize; v as usize];
    for (p, i) in ins.iter().enumerate() {
        lee(i, &mut |r| ult[r as usize] = p);
    }
    for (_, x) in sale.iter() {
        ult[*x as usize] = usize::MAX;
    }
    let mut reg: Vec<R> = (0..v).collect();
    let mut rs = Regs { libres: vec![], n: fijos };
    for (p, i) in ins.iter_mut().enumerate() {
        uno(i, p, &mut reg, &mut rs, &ult, fijos);
    }
    for (_, x) in sale.iter_mut() {
        *x = reg[*x as usize];
    }
    rs.n as usize
}
/// Los registros de una instrucción: primero se pide el destino y luego se sueltan los que nadie más lee.
fn uno(i: &mut I, p: usize, reg: &mut [R], rs: &mut Regs, ult: &[usize], fijos: u32) {
    let mut leidos = [u32::MAX; 3];
    let mut k = 0;
    let mut nuevo = (0, 0);
    let r2 = &*reg;
    cambia(
        i,
        &mut |r| {
            if !leidos.contains(&r) {
                leidos[k] = r;
                k += 1;
            }
            r2[r as usize]
        },
        &mut |d| {
            nuevo = (d, rs.pide());
            nuevo.1
        },
    );
    reg[nuevo.0 as usize] = nuevo.1;
    for l in &leidos[..k] {
        if *l >= fijos && ult[*l as usize] == p {
            rs.libres.push(reg[*l as usize]);
        }
    }
    if ult[nuevo.0 as usize] == 0 {
        // nadie lo usa
        rs.libres.push(nuevo.1);
    }
}

fn lee(i: &I, f: &mut impl FnMut(R)) {
    match *i {
        I::Cte(..) | I::CteI(..) | I::Entrada(..) | I::Bucle(_) => {}
        I::Un(_, _, _, a) | I::BinK(_, _, a, _) | I::BinIK(_, _, a, _) | I::NegI(_, a) | I::AbsI(_, a) | I::ModK(_, a, _) | I::AI(_, a) | I::AD(_, a) | I::Copia(_, a) => f(a),
        I::Bin(_, _, _, a, b) | I::BinI(_, _, _, a, b) | I::Ronda { a, b, .. } => {
            f(a);
            f(b);
        }
        I::Sel(_, c, a, b) | I::SelI(_, c, a, b) => {
            f(c);
            f(a);
            f(b);
        }
    }
}
fn cambia(i: &mut I, f: &mut impl FnMut(R) -> R, destino: &mut impl FnMut(R) -> R) {
    match i {
        I::Cte(d, _) | I::CteI(d, _) | I::Entrada(d, _) => *d = destino(*d),
        I::Bucle(_) => {}
        I::Un(_, _, d, a) | I::BinK(_, d, a, _) | I::BinIK(_, d, a, _) | I::NegI(d, a) | I::AbsI(d, a) | I::ModK(d, a, _) | I::AI(d, a) | I::AD(d, a) | I::Copia(d, a) => {
            *a = f(*a);
            *d = destino(*d);
        }
        I::Bin(_, _, d, a, b) | I::BinI(_, _, d, a, b) | I::Ronda { d, a, b, .. } => {
            *a = f(*a);
            *b = f(*b);
            *d = destino(*d);
        }
        I::Sel(d, c, a, b) | I::SelI(d, c, a, b) => {
            *c = f(*c);
            *a = f(*a);
            *b = f(*b);
            *d = destino(*d);
        }
    }
}

const CUADRADO: u8 = 1;
const CON_XOR: u8 = 2;
const MASCARA: u8 = 4;
/// Junta las cuatro operaciones de `Ronda` donde estén seguidas y nadie más use lo de en medio.
fn rondas(ins: Vec<I>, v: u32, sal: &[R]) -> Vec<I> {
    let mut usos = vec![0u32; v as usize];
    for i in &ins {
        lee(i, &mut |r| usos[r as usize] += 1);
    }
    for s in sal {
        usos[*s as usize] += 1;
    }
    let mut o = Vec::with_capacity(ins.len());
    let mut i = 0;
    while i < ins.len() {
        if let [p, I::BinIK(Op::Add, d1, a1, c), I::BinI(op @ (Op::Add | Op::Xor), _, d2, x, y), f, ..] = ins[i..] {
            let p = match p {
                I::BinI(Op::Mul, _, d, a, b) if a == b => Some((d, a, 0, CUADRADO)),
                I::BinIK(Op::Mul, d, a, k) => Some((d, a, k, 0)),
                _ => None,
            };
            let f = match f {
                I::ModK(d, a, m) => Some((d, a, m, 0)),
                I::BinIK(Op::And, d, a, m) => Some((d, a, m, MASCARA)),
                _ => None,
            };
            if let (Some((d0, a, k, f0)), Some((d, a3, m, f1))) = (p, f) {
                let b = if x == d1 { y } else { x };
                if a1 == d0 && (x == d1 || y == d1) && b != d1 && b != d0 && a3 == d2 && [d0, d1, d2].iter().all(|r| usos[*r as usize] == 1) {
                    o.push(I::Ronda { d, a, b, k, c, m, forma: f0 | f1 | if op == Op::Xor { CON_XOR } else { 0 } });
                    i += 4;
                    continue;
                }
            }
        }
        o.push(ins[i]);
        i += 1;
    }
    o
}

/// De un registro por valor a los menos posibles. El destino nunca es uno de los operandos.
fn reparte(g: Gen, sal: Vec<R>) -> Codigo {
    let Gen { ins, mut bucles, v, .. } = g;
    let mut ins = rondas(ins, v, &sal);
    let mut ult = vec![0usize; v as usize];
    for (p, i) in ins.iter().enumerate() {
        lee(i, &mut |r| ult[r as usize] = p);
        if let I::Bucle(b) = i {
            let b = &bucles[*b as usize];
            for r in b.entra.iter().chain(&b.fuera) {
                ult[*r as usize] = p;
            }
        }
    }
    for s in &sal {
        ult[*s as usize] = usize::MAX;
    }
    let mut reg = vec![u32::MAX; v as usize];
    let mut rs = Regs::default();
    for p in 0..ins.len() {
        if let I::Bucle(b) = ins[p] {
            let b = &mut bucles[b as usize];
            let nuevos = b.acaba.clone();
            for r in &mut b.acaba {
                let n = rs.pide();
                reg[*r as usize] = n;
                *r = n;
            }
            let mut leidos = vec![];
            for r in b.entra.iter_mut().chain(&mut b.fuera) {
                if !leidos.contains(r) {
                    leidos.push(*r);
                }
                *r = reg[*r as usize];
            }
            for l in leidos {
                if ult[l as usize] == p {
                    rs.libres.push(reg[l as usize]);
                }
            }
            for l in nuevos {
                if ult[l as usize] == 0 {
                    rs.libres.push(reg[l as usize]);
                }
            }
        } else {
            uno(&mut ins[p], p, &mut reg, &mut rs, &ult, 0);
        }
    }
    let sal = sal.iter().map(|s| reg[*s as usize]).collect();
    let regs = (rs.n as usize).max(1);
    // que los registros quepan en la caché de datos
    let mas = bucles.iter().map(|b| b.regs).max().unwrap_or(0).max(regs);
    let lote = (40 * 1024 / (8 * mas)).clamp(16, 512) & !15;
    if std::env::var_os("FOLIUM_VM").is_some() {
        eprintln!("vm: {} instrucciones, {} bucles {:?}, {} registros, lotes de {}", ins.len(), bucles.len(), bucles.iter().map(|b| (b.veces, b.cuerpo.len(), b.sale.len())).collect::<Vec<_>>(), regs, lote);
        for b in bucles.iter().take(2) {
            eprintln!("{b:?}");
        }
    }
    Codigo { ins, bucles, sal, regs, lote }
}

// ---- ejecución ----

/// Seno y coseno de un ángulo en grados, sin saltos: sirve para muchos a la vez. Exactos en los múltiplos de 90.
#[inline(always)]
pub fn seno_grados(a: f64, coseno: bool) -> f64 {
    let k = suelo(a * (1.0 / 90.0) + 0.5);
    let r = (a - k * 90.0) * (std::f64::consts::PI / 180.0);
    let z = r * r;
    let s = r
        + r * z
            * (-1.66666666666666324348e-01
                + z * (8.33333333332248946124e-03
                    + z * (-1.98412698298579493134e-04 + z * (2.75573137070700676789e-06 + z * (-2.50507602534068634195e-08 + z * 1.58969099521155010221e-10)))));
    let c = 1.0 - 0.5 * z
        + z * z
            * (4.16666666666666019037e-02
                + z * (-1.38888888888741095749e-03
                    + z * (2.48015872894767294178e-05 + z * (-2.75573143513906633035e-07 + z * (2.08757232129817482790e-09 + z * -1.13596475577881948265e-11)))));
    let k = if coseno { k + 1.0 } else { k };
    let q = k - 4.0 * suelo(k * 0.25);
    let v = if q == 1.0 || q == 3.0 { c } else { s };
    if q >= 2.0 {
        0.0 - v
    } else {
        v
    }
}
/// `floor` sin llamadas, para números de menos de 2^51 (los mayores ya son enteros).
#[inline(always)]
fn suelo(x: f64) -> f64 {
    const G: f64 = 6755399441055744.0;
    let r = (x + G) - G;
    let r = if r > x { r - 1.0 } else { r };
    if x.abs() < 2251799813685248.0 {
        r
    } else {
        x
    }
}

impl Codigo {
    /// Calcula `n` puntos (hasta `lote`). `x[k]` son los valores de la entrada `k`, y las salidas van seguidas, `n` de cada una.
    pub fn eval(&self, x: &[&[f64]], n: usize, o: &mut [f64], mem: &mut Memoria) {
        let Memoria { r: mem, b: mb } = mem;
        let l = self.lote;
        assert!(n <= l && x.iter().all(|x| x.len() >= n) && o.len() >= n * self.sal.len());
        if mem.len() < self.regs * l {
            mem.resize(self.regs * l, 0.0);
        }
        #[cfg(target_arch = "x86_64")]
        {
            if std::is_x86_feature_detected!("avx2") {
                unsafe { self.corre_avx2(x, n, mem, mb) };
            } else {
                self.corre(x, n, mem, mb);
            }
        }
        #[cfg(not(target_arch = "x86_64"))]
        self.corre(x, n, mem, mb);
        for (s, o) in self.sal.iter().zip(o.chunks_exact_mut(n)) {
            let p = *s as usize * l;
            o.copy_from_slice(&mem[p..p + n]);
        }
    }
    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn corre_avx2(&self, x: &[&[f64]], n: usize, mem: &mut [f64], mb: &mut MemBucle) {
        self.tira(x, n, mem, mb);
    }
    fn corre(&self, x: &[&[f64]], n: usize, mem: &mut [f64], mb: &mut MemBucle) {
        self.tira(x, n, mem, mb);
    }
    #[inline(always)]
    fn tira(&self, x: &[&[f64]], n: usize, mem: &mut [f64], mb: &mut MemBucle) {
        for i in &self.ins {
            if let I::Bucle(b) = i {
                self.bucles[*b as usize].corre(x, n, self.lote, mem, mb);
            } else {
                una(i, x, n, self.lote, mem);
            }
        }
    }
}

/// La memoria de trabajo, que se reaprovecha de una llamada a otra.
#[derive(Default)]
pub struct Memoria {
    r: Vec<f64>,
    b: MemBucle,
}
#[derive(Default)]
struct MemBucle {
    m: Vec<f64>,
    foto: Vec<f64>,
    /// Qué punto es cada uno de los que siguen, y cuántas vueltas le quedan.
    quien: Vec<u32>,
    falta: Vec<u32>,
    quieto: Vec<u64>,
}

impl Bucle {
    /// Los puntos que ya no cambian se apartan. Y si un punto vuelve justo a un estado en el que ya estuvo, lo que queda es repetir ese
    /// ciclo: se dan de golpe todas las vueltas enteras que quepan.
    #[inline(always)]
    fn corre(&self, x: &[&[f64]], n: usize, l: usize, mem: &mut [f64], mb: &mut MemBucle) {
        let ne = self.entra.len();
        let nf = ne + self.fuera.len();
        let MemBucle { m, foto, quien, falta, quieto } = mb;
        if m.len() < self.regs * l {
            m.resize(self.regs * l, 0.0);
        }
        if foto.len() < ne * l {
            foto.resize(ne * l, 0.0);
        }
        for (d, s) in self.entra.iter().chain(&self.fuera).enumerate() {
            let s = *s as usize * l;
            m[d * l..d * l + n].copy_from_slice(&mem[s..s + n]);
        }
        quien.clear();
        quien.extend(0..n as u32);
        falta.clear();
        falta.resize(n, self.veces);
        quieto.clear();
        quieto.resize(n, 0);
        let mut a = n;
        let mut t = 0u64;
        let mut tf = 0u64;
        for e in 0..ne {
            foto[e * l..e * l + n].copy_from_slice(&m[e * l..e * l + n]);
        }
        while a > 0 {
            let p = falta[..a].iter().copied().min().unwrap().min(if t < 8 { 2 } else { 8 });
            for v in 0..p {
                for i in &self.cuerpo {
                    una(i, x, a, l, m);
                }
                if v + 1 == p {
                    let q = &mut quieto[..a];
                    q.fill(0);
                    for (e, r) in &self.sale {
                        let (d, s) = dos(m, l, *e, *r, a);
                        for ((d, s), q) in d.iter_mut().zip(s).zip(q.iter_mut()) {
                            *q |= d.to_bits() ^ s.to_bits();
                            *d = *s;
                        }
                    }
                } else {
                    for (e, r) in &self.sale {
                        let (d, s) = dos(m, l, *e, *r, a);
                        d.copy_from_slice(s);
                    }
                }
            }
            t += p as u64;
            for (f, q) in falta[..a].iter_mut().zip(&quieto[..a]) {
                *f = if *q == 0 { 0 } else { *f - p };
            }
            // ¿estuvo ya aquí?
            let d = (t - tf) as u32;
            let q = &mut quieto[..a];
            q.fill(0);
            for e in 0..ne {
                if !self.cuentas[e] {
                    for ((q, x), y) in q.iter_mut().zip(&m[e * l..e * l + a]).zip(&foto[e * l..e * l + a]) {
                        *q |= x.to_bits() ^ y.to_bits();
                    }
                }
            }
            for i in 0..a {
                if quieto[i] != 0 || falta[i] < d {
                    continue;
                }
                let k = (falta[i] / d) as f64;
                let entera = |v: f64| v.fract() == 0.0 && v.abs() < 1e15;
                let vale = (0..ne).all(|e| {
                    let (x, y) = (m[e * l + i], foto[e * l + i]);
                    !self.cuentas[e] || entera(x) && entera(y) && entera(x + k * (x - y))
                });
                if vale {
                    for e in 0..ne {
                        if self.cuentas[e] {
                            let x = m[e * l + i];
                            m[e * l + i] = x + k * (x - foto[e * l + i]);
                            // esta cuenta ya no va con la foto: hasta la siguiente no se compara
                            foto[e * l + i] = f64::NAN;
                        }
                    }
                    falta[i] %= d;
                }
            }
            // los acabados dejan su sitio al último
            let mut i = 0;
            while i < a {
                if falta[i] > 0 {
                    i += 1;
                    continue;
                }
                let o = quien[i] as usize;
                for (e, s) in self.acaba.iter().enumerate() {
                    mem[*s as usize * l + o] = m[e * l + i];
                }
                a -= 1;
                quien[i] = quien[a];
                falta[i] = falta[a];
                for e in 0..nf {
                    m[e * l + i] = m[e * l + a];
                }
                for e in 0..ne {
                    foto[e * l + i] = foto[e * l + a];
                }
            }
            if t >= 2 * tf.max(1) {
                tf = t;
                for e in 0..ne {
                    foto[e * l..e * l + a].copy_from_slice(&m[e * l..e * l + a]);
                }
            }
        }
    }
}

/// Un registro para escribir y otro distinto para leer.
#[inline(always)]
fn dos(m: &mut [f64], l: usize, d: R, a: R, n: usize) -> (&mut [f64], &[f64]) {
    let (d, a) = (d as usize * l, a as usize * l);
    assert!(d != a && d + n <= m.len() && a + n <= m.len() && n <= l);
    // SAFETY: son trozos de `n <= l` que empiezan en múltiplos distintos de `l`, dentro de `m`: no se pisan
    unsafe { (std::slice::from_raw_parts_mut(m.as_mut_ptr().add(d), n), std::slice::from_raw_parts(m.as_ptr().add(a), n)) }
}
#[inline(always)]
fn tres(m: &mut [f64], l: usize, d: R, a: R, b: R, n: usize) -> (&mut [f64], &[f64], &[f64]) {
    let (d, a, b) = (d as usize * l, a as usize * l, b as usize * l);
    assert!(d != a && d != b && d + n <= m.len() && a + n <= m.len() && b + n <= m.len() && n <= l);
    // SAFETY: como en `dos`
    unsafe {
        let p = m.as_ptr();
        (std::slice::from_raw_parts_mut(m.as_mut_ptr().add(d), n), std::slice::from_raw_parts(p.add(a), n), std::slice::from_raw_parts(p.add(b), n))
    }
}
/// Los mismos registros, vistos como enteros de 32 bits.
#[inline(always)]
fn ent(a: &[f64]) -> &[i32] {
    // SAFETY: `f64` está mejor alineado que `i32`, y cualquier patrón de bits vale
    unsafe { std::slice::from_raw_parts(a.as_ptr() as *const i32, a.len()) }
}
#[inline(always)]
fn ent_mut(a: &mut [f64]) -> &mut [i32] {
    // SAFETY: como en `ent`
    unsafe { std::slice::from_raw_parts_mut(a.as_mut_ptr() as *mut i32, a.len()) }
}

#[inline(always)]
fn una(i: &I, x: &[&[f64]], n: usize, l: usize, m: &mut [f64]) {
    #[inline(always)]
    fn u(d: &mut [f64], a: &[f64], f: impl Fn(f64) -> f64) {
        for (d, a) in d.iter_mut().zip(a) {
            *d = f(*a);
        }
    }
    #[inline(always)]
    fn b(d: &mut [f64], a: &[f64], b: &[f64], f: impl Fn(f64, f64) -> f64) {
        for ((d, a), b) in d.iter_mut().zip(a).zip(b) {
            *d = f(*a, *b);
        }
    }
    #[inline(always)]
    fn ui(d: &mut [f64], a: &[f64], f: impl Fn(i32) -> i32) {
        for (d, a) in ent_mut(d).iter_mut().zip(ent(a)) {
            *d = f(*a);
        }
    }
    #[inline(always)]
    fn bi(d: &mut [f64], a: &[f64], b: &[f64], f: impl Fn(i32, i32) -> i32) {
        for ((d, a), b) in ent_mut(d).iter_mut().zip(ent(a)).zip(ent(b)) {
            *d = f(*a, *b);
        }
    }
    #[inline(always)]
    fn l01(x: bool) -> f64 {
        if x {
            1.0
        } else {
            0.0
        }
    }
    match *i {
        I::Cte(d, k) => m[d as usize * l..d as usize * l + n].fill(k),
        I::CteI(d, k) => ent_mut(&mut m[d as usize * l..d as usize * l + n]).fill(k),
        I::Entrada(d, k) => {
            let d = &mut m[d as usize * l..d as usize * l + n];
            match x.get(k as usize) {
                Some(x) => d.copy_from_slice(&x[..n]),
                None => d.fill(0.0),
            }
        }
        I::Un(o, t, d, a) => {
            let (d, a) = dos(m, l, d, a, n);
            match o {
                Op::Neg => u(d, a, |a| -a),
                Op::Abs => u(d, a, |a| a.abs()),
                Op::Cvr => d.copy_from_slice(a),
                Op::Sin => u(d, a, |a| seno_grados(a, false)),
                Op::Cos => u(d, a, |a| seno_grados(a, true)),
                Op::Floor => u(d, a, suelo),
                Op::Ceil => u(d, a, |a| -suelo(-a)),
                Op::Round => u(d, a, |a| suelo(a + 0.5)),
                Op::Cvi | Op::Trunc => u(d, a, |a| if a < 0.0 { -suelo(-a) } else { suelo(a) }),
                Op::Sqrt => u(d, a, |a| if a > 0.0 { a.sqrt() } else { 0.0 }),
                o => u(d, a, |a| crate::ps::un(o, a, t)),
            }
        }
        I::Bin(o, boo, d, a, c) => {
            let (d, a, c) = tres(m, l, d, a, c, n);
            let t = if boo { T::Bool } else { T::Real };
            match o {
                Op::Add => b(d, a, c, |a, b| a + b),
                Op::Sub => b(d, a, c, |a, b| a - b),
                Op::Mul => b(d, a, c, |a, b| a * b),
                Op::Div => b(d, a, c, |a, b| if b == 0.0 { 0.0 } else { a / b }),
                Op::Eq => b(d, a, c, |a, b| l01(a == b)),
                Op::Ne => b(d, a, c, |a, b| l01(a != b)),
                Op::Lt => b(d, a, c, |a, b| l01(a < b)),
                Op::Le => b(d, a, c, |a, b| l01(a <= b)),
                Op::Gt => b(d, a, c, |a, b| l01(a > b)),
                Op::Ge => b(d, a, c, |a, b| l01(a >= b)),
                Op::And if boo => b(d, a, c, |a, b| a * b),
                Op::Or if boo => b(d, a, c, |a, b| l01(a + b != 0.0)),
                o => b(d, a, c, |a, b| crate::ps::bin(o, a, b, t, t)),
            }
        }
        I::BinK(o, d, a, k) => {
            let (d, a) = dos(m, l, d, a, n);
            match o {
                Op::Add => u(d, a, |a| a + k),
                Op::Sub => u(d, a, |a| a - k),
                Op::Mul => u(d, a, |a| a * k),
                Op::Div => u(d, a, |a| a / k),
                Op::Eq => u(d, a, |a| l01(a == k)),
                Op::Ne => u(d, a, |a| l01(a != k)),
                Op::Lt => u(d, a, |a| l01(a < k)),
                Op::Le => u(d, a, |a| l01(a <= k)),
                Op::Gt => u(d, a, |a| l01(a > k)),
                Op::Ge => u(d, a, |a| l01(a >= k)),
                _ => unreachable!(),
            }
        }
        I::NegI(d, a) => {
            let (d, a) = dos(m, l, d, a, n);
            ui(d, a, |a| a.wrapping_neg());
        }
        I::AbsI(d, a) => {
            let (d, a) = dos(m, l, d, a, n);
            ui(d, a, |a| a.wrapping_abs());
        }
        I::BinI(o, _, d, a, c) => {
            let (d, a, c) = tres(m, l, d, a, c, n);
            match o {
                Op::Add => bi(d, a, c, |a, b| a.wrapping_add(b)),
                Op::Sub => bi(d, a, c, |a, b| a.wrapping_sub(b)),
                Op::Mul => bi(d, a, c, |a, b| a.wrapping_mul(b)),
                Op::And => bi(d, a, c, |a, b| a & b),
                Op::Or => bi(d, a, c, |a, b| a | b),
                Op::Xor => bi(d, a, c, |a, b| a ^ b),
                Op::Eq => bi(d, a, c, |a, b| (a == b) as i32),
                Op::Ne => bi(d, a, c, |a, b| (a != b) as i32),
                Op::Lt => bi(d, a, c, |a, b| (a < b) as i32),
                Op::Le => bi(d, a, c, |a, b| (a <= b) as i32),
                Op::Gt => bi(d, a, c, |a, b| (a > b) as i32),
                Op::Ge => bi(d, a, c, |a, b| (a >= b) as i32),
                Op::Mod => bi(d, a, c, |a, b| if b == 0 { 0 } else { a.wrapping_rem(b) }),
                Op::Shift => bi(d, a, c, desplaza),
                _ => unreachable!(),
            }
        }
        I::BinIK(o, d, a, k) => {
            let (d, a) = dos(m, l, d, a, n);
            match o {
                Op::Add => ui(d, a, |a| a.wrapping_add(k)),
                Op::Sub => ui(d, a, |a| a.wrapping_sub(k)),
                Op::Mul => ui(d, a, |a| a.wrapping_mul(k)),
                Op::And => ui(d, a, |a| a & k),
                Op::Or => ui(d, a, |a| a | k),
                Op::Xor => ui(d, a, |a| a ^ k),
                Op::Eq => ui(d, a, |a| (a == k) as i32),
                Op::Ne => ui(d, a, |a| (a != k) as i32),
                Op::Lt => ui(d, a, |a| (a < k) as i32),
                Op::Le => ui(d, a, |a| (a <= k) as i32),
                Op::Gt => ui(d, a, |a| (a > k) as i32),
                Op::Ge => ui(d, a, |a| (a >= k) as i32),
                Op::Shift => ui(d, a, |a| desplaza(a, k)),
                _ => unreachable!(),
            }
        }
        I::ModK(d, a, k) => {
            let (d, a) = dos(m, l, d, a, n);
            let inv = 1.0 / k as f32;
            ui(d, a, |a| resto(a, k, inv));
        }
        I::Ronda { d, a, b: c, k, c: s, m: r, forma } => {
            let (d, a, c) = tres(m, l, d, a, c, n);
            let inv = 1.0 / r as f32;
            macro_rules! hace {
                ($p:expr, $j:expr, $f:expr) => {
                    bi(d, a, c, |a, b| $f($j($p(a).wrapping_add(s), b)))
                };
            }
            macro_rules! elige {
                ($p:expr) => {
                    match forma & (CON_XOR | MASCARA) {
                        0 => hace!($p, |x: i32, y| x.wrapping_add(y), |x| resto(x, r, inv)),
                        CON_XOR => hace!($p, |x: i32, y| x ^ y, |x| resto(x, r, inv)),
                        MASCARA => hace!($p, |x: i32, y| x.wrapping_add(y), |x: i32| x & r),
                        _ => hace!($p, |x: i32, y| x ^ y, |x: i32| x & r),
                    }
                };
            }
            if forma & CUADRADO != 0 {
                elige!(|a: i32| a.wrapping_mul(a))
            } else {
                elige!(|a: i32| a.wrapping_mul(k))
            }
        }
        I::Sel(d, c, a, b) => {
            let (p, a, b) = {
                let c = dos(m, l, d, c, n).1.as_ptr();
                let t = tres(m, l, d, a, b, n);
                // SAFETY: `c` tampoco se pisa con `d` (lo mira `dos`)
                (unsafe { std::slice::from_raw_parts(c, n) }, t.1.as_ptr(), t.2.as_ptr())
            };
            // SAFETY: como arriba
            let (a, b, d) = unsafe { (std::slice::from_raw_parts(a, n), std::slice::from_raw_parts(b, n), std::slice::from_raw_parts_mut(m.as_mut_ptr().add(d as usize * l), n)) };
            for (((d, c), a), b) in d.iter_mut().zip(p).zip(a).zip(b) {
                *d = if *c != 0.0 { *a } else { *b };
            }
        }
        I::SelI(d, c, a, b) => {
            for k in 0..n {
                let g = |r: R| ent(&m[r as usize * l..r as usize * l + n])[k];
                let v = if g(c) != 0 { g(a) } else { g(b) };
                ent_mut(&mut m[d as usize * l..d as usize * l + n])[k] = v;
            }
        }
        I::AI(d, a) => {
            let (d, a) = dos(m, l, d, a, n);
            for (d, a) in ent_mut(d).iter_mut().zip(a) {
                *d = *a as i32;
            }
        }
        I::AD(d, a) => {
            let (d, a) = dos(m, l, d, a, n);
            for (d, a) in d.iter_mut().zip(ent(a)) {
                *d = *a as f64;
            }
        }
        I::Copia(d, a) => {
            let (d, a) = dos(m, l, d, a, n);
            d.copy_from_slice(a);
        }
        I::Bucle(_) => unreachable!(),
    }
}
/// `a % k`, con `0 <= a < 2^24` y `inv = 1/k`.
#[inline(always)]
fn resto(a: i32, k: i32, inv: f32) -> i32 {
    // hasta 2^24 los f32 son exactos, y el cociente sale bien o con uno de más o de menos
    // SAFETY: con esos números el cociente cabe
    let q = unsafe { (a as f32 * inv).to_int_unchecked::<i32>() };
    let r = a.wrapping_sub(q.wrapping_mul(k));
    let r = if r < 0 { r.wrapping_add(k) } else { r };
    if r >= k {
        r.wrapping_sub(k)
    } else {
        r
    }
}
#[inline(always)]
fn desplaza(a: i32, s: i32) -> i32 {
    if s >= 32 || s <= -32 {
        0
    } else if s >= 0 {
        a << s
    } else {
        ((a as u32) >> -s) as i32
    }
}
