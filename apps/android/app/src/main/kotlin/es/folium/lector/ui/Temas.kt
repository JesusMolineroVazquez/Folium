package es.folium.lector.ui

import android.app.Activity
import android.content.Context
import android.content.res.Configuration
import android.view.ContextThemeWrapper
import es.folium.lector.R

/** El tema de noche, aunque el teléfono esté en claro. */
object Temas {
    fun de(c: Context, noche: Boolean): Context {
        val modo = c.resources.configuration.uiMode
        if (!noche || modo and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES) return c
        return ContextThemeWrapper(c, R.style.Folium).apply {
            applyOverrideConfiguration(Configuration().apply {
                uiMode = modo and Configuration.UI_MODE_NIGHT_MASK.inv() or Configuration.UI_MODE_NIGHT_YES
            })
        }
    }

    /** Lo mismo para una pantalla entera: hay que decirlo al hacerla, antes que nada. */
    fun viste(a: Activity, noche: Boolean) {
        if (noche) a.applyOverrideConfiguration(Configuration().apply { uiMode = Configuration.UI_MODE_NIGHT_YES })
    }
}
