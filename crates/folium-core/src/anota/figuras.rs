//! Flechas, recuadros, nubes de revisión y medidas. Cada una guarda por dónde pasa, y de ahí sale siempre su dibujo.
use super::medidas::{medidas, Escala};
use super::*;
use crate::formulario::Escritura;

/// Lo que mide la letra de una medida, en gruesos de su línea.
pub const LETRA: f32 = 9.0;

/// De qué clase es una línea, un cuadro o un polígono. Solo lo es si al volver a dibujarlo saldría lo mismo: lo que lleve relleno,
/// guiones u otras puntas es de otro programa, y se queda como está.
pub(super) fn clase(doc: &Doc, d: &Dict, sub: &[u8]) -> Clase {
    let lleno = doc.at(d, "IC").as_array().is_some_and(|a| !a.is_empty());
    let guiones = doc.at(d, "BS").as_dict().is_some_and(|b| doc.at(b, "S").is_name("D"));
    let nube = doc.at(d, "BE").as_dict().is_some_and(|b| doc.at(b, "S").is_name("C"));
    let medida = doc.at(d, "Measure").as_dict().is_some();
    let puntas: Vec<Obj> = doc.at(d, "LE").as_array().map(|a| a.iter().map(|o| doc.resolve(o)).collect()).unwrap_or_default();
    let punta = |s: [&str; 2]| matches!(&puntas[..], [a, b] if a.is_name(s[0]) && b.is_name(s[1]));
    let suelta = doc.at(d, "LL").num().is_none_or(|l| l == 0.0);
    match sub {
        _ if guiones || lleno => Clase::Otra,
        b"Line" if medida && suelta && punta(["Butt", "Butt"]) => Clase::Distancia,
        b"Line" if !medida && suelta && punta(["None", "OpenArrow"]) => Clase::Flecha,
        b"Square" if nube => Clase::Nube,
        b"Square" => Clase::Recuadro,
        b"Polygon" if medida && !nube => Clase::Area,
        b"PolyLine" if medida && (puntas.is_empty() || punta(["None", "None"]) || punta(["Butt", "Butt"])) => Clase::Recorrido,
        _ => Clase::Otra,
    }
}
/// Por dónde pasa, en puntos del documento: los dos extremos, las cuatro esquinas o los vértices.
pub(super) fn puntos(doc: &Doc, clase: Clase, d: &Dict) -> Option<Vec<(f64, f64)>> {
    let pares = |k: &str| doc.nums(d.get(k)).map(|v| v.as_chunks::<2>().0.iter().map(|p| (p[0], p[1])).collect::<Vec<_>>());
    match clase {
        Clase::Flecha | Clase::Distancia => pares("L").filter(|v| v.len() == 2),
        Clase::Area => pares("Vertices").filter(|v| v.len() > 2),
        Clase::Recorrido => pares("Vertices").filter(|v| v.len() > 1),
        Clase::Recuadro | Clase::Nube => {
            let r = doc.caja(d, "Rect")?;
            let q = doc.nums(d.get("RD")).filter(|v| v.len() == 4).unwrap_or(vec![0.0; 4]);
            let (x0, y0, x1, y1) = (r.x0 + q[0], r.y0 + q[3], r.x1 - q[2], r.y1 - q[1]);
            (x1 > x0 && y1 > y0).then(|| vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
        }
        _ => None,
    }
}
/// Las líneas de una figura que pasa por esos puntos. De un recuadro o una nube bastan dos esquinas; un área con menos de tres puntos
/// aún no está cerrada.
pub fn lineas(clase: Clase, p: &[Punto], grosor: f32) -> Vec<Vec<Punto>> {
    let (Some(a), Some(b)) = (p.first(), p.last()) else { return vec![] };
    let largo = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-6);
    let u = [(b[0] - a[0]) / largo, (b[1] - a[1]) / largo];
    match clase {
        Clase::Flecha => {
            let l = (grosor * 5.0).min(largo * 0.6);
            let (x, y) = (b[0] - u[0] * l, b[1] - u[1] * l);
            let k = l * 0.5;
            vec![vec![*a, *b], vec![[x - u[1] * k, y + u[0] * k], *b, [x + u[1] * k, y - u[0] * k]]]
        }
        Clase::Distancia => {
            let k = grosor * 4.0;
            let tope = |p: &Punto| vec![[p[0] - u[1] * k, p[1] + u[0] * k], [p[0] + u[1] * k, p[1] - u[0] * k]];
            vec![vec![*a, *b], tope(a), tope(b)]
        }
        // con un tope en cada extremo, a escuadra con su tramo
        Clase::Recorrido => {
            let tope = |p: &Punto, q: &Punto| {
                let l = (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-6);
                let (x, y) = ((q[0] - p[0]) / l * grosor * 4.0, (q[1] - p[1]) / l * grosor * 4.0);
                vec![[p[0] - y, p[1] + x], [p[0] + y, p[1] - x]]
            };
            let n = p.len();
            if n < 2 { vec![p.to_vec()] } else { vec![p.to_vec(), tope(a, &p[1]), tope(b, &p[n - 2])] }
        }
        Clase::Area if p.len() > 2 => vec![p.iter().chain([a]).copied().collect()],
        Clase::Recuadro | Clase::Nube => {
            let c = p.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |c, p| [c[0].min(p[0]), c[1].min(p[1]), c[2].max(p[0]), c[3].max(p[1])]);
            let v = [[c[0], c[1]], [c[2], c[1]], [c[2], c[3]], [c[0], c[3]], [c[0], c[1]]];
            if clase == Clase::Recuadro { vec![v.to_vec()] } else { v.windows(2).flat_map(|l| bultos(l[0], l[1], bulto(c, grosor))).collect() }
        }
        _ => vec![p.to_vec()],
    }
}
/// Lo que mide cada bulto de una nube de ese tamaño.
fn bulto(c: [f32; 4], grosor: f32) -> f32 {
    (((c[2] - c[0]) * (c[3] - c[1])).sqrt() / 6.0).clamp(grosor * 7.0, grosor * 20.0)
}
/// Un lado de la nube: arcos seguidos hacia fuera, que es a la izquierda de quien da la vuelta.
fn bultos(a: Punto, b: Punto, d: f32) -> impl Iterator<Item = Vec<Punto>> {
    const TROZOS: usize = 8;
    /// Lo que abre cada arco a un lado y a otro.
    const ABRE: f32 = 1.15;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let n = ((dx.hypot(dy) / d).round() as usize).clamp(1, 500);
    let (ux, uy) = (dx / n as f32, dy / n as f32);
    (0..n).map(move |i| {
        let punto = |k: usize| {
            let g = ABRE * (2.0 * k as f32 / TROZOS as f32 - 1.0);
            let (s, f) = (0.5 + g.sin() / ABRE.sin() / 2.0, (g.cos() - ABRE.cos()) / ABRE.sin() / 2.0);
            [a[0] + (i as f32 + s) * ux + f * uy, a[1] + (i as f32 + s) * uy - f * ux]
        };
        (0..=TROZOS).map(punto).collect()
    })
}

/// Vuelve a dibujar una figura con lo que dice su diccionario, y le pone el sitio que ocupa.
pub(super) fn rehace(obra: &mut Obra, s: &Sobre, d: &Dict) -> Option<Dict> {
    let doc = obra.doc;
    let clase = clase(doc, d, doc.at(d, "Subtype").as_name()?);
    let v = puntos(doc, clase, d)?;
    let g = grosor(doc, d);
    let c = color(&doc.nums(d.get("C")).unwrap_or_default()).unwrap_or_default();
    let pantalla: Vec<Punto> = v.iter().map(|p| s.a_pantalla.ap(p.0, p.1)).map(|p| [p.0 as f32, p.1 as f32]).collect();
    let mut caja = Rect::NADA;
    let mut t = tinta(c, "RG");
    let _ = writeln!(t, "{} w 1 J {} j", n(g), if clase == Clase::Recuadro { 0 } else { 1 });
    if clase == Clase::Area {
        // lo de dentro, apenas teñido: así se ve de un vistazo qué está medido
        let _ = write!(t, "q /S gs {}", tinta(c, "rg"));
        for (i, p) in v.iter().enumerate() {
            let _ = write!(t, "{} {} {} ", n(p.0), n(p.1), if i == 0 { "m" } else { "l" });
        }
        t.push_str("h f Q\n");
    }
    for l in lineas(clase, &pantalla, (g * s.escala) as f32) {
        let l: Vec<(f64, f64)> = l.iter().map(|p| s.punto(*p)).collect();
        l.iter().for_each(|p| caja.mas(p.0, p.1));
        if clase == Clase::Nube {
            curva(&mut t, &l);
        } else {
            for (i, p) in l.iter().enumerate() {
                let _ = write!(t, "{} {} {} ", n(p.0), n(p.1), if i == 0 { "m" } else { "l" });
            }
            t.push_str(if l.first() == l.last() { "h\n" } else { "\n" });
        }
    }
    t.push_str("S\n");
    let k = g / 2.0;
    let mut caja = Rect::new(caja.x0 - k, caja.y0 - k, caja.x1 + k, caja.y1 + k);
    let mut d = d.clone();
    let mut letra = None;
    match clase {
        Clase::Recuadro | Clase::Nube => {
            let (a, b) = (v[0], v[2]);
            d.set("RD", reales([a.0 - caja.x0, caja.y1 - b.1, caja.x1 - b.0, a.1 - caja.y0]));
        }
        Clase::Distancia | Clase::Area | Clase::Recorrido => {
            let m = medidas(&v, clase, &Escala::de_medida(doc, &doc.at(&d, "Measure"))?);
            let e = Escritura::corriente(doc, obra, "Helvetica");
            rotulo(&mut t, &mut caja, &e, s, clase, &v, &m[0], g, c);
            d.set("Contents", texto(&m.join("\n")));
            letra = Some(e);
        }
        _ => {}
    }
    quita_aspecto(obra, &d);
    let ap = aspecto(obra, &caja, None, false, t);
    if let Some(e) = letra {
        con_letra(obra, &ap, &e, clase == Clase::Area);
    }
    d.set("Rect", en_papel(&caja));
    Some((**con_aspecto(d, ap).as_dict()?).clone())
}
/// Escribe cuánto mide encima de su línea, o en medio de su área, sobre un papelito para que se lea.
#[allow(clippy::too_many_arguments)]
fn rotulo(t: &mut String, caja: &mut Rect, e: &Escritura, s: &Sobre, clase: Clase, v: &[(f64, f64)], dice: &str, g: f64, c: [u8; 3]) {
    let k = g * LETRA as f64;
    let (w, h) = ((e.ancho(dice) + 0.5) * k, k * 1.3);
    let pie = s.de_pie();
    // de un recorrido, en su tramo más largo
    let largo = |t: &&[(f64, f64)]| (t[0].0 - t[1].0).hypot(t[0].1 - t[1].1);
    let v = if clase == Clase::Recorrido { v.windows(2).max_by(|a, b| largo(a).total_cmp(&largo(b))).unwrap_or(v) } else { v };
    let (centro, giro, sube) = if clase != Clase::Area {
        // a lo largo de la línea y sin quedar boca abajo
        let Some(al_reves) = pie.inv() else { return };
        let u = al_reves.vec(v[1].0 - v[0].0, v[1].1 - v[0].1);
        let mut a = u.1.atan2(u.0);
        if a > std::f64::consts::FRAC_PI_2 + 1e-6 {
            a -= std::f64::consts::PI;
        } else if a < -std::f64::consts::FRAC_PI_2 + 1e-6 {
            a += std::f64::consts::PI;
        }
        (((v[0].0 + v[1].0) / 2.0, (v[0].1 + v[1].1) / 2.0), a, h / 2.0 + g * 1.5)
    } else {
        (en_medio(v), 0.0, 0.0)
    };
    let (sen, cos) = giro.sin_cos();
    let m = M::tras(0.0, sube).por(&M::new(cos, sen, -sen, cos, 0.0, 0.0)).por(&pie).por(&M::tras(centro.0, centro.1));
    let _ = writeln!(t, "q {} {} {} {} {} {} cm 1 g {} {} {} {} re f", n(m.a), n(m.b), n(m.c), n(m.d), n(m.e), n(m.f), n(-w / 2.0), n(-h / 2.0), n(w), n(h));
    let _ = write!(t, "{}BT /{} {} Tf {} {} Td ", tinta(c, "rg"), e.nombre, n(k), n(k * 0.25 - w / 2.0), n(-k * 0.35));
    e.pinta(t, dice);
    t.push_str("ET Q\n");
    for p in [(-w, -h), (w, -h), (w, h), (-w, h)] {
        let p = m.ap(p.0 / 2.0, p.1 / 2.0);
        caja.mas(p.0, p.1);
    }
}
/// El centro de un polígono; si no encierra nada, el de sus puntos.
fn en_medio(v: &[(f64, f64)]) -> (f64, f64) {
    let (o, mut a, mut x, mut y) = (v[0], 0.0, 0.0, 0.0);
    for i in 0..v.len() {
        let (p, q) = (v[i], v[(i + 1) % v.len()]);
        let (p, q) = ((p.0 - o.0, p.1 - o.1), (q.0 - o.0, q.1 - o.1));
        let k = p.0 * q.1 - q.0 * p.1;
        (a, x, y) = (a + k, x + (p.0 + q.0) * k, y + (p.1 + q.1) * k);
    }
    if a.abs() > 1e-9 {
        (o.0 + x / (3.0 * a), o.1 + y / (3.0 * a))
    } else {
        let n = v.len() as f64;
        (v.iter().map(|p| p.0).sum::<f64>() / n, v.iter().map(|p| p.1).sum::<f64>() / n)
    }
}

/// Pone una flecha de un punto a otro, o un recuadro o una nube con esas esquinas.
pub fn figura(doc: &Doc, pagina: usize, clase: Clase, p: &[Punto], e: &Estilo) -> Option<Hecho> {
    nueva(doc, pagina, clase, p, None, e)
}
/// Mide de un punto a otro, o lo que encierran varios, y lo deja escrito.
pub fn mide(doc: &Doc, pagina: usize, clase: Clase, p: &[Punto], escala: &Escala, e: &Estilo) -> Option<Hecho> {
    nueva(doc, pagina, clase, p, Some(escala), e)
}
fn nueva(doc: &Doc, pagina: usize, clase: Clase, p: &[Punto], escala: Option<&Escala>, e: &Estilo) -> Option<Hecho> {
    let s = sobre(doc, pagina)?;
    let v: Vec<(f64, f64)> = p.iter().map(|p| s.punto(*p)).collect();
    let (a, b) = (v.first()?, v.last()?);
    let g = e.grosor.max(0.1) as f64 / s.escala;
    // lo que se hace sin querer al tocar no se pone
    let lejos = |a: &(f64, f64), b: &(f64, f64)| (a.0 - b.0).hypot(a.1 - b.1) > 2.0 * g;
    let mut r = Rect::NADA;
    v.iter().for_each(|p| r.mas(p.0, p.1));
    let sub = match clase {
        Clase::Flecha | Clase::Distancia => (v.len() == 2 && lejos(a, b)).then_some("Line"),
        Clase::Recuadro | Clase::Nube => (r.w() > 2.0 * g && r.h() > 2.0 * g).then_some("Square"),
        Clase::Area => (v.len() > 2 && r.w() > 0.0 && r.h() > 0.0).then_some("Polygon"),
        Clase::Recorrido => (v.len() > 1 && r.w().hypot(r.h()) > 2.0 * g).then_some("PolyLine"),
        _ => None,
    }?;
    if clase.mide() != escala.is_some() {
        return None;
    }
    let mut d = comun(sub, &s.p, &r, e);
    d.set("BS", Obj::Dict(Arc::new(dic! { "W": Obj::Real(n(g)), "S": Obj::name("S") })));
    let extremos = || reales([a.0, a.1, b.0, b.1]);
    let puntas = |a: &str, b: &str| Obj::Array(Arc::new(vec![Obj::name(a), Obj::name(b)]));
    match clase {
        Clase::Flecha => {
            d.set("L", extremos());
            d.set("LE", puntas("None", "OpenArrow"));
            d.set("IT", Obj::name("LineArrow"));
        }
        Clase::Distancia => {
            d.set("L", extremos());
            d.set("LE", puntas("Butt", "Butt"));
            d.set("IT", Obj::name("LineDimension"));
            d.set("Cap", Obj::Bool(true));
        }
        Clase::Area => {
            d.set("Vertices", reales(v.iter().flat_map(|p| [p.0, p.1])));
            d.set("IT", Obj::name("PolygonDimension"));
        }
        Clase::Recorrido => {
            d.set("Vertices", reales(v.iter().flat_map(|p| [p.0, p.1])));
            d.set("LE", puntas("Butt", "Butt"));
            d.set("IT", Obj::name("PolyLineDimension"));
        }
        Clase::Nube => d.set("BE", Obj::Dict(Arc::new(dic! { "S": Obj::name("C"), "I": Obj::Int(1) }))),
        _ => {}
    }
    if let Some(e) = escala {
        d.set("Measure", e.objeto(s.escala));
    }
    let mut obra = Obra::nueva(doc);
    let d = rehace(&mut obra, &s, &d)?;
    pon(obra, pagina, Obj::Dict(Arc::new(d)))
}
/// Con uno de sus puntos en otro sitio.
pub(super) fn mueve_punto(obra: &mut Obra, s: &Sobre, d: &Dict, cual: usize, a: Punto) -> Option<Dict> {
    let doc = obra.doc;
    let clase = clase(doc, d, doc.at(d, "Subtype").as_name()?);
    let k = match clase {
        Clase::Flecha | Clase::Distancia => "L",
        Clase::Area | Clase::Recorrido => "Vertices",
        _ => return None,
    };
    let mut v = puntos(doc, clase, d)?;
    *v.get_mut(cual)? = s.punto(a);
    if v.iter().all(|p| *p == v[0]) {
        return None;
    }
    let mut d = d.clone();
    d.set(k, reales(v.iter().flat_map(|p| [p.0, p.1])));
    rehace(obra, s, &d)
}
/// La lleva de un cuadro a otro con todo lo que dice por dónde pasa. Si solo se mueve, su dibujo vale; si cambia de medida, se hace otro.
pub(super) fn lleva(obra: &mut Obra, s: &Sobre, d: &Dict, antes: &Rect, r: &Rect) -> Option<Dict> {
    let (kx, ky) = (r.w() / antes.w().max(1e-9), r.h() / antes.h().max(1e-9));
    let mut d = d.clone();
    for k in ["L", "Vertices"] {
        if let Some(v) = obra.doc.nums(d.get(k)) {
            d.set(k, reales(v.as_chunks::<2>().0.iter().flat_map(|p| [r.x0 + (p[0] - antes.x0) * kx, r.y0 + (p[1] - antes.y0) * ky])));
        }
    }
    d.set("Rect", en_papel(r));
    if (kx - 1.0).abs() < 1e-3 && (ky - 1.0).abs() < 1e-3 {
        return Some(d);
    }
    rehace(obra, s, &d)
}
