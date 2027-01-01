package es.folium.lector

import org.junit.Assert.assertEquals
import org.junit.Test

class PlanoTest {
    @Test
    fun colocacion() {
        // medio cuadrado, un cuadrado y una de alto doble
        val p = Plano.de(floatArrayOf(100f, 50f, 300f, 300f, 10f, 20f))
        assertEquals(0.0, p.arriba(0), 0.0)
        assertEquals(0.5 + Plano.HUECO, p.arriba(1), 1e-9)
        assertEquals(3.5 + 2 * Plano.HUECO, p.total, 1e-9)
        assertEquals(0, p.en(-1.0))
        assertEquals(0, p.en(0.5))
        assertEquals(1, p.en(0.51))
        assertEquals(1, p.en(1.0))
        assertEquals(2, p.en(1e9))
    }

    @Test
    fun deDosEnDos() {
        val m = floatArrayOf(100f, 100f, 100f, 200f, 100f, 100f, 100f, 100f)
        val p = Plano.de(m, doble = true)
        assertEquals(listOf(0..1, 2..3), (0 until p.filas).map(p::deFila))
        // la fila es tan alta como la más alta
        assertEquals(2 + Plano.HUECO, p.arriba(2), 1e-9)
        assertEquals(p.arriba(2), p.arriba(3), 0.0)
        assertEquals(1, p.alLado(0, 1.5))
        assertEquals(0, p.alLado(0, 0.5))
        val q = Plano.de(m, doble = true, portada = true)
        assertEquals(listOf(0..0, 1..2, 3..3), (0 until q.filas).map(q::deFila))
        // la portada va a la derecha, y la de después a la izquierda
        assertEquals(1 + Plano.LOMO, q.izquierda(0), 0.0)
        assertEquals(0.0, q.izquierda(1), 0.0)
        assertEquals(3 + 2 * Plano.HUECO + 1, q.total, 1e-6)
        assertEquals(1, q.en(1.5))
    }

    @Test
    fun medidasImposibles() {
        val p = Plano.de(floatArrayOf(0f, 0f, 100f, 100f))
        assertEquals(1.4142 + Plano.HUECO + 1, p.total, 1e-4)
    }

    @Test
    fun loQueSeAdelanta() {
        // un plano apaisado, un folio, y un rollo que no cabría
        val p = Plano.de(floatArrayOf(3370f, 2384f, 595f, 842f, 100f, 3000f))
        assertEquals(3528, p.previa(0, 1411.0, 1411, 640, 13))
        assertEquals(2258, p.previa(1, 1411.0, 1411, 640, 13))
        assertEquals(0, p.previa(2, 1411.0, 1411, 640, 13))
    }
}
