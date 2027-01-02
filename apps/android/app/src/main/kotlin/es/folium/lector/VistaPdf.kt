package es.folium.lector

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.ColorMatrix
import android.graphics.ColorMatrixColorFilter
import android.graphics.Matrix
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
import kotlin.math.floor
import kotlin.math.ln
import kotlin.math.roundToInt
import kotlin.math.roundToLong

/** El documento, con las páginas una debajo de otra o pasándolas de lado. Solo pega teselas ya dibujadas: dibujarlas es cosa de [Teselas]. */
class VistaPdf(c: Context, a: AttributeSet?) : View(c, a) {
    private var doc: Documento? = null
    private var teselas: Teselas? = null
    private var plano: Plano? = null

    /** Lo que miden las páginas enteras y derechas, en puntos y una detrás de otra, y por dónde se recorta cada una. */
    private var medidas = FloatArray(0)
    private var cajas = IntArray(0)

    /** Cómo se ve todo. */
    var forma = Forma()
        private set

    /** Página a página: la fila que se ve. */
    private var fila = 0

    /** Las páginas con una cinta puesta. */
    var marcadas: Set<Int> = emptySet()
        set(v) {
            field = v
            invalidate()
        }

    /** Hay páginas en pequeño nuevas. */
    var alHaberMini: (() -> Unit)? = null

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
    private var conLupa: Lupa? = null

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

    /** Lo que se puede tocar de cada página, y con lo que se dibuja. */
    private var encimas: Encimas? = null
    var pluma: Pluma? = null
        private set

    /** El documento ha cambiado. */
    var alCambiar: (() -> Unit)? = null
    var alNoPoder: (() -> Unit)? = null

    /** Se ha tocado un campo, una nota, o el sitio donde poner lo que toque: la página y el punto, en puntos. */
    var alCampo: ((Int, Campo) -> Unit)? = null
    var alNota: ((Int, Nota) -> Unit)? = null
    var alPoner: ((Util, Int, FloatArray) -> Unit)? = null

    /** Se ha acabado de dibujar una figura o una medida, o hace falta saber antes la escala. */
    var alHacer: ((Figuras.Hecha) -> Unit)? = null
    var alFaltarEscala: ((Int) -> Unit)? = null

    /** Se ha dicho en qué recuadro de una página va la firma. */
    var alEncuadrar: ((Util, Int, FloatArray) -> Unit)? = null

    /** Se ha llevado a otro sitio un punto de algo ya puesto: cuál de ellos es, y a dónde. */
    var alMoverPunto: ((Int, Nota, Int, FloatArray) -> Unit)? = null

    /** Se han cogido letras con una herramienta de marcar. */
    var alMarcar: ((Util) -> Unit)? = null

    /** Se elige una anotación o se suelta, se está moviendo o se ha dejado en otro sitio. */
    var alElegir: ((Boolean) -> Unit)? = null
    var alMoverElegida: ((Boolean) -> Unit)? = null
    var alColocar: ((Int, Nota, FloatArray) -> Unit)? = null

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

    /** Lo que se ha ampliado, y qué parte de lo ancho de la página queda en medio. */
    data class Lupa(val veces: Float, val medio: Float)

    // ---- el documento ----

    fun pon(d: Documento, marca: Marca?, lupa: Lupa?, f: Forma) {
        quita()
        forma = f
        doc = d
        marcas = Marcas(this, d)
        enlaces = Enlaces(d) { invalidate() }
        encimas = Encimas(d) { invalidate() }.also { pluma = Pluma(this, d, it) }
        medidas = FloatArray(2 * d.paginas) { d.primera[it % 2] }
        recorta()
        reparte()
        pendiente = marca ?: Marca(0, 0f)
        conLupa = lupa
        ajustado = true
        if (width > 0) coloca()
        requestFocus()
        invalidate()
    }

    fun quita() {
        rueda.abortAnimation()
        zoom.para()
        paso.salta(0.0)
        ida = null
        sueltaRecortes()
        teselas?.cierra()
        teselas = null
        marcas?.cierra()
        marcas = null
        enlaces?.cierra()
        enlaces = null
        pluma?.suelta()
        pluma = null
        encimas?.cierra()
        encimas = null
        llevando = false
        asoma.salta(0.0)
        doc = null
        plano = null
        marcadas = emptySet()
        invalidate()
    }

    /** Las medidas de verdad de todas las páginas, en puntos. Lo que se está viendo no se mueve. */
    fun mide(m: FloatArray) {
        if (m.size != medidas.size) return
        recoloca {
            medidas = m
            if (recortes != 0L) cajas = Motor.cajasRecortes(recortes, medidas)
        }
    }

    /** Cambia cómo se ve el documento, sin perder por dónde se iba. */
    fun pon(f: Forma) {
        if (f == forma) return
        if (plano == null) {
            forma = f
            return
        }
        val antes = forma
        rueda.abortAnimation()
        zoom.para()
        ampliando = false
        paso.salta(0.0)
        ida = null
        var m = pendiente ?: marca()
        // girada ya no tiene arriba lo mismo: se empieza por el principio
        if (f.giro != antes.giro) m = Marca(pagina, 0f)
        forma = f
        if (f.recorta != antes.recorta) recorta()
        reparte()
        ajustado = true
        pendiente = m
        if (width > 0) coloca()
        invalidate()
    }

    /** Vuelve a colocar las páginas tras cambiar lo que miden, sin que se mueva lo que se está viendo. */
    private fun recoloca(cambia: () -> Unit) {
        if (plano == null) return
        val m = pendiente ?: marca()
        cambia()
        reparte()
        if (width > 0) {
            ve(m)
            invalidate()
        }
    }

    private fun reparte() {
        plano = Plano.de(medidas, forma.doble, forma.portada, ::mira)
    }

    /** Cómo se está viendo una página, lo que mide entera y cómo se vería con sus márgenes. */
    private fun mira(i: Int) =
        if (4 * i + 3 < cajas.size) Mira(forma.giro, cajas[4 * i], cajas[4 * i + 1], cajas[4 * i + 2], cajas[4 * i + 3]) else Mira(forma.giro)

    private fun w(i: Int) = medidas[2 * i].takeIf { it > 0f } ?: 595f
    private fun h(i: Int) = medidas[2 * i + 1].takeIf { it > 0f } ?: 842f

    // ---- recortar los márgenes ----

    /** Quien mira por dónde se recorta cada página. */
    private var recortes = 0L

    private fun recorta() {
        sueltaRecortes()
        if (forma.recorta) recortes = doc?.con { Motor.recortes(it) } ?: 0
        if (recortes != 0L) postDelayed(miraRecortes, 30)
    }

    private fun sueltaRecortes() {
        removeCallbacks(miraRecortes)
        if (recortes != 0L) Motor.sueltaRecortes(recortes)
        recortes = 0
        cajas = IntArray(0)
    }

    private val miraRecortes: Runnable = object : Runnable {
        override fun run() {
            if (recortes == 0L) return
            val v = Motor.hayRecortes(recortes)
            // con el dedo puesto no se mueve nada
            if (v and 1 != 0) nuevos = true
            if (nuevos && !tocando && rueda.isFinished && !ampliando && desliz == 0.0) {
                nuevos = false
                recoloca { cajas = Motor.cajasRecortes(recortes, medidas) }
            }
            if (v and 2 != 0 || nuevos) postDelayed(this, 60)
        }
    }
    private var nuevos = false

    // ---- en pequeño ----

    private fun enPequeno(i: Int, w: Int, h: Int): Mini {
        val m = Mira(forma.giro)
        val (pw, ph) = m.ancho(w(i), h(i)) to m.alto(w(i), h(i))
        val k = minOf(w / pw, h / ph)
        return Mini(i, (pw * k).roundToInt().coerceAtLeast(1), (ph * k).roundToInt().coerceAtLeast(1), noche, forma.giro, version(i))
    }

    /** Pide esas páginas enteras, para que quepan en [w]×[h], por orden de prisa. */
    fun pideMinis(v: List<Int>, w: Int, h: Int) {
        teselas?.pideMinis(v.filter { it in 0 until paginas }.map { enPequeno(it, w, h) })
    }

    /** Lo que mide una página en pequeño, y su dibujo si ya está. */
    fun mini(i: Int, w: Int, h: Int): Pair<Mini, Bitmap?> = enPequeno(i, w, h).let { it to teselas?.mini(it) }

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

    // ---- lo que se pone encima ----

    private fun version(i: Int) = doc?.con { Motor.version(it, i) } ?: 0

    /** La página que hay en un punto de la pantalla, sin contar lo de alrededor. */
    fun paginaEn(cx: Float, cy: Float): Int? {
        val q = punto(cx, cy) ?: return null
        return q.pagina.takeIf { hoja(it).contains(cx, cy) }
    }

    /** Un punto de la pantalla, en puntos de la página [i] aunque caiga fuera de ella. */
    fun enPuntos(i: Int, cx: Float, cy: Float): FloatArray {
        val p = plano ?: return floatArrayOf(0f, 0f)
        val (m, w, h) = Triple(mira(i), w(i), h(i))
        val k = m.ancho(w, h)
        val (px, py) = m.de(w, h, ((x + cx) / ancho - p.izquierda(i)) * k, ((y + cy) / ancho - p.arriba(i)) * k)
        return floatArrayOf(px.toFloat(), py.toFloat())
    }

    /** Lo mismo, sin salirse de la página. */
    fun dentro(i: Int, cx: Float, cy: Float) = enPuntos(i, cx, cy).also {
        it[0] = it[0].coerceIn(0f, w(i))
        it[1] = it[1].coerceIn(0f, h(i))
    }

    /** Lo que ocupa en la pantalla la página [i]. */
    fun hoja(i: Int): RectF {
        val p = plano ?: return RectF()
        val (l, t) = (p.izquierda(i) * ancho - x).toFloat() to (p.arriba(i) * ancho - y).toFloat()
        return RectF(l, t, l + ancho.toFloat(), t + (p.alto(i) * ancho).toFloat())
    }

    /** Los píxeles que mide un punto de la página [i]. */
    fun escala(i: Int) = (ancho / mira(i).ancho(w(i), h(i))).toFloat()

    /** Cómo se pasa de puntos de la página [i] a la pantalla. */
    fun aPantalla(i: Int): Matrix {
        val p = plano ?: return Matrix()
        aPantalla(i, mira(i), (p.izquierda(i) * ancho - x).roundToLong(), (p.arriba(i) * ancho - y).roundToLong(), ancho.roundToInt().coerceAtLeast(1))
        return Matrix(aqui)
    }

    fun encima(i: Int) = encimas?.ya(i)

    /** Lo que mide la página [i], en puntos, y su lado más corto. */
    fun ancho(i: Int) = w(i)
    fun alto(i: Int) = h(i)
    fun lado(i: Int) = minOf(w(i), h(i))

    /** Dónde acaban los mandos de arriba. */
    val cima get() = margen.top + cabecera

    /** Un cuadro de [w]×[h] puntos con el centro en un punto de la página; si no cabe, más pequeño o más adentro. */
    fun cuadroEn(i: Int, p: FloatArray, w: Float, h: Float): FloatArray {
        val (pw, ph) = w(i) to h(i)
        val k = minOf(pw * 0.9f / w, ph * 0.9f / h, 1f)
        val (a, b) = w * k to h * k
        val (l, t) = (p[0] - a / 2).coerceIn(0f, pw - a) to (p[1] - b / 2).coerceIn(0f, ph - b)
        return floatArrayOf(l, t, l + a, t + b)
    }

    /** El documento ha cambiado: lo que se ve se vuelve a dibujar. */
    fun cambiada() {
        invalidate()
        alHaberMini?.invoke()
        alCambiar?.invoke()
    }

    /** Para dibujar: los dedos que amplían, y lo que mueven dos a la vez. */
    fun amplia(e: MotionEvent) {
        dedos.onTouchEvent(e)
    }

    fun arrastra(dx: Float, dy: Float) {
        if (!dedos.isInProgress) mueve(dx.toDouble(), dy.toDouble())
    }

    fun para() {
        rueda.abortAnimation()
        if (!zoom.quieto) {
            zoom.para()
            acabaDeAmpliar()
        }
    }

    /** ¿Había algo que tocar ahí? [hondo] es para lo que queda por debajo de los enlaces. */
    private fun toca(cx: Float, cy: Float, hondo: Boolean): Boolean {
        val i = paginaEn(cx, cy) ?: return false
        val p = enPuntos(i, cx, cy)
        val e = encimas?.toma(i) ?: return false
        if (!hondo) e.campo(p[0], p[1])?.let {
            playSoundEffect(SoundEffectConstants.CLICK)
            alCampo?.invoke(i, it)
            return true
        }
        val n = doc?.con { Motor.notaEn(it, i, p[0], p[1], 8 * densidad / escala(i)) }?.takeIf { it >= 0 }?.let { e.nota(it) } ?: return false
        if (hondo != (n.clase !in Nota.NOTA..Nota.RECORRIDO)) return false
        if (n.clase == Nota.NOTA) {
            playSoundEffect(SoundEffectConstants.CLICK)
            alNota?.invoke(i, n)
        } else pluma?.elige(i, n)
        return true
    }

    // ---- seleccionar y buscar ----

    /** Un punto de una página, con el ancho de la página como unidad, y lo que mide ese ancho en la pantalla. */
    class Punto(val pagina: Int, val x: Float, val y: Float, val ancho: Float)

    fun punto(cx: Float, cy: Float): Punto? {
        val p = plano ?: return null
        val i = p.alLado(if (forma.deUna) fila else p.filaEn((y + cy) / ancho), (x + cx) / ancho)
        val (m, w, h) = Triple(mira(i), w(i), h(i))
        val k = m.ancho(w, h)
        val (px, py) = m.de(w, h, ((x + cx) / ancho - p.izquierda(i)) * k, ((y + cy) / ancho - p.arriba(i)) * k)
        return Punto(i, (px / w).toFloat(), (py / w).toFloat(), (ancho * w / k).toFloat())
    }

    /** Dónde se ve un punto de una página, los dos en anchos: el primero, de la página entera y derecha; el otro, de lo que se ve. */
    private fun seVe(i: Int, x: Float, y: Float): Pair<Double, Double> {
        val (m, w, h) = Triple(mira(i), w(i), h(i))
        val k = m.ancho(w, h)
        val (vx, vy) = m.a(w, h, x.toDouble() * w, y.toDouble() * w)
        return vx / k to vy / k
    }

    val seleccion get() = marcas?.seleccion
    fun seleccionaTodo() = marcas?.todo()
    fun suelta() = marcas?.suelta()

    /** Con una herramienta de marcar en la mano, el dedo coge letras desde que se pone. Al acabar quedan seleccionadas. */
    fun cogeDesde(x: Float, y: Float) = marcas?.cogeDesde(x, y)
    fun cogeHasta(x: Float, y: Float) = marcas?.cogeHasta(x, y)
    fun acabaDeCoger() = marcas?.acabaDeCoger() == true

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

    /** Busca en todo el documento, empezando por la página [desde], y [va] a lo primero que haya. */
    fun busca(que: String, desde: Int, va: Boolean = true) = marcas?.busca(que, desde, va)
    fun salta(adelante: Boolean) = marcas?.salta(adelante)
    fun hallazgos() = marcas?.hallazgos().orEmpty()
    fun ve(h: Hallazgo) = marcas?.ve(h)

    /** Lo escrito ya no es lo mismo, porque se ha encendido o apagado una capa. */
    fun relee() {
        val d = doc ?: return
        marcas?.cierra()
        marcas = Marcas(this, d)
        cambiada()
    }

    /** Lleva a algo que hay puesto en la página [i], y lo señala. */
    fun ensena(i: Int, caja: FloatArray, id: Long) {
        val w = w(i)
        ensena(i, RectF(caja[0] / w, caja[1] / w, caja[2] / w, caja[3] / w))
        encima(i)?.nota(id)?.let { pluma?.elige(i, it) }
    }

    /** Mueve la página si hace falta para que se vea [r], que va en anchos de página. */
    fun ensena(i: Int, r: RectF) {
        val p = plano ?: return
        rueda.abortAnimation()
        if (forma.deUna && p.fila(i) != fila) ve(Marca(i, 0f))
        val (a, b) = seVe(i, r.left, r.top) to seVe(i, r.right, r.bottom)
        val arriba = p.arriba(i) * ancho - y
        val lado = p.izquierda(i) * ancho - x
        val (x0, x1) = lado + minOf(a.first, b.first) * ancho to lado + maxOf(a.first, b.first) * ancho
        val (y0, y1) = arriba + minOf(a.second, b.second) * ancho to arriba + maxOf(a.second, b.second) * ancho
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
    private val aLoAncho: Double
        get() {
            val n = plano?.anchura ?: 1.0
            return (minOf(libreW - 2.0 * minOf(hueco, libreW * 0.02f), 900.0 * densidad * n) / n).roundToInt().toDouble()
        }

    /** El ancho de página al que se vuelve siempre: ese o, si se quiere ver entera, el que cabe. */
    private var ajuste = 1.0

    private fun ajusteDe(f: Int): Double {
        val p = plano ?: return aLoAncho
        if (!forma.entera) return aLoAncho
        val cabe = (if (forma.deUna) libreH else libreH - cabecera - pie) / p.altoDe(f)
        return minOf(aLoAncho, cabe.toInt().coerceAtLeast(16).toDouble())
    }

    private fun ajusta(f: Int) {
        ajuste = ajusteDe(f)
        if (ajustado) ancho = ajuste
    }

    val pagina: Int
        get() {
            val p = plano ?: return 0
            return if (forma.deUna) p.deFila(fila).first else p.en((y + margen.top + libreH * 0.4) / ancho)
        }
    val paginas get() = plano?.paginas ?: 0

    /** Las páginas que van en la misma fila que la que se ve. */
    val juntas get() = plano?.let { it.deFila(it.fila(pagina)) } ?: 0..0

    /** La parte de la página contando con los márgenes, aunque no se vean: así vale también cuando se vean. */
    fun marca(): Marca {
        val p = plano ?: return Marca(0, 0f)
        val v = (y + margen.top + cabecera) / ancho
        val i = if (forma.deUna) p.deFila(fila).first else p.en(v)
        if (forma.deUna && cabe(fila, ancho)) return Marca(i, 0f)
        val f = ((v - p.arriba(i)) / p.alto(i)).coerceIn(0.0, 1.0).toFloat()
        return Marca(i, mira(i).pasa(Mira(forma.giro), w(i), h(i), f))
    }

    /** Nada si se ve al tamaño de siempre. */
    fun lupa(): Lupa? {
        conLupa?.let { return it }
        val p = plano ?: return null
        if (ajustado || width == 0) return null
        return Lupa((ancho / ajuste).toFloat(), ((x + width / 2.0) / ancho - p.izquierda(marca().pagina)).toFloat())
    }

    private fun ve(m: Marca) {
        val p = plano ?: return
        val i = m.pagina.coerceIn(0, p.paginas - 1)
        fila = p.fila(i)
        if (forma.entera || forma.deUna) ajusta(fila)
        val f = Mira(forma.giro).pasa(mira(i), w(i), h(i), m.parte)
        y = (p.arriba(i) + f * p.alto(i)) * ancho - margen.top - cabecera
        acota()
    }

    private fun quieto() {
        rueda.abortAnimation()
        paso.salta(0.0)
        ida = null
    }

    fun veA(i: Int) {
        quieto()
        ve(Marca(i, 0f))
        cambia(false)
        invalidate()
    }

    /** Vuelve a donde se estaba. */
    fun vuelveA(m: Marca) {
        quieto()
        ve(m)
        cambia(false)
        invalidate()
    }

    /** Va a un sitio del documento, que queda justo debajo de los mandos. */
    fun sigue(d: Destino) {
        val p = plano ?: return
        quieto()
        val aire = 12.0 * densidad
        val i = d.pagina.coerceIn(0, p.paginas - 1)
        ve(Marca(i, 0f))
        y = p.arriba(i) * ancho - margen.top - cabecera
        val (sx, sy) = seVe(i, d.x ?: 0f, d.y ?: 0f)
        // girada, el sitio es donde caiga
        if (d.y != null || forma.giro != 0 && d.x != null) y += maxOf(0.0, sy * ancho - aire)
        // de lado, solo si no se ve
        val sitio = (p.izquierda(i) + sx) * ancho
        if (d.x != null && (sitio - x < margen.left || sitio - x > width * 0.9)) x = sitio - margen.left - aire
        acota()
        cambia(false)
        invalidate()
    }

    /** Lo que se está leyendo, un poco por debajo de los mandos: la página y cuánto de ella queda por encima, en anchos. */
    fun cabeza(): Pair<Int, Float> {
        val p = plano ?: return 0 to 0f
        val q = punto(width / 2f, (margen.top + cabecera + 0.15 * libreH).toFloat()) ?: return 0 to 0f
        // girada no hay un sitio por el que se vaya: se dice la mitad
        return if (forma.giro == 0) q.pagina to q.y else pagina to 0.5f * h(pagina) / w(pagina)
    }

    /** Hasta dónde se puede subir y bajar. */
    private fun topes(): Pair<Double, Double> {
        if (forma.deUna) return topesDe(fila, ancho)
        val y0 = -(margen.top + cabecera).toDouble()
        return y0 to maxOf(y0, (plano?.total ?: 0.0) * ancho + margen.bottom + pie - height)
    }

    /** ¿Cabe a lo alto, aunque los mandos la tapen un poco mientras están? */
    private fun cabe(f: Int, ancho: Double) = plano!!.altoDe(f) * ancho <= libreH + 1

    /** Página a página, hasta dónde se puede subir y bajar en la fila [f]. Si cabe, va en el centro. */
    private fun topesDe(f: Int, ancho: Double): Pair<Double, Double> {
        val p = plano!!
        val a = p.arribaDe(f) * ancho
        val h = p.altoDe(f) * ancho
        // entre las barras si cabe entre ellas; si no, en toda la pantalla
        val entre = libreH - cabecera - pie
        if (h <= entre + 1) return (a - margen.top - cabecera - (entre - h) / 2).let { it to it }
        if (cabe(f, ancho)) return (a - margen.top - (libreH - h) / 2).let { it to it }
        val y0 = a - margen.top - cabecera
        return y0 to maxOf(y0, a + h + margen.bottom + pie - height)
    }

    /** Hasta dónde se puede ir a los lados. Lo que cabe va en el centro. */
    private fun lados(ancho: Double): Pair<Double, Double> {
        val w = plano!!.anchura * ancho
        return if (w <= libreW) (-margen.left - (libreW - w) / 2).let { it to it }
        else -margen.left - hueco.toDouble() to w + margen.right + hueco - width
    }

    private fun acota() {
        val p = plano ?: return
        val (x0, x1) = lados(ancho)
        x = x.coerceIn(x0, x1)
        if (forma.deUna) {
            val (a, b) = topes()
            y = y.coerceIn(a, b)
            return
        }
        val h = p.total * ancho
        val (y0, y1) = topes()
        // lo que cabe entero se centra
        y = if (h <= libreH - cabecera - pie) y0 - (libreH - cabecera - pie - h) / 2 else y.coerceIn(y0, y1)
    }

    private fun coloca() {
        val m = pendiente ?: marca()
        pendiente = null
        ajusta(plano!!.fila(m.pagina.coerceIn(0, paginas - 1)))
        val l = conLupa
        conLupa = null
        if (l != null) {
            ajustado = false
            ancho = (ajuste * l.veces.coerceIn(0.2f, 60f)).roundToInt().toDouble()
        }
        // cada tesela, tan ancha como la página: así una pantalla son pocas y no hay costuras a los lados
        val lado = aLoAncho.toInt().coerceIn(256, 2560)
        val d = doc
        if (d != null && teselas?.lado != lado) {
            teselas?.cierra()
            val alto = 640
            val tope = maxOf(6L * width * height * 4, 96L shl 20)
            teselas = Teselas(d, lado, alto, tope, { post { alHaberMini?.invoke() } }) { postInvalidateOnAnimation() }
        }
        ve(m)
        if (l != null) {
            x = (plano!!.izquierda(m.pagina.coerceIn(0, paginas - 1)) + l.medio) * ancho - width / 2.0
            acota()
        }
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
        marcas?.empieza()
        entero = true
        nitido = true
        val primera = if (forma.deUna) fila else p.filaEn(y / ancho)
        var f = primera
        if (forma.deUna) {
            val d = desliz * vuelta
            pintaFila(c, f++, Pose(x - d, y, ancho), pide)
            val lado = if (d < 0) 1 else -1
            if (d != 0.0 && fila + lado in 0 until p.filas) {
                val q = pose(fila + lado, lado)
                pintaFila(c, fila + lado, Pose(q.x - d - lado * vuelta, q.y, q.ancho), pide)
            }
        } else {
            while (f < p.filas && (p.arribaDe(f) * ancho - y).roundToLong() < height) pintaFila(c, f++, Pose(x, y, ancho), pide)
        }
        val vistas = pide.size
        // ampliado se mira al centro, así que se empieza por ahí
        if (!ampliando && w > ajuste * 1.05) pide.sortBy { lejos(t, it) }
        if (t.pesado) adelanta(t, pide)
        if (!ampliando) {
            // lo de al lado, por si se sigue avanzando: una pantalla, o una orilla si el documento cuesta
            val mas = if (t.lento) height / 4 else height
            for (j in primera until f) vecina(j, Pose(x, y, ancho), mas, pide)
            for (j in intArrayOf(f, primera - 1, f + 1)) {
                if (j in 0 until p.filas) vecina(j, if (forma.deUna) pose(j, if (j < fila) -1 else 1) else Pose(x, y, ancho), mas, pide)
            }
            if (recortes != 0L) miraMargenes(p.deFila(primera).first, p.deFila(f - 1).last)
        }
        t.pide(pide, vistas, w, base) { altoDe(it.pagina, it.ancho) }
        if (trabajando == nitido) {
            trabajando = !nitido
            alTrabajar?.invoke(trabajando)
        }
        if (BuildConfig.MIDE) crono.pinta(c, t, if (ampliando) null else w / ajuste, nitido, entero, height - margen.bottom - pie)
        pintaAsa(c)
        marcas?.pintaTiradores(c)
        pluma?.pintaMarco(c)
        bordes(c)
    }

    /** Dónde está puesto el documento: lo desplazado y lo que mide de ancho una página. */
    private class Pose(val x: Double, val y: Double, val ancho: Double)

    /** Se está pintando y está todo lo que se ve; y, si falta algo, lo que hay debajo ya se ve bien. */
    private var entero = true
    private var nitido = true

    private fun pintaFila(c: Canvas, f: Int, pose: Pose, pide: ArrayList<Clave>) {
        val p = plano!!
        val t = teselas!!
        val m = marcas
        val w = pose.ancho.roundToInt().coerceAtLeast(1)
        for (i in p.deFila(f)) {
            val arriba = (p.arriba(i) * pose.ancho - pose.y).roundToLong()
            val px = (p.izquierda(i) * pose.ancho - pose.x).roundToLong()
            val h = altoDe(i, w)
            val mira = mira(i)
            a.set(px.toFloat(), arriba.toFloat(), (px + w).toFloat(), (arriba + h).toFloat())
            if (ampliando) {
                c.drawRect(a, papel)
                val v = t.otras(i, 0, noche, mira, 0)
                for (q in v) pega(c, q, w, h, px, arriba)
                trazos(c, i, mira, px, arriba, w, h, false)
                // si se aleja aparecen páginas nuevas: se dibujan a su tamaño normal, que siempre viene bien
                if (v.isEmpty()) ventana(i, ajuste.toInt(), h.toLong(), w, px, arriba, 0, pide)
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
                    for (q in t.otras(i, w, noche, mira, version(i))) pega(c, q, w, h, px, arriba)
                }
                trazos(c, i, mira, px, arriba, w, h, !falta)
                for (k in antes until pide.size) t.toma(pide[k])?.let { pega(c, it, w, h, px, arriba) }
            }
            if (m != null && m.hay(i)) {
                aPantalla(i, mira, px, arriba, w)
                // lo recortado no se ve
                c.save()
                c.clipRect(px.toFloat(), arriba.toFloat(), (px + w).toFloat(), (arriba + h).toFloat())
                m.pinta(c, i, aqui)
                c.restore()
            }
            if (i in marcadas) pintaCinta(c, px + w, arriba)
            pluma?.let { l ->
                aPantalla(i, mira, px, arriba, w)
                c.save()
                c.clipRect(px.toFloat(), arriba.toFloat(), (px + w).toFloat(), (arriba + h).toFloat())
                l.pintaCampos(c, i, aqui)
                l.pintaVivo(c, i, aqui)
                c.restore()
            }
            if (!ampliando) enlaces?.toma(i)
        }
    }

    /** Lo recién dibujado, hasta que salga en las teselas: va entre las de antes y las de ahora. */
    private fun trazos(c: Canvas, i: Int, mira: Mira, px: Long, arriba: Long, w: Int, h: Int, todas: Boolean) {
        val l = pluma?.takeIf { it.hay(i) } ?: return
        aPantalla(i, mira, px, arriba, w)
        c.save()
        c.clipRect(px.toFloat(), arriba.toFloat(), (px + w).toFloat(), (arriba + h).toFloat())
        l.pintaHechos(c, i, aqui, version(i), todas)
        c.restore()
    }

    private val aqui = Matrix()
    private val nueve = FloatArray(9)

    /** Deja en [aqui] cómo se pasa de puntos de la página a la pantalla. */
    private fun aPantalla(i: Int, mira: Mira, px: Long, arriba: Long, w: Int) {
        val k = w / mira.ancho(w(i), h(i))
        val v = mira.matriz(w(i), h(i))
        for (j in 0 until 6) nueve[j] = (v[j] * k).toFloat()
        nueve[2] += px.toFloat()
        nueve[5] += arriba.toFloat()
        nueve[6] = 0f
        nueve[7] = 0f
        nueve[8] = 1f
        aqui.setValues(nueve)
    }

    private val cinta = Path()
    private val deCinta = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = CINTA }

    /** Cuelga del borde de arriba de la página, cerca de su esquina [px]. */
    private fun pintaCinta(c: Canvas, px: Long, arriba: Long) {
        val (w, h) = 14 * densidad to 26 * densidad
        val x0 = px - 14 * densidad - w
        val y0 = arriba.toFloat()
        cinta.rewind()
        cinta.moveTo(x0, y0)
        cinta.lineTo(x0 + w, y0)
        cinta.lineTo(x0 + w, y0 + h)
        cinta.lineTo(x0 + w / 2, y0 + h - w * 0.4f)
        cinta.lineTo(x0, y0 + h)
        cinta.close()
        c.drawPath(cinta, deCinta)
    }

    /** Las últimas páginas por las que se ha preguntado dónde se recortan. */
    private var miradas = 0..-1

    private fun miraMargenes(a: Int, b: Int) {
        if (miradas.first == a && miradas.last == b) return
        miradas = a..b
        Motor.pideRecortes(recortes, a, b, 3, paginas)
        removeCallbacks(miraRecortes)
        postDelayed(miraRecortes, 30)
    }

    /** Lo lejos que queda una tesela del centro de la pantalla. */
    private fun lejos(t: Teselas, k: Clave): Double {
        val cx = plano!!.izquierda(k.pagina) * ancho - x + (k.x + 0.5) * t.lado - width / 2.0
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
        val cx = (x + width / 2.0 - plano!!.izquierda(i) * ancho) * f / t.lado - 0.5
        val cy = (y + height / 2.0 - plano!!.arriba(i) * ancho) * f / t.alto - 0.5
        val v = ArrayList<Clave>()
        val (mira, version) = mira(i) to version(i)
        for (ty in 0..(altoDe(i, k) - 1) / t.alto) for (tx in 0..(k - 1) / t.lado) v.add(Clave(i, k, tx, ty, noche, mira, version))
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
                if (!t.hay(q.copy(ancho = k, x = tx, y = ty))) return false
            }
        }
        return true
    }

    private val crono by lazy { Crono(densidad) }

    private fun vecina(f: Int, pose: Pose, mas: Int, pide: ArrayList<Clave>) {
        val p = plano!!
        val w = pose.ancho.roundToInt().coerceAtLeast(1)
        for (i in p.deFila(f)) {
            val arriba = (p.arriba(i) * pose.ancho - pose.y).roundToLong()
            ventana(i, w, altoDe(i, w).toLong(), w, (p.izquierda(i) * pose.ancho - pose.x).roundToLong(), arriba, mas, pide)
        }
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
        val (mira, version) = mira(i) to version(i)
        for (ty in y0..y1.toInt()) for (tx in x0..x1.toInt()) v.add(Clave(i, k, tx, ty, noche, mira, version))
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

    // ---- pasar páginas de lado ----

    /** Página a página, lo corrida que está la fila hacia un lado: 1 es una vuelta entera a la derecha, y asoma la de antes. */
    private var desliz = 0.0
    private val paso = Muelle(0.0, 500.0) { v ->
        desliz = v
        if (v == 0.0) ida = null
        postInvalidateOnAnimation()
    }

    /** Lo que hay de una fila a la de al lado. */
    private val vuelta get() = width + 24.0 * densidad

    /** La que se acaba de dejar, y cómo estaba: mientras se va no cambia. */
    private var ida: Pair<Int, Pose>? = null

    /** Cómo se encontrará la fila [f] al llegar a ella hacia un [lado]: por arriba, y ampliada si se está ampliando. */
    private fun pose(f: Int, lado: Int): Pose {
        ida?.let { if (it.first == f) return it.second }
        val w = if (ajustado) ajusteDe(f) else ancho
        val (x0, x1) = lados(w)
        return Pose(if (lado > 0) x0 else x1, topesDe(f, w).first, w)
    }

    /** Pasa a la fila de después, o a la de antes, con suavidad. Falso si no la hay. */
    fun pasa(adelante: Boolean, alFinal: Boolean = false, v: Double = 0.0): Boolean {
        val p = plano ?: return false
        val lado = if (adelante) 1 else -1
        val f = (if (forma.deUna) fila else p.fila(pagina)) + lado
        if (f !in 0 until p.filas) return false
        if (!forma.deUna) {
            veA(p.deFila(f).first)
            return true
        }
        rueda.abortAnimation()
        zoom.para()
        ampliando = false
        val q = pose(f, lado)
        ida = fila to Pose(x, y, ancho)
        fila = f
        ajuste = ajusteDe(f)
        ancho = q.ancho
        x = q.x
        y = if (alFinal) topesDe(f, ancho).second else q.y
        acota()
        // lo que se ve no salta: la nueva empieza donde asomaba
        paso.lanza((desliz + lado).coerceIn(-1.0, 1.0), v)
        cambia(false)
        return true
    }

    /** Página a página, avanza lo que se dice o pasa a la otra si ya no queda nada que ver de esta. */
    private fun avanza(dy: Double) {
        if (!forma.deUna) return desliza(dy)
        val (y0, y1) = topes()
        if (if (dy > 0) y >= y1 - 1 else y <= y0 + 1) pasa(dy > 0, dy < 0) else desliza(dy)
    }

    /** Lo que se hace con el dedo, página a página: aún no se sabe, pasar páginas o mover la que hay. */
    private enum class Gesto { NADA, PASA, MUEVE }

    private var gesto = Gesto.NADA
    private var golpe = 0f

    /** El dedo se ha ido [dx] hacia la izquierda desde que se puso, y [dy] hacia arriba: ¿quiere pasar de página? */
    private fun quierePasar(dx: Float, dy: Float): Boolean {
        val (x0, x1) = lados(ancho)
        return abs(dx) > abs(dy) * 1.2f && if (dx > 0) x >= x1 - 2 else x <= x0 + 2
    }

    private fun arrastraPagina(dx: Float) {
        val p = plano ?: return
        val hay = if (desliz - dx < 0) fila + 1 < p.filas else fila > 0
        // donde no hay más, cuesta
        desliz = (desliz - dx / vuelta * if (hay) 1.0 else 0.25).coerceIn(-1.0, 1.0)
        postInvalidateOnAnimation()
    }

    /** Se ha levantado el dedo: a la otra, o se vuelve. */
    private fun sueltaPagina() {
        gesto = Gesto.NADA
        val v = golpe / vuelta
        val a = if (abs(golpe) > 350 * densidad) -golpe.toDouble() else if (abs(desliz) > 0.25) -desliz else 0.0
        val va = a != 0.0 && (a > 0) == (desliz < 0) && pasa(a > 0, v = v)
        if (!va) paso.lanza(desliz, 0.0)
        golpe = 0f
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
            if (forma.deUna || plano == null) return false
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
        deAsa.color = context.getColor(if (noche) R.color.rotulo_noche else R.color.tirador)
        flechas.color = context.getColor(if (noche) R.color.sobre_rotulo_noche else R.color.rotulo)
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
        val cabe = (libreH - cabecera - pie) / p.altoDe(p.fila(pagina))
        val min = floor(maxOf(cabe, ajuste * 0.2)).coerceAtLeast(1.0)
        // a tan poco de lo normal se vuelve siempre a lo normal: no se puede ir
        return (if (min > ajuste * (1 - PEGA)) ajuste else min) to ajuste * 60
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
        if (abs(ancho - ajuste) < ajuste * PEGA) amplia(ajuste, width / 2f, height / 2f)
        else amplia(ancho.roundToInt().toDouble().coerceAtLeast(min), width / 2f, height / 2f)
        invalidate()
    }

    private var zoomX = 0f
    private var zoomY = 0f
    private val zoom = Muelle(0.0) { amplia(exp(it), zoomX, zoomY) }

    private val minimo = Minimo()
    private val enLoMinimo get() = Minimo.es(ancho, limites().first)

    private fun ampliaDespacio(w: Double, cx: Float, cy: Float) {
        if (w < ancho && enLoMinimo) return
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
            quieto()
            gesto = Gesto.MUEVE
            // en lo mínimo se sigue viendo lo bueno hasta que se amplíe de verdad
            ampliando = plano != null && !enLoMinimo
            minimo.empieza()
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
            var k = d.scaleFactor.toDouble()
            if (!ampliando) {
                if (enLoMinimo) k = minimo.amplia(k)
                ampliando = k != 1.0
            }
            amplia(ancho * k, fx, fy)
            if (k < 1 && enLoMinimo) {
                // se ha llegado: ya está dibujado, y no cambia aunque se sigan juntando
                ampliando = false
                minimo.empieza()
                amplia(limites().first, fx, fy)
            }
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
            // se ha cogido la página al vuelo
            paso.para()
            golpe = 0f
            gesto = if (desliz != 0.0) Gesto.PASA else Gesto.NADA
            return true
        }

        override fun onScroll(e1: MotionEvent?, e2: MotionEvent, dx: Float, dy: Float): Boolean {
            if (dedos.isInProgress) return false
            if (forma.deUna) {
                if (gesto == Gesto.NADA) {
                    val (tx, ty) = if (e1 == null) dx to dy else e1.x - e2.x to e1.y - e2.y
                    gesto = if (!ampliando && quierePasar(tx, ty)) Gesto.PASA else Gesto.MUEVE
                }
                if (gesto == Gesto.PASA) {
                    arrastraPagina(dx)
                    return true
                }
            }
            // de lado solo si hay algo que ver
            val sobra = mueve(dx.toDouble(), dy.toDouble())
            if (sobra < 0) tope.onPull((-sobra / height).toFloat(), e2.x / width)
            if (sobra > 0) fondo.onPull((sobra / height).toFloat(), 1 - e2.x / width)
            return true
        }

        override fun onFling(e1: MotionEvent?, e2: MotionEvent, vx: Float, vy: Float): Boolean {
            if (gesto == Gesto.PASA) golpe = vx
            if (dedos.isInProgress || ampliando || gesto == Gesto.PASA) return false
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
            val u = pluma?.util ?: Util.NADA
            if (pluma?.elegida != null) {
                pluma?.suelta()
                // escribiendo, el toque que suelta un texto es el que pone el siguiente
                if (u != Util.TEXTO) return true
            }
            if (u.pone) {
                paginaEn(e.x, e.y)?.let { alPoner?.invoke(u, it, enPuntos(it, e.x, e.y)) }
                return true
            }
            if (toca(e.x, e.y, false)) return true
            val d = enlace(e.x, e.y)
            if (d != null) {
                playSoundEffect(SoundEffectConstants.CLICK)
                alSeguir?.invoke(d)
            } else if (!toca(e.x, e.y, true)) performClick()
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
        if (marcas?.toca(e) == true || tocaAsa(e) || pluma?.toca(e) == true) return true
        dedos.onTouchEvent(e)
        gestos.onTouchEvent(e)
        if (e.actionMasked == MotionEvent.ACTION_UP || e.actionMasked == MotionEvent.ACTION_CANCEL) {
            if (gesto == Gesto.PASA) sueltaPagina()
            tope.onRelease()
            fondo.onRelease()
        }
        return true
    }

    // ---- ratón, teclado y lectores de pantalla ----

    /** Cuándo pasó de página la rueda por última vez. */
    private var pasada = 0L

    override fun onGenericMotionEvent(e: MotionEvent): Boolean {
        if (e.actionMasked == MotionEvent.ACTION_SCROLL && e.isFromSource(InputDevice.SOURCE_CLASS_POINTER) && plano != null) {
            val v = e.getAxisValue(MotionEvent.AXIS_VSCROLL)
            if (e.metaState and KeyEvent.META_CTRL_ON != 0) {
                amplia((ancho * exp(v * 0.18)).roundToInt().toDouble(), e.x, e.y)
            } else {
                val (y0, y1) = topes()
                // página a página, donde ya no queda nada la rueda pasa a la otra; de una en una, que un panel táctil avisa mucho
                if (forma.deUna && v != 0f && (if (v < 0) y >= y1 - 1 else y <= y0 + 1)) {
                    if (e.eventTime - pasada > 250 && pasa(v < 0, v > 0)) pasada = e.eventTime
                } else {
                    mueve(e.getAxisValue(MotionEvent.AXIS_HSCROLL) * 64.0 * densidad, -v * 64.0 * densidad)
                }
            }
            return true
        }
        return super.onGenericMotionEvent(e)
    }

    override fun onKeyDown(k: Int, e: KeyEvent): Boolean {
        if (plano == null) return super.onKeyDown(k, e)
        val pantalla = libreH * 0.9
        when (k) {
            KeyEvent.KEYCODE_PAGE_DOWN -> avanza(pantalla)
            KeyEvent.KEYCODE_PAGE_UP -> avanza(-pantalla)
            KeyEvent.KEYCODE_SPACE -> avanza(if (e.isShiftPressed) -pantalla else pantalla)
            KeyEvent.KEYCODE_DPAD_DOWN -> avanza(80.0 * densidad)
            KeyEvent.KEYCODE_DPAD_UP -> avanza(-80.0 * densidad)
            KeyEvent.KEYCODE_DPAD_LEFT, KeyEvent.KEYCODE_DPAD_RIGHT -> {
                if (!forma.deUna || e.hasModifiers(KeyEvent.META_ALT_ON)) return super.onKeyDown(k, e)
                pasa(k == KeyEvent.KEYCODE_DPAD_RIGHT)
            }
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
            AccessibilityNodeInfo.ACTION_SCROLL_FORWARD -> avanza(libreH * 0.9)
            AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD -> avanza(-libreH * 0.9)
            else -> return super.performAccessibilityAction(accion, args)
        }
        return true
    }

    companion object {
        private const val PAPEL = 0xFFFFFFFF.toInt()
        private const val PAPEL_NOCHE = 0xFF141414.toInt()
        private const val CINTA = 0xFFC8322B.toInt()

        /** Al acabar de ampliar, a menos de esto de lo normal se deja en lo normal. */
        private const val PEGA = 0.04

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
