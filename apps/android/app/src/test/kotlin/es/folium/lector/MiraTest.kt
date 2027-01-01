package es.folium.lector

import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.ByteArrayOutputStream

class MiraTest {
    private val w = 600f
    private val h = 800f
    private fun caja(giro: Int) = Mira(giro, 64 * 50, 64 * 60, 64 * 450, 64 * 760)

    @Test
    fun idaYVuelta() {
        for (giro in 0..3) for (m in listOf(Mira(giro), caja(giro))) {
            val (x, y) = m.a(w, h, 100.0, 200.0)
            val (a, b) = m.de(w, h, x, y)
            assertEquals(100.0, a, 1e-9)
            assertEquals(200.0, b, 1e-9)
        }
    }

    @Test
    fun girada() {
        // a la derecha, lo de arriba a la izquierda acaba arriba a la derecha
        assertEquals(800.0 to 0.0, Mira(1).a(w, h, 0.0, 0.0))
        assertEquals(0.0 to 600.0, Mira(3).a(w, h, 0.0, 0.0))
        assertEquals(600.0 to 800.0, Mira(2).a(w, h, 0.0, 0.0))
        assertEquals(700.0, caja(1).ancho(w, h), 0.0)
        assertEquals(400.0, caja(1).alto(w, h), 0.0)
    }

    @Test
    fun loMismoSinMargenes() {
        // la mitad de 60 a 760 es el punto 410 de 800
        assertEquals(410 / 800f, caja(0).pasa(Mira(), w, h, 0.5f), 1e-5f)
        assertEquals(0.5f, Mira().pasa(caja(0), w, h, 410 / 800f), 1e-5f)
        assertEquals(0f, caja(0).pasa(Mira(), w, h, 0f), 0f)
    }

    @Test
    fun pdfDeFotos() {
        val s = ByteArrayOutputStream()
        PdfDeFotos(s).apply {
            pagina(595f, 842f, byteArrayOf(1, 2, 3), 10, 20)
            pagina(842f, 595f, byteArrayOf(4), 20, 10)
            acaba()
        }
        val t = String(s.toByteArray(), Charsets.ISO_8859_1)
        // cada objeto está donde dice la tabla
        val tabla = t.substring(t.lastIndexOf("startxref\n") + 10).lineSequence().first().toInt()
        val filas = t.substring(tabla).lines()
        assertEquals("xref", filas[0])
        assertEquals("0 9", filas[1])
        for (n in 1..8) assertEquals("$n 0 obj", t.substring(filas[2 + n].take(10).toInt()).lineSequence().first())
    }
}
