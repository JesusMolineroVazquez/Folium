# Estado del trabajo

Ramas `motor` (la 0.1.1) y `velocidad-y-detalle` (la 0.1.2, que es de lo que se habla aquí). Notas para retomarlo si se corta.

## Hecho, medido con `herramientas/mide.py` y los criterios de PDF Arena (31-12-2026, 4 núcleos)
- Páginas corrientes 408 de 408. Texto 177 de 177.
- Conformidad 238 de 239. Falla `type3_modo` a propósito: la norma dice que las letras Type3 se ven aunque sean invisibles (`3 Tr`),
  pero hacerlo estropea dos PDFs reales (`issue5421` y `type3_advance`), donde los tres jueces las esconden.
- PDFs reales 797 de 800. `bug1671312_ArialNarrow` e `issue4934` piden una Arial Narrow que no llevan y la de repuesto es otra;
  `issue20453` da números de glifo de una Arial que no lleva, y cada juez dibuja letras distintas y ninguna es la buena.
- Hostiles 277 de 277; cuatro necesitan entre 6 y 13 GB de memoria.
- Documentos de internet, la lista fija de PDF Arena: 2421 de 2425 páginas (la 0.1.1, 2383). Las otras cuatro: bordes
  de rectángulos que tapan un píxel a medias (0760925, 1861254) y un «1» de una fuente de repuesto (7032068, dos páginas).
- «Monstruos», diferencia a 1008 px (0 es idéntico): firmamento 0,05, enigma 0,06, helipuerto 0,25, infinito 0,34, ovillo 0,39,
  fractal 0,73, guiones 0,64, babel 0,9 y 1,5, oráculo 1,3, gigapixel 1,6, cebolla 2,0. Tardan entre 0,05 y 30 s; el
  abismo, 3 (la 0.1.1, 8).
- Fluidez: pasar página 4,7 ms de mediana, abrir 10,4 ms, ampliar a 4000 px 26,8 ms.
- App de Windows, probada en Wine. App de Android, probada en un emulador sin aceleración (Android 11).

## Nota estimada
96,9 % (entre 96 y 97,5) con la 0.1.2, sobre el puesto 10 u 11 de la tabla del 31-12-2026. Con la 0.1.1, 95,5 %. Es una cuenta nuestra:
faltan los documentos que PDF Arena no enseña.

## Falta
1. Buscar y seleccionar texto, índice y enlaces, en las dos aplicaciones.
2. Instalador de Windows.
3. Si se quiere apurar: los bordes de cebolla (piden muchos puntos por píxel y es lenta) y el tiempo del abismo: 1,7 s de
   lectura (casi todo, poner en la lista 15 millones de letras y 20 de puntos) y 1,3 de dibujo (los rectángulos del último nivel).
