# Plan: eSign para macOS

eSign para Mac se construye en fases cortas. Cada fase se cierra con pruebas antes de empezar la siguiente, y nunca cambia el comportamiento de la versión de Windows.

## Alcance de la primera versión

- Firma de PDF con tarjeta y con GAUDI, con los diez avisos, varios PDF a la vez y las mismas comprobaciones que en Windows.
- Mac con Apple Silicon y macOS 15 o superior, como el instalador oficial de Soporte Firma Digital.
- Aplicación descargable sin la firma paga de Apple. Al abrirla por primera vez, cada persona tiene que autorizarla una vez en Configuración del Sistema (ver «Sin el programa de desarrolladores de Apple»).
- Sin actualizaciones automáticas: eSign avisa cuando hay una versión nueva y abre la página de descarga.
- Los documentos de Office quedan para una versión posterior. Su comprobación usa .NET de Windows y hay que reescribirla.

## Reglas de trabajo

- **Una fase, un PR.** Cada PR dice qué fase cierra y adjunta la evidencia del criterio de cierre.
- **Windows no cambia.** El flujo de Windows sigue en verde en cada PR, incluida la prueba de actualización.
- **Una sola prueba con terceros, al final.** Hasta la fase 5 todo se prueba en GitHub Actions, en macOS 15 con Apple Silicon, y con el análisis del instalador oficial. Una persona usuaria prueba la app terminada en la fase 6, con su Mac, su tarjeta y GAUDI.
- **Sin datos personales.** El repositorio es público. Las capturas usan los datos ficticios de siempre, y la persona probadora no envía cédulas, certificados ni rutas de su cuenta.
- **El instalador oficial no se redistribuye.** Se analiza fuera del repositorio. Al repositorio solo pasan las conclusiones.

## Sin el programa de desarrolladores de Apple

El autor decidió no pagar los USD 99 anuales del programa de desarrolladores de Apple. Eso define cómo se distribuye eSign en Mac:

- **Sin notarización.** Solo se puede notarizar y firmar con Developer ID desde el programa pago. eSign para Mac lleva una firma local (*ad hoc*), que macOS exige para el código de Apple Silicon pero que no evita la advertencia de Gatekeeper.
- **Primera apertura.** Desde macOS 15 ya no basta con abrir la aplicación con clic derecho. Al primer intento, macOS la bloquea. Después hay que ir a **Configuración del Sistema › Privacidad y seguridad**, pulsar **Abrir de todos modos** y confirmar con la contraseña de una cuenta administradora. La autorización queda guardada. Es probable que cada versión nueva la pida otra vez, y la fase 4 lo confirma.
- **Sin actualizaciones automáticas.** Velopack exige la firma y la notarización de Apple en macOS. eSign para Mac solo avisa cuando hay una versión nueva.
- **Sin Homebrew oficial.** Homebrew deja de aceptar aplicaciones que no pasan Gatekeeper.
- **Desde el código.** Quien clone el repositorio y use `macos/Abrir-eSign.command` no ve la advertencia, porque git no marca los archivos como descargados.

Si más adelante se paga el programa, alcanza con agregar la firma Developer ID, la notarización y Velopack, sin cambiar el resto de la aplicación.

## Qué depende de Windows hoy

| Archivo | Uso | En macOS |
| --- | --- | --- |
| `firma_visible.py` | Rutas del controlador PKCS#11 (`idoPKCS.dll`, `aetpkss1.dll`) | `/Library/SCMiddleware/libidop11.dylib` y `/usr/local/lib/libASEP11.dylib` |
| `firma_movil.py` | PowerShell para abrir el Agente GAUDI y su acción «Agente GAUDI Firmar» | `open -b` para abrir el agente y entrega asistida de la copia |
| `firma_movil.py` | Carpeta de datos en `%LOCALAPPDATA%` | `~/Library/Application Support/eSign` |
| `firma_app.py` | `explorer.exe /select` y `os.startfile` | `open -R` y `open` |
| `firma_app.py` | Icono `.ico` de la ventana | Icono `.icns` del paquete |
| `inicio_firma.py` | Cerrojo con `msvcrt`, aviso con `MessageBoxW` y Velopack para Windows | `fcntl`, aviso nativo y aviso de versión nueva |
| `firma_office.py` | Comprobación de firmas con .NET y `Zone.Identifier` | Fuera de la primera versión |
| `windows/` | Lanzador, PyInstaller, instalador en C# y prueba de actualización | Equivalentes en `macos/` |

`firmar_pdf.py`, los avisos y la comprobación de las respuestas de GAUDI ya funcionan en cualquier sistema.

## Fase 0. Análisis del instalador oficial

Antes de escribir código hay que saber qué instala el software oficial en un Mac. Se averigua sin un Mac, a partir del instalador.

**Entregables**

- El autor descarga el instalador **Usuarios MAC** de Soporte Firma Digital con el serial de su tarjeta y lo deja fuera del repositorio.
- Análisis del instalador en Linux: qué paquetes trae, dónde instala las bibliotecas PKCS#11 y para qué arquitecturas están compiladas, y del Agente GAUDI su identificador, versión, arquitectura y cómo recibe archivos (`CFBundleDocumentTypes`, `NSServices` y `CFBundleURLTypes` de su `Info.plist`).
- `docs/macos-reconocimiento.md` con el resultado. No incluye archivos ni fragmentos del instalador.
- [`macos/diagnostico.sh`](../macos/diagnostico.sh) queda listo para la fase 6. Es un script de solo lectura que muestra lo mismo en un Mac real, por si algo falla en la prueba final.

**Decisiones que deja tomadas**

- **Arquitectura.** Si el controlador de la tarjeta trae `arm64`, eSign se compila nativo. Si solo trae `x86_64`, eSign tendría que correr con Rosetta y dejaría de funcionar en macOS 28. En ese caso se consulta a Soporte Firma Digital antes de seguir.
- **Entrega a GAUDI.** Si se usa `open -a`, un servicio del Finder o el respaldo manual de mostrar la copia en el Finder.

**Cierre:** reconocimiento documentado y las dos decisiones anotadas en este plan.

**Resultado** ([reconocimiento](macos-reconocimiento.md)):

- **Arquitectura: nativa en Apple Silicon.** El controlador `libidop11.dylib` de Idopte y el Agente GAUDI 31.0 son universales.
- **Entrega a GAUDI: asistida.** El agente no puede recibir archivos de otra aplicación. eSign lo abre, muestra la copia en el Finder y explica cómo firmarla desde el menú **Firmar** del agente.

## Fase 1. Capa de plataforma

El objetivo es mover lo que depende de Windows a un solo lugar, sin cambiar nada visible.

**Entregables**

- `plataforma.py` con carpeta de datos, abrir un archivo, mostrarlo en la carpeta, cerrojo de instancia única, aviso de «ya está abierto» y rutas candidatas del controlador según el sistema.
- `firma_app.py`, `firma_movil.py`, `firma_visible.py` e `inicio_firma.py` usan `plataforma.py` en lugar de preguntar por `os.name`.
- `.github/workflows/pruebas-macos.yml`, que corre las pruebas en un Mac con Apple Silicon. Una prueba firma un PDF con un token PKCS#11 de software (SoftHSM) para cubrir el camino de la tarjeta sin lector.
- En Mac, la interfaz oculta Office y muestra solo PDF.

**Cierre:** pruebas en verde en Windows y en macOS, y paquete de Windows idéntico en comportamiento.

**Resultado** (PR #5, 7 de diciembre de 2026): 18 pruebas en verde en macOS 26.7 con Apple Silicon y en Linux, incluida la firma con SoftHSM. El empaquetado de Windows y su prueba de actualización también pasan. Las pruebas usan `macos-latest` porque la imagen `macos-15` de GitHub no consiguió equipo en dos intentos. Por eso macOS 15, el mínimo, todavía no se prueba automáticamente.

## Fase 2. eSign desde el código en Mac

**Entregables**

- `macos/Abrir-eSign.command`, equivalente a `windows/Abrir-eSign.cmd`, con Python 3.11 para Apple Silicon.
- Ventana con pywebview y WKWebView: puente con Python, diálogos de archivos, soltar PDF con su ruta completa, menú de la aplicación y atajos con <kbd>⌘</kbd>.
- Textos de la interfaz sin referencias a Windows, como «Explorador».
- Detección de la tarjeta con las rutas de la fase 0.

**Cierre:** en GitHub Actions, eSign abre su ventana desde el código en un Mac con Apple Silicon, deja una captura con datos ficticios y firma un PDF con el token de software. La firma se valida con la misma cadena de prueba.

**Resultado** (PR #6, 7 de diciembre de 2026): `macos/Abrir-eSign.command` prepara el entorno en GitHub Actions. `macos/probar_ventana.py` abre la ventana real con un PDF de prueba, comprueba que la página, el aviso y las diez miniaturas se dibujen y que Office esté oculto, y guarda capturas en tema claro y oscuro. La firma con el token de software quedó cubierta en la fase 1. Los diálogos para abrir y guardar y soltar archivos sobre la ventana no se pueden automatizar, así que se comprueban en la fase 6.

## Fase 3. GAUDI en Mac

**Entregables**

- La copia para GAUDI se prepara en una carpeta visible, porque el diálogo para guardar del agente no muestra fácilmente `~/Library`.
- eSign abre el agente con `open -b com.bccr.Firmador-BCCR-Bmac.CFBundleIdentifier`, muestra la copia en el Finder y explica los pasos: **Firmar** en el menú del agente, arrastrar la copia y guardar la firmada en la misma carpeta.
- La comprobación de la respuesta, **Elegir el archivo firmado** y la recuperación de lotes se mantienen sin cambios.

**Cierre:** pruebas en GitHub Actions de la entrega al agente, con un agente simulado, y del respaldo manual. La comprobación de una respuesta firmada se prueba con certificados de prueba, como en Windows.

**Resultado** (fase 3, 7 de diciembre de 2026): en Mac, la copia se prepara en `~/eSign/GAUDI`. Esa carpeta es visible en el Finder y queda fuera de Documentos, Escritorio y Descargas, que macOS protege con permisos aparte. eSign abre el agente con `open -b`, muestra la copia en el Finder y cambia los pasos en pantalla: **Firmar** con <kbd>Control</kbd> + <kbd>Option</kbd> + <kbd>F</kbd>, arrastrar la copia, aprobar en el teléfono y guardar la firmada en la misma carpeta. Un botón vuelve a mostrar la copia. La revisión automática de la carpeta y **Elegir el archivo firmado** no cambian. En GitHub Actions, un agente simulado con el identificador del real comprueba que se abre, y la prueba de ventana captura la pantalla de espera.

## Fase 4. Aplicación para descargar

**Entregables**

- `macos/empaquetar.sh` con PyInstaller, que genera `eSign.app` con firma local, icono `.icns`, identificador de paquete, macOS 15 como mínimo y PDF como tipo de documento («Abrir con eSign»).
- Un `.dmg` o `.zip` generado en GitHub Actions y adjunto al release.
- Prueba en el runner: la app abre con `--help` y `codesign --verify` acepta la firma local.
- Instrucciones en el README para la primera apertura, con capturas de **Abrir de todos modos**.

**Cierre:** el `.dmg` de GitHub Actions abre en el runner y firma con el token de software. La autorización de la primera apertura se comprueba en la fase 6.

**Resultado** (fase 4, 7 de diciembre de 2026): `macos/empaquetar.sh` genera `eSign.app` para Apple Silicon con PyInstaller, el ícono de macOS (`macos/eSign.icns`), el identificador `com.reiterstahl.esign`, macOS 15 como mínimo y firma local. El `.dmg` trae la app, un acceso a Aplicaciones y `LEEME - primera apertura.txt`, con los pasos oficiales de Apple: **Configuración del Sistema › Privacidad y seguridad › Seguridad › Abrir de todos modos** y la contraseña. El flujo `paquete-macos.yml` lo genera y `macos/probar-app.sh` monta el `.dmg`, revisa el paquete y abre la app con un PDF. «Abrir con eSign» desde el Finder queda para después: macOS entrega esos archivos como eventos de Apple, no como argumentos, y hay que atenderlos con la app abierta.

## Fase 5. Requisitos y versiones nuevas

**Entregables**

- Al iniciar, eSign revisa si están el controlador o el Agente GAUDI y, si faltan, ofrece el portal oficial, como hace el instalador de Windows.
- En **Acerca de eSign**, la búsqueda de versiones consulta el último release de GitHub y abre la página de descarga si hay uno nuevo. No descarga ni instala nada por su cuenta.

**Cierre:** en GitHub Actions, una versión anterior detecta un release nuevo simulado y ofrece la descarga.

**Resultado** (fase 5, 7 de diciembre de 2026): al abrir, eSign busca el controlador en las rutas del instalador oficial y el Agente GAUDI por su identificador en Launch Services. Si no encuentra ninguno de los dos, muestra **Falta el software de Firma Digital** con los mismos sitios que el instalador de Windows: Soporte Firma Digital para la tarjeta y el BCCR para el Agente GAUDI. La búsqueda de versiones consulta el último release en la API de GitHub y solo lo ofrece si es más nuevo, no es borrador ni versión previa, pertenece a este repositorio y trae `eSign-macOS.dmg`; un release solo para Windows no le avisa a nadie en Mac. Se busca una vez al abrir: si hay versión nueva, el botón de **Acerca de eSign** muestra un punto, y **Ir a la descarga** abre la página del release. La opción de instalar actualizaciones automáticamente no aparece en Mac. `macos/probar_ventana.py` abre la ventana real como versión 1.0.0 frente a un release 99.0.0 simulado y comprueba el punto, el aviso y la página que se abre.

## Fase 6. Prueba final y publicación

Es la única fase en la que participa una persona usuaria. Prueba la app terminada, no el código.

**Entregables**

- `docs/macos-prueba.md`: una guía corta para descargar eSign, autorizarlo, firmar un PDF de prueba con tarjeta y con GAUDI, y validarlo en el BCCR. La guía indica qué enviar y qué no, por ejemplo el PDF firmado, que contiene el certificado.
- Correcciones a partir de esa prueba. Si algo falla, la persona corre `macos/diagnostico.sh` y envía el informe.
- README con instalación en Mac, requisitos y capturas.
- `VERSION` en 1.2.0 y release con los archivos de Windows y de Mac.

**Cierre:** la persona probadora instala el release desde GitHub y firma con tarjeta y con GAUDI. Las dos copias pasan el validador del BCCR.

**Avance** (10 de diciembre de 2026): la versión previa 1.2.0 se publicó el 8 de diciembre. La persona probadora firmó con la tarjeta en su Mac. La guía pedía la firma de GAUDI sobre la copia ya firmada, y eSign no agrega el aviso de GAUDI a un PDF firmado: se corrigió para firmar el original (#16). La versión 1.3.0 sale con el `.dmg` y la instalación en el README; falta la confirmación de GAUDI en un Mac real.

## Después de la primera versión

- **Office en Mac.** Reescribir en Python la comprobación de firmas OPC que hoy hace .NET. El Agente GAUDI para Mac acepta documentos de Word.

## Riesgos

| Riesgo | Efecto | Qué hacemos |
| --- | --- | --- |
| La firma con GAUDI en Mac tiene pasos manuales | La persona tiene que arrastrar la copia al agente y elegir dónde guardarla | Instrucciones claras en eSign, carpeta visible y **Elegir el archivo firmado** |
| Una versión nueva del instalador cambia rutas o comportamiento | La tarjeta o GAUDI dejan de funcionar | Repetir este análisis con cada revisión del instalador |
| La advertencia de Gatekeeper | Personas que no se animan a autorizar la app, o que no tienen una cuenta administradora | Instrucciones claras en el README. La opción de fondo es pagar el programa de Apple |
| Diferencias de pywebview en WKWebView | Fallas en diálogos o al soltar archivos | Se prueban en la fase 2, antes de empaquetar |
| Las pruebas automáticas corren en el macOS más reciente y no en el 15 | Una incompatibilidad con macOS 15 aparecería recién en la prueba final | Volver a intentar `macos-15` en la fase 4, cuando haya paquete |
| Lo que solo se ve con la tarjeta y GAUDI reales aparece al final | Correcciones en la fase 6 | Análisis del instalador en la fase 0, token de software en CI y respaldo manual para GAUDI |
