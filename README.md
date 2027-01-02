# Folium

Lector de PDF para Windows y Android con motor propio, escrito en Rust y sin dependencias. También subraya, dibuja, escribe encima de
cualquier página, pone notas, rellena formularios, mide planos, enciende y apaga sus capas, firma con certificado y comprueba firmas, sin
tocar lo que el documento ya traía. Y hace PDFs nuevos con páginas de otros o con fotos.

- **`crates/folium-core`**: el motor. Lee el documento y dibuja cualquier trozo de una página a cualquier tamaño.
- **`crates/folium-visor`**: lo común a los lectores: dónde cae cada página, las teselas que se dibujan en segundo plano,
  lo seleccionado y la búsqueda.
- **`crates/folium-cli`**: el motor desde la línea de órdenes, para las pruebas.
- **`apps/windows`**: la aplicación de Windows, un solo `Folium.exe` que, si se quiere, se instala solo.
- **`apps/android`**: la aplicación de Android, en Kotlin. El motor escribe directamente en los bitmaps, fuera del hilo de la interfaz.

Qué hace cada pieza y dónde encaja lo que falta: [ESTRUCTURA.md](ESTRUCTURA.md).

## Compilar

Motor y línea de órdenes, en cualquier sistema con Rust:

    cargo build --release
    target/release/folium documento.pdf 1200 salida 1 2 3     # páginas 1 a 3, con el lado mayor de 1200 píxeles
    target/release/folium texto documento.pdf 1 2 3           # lo que hay escrito en ellas
    target/release/folium indice documento.pdf                # su índice
    target/release/folium enlaces documento.pdf 1 2 3         # a dónde llevan sus enlaces

Con `FOLIUM_NOCHE=1` dibuja las páginas con el papel oscuro y las fotos como son.

Windows (desde Linux hace falta `mingw-w64`; el icono necesita `windres` o `rc.exe`):

    cargo build --release -p folium-windows --target x86_64-pc-windows-gnu

Android (SDK 36, NDK 28 y Gradle 8.14; los tres destinos de Rust se añaden con `rustup target add aarch64-linux-android
armv7-linux-androideabi x86_64-linux-android`):

    cd apps/android && gradle :app:assembleRelease

Se firma con la clave que digan `FOLIUM_LLAVERO` (el fichero) y `FOLIUM_CLAVE` (la contraseña); sin ellas, con la de pruebas.

## Medir

`herramientas/mide.py` pasa las pruebas de [PDF Arena](https://github.com/devruso-php-caca/pdf-arena) con sus mismos criterios.
`herramientas/compara.py` compara byte a byte lo que dibujan dos compilaciones.
Los números de ahora y lo que falta están en [ESTADO.md](ESTADO.md).

## Licencias

Folium es libre, con licencia [MIT](LICENSE). Lo que lleva dentro de otros proyectos (fuentes, CMaps y tablas) tiene las suyas,
que están en [NOTICE](NOTICE).
