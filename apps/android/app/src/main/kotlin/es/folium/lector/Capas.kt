package es.folium.lector

import kotlin.math.floor
import kotlin.math.ln

/**
 * Lo que hay dibujado de una página a un [ancho]. [entera] dice si tapa todo lo que se ve de ella; [rango] es mayor cuanto más al día
 * está, y [antes] es en qué puesto se estaba viendo al empezar a ampliar, o -1 si no se veía.
 */
class Capa(val ancho: Int, val rango: Int, val entera: Boolean, val antes: Int, val teselas: List<Tesela> = emptyList())

/**
 * Qué se enseña de lo ya dibujado a otros tamaños mientras no está el bueno. Cada tamaño se ve algo distinto, las líneas finas sobre todo:
 * si se pone uno a medias encima de otro se notan los trozos, y si al ampliar se pasa de uno a otro de golpe, parpadea.
 */
object Capas {
    /** Con lo que se estira una capa hasta que la siguiente la tapa del todo. */
    private const val PASO = 1.5
    private const val PASO_A_MEDIAS = 1.15

    /** Las capas que hay que poner, de abajo arriba y con su opacidad, para una página que se ve a [w] de ancho. */
    fun elige(v: List<Capa>, w: Int): List<Pair<Capa, Float>> {
        val orden = compareBy<Capa>({ it.rango }, { it.ancho })
        val r = v.filter { it.entera }.maxOfOrNull { it.rango } ?: return v.sortedWith(orden).map { it to 1f }
        val enteras = v.filter { it.entera && it.rango == r }
        val menor = enteras.filter { it.ancho <= w }.maxByOrNull { it.ancho }
        val mayor = enteras.filter { it.ancho > w }.minByOrNull { it.ancho }
        val sale = ArrayList<Pair<Capa, Float>>()
        if (menor != null) sale.add(menor to 1f)
        // de una a otra poco a poco, según se amplía
        if (mayor != null) sale.add(mayor to if (menor == null) 1f else sube(menor, w, minOf(PASO, mayor.ancho.toDouble() / menor.ancho)))
        // lo que se estaba viendo, aunque al alejarse ya no llegue a los bordes, hasta que lo de debajo se vea igual de bien
        for (c in v.filter { !it.entera && it.antes >= 0 && it.rango >= r }.sortedWith(compareBy({ it.rango }, { it.antes }))) {
            sale.add(c to if (c.rango > r) 1f else if (mayor != null) 0f else sube(menor!!, w, PASO_A_MEDIAS))
        }
        return sale.filter { it.second > 0.01f }
    }

    private fun sube(de: Capa, w: Int, paso: Double) = (ln(w.toDouble() / de.ancho) / ln(paso)).coerceIn(0.0, 1.0).toFloat()

    /**
     * Encoger mucho un dibujo de golpe se salta líneas enteras, y no siempre las mismas. Con la mitad y la cuarta parte ya hechas se mezclan
     * las dos más parecidas: cuál va debajo y con qué opacidad, y la de la siguiente, más grande, que va encima. [veces] es lo que hay que
     * encoger; [hay], cuántas reducidas hay, y [opaca], lo que tiene que tapar el conjunto.
     */
    fun niveles(veces: Double, hay: Int, opaca: Float): Triple<Int, Float, Float> {
        val l = (ln(veces) / ln(2.0)).coerceIn(0.0, hay.toDouble())
        val n = floor(l).toInt()
        val f = (l - n).toFloat()
        if (f < 0.02f) return Triple(n, opaca, 0f)
        val encima = opaca * (1 - f)
        return Triple(n + 1, opaca * f / (1 - encima).coerceAtLeast(1e-6f), encima)
    }
}
