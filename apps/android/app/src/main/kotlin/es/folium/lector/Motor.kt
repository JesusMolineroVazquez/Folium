package es.folium.lector

import android.graphics.Bitmap

/** El motor, que está en Rust. Lo que lleva documento puede tardar, y no se llama desde el hilo de la interfaz. */
object Motor {
    const val NO_VALE = 0L
    const val PIDE_CLAVE = -1L

    init {
        System.loadLibrary("folium")
    }

    /** Lo más que puede gastar, en bytes. Si una página pide más, se queda a medias. */
    external fun limita(memoria: Long)

    /** Se queda con [fd] y da el documento, [PIDE_CLAVE] o [NO_VALE]. */
    external fun abre(fd: Int, clave: ByteArray?): Long
    external fun cierra(libro: Long)

    /** El mismo documento otra vez: hay que cerrarlo tantas veces como se haya abierto o pedido así. */
    external fun comparte(libro: Long): Long

    /** Suelta lo que solo se guarda para ir más deprisa. */
    external fun aligera(libro: Long)
    external fun paginas(libro: Long): Int

    /** Ancho y alto de una página, en puntos. */
    external fun medida(libro: Long, pagina: Int): FloatArray

    /** Los de todas, uno detrás de otro. */
    external fun medidas(libro: Long, senal: Long): FloatArray

    /** Una señal para dejar a medias lo que se esté haciendo. */
    external fun senal(): Long
    external fun pon(senal: Long, v: Boolean)
    external fun suelta(senal: Long)

    /**
     * Escribe directamente en [bitmap] los [w]×[h] píxeles que empiezan en ([x], [y]) de la página, que mide [ancho]×[alto] tal como se
     * ve: con [giro] cuartos de vuelta a la derecha y solo el trozo de [c0] a [c3], como en [Mira].
     * Falso si se ha dejado a medias. [leyendo] es otra señal que solo lo para mientras se lee la página: una vez leída vale para
     * cualquier trozo. De [noche], el papel sale oscuro y las fotos como son.
     */
    external fun dibuja(
        libro: Long, senal: Long, leyendo: Long, bitmap: Bitmap, pagina: Int, ancho: Double, alto: Double, x: Long, y: Long, w: Int, h: Int,
        noche: Boolean, giro: Int, c0: Int, c1: Int, c2: Int, c3: Int,
    ): Boolean

    /** Dibuja en [bitmap] la página entera en pequeño, a [w]×[h]. Falso si se ha dejado a medias. */
    external fun miniatura(libro: Long, senal: Long, bitmap: Bitmap, pagina: Int, giro: Int, w: Int, h: Int, noche: Boolean): Boolean

    /** Empieza a mirar en segundo plano por dónde se recorta cada página, así que no tarda; se devuelve con [sueltaRecortes]. */
    external fun recortes(libro: Long): Long
    external fun sueltaRecortes(recortes: Long)

    /** Que mire las páginas de [a] a [b], y luego las [n] de cada lado, de las [paginas] que hay. */
    external fun pideRecortes(recortes: Long, a: Int, b: Int, n: Int, paginas: Int)

    /** 1 si hay algo nuevo desde la última vez, más 2 si puede haberlo pronto. */
    external fun hayRecortes(recortes: Long): Int

    /** El trozo que se ve de cada página, cuatro números por cada una, como en [Mira]. [medidas] son las de todas, en puntos. */
    external fun cajasRecortes(recortes: Long, medidas: FloatArray): IntArray

    /** El índice del documento; lo entiende [Entrada.lee]. Puede tardar. */
    external fun indice(libro: Long): ByteArray

    /** Los enlaces de una página; los entiende [Enlace.lee]. */
    external fun enlaces(libro: Long, pagina: Int): ByteArray

    /** Las letras de una página; se devuelven con [sueltaLetras]. Todo va en puntos. */
    external fun letras(libro: Long, pagina: Int): Long
    external fun sueltaLetras(letras: Long)
    external fun cuantas(letras: Long): Int

    /** La letra que hay en un punto, o -1. */
    external fun letraEn(letras: Long, x: Float, y: Float, holgura: Float): Int

    /** Cuántas letras quedan antes de un punto. */
    external fun huecoEn(letras: Long, x: Float, y: Float): Int

    /** De dónde a dónde va la palabra de la letra [k], o la de al lado si es un espacio o una coma. */
    external fun palabra(letras: Long, k: Int): IntArray

    /** Lo que ocupan las letras de [a] a [b]: ocho números por cuadrilátero, sus cuatro esquinas. */
    external fun cajas(letras: Long, a: Int, b: Int): FloatArray

    /** La esquina de abajo de donde empieza, o de donde acaba, lo que va de [a] a [b]. */
    external fun punta(letras: Long, a: Int, b: Int, fin: Boolean): FloatArray

    /** Lo escrito entre dos sitios, en UTF-8 y hasta unos [tope] bytes. */
    external fun escrito(libro: Long, senal: Long, p0: Int, a: Int, p1: Int, b: Int, tope: Int): ByteArray

    /** Empieza a buscar en segundo plano desde una página, así que no tarda; se devuelve con [dejaDeBuscar]. */
    external fun busca(libro: Long, que: ByteArray, desde: Int): Long
    external fun dejaDeBuscar(busqueda: Long)

    /** Cuántas van, y un 1 si ya ha acabado. */
    external fun marcha(busqueda: Long): IntArray

    /** La primera que hay desde donde se empezó: la página, cuál de ella es y qué número hace. Vacío si no se sabe o no la hay. */
    external fun primera(busqueda: Long): IntArray
    external fun otra(busqueda: Long, pagina: Int, k: Int, adelante: Boolean): IntArray

    /** Las de una página: desde y hasta qué letra va cada una. */
    external fun halladas(busqueda: Long, pagina: Int): IntArray

    /** Las que caben en una lista, con su frase; las entiende [Hallazgo.lee]. */
    external fun resultados(busqueda: Long): ByteArray

    // ---- cambiar el documento: lo que no dice que tarda se puede llamar desde la interfaz ----

    /** Cuántas veces ha cambiado una página desde que se abrió. */
    external fun version(libro: Long, pagina: Int): Int

    /** Lo que se puede tocar de una página; lo entiende [Encima.lee]. Puede tardar la primera vez. */
    external fun encima(libro: Long, pagina: Int): ByteArray

    /** La anotación que hay en un punto, o -1. Todo va en puntos. */
    external fun notaEn(libro: Long, pagina: Int, x: Float, y: Float, holgura: Float): Long

    /** Resalta (0), subraya (1) o tacha (2) lo que hay entre dos sitios. */
    external fun marca(libro: Long, que: Int, p0: Int, a: Int, p1: Int, b: Int, tinta: Int): Boolean

    /** Dibuja un trazo, siguiendo el dibujo [sigue] si no es -1. Como casi todo lo de aquí, da cuál es, o -1. */
    external fun traza(libro: Long, pagina: Int, puntos: FloatArray, tinta: Int, grosor: Float, rotulador: Boolean, sigue: Long): Long
    external fun borra(libro: Long, pagina: Int, x: Float, y: Float, holgura: Float): Boolean
    external fun ponNota(libro: Long, pagina: Int, x: Float, y: Float, que: ByteArray, tinta: Int): Long
    external fun escribe(libro: Long, pagina: Int, id: Long, que: ByteArray): Long
    external fun coloca(libro: Long, pagina: Int, id: Long, caja: FloatArray): Long
    external fun quita(libro: Long, pagina: Int, id: Long): Boolean

    /** Pone la firma a mano: los puntos van de 0 a 1, todos seguidos, y [largos] dice cuántos tiene cada trazo. */
    external fun ponMano(libro: Long, pagina: Int, puntos: FloatArray, largos: IntArray, caja: FloatArray, tinta: Int, grosor: Float): Long

    /** Le cambia el color a algo ya puesto. */
    external fun pinta(libro: Long, pagina: Int, id: Long, tinta: Int): Long

    /** La primera letra de un texto que no se puede escribir en la página, o cero. */
    external fun sinLetra(que: ByteArray): Int

    /** Escribe algo que empieza en ese punto. [letra] es lo que mide, en puntos. */
    external fun ponTexto(libro: Long, pagina: Int, x: Float, y: Float, que: ByteArray, tinta: Int, letra: Float): Long

    /**
     * Las líneas de una figura a medio hacer, de la clase [que] de [Nota]: de cada una, cuántos puntos tiene, y luego los puntos. Aquí y en
     * lo que sigue, [puntos] son las dos puntas o las esquinas.
     */
    external fun lineas(que: Int, puntos: FloatArray, grosor: Float): FloatArray

    /** El segundo punto, en horizontal o en vertical con el primero si ya casi lo estaba. */
    external fun endereza(ax: Float, ay: Float, bx: Float, by: Float): FloatArray

    /** Deja puesta una figura o una medida, que necesita una escala. */
    external fun figura(libro: Long, pagina: Int, que: Int, puntos: FloatArray, tinta: Int, grosor: Float): Long

    /**
     * Lo que mide, para decirlo mientras se hace; vacío si faltan puntos o no hay escala. Con [modo] 0, entera; con 1, el tramo que se
     * lleva y lo que va sumando, y con 2, lo mismo de un cuadro.
     */
    external fun medido(libro: Long, pagina: Int, que: Int, puntos: FloatArray, modo: Int): ByteArray
    external fun hayEscala(libro: Long, pagina: Int, x: Float, y: Float): Boolean

    /** A cuánto está una página, como «1:100». Vacío si no se sabe. */
    external fun escala(libro: Long, pagina: Int): ByteArray

    /**
     * La esquina o la línea del plano que hay a menos de [cerca] de un punto: su sitio, y un 1 si es una esquina. Vacío si no hay nada, o
     * si la página aún no se ha leído con [preparaIman], que puede tardar. [desde] es el punto del que se viene.
     */
    external fun engancha(libro: Long, pagina: Int, x: Float, y: Float, cerca: Float, desde: FloatArray?): FloatArray
    external fun hayIman(libro: Long, pagina: Int): Boolean
    external fun preparaIman(libro: Long, pagina: Int)

    /** Los puntos que se le pueden mover a una flecha o a una medida, y llevar uno de ellos a otro sitio. */
    external fun puntas(libro: Long, pagina: Int, id: Long): FloatArray
    external fun muevePunto(libro: Long, pagina: Int, id: Long, cual: Int, x: Float, y: Float): Long

    /** Pone la escala de una página con lo que de verdad mide una línea: «5,20 m», «340 cm» o «1:100». Falso si no se entiende. */
    external fun ponEscala(libro: Long, pagina: Int, linea: FloatArray, dice: ByteArray, coma: Boolean): Boolean

    /** Rellena un campo con una de las tres cosas; las otras, nulas o -1. */
    external fun rellena(libro: Long, campo: Int, que: ByteArray?, puesto: Int, elegidas: IntArray?): Boolean
    external fun deshace(libro: Long, atras: Boolean): Boolean

    /** 1 si hay cambios sin guardar, más 2 si se puede deshacer, más 4 si se puede rehacer. */
    external fun estado(libro: Long): Int

    /**
     * Guarda los cambios detrás de lo que tiene el fichero que se abrió, del que [fd] lee y escribe. Da 0 si ha ido bien, 1 si el fichero
     * ya no es el mismo, 2 si no se puede escribir y 3 si el motor no ha sabido. Puede tardar.
     */
    external fun guarda(libro: Long, fd: Int): Int

    /** Escribe en [fd], que está vacío, el documento con los cambios, o con la firma que da [acaba]. Puede tardar. */
    external fun copia(libro: Long, fd: Int, cola: ByteArray?): Int
    external fun guardado(libro: Long)

    /** Qué documento es, para saber de cuál son los cambios de un [borrador]. */
    external fun huella(libro: Long): ByteArray
    external fun borrador(libro: Long): ByteArray
    external fun aplica(libro: Long, borrador: ByteArray): Boolean

    // ---- listas ----

    /** Las capas del documento; las entiende [Capa.lee]. */
    external fun capas(libro: Long): ByteArray
    external fun ponCapa(libro: Long, capa: Int, puesta: Boolean): Boolean

    /** Empieza a leer en segundo plano todo lo que hay puesto en el documento, así que no tarda; se devuelve con [sueltaNotas]. */
    external fun notas(libro: Long): Long

    /** Lo que suman las medidas leídas: lo largo y, tras un tabulador, lo que encierran. */
    external fun totalesNotas(notas: Long): ByteArray
    external fun sueltaNotas(notas: Long)
    external fun estanNotas(notas: Long): Boolean

    /** Lo leído hasta ahora; lo entiende [Puesta.lee]. Puede tardar si ha cambiado mucho. */
    external fun filasNotas(notas: Long): ByteArray

    // ---- documentos nuevos ----

    /** Un documento de una página que es esa foto en JPEG, o [NO_VALE]. Se cierra como los demás. */
    external fun deFoto(jpeg: ByteArray): Long

    /**
     * Escribe en [fd], que está vacío, un documento con esas páginas: de qué documento es cada una, cuál es y cuántos cuartos de vuelta se
     * le dan. Da lo mismo que [guarda]. Puede tardar; [senal] lo deja a medias.
     */
    external fun monta(libros: LongArray, paginas: IntArray, giros: IntArray, fd: Int, senal: Long): Int

    /** Cuántas páginas lleva escritas [monta]. */
    external fun vanPaginas(): Int

    /** Lo que no pasa al documento nuevo: 1 si son las firmas digitales, más 2 si es la contraseña. */
    external fun sePierde(libros: LongArray): Int

    // ---- firmas con certificado ----

    /** -1 si no trae firmas; si no, lo que deja hacer quien firmó: 1 nada, 2 rellenar y firmar, 3 también notas; 0, no lo dice. */
    external fun permiso(libro: Long): Int

    /** Las firmas que trae, ya comprobadas; las entiende [Firma.lee]. Puede tardar. */
    external fun firmas(libro: Long): ByteArray

    /** De quién es un certificado y quién lo da. */
    external fun titular(der: ByteArray): ByteArray

    /** Por qué no se ha podido firmar. */
    external fun porque(): ByteArray

    /**
     * Prepara una firma, en el campo [campo] o, si es -1, en el sitio [caja] de la [pagina]; con [caja] nula no se ve. [cadena] son los
     * certificados seguidos y [largos] lo que mide cada uno. Lo que da se acaba con [acaba] o con [noFirma]; 0 si no se puede. Puede tardar.
     */
    external fun prepara(
        libro: Long, cadena: ByteArray, largos: IntArray, campo: Int, pagina: Int, caja: FloatArray?, letrero: ByteArray, puntos: FloatArray?,
        trozos: IntArray?, forma: Float, tinta: Int, grosor: Float, motivo: ByteArray, hora: Long, huso: Int,
    ): Long

    /** Lo que hay que firmar con la clave, con SHA-256. */
    external fun porFirmar(firmando: Long): ByteArray
    external fun acaba(firmando: Long, firma: ByteArray): ByteArray?
    external fun noFirma(firmando: Long)
}
