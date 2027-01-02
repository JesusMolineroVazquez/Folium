package es.folium.lector

import android.app.Activity
import android.app.ActivityManager
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ActivityNotFoundException
import android.content.ComponentName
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
import android.os.SystemClock
import android.print.PrintManager
import android.text.Editable
import android.text.TextWatcher
import android.view.ActionMode
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.PopupMenu
import android.widget.SeekBar
import android.widget.Switch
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
    private lateinit var indice: Panel
    private lateinit var formas: View
    private lateinit var apuntes: Apuntes
    private val aqui = Handler(Looper.getMainLooper())

    private lateinit var edicion: Edicion

    var uri: Uri? = null
        private set
    var nombre = ""
        private set
    var doc: Documento? = null
        private set

    /** La contraseña, para volver a abrirlo cuando se guarda en otro sitio. */
    private var clave: String? = null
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
        abajo.visibility = if (doc != null && !edicion.dibujando) se else View.INVISIBLE
    }

    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        recientes = Recientes(this)
        apuntes = Apuntes(this)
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
        formas = findViewById(R.id.formas)
        val alIndice = { d: Destino ->
            cierraIndice()
            sigue(d)
        }
        val aPagina = { i: Int ->
            cierraIndice()
            vaA(i)
        }
        indice = Panel(findViewById(R.id.indice), vista, alIndice, aPagina, ::nombraMarca, { q -> pon(marcas - q) }, listas)
        abajo.visibility = View.INVISIBLE
        edicion = Edicion(this, vista)

        val aire = resources.getDimensionPixelSize(R.dimen.aire)
        Barras.alCambiar(findViewById(R.id.raiz)) { q, teclado ->
            val mandos = resources.getDimensionPixelSize(R.dimen.mandos)
            libre = q
            margenes()
            margen(findViewById(R.id.pinceles), q.left + aire, 0, q.right + aire, q.bottom + aire)
            margen(arriba, q.left + aire, q.top + aire / 2, q.right + aire, 0)
            vista.teclado = teclado
            margen(buscador, q.left + aire, q.top + aire / 2, q.right + aire, 0)
            margen(abajo, q.left + aire, 0, q.right + aire, q.bottom + aire)
            margen(ficha, 0, 0, 0, q.bottom + aire)
            // por encima de los mandos de abajo, estén o no
            for (v in listOf(regreso, rotulo)) margen(v, q.left + aire, 0, q.right + aire, q.bottom + 2 * aire + mandos)
            // en pantallas grandes, la ficha no se estira
            val lado = (resources.displayMetrics.widthPixels - q.left - q.right - resources.getDimensionPixelSize(R.dimen.ficha)).coerceAtLeast(2 * aire) / 2
            margen(formas, q.left + lado, q.top + aire, q.right + lado, q.bottom + aire)
            val cabe = resources.displayMetrics.widthPixels > 2 * resources.getDimensionPixelSize(R.dimen.indice)
            findViewById<View>(R.id.indice).apply {
                setPadding(q.left, q.top, if (cabe) 0 else q.right, 0)
                layoutParams = layoutParams.apply {
                    width = if (cabe) resources.getDimensionPixelSize(R.dimen.indice) + q.left else ViewGroup.LayoutParams.MATCH_PARENT
                }
            }
            findViewById<View>(R.id.renglones).setPadding(0, 0, 0, q.bottom + aire)
            findViewById<View>(R.id.marcadores).setPadding(0, 0, 0, q.bottom + aire)
            findViewById<View>(R.id.apuntadas).setPadding(0, 0, 0, q.bottom + aire)
            findViewById<View>(R.id.paginas).apply { setPadding(paddingLeft, 0, paddingRight, q.bottom + aire) }
        }

        vista.alTocar = { if (edicion.dibujando) Unit else if (enFormas) cierraFormas() else if (indice.abierto) cierraIndice() else if (buscando) teclado(false) else mandos(mandosFuera) }
        vista.alSeguir = ::sigue
        vista.alRecorrer = ::recorre
        regreso.setOnClickListener { regresa() }
        findViewById<View>(R.id.ver_indice).setOnClickListener { if (indice.abierto) cierraIndice() else abreIndice() }
        findViewById<View>(R.id.cerrar_indice).setOnClickListener { cierraIndice() }
        vista.alMover = ::seMueve
        findViewById<View>(R.id.marcar).setOnClickListener { marca() }
        preparaFormas()
        preparaSeleccion()
        preparaBusqueda()
        val cambiada = vista.alCambiar
        vista.alCambiar = {
            cambiada?.invoke()
            indice.cambiado()
        }
        vista.alTrabajar = { si ->
            // lo que se dibuja en un momento no necesita aviso
            aqui.removeCallbacks(avisaTrabajo)
            if (si) aqui.postDelayed(avisaTrabajo, 400) else trabajo.visibility = View.GONE
        }
        findViewById<View>(R.id.atras).setOnClickListener { if (edicion.dibujando) edicion.cierra() else edicion.deja(::finish) }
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
        edicion.apunta()
        dejaDeBuscar()
        setIntent(i)
        empieza(i)
    }

    override fun onPause() {
        guarda()
        super.onPause()
    }

    // ---- la pantalla encendida ----

    private val apaga = Runnable { window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }

    /** Mientras se lee, la pantalla no se apaga. Si nadie la toca en un buen rato, se vuelve a lo que diga el teléfono. */
    private fun enciende() {
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        aqui.removeCallbacks(apaga)
        aqui.postDelayed(apaga, LEYENDO)
    }

    override fun onUserInteraction() {
        super.onUserInteraction()
        enciende()
    }

    override fun onStart() {
        super.onStart()
        enciende()
        vista.invalidate()
    }

    override fun onStop() {
        edicion.apunta()
        vista.descansa()
        super.onStop()
    }

    override fun onDestroy() {
        aqui.removeCallbacksAndMessages(null)
        vista.quita()
        puestas?.cierra()
        doc?.cierra()
        super.onDestroy()
    }

    /** Lo que tapan las barras del sistema. */
    private var libre = Rect()

    fun margenes() {
        val aire = resources.getDimensionPixelSize(R.dimen.aire)
        val mandos = resources.getDimensionPixelSize(R.dimen.mandos)
        // con la barra de dibujar, que es más alta, el final también se ve
        vista.margenes(libre.left, libre.top, libre.right, libre.bottom, mandos + aire, mandos * edicion.filas + 2 * aire)
    }

    /** Se pone o se quita la barra de dibujar. */
    fun barras() {
        val si = edicion.dibujando
        findViewById<View>(R.id.pinceles).visibility = if (si) View.VISIBLE else View.GONE
        if (si) {
            cierraFormas()
            cierraIndice()
            dejaDeBuscar()
            if (mandosFuera) mandos(true)
        }
        margenes()
        coloca()
        vuelve()
    }

    /** Se está haciendo algo que tarda. */
    fun trabaja(si: Boolean) {
        aqui.removeCallbacks(avisaTrabajo)
        if (si) aqui.postDelayed(avisaTrabajo, 300) else trabajo.visibility = View.GONE
    }

    private fun margen(v: View, l: Int, t: Int, r: Int, b: Int) {
        v.layoutParams = (v.layoutParams as FrameLayout.LayoutParams).apply { setMargins(l, t, r, b) }
    }

    private val avisaTrabajo = Runnable { trabajo.visibility = View.VISIBLE }

    // ---- abrir ----

    private fun empieza(i: Intent, clave: String? = null) {
        val u = i.data ?: @Suppress("DEPRECATION") i.getParcelableExtra(Intent.EXTRA_STREAM)
        if (u == null) {
            finish()
            return
        }
        edicion.cierra()
        vista.quita()
        doc?.cierra()
        doc = null
        edicion.alDia()
        olvidaSaltos()
        puestas?.cierra()
        puestas = null
        indice.olvida()
        indice.pon(emptyList())
        cierraIndice()
        cierraFormas()
        marcas = emptyList()
        uri = u
        nombre = u.lastPathSegment?.substringAfterLast('/')?.takeIf { it.endsWith(".pdf", true) } ?: "PDF"
        titulo()
        abre(u, clave)
    }

    private fun titulo() {
        findViewById<TextView>(R.id.nombre).text = nombre.removeSuffix(".pdf")
        title = nombre
    }

    private fun abre(u: Uri, clave: String?) {
        aqui.postDelayed(avisaTrabajo, 400)
        thread {
            val r = runCatching {
                val n = Ficheros.nombre(this, u)
                n to Documento.abre(Ficheros.abre(this, u), clave)
            }
            aqui.post {
                aqui.removeCallbacks(avisaTrabajo)
                trabajo.visibility = View.GONE
                r.onSuccess { (n, d) ->
                    if (isDestroyed || uri != u) {
                        d.cierra()
                    } else {
                        if (n != null) nombre = n
                        abierto(u, d, clave)
                    }
                }.onFailure { if (!isDestroyed && uri == u) noAbre(u, it, clave) }
            }
        }
    }

    private fun abierto(u: Uri, d: Documento, clave: String?) {
        val conClave = clave != null
        this.conClave = conClave
        this.clave = clave
        doc = d
        titulo()
        val antes = recientes.de(u) ?: recientes.parecido(nombre, d.paginas)
        barra.max = d.paginas - 1
        barra.visibility = if (d.paginas > 1) View.VISIBLE else View.INVISIBLE
        val suyo = apuntes.de(u, nombre, d.paginas)
        val marca = antes?.takeIf { it.pagina < d.paginas }?.let { VistaPdf.Marca(it.pagina, it.parte) }
        vista.pon(d, marca, antes?.lupa, recientes.forma.copy(recorta = suyo.recorta, giro = suyo.giro))
        marcas = suyo.marcas.filter { it.pagina < d.paginas }
        ponMarcas()
        edicion.abierto(d)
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
            aqui.post { if (doc === d) vista.mide(m) }
            val q = d.con { Motor.capas(it) }?.let { Capa.lee(String(it, Charsets.UTF_8)) }.orEmpty()
            if (q.isNotEmpty()) aqui.post { if (doc === d) indice.capas(q) }
            val v = d.con { Motor.indice(it) }?.let { Entrada.lee(String(it, Charsets.UTF_8)) } ?: return@thread
            aqui.post {
                if (doc === d && v.isNotEmpty()) {
                    indice.pon(v)
                    apartados = v
                }
            }
        }
        portada(u, d, false)
        if (!nuestro(u)) thread {
            // lo que presta otra aplicación deja de estar en cuanto se cierra: se guarda una copia para volver a él
            val f = recientes.copia(u, nombre)
            aqui.post { if (f != null && doc === d && uri == u) recientes.adopta(u, f) else f?.parentFile?.deleteRecursively() }
        }
    }

    /** Se podrá volver a abrir otro día tal como está. */
    private fun nuestro(u: Uri) = u.scheme == "file" || contentResolver.persistedUriPermissions.any { it.uri == u && it.isReadPermission }

    /** Es la copia que guardó Folium de lo que le prestó otra aplicación. */
    val prestado get() = uri?.let(recientes::esCopia) == true

    /** La que se ve en la lista. Tras guardar hay que hacerla [otra] vez. */
    fun portada(u: Uri, d: Documento, otra: Boolean) {
        val donde = recientes.portada(u)
        // lo que se guarda con contraseña no se deja a la vista
        if (conClave) donde.delete()
        else if (otra || !donde.exists()) vista.luego { l, s -> portada(l, s, d.primera, donde) }
    }

    /** Falso si no ha dado tiempo a dibujarla. */
    private fun portada(l: Long, s: Long, m: FloatArray, donde: File): Boolean {
        val w = 288
        val h = (w * m[1] / m[0]).toInt().coerceIn(1, 4 * w)
        val b = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        if (!Motor.dibuja(l, s, s, b, 0, w.toDouble(), h.toDouble(), 0, 0, w, h, false, 0, 0, 0, 0, 0)) return false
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
            pregunta(R.string.clave, getString(if (clave == null) R.string.clave_pide else R.string.clave_mal), true, { finish() }) { abre(u, it) }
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

    /** Lo que había abierto ya está en otro fichero: se abre por donde se iba, con sus marcadores. */
    fun sigueCon(u: Uri) {
        val d = doc ?: return
        guarda()
        val n = Ficheros.nombre(this, u) ?: nombre
        guarda(u, n)
        apuntes.apunta(u, n, d.paginas, Apuntes.Apunte(vista.forma.giro, vista.forma.recorta, marcas))
        dejaDeBuscar()
        val i = Intent(Intent.ACTION_VIEW, u, this, Lector::class.java)
        setIntent(i)
        empieza(i, clave)
    }

    private fun guarda() {
        guarda(uri ?: return, nombre)
    }

    private fun guarda(u: Uri, nombre: String) {
        val d = doc ?: return
        val m = vista.marca()
        // se vuelve a lo que hay arriba de la pantalla, pero se enseña la página que se está leyendo
        recientes.apunta(Recientes.Uno(u, nombre, m.pagina, m.parte, vista.pagina, d.paginas, nuestro(u), vista.lupa()))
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
            val v = intArrayOf(R.string.copiar, R.string.resaltar, R.string.subrayar, R.string.tachar, R.string.todo, R.string.compartir, R.string.buscar)
            for ((i, t) in v.withIndex()) {
                menu.add(0, t, i, t).setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM or MenuItem.SHOW_AS_ACTION_WITH_TEXT)
            }
            return true
        }

        override fun onPrepareActionMode(m: ActionMode, menu: Menu) = false

        override fun onActionItemClicked(m: ActionMode, i: MenuItem): Boolean {
            when (i.itemId) {
                R.string.copiar -> copia()
                R.string.resaltar -> edicion.marca(Nota.RESALTADO)
                R.string.subrayar -> edicion.marca(Nota.SUBRAYADO)
                R.string.tachar -> edicion.marca(Nota.TACHADO)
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
        cuenta.setOnClickListener { if (hayResultados) abreIndice(Panel.RESULTADOS) }
        campo.addTextChangedListener(object : TextWatcher {
            override fun beforeTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
            override fun onTextChanged(s: CharSequence, a: Int, b: Int, c: Int) = Unit
            override fun afterTextChanged(s: Editable) {
                aqui.removeCallbacks(busca)
                if (!buscando) return
                if (s.isBlank()) cuenta("")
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
        cuenta("")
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
        cuenta(t, total > 0)
        // leerlos todos cada vez que aparece uno más sería mucho leer
        val ahora = SystemClock.uptimeMillis()
        if (total > 0 && total != listados && (fin || ahora - listado > 400)) {
            listados = total
            listado = ahora
            indice.resultados(true)
        }
    }

    private var hayResultados = false
    private var listados = 0
    private var listado = 0L

    /** Lo que dice de la búsqueda; si hay [resultados], al tocarlo salen todos. */
    private fun cuenta(t: String, resultados: Boolean = false) {
        if (cuenta.text != t) cuenta.text = t
        if (!resultados) {
            listados = 0
            if (hayResultados) indice.resultados(false)
        }
        if (hayResultados == resultados) return
        hayResultados = resultados
        cuenta.setCompoundDrawablesRelativeWithIntrinsicBounds(if (resultados) R.drawable.en_lista else 0, 0, 0, 0)
        cuenta.isClickable = resultados
        cuenta.contentDescription = null
    }

    // ---- las listas del panel ----

    /** Lo que hay puesto en las páginas: solo se lee si se pide. */
    private var puestas: Puestas? = null

    private val listas = object : Panel.Quien {
        override fun pideNotas() {
            val d = doc ?: return
            (puestas ?: Puestas(d, indice::notas).also { puestas = it }).mira()
        }

        override fun ve(p: Puesta) = lleva { vista.ensena(p.pagina, p.caja, p.id) }
        override fun hallazgos() = vista.hallazgos()
        override fun ve(h: Hallazgo) = lleva {
            vista.ve(h)
            desde = h.pagina
        }

        private fun lleva(f: () -> Unit) {
            cierraIndice()
            val de = aqui()
            f()
            if (vista.pagina != de.pagina) saltado(de)
        }

        override fun pon(c: Capa, si: Boolean) {
            val d = doc ?: return
            if (d.con { Motor.ponCapa(it, c.id, si) } != true) return
            vista.relee()
            indice.capas(d.con { Motor.capas(it) }?.let { Capa.lee(String(it, Charsets.UTF_8)) }.orEmpty())
            if (buscando) aqui.post(busca)
        }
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

    private fun vaA(i: Int) {
        val de = aqui()
        vista.veA(i)
        saltado(de)
    }

    private fun aqui() = Salto(vista.marca(), vista.pagina)

    private fun abreIndice(cual: Int? = null) {
        if (doc == null) return
        teclado(false)
        cierraFormas()
        vista.suelta()
        val (i, y) = vista.cabeza()
        indice.abre(i, y, cual)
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

    /** Volver cierra primero lo que esté abierto, suelta lo seleccionado, deja la búsqueda y deshace el último salto. */
    private fun recoge(): Boolean {
        if (enFormas) cierraFormas() else if (indice.abierto) cierraIndice() else if (vista.seleccion != null) vista.suelta()
        else if (vista.pluma?.figuras?.viva != null) vista.pluma?.figuras?.deja()
        else if (vista.pluma?.elegida != null) vista.pluma?.suelta() else if (edicion.dibujando) edicion.cierra() else if (esperaToque) edicion.cierra()
        else if (buscando) dejaDeBuscar() else if (regresable) regresa() else if (edicion.sinGuardar) edicion.deja(::finish) else return false
        return true
    }

    private val esperaToque get() = (vista.pluma?.util ?: Util.NADA) != Util.NADA
    private var alVolver: Any? = null

    /** Android 13 pregunta antes de volver: hay que decirle si aquí hay algo que recoger. */
    fun vuelve() {
        if (Build.VERSION.SDK_INT < 33) return
        val hay = enFormas || indice.abierto || buscando || vista.seleccion != null || regresable || vista.pluma?.elegida != null || edicion.dibujando || esperaToque || edicion.sinGuardar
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
            e.isCtrlPressed && k == KeyEvent.KEYCODE_D && doc != null -> marca()
            e.isCtrlPressed && k == KeyEvent.KEYCODE_P && doc != null -> imprime()
            e.isCtrlPressed && k == KeyEvent.KEYCODE_S && doc != null -> if (e.isShiftPressed) edicion.guardaCopia() else if (edicion.sinGuardar) edicion.guarda()
            e.isCtrlPressed && k == KeyEvent.KEYCODE_Z -> edicion.deshace(!e.isShiftPressed)
            e.isCtrlPressed && k == KeyEvent.KEYCODE_Y -> edicion.deshace(false)
            e.isCtrlPressed && k == KeyEvent.KEYCODE_R && doc != null -> gira(if (e.isShiftPressed) 3 else 1)
            k == KeyEvent.KEYCODE_F3 && buscando -> salta(!e.isShiftPressed)
            k == KeyEvent.KEYCODE_ESCAPE && recoge() -> Unit
            else -> return super.onKeyDown(k, e)
        }
        return true
    }

    // ---- marcadores ----

    private var marcas = emptyList<Marcador>()

    private fun ponMarcas() {
        vista.marcadas = marcas.mapTo(HashSet()) { it.pagina }
        indice.marcadores(marcas)
        ponCinta()
    }

    private fun pon(v: List<Marcador>) {
        marcas = v.sortedBy { it.pagina }
        ponMarcas()
        apunta()
    }

    private fun apunta() {
        val u = uri ?: return
        val d = doc ?: return
        apuntes.apunta(u, nombre, d.paginas, Apuntes.Apunte(vista.forma.giro, vista.forma.recorta, marcas))
    }

    /** Marca la página que se lee o, si ya lo está, la deja como estaba. Se llama como el apartado en que está. */
    private fun marca() {
        if (doc == null) return
        val i = vista.pagina
        val t = apartados.getOrNull(Entrada.en(apartados, i, 0.5f))?.titulo?.trim().orEmpty()
        pon(marcas.filter { it.pagina !in vista.juntas }.takeIf { it.size < marcas.size } ?: (marcas + Marcador(i, t)))
        vista.performHapticFeedback(android.view.HapticFeedbackConstants.CONTEXT_CLICK)
    }

    private fun nombraMarca(m: Marcador) =
        pregunta(R.string.nombre_marcador, null, false, null, getString(R.string.pagina_n, m.pagina + 1), m.nombre) { t ->
            pon(marcas.map { if (it.pagina == m.pagina) it.copy(nombre = t.trim()) else it })
        }

    /** La cinta de los mandos, llena si la página está marcada. */
    private fun ponCinta() {
        val si = marcas.any { it.pagina in vista.juntas }
        findViewById<ImageButton>(R.id.marcar).apply {
            if (tag == si) return
            tag = si
            setImageResource(if (si) R.drawable.marcador_si else R.drawable.marcador)
            contentDescription = getString(if (si) R.string.desmarcar else R.string.marcar)
        }
    }

    // ---- cómo se ve ----

    private val enFormas get() = formas.visibility == View.VISIBLE && formas.tag != null
    private val segmentos = intArrayOf(R.id.seguidas, R.id.de_una, R.id.al_ancho, R.id.entera)

    private fun preparaFormas() {
        fun toca(v: Int, f: (Forma) -> Forma) = findViewById<View>(v).setOnClickListener { cambia(f(vista.forma)) }
        toca(R.id.seguidas) { it.copy(deUna = false) }
        toca(R.id.de_una) { it.copy(deUna = true) }
        toca(R.id.al_ancho) { it.copy(entera = false) }
        toca(R.id.entera) { it.copy(entera = true) }
        toca(R.id.doble) { it.copy(doble = !it.doble) }
        toca(R.id.portada_aparte) { it.copy(portada = !it.portada) }
        toca(R.id.recortar) { it.copy(recorta = !it.recorta) }
        findViewById<View>(R.id.girar_izquierda).setOnClickListener { gira(3) }
        findViewById<View>(R.id.girar_derecha).setOnClickListener { gira(1) }
        findViewById<View>(R.id.completa).setOnClickListener {
            cierraFormas()
            if (buscando) dejaDeBuscar()
            mandos(false)
        }
    }

    private fun gira(n: Int) = cambia(vista.forma.copy(giro = (vista.forma.giro + n) % 4))

    private fun cambia(f: Forma) {
        vista.pon(f)
        recientes.forma = f
        apunta()
        ponFormas()
        seMueve(vista.pagina, false)
    }

    /** Pone la ficha como está lo que se ve. */
    private fun ponFormas() {
        val f = vista.forma
        val si = vista.noche
        val sobre = getColor(if (si) R.color.sobre_noche else R.color.sobre)
        val acento = getColor(if (si) R.color.tirador_noche else R.color.primario)
        segmentos.zip(listOf(!f.deUna, f.deUna, !f.entera, f.entera)).forEach { (i, puesto) ->
            findViewById<TextView>(i).apply {
                isSelected = puesto
                backgroundTintList = ColorStateList.valueOf(if (puesto) acento else 0)
                setTextColor(if (!puesto) sobre else getColor(if (si) R.color.indice_noche else R.color.sobre_primario))
            }
        }
        for ((i, puesto) in listOf(R.id.doble to f.doble, R.id.portada_aparte to f.portada, R.id.recortar to f.recorta)) {
            findViewById<Switch>(i).apply {
                isChecked = puesto
                setTextColor(sobre)
                thumbTintList = ColorStateList.valueOf(if (puesto) acento else if (si) 0xFF8A908D.toInt() else 0xFFFAFAFA.toInt())
                trackTintList = ColorStateList.valueOf(if (puesto) acento else if (si) 0xFF8A908D.toInt() else 0xFF6F7975.toInt())
            }
        }
        findViewById<View>(R.id.portada_aparte).visibility = if (f.doble) View.VISIBLE else View.GONE
        for (i in intArrayOf(R.id.titulo_formas, R.id.titulo_girar, R.id.completa)) findViewById<TextView>(i).setTextColor(sobre)
        for (i in intArrayOf(R.id.girar_izquierda, R.id.girar_derecha)) findViewById<ImageButton>(i).imageTintList = ColorStateList.valueOf(sobre)
        formas.backgroundTintList = ColorStateList.valueOf(getColor(if (si) R.color.pildora_noche else R.color.superficie_alta))
    }

    private fun abreFormas() {
        if (doc == null) return
        teclado(false)
        ponFormas()
        formas.tag = true
        formas.visibility = View.VISIBLE
        formas.alpha = 0f
        formas.translationY = 24 * resources.displayMetrics.density
        formas.animate().alpha(1f).translationY(0f).setDuration(180).withEndAction(null)
        vuelve()
    }

    private fun cierraFormas() {
        if (!enFormas) return
        formas.tag = null
        formas.animate().alpha(0f).translationY(24 * resources.displayMetrics.density).setDuration(130).withEndAction { formas.visibility = View.GONE }
        vuelve()
    }

    // ---- mandos ----

    private fun mandos(si: Boolean) {
        mandosFuera = !si
        if (si) {
            arriba.visibility = View.VISIBLE
            if (doc != null && !edicion.dibujando) abajo.visibility = View.VISIBLE
            ficha.animate().alpha(0f)
        }
        Barras.enseña(window, si)
        asoma.ve(if (si) 1.0 else 0.0)
    }

    private fun seMueve(i: Int, moviendose: Boolean) {
        val n = doc?.paginas ?: return
        if (moviendose) modo?.hide(ActionMode.DEFAULT_HIDE_DURATION.toLong())
        modo?.invalidateContentRect()
        edicion.seMueve(moviendose)
        val j = vista.juntas
        val t = if (j.first == j.last) String.format(Locale.getDefault(), "%d / %d", i + 1, n)
        else String.format(Locale.getDefault(), "%d-%d / %d", j.first + 1, j.last + 1, n)
        if (numero.text != t) {
            numero.text = t
            ficha.text = t
            vista.contentDescription = getString(R.string.pagina_de, i + 1, n)
        }
        ponCinta()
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
        cuenta.compoundDrawableTintList = ColorStateList.valueOf(sobre)
        indice.viste(si)
        ponFormas()
        edicion.alDia()
        campo.setHintTextColor(sobre and 0xFFFFFF or (0xB0 shl 24))
        val botones = intArrayOf(R.id.atras, R.id.ver_indice, R.id.buscar, R.id.mas, R.id.guardar, R.id.anotar, R.id.marcar, R.id.noche, R.id.no_buscar, R.id.anterior, R.id.siguiente)
        for (v in botones) findViewById<ImageButton>(v).imageTintList = ColorStateList.valueOf(sobre)
        barra.progressTintList = acento
        barra.thumbTintList = acento
        theme.applyStyle(if (si || resources.getBoolean(R.bool.oscuro)) R.style.Oscuro else R.style.Claro, true)
        Barras.claras(window, !si && !resources.getBoolean(R.bool.oscuro))
    }

    private fun menu(v: View) {
        PopupMenu(Temas.de(this, vista.noche), v).apply {
            val hay = doc != null
            menu.add(0, 6, 0, R.string.como_se_ve).isEnabled = hay
            menu.add(0, 1, 0, R.string.ir_a_pagina).isEnabled = hay
            menu.add(0, 4, 0, R.string.marcadores).isEnabled = hay
            saltos.lastOrNull()?.let { menu.add(0, 5, 0, getString(R.string.volver_a, it.pagina + 1)) }
            menu.add(0, 11, 0, R.string.organizar).isEnabled = hay
            menu.add(0, 9, 0, R.string.firmar_menu).isEnabled = hay
            menu.add(0, 10, 0, R.string.guardar_como).isEnabled = hay
            menu.add(0, 2, 0, R.string.compartir_pdf)
            menu.add(0, 7, 0, R.string.compartir_pagina).isEnabled = hay
            menu.add(0, 8, 0, R.string.imprimir).isEnabled = hay
            menu.add(0, 3, 0, R.string.acerca)
            setOnMenuItemClickListener {
                when (it.itemId) {
                    1 -> preguntaPagina()
                    2 -> comparte()
                    3 -> acerca()
                    4 -> abreIndice(Panel.MARCADORES)
                    5 -> regresa()
                    6 -> abreFormas()
                    7 -> compartePagina()
                    8 -> imprime()
                    9 -> edicion.menuFirmar()
                    10 -> edicion.guardaCopia()
                    11 -> doc?.let { Paginas.abre(this@Lector, it, uri, nombre) }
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

    private fun envia(u: Uri, tipo: String) {
        val i = Intent(Intent.ACTION_SEND).setType(tipo).putExtra(Intent.EXTRA_STREAM, u).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        i.clipData = ClipData.newRawUri(nombre, u)
        try {
            // a nosotros mismos no hace falta
            startActivity(Intent.createChooser(i, null).putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, arrayOf(ComponentName(this, Lector::class.java))))
        } catch (e: ActivityNotFoundException) {
            Toast.makeText(this, R.string.no_se_puede, Toast.LENGTH_SHORT).show()
        }
    }

    private fun comparte() {
        val u = uri ?: return
        // con cambios sin guardar, lo que se comparte es lo que se ve
        val cambiado = edicion.sinGuardar
        if (u.scheme == "content" && !cambiado) {
            try {
                return envia(u, "application/pdf")
            } catch (_: SecurityException) {
                // lo que nos prestó otra aplicación puede que no se deje volver a prestar: entonces, una copia
            }
        }
        prepara("application/pdf") {
            val n = if (nombre.endsWith(".pdf", true)) nombre else "$nombre.pdf"
            val f = Prestamos.nuevo(this, n)
            if (cambiado) edicion.copiaEn(f) else ParcelFileDescriptor.AutoCloseInputStream(Ficheros.abre(this, u)).use { e ->
                // se lee de otro sitio que el documento abierto, así que empieza por el principio
                FileOutputStream(f).use { e.copyTo(it) }
            }
            f
        }
    }

    /** La página que se está leyendo, entera y como se ve de girada. */
    private fun compartePagina() {
        val d = doc ?: return
        val i = vista.pagina
        val giro = vista.forma.giro
        prepara("image/png") {
            val s = Motor.senal()
            val b = try {
                d.con { Impresion.foto(it, s, i, giro).first } ?: throw IOException()
            } finally {
                Motor.suelta(s)
            }
            Prestamos.nuevo(this, "${nombre.removeSuffix(".pdf")} - ${i + 1}.png").also { f ->
                FileOutputStream(f).use { b.compress(Bitmap.CompressFormat.PNG, 100, it) }
            }
        }
    }

    /** Hace un fichero en segundo plano y, cuando está, lo comparte. */
    private fun prepara(tipo: String, haz: () -> File) {
        aqui.postDelayed(avisaTrabajo, 300)
        thread {
            val f = try {
                haz()
            } catch (e: Exception) {
                null
            } catch (e: OutOfMemoryError) {
                null
            }
            aqui.post {
                aqui.removeCallbacks(avisaTrabajo)
                trabajo.visibility = View.GONE
                if (isDestroyed) return@post
                if (f == null) Toast.makeText(this, R.string.no_se_comparte, Toast.LENGTH_SHORT).show() else envia(Prestamos.uri(f), tipo)
            }
        }
    }

    private var conClave = false

    private fun imprime() {
        val d = doc ?: return
        val u = uri ?: return
        val n = if (nombre.endsWith(".pdf", true)) nombre else "$nombre.pdf"
        try {
            getSystemService(PrintManager::class.java).print(n, Impresion(n, d, conClave, getString(R.string.no_se_imprime)) { paraImprimir(u) }, null)
        } catch (e: RuntimeException) {
            Toast.makeText(this, R.string.no_se_imprime, Toast.LENGTH_SHORT).show()
        }
    }

    /** El fichero, con los cambios que no se hayan guardado. */
    private fun paraImprimir(u: Uri): ParcelFileDescriptor {
        if (!edicion.sinGuardar) return Ficheros.abre(this, u)
        val t = File.createTempFile("imprimir", ".pdf", cacheDir)
        try {
            edicion.copiaEn(t)
            return ParcelFileDescriptor.open(t, ParcelFileDescriptor.MODE_READ_ONLY)
        } finally {
            // abierto sigue valiendo aunque ya no tenga nombre
            t.delete()
        }
    }

    @Deprecated("La forma nueva pide una biblioteca entera para lo mismo")
    override fun onActivityResult(cual: Int, como: Int, i: Intent?) = edicion.vuelto(cual, if (como == RESULT_OK) i?.data else null)

    private fun preguntaPagina() {
        val n = doc?.paginas ?: return
        pregunta(R.string.ir_a_pagina, null, false, null, getString(R.string.de_una_a, n)) { t ->
            t.toLongOrNull()?.let {
                vaA((it - 1).coerceIn(0, n - 1L).toInt())
            }
        }
    }

    private companion object {
        /** Lo más largo que se pasa a otra aplicación, en letras. */
        const val LARGO = 300_000

        /** Lo que dura la pantalla encendida sin tocarla: una página de las densas lleva unos minutos. */
        const val LEYENDO = 15 * 60_000L

        /** Cuántos saltos se recuerdan. */
        const val SALTOS = 50

        /** Las páginas que se pueden pasar con la barra sin que cuente como un salto. */
        const val CERCA = 2

        /** Las que se pueden leer tras un salto antes de que volver deje de deshacerlo. */
        const val LEJOS = 5
    }
}
