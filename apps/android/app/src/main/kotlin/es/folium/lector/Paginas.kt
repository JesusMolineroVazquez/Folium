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
import android.view.Menu
import android.view.View
import android.view.ViewGroup
import android.widget.BaseAdapter
import android.widget.PopupMenu
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/**
 * Organizar las páginas: unir documentos, cambiarlas de orden, girarlas, quitarlas o sacar unas pocas, y pasar fotos a PDF. Lo que sale es
 * siempre un documento nuevo; los de partida no se tocan.
 */
class Paginas : Activity() {
    /** De dónde han salido las páginas. Las fotos no tienen dirección: ya están leídas enteras. */
    private class Fuente(val doc: Documento, val uri: Uri?)

    private val mesa = Mesa<Hoja>()
    private val fuentes = ArrayList<Fuente>()
    private lateinit var rejilla: Rejilla
    private lateinit var trabajo: ProgressBar
    private val minis = Miniaturas { aqui.post { (rejilla.adapter as BaseAdapter).notifyDataSetChanged() } }
    private val aqui = Handler(Looper.getMainLooper())
    private val senal = Motor.senal()
    private var ocupada = false

    /** Cómo se propone que se llame lo que salga. */
    private var nombre = ""

    /** Lo que hay no está en ningún otro sitio, aunque no se haya cambiado nada: son fotos, o varios documentos. */
    private var nueva = false

    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        Barras.deBordeABorde(window)
        setContentView(R.layout.paginas)
        Barras.claras(window, !resources.getBoolean(R.bool.oscuro))
        rejilla = findViewById(R.id.rejilla)
        trabajo = findViewById(R.id.trabajo)
        Barras.alCambiar(findViewById(R.id.raiz)) { q, _ ->
            findViewById<View>(R.id.raiz).setPadding(q.left, q.top, q.right, 0)
            findViewById<View>(R.id.acciones).apply { setPadding(paddingLeft, paddingTop, paddingRight, paddingTop + q.bottom) }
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
        fun toca(v: Int, f: () -> Unit) = findViewById<View>(v).setOnClickListener { if (!ocupada) f() }
        findViewById<View>(R.id.atras).setOnClickListener { sal() }
        toca(R.id.deshacer) { if (mesa.deshace(true)) alDia() }
        toca(R.id.rehacer) { if (mesa.deshace(false)) alDia() }
        toca(R.id.mas) { menu() }
        toca(R.id.anadir) { anade() }
        toca(R.id.girar) {
            mesa.cambia { it.copy(giro = (it.giro + 1) % 4) }
            alDia()
        }
        toca(R.id.quitar) { if (mesa.quita()) alDia() }
        toca(R.id.enviar) { conCuales(::envia) }
        toca(R.id.guardar) { conCuales(::guarda) }
        nombre = getString(R.string.nombre_nuevo, java.text.SimpleDateFormat("yyyy-MM-dd", java.util.Locale.ROOT).format(java.util.Date()))
        alDia()
        empieza()
    }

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
                nombre = suyo.nombre.removeSuffix(".pdf") + " (2)"
                alDia()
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
        findViewById<TextView>(R.id.cuantas).text = if (e > 0) getString(R.string.n_elegidas, e, n) else if (n == 0) getString(R.string.organizar_titulo) else resources.getQuantityString(R.plurals.n_paginas, n, n)
        findViewById<View>(R.id.vacio).visibility = if (n == 0 && !ocupada) View.VISIBLE else View.GONE
        findViewById<View>(R.id.pista).visibility = if (n == 0) View.GONE else View.VISIBLE
        fun puede(v: Int, si: Boolean) = findViewById<View>(v).apply {
            isEnabled = si && !ocupada
            alpha = if (isEnabled) 1f else 0.4f
        }
        puede(R.id.deshacer, mesa.puedeDeshacer)
        puede(R.id.rehacer, mesa.puedeRehacer)
        puede(R.id.anadir, true)
        puede(R.id.girar, n > 0)
        puede(R.id.quitar, e > 0)
        puede(R.id.enviar, n > 0)
        puede(R.id.guardar, n > 0)
        vuelve()
    }

    private fun trabaja(si: Boolean) {
        ocupada = si
        trabajo.progress = 0
        trabajo.visibility = if (si) View.VISIBLE else View.INVISIBLE
        alDia()
    }

    private fun menu() = PopupMenu(this, findViewById(R.id.mas)).apply {
        val (n, e) = mesa.cuantas to mesa.elegidas.size
        menu.add(0, 1, 0, R.string.todas).isEnabled = e < n
        menu.add(0, 2, 0, R.string.ninguna).isEnabled = e > 0
        // quien no puede arrastrar también las puede mover
        menu.add(0, 3, 0, R.string.mover_antes).isEnabled = e > 0
        menu.add(0, 4, 0, R.string.mover_despues).isEnabled = e > 0
        setOnMenuItemClickListener {
            when (it.itemId) {
                1 -> mesa.eligeTodas(true)
                2 -> mesa.eligeTodas(false)
                3 -> mesa.empuja(false)
                4 -> mesa.empuja(true)
            }
            alDia()
            true
        }
    }.show()

    // ---- añadir ----

    private fun anade() = PopupMenu(this, findViewById(R.id.anadir)).apply {
        menu.add(Menu.NONE, 1, 0, R.string.anadir_pdf)
        menu.add(Menu.NONE, 2, 0, R.string.anadir_fotos)
        setOnMenuItemClickListener {
            if (it.itemId == 1) eligePdf() else eligeFotos()
            true
        }
    }.show()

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
                val f = abre()
                f != null && Motor.monta(l, IntArray(v.size) { v[it].pagina }, IntArray(v.size) { v[it].giro }, f.detachFd(), senal) == 0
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

    private fun sal() {
        if (!algo) return finish()
        AlertDialog.Builder(this).setMessage(R.string.salir_sin_guardar).setNegativeButton(R.string.cancelar, null).setPositiveButton(R.string.salir) { _, _ -> finish() }.show()
    }

    private var alVolver: Any? = null

    /** Android 13 pregunta antes de volver: hay que decirle si se perdería algo. */
    private fun vuelve() {
        if (Build.VERSION.SDK_INT < 33 || algo == (alVolver != null)) return
        if (algo) {
            val f = OnBackInvokedCallback { sal() }
            alVolver = f
            onBackInvokedDispatcher.registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, f)
        } else {
            onBackInvokedDispatcher.unregisterOnBackInvokedCallback(alVolver as OnBackInvokedCallback)
            alVolver = null
        }
    }

    @Deprecated("Desde Android 13 lo hace [vuelve]")
    override fun onBackPressed() = sal()

    companion object {
        private const val METE = 1
        private const val SITIO = 2
        private const val CON_FOTOS = "fotos"

        private class Entrega(val doc: Documento, val uri: Uri?, val nombre: String)

        /** El documento que se está viendo, con los cambios sin guardar: no cabe en un aviso de una pantalla a otra. */
        private var entrega: Entrega? = null

        /** Organiza las páginas de un documento que está abierto. */
        fun abre(c: Context, d: Documento, u: Uri?, nombre: String) {
            entrega?.doc?.cierra()
            entrega = Entrega(d.otro() ?: return, u, nombre)
            c.startActivity(Intent(c, Paginas::class.java))
        }

        /** Hace uno nuevo, con fotos o con otros documentos. */
        fun nuevo(c: Context, conFotos: Boolean) = c.startActivity(Intent(c, Paginas::class.java).putExtra(CON_FOTOS, conFotos))
    }
}
