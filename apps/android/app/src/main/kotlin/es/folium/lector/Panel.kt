package es.folium.lector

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
import android.view.animation.DecelerateInterpolator
import android.widget.AbsListView
import android.widget.BaseAdapter
import android.widget.GridView
import android.widget.ImageButton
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

/** Lo que se abre encima del documento para ir de un sitio a otro: el índice, las páginas en pequeño y los marcadores. */
class Panel(
    private val panel: View, private val vista: VistaPdf, alElegir: (Destino) -> Unit, private val alIr: (Int) -> Unit,
    private val alNombrar: (Marcador) -> Unit, private val alQuitar: (Marcador) -> Unit,
) {
    private val renglones = panel.findViewById<ListView>(R.id.renglones)
    private val paginas = panel.findViewById<GridView>(R.id.paginas)
    private val lista = panel.findViewById<ListView>(R.id.marcadores)
    private val vacio = panel.findViewById<TextView>(R.id.sin_marcadores)
    private val pestanas = listOf(R.id.pestana_indice, R.id.pestana_paginas, R.id.pestana_marcadores).map { panel.findViewById<TextView>(it) }
    private val indice = PanelIndice(renglones, alElegir)
    private val densidad = panel.resources.displayMetrics.density
    private var marcas = emptyList<Marcador>()
    private var noche = false
    private var actual = 0

    /** Cuál se enseña: 0, el índice; 1, las páginas; 2, los marcadores. Sin índice, se empieza por las páginas. */
    private var hoja = 0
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
        pestanas[0].visibility = if (v.isEmpty()) View.GONE else View.VISIBLE
        if (abierto && !elegida && hayIndice) ensena(0)
        (paginas.adapter as BaseAdapter).notifyDataSetChanged()
    }

    fun marcadores(v: List<Marcador>) {
        marcas = v
        (lista.adapter as BaseAdapter).notifyDataSetChanged()
        (paginas.adapter as BaseAdapter).notifyDataSetChanged()
        if (abierto) ensena(hoja, false)
    }

    /** Se abre por donde va la lectura: la página y lo que queda por encima. */
    fun abre(pagina: Int, y: Float, cual: Int? = null) {
        donde = pagina to y
        actual = vista.pagina
        if (cual != null) {
            hoja = cual
            elegida = true
        }
        if (!elegida) hoja = 0
        if (hoja == 0 && !hayIndice) hoja = 1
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
        renglones.visibility = if (i == 0) View.VISIBLE else View.GONE
        paginas.visibility = if (i == 1) View.VISIBLE else View.GONE
        lista.visibility = if (i == 2 && marcas.isNotEmpty()) View.VISIBLE else View.GONE
        vacio.visibility = if (i == 2 && marcas.isEmpty()) View.VISIBLE else View.GONE
        pestanas.forEachIndexed { k, v ->
            v.isSelected = k == i
            tine(v)
        }
        if (deNuevo) when (i) {
            0 -> indice.muestra(donde.first, donde.second)
            1 -> {
                (paginas.adapter as BaseAdapter).notifyDataSetChanged()
                // con alguna de antes a la vista
                paginas.post { paginas.setSelection((actual - paginas.numColumns.coerceAtLeast(1)).coerceAtLeast(0)) }
            }
        }
        listOf(renglones, paginas, lista)[i].requestFocus()
        panel.post { pide() }
    }

    /** Las que se ven y unas pocas más, que se vayan dibujando. */
    private fun pide() {
        if (!abierto || hoja == 0) return
        val v: AbsListView = if (hoja == 1) paginas else lista
        val una = (v.getChildAt(0) as? Hojita ?: v.getChildAt(0)?.findViewById(R.id.hojita)) ?: return
        if (una.width == 0) return
        val (a, b) = v.firstVisiblePosition to v.lastVisiblePosition
        val n = b - a + 1
        val cuales = ((a..b) + (b + 1..b + n) + (a - n / 2 until a)).filter { it in 0 until v.count }
        val (w, h) = una.hueco
        vista.pideMinis(if (hoja == 1) cuales else cuales.map { marcas[it].pagina }, w, h)
    }

    private fun tine(v: TextView) {
        val c = panel.context
        val si = v.isSelected
        v.setTextColor(c.getColor(if (noche) (if (si) R.color.tirador_noche else R.color.sobre_noche) else if (si) R.color.primario else R.color.sobre_suave))
        v.alpha = if (si || !noche) 1f else 0.7f
    }

    fun viste(si: Boolean) {
        noche = si
        val c = panel.context
        val sobre = c.getColor(if (si) R.color.sobre_noche else R.color.sobre)
        panel.setBackgroundColor(c.getColor(if (si) R.color.indice_noche else R.color.fondo))
        pestanas.forEach(::tine)
        vacio.setTextColor(if (si) sobre else c.getColor(R.color.sobre_suave))
        panel.findViewById<ImageButton>(R.id.cerrar_indice).imageTintList = ColorStateList.valueOf(sobre)
        indice.viste(si)
        for (v in listOf(paginas, lista)) (v.adapter as BaseAdapter).notifyDataSetChanged()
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
}
