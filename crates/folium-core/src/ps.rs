//! La calculadora PostScript de las funciones de tipo 4.
//!
//! El programa se pasa a una lista de operaciones sin pila (cada valor, en su registro), que se evalúa de una vez para muchos puntos:
//! así una función con cientos de miles de operaciones no cuesta una interpretación por píxel.
use crate::obj::{Lexer, Tok};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Op {
    Abs, Add, Atan, Ceil, Cos, Cvi, Cvr, Div, Exp, Floor, Idiv, Ln, Log, Mod, Mul, Neg, Round, Sin, Sqrt, Sub, Trunc,
    And, Shift, Eq, Ge, Gt, Le, Lt, Ne, Not, Or, Xor,
}
#[derive(Debug, Clone, Copy)]
enum Pila {
    Copy, Dup, Exch, Index, Pop, Roll,
}
#[derive(Debug, Clone)]
enum Ins {
    Num(f64, bool),
    Bool(bool),
    Op(Op),
    Pila(Pila),
    If(Vec<Ins>),
    IfElse(Vec<Ins>, Vec<Ins>),
}

/// El tipo de un valor: hace falta para `and`, `not` o `idiv`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum T {
    Ent,
    Real,
    Bool,
}

/// Un nodo del grafo: lo que vale cada registro.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Nodo {
    Entrada(u32),
    Cte(f64),
    Un(Op, u32),
    Bin(Op, u32, u32),
    /// condición, si, no
    Sel(u32, u32, u32),
}

#[derive(Debug)]
pub struct Prog {
    ins: Vec<Ins>,
    /// Sin pila: nodos en orden y cuáles son las salidas. Falta si el programa mueve la pila según los datos.
    pub plano: Option<Plano>,
    ns: usize,
}
#[derive(Debug)]
pub struct Plano {
    pub nodos: Vec<Nodo>,
    pub tipos: Vec<T>,
    pub sal: Vec<u32>,
}

const PILA: usize = 256;

impl Prog {
    pub fn new(b: &[u8], ne: usize, ns: usize) -> Option<Prog> {
        let mut lx = Lexer::new(b, 0);
        while !matches!(lx.next(), Tok::BraceOpen) {
            lx.skip_ws();
            if lx.p >= b.len() {
                return None;
            }
        }
        let ins = Self::bloque(&mut lx, 0)?;
        let plano = aplana(&ins, ne, ns);
        Some(Prog { ins: if plano.is_some() { vec![] } else { ins }, plano, ns })
    }
    fn bloque(lx: &mut Lexer, prof: usize) -> Option<Vec<Ins>> {
        if prof > 200 {
            return None;
        }
        let mut v = vec![];
        let mut proc: Vec<Vec<Ins>> = vec![];
        loop {
            match lx.next() {
                Tok::Eof => return if prof == 0 { Some(v) } else { None },
                Tok::BraceClose => return Some(v),
                Tok::BraceOpen => proc.push(Self::bloque(lx, prof + 1)?),
                Tok::Int(i) => v.push(Ins::Num(i as f64, true)),
                Tok::Real(r) => v.push(Ins::Num(r, false)),
                Tok::Key(k) => {
                    use Op::*;
                    let op = match k {
                        b"abs" => Abs, b"add" => Add, b"atan" => Atan, b"ceiling" => Ceil, b"cos" => Cos, b"cvi" => Cvi, b"cvr" => Cvr,
                        b"div" => Div, b"exp" => Exp, b"floor" => Floor, b"idiv" => Idiv, b"ln" => Ln, b"log" => Log, b"mod" => Mod,
                        b"mul" => Mul, b"neg" => Neg, b"round" => Round, b"sin" => Sin, b"sqrt" => Sqrt, b"sub" => Sub, b"truncate" => Trunc,
                        b"and" => And, b"bitshift" => Shift, b"eq" => Eq, b"ge" => Ge, b"gt" => Gt, b"le" => Le, b"lt" => Lt, b"ne" => Ne,
                        b"not" => Not, b"or" => Or, b"xor" => Xor,
                        _ => {
                            v.push(match k {
                                b"true" => Ins::Bool(true),
                                b"false" => Ins::Bool(false),
                                b"copy" => Ins::Pila(Pila::Copy),
                                b"dup" => Ins::Pila(Pila::Dup),
                                b"exch" => Ins::Pila(Pila::Exch),
                                b"index" => Ins::Pila(Pila::Index),
                                b"pop" => Ins::Pila(Pila::Pop),
                                b"roll" => Ins::Pila(Pila::Roll),
                                b"if" => Ins::If(proc.pop()?),
                                b"ifelse" => {
                                    let b = proc.pop()?;
                                    Ins::IfElse(proc.pop()?, b)
                                }
                                _ => return None,
                            });
                            continue;
                        }
                    };
                    v.push(Ins::Op(op));
                }
                _ => return None,
            }
        }
    }
    /// Un punto.
    pub fn eval(&self, x: &[f64], o: &mut [f64]) {
        if let Some(p) = &self.plano {
            p.uno(x, o);
            return;
        }
        let mut s: Vec<(f64, T)> = x.iter().map(|v| (*v, T::Real)).collect();
        o.fill(0.0);
        let mut pasos = 0;
        if corre(&self.ins, &mut s, &mut pasos).is_none() && s.is_empty() {
            return;
        }
        let n = self.ns.min(o.len());
        let ini = s.len().saturating_sub(n);
        for (a, b) in o.iter_mut().zip(&s[ini..]) {
            *a = b.0;
        }
    }
}

#[inline]
fn bin(op: Op, a: f64, b: f64, ta: T, tb: T) -> f64 {
    use Op::*;
    let l = |x: bool| x as u8 as f64;
    match op {
        Add => a + b,
        Sub => a - b,
        Mul => a * b,
        Div => {
            if b == 0.0 {
                0.0
            } else {
                a / b
            }
        }
        Idiv => {
            let (a, b) = (a as i64, b as i64);
            if b == 0 {
                0.0
            } else {
                (a / b) as f64
            }
        }
        Mod => {
            let (a, b) = (a as i64, b as i64);
            if b == 0 {
                0.0
            } else {
                (a % b) as f64
            }
        }
        Atan => {
            let r = a.atan2(b).to_degrees();
            if r < 0.0 {
                r + 360.0
            } else {
                r
            }
        }
        Exp => {
            let r = a.powf(b);
            if r.is_finite() {
                r
            } else {
                0.0
            }
        }
        And => {
            if ta == T::Bool || tb == T::Bool {
                l(a != 0.0 && b != 0.0)
            } else {
                (a as i64 as i32 & b as i64 as i32) as f64
            }
        }
        Or => {
            if ta == T::Bool || tb == T::Bool {
                l(a != 0.0 || b != 0.0)
            } else {
                (a as i64 as i32 | b as i64 as i32) as f64
            }
        }
        Xor => {
            if ta == T::Bool || tb == T::Bool {
                l((a != 0.0) != (b != 0.0))
            } else {
                (a as i64 as i32 ^ b as i64 as i32) as f64
            }
        }
        Shift => {
            let (a, s) = (a as i64 as i32, b as i64);
            if s >= 32 || s <= -32 {
                0.0
            } else if s >= 0 {
                (a << s) as f64
            } else {
                ((a as u32) >> -s) as i32 as f64
            }
        }
        Eq => l(a == b),
        Ne => l(a != b),
        Ge => l(a >= b),
        Gt => l(a > b),
        Le => l(a <= b),
        Lt => l(a < b),
        _ => 0.0,
    }
}
#[inline]
fn un(op: Op, a: f64, ta: T) -> f64 {
    use Op::*;
    match op {
        Abs => a.abs(),
        Ceil => a.ceil(),
        Cos => coseno(a),
        Cvi | Trunc => a.trunc(),
        Cvr => a,
        Floor => a.floor(),
        Ln => {
            if a > 0.0 {
                a.ln()
            } else {
                0.0
            }
        }
        Log => {
            if a > 0.0 {
                a.log10()
            } else {
                0.0
            }
        }
        Neg => -a,
        Round => (a + 0.5).floor(),
        Sin => seno(a),
        Sqrt => a.max(0.0).sqrt(),
        Not => {
            if ta == T::Bool {
                (a == 0.0) as u8 as f64
            } else {
                !(a as i64 as i32) as f64
            }
        }
        _ => 0.0,
    }
}
/// En grados; exactos en los múltiplos de 90.
#[inline]
fn seno(a: f64) -> f64 {
    let r = a % 360.0;
    if r % 90.0 == 0.0 {
        [0.0, 1.0, 0.0, -1.0][((r / 90.0) as i64).rem_euclid(4) as usize]
    } else {
        r.to_radians().sin()
    }
}
#[inline]
fn coseno(a: f64) -> f64 {
    let r = a % 360.0;
    if r % 90.0 == 0.0 {
        [1.0, 0.0, -1.0, 0.0][((r / 90.0) as i64).rem_euclid(4) as usize]
    } else {
        r.to_radians().cos()
    }
}
fn t_bin(op: Op, a: T, b: T) -> T {
    use Op::*;
    match op {
        Add | Sub | Mul => {
            if a == T::Ent && b == T::Ent {
                T::Ent
            } else {
                T::Real
            }
        }
        Idiv | Mod | Shift => T::Ent,
        And | Or | Xor => {
            if a == T::Bool || b == T::Bool {
                T::Bool
            } else {
                T::Ent
            }
        }
        Eq | Ne | Ge | Gt | Le | Lt => T::Bool,
        _ => T::Real,
    }
}
fn t_un(op: Op, a: T) -> T {
    use Op::*;
    match op {
        Abs | Ceil | Floor | Neg | Round | Trunc => a,
        Cvi => T::Ent,
        Not => {
            if a == T::Bool {
                T::Bool
            } else {
                T::Ent
            }
        }
        _ => T::Real,
    }
}
fn unario(op: Op) -> bool {
    use Op::*;
    matches!(op, Abs | Ceil | Cos | Cvi | Cvr | Floor | Ln | Log | Neg | Round | Sin | Sqrt | Trunc | Not)
}

/// La pila de verdad, para los programas que no se pueden aplanar.
fn corre(v: &[Ins], s: &mut Vec<(f64, T)>, pasos: &mut usize) -> Option<()> {
    for i in v {
        *pasos += 1;
        if *pasos > 10_000_000 || s.len() > PILA {
            return None;
        }
        match i {
            Ins::Num(x, e) => s.push((*x, if *e { T::Ent } else { T::Real })),
            Ins::Bool(b) => s.push((*b as u8 as f64, T::Bool)),
            Ins::Op(o) => {
                if unario(*o) {
                    let a = s.pop()?;
                    s.push((un(*o, a.0, a.1), t_un(*o, a.1)));
                } else {
                    let b = s.pop()?;
                    let a = s.pop()?;
                    s.push((bin(*o, a.0, b.0, a.1, b.1), t_bin(*o, a.1, b.1)));
                }
            }
            Ins::Pila(p) => match p {
                Pila::Dup => s.push(*s.last()?),
                Pila::Pop => {
                    s.pop()?;
                }
                Pila::Exch => {
                    let n = s.len();
                    if n < 2 {
                        return None;
                    }
                    s.swap(n - 1, n - 2);
                }
                Pila::Copy => {
                    let n = s.pop()?.0 as i64;
                    if n < 0 || n as usize > s.len() {
                        return None;
                    }
                    s.extend_from_within(s.len() - n as usize..);
                }
                Pila::Index => {
                    let n = s.pop()?.0 as i64;
                    if n < 0 || n as usize >= s.len() {
                        return None;
                    }
                    s.push(s[s.len() - 1 - n as usize]);
                }
                Pila::Roll => {
                    let j = s.pop()?.0 as i64;
                    let n = s.pop()?.0 as i64;
                    if n < 0 || n as usize > s.len() {
                        return None;
                    }
                    if n > 0 {
                        let l = s.len();
                        s[l - n as usize..].rotate_right(j.rem_euclid(n) as usize);
                    }
                }
            },
            Ins::If(a) => {
                if s.pop()?.0 != 0.0 {
                    corre(a, s, pasos)?;
                }
            }
            Ins::IfElse(a, b) => {
                if s.pop()?.0 != 0.0 {
                    corre(a, s, pasos)?;
                } else {
                    corre(b, s, pasos)?;
                }
            }
        }
    }
    Some(())
}

// ---- aplanado ----

struct Grafo {
    n: Vec<Nodo>,
    t: Vec<T>,
    ya: HashMap<(u8, u64, u32, u32), u32>,
}
const MAX_NODOS: usize = 4_000_000;
impl Grafo {
    fn pon(&mut self, n: Nodo, t: T) -> u32 {
        // lo mismo no se calcula dos veces
        let k = match n {
            Nodo::Entrada(i) => (0, i as u64, 0, t as u32),
            Nodo::Cte(c) => (1, c.to_bits(), 0, t as u32),
            Nodo::Un(o, a) => (2, o as u64, a, 0),
            Nodo::Bin(o, a, b) => (3, o as u64, a, b),
            Nodo::Sel(c, a, b) => (4, c as u64, a, b),
        };
        if let Some(&i) = self.ya.get(&k) {
            return i;
        }
        let i = self.n.len() as u32;
        self.n.push(n);
        self.t.push(t);
        self.ya.insert(k, i);
        i
    }
    fn cte(&self, i: u32) -> Option<f64> {
        match self.n[i as usize] {
            Nodo::Cte(c) => Some(c),
            _ => None,
        }
    }
    fn un(&mut self, o: Op, a: u32) -> u32 {
        let ta = self.t[a as usize];
        let t = t_un(o, ta);
        if let Some(x) = self.cte(a) {
            return self.pon(Nodo::Cte(un(o, x, ta)), t);
        }
        if o == Op::Neg {
            if let Nodo::Un(Op::Neg, b) = self.n[a as usize] {
                return b;
            }
        }
        if matches!(o, Op::Cvi | Op::Trunc | Op::Floor | Op::Ceil | Op::Round) && ta == T::Ent {
            return a;
        }
        self.pon(Nodo::Un(o, a), t)
    }
    fn bin(&mut self, o: Op, a: u32, b: u32) -> u32 {
        let (ta, tb) = (self.t[a as usize], self.t[b as usize]);
        let t = t_bin(o, ta, tb);
        if let (Some(x), Some(y)) = (self.cte(a), self.cte(b)) {
            return self.pon(Nodo::Cte(bin(o, x, y, ta, tb)), t);
        }
        // a + (-b) y a - (-b)
        if matches!(o, Op::Add | Op::Sub) {
            if let Nodo::Un(Op::Neg, c) = self.n[b as usize] {
                return self.bin(if o == Op::Add { Op::Sub } else { Op::Add }, a, c);
            }
            if let (Op::Add, Nodo::Un(Op::Neg, c)) = (o, self.n[a as usize]) {
                return self.bin(Op::Sub, b, c);
            }
        }
        let (a, b) = if matches!(o, Op::Add | Op::Mul | Op::And | Op::Or | Op::Xor | Op::Eq | Op::Ne) && a > b { (b, a) } else { (a, b) };
        self.pon(Nodo::Bin(o, a, b), t)
    }
    fn sel(&mut self, c: u32, a: u32, b: u32) -> Option<u32> {
        if a == b {
            return Some(a);
        }
        if let Some(x) = self.cte(c) {
            return Some(if x != 0.0 { a } else { b });
        }
        let (ta, tb) = (self.t[a as usize], self.t[b as usize]);
        let t = if ta == tb {
            ta
        } else if ta != T::Bool && tb != T::Bool {
            T::Real
        } else {
            return None;
        };
        Some(self.pon(Nodo::Sel(c, a, b), t))
    }
}

fn aplana(v: &[Ins], ne: usize, ns: usize) -> Option<Plano> {
    let mut g = Grafo { n: vec![], t: vec![], ya: HashMap::new() };
    let mut s: Vec<u32> = (0..ne).map(|i| g.pon(Nodo::Entrada(i as u32), T::Real)).collect();
    simbolico(v, &mut s, &mut g)?;
    if s.len() < ns {
        return None;
    }
    let sal: Vec<u32> = s[s.len() - ns..].to_vec();
    // solo lo que sirve para las salidas
    let mut usa = vec![false; g.n.len()];
    for &i in &sal {
        usa[i as usize] = true;
    }
    for i in (0..g.n.len()).rev() {
        if usa[i] {
            match g.n[i] {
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
    }
    let mut nuevo = vec![0u32; g.n.len()];
    let mut nodos = vec![];
    let mut tipos = vec![];
    for i in 0..g.n.len() {
        if usa[i] {
            nuevo[i] = nodos.len() as u32;
            let r = |a: u32| nuevo[a as usize];
            nodos.push(match g.n[i] {
                Nodo::Un(o, a) => Nodo::Un(o, r(a)),
                Nodo::Bin(o, a, b) => Nodo::Bin(o, r(a), r(b)),
                Nodo::Sel(c, a, b) => Nodo::Sel(r(c), r(a), r(b)),
                n => n,
            });
            tipos.push(g.t[i]);
        }
    }
    Some(Plano { nodos, tipos, sal: sal.iter().map(|i| nuevo[*i as usize]).collect() })
}

fn simbolico(v: &[Ins], s: &mut Vec<u32>, g: &mut Grafo) -> Option<()> {
    for i in v {
        if s.len() > PILA || g.n.len() > MAX_NODOS {
            return None;
        }
        match i {
            Ins::Num(x, e) => s.push(g.pon(Nodo::Cte(*x), if *e { T::Ent } else { T::Real })),
            Ins::Bool(b) => s.push(g.pon(Nodo::Cte(*b as u8 as f64), T::Bool)),
            Ins::Op(o) => {
                if unario(*o) {
                    let a = s.pop()?;
                    s.push(g.un(*o, a));
                } else {
                    let b = s.pop()?;
                    let a = s.pop()?;
                    s.push(g.bin(*o, a, b));
                }
            }
            Ins::Pila(p) => match p {
                Pila::Dup => s.push(*s.last()?),
                Pila::Pop => {
                    s.pop()?;
                }
                Pila::Exch => {
                    let n = s.len();
                    if n < 2 {
                        return None;
                    }
                    s.swap(n - 1, n - 2);
                }
                Pila::Copy => {
                    let n = s.pop()?;
                    let n = g.cte(n)? as i64;
                    if n < 0 || n as usize > s.len() {
                        return None;
                    }
                    s.extend_from_within(s.len() - n as usize..);
                }
                Pila::Index => {
                    let n = s.pop()?;
                    let n = g.cte(n)? as i64;
                    if n < 0 || n as usize >= s.len() {
                        return None;
                    }
                    s.push(s[s.len() - 1 - n as usize]);
                }
                Pila::Roll => {
                    let j = s.pop()?;
                    let j = g.cte(j)? as i64;
                    let n = s.pop()?;
                    let n = g.cte(n)? as i64;
                    if n < 0 || n as usize > s.len() {
                        return None;
                    }
                    if n > 0 {
                        let l = s.len();
                        s[l - n as usize..].rotate_right(j.rem_euclid(n) as usize);
                    }
                }
            },
            Ins::If(_) | Ins::IfElse(..) => {
                let c = s.pop()?;
                let nada = vec![];
                let (a, b) = match i {
                    Ins::If(a) => (a, &nada),
                    Ins::IfElse(a, b) => (a, b),
                    _ => unreachable!(),
                };
                if let Some(x) = g.cte(c) {
                    simbolico(if x != 0.0 { a } else { b }, s, g)?;
                    continue;
                }
                let mut s2 = s.clone();
                simbolico(a, s, g)?;
                simbolico(b, &mut s2, g)?;
                if s.len() != s2.len() {
                    return None;
                }
                for (x, y) in s.iter_mut().zip(&s2) {
                    *x = g.sel(c, *x, *y)?;
                }
            }
        }
    }
    Some(())
}

impl Plano {
    fn uno(&self, x: &[f64], o: &mut [f64]) {
        let mut v: Vec<f64> = Vec::with_capacity(self.nodos.len());
        for n in &self.nodos {
            let r = match *n {
                Nodo::Entrada(i) => x.get(i as usize).copied().unwrap_or(0.0),
                Nodo::Cte(c) => c,
                Nodo::Un(op, a) => un(op, v[a as usize], self.tipos[a as usize]),
                Nodo::Bin(op, a, b) => bin(op, v[a as usize], v[b as usize], self.tipos[a as usize], self.tipos[b as usize]),
                Nodo::Sel(c, a, b) => {
                    if v[c as usize] != 0.0 {
                        v[a as usize]
                    } else {
                        v[b as usize]
                    }
                }
            };
            v.push(r);
        }
        for (a, s) in o.iter_mut().zip(&self.sal) {
            *a = v[*s as usize];
        }
    }
}
