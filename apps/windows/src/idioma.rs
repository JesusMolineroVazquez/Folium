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
    ("&Añadir un comentario…", "&Add a comment…"),
    ("&Buscar…\tCtrl+F", "&Find…\tCtrl+F"),
    ("&Cambiar el nombre…", "&Rename…"),
    ("&Cambiar el texto…", "&Edit the text…"),
    ("&Cerrar", "&Close"),
    ("&Copiar\tCtrl+C", "&Copy\tCtrl+C"),
    ("&Marcar esta página\tCtrl+D", "&Bookmark this page\tCtrl+D"),
    ("&Página entera", "&Whole page"),
    ("&Quitar", "&Remove"),
    ("&Quitar de la lista", "&Remove from the list"),
    ("&Resaltar\tCtrl+H", "&Highlight\tCtrl+H"),
    ("&Subrayar\tCtrl+U", "&Underline\tCtrl+U"),
    ("&Tamaño real", "Actual &size"),
    ("1 de {} elegida. Arrástrala para cambiarla de sitio", "1 of {} selected. Drag it to move it"),
    ("1 página", "1 page"),
    ("A lo &ancho", "Fit &width"),
    ("A lo ancho", "Fit width"),
    ("A mano", "By hand"),
    ("Abriendo…", "Opening…"),
    ("Abrir otro PDF", "Open another PDF"),
    ("Abrir reciente", "Open recent"),
    ("Abrir siempre los PDF con Folium", "Always open PDFs with Folium"),
    ("Abrir un PDF", "Open a PDF"),
    ("Aceptar", "OK"),
    ("Acerca de Folium", "About Folium"),
    ("Acercar", "Zoom in"),
    ("Ajustar a la página entera", "Fit the whole page"),
    ("Ajustar a lo ancho", "Fit to width"),
    ("Ajustar el tamaño", "Adjust the size"),
    ("Alejar", "Zoom out"),
    ("Anotar", "Annotate"),
    ("Aquí no se puede dibujar", "You can't draw here"),
    ("Aquí no se puede marcar", "This can't be marked"),
    ("Aquí sale cada sitio en el que esté lo que busques.", "Every place where your search is found shows up here."),
    ("Aquí salen las notas, los subrayados y todo lo que se ponga encima del documento. Este no tiene nada.", "Notes, highlights and everything added on top of the document show up here. This one has none."),
    ("Aquí salen las páginas que marques.\n\nPara marcar la que estás leyendo, pulsa Ctrl+D.", "The pages you bookmark show up here.\n\nTo bookmark the one you are reading, press Ctrl+D."),
    ("Aquí salen las páginas.\n\nTambién puedes arrastrar hasta aquí los PDF y las fotos.", "The pages show up here.\n\nYou can also drag PDFs and photos here."),
    ("Archivo copiado: ya puedes pegarlo donde quieras", "File copied: you can paste it wherever you want"),
    ("Arrastra aquí un PDF o ábrelo con Ctrl+O", "Drag a PDF here or open it with Ctrl+O"),
    ("Arrastra para dibujarla", "Drag to draw it"),
    ("Arrastra para marcar el recuadro de la firma", "Drag to draw the box for the signature"),
    ("Arrastra para marcar el recuadro de la firma. Esc para dejarlo", "Drag to draw the box for the signature. Esc to cancel"),
    ("Añade un PDF o unas fotos para empezar", "Add a PDF or some photos to start"),
    ("Añadir PDF", "Add PDF"),
    ("Añadir fotos", "Add photos"),
    ("Añadir otro PDF", "Add another PDF"),
    ("Borrar", "Clear"),
    ("Buscando…", "Searching…"),
    ("Buscar en el documento", "Find in the document"),
    ("Buscar o hacer algo", "Search or do something"),
    ("Buscar qué hacer", "Search for what to do"),
    ("Cambiar mi firma", "Change my signature"),
    ("Cancelar", "Cancel"),
    ("Capas", "Layers"),
    ("Cerrar el documento", "Close the document"),
    ("Cerrar las &demás", "Close the &others"),
    ("Cierra antes las ventanas de Folium que tengas abiertas.", "First close any Folium windows you have open."),
    ("Compartir el PDF", "Share the PDF"),
    ("Con certificado", "With certificate"),
    ("Con la portada aparte", "With the cover on its own"),
    ("Contraseña", "Password"),
    ("Copiar el archivo, para enviarlo", "Copy the file, to send it"),
    ("Copiar la &dirección", "Copy the &address"),
    ("Copiar la &página como imagen", "Copy the &page as an image"),
    ("Copiar la página como imagen", "Copy the page as an image"),
    ("Copiar lo seleccionado", "Copy the selection"),
    ("Crear un PDF con fotos", "Create a PDF from photos"),
    ("Crear un PDF uniendo otros", "Create a PDF by joining others"),
    ("Ctrl+Intro, para otro renglón", "Ctrl+Enter for a new line"),
    ("Dejar la herramienta", "Put the tool down"),
    ("Deshacer", "Undo"),
    ("Dibuja en la página", "Draw on the page"),
    ("Dibuja una línea sobre una cota que conozcas", "Draw a line over a dimension you know"),
    ("Dibujo", "Drawing"),
    ("Distancia", "Distance"),
    ("Documento PDF", "PDF document"),
    ("Documentos PDF (*.pdf)", "PDF documents (*.pdf)"),
    ("Dos páginas", "Two pages"),
    ("Dos páginas a la vez", "Two pages at a time"),
    ("El archivo nuevo no llevará contraseña: lo podrá abrir cualquiera. Los de partida se quedan como están.", "The new file won't have a password: anyone will be able to open it. The original ones stay as they are."),
    ("El archivo nuevo no llevará las firmas digitales de los de partida. Esos se quedan como están.", "The new file won't carry the digital signatures of the original ones. Those stay as they are."),
    ("El archivo nuevo no llevará las firmas digitales ni la contraseña de los de partida. Esos se quedan como están.", "The new file won't carry the digital signatures or the password of the original ones. Those stay as they are."),
    ("El documento no deja cambiar esta capa", "The document doesn't allow changing this layer"),
    ("Elegir todas", "Select all"),
    ("Elegir todas las páginas", "Select all the pages"),
    ("Empieza dentro de una página", "Start inside a page"),
    ("En esta página no se puede dibujar", "You can't draw on this page"),
    ("En esta página no se puede escribir", "You can't write on this page"),
    ("En esta página no se puede firmar", "You can't sign on this page"),
    ("En esta página no se pueden poner notas", "You can't add notes to this page"),
    ("En este documento", "In this document"),
    ("Enviado a la impresora: 1 página", "Sent to the printer: 1 page"),
    ("Enviado a la impresora: {} páginas", "Sent to the printer: {} pages"),
    ("Esa contraseña no es. Prueba otra vez:", "That's not the password. Try again:"),
    ("Escala", "Scale"),
    ("Escala del plano", "Drawing scale"),
    ("Escala puesta. Ya puedes medir en esta página", "Scale set. You can now measure on this page"),
    ("Escribe lo que quieras poner:", "Type what you want to put:"),
    ("Escribir encima", "Write on the page"),
    ("Escribir otra cosa…", "Type something else…"),
    ("Ese archivo está abierto o es uno de los de partida. Elige otro nombre.", "That file is open or is one of the original ones. Choose another name."),
    ("Espera a que acabe lo que se está imprimiendo", "Wait for the current print job to finish"),
    ("Esta nota no se puede cambiar", "This note can't be changed"),
    ("Este campo no se puede rellenar", "This field can't be filled in"),
    ("Este documento está firmado. Si lo cambias, la firma seguirá ahí, pero otros programas dirán que se ha cambiado después de firmarlo.\n\n¿Quieres cambiarlo de todas formas?", "This document is signed. If you change it, the signature will still be there, but other programs will say it was changed after signing.\n\nDo you want to change it anyway?"),
    ("Este documento está firmado: mira sus firmas en la pestaña Firmar", "This document is signed: see its signatures in the Sign tab"),
    ("Este documento no tiene firmas digitales.", "This document has no digital signatures."),
    ("Este texto no se puede cambiar", "This text can't be changed"),
    ("FIRMADO POR {}", "SIGNED BY {}"),
    ("Fino", "Thin"),
    ("Firma a mano", "Handwritten signature"),
    ("Firma dentro del recuadro.", "Sign inside the box."),
    ("Firma dentro del recuadro. Se guarda solo en este equipo.", "Sign inside the box. It is only saved on this computer."),
    ("Firmado digitalmente por\n{}\nFecha: {}", "Digitally signed by\n{}\nDate: {}"),
    ("Firmado y guardado en «{}»", "Signed and saved as “{}”"),
    ("Firmar", "Sign"),
    ("Firmar a mano", "Sign by hand"),
    ("Firmar con certificado", "Sign with a certificate"),
    ("Flecha", "Arrow"),
    ("Folium está instalado.\n\n¿Quieres que sea quien abra siempre los PDF? Windows te enseñará dónde elegirlo.", "Folium is installed.\n\nDo you want it to always open your PDFs? Windows will show you where to choose it."),
    ("Folium ya no está instalado.", "Folium is no longer installed."),
    ("Fotos", "Photos"),
    ("Girar", "Rotate"),
    ("Girar la vista a la derecha", "Rotate the view right"),
    ("Girar la vista a la izquierda", "Rotate the view left"),
    ("Girar páginas", "Rotate pages"),
    ("Goma", "Eraser"),
    ("Grueso", "Thick"),
    ("Guardado", "Saved"),
    ("Guardando la página {} de {}…", "Saving page {} of {}…"),
    ("Guardar", "Save"),
    ("Guardar como…", "Save as…"),
    ("Guardar solo las elegidas", "Save only the selected ones"),
    ("Guardar solo las páginas elegidas", "Save only the selected pages"),
    ("Guardar una copia", "Save a copy"),
    ("Guardarla y usarla también las próximas veces", "Save it and use it next time too"),
    ("Guárdalo con otro nombre: así te quedas también con el documento sin firmar.", "Save it with another name: that way you also keep the unsigned document."),
    ("Hacer una nueva", "Make a new one"),
    ("Haz clic donde quieras escribir", "Click where you want to write"),
    ("Haz clic donde quieras poner la nota", "Click where you want to put the note"),
    ("Herramientas", "Tools"),
    ("Hoy", "Today"),
    ("Impresión cancelada", "Printing cancelled"),
    ("Imprimiendo la página {} de {}. Esc para cancelar", "Printing page {} of {}. Esc to cancel"),
    ("Imprimir", "Print"),
    ("Instalar Folium en este equipo", "Install Folium on this computer"),
    ("Ir a la primera página", "Go to the first page"),
    ("Ir a la página", "Go to page"),
    ("Ir a la página {}", "Go to page {}"),
    ("Ir a la última página", "Go to the last page"),
    ("Ir a una página", "Go to a page"),
    ("Ir hacia delante", "Go forward"),
    ("La impresora no ha aceptado el documento.", "The printer didn't accept the document."),
    ("Lector de PDF con motor propio.", "PDF reader with its own engine."),
    ("Leer", "Read"),
    ("Listo", "Done"),
    ("Llevar a otra &ventana", "Move to another &window"),
    ("Llevar a otra ventana", "Move to another window"),
    ("Lo que más se usa", "Most used"),
    ("Lugar", "Location"),
    ("Lápiz", "Pencil"),
    ("Marcador", "Bookmark"),
    ("Marcar", "Bookmark"),
    ("Marcar esta página", "Bookmark this page"),
    ("Marcas", "Bookmarks"),
    ("Mayús+", "Shift+"),
    ("Medidas", "Measurements"),
    ("Medir", "Measure"),
    ("Medir un área", "Measure an area"),
    ("Medir una distancia", "Measure a distance"),
    ("Modo oscuro", "Dark mode"),
    ("Mostrar en la carpeta", "Show in folder"),
    ("Motivo", "Reason"),
    ("Motivo, si quieres ponerlo:", "Reason, if you want to give one:"),
    ("Márgenes", "Margins"),
    ("Más", "More"),
    ("Más opciones", "More options"),
    ("Más herramientas", "More tools"),
    ("No está", "Not found"),
    ("No hay cambios que guardar", "There are no changes to save"),
    ("No hay nada con ese nombre", "Nothing with that name"),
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
    ("Notas y subrayados", "Notes and highlights"),
    ("Nube", "Cloud"),
    ("Número de página, de 1 a {}:", "Page number, from 1 to {}:"),
    ("O arrastra aquí un PDF, o ábrelo con Ctrl+O", "Or drag a PDF here, or open it with Ctrl+O"),
    ("Organizar las páginas", "Organize pages"),
    ("Oscuro", "Dark"),
    ("Otro programa ha cambiado este archivo desde que lo abriste. Para no estropearlo, guarda tus cambios en otro.", "Another program has changed this file since you opened it. To avoid damaging it, save your changes to another one."),
    ("Pantalla completa", "Full screen"),
    ("Pasa por encima de lo que quieras borrar", "Go over what you want to erase"),
    ("Portada", "Cover"),
    ("Puedes moverla, o cambiarla de tamaño por la esquina", "You can move it, or resize it from the corner"),
    ("Pulsa Esc o F11 para salir de la pantalla completa", "Press Esc or F11 to leave full screen"),
    ("Pág. {}", "Page {}"),
    ("Página a página", "Page by page"),
    ("Página copiada como imagen", "Page copied as an image"),
    ("Página entera", "Whole page"),
    ("Página {}", "Page {}"),
    ("Página {} de {}", "Page {} of {}"),
    ("Página {} marcada", "Page {} bookmarked"),
    ("Página {}: marcador quitado", "Page {}: bookmark removed"),
    ("Páginas", "Pages"),
    ("Páginas en pequeño", "Page thumbnails"),
    ("Páginas marcadas", "Bookmarked pages"),
    ("Que la firma se vea en la página (después marcas el recuadro)", "Show the signature on the page (then draw its box)"),
    ("Quien firmó este documento no dejó que se cambiara nada, ni que se firmara otra vez.", "Whoever signed this document didn't allow any changes, or signing it again."),
    ("Quien firmó este documento no dejó que se cambiara nada. Si lo cambias, su firma dejará de valer.\n\n¿Quieres cambiarlo de todas formas?", "Whoever signed this document didn't allow any changes. If you change it, their signature will no longer be valid.\n\nDo you want to change it anyway?"),
    ("Quitar", "Remove"),
    ("Quitar páginas", "Remove pages"),
    ("Recortar los márgenes", "Crop the margins"),
    ("Recuadro", "Rectangle"),
    ("Rehacer", "Redo"),
    ("Resaltado", "Highlight"),
    ("Resaltar", "Highlight"),
    ("Resultados de la búsqueda", "Search results"),
    ("Rotulador", "Marker"),
    ("SELLO DE TIEMPO de {}", "TIMESTAMP by {}"),
    ("Salir\tAlt+F4", "Exit\tAlt+F4"),
    ("Se va a instalar Folium {} solo para ti, sin permisos de administrador. Saldrá en el menú Inicio, y Windows te lo ofrecerá para abrir los PDF.\n\n¿Lo instalo?", "Folium {} will be installed just for you, without administrator rights. It will show up in the Start menu, and Windows will offer it to open PDFs.\n\nInstall it?"),
    ("Seguir leyendo", "Continue reading"),
    ("Selecciona antes el texto", "Select the text first"),
    ("Selecciona el texto que quieras marcar", "Select the text you want to mark"),
    ("Seleccionar &todo\tCtrl+A", "Select &all\tCtrl+A"),
    ("Seleccionar todo", "Select everything"),
    ("Subrayado", "Underline"),
    ("Subrayar", "Underline"),
    ("Tac&har\tCtrl+T", "&Strike out\tCtrl+T"),
    ("Tachado", "Strikeout"),
    ("Tachar", "Strike out"),
    ("Tamaño real", "Actual size"),
    ("Texto", "Text"),
    ("Todavía se está imprimiendo. ¿Quieres cerrar y dejarlo a medias?", "It's still printing. Do you want to close and leave it unfinished?"),
    ("Todos los ficheros", "All files"),
    ("Tu firma", "Your signature"),
    ("Usar la guardada", "Use the saved one"),
    ("Ver firmas", "View signatures"),
    ("Ver las {} veces que sale", "See all {} matches"),
    ("Ver medidas", "View measurements"),
    ("Ver notas", "View notes"),
    ("Volver a donde estaba", "Go back to where I was"),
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
    ("apartados capítulos contenido", "table of contents chapters outline index"),
    ("archivo documento", "file document"),
    ("atrás", "back"),
    ("atrás anterior", "previous"),
    ("blanco bordes", "trim white borders"),
    ("borrar eliminar", "delete erase"),
    ("borrar quitar", "delete rubber"),
    ("caducado o aún sin validez cuando se firmó", "expired or not yet valid when it was signed"),
    ("caja cuadro rectángulo figura", "rectangle square shape"),
    ("comentario apuntar", "comment sticky"),
    ("como otro nombre", "export duplicate"),
    ("comprobar validar", "check validate verify"),
    ("correo pegar", "email paste"),
    ("cota", "calibrate"),
    ("de confianza para Windows", "trusted by Windows"),
    ("de una autoridad que Windows no conoce: no se puede asegurar quién es", "from an authority Windows doesn't know: who it is can't be assured"),
    ("dibujar pintar trazo mano", "draw pencil pen ink"),
    ("digital dni fnmt electrónica", "digital id electronic"),
    ("dos documentos", "two documents side"),
    ("dos páginas libro cubierta", "two pages book"),
    ("el PIN no es ese", "that's not the PIN"),
    ("encontrar palabra texto", "search word text"),
    ("enviar correo", "send email"),
    ("escribir letra rellenar", "write type fill"),
    ("explorador", "explorer"),
    ("extraer separar sacar dividir", "extract split separate"),
    ("final", "end"),
    ("foto captura", "photo picture capture"),
    ("la tarjeta está bloqueada por demasiados PIN equivocados", "the card is locked after too many wrong PINs"),
    ("libro doble", "book double spread"),
    ("lista comentarios subrayados", "list comments highlights"),
    ("lista áreas distancias", "list areas distances"),
    ("longitud metros largo regla", "length metres ruler"),
    ("línea raya", "line"),
    ("marcador cinta punto", "mark ribbon"),
    ("marcadores cintas", "marks ribbons"),
    ("marcar amarillo fluorescente", "mark yellow marker"),
    ("marcar fluorescente amarillo", "highlighter yellow fluorescent"),
    ("miniaturas panel", "panel sidebar"),
    ("no está la tarjeta", "the card isn't there"),
    ("no se ha podido comprobar", "it couldn't be checked"),
    ("no trae certificado", "it has no certificate"),
    ("noche negro fondo", "night black background"),
    ("nuevo escanear imagen", "new scan image"),
    ("nuevo juntar combinar", "new merge combine"),
    ("número saltar", "number jump"),
    ("ocultar muebles cotas plano", "hide layers drawing"),
    ("ordenar mover girar quitar", "sort move rotate remove organise"),
    ("papel", "paper"),
    ("portapapeles texto", "clipboard text"),
    ("predeterminado", "default"),
    ("presentación grande", "presentation big"),
    ("principio inicio", "beginning start"),
    ("revisión plano figura", "revision drawing shape"),
    ("revocado", "revoked"),
    ("rotar", "turn"),
    ("rúbrica", "handwritten initials"),
    ("seguidas pasar presentación", "continuous slides"),
    ("seleccionar", "choose"),
    ("señalar figura", "point shape"),
    ("siguiente", "next"),
    ("superficie metros cuadrados", "surface square metres"),
    ("texto", "text"),
    ("unir juntar insertar imagen páginas", "merge insert image pages"),
    ("unir juntar insertar páginas", "merge join insert pages"),
    ("versión", "version"),
    ("zoom ampliar aumentar", "enlarge magnify"),
    ("zoom cien", "zoom hundred"),
    ("zoom reducir", "reduce shrink"),
    ("zoom tamaño", "zoom size"),
    ("{} (hasta el {}), de {}", "{} (until {}), by {}"),
    ("{} de {} elegidas. Arrástralas para cambiarlas de sitio", "{} of {} selected. Drag them to move them"),
    ("{} de {}{}", "{} of {}{}"),
    ("{} páginas. Elige las que quieras cambiar", "{} pages. Select the ones you want to change"),
    ("«{}» está protegido. Su contraseña:", "“{}” is protected. Its password:"),
    ("«{}» no se puede escribir: solo hay letras de las lenguas de Europa occidental.", "“{}” can't be written: only letters from Western European languages are available."),
    ("¿Con qué certificado quieres firmar?", "Which certificate do you want to sign with?"),
    ("¿Cuánto mide esta línea de verdad? 5,20 m, 340 cm, o 1:100", "How long is this line really? 5.20 m, 340 cm, or 1:100"),
    ("¿Quieres guardar los cambios de «{}»?", "Do you want to save the changes to “{}”?"),
    ("¿Quieres usar la firma que tienes guardada?", "Do you want to use your saved signature?"),
    ("¿Quitar Folium de este equipo? Tus documentos no se tocan.", "Remove Folium from this computer? Your documents won't be touched."),
    ("¿Salir sin guardar lo que has hecho con las páginas?", "Exit without saving what you've done with the pages?"),
    ("Área", "Area"),
    ("Índice", "Contents"),
    ("Haz clic en un punto y en otro, o arrastra", "Click one point and then another, or drag"),
    ("Haz clic en cada esquina y vuelve a la primera, o arrastra para medir un rectángulo", "Click each corner and go back to the first one, or drag to measure a rectangle"),
    ("Haz clic en cada punto. Para acabar, Intro o doble clic", "Click each point. To finish, press Enter or double-click"),
    ("Recorrido", "Path"),
    ("Medir un recorrido", "Measure a path"),
    ("longitud tramos suma perímetro", "length segments sum perimeter"),
    ("Imán", "Snap"),
    ("Enganchar las medidas al plano", "Snap measurements to the drawing"),
    ("esquinas líneas ajustar", "corners lines adjust magnet"),
    ("Las medidas se enganchan a las esquinas y a las líneas del plano", "Measurements snap to the corners and lines of the drawing"),
    ("Las medidas no se enganchan a nada", "Measurements don't snap to anything"),
    ("¿A qué escala está el plano?", "What is the scale of this drawing?"),
    ("&Otra escala…", "&Another scale…"),
    ("Decir lo que mide esta &línea…", "Say how long this &line is…"),
    ("Sacarla de una &cota del plano…", "Get it from a &dimension in the drawing…"),
    ("¿A qué escala está? Por ejemplo, 1:75", "What is its scale? For example, 1:75"),
    ("No se entiende esa escala. Escribe, por ejemplo, 1:75.", "That scale isn't clear. Type, for example, 1:75."),
    ("Escala {} en esta página. Comprueba que una cota del plano mide lo que dice", "Scale {} on this page. Check that a dimension in the drawing measures what it says"),
    ("Escala {}", "Scale {}"),
    ("Cerrar el área", "Close the area"),
    ("Terminar", "Finish"),
    ("Quitar el último punto", "Remove the last point"),
    ("Cambiar la escala de esta página", "Change the scale of this page"),
    ("También con Retroceso", "Also with Backspace"),
    ("También con Intro o con el botón derecho", "Also with Enter or the right button"),
    ("&Copiar la lista", "&Copy the list"),
    ("Medidas copiadas. Puedes pegarlas en una hoja de cálculo", "Measurements copied. You can paste them into a spreadsheet"),
    ("Largo total", "Total length"),
    ("Superficie total", "Total area"),
    ("{} de {} medidas", "{} of {} measurements"),
    ("Aquí sale lo que midas, y lo que suma.", "What you measure appears here, with its total."),
    ("{} de perímetro", "{} perimeter"),
];

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::collections::BTreeSet;
    /// Todos los letreros del código están en la lista, y en la lista no sobra ninguno.
    #[test]
    fn estan_todos() {
        // los de las herramientas salen de su lista
        let mut hay: BTreeSet<String> = crate::ui::catalogo::letreros().into_iter().map(String::from).collect();
        let lee = |d| std::fs::read_dir(d).unwrap().map(|f| f.unwrap().path());
        for f in lee(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).chain(lee(concat!(env!("CARGO_MANIFEST_DIR"), "/src/ui"))) {
            if f.is_dir() || f.ends_with("idioma.rs") {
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
