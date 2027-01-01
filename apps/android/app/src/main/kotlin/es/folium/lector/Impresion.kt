package es.folium.lector

import android.graphics.Bitmap
import android.graphics.pdf.PdfRenderer
import android.os.Bundle
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.print.PageRange
import android.print.PrintAttributes
import android.print.PrintDocumentAdapter
import android.print.PrintDocumentInfo
import java.io.ByteArrayOutputStream
import java.io.FileInputStream
import java.io.FileOutputStream
import java.io.IOException
import java.io.OutputStream
import kotlin.concurrent.thread
import kotlin.math.roundToInt

/**
 * Le da el documento a Android para que lo imprima. Si Android sabe leerlo se le da tal cual, que es como mejor sale; si no, o si tiene
 * contraseña, las páginas ya dibujadas.
 */
class Impresion(
    private val nombre: String, private val doc: Documento, private val conClave: Boolean, private val error: String,
    private val fichero: () -> ParcelFileDescriptor,
) : PrintDocumentAdapter() {
    /** Android lo entiende; nada si aún no se ha mirado. */
    private var tal: Boolean? = null

    override fun onLayout(antes: PrintAttributes?, a: PrintAttributes, c: CancellationSignal, r: LayoutResultCallback, x: Bundle?) {
        if (c.isCanceled) return r.onLayoutCancelled()
        val i = PrintDocumentInfo.Builder(nombre).setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).setPageCount(doc.paginas).build()
        r.onLayoutFinished(i, antes != a)
    }

    private fun loEntiende() = tal ?: try {
        !conClave && PdfRenderer(fichero()).use { it.pageCount == doc.paginas }
    } catch (e: Exception) {
        // cada uno falla a su manera: con que falle basta
        false
    }.also { tal = it }

    override fun onWrite(v: Array<PageRange>, a: ParcelFileDescriptor, c: CancellationSignal, r: WriteResultCallback) {
        thread {
            val senal = Motor.senal()
            c.setOnCancelListener { Motor.pon(senal, true) }
            try {
                FileOutputStream(a.fileDescriptor).use { sale ->
                    if (loEntiende()) {
                        fichero().use { f -> FileInputStream(f.fileDescriptor).use { copia(it, sale, c) } }
                    } else {
                        dibuja(v, sale, senal, c)
                    }
                }
                if (c.isCanceled) r.onWriteCancelled()
                else r.onWriteFinished(if (tal == true) arrayOf(PageRange.ALL_PAGES) else v)
            } catch (e: Exception) {
                if (c.isCanceled) r.onWriteCancelled() else r.onWriteFailed(error)
            } catch (e: OutOfMemoryError) {
                r.onWriteFailed(error)
            } finally {
                c.setOnCancelListener(null)
                Motor.suelta(senal)
            }
        }
    }

    private fun copia(e: FileInputStream, s: OutputStream, c: CancellationSignal) {
        // puede que ya se haya leído por donde iba
        e.channel.position(0)
        val b = ByteArray(1 shl 16)
        while (!c.isCanceled) {
            val n = e.read(b)
            if (n < 0) break
            s.write(b, 0, n)
        }
    }

    private fun dibuja(v: Array<PageRange>, s: OutputStream, senal: Long, c: CancellationSignal) {
        val pdf = PdfDeFotos(s.buffered(1 shl 16))
        for (i in v.flatMap { maxOf(it.start, 0)..minOf(it.end, doc.paginas - 1) }.distinct()) {
            if (c.isCanceled) return
            val (b, m) = doc.con { foto(it, senal, i, 0) } ?: throw IOException()
            if (b == null) return
            val j = ByteArrayOutputStream()
            b.compress(Bitmap.CompressFormat.JPEG, 88, j)
            pdf.pagina(m[0], m[1], j.toByteArray(), b.width, b.height)
            b.recycle()
        }
        pdf.acaba()
    }

    companion object {
        /** Los puntos por pulgada de una página hecha imagen, y lo que puede medir su lado mayor en píxeles. */
        private const val PPP = 200f
        private const val LADO = 3200f

        /** Una página dibujada entera, y lo que mide en puntos. Sin dibujo si se ha dejado a medias. */
        fun foto(libro: Long, senal: Long, pagina: Int, giro: Int): Pair<Bitmap?, FloatArray> {
            val (pw, ph) = Motor.medida(libro, pagina)
            val m = Mira(giro)
            val (w, h) = m.ancho(pw, ph).toFloat() to m.alto(pw, ph).toFloat()
            val k = minOf(PPP / 72, LADO / maxOf(w, h, 1f))
            val (bw, bh) = (w * k).roundToInt().coerceAtLeast(1) to (h * k).roundToInt().coerceAtLeast(1)
            val b = Bitmap.createBitmap(bw, bh, Bitmap.Config.ARGB_8888)
            b.setHasAlpha(false)
            val bien = Motor.dibuja(libro, senal, senal, b, pagina, bw.toDouble(), bh.toDouble(), 0, 0, bw, bh, false, giro, 0, 0, 0, 0)
            return (if (bien) b else null) to floatArrayOf(w, h)
        }
    }
}

/** Escribe un PDF en que cada página es una imagen JPEG, sin guardar nada en memoria. */
class PdfDeFotos(private val s: OutputStream) {
    private var va = 0L

    /** Dónde empieza cada objeto. El 1 es el documento y el 2, la lista de páginas: van al final. */
    private val sitios = arrayListOf(0L, 0L)
    private val paginas = ArrayList<Int>()

    init {
        escribe("%PDF-1.4\n")
    }

    private fun escribe(t: String) = escribe(t.toByteArray(Charsets.ISO_8859_1))
    private fun escribe(b: ByteArray) {
        s.write(b)
        va += b.size
    }

    private fun objeto(n: Int, t: String, datos: ByteArray? = null) {
        sitios[n - 1] = va
        escribe("$n 0 obj\n$t\n")
        if (datos != null) {
            escribe("stream\n")
            escribe(datos)
            escribe("\nendstream\n")
        }
        escribe("endobj\n")
    }

    private fun nuevo(): Int {
        sitios.add(0)
        return sitios.size
    }

    /** Una página de [w]×[h] puntos con una imagen de [pw]×[ph] píxeles. */
    fun pagina(w: Float, h: Float, jpeg: ByteArray, pw: Int, ph: Int) {
        val (foto, dice, hoja) = Triple(nuevo(), nuevo(), nuevo())
        objeto(foto, "<</Type/XObject/Subtype/Image/Width $pw/Height $ph/ColorSpace/DeviceRGB/BitsPerComponent 8/Filter/DCTDecode/Length ${jpeg.size}>>", jpeg)
        val t = "$w 0 0 $h 0 0 cm /F Do".toByteArray()
        objeto(dice, "<</Length ${t.size}>>", t)
        objeto(hoja, "<</Type/Page/Parent 2 0 R/MediaBox[0 0 $w $h]/Resources<</XObject<</F $foto 0 R>>>>/Contents $dice 0 R>>")
        paginas.add(hoja)
    }

    fun acaba() {
        objeto(2, "<</Type/Pages/Count ${paginas.size}/Kids[${paginas.joinToString(" ") { "$it 0 R" }}]>>")
        objeto(1, "<</Type/Catalog/Pages 2 0 R>>")
        val x = va
        escribe("xref\n0 ${sitios.size + 1}\n0000000000 65535 f \n")
        for (p in sitios) escribe(p.toString().padStart(10, '0') + " 00000 n \n")
        escribe("trailer\n<</Size ${sitios.size + 1}/Root 1 0 R>>\nstartxref\n$x\n%%EOF\n")
        s.flush()
    }
}
