# Estado del trabajo

Rama `motor`. Notas para retomarlo si se corta.

## Hecho, medido con `herramientas/mide.py` y los criterios de PDF Arena (31-12-2026, 4 núcleos)
- Páginas corrientes 408 de 408. Texto 177 de 177.
- Conformidad 238 de 239. Falla `type3_modo` a propósito: la norma dice que las letras Type3 se ven aunque sean invisibles (`3 Tr`),
  pero hacerlo estropea dos PDFs reales (`issue5421` y `type3_advance`), donde los tres jueces las esconden.
- PDFs reales 797 de 800. `bug1671312_ArialNarrow` e `issue4934` piden una Arial Narrow que no llevan y la de repuesto es otra;
  `issue20453` da números de glifo de una Arial que no lleva, y cada juez dibuja letras distintas y ninguna es la buena.
- Hostiles 267 de 267, 4 de ellos solo con más de 6 GB de memoria.
- «Monstruos», diferencia a 1008 px (0 es idéntico): firmamento 0,05, enigma 0,06, helipuerto 0,25, infinito 0,34, ovillo 0,39,
  fractal 0,73, babel 1,3 y 1,9, oráculo 1,4, gigapixel 1,6, cebolla 2,0, guiones 2,5. Tardan entre 0,05 y 25 s.
- Fluidez: pasar página 4,7 ms de mediana, abrir 10,4 ms, ampliar a 4000 px 26,8 ms.
- App de Windows, probada en Wine. App de Android, probada en un emulador sin aceleración (Android 11).

## Falta
1. Bajar `abismo` de 20 s (tarda 25, y por encima de 20 puntúa cero en Interactividad).
2. Bordes de cebolla, guiones y babel: guardar submuestras en los píxeles del borde.
3. Buscar y seleccionar texto, índice y enlaces, en las dos aplicaciones.
4. Instalador de Windows.
