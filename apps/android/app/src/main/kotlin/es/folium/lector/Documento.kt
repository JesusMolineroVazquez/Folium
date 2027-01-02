package es.folium.lector

import android.os.ParcelFileDescriptor
import kotlin.concurrent.thread

/** Un documento abierto. Lo usan varios hilos, así que solo se suelta cuando han acabado todos. */
class Documento private constructor(private val libro: Long, val paginas: Int, val primera: FloatArray) {
    private var usos = 1
    private var cerrado = false

    /** Hace algo con el documento, salvo que ya esté cerrado. */
    fun <T> con(f: (Long) -> T): T? {
        synchronized(this) {
            if (cerrado) return null
            usos++
        }
        try {
            return f(libro)
        } finally {
            suelta()
        }
    }

    private fun suelta() {
        val ultimo = synchronized(this) { --usos == 0 }
        if (ultimo) Motor.cierra(libro)
    }

    fun cierra() {
        synchronized(this) {
            if (cerrado) return
            cerrado = true
        }
        // soltar un documento grande también lleva su tiempo
        thread { suelta() }
    }

    /** El mismo, que sigue abierto aunque este se cierre. Nulo si ya lo está. */
    fun otro(): Documento? = con { Documento(Motor.comparte(it), paginas, primera) }

    class PideClave : Exception()
    class NoVale : Exception()

    companion object {
        fun abre(f: ParcelFileDescriptor, clave: String?): Documento {
            val l = Motor.abre(f.detachFd(), clave?.toByteArray())
            if (l == Motor.PIDE_CLAVE) throw PideClave()
            if (l == Motor.NO_VALE) throw NoVale()
            return Documento(l, Motor.paginas(l), Motor.medida(l, 0))
        }

        /** Una foto en JPEG, que es un documento de una página. Nulo si no se entiende. */
        fun deFoto(jpeg: ByteArray): Documento? = Motor.deFoto(jpeg).takeIf { it != Motor.NO_VALE }?.let { Documento(it, 1, Motor.medida(it, 0)) }
    }
}
