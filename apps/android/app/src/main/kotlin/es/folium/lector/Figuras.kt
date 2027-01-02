package es.folium.lector

import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.os.Build
import android.view.HapticFeedbackConstants
import android.widget.Magnifier
import kotlin.math.hypot

/**
 * Hacer flechas, recuadros, nubes y medidas con el dedo: arrastrando de una punta a la otra, o tocando cada una. Entre un toque y el otro
 * se puede mover y ampliar la página con dos dedos, que en un plano grande es la manera de atinar.
 */
class Figuras(private val vista: VistaPdf, private val doc: Documento, private val tintas: Tintas) {
    /** Una a medio hacer. El último punto es el que se está llevando; los demás ya están fijos. */
    class Hecha(val util: Util, val pagina: Int, val tinta: Int, val grosor: Float) {
        val puntos = ArrayList<FloatArray>()
        val todos get() = FloatArray(2 * puntos.size) { puntos[it / 2][it % 2] }

        /** Por dónde pasan sus líneas: de cada una, sus puntos seguidos. */
        fun lineas(): List<FloatArray> {
            val v = Motor.lineas(util.figura, todos, grosor)
            val sale = ArrayList<FloatArray>()
            var i = 0
            while (i < v.size) {
                val n = 2 * v[i].toInt()
                sale.add(v.copyOfRange(i + 1, i + 1 + n))
                i += 1 + n
            }
            return sale
        }
    }

    var viva: Hecha? = null
        private set

    /** Dónde estaba el último punto antes de poner el dedo; nulo si se ha empezado con él. */
    private var antes: FloatArray? = null
    private var tocando = false
    private val densidad = vista.resources.displayMetrics.density
    private val senda = Path()
    private var dice = ""

    fun empieza(util: Util, x: Float, y: Float) {
        val f = viva
        if (f == null) {
            val i = vista.paginaEn(x, y) ?: return
            val p = vista.enPuntos(i, x, y)
            var u = util
            if (u == Util.AREA && doc.con { Motor.hayEscala(it, i, p[0], p[1]) } != true) {
                vista.alFaltarEscala?.invoke()
                u = Util.ESCALA
            }
            // lo que dice una medida se lee bien tal como se está viendo la página
            val g = if (u.mide) Tintas.MEDIDAS[tintas.puesto(u).second] * densidad / vista.escala(i) / LETRA else tintas.grosor(u)
            viva = Hecha(u, i, tintas.tinta(u), g).apply {
                puntos.add(p)
                puntos.add(p)
            }
            antes = null
        } else antes = f.puntos.last()
        tocando = true
        sigue(x, y)
    }

    fun sigue(x: Float, y: Float) {
        val f = viva ?: return
        if (!tocando) return
        var p = vista.dentro(f.pagina, x, y)
        val a = f.puntos[f.puntos.size - 2]
        if (f.util.mide) p = Motor.endereza(a[0], a[1], p[0], p[1])
        f.puntos[f.puntos.size - 1] = p
        if (lejos(f, p, a) > JUNTO) lupa(f, p)
        rehaz()
    }

    /** Se ha levantado el dedo. Da la figura si con eso ya está. */
    fun acaba(): Hecha? {
        val f = viva ?: return null
        suelta()
        val n = f.puntos.size
        val (p, a) = f.puntos[n - 1] to f.puntos[n - 2]
        // un toque, y no un arrastre: lo demás lo dirá el siguiente
        if (f.util != Util.AREA) return f.takeIf { lejos(f, p, a) > JUNTO }.also { if (it == null) marca() }
        if (n > 3 && (lejos(f, p, f.puntos[0]) < CIERRA || lejos(f, p, a) < JUNTO)) {
            f.puntos.removeAt(n - 1)
            rehaz()
            return f
        }
        if (lejos(f, p, a) > JUNTO) f.puntos.add(p)
        marca()
        return null
    }

    private fun marca() {
        vista.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        vista.alCambiar?.invoke()
        rehaz()
    }

    /** Se ha puesto otro dedo: lo que se ha hecho con este no cuenta. */
    fun deshazToque() {
        val f = viva ?: return
        if (!tocando) return
        suelta()
        val a = antes
        if (a == null) viva = null else f.puntos[f.puntos.size - 1] = a
        rehaz()
    }

    /** Quita el último punto fijo. Falso si no se está haciendo nada. */
    fun quitaPunto(): Boolean {
        val f = viva ?: return false
        if (f.puntos.size > 2) {
            f.puntos.removeAt(f.puntos.size - 1)
            f.puntos[f.puntos.size - 1] = f.puntos[f.puntos.size - 2]
            rehaz()
        } else deja()
        vista.alCambiar?.invoke()
        return true
    }

    fun deja() {
        if (viva == null) return
        suelta()
        viva = null
        rehaz()
    }

    private fun suelta() {
        tocando = false
        if (Build.VERSION.SDK_INT >= 28) cristal?.dismiss()
        cristal = null
    }

    /** Lo que hay entre dos puntos en la pantalla, sin escalar. */
    private fun lejos(f: Hecha, a: FloatArray, b: FloatArray) = hypot(a[0] - b[0], a[1] - b[1]) * vista.escala(f.pagina) / densidad

    private fun rehaz() {
        senda.rewind()
        dice = ""
        viva?.let { f ->
            for (l in f.lineas()) for (k in l.indices step 2) if (k == 0) senda.moveTo(l[0], l[1]) else senda.lineTo(l[k], l[k + 1])
            if (f.util.mide && f.util != Util.ESCALA) dice = String(doc.con { Motor.medido(it, f.pagina, f.util.figura, f.todos) } ?: ByteArray(0), Charsets.UTF_8).replace("\n", " · ")
        }
        vista.invalidate()
    }

    // ---- lo que queda debajo del dedo ----

    private var cristal: Magnifier? = null

    private fun lupa(f: Hecha, p: FloatArray) {
        if (Build.VERSION.SDK_INT < 28 || !f.util.mide) return
        @Suppress("DEPRECATION")
        val l = cristal ?: (if (Build.VERSION.SDK_INT >= 29) {
            val lado = (112 * densidad).toInt()
            Magnifier.Builder(vista).setSize(lado, lado).setInitialZoom(2f).setCornerRadius(lado / 2f).setDefaultSourceToMagnifierOffset(0, -(ALTURA * densidad).toInt()).build()
        } else Magnifier(vista)).also { cristal = it }
        punta.set(p)
        vista.aPantalla(f.pagina).mapPoints(punta)
        l.show(punta[0], punta[1])
        // enseña lo que ya estaba pintado: al pararse el dedo, otra vez con lo último
        vista.removeCallbacks(alDia)
        vista.postDelayed(alDia, 50)
    }

    private val alDia = Runnable { if (Build.VERSION.SDK_INT >= 28) cristal?.update() }

    // ---- pintar ----

    private val punta = FloatArray(2)
    private fun FloatArray.set(p: FloatArray) = p.copyInto(this, 0, 0, 2)
    private val pincel = Paint(Paint.ANTI_ALIAS_FLAG)
    private val letra = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textSize = 16 * vista.resources.displayMetrics.scaledDensity
        typeface = android.graphics.Typeface.create("sans-serif-medium", android.graphics.Typeface.NORMAL)
        textAlign = Paint.Align.CENTER
    }
    private val caja = RectF()

    /** Por dónde pasa la que se está haciendo, en puntos de la página [i]. */
    fun senda(i: Int) = senda.takeIf { viva?.pagina == i }

    /** Los puntos ya puestos y lo que va midiendo. */
    fun pinta(c: Canvas) {
        val f = viva ?: return
        val m: Matrix = vista.aPantalla(f.pagina)
        val color = vista.context.getColor(if (vista.noche) R.color.tirador_noche else R.color.tirador)
        for ((k, p) in f.puntos.withIndex()) {
            val ultimo = k == f.puntos.size - 1
            if (ultimo && !tocando) break
            punta.set(p)
            m.mapPoints(punta)
            pincel.color = color
            pincel.strokeWidth = 1.5f * densidad
            // el que se lleva, con una cruz fina, para que se vea qué hay justo debajo
            if (ultimo) {
                pincel.style = Paint.Style.STROKE
                val r = 9 * densidad
                c.drawLine(punta[0] - r, punta[1], punta[0] + r, punta[1], pincel)
                c.drawLine(punta[0], punta[1] - r, punta[0], punta[1] + r, pincel)
            } else {
                pincel.style = Paint.Style.FILL
                c.drawCircle(punta[0], punta[1], 3.5f * densidad, pincel)
            }
        }
        if (dice.isEmpty()) return
        punta.set(f.puntos.last())
        m.mapPoints(punta)
        val (w, h) = letra.measureText(dice) / 2 + 14 * densidad to 17 * densidad
        // por encima de la lupa o, si no cabe, por debajo del dedo
        val arriba = punta[1] - (if (tocando) ALTURA + 56 + 24 else 36f) * densidad
        val y = if (arriba - h > vista.cima) arriba else punta[1] + (if (tocando) 64 else 36) * densidad
        val x = if (2 * w > vista.width) vista.width / 2f else punta[0].coerceIn(w, vista.width - w)
        caja.set(x - w, y - h, x + w, y + h)
        pincel.style = Paint.Style.FILL
        pincel.color = vista.context.getColor(if (vista.noche) R.color.rotulo_noche else R.color.rotulo)
        pincel.setShadowLayer(3 * densidad, 0f, densidad, 0x40000000)
        c.drawRoundRect(caja, h, h, pincel)
        pincel.clearShadowLayer()
        letra.color = vista.context.getColor(if (vista.noche) R.color.sobre_rotulo_noche else R.color.sobre_rotulo)
        c.drawText(dice, x, y - (letra.ascent() + letra.descent()) / 2, letra)
    }

    private companion object {
        /** Lo que mide la letra de una medida de un punto de grosor: lo sabe el motor. */
        const val LETRA = 9f

        /** A menos de esto, sin escalar, dos puntos son el mismo; y el primero cierra el área desde algo más lejos. */
        const val JUNTO = 10f
        const val CIERRA = 22f

        /** Lo que sube la lupa por encima del dedo. */
        const val ALTURA = 96f
    }
}
