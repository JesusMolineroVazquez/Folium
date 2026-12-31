package es.folium.lector

import android.os.Handler
import android.os.Looper
import java.util.concurrent.Executors

/** Las letras de una página, que tiene el motor. Las medidas y los sitios van en puntos. Solo para el hilo de la interfaz. */
class Letras(private var letras: Long, val ancho: Float, val alto: Float) {
    val cuantas = Motor.cuantas(letras)

    /** La última vez que se ha pintado encima de su página. */
    var vista = 0L

    /** La letra que hay en un punto, o -1. */
    fun en(x: Float, y: Float, holgura: Float) = if (letras == 0L) -1 else Motor.letraEn(letras, x, y, holgura)

    /** Cuántas letras quedan antes de un punto. */
    fun hueco(x: Float, y: Float) = if (letras == 0L) 0 else Motor.huecoEn(letras, x, y)
    fun palabra(k: Int): IntArray = if (letras == 0L) intArrayOf(k, k) else Motor.palabra(letras, k)
    fun cajas(a: Int, b: Int): FloatArray = if (letras == 0L) FloatArray(0) else Motor.cajas(letras, a, b)
    fun punta(a: Int, b: Int, fin: Boolean): FloatArray? =
        if (letras == 0L) null else Motor.punta(letras, a, b, fin).takeIf { it.isNotEmpty() }

    fun suelta() {
        if (letras != 0L) Motor.sueltaLetras(letras)
        letras = 0
    }
}

/** Lee en su hilo las letras de las páginas que hagan falta y guarda las últimas. Se usa desde el hilo de la interfaz. */
class Lecturas(private val doc: Documento, private val alLeer: () -> Unit) {
    private val hilo = Executors.newSingleThreadExecutor()
    private val aqui = Handler(Looper.getMainLooper())
    private val hechas = LinkedHashMap<Int, Letras>(16, 0.75f, true)
    private val esperan = HashMap<Int, ArrayList<(Letras) -> Unit>>()
    private val para = Motor.senal()

    @Volatile
    private var cerrado = false

    /** Cada vez que se pinta es uno más: lo que se acaba de usar para pintar no se suelta. */
    var cuadro = 0L

    /** Las de una página, si ya están; si no, las pide. */
    fun toma(i: Int): Letras? {
        con(i) {}
        return hechas[i]?.also { it.vista = cuadro }
    }

    /** Hace algo con las letras de una página en cuanto estén. */
    fun con(i: Int, f: (Letras) -> Unit) {
        if (cerrado) return
        hechas[i]?.let { return f(it) }
        val cola = esperan[i]
        if (cola != null) {
            cola.add(f)
            return
        }
        esperan[i] = arrayListOf(f)
        hilo.execute {
            val m = if (cerrado) null else doc.con { Motor.letras(it, i) to Motor.medida(it, i) }
            aqui.post { if (m != null) llegan(i, Letras(m.first, m.second[0], m.second[1])) }
        }
    }

    private fun llegan(i: Int, l: Letras) {
        val cola = esperan.remove(i)
        if (cerrado) return l.suelta()
        l.vista = cuadro
        hechas[i] = l
        cola?.forEach { it(l) }
        var cuantas = hechas.values.sumOf { it.cuantas.toLong() }
        val v = hechas.values.iterator()
        while (v.hasNext() && (hechas.size > PAGINAS || cuantas > LETRAS)) {
            val u = v.next()
            if (u.vista == cuadro) continue
            cuantas -= u.cuantas
            v.remove()
            u.suelta()
        }
        alLeer()
    }

    /** Lo escrito entre dos sitios, leído en segundo plano. */
    fun escrito(a: Sitio, b: Sitio, tope: Int, f: (String) -> Unit) {
        if (cerrado) return
        hilo.execute {
            val t = doc.con { Motor.escrito(it, para, a.pagina, a.letra, b.pagina, b.letra, tope) } ?: return@execute
            val s = String(t, Charsets.UTF_8)
            aqui.post { if (!cerrado) f(s) }
        }
    }

    fun cierra() {
        cerrado = true
        Motor.pon(para, true)
        hilo.execute { Motor.suelta(para) }
        hilo.shutdown()
        hechas.values.forEach { it.suelta() }
        hechas.clear()
    }

    private companion object {
        const val PAGINAS = 24
        const val LETRAS = 1_000_000L
    }
}

/** Un sitio entre dos letras: la página y cuántas letras quedan antes. */
data class Sitio(val pagina: Int, val letra: Int) : Comparable<Sitio> {
    override fun compareTo(other: Sitio) = compareValuesBy(this, other, { it.pagina }, { it.letra })
}
