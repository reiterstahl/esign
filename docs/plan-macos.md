# Plan: eSign para macOS

eSign para Mac se construye en fases cortas. Cada fase se cierra con pruebas antes de empezar la siguiente, y nunca cambia el comportamiento de la versión de Windows.

## Alcance de la primera versión

- Firma de PDF con tarjeta y con GAUDI, con los diez avisos, varios PDF a la vez y las mismas comprobaciones que en Windows.
- Mac con Apple Silicon y macOS 15 o superior, como el instalador oficial de Soporte Firma Digital.
- Aplicación descargable sin la firma paga de Apple. Al abrirla por primera vez, cada persona tiene que autorizarla una vez en Ajustes del Sistema (ver «Sin el programa de desarrolladores de Apple»).
- Sin actualizaciones automáticas: eSign avisa cuando hay una versión nueva y abre la página de descarga.
- Los documentos de Office quedan para una versión posterior. Su comprobación usa .NET de Windows y hay que reescribirla.

## Reglas de trabajo

- **Una fase, un PR.** Cada PR dice qué fase cierra y adjunta la evidencia del criterio de cierre.
- **Windows no cambia.** El flujo de Windows sigue en verde en cada PR, incluida la prueba de actualización.
- **Pruebas reales en Mac.** Las hace una persona usuaria con su Mac, su tarjeta y GAUDI. GitHub Actions compila y prueba, pero no tiene lector ni teléfono.
- **Sin datos personales.** El repositorio es público. Las capturas usan los datos ficticios de siempre, y la persona probadora no envía cédulas, certificados ni rutas de su cuenta.

## Sin el programa de desarrolladores de Apple

El autor decidió no pagar los USD 99 anuales del programa de desarrolladores de Apple. Eso define cómo se distribuye eSign en Mac:

- **Sin notarización.** Solo se puede notarizar y firmar con Developer ID desde el programa pago. eSign para Mac lleva una firma local (*ad hoc*), que macOS exige para el código de Apple Silicon pero que no evita la advertencia de Gatekeeper.
- **Primera apertura.** Desde macOS 15 ya no basta con abrir la aplicación con clic derecho. Al primer intento, macOS la bloquea. Después hay que ir a **Ajustes del Sistema › Privacidad y seguridad**, pulsar **Abrir igualmente** y confirmar con la contraseña de una cuenta administradora. La autorización queda guardada. Es probable que cada versión nueva la pida otra vez, y la fase 4 lo confirma.
- **Sin actualizaciones automáticas.** Velopack exige la firma y la notarización de Apple en macOS. eSign para Mac solo avisa cuando hay una versión nueva.
- **Sin Homebrew oficial.** Homebrew deja de aceptar aplicaciones que no pasan Gatekeeper.
- **Desde el código.** Quien clone el repositorio y use `macos/Abrir-eSign.command` no ve la advertencia, porque git no marca los archivos como descargados.

Si más adelante se paga el programa, alcanza con agregar la firma Developer ID, la notarización y Velopack, sin cambiar el resto de la aplicación.

## Qué depende de Windows hoy

| Archivo | Uso | En macOS |
| --- | --- | --- |
| `firma_visible.py` | Rutas del controlador PKCS#11 (`idoPKCS.dll`, `aetpkss1.dll`) | Rutas `.dylib` del instalador de Mac, por confirmar en la fase 0 |
| `firma_movil.py` | PowerShell para abrir el Agente GAUDI y su acción «Agente GAUDI Firmar» | Depende de cómo reciba archivos el agente en Mac (fase 0) |
| `firma_movil.py` | Carpeta de datos en `%LOCALAPPDATA%` | `~/Library/Application Support/eSign` |
| `firma_app.py` | `explorer.exe /select` y `os.startfile` | `open -R` y `open` |
| `firma_app.py` | Icono `.ico` de la ventana | Icono `.icns` del paquete |
| `inicio_firma.py` | Cerrojo con `msvcrt`, aviso con `MessageBoxW` y Velopack para Windows | `fcntl`, aviso nativo y aviso de versión nueva |
| `firma_office.py` | Comprobación de firmas con .NET y `Zone.Identifier` | Fuera de la primera versión |
| `windows/` | Lanzador, PyInstaller, instalador en C# y prueba de actualización | Equivalentes en `macos/` |

`firmar_pdf.py`, los avisos y la comprobación de las respuestas de GAUDI ya funcionan en cualquier sistema.

## Fase 0. Reconocimiento en un Mac real

Antes de escribir código hay que saber qué instala el software oficial en un Mac.

**Entregables**

- [`macos/diagnostico.sh`](../macos/diagnostico.sh): un script de solo lectura que la persona probadora corre en su Mac. Reporta la versión de macOS y el chip, los paquetes y bibliotecas PKCS#11 instalados y su arquitectura (`lipo -archs`), y del Agente GAUDI su ubicación, versión, arquitectura y cómo recibe archivos (`CFBundleDocumentTypes`, `NSServices` y `CFBundleURLTypes` de su `Info.plist`). No lee certificados ni datos de la tarjeta.
- [`docs/macos-prueba-fase-0.md`](macos-prueba-fase-0.md): la guía para la persona probadora, con el diagnóstico y una prueba manual del Agente GAUDI.
- `docs/macos-reconocimiento.md` con el resultado, sin datos personales.

**Decisiones que deja tomadas**

- **Arquitectura.** Si el controlador de la tarjeta trae `arm64`, eSign se compila nativo. Si solo trae `x86_64`, eSign tendría que correr con Rosetta y dejaría de funcionar en macOS 28. En ese caso se consulta a Soporte Firma Digital antes de seguir.
- **Entrega a GAUDI.** Si se usa `open -a`, un servicio del Finder o el respaldo manual de mostrar la copia en el Finder.

**Cierre:** reconocimiento documentado y las dos decisiones anotadas en este plan.

## Fase 1. Capa de plataforma

El objetivo es mover lo que depende de Windows a un solo lugar, sin cambiar nada visible.

**Entregables**

- `plataforma.py` con carpeta de datos, abrir un archivo, mostrarlo en la carpeta, cerrojo de instancia única, aviso de «ya está abierto» y rutas candidatas del controlador según el sistema.
- `firma_app.py`, `firma_movil.py`, `firma_visible.py` e `inicio_firma.py` usan `plataforma.py` en lugar de preguntar por `os.name`.
- `.github/workflows/pruebas-macos.yml`, que corre las pruebas en `macos-15`. Una prueba firma un PDF con un token PKCS#11 de software (SoftHSM) para cubrir el camino de la tarjeta sin lector.
- En Mac, la interfaz oculta Office y muestra solo PDF.

**Cierre:** pruebas en verde en Windows y en macOS, y paquete de Windows idéntico en comportamiento.

## Fase 2. eSign desde el código en Mac

**Entregables**

- `macos/Abrir-eSign.command`, equivalente a `windows/Abrir-eSign.cmd`, con Python 3.11 para Apple Silicon.
- Ventana con pywebview y WKWebView: puente con Python, diálogos de archivos, soltar PDF con su ruta completa, menú de la aplicación y atajos con <kbd>⌘</kbd>.
- Textos de la interfaz sin referencias a Windows, como «Explorador».
- Detección de la tarjeta con las rutas de la fase 0.

**Cierre:** la persona probadora firma un PDF real con su tarjeta desde el código y la copia pasa el validador del BCCR. Se adjuntan capturas con datos ficticios.

## Fase 3. GAUDI en Mac

**Entregables**

- Entrega de la copia al Agente GAUDI según la decisión de la fase 0, con el respaldo manual de mostrarla en el Finder.
- La comprobación de la respuesta y la recuperación de lotes se mantienen sin cambios.

**Cierre:** una firma real con GAUDI en Mac validada por el BCCR, y el respaldo manual probado.

## Fase 4. Aplicación para descargar

**Entregables**

- `macos/empaquetar.sh` con PyInstaller, que genera `eSign.app` con firma local, icono `.icns`, identificador de paquete, macOS 15 como mínimo y PDF como tipo de documento («Abrir con eSign»).
- Un `.dmg` o `.zip` generado en GitHub Actions y adjunto al release.
- Prueba en el runner: la app abre con `--help` y `codesign --verify` acepta la firma local.
- Instrucciones en el README para la primera apertura, con capturas de **Abrir igualmente**.

**Cierre:** la persona probadora descarga la app, la autoriza siguiendo el README y firma con tarjeta y con GAUDI. Se anota si una versión nueva vuelve a pedir autorización.

## Fase 5. Requisitos y versiones nuevas

**Entregables**

- Al iniciar, eSign revisa si están el controlador o el Agente GAUDI y, si faltan, ofrece el portal oficial, como hace el instalador de Windows.
- En **Acerca de eSign**, la búsqueda de versiones consulta el último release de GitHub y abre la página de descarga si hay uno nuevo. No descarga ni instala nada por su cuenta.

**Cierre:** con una versión anterior instalada, eSign avisa de la nueva y la persona probadora la instala siguiendo el README.

## Fase 6. Publicación

**Entregables**

- README con instalación en Mac, requisitos y capturas.
- `VERSION` en 1.2.0 y release con los archivos de Windows y de Mac.

**Cierre:** release publicado y descargado e instalado por la persona probadora desde GitHub.

## Después de la primera versión

- **Office en Mac.** Reescribir en Python la comprobación de firmas OPC que hoy hace .NET y confirmar si el Agente GAUDI para Mac firma documentos de Office.
- **Seguimiento de Rosetta.** Si el Agente GAUDI para Mac sigue siendo solo para Intel, dejará de abrir en macOS 28, previsto para fines de 2027. No depende de eSign, pero hay que avisar en el README y vigilar las versiones del BCCR.

## Riesgos

| Riesgo | Efecto | Qué hacemos |
| --- | --- | --- |
| El controlador de la tarjeta solo es para Intel | eSign tendría que correr con Rosetta | Se detecta en la fase 0 y se consulta a Soporte Firma Digital |
| El Agente GAUDI no expone cómo recibir archivos | No se puede abrir GAUDI desde eSign | Respaldo manual: mostrar la copia en el Finder |
| La advertencia de Gatekeeper | Personas que no se animan a autorizar la app, o que no tienen una cuenta administradora | Instrucciones claras en el README. La opción de fondo es pagar el programa de Apple |
| Diferencias de pywebview en WKWebView | Fallas en diálogos o al soltar archivos | Se prueban en la fase 2, antes de empaquetar |
| Una sola persona probadora | Las pruebas avanzan a su ritmo | Las fases 1, 4 y 5 se prueban primero en CI. La persona probadora solo hace las pruebas que necesitan su tarjeta o su teléfono. |
