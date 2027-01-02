package es.folium.lector.ui

import es.folium.lector.Orden
import es.folium.lector.Orden.*
import es.folium.lector.R
import es.folium.lector.ui.Sitio.*
import es.folium.lector.ui.Tarea.*
import java.text.Normalizer

/** Lo que se está haciendo con el documento. Cada una tiene su pestaña abajo, y encima sus herramientas. */
enum class Tarea(val nombre: Int, val icono: Int) {
    LEER(R.string.t_leer, R.drawable.i_leer),
    ANOTAR(R.string.t_anotar, R.drawable.i_resaltar),
    FIRMAR(R.string.t_firmar, R.drawable.i_firma),
    MEDIR(R.string.t_medir, R.drawable.i_medir),
    PAGINAS(R.string.t_paginas, R.drawable.i_paginas),
}

/** Dónde sale una herramienta. */
sealed interface Sitio {
    /** Con las de una tarea. */
    data class Barra(val tarea: Tarea) : Sitio

    /** Solo en el buscador, como cosa de una tarea. */
    data class De(val tarea: Tarea) : Sitio

    /** En «Más opciones». */
    data object Mas : Sitio

    /** Tiene su propio botón. */
    data object Siempre : Sitio
}

/** Cómo se enseña una orden: su nombre, otro más corto para la barra, su dibujo y con qué otras palabras se busca. */
class Herramienta(val orden: Orden, val nombre: Int, val icono: Int, val sitio: Sitio, val corto: Int = nombre, val otras: Int = 0) {
    val tarea get() = when (sitio) {
        is Barra -> sitio.tarea
        is De -> sitio.tarea
        else -> null
    }
}

/** Cómo está ahora una orden. */
class Estado(
    /** Se puede usar. */
    val puede: Boolean = true,
    /** Está encendido, como el fondo oscuro. */
    val puesta: Boolean = false,
    /** Es lo que hace el dedo al tocar la página. */
    val enMano: Boolean = false,
)

/**
 * Todo lo que se puede hacer con Folium. De aquí salen las herramientas de cada tarea, «Más opciones» y lo que encuentra el buscador.
 *
 * Para añadir una función: su nombre en [Orden], su renglón en [TODAS] y lo que hace en `Lector.haz`, que sin eso no compila. Si no vale
 * siempre que haya un documento, en `Lector.estado` se dice cuándo. La barra y el buscador la enseñan solos.
 */
object Catalogo {
    val TODAS = listOf(
        // ---- leer ----
        Herramienta(INDICE, R.string.o_indice, R.drawable.i_indice, Barra(LEER), otras = R.string.b_indice),
        Herramienta(MARCAR, R.string.o_marcar, R.drawable.i_marca, Barra(LEER), corto = R.string.c_marcar, otras = R.string.b_marcar),
        Herramienta(COMO_SE_VE, R.string.o_como_se_ve, R.drawable.i_ojo, Barra(LEER), otras = R.string.b_como_se_ve),
        Herramienta(NOCHE, R.string.o_noche, R.drawable.i_luna, Barra(LEER), corto = R.string.c_noche, otras = R.string.b_noche),
        Herramienta(IR, R.string.o_ir, R.drawable.i_ir, Barra(LEER), corto = R.string.c_ir, otras = R.string.b_ir),
        Herramienta(SEGUIDAS, R.string.o_seguidas, R.drawable.i_leer, De(LEER), otras = R.string.b_seguidas),
        Herramienta(DE_UNA, R.string.o_de_una, R.drawable.i_una, De(LEER), otras = R.string.b_de_una),
        Herramienta(AL_ANCHO, R.string.o_al_ancho, R.drawable.i_ancho, De(LEER), otras = R.string.b_al_ancho),
        Herramienta(ENTERA, R.string.o_entera, R.drawable.i_pagina, De(LEER), otras = R.string.b_entera),
        Herramienta(DOBLE, R.string.o_doble, R.drawable.i_leer, De(LEER), otras = R.string.b_doble),
        Herramienta(PORTADA, R.string.o_portada, R.drawable.i_pagina, De(LEER), otras = R.string.b_portada),
        Herramienta(RECORTAR, R.string.o_recortar, R.drawable.i_recortar, De(LEER), otras = R.string.b_recortar),
        Herramienta(GIRAR, R.string.o_girar, R.drawable.i_girar, De(LEER), otras = R.string.b_girar),
        Herramienta(GIRAR_ATRAS, R.string.o_girar_atras, R.drawable.i_girar_atras, De(LEER), otras = R.string.b_girar_atras),
        Herramienta(COMPLETA, R.string.o_completa, R.drawable.i_pantalla, De(LEER), otras = R.string.b_completa),
        Herramienta(MINIATURAS, R.string.o_miniaturas, R.drawable.i_paginas, De(LEER), otras = R.string.b_miniaturas),
        Herramienta(MARCADORES, R.string.o_marcadores, R.drawable.i_marca, De(LEER), otras = R.string.b_marcadores),
        Herramienta(REGRESAR, R.string.o_regresar, R.drawable.i_atras, De(LEER), otras = R.string.b_regresar),
        Herramienta(TODO, R.string.o_todo, R.drawable.i_recuadro, De(LEER), otras = R.string.b_todo),
        // ---- anotar ----
        Herramienta(RESALTAR, R.string.o_resaltar, R.drawable.i_resaltar, Barra(ANOTAR), otras = R.string.b_resaltar),
        Herramienta(RECUADRO, R.string.o_recuadro, R.drawable.i_recuadro, Barra(ANOTAR), otras = R.string.b_recuadro),
        Herramienta(FLECHA, R.string.o_flecha, R.drawable.i_flecha, Barra(ANOTAR), otras = R.string.b_flecha),
        Herramienta(TEXTO, R.string.o_texto, R.drawable.i_texto, Barra(ANOTAR), otras = R.string.b_texto),
        Herramienta(LAPIZ, R.string.o_lapiz, R.drawable.i_lapiz, Barra(ANOTAR), otras = R.string.b_lapiz),
        Herramienta(ROTULADOR, R.string.o_rotulador, R.drawable.i_rotulador, Barra(ANOTAR), otras = R.string.b_rotulador),
        Herramienta(NOTA, R.string.o_nota, R.drawable.i_nota, Barra(ANOTAR), otras = R.string.b_nota),
        Herramienta(NUBE, R.string.o_nube, R.drawable.i_nube, Barra(ANOTAR), otras = R.string.b_nube),
        Herramienta(SUBRAYAR, R.string.o_subrayar, R.drawable.i_subrayar, Barra(ANOTAR), otras = R.string.b_subrayar),
        Herramienta(TACHAR, R.string.o_tachar, R.drawable.i_tachar, Barra(ANOTAR), otras = R.string.b_tachar),
        Herramienta(GOMA, R.string.o_goma, R.drawable.i_goma, Barra(ANOTAR), otras = R.string.b_goma),
        Herramienta(NOTAS, R.string.o_notas, R.drawable.i_indice, Barra(ANOTAR), otras = R.string.b_notas),
        // ---- firmar ----
        Herramienta(FIRMA_MANO, R.string.o_firma_mano, R.drawable.i_firma, Barra(FIRMAR), corto = R.string.c_firma_mano, otras = R.string.b_firma_mano),
        Herramienta(CERTIFICADO, R.string.o_certificado, R.drawable.i_certificado, Barra(FIRMAR), corto = R.string.c_certificado, otras = R.string.b_certificado),
        Herramienta(VER_FIRMAS, R.string.o_ver_firmas, R.drawable.i_ojo, Barra(FIRMAR), corto = R.string.c_ver_firmas, otras = R.string.b_ver_firmas),
        Herramienta(NUEVA_MANO, R.string.o_nueva_mano, R.drawable.i_lapiz, Barra(FIRMAR), otras = R.string.b_nueva_mano),
        // ---- medir ----
        Herramienta(DISTANCIA, R.string.o_distancia, R.drawable.i_medir, Barra(MEDIR), corto = R.string.c_distancia, otras = R.string.b_distancia),
        Herramienta(AREA, R.string.o_area, R.drawable.i_area, Barra(MEDIR), corto = R.string.c_area, otras = R.string.b_area),
        Herramienta(RECORRIDO, R.string.o_recorrido, R.drawable.i_recorrido, Barra(MEDIR), corto = R.string.c_recorrido, otras = R.string.b_recorrido),
        Herramienta(ESCALA, R.string.o_escala, R.drawable.i_escala, Barra(MEDIR), corto = R.string.c_escala, otras = R.string.b_escala),
        Herramienta(IMAN, R.string.o_iman, R.drawable.i_iman, Barra(MEDIR), corto = R.string.c_iman, otras = R.string.b_iman),
        Herramienta(CAPAS, R.string.o_capas, R.drawable.i_capas, Barra(MEDIR), otras = R.string.b_capas),
        Herramienta(MEDIDAS, R.string.o_medidas, R.drawable.i_indice, Barra(MEDIR), corto = R.string.c_medidas, otras = R.string.b_medidas),
        // ---- páginas ----
        Herramienta(PAG_TODAS, R.string.o_pag_todas, R.drawable.i_listo, Barra(PAGINAS), corto = R.string.c_pag_todas, otras = R.string.b_pag_todas),
        Herramienta(PAG_GIRA, R.string.o_pag_gira, R.drawable.i_girar, Barra(PAGINAS), corto = R.string.c_pag_gira, otras = R.string.b_pag_gira),
        Herramienta(PAG_ANADE, R.string.o_pag_anade, R.drawable.i_mas, Barra(PAGINAS), corto = R.string.c_pag_anade, otras = R.string.b_pag_anade),
        Herramienta(PAG_SACA, R.string.o_pag_saca, R.drawable.i_sacar, Barra(PAGINAS), corto = R.string.c_pag_saca, otras = R.string.b_pag_saca),
        Herramienta(PAG_QUITA, R.string.o_pag_quita, R.drawable.i_quitar, Barra(PAGINAS), corto = R.string.c_pag_quita, otras = R.string.b_pag_quita),
        Herramienta(PAG_PDF, R.string.o_pag_pdf, R.drawable.i_abrir, De(PAGINAS), otras = R.string.b_pag_pdf),
        Herramienta(PAG_FOTOS, R.string.o_pag_fotos, R.drawable.i_camara, De(PAGINAS), otras = R.string.b_pag_fotos),
        Herramienta(PAG_ANTES, R.string.o_pag_antes, R.drawable.i_arriba, De(PAGINAS), otras = R.string.b_pag_antes),
        Herramienta(PAG_DESPUES, R.string.o_pag_despues, R.drawable.i_abajo, De(PAGINAS), otras = R.string.b_pag_despues),
        Herramienta(ORGANIZAR, R.string.o_organizar, R.drawable.i_paginas, De(PAGINAS), otras = R.string.b_organizar),
        // ---- siempre a mano ----
        Herramienta(DESHACER, R.string.o_deshacer, R.drawable.i_deshacer, Siempre, otras = R.string.b_deshacer),
        Herramienta(BUSCAR, R.string.o_buscar, R.drawable.i_buscar, Siempre, otras = R.string.b_buscar),
        // ---- más opciones ----
        Herramienta(REHACER, R.string.o_rehacer, R.drawable.i_rehacer, Mas),
        Herramienta(GUARDAR, R.string.o_guardar, R.drawable.i_guardar, Mas),
        Herramienta(GUARDAR_COPIA, R.string.o_guardar_copia, R.drawable.i_guardar, Mas, otras = R.string.b_guardar_copia),
        Herramienta(COMPARTIR, R.string.o_compartir, R.drawable.i_compartir, Mas, corto = R.string.c_compartir, otras = R.string.b_compartir),
        Herramienta(COMPARTIR_PAGINA, R.string.o_compartir_pagina, R.drawable.i_camara, Mas, otras = R.string.b_compartir_pagina),
        Herramienta(IMPRIMIR, R.string.o_imprimir, R.drawable.i_imprimir, Mas, otras = R.string.b_imprimir),
        Herramienta(ABRIR, R.string.o_abrir, R.drawable.i_abrir, Mas, otras = R.string.b_abrir),
        Herramienta(FOTOS, R.string.o_fotos, R.drawable.i_camara, Mas, otras = R.string.b_fotos),
        Herramienta(UNIR, R.string.o_unir, R.drawable.i_paginas, Mas, otras = R.string.b_unir),
        Herramienta(ACERCA, R.string.o_acerca, R.drawable.i_info, Mas, otras = R.string.b_acerca),
    )

    /** «Más opciones» donde no hay un documento delante, y donde se organizan las páginas. */
    val MAS_INICIO = listOf(ABRIR, FOTOS, UNIR, NOCHE, ACERCA)
    val MAS_PAGINAS = listOf(REHACER, GUARDAR, COMPARTIR, PAG_ANTES, PAG_DESPUES)

    /** Lo que se ofrece antes de escribir nada. */
    private val LO_MAS_USADO = listOf(RESALTAR, FIRMA_MANO, AREA, PAG_ANADE, NOCHE, COMPARTIR, ABRIR, FOTOS, UNIR)

    /** Cuántas herramientas encuentra el buscador como mucho. */
    private const val CUANTAS = 7

    fun de(o: Orden) = TODAS.first { it.orden == o }

    /** Las herramientas de una tarea, en su orden. */
    fun herramientas(t: Tarea) = TODAS.filter { it.sitio == Barra(t) }

    /** Lo de «Más opciones» con un documento delante. */
    val mas get() = TODAS.filter { it.sitio == Mas }.map { it.orden }

    /** Sin tildes ni mayúsculas, letra por letra: cada una se queda en una. */
    fun llano(s: String) = s.map { Normalizer.normalize(it.toString(), Normalizer.Form.NFD)[0].lowercaseChar() }.joinToString("")

    /** Cómo de bien responde un nombre a lo que se busca: cuanto menos, mejor. Nulo si nada. */
    private fun puntos(nombre: String, otras: String, q: String): Int? {
        val (n, o) = llano(nombre) to llano(otras)
        fun empieza(s: String) = s.split(Regex("[^\\p{L}\\p{N}]+")).any { it.startsWith(q) }
        return when {
            n.startsWith(q) -> 0
            empieza(n) || ' ' in q && q in n -> 1
            empieza(o) -> 2
            q.length > 2 && q in n -> 3
            else -> null
        }
    }

    /** Las que responden a lo escrito de las que [vale] usar, la mejor primero; sin nada escrito, las que más se usan. */
    fun busca(escrito: String, dice: (Int) -> String, vale: (Orden) -> Boolean): List<Herramienta> {
        val q = llano(escrito.trim())
        if (q.isEmpty()) return LO_MAS_USADO.filter(vale).take(CUANTAS - 1).map(::de)
        return TODAS.filter { vale(it.orden) }.mapNotNull { h -> puntos(dice(h.nombre), if (h.otras == 0) "" else dice(h.otras), q)?.let { it to h } }
            .sortedBy { it.first }.take(CUANTAS).map { it.second }
    }

    /** Qué trozo del nombre es lo escrito. */
    fun parte(nombre: String, escrito: String): IntRange? {
        val q = llano(escrito.trim())
        val i = if (q.isEmpty()) -1 else llano(nombre).indexOf(q)
        return if (i < 0) null else i until i + q.length
    }
}
