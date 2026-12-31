# Estado del trabajo

Rama `motor`. Motor propio en Rust, sin dependencias. Notas para retomarlo si se corta.

## Hecho (medido con `herramientas/mide.py` y los criterios de PDF Arena)
- Páginas corrientes: 408 de 408.
- Texto: 177 de 177.
- Conformidad: 239 de 239.
- PDFs reales: 770 de 800 (primera medida).

## En marcha
- PDFs reales que fallan: fuentes TrueType con tablas raras o que faltan (`cmap`, `head`, `loca`), JPX con paleta propia, contraseñas,
  flujos de datos cortados, fuentes sin incrustar en chino y en estrecha, Type 1 con codificación propia.

## Falta
1. Corpus hostil (`mide.py hostil`) y `cargo test`.
2. «Monstruos» de PDF Arena y fluidez (paso de página en 16 ms, abrir en 100 ms, ampliar a 4000 px en 50 ms).
3. App de Windows (Win32) y de Android (Kotlin, JNI, dibujo directo en el bitmap fuera del hilo de la interfaz).
4. NOTICE con las licencias de lo incluido (CMaps de Adobe, fuentes de Foxit, Liberation, AGL) y README.

## Cómo se compila y se mide
    cargo build --profile rapido
    ARENA=~/pdf-arena python3 herramientas/mide.py conforme
