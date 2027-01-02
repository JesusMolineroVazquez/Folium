package es.folium.lector.ui

import android.content.Context
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.ImageButton
import android.widget.LinearLayout
import es.folium.lector.Orden
import es.folium.lector.R

/** La barra de arriba: volver, cómo se llama el documento, lo que más falta hace en la tarea, el buscador y más opciones. */
class Cabecera(c: Context, private val quien: Quien, alMas: () -> Unit) : LinearLayout(c) {
    private val titulo = c.letrero(16f, gorda = true).apply { ellipsize = TextUtils.TruncateAt.MIDDLE }
    private val debajo = c.letrero(13f, R.color.suave).apply { fontFeatureSettings = "tnum" }
    private val botones = LinkedHashMap<Orden, ImageButton>()

    init {
        gravity = Gravity.CENTER_VERTICAL
        setBackgroundColor(c.getColor(R.color.fondo))
        isClickable = true
        addView(c.boton(R.drawable.i_atras, R.string.atras) { quien.atras() })
        addView(LinearLayout(c).apply {
            orientation = VERTICAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundResource(R.drawable.fila)
            setPadding(c.dp(4), 0, c.dp(4), 0)
            addView(titulo)
            addView(debajo)
            setOnClickListener { if (quien.estado(Orden.IR).puede) quien.haz(Orden.IR) }
        }, LayoutParams(0, c.dp(48), 1f))
        for (o in listOf(Orden.COMPARTIR, Orden.DESHACER, Orden.GUARDAR, Orden.BUSCAR)) {
            val h = Catalogo.de(o)
            botones[o] = c.boton(h.icono, h.corto) { quien.haz(o) }.also(::addView)
        }
        addView(c.boton(R.drawable.i_tres_puntos, R.string.mas) { alMas() })
    }

    fun margenes(l: Int, t: Int, r: Int) = setPadding(l + context.dp(4), t, r + context.dp(4), 0)

    fun titula(t: String) {
        titulo.text = t
    }

    fun di(t: String) {
        if (debajo.text.toString() == t) return
        debajo.text = t
        debajo.visibility = if (t.isEmpty()) GONE else VISIBLE
    }

    /** Leyendo se comparte; en lo demás se deshace y se guarda. Lo que no se ha guardado se puede guardar siempre. */
    fun alDia(t: Tarea) {
        val guardar = quien.estado(Orden.GUARDAR).puede
        for ((o, b) in botones) {
            b.visibility = when (o) {
                Orden.COMPARTIR -> t == Tarea.LEER && !guardar
                Orden.DESHACER -> t != Tarea.LEER
                Orden.GUARDAR -> t != Tarea.LEER || guardar
                else -> true
            }.let { if (it) VISIBLE else GONE }
            b.habilita(quien.estado(o).puede)
        }
    }

    override fun onMeasure(w: Int, h: Int) = super.onMeasure(w, MeasureSpec.makeMeasureSpec(paddingTop + context.mide(R.dimen.cabecera), MeasureSpec.EXACTLY))
}

/** Una raya fina: lo que separa las barras del documento. */
internal fun raya(c: Context) = View(c).apply { setBackgroundColor(c.getColor(R.color.raya)) }
