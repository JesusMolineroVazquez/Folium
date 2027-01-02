package es.folium.lector

/**
 * El tope de alejarse. Con la página en lo mínimo, juntar más los dedos no cambia nada, y tampoco lo que tiemblan: para volver a ampliar hay
 * que separarlos de verdad.
 */
class Minimo {
    private var suelto = 1.0

    /** Empieza otro gesto. */
    fun empieza() {
        suelto = 1.0
    }

    /** Lo que hay que ampliar de verdad cuando los dedos piden [k] veces y se está en lo mínimo; 1 si nada. */
    fun amplia(k: Double): Double {
        suelto = maxOf(1.0, suelto * k)
        if (suelto < HOLGURA) return 1.0
        // sin contar la holgura, que si no daría un salto
        return (suelto / HOLGURA).also { suelto = 1.0 }
    }

    companion object {
        private const val HOLGURA = 1.03

        /** ¿Se está ya en lo mínimo? */
        fun es(ancho: Double, min: Double) = ancho < min + 1
    }
}
