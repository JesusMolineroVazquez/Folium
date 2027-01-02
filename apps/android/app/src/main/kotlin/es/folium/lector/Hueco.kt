package es.folium.lector

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import kotlin.math.hypot

/** Elegir con el dedo dónde va una firma: el recuadro que se arrastra, con la hecha a mano dentro tal como va a quedar. */
class Hueco(private val vista: VistaPdf) {
    /** La que se va a poner, si es a mano. */
    var mano: Mano? = null
    private var pagina = -1
    private var a = FloatArray(2)
    private var b = FloatArray(2)
    private var x0 = 0f
    private var y0 = 0f
    private var movido = false
    private val densidad = vista.resources.displayMetrics.density

    fun empieza(x: Float, y: Float) {
        pagina = vista.paginaEn(x, y) ?: return deja()
        a = vista.enPuntos(pagina, x, y)
        b = a
        x0 = x
        y0 = y
        movido = false
    }

    fun sigue(x: Float, y: Float) {
        if (pagina < 0) return
        if (hypot(x - x0, y - y0) > 10 * densidad) movido = true
        b = vista.dentro(pagina, x, y)
        vista.invalidate()
    }

    /** Se ha levantado el dedo: la página y lo que ocupará. Con un toque suelto va ahí, del tamaño de siempre. */
    fun acaba(): Pair<Int, FloatArray>? {
        val i = pagina.takeIf { it >= 0 } ?: return null
        val m = mano
        val c = if (movido) caja(i) else if (m != null) vista.cuadroEn(i, a, ancho(m.forma), ancho(m.forma) / m.forma) else vista.cuadroEn(i, a, 210f, 64f)
        deja()
        return i to c
    }

    fun deja() {
        pagina = -1
        vista.invalidate()
    }

    private fun caja(i: Int): FloatArray {
        val c = alMenos(floatArrayOf(minOf(a[0], b[0]), minOf(a[1], b[1]), maxOf(a[0], b[0]), maxOf(a[1], b[1])), if (mano != null) MANO else LETRAS, vista.ancho(i), vista.alto(i))
        return mano?.let { encaja(c, it.forma) } ?: c
    }

    // ---- pintar ----

    private val pincel = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val r = RectF()
    private val senda = Path()

    fun pinta(c: Canvas) {
        if (pagina < 0 || !movido) return
        val m = vista.aPantalla(pagina)
        r.set(minOf(a[0], b[0]), minOf(a[1], b[1]), maxOf(a[0], b[0]), maxOf(a[1], b[1]))
        m.mapRect(r)
        val color = vista.context.getColor(if (vista.noche) R.color.tirador_noche else R.color.tirador)
        pincel.style = Paint.Style.FILL
        pincel.color = color and 0xFFFFFF or 0x22000000
        c.drawRect(r, pincel)
        pincel.style = Paint.Style.STROKE
        pincel.color = color
        pincel.strokeWidth = 2 * densidad
        c.drawRect(r, pincel)
        val f = mano ?: return
        val q = caja(pagina)
        senda.rewind()
        for (t in f.trazos) for (k in t.indices step 2) {
            val (x, y) = q[0] + t[k] * (q[2] - q[0]) to q[1] + t[k + 1] * (q[3] - q[1])
            if (k == 0) senda.moveTo(x, y)
            senda.lineTo(x, y)
        }
        c.save()
        c.concat(m)
        pincel.color = 0xFF000000.toInt() or if (vista.noche) 0x8FB4FF else Mano.TINTA
        pincel.strokeWidth = grosor(f, q)
        c.drawPath(senda, pincel)
        c.restore()
    }

    companion object {
        /** Lo más pequeño en lo que una firma se entiende, en puntos: a mano, y con letras. */
        private val MANO = floatArrayOf(24f, 12f)
        private val LETRAS = floatArrayOf(60f, 20f)

        /** Lo que mide de ancho una firma a mano si no se dice: unos cinco centímetros. */
        fun ancho(forma: Float) = minOf(150f, 60 * forma)

        /** Cómo de gruesa va su línea en ese cuadro: crece con ella, como al estirarla después. */
        fun grosor(m: Mano, c: FloatArray) = maxOf(0.4f, Mano.GROSOR * (c[2] - c[0]) / ancho(m.forma))

        /** El cuadro más grande de esa forma, ancho entre alto, que cabe en medio de otro. */
        fun encaja(c: FloatArray, forma: Float): FloatArray {
            val (w, h) = c[2] - c[0] to c[3] - c[1]
            val (w2, h2) = if (w / forma <= h) w to w / forma else h * forma to h
            val (x, y) = c[0] + (w - w2) / 2 to c[1] + (h - h2) / 2
            return floatArrayOf(x, y, x + w2, y + h2)
        }

        /** El mismo cuadro, con al menos ese ancho y ese alto y sin salirse de una página de [pw] por [ph]. */
        fun alMenos(c: FloatArray, minimo: FloatArray, pw: Float, ph: Float): FloatArray {
            fun lado(a: Float, b: Float, m: Float, l: Float): Pair<Float, Float> {
                val t = (b - a).coerceAtLeast(m).coerceAtMost(l)
                val x = ((a + b - t) / 2).coerceIn(0f, l - t)
                return x to x + t
            }
            val (x0, x1) = lado(c[0], c[2], minimo[0], pw)
            val (y0, y1) = lado(c[1], c[3], minimo[1], ph)
            return floatArrayOf(x0, y0, x1, y1)
        }
    }
}
