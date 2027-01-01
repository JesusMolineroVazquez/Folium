package es.folium.lector

import android.content.Context
import android.graphics.Canvas
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF
import android.os.Build
import android.os.Bundle
import android.util.AttributeSet
import android.view.GestureDetector
import android.view.HapticFeedbackConstants
import android.view.InputDevice
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.SoundEffectConstants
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

    /** Se ha tocado un enlace. */
    private var enlaces: Enlaces? = null
    var alSeguir: ((Destino) -> Unit)? = null

    /** Se empieza o se acaba de llevar el asa de la derecha. */
    var alRecorrer: ((Boolean) -> Unit)? = null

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
        enlaces = Enlaces(d) { invalidate() }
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
        enlaces?.cierra()
        enlaces = null
        llevando = false
        asoma.salta(0.0)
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
    fun luego(f: (libro: Long, senal: Long) -> Boolean) {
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

    /** Vuelve a donde se estaba. */
    fun vuelveA(m: Marca) {
        rueda.abortAnimation()
        ve(m)
        cambia(false)
        invalidate()
    }

    /** Va a un sitio del documento, que queda justo debajo de los mandos. */
    fun sigue(d: Destino) {
        val p = plano ?: return
        rueda.abortAnimation()
        val aire = 12.0 * densidad
        y = p.arriba(d.pagina.coerceIn(0, p.paginas - 1)) * ancho - margen.top - cabecera
        if (d.y != null) y += maxOf(0.0, d.y * ancho - aire)
        // de lado, solo si no se ve
        if (d.x != null && (d.x * ancho - x < margen.left || d.x * ancho - x > width * 0.9)) x = d.x * ancho - margen.left - aire
        acota()
        cambia(false)
        invalidate()
    }

    /** Lo que se está leyendo, un poco por debajo de los mandos: la página y cuánto de ella queda por encima, en anchos. */
    fun cabeza(): Pair<Int, Float> {
        val p = plano ?: return 0 to 0f
        val v = (y + margen.top + cabecera + 0.15 * libreH) / ancho
        val i = p.en(v)
        return i to (v - p.arriba(i)).toFloat()
    }

    /** Hasta dónde se puede subir y bajar. */
    private fun topes(): Pair<Double, Double> {
        val y0 = -(margen.top + cabecera).toDouble()
        return y0 to maxOf(y0, (plano?.total ?: 0.0) * ancho + margen.bottom + pie - height)
    }

    private fun acota() {
        val p = plano ?: return
        x = if (ancho <= libreW) -margen.left - (libreW - ancho) / 2
        else x.coerceIn(-margen.left - hueco.toDouble(), ancho + margen.right + hueco - width)
        val h = p.total * ancho
        val (y0, y1) = topes()
        // lo que cabe entero se centra
        y = if (h <= libreH - cabecera - pie) y0 - (libreH - cabecera - pie - h) / 2 else y.coerceIn(y0, y1)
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
        // `entero`: está todo lo que se ve. `nitido`: si falta algo, lo que hay debajo ya se ve bien
        var entero = true
        var nitido = true
        while (i < p.paginas) {
            val arriba = (p.arriba(i) * ancho - y).roundToLong()
            if (arriba >= height) break
            val h = altoDe(i, w)
            a.set(px.toFloat(), arriba.toFloat(), (px + w).toFloat(), (arriba + h).toFloat())
            if (ampliando) {
                c.drawRect(a, papel)
                val v = t.otras(i, 0, noche)
                for (q in v) pega(c, q, w, h, px, arriba)
                // si se aleja aparecen páginas nuevas: se dibujan a su tamaño normal, que siempre viene bien
                if (v.isEmpty()) ventana(i, base, h.toLong(), w, px, arriba, 0, pide)
            } else {
                val antes = pide.size
                ventana(i, w, h.toLong(), w, px, arriba, 0, pide)
                var falta = false
                for (k in antes until pide.size) if (t.toma(pide[k]) == null) {
                    falta = true
                    if (nitido && !cubierta(t, pide[k])) nitido = false
                }
                if (falta) {
                    entero = false
                    c.drawRect(a, papel)
                    for (q in t.otras(i, w, noche)) pega(c, q, w, h, px, arriba)
                }
                for (k in antes until pide.size) t.toma(pide[k])?.let { pega(c, it, w, h, px, arriba) }
            }
            m?.pinta(c, i, w, px.toFloat(), arriba.toFloat())
            if (!ampliando) enlaces?.toma(i)
            i++
        }
        val vistas = pide.size
        // ampliado se mira al centro, así que se empieza por ahí
        if (!ampliando && w > ajuste * 1.05) pide.sortBy { lejos(t, it, px) }
        if (t.pesado) adelanta(t, pide)
        if (!ampliando) {
            // lo de al lado, por si se sigue avanzando: una pantalla, o una orilla si el documento cuesta
            val mas = if (t.lento) height / 4 else height
            for (j in primera until i) vecina(j, w, px, mas, pide)
            for (j in intArrayOf(i, primera - 1, i + 1)) if (j in 0 until p.paginas) vecina(j, w, px, mas, pide)
        }
        t.pide(pide, vistas, w, base) { altoDe(it.pagina, it.ancho) }
        if (trabajando == nitido) {
            trabajando = !nitido
            alTrabajar?.invoke(trabajando)
        }
        if (BuildConfig.MIDE) crono.pinta(c, t, if (ampliando) null else w / ajuste, nitido, entero, height - margen.bottom - pie)
        pintaAsa(c)
        m?.pintaTiradores(c)
        bordes(c)
    }

    /** Lo lejos que queda una tesela del centro de la pantalla. */
    private fun lejos(t: Teselas, k: Clave, px: Long): Double {
        val cx = px + (k.x + 0.5) * t.lado - width / 2.0
        val cy = plano!!.arriba(k.pagina) * ancho - y + (k.y + 0.5) * t.alto - height / 2.0
        return abs(cx) + abs(cy)
    }

    private fun previa(t: Teselas, i: Int) = plano!!.previa(i, ajuste, t.lado, t.alto, t.caben / 2)

    /** Pide la página entera ya ampliada, primero lo que se está viendo: así, al ampliar, se ve bien mientras se dibuja lo justo. */
    private fun adelanta(t: Teselas, pide: ArrayList<Clave>) {
        val i = pagina
        val k = previa(t, i)
        if (k == 0) return
        val f = k / ancho
        val cx = (x + width / 2.0) * f / t.lado - 0.5
        val cy = (y + height / 2.0 - plano!!.arriba(i) * ancho) * f / t.alto - 0.5
        val v = ArrayList<Clave>()
        for (ty in 0..(altoDe(i, k) - 1) / t.alto) for (tx in 0..(k - 1) / t.lado) v.add(Clave(i, k, tx, ty, noche))
        v.sortBy { abs(it.x - cx) * t.lado + abs(it.y - cy) * t.alto }
        pide.addAll(v)
    }

    /** ¿Lo que ocupa esa tesela está ya dibujado a un tamaño parecido? */
    private fun cubierta(t: Teselas, q: Clave): Boolean {
        if (!t.pesado) return false
        val k = previa(t, q.pagina)
        if (k < q.ancho * 0.6) return false
        val f = k.toDouble() / q.ancho
        val x1 = minOf(((q.x + 1L) * t.lado * f).toLong(), k.toLong()) - 1
        val y1 = minOf(((q.y + 1L) * t.alto * f).toLong(), altoDe(q.pagina, k).toLong()) - 1
        for (ty in (q.y.toLong() * t.alto * f / t.alto).toInt()..(y1 / t.alto).toInt()) {
            for (tx in (q.x.toLong() * t.lado * f / t.lado).toInt()..(x1 / t.lado).toInt()) {
                if (!t.hay(Clave(q.pagina, k, tx, ty, noche))) return false
            }
        }
        return true
    }

    private val crono by lazy { Crono(densidad) }

    private fun vecina(j: Int, w: Int, px: Long, mas: Int, pide: ArrayList<Clave>) {
        val arriba = (plano!!.arriba(j) * ancho - y).roundToLong()
        ventana(j, w, altoDe(j, w).toLong(), w, px, arriba, mas, pide)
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
        for (ty in y0..y1.toInt()) for (tx in x0..x1.toInt()) v.add(Clave(i, k, tx, ty, noche))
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
        if (c.quickReject(a, Canvas.EdgeType.BW)) return
        // recién cambiado el papel, mientras no está la buena se le cambia a la que hay
        pincel.colorFilter = if (k.noche == noche) null else if (noche) NOCHE else DIA
        c.drawBitmap(q.mapa, de, a, pincel)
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
        removeCallbacks(escondeAsa)
        val hay = hayAsa
        if (hay && moviendose && !asomada) {
            asomada = true
            asoma.ve(1.0)
        }
        if (hay) postDelayed(escondeAsa, 1600) else if (asomada) escondeAsa.run()
    }

    // ---- el asa para recorrer el documento ----

    private val asa = RectF()
    private val deAsa = Paint(Paint.ANTI_ALIAS_FLAG)
    private val flechas = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeWidth = 2 * densidad
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val punta = Path()
    private var asomada = false
    private var llevando = false
    private var agarre = 0f

    /** De 0, el asa escondida, a 1. */
    private var saliente = 0f
    private val asoma = Muelle(0.0) { v ->
        saliente = v.toFloat().coerceIn(0f, 1f)
        gestoDeAsa()
        invalidate()
    }
    private val escondeAsa = Runnable {
        if (!llevando) {
            asomada = false
            asoma.ve(0.0)
        }
    }

    /** En documentos de un par de páginas solo estorbaría. */
    private val hayAsa: Boolean
        get() {
            val (y0, y1) = topes()
            return paginas >= 4 && y1 - y0 > 3.0 * height
        }

    /** El tramo por el que se mueve el asa: entre los mandos de arriba y los de abajo. */
    private fun carril(): Pair<Float, Float> {
        val a = margen.top + cabecera + 8 * densidad
        return a to (height - margen.bottom - pie - 8 * densidad - ALTO_ASA * densidad).coerceAtLeast(a)
    }

    private fun ponAsa() {
        val (y0, y1) = topes()
        val (a, b) = carril()
        val t = a + ((y - y0) / (y1 - y0).coerceAtLeast(1.0)).toFloat().coerceIn(0f, 1f) * (b - a)
        // algo más ancha de lo que se ve, para que por la derecha no asome la curva
        val l = width - margen.right - ANCHO_ASA * densidad * saliente
        asa.set(l, t, l + ANCHO_ASA * 2 * densidad, t + ALTO_ASA * densidad)
    }

    private val zonaAsa = Rect()

    /** Al tirar del asa desde el borde no se quiere volver atrás. */
    private fun gestoDeAsa() {
        if (Build.VERSION.SDK_INT < 29) return
        ponAsa()
        val r = if (saliente > 0.5f) Rect(asa.left.toInt() - 1, asa.top.toInt(), width, asa.bottom.toInt()) else Rect()
        if (r.isEmpty == zonaAsa.isEmpty && abs(r.top - zonaAsa.top) < 8 * densidad) return
        zonaAsa.set(r)
        systemGestureExclusionRects = if (r.isEmpty) emptyList() else listOf(r)
    }

    private fun pintaAsa(c: Canvas) {
        if (saliente <= 0f || !hayAsa) return
        ponAsa()
        if (!llevando) gestoDeAsa()
        val r = 14 * densidad
        deAsa.color = context.getColor(if (noche) R.color.pildora_noche else R.color.primario)
        flechas.color = context.getColor(if (noche) R.color.sobre_noche else R.color.sobre_primario)
        c.save()
        c.clipRect(0, 0, width - margen.right, height)
        c.drawRoundRect(asa, r, r, deAsa)
        val m = 4.5f * densidad
        val x = asa.left + ANCHO_ASA * densidad / 2
        punta.rewind()
        for (s in intArrayOf(-1, 1)) {
            val y = asa.centerY() + s * 7 * densidad
            punta.moveTo(x - m, y)
            punta.lineTo(x, y + s * m)
            punta.lineTo(x + m, y)
        }
        c.drawPath(punta, flechas)
        c.restore()
    }

    /** Los toques en el asa mueven el documento entero. */
    private fun tocaAsa(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                if (saliente < 0.5f || !hayAsa) return false
                ponAsa()
                val m = 12 * densidad
                if (e.x < asa.left - m || e.y < asa.top - m || e.y > asa.bottom + m) return false
                rueda.abortAnimation()
                llevando = true
                agarre = e.y - asa.top
                parent?.requestDisallowInterceptTouchEvent(true)
                performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                alRecorrer?.invoke(true)
            }
            MotionEvent.ACTION_MOVE -> if (llevando) {
                val (a, b) = carril()
                val (y0, y1) = topes()
                val f = ((e.y - agarre - a) / (b - a).coerceAtLeast(1f)).coerceIn(0f, 1f)
                y = y0 + f * (y1 - y0)
                acota()
                cambia(true)
                invalidate()
                return true
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> if (llevando) {
                llevando = false
                cambia(true)
                alRecorrer?.invoke(false)
                return true
            }
        }
        return llevando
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
        if (BuildConfig.MIDE) teselas?.let { crono.empieza(it) }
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
            if (seleccion != null) {
                suelta()
                return true
            }
            val d = enlace(e.x, e.y)
            if (d != null) {
                playSoundEffect(SoundEffectConstants.CLICK)
                alSeguir?.invoke(d)
            } else performClick()
            return true
        }

        override fun onDoubleTapEvent(e: MotionEvent): Boolean {
            // si tras el segundo toque se arrastra, ya lo atiende el otro detector
            if (e.actionMasked != MotionEvent.ACTION_UP || dedos.isInProgress || ampliando) return false
            ampliaDespacio(if (ancho > ajuste * 1.05) ajuste else (ajuste * Plano.AUMENTO).roundToInt().toDouble(), e.x, e.y)
            return true
        }
    })

    /** A dónde lleva lo que hay en un punto de la pantalla, si es un enlace. */
    private fun enlace(cx: Float, cy: Float): Destino? {
        val q = punto(cx, cy) ?: return null
        val v = enlaces?.toma(q.pagina) ?: return null
        return Enlace.en(v, q.x, q.y, 6 * densidad / q.ancho)?.destino
    }

    override fun performClick(): Boolean {
        super.performClick()
        alTocar?.invoke()
        return true
    }

    override fun onTouchEvent(e: MotionEvent): Boolean {
        if (plano == null) return false
        tocando = e.actionMasked != MotionEvent.ACTION_UP && e.actionMasked != MotionEvent.ACTION_CANCEL
        if (marcas?.toca(e) == true || tocaAsa(e)) return true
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

        /** Lo que se ve del asa, sin escalar. */
        private const val ANCHO_ASA = 28f
        private const val ALTO_ASA = 52f

        /** La claridad de una letra blanca, y lo que queda de la diferencia entre el negro y el blanco. */
        private const val K = 0.84f
        private const val S = 20f + 255f * K

        /** Un color nuevo es [k] veces el de antes, menos [l] veces su claridad, más [s]. */
        private fun claridad(k: Float, l: Float, s: Float): ColorMatrixColorFilter {
            val (r, g, b) = floatArrayOf(0.299f * l, 0.587f * l, 0.114f * l)
            return ColorMatrixColorFilter(
                ColorMatrix(
                    floatArrayOf(
                        k - r, -g, -b, 0f, s,
                        -r, k - g, -b, 0f, s,
                        -r, -g, k - b, 0f, s,
                        0f, 0f, 0f, 1f, 0f,
                    ),
                ),
            )
        }

        /**
         * Da la vuelta a la claridad sin cambiar el tono: el papel queda oscuro, la letra clara y un rojo sigue siendo rojo. Ni negro
         * ni blanco del todo, que de noche cansan. El motor lo hace mejor, porque sabe qué es una foto; esto es para mientras tanto.
         */
        private val NOCHE = claridad(K, 2 * K, S)

        /** Lo contrario. */
        private val DIA = claridad(1 / K, 2 / K, S / K)
    }
}
