package es.folium.lector

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.File
import java.io.FileNotFoundException

/** Presta a otras aplicaciones los ficheros que se comparten desde aquí: están en una carpeta aparte y solo se pueden leer. */
class Prestamos : ContentProvider() {
    override fun onCreate() = true

    private fun fichero(u: Uri): File? {
        val n = u.lastPathSegment ?: return null
        val f = File(carpeta(context!!), n)
        // ni «..» ni nada que se salga de la carpeta
        return f.takeIf { n == it.name && it.parentFile == carpeta(context!!) && it.isFile }
    }

    override fun query(u: Uri, que: Array<String>?, s: String?, a: Array<String>?, o: String?): MatrixCursor? {
        val f = fichero(u) ?: return null
        val c = (que ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)).filter { it == OpenableColumns.DISPLAY_NAME || it == OpenableColumns.SIZE }
        return MatrixCursor(c.toTypedArray(), 1).apply { addRow(c.map { if (it == OpenableColumns.SIZE) f.length() else f.name }) }
    }

    override fun getType(u: Uri) = if (u.lastPathSegment?.endsWith(".png") == true) "image/png" else "application/pdf"

    override fun openFile(u: Uri, modo: String): ParcelFileDescriptor {
        if (modo != "r") throw SecurityException()
        return ParcelFileDescriptor.open(fichero(u) ?: throw FileNotFoundException(), ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun insert(u: Uri, v: ContentValues?): Uri? = null
    override fun delete(u: Uri, s: String?, a: Array<String>?) = 0
    override fun update(u: Uri, v: ContentValues?, s: String?, a: Array<String>?) = 0

    companion object {
        private fun carpeta(c: Context) = File(c.cacheDir, "prestado")

        /** Un fichero nuevo para compartir, que se llama así. De paso se tiran los que llevan ya un rato. */
        fun nuevo(c: Context, nombre: String): File {
            val d = carpeta(c).apply { mkdirs() }
            d.listFiles()?.forEach { if (System.currentTimeMillis() - it.lastModified() > 3_600_000) it.delete() }
            return File(d, nombre.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_").takeLast(120))
        }

        fun uri(f: File): Uri = Uri.Builder().scheme("content").authority("es.folium.lector.prestado").appendPath(f.name).build()
    }
}
