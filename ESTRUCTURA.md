# Cómo está hecho Folium

Tres capas, y cada una solo conoce a la de debajo:

1. **Las aplicaciones** (`apps/windows`, `apps/android`): ventanas, menús, gestos.
2. **El visor** (`crates/folium-visor`): qué páginas se ven, las teselas que se dibujan en segundo plano, la selección y la búsqueda.
3. **El motor** (`crates/folium-core`): leer el PDF y convertirlo en píxeles o en letras. La línea de órdenes
   (`crates/folium-cli`) lo usa directamente.

El motor no sabe que existen ventanas, y el visor no sabe de qué sistema es la suya. Lo que se arregla abajo mejora a la vez
Windows, Android y la línea de órdenes.

## De un PDF a píxeles

1. `doc` abre el fichero, busca los objetos y, si está roto, lo repara.
2. `interp` recorre el contenido de una página y lo apunta en una `Lista`: qué figuras, letras e imágenes hay, sin tamaño.
3. `render` pinta esa lista al tamaño que se pida, o solo un trozo, por baldosas y en varios hilos.

Ampliar repite solo el paso 3. El texto para copiar y buscar sale del paso 2, pero en vez de dibujar las letras las ordena
`texto`.

## El motor: `crates/folium-core`

Lo que usan las aplicaciones es `doc::Doc`, `hoja::Hoja`, `indice`, `texto`, `freno` y `data`. Lo demás es privado y se puede cambiar sin
tocarlas.

| Dónde | Qué hace |
|---|---|
| `data`, `obj`, `doc/`, `crypt/` | El fichero: bytes, objetos, tabla de referencias (`xref`), reparación (`reparar`), páginas, contraseñas |
| `filters/` | Descomprimir: Flate, JPEG (`dct`), JPEG 2000 (`jpx`), JBIG2, CCITT |
| `interp/` | El contenido de la página: `estado`, `letras`, `objetos` (imágenes, formularios y anotaciones), `recursos`, `salida` |
| `cinta` | Lo mismo para contenidos enormes, repartido en varios hilos |
| `capas` | Las capas que el documento puede tener apagadas |
| `font/` | Las fuentes: TrueType, CFF, Type 1, CMaps, qué se usa cuando el documento no trae la suya y los programas de las que sin ellos salen descolocadas |
| `color`, `function`, `ps`, `vm`, `shading` | Espacios de color, funciones y degradados |
| `image/` | De los datos de una imagen a sus píxeles |
| `lista` | La página ya interpretada |
| `indice` | El índice del documento y los enlaces de cada página |
| `noche` | Oscurecer la página ya dibujada, menos las fotos |
| `path/`, `raster` | De curvas y líneas a la cobertura de cada píxel |
| `render/` | Pintar: `tinta` (figuras), `glifos` (letras), `imagen`, `mosaico` (y degradados), `recorte`, `cadena` (muchos recortes seguidos), `mezcla` (transparencias), `fino` (grupos muy anidados), `repetido` (lo que no se dibuja dos veces) |
| `freno`, `pool`, `cache` | Cuánta memoria y cuántos hilos se pueden gastar, los hilos, y lo que se guarda |
| `procesador` | Compilar dos veces una función para aprovechar las instrucciones que tenga cada procesador |

## El visor: `crates/folium-visor`

| Dónde | Qué hace |
|---|---|
| `libro` | Un documento abierto, para usarlo desde varios hilos |
| `plano` | Dónde cae cada página, también de dos en dos |
| `mira` | Cómo se ve una página, girada y recortada: pasa de sus puntos a los de la pantalla y al revés |
| `margenes` | Qué hay que recortar de cada página |
| `taller` | Dibuja las teselas y las miniaturas en segundo plano y las guarda |
| `lector`, `busca` | Lee el texto y los enlaces de lo que se ve, y busca en todo el documento |
| `vista/` | Lo que se ve en la ventana: tamaño, posición y forma de ver (`mod`), seleccionar y buscar (`letras`), índice, enlaces y volver atrás (`saltos`), componer la imagen (`pinta`) |

## Las aplicaciones

- **Windows**: `ventana` atiende a Windows, `ordenes` tiene los menús y las teclas, y `app` lo que hay abierto y lo que se hace con
  ello. Aparte, el panel (`panel` es el índice y `lateral`, las miniaturas y los marcadores), lo que se guarda de cada documento
  (`apuntes`), imprimir (`imprime`), lo que se ve sin documento (`inicio`), la barra de buscar, los diálogos, los recientes, el
  portapapeles y la imagen de la ventana (`lienzo`). `api` son las funciones de Windows.
- **Android**: la interfaz está en Kotlin y habla con el motor por `motor/` (en Rust) y `Motor.kt`. `Plano.kt`, `Teselas.kt` y
  `VistaPdf.kt` hacen en el teléfono lo que `plano`, `taller` y `vista` en Windows, porque allí las teselas son bitmaps de la tarjeta
  gráfica y el dedo no puede esperar. Lo que dependa de dónde cae cada página hay que escribirlo en los dos sitios. `Destinos.kt`
  entiende el índice y los enlaces que da el motor, `PanelIndice.kt` enseña el índice, y los saltos y el volver están en `Lector.kt`.
  `Mira.kt` es `mira`; los márgenes los mira el motor. `Panel.kt` tiene las miniaturas y los marcadores, `Apuntes.kt` los guarda,
  `Impresion.kt` imprime y `Prestamos.kt` deja a otras aplicaciones los ficheros que se comparten.

## Dónde va lo que falta

| Idea | Dónde |
|---|---|
| Pestañas en Windows | `app`: una `Vista` por pestaña. Cada una lleva ya su documento y sus teselas |
| Modo lectura, leer en voz alta, tablas | Encima de `texto`, que ya da letras, líneas y sitio |
| Buscar en muchos PDFs | `busca`, con varios `Libro` |
| Subrayar, notas, formularios | Primero, guardar. Un módulo nuevo, `escribe`, que añada los objetos cambiados al final del fichero sin tocar lo de antes. `Doc` conserva los bytes originales y la generación de cada objeto, que es lo que necesita |
| Unir, separar, reordenar, firmar | Encima de `escribe` |
| OCR, sincronizar | Aparte del motor, que no tiene dependencias ni usa la red |

El orden que menos trabajo repite: pestañas, y después `escribe` con todo lo que
cuelga de él.

## Cómo se cambia sin empeorar

- `cargo test --release`.
- Si no debe cambiar el dibujo: `herramientas/compara.py ANTES DESPUES carpeta`, que compara byte a byte dos compilaciones.
- Si debe cambiar: `herramientas/mide.py`, las pruebas de PDF Arena con sus criterios.
- El motor no lleva dependencias ni reconoce ficheros concretos: lo que se arregla para uno tiene que valer para todos.
