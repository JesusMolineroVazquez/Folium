package es.folium.lector

import android.os.Handler
import android.os.Looper
import android.os.Process
import java.util.concurrent.Executors

/**
 * A dónde lleva un enlace o un renglón del índice: a un sitio del documento, medido en anchos de su página y sin decir lo que no se
 * sabe, o a una dirección de fuera.
 */
class Destino(val pagina: Int, val x: Float?, val y: Float?, val fuera: String?) {
    companion object {
        /** De los cuatro trozos que empiezan en [k]. */
        fun lee(v: List<String>, k: Int): Destino? {
            val i = v[k].toIntOrNull()
            val u = v[k + 3].ifEmpty { null }
            return if (i == null && u == null) null else Destino(i ?: 0, v[k + 1].toFloatOrNull(), v[k + 2].toFloatOrNull(), u)
        }
    }
}

/** Un renglón del índice. Los que cuelgan de él van detrás y tienen el [nivel] más alto. */
class Entrada(val titulo: String, val nivel: Int, val abierta: Boolean, val destino: Destino?) {
    companion object {
        /** Lo que da [Motor.indice]. */
        fun lee(t: String): List<Entrada> = t.lineSequence().mapNotNull { l ->
            val v = l.split('\t')
            if (v.size < 7) null else Entrada(v[6], v[0].toIntOrNull() ?: 0, v[1] == "1", Destino.lee(v, 2))
        }.toList()

        /** La que manda en un punto de una página: la última que empieza antes. */
        fun en(v: List<Entrada>, pagina: Int, y: Float): Int {
            var r = -1
            var rp = 0
            var ry = 0f
            for ((k, e) in v.withIndex()) {
                val d = e.destino?.takeIf { it.fuera == null } ?: continue
                val dy = d.y ?: 0f
                if (d.pagina > pagina || d.pagina == pagina && dy > y) continue
                if (r < 0 || d.pagina > rp || d.pagina == rp && dy >= ry) {
                    r = k
                    rp = d.pagina
                    ry = dy
                }
            }
            return r
        }
    }
}

/** Un trozo de página que lleva a otro sitio. Las medidas, en anchos de página. */
class Enlace(val x0: Float, val y0: Float, val x1: Float, val y1: Float, val destino: Destino) {
    /** Lo que hay de un punto a él: nada si está dentro. */
    private fun lejos(x: Float, y: Float) = maxOf(x0 - x, x - x1, maxOf(y0 - y, y - y1)).coerceAtLeast(0f)

    companion object {
        /** Lo que da [Motor.enlaces]. */
        fun lee(t: String): List<Enlace> = t.lineSequence().mapNotNull { l ->
            val v = l.split('\t')
            if (v.size < 8) return@mapNotNull null
            val c = FloatArray(4) { v[it].toFloatOrNull() ?: 0f }
            Destino.lee(v, 4)?.let { Enlace(c[0], c[1], c[2], c[3], it) }
        }.toList()

        /** El que se ha querido tocar: el más cercano, y si hay uno dentro de otro, el pequeño. Más allá de [holgura], ninguno. */
        fun en(v: List<Enlace>, x: Float, y: Float, holgura: Float) =
            v.filter { it.lejos(x, y) <= holgura }.minWithOrNull(compareBy({ it.lejos(x, y) }, { (it.x1 - it.x0) * (it.y1 - it.y0) }))
    }
}

/** Lee en su hilo los enlaces de las páginas que se ven. Se usa desde el hilo de la interfaz. */
class Enlaces(private val doc: Documento, private val alLeer: () -> Unit) {
    private val hilo = Executors.newSingleThreadExecutor()
    private val aqui = Handler(Looper.getMainLooper())
    private val hechos = LinkedHashMap<Int, List<Enlace>>(16, 0.75f, true)
    private val pedidos = HashSet<Int>()

    /** Se ha quedado alguna página sin pedir. */
    private var falta = false

    @Volatile
    private var cerrado = false

    /** Los de una página, si ya están; si no, los pide. */
    fun toma(i: Int): List<Enlace>? {
        hechos[i]?.let { return it }
        // si se pasa deprisa por muchas páginas no hace falta leerlos todos
        if (cerrado || i in pedidos) return null
        if (pedidos.size >= 4) {
            falta = true
            return null
        }
        pedidos.add(i)
        hilo.execute {
            // menos prisa que las teselas, pero no la mínima: a esa el teléfono casi no le da tiempo, y las teselas esperan a que suelte el documento
            Process.setThreadPriority(Process.THREAD_PRIORITY_DEFAULT + 4 * Process.THREAD_PRIORITY_LESS_FAVORABLE)
            val t = if (cerrado) null else doc.con { Motor.enlaces(it, i) }
            val v = t?.let { Enlace.lee(String(it, Charsets.UTF_8)) }
            aqui.post {
                pedidos.remove(i)
                if (v != null && !cerrado) {
                    hechos[i] = v
                    if (hechos.size > PAGINAS) hechos.remove(hechos.keys.first())
                }
                if (falta) {
                    falta = false
                    alLeer()
                }
            }
        }
        return null
    }

    fun cierra() {
        cerrado = true
        hilo.shutdown()
        hechos.clear()
    }

    private companion object {
        const val PAGINAS = 64
    }
}
