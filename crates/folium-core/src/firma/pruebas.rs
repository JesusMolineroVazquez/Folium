//! Firmar y comprobar, con una clave hecha para estas pruebas que no sirve para nada más.
use super::*;
use crate::data::Data;
use crate::{anota, formulario};

const CERT: &str = "\
    308201ba3082012302145bd9644c9ff898b982276c239b48dd53e29b790b300d06092a864886f70d01010b0500301b3119301706035504030c104669726d612064\
    6520707275656261733020170d3237303130323030343635385a180f32313236313230393030343635385a301b3119301706035504030c104669726d6120646520\
    7072756562617330819f300d06092a864886f70d010101050003818d0030818902818100b94e028d6b7c9dec650878bcfc6ba785b81b77de63da3ff84e0a51f9be\
    b7123cceee6de814653e0c3253bd90f9b964a1432c0c48c8d0822458a60f36991f8239b0f312602f2c72391a8a15e4fd8bac7c80a6cf4466484ee81c0c359725c1\
    652b500d96f4b7b8796841ac97ceba6dc96d429619c9190171f42604ff9cb7bc06db0203010001300d06092a864886f70d01010b050003818100b12920af09a31c\
    5263b976e3d7068a3bb4c1a26ef8cc50f7cf7fc37eee118dc350f71a6d2e346dfbceb6b415be4150da348812aaef46319d39995acc10e4f702a393e6c799c3fa6e\
    0e5accd24f087aed6a85590f1c685b68cdf3d4e46994500e93be877090d48b310db4f1bb5a427b9a6b80f96f75c74c9f92b14e839b1d6461\
";
/// La clave privada, que en las aplicaciones no se ve nunca.
const SECRETO: &str = "\
    8927d083d4573c9cc87b68c2992325afb801bccb82a4fc4c519719edfcd78c4c2dee14b37ec52113edfc4587950f40088cab81bc2dc7074cd7c0b1e9fb9472d1f6\
    2e039d8d25eabec88a0e36761506c9acadc335a3021ff87b8e4996470428ea4bc7ec03f13b86b447205ecbce13d315ff27ddb09d01db9f7880bc30c30e0841\
";
fn hex(s: &str) -> Vec<u8> {
    s.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap()).collect()
}
/// RSA con el relleno de siempre.
fn firma_rsa(resumen: &[u8]) -> Vec<u8> {
    let cert = hex(CERT);
    let n = cert.windows(4).position(|v| v == [2, 0x81, 0x81, 0]).unwrap() + 4;
    let t = der::pon(der::SECUENCIA, &[&der::pon(der::SECUENCIA, &[&der::pon(der::OID, &[cert::oid::SHA256]), &der::pon(der::NULO, &[])]), &der::pon(der::BYTES, &[resumen])]);
    let m = [&[0, 1][..], &vec![255; 125 - t.len()], &[0], &t].concat();
    num::eleva(&m, &hex(SECRETO), &cert[n..n + 128]).unwrap()
}
fn documento() -> Vec<u8> {
    let objetos = [
        "<</Type/Catalog/Pages 2 0 R>>",
        "<</Type/Pages/Count 2/Kids[3 0 R 4 0 R]/MediaBox[0 0 200 200]>>",
        "<</Type/Page/Parent 2 0 R/Contents 5 0 R>>",
        "<</Type/Page/Parent 2 0 R/Rotate 90>>",
        "<</Length 20>>stream\n1 0 0 rg 0 0 50 50 re\nendstream",
    ];
    let mut d = b"%PDF-1.7\n".to_vec();
    let mut t = String::from("xref\n0 6\n0000000000 65535 f \n");
    for (i, o) in objetos.iter().enumerate() {
        t += &format!("{:010} 00000 n \n", d.len());
        d.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let x = d.len();
    d.extend_from_slice(format!("{t}trailer<</Root 1 0 R/Size 6>>\nstartxref\n{x}\n%%EOF\n").as_bytes());
    d
}
fn abre(d: &[u8]) -> Doc {
    Doc::open(Data::Vec(d.to_vec()), b"").unwrap()
}
fn firmado(d: &[u8], sitio: Option<(usize, [f32; 4])>) -> Vec<u8> {
    let doc = abre(d);
    let cadena = [hex(CERT)];
    let p = Pedido { cadena: &cadena, sitio, letrero: "Firmado por\nalguien", motivo: "Por sí", lugar: "Aquí", hora: 1_798_934_399, huso: -90, ..Default::default() };
    let f = prepara(&doc, &p).unwrap();
    assert!(prepara(&doc, &p).unwrap().acaba(&[7; 128]).is_err());
    let s = firma_rsa(&f.resumen());
    let cola = f.acaba(&s).unwrap();
    assert!(!doc.puede_deshacer() && doc.cola(0).is_empty() && !hay(&doc));
    [d, &cola].concat()
}

#[test]
fn ida_y_vuelta() {
    let d = documento();
    let uno = firmado(&d, Some((1, [20.0, 20.0, 120.0, 60.0])));
    assert!(uno.starts_with(&d));
    let doc = abre(&uno);
    let f = &firmas(&doc)[0];
    assert_eq!((f.estado, f.despues, f.pagina, f.hasta), (Estado::Intacta, Despues::Nada, Some(1), uno.len()));
    assert_eq!((&f.quien[..], &f.motivo[..], &f.lugar[..], f.hora), ("Firma de pruebas", "Por sí", "Aquí", Some(1_798_934_399)));
    let c = &formulario::campos(&doc, 1)[0];
    assert_eq!(c.tipo, formulario::Tipo::Firma { firmada: true });
    assert!(c.caja.iter().zip([20.0, 20.0, 120.0, 60.0]).all(|(a, b)| (a - b).abs() < 0.01), "{c:?}");

    // firmar encima no estropea la de antes
    let dos = firmado_encima(&uno);
    let v = firmas(&abre(&dos));
    assert_eq!(v.iter().map(|f| (&f.campo[..], f.estado, f.despues)).collect::<Vec<_>>(), [("Firma1", Estado::Intacta, Despues::Encima), ("Firma2", Estado::Intacta, Despues::Nada)]);
}
fn firmado_encima(d: &[u8]) -> Vec<u8> {
    let doc = abre(d);
    let cadena = [hex(CERT)];
    let f = prepara(&doc, &Pedido { cadena: &cadena, ..Default::default() }).unwrap();
    let s = firma_rsa(&f.resumen());
    [d, &f.acaba(&s).unwrap()].concat()
}
#[test]
fn lo_que_pasa_despues() {
    let d = firmado(&documento(), None);
    // una nota se pone encima
    let doc = abre(&d);
    anota::pon_nota(&doc, 0, 10.0, 10.0, "hola", &Default::default()).unwrap();
    let con = [&d[..], &doc.cola(0)].concat();
    let f = &firmas(&abre(&con))[0];
    assert_eq!((f.estado, f.despues), (Estado::Intacta, Despues::Encima));
    // otro contenido, no
    for o in ["5 0 obj\n<</Length 20>>stream\n0 1 0 rg 0 0 50 50 re\nendstream\nendobj\n", "3 0 obj\n<</Type/Page/Parent 2 0 R/Contents 5 0 R/Rotate 180>>\nendobj\n", "2 0 obj\n<</Type/Pages/Count 1/Kids[3 0 R]/MediaBox[0 0 200 200]>>\nendobj\n"] {
        let x = d.len() + o.len();
        let antes = String::from_utf8_lossy(&d[d.len() - 40..]).split("startxref\n").nth(1).unwrap().split('\n').next().unwrap().to_string();
        let raiz = "1 0 R";
        let t = format!("{o}xref\n{} 1\n{:010} 00000 n \ntrailer<</Root {raiz}/Size 99/Prev {antes}>>\nstartxref\n{x}\n%%EOF\n", &o[..1], d.len());
        let con = [&d[..], t.as_bytes()].concat();
        let f = &firmas(&abre(&con))[0];
        assert_eq!((f.estado, f.despues), (Estado::Intacta, Despues::Paginas), "{o}");
    }
}
#[test]
fn estropeadas() {
    let d = firmado(&documento(), None);
    let de = find(&d, b"/Contents<", 0).unwrap() + 10;
    // la firma entera, sin el relleno
    let largo = 2 * (4 + usize::from_str_radix(std::str::from_utf8(&d[de + 4..de + 8]).unwrap(), 16).unwrap());
    let mut buenas = 0;
    for i in 0..3000usize {
        let mut m = d.clone();
        let p = if i % 3 == 0 { i * 7919 % d.len() } else { de + i * 31 % largo };
        m[p] = b"0123456789ABCDEF"[i % 16];
        // el relleno que sobra detrás de la firma no dice nada
        let relleno = de + largo..d.len() - find(&d, b">", de).map_or(0, |f| d.len() - f);
        if m == d || relleno.contains(&p) {
            continue;
        }
        if let Ok(doc) = Doc::open(Data::Vec(m), b"") {
            buenas += firmas(&doc).iter().filter(|f| f.estado == Estado::Intacta).count();
        }
    }
    // solo lo que no se firma ni hace falta para comprobarla
    assert!(buenas < 200, "{buenas}");
}
