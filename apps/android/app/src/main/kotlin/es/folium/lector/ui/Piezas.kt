package es.folium.lector.ui

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.Typeface
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import es.folium.lector.R

// Con lo que se hacen las barras y las fichas. Los colores salen siempre de los recursos del contexto, que es el de día o el de noche.

internal const val LLENA = ViewGroup.LayoutParams.MATCH_PARENT
internal const val JUSTA = ViewGroup.LayoutParams.WRAP_CONTENT

internal fun Context.dp(n: Number) = (n.toFloat() * resources.displayMetrics.density).toInt()
internal fun Context.mide(d: Int) = resources.getDimensionPixelSize(d)
internal fun Context.tinte(c: Int): ColorStateList = ColorStateList.valueOf(getColor(c))

internal fun Context.boton(icono: Int, nombre: Int, f: (View) -> Unit) = ImageButton(this).apply {
    layoutParams = LinearLayout.LayoutParams(dp(48), dp(48))
    setBackgroundResource(R.drawable.toque)
    scaleType = ImageView.ScaleType.CENTER
    setImageResource(icono)
    imageTintList = tinte(R.color.letra)
    contentDescription = getString(nombre)
    tooltipText = contentDescription
    setOnClickListener(f)
}

internal fun View.habilita(si: Boolean) {
    isEnabled = si
    alpha = if (si) 1f else 0.38f
}

internal fun Context.letrero(tamano: Float, color: Int = R.color.letra, gorda: Boolean = false) = TextView(this).apply {
    textSize = tamano
    setTextColor(getColor(color))
    if (gorda) typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
    isSingleLine = true
    ellipsize = TextUtils.TruncateAt.END
}

/** Un dibujo con su nombre debajo: las herramientas y las tareas. */
internal class Ficha(c: Context, icono: Int, nombre: Int, private val fondoEnIcono: Boolean) : LinearLayout(c) {
    private val dibujo = ImageView(c).apply {
        setImageResource(icono)
        scaleType = ImageView.ScaleType.CENTER
    }
    private val letra = c.letrero(12f).apply {
        letterSpacing = 0.02f
        setText(nombre)
        gravity = Gravity.CENTER
    }

    init {
        orientation = VERTICAL
        gravity = Gravity.CENTER
        isClickable = true
        isFocusable = true
        contentDescription = letra.text
        addView(dibujo, LayoutParams(if (fondoEnIcono) c.dp(56) else c.dp(28), if (fondoEnIcono) c.dp(32) else c.dp(28)).apply { bottomMargin = c.dp(if (fondoEnIcono) 2 else 1) })
        addView(letra, LayoutParams(JUSTA, JUSTA))
        for (v in listOf(dibujo, letra)) v.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
        viste(Estado())
    }

    fun sinLetra() {
        letra.visibility = GONE
    }

    fun nombra(t: String) {
        contentDescription = t
    }

    fun viste(e: Estado) {
        habilita(e.puede)
        isSelected = e.puesta || e.enMano
        val fondo = if (e.enMano) R.drawable.util_en_mano else if (e.puesta) (if (fondoEnIcono) R.drawable.tarea_puesta else R.drawable.util_puesta) else 0
        if (fondoEnIcono) {
            dibujo.setBackgroundResource(fondo)
            setBackgroundResource(R.drawable.fila)
        } else {
            setBackgroundResource(if (fondo == 0) R.drawable.fila else fondo)
        }
        val color = if (e.enMano) R.color.sobre_acento else if (e.puesta) R.color.sobre_tinte else R.color.letra
        dibujo.imageTintList = context.tinte(if (fondoEnIcono && !isSelected) R.color.suave else color)
        letra.setTextColor(context.getColor(if (fondoEnIcono) (if (isSelected) R.color.letra else R.color.suave) else color))
        letra.typeface = Typeface.create("sans-serif-medium", if (isSelected && fondoEnIcono) Typeface.BOLD else Typeface.NORMAL)
    }
}
