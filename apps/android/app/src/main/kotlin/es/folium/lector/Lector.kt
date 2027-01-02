package es.folium.lector

import android.app.Activity
import android.app.ActivityManager
import android.app.AlertDialog
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ActivityNotFoundException
import android.content.ComponentName
import android.content.Intent
import android.content.res.Configuration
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
import android.view.ActionMode
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.WindowManager
import android.widget.FrameLayout
import android.widget.Toast
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import es.folium.lector.ui.Barras
import es.folium.lector.ui.Buscador
import es.folium.lector.ui.Catalogo
import es.folium.lector.ui.Estado
import es.folium.lector.ui.Interfaz
import es.folium.lector.ui.Panel
import es.folium.lector.ui.Quien
import es.folium.lector.ui.Sitio
import es.folium.lector.ui.Tarea
import es.folium.lector.ui.Temas
import es.folium.lector.ui.pregunta
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.util.Locale
import kotlin.concurrent.thread

/** Un documento abierto. Las barras que tiene encima son cosa de [Interfaz]: aquí se dice qué se puede pedir y se hace lo que piden. */
class Lector : Activity(), Quien {
    private lateinit var recientes: Recientes
    private lateinit var vista: VistaPdf
    private lateinit var ui: Interfaz
    private lateinit var panel: Panel
    private lateinit var apuntes: Apuntes
    private lateinit var edicion: Edicion
    private val aqui = Handler(Looper.getMainLooper())

    var uri: Uri? = null
        private set
    var nombre = ""
        private set
    var doc: Documento? = null
        private set

    /** La contraseña, para volver a abrirlo cuando se guarda en otro sitio. */
    private var clave: String? = null

    /** Lo que se está haciendo. */
    private var tarea = Tarea.LEER

    /** Leyendo a pantalla completa. */
    private var mandosFuera = false

    /** De 0, los mandos fuera de la pantalla, a 1. */
    private var fuera = 1f
    private val asoma = Muelle(1.0) { v ->
        fuera = v.toFloat()
        ui.asoma(fuera)
    }

    /** Con los colores de lo que se ve, aunque el teléfono vaya con los otros. */
    private val tema get() = Temas.de(this, vista.noche)

    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        recientes = Recientes(this)
        apuntes = Apuntes(this)
        val memoria = ActivityManager.MemoryInfo().also { getSystemService(ActivityManager::class.java).getMemoryInfo(it) }
        Motor.limita((memoria.totalMem / 4).coerceIn(512L shl 20, if (Process.is64Bit()) 2L shl 30 else 512L shl 20))
        Barras.deBordeABorde(window)
        setContentView(R.layout.lector)
        vista = findViewById(R.id.vista)
        vista.noche = recientes.noche
        edicion = Edicion(this, vista)
        viste()
        Barras.alCambiar(findViewById(R.id.raiz)) { q, t ->
            libre = q
            teclado = t
            vista.teclado = t
            ui.margenes(q, t)
            margenes()
        }
        vista.alTocar = { if (tarea == Tarea.LEER) mandos(mandosFuera) }
        vista.alSeguir = ::sigue
        vista.alRecorrer = ::recorre
        vista.alMover = ::seMueve
        vista.alBuscar = ::encontrado
        preparaSeleccion()
        val cambiada = vista.alCambiar
        vista.alCambiar = {
            cambiada?.invoke()
            panel.cambiado()
        }
        vista.alTrabajar = { si ->
            // lo que se dibuja en un momento no necesita aviso
            aqui.removeCallbacks(avisaTrabajo)
            if (si) aqui.postDelayed(avisaTrabajo, 400) else ui.trabaja(false)
        }
        empieza(intent)
    }

    /** Hace las barras, de día o de noche, y deja en ellas lo que hubiera. */
    private fun viste() {
        val oscuro = vista.noche || resources.getBoolean(R.bool.oscuro)
        val t = tema
        ui = Interfaz(t, findViewById(R.id.mandos), this, alBuscar, true, Catalogo.mas)
        panel = Panel(t, vista, enPanel)
        panel.pon(apartados)
        panel.marcadores(marcas)
        panel.capas(capas)
        ui.margenes(libre, teclado)
        ui.asoma(fuera)
        titulo()
        ponRegreso()
        findViewById<View>(R.id.raiz).setBackgroundColor(t.getColor(R.color.mesa))
        theme.applyStyle(if (oscuro) R.style.Oscuro else R.style.Claro, true)
        Barras.claras(window, !oscuro)
        alDia()
    }

    override fun onConfigurationChanged(c: Configuration) {
        super.onConfigurationChanged(c)
        ui.cierraTodo()
        viste()
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        guarda()
        edicion.apunta()
        ui.cierraTodo()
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

    private var teclado = 0

    private fun margenes() {
        vista.margenes(libre.left, libre.top, libre.right, libre.bottom, ui.arriba, ui.abajo)
        ui.aparta()
    }

    override fun alMedir() = margenes()

    /** Se está haciendo algo que tarda. */
    fun trabaja(si: Boolean) {
        aqui.removeCallbacks(avisaTrabajo)
        if (si) aqui.postDelayed(avisaTrabajo, 300) else ui.trabaja(false)
    }

    private val avisaTrabajo = Runnable { ui.trabaja(true) }

    // ---- abrir ----

    private fun empieza(i: Intent, clave: String? = null) {
        val u = i.data ?: @Suppress("DEPRECATION") i.getParcelableExtra(Intent.EXTRA_STREAM)
        if (u == null) {
            finish()
            return
        }
        val otro = doc != null
        edicion.cierra()
        ui.cierraTodo()
        vista.quita()
        doc?.cierra()
        doc = null
        tarea = Tarea.LEER
        olvidaSaltos()
        puestas?.cierra()
        puestas = null
        capas = emptyList()
        marcas = emptyList()
        // lo del que había ya no vale
        if (otro) viste()
        uri = u
        nombre = u.lastPathSegment?.substringAfterLast('/')?.takeIf { it.endsWith(".pdf", true) } ?: "PDF"
        titulo()
        abre(u, clave)
    }

    private fun titulo() {
        title = nombre
        val n = nombre.removeSuffix(".pdf")
        ui.cabecera.titula(n)
        panel.nombre = n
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
                ui.trabaja(false)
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
            if (q.isNotEmpty()) aqui.post { if (doc === d) ponCapas(q) }
            val v = d.con { Motor.indice(it) }?.let { Entrada.lee(String(it, Charsets.UTF_8)) } ?: return@thread
            aqui.post {
                if (doc === d && v.isNotEmpty()) {
                    panel.pon(v)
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
            tema.pregunta(R.string.clave, getString(if (clave == null) R.string.clave_pide else R.string.clave_mal), true, { finish() }) { abre(u, it) }
            return
        }
        val porque = when (e) {
            is SecurityException, is java.io.FileNotFoundException -> R.string.no_esta
            is Documento.NoVale -> R.string.no_vale
            else -> R.string.no_se_puede
        }
        if (porque == R.string.no_esta) recientes.olvida(u)
        AlertDialog.Builder(tema).setTitle(nombre).setMessage(porque).setPositiveButton(R.string.cerrar, null)
            .setOnDismissListener { finish() }.show()
    }

    /** Lo que había abierto ya está en otro fichero: se abre por donde se iba, con sus marcadores. */
    fun sigueCon(u: Uri) {
        val d = doc ?: return
        guarda()
        val n = Ficheros.nombre(this, u) ?: nombre
        guarda(u, n)
        apuntes.apunta(u, n, d.paginas, Apuntes.Apunte(vista.forma.giro, vista.forma.recorta, marcas))
        val seguia = tarea
        val i = Intent(Intent.ACTION_VIEW, u, this, Lector::class.java)
        setIntent(i)
        empieza(i, clave)
        // se seguía anotando, o lo que fuera
        cambia(seguia)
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
                R.string.resaltar -> edicion.marca(Util.RESALTAR)
                R.string.subrayar -> edicion.marca(Util.SUBRAYAR)
                R.string.tachar -> edicion.marca(Util.TACHAR)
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

    /** La página en que se empezó a buscar. */
    private var desde = 0
    private var hallados = emptyList<Hallazgo>()
    private var listados = 0
    private var listado = 0L
    private val busca = Runnable { vista.busca(ui.buscador.que, desde, false) }

    /** Saca el buscador, con [que] ya escrito si se dice. */
    private fun abreBusqueda(que: String? = null) {
        ui.cajon.cierra()
        vista.suelta()
        edicion.cierra()
        desde = vista.pagina
        mandos(true)
        ui.buscador.abre(que)
        vuelve()
    }

    private val alBuscar = object : Buscador.Quien {
        override fun vale(o: Orden) = o != Orden.BUSCAR && estado(o).puede
        override fun haz(o: Orden) = this@Lector.haz(o)

        override fun escrito(que: String) {
            aqui.removeCallbacks(busca)
            olvidaHallados()
            if (doc == null) return
            if (que.isNotBlank()) ui.buscador.hallado(getString(R.string.buscando), emptyList())
            // si se escribe deprisa, solo se busca lo último
            aqui.postDelayed(busca, 120)
        }

        override fun ve(i: Int) {
            hallados.getOrNull(i)?.let { h ->
                lleva { vista.ve(h) }
                desde = h.pagina
            }
        }

        override fun salta(adelante: Boolean) {
            vista.salta(adelante)
            desde = vista.pagina
        }

        override fun cerrado() {
            aqui.removeCallbacks(busca)
            olvidaHallados()
            vista.busca("", 0)
            vista.requestFocus()
            vuelve()
        }
    }

    private fun olvidaHallados() {
        hallados = emptyList()
        listados = 0
        ui.buscador.hallado("", emptyList())
        ui.buscador.cuenta("")
    }

    private fun encontrado(n: Int, total: Int, fin: Boolean) {
        if (!ui.buscador.abierto) return
        ui.buscador.cuenta(if (total > 0) getString(R.string.n_de_m, n, total) else if (fin) getString(R.string.no_hay) else "…")
        if (total == 0) return ui.buscador.hallado(getString(if (fin) R.string.no_en_el_documento else R.string.buscando), emptyList())
        // leerlos todos cada vez que aparece uno más sería mucho leer
        val ahora = SystemClock.uptimeMillis()
        if (total == listados || !fin && ahora - listado < 400) return
        listados = total
        listado = ahora
        hallados = vista.hallazgos()
        val v = hallados.map { Buscador.Sitio(it.antes + it.dice + it.luego, it.antes.length until it.antes.length + it.dice.length, getString(R.string.pagina_n, it.pagina + 1)) }
        ui.buscador.hallado(resources.getQuantityString(R.plurals.veces, total, total), v, hallados.indexOfFirst { it.pagina >= desde }.coerceAtLeast(0))
    }

    // ---- el panel ----

    /** Lo que hay puesto en las páginas: solo se lee si se pide. */
    private var puestas: Puestas? = null
    private var capas = emptyList<Capa>()

    private fun ponCapas(v: List<Capa>) {
        capas = v
        panel.capas(v)
    }

    private val enPanel = object : Panel.Quien {
        override fun ve(d: Destino) {
            ui.cajon.cierra()
            sigue(d)
        }

        override fun vaA(pagina: Int) {
            ui.cajon.cierra()
            this@Lector.vaA(pagina)
        }

        override fun nombra(m: Marcador) = nombraMarca(m)
        override fun quita(m: Marcador) = pon(marcas - m)

        override fun pideNotas() {
            val d = doc ?: return
            (puestas ?: Puestas(d) { v, suman, todas -> panel.notas(v, suman, todas) }.also { puestas = it }).mira()
        }

        override fun ve(p: Puesta) {
            ui.cajon.cierra()
            lleva { vista.ensena(p.pagina, p.caja, p.id) }
        }

        override fun pon(c: Capa, si: Boolean) {
            val d = doc ?: return
            if (d.con { Motor.ponCapa(it, c.id, si) } != true) return
            vista.relee()
            ponCapas(d.con { Motor.capas(it) }?.let { Capa.lee(String(it, Charsets.UTF_8)) }.orEmpty())
            if (ui.buscador.abierto) aqui.post(busca)
        }
    }

    private fun abrePanel(cual: Int) {
        if (doc == null) return
        vista.suelta()
        val (i, y) = vista.cabeza()
        panel.abre(i, y, cual)
        ui.abrePanel(panel)
    }

    /** Hace algo que puede que lleve a otra página, para poder volver. */
    private fun lleva(f: () -> Unit) {
        val de = aqui()
        f()
        if (vista.pagina != de.pagina) saltado(de)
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
        AlertDialog.Builder(tema).setTitle(R.string.fuera).setMessage(u).setNegativeButton(R.string.cancelar, null)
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
        ui.regreso(saltos.lastOrNull()?.pagina?.takeIf { regresable && !recorriendo }, ::regresa)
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
            ponRegreso()
        } else {
            val de = antesDeRecorrer ?: return
            antesDeRecorrer = null
            ui.rotulo(null)
            // si solo se ha movido un poco, no hace falta ofrecer la vuelta
            if (kotlin.math.abs(de.pagina - vista.pagina) > CERCA) saltado(de) else ponRegreso()
        }
    }

    /** Por dónde se va mientras se recorre el documento. */
    private fun rotula() {
        val n = doc?.paginas ?: return
        // de la página que se dice, el apartado con que acaba lo que se ve de ella
        val t = apartados.getOrNull(Entrada.en(apartados, vista.pagina, 0.5f))?.titulo.orEmpty()
        // en el cajón de «Ir a una página» ya se dice
        if (!ui.cajon.abierto) ui.rotulo(getString(R.string.pagina_de, vista.pagina + 1, n), t)
    }

    // ---- volver ----

    /** Volver cierra primero lo que esté abierto, suelta lo que se tenga cogido o en la mano, vuelve a leer y deshace el último salto. */
    private fun recoge(): Boolean {
        if (!recogible) return false
        when {
            ui.cajon.abierto -> ui.cajon.cierra()
            ui.buscador.abierto -> ui.buscador.cierra()
            vista.seleccion != null -> vista.suelta()
            vista.pluma?.figuras?.viva != null -> vista.pluma?.figuras?.deja()
            vista.pluma?.elegida != null -> vista.pluma?.suelta()
            edicion.util != Util.NADA -> edicion.cierra()
            tarea != Tarea.LEER -> cambia(Tarea.LEER)
            regresable -> regresa()
            else -> edicion.deja(::finish)
        }
        return true
    }

    /** Hay algo de eso, o cambios sin guardar. */
    private val recogible get() = ui.cajon.abierto || ui.buscador.abierto || vista.seleccion != null || vista.pluma?.elegida != null ||
        edicion.util != Util.NADA || tarea != Tarea.LEER || regresable || edicion.sinGuardar
    private var alVolver: Any? = null

    /** Android 13 pregunta antes de volver: hay que decirle si aquí hay algo que recoger. */
    fun vuelve() {
        if (Build.VERSION.SDK_INT < 33) return
        val hay = recogible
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
            e.isAltPressed && k == KeyEvent.KEYCODE_DPAD_LEFT -> haz(Orden.REGRESAR)
            e.isCtrlPressed && k == KeyEvent.KEYCODE_C && vista.seleccion != null -> copia()
            k == KeyEvent.KEYCODE_F3 && ui.buscador.abierto -> alBuscar.salta(!e.isShiftPressed)
            k == KeyEvent.KEYCODE_ESCAPE && recoge() -> Unit
            e.isCtrlPressed -> haz(atajo(k, e.isShiftPressed)?.takeIf { estado(it).puede } ?: return super.onKeyDown(k, e))
            else -> return super.onKeyDown(k, e)
        }
        return true
    }

    /** Con un teclado puesto, las mismas teclas que en Windows. */
    private fun atajo(k: Int, mayus: Boolean): Orden? = when (k) {
        KeyEvent.KEYCODE_F, KeyEvent.KEYCODE_K -> Orden.BUSCAR
        KeyEvent.KEYCODE_A -> Orden.TODO
        KeyEvent.KEYCODE_D -> Orden.MARCAR
        KeyEvent.KEYCODE_G -> Orden.IR
        KeyEvent.KEYCODE_N -> Orden.NOCHE
        KeyEvent.KEYCODE_O -> if (mayus) Orden.ORGANIZAR else Orden.ABRIR
        KeyEvent.KEYCODE_P -> Orden.IMPRIMIR
        KeyEvent.KEYCODE_R -> if (mayus) Orden.GIRAR_ATRAS else Orden.GIRAR
        KeyEvent.KEYCODE_S -> if (mayus) Orden.GUARDAR_COPIA else Orden.GUARDAR
        KeyEvent.KEYCODE_Y -> Orden.REHACER
        KeyEvent.KEYCODE_Z -> if (mayus) Orden.REHACER else Orden.DESHACER
        else -> null
    }

    // ---- marcadores ----

    private var marcas = emptyList<Marcador>()

    private fun ponMarcas() {
        vista.marcadas = marcas.mapTo(HashSet()) { it.pagina }
        panel.marcadores(marcas)
        alDia()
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
        tema.pregunta(R.string.nombre_marcador, null, false, null, getString(R.string.pagina_n, m.pagina + 1), m.nombre) { t ->
            pon(marcas.map { if (it.pagina == m.pagina) it.copy(nombre = t.trim()) else it })
        }

    // ---- cómo se ve ----

    private fun gira(n: Int) = cambia(vista.forma.copy(giro = (vista.forma.giro + n) % 4))

    private fun cambia(f: Forma) {
        vista.pon(f)
        recientes.forma = f
        apunta()
        alDia()
        seMueve(vista.pagina, false)
    }

    private fun noche(si: Boolean) {
        val cual = ui.cajon.cual
        ui.cierraTodo()
        vista.noche = si
        recientes.noche = si
        viste()
        // se ha cambiado desde «Cómo se ve»: ahí se sigue
        if (cual == Orden.COMO_SE_VE) ui.abreComoSeVe(true)
    }

    // ---- lo que se puede pedir ----

    /** Pone las barras como está el documento. */
    fun alDia() {
        ui.alDia(tarea, edicion.opciones)
        subtitula()
        vuelve()
    }

    override fun atras() {
        if (ui.buscador.abierto) ui.buscador.cierra() else edicion.deja(::finish)
    }

    override fun tinta(color: Int?, grueso: Int?) = edicion.tinta(color, grueso)
    override fun alAbrir() = vuelve()

    override fun cambia(t: Tarea) {
        if (t == Tarea.PAGINAS) return haz(Orden.ORGANIZAR)
        tarea = t
        if (mandosFuera) mandos(true)
        // también lo deja todo al día
        edicion.cierra()
    }

    override fun estado(o: Orden): Estado {
        val hay = doc != null
        val f = vista.forma
        fun mano(u: Util) = Estado(hay, enMano = edicion.util == u)
        return when (o) {
            Orden.NOCHE -> Estado(puesta = vista.noche)
            Orden.ABRIR, Orden.FOTOS, Orden.UNIR, Orden.ACERCA -> Estado()
            Orden.COMPARTIR -> Estado(uri != null)
            Orden.MARCAR -> Estado(hay, marcas.any { it.pagina in vista.juntas })
            Orden.IR -> Estado((doc?.paginas ?: 0) > 1)
            Orden.SEGUIDAS -> Estado(hay, !f.deUna)
            Orden.DE_UNA -> Estado(hay, f.deUna)
            Orden.AL_ANCHO -> Estado(hay, !f.entera)
            Orden.ENTERA -> Estado(hay, f.entera)
            Orden.DOBLE -> Estado(hay, f.doble)
            Orden.PORTADA -> Estado(hay && f.doble, f.portada)
            Orden.RECORTAR -> Estado(hay, f.recorta)
            Orden.REGRESAR -> Estado(saltos.isNotEmpty())
            Orden.RESALTAR -> mano(Util.RESALTAR)
            Orden.SUBRAYAR -> mano(Util.SUBRAYAR)
            Orden.TACHAR -> mano(Util.TACHAR)
            Orden.RECUADRO -> mano(Util.RECUADRO)
            Orden.FLECHA -> mano(Util.FLECHA)
            Orden.NUBE -> mano(Util.NUBE)
            Orden.TEXTO -> mano(Util.TEXTO)
            Orden.LAPIZ -> mano(Util.LAPIZ)
            Orden.ROTULADOR -> mano(Util.ROTULADOR)
            Orden.GOMA -> mano(Util.GOMA)
            Orden.NOTA -> mano(Util.NOTA)
            Orden.FIRMA_MANO -> mano(Util.MANO)
            Orden.CERTIFICADO -> mano(Util.CERTIFICADO)
            Orden.DISTANCIA -> mano(Util.DISTANCIA)
            Orden.AREA -> mano(Util.AREA)
            Orden.RECORRIDO -> mano(Util.RECORRIDO)
            Orden.IMAN -> Estado(hay, edicion.iman)
            Orden.ESCALA -> mano(Util.ESCALA)
            Orden.DESHACER -> Estado(edicion.deshacible)
            Orden.REHACER -> Estado(edicion.rehacible)
            Orden.GUARDAR -> Estado(edicion.sinGuardar)
            // hay que tener unas elegidas
            Orden.PAG_ANTES, Orden.PAG_DESPUES -> Estado(false)
            else -> Estado(hay)
        }
    }

    override fun haz(o: Orden) {
        // la herramienta de otra tarea lleva a ella
        (Catalogo.de(o).sitio as? Sitio.Barra)?.tarea?.let { if (it != tarea && it != Tarea.LEER && it != Tarea.PAGINAS) cambia(it) }
        when (o) {
            Orden.INDICE -> abrePanel(Panel.INDICE)
            Orden.MINIATURAS -> abrePanel(Panel.PAGINAS)
            Orden.MARCADORES -> abrePanel(Panel.MARCADORES)
            Orden.NOTAS -> abrePanel(Panel.NOTAS)
            Orden.CAPAS -> abrePanel(Panel.CAPAS)
            Orden.MEDIDAS -> abrePanel(Panel.MEDIDAS)
            Orden.MARCAR -> marca()
            Orden.COMO_SE_VE -> ui.abreComoSeVe()
            Orden.NOCHE -> noche(!vista.noche)
            Orden.IR -> doc?.let { ui.abreIr(it.paginas, { vista.pagina }, vista::veA, ::preguntaPagina, ::recorre) }
            Orden.SEGUIDAS -> cambia(vista.forma.copy(deUna = false))
            Orden.DE_UNA -> cambia(vista.forma.copy(deUna = true))
            Orden.AL_ANCHO -> cambia(vista.forma.copy(entera = false))
            Orden.ENTERA -> cambia(vista.forma.copy(entera = true))
            Orden.DOBLE -> cambia(vista.forma.copy(doble = !vista.forma.doble))
            Orden.PORTADA -> cambia(vista.forma.copy(portada = !vista.forma.portada))
            Orden.RECORTAR -> cambia(vista.forma.copy(recorta = !vista.forma.recorta))
            Orden.GIRAR -> gira(1)
            Orden.GIRAR_ATRAS -> gira(3)
            Orden.COMPLETA -> {
                ui.cierraTodo()
                cambia(Tarea.LEER)
                mandos(false)
            }
            Orden.REGRESAR -> regresa()
            Orden.TODO -> vista.seleccionaTodo()
            Orden.RESALTAR -> edicion.usa(Util.RESALTAR)
            Orden.SUBRAYAR -> edicion.usa(Util.SUBRAYAR)
            Orden.TACHAR -> edicion.usa(Util.TACHAR)
            Orden.RECUADRO -> edicion.usa(Util.RECUADRO)
            Orden.FLECHA -> edicion.usa(Util.FLECHA)
            Orden.NUBE -> edicion.usa(Util.NUBE)
            Orden.TEXTO -> edicion.usa(Util.TEXTO)
            Orden.LAPIZ -> edicion.usa(Util.LAPIZ)
            Orden.ROTULADOR -> edicion.usa(Util.ROTULADOR)
            Orden.GOMA -> edicion.usa(Util.GOMA)
            Orden.NOTA -> edicion.usa(Util.NOTA)
            Orden.FIRMA_MANO -> edicion.usa(Util.MANO)
            Orden.CERTIFICADO -> if (edicion.util == Util.CERTIFICADO) edicion.cierra() else edicion.conCertificado()
            Orden.VER_FIRMAS -> edicion.verFirmas()
            Orden.NUEVA_MANO -> edicion.dibujaMano(false) {}
            Orden.DISTANCIA -> edicion.usa(Util.DISTANCIA)
            Orden.AREA -> edicion.usa(Util.AREA)
            Orden.RECORRIDO -> edicion.usa(Util.RECORRIDO)
            Orden.ESCALA -> if (edicion.util == Util.ESCALA) edicion.cierra() else edicion.cambiaEscala()
            Orden.IMAN -> edicion.iman = !edicion.iman
            Orden.ORGANIZAR -> organiza(null)
            Orden.PAG_TODAS, Orden.PAG_GIRA, Orden.PAG_ANADE, Orden.PAG_SACA, Orden.PAG_QUITA, Orden.PAG_PDF, Orden.PAG_FOTOS, Orden.PAG_ANTES, Orden.PAG_DESPUES -> organiza(o)
            Orden.DESHACER -> edicion.deshace(true)
            Orden.REHACER -> edicion.deshace(false)
            Orden.BUSCAR -> abreBusqueda()
            Orden.GUARDAR -> edicion.guarda()
            Orden.GUARDAR_COPIA -> edicion.guardaCopia()
            Orden.COMPARTIR -> comparte()
            Orden.COMPARTIR_PAGINA -> compartePagina()
            Orden.IMPRIMIR -> imprime()
            Orden.ABRIR -> Inicio.elige(this, ABRE)
            Orden.FOTOS -> Paginas.nuevo(this, true)
            Orden.UNIR -> Paginas.nuevo(this, false)
            Orden.ACERCA -> Inicio.acerca(tema)
        }
    }

    /** Las páginas son otra pantalla con las mismas barras: se va a ella, a hacer [o] si se dice. */
    private fun organiza(o: Orden?) {
        val d = doc ?: return
        edicion.cierra()
        Paginas.abre(this, d, uri, nombre, o, PAGINAS)
    }

    // ---- mandos ----

    private fun mandos(si: Boolean) {
        mandosFuera = !si
        if (si) ui.numero("", false)
        Barras.enseña(window, si)
        asoma.ve(if (si) 1.0 else 0.0)
    }

    private fun subtitula() {
        val n = doc?.paginas
        ui.cabecera.di(if (n == null) "" else if (tarea != Tarea.LEER && edicion.sinGuardar) getString(R.string.sin_guardar) else getString(R.string.pagina_de, vista.pagina + 1, n))
    }

    /** La última de la que se ha dicho algo. */
    private var dicha = -1

    private fun seMueve(i: Int, moviendose: Boolean) {
        val n = doc?.paginas ?: return
        if (moviendose) modo?.hide(ActionMode.DEFAULT_HIDE_DURATION.toLong())
        modo?.invalidateContentRect()
        edicion.seMueve(moviendose)
        if (dicha != i) {
            dicha = i
            vista.contentDescription = getString(R.string.pagina_de, i + 1, n)
            subtitula()
            // la marca de la página puede ser otra
            ui.pie.alDia(tarea, edicion.opciones)
        }
        if (recorriendo) rotula()
        else if (regresable && kotlin.math.abs(i - llegada) > LEJOS) {
            // se ha seguido leyendo: queda en el buscador
            llegada = -1
            ponRegreso()
        }
        // con los mandos fuera, el número asoma solo mientras se mueve
        val j = vista.juntas
        val t = if (j.first == j.last) String.format(Locale.getDefault(), "%d / %d", i + 1, n)
        else String.format(Locale.getDefault(), "%d-%d / %d", j.first + 1, j.last + 1, n)
        ui.numero(t, moviendose && mandosFuera && n > 1 && !recorriendo && !regresable)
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
                ui.trabaja(false)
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
    override fun onActivityResult(cual: Int, como: Int, i: Intent?) {
        val bien = i?.takeIf { como == RESULT_OK }
        when (cual) {
            ABRE -> bien?.let { Inicio.elegido(this, it) }
            PAGINAS -> if (bien != null) {
                // desde las páginas se ha pedido otra cosa
                Paginas.tarea(bien)?.let(::cambia)
                Paginas.orden(bien)?.takeIf { estado(it).puede }?.let(::haz)
            }
            else -> edicion.vuelto(cual, bien?.data)
        }
    }

    private fun preguntaPagina() {
        val n = doc?.paginas ?: return
        tema.pregunta(R.string.ir_a_pagina, null, false, null, getString(R.string.de_una_a, n)) { t ->
            t.toLongOrNull()?.let {
                vaA((it - 1).coerceIn(0, n - 1L).toInt())
            }
        }
    }

    private companion object {
        /** Lo que se espera de otra pantalla. El 2 es de [Edicion]. */
        const val ABRE = 11
        const val PAGINAS = 12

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
