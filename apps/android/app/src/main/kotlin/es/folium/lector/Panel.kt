package es.folium.lector

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.text.SpannableStringBuilder
import android.text.style.ForegroundColorSpan
import android.text.style.StyleSpan
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.view.animation.DecelerateInterpolator
import android.widget.AbsListView
import android.widget.BaseAdapter
import android.widget.CheckBox
import android.widget.GridView
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.ListView
import android.widget.PopupMenu
import android.widget.TextView
import java.util.Locale

/** Una página en pequeño, con su número debajo si se quiere. Lo que no está dibujado aún sale como papel en blanco. */
class Hojita(c: Context, a: android.util.AttributeSet?) : View(c, a) {
    var vista: VistaPdf? = null
    var pagina = 0
    var conNumero = false
    var marcada = false

    /** La que se está leyendo. */
    var actual = false
    private val densidad = resources.displayMetrics.density
    private val pincel = Paint(Paint.FILTER_BITMAP_FLAG or Paint.ANTI_ALIAS_FLAG)
    private val letra = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        textSize = 13 * resources.displayMetrics.scaledDensity
        typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    }
    private val caja = RectF()
    private val cinta = Path()

    /** El hueco para la página. */
    private val w get() = (width - 2 * (if (conNumero) 8 * densidad else 1f)).toInt().coerceAtLeast(1)
    private val h get() = (height - if (conNumero) PIE * densidad else 2f).toInt().coerceAtLeast(1)
    val hueco get() = w to h

    override fun onMeasure(mw: Int, mh: Int) {
        if (!conNumero) return super.onMeasure(mw, mh)
        val w = MeasureSpec.getSize(mw)
        setMeasuredDimension(w, ((w - 16 * densidad) * 1.36f + PIE * densidad).toInt())
    }

    override fun onDraw(c: Canvas) {
        val v = vista ?: return
        val (m, b) = v.mini(pagina, w, h)
        val x = (width - m.ancho) / 2f
        val y = if (conNumero) 8 * densidad + (h - 8 * densidad - m.alto).coerceAtLeast(0f) / 2 else (height - m.alto) / 2f
        val acento = context.getColor(if (v.noche) R.color.tirador_noche else R.color.primario)
        caja.set(x, y, x + m.ancho, y + m.alto)
        val g = if (actual && conNumero) 3 * densidad else densidad
        caja.inset(-g, -g)
        pincel.color = if (actual && conNumero) acento else if (v.noche) 0xFF3A3F42.toInt() else 0x33000000
        c.drawRoundRect(caja, g, g, pincel)
        caja.inset(g, g)
        pincel.color = if (v.noche) 0xFF141414.toInt() else 0xFFFFFFFF.toInt()
        c.drawRect(caja, pincel)
        if (b != null) c.drawBitmap(b, null, caja, pincel)
        if (marcada && conNumero) {
            val (a, l) = 9 * densidad to 16 * densidad
            val x0 = caja.right - 6 * densidad - a
            cinta.rewind()
            cinta.moveTo(x0, y)
            cinta.lineTo(x0 + a, y)
            cinta.lineTo(x0 + a, y + l)
            cinta.lineTo(x0 + a / 2, y + l - a * 0.4f)
            cinta.lineTo(x0, y + l)
            cinta.close()
            pincel.color = 0xFFC8322B.toInt()
            c.drawPath(cinta, pincel)
        }
        if (conNumero) {
            letra.color = if (actual) acento else context.getColor(if (v.noche) R.color.sobre_noche else R.color.sobre)
            c.drawText(String.format(Locale.getDefault(), "%d", pagina + 1), width / 2f, height - 8 * densidad, letra)
        }
    }

    private companion object {
        const val PIE = 30f
    }
}

/**
 * Lo que se abre encima del documento para ir de un sitio a otro: el índice, las páginas en pequeño, los marcadores, lo que hay puesto en las
 * páginas y lo que se ha encontrado al buscar. También las capas.
 */
class Panel(
    private val panel: View, private val vista: VistaPdf, alElegir: (Destino) -> Unit, private val alIr: (Int) -> Unit,
    private val alNombrar: (Marcador) -> Unit, private val alQuitar: (Marcador) -> Unit,
    /** Para las listas que se rellenan según se miran. */
    private val quien: Quien,
) {
    /** Lo que el panel le pide a quien lo tiene. */
    interface Quien {
        /** Que lea lo puesto en las páginas, y se lo dé a [Panel.notas]. */
        fun pideNotas()
        fun ve(p: Puesta)
        fun hallazgos(): List<Hallazgo>
        fun ve(h: Hallazgo)
        fun pon(c: Capa, si: Boolean)
    }

    private val renglones = panel.findViewById<ListView>(R.id.renglones)
    private val paginas = panel.findViewById<GridView>(R.id.paginas)
    private val lista = panel.findViewById<ListView>(R.id.marcadores)
    private val vacio = panel.findViewById<TextView>(R.id.sin_marcadores)
    private val otras = panel.findViewById<ListView>(R.id.apuntadas)
    private val pestanas = listOf(R.id.pestana_indice, R.id.pestana_paginas, R.id.pestana_marcadores, R.id.pestana_notas, R.id.pestana_capas, R.id.pestana_resultados)
        .map { panel.findViewById<ImageButton>(it) }
    private val indice = PanelIndice(renglones, alElegir)
    private val densidad = panel.resources.displayMetrics.density
    private var marcas = emptyList<Marcador>()
    private var noche = false
    private var actual = 0

    private var puestas = emptyList<Puesta>()
    private var leidas = false
    private var capas = emptyList<Capa>()
    private var hallazgos = emptyList<Hallazgo>()

    /** Cuál se enseña. Sin índice, se empieza por las páginas. */
    private var hoja = INDICE
    private var elegida = false
    private var donde = 0 to 0f

    var abierto = false
        private set
    val hayIndice get() = indice.hay

    init {
        paginas.adapter = Paginas()
        lista.adapter = Marcas()
        paginas.setOnItemClickListener { _, _, i, _ -> alIr(i) }
        lista.setOnItemClickListener { _, _, i, _ -> alIr(marcas[i].pagina) }
        val alDesplazar = object : AbsListView.OnScrollListener {
            override fun onScrollStateChanged(v: AbsListView, s: Int) = Unit
            override fun onScroll(v: AbsListView, a: Int, n: Int, t: Int) = pide()
        }
        otras.adapter = Otras()
        otras.setOnItemClickListener { _, _, i, _ ->
            when (hoja) {
                NOTAS -> puestas.getOrNull(i)?.let(quien::ve)
                RESULTADOS -> hallazgos.getOrNull(i)?.let(quien::ve)
                CAPAS -> capas.getOrNull(i)?.let { if (it.id != 0 && !it.fija) quien.pon(it, !it.puesta) }
            }
        }
        paginas.setOnScrollListener(alDesplazar)
        lista.setOnScrollListener(alDesplazar)
        vista.alHaberMini = { if (abierto) for (v in listOf(paginas, lista)) if (v.visibility == View.VISIBLE) v.invalidateViews() }
        pestanas.forEachIndexed { i, v ->
            v.setOnClickListener {
                elegida = true
                ensena(i)
            }
        }
    }

    /** Un documento nuevo, o el índice que ya se ha leído. */
    fun pon(v: List<Entrada>) {
        indice.pon(v)
        if (v.isEmpty()) elegida = false
        pestanas[INDICE].visibility = if (v.isEmpty()) View.GONE else View.VISIBLE
        if (abierto && !elegida && hayIndice) ensena(INDICE)
        (paginas.adapter as BaseAdapter).notifyDataSetChanged()
    }

    fun marcadores(v: List<Marcador>) {
        marcas = v
        (lista.adapter as BaseAdapter).notifyDataSetChanged()
        (paginas.adapter as BaseAdapter).notifyDataSetChanged()
        if (abierto) ensena(hoja, false)
    }

    /** Un documento nuevo: lo del otro ya no vale. */
    fun olvida() {
        puestas = emptyList()
        leidas = false
        hallazgos = emptyList()
        if (hoja >= NOTAS) elegida = false
        capas(emptyList())
    }

    fun capas(v: List<Capa>) {
        capas = v
        pestanas[CAPAS].visibility = if (v.isEmpty()) View.GONE else View.VISIBLE
        if (abierto && hoja == CAPAS) refresca()
    }

    /** Lo que hay puesto en las páginas, entero o hasta donde se ha leído. */
    fun notas(v: List<Puesta>, todas: Boolean) {
        puestas = v
        leidas = todas
        if (abierto && hoja == NOTAS) refresca()
    }

    /** Hay más resultados, o ninguno porque ya no se busca. */
    fun resultados(hay: Boolean) {
        pestanas[RESULTADOS].visibility = if (hay) View.VISIBLE else View.GONE
        if (!hay && hoja == RESULTADOS) elegida = false
        if (!abierto || hoja != RESULTADOS) return
        hallazgos = quien.hallazgos()
        refresca()
    }

    /** El documento ha cambiado. */
    fun cambiado() {
        if (abierto && hoja == NOTAS) quien.pideNotas()
    }

    private val cuantas get() = when (hoja) { MARCADORES -> marcas.size; NOTAS -> puestas.size; CAPAS -> capas.size; RESULTADOS -> hallazgos.size; else -> 1 }

    /** Pone lo que toca en la lista, o dice que no hay nada. */
    private fun refresca() {
        (otras.adapter as BaseAdapter).notifyDataSetChanged()
        lista.visibility = if (hoja == MARCADORES && cuantas > 0) View.VISIBLE else View.GONE
        otras.visibility = if (hoja >= NOTAS && cuantas > 0) View.VISIBLE else View.GONE
        vacio.visibility = if (cuantas == 0) View.VISIBLE else View.GONE
        if (cuantas == 0) vacio.setText(if (hoja == MARCADORES) R.string.sin_marcadores else if (hoja == NOTAS && leidas) R.string.sin_notas else if (hoja == NOTAS) R.string.mirando else R.string.no_hay)
    }

    /** Se abre por donde va la lectura: la página y lo que queda por encima. */
    fun abre(pagina: Int, y: Float, cual: Int? = null) {
        donde = pagina to y
        actual = vista.pagina
        if (cual != null) {
            hoja = cual
            elegida = true
        }
        if (!elegida) hoja = INDICE
        if (hoja == INDICE && !hayIndice || pestanas[hoja].visibility == View.GONE) hoja = PAGINAS
        abierto = true
        panel.visibility = View.VISIBLE
        ensena(hoja)
        panel.alpha = 0f
        panel.translationX = -24 * densidad
        panel.animate().alpha(1f).translationX(0f).setDuration(180).setInterpolator(DecelerateInterpolator()).withEndAction(null)
    }

    fun cierra() {
        if (!abierto) return
        abierto = false
        vista.pideMinis(emptyList(), 1, 1)
        panel.animate().alpha(0f).translationX(-24 * densidad).setDuration(130).withEndAction { panel.visibility = View.GONE }
    }

    private fun ensena(i: Int, deNuevo: Boolean = true) {
        hoja = i
        renglones.visibility = if (i == INDICE) View.VISIBLE else View.GONE
        paginas.visibility = if (i == PAGINAS) View.VISIBLE else View.GONE
        if (i == RESULTADOS) hallazgos = quien.hallazgos()
        if (i == NOTAS && deNuevo) quien.pideNotas()
        refresca()
        panel.findViewById<TextView>(R.id.titulo_panel).text = pestanas[i].contentDescription
        pestanas.forEachIndexed { k, v ->
            v.isSelected = k == i
            tine(v)
        }
        if (deNuevo) when (i) {
            INDICE -> indice.muestra(donde.first, donde.second)
            PAGINAS -> {
                (paginas.adapter as BaseAdapter).notifyDataSetChanged()
                // con alguna de antes a la vista
                paginas.post { paginas.setSelection((actual - paginas.numColumns.coerceAtLeast(1)).coerceAtLeast(0)) }
            }
            // por donde va la lectura
            NOTAS -> otras.setSelection(puestas.indexOfFirst { it.pagina >= donde.first }.coerceAtLeast(0))
            RESULTADOS -> otras.setSelection(hallazgos.indexOfFirst { it.pagina >= donde.first }.coerceAtLeast(0))
            CAPAS -> otras.setSelection(0)
        }
        listOf(renglones, paginas, lista, otras)[i.coerceAtMost(NOTAS)].requestFocus()
        panel.post { pide() }
    }

    /** Las que se ven y unas pocas más, que se vayan dibujando. */
    private fun pide() {
        if (!abierto || hoja != PAGINAS && hoja != MARCADORES) return
        val v: AbsListView = if (hoja == PAGINAS) paginas else lista
        val una = (v.getChildAt(0) as? Hojita ?: v.getChildAt(0)?.findViewById(R.id.hojita)) ?: return
        if (una.width == 0) return
        val (a, b) = v.firstVisiblePosition to v.lastVisiblePosition
        val n = b - a + 1
        val cuales = ((a..b) + (b + 1..b + n) + (a - n / 2 until a)).filter { it in 0 until v.count }
        val (w, h) = una.hueco
        vista.pideMinis(if (hoja == PAGINAS) cuales else cuales.map { marcas[it].pagina }, w, h)
    }

    private fun tine(v: ImageButton) {
        val c = panel.context
        val si = v.isSelected
        v.setBackgroundResource(if (si) R.drawable.segmento else R.drawable.toque)
        v.backgroundTintList = if (si) ColorStateList.valueOf(c.getColor(if (noche) R.color.pildora_noche else R.color.superficie_alta)) else null
        v.imageTintList = ColorStateList.valueOf(c.getColor(if (noche) (if (si) R.color.tirador_noche else R.color.sobre_noche) else if (si) R.color.primario else R.color.sobre_suave))
    }

    fun viste(si: Boolean) {
        noche = si
        val c = panel.context
        val sobre = c.getColor(if (si) R.color.sobre_noche else R.color.sobre)
        panel.setBackgroundColor(c.getColor(if (si) R.color.indice_noche else R.color.fondo))
        pestanas.forEach(::tine)
        vacio.setTextColor(if (si) sobre else c.getColor(R.color.sobre_suave))
        panel.findViewById<TextView>(R.id.titulo_panel).setTextColor(sobre)
        panel.findViewById<ImageButton>(R.id.cerrar_indice).imageTintList = ColorStateList.valueOf(sobre)
        indice.viste(si)
        for (v in listOf(paginas, lista, otras)) (v.adapter as BaseAdapter).notifyDataSetChanged()
    }

    private inner class Paginas : BaseAdapter() {
        override fun getCount() = vista.paginas
        override fun getItem(i: Int) = i
        override fun getItemId(i: Int) = i.toLong()
        override fun getView(i: Int, viejo: View?, padre: ViewGroup) = (viejo as? Hojita ?: Hojita(panel.context, null)).apply {
            vista = this@Panel.vista
            pagina = i
            conNumero = true
            marcada = marcas.any { it.pagina == i }
            actual = i in this@Panel.vista.juntas
            contentDescription = resources.getString(R.string.pagina_n, i + 1)
            invalidate()
        }
    }

    private inner class Marcas : BaseAdapter() {
        override fun getCount() = marcas.size
        override fun getItem(i: Int) = marcas[i]
        override fun getItemId(i: Int) = marcas[i].pagina.toLong()
        override fun getView(i: Int, viejo: View?, padre: ViewGroup): View {
            val c = panel.context
            val f = viejo ?: LayoutInflater.from(c).inflate(R.layout.marcador, padre, false)
            val m = marcas[i]
            val n = c.getString(R.string.pagina_n, m.pagina + 1)
            val color = c.getColor(if (noche) R.color.sobre_noche else R.color.sobre)
            f.findViewById<Hojita>(R.id.hojita).apply {
                vista = this@Panel.vista
                pagina = m.pagina
                invalidate()
            }
            f.findViewById<TextView>(R.id.titulo).apply {
                text = m.nombre.ifBlank { n }
                setTextColor(color)
            }
            f.findViewById<TextView>(R.id.en_pagina).apply {
                text = n
                visibility = if (m.nombre.isBlank()) View.GONE else View.VISIBLE
                setTextColor(if (noche) color and 0xFFFFFF or (0xA0 shl 24) else c.getColor(R.color.sobre_suave))
            }
            f.findViewById<ImageButton>(R.id.mas).apply {
                imageTintList = ColorStateList.valueOf(color)
                setOnClickListener {
                    PopupMenu(Temas.de(c, noche), it).apply {
                        menu.add(0, 1, 0, R.string.cambiar_nombre)
                        menu.add(0, 2, 0, R.string.quitar)
                        setOnMenuItemClickListener { q ->
                            if (q.itemId == 1) alNombrar(m) else alQuitar(m)
                            true
                        }
                    }.show()
                }
            }
            return f
        }
    }

    /** Lo puesto en las páginas, las capas y lo encontrado: un renglón es casi lo mismo en las tres. */
    private inner class Otras : BaseAdapter() {
        override fun getCount() = if (hoja >= NOTAS) cuantas else 0
        override fun getItem(i: Int) = i
        override fun getItemId(i: Int) = i.toLong()
        override fun isEnabled(i: Int) = hoja != CAPAS || capas[i].run { id != 0 && !fija }

        override fun getView(i: Int, viejo: View?, padre: ViewGroup): View {
            val c = panel.context
            val f = viejo ?: LayoutInflater.from(c).inflate(R.layout.apunte, padre, false)
            val sobre = c.getColor(if (noche) R.color.sobre_noche else R.color.sobre)
            val suave = if (noche) sobre and 0xFFFFFF or (0xA0 shl 24) else c.getColor(R.color.sobre_suave)
            val acento = c.getColor(if (noche) R.color.tirador_noche else R.color.primario)
            val (titulo, sub) = f.findViewById<TextView>(R.id.titulo) to f.findViewById<TextView>(R.id.en_pagina)
            val (icono, casilla) = f.findViewById<ImageView>(R.id.que) to f.findViewById<CheckBox>(R.id.casilla)
            titulo.setTextColor(sobre)
            titulo.alpha = 1f
            sub.setTextColor(suave)
            sub.visibility = if (hoja == CAPAS) View.GONE else View.VISIBLE
            icono.visibility = if (hoja == NOTAS) View.VISIBLE else View.GONE
            casilla.visibility = View.GONE
            var nivel = 0
            when (hoja) {
                NOTAS -> puestas[i].let { p ->
                    val clase = c.getString(CLASES[p.clase.coerceIn(0, Nota.OTRA)].first)
                    titulo.text = p.texto.ifBlank { clase }
                    sub.text = listOf(c.getString(R.string.pagina_n, p.pagina + 1), p.autor).filter { it.isNotBlank() }.joinToString(" · ")
                    icono.contentDescription = clase
                    icono.setImageResource(CLASES[p.clase.coerceIn(0, Nota.OTRA)].second)
                    // sobre su color, el dibujo en blanco o en negro, lo que se vea mejor
                    val k = if (p.color < 0) 0x808080 else p.color
                    val claro = (k shr 16 and 255) * 0.3 + (k shr 8 and 255) * 0.59 + (k and 255) * 0.11 > 150
                    icono.backgroundTintList = ColorStateList.valueOf(0xFF000000.toInt() or k)
                    icono.imageTintList = ColorStateList.valueOf(if (claro) 0xFF202020.toInt() else 0xFFFFFFFF.toInt())
                }
                RESULTADOS -> hallazgos[i].let { h ->
                    titulo.text = SpannableStringBuilder(h.antes).append(h.dice).append(h.luego).apply {
                        val (a, b) = h.antes.length to h.antes.length + h.dice.length
                        setSpan(StyleSpan(Typeface.BOLD), a, b, 0)
                        setSpan(ForegroundColorSpan(acento), a, b, 0)
                    }
                    sub.text = c.getString(R.string.pagina_n, h.pagina + 1)
                }
                CAPAS -> capas[i].let { q ->
                    titulo.text = q.nombre.ifBlank { "—" }
                    nivel = q.nivel
                    if (q.fija) titulo.alpha = 0.6f
                    if (q.id != 0) casilla.apply {
                        visibility = View.VISIBLE
                        isChecked = q.puesta
                        isEnabled = !q.fija
                        buttonTintList = ColorStateList.valueOf(if (q.puesta) acento else suave)
                    }
                }
            }
            f.setPaddingRelative(((16 + 20 * nivel.coerceAtMost(8)) * densidad).toInt(), f.paddingTop, f.paddingEnd, f.paddingBottom)
            return f
        }
    }

    companion object {
        const val INDICE = 0
        const val PAGINAS = 1
        const val MARCADORES = 2
        const val NOTAS = 3
        const val CAPAS = 4
        const val RESULTADOS = 5

        /** Cómo se llama y cómo se dibuja cada clase de [Nota]. */
        private val CLASES = listOf(
            R.string.resaltado to R.drawable.rotulador, R.string.subrayado to R.drawable.subraya, R.string.tachado to R.drawable.tacha,
            R.string.nota to R.drawable.nota, R.string.dibujo to R.drawable.lapiz, R.string.firma_mano to R.drawable.firma,
            R.string.texto to R.drawable.texto, R.string.flecha to R.drawable.flecha, R.string.recuadro to R.drawable.recuadro,
            R.string.nube to R.drawable.nube, R.string.distancia to R.drawable.regla, R.string.area to R.drawable.area,
            R.string.otra_nota to R.drawable.comentarios,
        )
    }
}
