package es.folium.lector.ui

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.AbsListView
import android.widget.BaseAdapter
import android.widget.GridView
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.ListView
import android.widget.PopupMenu
import android.widget.Switch
import android.widget.TextView
import es.folium.lector.Capa
import es.folium.lector.Destino
import es.folium.lector.Entrada
import es.folium.lector.Marcador
import es.folium.lector.Nota
import es.folium.lector.Puesta
import es.folium.lector.R
import es.folium.lector.VistaPdf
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
        val acento = context.getColor(R.color.acento_letra)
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
            letra.color = if (actual) acento else context.getColor(R.color.suave)
            c.drawText(String.format(Locale.getDefault(), "%d", pagina + 1), width / 2f, height - 8 * densidad, letra)
        }
    }

    private companion object {
        const val PIE = 30f
    }
}

/**
 * Lo que se abre encima del documento para ir de un sitio a otro: el índice, las páginas en pequeño, las marcas y lo que hay puesto en las
 * páginas. También las capas y las medidas, que van solas.
 */
class Panel(private val c: Context, private val vista: VistaPdf, private val quien: Quien) {
    /** Lo que el panel le pide a quien lo tiene. */
    interface Quien {
        fun ve(d: Destino)
        fun vaA(pagina: Int)
        fun nombra(m: Marcador)
        fun quita(m: Marcador)

        /** Que lea lo puesto en las páginas, y se lo dé a [Panel.notas]. */
        fun pideNotas()
        fun ve(p: Puesta)
        fun pon(c: Capa, si: Boolean)
    }

    val raiz: View = LayoutInflater.from(c).inflate(R.layout.panel, null)
    private val renglones = raiz.findViewById<ListView>(R.id.renglones)
    private val paginas = raiz.findViewById<GridView>(R.id.paginas)
    private val lista = raiz.findViewById<ListView>(R.id.marcadores)
    private val vacio = raiz.findViewById<TextView>(R.id.sin_nada)
    private val otras = raiz.findViewById<ListView>(R.id.apuntadas)
    private val pestanas = listOf(R.id.pestana_indice, R.id.pestana_paginas, R.id.pestana_marcadores, R.id.pestana_notas).map { raiz.findViewById<View>(it) }
    private val indice = PanelIndice(renglones, quien::ve)
    private val densidad = c.resources.displayMetrics.density
    private var marcas = emptyList<Marcador>()
    private var actual = 0

    private var todas = emptyList<Puesta>()
    private val puestas get() = if (hoja == MEDIDAS) todas.filter { it.clase in Nota.DISTANCIA..Nota.RECORRIDO } else todas

    /** Lo que suman las medidas, si hay más de una: lo que dice, y de qué es. Va encima de ellas. */
    private var totales = emptyList<Pair<String, String>>()
    private val suman get() = if (hoja == MEDIDAS) totales else emptyList()
    private var leidas = false
    private var capas = emptyList<Capa>()

    /** Cuál se enseña. Sin índice, se empieza por las páginas. */
    var hoja = INDICE
        private set
    private var elegida = false
    private var donde = 0 to 0f

    var abierto = false
        private set

    /** Cómo se llama el documento, que es lo que se dice arriba. */
    var nombre = ""
    val titulo get() = if (hoja == CAPAS) c.getString(R.string.o_capas) else if (hoja == MEDIDAS) c.getString(R.string.medidas) else nombre

    init {
        paginas.adapter = Paginas()
        lista.adapter = Marcas()
        paginas.setOnItemClickListener { _, _, i, _ -> quien.vaA(i) }
        lista.setOnItemClickListener { _, _, i, _ -> quien.vaA(marcas[i].pagina) }
        val alDesplazar = object : AbsListView.OnScrollListener {
            override fun onScrollStateChanged(v: AbsListView, s: Int) = Unit
            override fun onScroll(v: AbsListView, a: Int, n: Int, t: Int) = pide()
        }
        otras.adapter = Otras()
        otras.setOnItemClickListener { _, _, i, _ ->
            if (hoja == CAPAS) capas.getOrNull(i)?.let { if (it.id != 0 && !it.fija) quien.pon(it, !it.puesta) }
            else puestas.getOrNull(i - suman.size)?.let(quien::ve)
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
        if (abierto && !elegida && indice.hay) ensena(INDICE)
        (paginas.adapter as BaseAdapter).notifyDataSetChanged()
    }

    fun marcadores(v: List<Marcador>) {
        marcas = v
        (lista.adapter as BaseAdapter).notifyDataSetChanged()
        (paginas.adapter as BaseAdapter).notifyDataSetChanged()
        if (abierto) ensena(hoja, false)
    }

    fun capas(v: List<Capa>) {
        capas = v
        if (abierto && hoja == CAPAS) refresca()
    }

    /** Lo que hay puesto en las páginas, entero o hasta donde se ha leído. */
    fun notas(v: List<Puesta>, suman: List<String>, todas: Boolean) {
        this.todas = v
        val (areas, largos) = v.filter { it.clase in Nota.DISTANCIA..Nota.RECORRIDO }.partition { it.clase == Nota.AREA }
        totales = listOf(largos.size to R.string.total_largo, areas.size to R.string.total_area).mapIndexedNotNull { i, (n, t) ->
            suman.getOrNull(i)?.takeIf { n > 1 && it.isNotEmpty() }?.let { it to c.getString(t, n) }
        }
        leidas = todas
        if (abierto && conNotas) refresca()
    }

    /** El documento ha cambiado. */
    fun cambiado() {
        if (abierto && conNotas) quien.pideNotas()
    }

    private val conNotas get() = hoja == NOTAS || hoja == MEDIDAS
    private val cuantas get() = when (hoja) { MARCADORES -> marcas.size; NOTAS, MEDIDAS -> suman.size + puestas.size; CAPAS -> capas.size; else -> 1 }

    /** Pone lo que toca en la lista, o dice que no hay nada. */
    private fun refresca() {
        (otras.adapter as BaseAdapter).notifyDataSetChanged()
        lista.visibility = if (hoja == MARCADORES && cuantas > 0) View.VISIBLE else View.GONE
        otras.visibility = if (hoja >= NOTAS && cuantas > 0) View.VISIBLE else View.GONE
        vacio.visibility = if (cuantas == 0) View.VISIBLE else View.GONE
        if (cuantas == 0) vacio.setText(
            when {
                hoja == MARCADORES -> R.string.sin_marcadores
                hoja == CAPAS -> R.string.sin_capas
                !leidas -> R.string.mirando
                hoja == MEDIDAS -> R.string.sin_medidas
                else -> R.string.sin_notas
            },
        )
    }

    /** Lo deja listo por donde va la lectura: la página y lo que queda por encima. Lo saca [Interfaz.abrePanel]. */
    fun abre(pagina: Int, y: Float, cual: Int) {
        donde = pagina to y
        actual = vista.pagina
        // por el índice se vuelve a lo último que se miró
        if (cual != INDICE) {
            hoja = cual
            elegida = true
        } else if (!elegida || hoja > NOTAS) hoja = INDICE
        if (hoja == INDICE && !indice.hay) hoja = PAGINAS
        abierto = true
        ensena(hoja)
    }

    fun cierra() {
        if (!abierto) return
        abierto = false
        vista.pideMinis(emptyList(), 1, 1)
    }

    private fun ensena(i: Int, deNuevo: Boolean = true) {
        hoja = i
        raiz.findViewById<View>(R.id.pestanas).visibility = if (i > NOTAS) View.GONE else View.VISIBLE
        renglones.visibility = if (i == INDICE) View.VISIBLE else View.GONE
        paginas.visibility = if (i == PAGINAS) View.VISIBLE else View.GONE
        if (conNotas && deNuevo) quien.pideNotas()
        refresca()
        pestanas.forEachIndexed { k, v -> v.isSelected = k == i }
        if (deNuevo) when (i) {
            // cuando ya se sepa lo que mide
            INDICE -> renglones.post { indice.muestra(donde.first, donde.second) }
            PAGINAS -> {
                (paginas.adapter as BaseAdapter).notifyDataSetChanged()
                // con alguna de antes a la vista
                paginas.post { paginas.setSelection((actual - paginas.numColumns.coerceAtLeast(1)).coerceAtLeast(0)) }
            }
            // por donde va la lectura
            NOTAS, MEDIDAS -> otras.setSelection(puestas.indexOfFirst { it.pagina >= donde.first }.coerceAtLeast(0))
            CAPAS -> otras.setSelection(0)
        }
        raiz.post { pide() }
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

    private inner class Paginas : BaseAdapter() {
        override fun getCount() = vista.paginas
        override fun getItem(i: Int) = i
        override fun getItemId(i: Int) = i.toLong()
        override fun getView(i: Int, viejo: View?, padre: ViewGroup) = (viejo as? Hojita ?: Hojita(c, null)).apply {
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
            val f = viejo ?: LayoutInflater.from(c).inflate(R.layout.marcador, padre, false)
            val m = marcas[i]
            val n = c.getString(R.string.pagina_n, m.pagina + 1)
            f.findViewById<Hojita>(R.id.hojita).apply {
                vista = this@Panel.vista
                pagina = m.pagina
                invalidate()
            }
            f.findViewById<TextView>(R.id.titulo).text = m.nombre.ifBlank { n }
            f.findViewById<TextView>(R.id.en_pagina).apply {
                text = n
                visibility = if (m.nombre.isBlank()) View.GONE else View.VISIBLE
            }
            f.findViewById<ImageButton>(R.id.mas).setOnClickListener {
                PopupMenu(c, it).apply {
                    menu.add(0, 1, 0, R.string.cambiar_nombre)
                    menu.add(0, 2, 0, R.string.quitar)
                    setOnMenuItemClickListener { q ->
                        if (q.itemId == 1) quien.nombra(m) else quien.quita(m)
                        true
                    }
                }.show()
            }
            return f
        }
    }

    /** Lo puesto en las páginas y las capas: un renglón es casi lo mismo en los dos. */
    private inner class Otras : BaseAdapter() {
        override fun getCount() = if (hoja >= NOTAS) cuantas else 0
        override fun getItem(i: Int) = i
        override fun getItemId(i: Int) = i.toLong()
        override fun isEnabled(i: Int) = if (hoja == CAPAS) capas[i].run { id != 0 && !fija } else i >= suman.size

        override fun getView(i: Int, viejo: View?, padre: ViewGroup): View {
            val f = viejo ?: LayoutInflater.from(c).inflate(R.layout.apunte, padre, false)
            val (titulo, sub) = f.findViewById<TextView>(R.id.titulo) to f.findViewById<TextView>(R.id.en_pagina)
            val (icono, casilla) = f.findViewById<ImageView>(R.id.que) to f.findViewById<Switch>(R.id.casilla)
            val deCapas = hoja == CAPAS
            sub.visibility = if (deCapas) View.GONE else View.VISIBLE
            casilla.visibility = if (deCapas && capas[i].id != 0) View.VISIBLE else View.GONE
            f.alpha = 1f
            var nivel = 0
            if (deCapas) capas[i].let { q ->
                titulo.text = q.nombre.ifBlank { "—" }
                nivel = q.nivel
                if (q.fija) f.alpha = 0.6f
                casilla.isChecked = q.puesta
                icono.visibility = if (q.id != 0) View.VISIBLE else View.GONE
                icono.setImageResource(if (q.puesta) R.drawable.i_ojo else R.drawable.i_no_ojo)
                icono.contentDescription = null
                icono.backgroundTintList = ColorStateList.valueOf(0)
                icono.imageTintList = c.tinte(R.color.letra)
            } else if (i < suman.size) suman[i].let { (dice, que) ->
                titulo.text = dice
                sub.text = que
                icono.visibility = View.GONE
            } else puestas[i - suman.size].let { p ->
                val clase = c.getString(CLASES[p.clase.coerceIn(0, Nota.OTRA)].first)
                val n = c.getString(R.string.pagina_n, p.pagina + 1)
                if (hoja == MEDIDAS) {
                    // primero lo que mide, y debajo el perímetro o los tramos
                    titulo.text = p.texto.substringBefore('\n')
                    val mas = p.texto.substringAfter('\n', "").let { if (p.clase == Nota.AREA && it.isNotEmpty()) c.getString(R.string.de_perimetro, it) else it }
                    sub.text = listOf(n, clase, mas).filter { it.isNotBlank() }.joinToString(" · ")
                } else {
                    titulo.text = p.texto.ifBlank { clase }
                    sub.text = listOf(n, p.autor).filter { it.isNotBlank() }.joinToString(", ")
                }
                icono.visibility = View.VISIBLE
                icono.contentDescription = clase
                icono.setImageResource(CLASES[p.clase.coerceIn(0, Nota.OTRA)].second)
                // sobre su color, el dibujo en blanco o en negro, lo que se vea mejor
                val k = if (p.color < 0) 0x808080 else p.color
                val claro = (k shr 16 and 255) * 0.3 + (k shr 8 and 255) * 0.59 + (k and 255) * 0.11 > 150
                icono.backgroundTintList = ColorStateList.valueOf(0xFF000000.toInt() or k)
                icono.imageTintList = ColorStateList.valueOf(if (claro) 0xFF202020.toInt() else 0xFFFFFFFF.toInt())
            }
            f.setPaddingRelative(((20 + 20 * nivel.coerceAtMost(8)) * densidad).toInt(), f.paddingTop, f.paddingEnd, f.paddingBottom)
            return f
        }
    }

    companion object {
        const val INDICE = 0
        const val PAGINAS = 1
        const val MARCADORES = 2
        const val NOTAS = 3
        const val CAPAS = 4
        const val MEDIDAS = 5

        /** Cómo se llama y cómo se dibuja cada clase de [Nota]. */
        private val CLASES = listOf(
            R.string.resaltado to R.drawable.i_resaltar, R.string.subrayado to R.drawable.i_subrayar, R.string.tachado to R.drawable.i_tachar,
            R.string.nota to R.drawable.i_nota, R.string.dibujo to R.drawable.i_lapiz, R.string.firma_mano to R.drawable.i_firma,
            R.string.texto to R.drawable.i_texto, R.string.flecha to R.drawable.i_flecha, R.string.recuadro to R.drawable.i_recuadro,
            R.string.nube to R.drawable.i_nube, R.string.distancia to R.drawable.i_medir, R.string.area to R.drawable.i_area,
            R.string.recorrido to R.drawable.i_recorrido, R.string.otra_nota to R.drawable.i_indice,
        )
    }
}
