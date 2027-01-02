package es.folium.lector.ui

import android.app.AlertDialog
import android.content.Context
import android.text.InputType
import android.view.KeyEvent
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.FrameLayout
import es.folium.lector.R

/** Pide un texto: una contraseña, un número o, si se da lo que hay ya escrito, lo que sea. */
fun Context.pregunta(titulo: Int, texto: CharSequence?, clave: Boolean, no: (() -> Unit)?, pista: String? = null, ini: String? = null, si: (String) -> Unit) {
    val campo = EditText(this).apply {
        inputType = if (clave) InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
        else if (ini != null) InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES else InputType.TYPE_CLASS_NUMBER
        imeOptions = EditorInfo.IME_ACTION_GO
        hint = pista
        isSingleLine = true
        if (ini != null) {
            setText(ini)
            selectAll()
        }
    }
    val aire = resources.getDimensionPixelSize(R.dimen.dialogo)
    val caja = FrameLayout(this).apply {
        setPadding(aire, aire / 3, aire, 0)
        addView(campo, ViewGroup.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT))
    }
    val d = AlertDialog.Builder(this).setTitle(titulo).setView(caja)
        .setPositiveButton(R.string.aceptar) { _, _ -> si(campo.text.toString()) }
        .setNegativeButton(R.string.cancelar) { _, _ -> no?.invoke() }.setOnCancelListener { no?.invoke() }
    if (texto != null) d.setMessage(texto)
    val v = d.create()
    campo.setOnEditorActionListener { _, _, e ->
        if (e == null || e.action == KeyEvent.ACTION_DOWN) v.getButton(AlertDialog.BUTTON_POSITIVE).performClick()
        true
    }
    v.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
    v.show()
    campo.requestFocus()
}
