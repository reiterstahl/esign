<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="web/eSign-logo-oscuro.svg">
    <img src="web/eSign-logo.svg" width="210" alt="eSign">
  </picture>
</h1>

Aplicación de Windows para firmar una copia de un PDF con firma digital de Costa Rica, mediante tarjeta o GAUDI. Si vas a continuar el desarrollo, empezá por [RETOMAR.md](RETOMAR.md).

## Firmar desde la terminal

`firmar_pdf.py` firma con una tarjeta PKCS#11. Añade la razón si se indica, solicita los sellos de tiempo a TSA-SINPE e incorpora al PDF los datos para verificar la firma con el tiempo. El PIN se solicita en la terminal.

### Preparación en Windows

Usá Python de la misma arquitectura que el controlador PKCS#11 y tené el lector y los [controladores de Soporte Firma Digital](https://edigital.soportefirmadigital.com/sfdj/guias) instalados. Descargá la raíz nacional SHA-2 desde la [página de certificados del BCCR](https://www.bccr.fi.cr/cr/es/firma-digital/informacion-general/certificados-de-la-autoridad-certificadora-ca.html) y guardala en esta carpeta como `raiz.crt`.

```powershell
py -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r requirements.txt
```

Configurá `$modulo` con la ruta que corresponda a tu controlador. Si tu instalación usa Smart Card Middleware, esta es una ruta posible. El primer comando muestra las etiquetas que se usan en el segundo.

```powershell
$modulo = 'C:\Program Files\Smart Card Middleware\bin\idoPKCS.dll'
.\.venv\Scripts\python.exe .\firmar_pdf.py tarjetas --modulo $modulo

.\.venv\Scripts\python.exe .\firmar_pdf.py firmar .\sin_firmar.pdf .\prueba-tarjeta.pdf `
  --modulo $modulo --token 'Etiqueta de la tarjeta' --certificado 'Etiqueta del certificado de firma' `
  --raiz .\raiz.crt --razon 'He revisado este documento'
```

Elegí el certificado de **firma** de la tarjeta. Si el controlador usa otra etiqueta para la clave, indicála con `--clave`. Podés indicar archivos de certificados intermedios con `--cadena`, una vez por archivo. El prototipo necesita acceso a TSA-SINPE y a las fuentes de información de revocación indicadas por los certificados.

La prueba se completa al guardar `prueba-tarjeta.pdf` y comprobar en el [validador del BCCR](https://www.centraldirecto.fi.cr/Sitio/FVA_ValidarDocumentoPublico/ValidarDocumentoPublico) el firmante, la integridad y los sellos de tiempo.

## Abrir la aplicación

En Windows, extraé el ZIP del código fuente y abrí `windows\Abrir-eSign.cmd`. El lanzador usa Python 3.11 de 64 bits, prepara el entorno local y abre eSign.

Con las dependencias instaladas, abrí la ventana con:

```powershell
.\.venv\Scripts\python.exe .\firma_app.py
```

La ventana usa [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), incluido en Windows 11. Podés indicar un PDF para abrirlo al iniciar, otro módulo PKCS#11 con `--modulo` o abrir las herramientas de desarrollo con `--depurar`.

Abrí un PDF o soltalo sobre la ventana. Elegí la página y el aviso, arrastralo para moverlo y estirá su esquina inferior derecha para cambiar el tamaño. Con el foco en el aviso, las flechas lo mueven y **Mayús + flechas** cambian su tamaño.

## Avisos de firma

El aviso es un dibujo vectorial con texto seleccionable. Cada diseño toma su forma de un dato de la firma:

| Aviso | Qué lo dibuja |
| --- | --- |
| Roseta | El nombre y la identificación de la persona. Es igual en todas sus firmas. |
| Mosaico | La huella SHA-256 del PDF antes de firmarlo. |
| Dial | La hora de la firma en un reloj de 24 horas. |
| Trazo | Las letras del nombre. No lleva fondo. |

Todos tienen los formatos estándar, franja y cuadro. Al estirar el aviso, la aplicación elige el formato según la proporción. La razón de la firma solo se muestra en el formato estándar.

**Exportar una muestra** guarda una copia con el aviso marcado como «Vista previa» para comprobar la posición y el diseño.

## Firmar con tarjeta

Conectá el lector y pulsá **Continuar con la tarjeta**. Revisá el nombre, la identificación y el archivo de salida, e ingresá el PIN. La razón elegida se guarda como parte de la firma aunque no se muestre en el aviso.

La aplicación incluye el [certificado raíz nacional SHA-2](https://www.bccr.fi.cr/cr/es/firma-digital/informacion-general/certificados-de-la-autoridad-certificadora-ca.html) y detecta los controladores Smart Card Middleware y SafeSign. La fecha y la hora se muestran en la zona de Costa Rica. El sello de tiempo del SINPE queda dentro del PDF para validación.

## Firmar desde el teléfono

Elegí **GAUDI** y pulsá **Continuar con GAUDI**. Confirmá el nombre y la identificación de tu certificado, retirá la tarjeta si está conectada y prepará la copia. eSign abre la acción de firma del Agente GAUDI cuando está disponible en el Explorador. Si no aparece, elegí `para-gaudi.pdf` en el Agente GAUDI desde la carpeta que se abre.

**Compatibilidad con Acrobat** viene activada para los PDF etiquetados. Reescribe la copia sin las etiquetas de accesibilidad antes de que GAUDI la firme. Podés desmarcarla para conservar esas etiquetas en ese documento. eSign pone `eSign` como productor al preparar la copia. El Agente GAUDI agrega su propia atribución durante la firma.

Aprobá en tu teléfono. eSign busca automáticamente la copia firmada en la carpeta de la solicitud. Si GAUDI la guardó en otra ubicación, pulsá **Elegir el archivo firmado**. La aplicación comprueba la identificación, la firma, el sello de tiempo y que el aviso se conserve. Después guarda la copia junto al documento original y muestra la hora del sello en la pantalla de resultado. El aviso impreso indica la hora de preparación de la solicitud.

Las copias temporales quedan en `%LOCALAPPDATA%\eSign\GAUDI`. En esa misma carpeta de la cuenta se guardan el nombre y la identificación de la última firma móvil verificada y las preferencias de diseño.

## Paquete para Windows

Descargá `Instalar-eSign.exe` desde [GitHub Releases](https://github.com/reiterstahl/esign/releases/latest). Incluye la aplicación, Python y sus bibliotecas. Velopack prepara WebView2 si hace falta, instala eSign para tu cuenta y agrega un acceso al menú Inicio.

Antes de instalar, el ejecutable comprueba si encuentra un controlador de tarjeta compatible o la acción de firma del Agente GAUDI. Si falta ese requisito, abre el portal oficial que elijás. La descarga para tarjeta se hace en [Soporte Firma Digital](https://edigital.soportefirmadigital.com/sfdj/index?lang=es) con la serie y verificación que pide el portal. El [Banco Central](https://www.bccr.fi.cr/cr/es/firma-digital/certificados-de-personas-fisicas.html) ofrece el instalador del Agente GAUDI para el flujo móvil. Después de instalar los componentes oficiales, volvé a ejecutar `Instalar-eSign.exe`.

En Windows, con `.venv` y el SDK de .NET instalados, ejecutá `.\windows\empaquetar.ps1` y después `.\windows\empaquetar-instalador.ps1`. El instalador usa la `-Version` indicada al empaquetar la aplicación. El ejecutable y los archivos del canal de actualización quedan en `dist\velopack`. GitHub Actions también publica la aplicación en un ZIP portátil para pruebas.

GitHub Actions configura GitHub Releases como canal de actualizaciones. Para publicar una versión, actualizá `VERSION`, verificá el paquete de Windows y publicá `Instalar-eSign.exe`, `releases.win.json` y el paquete `*.nupkg` como adjuntos de la misma versión. La instalación descarga actualizaciones en segundo plano y las aplica al abrir eSign de nuevo. El perfil local se guarda en `%LOCALAPPDATA%\eSign`.

## Siguiente fase

Firma digital nativa invisible para los archivos `.docx`, `.xlsx` y `.pptx`, verificable desde el panel Firmas de Word, Excel y PowerPoint.
