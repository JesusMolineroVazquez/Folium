package es.folium.lector

import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.os.Build
import android.view.HapticFeedbackConstants
import android.widget.Magnifier
import kotlin.concurrent.thread
import kotlin.math.abs
import kotlin.math.hypot

/**
 * Hacer flechas, recuadros, nubes y medidas con el dedo: arrastrando de una punta a la otra, o tocando cada una. Entre un toque y el otro
 * se puede mover y ampliar la página con dos dedos, que en un plano grande es la manera de atinar. Lo que se mide se engancha a las
 * esquinas y a las líneas del plano, y un punto ya puesto se corrige arrastrándolo.
 */
class Figuras(private val vista: VistaPdf, private val doc: Documento, private val tintas: Tintas) {
    /** Una a medio hacer. Casi siempre se lleva el último punto; los demás ya están fijos. */
    class Hecha(val util: Util, val pagina: Int, val tinta: Int, val grosor: Float, val que: Int = util.figura) {
        val puntos = ArrayList<FloatArray>()
        val todos get() = FloatArray(2 * puntos.size) { puntos[it / 2][it % 2] }

        /** El punto que se lleva, y si es de una que ya estaba puesta, de cuál. */
        var lleva = 1
        var de = -1L

        /** Un área que se hace arrastrando de una esquina a la otra. */
        var cuadro = false

        /** Al levantar el dedo ahí, queda cerrada. */
        var cierra = false

        /** Ya no le faltan puntos. */
        var lista = false

        /** Con cuántos puntos puestos vale ya. */
        private val faltan get() = if (util == Util.AREA) 3 else 2
        val porPuntos get() = util.porPuntos && de < 0
        val seAcaba get() = porPuntos && !cuadro && puntos.size > faltan

        /** Por dónde pasan sus líneas: de cada una, sus puntos seguidos. */
        fun lineas(que: Int = this.que): List<FloatArray> {
            val v = Motor.lineas(que, if (cierra) todos.copyOf(2 * puntos.size - 2) else todos, grosor)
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

    /** Lo que se mide se engancha al plano. */
    var iman = true

    /** Cómo estaba antes de poner el dedo; nulo si se ha empezado con él. */
    private var antes: List<FloatArray>? = null
    private var tocando = false

    /** Dónde se ha puesto el dedo, y si ya se ha apartado de ahí. */
    private var x0 = 0f
    private var y0 = 0f
    private var movido = false

    /** A qué se ha enganchado: 1, a una esquina; 0, a una línea, y -1, a nada. */
    private var gancho = -1
    private var ultimo: FloatArray? = null
    private val densidad = vista.resources.displayMetrics.density
    private val senda = Path()
    private val dentro = Path()
    private val cierre = Path()
    private var dice = ""

    fun empieza(util: Util, x: Float, y: Float) {
        val f = viva
        if (f == null) {
            val i = vista.paginaEn(x, y) ?: return
            val p = vista.enPuntos(i, x, y)
            if (util.porPuntos && doc.con { Motor.hayEscala(it, i, p[0], p[1]) } != true) {
                vista.alFaltarEscala?.invoke(i)
                return
            }
            // lo que dice una medida se lee bien tal como se está viendo la página
            val g = if (util.mide) Tintas.MEDIDAS[tintas.puesto(util).second] * densidad / vista.escala(i) / LETRA else tintas.grosor(util)
            val a = (if (util.mide) alIman(i, p, null) else null) ?: p
            viva = Hecha(util, i, tintas.tinta(util), g).apply {
                puntos.add(a)
                puntos.add(a)
            }
            antes = null
        } else {
            antes = f.puntos.toList()
            val n = f.puntos.size
            f.lleva = n - 1
            // uno de los ya puestos se puede corregir; el primero de un área que ya se puede cerrar, no, que es como se cierra
            if (f.porPuntos && n > 2) {
                val p = vista.dentro(f.pagina, x, y)
                val k = (0 until n - 1).minBy { lejos(f, f.puntos[it], p) }
                if (lejos(f, f.puntos[k], p) < CIERRA && !(k == 0 && f.util == Util.AREA && n > 3)) f.lleva = k
            }
        }
        x0 = x
        y0 = y
        movido = false
        tocando = true
        sigue(x, y)
    }

    /** Coge un punto de una figura que ya está puesta. */
    fun empiezaPunta(i: Int, n: Nota, puntas: FloatArray, cual: Int, x: Float, y: Float) {
        val u = when (n.clase) { Nota.AREA -> Util.AREA; Nota.RECORRIDO -> Util.RECORRIDO; Nota.DISTANCIA -> Util.DISTANCIA; else -> Util.FLECHA }
        viva = Hecha(u, i, 0x1F6FEB, 2 * densidad / vista.escala(i)).apply {
            for (k in puntas.indices step 2) puntos.add(floatArrayOf(puntas[k], puntas[k + 1]))
            lleva = cual
            de = n.id
        }
        antes = null
        x0 = x
        y0 = y
        movido = false
        tocando = true
        rehaz()
    }

    fun sigue(x: Float, y: Float) {
        val f = viva ?: return
        if (!tocando) return
        if (!movido && hypot(x - x0, y - y0) > JUNTO * densidad) {
            movido = true
            if (f.util == Util.AREA && antes == null && f.de < 0) f.cuadro = true
        }
        // mientras no se aparte, tocar uno ya puesto no lo cambia
        val puesto = f.de >= 0 || f.lleva < f.puntos.size - 1 && !f.cuadro
        if (puesto && !movido) return
        var p = vista.dentro(f.pagina, x, y)
        val a = if (f.cuadro) f.puntos[0] else f.puntos[if (f.lleva > 0) f.lleva - 1 else 1]
        f.cierra = false
        gancho = -1
        if (f.util.mide) {
            val primero = f.puntos[0]
            if (f.util == Util.AREA && !puesto && !f.cuadro && f.puntos.size > 3 && lejos(f, p, primero) < CIERRA) {
                if (ultimo !== primero) vista.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
                f.cierra = true
                p = primero
            } else {
                val q = alIman(f.pagina, p, a.takeIf { !f.cuadro })
                if (q != null) p = q
                else if (!f.cuadro) {
                    p = Motor.endereza(a[0], a[1], p[0], p[1])
                    // a la altura del primero, el lado que cierra también sale derecho
                    if (f.util == Util.AREA && !puesto && f.puntos.size > 3) for (k in 0..1) {
                        if (p[k] != a[k] && abs(p[k] - primero[k]) * vista.escala(f.pagina) < 6 * densidad) p[k] = primero[k]
                    }
                }
            }
            // se nota en el dedo al llegar a una esquina
            if (gancho == 1 && ultimo?.contentEquals(p) != true) vista.performHapticFeedback(HapticFeedbackConstants.CLOCK_TICK)
            ultimo = if (gancho == 1 || f.cierra) p else null
        }
        if (f.cuadro) {
            f.puntos.clear()
            f.puntos.addAll(listOf(a, floatArrayOf(p[0], a[1]), p, floatArrayOf(a[0], p[1])))
        } else f.puntos[f.lleva] = p
        if (movido || antes != null) lupa(f, p)
        rehaz()
    }

    /** Se ha levantado el dedo. Da la figura si con eso ya está. */
    fun acaba(): Hecha? {
        val f = viva ?: return null
        suelta()
        if (f.de >= 0) {
            viva = null
            rehaz()
            return f.takeIf { movido }
        }
        val n = f.puntos.size
        if (f.cuadro) {
            val (a, b) = f.puntos[0] to f.puntos[2]
            val k = vista.escala(f.pagina) / densidad
            if (minOf(abs(a[0] - b[0]), abs(a[1] - b[1])) * k > 2 * JUNTO) return f
            // tan estrecho no es un cuadro: se ha arrastrado el primer lado
            f.cuadro = false
            f.puntos.clear()
            f.puntos.addAll(listOf(a, b, b))
            f.lleva = 2
            marca()
            return null
        }
        if (f.lleva < n - 1) {
            // tocar otra vez el último es acabar
            val ya = !movido && f.lleva == n - 2 && f.seAcaba
            f.lleva = n - 1
            if (!ya) f.puntos[n - 1] = f.puntos[n - 2]
            if (ya) return termina()
            marca()
            return null
        }
        val (p, a) = f.puntos[n - 1] to f.puntos[n - 2]
        // un toque, y no un arrastre: lo demás lo dirá el siguiente
        if (!f.util.porPuntos) return f.takeIf { lejos(f, p, a) > JUNTO }.also { if (it == null) marca() }
        if (f.cierra) return termina()
        if (lejos(f, p, a) > JUNTO) {
            f.puntos.add(p)
            f.lleva = n
        }
        marca()
        return null
    }

    /** Da por hecha la que va punto a punto, con los que ya están puestos. Nulo si aún le faltan. */
    fun termina(): Hecha? {
        val f = viva?.takeIf { it.seAcaba } ?: return null
        f.cierra = false
        f.lista = true
        f.puntos.removeAt(f.puntos.size - 1)
        rehaz()
        return f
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
        if (a == null) viva = null else {
            f.puntos.clear()
            f.puntos.addAll(a)
            f.lleva = a.size - 1
            f.cierra = false
        }
        rehaz()
    }

    /** Quita el último punto fijo. Falso si no se está haciendo nada. */
    fun quitaPunto(): Boolean {
        val f = viva ?: return false
        if (f.puntos.size > 2) {
            f.puntos.removeAt(f.puntos.size - 1)
            f.puntos[f.puntos.size - 1] = f.puntos[f.puntos.size - 2]
            f.lleva = f.puntos.size - 1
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
        gancho = -1
        ultimo = null
        if (Build.VERSION.SDK_INT >= 28) cristal?.dismiss()
        cristal = null
    }

    /** Lo que hay entre dos puntos en la pantalla, sin escalar. */
    private fun lejos(f: Hecha, a: FloatArray, b: FloatArray) = hypot(a[0] - b[0], a[1] - b[1]) * vista.escala(f.pagina) / densidad

    // ---- el imán ----

    private var leyendo = -1

    /** La esquina o la línea del plano que hay cerca, y lo apunta en [gancho]. Nulo si no hay nada, o si la página aún se está leyendo. */
    private fun alIman(i: Int, p: FloatArray, desde: FloatArray?): FloatArray? {
        if (!iman) return null
        val q = doc.con { Motor.engancha(it, i, p[0], p[1], IMAN * densidad / vista.escala(i), desde) } ?: return null
        prepara(i)
        if (q.size < 3) return null
        gancho = q[2].toInt()
        return floatArrayOf(q[0], q[1])
    }

    /** Lee una página en otro hilo, para que el imán sepa lo que hay en ella. */
    fun prepara(i: Int) {
        if (!iman || leyendo == i || doc.con { Motor.hayIman(it, i) } != false) return
        leyendo = i
        thread(name = "imán") {
            doc.con { Motor.preparaIman(it, i) }
            vista.post { if (leyendo == i) leyendo = -1 }
        }
    }

    private fun rehaz() {
        senda.rewind()
        dentro.rewind()
        cierre.rewind()
        dice = ""
        viva?.let { f ->
            val n = f.puntos.size - if (f.cierra) 1 else 0
            val area = f.util == Util.AREA && n > 2
            // mientras no se cierre, el lado que falta va a trozos
            val abierta = area && !f.cierra && !f.cuadro && f.de < 0 && !f.lista
            for (l in f.lineas(if (abierta) Nota.OTRA else f.que)) for (k in l.indices step 2) if (k == 0) senda.moveTo(l[0], l[1]) else senda.lineTo(l[k], l[k + 1])
            if (area) {
                for (k in 0 until n) f.puntos[k].let { if (k == 0) dentro.moveTo(it[0], it[1]) else dentro.lineTo(it[0], it[1]) }
                dentro.close()
            }
            if (abierta) {
                cierre.moveTo(f.puntos[n - 1][0], f.puntos[n - 1][1])
                cierre.lineTo(f.puntos[0][0], f.puntos[0][1])
            }
            if (f.util.mide && f.util != Util.ESCALA && (tocando || n > 2 || f.de >= 0 || f.lista)) {
                // si no se está llevando ninguno, el último está repetido
                val entera = f.de >= 0 || f.cierra || !tocando
                val v = if (f.cierra || !tocando && !f.lista && f.porPuntos) f.todos.copyOf(2 * f.puntos.size - 2) else f.todos
                dice = String(doc.con { Motor.medido(it, f.pagina, f.que, v, if (f.cuadro) 2 else if (entera) 0 else 1) } ?: ByteArray(0), Charsets.UTF_8).replace("\n", " · ")
            }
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

    /** Por dónde pasa la que se está haciendo, en puntos de la página [i]; lo que encierra, y el lado que le falta para cerrarse. */
    fun senda(i: Int) = senda.takeIf { viva?.pagina == i }
    fun dentro(i: Int) = dentro.takeIf { viva?.pagina == i && !it.isEmpty }
    fun cierre(i: Int) = cierre.takeIf { viva?.pagina == i && !it.isEmpty }

    /** Un punto que se puede coger: blanco, con el borde de color. */
    fun pintaPunta(c: Canvas, x: Float, y: Float, radio: Float, color: Int) {
        pincel.style = Paint.Style.FILL
        pincel.color = color
        c.drawCircle(x, y, radio * densidad, pincel)
        pincel.color = 0xFFFFFFFF.toInt()
        c.drawCircle(x, y, (radio - 2) * densidad, pincel)
    }

    /** Los puntos ya puestos y lo que va midiendo. */
    fun pinta(c: Canvas) {
        val f = viva ?: return
        val m: Matrix = vista.aPantalla(f.pagina)
        val color = vista.context.getColor(if (vista.noche) R.color.tirador_noche else R.color.tirador)
        val suyo = if (f.cuadro) 2 else f.lleva
        for ((k, p) in f.puntos.withIndex()) {
            val este = k == suyo
            // sin el dedo puesto, el último está repetido
            if (k == f.puntos.size - 1 && !tocando && k > 0 && !f.cuadro && f.de < 0) break
            punta.set(p)
            m.mapPoints(punta)
            val (x, y) = punta[0] to punta[1]
            if (!este || !tocando) {
                pintaPunta(c, x, y, if (k == 0 && f.cierra) 11f else if (k == 0 && f.util == Util.AREA && f.puntos.size > 3) 7f else 5f, color)
                continue
            }
            if (f.cierra) continue
            pincel.color = color
            pincel.style = Paint.Style.STROKE
            pincel.strokeWidth = (if (gancho >= 0) 2.5f else 1.5f) * densidad
            val r = (if (gancho >= 0) 7 else 9) * densidad
            // el que se lleva, con una cruz fina, para que se vea qué hay justo debajo; en una esquina, un cuadro, y en una línea, un aspa
            when (gancho) {
                1 -> c.drawRect(x - r, y - r, x + r, y + r, pincel)
                0 -> {
                    c.drawLine(x - r, y - r, x + r, y + r, pincel)
                    c.drawLine(x - r, y + r, x + r, y - r, pincel)
                }
                else -> {
                    c.drawLine(x - r, y, x + r, y, pincel)
                    c.drawLine(x, y - r, x, y + r, pincel)
                }
            }
        }
        if (dice.isEmpty()) return
        punta.set(f.puntos[suyo])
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
        const val CIERRA = 26f

        /** Desde dónde tira una esquina o una línea del plano. */
        const val IMAN = 16f

        /** Lo que sube la lupa por encima del dedo. */
        const val ALTURA = 96f
    }
}
