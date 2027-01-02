package es.folium.lector

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class EncimaTest {
    @Test
    fun notasYCampos() {
        val e = Encima.lee(
            "n\t12\t1\t2\t3\t4\t3\t0\tAna\tuno\\ndos\\\\n\n" +
                "c\t7\t10\t10\t50\t20\t0\t3\t8\t0\t0\tNombre\t\\tJosé\n" +
                "c\t8\t10\t10\t30\t20\t3\t2\t0\t0\t0\tProvincia\tb\t0a\t1b\\tb\n" +
                "c\t9\t60\t10\t90\t20\t1\t0\t0\t1\t1\tFija\t\n" + "algo roto\n",
        )
        val n = e.notas.single()
        assertEquals("uno\ndos\\n", n.texto)
        assertEquals("Ana", n.autor)
        assertFalse(n.suelta)
        assertEquals(3, e.campos.size)
        val (a, b) = e.campos
        assertTrue(a.varios && a.clave)
        assertEquals(8, a.tope)
        assertEquals("\tJosé", a.valor)
        assertTrue(b.libre && !b.varias)
        assertEquals(listOf("a", "b\tb"), b.opciones)
        assertEquals(setOf(1), b.elegidas)
        // el de encima, y los que no se pueden cambiar no se tocan
        assertEquals(8, e.campo(20f, 15f)?.id)
        assertEquals(7, e.campo(40f, 15f)?.id)
        assertNull(e.campo(70f, 15f))
        assertNull(e.campo(200f, 15f))
    }

    @Test
    fun manoSinLoDeAlrededor() {
        val m = Mano.de(listOf(floatArrayOf(10f, 20f, 110f, 70f), floatArrayOf(60f, 45f)), 16f)!!
        assertEquals(2f, m.forma, 1e-6f)
        assertArrayEquals(floatArrayOf(0f, 0f, 1f, 1f, 0.5f, 0.5f), m.puntos, 1e-6f)
        assertArrayEquals(intArrayOf(2, 1), m.largos)
        val v = Mano.lee(m.texto())!!
        assertArrayEquals(m.puntos, v.puntos, 1e-6f)
        assertArrayEquals(m.largos, v.largos)
        assertNull(Mano.de(listOf(floatArrayOf(10f, 20f)), 16f))
        assertNull(Mano.lee(""))
        assertNull(Mano.lee("2.0\n"))
    }

    @Test
    fun firmas() {
        val f = Firma.lee("0\t1\t0\t1700000000\t\tAna\tUna AC\tConforme\\nvale\t\t0a1b\tff\n").single()
        assertEquals(Firma.INTACTA, f.estado)
        assertFalse(f.mal)
        assertEquals(1_700_000_000L, f.hora)
        assertNull(f.sello)
        assertEquals("Conforme\nvale", f.motivo)
        assertArrayEquals(byteArrayOf(10, 27), f.cadena[0])
        assertEquals(2, f.cadena.size)
        assertTrue(Firma.lee("1\t0\t0\t\t\t\t\t\t\n").single().mal)
    }
}
