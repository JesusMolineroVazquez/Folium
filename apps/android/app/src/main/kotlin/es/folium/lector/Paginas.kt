package es.folium.lector

import android.app.Activity
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.provider.MediaStore
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.FrameLayout
import android.widget.ProgressBar
import android.widget.Toast
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import es.folium.lector.ui.Barras
import es.folium.lector.ui.Buscador
import es.folium.lector.ui.Catalogo
import es.folium.lector.ui.Estado
import es.folium.lector.ui.Interfaz
import es.folium.lector.ui.Quien
import es.folium.lector.ui.Tarea
import es.folium.lector.ui.Temas
import es.folium.lector.ui.pregunta
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/**
 * Organizar las páginas: unir documentos, cambiarlas de orden, girarlas, quitarlas o sacar unas pocas, y pasar fotos a PDF. Lo que sale es
 * siempre un documento nuevo; los de partida no se tocan.
 */
class Paginas : Activity(), Quien {
    /** De dónde han salido las páginas. Las fotos no tienen dirección: ya están leídas enteras. */
    private class Fuente(val doc: Documento, val uri: Uri?)

    private val mesa = Mesa<Hoja>()
    private val fuentes = ArrayList<Fuente>()
    private lateinit var rejilla: Rejilla
    private lateinit var trabajo: ProgressBar
    private lateinit var ui: Interfaz

    /** Se ha venido del documento: se puede volver a él a hacer otra cosa. */
    private var deDocumento = false
    private val minis = Miniaturas { aqui.post { (rejilla.adapter as BaseAdapter).notifyDataSetChanged() } }
    private val aqui = Handler(Looper.getMainLooper())
    private val senal = Motor.senal()
    private var ocupada = false

    /** Cómo se propone que se llame lo que salga. */
    private var nombre = ""
    private var titulo = ""

    /** Lo que hay no está en ningún otro sitio, aunque no se haya cambiado nada: son fotos, o varios documentos. */
    private var nueva = false

    override fun attachBaseContext(c: Context) {
        super.attachBaseContext(c)
        Temas.viste(this, Recientes(c).noche)
    }

    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        Barras.deBordeABorde(window)
        setContentView(R.layout.paginas)
        Barras.claras(window, !resources.getBoolean(R.bool.oscuro))
        rejilla = findViewById(R.id.rejilla)
        trabajo = findViewById(R.id.trabajo)
        deDocumento = entrega != null
        ui = Interfaz(this, findViewById<FrameLayout>(R.id.mandos), this, alBuscar, deDocumento, Catalogo.MAS_PAGINAS)
        Barras.alCambiar(findViewById(R.id.raiz)) { q, t ->
            libre = q
            ui.margenes(q, t)
            alMedir()
        }
        rejilla.adapter = Hojas()
        rejilla.setOnItemClickListener { _, _, i, _ ->
            mesa.toca(i)
            alDia()
        }
        rejilla.setOnItemLongClickListener { _, v, i, _ ->
            if (ocupada) return@setOnItemLongClickListener true
            mesa.elige(i)
            alDia()
            rejilla.coge(v, mesa.elegidas.size)
            true
        }
        rejilla.alSoltar = { i -> if (mesa.lleva(i)) alDia() }
        nombre = getString(R.string.nombre_nuevo, java.text.SimpleDateFormat("yyyy-MM-dd", java.util.Locale.ROOT).format(java.util.Date()))
        alDia()
        empieza()
    }

    private var libre = android.graphics.Rect()

    override fun alMedir() = findViewById<View>(R.id.contenido).setPadding(libre.left, libre.top + ui.arriba, libre.right, libre.bottom + ui.abajo)

    private fun empieza() {
        val suyo = entrega
        entrega = null
        @Suppress("DEPRECATION")
        val varios = intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM).takeIf { intent.action == Intent.ACTION_SEND_MULTIPLE }
        @Suppress("DEPRECATION")
        val uno = if (intent.action == Intent.ACTION_SEND) intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM) else null
        when {
            suyo != null -> {
                fuentes.add(Fuente(suyo.doc, suyo.uri))
                mesa.empieza(de(suyo.doc))
                titulo = suyo.nombre.removeSuffix(".pdf")
                nombre = "$titulo (2)"
                alDia()
                intent.getStringExtra(ORDEN)?.let { haz(Orden.valueOf(it)) }
            }
            varios != null || uno != null -> mete(varios ?: listOf(uno!!))
            intent.hasExtra(CON_FOTOS) -> if (intent.getBooleanExtra(CON_FOTOS, false)) eligeFotos() else eligePdf()
            // Android la cerró para hacer sitio, y el documento ya no está
            else -> finish()
        }
    }

    override fun onDestroy() {
        Motor.pon(senal, true)
        minis.cierra()
        for (f in fuentes) f.doc.cierra()
        // quien esté escribiendo aún la mira: entonces la suelta él
        if (!ocupada) Motor.suelta(senal)
        super.onDestroy()
    }

    private fun de(d: Documento) = List(d.paginas) { Hoja(d, it, 0) }

    // ---- lo que se ve ----

    private inner class Hojas : BaseAdapter() {
        override fun getCount() = mesa.cuantas
        override fun getItem(i: Int) = mesa[i]
        override fun getItemId(i: Int) = i.toLong()
        override fun getView(i: Int, viejo: View?, padre: ViewGroup) = (viejo as? Hojuela ?: Hojuela(this@Paginas, minis)).apply { pon(mesa[i], i + 1, mesa.elegida(i)) }
    }

    private fun alDia() {
        (rejilla.adapter as BaseAdapter).notifyDataSetChanged()
        val (n, e) = mesa.cuantas to mesa.elegidas.size
        ui.cabecera.titula(titulo.ifEmpty { getString(R.string.organizar_titulo) })
        ui.cabecera.di(if (e > 0) getString(R.string.n_elegidas, e, n) else if (n == 0) "" else resources.getQuantityString(R.plurals.n_paginas, n, n))
        findViewById<View>(R.id.vacio).visibility = if (n == 0 && !ocupada) View.VISIBLE else View.GONE
        findViewById<View>(R.id.pista).visibility = if (n == 0) View.GONE else View.VISIBLE
        ui.alDia(Tarea.PAGINAS, null)
        vuelve()
    }

    private fun trabaja(si: Boolean) {
        ocupada = si
        trabajo.progress = 0
        trabajo.visibility = if (si) View.VISIBLE else View.INVISIBLE
        alDia()
    }

    // ---- lo que se puede pedir ----

    override fun estado(o: Orden): Estado {
        val (n, e) = mesa.cuantas to mesa.elegidas.size
        return when (o) {
            Orden.PAG_TODAS -> Estado(n > 0 && !ocupada, n > 0 && e == n)
            Orden.PAG_GIRA, Orden.COMPARTIR, Orden.GUARDAR -> Estado(n > 0 && !ocupada)
            // quien no puede arrastrar también las puede mover
            Orden.PAG_QUITA, Orden.PAG_SACA, Orden.PAG_ANTES, Orden.PAG_DESPUES -> Estado(e > 0 && !ocupada)
            Orden.PAG_ANADE, Orden.PAG_PDF, Orden.PAG_FOTOS, Orden.BUSCAR -> Estado(!ocupada)
            Orden.DESHACER -> Estado(mesa.puedeDeshacer && !ocupada)
            Orden.REHACER -> Estado(mesa.puedeRehacer && !ocupada)
            Orden.ORGANIZAR, Orden.IR -> Estado(false)
            // lo demás es del documento
            else -> Estado(deDocumento && !ocupada)
        }
    }

    override fun haz(o: Orden) {
        if (!estado(o).puede && o != Orden.ORGANIZAR) return
        when (o) {
            Orden.PAG_TODAS -> mesa.eligeTodas(mesa.elegidas.size < mesa.cuantas)
            Orden.PAG_GIRA -> mesa.cambia { it.copy(giro = (it.giro + 1) % 4) }
            Orden.PAG_QUITA -> mesa.quita()
            Orden.PAG_ANTES -> mesa.empuja(false)
            Orden.PAG_DESPUES -> mesa.empuja(true)
            Orden.DESHACER -> mesa.deshace(true)
            Orden.REHACER -> mesa.deshace(false)
            Orden.PAG_ANADE -> ui.abreOpciones(getString(R.string.o_pag_anade), listOf(Orden.PAG_PDF, Orden.PAG_FOTOS))
            Orden.PAG_PDF -> eligePdf()
            Orden.PAG_FOTOS -> eligeFotos()
            Orden.PAG_SACA -> avisa(mesa.elegidas, ::guarda)
            Orden.GUARDAR -> avisa(mesa.todas, ::guarda)
            Orden.COMPARTIR -> conCuales(::envia)
            Orden.BUSCAR -> ui.buscador.abre()
            Orden.ORGANIZAR -> Unit
            else -> sal(null, o)
        }
        alDia()
    }

    override fun cambia(t: Tarea) {
        if (t != Tarea.PAGINAS) sal(t)
    }

    override fun atras() = sal()
    override fun alAbrir() = vuelve()

    /** Aquí no hay un documento en el que buscar: solo salen herramientas. */
    private val alBuscar = object : Buscador.Quien {
        override fun vale(o: Orden) = o != Orden.BUSCAR && estado(o).puede
        override fun haz(o: Orden) = this@Paginas.haz(o)
        override fun escrito(que: String) = vuelve()
        override fun ve(i: Int) = Unit
        override fun cerrado() = vuelve()
    }

    // ---- añadir ----

    private fun pide(i: Intent, cual: Int): Boolean = try {
        @Suppress("DEPRECATION")
        startActivityForResult(i, cual)
        true
    } catch (e: ActivityNotFoundException) {
        false
    }

    private fun eligePdf() {
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        if (!pide(i, METE)) di(R.string.sin_archivos)
    }

    private fun eligeFotos() {
        if (Build.VERSION.SDK_INT >= 33 && pide(Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*").putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, MediaStore.getPickImagesMaxLimit()), METE)) return
        if (!pide(Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType("image/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true), METE)) di(R.string.sin_archivos)
    }

    private fun di(t: Int) = Toast.makeText(this, t, Toast.LENGTH_LONG).show()

    /** Lee unos PDF o unas fotos y pone sus páginas detrás de las elegidas. */
    private fun mete(v: List<Uri>) {
        if (ocupada) return
        trabaja(true)
        thread {
            val bien = ArrayList<Fuente>()
            val mal = ArrayList<String>()
            for ((k, u) in v.withIndex()) {
                if (isDestroyed) break
                val foto = try { contentResolver.getType(u)?.startsWith("image/") == true } catch (e: RuntimeException) { false }
                val f = if (foto) Fotos.lee(this, u)?.let { Fuente(it, null) } else pdf(u)
                if (f != null) bien.add(f) else if (!isDestroyed) mal.add(Ficheros.nombre(this, u) ?: u.lastPathSegment.orEmpty())
                aqui.post { trabajo.progress = 1000 * (k + 1) / v.size }
            }
            aqui.post {
                if (isDestroyed) {
                    for (f in bien) f.doc.cierra()
                    Motor.suelta(senal)
                    return@post
                }
                val (i, primera) = mesa.trasElegidas to (mesa.cuantas == 0 && fuentes.isEmpty())
                fuentes.addAll(bien)
                val hojas = bien.flatMap { de(it.doc) }
                if (primera) mesa.empieza(hojas) else mesa.pone(i, hojas)
                if (hojas.isNotEmpty()) nueva = true
                trabaja(false)
                if (!primera) rejilla.smoothScrollToPosition(i)
                if (mal.isNotEmpty()) AlertDialog.Builder(this).setMessage(getString(R.string.no_se_lee, mal.joinToString("\n"))).setPositiveButton(R.string.cerrar, null)
                    .setOnDismissListener { if (mesa.cuantas == 0 && fuentes.isEmpty()) finish() }.show()
            }
        }
    }

    /** Abre un PDF, preguntando la contraseña las veces que haga falta. Nulo si no se puede o si no se dice. */
    private fun pdf(u: Uri): Fuente? {
        var clave: String? = null
        while (true) {
            try {
                return Fuente(Documento.abre(Ficheros.abre(this, u), clave), u)
            } catch (e: Documento.PideClave) {
                clave = pideClave(Ficheros.nombre(this, u) ?: "PDF", clave != null) ?: return null
            } catch (e: Exception) {
                // no está, no dejan o no es un PDF
                return null
            }
        }
    }

    /** Pregunta desde otro hilo, y espera a lo que se conteste. */
    private fun pideClave(de: String, mal: Boolean): String? {
        val dicho = LinkedBlockingQueue<List<String>>()
        aqui.post {
            if (isDestroyed) return@post
            pregunta(R.string.clave, de + "\n" + getString(if (mal) R.string.clave_mal else R.string.clave_pide), true, { dicho.add(emptyList()) }) { dicho.add(listOf(it)) }
        }
        while (!isDestroyed) dicho.poll(500, TimeUnit.MILLISECONDS)?.let { return it.firstOrNull() }
        return null
    }

    // ---- el documento nuevo ----

    /** Con unas elegidas, pregunta si es solo con ellas; y avisa de lo que no pasará al nuevo. */
    private fun conCuales(f: (List<Hoja>) -> Unit) {
        val (todas, elegidas) = mesa.todas to mesa.elegidas
        if (elegidas.isEmpty() || elegidas.size == todas.size) return avisa(todas, f)
        val v = arrayOf(resources.getQuantityString(R.plurals.solo_elegidas, elegidas.size, elegidas.size), getString(R.string.todas_ellas, todas.size))
        AlertDialog.Builder(this).setTitle(R.string.que_paginas).setItems(v) { _, i -> avisa(if (i == 0) elegidas else todas, f) }.show()
    }

    private fun avisa(v: List<Hoja>, f: (List<Hoja>) -> Unit) {
        val l = v.map { it.doc }.distinct().mapNotNull { d -> d.con { it } }.toLongArray()
        val t = intArrayOf(0, R.string.pierde_firmas, R.string.pierde_clave, R.string.pierde_todo)[Motor.sePierde(l)]
        if (t == 0) return f(v)
        AlertDialog.Builder(this).setMessage(t).setNegativeButton(R.string.cancelar, null).setPositiveButton(R.string.seguir_igual) { _, _ -> f(v) }.show()
    }

    /** Escribe un documento con esas páginas donde diga [abre], y luego dice si ha ido bien. */
    private fun escribe(v: List<Hoja>, abre: () -> ParcelFileDescriptor?, luego: (Boolean) -> Unit) {
        trabaja(true)
        Motor.pon(senal, false)
        // que sigan abiertos aunque se salga de aquí a la mitad
        val suyos = v.map { it.doc }.distinct().associateWith { it.otro() }
        val mira = object : Runnable {
            override fun run() {
                trabajo.progress = 1000 * Motor.vanPaginas() / v.size
                aqui.postDelayed(this, 100)
            }
        }
        aqui.postDelayed(mira, 100)
        thread {
            val bien = try {
                val l = LongArray(v.size) { suyos[v[it].doc]?.con { p -> p } ?: throw IllegalStateException() }
                abre()?.use { Motor.monta(l, IntArray(v.size) { i -> v[i].pagina }, IntArray(v.size) { i -> v[i].giro }, Ficheros.suelto(it), senal) } == 0
            } catch (e: Exception) {
                // cada aplicación dice a su manera que no deja
                false
            }
            for (d in suyos.values) d?.cierra()
            aqui.post {
                aqui.removeCallbacks(mira)
                if (isDestroyed) Motor.suelta(senal) else trabaja(false)
                luego(bien)
            }
        }
    }

    private var esperan: List<Hoja>? = null

    private fun guarda(v: List<Hoja>) {
        esperan = v
        val i = Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf").putExtra(Intent.EXTRA_TITLE, "$nombre.pdf")
        if (!pide(i, SITIO)) di(R.string.sin_archivos)
    }

    private fun guardaEn(u: Uri, v: List<Hoja>) {
        // escribir en uno de los de partida lo vaciaría antes de leerlo
        var mismo = false
        escribe(v, {
            mismo = fuentes.any { f -> f.uri?.let { Ficheros.mismo(this, it, u) } == true }
            if (mismo) null else Ficheros.vacio(this, u)
        }) { bien ->
            if (!bien && !mismo) thread { Ficheros.tira(applicationContext, u) }
            if (isDestroyed) return@escribe
            if (bien) {
                Ficheros.recuerda(this, u)
                startActivity(Intent(Intent.ACTION_VIEW, u, this, Lector::class.java).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION))
                finish()
            } else AlertDialog.Builder(this).setTitle(R.string.no_se_guarda).setMessage(if (mismo) R.string.es_de_partida else R.string.copia_mal).setPositiveButton(R.string.cerrar, null).show()
        }
    }

    /** Lo hace y se lo da a otra aplicación, sin guardarlo en ningún sitio. */
    private fun envia(v: List<Hoja>) {
        val f = Prestamos.nuevo(this, "$nombre.pdf")
        escribe(v, { ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_WRITE or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE) }) { bien ->
            if (isDestroyed) return@escribe
            if (!bien) return@escribe di(R.string.no_se_hace)
            val u = Prestamos.uri(f)
            val i = Intent(Intent.ACTION_SEND).setType("application/pdf").putExtra(Intent.EXTRA_STREAM, u).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            i.clipData = ClipData.newRawUri(f.name, u)
            startActivity(Intent.createChooser(i, null).putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, arrayOf(ComponentName(this, Lector::class.java))))
        }
    }

    @Deprecated("La forma nueva pide una biblioteca entera para lo mismo")
    override fun onActivityResult(cual: Int, como: Int, i: Intent?) {
        val u = if (como == RESULT_OK) i?.data else null
        if (cual == METE) {
            val c = i?.clipData?.takeIf { como == RESULT_OK }
            val v = if (c != null) List(c.itemCount) { c.getItemAt(it).uri }.filterNotNull() else listOfNotNull(u)
            if (v.isNotEmpty()) mete(v) else if (mesa.cuantas == 0 && fuentes.isEmpty()) finish()
        } else if (cual == SITIO) {
            val v = esperan
            esperan = null
            if (u != null && v != null) guardaEn(u, v)
        }
    }

    // ---- salir ----

    /** Hay algo que se perdería al salir. */
    private val algo get() = ocupada || mesa.cuantas > 0 && (nueva || mesa.puedeDeshacer)

    /** Sale, a seguir con una tarea o a pedir algo de ella si se dice. */
    private fun sal(t: Tarea? = null, o: Orden? = null) {
        val ya = {
            if (t != null || o != null) setResult(RESULT_OK, Intent().putExtra(TAREA, t?.name).putExtra(ORDEN, o?.name))
            finish()
            if (deDocumento) overridePendingTransition(0, 0)
        }
        if (!algo) return ya()
        AlertDialog.Builder(this).setMessage(R.string.salir_sin_guardar).setNegativeButton(R.string.cancelar, null).setPositiveButton(R.string.salir) { _, _ -> ya() }.show()
    }

    private fun recoge() {
        if (ui.cajon.abierto) ui.cajon.cierra() else if (ui.buscador.abierto) ui.buscador.cierra() else sal()
    }

    private val recogible get() = algo || ui.cajon.abierto || ui.buscador.abierto || deDocumento
    private var alVolver: Any? = null

    /** Android 13 pregunta antes de volver: hay que decirle si se perdería algo. */
    private fun vuelve() {
        if (Build.VERSION.SDK_INT < 33 || recogible == (alVolver != null)) return
        if (recogible) {
            val f = OnBackInvokedCallback { recoge() }
            alVolver = f
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, f)
        } else {
            onBackInvokedDispatcher.unregisterOnBackInvokedCallback(alVolver as OnBackInvokedCallback)
            alVolver = null
        }
    }

    @Deprecated("Desde Android 13 lo hace [vuelve]")
    override fun onBackPressed() = recoge()

    companion object {
        private const val METE = 1
        private const val SITIO = 2
        private const val CON_FOTOS = "fotos"
        private const val TAREA = "tarea"
        private const val ORDEN = "orden"

        /** Lo que se ha pedido al salir. */
        fun tarea(i: Intent) = i.getStringExtra(TAREA)?.let(Tarea::valueOf)
        fun orden(i: Intent) = i.getStringExtra(ORDEN)?.let(Orden::valueOf)

        private class Entrega(val doc: Documento, val uri: Uri?, val nombre: String)

        /** El documento que se está viendo, con los cambios sin guardar: no cabe en un aviso de una pantalla a otra. */
        private var entrega: Entrega? = null

        /** Organiza las páginas de un documento que está abierto, y empieza por [o] si se dice. Lo que se pida al salir vuelve con [cual]. */
        fun abre(a: Activity, d: Documento, u: Uri?, nombre: String, o: Orden?, cual: Int) {
            entrega?.doc?.cierra()
            entrega = Entrega(d.otro() ?: return, u, nombre)
            @Suppress("DEPRECATION")
            a.startActivityForResult(Intent(a, Paginas::class.java).putExtra(ORDEN, o?.name), cual)
            a.overridePendingTransition(0, 0)
        }

        /** Hace uno nuevo, con fotos o con otros documentos. */
        fun nuevo(c: Context, conFotos: Boolean) = c.startActivity(Intent(c, Paginas::class.java).putExtra(CON_FOTOS, conFotos))
    }
}
