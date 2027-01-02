package es.folium.lector

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MinimoTest {
    @Test
    fun juntarLosDedosNoHaceNada() {
        val m = Minimo()
        // se juntan, temblando
        for (i in 0 until 200) assertEquals(1.0, m.amplia(if (i % 3 == 0) 1.01 else 0.97), 0.0)
    }

    @Test
    fun separarlosAmpliaSinSalto() {
        val m = Minimo()
        for (i in 0 until 20) m.amplia(0.9)
        // responde enseguida, aunque antes se hayan juntado mucho
        assertEquals(1.0, m.amplia(1.02), 0.0)
        val k = m.amplia(1.02)
        assertTrue(k > 1.0 && k < 1.02)
        // y en el gesto siguiente se empieza de cero
        m.amplia(1.02)
        m.empieza()
        assertEquals(1.0, m.amplia(1.02), 0.0)
    }

    @Test
    fun enLoMinimo() {
        assertTrue(Minimo.es(1058.0, 1058.0))
        assertTrue(Minimo.es(812.6, 812.0))
        assertFalse(Minimo.es(1100.0, 1058.0))
    }
}
