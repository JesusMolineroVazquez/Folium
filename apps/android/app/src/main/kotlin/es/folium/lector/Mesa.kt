package es.folium.lector

/** Las páginas encima de la mesa: cuáles hay, en qué orden y cuáles están elegidas. Es como la de Windows, `mesa.rs`. */
class Mesa<T> {
    private class Una<T>(var que: T, var elegida: Boolean)

    private var v = ArrayList<Una<T>>()
    private val atras = ArrayDeque<List<T>>()
    private val adelante = ArrayDeque<List<T>>()

    val cuantas get() = v.size
    val elegidas get() = v.filter { it.elegida }.map { it.que }
    val todas get() = v.map { it.que }
    val puedeDeshacer get() = atras.isNotEmpty()
    val puedeRehacer get() = adelante.isNotEmpty()

    operator fun get(i: Int) = v[i].que
    fun elegida(i: Int) = v[i].elegida

    private fun apunta() {
        atras.addLast(todas)
        if (atras.size > PASOS) atras.removeFirst()
        adelante.clear()
    }

    /** Elige una, o la suelta si ya lo estaba. */
    fun toca(i: Int) {
        v[i].elegida = !v[i].elegida
    }

    fun elige(i: Int) {
        v[i].elegida = true
    }

    fun eligeTodas(si: Boolean) = v.forEach { it.elegida = si }

    /** Las de un documento que se acaba de abrir: no es nada que deshacer. */
    fun empieza(x: List<T>) {
        v = x.mapTo(ArrayList()) { Una(it, false) }
    }

    /** Las pone delante de la que hace el número [i]. */
    fun pone(i: Int, x: List<T>) {
        if (x.isEmpty()) return
        apunta()
        eligeTodas(false)
        v.addAll(i.coerceIn(0, v.size), x.map { Una(it, false) })
    }

    /** Detrás de la última elegida o, si no hay, del final. */
    val trasElegidas get() = v.indexOfLast { it.elegida }.let { if (it < 0) v.size else it + 1 }

    fun quita(): Boolean {
        if (v.none { it.elegida }) return false
        apunta()
        v.removeAll { it.elegida }
        return true
    }

    /** Junta las elegidas y las lleva al hueco que hay delante de la que hace el número [i]. Falso si ya están ahí. */
    fun lleva(i: Int): Boolean {
        val (si, no) = v.partition { it.elegida }
        val a = i.coerceIn(0, v.size).let { k -> k - v.take(k).count { it.elegida } }
        if (si.isEmpty() || v.subList(a, minOf(a + si.size, v.size)).all { it.elegida }) return false
        apunta()
        v = ArrayList(no.take(a) + si + no.drop(a))
        return true
    }

    /** Las mueve un sitio. */
    fun empuja(haciaDelante: Boolean): Boolean {
        val (a, b) = v.indexOfFirst { it.elegida } to v.indexOfLast { it.elegida }
        if (a < 0) return false
        return if (haciaDelante) b + 1 < v.size && lleva(b + 2) else a > 0 && lleva(a - 1)
    }

    /** Cambia las elegidas o, si no hay, todas. */
    fun cambia(f: (T) -> T) {
        apunta()
        val solo = v.any { it.elegida }
        for (x in v) if (!solo || x.elegida) x.que = f(x.que)
    }

    fun deshace(haciaAtras: Boolean): Boolean {
        val (de, a) = if (haciaAtras) atras to adelante else adelante to atras
        val x = de.removeLastOrNull() ?: return false
        a.addLast(todas)
        empieza(x)
        return true
    }

    private companion object {
        /** Hasta dónde se puede deshacer. */
        const val PASOS = 100
    }
}
