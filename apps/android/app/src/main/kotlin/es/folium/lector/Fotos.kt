package es.folium.lector

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.ImageDecoder
import android.graphics.Matrix
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.nio.ByteBuffer
import kotlin.math.roundToInt

/** Las fotos que se pasan a PDF, en JPEG y de un tamaño razonable para enviarlas. */
object Fotos {
    /** El lado largo: un folio queda a más de 200 puntos por pulgada, que se lee y se imprime bien, y ocupa menos de un mega. */
    private const val LADO = 2600
    private const val CALIDAD = 85

    /** Más de esto no es una foto. */
    private const val TOPE = 200 shl 20

    fun lee(c: Context, u: Uri): Documento? = try {
        val d = c.contentResolver.openInputStream(u)?.use { e ->
            val s = ByteArrayOutputStream()
            val b = ByteArray(1 shl 16)
            while (true) {
                val n = e.read(b)
                if (n < 0) break
                s.write(b, 0, n)
                if (s.size() > TOPE) throw IOException()
            }
            s.toByteArray()
        }
        if (d == null) null else (if (sirve(d)) Documento.deFoto(d) else null) ?: convierte(d)?.let(Documento::deFoto)
    } catch (e: Exception) {
        // cada aplicación falla a su manera
        null
    } catch (e: OutOfMemoryError) {
        null
    }

    private fun medidas(d: ByteArray) = BitmapFactory.Options().apply {
        inJustDecodeBounds = true
        BitmapFactory.decodeByteArray(d, 0, d.size, this)
    }

    /** Un JPEG que no es enorme va tal cual: volver a comprimirlo solo lo empeora. */
    private fun sirve(d: ByteArray): Boolean {
        if (d.size < 2 || d[0] != 0xFF.toByte() || d[1] != 0xD8.toByte()) return false
        return medidas(d).run { maxOf(outWidth, outHeight) in 1..LADO * 5 / 4 }
    }

    private fun convierte(d: ByteArray): ByteArray? {
        val b = (if (Build.VERSION.SDK_INT >= 28) derecha(d) else aMano(d)) ?: return null
        // un JPEG no tiene transparencias
        val sale = if (!b.hasAlpha()) b else Bitmap.createBitmap(b.width, b.height, Bitmap.Config.ARGB_8888).also {
            it.eraseColor(0xFFFFFFFF.toInt())
            Canvas(it).drawBitmap(b, 0f, 0f, null)
        }
        return ByteArrayOutputStream().also { sale.compress(Bitmap.CompressFormat.JPEG, CALIDAD, it) }.toByteArray()
    }

    @android.annotation.TargetApi(28)
    private fun derecha(d: ByteArray): Bitmap = ImageDecoder.decodeBitmap(ImageDecoder.createSource(ByteBuffer.wrap(d))) { x, i, _ ->
        x.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        val k = LADO.toFloat() / maxOf(i.size.width, i.size.height)
        if (k < 1) x.setTargetSize((i.size.width * k).roundToInt().coerceAtLeast(1), (i.size.height * k).roundToInt().coerceAtLeast(1))
    }

    /** Antes de Android 9 había que girarla y encogerla a mano. */
    private fun aMano(d: ByteArray): Bitmap? {
        val m = medidas(d)
        val lado = maxOf(m.outWidth, m.outHeight)
        if (lado <= 0) return null
        val b = BitmapFactory.decodeByteArray(d, 0, d.size, BitmapFactory.Options().apply {
            inSampleSize = 1
            while (lado / (inSampleSize * 2) >= LADO) inSampleSize *= 2
        }) ?: return null
        val k = minOf(1f, LADO.toFloat() / maxOf(b.width, b.height))
        val g = Matrix().apply {
            postScale(k, k)
            when (ExifInterface(ByteArrayInputStream(d)).getAttributeInt(ExifInterface.TAG_ORIENTATION, 1)) {
                2 -> postScale(-1f, 1f)
                3 -> postRotate(180f)
                4 -> postScale(1f, -1f)
                5 -> { postRotate(90f); postScale(-1f, 1f) }
                6 -> postRotate(90f)
                7 -> { postRotate(270f); postScale(-1f, 1f) }
                8 -> postRotate(270f)
            }
        }
        return Bitmap.createBitmap(b, 0, 0, b.width, b.height, g, true)
    }
}
