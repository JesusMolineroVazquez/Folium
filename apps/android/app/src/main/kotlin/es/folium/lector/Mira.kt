package es.folium.lector

/**
 * Cómo se ve una página: con cuántos cuartos de vuelta hacia la derecha y qué trozo de ella, en 64avos de punto y contando sin girar. Con
 * el trozo a cero, entera. Lo mismo hace `mira.rs` en el motor.
 */
data class Mira(val giro: Int = 0, val x0: Int = 0, val y0: Int = 0, val x1: Int = 0, val y1: Int = 0) {
    private val entera get() = x1 <= x0 || y1 <= y0

    /** El trozo que se ve de una página de [w]×[h] puntos: izquierda, arriba, derecha y abajo. */
    private fun marco(w: Float, h: Float) =
        if (entera) doubleArrayOf(0.0, 0.0, w.toDouble(), h.toDouble()) else doubleArrayOf(x0 / P, y0 / P, x1 / P, y1 / P)

    /** Lo que mide a lo ancho y a lo alto lo que se ve, en puntos y ya girado. */
    fun ancho(w: Float, h: Float) = marco(w, h).let { if (giro % 2 == 0) it[2] - it[0] else it[3] - it[1] }
    fun alto(w: Float, h: Float) = marco(w, h).let { if (giro % 2 == 0) it[3] - it[1] else it[2] - it[0] }

    /** Un punto de la página [x], [y] se ve en (r0 x + r1 y + r2, r3 x + r4 y + r5). */
    fun matriz(w: Float, h: Float): DoubleArray {
        val c = marco(w, h)
        return when (giro) {
            1 -> doubleArrayOf(0.0, -1.0, c[3], 1.0, 0.0, -c[0])
            2 -> doubleArrayOf(-1.0, 0.0, c[2], 0.0, -1.0, c[3])
            3 -> doubleArrayOf(0.0, 1.0, -c[1], -1.0, 0.0, c[2])
            else -> doubleArrayOf(1.0, 0.0, -c[0], 0.0, 1.0, -c[1])
        }
    }

    /** Dónde se ve un punto de la página. */
    fun a(w: Float, h: Float, x: Double, y: Double) = matriz(w, h).let { it[0] * x + it[1] * y + it[2] to it[3] * x + it[4] * y + it[5] }

    /** Qué punto de la página es uno de los que se ven. */
    fun de(w: Float, h: Float, x: Double, y: Double): Pair<Double, Double> {
        val c = marco(w, h)
        return when (giro) {
            1 -> c[0] + y to c[3] - x
            2 -> c[2] - x to c[3] - y
            3 -> c[2] - y to c[1] + x
            else -> c[0] + x to c[1] + y
        }
    }

    /** La parte [f] de lo que se ve, de arriba abajo, es esta otra parte mirando con [otra]. */
    fun pasa(otra: Mira, w: Float, h: Float, f: Float): Float {
        // lo de fuera de la página sigue fuera
        if (this == otra || f <= 0f || f >= 1f) return f
        val (x, y) = de(w, h, ancho(w, h) / 2, f * alto(w, h))
        return (otra.a(w, h, x, y).second / otra.alto(w, h)).coerceIn(0.0, 1.0).toFloat()
    }

    private companion object {
        const val P = 64.0
    }
}

/** Cómo se colocan las páginas y cómo se ve cada una. Lo elige quien lee. */
data class Forma(
    /** Página a página, pasándolas de lado, en vez de seguidas. */
    val deUna: Boolean = false,
    /** De dos en dos, y con la primera aparte, como la portada de un libro. */
    val doble: Boolean = false,
    val portada: Boolean = false,
    /** Que la página se vea entera, en vez de a lo ancho. */
    val entera: Boolean = false,
    /** Sin los márgenes del papel. */
    val recorta: Boolean = false,
    /** Cuartos de vuelta hacia la derecha. */
    val giro: Int = 0,
)
