package es.folium.lector

import es.folium.lector.ui.Catalogo
import es.folium.lector.ui.Sitio
import es.folium.lector.ui.Tarea
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class CatalogoTest {
    /** Lo que dice cada letrero, leído de los recursos: aquí solo se sabe su número. */
    private fun textos(carpeta: String) = File("src/main/res/$carpeta").listFiles()!!.filter { it.extension == "xml" }
        .flatMap { Regex("<string name=\"([a-z_]+)\"[^>]*>(.*?)</string>").findAll(it.readText()) }.associate { it.groupValues[1] to it.groupValues[2] }
    private val es = textos("values")
    private val nombres = R.string::class.java.fields.associate { it.getInt(null) to it.name }
    private fun dice(n: Int) = es.getValue(nombres.getValue(n))
    private fun busca(q: String) = Catalogo.busca(q, ::dice) { true }.map { it.orden }

    @Test
    fun `cada orden sale una vez, y con su propio nombre`() {
        assertEquals(Orden.entries.toSet(), Catalogo.TODAS.map { it.orden }.toSet())
        assertEquals(Orden.entries.size, Catalogo.TODAS.size)
        assertEquals(Orden.entries.size, Catalogo.TODAS.map { dice(it.nombre) }.toSet().size)
    }

    @Test
    fun `cada tarea tiene las suyas, seguidas`() {
        for (t in Tarea.entries) assertTrue("$t", Catalogo.herramientas(t).size >= 4)
        assertEquals(Catalogo.TODAS.filter { it.sitio == Sitio.Mas }.map { it.orden }, Catalogo.mas)
    }

    @Test
    fun `todo esta en los dos idiomas`() {
        val en = textos("values-en")
        assertEquals(emptySet<String>(), es.keys - en.keys - "app")
        assertEquals(emptySet<String>(), en.keys - es.keys)
    }

    @Test
    fun `se encuentran por el nombre, por otra palabra y sin tildes`() {
        assertEquals(Orden.AREA, busca("area")[0])
        assertEquals(Orden.AREA, busca("ÁREA")[0])
        assertEquals(Orden.LAPIZ, busca("lapiz")[0])
        assertTrue(Orden.PAG_ANADE in busca("unir"))
        assertTrue(Orden.CERTIFICADO in busca("dni"))
        assertEquals(listOf(Orden.FIRMA_MANO, Orden.CERTIFICADO, Orden.VER_FIRMAS, Orden.NUEVA_MANO), busca("fir"))
        assertEquals(emptyList<Orden>(), busca("zzz"))
        assertEquals(6, busca(" ").size)
        assertEquals(listOf(Orden.FOTOS), Catalogo.busca("", ::dice) { it == Orden.FOTOS }.map { it.orden })
    }

    @Test
    fun `se senala el trozo escrito`() {
        assertEquals(6..9, Catalogo.parte("Medir área", "AREA"))
        assertEquals(0..2, Catalogo.parte("Firmar a mano", "fir "))
        assertNull(Catalogo.parte("Firmar", ""))
        assertNull(Catalogo.parte("Firmar", "nube"))
    }
}
