package es.folium.lector

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.view.MotionEvent
import android.view.View
import java.io.File
import java.io.IOException

/** La firma hecha a mano: los puntos de sus trazos, de 0 a 1 a lo ancho y a lo alto, y cuánto mide de ancho por cada punto de alto. */
class Mano(val trazos: List<FloatArray>, val forma: Float) {
    val puntos get() = FloatArray(trazos.sumOf { it.size }).also { v ->
        var n = 0
        for (t in trazos) {
            t.copyInto(v, n)
            n += t.size
        }
    }
    val largos get() = IntArray(trazos.size) { trazos[it].size / 2 }

    fun texto() = "$forma\n" + trazos.joinToString("\n") { it.joinToString(" ") }

    fun guarda(c: Context) = try {
        fichero(c).writeText(texto())
        true
    } catch (e: IOException) {
        false
    }

    companion object {
        /** En azul, para que se distinga de lo impreso. */
        const val TINTA = 0x1F4FC8
        const val GROSOR = 1.6f

        /** En la carpeta de la aplicación, que no lee nadie más. */
        private fun fichero(c: Context) = File(c.filesDir, "firma.txt")

        fun guardada(c: Context): Mano? = try {
            lee(fichero(c).readText())
        } catch (e: IOException) {
            null
        }

        fun lee(t: String): Mano? {
            val l = t.lines()
            val forma = l[0].toFloatOrNull()?.takeIf { it > 0.05f && it < 20f } ?: return null
            val v = l.drop(1).map { r -> r.split(' ').mapNotNull { it.toFloatOrNull()?.coerceIn(0f, 1f) }.let { it.take(it.size / 2 * 2).toFloatArray() } }
            return v.filter { it.isNotEmpty() }.takeIf { it.isNotEmpty() }?.let { Mano(it, forma) }
        }

        /** De lo dibujado en la pantalla, sin lo que sobra alrededor. Nada si es solo un punto. */
        fun de(v: List<FloatArray>, minimo: Float): Mano? {
            val x = v.flatMap { t -> t.filterIndexed { i, _ -> i % 2 == 0 } }
            val y = v.flatMap { t -> t.filterIndexed { i, _ -> i % 2 == 1 } }
            if (x.isEmpty()) return null
            val (x0, y0) = x.min() to y.min()
            val (w, h) = x.max() - x0 to y.max() - y0
            if (maxOf(w, h) < minimo) return null
            val (a, b) = maxOf(w, 1f) to maxOf(h, 1f)
            return Mano(v.map { t -> FloatArray(t.size) { if (it % 2 == 0) (t[it] - x0) / a else (t[it] - y0) / b } }, (a / b).coerceIn(0.3f, 8f))
        }
    }
}

/** Dónde se firma con el dedo. */
class Papel(c: Context) : View(c) {
    private val densidad = resources.displayMetrics.density
    private val trazos = ArrayList<ArrayList<Float>>()
    private val senda = Path()
    private val pluma = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 3 * densidad
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
        color = 0xFF000000.toInt() or Mano.TINTA
    }
    private val renglon = Paint().apply {
        color = 0xFFC4C8C6.toInt()
        strokeWidth = densidad
    }

    private var fija = false

    /** Solo la enseña: no se puede dibujar encima. */
    fun ensena(m: Mano) {
        fija = true
        puesta = m
    }
    private var puesta: Mano? = null

    override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) {
        val m = puesta ?: return
        val aire = 20 * densidad
        val c = Hueco.encaja(floatArrayOf(aire, aire, w - aire, h - aire), m.forma)
        senda.rewind()
        for (t in m.trazos) for (k in t.indices step 2) {
            val (x, y) = c[0] + t[k] * (c[2] - c[0]) to c[1] + t[k + 1] * (c[3] - c[1])
            if (k == 0) senda.moveTo(x, y)
            senda.lineTo(x, y)
        }
    }

    /** Ya hay algo, o se ha borrado. */
    var alCambiar: ((Boolean) -> Unit)? = null

    val mano get() = Mano.de(trazos.map { it.toFloatArray() }, 16 * densidad)

    fun borra() {
        trazos.clear()
        senda.rewind()
        invalidate()
        alCambiar?.invoke(false)
    }

    override fun onMeasure(w: Int, h: Int) {
        val a = MeasureSpec.getSize(w)
        val b = (a * 0.5f).toInt()
        setMeasuredDimension(a, if (MeasureSpec.getMode(h) == MeasureSpec.UNSPECIFIED) b else minOf(b, MeasureSpec.getSize(h)))
    }

    override fun onDraw(c: Canvas) {
        // de noche también en papel blanco, que es como va a quedar
        c.drawColor(0xFFFFFFFF.toInt())
        c.drawLine(16 * densidad, height * 0.75f, width - 16 * densidad, height * 0.75f, renglon)
        c.drawPath(senda, pluma)
    }

    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (fija) return false
        fun pon(x: Float, y: Float) {
            val (a, b) = x.coerceIn(0f, width.toFloat()) to y.coerceIn(0f, height.toFloat())
            trazos.last().add(a)
            trazos.last().add(b)
            senda.lineTo(a, b)
        }
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                parent?.requestDisallowInterceptTouchEvent(true)
                trazos.add(ArrayList())
                senda.moveTo(e.x, e.y)
                pon(e.x, e.y)
            }
            MotionEvent.ACTION_MOVE -> {
                if (trazos.isEmpty()) return true
                for (i in 0 until e.historySize) pon(e.getHistoricalX(i), e.getHistoricalY(i))
                pon(e.x, e.y)
            }
            MotionEvent.ACTION_UP -> alCambiar?.invoke(mano != null)
        }
        invalidate()
        return true
    }
}
