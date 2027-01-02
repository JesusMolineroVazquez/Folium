package es.folium.lector.ui

import android.content.Context
import android.graphics.Rect
import android.graphics.Typeface
import android.text.Editable
import android.text.InputType
import android.text.SpannableString
import android.text.TextWatcher
import android.text.style.StyleSpan
import android.view.Gravity
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.TextView
import es.folium.lector.Orden
import es.folium.lector.R

/**
 * «¿Qué quieres hacer o encontrar?»: con lo que se escribe salen las herramientas y lo que haya en el documento. Al ir a uno de los sitios se
 * queda solo la barra, con flechas para pasar de uno a otro.
 */
class Buscador(c: Context, private val quien: Quien) : LinearLayout(c) {
    /** Lo que ha encontrado quien tiene el documento, o la lista de ellos. */
    interface Quien {
        /** Si esa herramienta se puede usar ahora. */
        fun vale(o: Orden): Boolean
        fun haz(o: Orden)

        /** Se ha escrito otra cosa. Lo que salga se da en [hallado]. */
        fun escrito(que: String)
        fun ve(i: Int)
        fun salta(adelante: Boolean) = Unit
        fun cerrado() = Unit
    }

    /** Un sitio donde está lo que se busca. Lo que hay en [fuerte] sale en negrita. */
    class Sitio(val dice: String, val fuerte: IntRange?, val donde: String)

    private val campo = EditText(c).apply {
        background = null
        setHint(R.string.que_buscas)
        setHintTextColor(c.getColor(R.color.suave))
        setTextColor(c.getColor(R.color.letra))
        textSize = 16f
        isSingleLine = true
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        imeOptions = EditorInfo.IME_ACTION_SEARCH or EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_FULLSCREEN
        importantForAutofill = IMPORTANT_FOR_AUTOFILL_NO
        setPadding(c.dp(4), 0, c.dp(4), 0)
    }
    private val cuenta = c.letrero(14f, R.color.suave).apply {
        fontFeatureSettings = "tnum"
        accessibilityLiveRegion = ACCESSIBILITY_LIVE_REGION_POLITE
        setPadding(c.dp(4), 0, c.dp(4), 0)
    }
    private val borra = c.boton(R.drawable.i_cerrar, R.string.borrar) { campo.setText("") }
    private val antes = c.boton(R.drawable.i_arriba, R.string.anterior) { quien.salta(false) }
    private val despues = c.boton(R.drawable.i_abajo, R.string.siguiente) { quien.salta(true) }
    private val barra = LinearLayout(c).apply {
        gravity = Gravity.CENTER_VERTICAL
        setBackgroundColor(c.getColor(R.color.fondo))
        isClickable = true
        addView(LinearLayout(c).apply {
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundResource(R.drawable.campo)
            addView(c.boton(R.drawable.i_atras, R.string.cerrar_busqueda) { cierra() })
            addView(campo, LayoutParams(0, LLENA, 1f))
            addView(cuenta)
            for (v in listOf(antes, despues, borra)) addView(v)
        }, LayoutParams(0, c.dp(48), 1f))
    }
    private val lista = ListView(c).apply {
        setBackgroundColor(c.getColor(R.color.fondo))
        divider = null
        clipToPadding = false
        setSelector(R.drawable.fila)
        isClickable = true
    }

    private var herramientas = emptyList<Herramienta>()
    private var titulo = ""
    private var sitios = emptyList<Sitio>()
    private var primero = 0
    private val renglones = Renglones()

    var abierto = false
        private set

    /** Está la lista, y no solo la barra. */
    val entero get() = abierto && lista.visibility == VISIBLE
    val que get() = campo.text.toString()

    init {
        orientation = VERTICAL
        visibility = GONE
        addView(barra, LayoutParams(LLENA, JUSTA))
        addView(raya(c), LayoutParams(LLENA, c.dp(1)))
        addView(lista, LayoutParams(LLENA, 0, 1f))
        lista.adapter = renglones
        lista.setOnItemClickListener { _, _, i, _ -> elige(i) }
        campo.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
            override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
            override fun afterTextChanged(s: Editable) {
                if (!abierto) return
                busca()
                lista.setSelection(0)
                quien.escrito(s.toString())
            }
        })
        campo.setOnEditorActionListener { _, _, e ->
            if (e == null || e.action == KeyEvent.ACTION_DOWN) intro(e?.isShiftPressed != true)
            true
        }
        campo.setOnClickListener { if (!entero) despliega(true) }
    }

    fun margenes(q: Rect, teclado: Int) {
        barra.setPadding(q.left + context.dp(8), q.top + context.dp(4), q.right + context.dp(8), context.dp(4))
        lista.setPadding(q.left + context.dp(8), context.dp(4), q.right + context.dp(8), maxOf(q.bottom, teclado) + context.dp(8))
    }

    /** Lo abre con [que] ya escrito, si se dice; si no, con lo de la última vez elegido para escribir encima. */
    fun abre(que: String? = null) {
        val nuevo = !abierto
        abierto = true
        visibility = VISIBLE
        if (que != null && que != this.que) campo.setText(que) else if (nuevo) {
            busca()
            quien.escrito(this.que)
        }
        campo.setSelection(campo.text.length)
        if (que.isNullOrEmpty()) campo.selectAll()
        despliega(true, que.isNullOrEmpty())
    }

    fun cierra() {
        if (!abierto) return
        abierto = false
        teclado(false)
        campo.clearFocus()
        visibility = GONE
        sitios = emptyList()
        quien.cerrado()
    }

    /** Lo encontrado, además de las herramientas. Con la tecla de buscar se va a [primero]. */
    fun hallado(titulo: String, v: List<Sitio>, primero: Int = 0) {
        this.titulo = titulo
        this.primero = primero
        sitios = v
        renglones.notifyDataSetChanged()
    }

    /** Por cuál se va, cuando solo está la barra. */
    fun cuenta(t: String) {
        if (cuenta.text.toString() != t) cuenta.text = t
    }

    private fun despliega(si: Boolean, conTeclado: Boolean = si) {
        lista.visibility = if (si) VISIBLE else GONE
        for (v in listOf(antes, despues, cuenta)) v.visibility = if (si) GONE else VISIBLE
        campo.isCursorVisible = si
        ponBorra()
        if (si) campo.requestFocus() else campo.clearFocus()
        teclado(conTeclado)
    }

    private fun ponBorra() {
        borra.visibility = if (entero && campo.text.isNotEmpty()) VISIBLE else GONE
    }

    private fun teclado(si: Boolean) {
        val t = context.getSystemService(InputMethodManager::class.java)
        if (si) campo.post { t.showSoftInput(campo, 0) } else t.hideSoftInputFromWindow(windowToken, 0)
    }

    private fun busca() {
        herramientas = Catalogo.busca(que, context::getString, quien::vale)
        ponBorra()
        renglones.notifyDataSetChanged()
    }

    /** La tecla de buscar: al primer sitio en que esté o, si no está en ninguno, la primera herramienta. */
    private fun intro(adelante: Boolean) {
        if (!entero) return quien.salta(adelante)
        if (primero in sitios.indices) ve(primero) else if (que.isNotBlank()) herramientas.firstOrNull()?.let { pide(it.orden) }
    }

    private fun pide(o: Orden) {
        cierra()
        quien.haz(o)
    }

    private fun ve(i: Int) {
        despliega(false)
        quien.ve(i)
    }

    // ---- la lista: un título y sus herramientas, otro título y los sitios ----

    private val deHerramientas get() = if (herramientas.isEmpty()) 0 else herramientas.size + 1
    private val conSitios get() = titulo.isNotEmpty() && (que.isNotBlank() || sitios.isNotEmpty())

    private fun elige(i: Int) {
        if (i < deHerramientas) herramientas.getOrNull(i - 1)?.let { pide(it.orden) } else if (i - deHerramientas - 1 in sitios.indices) ve(i - deHerramientas - 1)
    }

    private object Clase {
        const val TITULO = 0
        const val HERRAMIENTA = 1
        const val SITIO = 2
    }

    private inner class Renglones : BaseAdapter() {
        override fun getCount() = deHerramientas + if (conSitios) 1 + sitios.size else 0
        override fun getItem(i: Int) = i
        override fun getItemId(i: Int) = i.toLong()
        override fun getViewTypeCount() = 3
        override fun getItemViewType(i: Int) = if (i == 0 || i == deHerramientas) Clase.TITULO else if (i < deHerramientas) Clase.HERRAMIENTA else Clase.SITIO
        override fun areAllItemsEnabled() = false
        override fun isEnabled(i: Int) = getItemViewType(i) != Clase.TITULO

        override fun getView(i: Int, viejo: View?, padre: ViewGroup): View = when (getItemViewType(i)) {
            Clase.TITULO -> (viejo as? TextView ?: context.letrero(13f, R.color.suave, true).apply { setPadding(context.dp(12), context.dp(14), context.dp(12), context.dp(6)) }).apply {
                text = if (i >= deHerramientas) titulo else context.getString(if (que.isBlank()) R.string.lo_mas_usado else R.string.herramientas)
            }
            Clase.HERRAMIENTA -> (viejo as? Renglon ?: Renglon(context)).apply {
                val h = herramientas[i - 1]
                val n = context.getString(h.nombre)
                val t = h.tarea
                pon(h.icono, n, Catalogo.parte(n, que), if (t != null) context.getString(t.nombre) else if (h.sitio == es.folium.lector.ui.Sitio.Mas) context.getString(R.string.mas_corto) else "")
            }
            else -> (viejo as? Renglon ?: Renglon(context)).apply { sitios[i - deHerramientas - 1].let { pon(0, it.dice, it.fuerte, it.donde) } }
        }
    }

    private class Renglon(c: Context) : LinearLayout(c) {
        private val dibujo = ImageView(c).apply { imageTintList = c.tinte(R.color.letra) }
        private val dice = c.letrero(16f).apply {
            isSingleLine = false
            maxLines = 2
        }
        private val donde = c.letrero(13f, R.color.suave)

        init {
            gravity = Gravity.CENTER_VERTICAL
            minimumHeight = c.dp(48)
            setPadding(c.dp(12), c.dp(6), c.dp(12), c.dp(6))
            addView(dibujo, LayoutParams(c.dp(24), c.dp(24)).apply { marginEnd = c.dp(20) })
            addView(dice, LayoutParams(0, JUSTA, 1f))
            addView(donde, LayoutParams(JUSTA, JUSTA).apply { marginStart = c.dp(12) })
        }

        fun pon(icono: Int, t: String, fuerte: IntRange?, d: String) {
            dibujo.visibility = if (icono == 0) GONE else VISIBLE
            if (icono != 0) dibujo.setImageResource(icono)
            dice.text = SpannableString(t).apply { if (fuerte != null && fuerte.last < t.length) setSpan(StyleSpan(Typeface.BOLD), fuerte.first, fuerte.last + 1, 0) }
            donde.text = d
        }
    }
}
