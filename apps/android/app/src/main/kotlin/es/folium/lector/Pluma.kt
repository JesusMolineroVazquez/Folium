package es.folium.lector

import android.content.Context
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RectF
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.ViewConfiguration
import kotlin.math.abs
import kotlin.math.hypot

/** Lo que se hace al tocar el documento. */
enum class Util { NADA, LAPIZ, ROTULADOR, GOMA, NOTA, MANO, CERTIFICADO }

/** De qué color y cómo de grueso va cada cosa. Se recuerda de un documento a otro. */
class Tintas(c: Context) {
    private val ajustes = c.getSharedPreferences("folium", Context.MODE_PRIVATE)
    private val v = ajustes.getString("tintas", "")!!.split(' ').mapNotNull { it.toIntOrNull() }.takeIf { it.size == 4 } ?: listOf(1, 0, 1, 1)
    private val color = intArrayOf(v[0].coerceIn(0, 4), v[1].coerceIn(0, 4))
    private val grueso = intArrayOf(v[2].coerceIn(0, 2), v[3].coerceIn(0, 2))

    fun cual(u: Util) = if (u == Util.LAPIZ) 0 else 1
    fun puesto(u: Util) = color[cual(u)] to grueso[cual(u)]
    fun tinta(u: Util) = COLORES[cual(u)][color[cual(u)]]
    fun grosor(u: Util) = GRUESOS[cual(u)][grueso[cual(u)]]
    fun pon(u: Util, c: Int, g: Int) {
        color[cual(u)] = c
        grueso[cual(u)] = g
        ajustes.edit().putString("tintas", (color + grueso).joinToString(" ")).apply()
    }

    companion object {
        /** Los del lápiz y los del rotulador, que también son los de resaltar. */
        val COLORES = arrayOf(
            intArrayOf(0x202020, 0x1F4FC8, 0xD02020, 0x12803C, 0xE07000),
            intArrayOf(0xFFE03D, 0x9BE87A, 0x8FD3FF, 0xFFA8D2, 0xFFBE66),
        )
        val GRUESOS = arrayOf(floatArrayOf(1.2f, 2.4f, 5f), floatArrayOf(8f, 14f, 22f))
    }
}

/** Dibujar con el dedo o con un lápiz, borrar, y coger lo que ya está puesto para moverlo. Solo para el hilo de la interfaz. */
class Pluma(private val vista: VistaPdf, private val doc: Documento, private val encimas: Encimas) {
    val tintas = Tintas(vista.context)
    private val densidad = vista.resources.displayMetrics.density

    var util = Util.NADA
        set(v) {
            field = v
            deja()
            suelta()
        }
    private val dibuja get() = util == Util.LAPIZ || util == Util.ROTULADOR || util == Util.GOMA

    /** Un trazo que aún no sale en las teselas: el que se está haciendo, o uno hecho en la versión [desde] de su página. */
    private class Trazo(val pagina: Int, val tinta: Int, val grosor: Float, val rotulador: Boolean) {
        val puntos = ArrayList<Float>()
        val senda = Path()
        var desde = -1
        fun pon(p: FloatArray) {
            val n = puntos.size
            if (n >= 2 && puntos[n - 2] == p[0] && puntos[n - 1] == p[1]) return
            if (n == 0) senda.moveTo(p[0], p[1])
            // un punto suelto también se ve
            senda.lineTo(p[0], if (n == 0) p[1] + 0.01f else p[1])
            puntos.add(p[0])
            puntos.add(p[1])
        }
    }

    private val trazos = ArrayList<Trazo>()
    private var vivo: Trazo? = null

    /** Lo último dibujado: si no se ha hecho otra cosa, lo siguiente va en el mismo dibujo. */
    private class Dibujo(val trazo: Trazo, val id: Long, val version: Int)

    private var dibujo: Dibujo? = null

    /** Se ha puesto un segundo dedo: hasta que se levanten todos, se mueve la página. */
    private var dosDedos = false
    private var fx = 0f
    private var fy = 0f

    /** Ya se ha usado un lápiz de verdad: el dedo, o la palma, solo mueve la página. */
    private var conLapiz = false
    private var borrando = false
    private var suyo = false

    private fun version(i: Int) = doc.con { Motor.version(it, i) } ?: 0

    /** Los toques que son para dibujar o para llevar lo elegido. */
    fun toca(e: MotionEvent): Boolean {
        if (!dibuja) return lleva(e)
        val goma = e.getToolType(0) == MotionEvent.TOOL_TYPE_ERASER
        if (e.actionMasked == MotionEvent.ACTION_DOWN) {
            val lapiz = goma || e.getToolType(0) == MotionEvent.TOOL_TYPE_STYLUS
            if (lapiz) conLapiz = true
            suyo = lapiz || !conLapiz || e.getToolType(0) == MotionEvent.TOOL_TYPE_MOUSE
            dosDedos = false
            borrando = goma || util == Util.GOMA
        }
        if (!suyo) return false
        vista.amplia(e)
        if (e.pointerCount > 1) {
            val (x, y) = centro(e)
            if (dosDedos && e.actionMasked == MotionEvent.ACTION_MOVE) vista.arrastra(fx - x, fy - y)
            if (!dosDedos) deja()
            dosDedos = true
            // al levantar uno el centro salta: se empieza a contar otra vez
            fx = x
            fy = y
            return true
        }
        if (dosDedos) return true
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                vista.parent?.requestDisallowInterceptTouchEvent(true)
                vista.para()
                if (borrando) borra(e.x, e.y) else empieza(e.x, e.y)
            }
            MotionEvent.ACTION_MOVE -> {
                for (i in 0 until e.historySize) sigue(e.getHistoricalX(i), e.getHistoricalY(i))
                sigue(e.x, e.y)
            }
            MotionEvent.ACTION_UP -> acaba()
            MotionEvent.ACTION_CANCEL -> deja()
        }
        return true
    }

    private fun centro(e: MotionEvent): Pair<Float, Float> {
        val fuera = if (e.actionMasked == MotionEvent.ACTION_POINTER_UP) e.actionIndex else -1
        val v = (0 until e.pointerCount).filter { it != fuera }
        return v.sumOf { e.getX(it).toDouble() }.toFloat() / v.size to v.sumOf { e.getY(it).toDouble() }.toFloat() / v.size
    }

    private fun empieza(x: Float, y: Float) {
        val i = vista.paginaEn(x, y) ?: return
        vivo = Trazo(i, tintas.tinta(util), tintas.grosor(util), util == Util.ROTULADOR).also { it.pon(vista.enPuntos(i, x, y)) }
        vista.invalidate()
    }

    private fun sigue(x: Float, y: Float) {
        if (borrando) return borra(x, y)
        val t = vivo ?: return
        t.pon(vista.enPuntos(t.pagina, x, y))
        vista.invalidate()
    }

    private fun acaba() {
        val t = vivo ?: return
        vivo = null
        val i = t.pagina
        val d = dibujo?.takeIf { it.trazo.pagina == i && it.version == version(i) && it.trazo.tinta == t.tinta && it.trazo.grosor == t.grosor && it.trazo.rotulador == t.rotulador }
        val id = doc.con { Motor.traza(it, i, t.puntos.toFloatArray(), t.tinta, t.grosor, t.rotulador, d?.id ?: -1) } ?: -1
        if (id < 0) {
            vista.alNoPoder?.invoke()
            vista.invalidate()
            return
        }
        t.desde = version(i)
        dibujo = Dibujo(t, id, t.desde)
        trazos.add(t)
        vista.cambiada()
    }

    /** Deja a medias lo que se estuviera dibujando. */
    fun deja() {
        vivo = null
        vista.invalidate()
    }

    private fun borra(x: Float, y: Float) {
        val i = vista.paginaEn(x, y) ?: return
        val p = vista.enPuntos(i, x, y)
        val si = doc.con { Motor.borra(it, i, p[0], p[1], 10 * densidad / vista.escala(i)) } == true
        if (!si) return
        trazos.removeAll { it.pagina == i }
        vista.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
        vista.cambiada()
    }

    // ---- lo elegido ----

    /** La anotación que tiene el marco, y su página. */
    var elegida: Pair<Int, Nota>? = null
        private set
    private val caja = RectF()
    private var llevando = false
    private var esquina = false
    private var movido = false
    private var tx = 0f
    private var ty = 0f
    private val holgura = ViewConfiguration.get(vista.context).scaledTouchSlop

    fun elige(i: Int, n: Nota) {
        elegida = i to n
        vista.performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK)
        vista.invalidate()
        vista.alElegir?.invoke(true)
    }

    fun suelta() {
        if (elegida == null) return
        elegida = null
        llevando = false
        vista.invalidate()
        vista.alElegir?.invoke(false)
    }

    /** Lo que ocupa en la pantalla lo elegido, tal como se está moviendo. */
    fun marco(): RectF? {
        val (i, n) = elegida ?: return null
        if (!llevando) {
            caja.set(n.caja[0], n.caja[1], n.caja[2], n.caja[3])
            vista.aPantalla(i).mapRect(caja)
        }
        return caja
    }

    private fun lleva(e: MotionEvent): Boolean {
        val (i, n) = elegida ?: return false
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                if (!n.suelta) return false
                val m = marco() ?: return false
                val k = 22 * densidad
                esquina = hypot(e.x - m.right, e.y - m.bottom) < k
                if (!esquina && !(e.x > m.left - k / 2 && e.x < m.right + k / 2 && e.y > m.top - k / 2 && e.y < m.bottom + k / 2)) return false
                llevando = true
                movido = false
                tx = e.x
                ty = e.y
                vista.parent?.requestDisallowInterceptTouchEvent(true)
                return true
            }
            MotionEvent.ACTION_MOVE -> if (llevando) {
                if (!movido && hypot(e.x - tx, e.y - ty) < holgura) return true
                if (!movido) vista.alMoverElegida?.invoke(true)
                movido = true
                mueve(i, n, e.x - tx, e.y - ty)
                return true
            }
            MotionEvent.ACTION_POINTER_DOWN -> if (llevando) return true
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> if (llevando) {
                llevando = false
                if (movido) {
                    if (e.actionMasked == MotionEvent.ACTION_UP) vista.alColocar?.invoke(i, n, enPuntos(i, caja))
                    vista.alMoverElegida?.invoke(false)
                    vista.invalidate()
                }
                return true
            }
        }
        return llevando
    }

    private fun enPuntos(i: Int, r: RectF): FloatArray {
        val a = vista.enPuntos(i, r.left, r.top)
        val b = vista.enPuntos(i, r.right, r.bottom)
        return floatArrayOf(minOf(a[0], b[0]), minOf(a[1], b[1]), maxOf(a[0], b[0]), maxOf(a[1], b[1]))
    }

    private fun mueve(i: Int, n: Nota, dx: Float, dy: Float) {
        val m = vista.aPantalla(i)
        caja.set(n.caja[0], n.caja[1], n.caja[2], n.caja[3])
        m.mapRect(caja)
        val hoja = vista.hoja(i)
        if (esquina) {
            // sin deformarla, y sin que se quede en nada ni se salga
            val (w, h) = caja.width().coerceAtLeast(1f) to caja.height().coerceAtLeast(1f)
            val k = maxOf((w + dx) / w, (h + dy) / h).coerceIn(16 * densidad / maxOf(w, h), maxOf(0.1f, minOf((hoja.right - caja.left) / w, (hoja.bottom - caja.top) / h)))
            caja.right = caja.left + w * k
            caja.bottom = caja.top + h * k
        } else {
            caja.offset(dx, dy)
            caja.offset(maxOf(0f, hoja.left - caja.left) + minOf(0f, hoja.right - caja.right), maxOf(0f, hoja.top - caja.top) + minOf(0f, hoja.bottom - caja.bottom))
        }
        vista.invalidate()
    }

    // ---- pintar ----

    private val pincel = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val relleno = Paint(Paint.ANTI_ALIAS_FLAG)
    private val r = RectF()

    fun hay(i: Int) = vivo?.pagina == i || trazos.any { it.pagina == i }

    private fun pinta(c: Canvas, t: Trazo, m: Matrix) {
        c.save()
        c.concat(m)
        // de noche el motor le da la vuelta a la claridad; aquí basta con que se vea
        pincel.color = 0xFF000000.toInt() or if (vista.noche && !t.rotulador) deNoche(t.tinta) else t.tinta
        pincel.strokeWidth = t.grosor
        pincel.xfermode = if (t.rotulador) PorterDuffXfermode(if (vista.noche) PorterDuff.Mode.LIGHTEN else PorterDuff.Mode.MULTIPLY) else null
        if (t.rotulador && vista.noche) pincel.alpha = 90
        c.drawPath(t.senda, pincel)
        c.restore()
    }

    private fun deNoche(c: Int): Int {
        val v = intArrayOf(c shr 16 and 255, c shr 8 and 255, c and 255)
        val k = 255 - v.max() - v.min()
        return v.fold(0) { a, x -> (a shl 8) or (x + k).coerceIn(0, 255) }
    }

    /** Los trazos hechos que aún no están en las teselas de la página. Con [todas], ya lo están y se olvidan. */
    fun pintaHechos(c: Canvas, i: Int, m: Matrix, version: Int, todas: Boolean) {
        if (todas) trazos.removeAll { it.pagina == i && it.desde <= version }
        else for (t in trazos) if (t.pagina == i) pinta(c, t, m)
    }

    fun pintaVivo(c: Canvas, i: Int, m: Matrix) {
        vivo?.takeIf { it.pagina == i }?.let { pinta(c, it, m) }
    }

    /** Señala lo que se puede rellenar. */
    fun pintaCampos(c: Canvas, i: Int, m: Matrix) {
        val e = encimas.toma(i) ?: return
        relleno.style = Paint.Style.FILL
        relleno.color = if (vista.noche) 0x383B82F6 else 0x263B82F6
        for (f in e.campos) {
            if (f.fijo || f.firmado) continue
            r.set(f.caja[0], f.caja[1], f.caja[2], f.caja[3])
            m.mapRect(r)
            c.drawRect(r, relleno)
        }
    }

    fun pintaMarco(c: Canvas) {
        val (_, n) = elegida ?: return
        r.set(marco() ?: return)
        r.inset(-3 * densidad, -3 * densidad)
        pincel.xfermode = null
        pincel.color = vista.context.getColor(if (vista.noche) R.color.tirador_noche else R.color.tirador)
        pincel.strokeWidth = 2 * densidad
        c.drawRoundRect(r, 3 * densidad, 3 * densidad, pincel)
        if (!n.suelta) return
        relleno.style = Paint.Style.FILL
        relleno.color = pincel.color
        c.drawCircle(r.right, r.bottom, 8 * densidad, relleno)
    }

    /** Lo deshecho no tiene que seguir viéndose. */
    fun olvida() {
        trazos.clear()
        dibujo = null
        suelta()
    }
}
