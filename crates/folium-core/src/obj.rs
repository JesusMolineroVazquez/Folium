//! Objetos PDF y su analizador léxico.
use std::sync::Arc;

pub type Name = Arc<[u8]>;

#[derive(Clone, Debug, Default)]
pub enum Obj {
    #[default]
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Str(Arc<[u8]>),
    Name(Name),
    Array(Arc<Vec<Obj>>),
    Dict(Arc<Dict>),
    Stream(Arc<Stream>),
    Ref(u32, u16),
}

#[derive(Clone, Debug, Default)]
pub struct Dict {
    v: Vec<(Name, Obj)>,
}

/// De dónde salen los bytes (sin descomprimir) de un stream.
#[derive(Clone, Debug)]
pub enum Raw {
    File(usize, usize),
    Mem(Arc<Vec<u8>>),
}

#[derive(Clone, Debug)]
pub struct Stream {
    pub dict: Arc<Dict>,
    pub raw: Raw,
    /// Objeto al que pertenece: hace falta para descifrarlo y para las cachés.
    pub id: (u32, u16),
}

impl Dict {
    pub fn new() -> Self {
        Dict { v: Vec::new() }
    }
    /// Ordena por clave; si una se repite, gana la última.
    pub fn from_vec(mut v: Vec<(Name, Obj)>) -> Self {
        if v.len() > 1 {
            v.sort_by(|a, b| a.0.cmp(&b.0));
            let mut w: Vec<(Name, Obj)> = Vec::with_capacity(v.len());
            for e in v {
                match w.last_mut() {
                    Some(l) if l.0 == e.0 => *l = e,
                    _ => w.push(e),
                }
            }
            v = w;
        }
        Dict { v }
    }
    pub fn get(&self, k: &str) -> &Obj {
        self.get_b(k.as_bytes())
    }
    pub fn get_b(&self, k: &[u8]) -> &Obj {
        match self.v.binary_search_by(|e| (*e.0).cmp(k)) {
            Ok(i) => &self.v[i].1,
            Err(_) => &Obj::Null,
        }
    }
    pub fn has(&self, k: &str) -> bool {
        self.v.binary_search_by(|e| (*e.0).cmp(k.as_bytes())).is_ok()
    }
    pub fn iter(&self) -> impl Iterator<Item = (&Name, &Obj)> {
        self.v.iter().map(|e| (&e.0, &e.1))
    }
    pub fn len(&self) -> usize {
        self.v.len()
    }
    pub fn is_empty(&self) -> bool {
        self.v.is_empty()
    }
    pub fn set(&mut self, k: &str, o: Obj) {
        match self.v.binary_search_by(|e| (*e.0).cmp(k.as_bytes())) {
            Ok(i) => self.v[i].1 = o,
            Err(i) => self.v.insert(i, (Arc::from(k.as_bytes()), o)),
        }
    }
}

impl Obj {
    pub fn name(s: &str) -> Obj {
        Obj::Name(Arc::from(s.as_bytes()))
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Obj::Null)
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Obj::Int(i) => Some(*i as f64),
            Obj::Real(r) => Some(*r),
            _ => None,
        }
    }
    pub fn int(&self) -> Option<i64> {
        match self {
            Obj::Int(i) => Some(*i),
            Obj::Real(r) if r.is_finite() => Some(*r as i64),
            _ => None,
        }
    }
    pub fn bool(&self) -> Option<bool> {
        match self {
            Obj::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_name(&self) -> Option<&[u8]> {
        match self {
            Obj::Name(n) => Some(n),
            _ => None,
        }
    }
    pub fn is_name(&self, s: &str) -> bool {
        matches!(self, Obj::Name(n) if **n == *s.as_bytes())
    }
    pub fn as_str(&self) -> Option<&[u8]> {
        match self {
            Obj::Str(n) => Some(n),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&Arc<Vec<Obj>>> {
        match self {
            Obj::Array(a) => Some(a),
            _ => None,
        }
    }
    /// El diccionario, también el de un stream.
    pub fn as_dict(&self) -> Option<&Arc<Dict>> {
        match self {
            Obj::Dict(d) => Some(d),
            Obj::Stream(s) => Some(&s.dict),
            _ => None,
        }
    }
    pub fn as_stream(&self) -> Option<&Arc<Stream>> {
        match self {
            Obj::Stream(s) => Some(s),
            _ => None,
        }
    }
}

#[inline]
pub fn is_space(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
#[inline]
pub fn is_delim(c: u8) -> bool {
    matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}
#[inline]
fn is_regular(c: u8) -> bool {
    !is_space(c) && !is_delim(c)
}

#[derive(Debug, Clone)]
pub enum Tok<'a> {
    Int(i64),
    Real(f64),
    Str(Vec<u8>),
    Name(Name),
    ArrOpen,
    ArrClose,
    DictOpen,
    DictClose,
    BraceOpen,
    BraceClose,
    Key(&'a [u8]),
    Eof,
}

#[derive(Clone)]
pub struct Lexer<'a> {
    /// Había una lista tan larga que se ha dejado a medias.
    pub lleno: bool,
    pub d: &'a [u8],
    pub p: usize,
}

/// Elementos de una lista: más no los trae ningún documento de verdad.
const MAX_LISTA: usize = 4_000_000;
const MAX_DEPTH: usize = 400;

impl<'a> Lexer<'a> {
    pub fn new(d: &'a [u8], p: usize) -> Self {
        Lexer { lleno: false, d, p: p.min(d.len()) }
    }
    #[inline]
    pub fn peek(&self) -> Option<u8> {
        self.d.get(self.p).copied()
    }
    #[inline(always)]
    pub fn skip_ws(&mut self) {
        if self.p < self.d.len() {
            let c = self.d[self.p];
            if !is_space(c) && c != b'%' {
                return;
            }
        }
        while self.p < self.d.len() {
            let c = self.d[self.p];
            if is_space(c) {
                self.p += 1;
            } else if c == b'%' {
                while self.p < self.d.len() && self.d[self.p] != b'\n' && self.d[self.p] != b'\r' {
                    self.p += 1;
                }
            } else {
                break;
            }
        }
    }
    /// Lee un número a partir de aquí. Devuelve None (sin moverse) si no lo es.
    #[inline]
    pub fn number(&mut self) -> Option<Tok<'a>> {
        let d = self.d;
        let mut p = self.p;
        if p < d.len() && d[p].is_ascii_digit() {
            let mut m = (d[p] - b'0') as u64;
            p += 1;
            let mut nd = 1usize;
            while p < d.len() && d[p].is_ascii_digit() && nd < 12 {
                m = m * 10 + (d[p] - b'0') as u64;
                p += 1;
                nd += 1;
            }
            if p >= d.len() || is_space(d[p]) {
                self.p = p;
                return Some(Tok::Int(m as i64));
            }
            if d[p] == b'.' && nd < 10 {
                let mut q = p + 1;
                let mut frac: u64 = 0;
                let mut nf = 0usize;
                while q < d.len() && d[q].is_ascii_digit() && nf < 6 {
                    frac = frac * 10 + (d[q] - b'0') as u64;
                    q += 1;
                    nf += 1;
                }
                if q >= d.len() || is_space(d[q]) {
                    self.p = q;
                    return Some(Tok::Real((m as f64 * POT10[nf] + frac as f64) / POT10[nf]));
                }
            }
            p = self.p;
        }
        let mut neg = false;
        let mut signo = false;
        while p < d.len() && (d[p] == b'+' || d[p] == b'-') {
            if d[p] == b'-' {
                neg = true;
            }
            signo = true;
            p += 1;
        }
        let ini = p;
        let mut m: u64 = 0;
        let mut nd = 0u32;
        let mut big: f64 = 0.0;
        while p < d.len() && d[p].is_ascii_digit() {
            let v = (d[p] - b'0') as u64;
            if nd < 18 {
                m = m * 10 + v;
            } else {
                if nd == 18 {
                    big = m as f64;
                }
                big = big * 10.0 + v as f64;
            }
            if nd > 0 || v > 0 {
                nd += 1;
            }
            p += 1;
        }
        let enteras = p - ini;
        if p < d.len() && d[p] == b'.' {
            p += 1;
            let mut frac: u64 = 0;
            let mut nf = 0usize;
            let f0 = p;
            while p < d.len() && (d[p].is_ascii_digit() || d[p] == b'-') {
                if d[p] == b'-' {
                    // «12.-5»: se ignora lo que sigue al signo
                    p += 1;
                    while p < d.len() && (d[p].is_ascii_digit() || d[p] == b'.' || d[p] == b'-') {
                        p += 1;
                    }
                    break;
                }
                if nf < 17 {
                    frac = frac * 10 + (d[p] - b'0') as u64;
                    nf += 1;
                }
                p += 1;
            }
            if enteras == 0 && p == f0 && !signo && p < d.len() && is_regular(d[p]) {
                return None;
            }
            while p < d.len() && d[p] == b'.' {
                p += 1;
                while p < d.len() && d[p].is_ascii_digit() {
                    p += 1;
                }
            }
            let base = if nd > 18 { big } else { m as f64 };
            // con pocas cifras, una sola división exacta: el valor correctamente redondeado
            let mut r = if nd as usize + nf <= 15 {
                (m as f64 * POT10[nf] + frac as f64) / POT10[nf]
            } else {
                base + frac as f64 / POT10[nf]
            };
            if neg {
                r = -r;
            }
            self.exponent(&mut p, &mut r);
            self.p = p;
            return Some(Tok::Real(r));
        }
        if enteras == 0 {
            if signo && (p >= d.len() || !is_regular(d[p])) {
                self.p = p;
                return Some(Tok::Int(0));
            }
            return None;
        }
        if p < d.len() && d[p] == b'-' {
            p += 1;
            while p < d.len() && (d[p].is_ascii_digit() || d[p] == b'-') {
                p += 1;
            }
        }
        if nd > 18 {
            self.p = p;
            return Some(Tok::Real(if neg { -big } else { big }));
        }
        let mut r = 0.0;
        if p < d.len() && (d[p] | 32) == b'e' {
            r = m as f64;
            if neg {
                r = -r;
            }
            let q = p;
            self.exponent(&mut p, &mut r);
            if p != q {
                self.p = p;
                return Some(Tok::Real(r));
            }
        }
        let _ = r;
        self.p = p;
        Some(Tok::Int(if neg { -(m as i64) } else { m as i64 }))
    }
    /// «1.5e-3» no es PDF, pero hay programas que lo escriben.
    fn exponent(&self, p: &mut usize, r: &mut f64) {
        let d = self.d;
        if *p < d.len() && (d[*p] | 32) == b'e' {
            let mut q = *p + 1;
            let mut neg = false;
            if q < d.len() && (d[q] == b'-' || d[q] == b'+') {
                neg = d[q] == b'-';
                q += 1;
            }
            let q0 = q;
            let mut e = 0i32;
            while q < d.len() && d[q].is_ascii_digit() {
                e = (e * 10 + (d[q] - b'0') as i32).min(400);
                q += 1;
            }
            if q > q0 && (q >= d.len() || !is_regular(d[q])) {
                *r *= 10f64.powi(if neg { -e } else { e });
                *p = q;
            }
        }
    }
    pub fn next(&mut self) -> Tok<'a> {
        self.skip_ws();
        let d = self.d;
        let Some(&c) = d.get(self.p) else { return Tok::Eof };
        match c {
            b'0'..=b'9' | b'+' | b'-' | b'.' => {
                let p0 = self.p;
                if let Some(t) = self.number() {
                    return t;
                }
                self.p = p0;
                self.keyword()
            }
            b'/' => {
                self.p += 1;
                Tok::Name(self.name())
            }
            b'(' => {
                self.p += 1;
                Tok::Str(self.string())
            }
            b'<' => {
                if d.get(self.p + 1) == Some(&b'<') {
                    self.p += 2;
                    Tok::DictOpen
                } else {
                    self.p += 1;
                    Tok::Str(self.hex())
                }
            }
            b'>' => {
                if d.get(self.p + 1) == Some(&b'>') {
                    self.p += 2;
                    Tok::DictClose
                } else {
                    self.p += 1;
                    self.next()
                }
            }
            b'[' => {
                self.p += 1;
                Tok::ArrOpen
            }
            b']' => {
                self.p += 1;
                Tok::ArrClose
            }
            b'{' => {
                self.p += 1;
                Tok::BraceOpen
            }
            b'}' => {
                self.p += 1;
                Tok::BraceClose
            }
            b')' => {
                // suelto: se salta, sin recursión (puede haber millones)
                while self.p < d.len() && (d[self.p] == b')' || is_space(d[self.p])) {
                    self.p += 1;
                }
                self.next()
            }
            _ => self.keyword(),
        }
    }
    fn keyword(&mut self) -> Tok<'a> {
        let p0 = self.p;
        while self.p < self.d.len() && is_regular(self.d[self.p]) {
            self.p += 1;
        }
        if self.p == p0 {
            self.p += 1;
        }
        Tok::Key(&self.d[p0..self.p.min(self.d.len())])
    }
    fn name(&mut self) -> Name {
        let d = self.d;
        let p0 = self.p;
        let mut hay = false;
        while self.p < d.len() && is_regular(d[self.p]) {
            hay |= d[self.p] == b'#';
            self.p += 1;
        }
        let s = &d[p0..self.p];
        if !hay {
            return Arc::from(s);
        }
        let mut v = Vec::with_capacity(s.len());
        let mut i = 0;
        while i < s.len() {
            if s[i] == b'#' && i + 2 < s.len() + 0 {
                if let (Some(a), Some(b)) = (hexval(s[i + 1]), hexval(s[i + 2])) {
                    v.push(a << 4 | b);
                    i += 3;
                    continue;
                }
            }
            v.push(s[i]);
            i += 1;
        }
        Arc::from(v)
    }
    fn string(&mut self) -> Vec<u8> {
        let d = self.d;
        let mut v = Vec::new();
        let mut nivel = 1usize;
        while self.p < d.len() {
            let c = d[self.p];
            self.p += 1;
            match c {
                b'(' => {
                    nivel += 1;
                    v.push(c);
                }
                b')' => {
                    nivel -= 1;
                    if nivel == 0 {
                        break;
                    }
                    v.push(c);
                }
                b'\r' => {
                    if d.get(self.p) == Some(&b'\n') {
                        self.p += 1;
                    }
                    v.push(b'\n');
                }
                b'\\' => {
                    let Some(&e) = d.get(self.p) else { break };
                    self.p += 1;
                    match e {
                        b'n' => v.push(b'\n'),
                        b'r' => v.push(b'\r'),
                        b't' => v.push(b'\t'),
                        b'b' => v.push(8),
                        b'f' => v.push(12),
                        b'\r' => {
                            if d.get(self.p) == Some(&b'\n') {
                                self.p += 1;
                            }
                        }
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut x = (e - b'0') as u32;
                            for _ in 0..2 {
                                match d.get(self.p) {
                                    Some(&o) if (b'0'..=b'7').contains(&o) => {
                                        x = x * 8 + (o - b'0') as u32;
                                        self.p += 1;
                                    }
                                    _ => break,
                                }
                            }
                            v.push(x as u8);
                        }
                        _ => v.push(e),
                    }
                }
                _ => v.push(c),
            }
        }
        v
    }
    fn hex(&mut self) -> Vec<u8> {
        let d = self.d;
        let mut v = Vec::new();
        let mut alto: Option<u8> = None;
        while self.p < d.len() {
            let c = d[self.p];
            self.p += 1;
            if c == b'>' {
                break;
            }
            if let Some(h) = hexval(c) {
                match alto.take() {
                    Some(a) => v.push(a << 4 | h),
                    None => alto = Some(h),
                }
            }
        }
        if let Some(a) = alto {
            v.push(a << 4);
        }
        v
    }
    /// Un objeto entero. Las palabras que no conoce salen como Null.
    pub fn object(&mut self) -> Obj {
        let t = self.next();
        self.object_from(t, 0)
    }
    pub fn object_from(&mut self, t: Tok<'a>, prof: usize) -> Obj {
        match t {
            Tok::Int(i) => {
                // ¿«n g R»?
                if (0..=u32::MAX as i64).contains(&i) {
                    let p0 = self.p;
                    let mut q = p0;
                    q = blancos(self.d, q);
                    if q > p0 && self.d.get(q).is_some_and(|c| c.is_ascii_digit()) {
                        let mut g = 0u32;
                        while q < self.d.len() && self.d[q].is_ascii_digit() {
                            g = g.saturating_mul(10).saturating_add((self.d[q] - b'0') as u32);
                            q += 1;
                        }
                        let q1 = q;
                        q = blancos(self.d, q);
                        if q > q1 && self.d.get(q) == Some(&b'R') && self.d.get(q + 1).is_none_or(|&c| !is_regular(c)) {
                            self.p = q + 1;
                            return Obj::Ref(i as u32, g.min(65535) as u16);
                        }
                    }
                }
                Obj::Int(i)
            }
            Tok::Real(r) => Obj::Real(r),
            Tok::Str(s) => Obj::Str(Arc::from(s)),
            Tok::Name(n) => Obj::Name(n),
            Tok::ArrOpen => {
                let mut v = Vec::new();
                loop {
                    let t = self.next();
                    match t {
                        Tok::ArrClose | Tok::Eof => break,
                        Tok::DictClose => {
                            self.p -= 2;
                            break;
                        }
                        Tok::Key(b"endobj") | Tok::Key(b"endstream") => {
                            self.p -= 3;
                            break;
                        }
                        Tok::Key(k) => match k {
                            b"true" => v.push(Obj::Bool(true)),
                            b"false" => v.push(Obj::Bool(false)),
                            _ => v.push(Obj::Null),
                        },
                        t => {
                            if prof > MAX_DEPTH {
                                continue;
                            }
                            let o = self.object_from(t, prof + 1);
                            if v.len() == MAX_LISTA {
                                self.lleno = true;
                                self.p = self.d.len();
                                break;
                            }
                            v.push(o);
                        }
                    }
                }
                v.shrink_to_fit();
                Obj::Array(Arc::new(v))
            }
            Tok::DictOpen => {
                let d = self.dict_rest(prof);
                if d.iter().next().is_none() {
                    // todos los vacíos son el mismo
                    static NADA: std::sync::OnceLock<Arc<Dict>> = std::sync::OnceLock::new();
                    return Obj::Dict(NADA.get_or_init(Default::default).clone());
                }
                Obj::Dict(Arc::new(d))
            }
            Tok::Key(b"true") => Obj::Bool(true),
            Tok::Key(b"false") => Obj::Bool(false),
            _ => Obj::Null,
        }
    }
    /// Lo que queda de un diccionario, después de `<<`.
    pub fn dict_rest(&mut self, prof: usize) -> Dict {
        let mut v = Vec::new();
        loop {
            match self.next() {
                Tok::DictClose | Tok::Eof => break,
                Tok::Name(k) => {
                    let p0 = self.p;
                    match self.next() {
                        Tok::DictClose => {
                            v.push((k, Obj::Null));
                            break;
                        }
                        Tok::Eof => break,
                        Tok::Key(w @ (b"endobj" | b"stream" | b"endstream")) => {
                            let _ = w;
                            self.p = p0;
                            break;
                        }
                        t => {
                            if prof > MAX_DEPTH {
                                continue;
                            }
                            let o = self.object_from(t, prof + 1);
                            v.push((k, o));
                        }
                    }
                }
                Tok::Key(w @ (b"endobj" | b"stream" | b"endstream")) => {
                    self.p -= w.len();
                    break;
                }
                _ => {}
            }
        }
        Dict::from_vec(v)
    }
}

pub static POT10: [f64; 19] = [
    1.0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18,
];

#[inline]
pub fn hexval(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// Busca `aguja` en `d` desde `p`.
pub fn find(d: &[u8], aguja: &[u8], p: usize) -> Option<usize> {
    if aguja.is_empty() || p >= d.len() {
        return None;
    }
    let c = aguja[0];
    let mut i = p;
    let fin = d.len().checked_sub(aguja.len())?;
    while i <= fin {
        match d[i..=fin].iter().position(|&x| x == c) {
            None => return None,
            Some(k) => {
                i += k;
                if &d[i..i + aguja.len()] == aguja {
                    return Some(i);
                }
                i += 1;
            }
        }
    }
    None
}

pub fn rfind(d: &[u8], aguja: &[u8]) -> Option<usize> {
    if d.len() < aguja.len() {
        return None;
    }
    (0..=d.len() - aguja.len()).rev().find(|&i| &d[i..i + aguja.len()] == aguja)
}

/// Pasa los espacios y los comentarios, que entre los números de una referencia también caben.
fn blancos(d: &[u8], mut q: usize) -> usize {
    while let Some(&c) = d.get(q) {
        if c == b'%' {
            while d.get(q).is_some_and(|c| !matches!(c, b'\r' | b'\n')) {
                q += 1;
            }
        } else if is_space(c) {
            q += 1;
        } else {
            break;
        }
    }
    q
}
