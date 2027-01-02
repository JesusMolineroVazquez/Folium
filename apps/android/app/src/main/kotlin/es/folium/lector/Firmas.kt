package es.folium.lector

import android.content.Context
import android.security.KeyChain
import java.io.ByteArrayInputStream
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature
import java.security.cert.CertPathBuilder
import java.security.cert.CertPathBuilderException
import java.security.cert.CertStore
import java.security.cert.CertificateException
import java.security.cert.CertificateFactory
import java.security.cert.CollectionCertStoreParameters
import java.security.cert.PKIXBuilderParameters
import java.security.cert.X509CertSelector
import java.security.cert.X509Certificate
import java.util.Calendar
import java.util.Date
import java.util.TimeZone

/** Una firma que trae un documento, ya comprobada por el motor. Las horas, en segundos desde 1970. */
class Firma(
    val estado: Int, val despues: Int, val soloHora: Boolean, val hora: Long?, val sello: Long?, val quien: String, val emisor: String, val motivo: String,
    val lugar: String, val cadena: List<ByteArray>,
) {
    val mal get() = estado == ALTERADA || despues == PAGINAS

    companion object {
        const val INTACTA = 0
        const val ALTERADA = 1
        const val NO_SE_SABE = 2

        /** Lo que se ha hecho después de firmar: nada, poner cosas encima o cambiar lo que dicen las páginas. */
        const val NADA = 0
        const val ENCIMA = 1
        const val PAGINAS = 2

        fun lee(t: String) = t.lineSequence().mapNotNull { l ->
            val v = l.split('\t')
            if (v.size < 9) return@mapNotNull null
            fun c(i: Int) = Encima.entero(v[i])
            val cadena = v.drop(9).map { h -> ByteArray(h.length / 2) { h.substring(2 * it, 2 * it + 2).toInt(16).toByte() } }
            Firma(v[0].toIntOrNull() ?: NO_SE_SABE, v[1].toIntOrNull() ?: NADA, v[2] == "1", v[3].toLongOrNull(), v[4].toLongOrNull(), c(5), c(6), c(7), c(8), cadena)
        }.toList()
    }
}

/** Lo que dice Android del certificado de quien firmó. */
enum class Confianza { SI, CADUCADO, DESCONOCIDO, NO_SE_SABE }

object Certificados {
    private fun lee(der: ByteArray) =
        CertificateFactory.getInstance("X.509").generateCertificate(ByteArrayInputStream(der)) as X509Certificate

    /**
     * ¿Se fía Android de quien firmó? Se mira que valiera cuando se firmó y que lo dé una autoridad conocida. No se sale a la red, así que
     * no se sabe si se anuló.
     */
    fun confianza(f: Firma): Confianza {
        try {
            val v = f.cadena.map(::lee)
            val suyo = v.firstOrNull() ?: return Confianza.NO_SE_SABE
            val cuando = (f.sello ?: f.hora)?.let { Date(it * 1000) } ?: Date()
            try {
                suyo.checkValidity(cuando)
            } catch (e: CertificateException) {
                return Confianza.CADUCADO
            }
            val autoridades = KeyStore.getInstance("AndroidCAStore").apply { load(null) }
            val p = PKIXBuilderParameters(autoridades, X509CertSelector().apply { certificate = suyo }).apply {
                isRevocationEnabled = false
                date = cuando
                addCertStore(CertStore.getInstance("Collection", CollectionCertStoreParameters(v)))
            }
            CertPathBuilder.getInstance("PKIX").build(p)
            return Confianza.SI
        } catch (e: CertPathBuilderException) {
            return Confianza.DESCONOCIDO
        } catch (e: GeneralSecurityException) {
            return Confianza.NO_SE_SABE
        } catch (e: RuntimeException) {
            // un certificado raro no tiene que cerrar la aplicación
            return Confianza.NO_SE_SABE
        }
    }

    /** Un momento, en la hora de aquí y diciendo cuál es. */
    fun fecha(s: Long): String {
        val c = Calendar.getInstance().apply { timeInMillis = s * 1000 }
        val h = huso(s)
        return "%02d/%02d/%d %02d:%02d:%02d %s%02d:%02d".format(
            c[Calendar.DAY_OF_MONTH], c[Calendar.MONTH] + 1, c[Calendar.YEAR], c[Calendar.HOUR_OF_DAY], c[Calendar.MINUTE], c[Calendar.SECOND],
            if (h < 0) "-" else "+", kotlin.math.abs(h) / 60, kotlin.math.abs(h) % 60,
        )
    }

    /** Los minutos que va por delante la hora de aquí. */
    fun huso(s: Long) = TimeZone.getDefault().getOffset(s * 1000) / 60_000
}

/** Un certificado del teléfono y su clave. La clave no sale de donde la guarda Android: solo se le pide que firme. */
class Llave(val clave: PrivateKey, val cadena: List<X509Certificate>) {
    val quien: String
    val emisor: String

    init {
        val v = String(Motor.titular(cadena[0].encoded), Charsets.UTF_8).split('\t').map(Encima::entero)
        quien = v[0]
        emisor = v.getOrElse(1) { "" }
    }

    /** Hoy vale, y para firmar. */
    val vigente get() = try {
        cadena[0].checkValidity()
        true
    } catch (e: CertificateException) {
        false
    }
    val firma get() = cadena[0].keyUsage?.let { it[0] || it[1] } ?: true

    /** Los certificados que van en la firma: el de la autoridad ya lo tiene quien se fía de ella. */
    val deLaFirma get() = cadena.filterIndexed { i, c -> i == 0 || c.subjectX500Principal != c.issuerX500Principal }.map { it.encoded }

    fun firma(que: ByteArray): ByteArray =
        Signature.getInstance(if (clave.algorithm == "RSA") "SHA256withRSA" else "SHA256withECDSA").run {
            initSign(clave)
            update(que)
            sign()
        }

    companion object {
        /** Tarda, y no se puede llamar desde la interfaz. Nada si Android no lo da. */
        fun de(c: Context, alias: String): Llave? = try {
            val cadena = KeyChain.getCertificateChain(c, alias)
            val clave = KeyChain.getPrivateKey(c, alias)
            if (cadena.isNullOrEmpty() || clave == null) null else Llave(clave, cadena.toList())
        } catch (e: Exception) {
            null
        }
    }
}
