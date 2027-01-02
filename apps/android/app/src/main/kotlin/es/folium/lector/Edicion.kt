package es.folium.lector

import android.app.AlertDialog
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Rect
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.LayerDrawable
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.security.KeyChain
import android.text.InputFilter
import android.text.InputType
import android.view.ActionMode
import android.view.Gravity
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.widget.Button
import android.widget.CheckBox
import android.widget.EditText
import android.widget.HorizontalScrollView
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.io.File
import java.io.IOException
import java.text.DecimalFormatSymbols
import kotlin.concurrent.thread

/** Todo lo que cambia el documento: la barra de dibujar, las notas, los campos, guardar y firmar. */
class Edicion(private val a: Lector, private val vista: VistaPdf) {
    private val aqui = Handler(Looper.getMainLooper())
    private val barra = a.findViewById<View>(R.id.pinceles)
    private val guardar = a.findViewById<ImageButton>(R.id.guardar)
    private val utiles = mapOf(
        Util.LAPIZ to R.id.lapiz, Util.ROTULADOR to R.id.rotulador, Util.GOMA to R.id.goma, Util.TEXTO to R.id.escribir, Util.NOTA to R.id.nota,
        Util.MANO to R.id.firmar_mano,
    )
    private val cuales = mapOf(
        Util.FLECHA to R.id.flecha, Util.RECUADRO to R.id.recuadro, Util.NUBE to R.id.nube, Util.DISTANCIA to R.id.distancia, Util.AREA to R.id.area,
        Util.ESCALA to R.id.escala,
    )

    /** La última figura y la última medida que se eligieron: su botón vuelve a ellas. */
    private var figura = Util.FLECHA
    private var medida = Util.DISTANCIA

    /** Lo que se iba a medir cuando hubo que decir la escala. */
    private var luegoMide: Util? = null
    private val colores = List(5) { muestra { pon(it, null) } }
    private val gruesos = List(3) { muestra { pon(null, it) } }

    /** Está puesta la barra de dibujar. */
    var dibujando = false
        private set

    /** Ya se ha dicho que se quiere cambiar aunque esté firmado. */
    private var avisado = false

    /** Se ha dicho que los cambios no se guarden. */
    private var descartado = false
    private var ocupado = false

    /** Las filas de la barra de dibujar. */
    val filas get() = pluma?.util?.let { if (!dibujando) 1 else if (it.figura >= 0) 3 else if (it.conTinta) 2 else 1 } ?: 1

    private val pluma get() = vista.pluma
    private val estado get() = a.doc?.con { Motor.estado(it) } ?: 0
    val sinGuardar get() = estado and 1 != 0

    init {
        for ((u, v) in utiles) a.findViewById<View>(v).setOnClickListener { usa(u) }
        a.findViewById<View>(R.id.figuras).setOnClickListener { usa(if (pluma?.util in FIGURAS) pluma!!.util else figura) }
        a.findViewById<View>(R.id.medir).setOnClickListener { usa(if (pluma?.util?.mide == true) pluma!!.util else medida) }
        for ((u, v) in cuales) a.findViewById<View>(v).setOnClickListener { if (pluma?.util != u) usa(u) }
        a.findViewById<View>(R.id.deshacer).setOnClickListener { deshace(true) }
        a.findViewById<View>(R.id.rehacer).setOnClickListener { deshace(false) }
        a.findViewById<View>(R.id.listo).setOnClickListener { cierra() }
        a.findViewById<View>(R.id.anotar).setOnClickListener { abre() }
        guardar.setOnClickListener { guarda() }
        a.findViewById<LinearLayout>(R.id.tintas).apply {
            colores.forEach(::addView)
            addView(View(a), LinearLayout.LayoutParams(0, 1, 0.5f))
            gruesos.forEach(::addView)
        }
        vista.alCambiar = ::alDia
        vista.alNoPoder = { di(R.string.no_se_cambia) }
        vista.alCampo = ::campo
        vista.alNota = { i, n -> nota(i, n) }
        vista.alPoner = ::pon
        vista.alHacer = ::hecha
        vista.alFaltarEscala = {
            pluma?.util = Util.ESCALA
            luegoMide = Util.AREA
            avisa(R.string.falta_escala)
            alDia()
        }
        vista.alColocar = { i, n, c -> conPermiso { hecho(cambia { Motor.coloca(it, i, n.id, c) }, i) } }
        vista.alElegir = { si ->
            if (!si) modo?.finish() else if (modo == null) modo = vista.startActionMode(opciones, ActionMode.TYPE_FLOATING)
            a.vuelve()
        }
        vista.alMoverElegida = { si ->
            modo?.hide(if (si) 3000 else 0)
            modo?.invalidateContentRect()
        }
    }

    private fun di(t: Int) = Toast.makeText(a, t, Toast.LENGTH_SHORT).show()
    private fun avisa(t: Int) = Toast.makeText(a, t, Toast.LENGTH_LONG).show()

    // ---- la barra ----

    private fun muestra(f: () -> Unit) = ImageButton(a).apply {
        layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f)
        setBackgroundResource(R.drawable.toque)
        setOnClickListener { f() }
    }

    private fun pon(color: Int?, grueso: Int?) {
        val p = pluma ?: return
        val (c, g) = p.tintas.puesto(p.util)
        p.tintas.pon(p.util, color ?: c, grueso ?: g)
        alDia()
    }

    fun abre() {
        if (a.doc == null || dibujando) return
        conPermiso {
            vista.suelta()
            dibujando = true
            pluma?.util = Util.LAPIZ
            a.barras()
            alDia()
        }
    }

    fun cierra() {
        pluma?.util = Util.NADA
        if (!dibujando) return
        dibujando = false
        a.barras()
        alDia()
    }

    /** Cambia lo que se hace con el dedo; lo que ya estaba puesto, se quita. */
    private fun usa(u: Util) {
        val p = pluma ?: return
        vista.suelta()
        if (p.util == u) p.util = Util.NADA
        else if (u == Util.MANO && Mano.guardada(a) == null) return dibujaMano { usa(u) }
        else {
            p.util = u
            luegoMide = null
            if (u in FIGURAS) figura = u
            if (u == Util.DISTANCIA || u == Util.AREA) medida = u
            when (u) {
                Util.NOTA -> di(R.string.toca_nota)
                Util.MANO -> di(R.string.toca_firma)
                Util.TEXTO -> di(R.string.toca_texto)
                Util.FLECHA, Util.RECUADRO, Util.NUBE -> di(R.string.haz_figura)
                Util.DISTANCIA -> avisa(R.string.haz_distancia)
                Util.AREA -> avisa(R.string.haz_area)
                Util.ESCALA -> avisa(R.string.haz_escala)
                else -> Unit
            }
        }
        alDia()
    }

    /** Pone los mandos como está el documento. */
    fun alDia() {
        val p = pluma
        val e = estado
        a.vuelve()
        a.margenes()
        guardar.visibility = if (e and 1 != 0) View.VISIBLE else View.GONE
        for (v in intArrayOf(R.id.deshacer, R.id.rehacer, R.id.listo)) a.findViewById<View>(v).visibility = if (dibujando) View.VISIBLE else View.GONE
        for (v in intArrayOf(R.id.ver_indice, R.id.buscar)) a.findViewById<View>(v).visibility = if (dibujando) View.GONE else View.VISIBLE
        val noche = vista.noche
        val sobre = a.getColor(if (noche) R.color.sobre_noche else R.color.sobre)
        val acento = a.getColor(if (noche) R.color.tirador_noche else R.color.primario)
        barra.backgroundTintList = ColorStateList.valueOf(a.getColor(if (noche) R.color.pildora_noche else R.color.superficie_alta))
        val botones = utiles.map { (u, v) -> v to (p?.util == u) } + (R.id.figuras to (p?.util in FIGURAS)) + (R.id.medir to (p?.util?.mide == true))
        for ((v, puesto) in botones) a.findViewById<ImageButton>(v).apply {
            isSelected = puesto
            setBackgroundResource(if (puesto) R.drawable.segmento else R.drawable.toque)
            backgroundTintList = if (puesto) ColorStateList.valueOf(acento) else null
            imageTintList = ColorStateList.valueOf(if (!puesto) sobre else a.getColor(if (noche) R.color.indice_noche else R.color.sobre_primario))
        }
        a.findViewById<View>(R.id.cuales).visibility = if (p != null && p.util.figura >= 0) View.VISIBLE else View.GONE
        for ((u, v) in cuales) a.findViewById<TextView>(v).apply {
            val puesto = p?.util == u
            visibility = if (p != null && p.util.mide == u.mide) View.VISIBLE else View.GONE
            isSelected = puesto
            backgroundTintList = ColorStateList.valueOf(if (puesto) acento else 0)
            setTextColor(if (!puesto) sobre else a.getColor(if (noche) R.color.indice_noche else R.color.sobre_primario))
        }
        for ((v, si) in listOf(R.id.deshacer to (e and 2 != 0 || p?.figuras?.viva != null), R.id.rehacer to (e and 4 != 0), R.id.listo to true)) a.findViewById<ImageButton>(v).apply {
            isEnabled = si
            imageTintList = ColorStateList.valueOf(sobre)
            imageAlpha = if (si) 255 else 90
        }
        val conTinta = p?.util?.conTinta == true
        a.findViewById<View>(R.id.tintas).visibility = if (conTinta) View.VISIBLE else View.GONE
        if (p == null || !conTinta) return
        val (c, g) = p.tintas.puesto(p.util)
        val d = a.resources.displayMetrics.density
        colores.forEachIndexed { i, b ->
            b.setImageDrawable(redondo(0xFF000000.toInt() or Tintas.COLORES[p.tintas.cual(p.util)][i], 24 * d, if (i == c) acento else null))
            b.isSelected = i == c
            b.contentDescription = a.getString(R.string.color_n, i + 1)
        }
        gruesos.forEachIndexed { i, b ->
            b.setImageDrawable(redondo(sobre, (6 + 5 * i) * d, if (i == g) acento else null))
            b.isSelected = i == g
            b.contentDescription = a.getString(intArrayOf(R.string.fino, R.string.medio, R.string.grueso)[i])
        }
    }

    /** Un punto de un color, con un aro alrededor si es el que está puesto. */
    private fun redondo(color: Int, lado: Float, aro: Int?): LayerDrawable {
        val d = a.resources.displayMetrics.density
        val punto = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(color)
            // el negro, de noche, no se vería
            if (vista.noche) setStroke(d.toInt(), 0x66FFFFFF)
        }
        val borde = GradientDrawable().apply {
            shape = GradientDrawable.OVAL
            setColor(0)
            if (aro != null) setStroke((2 * d).toInt(), aro)
        }
        return LayerDrawable(arrayOf(borde, punto)).apply {
            setLayerSize(0, (34 * d).toInt(), (34 * d).toInt())
            setLayerSize(1, lado.toInt(), lado.toInt())
            setLayerGravity(0, Gravity.CENTER)
            setLayerGravity(1, Gravity.CENTER)
        }
    }

    // ---- cambiar ----

    private fun cambia(f: (Long) -> Long) = a.doc?.con(f) ?: -1

    /** Tras cambiar algo: si no se ha podido, se dice. */
    private fun hecho(id: Long, i: Int? = null, elige: Boolean = true): Boolean {
        if (id < 0) di(R.string.no_se_cambia)
        vista.cambiada()
        // lo que estaba elegido puede que ya no sea lo mismo
        if (i != null) {
            val n = if (id >= 0 && elige) vista.encima(i)?.nota(id) else null
            if (n != null && n.suelta) pluma?.elige(i, n) else pluma?.suelta()
        }
        return id >= 0
    }

    /** Hace algo que cambia el documento; si está firmado, antes lo pregunta. */
    private fun conPermiso(f: () -> Unit) {
        val p = if (avisado) -1 else a.doc?.con { Motor.permiso(it) } ?: return
        if (p < 0) {
            avisado = true
            return f()
        }
        AlertDialog.Builder(a).setTitle(R.string.esta_firmado).setMessage(if (p == 1) R.string.firmado_cerrado else R.string.firmado_cambia)
            .setNegativeButton(R.string.cancelar, null).setPositiveButton(R.string.cambiarlo) { _, _ ->
                avisado = true
                f()
            }.show()
    }

    fun deshace(atras: Boolean) {
        if (atras && pluma?.figuras?.quitaPunto() == true) return
        if (a.doc?.con { Motor.deshace(it, atras) } != true) return
        pluma?.olvida()
        vista.cambiada()
    }

    /** Resalta, subraya o tacha lo seleccionado. */
    fun marca(que: Int) {
        val (x, y) = vista.seleccion ?: return
        val t = pluma?.tintas ?: return
        conPermiso {
            val tinta = t.tinta(if (que == Nota.RESALTADO) Util.ROTULADOR else Util.LAPIZ)
            val bien = a.doc?.con { Motor.marca(it, que, x.pagina, x.letra, y.pagina, y.letra, tinta) } == true
            vista.suelta()
            hecho(if (bien) 0 else -1)
        }
    }

    private fun pon(u: Util, i: Int, p: FloatArray) {
        when (u) {
            Util.TEXTO -> {
                // el que ya hay ahí, se cambia
                val ya = a.doc?.con { Motor.notaEn(it, i, p[0], p[1], 0f) }?.let { vista.encima(i)?.nota(it) }?.takeIf { it.clase == Nota.LETRERO && !it.fija }
                if (ya != null) letrero(i, ya) else pideLetrero(R.string.escribir, "", null) { t ->
                    val x = pluma?.tintas ?: return@pideLetrero
                    if (t.isBlank()) return@pideLetrero
                    recuerda(t)
                    // en un plano, una letra de folio no se vería
                    val letra = x.grosor(Util.TEXTO) * (vista.lado(i) / 595f).coerceAtLeast(1f)
                    conPermiso { hecho(cambia { Motor.ponTexto(it, i, p[0], p[1], t.toByteArray(), x.tinta(Util.TEXTO), letra) }, i) }
                }
            }
            Util.NOTA -> {
                pluma?.util = Util.NADA
                alDia()
                texto(R.string.nota_nueva, "", null) { t ->
                    val tinta = pluma?.tintas?.tinta(Util.ROTULADOR) ?: return@texto
                    if (t.isNotBlank()) conPermiso { hecho(cambia { Motor.ponNota(it, i, p[0], p[1], t.trim().toByteArray(), tinta) }) }
                }
            }
            Util.MANO -> {
                val m = Mano.guardada(a) ?: return
                // unos cinco centímetros de ancho
                val w = minOf(150f, 60 * m.forma)
                pluma?.util = Util.NADA
                conPermiso {
                    val id = cambia { Motor.ponMano(it, i, m.puntos, m.largos, vista.cuadroEn(i, p, w, w / m.forma), Mano.TINTA, Mano.GROSOR) }
                    if (hecho(id, i)) di(R.string.puedes_moverla)
                }
                alDia()
            }
            Util.CERTIFICADO -> {
                pluma?.util = Util.NADA
                alDia()
                firmando?.let { firma(it, -1, i, vista.cuadroEn(i, p, 210f, 64f)) }
            }
            else -> Unit
        }
    }

    // ---- escribir encima ----

    /** Cambia lo que dice un texto; si se deja en blanco, se quita. */
    private fun letrero(i: Int, n: Nota) = pideLetrero(R.string.cambiar_texto, n.texto, { quita(i, n) }) { t ->
        if (t.isBlank()) quita(i, n) else if (t != n.texto) conPermiso { hecho(cambia { Motor.escribe(it, i, n.id, t.toByteArray()) }, i) }
    }

    /** Los últimos textos cortos, que suelen ser el nombre o el DNI de quien rellena el papel. */
    private val ajustes = a.getSharedPreferences("folium", android.content.Context.MODE_PRIVATE)
    private val ultimos get() = ajustes.getString("textos", "")!!.lines().filter { it.isNotEmpty() }

    private fun recuerda(t: String) {
        // las fechas y los importes no se repiten
        if (t.length > 24 || '\n' in t || t == "X" || t[0].isDigit()) return
        ajustes.edit().putString("textos", (listOf(t) + (ultimos - t)).take(5).joinToString("\n")).apply()
    }

    private fun pideLetrero(titulo: Int, ini: String, quita: (() -> Unit)?, si: (String) -> Unit) {
        val hoy = java.text.DateFormat.getDateInstance(java.text.DateFormat.SHORT).run {
            // con el año entero, como se escribe en un papel
            (this as? java.text.SimpleDateFormat)?.apply { if ("yyyy" !in toPattern()) applyPattern(toPattern().replace("yy", "y").replace(Regex("y+"), "yyyy")) }
            format(java.util.Date())
        }
        texto(titulo, ini, quita, "", if (ini.isEmpty()) listOf(hoy, "X") + ultimos.take(3) else emptyList()) { t ->
            val mal = Motor.sinLetra(t.toByteArray())
            if (mal == 0) return@texto si(t.trimEnd())
            AlertDialog.Builder(a).setMessage(a.getString(R.string.sin_esa_letra, String(Character.toChars(mal)))).setPositiveButton(R.string.aceptar) { _, _ ->
                pideLetrero(titulo, t, quita, si)
            }.show()
        }
    }

    // ---- figuras y medidas ----

    private fun hecha(f: Figuras.Hecha) {
        val falta = f.util == Util.ESCALA || f.util.mide && a.doc?.con { Motor.hayEscala(it, f.pagina, f.puntos[0][0], f.puntos[0][1]) } != true
        if (falta) pideEscala(f, "") else pon(f)
    }

    private fun pon(f: Figuras.Hecha) {
        val id = cambia { Motor.figura(it, f.pagina, f.util.figura, f.todos, f.tinta, f.grosor) }
        if (id >= 0) pluma?.puesta(f) else pluma?.figuras?.deja()
        hecho(id)
    }

    /** Pregunta lo que mide de verdad la línea que se acaba de hacer. Ella misma se queda puesta, ya con su medida. */
    private fun pideEscala(f: Figuras.Hecha, ini: String) {
        a.pregunta(R.string.escala_titulo, a.getString(R.string.escala_pide), false, { pluma?.figuras?.deja() }, a.getString(R.string.escala_pista), ini) { t ->
            if (a.doc?.con { Motor.ponEscala(it, f.pagina, f.todos, t.toByteArray(), DecimalFormatSymbols.getInstance().decimalSeparator == ',') } != true) {
                avisa(R.string.escala_mal)
                return@pregunta pideEscala(f, t)
            }
            pon(f)
            val luego = luegoMide ?: Util.DISTANCIA
            if (f.util == Util.ESCALA) usa(luego)
            di(R.string.escala_puesta)
        }
    }

    private fun colorea(i: Int, n: Nota) {
        val v = Tintas.COLORES[if (n.clase == Nota.RESALTADO || n.clase == Nota.NOTA) 1 else 0]
        var d: AlertDialog? = null
        val d1 = a.resources.displayMetrics.density
        val fila = LinearLayout(a).apply {
            val aire = resources.getDimensionPixelSize(R.dimen.dialogo)
            setPadding(aire, aire / 2, aire, aire / 2)
            v.forEachIndexed { k, color ->
                addView(muestra {
                    d?.dismiss()
                    conPermiso { hecho(cambia { Motor.pinta(it, i, n.id, color) }, i) }
                }.apply {
                    layoutParams = LinearLayout.LayoutParams(0, (56 * d1).toInt(), 1f)
                    setImageDrawable(redondo(0xFF000000.toInt() or color, 32 * d1, null))
                    contentDescription = a.getString(R.string.color_n, k + 1)
                })
            }
        }
        d = AlertDialog.Builder(a).setTitle(R.string.color).setView(fila).setNegativeButton(R.string.cancelar, null).show()
    }

    // ---- lo elegido ----

    private var modo: ActionMode? = null
    private val opciones = object : ActionMode.Callback2() {
        override fun onCreateActionMode(m: ActionMode, menu: Menu): Boolean {
            val (_, n) = pluma?.elegida ?: return false
            if (!n.fija) menu.add(0, R.string.quitar, 0, R.string.quitar).setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS)
            if (n.colorida) menu.add(0, R.string.color, 2, R.string.color).setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS)
            // lo que dice una medida es suyo, y no un comentario
            if (n.clase == Nota.DISTANCIA || n.clase == Nota.AREA) return true
            if (n.clase == Nota.LETRERO && !n.fija) {
                menu.add(0, R.string.cambiar_texto, 1, R.string.cambiar_texto).setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS)
                return true
            }
            val t = if (n.texto.isNotBlank()) R.string.ver_comentario else R.string.comentar
            if (!n.fija || n.texto.isNotBlank()) menu.add(0, R.string.comentar, 1, t).setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS)
            return menu.size() > 0
        }

        override fun onPrepareActionMode(m: ActionMode, menu: Menu) = false

        override fun onActionItemClicked(m: ActionMode, i: MenuItem): Boolean {
            val (p, n) = pluma?.elegida ?: return true
            pluma?.suelta()
            when (i.itemId) {
                R.string.quitar -> quita(p, n)
                R.string.color -> colorea(p, n)
                R.string.cambiar_texto -> letrero(p, n)
                else -> nota(p, n)
            }
            return true
        }

        override fun onDestroyActionMode(m: ActionMode) {
            modo = null
            pluma?.suelta()
        }

        override fun onGetContentRect(m: ActionMode, v: View, r: Rect) {
            val c = pluma?.marco() ?: return
            c.round(r)
            r.bottom += (12 * a.resources.displayMetrics.density).toInt()
            if (!r.intersect(0, 0, vista.width, vista.height)) r.set(0, -2, 1, -1)
        }
    }

    /** La página se mueve, y las opciones con ella. */
    fun seMueve(moviendose: Boolean) {
        if (moviendose) modo?.hide(ActionMode.DEFAULT_HIDE_DURATION.toLong())
        modo?.invalidateContentRect()
    }

    private fun quita(i: Int, n: Nota) = conPermiso { hecho(if (a.doc?.con { Motor.quita(it, i, n.id) } == true) 0 else -1) }

    /** Enseña lo que dice una nota, para cambiarlo o quitarla. */
    private fun nota(i: Int, n: Nota) {
        if (n.fija) {
            AlertDialog.Builder(a).setTitle(n.autor.ifBlank { a.getString(R.string.nota) }).setMessage(n.texto).setPositiveButton(R.string.cerrar, null).show()
            return
        }
        val titulo = if (n.clase == Nota.NOTA) R.string.nota else R.string.comentario
        texto(titulo, n.texto, if (n.clase == Nota.NOTA) ({ quita(i, n) }) else null, n.autor) { t ->
            if (t != n.texto) conPermiso { hecho(cambia { Motor.escribe(it, i, n.id, t.toByteArray()) }) }
        }
    }

    /** Pide un texto largo. */
    private fun texto(titulo: Int, ini: String, quita: (() -> Unit)?, autor: String = "", rapidos: List<String> = emptyList(), si: (String) -> Unit) {
        val c = EditText(a).apply {
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or InputType.TYPE_TEXT_FLAG_MULTI_LINE
            minLines = 3
            maxLines = 10
            gravity = Gravity.TOP or Gravity.START
            setText(ini)
            setSelection(text.length)
        }
        val t = a.getString(titulo) + if (autor.isBlank()) "" else " · $autor"
        var v: AlertDialog? = null
        // lo que más se escribe, con un toque
        val fila = HorizontalScrollView(a).apply {
            isHorizontalScrollBarEnabled = false
            addView(LinearLayout(a).apply {
                for (x in rapidos) addView(Button(a, null, android.R.attr.borderlessButtonStyle).apply {
                    text = x
                    isAllCaps = false
                    setOnClickListener {
                        v?.dismiss()
                        si(x)
                    }
                })
            })
        }
        val d = AlertDialog.Builder(a).setTitle(t).setView(if (rapidos.isEmpty()) caja(c) else caja(c, fila)).setPositiveButton(R.string.aceptar) { _, _ -> si(c.text.toString()) }
            .setNegativeButton(R.string.cancelar, null)
        if (quita != null) d.setNeutralButton(R.string.quitar) { _, _ -> quita() }
        v = d.create()
        conTeclado(v, c)
    }

    private fun caja(vararg v: View) = LinearLayout(a).apply {
        orientation = LinearLayout.VERTICAL
        val aire = resources.getDimensionPixelSize(R.dimen.dialogo)
        setPadding(aire, aire / 3, aire, 0)
        for (x in v) addView(x, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT)
    }

    private fun conTeclado(d: AlertDialog, c: EditText) {
        d.window?.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_VISIBLE)
        d.show()
        c.requestFocus()
    }

    // ---- campos ----

    private fun campo(i: Int, c: Campo) {
        if (c.que == Campo.FIRMA) return if (c.firmado) verFirmas() else conCertificado(c.id)
        conPermiso { rellena(i, c) }
    }

    private fun puesto(c: Campo, t: ByteArray?, si: Int, e: IntArray?) {
        if (a.doc?.con { Motor.rellena(it, c.id, t, si, e) } != true) di(R.string.no_se_rellena)
        vista.cambiada()
    }

    private fun rellena(i: Int, c: Campo) {
        when (c.que) {
            Campo.TEXTO -> escribe(i, c)
            Campo.CASILLA -> puesto(c, null, if (c.puesto) 0 else 1, null)
            Campo.REDONDO -> if (!c.puesto || c.suelto) puesto(c, null, if (c.puesto) 0 else 1, null)
            Campo.LISTA -> {
                val d = AlertDialog.Builder(a).setTitle(c.nombre).setNegativeButton(R.string.cancelar, null)
                val v = c.opciones.toTypedArray()
                if (c.varias) {
                    val si = BooleanArray(v.size) { it in c.elegidas }
                    d.setMultiChoiceItems(v, si) { _, k, x -> si[k] = x }
                    d.setPositiveButton(R.string.aceptar) { _, _ -> puesto(c, null, -1, si.indices.filter { si[it] }.toIntArray()) }
                } else {
                    d.setSingleChoiceItems(v, c.elegidas.minOrNull() ?: -1) { q, k ->
                        q.dismiss()
                        puesto(c, null, -1, intArrayOf(k))
                    }
                }
                if (c.libre) d.setNeutralButton(R.string.otra_cosa) { _, _ -> escribe(i, c) }
                d.show()
            }
        }
    }

    private fun escribe(i: Int, c: Campo) {
        val e = EditText(a).apply {
            inputType = InputType.TYPE_CLASS_TEXT or if (c.clave) InputType.TYPE_TEXT_VARIATION_PASSWORD
            else InputType.TYPE_TEXT_FLAG_CAP_SENTENCES or if (c.varios) InputType.TYPE_TEXT_FLAG_MULTI_LINE else 0
            if (c.varios) {
                minLines = 3
                maxLines = 10
                gravity = Gravity.TOP or Gravity.START
            }
            if (c.tope > 0) filters = arrayOf(InputFilter.LengthFilter(c.tope))
            setText(c.valor)
            setSelection(text.length)
        }
        val acaba = { if (e.text.toString() != c.valor) puesto(c, e.text.toString().toByteArray(), -1, null) }
        val tras = vista.encima(i)?.campos?.filter { it.que == Campo.TEXTO && !it.fijo }?.let { v -> v.getOrNull(v.indexOfFirst { it.id == c.id } + 1) }?.id?.takeIf { it != c.id }
        val sigue = {
            acaba()
            vista.encima(i)?.campos?.firstOrNull { it.id == tras }?.let { escribe(i, it) }
        }
        val d = AlertDialog.Builder(a).setTitle(c.nombre).setView(caja(e)).setPositiveButton(R.string.aceptar) { _, _ -> acaba() }.setNegativeButton(R.string.cancelar, null)
        if (tras != null) d.setNeutralButton(R.string.siguiente) { _, _ -> sigue() }
        val v = d.create()
        if (!c.varios) {
            e.imeOptions = if (tras != null) EditorInfo.IME_ACTION_NEXT else EditorInfo.IME_ACTION_DONE
            e.setOnEditorActionListener { _, _, _ ->
                v.getButton(if (tras != null) AlertDialog.BUTTON_NEUTRAL else AlertDialog.BUTTON_POSITIVE).performClick()
                true
            }
        }
        // que se vea cuál es por detrás
        val (w, h) = vista.ancho(i) to c.caja
        vista.ensena(i, android.graphics.RectF(h[0] / w, h[1] / w, h[2] / w, h[3] / w))
        conTeclado(v, e)
    }

    // ---- guardar ----

    private enum class Pega { NO, OTRO, DISCO, MOTOR }

    private fun pega(n: Int?) = Pega.entries.getOrElse(n ?: 2) { Pega.MOTOR }

    /** Hace algo que tarda, de una en una, y luego sigue con lo que haya dado. */
    private fun <T> aparte(f: () -> T, luego: (T) -> Unit) {
        if (ocupado) return
        ocupado = true
        a.trabaja(true)
        val d = a.doc
        thread {
            val r = f()
            aqui.post {
                ocupado = false
                a.trabaja(false)
                if (!a.isDestroyed && a.doc === d) luego(r)
            }
        }
    }

    fun guarda(luego: (() -> Unit)? = null) {
        val d = a.doc ?: return
        val u = a.uri ?: return
        // en la copia que guarda Folium nadie encontraría los cambios
        if (a.prestado) return guardaCopia(luego, R.string.guardar_prestado)
        aparte({
            try {
                val f = a.contentResolver.openFileDescriptor(u, "rw") ?: throw IOException()
                // en una tubería no se puede añadir nada detrás de lo que hay
                if (f.use(Ficheros::entero)) a.contentResolver.openFileDescriptor(u, "rw")?.use { g -> pega(d.con { Motor.guarda(it, Ficheros.suelto(g)) }) } ?: Pega.DISCO
                else Pega.DISCO
            } catch (e: Exception) {
                // cada aplicación dice a su manera que no deja
                Pega.DISCO
            }
        }) { r ->
            if (r == Pega.NO) {
                aparta()
                // el fichero ya es otro, y lo que se cambie desde ahora es de este
                suyo = borrador(d)
                a.portada(u, d, true)
                di(R.string.guardado)
                alDia()
                luego?.invoke()
            } else {
                val t = intArrayOf(0, R.string.guardar_otro, R.string.guardar_no_deja, R.string.guardar_motor)[r.ordinal]
                AlertDialog.Builder(a).setTitle(R.string.no_se_guarda).setMessage(t).setNegativeButton(R.string.cancelar, null)
                    .setPositiveButton(R.string.guardar_copia) { _, _ -> guardaCopia(luego) }.show()
            }
        }
    }

    /** Lo que se hace con el sitio que se elija para una copia. */
    private var esperando: ((Uri) -> Unit)? = null

    private fun dondeVa(nombre: String, f: (Uri) -> Unit) {
        esperando = f
        val i = Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("application/pdf").putExtra(Intent.EXTRA_TITLE, nombre)
        try {
            @Suppress("DEPRECATION")
            a.startActivityForResult(i, SITIO)
        } catch (e: ActivityNotFoundException) {
            di(R.string.sin_archivos)
        }
    }

    fun vuelto(cual: Int, u: Uri?) {
        val f = esperando
        esperando = null
        if (cual == SITIO && u != null) f?.invoke(u)
    }

    fun guardaCopia(luego: (() -> Unit)? = null, porque: Int? = null) {
        if (a.doc == null) return
        if (porque != null) Toast.makeText(a, porque, Toast.LENGTH_LONG).show()
        dondeVa(a.nombre.removeSuffix(".pdf") + ".pdf") { u ->
            aparte({ escribeEn(u, null) }) { r -> if (bien(r)) sigueCon(u, R.string.guardado, luego) }
        }
    }

    private fun bien(r: Pega): Boolean {
        if (r == Pega.NO) return true
        AlertDialog.Builder(a).setTitle(R.string.no_se_guarda).setMessage(if (r == Pega.OTRO) R.string.es_el_mismo else R.string.copia_mal)
            .setPositiveButton(R.string.cerrar, null).show()
        return false
    }

    private fun mismo(u: Uri) = a.uri?.let { Ficheros.mismo(a, u, it) } == true

    /** Escribe el documento con los cambios, o con esa firma, en un fichero recién hecho. Nunca en el que está abierto: se vaciaría. */
    private fun escribeEn(u: Uri, cola: ByteArray?): Pega {
        if (mismo(u)) return Pega.OTRO
        val r = try {
            Ficheros.vacio(a, u)?.use { f -> pega(a.doc?.con { Motor.copia(it, Ficheros.suelto(f), cola) }) } ?: Pega.DISCO
        } catch (e: Exception) {
            Pega.DISCO
        }
        if (r != Pega.NO) Ficheros.tira(a, u)
        return r
    }

    /** Lo de ahora ya está en otro fichero: se sigue con él por donde se iba. */
    private fun sigueCon(u: Uri, t: Int, luego: (() -> Unit)?) {
        a.doc?.con { Motor.guardado(it) }
        aparta()
        Toast.makeText(a, t, Toast.LENGTH_LONG).show()
        if (luego != null) return luego()
        // si no dejan, se sigue igual
        Ficheros.recuerda(a, u)
        a.sigueCon(u)
    }

    /** Antes de dejar el documento: si hay cambios, pregunta qué hacer con ellos. */
    fun deja(f: () -> Unit) {
        if (!sinGuardar) return f()
        AlertDialog.Builder(a).setTitle(R.string.guardar_cambios).setMessage(a.nombre)
            .setPositiveButton(R.string.guardar) { _, _ -> guarda(f) }.setNeutralButton(R.string.cancelar, null)
            .setNegativeButton(R.string.no_guardar) { _, _ ->
                descartado = true
                aparta()
                f()
            }.show()
    }

    /** El documento con los cambios, para compartirlo o imprimirlo sin haberlo guardado. */
    fun copiaEn(f: File) {
        val fd = ParcelFileDescriptor.open(f, ParcelFileDescriptor.MODE_READ_WRITE or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE)
        if (a.doc?.con { Motor.copia(it, fd.detachFd(), null) } != 0) throw IOException()
    }

    // ---- que no se pierda nada si Android cierra la aplicación ----

    private var suyo: File? = null
    private val borradores get() = File(a.filesDir, "borradores")

    private fun borrador(d: Documento) = d.con { String(Motor.huella(it)) }?.let { File(borradores.apply { mkdirs() }, it) }

    private fun aparta() {
        suyo?.delete()
    }

    /** Lo que no se ha guardado se apunta aparte. */
    fun apunta() {
        val f = suyo ?: return
        if (descartado || !sinGuardar) {
            f.delete()
            return
        }
        try {
            val b = a.doc?.con { Motor.borrador(it) } ?: return
            val t = File(f.path + ".nuevo")
            t.writeBytes(b)
            t.renameTo(f)
        } catch (e: IOException) {
            // sin sitio no hay nada que hacer
        }
    }

    /** Se acaba de abrir un documento: si quedaron cambios a medias, se recuperan. */
    fun abierto(d: Documento) {
        avisado = false
        descartado = false
        suyo = null
        alDia()
        thread {
            val firmado = (d.con { Motor.permiso(it) } ?: -1) >= 0
            val f = borrador(d) ?: return@thread
            borradores.listFiles()?.forEach { if (System.currentTimeMillis() - it.lastModified() > GUARDA) it.delete() }
            val b = try {
                f.readBytes()
            } catch (e: IOException) {
                null
            }
            val si = b != null && d.con { Motor.aplica(it, b) } == true
            aqui.post {
                if (a.doc !== d || a.isDestroyed) return@post
                suyo = f
                if (si) {
                    avisado = true
                    Toast.makeText(a, R.string.recuperado, Toast.LENGTH_LONG).show()
                    vista.cambiada()
                } else if (firmado) Toast.makeText(a, R.string.abierto_firmado, Toast.LENGTH_LONG).show()
            }
        }
    }

    // ---- firmar ----

    fun menuFirmar() {
        if (a.doc == null) return
        val v = arrayListOf(R.string.firma_mano, R.string.firma_certificado, R.string.ver_firmas)
        if (Mano.guardada(a) != null) v.add(R.string.cambiar_mano)
        AlertDialog.Builder(a).setTitle(R.string.firmar).setItems(v.map { a.getString(it) }.toTypedArray()) { _, i ->
            when (v[i]) {
                R.string.firma_mano -> ponMano()
                R.string.firma_certificado -> conCertificado(-1)
                R.string.ver_firmas -> verFirmas()
                R.string.cambiar_mano -> dibujaMano {}
            }
        }.show()
    }

    private fun ponMano() = conPermiso { if (pluma?.util != Util.MANO) usa(Util.MANO) }

    /** Dibuja la firma y la guarda en el teléfono. */
    private fun dibujaMano(luego: () -> Unit) {
        val p = Papel(a)
        val t = TextView(a).apply {
            setText(R.string.mano_texto)
            setPadding(0, 0, 0, resources.getDimensionPixelSize(R.dimen.dialogo) / 2)
        }
        val d = AlertDialog.Builder(a).setTitle(R.string.tu_firma).setView(caja(t, p)).setPositiveButton(R.string.aceptar) { _, _ ->
            if (p.mano?.guarda(a) == true) luego()
        }.setNegativeButton(R.string.cancelar, null).setNeutralButton(R.string.borrar, null).create()
        d.show()
        // borrar no cierra
        d.getButton(AlertDialog.BUTTON_NEUTRAL).setOnClickListener { p.borra() }
        val si = d.getButton(AlertDialog.BUTTON_POSITIVE).apply { isEnabled = false }
        p.alCambiar = { si.isEnabled = it }
    }

    /** Con qué se va a firmar cuando se diga dónde. */
    private class Firmando(val llave: Llave, val motivo: String, val mano: Mano?)

    private var firmando: Firmando? = null

    private fun conCertificado(campo: Int) {
        if (a.doc?.con { Motor.permiso(it) } == 1) {
            AlertDialog.Builder(a).setMessage(R.string.no_deja_firmar).setPositiveButton(R.string.cerrar, null).show()
            return
        }
        try {
            KeyChain.choosePrivateKeyAlias(a, { alias ->
                aqui.post {
                    if (a.isDestroyed) return@post
                    if (alias == null) return@post sinCertificado()
                    aparte({ Llave.de(a, alias) }) { l ->
                        val mal = if (l == null) R.string.certificado_mal else if (!l.vigente) R.string.certificado_caducado else if (!l.firma) R.string.certificado_no_firma else null
                        if (l != null && mal == null) preguntaFirma(l, campo) else AlertDialog.Builder(a).setMessage(mal!!).setPositiveButton(R.string.cerrar, null).show()
                    }
                }
            }, arrayOf("RSA", "EC"), null, null, -1, null)
        } catch (e: ActivityNotFoundException) {
            sinCertificado()
        }
    }

    private fun sinCertificado() {
        AlertDialog.Builder(a).setTitle(R.string.firma_certificado).setMessage(R.string.sin_certificado).setNegativeButton(R.string.cerrar, null)
            .setPositiveButton(R.string.instalar) { _, _ ->
                try {
                    a.startActivity(KeyChain.createInstallIntent())
                } catch (e: ActivityNotFoundException) {
                    di(R.string.no_se_puede)
                }
            }.show()
    }

    private fun preguntaFirma(l: Llave, campo: Int) {
        val m = Mano.guardada(a)
        val quien = TextView(a).apply {
            text = a.getString(R.string.firmas_como, l.quien, l.emisor)
            setPadding(0, 0, 0, resources.getDimensionPixelSize(R.dimen.dialogo) / 2)
        }
        val motivo = EditText(a).apply {
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES
            setHint(R.string.motivo)
        }
        fun casilla(t: Int) = CheckBox(a).apply {
            setText(t)
            isChecked = true
            minHeight = (48 * resources.displayMetrics.density).toInt()
        }
        val seVe = casilla(R.string.que_se_vea)
        val conMano = casilla(R.string.con_mano)
        val v = listOfNotNull(quien, motivo, seVe.takeIf { campo < 0 }, conMano.takeIf { m != null })
        AlertDialog.Builder(a).setTitle(R.string.firma_certificado).setView(ScrollView(a).apply { addView(caja(*v.toTypedArray())) })
            .setNegativeButton(R.string.cancelar, null).setPositiveButton(R.string.firmar) { _, _ ->
                val f = Firmando(l, motivo.text.toString().trim(), m.takeIf { conMano.isChecked })
                if (campo >= 0 || !seVe.isChecked) firma(f, campo, 0, null)
                else {
                    firmando = f
                    pluma?.util = Util.CERTIFICADO
                    alDia()
                    Toast.makeText(a, R.string.toca_certificado, Toast.LENGTH_LONG).show()
                }
            }.show()
    }

    private fun firma(f: Firmando, campo: Int, pagina: Int, caja: FloatArray?) {
        firmando = null
        val n = a.nombre.removeSuffix(".pdf")
        // el segundo que firma no le pone otro «firmado» detrás
        val s = a.getString(R.string.sufijo_firmado)
        dondeVa(if (n.endsWith("($s)")) "${n.dropLast(1)} 2).pdf" else "$n ($s).pdf") { u ->
            aparte({ haz(f, campo, pagina, caja, u) }) { mal ->
                if (mal == null) sigueCon(u, R.string.firmado_bien, null)
                else AlertDialog.Builder(a).setTitle(R.string.no_se_firma).setMessage(mal).setPositiveButton(R.string.cerrar, null).show()
            }
        }
    }

    /** Firma y lo escribe en [u]. Da por qué no se ha podido, o nada si ha ido bien. */
    private fun haz(f: Firmando, campo: Int, pagina: Int, caja: FloatArray?, u: Uri): String? {
        fun porque() = String(Motor.porque(), Charsets.UTF_8).ifBlank { a.getString(R.string.certificado_mal) }
        val d = a.doc ?: return a.getString(R.string.copia_mal)
        if (mismo(u)) return a.getString(R.string.es_el_mismo)
        val t = System.currentTimeMillis() / 1000
        val letrero = a.getString(R.string.letrero, f.llave.quien, Certificados.fecha(t)) + if (f.motivo.isBlank()) "" else "\n" + a.getString(R.string.letrero_motivo, f.motivo)
        val c = f.llave.deLaFirma
        val mal: String
        try {
            val cola = d.con { l ->
                val p = Motor.prepara(
                    l, c.fold(ByteArray(0)) { x, y -> x + y }, IntArray(c.size) { c[it].size }, campo, pagina, caja, letrero.toByteArray(), f.mano?.puntos,
                    f.mano?.largos, f.mano?.forma ?: 1f, Mano.TINTA, Mano.GROSOR, f.motivo.toByteArray(), t, Certificados.huso(t),
                )
                if (p == 0L) return@con null
                val s = try {
                    f.llave.firma(Motor.porFirmar(p))
                } catch (e: Exception) {
                    Motor.noFirma(p)
                    throw e
                }
                Motor.acaba(p, s)
            }
            if (cola != null) return if (escribeEn(u, cola) == Pega.NO) null else a.getString(R.string.copia_mal)
            mal = porque()
        } catch (e: Exception) {
            Ficheros.tira(a, u)
            return a.getString(R.string.certificado_mal)
        }
        Ficheros.tira(a, u)
        return mal
    }

    // ---- mirar las firmas ----

    fun verFirmas() {
        val d = a.doc ?: return
        aparte({
            val v = d.con { Motor.firmas(it) }?.let { Firma.lee(String(it, Charsets.UTF_8)) }.orEmpty()
            v to v.map(Certificados::confianza)
        }) { (v, c) ->
            val t = if (v.isEmpty()) a.getString(R.string.sin_firmas) else v.indices.joinToString("\n\n") { cuenta(v[it], c[it]) } +
                if (v.all { it.soloHora }) "" else "\n\n" + a.getString(R.string.sin_revocar)
            AlertDialog.Builder(a).setTitle(if (v.any { it.mal }) R.string.firmas_mal else R.string.firmas).setMessage(t).setPositiveButton(R.string.cerrar, null).show()
        }
    }

    private fun cuenta(f: Firma, c: Confianza): String {
        val quien = f.quien.ifBlank { a.getString(R.string.sin_nombre) }
        val t = arrayListOf(a.getString(if (f.soloHora) R.string.sello_de else R.string.firmado_por, quien))
        t += a.getString(
            when {
                f.estado == Firma.ALTERADA -> R.string.firma_rota
                f.estado == Firma.NO_SE_SABE -> R.string.firma_rara
                f.despues == Firma.PAGINAS -> R.string.firma_paginas
                f.despues == Firma.ENCIMA -> R.string.firma_encima
                else -> R.string.firma_bien
            },
        )
        if (f.estado != Firma.ALTERADA) {
            val x = a.getString(intArrayOf(R.string.confia, R.string.confia_caducado, R.string.confia_no, R.string.confia_nose)[c.ordinal])
            t += a.getString(R.string.certificado_dice, x, f.emisor.ifBlank { "?" })
        }
        (f.sello ?: f.hora)?.let { t += a.getString(if (f.sello != null) R.string.fecha_sello else R.string.fecha_suya, Certificados.fecha(it)) }
        if (f.motivo.isNotBlank()) t += a.getString(R.string.letrero_motivo, f.motivo.trim())
        if (f.lugar.isNotBlank()) t += a.getString(R.string.letrero_lugar, f.lugar.trim())
        return t.joinToString("\n")
    }

    private companion object {
        const val SITIO = 2
        val FIGURAS = setOf(Util.FLECHA, Util.RECUADRO, Util.NUBE)

        /** Lo que se guardan unos cambios a medias: dos meses. */
        const val GUARDA = 60L * 24 * 3_600_000
    }
}
