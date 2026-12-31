# Estado del trabajo

Rama `motor`. Notas para retomarlo si se corta.

## Hecho, medido con `herramientas/mide.py` y los criterios de PDF Arena (31-12-2026, 4 núcleos)
- Páginas corrientes 408 de 408. Texto 177 de 177.
- Conformidad 238 de 239. Falla `type3_modo` a propósito: la norma dice que las letras Type3 se ven aunque sean invisibles (`3 Tr`),
  pero hacerlo estropea dos PDFs reales (`issue5421` y `type3_advance`), donde los tres jueces las esconden.
- PDFs reales 797 de 800. `bug1671312_ArialNarrow` e `issue4934` piden una Arial Narrow que no llevan y la de repuesto es otra;
  `issue20453` da números de glifo de una Arial que no lleva, y cada juez dibuja letras distintas y ninguna es la buena.
- Hostiles 277 de 277; cuatro necesitan entre 6 y 13 GB de memoria.
- Documentos de internet, la lista fija de PDF Arena: 2383 de 2425 páginas. Los primeros de la tabla hacen todas.
- «Monstruos», diferencia a 1008 px (0 es idéntico): firmamento 0,05, enigma 0,06, helipuerto 0,25, infinito 0,34, ovillo 0,39,
  fractal 0,73, guiones 0,64, babel 0,9 y 1,5, oráculo 1,3, gigapixel 1,6, cebolla 2,0. Tardan entre 0,05 y 26 s; el abismo, 8.
- Fluidez: pasar página 4,7 ms de mediana, abrir 10,4 ms, ampliar a 4000 px 26,8 ms.
- App de Windows, probada en Wine. App de Android, probada en un emulador sin aceleración (Android 11).

## Falta
0. Las 42 páginas de internet que no salen como en los jueces (24 por detalle fino). Es lo más barato para subir la nota: en
   PDF Arena los PDFs reales multiplican. Nota estimada con la 0.1.1: 95,5 % (entre 94,5 y 96,5), puesto 14 de la tabla del 31-12-2026.
1. Buscar y seleccionar texto, índice y enlaces, en las dos aplicaciones.
2. Instalador de Windows.
3. Si se quiere apurar: los bordes de cebolla (piden muchos puntos por píxel y es lenta) y el tiempo del abismo, 4 s de lectura y 4
   de dibujo.
