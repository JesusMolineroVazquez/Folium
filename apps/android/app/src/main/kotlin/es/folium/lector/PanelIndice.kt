package es.folium.lector

import android.content.res.ColorStateList
import android.graphics.Typeface
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.view.animation.DecelerateInterpolator
import android.widget.BaseAdapter
import android.widget.ImageButton
import android.widget.ListView
import android.widget.TextView
import java.util.Locale

/** El índice del documento, que se abre encima de él. Cada renglón con otros dentro se puede desplegar. */
class PanelIndice(private val panel: View, private val alElegir: (Destino) -> Unit) : BaseAdapter() {
    private val lista = panel.findViewById<ListView>(R.id.renglones)
    private val densidad = panel.resources.displayMetrics.density
    private var todas = emptyList<Entrada>()
    private var desplegada = BooleanArray(0)

    /** Las que se ven, y por cuál va la lectura. */
    private var ver = IntArray(0)
    private var actual = -1
    private var noche = false

    var abierto = false
        private set
    val hay get() = todas.isNotEmpty()

    init {
        lista.adapter = this
        lista.setOnItemClickListener { _, _, i, _ ->
            val k = ver[i]
            val d = todas[k].destino
            if (d != null) alElegir(d) else if (tieneDentro(k)) despliega(k)
        }
    }

    fun pon(v: List<Entrada>) {
        todas = v
        // si arriba solo hay uno es el título del libro, y cerrado no diría nada
        val uno = v.count { it.nivel == 0 } == 1
        desplegada = BooleanArray(v.size) { v[it].abierta || uno && v[it].nivel == 0 }
        actual = -1
        rehaz()
    }

    fun abre(pagina: Int, y: Float) {
        actual = Entrada.en(todas, pagina, y)
        // que se vea por dónde se va, aunque esté dentro de otros
        var nivel = todas.getOrNull(actual)?.nivel ?: 0
        for (i in actual - 1 downTo 0) if (todas[i].nivel < nivel) {
            desplegada[i] = true
            nivel = todas[i].nivel
        }
        rehaz()
        val i = ver.indexOf(actual)
        // un poco por debajo del principio, para ver también lo de antes
        if (i >= 0) lista.setSelectionFromTop(i, (lista.height.takeIf { it > 0 } ?: panel.resources.displayMetrics.heightPixels) / 3)
        abierto = true
        panel.visibility = View.VISIBLE
        panel.alpha = 0f
        panel.translationX = -24 * densidad
        panel.animate().alpha(1f).translationX(0f).setDuration(180).setInterpolator(DecelerateInterpolator()).withEndAction(null)
        lista.requestFocus()
    }

    fun cierra() {
        if (!abierto) return
        abierto = false
        panel.animate().alpha(0f).translationX(-24 * densidad).setDuration(130).withEndAction { panel.visibility = View.GONE }
    }

    fun viste(si: Boolean) {
        noche = si
        val c = panel.context
        panel.setBackgroundColor(c.getColor(if (si) R.color.indice_noche else R.color.fondo))
        panel.findViewById<TextView>(R.id.titulo_indice).setTextColor(c.getColor(if (si) R.color.sobre_noche else R.color.sobre))
        panel.findViewById<ImageButton>(R.id.cerrar_indice).imageTintList =
            ColorStateList.valueOf(c.getColor(if (si) R.color.sobre_noche else R.color.sobre))
        notifyDataSetChanged()
    }

    private fun tieneDentro(i: Int) = i + 1 < todas.size && todas[i + 1].nivel > todas[i].nivel

    private fun despliega(i: Int) {
        desplegada[i] = !desplegada[i]
        rehaz()
    }

    private fun rehaz() {
        val v = ArrayList<Int>()
        // lo que cuelga de uno cerrado no se ve
        var tapa = Int.MAX_VALUE
        for ((i, e) in todas.withIndex()) {
            if (e.nivel > tapa) continue
            tapa = if (desplegada[i]) Int.MAX_VALUE else e.nivel
            v.add(i)
        }
        ver = v.toIntArray()
        notifyDataSetChanged()
    }

    override fun getCount() = ver.size
    override fun getItem(i: Int) = todas[ver[i]]
    override fun getItemId(i: Int) = ver[i].toLong()
    override fun hasStableIds() = true

    override fun getView(i: Int, viejo: View?, padre: ViewGroup): View {
        val c = panel.context
        val f = viejo ?: LayoutInflater.from(c).inflate(R.layout.renglon, padre, false)
        val k = ver[i]
        val e = todas[k]
        val si = k == actual
        val color = c.getColor(if (noche) R.color.sobre_noche else R.color.sobre)
        val suave = if (noche) color and 0xFFFFFF or (0xA0 shl 24) else c.getColor(R.color.sobre_suave)
        val acento = c.getColor(if (noche) R.color.tirador_noche else R.color.primario)
        f.setPaddingRelative(((4 + 18 * e.nivel.coerceAtMost(6)) * densidad).toInt(), 0, (20 * densidad).toInt(), 0)
        f.findViewById<TextView>(R.id.titulo).apply {
            text = e.titulo.ifBlank { "—" }
            setTextColor(if (si) acento else color)
            typeface = if (si || e.nivel == 0) Typeface.create("sans-serif-medium", Typeface.NORMAL) else Typeface.DEFAULT
        }
        f.findViewById<TextView>(R.id.en_pagina).apply {
            text = e.destino?.takeIf { it.fuera == null }?.let { String.format(Locale.getDefault(), "%d", it.pagina + 1) } ?: ""
            setTextColor(if (si) acento else suave)
        }
        f.findViewById<ImageButton>(R.id.desplegar).apply {
            visibility = if (tieneDentro(k)) View.VISIBLE else View.INVISIBLE
            rotation = if (desplegada[k]) 0f else -90f
            imageTintList = ColorStateList.valueOf(suave)
            contentDescription = c.getString(if (desplegada[k]) R.string.plegar else R.string.desplegar)
            setOnClickListener { despliega(k) }
        }
        f.isSelected = si
        return f
    }
}
