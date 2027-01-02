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

Lo que usan las aplicaciones es `doc::Doc`, `hoja::Hoja`, `indice`, `texto`, `anota`, `capas`, `formulario`, `firma`, `escribe`, `monta`, `freno` y `data`. Lo demás es privado y se puede cambiar sin
tocarlas.

| Dónde | Qué hace |
|---|---|
| `data`, `obj`, `doc/`, `crypt/` | El fichero: bytes, objetos, tabla de referencias (`xref`), reparación (`reparar`), páginas, contraseñas |
| `filters/` | Descomprimir: Flate, JPEG (`dct`), JPEG 2000 (`jpx`), JBIG2, CCITT |
| `interp/` | El contenido de la página: `estado`, `letras`, `objetos` (imágenes, formularios y anotaciones), `recursos`, `salida` |
| `cinta` | Lo mismo para contenidos enormes, repartido en varios hilos |
| `capas` | Las capas del documento: cuáles hay, cuáles trae apagadas y cuáles ha cambiado quien lo lee |
| `font/` | Las fuentes: TrueType, CFF, Type 1, CMaps, qué se usa cuando el documento no trae la suya y los programas de las que sin ellos salen descolocadas |
| `color`, `function`, `ps`, `vm`, `shading` | Espacios de color, funciones y degradados |
| `image/` | De los datos de una imagen a sus píxeles |
| `lista` | La página ya interpretada |
| `indice` | El índice del documento y los enlaces de cada página |
| `escribe/` | Cambiar el documento: los objetos nuevos tapan a los de antes (`mod`, con deshacer), y se guardan detrás del fichero (`cola`) |
| `anota/` | Subrayados, notas, dibujos y firmas a mano (`mod`), texto (`letrero`), flechas, recuadros y nubes (`figuras`), y la escala y las medidas de un plano (`medidas`) |
| `enganche` | Las esquinas y las líneas que hay dibujadas en una página, para que una medida se enganche a ellas |
| `monta/` | Un documento nuevo con páginas de otros, que se llevan todo lo que usan (`copia`), y con fotos (`foto`) |
| `formulario` | Los campos que se rellenan, y el aspecto de lo escrito en ellos |
| `firma/` | Firmar y comprobar firmas: el documento (`mod`), certificados (`cert`), sobres (`cms`), `der` y las cuentas de RSA y curvas (`num`) |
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
| `encima` | Lo que se pone encima de las páginas, y cuántas veces ha cambiado cada una |
| `guardar` | Escribir los cambios en el mismo fichero o en otro |
| `paginas` | Escribir un fichero nuevo con páginas de los documentos abiertos |
| `notas` | La lista de lo que hay puesto en el documento, que se lee en segundo plano |
| `taller` | Dibuja las teselas y las miniaturas en segundo plano y las guarda |
| `lector`, `busca` | Lee el texto y los enlaces de lo que se ve, y busca en todo el documento |
| `vista/` | Lo que se ve en la ventana: tamaño, posición y forma de ver (`mod`), seleccionar y buscar (`letras`), índice, enlaces y volver atrás (`saltos`), dibujar y mover lo que se pone encima (`encima`), las figuras y las medidas (`figuras`), componer la imagen (`pinta`) |

## Cambiar un documento

De lo que traía el fichero no se toca ni un byte: los objetos cambiados se escriben detrás (es la «actualización incremental» de la norma),
y por eso las firmas que hubiera siguen valiendo y siempre se puede volver a lo de antes. `Doc` guarda los objetos cambiados aparte y los
lee antes que los del fichero, así que lo que se dibuja, se busca o se firma es siempre lo de ahora.

- Cada página lleva la cuenta de las veces que ha cambiado (`Libro::version`), y esa cuenta va en la clave de sus teselas: las de antes
  se enseñan hasta que están las nuevas, con el trazo recién hecho encima para que no parpadee.
- Al guardar en el mismo fichero se mira que siga siendo el que se abrió, se añade la cola y se vuelve a leer; si algo falla, se deja como
  estaba (`guardar`). En otro, se escribe aparte y se le cambia el nombre al final.
- Las firmas son PAdES (B-B) con SHA-256. El motor prepara lo que hay que firmar y lo mete en su sitio, pero la clave no la ve nunca: firma
  Windows (CNG o CryptoAPI) o Android (`KeyChain`). Lo mismo con fiarse de una autoridad: el motor dice si lo firmado ha cambiado, y el
  sistema, si conoce a quien da el certificado. No se sale a la red, así que no se sabe si un certificado se anuló.

Una medida guarda su escala como manda la norma (`/Measure`), así que otros lectores la entienden, y Folium entiende la que traiga un
plano. Las capas que se encienden o se apagan no cambian el documento: son solo de quien lo está mirando.

Un documento nuevo no es una actualización de nadie: `monta` copia las páginas elegidas con lo que usan, vuelve a numerarlo todo y deja
fuera lo que ya no tiene sentido. Las firmas no valen en él, y las aplicaciones lo avisan. Los JPEG van tal cual, sin volver a
comprimirlos.

## Las aplicaciones

En cada aplicación, lo que se ve está aparte, en una carpeta `ui/`. Lo de esa carpeta no abre, cambia ni guarda ningún documento:
pregunta cómo está todo, lo pinta, y cuando se toca algo lo dice. Para cambiar el aspecto basta con ella:

| Qué se quiere cambiar | Windows, en `apps/windows/src/ui` | Android, en `apps/android/app/src/main` |
|---|---|---|
| Qué herramientas hay, cómo se llaman, en qué tarea salen y con qué palabras se buscan | `catalogo` | `ui/Catalogo.kt`, con los nombres en `res/values*/herramientas.xml` |
| Colores y medidas | `tema` | `res/values*/colores.xml` y `fijos.xml` |
| Iconos | `iconos` | `res/drawable/i_*.xml` |
| Las tareas y sus herramientas | `cinta` | `ui/Pie.kt` y, arriba, `ui/Cabecera.kt` |
| El buscador | `buscador` | `ui/Buscador.kt` |
| Los paneles | `lateral` y `panel` (el índice) | `ui/Panel.kt`, que sube en `ui/Cajon.kt` |
| Lo que flota: zoom, colores y gruesos | `flotante` | `ui/Pie.kt` |
| Lo que se ve sin documento | `inicio` | `Inicio.kt` y `res/layout/inicio.xml` |

Una **función nueva** es un nombre en la lista de órdenes (`orden.rs` u `Orden.kt`), un renglón en el catálogo y lo que hace
(`ordenes::orden` en Windows, `Lector.haz` en Android); y si no se puede usar siempre, cuándo (`App::estado` o `Lector.estado`). La barra,
«Más opciones», el buscador y los atajos la enseñan solos. En Android no compila si falta lo que hace, y en los dos hay pruebas de que
ninguna se queda sin sitio, sin nombre o sin inglés. Si una tarea tiene más herramientas de las que caben, en Windows las últimas pasan a
«Más» y en Android la fila se corre con el dedo; las que se usan poco van con `De(tarea)`, que solo salen en el buscador. Si necesita enseñar
algo suyo (un resultado, unas opciones), va en un panel: otra hoja en `lateral` o en `Panel.kt`. Y una tarea entera nueva es otro valor de `Tarea`.

- **Windows**: `ventana` atiende a Windows, `orden` tiene los números de las órdenes, `ordenes` lo que hace cada una, y `app` lo que hay
  abierto. Aparte, lo que se guarda de cada documento (`apuntes`), imprimir (`imprime`), las preguntas (`pregunta`), los recientes y el
  portapapeles. Para cambiar el documento: `anotar` (qué se hace con el ratón, y guardar), `campos` (escribir en un campo), `mano` (la firma
  a mano), `medir` (la escala, el imán y cómo se acaba una medida) y `certificado`. Los documentos abiertos a la vez están en `pestanas`. Organizar páginas es la tarea Páginas (`organiza`), con lo
  que se hace en ella aparte (`mesa`) y las fotos en `fotos`. `compartir` abre la ventana de compartir de Windows, e `instala` copia el
  programa y lo apunta para abrir PDFs, sin permisos de administrador. `idioma` tiene los letreros en inglés. `api` son las funciones de
  Windows.
- **Android**: la interfaz está en Kotlin y habla con el motor por `motor/` (en Rust) y `Motor.kt`. `Plano.kt`, `Teselas.kt` y
  `VistaPdf.kt` hacen en el teléfono lo que `plano`, `taller` y `vista` en Windows, porque allí las teselas son bitmaps de la tarjeta
  gráfica y el dedo no puede esperar. `Minimo.kt` es el tope de alejarse. Lo que dependa de dónde cae cada página hay
  que escribirlo en los dos sitios. `Lector.kt` es la pantalla de leer: qué hace cada orden, los saltos y el volver. `ui/Interfaz.kt` junta
  lo que hay alrededor de la página, y se hace de nuevo al pasar de claro a oscuro. `Destinos.kt` entiende el índice y los enlaces que da el
  motor. `Mira.kt` es `mira`; los márgenes los mira el motor. `Listas.kt` entiende las notas, las capas y los resultados que da el motor,
  `Apuntes.kt` guarda los marcadores, `Edicion.kt` tiene todo lo que cambia el documento (qué herramienta está en la mano, notas, campos,
  guardar y firmar), `Pluma.kt` lo que se hace con el dedo, `Figuras.kt` las flechas y las medidas, `Hueco.kt` el recuadro de una firma,
  `Encima.kt` lo que se puede tocar de cada página, `Mano.kt` la firma a mano y `Firmas.kt` los certificados. `Impresion.kt` imprime y `Prestamos.kt` deja a otras aplicaciones los
  ficheros que se comparten. `Paginas.kt` es la tarea Páginas, y también hace un PDF de unas fotos, con `Rejilla.kt`, `Mesa.kt` (que es
  `mesa`) y `Fotos.kt`. `Recientes.kt` guarda una copia de los PDFs que llegan de otra aplicación, que solo los presta un rato: 150 MB cada
  uno y 500 entre todos como mucho.

## Dónde va lo que falta

| Idea | Dónde |
|---|---|
| Modo lectura, leer en voz alta, tablas | Encima de `texto`, que ya da letras, líneas y sitio |
| Buscar en muchos PDFs | `busca`, con varios `Libro` |
| Firmar con el DNI electrónico en Android | Leer la tarjeta por NFC (PACE) y que firme ella lo que da `Firmando::resumen`. En Windows debería servir ya, porque el DNIe sale como un certificado más, pero no se ha probado |
| Sello de tiempo, y saber si un certificado se anuló | Hace falta la red: lo pediría la aplicación, y `firma` lo metería en el sobre |
| OCR, sincronizar | Aparte del motor, que no tiene dependencias ni usa la red |

## Cómo se cambia sin empeorar

- `cargo test --release`.
- Si no debe cambiar el dibujo: `herramientas/compara.py ANTES DESPUES carpeta`, que compara byte a byte dos compilaciones.
- Si debe cambiar: `herramientas/mide.py`, las pruebas de PDF Arena con sus criterios.
- Si toca lo que se guarda: `cargo run --release -p folium-core --example repasa -- SALIDA documentos/*.pdf` anota, rellena, guarda, vuelve a abrir y
  deshace en cada uno, y mira que los bytes de antes sigan igual. `--example monta` les da la vuelta a las páginas y
  une los documentos, y mira que cada una se vea igual. `--example firma` firma con una clave de pruebas y comprueba firmas.
- El motor no lleva dependencias ni reconoce ficheros concretos: lo que se arregla para uno tiene que valer para todos.
