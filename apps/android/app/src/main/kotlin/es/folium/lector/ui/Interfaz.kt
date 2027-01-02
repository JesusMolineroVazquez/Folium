package es.folium.lector.ui

import android.content.Context
import android.graphics.Rect
import android.view.Gravity
import android.view.LayoutInflater
import android.view.View
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.TextView
import es.folium.lector.Orden
import es.folium.lector.R

/** Lo que las barras le preguntan y le piden a la pantalla que las tiene. Ellas no saben nada más del documento. */
interface Quien {
    fun estado(o: Orden): Estado
    fun haz(o: Orden)
    fun cambia(t: Tarea)

    /** El botón de volver de arriba. */
    fun atras()

    /** Se ha elegido otro color, u otro grueso, para la herramienta que se tiene en la mano. */
    fun tinta(color: Int?, grueso: Int?) = Unit

    /** Las barras miden otra cosa. */
    fun alMedir() = Unit

    /** Se ha abierto o se ha cerrado un cajón. */
    fun alAbrir() = Unit
}

/**
 * Todo lo que hay encima de las páginas: la cabecera, las tareas con sus herramientas, el buscador, los cajones y los avisos. Se hace entera
 * con los colores de [c]; para pasar del día a la noche se tira y se hace otra.
 */
class Interfaz(val c: Context, private val raiz: FrameLayout, private val quien: Quien, busca: Buscador.Quien, tareas: Boolean, private val mas: List<Orden>) {
    val cabecera = Cabecera(c, quien) { abreMas() }
    val pie = Pie(c, quien, tareas)
    val buscador = Buscador(c, busca)
    val cajon = Cajon(c)
    private val comoSeVe = ComoSeVe(c, quien)
    private val avisos = LayoutInflater.from(c).inflate(R.layout.avisos, raiz, false)
    private val trabajo = avisos.findViewById<View>(R.id.trabajo)
    private val numero = avisos.findViewById<TextView>(R.id.numero)
    private val regreso = avisos.findViewById<TextView>(R.id.regreso)
    private val rotulo = avisos.findViewById<View>(R.id.rotulo)
    private val filo = raya(c)

    init {
        raiz.removeAllViews()
        raiz.addView(avisos)
        raiz.addView(pie, FrameLayout.LayoutParams(LLENA, JUSTA, Gravity.BOTTOM))
        raiz.addView(cabecera, FrameLayout.LayoutParams(LLENA, JUSTA, Gravity.TOP))
        raiz.addView(filo, FrameLayout.LayoutParams(LLENA, c.dp(1), Gravity.TOP))
        raiz.addView(buscador, FrameLayout.LayoutParams(LLENA, LLENA))
        raiz.addView(cajon, FrameLayout.LayoutParams(LLENA, LLENA))
        val alCambiar = View.OnLayoutChangeListener { _, _, t, _, b, _, t0, _, b0 -> if (b - t != b0 - t0) quien.alMedir() }
        pie.addOnLayoutChangeListener(alCambiar)
        cabecera.addOnLayoutChangeListener(alCambiar)
    }

    private var libre = Rect()

    fun margenes(q: Rect, teclado: Int) {
        libre = q
        cabecera.margenes(q.left, q.top, q.right)
        pie.margenes(q.left, q.right, q.bottom)
        buscador.margenes(q, teclado)
        cajon.margenes(q.left, q.top, q.right, q.bottom)
        filo.layoutParams = (filo.layoutParams as FrameLayout.LayoutParams).apply { topMargin = q.top + c.mide(R.dimen.cabecera) }
        aparta()
    }

    /** Lo que ocupan las barras, sin contar lo que ya tapan las del sistema. */
    val arriba get() = c.mide(R.dimen.cabecera)
    val abajo get() = (pie.height - pie.paddingBottom).coerceAtLeast(0)

    /** Los avisos, por encima de las herramientas estén o no. */
    fun aparta() {
        avisos.setPadding(libre.left, libre.top + arriba, libre.right, maxOf(pie.height, libre.bottom) + c.mide(R.dimen.aire))
    }

    /** Las barras, de 0, fuera de la pantalla, a 1. */
    fun asoma(f: Float) {
        cabecera.translationY = (f - 1) * cabecera.height
        filo.translationY = (f - 1) * (filo.top + filo.height)
        pie.translationY = (1 - f) * pie.height
        val se = if (f < 0.01) View.INVISIBLE else View.VISIBLE
        for (v in listOf(cabecera, filo, pie)) v.visibility = se
    }

    fun alDia(t: Tarea, o: Opciones?) {
        cabecera.alDia(t)
        pie.alDia(t, o)
        comoSeVe.alDia()
    }

    // ---- los avisos ----

    fun trabaja(si: Boolean) {
        trabajo.visibility = if (si) View.VISIBLE else View.GONE
    }

    /** Por qué página se va, cuando no están las barras. */
    fun numero(t: String, ver: Boolean) {
        numero.text = t
        if (numero.tag == ver) return
        numero.tag = ver
        numero.animate().alpha(if (ver) 1f else 0f)
    }

    /** El botón de volver a la página de la que se ha saltado, o ninguno. */
    fun regreso(pagina: Int?, f: () -> Unit) {
        regreso.visibility = if (pagina == null) View.GONE else View.VISIBLE
        if (pagina != null) regreso.text = c.getString(R.string.volver_a, pagina + 1)
        regreso.setOnClickListener { f() }
    }

    /** Por dónde se va mientras se recorre el documento: la página, y el apartado si tiene nombre. */
    fun rotulo(pagina: String?, apartado: String = "") {
        rotulo.visibility = if (pagina == null) View.GONE else View.VISIBLE
        avisos.findViewById<TextView>(R.id.rotulo_pagina).text = pagina
        avisos.findViewById<TextView>(R.id.rotulo_apartado).apply {
            text = apartado
            visibility = if (apartado.isBlank()) View.GONE else View.VISIBLE
        }
    }

    // ---- los cajones ----

    private fun abre(cual: Any, t: String, dentro: View, parte: Float = 0f, velar: Boolean = true, deGolpe: Boolean = false, alCerrar: () -> Unit = {}) {
        cajon.abre(cual, t, dentro, parte, velar, deGolpe) {
            alCerrar()
            quien.alAbrir()
        }
        quien.alAbrir()
    }

    fun abreComoSeVe(deGolpe: Boolean = false) {
        comoSeVe.alDia()
        abre(Orden.COMO_SE_VE, c.getString(R.string.o_como_se_ve), comoSeVe, deGolpe = deGolpe)
    }

    fun abreMas() = abreOpciones(c.getString(R.string.mas), mas)

    /** Unas cuantas órdenes, una debajo de otra. */
    fun abreOpciones(t: String, ordenes: List<Orden>) = abre(t, t, opciones(c, cajon, quien, ordenes))


    /** Recorre el documento con el dedo, o dice a qué página se quiere ir. */
    fun abreIr(paginas: Int, pagina: () -> Int, ve: (Int) -> Unit, escribe: () -> Unit, recorre: (Boolean) -> Unit) {
        val v = LayoutInflater.from(c).inflate(R.layout.ir, raiz, false)
        val donde = v.findViewById<TextView>(R.id.donde)
        val barra = v.findViewById<SeekBar>(R.id.barra)
        fun pon() {
            donde.text = c.getString(R.string.pagina_de, pagina() + 1, paginas)
            barra.progress = pagina()
        }
        barra.max = paginas - 1
        pon()
        barra.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(b: SeekBar, i: Int, suya: Boolean) {
                if (suya) ve(i)
                donde.text = c.getString(R.string.pagina_de, i + 1, paginas)
            }

            override fun onStartTrackingTouch(b: SeekBar) = recorre(true)
            override fun onStopTrackingTouch(b: SeekBar) = recorre(false)
        })
        for ((b, n) in listOf(R.id.menos to -1, R.id.mas to 1)) v.findViewById<View>(b).setOnClickListener {
            ve((pagina() + n).coerceIn(0, paginas - 1))
            pon()
        }
        v.findViewById<View>(R.id.escribir).setOnClickListener {
            cajon.cierra()
            escribe()
        }
        abre(Orden.IR, c.getString(R.string.o_ir), v, velar = false)
    }

    /** El panel: el índice, las páginas en pequeño, las marcas, las notas o las capas. */
    fun abrePanel(p: Panel, deGolpe: Boolean = false) = abre(p, p.titulo, p.raiz, 0.72f, deGolpe = deGolpe) { p.cierra() }

    fun cierraTodo() {
        cajon.cierra()
        if (buscador.abierto) buscador.cierra()
    }
}

/** Las órdenes [v] en un cajón, cada una con su dibujo. Al pedir una, se cierra. */
internal fun opciones(c: Context, cajon: Cajon, quien: Quien, v: List<Orden>) = ScrollView(c).apply {
    addView(LinearLayout(c).apply {
        orientation = LinearLayout.VERTICAL
        setPadding(c.dp(12), c.dp(4), c.dp(12), c.dp(12))
        for (o in v) {
            val h = Catalogo.de(o)
            addView((LayoutInflater.from(c).inflate(R.layout.opcion, this, false) as TextView).apply {
                setText(h.nombre)
                setCompoundDrawablesRelativeWithIntrinsicBounds(h.icono, 0, 0, 0)
                habilita(quien.estado(o).puede)
                setOnClickListener {
                    cajon.cierra()
                    quien.haz(o)
                }
            })
        }
    })
}
