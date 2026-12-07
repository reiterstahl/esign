# Reconocimiento del software oficial para macOS

Fase 0 del [plan para macOS](plan-macos.md). Resume qué instala en un Mac el instalador **Usuarios MAC** de Soporte Firma Digital. El análisis se hizo en Linux sobre el instalador, sin un Mac y sin datos de ninguna tarjeta. El instalador no se redistribuye.

## Instalador analizado

| Dato | Valor |
| --- | --- |
| Archivo | `sfd_clientesMAC_rev26_11.dmg` (revisión 26.11, noviembre de 2026) |
| Paquete | `Instalador Firma Digital.pkg`, identificador `InstaladorFD.pkg`, versión 26.11 |
| macOS mínimo | 15.0, según la comprobación del propio instalador |
| Arquitecturas | `arm64` y `x86_64` |

El paquete instala tres cosas:

1. **Agente GAUDI** en `/Applications/Agente-GAUDI.app`.
2. **Certificados** de la jerarquía nacional en `/Applications/Certificados`. Al instalar, importa la cadena al llavero de la cuenta y confía en la raíz nacional en el llavero del sistema.
3. **Controlador de la tarjeta**, el SCMiddleware de Idopte 6.23.56.1, que se instala desde un paquete incluido.

## Controlador de la tarjeta

| Dato | Valor |
| --- | --- |
| Biblioteca PKCS#11 | `/Library/SCMiddleware/libidop11.dylib` |
| Arquitecturas | universal: `arm64` y `x86_64` |
| Fabricante | Idopte, el mismo del controlador `idoPKCS.dll` que eSign usa en Windows |
| Extras | `Smart Card Manager.app` y extensiones de CryptoTokenKit para el llavero de macOS |

El Agente GAUDI busca la biblioteca en `/Library/SCMiddleware/libidop11.dylib`, y como respaldo en `/usr/local/lib/libASEP11.dylib`, el controlador anterior de Athena. eSign va a buscar en las mismas dos rutas.

## Agente GAUDI

| Dato | Valor |
| --- | --- |
| Paquete | `/Applications/Agente-GAUDI.app` |
| Identificador | `com.bccr.Firmador-BCCR-Bmac.CFBundleIdentifier` |
| Versión | 31.0 |
| Tecnología | Java 17 empaquetado con jpackage e interfaz en JavaFX |
| Arquitecturas | universal: `arm64` y `x86_64`, incluido el runtime de Java |
| Tipo | Aplicación de la barra de menús |

**Corre nativo en Apple Silicon.** No depende de Rosetta, así que el fin de Rosetta en macOS 28 no lo afecta. Algunos sitios de terceros todavía dicen lo contrario, probablemente por versiones anteriores del agente.

**Cómo recibe un documento.** El agente no declara tipos de documento (`CFBundleDocumentTypes`), servicios del Finder (`NSServices`) ni esquemas de URL. Tampoco registra un manejador para abrir archivos desde otra aplicación. La firma se hace desde su menú:

1. Se elige **Firmar** en el menú del agente, o se usa su atajo de teclado configurable.
2. Se arrastra el documento a la ventana o se elige con el botón **Seleccionar**.
3. Se aprueba en el teléfono.
4. El agente pregunta dónde guardar el documento firmado.

En Windows, eSign usa la acción «Agente GAUDI Firmar» del Explorador para mandarle la copia. En Mac no existe un equivalente.

**Atajos de teclado en Mac.** Los anuncia la ayuda del agente: <kbd>Control</kbd> + <kbd>Option</kbd> + <kbd>C</kbd> para conectar, <kbd>D</kbd> para desconectar, <kbd>F</kbd> para abrir **Firmar**, <kbd>V</kbd> para validar y <kbd>A</kbd> para la consola. En Windows son <kbd>Ctrl</kbd> + <kbd>Alt</kbd> y la misma letra.

**Office.** El selector de archivos del agente admite documentos de Word (`.docx`). Sirve para la versión posterior con Office en Mac.

## Decisiones

- **Arquitectura: nativa en Apple Silicon.** El controlador y el agente son universales, así que eSign se compila para `arm64` y no necesita Rosetta.
- **Entrega a GAUDI: asistida y sin automatizar.** eSign prepara la copia en una carpeta visible, `~/eSign/GAUDI`, y abre el Agente GAUDI con `open -b`. Después muestra la copia en el Finder y explica los pasos: elegir **Firmar**, arrastrar la copia y guardar la firmada en esa misma carpeta. eSign revisa la carpeta y, como en Windows, permite **Elegir el archivo firmado** si se guardó en otro lugar. La carpeta tiene que ser visible porque el diálogo para guardar del agente no muestra fácilmente `~/Library`.
