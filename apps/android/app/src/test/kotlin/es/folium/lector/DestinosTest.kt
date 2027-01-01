package es.folium.lector

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DestinosTest {
    @Test
    fun indice() {
        val v = Entrada.lee("0\t1\t2\t\t0.5000\t\tUno\n1\t0\t2\t0.1000\t0.9000\t\tDentro\n0\t0\t\t\t\thttps://a.es/\tFuera\n1\t0\t\t\t\t\tNada\n0\t0\t7\t\t\t\tOtro\n")
        assertEquals(listOf("Uno", "Dentro", "Fuera", "Nada", "Otro"), v.map { it.titulo })
        assertEquals(listOf(0, 1, 0, 1, 0), v.map { it.nivel })
        assertEquals("https://a.es/", v[2].destino!!.fuera)
        assertNull(v[3].destino)
        // antes del primero, entre medias y después del último
        assertEquals(listOf(-1, -1, 0, 1, 1, 4, 4), listOf(0 to 9f, 2 to 0.4f, 2 to 0.5f, 2 to 1f, 6 to 0f, 7 to 0f, 99 to 0f).map { Entrada.en(v, it.first, it.second) })
    }

    @Test
    fun enlaces() {
        val v = Enlace.lee("0.1\t0.1\t0.9\t0.5\t3\t\t\t\n0.2\t0.2\t0.3\t0.3\t\t\t\tmailto:a@b.es\n")
        assertEquals(3, Enlace.en(v, 0.8f, 0.4f, 0f)!!.destino.pagina)
        // el de dentro gana al de fuera
        assertEquals("mailto:a@b.es", Enlace.en(v, 0.25f, 0.25f, 0.05f)!!.destino.fuera)
        assertEquals(3, Enlace.en(v, 0.05f, 0.3f, 0.06f)!!.destino.pagina)
        assertNull(Enlace.en(v, 0.05f, 0.3f, 0.01f))
    }
}
