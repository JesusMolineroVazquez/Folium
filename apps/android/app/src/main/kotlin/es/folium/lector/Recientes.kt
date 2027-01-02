package es.folium.lector

import android.content.Context
import android.net.Uri
import org.json.JSONArray
import org.json.JSONObject
import java.io.File

/** Los documentos abiertos hace poco y por dónde iba la lectura de cada uno. */
class Recientes(private val c: Context) {
    data class Uno(
        val uri: Uri, val nombre: String, val pagina: Int, val parte: Float, val leyendo: Int, val paginas: Int, val volver: Boolean,
    )

    private val ajustes = c.getSharedPreferences("folium", Context.MODE_PRIVATE)

    var noche: Boolean
        get() = ajustes.getBoolean("noche", false)
        set(v) = ajustes.edit().putBoolean("noche", v).apply()

    /** Cómo se colocan las páginas de todos los documentos. */
    var forma: Forma
        get() = ajustes.run {
            Forma(getBoolean("de_una", false), getBoolean("doble", false), getBoolean("portada", false), getBoolean("entera", false))
        }
        set(f) = ajustes.edit().putBoolean("de_una", f.deUna).putBoolean("doble", f.doble).putBoolean("portada", f.portada)
            .putBoolean("entera", f.entera).apply()

    private fun lee(): List<Uno> = try {
        val a = JSONArray(ajustes.getString("recientes", "[]"))
        (0 until a.length()).map { i ->
            val o = a.getJSONObject(i)
            Uno(
                Uri.parse(o.getString("uri")), o.getString("nombre"), o.getInt("pagina"), o.getDouble("parte").toFloat(),
                o.getInt("leyendo"), o.getInt("paginas"), o.getBoolean("volver"),
            )
        }
    } catch (e: org.json.JSONException) {
        emptyList()
    }

    private fun escribe(v: List<Uno>) {
        val a = JSONArray()
        for (u in v) {
            a.put(
                JSONObject().put("uri", u.uri.toString()).put("nombre", u.nombre).put("pagina", u.pagina)
                    .put("parte", u.parte.toDouble()).put("leyendo", u.leyendo).put("paginas", u.paginas).put("volver", u.volver),
            )
        }
        ajustes.edit().putString("recientes", a.toString()).apply()
    }

    /** Los que se pueden volver a abrir desde aquí. Los que prestó otra aplicación solo se recuerdan por si los vuelve a prestar. */
    fun lista() = lee().filter { it.volver }

    fun de(u: Uri) = lee().firstOrNull { it.uri == u }

    /** El mismo documento llega con otra dirección si lo da otra aplicación: se reconoce por el nombre y las páginas. */
    fun parecido(nombre: String, paginas: Int) =
        if (nombre == "PDF" || paginas < 2) null else lee().firstOrNull { it.nombre == nombre && it.paginas == paginas }

    fun apunta(u: Uno) {
        val v = listOf(u) + lee().filter { it.uri != u.uri }
        for (x in v.drop(CUANTOS)) tira(x)
        escribe(v.take(CUANTOS))
    }

    fun olvida(u: Uri) {
        val (fuera, quedan) = lee().partition { it.uri == u }
        fuera.forEach(::tira)
        escribe(quedan)
    }

    private fun tira(u: Uno) {
        portada(u.uri).delete()
        if (u.volver) {
            for (m in intArrayOf(android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION, android.content.Intent.FLAG_GRANT_WRITE_URI_PERMISSION)) {
                try {
                    c.contentResolver.releasePersistableUriPermission(u.uri, m)
                } catch (_: SecurityException) {
                    // ya no lo teníamos
                }
            }
        }
    }

    /** Dónde se guarda el dibujo de la primera página. */
    fun portada(u: Uri): File {
        val h = java.security.MessageDigest.getInstance("SHA-256").digest(u.toString().toByteArray())
        return File(File(c.filesDir, "portadas").apply { mkdirs() }, h.take(12).joinToString("") { "%02x".format(it) } + ".webp")
    }

    companion object {
        private const val CUANTOS = 30
    }
}
