package es.folium.lector.ui

import android.graphics.Rect
import android.os.Build
import android.view.View
import android.view.Window
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager

/** Las barras del sistema: se dibuja por debajo de ellas y se esconden al leer. */
@Suppress("DEPRECATION")
object Barras {
    private const val DEBAJO =
        View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION

    fun deBordeABorde(v: Window) {
        if (Build.VERSION.SDK_INT >= 30) v.setDecorFitsSystemWindows(false)
        else v.decorView.systemUiVisibility = v.decorView.systemUiVisibility or DEBAJO
        if (Build.VERSION.SDK_INT >= 28) {
            v.attributes = v.attributes.apply {
                layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            }
        }
    }

    /** Lo que hay que dejar libre por cada lado, aunque ahora las barras estén escondidas, y lo que tapa el teclado. */
    fun alCambiar(v: View, f: (Rect, Int) -> Unit) {
        v.setOnApplyWindowInsetsListener { _, i ->
            if (Build.VERSION.SDK_INT >= 30) {
                val q = i.getInsetsIgnoringVisibility(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                f(Rect(q.left, q.top, q.right, q.bottom), i.getInsets(WindowInsets.Type.ime()).bottom)
            } else {
                val t = i.systemWindowInsetBottom
                f(Rect(i.stableInsetLeft, i.stableInsetTop, i.stableInsetRight, i.stableInsetBottom), if (t > i.stableInsetBottom) t else 0)
            }
            i
        }
        v.requestApplyInsets()
    }

    fun enseña(v: Window, si: Boolean) {
        if (Build.VERSION.SDK_INT >= 30) {
            val c = v.insetsController ?: return
            c.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (si) c.show(WindowInsets.Type.systemBars()) else c.hide(WindowInsets.Type.systemBars())
        } else {
            val fuera = View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
            val ahora = v.decorView.systemUiVisibility or DEBAJO
            v.decorView.systemUiVisibility = if (si) ahora and fuera.inv() else ahora or fuera
        }
    }

    /** Si lo de debajo es claro, los iconos del sistema van oscuros. */
    fun claras(v: Window, si: Boolean) {
        if (Build.VERSION.SDK_INT >= 30) {
            val c = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            v.insetsController?.setSystemBarsAppearance(if (si) c else 0, c)
        }
        // también de la forma antigua: en Android 11 el velo de los botones se guía por ella
        val c = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
        val ahora = v.decorView.systemUiVisibility
        v.decorView.systemUiVisibility = if (si) ahora or c else ahora and c.inv()
    }
}
