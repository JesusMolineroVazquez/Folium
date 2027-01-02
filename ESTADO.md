# Estado del trabajo

La última versión es la 0.7.1, para Android y Windows: la firma va en el recuadro que se marque, y medir se engancha al plano, cierra las áreas,
mide recorridos y deja corregir los puntos. La 0.7.0 trajo la interfaz nueva, por tareas (Leer, Anotar, Firmar, Medir y Páginas) y con un buscador
que encuentra herramientas y lo que pone el documento. La 0.6.0 trajo escribir encima de cualquier PDF, medir planos, capas, flechas y nubes, listas de
notas y de resultados, organizar páginas, fotos a PDF y, en Windows, pestañas, instalador, compartir e inglés. La 0.5.2 arregló el zoom al
mínimo en Android. La 0.5.0, para los dos, guarda cambios en los PDFs, anota, rellena formularios y firma. Antes, la 0.4.1
trajo los arreglos del motor del 1-1-2027 (rayados apretados y los 24 fallos de PDF Arena), y la 0.4.0, miniaturas, marcadores, página a
página, doble página, girar, recortar los márgenes, compartir e imprimir. Notas para retomarlo si se corta.

## Hecho, medido con `herramientas/mide.py` y los criterios de PDF Arena (31-12-2026, 4 núcleos)
- Páginas corrientes 408 de 408. Texto 177 de 177.
- Conformidad 489 de 489 y hostiles 318 de 318 (dos necesitan entre 6 y 13 GB de memoria, y `glifos_compartidos` tarda aquí 50 s, lo
  mismo que antes), con todo lo que PDF Arena añadió hasta el 1-1-2027 y con dos semillas. `type3_modo`, la que fallaba, sale bien porque
  la arena la cambió: la norma dice que las letras Type3 se ven aunque sean invisibles (`3 Tr`), pero en dos PDFs reales (`issue5421` y
  `type3_advance`) los tres jueces las esconden.
- PDFs reales 797 de 800. `bug1671312_ArialNarrow` e `issue4934` piden una Arial Narrow que no llevan y la de repuesto es otra;
  `issue20453` da números de glifo de una Arial que no lleva, y cada juez dibuja letras distintas y ninguna es la buena.
- Documentos de internet, la lista fija de PDF Arena: 2424 de 2425 páginas (la 0.1.1, 2383). La que falta son
  bordes de rectángulos que tapan un píxel a medias (1861254).
- Medición oficial de PDF Arena (1-1-2027, versión `9ca5f93`): 97,8 %, puesto 16 de 61. Perdía 13 PDFs reales por las letras de
  repuesto: Times, Helvetica y Courier sin incrustar salen ahora de las fuentes Foxit, y Arial, Times New Roman y las demás de
  Windows, del sistema si están (en el Mac de la arena lo están; aquí se ha comprobado poniéndolas un rato en su carpeta). Y una
  página ampliada, la 1 de 6152984, porque a las fuentes chinas de los noventa hay que ejecutarles el programa (`font/programa.rs`).
- Con las pruebas del 1-1-2027, la versión `d090842` sacó 97,7 % (puesto 12 de 62) y dejó 24 fallos. Lo que los causaba está arreglado, y
  cada regla tiene su prueba en `tests/reglas.rs`, con documentos que no son los de la arena:
  - Fusiones: lo que lleva un mosaico se funde con la página (`relleno_raro`), y también el estado que trae un degradado (`patron`). Un
    grupo que se declara en CMYK funde tinta a tinta (`Mezclador::tintas`). Las tintas se sacan del color ya en RGB (`a_cmyk`), así que es aproximado.
    Poppler y PDFium lo hacen siempre en RGB: en la página 8 de 4252578 nos separamos algo más de ellos, y tarda 165 ms en vez de 130.
  - Máscaras: un formulario que no es un grupo la hereda y la puede quitar (`forma`). Lo que no pinta la máscara es siempre negro.
  - Letras: las mucho más pequeñas que un píxel dejan su tinta (`motas`); las rellenas y trazadas cuentan como una figura; una Type3 que
    pone su opacidad no suma la de fuera (`Lista::suyo`); los CMap se pueden encadenar cientos de veces.
  - Guiones que no se ven: solo se cambian por su tono medio si en cada trazo caben muchos (`SUELTOS`).
  - Imágenes: la clave de color de 16 bits entera, y en JPEG 2000 `/Decode` no cuenta. Las JPEG grandes se reducen según salen, ninguna pasa
    de `TOPE` y, si hay muchas a la vez (`A_MANO`), se guardan con el detalle que se ve.
  - Lo que no se acaba: listas de páginas o de funciones metidas en sí mismas, formularios que se llaman en árbol (`SIN_FIN`),
    guiones por millones (`Guion`, que se comparte) y espacios en blanco citados miles de veces (`sin_relleno`).
- «Monstruos», diferencia a 1008 px (0 es idéntico): firmamento 0,05, enigma 0,06, helipuerto 0,25, infinito 0,34, ovillo 0,39,
  fractal 0,73, guiones 0,03, babel 0,57 y 0,62, oráculo 0,22, gigapixel 0,18, cebolla 0,12. Tardan entre 0,05 y 30 s; el
  abismo, 2 (la 0.1.1, 8).
- El abismo (1,4 millones de rótulos, 1 millón de figuras y trazos de 6 millones de tramos) baja de 3,2 a 2,0 s: los rótulos sueltos se
  leen de una vez (`cinta::Letrero`), las medidas de las letras se calculan una sola vez (`interp/letras.rs`, `Compuesta`), el borde de
  cada figurita se pinta de una vez (`Trazador::aro`), las figuras pequeñas que no se cruzan se rellenan sin buscar cruces
  (`Raster::simple`), y descomprimir cuesta un 25 % menos en todos los PDFs. De 3071 PDFs cambian 30, en unos pocos píxeles y nunca más
  de 8 niveles de 255.
- Líneas finas. Las derechas de menos de un píxel ocupan uno entero (`al_centro`), a propósito: así las tablas no salen en gris, y Poppler
  hace lo mismo. PDFium lo hace con todas, también las inclinadas, y MuPDF con ninguna. En un rayado con menos de 4 píxeles de una raya a
  la siguiente (`APRETADO`) no se hace, porque saldría casi macizo: `path::pasos` los busca, en un trazo o en muchos seguidos, y van con el
  grosor que tienen. De 3225 páginas juzgadas cambian 4, y ampliados, 7 de 3207 PDFs; los exámenes salen igual. Quitar el ajuste del
  todo tampoco cambia ningún veredicto, pero toca 652 páginas y deja más tenues también las líneas sueltas.
- El oráculo no da más de sí: lo que queda son puntos caóticos, que cambian de color con el último decimal de la cuenta. Hacer la
  misma cuenta en otro orden ya los mueve 0,98, más que los 0,15 que se aleja Folium en esa franja.
- Fluidez (páginas de internet): pasar página 3,5 ms de mediana, abrir 9 ms, ampliar a 4000 px 24 ms. De 576 páginas, 544 se
  dibujan en menos de 16 ms. Las que quedan por encima: fotos CMYK grandes, una página con muchas transparencias (3949713, la 22),
  JPEG 2000 y trazos a 4000 px (6152984).
- Las fotos cortadas a medias o estropeadas se acaban en gris, como hace libjpeg, en vez de rellenarse con restos.
- Buscar, seleccionar y copiar texto en las dos aplicaciones. El texto se ha comparado con el de Chrome en 2105 PDFs: coincide en
  el 94 % de las palabras de media, y en muchas de las diferencias acierta Folium (capas escondidas, negritas repetidas, letras con
  la anchura mal puesta). Añadirlo no cambia ni un píxel de los 2133 PDFs de prueba, ni la nota ni el tiempo de la 0.1.2.
- En Android el motor trabaja con topes (`freno.rs`): todos los núcleos menos dos y seis como mucho, por debajo de la interfaz; un
  cuarto de la memoria del teléfono, entre 512 MB y 2 GB; y menos puntos por píxel en los grupos con fusiones muy anidados. En los
  2113 PDFs normales que se abren, el dibujo es idéntico con topes y sin ellos, también ampliado. El fractal pasa de 35 a 1,7 s
  y de 683 a 146 MB. Al dejar de verse un documento se para lo que se estuviera dibujando: no hacerlo era lo que ahogaba el teléfono.
- En Windows, solo menos puntos por píxel en esos mismos grupos (`PUNTOS`, en `ventana.rs` de la aplicación): al ampliar el fractal se ve nítido en
  3 a 5 s y antes tardaba de 79 a 164. La línea de órdenes, que es la que se mide, no lleva topes.
- Zoom en Android (0.3.1). En la 0.3.0, leer los enlaces con prioridad de fondo dejaba en `pool.rs` hilos con esa prioridad, que luego
  dibujaban teselas con todos los demás esperándolos: ahora cada hilo solo trabaja para quien tenga su misma prisa. Además, para cada
  tesela se repasaba la página entera, elemento a elemento: `Lista::cajones` descarta de 64 en 64 lo que no se ve. Un plano de 9 millones
  de líneas, ampliado, pasa de 155 a 28 ms por tesela. El dibujo es idéntico byte a byte en 3071 PDFs, y a trozos en 720.
- Curvas de nivel (0.3.2). De una línea de más de 128 puntos solo se dibujan los pedazos de 32 que tocan lo que se pinta
  (`Tz::a_la_vista`), con las cajas de sus puntos ya calculadas (`path::Cajas`). En un plano A0 de topografía de verdad, con 1,8 millones
  de tramos, las teselas más lentas pasan de 960 a unos 300 ms, y de media, de 71 a 31. Cambian 2 de 3071 PDFs, y a trozos 4 de 721, en
  píxeles sueltos y nunca más de 10 niveles de 255. Lo que queda en esas teselas son sobre todo los símbolos repetidos (`Que::Forma`).
- Lo que se espera al ampliar (0.3.3) es la pantalla entera, no la peor tesela: en un teléfono de 1440 × 3168, de 8 a 15. En ese mismo
  plano se iba más de la mitad en volver a dibujar las marañas con 16 puntos por píxel (`COSTURAS`). Las aplicaciones ya no lo hacen
  (`freno::sin_repaso`); la línea de órdenes, que es la que se mide, sí. De 2113 PDFs a 1900 px cambia 18, y a la vista no se distingue.
  Con cuatro hilos, a dos aumentos, una pantalla pasa de 1,7 a 0,55 s (la 0.3.1, 2,8). Además, en lo que cuesta se deja dibujada la
  página a 2,5 aumentos antes de que se amplíe (`VistaPdf.adelanta`), y ampliado se empieza por el centro. Con `-Pmide`, la aplicación
  de Android enseña lo que tarda.
- Zoom al mínimo en Android (0.5.2). El gesto de alejar, aunque ya no se pudiera más, contaba como estar ampliando: se ponían encima las teselas
  de la página a 2,5 aumentos, encogidas, y al soltar volvían las buenas. Ahora en lo mínimo se sigue viendo lo bueno, y para volver a ampliar
  hay que separar los dedos un 3 % (`Minimo.kt`), que si no bastaba con que temblaran.
- Ampliando, las teselas de otros tamaños se siguen viendo a trozos, y las líneas finas cambian. La 0.5.1, que no llegó a `main`, lo evitaba
  mezclando tamaños y sacándolo todo a la vez al soltar, pero se veía más borroso mientras, y a Jesus le gusta más así.
- Las teselas de Android no pasan de su tope de memoria aunque se amplíe muchas veces seguidas, y solo se adelantan las que caben; en
  los documentos que cuestan, menos.
- Índice y enlaces (0.3.0): a otro sitio del documento se va y se puede volver; a internet, solo `http`, `https` y `mailto`, y enseñando
  antes la dirección. Un documento no puede abrir ficheros ni programas.
- Modo noche (`noche.rs`): se dibuja de día y se da la vuelta a la claridad de todo menos de las fotos, que se distinguen de los
  escaneados y los dibujos mirando sus colores. Cuesta un 2 % más que de día. De día no cambia ni un byte de los 1136 PDFs de pdf.js.
- Formas de ver (0.4.0). Girar y recortar son la misma matriz (`mira.rs`, `Mira.kt`) por la que pasan el dibujo, la búsqueda, lo
  seleccionado y los enlaces. Los márgenes se miran dibujando pequeñas hasta 24 páginas repartidas por el documento, las pares por un lado
  y las impares por otro, y cada página se queda al menos con lo que tenga dibujado. Cómo se colocan las páginas vale para todos los
  documentos; el giro, el recorte y los marcadores, para cada uno.
- Los marcadores se guardan en la aplicación, no en el PDF: `%APPDATA%\Folium\apuntes.txt` en Windows y las preferencias en Android.
- Imprimir: en Windows se dibuja a la resolución del papel, hasta 600 puntos por pulgada, a franjas y en otro hilo. En Android se le da el
  PDF tal cual si Android sabe leerlo; si no, o si tiene contraseña, las páginas dibujadas a 200 puntos por pulgada.
- Cambiar el documento (0.5.0). Cómo funciona está en [ESTRUCTURA.md](ESTRUCTURA.md). Comprobado:
  - Anotar, rellenar, guardar, volver a abrir y deshacer en unos 1.500 PDFs (`examples/repasa.rs`): los bytes de antes siguen iguales y lo
    guardado se ve como lo que había en memoria. PDFium y qpdf los leen igual de bien que los originales.
  - El dibujo no cambia: 3.675 PDFs, byte a byte, contra la 0.4.1.
  - Firmas con RSA de 2048 y 4096 y curvas P-256, P-384 y P-521, también en documentos con contraseña: pyHanko y Poppler (`pdfsig`) las dan
    por válidas, y las nuestras y las suyas se ven alteradas en cuanto se toca un byte.
  - Lo que no hace: sello de tiempo, mirar si un certificado se ha anulado (haría falta la red), las cuentas en JavaScript de algunos
    formularios, los formularios XFA, y anotar en páginas que no tienen número de objeto (rarísimas).
- Lo nuevo de la 0.6.0. Comprobado:
  - El dibujo no cambia: 2.133 PDFs, byte a byte, contra la 0.5.2. Las pruebas de PDF Arena dan lo mismo, y los tiempos también.
  - Poner textos, figuras y medidas, guardar y deshacer, con `repasa`. Dar la vuelta a las páginas de 448 PDFs, y juntarlas
    (`examples/monta.rs`): cada página se ve igual, dice lo mismo, y sus enlaces van a donde iban.
  - Al probarlo salió que en Android un PDF de una sola página no tenía botón de anotar, y que lo recién guardado en Descargas podía figurar
    con 0 bytes, porque a quien prestaba el fichero se le avisaba antes de escribirlo (`Ficheros.suelto`).
  - Lo que no hace: en Android no hay pestañas, y al organizar páginas se pierden las firmas.
- La interfaz de la 0.7.0. Comprobado:
  - El motor es el mismo: la línea de órdenes, que es lo que mide PDF Arena, sale idéntica byte a byte a la de antes.
  - En Windows, todas las pantallas y todas las herramientas del catálogo en Wine. En Android, todas las pantallas en un emulador, de día, a
    oscuras y tumbado, y unos 1.600 toques al azar sin que se cierre.
  - Dónde está cada cosa y cómo se añade una función, en [ESTRUCTURA.md](ESTRUCTURA.md).
  - Android ya no coge los colores del teléfono: lleva los de Folium, como en Windows. Las preguntas siguen siendo los cuadros del sistema.
- Lo nuevo de la 0.7.1. Comprobado:
  - Medir en Wine y en el emulador: que se enganche a esquinas y líneas, escala de una lista o de una cota, áreas punto a punto y arrastrando,
    recorridos, llevar a otro sitio un punto ya puesto, y la lista con lo que suman. Firmar, a mano y con certificado, en un recuadro marcado;
    la hecha con certificado en Android, `pdfsig` la da por válida.
  - El dibujo de las páginas no se ha tocado, así que no se han repetido las pruebas de PDF Arena.
  - Sin comprobar: firmar con certificado en un Windows de verdad (a Wine no le vale la clave del certificado de pruebas).
  - Lo que no hace: engancharse a un plano escaneado, que no tiene líneas sino una foto.
- App de Windows, probada en Wine. App de Android, probada con la versión firmada en un emulador sin aceleración (Android 11).

## Nota estimada
96,9 % (entre 96 y 97,5) con la 0.1.2 y la 0.2.0, sobre el puesto 10 u 11 de la tabla del 31-12-2026. Con la 0.1.1, 95,5 %. Es una cuenta nuestra:
faltan los documentos que PDF Arena no enseña.

## Falta
1. Lo siguiente de la interfaz: el orden está al final de [ESTRUCTURA.md](ESTRUCTURA.md).
2. Probar la 0.7.1 en un teléfono y en un Windows de verdad: en Windows, el marco de la ventana, que ahora lo dibuja Folium (moverla, pegarla a
   un lado, varias pantallas), la ventana de compartir y el instalador (en Wine no hay la una, y
   del otro no se ve el aviso de SmartScreen, que saldrá porque el programa no va firmado), y firmar con una tarjeta o el DNIe. En Android,
   el selector de fotos de Android 13 y posteriores. De las firmas, Acrobat y VALIDe ya dan por válida una hecha con un certificado de la FNMT (PAdES Baseline-B, 2-1-2027).
3. Si se quiere apurar: el fractal, el «monstruo» que más se aleja. Del abismo queda 1,1 s de lectura (sobre todo descomprimir 540 MB en
   un solo hilo) y 0,9 de dibujo; lo siguiente sería empezar a dibujar antes de acabar de leer, que es un cambio grande.
4. En Android, el chino, japonés o coreano que no viene dentro del documento sale en blanco: las fuentes del teléfono son CFF y
   `sistema.rs` solo sabe usar las TrueType.
5. Con la máquina muy cargada, una de las páginas corrientes, la `p393`, sale a veces con unos 200 píxeles distintos,
   un 17 % de las veces. Ya pasaba en la 0.4.1: algo depende del reparto entre hilos. Si `compara.py` lo señala, repetirlo suelto.
