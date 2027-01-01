//! Fuentes del sistema, para lo que no cabe llevar dentro: chino, japonés, coreano y otras escrituras.
use super::truetype::TrueType;
use super::Prog;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

fn carpetas() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        let w = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or(PathBuf::from("C:\\Windows"));
        v.push(w.join("Fonts"));
    } else if cfg!(target_os = "android") {
        v.push("/system/fonts".into());
    } else if cfg!(target_os = "macos") {
        for d in ["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "/Library/Fonts"] {
            v.push(d.into());
        }
    } else {
        for d in ["/usr/share/fonts", "/usr/local/share/fonts"] {
            v.push(d.into());
        }
    }
    v
}
/// Nombre del fichero (sin extensión, en minúsculas y sin signos) → dónde está.
fn indice() -> &'static HashMap<String, PathBuf> {
    static T: OnceLock<HashMap<String, PathBuf>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m = HashMap::new();
        let mut pend: Vec<(PathBuf, usize)> = carpetas().into_iter().map(|p| (p, 0)).collect();
        while let Some((d, n)) = pend.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    if n < 4 {
                        pend.push((p, n + 1));
                    }
                } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x.to_ascii_lowercase().as_str(), "ttf" | "otf" | "ttc" | "otc")) {
                    if let Some(s) = p.file_stem().and_then(|s| s.to_str()) {
                        m.entry(limpio(s)).or_insert(p.clone());
                    }
                }
            }
        }
        m
    })
}
fn limpio(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}
fn abre(p: &PathBuf, i: usize) -> Option<Prog> {
    // las que traen CFF se quedan sin su `cmap` al pasar a `Prog::Cff`; por ahora solo TrueType
    let t = TrueType::new(std::fs::read(p).ok()?, i)?;
    (t.cff().is_none() && t.unicode().is_some()).then_some(Prog::Tt(t))
}
/// Las de Windows, que también trae el Mac y que muchos documentos nombran sin llevarlas. Se sabe en qué fichero está cada una y
/// no hace falta mirar qué más hay instalado.
pub fn habitual(familia: &str, negrita: bool, cursiva: bool) -> Option<Prog> {
    let (windows, mac): ([&str; 4], &str) = match familia {
        "arial" => (["arial", "arialbd", "ariali", "arialbi"], "Arial"),
        "timesnewroman" => (["times", "timesbd", "timesi", "timesbi"], "Times New Roman"),
        "couriernew" => (["cour", "courbd", "couri", "courbi"], "Courier New"),
        "verdana" => (["verdana", "verdanab", "verdanai", "verdanaz"], "Verdana"),
        "georgia" => (["georgia", "georgiab", "georgiai", "georgiaz"], "Georgia"),
        "trebuchetms" => (["trebuc", "trebucbd", "trebucit", "trebucbi"], "Trebuchet MS"),
        "calibri" => (["calibri", "calibrib", "calibrii", "calibriz"], "Calibri"),
        "segoeui" => (["segoeui", "segoeuib", "segoeuii", "segoeuiz"], "Segoe UI"),
        _ => return None,
    };
    let estilo = negrita as usize + 2 * cursiva as usize;
    let f = if cfg!(windows) {
        format!("{}.ttf", windows[estilo])
    } else if cfg!(target_os = "macos") {
        format!("Supplemental/{mac}{}.ttf", ["", " Bold", " Italic", " Bold Italic"][estilo])
    } else if cfg!(target_os = "android") {
        return None;
    } else {
        format!("truetype/msttcorefonts/{}{}.ttf", mac.replace(' ', "_"), ["", "_Bold", "_Italic", "_Bold_Italic"][estilo])
    };
    abre(&carpetas()[0].join(f), 0)
}
/// Una fuente instalada que se llame igual.
pub fn por_nombre(n: &str) -> Option<Prog> {
    if n.is_empty() {
        return None;
    }
    let l = limpio(n);
    abre(indice().get(&l).or_else(|| indice().get(&format!("{l}regular")))?, 0)
}
pub fn cjk(orden: &str, serif: bool) -> Option<Prog> {
    let lista: &[(&str, usize)] = match (orden, serif) {
        ("Japan1", true) => &[("msmincho", 0), ("yumin", 0), ("hiraginominchopron", 0), ("notoserifcjkregular", 0)],
        ("Japan1", false) => &[("msgothic", 0), ("yugothr", 0), ("yugothm", 0), ("meiryo", 0)],
        ("GB1", true) => &[("simsun", 0), ("songti", 0)],
        ("GB1", false) => &[("msyh", 0), ("simhei", 0), ("stheitilight", 0)],
        ("CNS1", true) => &[("mingliub", 1), ("mingliu", 0), ("songti", 0)],
        ("CNS1", false) => &[("msjh", 0), ("stheitilight", 0)],
        (_, true) => &[("batang", 0), ("applemyungjo", 0)],
        (_, false) => &[("malgun", 0), ("applegothic", 0), ("applesdgothicneo", 0)],
    };
    let comun: &[(&str, usize)] = &[("arialunicode", 0), ("arialuni", 0), ("droidsansfallbackfull", 0), ("droidsansfallback", 0), ("wqyzenhei", 0), ("wqymicrohei", 0), ("unifont", 0)];
    for (n, i) in lista.iter().chain(comun) {
        if let Some(p) = indice().get(*n) {
            if let Some(f) = abre(p, *i) {
                return Some(f);
            }
        }
    }
    None
}
