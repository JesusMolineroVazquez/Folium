package es.folium.lector.ui

import android.content.Context
import android.view.LayoutInflater
import android.view.View
import android.widget.FrameLayout
import android.widget.Switch
import es.folium.lector.Orden
import es.folium.lector.R

/** «Cómo se ve»: seguidas o de una en una, a lo ancho o enteras, y lo demás. */
class ComoSeVe(c: Context, private val quien: Quien) : FrameLayout(c) {
    private val segmentos = mapOf(R.id.seguidas to Orden.SEGUIDAS, R.id.de_una to Orden.DE_UNA, R.id.al_ancho to Orden.AL_ANCHO, R.id.entera to Orden.ENTERA)
    private val interruptores = mapOf(R.id.oscuro to Orden.NOCHE, R.id.doble to Orden.DOBLE, R.id.portada_aparte to Orden.PORTADA, R.id.recortar to Orden.RECORTAR)

    init {
        LayoutInflater.from(c).inflate(R.layout.como_se_ve, this)
        for ((v, o) in segmentos + interruptores + mapOf(R.id.girar_izquierda to Orden.GIRAR_ATRAS, R.id.girar_derecha to Orden.GIRAR, R.id.completa to Orden.COMPLETA))
            findViewById<View>(v).setOnClickListener { quien.haz(o) }
    }

    fun alDia() {
        for ((v, o) in segmentos) findViewById<View>(v).isSelected = quien.estado(o).puesta
        for ((v, o) in interruptores) findViewById<Switch>(v).isChecked = quien.estado(o).puesta
        findViewById<View>(R.id.portada_aparte).visibility = if (quien.estado(Orden.DOBLE).puesta) VISIBLE else GONE
    }
}
