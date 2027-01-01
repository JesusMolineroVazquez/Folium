package es.folium.lector

import android.content.Context
import android.content.res.Configuration
import android.view.ContextThemeWrapper

/** El tema de noche para los menús, aunque el teléfono esté en claro. */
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
}
