package es.folium.lector

import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.system.ErrnoException
import android.system.Os
import android.system.OsConstants
import java.io.File
import java.io.FileOutputStream
import java.io.IOException

/** Los ficheros que dan otras aplicaciones, que cada una lo hace a su manera. Todo esto puede tardar. */
object Ficheros {
    fun nombre(c: Context, u: Uri): String? = try {
        if (u.scheme == "file") u.lastPathSegment
        else c.contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
    } catch (e: RuntimeException) {
        // sin nombre también se puede leer
        null
    }

    fun entero(f: ParcelFileDescriptor) = try {
        OsConstants.S_ISREG(Os.fstat(f.fileDescriptor).st_mode)
    } catch (e: ErrnoException) {
        false
    }

    /**
     * El número con el que escribe el motor, que se queda con él. Es otro, y [f] se cierra después: quien presta el fichero mira lo que
     * hay, o lo sube, en cuanto se cierra el suyo, y si se le quitara antes lo vería vacío.
     */
    fun suelto(f: ParcelFileDescriptor) = f.dup().detachFd()

    /** Lo abre para leer. Si lo que dan no es un fichero sino una tubería, se copia. */
    fun abre(c: Context, u: Uri): ParcelFileDescriptor {
        val f = c.contentResolver.openFileDescriptor(u, "r") ?: throw IOException()
        if (entero(f)) return f
        val t = File.createTempFile("abierto", ".pdf", c.cacheDir)
        try {
            ParcelFileDescriptor.AutoCloseInputStream(f).use { e -> FileOutputStream(t).use { e.copyTo(it) } }
            return ParcelFileDescriptor.open(t, ParcelFileDescriptor.MODE_READ_ONLY)
        } finally {
            // abierto sigue valiendo aunque ya no tenga nombre
            t.delete()
        }
    }

    /** ¿Son el mismo fichero, aunque lleguen con otra dirección? */
    fun mismo(c: Context, a: Uri, b: Uri): Boolean {
        if (a == b) return true
        fun cual(x: Uri) = c.contentResolver.openFileDescriptor(x, "r")?.use { f -> Os.fstat(f.fileDescriptor).let { it.st_dev to it.st_ino } }
        return try {
            cual(a) == cual(b)
        } catch (e: Exception) {
            false
        }
    }

    /** Uno recién hecho, para escribirlo entero. */
    fun vacio(c: Context, u: Uri): ParcelFileDescriptor? = try {
        c.contentResolver.openFileDescriptor(u, "rwt")
    } catch (e: Exception) {
        c.contentResolver.openFileDescriptor(u, "wt")
    }

    /** Que no quede un fichero a medias que parezca bueno. */
    fun tira(c: Context, u: Uri) {
        try {
            DocumentsContract.deleteDocument(c.contentResolver, u)
        } catch (_: Exception) {
            // pues se queda
        }
    }

    /** Que se pueda volver a abrir otro día, y escribir si dejan. Falso si no. */
    fun recuerda(c: Context, u: Uri): Boolean {
        val leer = android.content.Intent.FLAG_GRANT_READ_URI_PERMISSION
        for (m in intArrayOf(leer or android.content.Intent.FLAG_GRANT_WRITE_URI_PERMISSION, leer)) {
            try {
                c.contentResolver.takePersistableUriPermission(u, m)
                return true
            } catch (_: SecurityException) {
                // con menos, o sin nada
            }
        }
        return false
    }
}
