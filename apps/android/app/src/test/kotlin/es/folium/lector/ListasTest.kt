package es.folium.lector

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ListasTest {
    @Test
    fun hallazgos() {
        val (a, b) = Hallazgo.lee("3\t0\tel \tpilar\t del eje\\tA\n12\t4\t\tPilar\t\nroto\n")
        assertEquals(listOf(3, 0, "el ", "pilar", " del eje\tA"), listOf(a.pagina, a.cual, a.antes, a.dice, a.luego))
        assertEquals(listOf(12, 4, "", "Pilar", ""), listOf(b.pagina, b.cual, b.antes, b.dice, b.luego))
    }

    @Test
    fun capas() {
        val (a, b, c) = Capa.lee("0\t0\t1\t0\tPlanta baja\n7\t1\t1\t0\tCotas\n9\t1\t0\t1\tMarca de agua\n")
        assertEquals(0, a.id)
        assertTrue(b.puesta && !b.fija && b.nivel == 1)
        assertTrue(!c.puesta && c.fija)
    }

    @Test
    fun puestas() {
        val (a, b) = Puesta.lee("0\t12\t3\t16769085\t1\t2\t3.5\t4\tAna\tuno\\ndos\n5\t13\t10\t-1\t0\t0\t9\t9\t\t5,20 m\n")
        assertEquals("uno\ndos", a.texto)
        assertEquals(0xFFE03D, a.color)
        assertEquals(3.5f, a.caja[2])
        assertEquals(Nota.DISTANCIA, b.clase)
        assertEquals(-1, b.color)
    }

    @Test
    fun queSePuedeHacerConCada() {
        fun una(clase: Int, fija: Boolean = false) = Nota(1, FloatArray(4), clase, fija, "", "")
        // una medida se mueve, pero estirada mentiría
        assertTrue(una(Nota.DISTANCIA).suelta)
        assertFalse(una(Nota.DISTANCIA).elastica)
        assertTrue(una(Nota.LETRERO).elastica)
        assertFalse(una(Nota.SUBRAYADO).suelta)
        assertTrue(una(Nota.SUBRAYADO).colorida)
        assertFalse(una(Nota.OTRA).colorida)
        assertFalse(una(Nota.FLECHA, true).suelta)
    }
}
