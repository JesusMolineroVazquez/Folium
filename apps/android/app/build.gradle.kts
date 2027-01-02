import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// la firma no va en el repositorio: se dice con propiedades de Gradle o variables de entorno
fun secreto(n: String): String? = (findProperty(n) as String?) ?: System.getenv(n)

android {
    namespace = "es.folium.lector"
    compileSdk = 36
    ndkVersion = "28.0.13004108"

    defaultConfig {
        applicationId = "es.folium.lector"
        minSdk = 26
        targetSdk = 36
        versionCode = 12
        versionName = "0.5.1"
        ndk { abiFilters += arquitecturas.keys }
        // con -Pmide, la aplicación enseña lo que tarda
        buildConfigField("boolean", "MIDE", (findProperty("mide") != null).toString())
    }
    signingConfigs {
        secreto("FOLIUM_LLAVERO")?.let { f ->
            create("propia") {
                storeFile = file(f)
                storePassword = secreto("FOLIUM_CLAVE")
                keyAlias = "folium"
                keyPassword = secreto("FOLIUM_CLAVE")
            }
        }
    }
    buildFeatures { buildConfig = true }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard.pro")
            signingConfig = signingConfigs.findByName("propia") ?: signingConfigs.getByName("debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    sourceSets["main"].jniLibs.srcDir(layout.buildDirectory.dir("motor"))
    sourceSets["main"].assets.srcDir(layout.buildDirectory.dir("avisos"))
    dependenciesInfo { includeInApk = false }
}

kotlin { compilerOptions { jvmTarget.set(JvmTarget.JVM_17) } }

dependencies { testImplementation("junit:junit:4.13.2") }

/** De cómo llama Android a cada procesador, a cómo lo llama Rust y al compilador del NDK. */
val arquitecturas get() = mapOf(
    "arm64-v8a" to ("aarch64-linux-android" to "aarch64-linux-android26-clang"),
    "armeabi-v7a" to ("armv7-linux-androideabi" to "armv7a-linux-androideabi26-clang"),
    "x86_64" to ("x86_64-linux-android" to "x86_64-linux-android26-clang"),
)

val motor = tasks.register("motor") { description = "Compila el motor para todos los procesadores." }
for ((abi, r) in arquitecturas) {
    val (rust, clang) = r
    val hacer = tasks.register<Exec>("motor-$abi") {
        val raiz = rootDir.resolve("../..")
        inputs.files(fileTree(raiz.resolve("crates")), fileTree(rootDir.resolve("motor")), raiz.resolve("Cargo.toml"))
        val sale = layout.buildDirectory.file("motor/$abi/libfolium.so").get().asFile
        outputs.file(sale)
        workingDir = raiz
        val so = System.getProperty("os.name").lowercase()
        val donde = when {
            "win" in so -> "windows-x86_64"
            "mac" in so -> "darwin-x86_64"
            else -> "linux-x86_64"
        }
        val bin = android.ndkDirectory.resolve("toolchains/llvm/prebuilt/$donde/bin")
        environment("CARGO_TARGET_${rust.uppercase().replace('-', '_')}_LINKER", bin.resolve(clang + if ("win" in so) ".cmd" else ""))
        commandLine("cargo", "build", "--release", "-p", "folium-android", "--target", rust)
        doLast {
            sale.parentFile.mkdirs()
            raiz.resolve("target/$rust/release/libfolium.so").copyTo(sale, overwrite = true)
        }
    }
    motor.configure { dependsOn(hacer) }
}

/** Las licencias de lo que Folium lleva dentro, que se leen en «Acerca de». */
val avisos = tasks.register<Copy>("avisos") {
    from(rootDir.resolve("../../NOTICE"))
    into(layout.buildDirectory.dir("avisos"))
}
tasks.named("preBuild") { dependsOn(motor, avisos) }
