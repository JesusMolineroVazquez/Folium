package es.folium.lector

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.ImageView
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import java.util.concurrent.Executors

/** Lo que se ve al abrir la aplicación: seguir leyendo, lo reciente y abrir otro. */
class Inicio : Activity() {
    private lateinit var recientes: Recientes
    private val aparte = Executors.newSingleThreadExecutor()
    private val aqui = Handler(Looper.getMainLooper())

    override fun onCreate(s: Bundle?) {
        super.onCreate(s)
        recientes = Recientes(this)
        Barras.deBordeABorde(window)
        setContentView(R.layout.inicio)
        Barras.claras(window, !resources.getBoolean(R.bool.oscuro))
        val lista = findViewById<View>(R.id.lista)
        val abrir = findViewById<View>(R.id.abrir)
        val (l, r, t, b) = intArrayOf(lista.paddingLeft, lista.paddingRight, lista.paddingTop, lista.paddingBottom)
        val m = (abrir.layoutParams as ViewGroup.MarginLayoutParams).bottomMargin
        Barras.alCambiar(findViewById(R.id.raiz)) { q, _ ->
            lista.setPadding(l + q.left, t + q.top, r + q.right, b + q.bottom)
            abrir.layoutParams = (abrir.layoutParams as ViewGroup.MarginLayoutParams).apply {
                bottomMargin = m + q.bottom
                rightMargin = m + q.right
            }
        }
        abrir.setOnClickListener { elige() }
    }

    override fun onResume() {
        super.onResume()
        rellena()
    }

    override fun onDestroy() {
        aparte.shutdown()
        super.onDestroy()
    }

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
                Toast.makeText(this, R.string.quitado, Toast.LENGTH_SHORT).show()
                true
            }
        }
    }

    private fun abre(u: Uri) = startActivity(Intent(Intent.ACTION_VIEW, u, this, Lector::class.java))

    private fun elige() {
        val i = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf")
        try {
            @Suppress("DEPRECATION")
            startActivityForResult(i, 1)
        } catch (e: ActivityNotFoundException) {
            Toast.makeText(this, R.string.sin_archivos, Toast.LENGTH_LONG).show()
        }
    }

    @Deprecated("La forma nueva pide una biblioteca entera para lo mismo")
    override fun onActivityResult(cual: Int, como: Int, i: Intent?) {
        val u = i?.data
        if (cual == 1 && como == RESULT_OK && u != null) {
            // para escribir también, si la aplicación que lo tiene deja: así se pueden guardar los cambios ahí mismo
            for (m in intArrayOf(ESCRIBIR or Intent.FLAG_GRANT_READ_URI_PERMISSION, Intent.FLAG_GRANT_READ_URI_PERMISSION)) {
                try {
                    contentResolver.takePersistableUriPermission(u, m)
                    break
                } catch (_: SecurityException) {
                    // se abre igual, pero no saldrá en la lista
                }
            }
            startActivity(Intent(Intent.ACTION_VIEW, u, this, Lector::class.java).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or (i.flags and ESCRIBIR)))
        }
    }

    private companion object {
        const val ESCRIBIR = Intent.FLAG_GRANT_WRITE_URI_PERMISSION
    }
}
