package es.folium.lector

import android.app.Activity
import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import es.folium.lector.ui.Barras
import es.folium.lector.ui.Buscador
import es.folium.lector.ui.Cajon
import es.folium.lector.ui.Catalogo
import es.folium.lector.ui.Estado
import es.folium.lector.ui.Quien
import es.folium.lector.ui.Tarea
import es.folium.lector.ui.Temas
import es.folium.lector.ui.opciones
import java.util.concurrent.Executors

/** Lo que se ve al abrir la aplicación: seguir leyendo, lo reciente, abrir otro y hacer uno nuevo. */
class Inicio : Activity(), Quien {
    private lateinit var recientes: Recientes
    private lateinit var buscador: Buscador
    private lateinit var cajon: Cajon
    private val aparte = Executors.newSingleThreadExecutor()
    private val aqui = Handler(Looper.getMainLooper())

    /** Cómo estaba puesto el fondo oscuro al hacerla. */
    private var noche = false

    override fun attachBaseContext(c: Context) {
        super.attachBaseContext(c)
        noche = Recientes(c).noche
        Temas.viste(this, noche)
    }

    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        recientes = Recientes(this)
        Barras.deBordeABorde(window)
        setContentView(R.layout.inicio)
        Barras.claras(window, !resources.getBoolean(R.bool.oscuro))
        buscador = Buscador(this, alBuscar)
        cajon = Cajon(this)
        val raiz = findViewById<FrameLayout>(R.id.raiz)
        raiz.addView(buscador)
        raiz.addView(cajon)
        val contenido = findViewById<View>(R.id.contenido)
        Barras.alCambiar(raiz) { q, teclado ->
            contenido.setPadding(q.left, q.top, q.right, q.bottom)
            buscador.margenes(q, teclado)
            cajon.margenes(q.left, q.top, q.right, q.bottom)
        }
        findViewById<View>(R.id.abrir).setOnClickListener { haz(Orden.ABRIR) }
        findViewById<View>(R.id.crear).setOnClickListener { ofrece(R.string.crear_pdf, listOf(Orden.FOTOS, Orden.UNIR)) }
        findViewById<View>(R.id.buscar).setOnClickListener {
            buscador.abre()
            alAbrir()
        }
        findViewById<View>(R.id.mas).setOnClickListener { ofrece(R.string.mas, Catalogo.MAS_INICIO) }
    }

    override fun onResume() {
        super.onResume()
        // se ha cambiado mientras se leía
        if (recientes.noche != noche) recreate() else rellena()
    }

    override fun onDestroy() {
        aparte.shutdown()
        super.onDestroy()
    }

    private fun ofrece(t: Int, v: List<Orden>) {
        cajon.abre(t, getString(t), opciones(this, cajon, this, v), alCerrar = ::alAbrir)
        alAbrir()
    }

    // ---- lo que se puede pedir ----

    override fun estado(o: Orden) = Estado(o in Catalogo.MAS_INICIO, o == Orden.NOCHE && noche)

    override fun haz(o: Orden) {
        when (o) {
            Orden.ABRIR -> elige(this, ABRE)
            Orden.FOTOS -> Paginas.nuevo(this, true)
            Orden.UNIR -> Paginas.nuevo(this, false)
            Orden.ACERCA -> acerca(this)
            Orden.NOCHE -> {
                recientes.noche = !noche
                recreate()
            }
            // lo demás es de un documento abierto
            else -> Unit
        }
    }

    override fun cambia(t: Tarea) = Unit
    override fun atras() = finish()
    override fun alAbrir() = vuelve()

    private var hallados = emptyList<Recientes.Uno>()

    /** Además de las herramientas, los documentos que se han leído. */
    private val alBuscar = object : Buscador.Quien {
        override fun vale(o: Orden) = estado(o).puede
        override fun haz(o: Orden) = this@Inicio.haz(o)

        override fun escrito(que: String) {
            hallados = if (que.isBlank()) emptyList() else recientes.lista().filter { Catalogo.parte(it.nombre, que) != null }
            buscador.hallado(
                if (hallados.isEmpty()) "" else getString(R.string.tus_documentos),
                hallados.map { u -> u.nombre.removeSuffix(".pdf").let { Buscador.Sitio(it, Catalogo.parte(it, que), getString(R.string.pagina_n, u.leyendo + 1)) } },
            )
        }

        override fun ve(i: Int) {
            val u = hallados.getOrNull(i) ?: return
            buscador.cierra()
            abre(u.uri)
        }

        override fun cerrado() = vuelve()
    }

    // ---- volver ----

    private fun recoge(): Boolean {
        if (cajon.abierto) cajon.cierra() else if (buscador.abierto) buscador.cierra() else return false
        return true
    }

    private var alVolver: Any? = null

    private fun vuelve() {
        val hay = cajon.abierto || buscador.abierto
        if (Build.VERSION.SDK_INT < 33 || hay == (alVolver != null)) return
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

    // ---- lo reciente ----

    private fun rellena() {
        val v = recientes.lista()
        val hueco = findViewById<ViewGroup>(R.id.recientes)
        hueco.removeAllViews()
        findViewById<View>(R.id.vacio).visibility = if (v.isEmpty()) View.VISIBLE else View.GONE
        findViewById<View>(R.id.titulo_recientes).visibility = if (v.size > 1) View.VISIBLE else View.GONE
        val seguir = findViewById<View>(R.id.seguir)
        seguir.visibility = if (v.isEmpty()) View.GONE else View.VISIBLE
        v.forEachIndexed { i, u ->
            val q = if (i == 0) seguir else LayoutInflater.from(this).inflate(R.layout.reciente, hueco, false).also(hueco::addView)
            q.findViewById<TextView>(R.id.nombre).text = u.nombre.removeSuffix(".pdf")
            q.findViewById<TextView>(R.id.pagina).text = getString(R.string.pagina_de, u.leyendo + 1, u.paginas)
            q.findViewById<ProgressBar?>(R.id.avance)?.progress = if (u.paginas > 1) 1000 * u.leyendo / (u.paginas - 1) else 1000
            val portada = q.findViewById<ImageView>(R.id.portada)
            portada.clipToOutline = true
            portada.setImageDrawable(null)
            aparte.execute {
                val b = BitmapFactory.decodeFile(recientes.portada(u.uri).path)
                aqui.post { portada.setImageBitmap(b) }
            }
            q.setOnClickListener { abre(u.uri) }
            q.setOnLongClickListener {
                recientes.olvida(u.uri)
                rellena()
                Toast.makeText(this, if (u.origen != null) R.string.quitado_copia else R.string.quitado, Toast.LENGTH_SHORT).show()
                true
            }
        }
    }

    private fun abre(u: Uri) = startActivity(Intent(Intent.ACTION_VIEW, u, this, Lector::class.java))

    @Deprecated("La forma nueva pide una biblioteca entera para lo mismo")
    override fun onActivityResult(cual: Int, como: Int, i: Intent?) {
        if (cual == ABRE && como == RESULT_OK && i != null) elegido(this, i)
    }

    companion object {
        private const val ABRE = 1
        private const val ESCRIBIR = Intent.FLAG_GRANT_WRITE_URI_PERMISSION

        /** Pregunta qué PDF se quiere abrir. Lo que se diga vuelve con [cual], y es para [elegido]. */
        fun elige(a: Activity, cual: Int) {
            val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf")
            try {
                @Suppress("DEPRECATION")
                a.startActivityForResult(i, cual)
            } catch (e: ActivityNotFoundException) {
                Toast.makeText(a, R.string.sin_archivos, Toast.LENGTH_LONG).show()
            }
        }

        fun elegido(a: Activity, i: Intent) {
            val u = i.data ?: return
            // para escribir también, si la aplicación que lo tiene deja: así se pueden guardar los cambios ahí mismo
            Ficheros.recuerda(a, u)
            a.startActivity(Intent(Intent.ACTION_VIEW, u, a, Lector::class.java).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or (i.flags and ESCRIBIR)))
        }

        fun acerca(c: Context) {
            val v = c.packageManager.getPackageInfo(c.packageName, 0).versionName
            AlertDialog.Builder(c).setTitle(c.getString(R.string.app)).setMessage(c.getString(R.string.acerca_texto, v))
                .setNeutralButton(R.string.licencias) { _, _ -> licencias(c) }.setPositiveButton(R.string.cerrar, null).show()
        }

        private fun licencias(c: Context) {
            val t = c.assets.open("NOTICE").bufferedReader().use { it.readText() }
            AlertDialog.Builder(c).setTitle(R.string.licencias).setMessage(t).setPositiveButton(R.string.cerrar, null).show()
        }
    }
}
