package es.folium.lector

import android.graphics.Bitmap
import android.os.Process
import kotlin.concurrent.thread

/** Un trozo de página a un tamaño: la página, su ancho en píxeles, la columna y la fila, y si tiene el papel oscuro. */
data class Clave(val pagina: Int, val ancho: Int, val x: Int, val y: Int, val noche: Boolean)

class Tesela(val clave: Clave, val mapa: Bitmap, val w: Int, val h: Int) {
    /** El último fotograma en que se ha visto. */
    var visto = 0L
}

/**
 * Dibuja teselas en su propio hilo, primero las que se ven, y las guarda. El motor escribe en la memoria de cada bitmap y la tarjeta
 * gráfica la lee de ahí; los bitmaps que ya no hacen falta se vuelven a usar.
 *
 * [tope] son los bytes que pueden ocupar; [avisa] se llama desde el hilo de trabajo cada vez que acaba una.
 */
class Teselas(private val doc: Documento, val lado: Int, val alto: Int, private val tope: Long, private val avisa: () -> Unit) {
    private val cerrojo = Object()
    private val senal = Motor.senal()
    private val leyendo = Motor.senal()
    private val pedidos = ArrayList<Clave>()
    private val altos = HashMap<Clave, Int>()
    private var haciendo: Clave? = null
    private val hechas = HashMap<Clave, Tesela>()
    private val libres = ArrayList<Bitmap>()
    private var bytes = 0L
    private var fotograma = 10L
    private var luego: ((Long, Long) -> Boolean)? = null
    private var fin = false

    /** Se está haciendo lo de [luego]: si hace falta una tesela, que espere. */
    private var entretenido = false

    init {
        thread(name = "teselas") {
            // el motor crea hilos que heredan esta prisa: por debajo de la interfaz, la nuestra y la del teléfono
            Process.setThreadPriority(Process.THREAD_PRIORITY_DEFAULT + 2 * Process.THREAD_PRIORITY_LESS_FAVORABLE)
            trabaja()
        }
    }

    /** Cambia lo que hay que hacer, por orden de prisa. Lo que se estaba dibujando y ya no hace falta se deja a medias. */
    fun pide(v: List<Clave>, altoDe: (Clave) -> Int) = synchronized(cerrojo) {
        if (fin) return@synchronized
        pedidos.clear()
        altos.clear()
        val h = haciendo
        var sigue = false
        for (k in v) {
            if (k == h) sigue = true
            else if (!hechas.containsKey(k) && altos.put(k, altoDe(k)) == null) pedidos.add(k)
        }
        if (entretenido && pedidos.isNotEmpty()) Motor.pon(senal, true)
        if (h != null) {
            Motor.pon(senal, !sigue)
            Motor.pon(leyendo, v.none { it.pagina == h.pagina })
        }
        cerrojo.notifyAll()
    }

    /** Algo que hacer cuando no haya teselas que dibujar. Si da falso porque se le ha interrumpido, se vuelve a intentar. */
    fun luego(f: (libro: Long, senal: Long) -> Boolean) = synchronized(cerrojo) {
        luego = f
        cerrojo.notifyAll()
    }

    /** Hay que llamarlo antes de pintar cada fotograma: lo que se ha visto en los últimos no se toca. */
    fun empieza() = synchronized(cerrojo) { fotograma++ }

    fun toma(k: Clave): Tesela? = synchronized(cerrojo) { hechas[k]?.also { it.visto = fotograma } }

    /**
     * Las teselas de una página que no son de ese ancho o de ese papel, para enseñar algo mientras se dibuja la buena: de menor a mayor,
     * y a igual tamaño encima las del papel que toca.
     */
    fun otras(pagina: Int, ancho: Int, noche: Boolean): List<Tesela> = synchronized(cerrojo) {
        hechas.values.filter { it.clave.pagina == pagina && (it.clave.ancho != ancho || it.clave.noche != noche) }
            .onEach { it.visto = fotograma }.sortedWith(compareBy({ it.clave.ancho }, { it.clave.noche == noche }))
    }

    /** Ya no se ve: se para lo que se esté haciendo y solo se guarda lo último que se ha visto. */
    fun descansa() = synchronized(cerrojo) {
        if (fin) return@synchronized
        pedidos.clear()
        luego = null
        Motor.pon(senal, true)
        Motor.pon(leyendo, true)
        for (m in libres) bytes -= m.allocationByteCount
        libres.clear()
        hechas.values.removeAll { t ->
            (t.visto < fotograma).also { if (it) bytes -= t.mapa.allocationByteCount }
        }
    }

    val ocupado get() = synchronized(cerrojo) { pedidos.isNotEmpty() || haciendo != null }

    fun cierra() = synchronized(cerrojo) {
        if (!fin) {
            fin = true
            Motor.pon(senal, true)
            Motor.pon(leyendo, true)
            cerrojo.notifyAll()
        }
    }

    /**
     * Un bitmap para una tesela. Si ya se ha llegado al tope, el de la que hace más que no se ve; las de los últimos fotogramas no se
     * tocan, porque las puede estar leyendo la tarjeta gráfica. Con el cerrojo echado.
     */
    private fun bitmap(w: Int, h: Int): Bitmap {
        val entero = w * 2 > lado || h * 2 > alto
        if (entero && libres.isNotEmpty()) return libres.removeAt(libres.size - 1)
        val (bw, bh) = if (entero) lado to alto else w to h
        while (bytes + bw * bh * 4L > tope) {
            val v = hechas.values.minByOrNull { it.visto }?.takeIf { it.visto <= fotograma - 4 } ?: break
            hechas.remove(v.clave)
            if (entero && v.mapa.width == lado && v.mapa.height == alto) return v.mapa
            bytes -= v.mapa.allocationByteCount
        }
        val b = Bitmap.createBitmap(bw, bh, Bitmap.Config.ARGB_8888)
        b.setHasAlpha(false)
        bytes += b.allocationByteCount
        return b
    }

    private fun trabaja() {
        while (true) {
            var tarea: ((Long, Long) -> Boolean)? = null
            var k: Clave? = null
            var total = 0
            var mapa: Bitmap? = null
            var w = 0
            var h = 0
            synchronized(cerrojo) {
                while (!fin && pedidos.isEmpty() && luego == null) cerrojo.wait()
                if (fin) {
                    hechas.clear()
                    libres.clear()
                    Motor.suelta(senal)
                    Motor.suelta(leyendo)
                    return
                }
                Motor.pon(senal, false)
                Motor.pon(leyendo, false)
                if (pedidos.isEmpty()) {
                    tarea = luego
                    entretenido = true
                    luego = null
                } else {
                    val c = pedidos.removeAt(0)
                    k = c
                    haciendo = c
                    total = altos[c] ?: 1
                    w = minOf(lado.toLong(), c.ancho - c.x.toLong() * lado).toInt().coerceAtLeast(1)
                    h = minOf(alto.toLong(), total - c.y.toLong() * alto).toInt().coerceAtLeast(1)
                    mapa = try {
                        bitmap(w, h)
                    } catch (e: OutOfMemoryError) {
                        null
                    }
                }
            }
            val hecha = tarea?.let { t -> doc.con { t(it, senal) } } ?: true
            val c = k
            if (c == null) {
                synchronized(cerrojo) {
                    entretenido = false
                    if (!hecha && luego == null && pedidos.isNotEmpty()) luego = tarea
                }
                continue
            }
            val m = mapa
            val bien = m != null && doc.con {
                Motor.dibuja(it, senal, leyendo, m, c.pagina, c.ancho.toDouble(), total.toDouble(), c.x.toLong() * lado, c.y.toLong() * alto, w, h, c.noche)
            } == true
            if (m == null) Thread.sleep(200)
            // que la tarjeta gráfica la vaya cogiendo ya, y no al pintar
            if (bien) m!!.prepareToDraw()
            synchronized(cerrojo) {
                haciendo = null
                if (bien) {
                    hechas[c] = Tesela(c, m!!, w, h).also { it.visto = fotograma - 4 }
                } else if (m != null) {
                    if (m.width == lado && m.height == alto) libres.add(m) else bytes -= m.allocationByteCount
                }
            }
            avisa()
        }
    }
}
