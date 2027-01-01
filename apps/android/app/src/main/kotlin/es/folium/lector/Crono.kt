package es.folium.lector

import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.os.SystemClock
import java.util.Locale

/**
 * Enseña lo que se tarda desde que se levantan los dedos hasta que todo se ve bien y hasta que está dibujado a su tamaño. Solo en la
 * versión de medir, la que se compila con `-Pmide`.
 */
class Crono(private val densidad: Float) {
    private val letra = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        color = Color.WHITE
        textSize = 11 * densidad
        typeface = android.graphics.Typeface.MONOSPACE
    }
    private val fondo = Paint().apply { color = 0xD0000000.toInt() }
    private val lineas = ArrayList<String>()
    private var t0 = 0L
    private var bien = 0L

    fun empieza(t: Teselas) {
        // si no había acabado, se dice
        if (t0 != 0L) apunta("dejado a los ${SystemClock.uptimeMillis() - t0} ms")
        t0 = SystemClock.uptimeMillis()
        bien = 0
        t.cuenta = 0
        t.suma = 0
        t.peor = 0
    }

    private fun apunta(s: String) {
        lineas.add(s)
        if (lineas.size > 8) lineas.removeAt(0)
    }

    /** [aumento] es nulo mientras se está ampliando. */
    fun pinta(c: Canvas, t: Teselas, aumento: Double?, nitido: Boolean, entero: Boolean, abajo: Int) {
        if (aumento != null && t0 != 0L) {
            val ms = SystemClock.uptimeMillis() - t0
            if (nitido && bien == 0L) bien = ms.coerceAtLeast(1)
            if (entero) {
                apunta("x%.1f  se ve %d  acaba %d  (%d, peor %d)".format(Locale.ROOT, aumento, bien, ms, t.cuenta, t.peor))
                t0 = 0
            }
        }
        val alto = 16 * densidad
        val arriba = abajo - alto * (lineas.size + 1) - 8 * densidad
        c.drawRect(0f, arriba, c.width.toFloat(), abajo.toFloat(), fondo)
        val a = Runtime.getRuntime().availableProcessors()
        c.drawText("Folium ${BuildConfig.VERSION_NAME}  ${a} nucleos  ${t.lado}x${t.alto}  caben ${t.caben}  ms", 8 * densidad, arriba + alto, letra)
        for ((i, s) in lineas.withIndex()) c.drawText(s, 8 * densidad, arriba + alto * (i + 2), letra)
    }
}
