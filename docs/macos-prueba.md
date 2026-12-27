# Prueba de eSign en Mac

Gracias por probar eSign en tu Mac. Es la versión 2.1.0, escrita de nuevo para abrir más rápido. Vas a instalar la app, firmar este mismo documento con tu tarjeta y con GAUDI, y comprobar las firmas en el validador del BCCR. Te va a tomar unos 20 minutos.

## Antes de empezar

- **Un Mac con chip de Apple y macOS 15 o posterior.** Para verlo, abrí el menú Apple › **Acerca de esta Mac**. Tiene que decir **Chip Apple M1** o posterior, y **macOS Sequoia 15** o posterior.
- **El software oficial de Firma Digital para Mac**, el instalador **Usuarios MAC** de [Soporte Firma Digital](https://edigital.soportefirmadigital.com/sfdj/index?lang=es). Trae el controlador de la tarjeta y el Agente GAUDI.
- **Tu tarjeta de firma digital, el lector y el PIN.**
- **Tu teléfono con GAUDI** activado, para la segunda firma.
- **Este PDF guardado en tu Mac**, por ejemplo en Documentos.

## 1. Instalar

1. Guardá en tu Mac el archivo **eSign-macOS.dmg** que recibiste junto con esta guía.
2. Si eSign está abierto, cerralo.
3. Abrí **eSign-macOS.dmg** y arrastrá **eSign** a la carpeta **Aplicaciones**. Si ya lo tenías, elegí **Reemplazar**: tus datos se conservan.

## 2. Abrir eSign la primera vez

eSign no está notarizado por Apple, así que la primera vez macOS pide tu permiso. Es un paso único.

1. Abrí **eSign** desde Aplicaciones. macOS avisa que no puede abrirlo: elegí **OK**. No elijas **Trasladar a la papelera**.
2. Abrí el menú Apple › **Configuración del Sistema** › **Privacidad y seguridad**.
3. Bajá hasta **Seguridad**. Junto al aviso sobre eSign, hacé clic en **Abrir de todos modos** y confirmá con tu contraseña o con Touch ID.
4. Si macOS vuelve a preguntar, elegí **Abrir**.

El botón **Abrir de todos modos** aparece durante cerca de una hora después del primer intento. Si no lo ves, volvé a abrir eSign y repetí desde el paso 2.

Para confirmar que es la versión de prueba, elegí **Acerca de eSign**, el botón con una **i** arriba a la derecha. Tiene que decir **Versión 2.1.0**.

Si eSign muestra **Falta el software de Firma Digital**, instalá **Usuarios MAC** y volvé a abrirlo.

## 3. Primera firma: con la tarjeta

1. Conectá el lector y poné la tarjeta.
2. En eSign, elegí **Abrir PDFs** y abrí este documento.
3. Elegí un aviso en **Elegí tu aviso**. Arrastralo hasta el recuadro **Firma 1 · Tarjeta**, en la última página. Para agrandarlo o achicarlo, estiralo desde la esquina.
4. En **Firmar con**, elegí **Tarjeta** y luego **Continuar con la tarjeta**.
5. La primera vez, eSign explica un permiso antes de buscar la tarjeta. Elegí **Entendido**. Si macOS pregunta si eSign puede buscar dispositivos en tu red local, podés elegir **No permitir**. Anotá si esa pregunta apareció y en qué momento.
6. Revisá que aparezcan tu nombre y tu identificación. Escribí el PIN y elegí **Firmar PDF**.

eSign guarda la copia firmada junto al original, con el nombre terminado en **-firmado.pdf**.

## 4. Segunda firma: con GAUDI

Esta firma va sobre este mismo PDF, el original. eSign no agrega el aviso de GAUDI a un PDF que ya tiene una firma, porque cambiaría lo que se firmó antes.

1. Retirá la tarjeta del lector.
2. En eSign, elegí **Nuevo** y después **Abrir PDFs**. Abrí este PDF, el original, no la copia terminada en **-firmado.pdf**.
3. Arrastrá el aviso hasta el recuadro **Firma 2 · GAUDI**.
4. En **Firmar con**, elegí **GAUDI** y continuá.
5. Escribí tu nombre tal como aparece en el certificado, el tipo de documento y el número.
6. Si eSign te lo pide, abrí el **Agente GAUDI** desde la barra de menús y elegí **Conectar**. También podés usar **Control + Option + C**. Continuá cuando el agente diga **Conectado (Móvil)**.
7. eSign prepara una copia y la muestra en el Finder. En el agente, elegí **Firmar** (**Control + Option + F**), arrastrá esa copia y aprobá en tu teléfono.
8. Guardá la copia firmada por el agente en la misma carpeta en que eSign la dejó. eSign la detecta, la comprueba y la deja junto al original, con el nombre terminado en **-firmado-gaudi.pdf**.

## 5. Comprobar en el BCCR

1. Abrí el [validador de documentos del BCCR](https://www.centraldirecto.fi.cr/Sitio/FVA_ValidarDocumentoPublico/ValidarDocumentoPublico).
2. Subí la copia terminada en **-firmado.pdf** y sacá una captura del resultado.
3. Repetí con la copia terminada en **-firmado-gaudi.pdf**. Cada una tiene que mostrar su firma como válida.

## Qué enviar y qué no

Enviá solo a la persona que te pidió la prueba, por un canal privado:

- Las dos copias firmadas. Si alguna firma no se completó, enviá la que sí se firmó.
- Las capturas del validador.
- Si macOS preguntó por la red local, en qué momento, y si la tarjeta funcionó con **No permitir**.
- Lo que te llamó la atención: pasos confusos, mensajes raros, cuánto tardó en abrir.

Cada PDF firmado contiene tu certificado, con tu nombre y tu número de identificación. No lo publiques ni lo subas a GitHub.

Nunca envíes tu PIN, fotos de la tarjeta, códigos de tu teléfono ni la contraseña de tu Mac. Nadie te los va a pedir.

## Si algo falla

1. Sacá una captura del mensaje de error.
2. Guardá en Descargas el archivo **diagnostico.sh**, que recibiste junto con esta guía.
3. Abrí la app **Terminal**, escribí `bash ~/Downloads/diagnostico.sh` y presioná Enter.

El diagnóstico solo lee: no instala ni cambia nada, y no abre la tarjeta. Deja el informe **eSign-diagnostico.txt** en el Escritorio, sin tu nombre de cuenta ni tu carpeta personal. Revisalo y envialo junto con la captura.
