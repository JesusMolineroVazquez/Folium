package es.folium.lector

import android.graphics.Bitmap

/** El motor, que está en Rust. Nada de esto se llama desde el hilo de la interfaz. */
object Motor {
    const val NO_VALE = 0L
    const val PIDE_CLAVE = -1L

    init {
        System.loadLibrary("folium")
    }

    /** Se queda con [fd] y da el documento, [PIDE_CLAVE] o [NO_VALE]. */
    external fun abre(fd: Int, clave: ByteArray?): Long
    external fun cierra(libro: Long)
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
     * Falso si se ha dejado a medias.
     */
    external fun dibuja(
        libro: Long, senal: Long, bitmap: Bitmap, pagina: Int, ancho: Double, alto: Double, x: Long, y: Long, w: Int, h: Int,
    ): Boolean
}
