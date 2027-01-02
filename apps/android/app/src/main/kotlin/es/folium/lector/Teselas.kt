package es.folium.lector

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.os.Process
import android.os.SystemClock
import kotlin.concurrent.thread
import kotlin.math.abs
import kotlin.math.ln

/** Un trozo de página a un tamaño: la página, su ancho en píxeles, la columna y la fila, si tiene el papel oscuro, cómo se mira y cuántas veces había cambiado. */
data class Clave(val pagina: Int, val ancho: Int, val x: Int, val y: Int, val noche: Boolean, val mira: Mira = Mira(), val version: Int = 0)

/** Una página entera en pequeño: lo que mide, en píxeles, si tiene el papel oscuro, cuántos cuartos de vuelta lleva y cuántas veces había cambiado. */
data class Mini(val pagina: Int, val ancho: Int, val alto: Int, val noche: Boolean, val giro: Int, val version: Int = 0)

class Tesela(val clave: Clave, val mapa: Bitmap, val w: Int, val h: Int) {
    /** El último fotograma en que se ha visto. */
    var visto = 0L

    /** El fotograma en que se acabó. */
    var hecha = 0L

    /** Lo mismo a la mitad y a la cuarta parte, para encogerla sin que se pierdan líneas. Están un poco después que la tesela. */
    @Volatile
    var menores: List<Bitmap> = emptyList()
}

/**
 * Dibuja teselas en su propio hilo, primero las que se ven, y las guarda. El motor escribe en la memoria de cada bitmap y la tarjeta
 * gráfica la lee de ahí; los bitmaps que ya no hacen falta se vuelven a usar.
 *
 * [tope] son los bytes que pueden ocupar, sin contar las reducidas, que añaden como mucho un tercio; [avisa] se llama desde el hilo de trabajo cada vez que acaba una, y [hayMini], cada vez que
 * acaba una página en pequeño.
 */
class Teselas(
    private val doc: Documento, val lado: Int, val alto: Int, private val tope: Long, private val hayMini: () -> Unit, private val avisa: () -> Unit,
) {
    private val cerrojo = Object()
    private val senal = Motor.senal()
    private val leyendo = Motor.senal()
    private val pedidos = ArrayList<Clave>()
    private val altos = HashMap<Clave, Int>()
    private var haciendo: Clave? = null

    /** Las últimas que se han pedido, hechas o no: no se tiran para hacer sitio a otras. */
    private var queridas: Set<Clave> = emptySet()

    /** El ancho de página al que se vuelve siempre, y el de ahora. */
    private var normal = 0
    private var actual = 0
    private val hechas = HashMap<Clave, Tesela>()
    private val libres = ArrayList<Bitmap>()
    private var bytes = 0L
    private var fotograma = 10L
    private val luego = ArrayDeque<(Long, Long) -> Boolean>()
    private val minis = ArrayList<Mini>()
    private val enPequeno = LinkedHashMap<Mini, Bitmap>(16, 0.75f, true)
    private var bytesMini = 0L
    private var fin = false

    /** Se está haciendo lo de [luego] o una página en pequeño: si hace falta una tesela, que espere. */
    private var entretenido = false

    init {
        thread(name = "teselas") {
            // el motor crea hilos que heredan esta prisa: por debajo de la interfaz, la nuestra y la del teléfono
            Process.setThreadPriority(Process.THREAD_PRIORITY_DEFAULT + 2 * Process.THREAD_PRIORITY_LESS_FAVORABLE)
            trabaja()
        }
    }

    /** Lo que viene tardando una, en milisegundos. */
    private var tarda = 0.0

    /** Dibujar este documento cuesta: más vale no adelantar mucho trabajo. */
    val lento get() = synchronized(cerrojo) { tarda > 120 }

    /**
     * Varias han costado lo suyo, que la primera puede ser por leer la página: compensa tenerla dibujada ampliada antes de que se amplíe.
     */
    @Volatile
    var pesado = false
        private set
    private var lentas = 0

    /** Cuántas caben en la memoria que hay. */
    val caben = caben(tope, lado, alto)

    /** Para medir: cuántas se han hecho, lo que han tardado entre todas y la que más. */
    var cuenta = 0
    var suma = 0L
    var peor = 0L

    /**
     * Cambia lo que hay que hacer, por orden de prisa. Lo que se estaba dibujando y ya no hace falta se deja a medias. Las primeras
     * [vistas] son las que se ven; de las demás, solo las que caben: si no, unas echarían a otras y no se acabaría nunca.
     *
     * [w] es el ancho de página con que se está viendo, y [base], con el que se empieza.
     */
    fun pide(todas: List<Clave>, vistas: Int, w: Int, base: Int, altoDe: (Clave) -> Int) = synchronized(cerrojo) {
        if (fin) return@synchronized
        val v = todas.distinct().take(maxOf(vistas, caben))
        queridas = v.toHashSet()
        normal = base
        actual = w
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
            // lo que se adelanta no hace esperar a lo que se ve
            if (sigue && v.indexOf(h) >= vistas && v.subList(0, minOf(vistas, v.size)).any { it !in hechas }) {
                sigue = false
                altos[h] = altoDe(h)
                pedidos.add(h)
            }
            Motor.pon(senal, !sigue)
            Motor.pon(leyendo, v.none { it.pagina == h.pagina })
        }
        cerrojo.notifyAll()
    }

    /** Algo que hacer cuando no haya teselas que dibujar. Si da falso porque se le ha interrumpido, se vuelve a intentar. */
    fun luego(f: (libro: Long, senal: Long) -> Boolean) = synchronized(cerrojo) {
        luego.addLast(f)
        cerrojo.notifyAll()
    }

    /** Cambia las páginas en pequeño que hay que dibujar, que esperan a todo lo demás. */
    fun pideMinis(v: List<Mini>) = synchronized(cerrojo) {
        minis.clear()
        v.filterTo(minis) { it !in enPequeno }
        cerrojo.notifyAll()
    }

    fun mini(k: Mini): Bitmap? = synchronized(cerrojo) { enPequeno[k] }

    /** Hay que llamarlo antes de pintar cada fotograma: lo que se ha visto en los últimos no se toca. */
    fun empieza() = synchronized(cerrojo) { fotograma++ }

    fun toma(k: Clave): Tesela? = synchronized(cerrojo) { hechas[k]?.also { it.visto = fotograma } }

    fun hay(k: Clave) = synchronized(cerrojo) { hechas.containsKey(k) }

    /** Por qué fotograma va. */
    val ahora get() = synchronized(cerrojo) { fotograma }

    /** Todas las teselas que hay de una página mirada así, a cualquier tamaño. Antes de pintarlas hay que pasarlas por [usa]. */
    fun de(pagina: Int, mira: Mira): List<Tesela> = synchronized(cerrojo) { hechas.values.filter { it.clave.pagina == pagina && it.clave.mira == mira } }

    /** Las que siguen estando, que ya no se tocan mientras se pintan. */
    fun usa(v: List<Tesela>) = synchronized(cerrojo) { v.filter { hechas[it.clave] === it }.onEach { it.visto = fotograma } }

    /** Ya no se ve: se para lo que se esté haciendo y solo se guarda lo último que se ha visto. */
    fun descansa() = synchronized(cerrojo) {
        if (fin) return@synchronized
        pedidos.clear()
        luego.clear()
        minis.clear()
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
     * La que menos falta hace: antes las que llevan más tiempo sin verse, y las del tamaño normal al final, que son lo que se enseña al
     * moverse. Si hace falta se quitan hasta las que se están viendo borrosas debajo de las buenas. Con el cerrojo echado.
     */
    private fun sobra() = hechas.values.filter { it.clave !in queridas }.minWithOrNull(
        compareBy({ it.clave.ancho == normal }, { it.visto }, { -abs(ln(it.clave.ancho.toDouble() / actual.coerceAtLeast(1))) }),
    )

    /**
     * Un bitmap para una tesela. Si ya se ha llegado al tope, el de la que sobra. El de una que se ha visto en los últimos fotogramas no
     * se vuelve a usar, porque lo puede estar leyendo la tarjeta gráfica: se deja ir. Con el cerrojo echado.
     */
    private fun bitmap(w: Int, h: Int): Bitmap {
        val entero = w * 2 > lado || h * 2 > alto
        if (entero && libres.isNotEmpty()) return libres.removeAt(libres.size - 1)
        val (bw, bh) = if (entero) lado to alto else w to h
        while (bytes + bw * bh * 4L > tope) {
            val v = sobra() ?: break
            hechas.remove(v.clave)
            if (entero && v.mapa.width == lado && v.mapa.height == alto && v.visto <= fotograma - 4) return v.mapa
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
            var mini: Mini? = null
            var total = 0
            var mapa: Bitmap? = null
            var w = 0
            var h = 0
            synchronized(cerrojo) {
                while (!fin && pedidos.isEmpty() && luego.isEmpty() && minis.isEmpty()) cerrojo.wait()
                if (fin) {
                    hechas.clear()
                    libres.clear()
                    enPequeno.clear()
                    Motor.suelta(senal)
                    Motor.suelta(leyendo)
                    return
                }
                Motor.pon(senal, false)
                Motor.pon(leyendo, false)
                if (pedidos.isEmpty()) {
                    tarea = luego.removeFirstOrNull()
                    if (tarea == null) mini = minis.removeAt(0)
                    entretenido = true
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
            mini?.let {
                hazMini(it)
                continue
            }
            val hecha = tarea?.let { t -> doc.con { t(it, senal) } } ?: true
            val c = k
            if (c == null) {
                synchronized(cerrojo) {
                    entretenido = false
                    if (!hecha && pedidos.isNotEmpty()) tarea?.let(luego::addFirst)
                }
                continue
            }
            val m = mapa
            val t0 = SystemClock.elapsedRealtime()
            val bien = m != null && doc.con {
                Motor.dibuja(it, senal, leyendo, m, c.pagina, c.ancho.toDouble(), total.toDouble(), c.x.toLong() * lado, c.y.toLong() * alto, w, h, c.noche, c.mira.giro, c.mira.x0, c.mira.y0, c.mira.x1, c.mira.y1)
            } == true
            if (m == null) Thread.sleep(200)
            // que la tarjeta gráfica la vaya cogiendo ya, y no al pintar
            if (bien) m!!.prepareToDraw()
            var nueva: Tesela? = null
            synchronized(cerrojo) {
                haciendo = null
                if (bien) {
                    val ms = SystemClock.elapsedRealtime() - t0
                    tarda += (ms - tarda) * 0.25
                    if (ms > 100 && ++lentas >= 2) pesado = true
                    cuenta++
                    suma += ms
                    peor = maxOf(peor, ms)
                    nueva = Tesela(c, m!!, w, h).also {
                        it.visto = fotograma - 4
                        it.hecha = fotograma
                    }
                    hechas[c] = nueva
                } else if (m != null) {
                    if (m.width == lado && m.height == alto) libres.add(m) else bytes -= m.allocationByteCount
                }
            }
            avisa()
            // su bitmap solo se vuelve a usar desde este hilo
            nueva?.let { it.menores = reduce(it) }
        }
    }

    private val suave = Paint(Paint.FILTER_BITMAP_FLAG)

    private fun reduce(t: Tesela): List<Bitmap> {
        val v = ArrayList<Bitmap>()
        var (b, w, h) = Triple(t.mapa, t.w, t.h)
        try {
            while (v.size < 2 && w > 1 && h > 1) {
                val (mw, mh) = (w + 1) / 2 to (h + 1) / 2
                val m = Bitmap.createBitmap(mw, mh, Bitmap.Config.ARGB_8888)
                // justo a la mitad, cada píxel es la media de cuatro
                Canvas(m).drawBitmap(b, Rect(0, 0, w, h), Rect(0, 0, mw, mh), suave)
                m.setHasAlpha(false)
                m.prepareToDraw()
                v.add(m)
                b = m
                w = mw
                h = mh
            }
        } catch (e: OutOfMemoryError) {
            // se encoge la que haya
        }
        return v
    }

    private fun hazMini(k: Mini) {
        val b = try {
            Bitmap.createBitmap(k.ancho, k.alto, Bitmap.Config.ARGB_8888).also { it.setHasAlpha(false) }
        } catch (e: OutOfMemoryError) {
            null
        }
        val bien = b != null && doc.con { Motor.miniatura(it, senal, b, k.pagina, k.giro, k.ancho, k.alto, k.noche) } == true
        synchronized(cerrojo) {
            entretenido = false
            if (bien) {
                enPequeno.put(k, b!!)?.let { bytesMini -= it.allocationByteCount }
                bytesMini += b.allocationByteCount
                val v = enPequeno.values.iterator()
                while (bytesMini > TOPE_MINIS && enPequeno.size > 1) {
                    bytesMini -= v.next().allocationByteCount
                    v.remove()
                }
            } else if (b != null && !fin && pedidos.isNotEmpty()) {
                // se ha dejado por algo con más prisa
                minis.add(0, k)
            }
        }
        if (bien) hayMini()
    }

    companion object {
        /** Lo que pueden ocupar las páginas en pequeño. */
        private const val TOPE_MINIS = 32L shl 20

        /** Cuántas teselas caben en [tope] bytes, dejando sitio para alguna de otro tamaño. */
        fun caben(tope: Long, lado: Int, alto: Int) = (tope / (lado * alto * 4L) - 4).coerceAtLeast(1).toInt()
    }
}
