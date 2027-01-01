package es.folium.lector

import android.animation.ValueAnimator
import android.view.Choreographer
import kotlin.math.abs
import kotlin.math.exp

/** Un valor que va a su destino como un muelle sin rebote. Si el destino cambia a medio camino, sigue desde donde está y a como iba. */
class Muelle(private var valor: Double, private val rigidez: Double = 700.0, private val mueve: (Double) -> Unit) :
    Choreographer.FrameCallback {
    private var destino = valor
    private var v = 0.0
    private var antes = 0L
    private var andando = false
    private var alFinal: (() -> Unit)? = null

    val quieto get() = !andando

    fun salta(a: Double) {
        para()
        valor = a
        destino = a
        mueve(a)
    }

    fun ve(a: Double, fin: (() -> Unit)? = null) {
        destino = a
        alFinal = fin
        // con las animaciones quitadas en los ajustes del teléfono, se llega y ya está
        if (!ValueAnimator.areAnimatorsEnabled()) {
            salta(a)
            fin?.invoke()
            return
        }
        if (!andando) {
            andando = true
            antes = 0
            Choreographer.getInstance().postFrameCallback(this)
        }
    }

    /** Sale de [a] con la velocidad [v0], o con la que pueda sin pasarse, y vuelve a cero. */
    fun lanza(a: Double, v0: Double) {
        para()
        valor = a
        val tope = kotlin.math.sqrt(rigidez) * abs(a)
        v = if (a > 0) v0.coerceAtLeast(-tope) else v0.coerceAtMost(tope)
        mueve(a)
        ve(0.0)
    }

    fun para() {
        andando = false
        v = 0.0
        Choreographer.getInstance().removeFrameCallback(this)
    }

    override fun doFrame(ahora: Long) {
        if (!andando) return
        val dt = if (antes == 0L) 0.008 else ((ahora - antes) * 1e-9).coerceIn(0.0, 0.05)
        antes = ahora
        // solución exacta del muelle con amortiguamiento crítico
        val w = kotlin.math.sqrt(rigidez)
        val x = valor - destino
        val c = v + w * x
        val e = exp(-w * dt)
        valor = destino + (x + c * dt) * e
        v = (v - w * c * dt) * e
        if (abs(valor - destino) < 5e-4 && abs(v) < 5e-3) {
            andando = false
            v = 0.0
            valor = destino
            mueve(valor)
            alFinal?.also { alFinal = null }?.invoke()
        } else {
            mueve(valor)
            if (andando) Choreographer.getInstance().postFrameCallback(this)
        }
    }
}
