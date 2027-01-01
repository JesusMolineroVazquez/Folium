package es.folium.lector

import android.app.Activity
import android.app.ActivityManager
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Bitmap
import android.graphics.Rect
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.Process
import android.provider.OpenableColumns
import android.system.Os
import android.system.OsConstants
import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.ActionMode
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.PopupMenu
import android.widget.SeekBar
import android.widget.TextView
import android.widget.Toast
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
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
    private lateinit var buscador: View
    private lateinit var campo: EditText
    private lateinit var cuenta: TextView
    private lateinit var regreso: TextView
    private lateinit var rotulo: View
    private lateinit var indice: PanelIndice
    private val aqui = Handler(Looper.getMainLooper())

    private var uri: Uri? = null
    private var nombre = ""
    private var doc: Documento? = null
    private var mandosFuera = false
    private var tocandoBarra = false

    /** De 0, los mandos fuera de la pantalla, a 1. */
    private var fuera = 1f
    private val asoma = Muelle(1.0) { v ->
        fuera = v.toFloat()
        coloca()
    }

    /** De 0, la barra con el nombre, a 1, la de buscar. */
    private var cambio = 0f
    private val cambia = Muelle(0.0) { v ->
        cambio = v.toFloat().coerceIn(0f, 1f)
        coloca()
    }

    private fun coloca() {
        val f = fuera
        arriba.translationY = (f - 1) * arriba.bottom
        abajo.translationY = (1 - f) * ((abajo.parent as View).height - abajo.top)
        abajo.alpha = f.coerceIn(0f, 1f)
        arriba.alpha = abajo.alpha * (1 - cambio)
        buscador.alpha = cambio
        val se = if (f < 0.01) View.INVISIBLE else View.VISIBLE
        arriba.visibility = if (cambio > 0.99) View.INVISIBLE else se
        buscador.visibility = if (cambio < 0.01) View.GONE else View.VISIBLE
        abajo.visibility = if (barra.max > 0) se else View.INVISIBLE
    }

    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        recientes = Recientes(this)
        val memoria = ActivityManager.MemoryInfo().also { getSystemService(ActivityManager::class.java).getMemoryInfo(it) }
        Motor.limita((memoria.totalMem / 4).coerceIn(512L shl 20, if (Process.is64Bit()) 2L shl 30 else 512L shl 20))
        Barras.deBordeABorde(window)
        setContentView(R.layout.lector)
        vista = findViewById(R.id.vista)
        arriba = findViewById(R.id.arriba)
        abajo = findViewById(R.id.abajo)
        ficha = findViewById(R.id.ficha)
        numero = findViewById(R.id.numero)
        barra = findViewById(R.id.barra)
        trabajo = findViewById(R.id.trabajo)
        buscador = findViewById(R.id.buscador)
        campo = findViewById(R.id.campo)
        cuenta = findViewById(R.id.cuenta)
        regreso = findViewById(R.id.regreso)
        rotulo = findViewById(R.id.rotulo)
        indice = PanelIndice(findViewById(R.id.indice)) {
            cierraIndice()
            sigue(it)
        }
        barra.max = 0
        abajo.visibility = View.INVISIBLE

        val aire = resources.getDimensionPixelSize(R.dimen.aire)
        Barras.alCambiar(findViewById(R.id.raiz)) { q, teclado ->
            val mandos = resources.getDimensionPixelSize(R.dimen.mandos)
            vista.margenes(q.left, q.top, q.right, q.bottom, mandos + aire, mandos + 2 * aire)
            margen(arriba, q.left + aire, q.top + aire / 2, q.right + aire, 0)
            vista.teclado = teclado
            margen(buscador, q.left + aire, q.top + aire / 2, q.right + aire, 0)
            margen(abajo, q.left + aire, 0, q.right + aire, q.bottom + aire)
            margen(ficha, 0, 0, 0, q.bottom + aire)
            // por encima de los mandos de abajo, estén o no
            for (v in listOf(regreso, rotulo)) margen(v, q.left + aire, 0, q.right + aire, q.bottom + 2 * aire + mandos)
            val cabe = resources.displayMetrics.widthPixels > 2 * resources.getDimensionPixelSize(R.dimen.indice)
            findViewById<View>(R.id.indice).apply {
                setPadding(q.left, q.top, if (cabe) 0 else q.right, 0)
                layoutParams = layoutParams.apply {
                    width = if (cabe) resources.getDimensionPixelSize(R.dimen.indice) + q.left else ViewGroup.LayoutParams.MATCH_PARENT
                }
            }
            findViewById<View>(R.id.renglones).setPadding(0, 0, 0, q.bottom + aire)
        }

        vista.alTocar = { if (indice.abierto) cierraIndice() else if (buscando) teclado(false) else mandos(mandosFuera) }
        vista.alSeguir = ::sigue
        vista.alRecorrer = ::recorre
        regreso.setOnClickListener { regresa() }
        findViewById<View>(R.id.ver_indice).setOnClickListener { if (indice.abierto) cierraIndice() else abreIndice() }
        findViewById<View>(R.id.cerrar_indice).setOnClickListener { cierraIndice() }
        vista.alMover = ::seMueve
        preparaSeleccion()
        preparaBusqueda()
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
                recorre(true)
            }

            override fun onStopTrackingTouch(b: SeekBar) {
                tocandoBarra = false
                recorre(false)
            }
        })
        noche(recientes.noche)
        empieza(intent)
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        guarda()
        dejaDeBuscar()
        setIntent(i)
        empieza(i)
    }

    override fun onPause() {
        guarda()
        super.onPause()
    }

    override fun onStart() {
        super.onStart()
        vista.invalidate()
    }

    override fun onStop() {
        vista.descansa()
        super.onStop()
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
        olvidaSaltos()
        indice.pon(emptyList())
        cierraIndice()
        findViewById<View>(R.id.ver_indice).visibility = View.GONE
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
                        abierto(u, d, clave != null)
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

    private fun abierto(u: Uri, d: Documento, conClave: Boolean) {
        doc = d
        titulo()
        val antes = recientes.de(u) ?: recientes.parecido(nombre, d.paginas)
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
            val v = d.con { Motor.indice(it) }?.let { Entrada.lee(String(it, Charsets.UTF_8)) } ?: return@thread
            aqui.post {
                if (doc === d && v.isNotEmpty()) {
                    indice.pon(v)
                    apartados = v
                    findViewById<View>(R.id.ver_indice).visibility = View.VISIBLE
                }
            }
        }
        val donde = recientes.portada(u)
        // lo que se guarda con contraseña no se deja a la vista
        if (conClave) donde.delete()
        else if (!donde.exists()) vista.luego { l, s -> portada(l, s, d.primera, donde) }
    }

    /** Falso si no ha dado tiempo a dibujarla. */
    private fun portada(l: Long, s: Long, m: FloatArray, donde: File): Boolean {
        val w = 288
        val h = (w * m[1] / m[0]).toInt().coerceIn(1, 4 * w)
        val b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        if (!Motor.dibuja(l, s, s, b, 0, w.toDouble(), h.toDouble(), 0, 0, w, h, false)) return false
        try {
            @Suppress("DEPRECATION")
            FileOutputStream(donde).use { b.compress(Bitmap.CompressFormat.WEBP, 85, it) }
        } catch (_: IOException) {
            donde.delete()
        }
        return true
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

    // ---- seleccionar ----

    private var modo: ActionMode? = null

    private fun preparaSeleccion() {
        vista.alSeleccionar = { si ->
            if (!si) modo?.finish() else if (modo == null) modo = vista.startActionMode(opciones, ActionMode.TYPE_FLOATING) else modo?.invalidateContentRect()
            vuelve()
        }
        vista.alMoverSeleccion = { si -> modo?.aparta(si) }
        vista.alNoHaberLetras = { Toast.makeText(this, R.string.sin_letras, Toast.LENGTH_SHORT).show() }
    }

    /** Mientras algo se mueve, las opciones no estorban. */
    private fun ActionMode.aparta(si: Boolean) {
        hide(if (si) 3000 else 0)
        invalidateContentRect()
    }

    private val opciones = object : ActionMode.Callback2() {
        override fun onCreateActionMode(m: ActionMode, menu: Menu): Boolean {
            for ((i, t) in intArrayOf(R.string.copiar, R.string.todo, R.string.compartir, R.string.buscar).withIndex()) {
                menu.add(0, t, i, t).setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM or MenuItem.SHOW_AS_ACTION_WITH_TEXT)
            }
            return true
        }

        override fun onPrepareActionMode(m: ActionMode, menu: Menu) = false

        override fun onActionItemClicked(m: ActionMode, i: MenuItem): Boolean {
            when (i.itemId) {
                R.string.copiar -> copia()
                R.string.todo -> vista.seleccionaTodo()
                R.string.compartir -> comparteSeleccion()
                R.string.buscar -> vista.escrito(300) { t ->
                    vista.suelta()
                    abreBusqueda(t.trim().lineSequence().first().take(80))
                }
            }
            return true
        }

        override fun onDestroyActionMode(m: ActionMode) {
            modo = null
            vista.suelta()
        }

        override fun onGetContentRect(m: ActionMode, v: View, r: Rect) = vista.cajaSeleccion(r)
    }

    private fun copia() = vista.escrito(3 * LARGO) { t ->
        // lo que no cabe de una aplicación a otra no llegaría
        try {
            getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(nombre, t.take(LARGO)))
        } catch (e: RuntimeException) {
            Toast.makeText(this, R.string.no_se_puede, Toast.LENGTH_SHORT).show()
            return@escrito
        }
        if (t.length > LARGO) Toast.makeText(this, R.string.copiado_parte, Toast.LENGTH_LONG).show()
        // desde Android 13 ya lo dice el sistema
        else if (Build.VERSION.SDK_INT < 33) Toast.makeText(this, R.string.copiado, Toast.LENGTH_SHORT).show()
        vista.suelta()
    }

    private fun comparteSeleccion() = vista.escrito(3 * LARGO) { t ->
        val i = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, t.take(LARGO / 3))
        startActivity(Intent.createChooser(i, null))
        vista.suelta()
    }

    // ---- buscar ----

    private var buscando = false

    /** La página en que se empezó a buscar: mientras se escribe se vuelve a mirar desde ella. */
    private var desde = 0
    private val busca = Runnable { vista.busca(campo.text.toString(), desde) }

    private fun preparaBusqueda() {
        findViewById<View>(R.id.buscar).setOnClickListener { abreBusqueda(null) }
        findViewById<View>(R.id.no_buscar).setOnClickListener { dejaDeBuscar() }
        findViewById<View>(R.id.anterior).setOnClickListener { salta(false) }
        findViewById<View>(R.id.siguiente).setOnClickListener { salta(true) }
        vista.alBuscar = ::cuenta
        campo.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
            override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
            override fun afterTextChanged(s: Editable) {
                aqui.removeCallbacks(busca)
                if (!buscando) return
                if (s.isBlank()) cuenta.text = ""
                // si se escribe deprisa, solo se busca lo último
                aqui.postDelayed(busca, 120)
            }
        })
        campo.setOnEditorActionListener { _, _, e ->
            if (e == null) teclado(false) else if (e.action == KeyEvent.ACTION_DOWN) salta(!e.isShiftPressed)
            true
        }
    }

    /** Saca la barra de buscar, con [que] ya escrito si se dice. */
    private fun abreBusqueda(que: String?) {
        if (doc == null) return
        if (!buscando) {
            buscando = true
            desde = vista.pagina
            if (mandosFuera) mandos(true)
            buscador.visibility = View.VISIBLE
            cambia.ve(1.0)
            vuelve()
            if (que == null && campo.text.isNotEmpty()) aqui.post(busca)
        }
        if (que != null) {
            desde = vista.pagina
            campo.setText(que)
            campo.setSelection(campo.text.length)
        } else {
            campo.selectAll()
        }
        campo.requestFocus()
        // con lo que ya viene escrito no hace falta teclado
        if (que.isNullOrEmpty()) teclado(true)
    }

    private fun dejaDeBuscar() {
        if (!buscando) return
        buscando = false
        aqui.removeCallbacks(busca)
        teclado(false)
        vista.busca("", 0)
        cuenta.text = ""
        cambia.ve(0.0)
        campo.clearFocus()
        vista.requestFocus()
        vuelve()
    }

    private fun salta(adelante: Boolean) {
        if (!buscando) return
        vista.salta(adelante)
        desde = vista.pagina
    }

    private fun cuenta(n: Int, total: Int, fin: Boolean) {
        val t = when {
            total > 0 -> getString(R.string.n_de_m, n, total)
            fin -> getString(R.string.no_hay)
            else -> "…"
        }
        if (cuenta.text != t) cuenta.text = t
    }

    private fun teclado(si: Boolean) {
        val t = getSystemService(InputMethodManager::class.java)
        if (si) campo.post { t.showSoftInput(campo, 0) } else t.hideSoftInputFromWindow(campo.windowToken, 0)
    }

    // ---- ir de un sitio a otro ----

    private var apartados = emptyList<Entrada>()

    /** Un sitio desde el que se ha saltado: dónde se estaba y la página que se leía. */
    private class Salto(val marca: VistaPdf.Marca, val pagina: Int)

    private val saltos = ArrayList<Salto>()

    /** La página a la que se llegó con el último salto. Si se sigue leyendo lejos de ella, volver ya no es deshacerlo. */
    private var llegada = -1

    /** Dónde se estaba al empezar a recorrer el documento. */
    private var antesDeRecorrer: Salto? = null

    private fun aqui() = Salto(vista.marca(), vista.pagina)

    private fun abreIndice() {
        if (!indice.hay) return
        teclado(false)
        vista.suelta()
        val (i, y) = vista.cabeza()
        indice.abre(i, y)
        vuelve()
    }

    private fun cierraIndice() {
        if (!indice.abierto) return
        indice.cierra()
        vista.requestFocus()
        vuelve()
    }

    /** Lleva a donde dice un enlace o el índice. */
    private fun sigue(d: Destino) {
        if (d.fuera != null) return sale(d.fuera)
        val de = aqui()
        vista.sigue(d)
        saltado(de)
    }

    /** A una dirección de internet no se va sin enseñarla. */
    private fun sale(u: String) {
        val a = Uri.parse(u)
        if (a.scheme?.lowercase() !in listOf("http", "https", "mailto")) return
        AlertDialog.Builder(this).setTitle(R.string.fuera).setMessage(u).setNegativeButton(R.string.cancelar, null)
            .setNeutralButton(R.string.copiar_direccion) { _, _ ->
                getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText(u, u))
                if (Build.VERSION.SDK_INT < 33) Toast.makeText(this, R.string.copiado, Toast.LENGTH_SHORT).show()
            }
            .setPositiveButton(R.string.abrir) { _, _ ->
                try {
                    startActivity(Intent(Intent.ACTION_VIEW, a).addCategory(Intent.CATEGORY_BROWSABLE))
                } catch (e: ActivityNotFoundException) {
                    Toast.makeText(this, R.string.sin_navegador, Toast.LENGTH_SHORT).show()
                }
            }.show()
    }

    private fun saltado(de: Salto) {
        // saltar a donde ya se estaba no es nada que deshacer
        if (de.marca == vista.marca()) return
        saltos.add(de)
        if (saltos.size > SALTOS) saltos.removeAt(0)
        llegada = vista.pagina
        ponRegreso()
    }

    private fun regresa() {
        val s = saltos.removeLastOrNull() ?: return
        vista.vuelveA(s.marca)
        llegada = vista.pagina
        ponRegreso()
    }

    private fun olvidaSaltos() {
        saltos.clear()
        apartados = emptyList()
        llegada = -1
        ponRegreso()
    }

    private val regresable get() = saltos.isNotEmpty() && llegada >= 0

    private fun ponRegreso() {
        val si = regresable && !recorriendo
        if (si) regreso.text = getString(R.string.volver_a, saltos.last().pagina + 1)
        regreso.visibility = if (si) View.VISIBLE else View.GONE
        vuelve()
    }

    private val recorriendo get() = antesDeRecorrer != null

    /** Se empieza o se acaba de recorrer el documento con la barra o con el asa. */
    private fun recorre(si: Boolean) {
        if (doc == null) return
        if (si) {
            antesDeRecorrer = aqui()
            modo?.hide(ActionMode.DEFAULT_HIDE_DURATION.toLong())
            rotula()
            rotulo.visibility = View.VISIBLE
            ponRegreso()
        } else {
            val de = antesDeRecorrer ?: return
            antesDeRecorrer = null
            rotulo.visibility = View.GONE
            // si solo se ha movido un poco, no hace falta ofrecer la vuelta
            if (kotlin.math.abs(de.pagina - vista.pagina) > CERCA) saltado(de) else ponRegreso()
        }
    }

    /** Por dónde se va mientras se recorre el documento. */
    private fun rotula() {
        val n = doc?.paginas ?: return
        findViewById<TextView>(R.id.rotulo_pagina).text = getString(R.string.pagina_de, vista.pagina + 1, n)
        // de la página que se dice, el apartado con que acaba lo que se ve de ella
        val t = apartados.getOrNull(Entrada.en(apartados, vista.pagina, 0.5f))?.titulo.orEmpty()
        findViewById<TextView>(R.id.rotulo_apartado).apply {
            text = t
            visibility = if (t.isBlank()) View.GONE else View.VISIBLE
        }
    }

    // ---- volver ----

    /** Volver cierra primero el índice, suelta lo seleccionado, deja la búsqueda y deshace el último salto. */
    private fun recoge(): Boolean {
        if (indice.abierto) cierraIndice() else if (vista.seleccion != null) vista.suelta() else if (buscando) dejaDeBuscar()
        else if (regresable) regresa() else return false
        return true
    }

    private var alVolver: Any? = null

    /** Android 13 pregunta antes de volver: hay que decirle si aquí hay algo que recoger. */
    private fun vuelve() {
        if (Build.VERSION.SDK_INT < 33) return
        val hay = indice.abierto || buscando || vista.seleccion != null || regresable
        if (hay == (alVolver != null)) return
        if (hay) {
            val f = OnBackInvokedCallback { recoge() }
            alVolver = f
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, f)
        } else {
            onBackInvokedDispatcher.unregisterOnBackInvokedCallback(alVolver as OnBackInvokedCallback)
            alVolver = null
        }
    }

    @Deprecated("Desde Android 13 lo hace [vuelve]")
    override fun onBackPressed() {
        @Suppress("DEPRECATION")
        if (!recoge()) super.onBackPressed()
    }

    override fun onKeyDown(k: Int, e: KeyEvent): Boolean {
        when {
            e.isCtrlPressed && k == KeyEvent.KEYCODE_F -> abreBusqueda(null)
            e.isCtrlPressed && k == KeyEvent.KEYCODE_A && doc != null -> vista.seleccionaTodo()
            e.isCtrlPressed && k == KeyEvent.KEYCODE_C && vista.seleccion != null -> copia()
            e.isAltPressed && k == KeyEvent.KEYCODE_DPAD_LEFT && saltos.isNotEmpty() -> regresa()
            k == KeyEvent.KEYCODE_F3 && buscando -> salta(!e.isShiftPressed)
            k == KeyEvent.KEYCODE_ESCAPE && recoge() -> Unit
            else -> return super.onKeyDown(k, e)
        }
        return true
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
        if (moviendose) modo?.hide(ActionMode.DEFAULT_HIDE_DURATION.toLong())
        modo?.invalidateContentRect()
        val t = String.format(Locale.getDefault(), "%d / %d", i + 1, n)
        if (numero.text != t) {
            numero.text = t
            ficha.text = t
            vista.contentDescription = getString(R.string.pagina_de, i + 1, n)
        }
        if (!tocandoBarra) barra.progress = i
        if (recorriendo) rotula()
        else if (regresable && kotlin.math.abs(i - llegada) > LEJOS) {
            // se ha seguido leyendo: queda en el menú
            llegada = -1
            ponRegreso()
        }
        // con los mandos fuera, el número asoma solo mientras se mueve
        val ver = if (moviendose && mandosFuera && n > 1 && !recorriendo && !regresable) 1f else 0f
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
        for (v in listOf(arriba, buscador, abajo, ficha, regreso, rotulo)) v.backgroundTintList = pildora
        val letras = listOf(findViewById(R.id.nombre), numero, ficha, campo, cuenta, regreso, findViewById(R.id.rotulo_pagina), findViewById(R.id.rotulo_apartado))
        for (v in letras) v.setTextColor(sobre)
        indice.viste(si)
        campo.setHintTextColor(sobre and 0xFFFFFF or (0xB0 shl 24))
        val botones = intArrayOf(R.id.atras, R.id.ver_indice, R.id.buscar, R.id.mas, R.id.noche, R.id.no_buscar, R.id.anterior, R.id.siguiente)
        for (v in botones) findViewById<ImageButton>(v).imageTintList = ColorStateList.valueOf(sobre)
        barra.progressTintList = acento
        barra.thumbTintList = acento
        theme.applyStyle(if (si || resources.getBoolean(R.bool.oscuro)) R.style.Oscuro else R.style.Claro, true)
        Barras.claras(window, !si && !resources.getBoolean(R.bool.oscuro))
    }

    private fun menu(v: View) {
        PopupMenu(this, v).apply {
            menu.add(0, 1, 0, R.string.ir_a_pagina).isEnabled = doc != null
            if (indice.hay) menu.add(0, 4, 0, R.string.indice)
            saltos.lastOrNull()?.let { menu.add(0, 5, 0, getString(R.string.volver_a, it.pagina + 1)) }
            menu.add(0, 2, 0, R.string.compartir)
            menu.add(0, 3, 0, R.string.acerca)
            setOnMenuItemClickListener {
                when (it.itemId) {
                    1 -> preguntaPagina()
                    2 -> comparte()
                    3 -> acerca()
                    4 -> abreIndice()
                    5 -> regresa()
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
            t.toLongOrNull()?.let {
                val de = aqui()
                vista.veA((it - 1).coerceIn(0, n - 1L).toInt())
                saltado(de)
            }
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

    private companion object {
        /** Lo más largo que se pasa a otra aplicación, en letras. */
        const val LARGO = 300_000

        /** Cuántos saltos se recuerdan. */
        const val SALTOS = 50

        /** Las páginas que se pueden pasar con la barra sin que cuente como un salto. */
        const val CERCA = 2

        /** Las que se pueden leer tras un salto antes de que volver deje de deshacerlo. */
        const val LEJOS = 5
    }
}
