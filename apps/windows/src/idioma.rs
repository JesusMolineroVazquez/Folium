//! Los letreros en inglés. En el código van en español, y aquí está lo que dice cada uno en el otro idioma.
use std::fmt::Display;
use std::sync::OnceLock;

/// Español si Windows está en español o en una lengua de al lado que se entiende con él; para los demás, inglés.
fn en_ingles() -> bool {
    static SI: OnceLock<bool> = OnceLock::new();
    *SI.get_or_init(|| {
        #[cfg(windows)]
        let lengua = unsafe { crate::api::GetUserDefaultUILanguage() } & 0x3FF;
        #[cfg(not(windows))]
        let lengua = 0x0A;
        // español, catalán, gallego y vasco
        !matches!(std::env::var("FOLIUM_IDIOMA").as_deref(), Ok("es")) && (!matches!(lengua, 0x0A | 0x03 | 0x56 | 0x2D) || std::env::var("FOLIUM_IDIOMA").is_ok_and(|i| i == "en"))
    })
}
/// Si los decimales van con coma.
pub fn coma() -> bool {
    !en_ingles()
}
/// Un letrero, en el idioma que toque.
pub fn t(es: &'static str) -> &'static str {
    if en_ingles() {
        ingles(es).unwrap_or(es)
    } else {
        es
    }
}
/// Lo mismo, poniendo cada cosa en el lugar de unas llaves.
pub fn di(es: &'static str, v: &[&dyn Display]) -> String {
    rellena(t(es), v)
}
fn rellena(t: &str, v: &[&dyn Display]) -> String {
    let mut r = String::new();
    let mut v = v.iter();
    for (i, trozo) in t.split("{}").enumerate() {
        if i > 0 {
            r += &v.next().map_or(String::new(), |x| x.to_string());
        }
        r += trozo;
    }
    r
}
fn ingles(es: &str) -> Option<&'static str> {
    static ORDEN: OnceLock<Vec<&(&str, &str)>> = OnceLock::new();
    let o = ORDEN.get_or_init(|| {
        let mut v: Vec<_> = LETREROS.iter().collect();
        v.sort();
        v
    });
    o.binary_search_by(|x| x.0.cmp(es)).ok().map(|i| o[i].1)
}
#[rustfmt::skip]
const LETREROS: &[(&str, &str)] = &[
    (" (lo da {})", " (issued by {})"),
    ("&Abrir", "&Open"),
    ("&Abrir la nota…", "&Open the note…"),
    ("&Abrir…\tCtrl+O", "&Open…\tCtrl+O"),
    ("&Acerca de Folium", "&About Folium"),
    ("&Acercar\tCtrl++", "Zoom &in\tCtrl++"),
    ("&Anterior\tRe Pág", "&Previous\tPage Up"),
    ("&Archivo", "&File"),
    ("&Añadir un comentario…", "&Add a comment…"),
    ("&Buscar…\tCtrl+F", "&Find…\tCtrl+F"),
    ("&Cambiar el nombre…", "&Rename…"),
    ("&Cambiar el texto…", "&Edit the text…"),
    ("&Cerrar", "&Close"),
    ("&Cerrar documento\tCtrl+W", "&Close document\tCtrl+W"),
    ("&Copiar\tCtrl+C", "&Copy\tCtrl+C"),
    ("&Deshacer", "&Undo"),
    ("&Deshacer\tCtrl+Z", "&Undo\tCtrl+Z"),
    ("&Dos páginas a la vez\tCtrl+5", "&Two pages at a time\tCtrl+5"),
    ("&Edición", "&Edit"),
    ("&Escribir texto\tCtrl+Mayús+T", "&Write text\tCtrl+Shift+T"),
    ("&Firmar", "&Sign"),
    ("&Flecha", "&Arrow"),
    ("&Girar", "&Rotate"),
    ("&Goma", "&Eraser"),
    ("&Guardar como…", "&Save as…"),
    ("&Guardar\tCtrl+S", "&Save\tCtrl+S"),
    ("&Imprimir…\tCtrl+P", "&Print…\tCtrl+P"),
    ("&Instalar Folium en este equipo…", "&Install Folium on this computer…"),
    ("&Ir", "&Go"),
    ("&Ir a la página…\tCtrl+G", "&Go to page…\tCtrl+G"),
    ("&Lápiz", "&Pencil"),
    ("&Marcar esta página\tCtrl+D", "&Bookmark this page\tCtrl+D"),
    ("&Medir una distancia\tCtrl+Mayús+M", "&Measure a distance\tCtrl+Shift+M"),
    ("&Nube", "&Cloud"),
    ("&Organizar las páginas…\tCtrl+Mayús+O", "Or&ganize pages…\tCtrl+Shift+O"),
    ("&Primera\tInicio", "&First\tHome"),
    ("&Quitar", "&Remove"),
    ("&Quitar de la lista", "&Remove from the list"),
    ("&Recuadro", "&Rectangle"),
    ("&Rehacer\tCtrl+Y", "&Redo\tCtrl+Y"),
    ("&Resaltar lo seleccionado\tCtrl+H", "&Highlight selection\tCtrl+H"),
    ("&Resaltar\tCtrl+H", "&Highlight\tCtrl+H"),
    ("&Salir\tAlt+F4", "E&xit\tAlt+F4"),
    ("&Siguiente\tAv Pág", "&Next\tPage Down"),
    ("&Subrayar lo seleccionado\tCtrl+U", "&Underline selection\tCtrl+U"),
    ("&Subrayar\tCtrl+U", "&Underline\tCtrl+U"),
    ("&Tachar lo seleccionado\tCtrl+T", "&Strike out selection\tCtrl+T"),
    ("&Tamaño real\tCtrl+1", "&Actual size\tCtrl+1"),
    ("&Ver", "&View"),
    ("&Ver las firmas del documento", "&View the document's signatures"),
    ("&Volver a donde estaba\tAlt+←", "Bac&k to where I was\tAlt+←"),
    ("&Índice\tF4", "Content&s\tF4"),
    ("&Última\tFin", "&Last\tEnd"),
    ("(ninguno)", "(none)"),
    ("1 página", "1 page"),
    ("A&delante\tAlt+→", "F&orward\tAlt+→"),
    ("A&lejar\tCtrl+-", "Zoom &out\tCtrl+-"),
    ("A&notar", "&Annotate"),
    ("A&yuda", "&Help"),
    ("Abriendo…", "Opening…"),
    ("Abrir &reciente", "Open &recent"),
    ("Abrir siempre los PDF con &Folium…", "Always open PDFs with &Folium…"),
    ("Aceptar", "OK"),
    ("Ajustar a la &página\tCtrl+2", "Fit &page\tCtrl+2"),
    ("Ajustar al a&ncho\tCtrl+0", "Fit &width\tCtrl+0"),
    ("Aquí no se puede dibujar", "You can't draw here"),
    ("Aquí no se puede marcar", "This can't be marked"),
    ("Aquí sale cada sitio en el que esté lo que busques.", "Every place where your search is found shows up here."),
    ("Aquí salen las notas, los subrayados y todo lo que se ponga encima del documento. Este no tiene nada.", "Notes, highlights and everything added on top of the document show up here. This one has none."),
    ("Aquí salen las páginas que marques.\n\nPara marcar la que estás leyendo, pulsa Ctrl+D.", "The pages you bookmark show up here.\n\nTo bookmark the one you are reading, press Ctrl+D."),
    ("Aquí salen las páginas.\n\nTambién puedes arrastrar hasta aquí los PDF y las fotos.", "The pages show up here.\n\nYou can also drag PDFs and photos here."),
    ("Archivo copiado: ya puedes pegarlo donde quieras", "File copied: you can paste it wherever you want"),
    ("Arrastra aquí un PDF o ábrelo con Ctrl+O", "Drag a PDF here or open it with Ctrl+O"),
    ("Arrastra de un punto a otro", "Drag from one point to another"),
    ("Arrastra para dibujarla", "Drag to draw it"),
    ("Añade un PDF o unas fotos para empezar", "Add a PDF or some photos to start"),
    ("Añadir &PDF…", "Add &PDF…"),
    ("Añadir &fotos…", "Add &photos…"),
    ("Barra de &dibujo\tCtrl+E", "&Drawing toolbar\tCtrl+E"),
    ("Borrar", "Clear"),
    ("Buscando…", "Searching…"),
    ("Buscar &anterior\tMayús+F3", "Find pre&vious\tShift+F3"),
    ("Buscar &siguiente\tF3", "Find &next\tF3"),
    ("Cam&biar mi firma a mano…", "Chan&ge my handwritten signature…"),
    ("Cambiar la &escala…", "Change the &scale…"),
    ("Cam&biar la escala…", "Chan&ge the scale…"),
    ("Cancelar", "Cancel"),
    ("Capa&s\tF8", "&Layers\tF8"),
    ("Capas", "Layers"),
    ("Cerrar las &demás", "Close the &others"),
    ("Cierra antes las ventanas de Folium que tengas abiertas.", "First close any Folium windows you have open."),
    ("Color", "Color"),
    ("Compar&tir…", "Sha&re…"),
    ("Con la po&rtada aparte", "With the co&ver on its own"),
    ("Con mi firma a mano al lado, si se ve", "With my handwritten signature next to it, if visible"),
    ("Contraseña", "Password"),
    ("Copiar el arc&hivo, para enviarlo", "Copy the f&ile, to send it"),
    ("Copiar la &dirección", "Copy the &address"),
    ("Copiar la &página como imagen", "Copy the &page as an image"),
    ("Ctrl+Intro, para otro renglón", "Ctrl+Enter for a new line"),
    ("Deshacer (Ctrl+Z)", "Undo (Ctrl+Z)"),
    ("Dibuja una línea sobre una cota que conozcas", "Draw a line over a dimension you know"),
    ("Dibujo", "Drawing"),
    ("Distancia", "Distance"),
    ("Documento PDF", "PDF document"),
    ("Documentos PDF (*.pdf)", "PDF documents (*.pdf)"),
    ("El archivo nuevo no llevará contraseña: lo podrá abrir cualquiera. Los de partida se quedan como están.", "The new file won't have a password: anyone will be able to open it. The original ones stay as they are."),
    ("El archivo nuevo no llevará las firmas digitales de los de partida. Esos se quedan como están.", "The new file won't carry the digital signatures of the original ones. Those stay as they are."),
    ("El archivo nuevo no llevará las firmas digitales ni la contraseña de los de partida. Esos se quedan como están.", "The new file won't carry the digital signatures or the password of the original ones. Those stay as they are."),
    ("El documento no deja cambiar esta capa", "The document doesn't allow changing this layer"),
    ("En esta página no se puede dibujar", "You can't draw on this page"),
    ("En esta página no se puede escribir", "You can't write on this page"),
    ("En esta página no se puede firmar", "You can't sign on this page"),
    ("En esta página no se pueden poner notas", "You can't add notes to this page"),
    ("Enviado a la impresora: 1 página", "Sent to the printer: 1 page"),
    ("Enviado a la impresora: {} páginas", "Sent to the printer: {} pages"),
    ("Esa contraseña no es. Prueba otra vez:", "That's not the password. Try again:"),
    ("Escala del plano", "Drawing scale"),
    ("Escala puesta. Ya puedes medir en esta página", "Scale set. You can now measure on this page"),
    ("Escribe lo que quieras poner:", "Type what you want to put:"),
    ("Escribir encima", "Write on the page"),
    ("Escribir otra cosa…", "Type something else…"),
    ("Escribir texto", "Write text"),
    ("Ese archivo está abierto o es uno de los de partida. Elige otro nombre.", "That file is open or is one of the original ones. Choose another name."),
    ("Espera a que acabe lo que se está imprimiendo", "Wait for the current print job to finish"),
    ("Esta nota no se puede cambiar", "This note can't be changed"),
    ("Este campo no se puede rellenar", "This field can't be filled in"),
    ("Este documento está firmado. Si lo cambias, la firma seguirá ahí, pero otros programas dirán que se ha cambiado después de firmarlo.\n\n¿Quieres cambiarlo de todas formas?", "This document is signed. If you change it, the signature will still be there, but other programs will say it was changed after signing.\n\nDo you want to change it anyway?"),
    ("Este documento está firmado: mira sus firmas en el menú Firmar", "This document is signed: see its signatures in the Sign menu"),
    ("Este documento no tiene firmas digitales.", "This document has no digital signatures."),
    ("Este texto no se puede cambiar", "This text can't be changed"),
    ("FIRMADO POR {}", "SIGNED BY {}"),
    ("Falta la escala: dibuja antes una línea sobre una cota que conozcas", "The scale is missing: first draw a line over a dimension you know"),
    ("Fino", "Thin"),
    ("Firma a mano", "Handwritten signature"),
    ("Firma dentro del recuadro. Se guarda solo en este equipo.", "Sign inside the box. It is only saved on this computer."),
    ("Firmado digitalmente por\n{}\nFecha: {}", "Digitally signed by\n{}\nDate: {}"),
    ("Firmado y guardado en «{}»", "Signed and saved as “{}”"),
    ("Firmar", "Sign"),
    ("Firmar con &certificado digital…", "Sign with a digital &certificate…"),
    ("Firmar con certificado", "Sign with a certificate"),
    ("Flecha", "Arrow"),
    ("Flechas, recuadros y nubes", "Arrows, rectangles and clouds"),
    ("Folium está instalado.\n\n¿Quieres que sea quien abra siempre los PDF? Windows te enseñará dónde elegirlo.", "Folium is installed.\n\nDo you want it to always open your PDFs? Windows will show you where to choose it."),
    ("Folium ya no está instalado.", "Folium is no longer installed."),
    ("Fotos", "Photos"),
    ("Girar a la d&erecha\tCtrl+R", "Rotate &right\tCtrl+R"),
    ("Girar a la i&zquierda\tCtrl+Mayús+R", "Rotate l&eft\tCtrl+Shift+R"),
    ("Goma: borra trazos, subrayados y figuras", "Eraser: removes strokes, highlights and shapes"),
    ("Grueso", "Thick"),
    ("Guardado", "Saved"),
    ("Guardando la página {} de {}…", "Saving page {} of {}…"),
    ("Guardar co&mo…\tCtrl+Mayús+S", "Save &as…\tCtrl+Shift+S"),
    ("Guardar solo las &elegidas…", "Save only the s&elected…"),
    ("Guárdalo con otro nombre: así te quedas también con el documento sin firmar.", "Save it with another name: that way you also keep the unsigned document."),
    ("Haz clic dentro de una página", "Click inside a page"),
    ("Haz clic donde quieras escribir", "Click where you want to write"),
    ("Haz clic donde quieras poner la firma", "Click where you want to put the signature"),
    ("Haz clic donde quieras poner la nota", "Click where you want to put the note"),
    ("Haz clic donde quieras que se vea la firma. Esc para dejarlo", "Click where you want the signature to appear. Esc to cancel"),
    ("Haz clic en cada esquina. Para acabar, vuelve a la primera o haz doble clic", "Click on each corner. To finish, go back to the first one or double-click"),
    ("Hoy", "Today"),
    ("Impresión cancelada", "Printing cancelled"),
    ("Imprimiendo la página {} de {}. Esc para cancelar", "Printing page {} of {}. Esc to cancel"),
    ("Ir a la página", "Go to page"),
    ("Ir a la página {}", "Go to page {}"),
    ("La impresora no ha aceptado el documento.", "The printer didn't accept the document."),
    ("Lector de PDF con motor propio.", "PDF reader with its own engine."),
    ("Listo", "Done"),
    ("Llevar a otra &ventana", "Move to another &window"),
    ("Lugar", "Location"),
    ("Lápiz", "Pencil"),
    ("Mar&cadores\tF6", "Boo&kmarks\tF6"),
    ("Marcador", "Bookmark"),
    ("Marcadores", "Bookmarks"),
    ("Medir distancias y áreas", "Measure distances and areas"),
    ("Medir un áre&a", "Measure a&n area"),
    ("Medir una &distancia", "Measure a &distance"),
    ("Modo noc&he\tCtrl+N", "&Night mode\tCtrl+N"),
    ("Mostrar en la car&peta", "Show in &folder"),
    ("Motivo", "Reason"),
    ("Motivo, si quieres ponerlo:", "Reason, if you want to give one:"),
    ("N&ube", "&Cloud"),
    ("No está", "Not found"),
    ("No hay cambios que guardar", "There are no changes to save"),
    ("No hay nada que deshacer", "There is nothing to undo"),
    ("No hay nada que rehacer", "There is nothing to redo"),
    ("No hay ningún certificado con el que firmar.\n\nSi tienes uno en un archivo .pfx o .p12, ábrelo con doble clic para instalarlo en Windows. Si es una tarjeta, conéctala antes.", "There is no certificate to sign with.\n\nIf you have one in a .pfx or .p12 file, double-click it to install it in Windows. If it's a card, connect it first."),
    ("No se entiende esa medida. Escribe, por ejemplo, 5,20 m, 340 cm o 1:100.", "That measurement isn't clear. Type, for example, 5.20 m, 340 cm or 1:100."),
    ("No se entienden estas fotos:\n\n{}", "These photos can't be read:\n\n{}"),
    ("No se ha podido copiar", "It couldn't be copied"),
    ("No se ha podido firmar: {}.", "It couldn't be signed: {}."),
    ("No se ha podido guardar.", "It couldn't be saved."),
    ("No se ha podido instalar.\n\n{}", "It couldn't be installed.\n\n{}"),
    ("No se ha podido quitar", "It couldn't be removed"),
    ("No se ha preguntado a las autoridades si alguno de los certificados se anuló después.", "The authorities haven't been asked whether any of the certificates was revoked later."),
    ("No se han podido preparar los cambios. El archivo se queda como estaba.", "The changes couldn't be prepared. The file stays as it was."),
    ("No se puede abrir «{}».\n\n{}", "“{}” can't be opened.\n\n{}"),
    ("No se puede escribir en «{}». El archivo se queda como estaba; guarda tus cambios en otro.\n\n{}", "“{}” can't be written to. The file stays as it was; save your changes to another one.\n\n{}"),
    ("Nombre para la página {}:", "Name for page {}:"),
    ("Normal", "Normal"),
    ("Nota", "Note"),
    ("Nota de {}", "Note by {}"),
    ("Nota nueva", "New note"),
    ("Notas &y subrayados\tF7", "Notes an&d highlights\tF7"),
    ("Notas y subrayados", "Notes and highlights"),
    ("Nube", "Cloud"),
    ("Número de página, de 1 a {}:", "Page number, from 1 to {}:"),
    ("O arrastra aquí un PDF, o ábrelo con Ctrl+O", "Or drag a PDF here, or open it with Ctrl+O"),
    ("Organizar las páginas", "Organize pages"),
    ("Otro programa ha cambiado este archivo desde que lo abriste. Para no estropearlo, guarda tus cambios en otro.", "Another program has changed this file since you opened it. To avoid damaging it, save your changes to another one."),
    ("Pantalla c&ompleta\tF11", "F&ull screen\tF11"),
    ("Pasar &fotos a PDF…", "P&hotos to PDF…"),
    ("Poner mi firma a &mano", "Add my &handwritten signature"),
    ("Poner una &nota", "Add a no&te"),
    ("Poner una nota", "Add a note"),
    ("Puedes moverla, o cambiarla de tamaño por la esquina", "You can move it, or resize it from the corner"),
    ("Pulsa Esc o F11 para salir de la pantalla completa", "Press Esc or F11 to leave full screen"),
    ("Pá&gina a página\tCtrl+4", "Pa&ge by page\tCtrl+4"),
    ("Página {}", "Page {}"),
    ("Página {} de {}", "Page {} of {}"),
    ("Página {} marcada", "Page {} bookmarked"),
    ("Página {}: marcador quitado", "Page {}: bookmark removed"),
    ("Páginas", "Pages"),
    ("Páginas en peq&ueño\tF5", "Page thu&mbnails\tF5"),
    ("Que la firma se vea en la página (después haces clic donde la quieras)", "Show the signature on the page (then click where you want it)"),
    ("Quien firmó este documento no dejó que se cambiara nada, ni que se firmara otra vez.", "Whoever signed this document didn't allow any changes, or signing it again."),
    ("Quien firmó este documento no dejó que se cambiara nada. Si lo cambias, su firma dejará de valer.\n\n¿Quieres cambiarlo de todas formas?", "Whoever signed this document didn't allow any changes. If you change it, their signature will no longer be valid.\n\nDo you want to change it anyway?"),
    ("R&otulador", "Mar&ker"),
    ("Re&cuadro", "&Rectangle"),
    ("Recortar los &márgenes\tCtrl+M", "&Crop margins\tCtrl+M"),
    ("Recuadro", "Rectangle"),
    ("Rehacer (Ctrl+Y)", "Redo (Ctrl+Y)"),
    ("Resaltado", "Highlight"),
    ("Resultados de la búsqueda", "Search results"),
    ("Rotulador", "Marker"),
    ("SELLO DE TIEMPO de {}", "TIMESTAMP by {}"),
    ("Salir", "Exit"),
    ("Se va a instalar Folium {} solo para ti, sin permisos de administrador. Saldrá en el menú Inicio, y Windows te lo ofrecerá para abrir los PDF.\n\n¿Lo instalo?", "Folium {} will be installed just for you, without administrator rights. It will show up in the Start menu, and Windows will offer it to open PDFs.\n\nInstall it?"),
    ("Seguir leyendo", "Continue reading"),
    ("Selecciona antes el texto", "Select the text first"),
    ("Seleccionar &todo\tCtrl+A", "Select &all\tCtrl+A"),
    ("Subrayado", "Underline"),
    ("Tac&har\tCtrl+T", "&Strike out\tCtrl+T"),
    ("Tachado", "Strikeout"),
    ("Texto", "Text"),
    ("Todavía se está imprimiendo. ¿Quieres cerrar y dejarlo a medias?", "It's still printing. Do you want to close and leave it unfinished?"),
    ("Todos los ficheros", "All files"),
    ("Tu firma", "Your signature"),
    ("Volver a leer", "Back to reading"),
    ("Windows no deja usar la clave del certificado ({})", "Windows doesn't allow using the certificate's key ({})"),
    ("\nBien: el documento no se ha cambiado desde que se firmó.", "\nGood: the document hasn't changed since it was signed."),
    ("\nBien: lo que se firmó sigue igual. Después se han añadido otras firmas, notas o datos en los campos.", "\nGood: what was signed is unchanged. Other signatures, notes or field values were added later."),
    ("\nCertificado: {}", "\nCertificate: {}"),
    ("\nEstá hecha de una forma que Folium no sabe comprobar.", "\nIt was made in a way Folium can't verify."),
    ("\nFecha: {}, con sello de tiempo", "\nDate: {}, with a timestamp"),
    ("\nFecha: {}, según el equipo de quien firmó", "\nDate: {}, according to the signer's computer"),
    ("\nMotivo: {}", "\nReason: {}"),
    ("\nNO VALE: el documento se ha cambiado después de firmarlo, o la firma está dañada.", "\nNOT VALID: the document was changed after signing, or the signature is damaged."),
    ("\nOJO: después de firmarlo se ha cambiado lo que dicen las páginas.", "\nWARNING: what the pages say was changed after signing."),
    ("alguien sin nombre", "someone without a name"),
    ("caducado o aún sin validez cuando se firmó", "expired or not yet valid when it was signed"),
    ("de confianza para Windows", "trusted by Windows"),
    ("de una autoridad que Windows no conoce: no se puede asegurar quién es", "from an authority Windows doesn't know: who it is can't be assured"),
    ("el PIN no es ese", "that's not the PIN"),
    ("la tarjeta está bloqueada por demasiados PIN equivocados", "the card is locked after too many wrong PINs"),
    ("no está la tarjeta", "the card isn't there"),
    ("no se ha podido comprobar", "it couldn't be checked"),
    ("no trae certificado", "it has no certificate"),
    ("revocado", "revoked"),
    ("{} (hasta el {}), de {}", "{} (until {}), by {}"),
    ("{} de {}{}", "{} of {}{}"),
    ("{} páginas", "{} pages"),
    ("{}, 1 elegida", "{}, 1 selected"),
    ("{}, {} elegidas", "{}, {} selected"),
    ("«{}» está protegido. Su contraseña:", "“{}” is protected. Its password:"),
    ("«{}» no se puede escribir: solo hay letras de las lenguas de Europa occidental.", "“{}” can't be written: only letters from Western European languages are available."),
    ("¿Con qué certificado quieres firmar?", "Which certificate do you want to sign with?"),
    ("¿Cuánto mide esta línea de verdad? 5,20 m, 340 cm, o 1:100", "How long is this line really? 5.20 m, 340 cm, or 1:100"),
    ("¿Quieres guardar los cambios de «{}»?", "Do you want to save the changes to “{}”?"),
    ("¿Quitar Folium de este equipo? Tus documentos no se tocan.", "Remove Folium from this computer? Your documents won't be touched."),
    ("¿Salir sin guardar lo que has hecho con las páginas?", "Exit without saving what you've done with the pages?"),
    ("Área", "Area"),
    ("Índice", "Contents"),
];

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::collections::BTreeSet;
    /// Todos los letreros del código están en la lista, y en la lista no sobra ninguno.
    #[test]
    fn estan_todos() {
        let mut hay = BTreeSet::new();
        for f in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            let f = f.unwrap().path();
            if f.ends_with("idioma.rs") {
                continue;
            }
            let s = std::fs::read_to_string(&f).unwrap();
            for abre in ["t(\"", "di(\""] {
                for (i, _) in s.match_indices(abre) {
                    // que no sea el final de otro nombre
                    if s[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let dentro = &s[i + abre.len()..];
                    let mut raya = false;
                    let fin = dentro.find(|c| {
                        let si = c == '"' && !raya;
                        raya = c == '\\' && !raya;
                        si
                    });
                    hay.insert(dentro[..fin.unwrap()].replace("\\n", "\n").replace("\\t", "\t"));
                }
            }
        }
        let lista: BTreeSet<String> = LETREROS.iter().map(|l| l.0.to_string()).collect();
        assert_eq!(lista.len(), LETREROS.len());
        assert_eq!(hay.difference(&lista).collect::<Vec<_>>(), Vec::<&String>::new());
        assert_eq!(lista.difference(&hay).collect::<Vec<_>>(), Vec::<&String>::new());
        // y cada uno tiene los mismos huecos en los dos idiomas
        for (a, b) in LETREROS {
            assert_eq!(a.matches("{}").count(), b.matches("{}").count(), "{a}");
            assert_eq!(a.contains('\t'), b.contains('\t'), "{a}");
        }
    }
    #[test]
    fn rellenar() {
        assert_eq!(rellena("Página {} de {}", &[&3, &"{}"]), "Página 3 de {}");
        assert_eq!(ingles("Índice"), Some("Contents"));
        assert_eq!(ingles("otra cosa"), None);
    }
}
