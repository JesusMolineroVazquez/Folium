package es.folium.lector

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class CapasTest {
    private fun entera(ancho: Int, rango: Int = 1) = Capa(ancho, rango, true, -1)
    private fun rota(ancho: Int, antes: Int = -1, rango: Int = 1) = Capa(ancho, rango, false, antes)
    private fun anchos(v: List<Capa>, w: Int) = Capas.elige(v, w).map { it.first.ancho }

    @Test
    fun unaAMediasNoSeMezcla() {
        // la ampliada que se va haciendo por detrás no asoma hasta que está entera
        assertEquals(listOf(1000), anchos(listOf(entera(1000), rota(2500)), 1350))
        assertEquals(listOf(1000, 2500), anchos(listOf(entera(1000), entera(2500)), 1350))
        // si no hay ninguna entera, mejor trozos que nada
        assertEquals(listOf(1000, 2500), anchos(listOf(rota(2500), rota(1000)), 1350))
        assertTrue(Capas.elige(emptyList(), 1000).isEmpty())
    }

    @Test
    fun ampliarNoDaSaltos() {
        val v = listOf(entera(1000), entera(2500), entera(3000), rota(6000, antes = 0))
        // lo que se ve de cada capa, contando con lo que le tapan las de encima
        fun pesos(w: Int): Map<Int, Double> {
            val m = HashMap<Int, Double>()
            for ((c, o) in Capas.elige(v, w)) {
                m.replaceAll { _, p -> p * (1 - o) }
                m.merge(c.ancho, o.toDouble(), Double::plus)
            }
            return m
        }
        var a = pesos(700)
        for (w in 701..6500) {
            val b = pesos(w)
            assertEquals(1.0, b.values.sum(), 1e-6)
            for (k in a.keys + b.keys) assertEquals("$k a $w", a[k] ?: 0.0, b[k] ?: 0.0, 0.02)
            a = b
        }
    }

    @Test
    fun alAlejarseSigueLoQueSeVeia() {
        // al salirse por los bordes no se cambia de golpe a la borrosa
        assertEquals(listOf(1000 to 1f, 8000 to 1f), Capas.elige(listOf(entera(1000), rota(8000, antes = 0)), 7900).map { it.first.ancho to it.second })
        assertEquals(listOf(1000), anchos(listOf(entera(1000), rota(8000, antes = 0)), 1000))
        // lo último que se veía, encima
        assertEquals(listOf(1000, 8000, 4000), anchos(listOf(entera(1000), rota(4000, antes = 1), rota(8000, antes = 0)), 3900))
    }

    @Test
    fun loCambiadoNoVuelveALoDeAntes() {
        assertEquals(listOf(1000), anchos(listOf(entera(1000, rango = 3), entera(2500, rango = 1)), 2500))
        // y lo nuevo, aunque esté a medias, tapa lo viejo
        assertEquals(listOf(2500, 1000), anchos(listOf(entera(2500, rango = 1), rota(1000, antes = 0, rango = 3)), 2400))
    }

    @Test
    fun encogerMezclaLasDosMasParecidas() {
        assertEquals(Triple(0, 1f, 0f), Capas.niveles(0.5, 2, 1f))
        assertEquals(Triple(0, 1f, 0f), Capas.niveles(1.0, 2, 1f))
        assertEquals(Triple(1, 1f, 0f), Capas.niveles(2.0, 2, 1f))
        assertEquals(Triple(2, 1f, 0f), Capas.niveles(9.0, 2, 1f))
        assertEquals(Triple(0, 0.5f, 0f), Capas.niveles(3.0, 0, 0.5f))
        // entre las dos tapan lo que se pide
        for (opaca in listOf(0.3f, 0.8f, 1f)) for (veces in listOf(1.1, 1.5, 1.9, 3.0)) {
            val (_, a, b) = Capas.niveles(veces, 2, opaca)
            assertEquals(opaca, 1 - (1 - a) * (1 - b), 1e-5f)
        }
    }
}
