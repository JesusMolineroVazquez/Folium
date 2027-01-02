//! Lo que mide de verdad lo que está dibujado a escala.
use super::*;

/// Cuánto vale de verdad un punto de la página.
#[derive(Clone, Debug, PartialEq)]
pub struct Escala {
    pub por_punto: f64,
    pub unidad: String,
    /// Los decimales van detrás de una coma, y no de un punto.
    pub coma: bool,
}

/// Cada unidad, lo que es en metros y con cuántos decimales se dice.
const UNIDADES: [(&str, f64, usize); 6] = [("mm", 0.001, 0), ("cm", 0.01, 1), ("m", 1.0, 2), ("km", 1000.0, 3), ("in", 0.0254, 2), ("ft", 0.3048, 2)];
/// Lo que mide un punto en papel, en metros.
const PUNTO: f64 = 0.0254 / 72.0;

fn unidad(u: &str) -> Option<&'static (&'static str, f64, usize)> {
    let u = u.trim().trim_end_matches('.').to_lowercase();
    let u = match &*u {
        "\"" | "''" | "inch" | "inches" | "pulgada" | "pulgadas" => "in",
        "'" | "feet" | "foot" | "pie" | "pies" => "ft",
        "mts" | "mt" | "metro" | "metros" | "meter" | "meters" => "m",
        u => u,
    };
    UNIDADES.iter().find(|x| x.0 == u)
}
/// Un número escrito a mano, con coma o con punto.
fn numero(t: &str) -> Option<f64> {
    let t = t.trim().replace(' ', "");
    // con los dos, el último es el de los decimales
    let t = match (t.rfind(','), t.rfind('.')) {
        (Some(c), Some(p)) if c > p => t.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => t.replace(',', ""),
        _ => t.replace(',', "."),
    };
    if !t.bytes().all(|c| c.is_ascii_digit() || c == b'.') {
        return None;
    }
    t.parse().ok().filter(|v: &f64| *v > 0.0 && v.is_finite())
}

impl Escala {
    /// La que hace que de `a` a `b` haya lo que se ha escrito: «5,20 m», «340 cm» o solo «5,2», que son metros. También vale la del
    /// cajetín, «1:100», y entonces da igual lo que mida la línea.
    pub fn de_cota(doc: &Doc, pagina: usize, a: Punto, b: Punto, dice: &str) -> Option<Escala> {
        let coma = !dice.contains('.') || dice.contains(',');
        if let Some((uno, otro)) = dice.split_once([':', '/']) {
            return Some(Escala { por_punto: PUNTO * numero(otro)? / numero(uno)?, unidad: "m".into(), coma });
        }
        let dice = dice.trim();
        let k = dice.find(|c: char| !(c.is_ascii_digit() || matches!(c, ',' | '.' | ' '))).unwrap_or(dice.len());
        let u = if k == dice.len() { "m" } else { unidad(&dice[k..])?.0 };
        let s = sobre(doc, pagina)?;
        let (a, b) = (s.punto(a), s.punto(b));
        let l = (a.0 - b.0).hypot(a.1 - b.1);
        (l > 1e-3).then_some(Escala { por_punto: numero(&dice[..k])? / l, unidad: u.into(), coma })
    }
    /// La que trae la página en ese punto, si la hizo un programa de planos, o la de lo último que se midió en ella.
    pub fn de_pagina(doc: &Doc, pagina: usize, en: Option<Punto>) -> Option<Escala> {
        let s = sobre(doc, pagina)?;
        let en = en.map(|p| s.punto(p));
        let suya = |d: &Dict| Escala::de_medida(doc, &doc.at(d, "Measure"));
        let lista = |k: &str| doc.at(&s.p.dict, k).as_array().map(|a| a.iter().rev().take(MUCHAS).map(|o| doc.resolve(o)).collect::<Vec<_>>()).unwrap_or_default();
        let vale = |d: &Dict| en.zip(doc.caja(d, "BBox")).is_none_or(|(p, r)| p.0 >= r.x0 && p.0 <= r.x1 && p.1 >= r.y0 && p.1 <= r.y1);
        let ventana = lista("VP").iter().find_map(|o| o.as_dict().filter(|d| vale(d)).and_then(|d| suya(d)));
        ventana.or_else(|| lista("Annots").iter().find_map(|o| o.as_dict().and_then(|d| suya(d))))
    }
    /// La de un `/Measure` rectangular.
    pub(super) fn de_medida(doc: &Doc, m: &Obj) -> Option<Escala> {
        let m = m.as_dict()?;
        if doc.at(m, "Subtype").is_name("GEO") {
            return None;
        }
        let primera = |k: &str| doc.at(m, k).as_array().and_then(|a| a.first().map(|o| doc.resolve(o))).and_then(|o| o.as_dict().cloned());
        let (x, d) = (primera("X")?, primera("D"));
        let c = |d: &Dict| doc.at(d, "C").num().filter(|c| *c > 0.0 && c.is_finite());
        let dice = d.as_ref().unwrap_or(&x);
        let u = doc.at(dice, "U").as_str().map(renglones)?;
        let por_punto = c(&x)? * d.as_ref().map_or(Some(1.0), |d| c(d))?;
        Some(Escala { por_punto, unidad: unidad(&u).map_or(u, |u| u.0.into()), coma: doc.at(dice, "RD").as_str() == Some(b",") })
    }
    /// Como la escribe PDF.
    pub(super) fn objeto(&self, de_pantalla: f64) -> Obj {
        let (k, dec) = unidad(&self.unidad).map_or((1.0, 2), |u| (u.1, u.2));
        let f = |u: &str, c: f64| {
            let d = dic! { "Type": Obj::name("NumberFormat"), "U": texto(u), "C": Obj::Real(c), "F": Obj::name("D"), "D": Obj::Int(10i64.pow(dec as u32)), "RD": texto(if self.coma { "," } else { "." }), "RT": texto("") };
            Obj::Array(Arc::new(vec![Obj::Dict(Arc::new(d))]))
        };
        let uno_a = self.por_punto * k / (PUNTO * de_pantalla);
        Obj::Dict(Arc::new(dic! {
            "Type": Obj::name("Measure"), "Subtype": Obj::name("RL"), "R": texto(&format!("1:{}", n(uno_a))),
            "X": f(&self.unidad, self.por_punto), "D": f(&self.unidad, 1.0), "A": f(&format!("{}²", self.unidad), 1.0),
        }))
    }
    /// A cuánto está, como se pone en un cajetín: «1:100». Nada si la unidad no se conoce.
    pub fn dice(&self, doc: &Doc, pagina: usize) -> Option<String> {
        let v = self.por_punto * unidad(&self.unidad)?.1 / (PUNTO * sobre(doc, pagina)?.escala);
        // una cota tomada a mano no da nunca un número redondo
        let redondo = [1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 75.0, 100.0, 125.0, 150.0, 200.0, 250.0, 300.0, 400.0, 500.0, 750.0, 1000.0, 1250.0, 2000.0, 2500.0, 5000.0, 10000.0].into_iter().find(|r| (v / r - 1.0).abs() < 0.004);
        let dec = if v < 10.0 { 1 } else { 0 };
        Some(match redondo {
            Some(r) => format!("1:{r}"),
            None if self.coma => format!("1:{v:.dec$}").replace('.', ","),
            None => format!("1:{v:.dec$}"),
        })
    }
    fn escribe(&self, v: f64, al_cuadrado: bool) -> String {
        let dec = unidad(&self.unidad).map_or(2, |u| u.2);
        let t = format!("{v:.dec$} {}{}", self.unidad, if al_cuadrado { "²" } else { "" });
        if self.coma { t.replacen('.', ",", 1) } else { t }
    }
}
/// Lo que mide, en la unidad de la escala: lo largo, o un área y su perímetro. En puntos del documento.
pub(super) fn valores(v: &[(f64, f64)], clase: Clase, e: &Escala) -> (f64, f64) {
    let l = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) * e.por_punto;
    if clase != Clase::Area {
        return (v.windows(2).map(|t| l(t[0], t[1])).sum(), 0.0);
    }
    let lados = || (0..v.len()).map(|i| (v[i], v[(i + 1) % v.len()]));
    let o = v[0];
    let a = lados().map(|(p, q)| (p.0 - o.0) * (q.1 - o.1) - (q.0 - o.0) * (p.1 - o.1)).sum::<f64>().abs() / 2.0 * e.por_punto * e.por_punto;
    (a, lados().map(|(a, b)| l(a, b)).sum())
}
/// Lo mismo, escrito. De un recorrido, también sus tramos si no son muchos.
pub(super) fn medidas(v: &[(f64, f64)], clase: Clase, e: &Escala) -> Vec<String> {
    let (a, b) = valores(v, clase, e);
    let mut sale = vec![e.escribe(a, clase == Clase::Area)];
    match clase {
        Clase::Area => sale.push(e.escribe(b, false)),
        Clase::Recorrido if (3..=12).contains(&v.len()) => {
            sale.push(v.windows(2).map(|t| e.escribe(valores(t, Clase::Distancia, e).0, false)).collect::<Vec<_>>().join(" + "));
        }
        _ => {}
    }
    sale
}
/// Lo que suman varias medidas: lo largo de unas y lo que encierran otras, en la unidad de la primera de cada clase. Nada de lo que no
/// haya, ni de lo que no se puede sumar.
pub fn totales<'a>(v: impl Iterator<Item = (Clase, &'a (f64, Escala))> + Clone) -> [Option<String>; 2] {
    [false, true].map(|area| {
        let mut v = v.clone().filter(|m| (m.0 == Clase::Area) == area).map(|m| m.1);
        let (a, e) = v.next()?;
        let metros = |u: &str| unidad(u).map(|u| if area { u.1 * u.1 } else { u.1 });
        let mut s = *a;
        for (b, o) in v {
            s += if o.unidad == e.unidad { *b } else { b * metros(&o.unidad)? / metros(&e.unidad)? };
        }
        Some(e.escribe(s, area))
    })
}
/// Lo que se va diciendo mientras se mide: el tramo que se lleva y lo que va sumando o encerrando. De un `cuadro`, sus dos lados.
pub fn midiendo(doc: &Doc, pagina: usize, clase: Clase, p: &[Punto], cuadro: bool, e: &Escala) -> Option<String> {
    let s = sobre(doc, pagina)?;
    let v: Vec<(f64, f64)> = p.iter().map(|p| s.punto(*p)).collect();
    let n = v.len();
    let largo = |i: usize| e.escribe(valores(&v[i..i + 2], Clase::Distancia, e).0, false);
    Some(match clase {
        _ if n < 2 => return None,
        // aún no se ha movido del último punto: solo lo que ya hay
        _ if v[n - 2] == v[n - 1] => return (n > if clase == Clase::Area { 3 } else { 2 }).then(|| medidas(&v[..n - 1], clase, e)[0].clone()),
        Clase::Area if cuadro && n == 4 => format!("{} × {} · {}", largo(0), largo(1), medidas(&v, clase, e)[0]),
        Clase::Area if n > 2 => format!("{} · {}", largo(n - 2), medidas(&v, clase, e)[0]),
        Clase::Recorrido if n > 2 => format!("+ {} = {}", largo(n - 2), medidas(&v, clase, e)[0]),
        _ => largo(n - 2),
    })
}
/// Lo mismo, para decirlo mientras se está midiendo. Nada si aún faltan puntos.
pub fn medida(doc: &Doc, pagina: usize, clase: Clase, p: &[Punto], e: &Escala) -> Option<String> {
    let s = sobre(doc, pagina)?;
    let v: Vec<(f64, f64)> = p.iter().map(|p| s.punto(*p)).collect();
    (v.len() > if clase == Clase::Area { 2 } else { 1 }).then(|| medidas(&v, clase, e).join("\n"))
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn numeros_a_mano() {
        for (t, v) in [("5,20", 5.2), ("5.2", 5.2), ("1.234,5", 1234.5), ("1,234.5", 1234.5), (" 1 200 ", 1200.0)] {
            assert_eq!(numero(t), Some(v), "{t}");
        }
        for t in ["", "0", "-3", "1e5", "a", "1.2.3"] {
            assert_eq!(numero(t), None, "{t}");
        }
        assert_eq!(unidad(" Metros ").map(|u| u.0), Some("m"));
    }
}
