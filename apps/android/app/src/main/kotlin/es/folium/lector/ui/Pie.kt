package es.folium.lector.ui

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.View
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView
import es.folium.lector.R

/** Algo que se puede hacer con lo que está a medias. */
class Accion(val nombre: Int, val vale: Boolean, val fuerte: Boolean, val haz: () -> Unit) {
    override fun equals(other: Any?) = other is Accion && nombre == other.nombre && vale == other.vale && fuerte == other.fuerte
    override fun hashCode() = nombre
}

/** Lo que se dice o se elige de la herramienta que se tiene en la mano: qué hay que hacer, y de qué color y cómo de grueso sale. */
class Opciones(val pista: String?, val colores: IntArray? = null, val color: Int = 0, val gruesos: Boolean = false, val grueso: Int = 0, val acciones: List<Accion> = emptyList()) {
    override fun equals(other: Any?) = other is Opciones && pista == other.pista && acciones == other.acciones && colores.contentEquals(other.colores) && color == other.color &&
        gruesos == other.gruesos && grueso == other.grueso
    override fun hashCode() = 31 * color + grueso
}

/** Lo de abajo: las tareas y, encima, las herramientas de la que está puesta con sus opciones. */
class Pie(c: Context, private val quien: Quien, private val tareas: Boolean) : LinearLayout(c) {
    /** Con poco alto, como un teléfono tumbado, todo va en la misma fila. */
    private val juntas = resources.configuration.screenHeightDp < 480
    private val opciones = LinearLayout(c).apply {
        orientation = VERTICAL
        setPadding(c.dp(16), c.dp(6), c.dp(16), c.dp(2))
        visibility = GONE
    }
    private val tira = HorizontalScrollView(c).apply {
        isHorizontalScrollBarEnabled = false
        isHorizontalFadingEdgeEnabled = true
        setFadingEdgeLength(c.dp(24))
        isFillViewport = true
        overScrollMode = OVER_SCROLL_NEVER
    }
    private val fichas = LinkedHashMap<Herramienta, Ficha>()
    private val pestanas = LinkedHashMap<Tarea, Ficha>()
    private var tarea: Tarea? = null
    private var puestas: Opciones? = null

    init {
        orientation = VERTICAL
        isClickable = true
        setBackgroundColor(c.getColor(R.color.fondo))
        addView(raya(c), LayoutParams(LLENA, c.dp(1)))
        addView(opciones, LayoutParams(LLENA, JUSTA))
        val fila = LinearLayout(c).apply { gravity = Gravity.CENTER }
        if (tareas) for (t in Tarea.entries) {
            val f = Ficha(c, t.icono, t.nombre, true).apply { setOnClickListener { quien.cambia(t) } }
            if (juntas) f.sinLetra()
            pestanas[t] = f
            fila.addView(f, if (juntas) LayoutParams(c.dp(56), LLENA) else LayoutParams(0, LLENA, 1f))
        }
        if (juntas) {
            val todo = LinearLayout(c)
            if (tareas) {
                todo.addView(fila, LayoutParams(JUSTA, LLENA))
                todo.addView(raya(c), LayoutParams(c.dp(1), LLENA))
            }
            todo.addView(tira, LayoutParams(0, LLENA, 1f))
            addView(todo, LayoutParams(LLENA, c.mide(R.dimen.juntas)))
        } else {
            addView(tira, LayoutParams(LLENA, c.mide(R.dimen.herramientas)))
            if (tareas) {
                addView(raya(c), LayoutParams(LLENA, c.dp(1)))
                addView(Centrada(c, fila), LayoutParams(LLENA, c.mide(R.dimen.tareas)))
            }
        }
    }

    fun margenes(l: Int, r: Int, b: Int) = setPadding(l, 0, r, b)

    /** Pone las herramientas de la tarea, y cada una como está. */
    fun alDia(t: Tarea, o: Opciones?) {
        if (tarea != t) {
            tarea = t
            fichas.clear()
            tira.removeAllViews()
            val fila = LinearLayout(context).apply {
                gravity = Gravity.CENTER
                setPadding(context.dp(6), context.dp(4), context.dp(6), context.dp(4))
            }
            for (h in Catalogo.herramientas(t)) {
                val f = Ficha(context, h.icono, h.corto, false).apply {
                    nombra(context.getString(h.nombre))
                    minimumWidth = context.dp(68)
                    setPadding(context.dp(6), 0, context.dp(6), 0)
                    setOnClickListener { quien.haz(h.orden) }
                }
                fichas[h] = f
                // dos puestas que están juntas no se tocan
                fila.addView(f, LayoutParams(JUSTA, LLENA, 1f).apply { setMargins(context.dp(2), 0, context.dp(2), 0) })
            }
            tira.addView(Centrada(context, fila))
            tira.scrollTo(0, 0)
        }
        for ((h, f) in fichas) {
            val antes = f.isSelected
            val e = quien.estado(h.orden)
            f.viste(e)
            if (e.enMano && !antes) tira.post { asoma(f) }
        }
        for ((k, f) in pestanas) f.viste(Estado(puesta = k == t))
        ponOpciones(o)
    }

    /** Corre la tira para que se vea entera, y algo de la de al lado. */
    private fun asoma(f: View) {
        val (a, b) = f.left - context.dp(40) to f.right + context.dp(40)
        if (a < tira.scrollX) tira.smoothScrollTo(a, 0) else if (b > tira.scrollX + tira.width) tira.smoothScrollTo(b - tira.width, 0)
    }

    private fun ponOpciones(o: Opciones?) {
        if (o == puestas) return
        puestas = o
        opciones.removeAllViews()
        opciones.visibility = if (o == null) GONE else VISIBLE
        if (o == null) return
        if (o.pista != null) opciones.addView(context.letrero(13f, R.color.suave).apply {
            text = o.pista
            isSingleLine = false
            maxLines = 2
            minHeight = context.dp(22)
            accessibilityLiveRegion = ACCESSIBILITY_LIVE_REGION_POLITE
        })
        if (o.acciones.isNotEmpty()) opciones.addView(LinearLayout(context).apply {
            o.acciones.forEachIndexed { i, x ->
                addView(Pulsador(context, x), LayoutParams(0, context.dp(44), 1f).apply { if (i > 0) marginStart = context.dp(8) })
            }
        })
        val v = o.colores ?: return
        opciones.addView(LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            // en un teléfono estrecho, algo más juntos: que quepan todos
            val cuantos = v.size + if (o.gruesos) 3 else 0
            val lado = LayoutParams(context.dp(minOf(44, (resources.configuration.screenWidthDp - 32) / cuantos)), context.dp(44))
            v.forEachIndexed { i, color ->
                addView(Muestra(context, 0xFF000000.toInt() or color, 13f, i == o.color, true).apply {
                    contentDescription = context.getString(R.string.color_n, i + 1)
                    setOnClickListener { quien.tinta(i, null) }
                }, lado)
            }
            addView(View(context), LayoutParams(0, 1, 1f))
            if (o.gruesos) for (i in 0..2) addView(Muestra(context, context.getColor(R.color.letra), 1.2f + 1.3f * i, i == o.grueso, false).apply {
                contentDescription = context.getString(intArrayOf(R.string.fino, R.string.medio, R.string.grueso)[i])
                setOnClickListener { quien.tinta(null, i) }
            }, lado)
        })
    }
}

/** Un botón con letras. */
private class Pulsador(c: Context, x: Accion) : TextView(c) {
    init {
        setText(x.nombre)
        textSize = 15f
        typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        gravity = Gravity.CENTER
        isSingleLine = true
        isEnabled = x.vale
        alpha = if (x.vale) 1f else 0.45f
        setTextColor(c.getColor(if (x.fuerte && x.vale) R.color.sobre_acento else R.color.letra))
        background = GradientDrawable().apply {
            cornerRadius = c.dp(22).toFloat()
            setColor(c.getColor(if (x.fuerte && x.vale) R.color.acento else R.color.hueco))
        }
        setOnClickListener { x.haz() }
    }
}

/** Un color, que es un punto con un aro si es el puesto, o un grueso, que es una raya con su fondo. */
private class Muestra(c: Context, private val color: Int, private val radio: Float, private val puesta: Boolean, private val punto: Boolean) : View(c) {
    private val pincel = Paint(Paint.ANTI_ALIAS_FLAG).apply { strokeCap = Paint.Cap.ROUND }
    private val borde = c.getColor(R.color.raya)
    private val aro = c.getColor(R.color.letra)

    init {
        isSelected = puesta
        isClickable = true
        isFocusable = true
        setBackgroundResource(if (puesta && !punto) R.drawable.elegido else R.drawable.toque)
    }

    override fun onDraw(c: Canvas) {
        val d = resources.displayMetrics.density
        val (x, y) = width / 2f to height / 2f
        pincel.color = color
        if (punto) {
            pincel.style = Paint.Style.FILL
            c.drawCircle(x, y, radio * d, pincel)
            pincel.style = Paint.Style.STROKE
            pincel.strokeWidth = (if (puesta) 2f else 1f) * d
            pincel.color = if (puesta) aro else borde
            c.drawCircle(x, y, (if (puesta) radio + 4 else radio) * d, pincel)
        } else {
            pincel.strokeWidth = 2 * radio * d
            c.drawLine(x - 8 * d, y, x + 8 * d, y, pincel)
        }
    }
}

/** Una fila que llena el ancho hasta donde es cómodo; si sobra, se queda en medio. */
private class Centrada(c: Context, private val fila: View) : LinearLayout(c) {
    init {
        gravity = Gravity.CENTER_HORIZONTAL
        addView(fila, LayoutParams(LLENA, LLENA))
    }

    override fun onMeasure(w: Int, h: Int) {
        val tope = context.mide(R.dimen.cajon)
        val sobra = if (MeasureSpec.getMode(w) == MeasureSpec.EXACTLY) MeasureSpec.getSize(w) - tope else 0
        fila.measure(MeasureSpec.makeMeasureSpec(0, MeasureSpec.UNSPECIFIED), h)
        val justo = maxOf(tope, fila.measuredWidth)
        fila.layoutParams.width = if (sobra > 0 && MeasureSpec.getSize(w) > justo) justo else LLENA
        super.onMeasure(w, h)
    }
}
