package es.folium.lector

import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream

/** Los documentos abiertos hace poco y por dónde iba la lectura de cada uno. */
class Recientes(private val c: Context) {
    /** [origen] es la dirección con que lo prestó otra aplicación, si [uri] es la copia que se guardó. */
    data class Uno(
        val uri: Uri, val nombre: String, val pagina: Int, val parte: Float, val leyendo: Int, val paginas: Int, val volver: Boolean,
        val lupa: VistaPdf.Lupa? = null, val origen: String? = null,
    ) {
        fun es(u: Uri) = uri == u || origen == u.toString()
    }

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
                if (o.has("veces")) VistaPdf.Lupa(o.getDouble("veces").toFloat(), o.getDouble("medio").toFloat()) else null,
                if (o.has("origen")) o.getString("origen") else null,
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
                    .put("parte", u.parte.toDouble()).put("leyendo", u.leyendo).put("paginas", u.paginas).put("volver", u.volver)
                    // JSON no sabe de números que no lo son
                    .apply { u.lupa?.takeIf { it.veces.isFinite() && it.medio.isFinite() }?.let { put("veces", it.veces.toDouble()).put("medio", it.medio.toDouble()) } }
                    .putOpt("origen", u.origen),
            )
        }
        ajustes.edit().putString("recientes", a.toString()).apply()
    }

    /** Los que se pueden volver a abrir desde aquí. Los demás solo se recuerdan por si los vuelve a prestar quien los tiene. */
    fun lista() = lee().filter { it.volver }

    fun de(u: Uri) = lee().firstOrNull { it.es(u) }

    /** El mismo documento llega con otra dirección si lo da otra aplicación: se reconoce por el nombre y las páginas. */
    fun parecido(nombre: String, paginas: Int) =
        if (nombre == "PDF" || paginas < 2) null else lee().firstOrNull { it.nombre == nombre && it.paginas == paginas }

    fun apunta(u: Uno) {
        val v = lee()
        val era = v.firstOrNull { it.es(u.uri) }
        // si se guardó una copia, lo que se recuerda es ella
        val x = if (era?.origen != null) u.copy(uri = era.uri, volver = true, origen = era.origen) else u
        val quedan = listOf(x) + v.filter { it !== era }
        for (y in quedan.drop(CUANTOS)) tira(y)
        escribe(quedan.take(CUANTOS))
    }

    fun olvida(u: Uri) {
        val (fuera, quedan) = lee().partition { it.es(u) }
        escribe(quedan)
        fuera.forEach(::tira)
    }

    // ---- lo que presta otra aplicación ----

    private val prestados get() = File(c.filesDir, "prestados")

    fun esCopia(u: Uri) = u.scheme == "file" && u.path?.startsWith(prestados.path + "/") == true

    /** Guarda una copia de un documento, que se llama igual. Nulo si no cabe o no se puede. Tarda. */
    fun copia(u: Uri, nombre: String): File? {
        val n = nombre.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_").takeLast(120)
        val f = File(File(prestados, java.util.UUID.randomUUID().toString()), if (n.endsWith(".pdf", true)) n else "$n.pdf")
        try {
            ParcelFileDescriptor.AutoCloseInputStream(Ficheros.abre(c, u)).use { e ->
                // el que lo presta puede haberlo leído ya en parte
                e.channel.position(0)
                val largo = e.channel.size()
                if (largo > UNO || c.filesDir.usableSpace < 3 * largo + RESPIRO) return null
                f.parentFile!!.mkdirs()
                FileOutputStream(f).use { e.copyTo(it) }
            }
            return f
        } catch (e: Exception) {
            // cada aplicación falla a su manera
            f.parentFile!!.deleteRecursively()
            return null
        }
    }

    /** El que se abrió con la dirección [u] se volverá a abrir desde su copia. */
    fun adopta(u: Uri, f: File) {
        val v = lee()
        val era = v.firstOrNull { it.es(u) } ?: return
        // el mismo, prestado otra vez: la copia de antes sobra
        val sobran = v.filter { it !== era && it.origen != null && it.nombre == era.nombre && it.paginas == era.paginas && it.uri.path?.let { p -> File(p).length() } == f.length() }
        var total = 0L
        val quedan = ArrayList<Uno>()
        for (x in v - sobran.toSet()) {
            val y = if (x === era) x.copy(uri = Uri.fromFile(f), volver = true, origen = x.origen ?: u.toString()) else x
            if (y.origen != null) total += File(y.uri.path!!).length()
            // entre todas tampoco pueden ocupar cualquier cosa: se van las más viejas
            if (y.origen == null || total <= TODAS || x === era) quedan.add(y)
        }
        escribe(quedan)
        for (x in v) if (x !== era && x !in quedan) tira(x)
        if (esCopia(era.uri)) File(era.uri.path!!).parentFile!!.deleteRecursively()
        barre()
    }

    /** Quita las copias que no son de nadie. Las recién hechas puede que aún estén por apuntar. */
    fun barre() {
        val suyas = lee().mapNotNullTo(HashSet()) { if (it.origen != null) File(it.uri.path!!).parentFile else null }
        prestados.listFiles()?.forEach { if (it !in suyas && System.currentTimeMillis() - it.lastModified() > 3_600_000) it.deleteRecursively() }
    }

    private fun tira(u: Uno) {
        portada(Uri.parse(u.origen ?: u.uri.toString())).delete()
        if (esCopia(u.uri)) File(u.uri.path!!).parentFile!!.deleteRecursively()
        else if (u.volver) {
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
        // la copia y el que se prestó son el mismo
        val cual = if (esCopia(u)) de(u)?.origen ?: u.toString() else u.toString()
        val h = java.security.MessageDigest.getInstance("SHA-256").digest(cual.toByteArray())
        return File(File(c.filesDir, "portadas").apply { mkdirs() }, h.take(12).joinToString("") { "%02x".format(it) } + ".webp")
    }

    companion object {
        private const val CUANTOS = 30

        /** Lo más grande que se copia, lo que pueden ocupar todas las copias y lo que se deja libre. */
        private const val UNO = 150L shl 20
        private const val TODAS = 500L shl 20
        private const val RESPIRO = 200L shl 20
    }
}
