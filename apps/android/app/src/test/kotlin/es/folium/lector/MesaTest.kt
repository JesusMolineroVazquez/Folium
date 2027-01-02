package es.folium.lector

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MesaTest {
    private fun mesa(t: String, vararg elegidas: Int) = Mesa<Char>().apply {
        empieza(t.toList())
        elegidas.forEach(::elige)
    }

    private val Mesa<Char>.dice get() = todas.joinToString("")

    @Test
    fun llevar() {
        // las elegidas van juntas y en su orden, al hueco que se dice
        for ((a, sale) in listOf(0 to "bdace", 1 to "abdce", 3 to "acbde", 5 to "acebd")) assertEquals(sale, mesa("abcde", 1, 3).apply { lleva(a) }.dice)
        // donde ya están no es nada que deshacer
        val m = mesa("abcde", 1, 2)
        for (a in 1..3) assertFalse(m.lleva(a))
        assertFalse(m.puedeDeshacer)
        assertEquals(listOf('b', 'c'), m.elegidas)
    }

    @Test
    fun empujar() {
        val m = mesa("abcd", 1)
        assertTrue(m.empuja(true))
        assertEquals("acbd", m.dice)
        assertTrue(m.empuja(true))
        assertFalse(m.empuja(true))
        assertEquals("acdb", m.dice)
        for (i in 0..2) assertTrue(m.empuja(false))
        assertFalse(m.empuja(false))
        assertEquals("bacd", m.dice)
    }

    @Test
    fun cambiarYDeshacer() {
        val m = mesa("abc", 1)
        m.pone(m.trasElegidas, "xy".toList())
        assertEquals("abxyc", m.dice)
        // sin elegir, a todas
        m.cambia { it.uppercaseChar() }
        assertEquals("ABXYC", m.dice)
        m.toca(0)
        assertTrue(m.quita())
        assertFalse(m.quita())
        assertEquals("BXYC", m.dice)
        for (t in listOf("ABXYC", "abxyc", "abc")) {
            assertTrue(m.deshace(true))
            assertEquals(t, m.dice)
        }
        assertFalse(m.deshace(true))
        assertTrue(m.deshace(false))
        assertEquals("abxyc", m.dice)
        // lo nuevo borra lo que se podía rehacer
        m.elige(0)
        m.quita()
        assertFalse(m.puedeRehacer)
    }
}
