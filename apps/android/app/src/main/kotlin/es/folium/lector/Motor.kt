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
     * Escribe directamente en [bitmap] los [w]×[h] píxeles que empiezan en ([x], [y]) de la página, que entera mide [ancho]×[alto].
     * Falso si se ha dejado a medias. [leyendo] es otra señal que solo lo para mientras se lee la página: una vez leída vale para
     * cualquier trozo. De [noche], el papel sale oscuro y las fotos como son.
     */
    external fun dibuja(
        libro: Long, senal: Long, leyendo: Long, bitmap: Bitmap, pagina: Int, ancho: Double, alto: Double, x: Long, y: Long, w: Int, h: Int,
        noche: Boolean,
    ): Boolean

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
}
