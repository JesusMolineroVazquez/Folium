package es.folium.lector.ui

import android.content.Context
import android.view.Gravity
import android.view.MotionEvent
import android.view.View
import android.view.animation.DecelerateInterpolator
import android.widget.FrameLayout
import android.widget.LinearLayout
import es.folium.lector.R

/** Lo que sale desde abajo por encima de todo, con su título: «Cómo se ve», «Más opciones», el panel… De uno en uno. */
class Cajon(c: Context) : FrameLayout(c) {
    private val velo = View(c).apply {
        setBackgroundColor(c.getColor(R.color.velo))
        setOnClickListener { cierra() }
        contentDescription = c.getString(R.string.cerrar)
    }
    private val titulo = c.letrero(18f, gorda = true).apply { if (android.os.Build.VERSION.SDK_INT >= 28) isAccessibilityHeading = true }
    private val hueco = FrameLayout(c)
    private val hoja = LinearLayout(c).apply {
        orientation = LinearLayout.VERTICAL
        setBackgroundResource(R.drawable.cajon)
        isClickable = true
        elevation = c.dp(8).toFloat()
    }
    private val cabeza = LinearLayout(c).apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(c.dp(20), c.dp(8), c.dp(8), 0)
        addView(titulo, LinearLayout.LayoutParams(0, JUSTA, 1f))
        addView(c.boton(R.drawable.i_cerrar, R.string.cerrar) { cierra() })
    }
    private var alCerrar: (() -> Unit)? = null

    /** El nombre de lo que hay abierto, para volver a abrirlo si hay que rehacerlo todo. */
    var cual: Any? = null
        private set
    val abierto get() = cual != null

    init {
        visibility = GONE
        addView(velo, LayoutParams(LLENA, LLENA))
        addView(hoja, LayoutParams(LLENA, JUSTA, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL))
        hoja.addView(cabeza, LinearLayout.LayoutParams(LLENA, JUSTA))
        hoja.addView(hueco, LinearLayout.LayoutParams(LLENA, 0, 1f))
        arrastra()
    }

    private var abajo = 0
    private var arriba = 0
    private var lados = 0

    fun margenes(l: Int, t: Int, r: Int, b: Int) {
        abajo = b
        arriba = t
        lados = maxOf(l, r)
        ajusta()
    }

    /** Si no llega a los bordes, tampoco a lo que haya en ellos. */
    private fun ajusta() {
        val suelta = (((parent as? View)?.width ?: 0) - context.mide(R.dimen.cajon)) / 2
        val l = (lados - maxOf(suelta, 0)).coerceAtLeast(0)
        hoja.setPadding(l, 0, l, abajo)
    }

    /** Lo abre con [dentro]. [parte] es lo que ocupa de alto; sin decirlo, lo que haga falta. Sin [velar], se sigue viendo lo de detrás. */
    fun abre(cual: Any, t: String, dentro: View, parte: Float = 0f, velar: Boolean = true, deGolpe: Boolean = false, alCerrar: (() -> Unit)? = null) {
        this.alCerrar?.also { this.alCerrar = null }?.invoke()
        this.cual = cual
        this.alCerrar = alCerrar
        titulo.text = t
        hueco.removeAllViews()
        hueco.addView(dentro)
        ajusta()
        val alto = (parent as View).height
        hoja.layoutParams = (hoja.layoutParams as LayoutParams).apply {
            width = if ((parent as View).width > context.mide(R.dimen.cajon)) context.mide(R.dimen.cajon) else LLENA
            height = if (parte > 0) minOf((alto * parte).toInt(), alto - arriba - context.dp(24)) else JUSTA
            topMargin = arriba + context.dp(24)
        }
        hueco.layoutParams = (hueco.layoutParams as LinearLayout.LayoutParams).apply {
            height = if (parte > 0) 0 else JUSTA
            weight = if (parte > 0) 1f else 0f
        }
        velo.setBackgroundColor(if (velar) context.getColor(R.color.velo) else 0)
        visibility = VISIBLE
        hoja.animate().cancel()
        velo.animate().cancel()
        if (deGolpe) {
            hoja.translationY = 0f
            velo.alpha = 1f
            return
        }
        hoja.translationY = alto * 0.5f
        velo.alpha = 0f
        hoja.animate().translationY(0f).setDuration(220).setInterpolator(DecelerateInterpolator(1.6f)).withEndAction(null)
        velo.animate().alpha(1f).setDuration(180)
        hoja.post { titulo.sendAccessibilityEvent(android.view.accessibility.AccessibilityEvent.TYPE_VIEW_FOCUSED) }
    }

    fun titula(t: String) {
        titulo.text = t
    }

    fun cierra() {
        if (!abierto) return
        cual = null
        alCerrar?.also { alCerrar = null }?.invoke()
        velo.animate().alpha(0f).setDuration(140)
        hoja.animate().translationY(hoja.height.toFloat()).setDuration(150).withEndAction {
            if (!abierto) {
                visibility = GONE
                hueco.removeAllViews()
            }
        }
    }

    /** Tirando de la cabeza hacia abajo también se cierra. */
    @Suppress("ClickableViewAccessibility")
    private fun arrastra() {
        var y0 = 0f
        cabeza.setOnTouchListener { _, e ->
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> y0 = e.rawY
                MotionEvent.ACTION_MOVE -> hoja.translationY = (e.rawY - y0).coerceAtLeast(0f)
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL ->
                    if (hoja.translationY > context.dp(72) && e.actionMasked == MotionEvent.ACTION_UP) cierra() else hoja.animate().translationY(0f).setDuration(120)
            }
            true
        }
    }

    // mientras se cierra, los toques son de lo que hay detrás
    override fun dispatchTouchEvent(e: MotionEvent) = abierto && super.dispatchTouchEvent(e)
}
