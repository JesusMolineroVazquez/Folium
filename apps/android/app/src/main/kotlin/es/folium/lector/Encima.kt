package es.folium.lector

import android.os.Handler
import android.os.Looper
import android.os.Process
import java.util.concurrent.Executors

/** Una anotación de una página. Lo que ocupa, en puntos: izquierda, arriba, derecha y abajo. */
class Nota(val id: Long, val caja: FloatArray, val clase: Int, val fija: Boolean, val autor: String, val texto: String) {
    /** Se puede llevar a otro sitio. */
    val suelta get() = !fija && clase in DIBUJO..RECORRIDO

    /** Y cambiar de tamaño: una medida no, que dejaría de decir la verdad. */
    val elastica get() = suelta && clase < DISTANCIA

    val mide get() = clase in DISTANCIA..RECORRIDO

    /** Tiene un color que se le puede cambiar. */
    val colorida get() = !fija && clase != FIRMA && clase < OTRA

    companion object {
        const val RESALTADO = 0
        const val SUBRAYADO = 1
        const val TACHADO = 2
        const val NOTA = 3
        const val DIBUJO = 4
        const val FIRMA = 5
        const val LETRERO = 6
        const val FLECHA = 7
        const val RECUADRO = 8
        const val NUBE = 9
        const val DISTANCIA = 10
        const val AREA = 11
        const val RECORRIDO = 12
        const val OTRA = 13
    }
}

/** Un campo de un formulario. */
class Campo(
    val id: Int, val caja: FloatArray, val que: Int, private val mas: Int, val tope: Int, val puesto: Boolean, val fijo: Boolean, val nombre: String,
    val valor: String, val opciones: List<String>, val elegidas: Set<Int>,
) {
    /** De un texto: con varios renglones, o una contraseña. */
    val varios get() = que == TEXTO && mas and 1 != 0
    val clave get() = que == TEXTO && mas and 2 != 0

    /** De un botón redondo: se puede quitar sin poner otro. */
    val suelto get() = que == REDONDO && mas and 1 != 0

    /** De una lista: se pueden elegir varias, o escribir otra cosa. */
    val varias get() = que == LISTA && mas and 1 != 0
    val libre get() = que == LISTA && mas and 2 != 0
    val firmado get() = que == FIRMA && mas and 1 != 0

    companion object {
        const val TEXTO = 0
        const val CASILLA = 1
        const val REDONDO = 2
        const val LISTA = 3
        const val FIRMA = 4
    }
}

/** Lo que se puede tocar de una página. */
class Encima(val notas: List<Nota>, val campos: List<Campo>) {
    fun nota(id: Long) = notas.firstOrNull { it.id == id }

    /** El campo que hay en un punto; los de encima son los últimos. */
    fun campo(x: Float, y: Float) = campos.lastOrNull { !(it.fijo && !it.firmado) && x >= it.caja[0] && x <= it.caja[2] && y >= it.caja[1] && y <= it.caja[3] }

    companion object {
        /** Deshace lo que hace el motor para que un texto quepa en una columna. */
        fun entero(t: String): String {
            if ('\\' !in t) return t
            val b = StringBuilder(t.length)
            var i = 0
            while (i < t.length) {
                val c = t[i++]
                if (c != '\\' || i == t.length) b.append(c)
                else b.append(when (val d = t[i++]) { 'n' -> '\n'; 't' -> '\t'; else -> d })
            }
            return b.toString()
        }

        fun lee(t: String): Encima {
            val notas = ArrayList<Nota>()
            val campos = ArrayList<Campo>()
            for (l in t.lineSequence()) {
                val v = l.split('\t')
                if (v.size < 10) continue
                val caja = FloatArray(4) { v[2 + it].toFloatOrNull() ?: 0f }
                fun n(i: Int) = v[i].toIntOrNull() ?: 0
                if (v[0] == "n") notas.add(Nota(v[1].toLongOrNull() ?: continue, caja, n(6), n(7) != 0, entero(v[8]), entero(v[9])))
                else if (v[0] == "c" && v.size >= 13) {
                    val o = v.drop(13)
                    val elegidas = o.indices.filterTo(HashSet()) { o[it].startsWith("1") }
                    val id = v[1].toIntOrNull() ?: continue
                    campos.add(Campo(id, caja, n(6), n(7), n(8), n(9) != 0, n(10) != 0, entero(v[11]), entero(v[12]), o.map { entero(it.drop(1)) }, elegidas))
                }
            }
            return Encima(notas, campos)
        }
    }
}

/** Lee en su hilo lo que se puede tocar de las páginas que se ven, y otra vez cuando cambian. Se usa desde el hilo de la interfaz. */
class Encimas(private val doc: Documento, private val alLeer: () -> Unit) {
    private val hilo = Executors.newSingleThreadExecutor()
    private val aqui = Handler(Looper.getMainLooper())
    private val hechos = LinkedHashMap<Int, Pair<Int, Encima>>(16, 0.75f, true)
    private val pedidos = HashSet<Int>()

    @Volatile
    private var cerrado = false

    private fun version(i: Int) = doc.con { Motor.version(it, i) } ?: 0

    /** Lo de una página, si ya está; si ha cambiado, lo de antes mientras se lee lo nuevo. */
    fun toma(i: Int): Encima? {
        val h = hechos[i]
        val v = version(i)
        if (h?.first == v || cerrado || i in pedidos || pedidos.size >= 4) return h?.second
        pedidos.add(i)
        hilo.execute {
            Process.setThreadPriority(Process.THREAD_PRIORITY_DEFAULT + 4 * Process.THREAD_PRIORITY_LESS_FAVORABLE)
            val e = if (cerrado) null else lee(i)
            aqui.post {
                pedidos.remove(i)
                if (e != null && !cerrado) {
                    pon(i, v, e)
                    alLeer()
                }
            }
        }
        return h?.second
    }

    /** Lo que hay ahora mismo, aunque haya que esperar: justo después de cambiar algo, el motor ya lo tiene leído. */
    fun ya(i: Int): Encima? {
        val v = version(i)
        hechos[i]?.let { if (it.first == v) return it.second }
        return lee(i)?.also { pon(i, v, it) }
    }

    private fun lee(i: Int) = doc.con { Motor.encima(it, i) }?.let { Encima.lee(String(it, Charsets.UTF_8)) }

    private fun pon(i: Int, v: Int, e: Encima) {
        hechos[i] = v to e
        if (hechos.size > PAGINAS) hechos.remove(hechos.keys.first())
    }

    fun cierra() {
        cerrado = true
        hilo.shutdown()
        hechos.clear()
    }

    private companion object {
        const val PAGINAS = 64
    }
}
