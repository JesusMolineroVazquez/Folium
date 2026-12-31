package es.folium.lector

import android.app.Activity
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.system.Os
import android.system.OsConstants
import android.text.InputType
import android.view.KeyEvent
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.PopupMenu
import android.widget.SeekBar
import android.widget.TextView
import android.widget.Toast
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.util.Locale
import kotlin.concurrent.thread

/** Un documento abierto. */
class Lector : Activity() {
    private lateinit var recientes: Recientes
    private lateinit var vista: VistaPdf
    private lateinit var arriba: View
    private lateinit var abajo: View
    private lateinit var ficha: TextView
    private lateinit var numero: TextView
    private lateinit var barra: SeekBar
    private lateinit var trabajo: View
    private val aqui = Handler(Looper.getMainLooper())

    private var uri: Uri? = null
    private var nombre = ""
    private var doc: Documento? = null
    private var mandosFuera = false
    private var tocandoBarra = false

    /** De 0, los mandos fuera de la pantalla, a 1. */
    private val asoma = Muelle(1.0) { v ->
        val f = v.toFloat()
        arriba.translationY = (f - 1) * arriba.bottom
        abajo.translationY = (1 - f) * ((abajo.parent as View).height - abajo.top)
        arriba.alpha = f.coerceIn(0f, 1f)
        abajo.alpha = arriba.alpha
        val se = if (v < 0.01) View.INVISIBLE else View.VISIBLE
        arriba.visibility = se
        abajo.visibility = if (barra.max > 0) se else View.INVISIBLE
    }

    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        recientes = Recientes(this)
        Barras.deBordeABorde(window)
        setContentView(R.layout.lector)
        vista = findViewById(R.id.vista)
        arriba = findViewById(R.id.arriba)
        abajo = findViewById(R.id.abajo)
        ficha = findViewById(R.id.ficha)
        numero = findViewById(R.id.numero)
        barra = findViewById(R.id.barra)
        trabajo = findViewById(R.id.trabajo)
        barra.max = 0
        abajo.visibility = View.INVISIBLE

        val aire = resources.getDimensionPixelSize(R.dimen.aire)
        Barras.alCambiar(findViewById(R.id.raiz)) { q ->
            val mandos = resources.getDimensionPixelSize(R.dimen.mandos)
            vista.margenes(q.left, q.top, q.right, q.bottom, mandos + aire, mandos + 2 * aire)
            margen(arriba, q.left + aire, q.top + aire / 2, q.right + aire, 0)
            margen(abajo, q.left + aire, 0, q.right + aire, q.bottom + aire)
            margen(ficha, 0, 0, 0, q.bottom + aire)
        }

        vista.alTocar = { mandos(mandosFuera) }
        vista.alMover = ::seMueve
        vista.alTrabajar = { si ->
            // lo que se dibuja en un momento no necesita aviso
            aqui.removeCallbacks(avisaTrabajo)
            if (si) aqui.postDelayed(avisaTrabajo, 400) else trabajo.visibility = View.GONE
        }
        findViewById<View>(R.id.atras).setOnClickListener { finish() }
        findViewById<View>(R.id.mas).setOnClickListener(::menu)
        findViewById<ImageButton>(R.id.noche).setOnClickListener { noche(!vista.noche) }
        numero.setOnClickListener { preguntaPagina() }
        barra.setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
            override fun onProgressChanged(b: SeekBar, v: Int, suya: Boolean) {
                if (suya) vista.veA(v)
            }

            override fun onStartTrackingTouch(b: SeekBar) {
                tocandoBarra = true
            }

            override fun onStopTrackingTouch(b: SeekBar) {
                tocandoBarra = false
            }
        })
        noche(recientes.noche)
        empieza(intent)
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        guarda()
        setIntent(i)
        empieza(i)
    }

    override fun onPause() {
        guarda()
        super.onPause()
    }

    override fun onDestroy() {
        aqui.removeCallbacksAndMessages(null)
        vista.quita()
        doc?.cierra()
        super.onDestroy()
    }

    private fun margen(v: View, l: Int, t: Int, r: Int, b: Int) {
        v.layoutParams = (v.layoutParams as FrameLayout.LayoutParams).apply { setMargins(l, t, r, b) }
    }

    private val avisaTrabajo = Runnable { trabajo.visibility = View.VISIBLE }

    // ---- abrir ----

    private fun empieza(i: Intent) {
        val u = i.data ?: @Suppress("DEPRECATION") i.getParcelableExtra(Intent.EXTRA_STREAM)
        if (u == null) {
            finish()
            return
        }
        vista.quita()
        doc?.cierra()
        doc = null
        uri = u
        nombre = u.lastPathSegment?.substringAfterLast('/')?.takeIf { it.endsWith(".pdf", true) } ?: "PDF"
        titulo()
        abre(u, null)
    }

    private fun titulo() {
        findViewById<TextView>(R.id.nombre).text = nombre.removeSuffix(".pdf")
        title = nombre
    }

    private fun abre(u: Uri, clave: String?) {
        aqui.postDelayed(avisaTrabajo, 400)
        thread {
            val r = runCatching {
                val n = comoSeLlama(u)
                n to Documento.abre(fichero(u), clave)
            }
            aqui.post {
                aqui.removeCallbacks(avisaTrabajo)
                trabajo.visibility = View.GONE
                r.onSuccess { (n, d) ->
                    if (isDestroyed || uri != u) {
                        d.cierra()
                    } else {
                        if (n != null) nombre = n
                        abierto(u, d)
                    }
                }.onFailure { if (!isDestroyed && uri == u) noAbre(u, it, clave) }
            }
        }
    }

    private fun comoSeLlama(u: Uri): String? = try {
        contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
            if (it.moveToFirst()) it.getString(0) else null
        }
    } catch (e: RuntimeException) {
        // cada aplicación responde a su manera: sin nombre también se puede leer
        null
    }

    /** El fichero del documento. Si lo que dan no es un fichero sino una tubería, se copia. */
    private fun fichero(u: Uri): ParcelFileDescriptor {
        val f = contentResolver.openFileDescriptor(u, "r") ?: throw IOException()
        val entero = try {
            OsConstants.S_ISREG(Os.fstat(f.fileDescriptor).st_mode)
        } catch (e: android.system.ErrnoException) {
            false
        }
        if (entero) return f
        val t = File.createTempFile("abierto", ".pdf", cacheDir)
        try {
            ParcelFileDescriptor.AutoCloseInputStream(f).use { e -> FileOutputStream(t).use { e.copyTo(it) } }
            return ParcelFileDescriptor.open(t, ParcelFileDescriptor.MODE_READ_ONLY)
        } finally {
            // abierto sigue valiendo aunque ya no tenga nombre
            t.delete()
        }
    }

    private fun abierto(u: Uri, d: Documento) {
        doc = d
        titulo()
        val antes = recientes.de(u)
        barra.max = d.paginas - 1
        vista.pon(d, antes?.takeIf { it.pagina < d.paginas }?.let { VistaPdf.Marca(it.pagina, it.parte) })
        asoma.salta(1.0)
        mandosFuera = false
        seMueve(vista.pagina, false)
        guarda()
        // las páginas pueden ser un millón: se miden aparte
        thread {
            val m = d.con { l ->
                val s = Motor.senal()
                try {
                    Motor.medidas(l, s)
                } finally {
                    Motor.suelta(s)
                }
            } ?: return@thread
            val p = Plano.de(m)
            aqui.post { if (doc === d) vista.mide(p) }
        }
        val donde = recientes.portada(u)
        if (!donde.exists()) vista.luego { l, s -> portada(l, s, d.primera, donde) }
    }

    private fun portada(l: Long, s: Long, m: FloatArray, donde: File) {
        val w = 288
        val h = (w * m[1] / m[0]).toInt().coerceIn(1, 4 * w)
        val b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        if (!Motor.dibuja(l, s, b, 0, w.toDouble(), h.toDouble(), 0, 0, w, h)) return
        try {
            @Suppress("DEPRECATION")
            FileOutputStream(donde).use { b.compress(Bitmap.CompressFormat.WEBP, 85, it) }
        } catch (_: IOException) {
            donde.delete()
        }
    }

    private fun noAbre(u: Uri, e: Throwable, clave: String?) {
        if (e is Documento.PideClave) {
            pregunta(R.string.clave, if (clave == null) R.string.clave_pide else R.string.clave_mal, true, { finish() }) { abre(u, it) }
            return
        }
        val porque = when (e) {
            is SecurityException, is java.io.FileNotFoundException -> R.string.no_esta
            is Documento.NoVale -> R.string.no_vale
            else -> R.string.no_se_puede
        }
        if (porque == R.string.no_esta) recientes.olvida(u)
        AlertDialog.Builder(this).setTitle(nombre).setMessage(porque).setPositiveButton(R.string.cerrar, null)
            .setOnDismissListener { finish() }.show()
    }

    private fun guarda() {
        val u = uri ?: return
        val d = doc ?: return
        val m = vista.marca()
        val nuestro = u.scheme == "file" || contentResolver.persistedUriPermissions.any { it.uri == u && it.isReadPermission }
        // se vuelve a lo que hay arriba de la pantalla, pero se enseña la página que se está leyendo
        recientes.apunta(Recientes.Uno(u, nombre, m.pagina, m.parte, vista.pagina, d.paginas, nuestro))
    }

    // ---- mandos ----

    private fun mandos(si: Boolean) {
        mandosFuera = !si
        if (si) {
            arriba.visibility = View.VISIBLE
            if (barra.max > 0) abajo.visibility = View.VISIBLE
            ficha.animate().alpha(0f)
        }
        Barras.enseña(window, si)
        asoma.ve(if (si) 1.0 else 0.0)
    }

    private fun seMueve(i: Int, moviendose: Boolean) {
        val n = doc?.paginas ?: return
        val t = String.format(Locale.getDefault(), "%d / %d", i + 1, n)
        if (numero.text != t) {
            numero.text = t
            ficha.text = t
            vista.contentDescription = getString(R.string.pagina_de, i + 1, n)
        }
        if (!tocandoBarra) barra.progress = i
        // con los mandos fuera, el número asoma solo mientras se mueve
        val ver = if (moviendose && mandosFuera && n > 1) 1f else 0f
        if (ficha.tag != ver) {
            ficha.tag = ver
            ficha.animate().alpha(ver)
        }
    }

    private fun noche(si: Boolean) {
        vista.noche = si
        recientes.noche = si
        findViewById<View>(R.id.raiz).setBackgroundColor(getColor(if (si) R.color.mesa_noche else R.color.mesa))
        findViewById<ImageButton>(R.id.noche).apply {
            setImageResource(if (si) R.drawable.sol else R.drawable.luna)
            contentDescription = getString(if (si) R.string.modo_dia else R.string.modo_noche)
        }
        // de noche los mandos también son oscuros, aunque el teléfono esté en claro
        val pildora = ColorStateList.valueOf(getColor(if (si) R.color.pildora_noche else R.color.superficie_alta))
        val sobre = getColor(if (si) R.color.sobre_noche else R.color.sobre)
        val acento = ColorStateList.valueOf(getColor(if (si) R.color.sobre_noche else R.color.primario))
        for (v in listOf(arriba, abajo, ficha)) v.backgroundTintList = pildora
        for (v in listOf(findViewById(R.id.nombre), numero, ficha)) v.setTextColor(sobre)
        for (v in intArrayOf(R.id.atras, R.id.mas, R.id.noche)) findViewById<ImageButton>(v).imageTintList = ColorStateList.valueOf(sobre)
        barra.progressTintList = acento
        barra.thumbTintList = acento
        Barras.claras(window, !si && !resources.getBoolean(R.bool.oscuro))
    }

    private fun menu(v: View) {
        PopupMenu(this, v).apply {
            menu.add(0, 1, 0, R.string.ir_a_pagina).isEnabled = doc != null
            menu.add(0, 2, 0, R.string.compartir)
            menu.add(0, 3, 0, R.string.acerca)
            setOnMenuItemClickListener {
                when (it.itemId) {
                    1 -> preguntaPagina()
                    2 -> comparte()
                    3 -> acerca()
                }
                true
            }
        }.show()
    }

    private fun acerca() {
        val v = packageManager.getPackageInfo(packageName, 0).versionName
        AlertDialog.Builder(this).setTitle(getString(R.string.app)).setMessage(getString(R.string.acerca_texto, v))
            .setNeutralButton(R.string.licencias) { _, _ -> licencias() }.setPositiveButton(R.string.cerrar, null).show()
    }

    private fun licencias() {
        val t = assets.open("NOTICE").bufferedReader().use { it.readText() }
        AlertDialog.Builder(this).setTitle(R.string.licencias).setMessage(t).setPositiveButton(R.string.cerrar, null).show()
    }

    private fun comparte() {
        val u = uri?.takeIf { it.scheme == "content" } ?: return
        val i = Intent(Intent.ACTION_SEND).setType("application/pdf").putExtra(Intent.EXTRA_STREAM, u)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        i.clipData = android.content.ClipData.newRawUri(nombre, u)
        try {
            startActivity(Intent.createChooser(i, null))
        } catch (e: ActivityNotFoundException) {
            Toast.makeText(this, R.string.no_se_puede, Toast.LENGTH_SHORT).show()
        } catch (e: SecurityException) {
            // lo que nos prestó otra aplicación puede que no se deje volver a prestar
            Toast.makeText(this, R.string.no_se_comparte, Toast.LENGTH_SHORT).show()
        }
    }

    private fun preguntaPagina() {
        val n = doc?.paginas ?: return
        pregunta(R.string.ir_a_pagina, null, false, null, getString(R.string.de_una_a, n)) { t ->
            t.toLongOrNull()?.let { vista.veA((it - 1).coerceIn(0, n - 1L).toInt()) }
        }
    }

    /** Pide un texto: una contraseña o un número. */
    private fun pregunta(titulo: Int, texto: Int?, clave: Boolean, no: (() -> Unit)?, pista: String? = null, si: (String) -> Unit) {
        val campo = EditText(this).apply {
            inputType = if (clave) InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD else InputType.TYPE_CLASS_NUMBER
            imeOptions = EditorInfo.IME_ACTION_GO
            hint = pista
            isSingleLine = true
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
        v.window?.setSoftInputMode(android.view.WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
        v.show()
        campo.requestFocus()
    }
}
