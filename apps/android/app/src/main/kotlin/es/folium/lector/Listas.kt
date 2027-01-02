package es.folium.lector

import android.os.Handler
import android.os.Looper
import android.os.Process
import java.util.concurrent.Executors

/** Algo encontrado al buscar: la página, cuál de ella es, y su frase partida en lo de antes, lo buscado y lo de después. */
class Hallazgo(val pagina: Int, val cual: Int, val antes: String, val dice: String, val luego: String) {
    companion object {
        fun lee(t: String) = t.lineSequence().mapNotNull { l ->
            val v = l.split('\t')
            if (v.size < 5) null else Hallazgo(v[0].toIntOrNull() ?: return@mapNotNull null, v[1].toIntOrNull() ?: 0, Encima.entero(v[2]), Encima.entero(v[3]), Encima.entero(v[4]))
        }.toList()
    }
}

/** Una capa del documento, o el título de varias si [id] es cero. */
class Capa(val id: Int, val nivel: Int, val puesta: Boolean, val fija: Boolean, val nombre: String) {
    companion object {
        fun lee(t: String) = t.lineSequence().mapNotNull { l ->
            val v = l.split('\t')
            if (v.size < 5) null else Capa(v[0].toIntOrNull() ?: return@mapNotNull null, v[1].toIntOrNull() ?: 0, v[2] == "1", v[3] == "1", Encima.entero(v[4]))
        }.toList()
    }
}

/** Algo que hay puesto en una página, con lo que dice o lo que tiene debajo. El color es -1 si no tiene. */
class Puesta(val pagina: Int, val id: Long, val clase: Int, val color: Int, val caja: FloatArray, val autor: String, val texto: String) {
    companion object {
        fun lee(t: String) = t.lineSequence().mapNotNull { l ->
            val v = l.split('\t')
            if (v.size < 10) return@mapNotNull null
            val caja = FloatArray(4) { v[4 + it].toFloatOrNull() ?: 0f }
            Puesta(v[0].toIntOrNull() ?: return@mapNotNull null, v[1].toLongOrNull() ?: return@mapNotNull null, v[2].toIntOrNull() ?: Nota.OTRA, v[3].toIntOrNull() ?: -1, caja, Encima.entero(v[8]), Encima.entero(v[9]))
        }.toList()
    }
}

/** Lee en su hilo todo lo que hay puesto en el documento, y otra vez lo que cambie. Se usa desde el hilo de la interfaz. */
class Puestas(private val doc: Documento, private val alLeer: (filas: List<Puesta>, suman: List<String>, todas: Boolean) -> Unit) {
    private val hilo = Executors.newSingleThreadExecutor()
    private val aqui = Handler(Looper.getMainLooper())

    /** Solo se toca desde su hilo. */
    private var notas = 0L
    private var cerrado = false
    private var pedido = false

    /** Mira lo que hay ahora y, si aún se está leyendo, sigue mirando. */
    fun mira() {
        aqui.removeCallbacksAndMessages(null)
        if (cerrado || pedido) return
        pedido = true
        hilo.execute {
            Process.setThreadPriority(Process.THREAD_PRIORITY_DEFAULT + 4 * Process.THREAD_PRIORITY_LESS_FAVORABLE)
            if (notas == 0L) notas = doc.con { Motor.notas(it) } ?: 0
            // antes de leerlas: si acaba entre medias, se mira una vez más
            val todas = notas == 0L || Motor.estanNotas(notas)
            val v = if (notas == 0L) emptyList() else Puesta.lee(String(Motor.filasNotas(notas), Charsets.UTF_8))
            val suman = if (notas == 0L) emptyList() else String(Motor.totalesNotas(notas), Charsets.UTF_8).split('\t')
            aqui.post {
                pedido = false
                if (cerrado) return@post
                alLeer(v, suman, todas)
                if (!todas) aqui.postDelayed(::mira, 250)
            }
        }
    }

    fun cierra() {
        cerrado = true
        aqui.removeCallbacksAndMessages(null)
        hilo.execute { if (notas != 0L) Motor.sueltaNotas(notas) }
        hilo.shutdown()
    }
}
