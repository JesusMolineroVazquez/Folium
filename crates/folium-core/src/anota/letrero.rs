//! Escribir encima de cualquier página, como con una máquina: el nombre, la fecha o una cruz en un papel que no es un formulario.
use super::*;
use crate::formulario::{parte, Escritura, Letra, BAJA, PASO};

/// El cuerpo de la letra, si no se dice otro.
pub const CUERPO: f32 = 12.0;

/// La primera letra que no se puede escribir: están las de las lenguas de Europa occidental.
pub fn sin_letra(t: &str) -> Option<char> {
    const MAS: &str = "€‚ƒ„…†‡ˆ‰Š‹ŒŽ‘’“”•–—˜™š›œžŸ";
    t.chars().find(|c| !(c.is_whitespace() || (' '..='~').contains(c) || ('\u{A1}'..='ÿ').contains(c) || MAS.contains(*c)))
}
/// ¿Es un texto suelto? Los que llevan marco, fondo o una línea que los señala son de otro programa, y se quedan como están.
pub(super) fn es(doc: &Doc, d: &Dict) -> bool {
    let sin_marco = doc.at(d, "BS").as_dict().is_some_and(|b| doc.at(b, "W").num() == Some(0.0));
    let liso = doc.at(d, "C").as_array().is_none_or(|a| a.is_empty());
    !d.has("CL") && liso && (a_maquina(doc, d) || sin_marco)
}
/// Se hace más ancho según se escribe. Los demás tienen un ancho, y lo que no cabe pasa al renglón siguiente.
fn a_maquina(doc: &Doc, d: &Dict) -> bool {
    doc.at(d, "IT").is_name("FreeTextTypeWriter") || doc.at(d, "IT").is_name("FreeTextTypewriter")
}
/// De qué color es y cuánto mide su letra, en puntos del documento.
pub(super) fn letra(doc: &Doc, d: &Dict) -> ([u8; 3], f64) {
    let l = Letra::de(doc, d);
    let c: Vec<f64> = l.color.split(' ').filter_map(|v| v.parse().ok()).collect();
    (color(&c).unwrap_or_default(), if l.cuerpo > 0.0 { l.cuerpo } else { CUERPO as f64 })
}
fn da(c: [u8; 3], cuerpo: f64) -> Obj {
    texto(&format!("{} /Helv {} Tf", tinta(c, "rg").trim_end(), n(cuerpo)))
}
/// Lo vuelve a escribir con lo que dice su diccionario, desde la misma esquina de arriba.
pub(super) fn rehace(obra: &mut Obra, s: &Sobre, d: &Dict) -> Option<Dict> {
    let doc = obra.doc;
    let r = doc.caja(d, "Rect")?.con(&s.a_pantalla);
    let (c, k) = letra(doc, d);
    let dice = doc.at(d, "Contents").as_str().map(renglones)?;
    let (pw, ph, _) = medidas_de(doc, &s.p);
    let (pw, ph) = (pw / s.escala, ph / s.escala);
    let aire = k * 0.15;
    let e = Escritura::corriente(doc, obra, "Helvetica");
    let (x, y) = (r.x0 / s.escala, r.y0 / s.escala);
    // ni los que crecen se salen de la página
    let hay = if a_maquina(doc, d) { (pw - x).max(pw * 0.1) } else { r.w() / s.escala };
    let v = parte(&e, &dice, (hay - 2.0 * aire).max(k) / k);
    let w = if a_maquina(doc, d) { v.iter().map(|r| e.ancho(r.trim_end())).fold(0.3, f64::max) * k + 2.0 * aire } else { hay };
    let h = v.len() as f64 * k * PASO + 2.0 * aire;
    let (x, y) = (x.min(pw - w).max(0.0), y.min(ph - h).max(0.0));
    let mut t = format!("BT {}/{} {} Tf {} TL {} {} Td\n", tinta(c, "rg"), e.nombre, n(k), n(k * PASO), n(aire), n(h - aire - k * (PASO - BAJA)));
    for (i, r) in v.iter().enumerate() {
        if i > 0 {
            t.push_str("T* ");
        }
        e.pinta(&mut t, r.trim_end());
    }
    t.push_str("ET\n");
    quita_aspecto(obra, d);
    let ap = aspecto(obra, &Rect::new(0.0, 0.0, w, h), Some(&s.de_pie()), false, t);
    con_letra(obra, &ap, &e, false);
    // las letras de colores dirían lo de antes
    let mut d = Dict::from_vec(d.iter().filter(|(k, _)| !matches!(&***k, b"RC" | b"DS")).map(|(k, v)| (k.clone(), v.clone())).collect());
    d.set("DA", da(c, k));
    d.set("Rect", en_papel(&Rect::new(x * s.escala, y * s.escala, (x + w) * s.escala, (y + h) * s.escala).con(&s.al_papel)));
    Some((**con_aspecto(d, ap).as_dict()?).clone())
}
/// Escribe algo con el primer renglón a la altura de (x, y), y empezando ahí. `e.grosor` es lo que mide la letra.
pub fn pon_texto(doc: &Doc, pagina: usize, x: f32, y: f32, contenido: &str, e: &Estilo) -> Option<Hecho> {
    let s = sobre(doc, pagina)?;
    if contenido.trim().is_empty() {
        return None;
    }
    let k = if e.grosor > 0.0 { e.grosor } else { CUERPO };
    let y = y - k * (0.15 + PASO as f32 / 2.0);
    let mut d = comun("FreeText", &s.p, &s.caja([x, y, x + k, y + k]), e);
    // aquí /C sería el color del fondo
    d = Dict::from_vec(d.iter().filter(|(k, _)| &***k != b"C").map(|(k, v)| (k.clone(), v.clone())).collect());
    d.set("IT", Obj::name("FreeTextTypeWriter"));
    d.set("BS", Obj::Dict(Arc::new(dic! { "W": Obj::Int(0) })));
    d.set("DA", da(e.color, k as f64 / s.escala));
    d.set("Contents", texto(contenido));
    if let Some(g) = doc.resolve(&s.p.rotate).int().filter(|g| g % 360 != 0) {
        d.set("Rotate", Obj::Int(g.rem_euclid(360)));
    }
    let mut obra = Obra::nueva(doc);
    let d = rehace(&mut obra, &s, &d)?;
    pon(obra, pagina, Obj::Dict(Arc::new(d)))
}
/// Lo lleva a otro cuadro: la letra crece o mengua con él.
pub(super) fn lleva(obra: &mut Obra, s: &Sobre, d: &Dict, r: &Rect) -> Option<Dict> {
    let doc = obra.doc;
    let antes = doc.caja(d, "Rect")?.con(&s.a_pantalla);
    let ahora = r.con(&s.a_pantalla);
    let (c, k) = letra(doc, d);
    let f = ahora.w() / antes.w().max(1e-9);
    let mut d = d.clone();
    d.set("DA", da(c, if (f - 1.0).abs() < 1e-3 { k } else { (k * f).clamp(1.0, 500.0) }));
    d.set("Rect", en_papel(r));
    rehace(obra, s, &d)
}
/// Le cambia el color.
pub(super) fn pinta(obra: &mut Obra, s: &Sobre, d: &Dict, c: [u8; 3]) -> Option<Dict> {
    let mut d = d.clone();
    d.set("DA", da(c, letra(obra.doc, &d).1));
    rehace(obra, s, &d)
}
