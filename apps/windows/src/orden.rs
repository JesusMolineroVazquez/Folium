//! El número de cada cosa que se puede pedir, venga de un botón, de un menú, del buscador o de una tecla. Qué hace cada uno está en
//! `ordenes`; cómo se llama y dónde sale, en `ui::catalogo`.
pub const ABRIR: usize = 100;
pub const CERRAR: usize = 101;
pub const SALIR: usize = 102;
pub const IMPRIMIR: usize = 103;
pub const COPIAR_FICHERO: usize = 104;
pub const ENSENAR: usize = 105;
pub const GUARDAR: usize = 106;
pub const GUARDAR_COMO: usize = 107;
pub const ORGANIZAR: usize = 108;
pub const COMPARTIR: usize = 109;
pub const FOTOS: usize = 111;
pub const OTRA_VENTANA: usize = 112;
/// Hacer un PDF juntando otros.
pub const UNIR: usize = 113;
/// Y los nueve siguientes: los últimos documentos.
pub const RECIENTE: usize = 120;

pub const ACERCAR: usize = 200;
pub const ALEJAR: usize = 201;
pub const NORMAL: usize = 202;
pub const ANCHO: usize = 203;
pub const PAGINA: usize = 204;
pub const NOCHE: usize = 205;
pub const COMPLETA: usize = 206;
pub const INDICE: usize = 207;
pub const MINIATURAS: usize = 208;
pub const MARCADORES: usize = 209;
pub const DE_UNA: usize = 210;
pub const DOBLE: usize = 211;
pub const PORTADA: usize = 212;
pub const GIRAR: usize = 213;
pub const GIRAR_ATRAS: usize = 214;
pub const RECORTAR: usize = 215;
pub const NOTAS: usize = 216;
pub const CAPAS: usize = 217;
/// La lista de lo encontrado.
pub const LISTA: usize = 218;
pub const SIGUIENTE_PESTANA: usize = 219;
pub const ANTERIOR_PESTANA: usize = 220;
pub const MEDIDAS: usize = 221;
/// El buscador de herramientas y de texto.
pub const BUSCADOR: usize = 222;

pub const IR: usize = 300;
pub const SIGUIENTE: usize = 301;
pub const ANTERIOR: usize = 302;
pub const PRIMERA: usize = 303;
pub const ULTIMA: usize = 304;
pub const ATRAS: usize = 305;
pub const ADELANTE: usize = 306;
pub const MARCAR: usize = 307;

pub const ACERCA: usize = 400;
pub const INSTALAR: usize = 401;
pub const POR_DEFECTO: usize = 402;

pub const COPIAR: usize = 500;
pub const TODO: usize = 501;
pub const BUSCAR: usize = 502;
pub const OTRA: usize = 503;
pub const LA_DE_ANTES: usize = 504;
pub const COPIAR_PAGINA: usize = 505;

// solo en los menús del botón derecho
pub const ABRE_FICHA: usize = 600;
pub const QUITA_FICHA: usize = 601;
pub const COPIA_ENLACE: usize = 602;
pub const NOMBRA_MARCA: usize = 603;
pub const QUITA_MARCA: usize = 604;
pub const ABRE_NOTA: usize = 720;
pub const QUITA_NOTA: usize = 721;

pub const DESHACER: usize = 700;
pub const REHACER: usize = 701;
pub const RESALTAR: usize = 703;
pub const SUBRAYAR: usize = 704;
pub const TACHAR: usize = 705;
pub const NOTA: usize = 706;
pub const LAPIZ: usize = 707;
pub const ROTULADOR: usize = 708;
pub const GOMA: usize = 709;
pub const FIRMA_MANO: usize = 710;
pub const NUEVA_MANO: usize = 711;
pub const FIRMAR: usize = 712;
pub const VER_FIRMAS: usize = 713;
pub const TEXTO: usize = 714;
pub const FLECHA: usize = 715;
pub const RECUADRO: usize = 716;
pub const NUBE: usize = 717;
pub const DISTANCIA: usize = 718;
pub const AREA: usize = 719;
pub const ESCALA: usize = 722;
pub const RECORRIDO: usize = 723;
/// Que las medidas se enganchen al plano, o no.
pub const IMAN: usize = 724;
pub const COPIA_MEDIDAS: usize = 725;

// con las páginas sueltas encima de la mesa
pub const PAG_TODAS: usize = 800;
pub const PAG_GIRA: usize = 801;
pub const PAG_QUITA: usize = 802;
pub const PAG_PDF: usize = 803;
pub const PAG_FOTOS: usize = 804;
pub const PAG_SACA: usize = 805;
