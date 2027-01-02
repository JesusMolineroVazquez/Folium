package es.folium.lector

import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RectF
import android.graphics.drawable.Drawable
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.view.HapticFeedbackConstants
import android.view.MotionEvent
import android.view.ViewConfiguration
import android.widget.Magnifier
import kotlin.math.abs
import kotlin.math.hypot

/** Lo que se marca encima de las páginas: lo seleccionado, con sus dos tiradores, y lo encontrado al buscar. */
class Marcas(private val vista: VistaPdf, private val doc: Documento) {
    private val lecturas = Lecturas(doc) { vista.invalidate() }
    private val densidad = vista.resources.displayMetrics.density
    private val aqui = Handler(Looper.getMainLooper())

    // ---- seleccionar ----

    /** El extremo que se queda quieto y el que se mueve. */
    private var fijo: Sitio? = null
    private var movil: Sitio? = null

    /** La palabra por la que se empezó: mientras no se levanta el dedo no se suelta. */
    private var palabra: Pair<Sitio, Sitio>? = null

    /** El dedo se ha movido de donde estaba al cogerla. */
    private var estirando = false

    /** El tirador que se está arrastrando, y lo que hay del dedo al sitio que señala. */
    private var tirando = false
    private var dx = 0f
    private var dy = 0f
    private var dedoX = 0f
    private var dedoY = 0f

    val seleccion: Pair<Sitio, Sitio>?
        get() {
            val a = fijo ?: return null
            val b = movil ?: return null
            return if (a == b) null else minOf(a, b) to maxOf(a, b)
        }
    private val moviendo get() = tirando || palabra != null
    private val holgura = ViewConfiguration.get(vista.context).scaledTouchSlop

    /** Lo que ocupa en la pantalla lo seleccionado que se ve. */
    val caja = RectF()

    /** Selecciona la palabra que hay en un punto. */
    fun coge(x: Float, y: Float) {
        val p = vista.punto(x, y) ?: return
        lecturas.con(p.pagina) { l ->
            if (l.cuantas == 0) {
                vista.alNoHaberLetras?.invoke()
                return@con
            }
            val k = l.en(p.x * l.ancho, p.y * l.ancho, 10 * densidad * l.ancho / p.ancho)
            if (k < 0) return@con
            val (a, b) = l.palabra(k)
            fijo = Sitio(p.pagina, a)
            movil = Sitio(p.pagina, b)
            palabra = if (vista.tocando) fijo!! to movil!! else null
            estirando = false
            dedoX = x
            dedoY = y
            vista.performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            cambia()
        }
    }

    fun todo() {
        fijo = Sitio(0, 0)
        movil = Sitio(doc.paginas - 1, Int.MAX_VALUE)
        cambia()
    }

    fun suelta() {
        if (fijo == null) return
        fijo = null
        movil = null
        palabra = null
        tirando = false
        estirando = false
        cogiendo = false
        lupa(false)
        cambia()
    }

    fun escrito(tope: Int, f: (String) -> Unit) {
        val (a, b) = seleccion ?: return
        lecturas.escrito(a, b, tope, f)
    }

    // ---- marcar: coger letras sin esperar a que salgan los tiradores ----

    private var cogiendo = false

    fun cogeDesde(x: Float, y: Float) {
        suelta()
        cogiendo = true
        dedoX = x
        dedoY = y
        val p = vista.punto(x, y) ?: return
        lecturas.con(p.pagina) { l ->
            if (!cogiendo) return@con
            if (l.cuantas == 0) {
                cogiendo = false
                vista.alNoHaberLetras?.invoke()
                return@con
            }
            fijo = Sitio(p.pagina, l.hueco(p.x * l.ancho, p.y * l.ancho))
            movil = fijo
            estirando = true
            vista.postOnAnimation(orilla)
        }
    }

    fun cogeHasta(x: Float, y: Float) {
        if (!cogiendo) return
        dedoX = x
        dedoY = y
        if (fijo != null) estira()
    }

    /** Lo cogido se queda seleccionado. Si no se ha movido el dedo, es la palabra que tocaba. Falso si no hay nada. */
    fun acabaDeCoger(): Boolean {
        if (!cogiendo) return false
        cogiendo = false
        estirando = false
        val p = vista.punto(dedoX, dedoY)
        val l = p?.let { lecturas.toma(it.pagina) }
        if (seleccion == null && p != null && l != null) {
            val k = l.en(p.x * l.ancho, p.y * l.ancho, 10 * densidad * l.ancho / p.ancho)
            if (k >= 0) l.palabra(k).let { (a, b) ->
                fijo = Sitio(p.pagina, a)
                movil = Sitio(p.pagina, b)
            }
        }
        if (seleccion == null) {
            fijo = null
            movil = null
        }
        vista.invalidate()
        return seleccion != null
    }

    private fun cambia() {
        vista.invalidate()
        // mientras no se levanta el dedo no se sabe si es solo la palabra
        if (palabra == null) vista.alSeleccionar?.invoke(seleccion != null)
    }

    /** Lleva hasta el dedo el extremo que se mueve. */
    private fun estira() {
        val p = vista.punto(dedoX + dx, dedoY + dy) ?: return
        val l = lecturas.toma(p.pagina) ?: return
        val s = Sitio(p.pagina, l.hueco(p.x * l.ancho, p.y * l.ancho))
        val base = palabra
        val antes = movil
        if (base != null) {
            // de una palabra hacia atrás también se vuelve
            fijo = if (s < base.first) base.second else base.first
            movil = if (s < base.first) s else maxOf(s, base.second)
        } else if (s != fijo) {
            movil = s
        }
        if (movil != antes) {
            if (Build.VERSION.SDK_INT >= 27) vista.performHapticFeedback(HapticFeedbackConstants.TEXT_HANDLE_MOVE)
            vista.alMoverSeleccion?.invoke(true)
            vista.invalidate()
        }
    }

    /** Cerca del borde, la página se va moviendo sola. */
    private val orilla = object : Runnable {
        override fun run() {
            if (!tirando && !estirando) return
            val v = vista.enLaOrilla(dedoY)
            if (v != 0f) {
                vista.empuja(v)
                estira()
            }
            vista.postOnAnimation(this)
        }
    }

    /** Los toques en los tiradores, y lo que se arrastre sin levantar el dedo tras coger una palabra, no mueven la página. */
    fun toca(e: MotionEvent): Boolean {
        when (e.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                val (a, b) = seleccion ?: return false
                val m = 24 * densidad
                val cerca = tiradores.filter { it.vale && it.toca(e.x, e.y, m) }
                    .minByOrNull { abs(it.zona.centerX() - e.x) + abs(it.zona.centerY() - e.y) } ?: return false
                fijo = if (cerca === tiradores[0]) b else a
                movil = if (cerca === tiradores[0]) a else b
                tirando = true
                dedoX = e.x
                dedoY = e.y
                dx = cerca.x - e.x
                // la punta está al pie de la letra: se apunta a la mitad
                dy = cerca.y - e.y - 6 * densidad
                vista.postOnAnimation(orilla)
                vista.alMoverSeleccion?.invoke(true)
                return true
            }
            MotionEvent.ACTION_MOVE -> {
                if (!moviendo) return false
                if (!tirando && !estirando) {
                    if (hypot(e.x - dedoX, e.y - dedoY) < holgura) return false
                    estirando = true
                    vista.postOnAnimation(orilla)
                }
                dedoX = e.x
                dedoY = e.y
                estira()
                lupa(true)
                return tirando
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                if (!moviendo) return false
                val era = tirando
                tirando = false
                palabra = null
                estirando = false
                dx = 0f
                dy = 0f
                lupa(false)
                cambia()
                vista.alMoverSeleccion?.invoke(false)
                return era
            }
        }
        return tirando
    }

    private var cristal: Magnifier? = null

    @Suppress("DEPRECATION")
    private fun lupa(si: Boolean) {
        if (Build.VERSION.SDK_INT < 28) return
        if (si) (cristal ?: Magnifier(vista).also { cristal = it }).show(dedoX + dx, dedoY + dy)
        else {
            cristal?.dismiss()
            cristal = null
        }
    }

    // ---- buscar ----

    private var busqueda = 0L
    private var espera = false

    /** La página, cuál de las de esa página y qué número hace. */
    private var actual: IntArray? = null

    /** Las de una página: desde y hasta qué letra va cada una, y lo que ocupan, cuando se sepa. */
    private class Halladas(val letras: IntArray) {
        val cuantas = letras.size / 2
        val cajas = arrayOfNulls<FloatArray>(cuantas)
    }

    private val halladas = HashMap<Int, Halladas>()

    private val mira = object : Runnable {
        override fun run() {
            if (busqueda == 0L) return
            val (total, fin) = Motor.marcha(busqueda)
            // puede que ahora sí las haya
            halladas.values.removeAll { it.cuantas == 0 }
            if (espera) Motor.primera(busqueda).takeIf { it.isNotEmpty() }?.let { ensena(it) }
            actual?.let { a -> actual = Motor.otra(busqueda, a[0], a[1] + 1, false).takeIf { it.isNotEmpty() } ?: a }
            avisa(total, fin != 0)
            vista.invalidate()
            if (fin == 0) aqui.postDelayed(this, 100)
        }
    }

    private fun avisa(total: Int, fin: Boolean) = vista.alBuscar?.invoke(actual?.get(2) ?: 0, total, fin)

    /** Busca en todo el documento desde la página [desde], y [va] a lo primero que haya; sin nada que buscar, lo deja. */
    fun busca(que: String, desde: Int, va: Boolean = true) {
        aqui.removeCallbacks(mira)
        if (busqueda != 0L) Motor.dejaDeBuscar(busqueda)
        busqueda = 0
        actual = null
        halladas.clear()
        if (que.isNotBlank()) {
            suelta()
            busqueda = doc.con { Motor.busca(it, que.toByteArray(), desde) } ?: 0
            espera = va
            // si es corto, para cuando se pinte ya está
            aqui.postDelayed(mira, 16)
        }
        vista.invalidate()
    }

    fun salta(adelante: Boolean) {
        if (busqueda == 0L) return
        val a = actual
        val v = if (a == null) Motor.primera(busqueda) else Motor.otra(busqueda, a[0], a[1], adelante)
        if (v.isEmpty()) return
        ensena(v)
        val (total, fin) = Motor.marcha(busqueda)
        avisa(total, fin != 0)
    }

    /** Lo que se ha encontrado hasta ahora. */
    fun hallazgos() = if (busqueda == 0L) emptyList() else Hallazgo.lee(String(Motor.resultados(busqueda), Charsets.UTF_8))

    /** Va a uno de la lista. */
    fun ve(h: Hallazgo) {
        if (busqueda == 0L) return
        // la de antes de la siguiente es ella, y así se sabe qué número hace
        Motor.otra(busqueda, h.pagina, h.cual + 1, false).takeIf { it.isNotEmpty() }?.let { ensena(it) }
        val (total, fin) = Motor.marcha(busqueda)
        avisa(total, fin != 0)
    }

    private fun ensena(v: IntArray) {
        espera = false
        actual = v
        vista.invalidate()
        val (i, k) = v
        val b = busqueda
        lecturas.con(i) { l ->
            if (b != busqueda || actual?.get(0) != i || actual?.get(1) != k) return@con
            val h = las(i)
            if (k >= h.cuantas) return@con
            val q = l.cajas(h.letras[2 * k], h.letras[2 * k + 1])
            if (q.size < 8) return@con
            val x = floatArrayOf(q[0], q[2], q[4], q[6])
            val y = floatArrayOf(q[1], q[3], q[5], q[7])
            vista.ensena(i, RectF(x.min() / l.ancho, y.min() / l.ancho, x.max() / l.ancho, y.max() / l.ancho))
        }
    }

    private fun las(i: Int) = halladas.getOrPut(i) { Halladas(if (busqueda == 0L) IntArray(0) else Motor.halladas(busqueda, i)) }

    // ---- pintar ----

    /** La punta de cada tirador, y lo que ocupa. */
    private class Tirador(val dibujo: Drawable?, val eje: Float) {
        var vale = false
        var x = 0f
        var y = 0f
        val zona = RectF()

        /** Si un toque es suyo: por pequeño que sea el dibujo, llega a [m] a cada lado del centro. */
        fun toca(cx: Float, cy: Float, m: Float) =
            abs(cx - zona.centerX()) <= maxOf(m, zona.width() / 2) && abs(cy - zona.centerY()) <= maxOf(m, zona.height() / 2)
    }

    private val tiradores: Array<Tirador> = run {
        val a = vista.context.obtainStyledAttributes(intArrayOf(android.R.attr.textSelectHandleLeft, android.R.attr.textSelectHandleRight))
        // dónde tiene la punta cada uno: es así desde siempre en los campos de texto de Android
        val v = arrayOf(Tirador(a.getDrawable(0)?.mutate(), 0.75f), Tirador(a.getDrawable(1)?.mutate(), 0.25f))
        a.recycle()
        v
    }
    /** Lo seleccionado de una página, para no preguntarlo cada vez que se pinta. */
    private class Trozo(val a: Int, val b: Int, val cajas: FloatArray)

    private val trozos = HashMap<Int, Trozo>()
    private val rotulador = Paint(Paint.ANTI_ALIAS_FLAG)
    private val senda = Path()
    private val esquina = FloatArray(8)

    fun empieza() {
        lecturas.cuadro++
        caja.setEmpty()
        tiradores.forEach { it.vale = false }
    }

    /** ¿Puede que haya algo que colorear en esa página? */
    fun hay(i: Int) = busqueda != 0L || seleccion?.let { i in it.first.pagina..it.second.pagina } == true

    /** Colorea lo de la página [i]. Con [m] se pasa de sus puntos a la pantalla. */
    fun pinta(c: Canvas, i: Int, m: Matrix) {
        val s = seleccion?.takeIf { i in it.first.pagina..it.second.pagina }
        val h = if (busqueda != 0L) las(i).takeIf { it.cuantas > 0 } else null
        if (s == null && h == null) return
        val l = lecturas.toma(i) ?: return
        rotulador.xfermode = PorterDuffXfermode(if (vista.noche) PorterDuff.Mode.SCREEN else PorterDuff.Mode.MULTIPLY)
        if (h != null) {
            val n = actual?.takeIf { it[0] == i }?.get(1) ?: -1
            fun de(j: Int) = h.cajas[j] ?: l.cajas(h.letras[2 * j], h.letras[2 * j + 1]).also { h.cajas[j] = it }
            for (j in 0 until h.cuantas) if (j != n) junta(de(j), m, null)
            raya(c, if (vista.noche) 0xFF5C4C00 else 0xFFFFE466)
            if (n in 0 until h.cuantas) {
                junta(de(n), m, null)
                raya(c, if (vista.noche) 0xFFA05500 else 0xFFFFA63D)
            }
        }
        if (s != null) {
            val a = if (s.first.pagina == i) s.first.letra else 0
            val b = if (s.second.pagina == i) s.second.letra else Int.MAX_VALUE
            val t = trozos[i]?.takeIf { it.a == a && it.b == b } ?: Trozo(a, b, l.cajas(a, b)).also {
                if (trozos.size > 32) trozos.clear()
                trozos[i] = it
            }
            junta(t.cajas, m, caja)
            raya(c, if (vista.noche) 0xFF7A2A32 else 0xFFFFC2C6)
            if (!cogiendo) for ((t, si) in tiradores.zip(listOf(s.first.pagina == i, s.second.pagina == i))) {
                val p = if (si) l.punta(a, b, t === tiradores[1]) else null
                if (p != null) {
                    t.vale = true
                    m.mapPoints(p)
                    t.x = p[0]
                    t.y = p[1]
                }
            }
        }
    }

    private fun junta(q: FloatArray, m: Matrix, caja: RectF?) {
        for (j in 0 until q.size / 8) {
            m.mapPoints(esquina, 0, q, 8 * j, 4)
            val y0 = minOf(esquina[1], esquina[3], minOf(esquina[5], esquina[7]))
            val y1 = maxOf(esquina[1], esquina[3], maxOf(esquina[5], esquina[7]))
            if (y1 < 0 || y0 > vista.height) continue
            senda.moveTo(esquina[0], esquina[1])
            for (n in 1 until 4) senda.lineTo(esquina[2 * n], esquina[2 * n + 1])
            senda.close()
            val x0 = minOf(esquina[0], esquina[2], minOf(esquina[4], esquina[6]))
            val x1 = maxOf(esquina[0], esquina[2], maxOf(esquina[4], esquina[6]))
            caja?.union(x0, y0, x1, y1)
        }
    }

    private fun raya(c: Canvas, color: Long) {
        rotulador.color = color.toInt()
        c.drawPath(senda, rotulador)
        senda.rewind()
    }

    /** Los tiradores van encima de todo. */
    fun pintaTiradores(c: Canvas) {
        val tinte = vista.context.getColor(if (vista.noche) R.color.tirador_noche else R.color.tirador)
        for (t in tiradores) {
            val d = t.dibujo ?: continue
            if (!t.vale) continue
            val (w, h) = d.intrinsicWidth to d.intrinsicHeight
            val x = (t.x - w * t.eje).toInt()
            val y = t.y.toInt()
            d.setBounds(x, y, x + w, y + h)
            t.zona.set(d.bounds)
            d.setTint(tinte)
            d.draw(c)
        }
    }

    fun cierra() {
        busca("", 0)
        suelta()
        lecturas.cierra()
    }
}
