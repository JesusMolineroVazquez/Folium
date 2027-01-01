package es.folium.lector

import kotlin.math.ceil
import kotlin.math.roundToInt

/**
 * Dónde cae cada página cuando van una debajo de otra. Todas se ven igual de anchas, y ese ancho es la unidad: ampliar es solo
 * multiplicar.
 */
class Plano(private val altos: FloatArray) {
    /** Dónde empieza cada página, y al final el alto de todo. */
    private val y = DoubleArray(altos.size + 1)

    init {
        var v = 0.0
        for (i in altos.indices) {
            y[i] = v
            v += altos[i] + HUECO
        }
        y[altos.size] = v - HUECO
    }

    val paginas get() = altos.size
    val total get() = y[altos.size]
    fun alto(i: Int) = altos[i].toDouble()
    fun arriba(i: Int) = y[i]

    /** La página que hay a esa altura, o la que empieza después si cae en un hueco. */
    fun en(v: Double): Int {
        var a = 0
        var b = altos.size
        while (b - a > 1) {
            val m = (a + b) ushr 1
            if (y[m] <= v) a = m else b = m
        }
        return if (a + 1 < altos.size && v > y[a] + altos[a]) a + 1 else a
    }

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

        /** Lo que se deja entre páginas. */
        const val HUECO = 0.02

        /** De anchos y altos en puntos, uno detrás de otro. */
        fun de(m: FloatArray) = Plano(FloatArray(m.size / 2) { proporcion(m[2 * it], m[2 * it + 1]) })

        /** Todas como la primera, hasta que se sepan de verdad. */
        fun iguales(n: Int, m: FloatArray) = proporcion(m[0], m[1]).let { p -> Plano(FloatArray(n) { p }) }

        private fun proporcion(w: Float, h: Float) = if (w > 0f && h > 0f) h / w else 1.4142f
    }
}
