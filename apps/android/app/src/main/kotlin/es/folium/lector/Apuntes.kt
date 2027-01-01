package es.folium.lector

import android.content.Context
import android.net.Uri
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** Una página marcada; sin [nombre], se dice solo cuál es. */
data class Marcador(val pagina: Int, val nombre: String)

/** Lo que se apunta de cada documento: las páginas marcadas, y si se ve girado o sin márgenes. */
class Apuntes(c: Context) {
    data class Apunte(val giro: Int = 0, val recorta: Boolean = false, val marcas: List<Marcador> = emptyList())

    private class Uno(val uri: String, val nombre: String, val paginas: Int, val apunte: Apunte)

    private val ajustes = c.getSharedPreferences("folium", Context.MODE_PRIVATE)

    private fun lee(): List<Uno> = try {
        val a = JSONArray(ajustes.getString("apuntes", "[]"))
        (0 until a.length()).map { i ->
            val o = a.getJSONObject(i)
            val m = o.getJSONArray("marcas")
            val marcas = (0 until m.length()).map { j -> m.getJSONObject(j).let { Marcador(it.getInt("pagina"), it.getString("nombre")) } }
            Uno(o.getString("uri"), o.getString("nombre"), o.getInt("paginas"), Apunte(o.getInt("giro") and 3, o.getBoolean("recorta"), marcas))
        }
    } catch (e: JSONException) {
        emptyList()
    }

    /** El mismo documento llega con otra dirección si lo da otra aplicación: entonces se reconoce por el nombre y las páginas. */
    private fun busca(v: List<Uno>, u: Uri, nombre: String, paginas: Int) = v.firstOrNull { it.uri == u.toString() }
        ?: if (nombre == "PDF" || paginas < 2) null else v.firstOrNull { it.nombre == nombre && it.paginas == paginas }

    fun de(u: Uri, nombre: String, paginas: Int) = busca(lee(), u, nombre, paginas)?.apunte ?: Apunte()

    fun apunta(u: Uri, nombre: String, paginas: Int, x: Apunte) {
        val v = lee()
        val era = busca(v, u, nombre, paginas)
        if ((era?.apunte ?: Apunte()) == x) return
        val a = JSONArray()
        val nuevo = Uno(u.toString(), nombre, paginas, x)
        for (q in (listOf(nuevo) + v.filter { it !== era }).filter { it.apunte != Apunte() }.take(CUANTOS)) {
            val m = JSONArray()
            for (y in q.apunte.marcas) m.put(JSONObject().put("pagina", y.pagina).put("nombre", y.nombre))
            a.put(
                JSONObject().put("uri", q.uri).put("nombre", q.nombre).put("paginas", q.paginas).put("giro", q.apunte.giro)
                    .put("recorta", q.apunte.recorta).put("marcas", m),
            )
        }
        ajustes.edit().putString("apuntes", a.toString()).apply()
    }

    private companion object {
        const val CUANTOS = 300
    }
}
