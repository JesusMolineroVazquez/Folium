package es.folium.lector

import kotlin.math.ceil
import kotlin.math.roundToInt

/**
 * Dónde cae cada página cuando van una debajo de otra, o de dos en dos. Todas se ven igual de anchas, y ese ancho es la unidad: ampliar es
 * solo multiplicar.
 */
class Plano(private val altos: FloatArray, private val doble: Boolean = false, private val portada: Boolean = false) {
    val paginas get() = altos.size

    /** Cuántas filas hay. Si no van de dos en dos, cada página es una. */
    val filas = if (altos.isEmpty()) 0 else fila(altos.size - 1) + 1

    /** Dónde empieza cada fila, y al final el alto de todo. */
    private val y = DoubleArray(filas + 1)

    init {
        var v = 0.0
        for (f in 0 until filas) {
            y[f] = v
            v += deFila(f).maxOf { altos[it] } + HUECO
        }
        y[filas] = v - HUECO
    }

    /** Lo ancho que es todo. */
    val anchura get() = if (doble) 2 + LOMO else 1.0
    val total get() = y[filas]

    fun fila(i: Int) = if (!doble) i else if (portada) (i + 1) / 2 else i / 2

    /** Las páginas que van en una fila. */
    fun deFila(f: Int): IntRange {
        if (!doble) return f..f
        val a = if (portada) 2 * f - 1 else 2 * f
        return maxOf(a, 0)..minOf(a + 1, altos.size - 1)
    }

    fun alto(i: Int) = altos[i].toDouble()
    fun arriba(i: Int) = y[fila(i)]
    fun izquierda(i: Int) = if (doble && (i % 2 == 1) != portada) 1 + LOMO else 0.0
    fun arribaDe(f: Int) = y[f]
    fun altoDe(f: Int) = (if (f + 1 < filas) y[f + 1] - HUECO else y[filas]) - y[f]

    /** La fila que hay a esa altura, o la que empieza después si cae en un hueco. */
    fun filaEn(v: Double): Int {
        var a = 0
        var b = filas
        while (b - a > 1) {
            val m = (a + b) ushr 1
            if (y[m] <= v) a = m else b = m
        }
        return if (a + 1 < filas && v > y[a] + altoDe(a)) a + 1 else a
    }

    /** La primera página de la fila que hay a esa altura. */
    fun en(v: Double) = deFila(filaEn(v)).first

    /** De las páginas de la fila [f], la que queda a esa anchura. */
    fun alLado(f: Int, u: Double) = deFila(f).let { r -> r.lastOrNull { u >= izquierda(it) - LOMO / 2 } ?: r.first }

    /**
     * A cuántos píxeles de ancho conviene tener dibujada entera la página [i], para que al ampliar ya haya algo nítido: como mucho
     * [caben] teselas de [lado] por [alto]. Cero si no compensa. [normal] es el ancho con que llena la pantalla.
     */
    fun previa(i: Int, normal: Double, lado: Int, alto: Int, caben: Int): Int {
        for (f in doubleArrayOf(AUMENTO, 2.0, 1.6)) {
            val w = (normal * f).roundToInt()
            if (((w + lado - 1) / lado) * ceil(alto(i) * w / alto) <= caben) return w
        }
        return 0
    }

    companion object {
        /** Lo que se amplía con dos toques. */
        const val AUMENTO = 2.5

        /** Lo que se deja entre páginas, y entre las dos que van juntas. */
        const val HUECO = 0.02
        const val LOMO = 0.004

        /** De anchos y altos en puntos, uno detrás de otro, y cómo se ve cada una. */
        fun de(m: FloatArray, doble: Boolean = false, portada: Boolean = false, mira: (Int) -> Mira = { DERECHA }) =
            Plano(FloatArray(m.size / 2) { i ->
                val (w, h) = m[2 * i] to m[2 * i + 1]
                if (!(w > 0f && h > 0f)) 1.4142f else mira(i).let { (it.alto(w, h) / it.ancho(w, h)).toFloat() }
            }, doble, portada)

        private val DERECHA = Mira()
    }
}
