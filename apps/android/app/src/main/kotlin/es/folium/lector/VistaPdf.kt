package es.folium.lector

import android.content.Context
import android.graphics.Canvas
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.RectF
import android.os.Bundle
import android.util.AttributeSet
import android.view.GestureDetector
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.widget.EdgeEffect
import android.widget.OverScroller
import kotlin.concurrent.thread
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.roundToInt
import kotlin.math.roundToLong

/** El documento, con las páginas una debajo de otra. Solo pega teselas ya dibujadas: dibujarlas es cosa de [Teselas]. */
class VistaPdf(c: Context, a: AttributeSet?) : View(c, a) {
    private var doc: Documento? = null
    private var teselas: Teselas? = null
    private var plano: Plano? = null

    /** Lo que mide de ancho una página, en píxeles. */
    private var ancho = 1.0

    /** Lo desplazado, en píxeles, desde la esquina de la primera página. */
    private var x = 0.0
    private var y = 0.0

    /** Lo que tapan las barras del sistema. */
    private val margen = Rect()

    /** Lo que ocupan los mandos por arriba y por abajo: las páginas empiezan donde acaban. */
    private var cabecera = 0
    private var pie = 0

    /** Se está ampliando: hasta que acabe se estira lo que haya. */
    private var ampliando = false
    private var ajustado = true
    private var pendiente: Marca? = null

    /** La página que se está viendo ha cambiado, o se está moviendo. */
    var alMover: ((pagina: Int, moviendose: Boolean) -> Unit)? = null
    var alTocar: (() -> Unit)? = null

    /** Cambia si lo que se ve está ya dibujado del todo. */
    var alTrabajar: ((Boolean) -> Unit)? = null
    private var trabajando = false

    /** Lo seleccionado y lo encontrado. */
    private var marcas: Marcas? = null

    /** Hay algo seleccionado, o ha dejado de haberlo. */
    var alSeleccionar: ((Boolean) -> Unit)? = null
    var alMoverSeleccion: ((Boolean) -> Unit)? = null
    var alNoHaberLetras: (() -> Unit)? = null

    /** Por cuál va la búsqueda, cuántas hay y si ya se ha mirado todo. */
    var alBuscar: ((numero: Int, total: Int, fin: Boolean) -> Unit)? = null

    /** Lo que tapa el teclado. */
    var teclado = 0

    /** Hay un dedo en la pantalla. */
    var tocando = false
        private set

    var noche = false
        set(v) {
            field = v
            pincel.colorFilter = if (v) NOCHE else null
            papel.color = if (v) PAPEL_NOCHE else PAPEL
            invalidate()
        }

    private val pincel = Paint(Paint.FILTER_BITMAP_FLAG)
    private val papel = Paint().apply { color = PAPEL }
    private val de = Rect()
    private val a = RectF()
    private val densidad = resources.displayMetrics.density

    /** Por dónde va la lectura: la página y qué parte de ella hay arriba. */
    data class Marca(val pagina: Int, val parte: Float)

    // ---- el documento ----

    fun pon(d: Documento, marca: Marca?) {
        quita()
        doc = d
        marcas = Marcas(this, d)
        plano = Plano.iguales(d.paginas, d.primera)
        pendiente = marca ?: Marca(0, 0f)
        ajustado = true
        if (width > 0) coloca()
        requestFocus()
        invalidate()
    }

    fun quita() {
        rueda.abortAnimation()
        zoom.para()
        teselas?.cierra()
        teselas = null
        marcas?.cierra()
        marcas = null
        doc = null
        plano = null
        invalidate()
    }

    /** Las medidas de verdad de todas las páginas. Lo que se está viendo no se mueve. */
    fun mide(p: Plano) {
        val m = pendiente ?: marca()
        plano = p
        if (width > 0) {
            ve(m)
            invalidate()
        }
    }

    /** Ya no se ve: que no gaste. Al volver, se pide otra vez lo que falte. */
    fun descansa() {
        rueda.abortAnimation()
        teselas?.descansa()
        doc?.let { d -> thread { d.con(Motor::aligera) } }
    }

    /** Algo que hacer cuando el motor esté libre. */
    fun luego(f: (libro: Long, senal: Long) -> Unit) {
        teselas?.luego(f)
    }

    // ---- seleccionar y buscar ----

    /** Un punto de una página, con el ancho de la página como unidad, y lo que mide ese ancho en la pantalla. */
    class Punto(val pagina: Int, val x: Float, val y: Float, val ancho: Float)

    fun punto(cx: Float, cy: Float): Punto? {
        val p = plano ?: return null
        val i = p.en((y + cy) / ancho)
        return Punto(i, ((x + cx) / ancho).toFloat(), ((y + cy) / ancho - p.arriba(i)).toFloat(), ancho.toFloat())
    }

    val seleccion get() = marcas?.seleccion
    fun seleccionaTodo() = marcas?.todo()
    fun suelta() = marcas?.suelta()

    /** Lo seleccionado, hasta unos [tope] bytes. Llega luego. */
    fun escrito(tope: Int, f: (String) -> Unit) = marcas?.escrito(tope, f)

    /** Dónde cae en la pantalla lo seleccionado. */
    fun cajaSeleccion(r: Rect) {
        val c = marcas?.caja ?: return
        val (a, b) = seleccion ?: return
        if (!c.isEmpty) {
            // por debajo cuelgan los tiradores
            c.round(r)
            r.bottom += (24 * densidad).toInt()
            r.intersect(0, 0, width, height)
        } else if (pagina in a.pagina..b.pagina) {
            // está todo cogido, pero aquí no hay letras
            r.set(width / 2, height / 2, width / 2 + 1, height / 2 + 1)
        } else {
            r.set(0, -2, 1, -1)
        }
    }

    /** Busca en todo el documento, empezando por la página [desde]. */
    fun busca(que: String, desde: Int) = marcas?.busca(que, desde)
    fun salta(adelante: Boolean) = marcas?.salta(adelante)

    /** Mueve la página si hace falta para que se vea [r], que va en anchos de página. */
    fun ensena(i: Int, r: RectF) {
        val p = plano ?: return
        rueda.abortAnimation()
        val arriba = p.arriba(i) * ancho - y
        val (x0, x1) = r.left * ancho - x to r.right * ancho - x
        val (y0, y1) = arriba + r.top * ancho to arriba + r.bottom * ancho
        val t0 = margen.top + cabecera + 16.0 * densidad
        val t1 = height - maxOf(margen.bottom + pie, teclado) - 16.0 * densidad
        if (y0 < t0 || y1 > t1) y += (y0 + y1) / 2 - (t0 + (t1 - t0) * 0.35)
        if (x0 < margen.left + hueco || x1 > width - margen.right - hueco) {
            x += minOf((x0 + x1) / 2 - width / 2.0, x0 - margen.left - 2.0 * hueco)
        }
        acota()
        cambia(false)
        invalidate()
    }

    /** Lo que hay que mover la página en cada fotograma si el dedo está en [cy], cerca del borde. */
    fun enLaOrilla(cy: Float): Float {
        val m = 24 * densidad
        val (a, b) = margen.top + cabecera + m to height - margen.bottom - pie - m
        return (if (cy < a) cy - a else if (cy > b) cy - b else 0f) * 0.25f
    }

    fun empuja(dy: Float) {
        mueve(0.0, dy.toDouble())
    }

    // ---- dónde estamos ----

    private val hueco get() = 8 * densidad
    private val libreW get() = (width - margen.left - margen.right).coerceAtLeast(1)
    private val libreH get() = (height - margen.top - margen.bottom).coerceAtLeast(1)

    /** El ancho con que la página llena la pantalla; en las muy anchas, el que se lee bien. */
    private val ajuste get() = minOf(libreW - 2.0 * minOf(hueco, libreW * 0.02f), 900.0 * densidad).roundToInt().toDouble()

    val pagina: Int
        get() {
            val p = plano ?: return 0
            return p.en((y + margen.top + libreH * 0.4) / ancho)
        }
    val paginas get() = plano?.paginas ?: 0

    fun marca(): Marca {
        val p = plano ?: return Marca(0, 0f)
        val v = (y + margen.top + cabecera) / ancho
        val i = p.en(v)
        return Marca(i, ((v - p.arriba(i)) / p.alto(i)).coerceIn(0.0, 1.0).toFloat())
    }

    private fun ve(m: Marca) {
        val p = plano ?: return
        val i = m.pagina.coerceIn(0, p.paginas - 1)
        y = (p.arriba(i) + m.parte * p.alto(i)) * ancho - margen.top - cabecera
        acota()
    }

    fun veA(i: Int) {
        rueda.abortAnimation()
        ve(Marca(i, 0f))
        cambia(false)
        invalidate()
    }

    private fun acota() {
        val p = plano ?: return
        x = if (ancho <= libreW) -margen.left - (libreW - ancho) / 2
        else x.coerceIn(-margen.left - hueco.toDouble(), ancho + margen.right + hueco - width)
        val h = p.total * ancho
        val (y0, y1) = -(margen.top + cabecera).toDouble() to h + margen.bottom + pie - height
        // lo que cabe entero se centra
        y = if (h <= libreH - cabecera - pie) y0 - (libreH - cabecera - pie - h) / 2 else y.coerceIn(y0, maxOf(y0, y1))
    }

    private fun coloca() {
        val m = pendiente ?: marca()
        pendiente = null
        if (ajustado) ancho = ajuste
        // cada tesela, tan ancha como la página: así una pantalla son pocas y no hay costuras a los lados
        val lado = ajuste.toInt().coerceIn(256, 2560)
        val d = doc
        if (d != null && teselas?.lado != lado) {
            teselas?.cierra()
            val alto = 640
            val tope = maxOf(6L * width * height * 4, 96L shl 20)
            teselas = Teselas(d, lado, alto, tope) { postInvalidateOnAnimation() }
        }
        ve(m)
        cambia(false)
    }

    fun margenes(l: Int, t: Int, r: Int, b: Int, deArriba: Int, deAbajo: Int) {
        val iguales = margen.left == l && margen.top == t && margen.right == r && margen.bottom == b
        if (iguales && cabecera == deArriba && pie == deAbajo) return
        val m = pendiente ?: marca()
        cabecera = deArriba
        pie = deAbajo
        margen.set(l, t, r, b)
        if (width > 0 && plano != null) {
            pendiente = m
            coloca()
            invalidate()
        }
    }

    override fun onSizeChanged(w: Int, h: Int, ow: Int, oh: Int) {
        if (w > 0 && h > 0 && plano != null) {
            if (ow > 0 && !ajustado) ancho *= w.toDouble() / ow
            coloca()
        }
    }

    // ---- pintar ----

    private fun altoDe(i: Int, w: Int) = (plano!!.alto(i) * w).roundToLong().coerceIn(1, Int.MAX_VALUE.toLong()).toInt()

    override fun onDraw(c: Canvas) {
        val p = plano ?: return
        val t = teselas ?: return
        t.empieza()
        val w = ancho.roundToInt().coerceAtLeast(1)
        val base = ajuste.toInt()
        val pide = ArrayList<Clave>()
        val px = (-x).roundToLong()
        var i = p.en(y / ancho)
        val primera = i
        val m = marcas
        m?.empieza()
        var entero = true
        while (i < p.paginas) {
            val arriba = (p.arriba(i) * ancho - y).roundToLong()
            if (arriba >= height) break
            val h = altoDe(i, w)
            a.set(px.toFloat(), arriba.toFloat(), (px + w).toFloat(), (arriba + h).toFloat())
            if (ampliando) {
                c.drawRect(a, papel)
                val v = t.otras(i, 0)
                for (q in v) pega(c, q, w, h, px, arriba)
                // si se aleja aparecen páginas nuevas: se dibujan a su tamaño normal, que siempre viene bien
                if (v.isEmpty()) ventana(i, base, h.toLong(), w, px, arriba, 0, pide)
            } else {
                val antes = pide.size
                ventana(i, w, h.toLong(), w, px, arriba, 0, pide)
                var falta = false
                for (k in antes until pide.size) if (t.toma(pide[k]) == null) falta = true
                if (falta) {
                    entero = false
                    c.drawRect(a, papel)
                    for (q in t.otras(i, w)) pega(c, q, w, h, px, arriba)
                }
                for (k in antes until pide.size) t.toma(pide[k])?.let { pega(c, it, w, h, px, arriba) }
            }
            m?.pinta(c, i, w, px.toFloat(), arriba.toFloat())
            i++
        }
        if (!ampliando) {
            // lo de al lado, por si se sigue avanzando
            for (j in primera until i) vecina(j, w, px, pide)
            for (j in intArrayOf(i, primera - 1, i + 1)) if (j in 0 until p.paginas) vecina(j, w, px, pide)
        }
        t.pide(pide) { altoDe(it.pagina, it.ancho) }
        if (trabajando == entero) {
            trabajando = !entero
            alTrabajar?.invoke(trabajando)
        }
        m?.pintaTiradores(c)
        bordes(c)
    }

    private fun vecina(j: Int, w: Int, px: Long, pide: ArrayList<Clave>) {
        val arriba = (plano!!.arriba(j) * ancho - y).roundToLong()
        ventana(j, w, altoDe(j, w).toLong(), w, px, arriba, height, pide)
    }

    /** Las teselas de ancho [k] de la página [i] que tocan la pantalla, agrandada [mas] píxeles por arriba y por abajo. */
    private fun ventana(i: Int, k: Int, h: Long, w: Int, px: Long, arriba: Long, mas: Int, v: ArrayList<Clave>) {
        val t = teselas ?: return
        val f = k.toDouble() / w
        val lado = t.lado / f
        val alto = t.alto / f
        val x0 = ((-px).coerceAtLeast(0) / lado).toInt()
        val x1 = ((width - px).coerceAtMost(w.toLong()) - 1) / lado
        val y0 = ((-arriba - mas).coerceAtLeast(0) / alto).toInt()
        val y1 = ((height + mas - arriba).coerceAtMost(h) - 1) / alto
        if (x1 < 0 || y1 < 0) return
        for (ty in y0..y1.toInt()) for (tx in x0..x1.toInt()) v.add(Clave(i, k, tx, ty))
    }

    /** Pone una tesela de la página que ocupa [w]×[h] en ([px], [py]), estirada si es de otro tamaño. */
    @Suppress("DEPRECATION")
    private fun pega(c: Canvas, q: Tesela, w: Int, h: Int, px: Long, py: Long) {
        val t = teselas ?: return
        val k = q.clave
        de.set(0, 0, q.w, q.h)
        val x0 = k.x.toLong() * t.lado
        val y0 = k.y.toLong() * t.alto
        if (k.ancho == w) {
            a.set((px + x0).toFloat(), (py + y0).toFloat(), (px + x0 + q.w).toFloat(), (py + y0 + q.h).toFloat())
        } else {
            val f = w.toDouble() / k.ancho
            val g = h.toDouble() / altoDe(k.pagina, k.ancho)
            a.set(
                (px + x0 * f).toFloat(), (py + y0 * g).toFloat(),
                (px + (x0 + q.w) * f).toFloat(), (py + (y0 + q.h) * g).toFloat(),
            )
        }
        if (!c.quickReject(a, Canvas.EdgeType.BW)) c.drawBitmap(q.mapa, de, a, pincel)
    }

    // ---- moverse ----

    private val rueda = OverScroller(c)
    private var ultimoX = 0
    private var ultimoY = 0
    private val tope = EdgeEffect(c)
    private val fondo = EdgeEffect(c)

    /** Lo que no se ha podido mover por haber llegado al final, para el efecto del borde. */
    private fun mueve(dx: Double, dy: Double): Double {
        val quiere = y + dy
        x += dx
        y = quiere
        acota()
        cambia(true)
        postInvalidateOnAnimation()
        return quiere - y
    }

    private fun bordes(c: Canvas) {
        if (!tope.isFinished) {
            tope.setSize(width, height)
            if (tope.draw(c)) postInvalidateOnAnimation()
        }
        if (!fondo.isFinished) {
            val s = c.save()
            c.rotate(180f, width / 2f, height / 2f)
            fondo.setSize(width, height)
            if (fondo.draw(c)) postInvalidateOnAnimation()
            c.restoreToCount(s)
        }
    }

    private val quieta = Runnable { alMover?.invoke(pagina, false) }

    private fun cambia(moviendose: Boolean) {
        removeCallbacks(quieta)
        alMover?.invoke(pagina, moviendose)
        if (moviendose) postDelayed(quieta, 900)
    }

    override fun computeScroll() {
        if (rueda.computeScrollOffset()) {
            val dx = rueda.currX - ultimoX
            val dy = rueda.currY - ultimoY
            ultimoX = rueda.currX
            ultimoY = rueda.currY
            val sobra = mueve(dx.toDouble(), dy.toDouble())
            if (abs(sobra) > 1 && dy != 0) {
                (if (sobra < 0) tope else fondo).onAbsorb(rueda.currVelocity.toInt())
                rueda.abortAnimation()
            }
        }
    }

    private fun lanza(vx: Float, vy: Float) {
        ultimoX = 0
        ultimoY = 0
        val m = 1 shl 30
        rueda.fling(0, 0, vx.toInt(), vy.toInt(), -m, m, -m, m)
        postInvalidateOnAnimation()
    }

    /** Desliza [dy] píxeles. */
    private fun desliza(dy: Double) {
        ultimoX = 0
        ultimoY = 0
        rueda.startScroll(0, 0, 0, dy.toInt(), 220)
        postInvalidateOnAnimation()
    }

    /** Lo ancho que puede llegar a ser: el más pequeño deja ver la página entera. */
    private fun limites(): Pair<Double, Double> {
        val p = plano ?: return 1.0 to 1.0
        val cabe = (libreH - cabecera - pie) / p.alto(pagina)
        return minOf(ajuste, maxOf(cabe, ajuste * 0.2)) to ajuste * 60
    }

    /** Deja la página en [w] píxeles de ancho sin que se mueva lo que hay en ([cx], [cy]). */
    private fun amplia(w: Double, cx: Float, cy: Float) {
        val (min, max) = limites()
        val n = w.coerceIn(min, max)
        val k = n / ancho
        x = (x + cx) * k - cx
        y = (y + cy) * k - cy
        ancho = n
        ajustado = abs(n - ajuste) < 1
        acota()
        cambia(true)
        postInvalidateOnAnimation()
    }

    private fun acabaDeAmpliar() {
        ampliando = false
        // el tamaño de las teselas es entero; con el mismo redondeo casan las páginas
        val (min, _) = limites()
        if (abs(ancho - ajuste) < ajuste * 0.04) amplia(ajuste, width / 2f, height / 2f)
        else amplia(ancho.roundToInt().toDouble().coerceAtLeast(min), width / 2f, height / 2f)
        invalidate()
    }

    private var zoomX = 0f
    private var zoomY = 0f
    private val zoom = Muelle(0.0) { amplia(exp(it), zoomX, zoomY) }

    private fun ampliaDespacio(w: Double, cx: Float, cy: Float) {
        rueda.abortAnimation()
        zoomX = cx
        zoomY = cy
        zoom.salta(ln(ancho))
        ampliando = true
        zoom.ve(ln(w)) { acabaDeAmpliar() }
    }

    private val dedos = ScaleGestureDetector(c, object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
        private var fx = 0f
        private var fy = 0f
        override fun onScaleBegin(d: ScaleGestureDetector): Boolean {
            zoom.para()
            rueda.abortAnimation()
            ampliando = true
            fx = d.focusX
            fy = d.focusY
            parent?.requestDisallowInterceptTouchEvent(true)
            return plano != null
        }

        override fun onScale(d: ScaleGestureDetector): Boolean {
            x += (fx - d.focusX).toDouble()
            y += (fy - d.focusY).toDouble()
            fx = d.focusX
            fy = d.focusY
            amplia(ancho * d.scaleFactor, fx, fy)
            return true
        }

        override fun onScaleEnd(d: ScaleGestureDetector) = acabaDeAmpliar()
    })

    private val gestos = GestureDetector(c, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(e: MotionEvent): Boolean {
            rueda.abortAnimation()
            if (!zoom.quieto) {
                zoom.para()
                acabaDeAmpliar()
            }
            return true
        }

        override fun onScroll(e1: MotionEvent?, e2: MotionEvent, dx: Float, dy: Float): Boolean {
            if (dedos.isInProgress) return false
            // de lado solo si hay algo que ver
            val sobra = mueve(dx.toDouble(), dy.toDouble())
            if (sobra < 0) tope.onPull((-sobra / height).toFloat(), e2.x / width)
            if (sobra > 0) fondo.onPull((sobra / height).toFloat(), 1 - e2.x / width)
            return true
        }

        override fun onFling(e1: MotionEvent?, e2: MotionEvent, vx: Float, vy: Float): Boolean {
            if (dedos.isInProgress || ampliando) return false
            // casi recto hacia abajo es recto hacia abajo
            lanza(if (abs(vx) * 3 < abs(vy)) 0f else -vx, -vy)
            return true
        }

        override fun onLongPress(e: MotionEvent) {
            if (!dedos.isInProgress && !ampliando) marcas?.coge(e.x, e.y)
        }

        override fun onSingleTapConfirmed(e: MotionEvent): Boolean {
            // tocar fuera suelta lo seleccionado
            if (seleccion != null) suelta() else performClick()
            return true
        }

        override fun onDoubleTapEvent(e: MotionEvent): Boolean {
            // si tras el segundo toque se arrastra, ya lo atiende el otro detector
            if (e.actionMasked != MotionEvent.ACTION_UP || dedos.isInProgress || ampliando) return false
            ampliaDespacio(if (ancho > ajuste * 1.05) ajuste else ajuste * 2.5, e.x, e.y)
            return true
        }
    })

    override fun performClick(): Boolean {
        super.performClick()
        alTocar?.invoke()
        return true
    }

    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (plano == null) return false
        tocando = e.actionMasked != MotionEvent.ACTION_UP && e.actionMasked != MotionEvent.ACTION_CANCEL
        if (marcas?.toca(e) == true) return true
        dedos.onTouchEvent(e)
        gestos.onTouchEvent(e)
        if (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL) {
            tope.onRelease()
            fondo.onRelease()
        }
        return true
    }

    // ---- ratón, teclado y lectores de pantalla ----

    override fun onGenericMotionEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_SCROLL && e.isFromSource(InputDevice.SOURCE_CLASS_POINTER) && plano != null) {
            val v = e.getAxisValue(MotionEvent.AXIS_VSCROLL)
            if (e.metaState and KeyEvent.META_CTRL_ON != 0) {
                amplia((ancho * exp(v * 0.18)).roundToInt().toDouble(), e.x, e.y)
            } else {
                mueve(e.getAxisValue(MotionEvent.AXIS_HSCROLL) * 64.0 * densidad, -v * 64.0 * densidad)
            }
            return true
        }
        return super.onGenericMotionEvent(e)
    }

    override fun onKeyDown(k: Int, e: KeyEvent): Boolean {
        if (plano == null) return super.onKeyDown(k, e)
        val pantalla = libreH * 0.9
        when (k) {
            KeyEvent.KEYCODE_PAGE_DOWN -> desliza(pantalla)
            KeyEvent.KEYCODE_PAGE_UP -> desliza(-pantalla)
            KeyEvent.KEYCODE_SPACE -> desliza(if (e.isShiftPressed) -pantalla else pantalla)
            KeyEvent.KEYCODE_DPAD_DOWN -> desliza(80.0 * densidad)
            KeyEvent.KEYCODE_DPAD_UP -> desliza(-80.0 * densidad)
            KeyEvent.KEYCODE_MOVE_HOME -> veA(0)
            KeyEvent.KEYCODE_MOVE_END -> veA(paginas - 1)
            KeyEvent.KEYCODE_PLUS, KeyEvent.KEYCODE_EQUALS -> ampliaDespacio(ancho * 1.25, width / 2f, height / 2f)
            KeyEvent.KEYCODE_MINUS -> ampliaDespacio(ancho / 1.25, width / 2f, height / 2f)
            else -> return super.onKeyDown(k, e)
        }
        return true
    }

    override fun onInitializeAccessibilityNodeInfo(i: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(i)
        if (plano == null) return
        i.isScrollable = true
        i.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_FORWARD)
        i.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_BACKWARD)
    }

    override fun performAccessibilityAction(accion: Int, args: Bundle?): Boolean {
        when (accion) {
            AccessibilityNodeInfo.ACTION_SCROLL_FORWARD -> desliza(libreH * 0.9)
            AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD -> desliza(-libreH * 0.9)
            else -> return super.performAccessibilityAction(accion, args)
        }
        return true
    }

    companion object {
        private const val PAPEL = 0xFFFFFFFF.toInt()
        private const val PAPEL_NOCHE = 0xFF141414.toInt()

        /**
         * Da la vuelta a la claridad sin cambiar el tono: el papel queda oscuro, la letra clara y un rojo sigue siendo rojo. Ni negro
         * ni blanco del todo, que de noche cansan.
         */
        private val NOCHE = ColorMatrixColorFilter(ColorMatrix().apply {
            val (r, g, b) = floatArrayOf(0.299f, 0.587f, 0.114f)
            val k = 0.84f
            val s = 20f + 255f * k
            set(
                floatArrayOf(
                    k * (1 - 2 * r), -2 * k * g, -2 * k * b, 0f, s,
                    -2 * k * r, k * (1 - 2 * g), -2 * k * b, 0f, s,
                    -2 * k * r, -2 * k * g, k * (1 - 2 * b), 0f, s,
                    0f, 0f, 0f, 1f, 0f,
                ),
            )
        })
    }
}
