package es.folium.lector

import android.content.ClipData
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Point
import android.graphics.RectF
import android.graphics.Typeface
import android.util.AttributeSet
import android.util.LruCache
import android.view.DragEvent
import android.view.View
import android.widget.GridView
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt

/** Una página de las que se organizan: de qué documento es, cuál es y cuántos cuartos de vuelta se le han dado. */
data class Hoja(val doc: Documento, val pagina: Int, val giro: Int)

/** Dibuja en su hilo las páginas en pequeño de varios documentos, antes lo último que se pide. */
class Miniaturas(private val avisa: () -> Unit) {
    private data class Clave(val hoja: Hoja, val w: Int, val h: Int)

    private val cerrojo = Object()
    private val senal = Motor.senal()
    private val pedidos = LinkedHashSet<Clave>()
    private val hechas = object : LruCache<Clave, Bitmap>((Runtime.getRuntime().maxMemory() / 6).toInt().coerceIn(16 shl 20, 96 shl 20)) {
        override fun sizeOf(k: Clave, b: Bitmap) = b.byteCount
    }
    private var fin = false

    init {
        Thread(::trabaja).apply { priority = Thread.NORM_PRIORITY - 1 }.start()
    }

    /** La que cabe en [w]×[h], si ya está; si no, la pide. */
    fun toma(x: Hoja, w: Int, h: Int): Bitmap? {
        val k = Clave(x, w, h)
        hechas[k]?.let { return it }
        synchronized(cerrojo) {
            pedidos.remove(k)
            pedidos.add(k)
            // las que ya han pasado de largo no corren prisa
            while (pedidos.size > 60) pedidos.remove(pedidos.first())
            cerrojo.notifyAll()
        }
        return null
    }

    private fun trabaja() {
        while (true) {
            val k = synchronized(cerrojo) {
                while (!fin && pedidos.isEmpty()) cerrojo.wait()
                if (fin) null else pedidos.last().also { pedidos.remove(it) }
            } ?: break
            val b = k.hoja.doc.con { l ->
                val (pw, ph) = Motor.medida(l, k.hoja.pagina)
                val m = Mira(k.hoja.giro)
                val (w, h) = m.ancho(pw, ph) to m.alto(pw, ph)
                val e = minOf(k.w / w, k.h / h)
                val (bw, bh) = (w * e).roundToInt().coerceIn(1, k.w) to (h * e).roundToInt().coerceIn(1, k.h)
                Bitmap.createBitmap(bw, bh, Bitmap.Config.ARGB_8888).takeIf { Motor.miniatura(l, senal, it, k.hoja.pagina, k.hoja.giro, bw, bh, false) }
            } ?: continue
            hechas.put(k, b)
            avisa()
        }
        Motor.suelta(senal)
    }

    fun cierra() = synchronized(cerrojo) {
        if (!fin) Motor.pon(senal, true)
        fin = true
        cerrojo.notifyAll()
    }
}

/** Una página en la rejilla, con su número debajo. */
class Hojuela(c: Context, private val minis: Miniaturas) : View(c) {
    private val densidad = resources.displayMetrics.density
    private val pincel = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    private val letra = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        textSize = 13 * resources.displayMetrics.scaledDensity
        typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    }
    private val caja = RectF()
    private val visto = Path()
    private var hoja: Hoja? = null
    private var numero = 0
    private var elegida = false

    fun pon(h: Hoja, n: Int, si: Boolean) {
        hoja = h
        numero = n
        elegida = si
        contentDescription = resources.getString(R.string.pagina_n, n)
        isActivated = si
        invalidate()
    }

    override fun onMeasure(mw: Int, mh: Int) {
        val w = MeasureSpec.getSize(mw)
        setMeasuredDimension(w, (w * 1.3f + PIE * densidad).toInt())
    }

    override fun onDraw(c: Canvas) {
        val x = hoja ?: return
        val aire = 10 * densidad
        val (w, h) = (width - 2 * aire).toInt().coerceAtLeast(1) to (height - aire - PIE * densidad).toInt().coerceAtLeast(1)
        val b = minis.toma(x, w, h)
        val (bw, bh) = if (b != null) b.width.toFloat() to b.height.toFloat() else (if (x.giro % 2 == 0) minOf(w.toFloat(), h / 1.414f) else w.toFloat()).let { it to if (x.giro % 2 == 0) it * 1.414f else it / 1.414f }
        val acento = context.getColor(R.color.primario)
        caja.set((width - bw) / 2, aire + (h - bh) / 2, (width + bw) / 2, aire + (h + bh) / 2)
        val g = if (elegida) 4 * densidad else densidad
        caja.inset(-g, -g)
        pincel.color = if (elegida) acento else 0x40808080
        c.drawRoundRect(caja, g, g, pincel)
        caja.inset(g, g)
        pincel.color = 0xFFFFFFFF.toInt()
        c.drawRect(caja, pincel)
        if (b != null) c.drawBitmap(b, null, caja, pincel)
        if (elegida) {
            val (r, cx, cy) = Triple(11 * densidad, caja.right - 9 * densidad, caja.top + 9 * densidad)
            pincel.color = acento
            c.drawCircle(cx, cy, r, pincel)
            visto.rewind()
            visto.moveTo(cx - 0.42f * r, cy + 0.02f * r)
            visto.lineTo(cx - 0.08f * r, cy + 0.36f * r)
            visto.lineTo(cx + 0.45f * r, cy - 0.32f * r)
            pincel.color = context.getColor(R.color.sobre_primario)
            pincel.style = Paint.Style.STROKE
            pincel.strokeWidth = 2 * densidad
            c.drawPath(visto, pincel)
            pincel.style = Paint.Style.FILL
        }
        letra.color = context.getColor(if (elegida) R.color.primario else R.color.sobre_suave)
        c.drawText(String.format(Locale.getDefault(), "%d", numero), width / 2f, height - 9 * densidad, letra)
    }

    private companion object {
        const val PIE = 30f
    }
}

/** La rejilla de las páginas. Las elegidas se llevan a otro sitio arrastrándolas, y se señala el hueco donde caerían. */
class Rejilla(c: Context, a: AttributeSet?) : GridView(c, a) {
    /** Se han soltado delante de la que hace ese número. */
    var alSoltar: ((Int) -> Unit)? = null

    private val densidad = resources.displayMetrics.density
    private val raya = Paint(Paint.ANTI_ALIAS_FLAG)
    private var hueco = -1
    private var donde = 0f to 0f
    private var llevando = false

    /** Empieza a arrastrar. [cuantas] van debajo del dedo. */
    fun coge(v: View, cuantas: Int) {
        val sombra = object : DragShadowBuilder(v) {
            override fun onProvideShadowMetrics(t: Point, p: Point) {
                t.set(v.width, v.height)
                // por encima del dedo, para ver dónde cae
                p.set(v.width / 2, (v.height * 0.8f).toInt())
            }

            override fun onDrawShadow(c: Canvas) {
                v.draw(c)
                if (cuantas < 2) return
                val (x, y, r) = Triple(v.width / 2f, v.height * 0.4f, 20 * densidad)
                raya.color = context.getColor(R.color.primario)
                c.drawCircle(x, y, r, raya)
                raya.color = context.getColor(R.color.sobre_primario)
                raya.textAlign = Paint.Align.CENTER
                raya.textSize = 16 * densidad
                c.drawText("$cuantas", x, y + 6 * densidad, raya)
            }
        }
        v.startDragAndDrop(ClipData.newPlainText("", ""), sombra, this, 0)
    }

    /** El hueco entre dos páginas que queda más cerca. */
    private fun huecoEn(x: Float, y: Float): Int {
        var mejor = -1
        var d = Float.MAX_VALUE
        for (k in 0 until childCount) {
            val v = getChildAt(k)
            val (cx, cy) = (v.left + v.right) / 2f to (v.top + v.bottom) / 2f
            // primero la fila, y luego a qué lado de qué página
            val lejos = abs(y - cy).let { if (it < v.height / 2f) 0f else it * 8 } + abs(x - cx)
            if (lejos < d) {
                d = lejos
                mejor = firstVisiblePosition + k + if ((x > cx) != (layoutDirection == LAYOUT_DIRECTION_RTL)) 1 else 0
            }
        }
        return mejor
    }

    private val corre = object : Runnable {
        override fun run() {
            if (!llevando) return
            val m = 72 * densidad
            val y = donde.second
            val (a, b) = paddingTop + m to height - paddingBottom - m
            val v = if (y < a) y - a else if (y > b) y - b else 0f
            if (v != 0f) {
                scrollListBy((v * 0.25f).roundToInt())
                hueco = huecoEn(donde.first, y)
                invalidate()
            }
            postOnAnimation(this)
        }
    }

    override fun onDragEvent(e: DragEvent): Boolean {
        if (e.localState !== this) return false
        when (e.action) {
            DragEvent.ACTION_DRAG_ENTERED, DragEvent.ACTION_DRAG_LOCATION -> {
                if (e.action == DragEvent.ACTION_DRAG_LOCATION) {
                    donde = e.x to e.y
                    hueco = huecoEn(e.x, e.y)
                    if (!llevando) {
                        llevando = true
                        postOnAnimation(corre)
                    }
                    invalidate()
                }
            }
            DragEvent.ACTION_DROP -> huecoEn(e.x, e.y).let { if (it >= 0) alSoltar?.invoke(it) }
            DragEvent.ACTION_DRAG_EXITED, DragEvent.ACTION_DRAG_ENDED -> {
                llevando = false
                hueco = -1
                invalidate()
            }
        }
        return true
    }

    // las páginas no cogen lo que pasa por encima: lo hace la rejilla entera
    override fun dispatchDragEvent(e: DragEvent) = onDragEvent(e)

    override fun dispatchDraw(c: Canvas) {
        super.dispatchDraw(c)
        if (hueco < 0 || childCount == 0) return
        // al final de una fila, detrás de la última
        val k = hueco - firstVisiblePosition
        val col = numColumns.coerceAtLeast(1)
        val detras = k > 0 && (k >= childCount || hueco % col == 0 && donde.first > width / 2f)
        val v = getChildAt(if (detras) k - 1 else k) ?: return
        val x = (if (detras != (layoutDirection == LAYOUT_DIRECTION_RTL)) v.right else v.left).toFloat()
        raya.color = context.getColor(R.color.primario)
        val g = 2 * densidad
        c.drawRoundRect(x - g, v.top + 6 * densidad, x + g, v.bottom - 30 * densidad, g, g, raya)
    }
}
